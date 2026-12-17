//! Records scripted playback sessions for the fit of `CLOCK_PULL` (Wave C, C2h), and scores a
//! clock law against them.
//!
//! The truth of a session is the song position as the audio callback counts samples out: here
//! `truth(t) = offset + t` while it plays, with the seeks and pauses of the script. The player
//! reports that position every 100 ms and a report arrives up to `jitter` early or late; the
//! display clock sees only the reports. A session is run at 20, 30, 60 and 120 frames a second.
//!
//! ```sh
//! cargo run -q -p visualizer --example clock_record -- record sessions.txt
//! cargo run -q -p visualizer --example clock_record -- fit sessions.txt
//! ```
//!
//! `record` writes a text file: `S id fps jitter` opens a session, `R arrival position` is a report
//! that came, `F t truth playing discontinuity` is a frame (`discontinuity` is 1 on the frames
//! after a seek, a pause or a resume, which are scored apart). A file made from the real engine
//! (the sample count of the output stream against the reports it was given) has the same format,
//! and `fit` scores either. `fit` prints, per pull: the RMS error of the shown time against the
//! truth, the share of frames that run backwards, and the share whose jump leaves the BT.1359-1
//! detectability window (+45 ms / -125 ms around the frame's own time step).
//!
//! The law scored is the player's own: `SongClock::tick_with` of `visualizer/src/chart.rs` (the code
//! `SongClock::tick` runs with `CLOCK_PULL`), reached through `visualizer::wave_c_probe`. It is not a
//! copy, so it cannot drift from the player's, and `chart.rs`'s test `tick_is_tick_with_the_pull_constant` holds `tick` to the bit.
//!
//! **What this is not.** The sessions are scripted (`simulate`): the song position is exact and the
//! reports' lateness is drawn from a uniform generator of a stated amplitude. No file here is a
//! recording of the real engine (the sample count of an output stream), and the amplitude of the
//! real reports' jitter (a tokio interval and the hand-over to the visualizer) has not been measured.
//! `fit --json` therefore says what the best pull is *given* an amplitude, per amplitude; it does not
//! lift `CLOCK_PULL` out of `none` (`P5-PARAMS.md#wc-c2h`).

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use visualizer::wave_c_probe::{Playback, SongClock};

/// `CLOCK_PULL` of `chart.rs` (`tests::the_pull_here_is_the_players` holds it to `SongClock::tick`).
const CLOCK_PULL: f64 = 0.1;
/// The reports come every 100 ms.
const REPORT_EVERY: f64 = 0.1;
/// Frames after a discontinuity that are scored apart (the clock settles in about this long).
const SETTLE: f64 = 1.0;
/// BT.1359-1 detectability thresholds, seconds: sound ahead of the picture +45 ms, behind -125 ms.
const JUMP_AHEAD: f64 = 0.045;
const JUMP_BEHIND: f64 = 0.125;
const FRAME_RATES: [f64; 4] = [20.0, 30.0, 60.0, 120.0];
const JITTERS: [f64; 3] = [0.0, 0.03, 0.08];

#[derive(Clone, Copy)]
struct Report {
    arrival: f64,
    position: f64,
}

#[derive(Clone, Copy)]
struct Frame {
    t: f64,
    truth: f64,
    playing: bool,
    disc: bool,
}

struct Session {
    id: String,
    fps: f64,
    jitter: f64,
    reports: Vec<Report>,
    frames: Vec<Frame>,
}

/// One step of a script.
enum Step {
    Play(f64),
    Seek(f64),
    Pause(f64),
}

const SCRIPT: [Step; 8] = [
    Step::Play(8.0),
    Step::Seek(120.0),
    Step::Play(6.0),
    Step::Pause(3.0),
    Step::Play(5.0),
    Step::Seek(30.0),
    Step::Pause(1.0),
    Step::Play(6.0),
];

struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.0 >> 8) / f64::from(1u32 << 24) * 2.0 - 1.0
    }
}

/// Runs `steps` at `fps` with reports that are `jitter` early or late.
fn simulate(id: &str, fps: f64, jitter: f64, seed: u32, steps: &[Step]) -> Session {
    let mut noise = Noise(seed);
    let mut s = Session {
        id: id.into(),
        fps,
        jitter,
        reports: vec![],
        frames: vec![],
    };
    // The song position is `offset + t` while playing.
    let (mut t, mut offset, mut playing) = (0.0f64, 10.0f64, true);
    let mut frozen = 0.0;
    let mut disc_until = 0.0;
    let mut sent = 0.0;
    let mut pending: Vec<Report> = vec![];
    let mut advance = |until: f64,
                       t: &mut f64,
                       offset: f64,
                       playing: bool,
                       frozen: f64,
                       disc_until: f64,
                       sent: &mut f64,
                       pending: &mut Vec<Report>,
                       s: &mut Session| {
        while *t + 1.0 / fps <= until + 1e-9 {
            *t += 1.0 / fps;
            while playing && *sent <= *t + jitter {
                let arrival = (*sent + noise.next() * jitter).max(0.0);
                pending.push(Report {
                    arrival,
                    position: *sent + offset,
                });
                *sent += REPORT_EVERY;
            }
            pending.sort_by(|a, b| a.arrival.total_cmp(&b.arrival));
            while pending.first().is_some_and(|r| r.arrival <= *t) {
                s.reports.push(pending.remove(0));
            }
            s.frames.push(Frame {
                t: *t,
                truth: if playing { offset + *t } else { frozen },
                playing,
                disc: *t < disc_until,
            });
        }
    };
    for step in steps {
        match *step {
            Step::Play(d) => {
                let until = t + d;
                advance(
                    until,
                    &mut t,
                    offset,
                    playing,
                    frozen,
                    disc_until,
                    &mut sent,
                    &mut pending,
                    &mut s,
                );
            }
            Step::Seek(to) => {
                // Reports still in flight carry the old place; the ones sent from now the new.
                offset = to - t;
                pending.clear();
                sent = (((t + 1e-6) / REPORT_EVERY).floor() + 1.0) * REPORT_EVERY;
                disc_until = t + SETTLE;
                if !playing {
                    frozen = to;
                }
            }
            Step::Pause(d) => {
                frozen = offset + t;
                playing = false;
                pending.clear();
                let until = t + d;
                advance(
                    until,
                    &mut t,
                    offset,
                    playing,
                    frozen,
                    disc_until,
                    &mut sent,
                    &mut pending,
                    &mut s,
                );
                // Resume where the music is.
                offset = frozen - t;
                playing = true;
                sent = (((t + 1e-6) / REPORT_EVERY).floor() + 1.0) * REPORT_EVERY;
                disc_until = t + SETTLE;
                // The report of the resume is at once.
                s.reports.push(Report {
                    arrival: t,
                    position: frozen,
                });
            }
        }
    }
    s
}

/// The display clock: the player's `SongClock`, fed the reports as the player feeds it. Seconds from
/// a start are `Instant`s from `base`.
struct Clock {
    clock: SongClock,
    base: Instant,
}

impl Default for Clock {
    fn default() -> Self {
        Clock {
            clock: SongClock::default(),
            base: Instant::now(),
        }
    }
}

impl Clock {
    fn at(&self, seconds: f64) -> Instant {
        self.base + Duration::from_secs_f64(seconds.max(0.0))
    }

    fn tick(&mut self, now: f64, position: f64, at: f64, playing: bool, pull: f64) -> f64 {
        let playback = Playback {
            position: Duration::from_secs_f64(position.max(0.0)),
            playing,
            at: Some(self.at(at)),
            ..Playback::default()
        };
        let now = self.at(now);
        self.clock.tick_with(&playback, now, pull)
    }
}

#[derive(Debug, Default, PartialEq)]
struct Score {
    /// Root mean square of shown − truth, over playing frames outside the settle time (seconds).
    rms: f64,
    /// Share of those frames that run backwards.
    backwards: f64,
    /// Share of those frames whose jump leaves the detectability window.
    visible_jumps: f64,
    frames: usize,
}

fn score(s: &Session, pull: f64) -> Score {
    let mut clock = Clock::default();
    let mut reports = s.reports.iter().peekable();
    let (mut position, mut at, mut heard) = (0.0, 0.0, false);
    let (mut sq, mut n, mut back, mut jumps) = (0.0, 0usize, 0usize, 0usize);
    let mut prev: Option<(f64, f64)> = None;
    for f in &s.frames {
        while let Some(r) = reports.next_if(|r| r.arrival <= f.t) {
            position = r.position;
            at = r.arrival;
            heard = true;
        }
        // Nothing is shown before the first report.
        if !heard {
            continue;
        }
        let shown = clock.tick(f.t, position, at, f.playing, pull);
        if f.playing && !f.disc {
            if let Some((t0, s0)) = prev {
                let jump = (shown - s0) - (f.t - t0);
                n += 1;
                sq += (shown - f.truth).powi(2);
                if shown < s0 {
                    back += 1;
                }
                if jump > JUMP_AHEAD || jump < -JUMP_BEHIND {
                    jumps += 1;
                }
            }
            prev = Some((f.t, shown));
        } else {
            prev = None;
        }
    }
    let share = |k: usize| if n == 0 { 0.0 } else { k as f64 / n as f64 };
    Score {
        rms: if n == 0 { 0.0 } else { (sq / n as f64).sqrt() },
        backwards: share(back),
        visible_jumps: share(jumps),
        frames: n,
    }
}

fn to_text(sessions: &[Session]) -> String {
    let mut out = String::new();
    for s in sessions {
        let _ = writeln!(out, "S {} {} {}", s.id, s.fps, s.jitter);
        for r in &s.reports {
            let _ = writeln!(out, "R {:.6} {:.6}", r.arrival, r.position);
        }
        for f in &s.frames {
            let _ = writeln!(
                out,
                "F {:.6} {:.6} {} {}",
                f.t,
                f.truth,
                u8::from(f.playing),
                u8::from(f.disc)
            );
        }
    }
    out
}

fn from_text(text: &str) -> Result<Vec<Session>> {
    let mut out: Vec<Session> = vec![];
    for (i, line) in text.lines().enumerate() {
        let p: Vec<&str> = line.split_whitespace().collect();
        let num = |k: usize| -> Result<f64> {
            p.get(k)
                .with_context(|| format!("line {}: too short", i + 1))?
                .parse()
                .with_context(|| format!("line {}: not a number", i + 1))
        };
        match p.first().copied() {
            Some("S") => out.push(Session {
                id: p.get(1).context("session without id")?.to_string(),
                fps: num(2)?,
                jitter: num(3)?,
                reports: vec![],
                frames: vec![],
            }),
            Some("R") => out
                .last_mut()
                .context("a report before a session")?
                .reports
                .push(Report {
                    arrival: num(1)?,
                    position: num(2)?,
                }),
            Some("F") => out
                .last_mut()
                .context("a frame before a session")?
                .frames
                .push(Frame {
                    t: num(1)?,
                    truth: num(2)?,
                    playing: num(3)? != 0.0,
                    disc: num(4)? != 0.0,
                }),
            None => {}
            Some(other) => bail!("line {}: unknown record {other}", i + 1),
        }
    }
    Ok(out)
}

/// The seeds of the noise of each (frame rate, jitter) cell: the clusters of the out-of-fold split.
const SEEDS: usize = 10;
/// The jitters (s): none, the 10 ms the tests of `chart.rs` use, and the two scripted extremes.
const FIT_JITTERS: [f64; 4] = [0.0, 0.01, 0.03, 0.08];
/// The pulls scored. 1 shows the report as it is (no smoothing); 0 never follows a report within the
/// seek threshold (the shown time runs free).
const PULLS: [f64; 11] = [0.0, 0.02, 0.05, 0.1, 0.15, 0.2, 0.3, 0.5, 0.7, 0.9, 1.0];

fn record() -> Vec<Session> {
    let mut sessions = vec![];
    for (i, &fps) in FRAME_RATES.iter().enumerate() {
        for (j, &jitter) in JITTERS.iter().enumerate() {
            let id = format!("sim-{fps}fps-{}ms", jitter * 1000.0);
            sessions.push(simulate(
                &id,
                fps,
                jitter,
                12_345 + (i * 3 + j) as u32,
                &SCRIPT,
            ));
        }
    }
    sessions
}

/// The sessions of the fit: every frame rate, every `FIT_JITTERS`, `SEEDS` noise seeds each.
fn fit_sessions() -> Vec<(usize, Session)> {
    let mut out = vec![];
    for (i, &fps) in FRAME_RATES.iter().enumerate() {
        for (j, &jitter) in FIT_JITTERS.iter().enumerate() {
            for seed in 0..SEEDS {
                let id = format!("sim-{fps}fps-{}ms-s{seed}", jitter * 1000.0);
                let s = 1 + 7919 * (i * 4 + j) as u32 + 104_729 * seed as u32;
                out.push((seed, simulate(&id, fps, jitter, s, &SCRIPT)));
            }
        }
    }
    out
}

fn fit(sessions: &[Session]) -> String {
    let pulls: Vec<f64> = (1..=40).map(|k| f64::from(k) * 0.025).collect();
    let mut out = String::from("pull rms_ms backwards visible_jumps frames\n");
    let mut best = (f64::MAX, 0.0);
    for s in sessions {
        let sc = score(s, CLOCK_PULL);
        let _ = writeln!(
            out,
            "# {} at {CLOCK_PULL}: rms {:.3} ms, {} frames",
            s.id,
            sc.rms * 1000.0,
            sc.frames
        );
    }
    for &pull in &pulls {
        let (mut sq, mut n, mut back, mut jumps) = (0.0, 0usize, 0.0, 0.0);
        for s in sessions {
            let sc = score(s, pull);
            sq += sc.rms * sc.rms * sc.frames as f64;
            back += sc.backwards * sc.frames as f64;
            jumps += sc.visible_jumps * sc.frames as f64;
            n += sc.frames;
        }
        let share = |x: f64| if n == 0 { 0.0 } else { x / n as f64 };
        let rms = if n == 0 { 0.0 } else { (sq / n as f64).sqrt() };
        let _ = writeln!(
            out,
            "{pull:.3} {:.3} {:.5} {:.5} {n}",
            rms * 1000.0,
            share(back),
            share(jumps)
        );
        // The constraints: no frame runs backwards while it plays and none jumps out of the window.
        if share(back) == 0.0 && share(jumps) == 0.0 && rms < best.0 {
            best = (rms, pull);
        }
    }
    let _ = writeln!(
        out,
        "best (no backwards frame, no visible jump): pull {:.3}, rms {:.3} ms; chart.rs has {CLOCK_PULL}",
        best.1,
        best.0 * 1000.0
    );
    out
}

/// What a set of sessions says of one pull: pooled over frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pooled {
    rms: f64,
    backwards: f64,
    jumps: f64,
    frames: usize,
}

impl Pooled {
    fn of<'a>(sessions: impl IntoIterator<Item = &'a Session>, pull: f64) -> Pooled {
        let (mut sq, mut n, mut back, mut jumps) = (0.0, 0usize, 0.0, 0.0);
        for s in sessions {
            let sc = score(s, pull);
            sq += sc.rms * sc.rms * sc.frames as f64;
            back += sc.backwards * sc.frames as f64;
            jumps += sc.visible_jumps * sc.frames as f64;
            n += sc.frames;
        }
        let share = |x: f64| if n == 0 { 0.0 } else { x / n as f64 };
        Pooled {
            rms: if n == 0 { 0.0 } else { (sq / n as f64).sqrt() },
            backwards: share(back),
            jumps: share(jumps),
            frames: n,
        }
    }

    /// The hard constraints: no frame runs backwards, no frame jumps out of the BT.1359-1 window.
    fn feasible(&self) -> bool {
        self.frames > 0 && self.backwards == 0.0 && self.jumps == 0.0
    }
}

/// The best feasible pull of `sessions` (the least RMS; the pull is the tie-break, the smaller first),
/// or `None` when no pull is feasible.
fn best_pull(sessions: &[&Session]) -> Option<(f64, Pooled)> {
    let mut best: Option<(f64, Pooled)> = None;
    for &pull in &PULLS {
        let p = Pooled::of(sessions.iter().copied(), pull);
        if p.feasible() && best.is_none_or(|(_, b)| p.rms < b.rms - 1e-12) {
            best = Some((pull, p));
        }
    }
    best
}

/// The frozen evidence of `P5-PARAMS.md#wc-c2h`: per jitter, the pooled score of every pull, the best
/// feasible pull, and the out-of-fold score over the seeds (5 folds of two seeds: the pull is chosen on
/// four folds and scored on the fifth) against the incumbent.
fn fit_json(sessions: &[(usize, Session)]) -> serde_json::Value {
    use serde_json::json;
    let mut strata = vec![];
    for &jitter in &FIT_JITTERS {
        let of_jitter: Vec<&(usize, Session)> = sessions
            .iter()
            .filter(|(_, s)| (s.jitter - jitter).abs() < 1e-12)
            .collect();
        let all: Vec<&Session> = of_jitter.iter().map(|(_, s)| s).collect();
        let table: Vec<_> = PULLS
            .iter()
            .map(|&pull| {
                let p = Pooled::of(all.iter().copied(), pull);
                json!({"pull": pull, "rms_ms": p.rms * 1000.0, "backwards": p.backwards, "visible_jumps": p.jumps, "feasible": p.feasible()})
            })
            .collect();
        let (mut oof_sq, mut inc_sq, mut n) = (0.0, 0.0, 0usize);
        let mut chosen = vec![];
        for fold in 0..5 {
            let train: Vec<&Session> = of_jitter
                .iter()
                .filter(|(k, _)| k % 5 != fold)
                .map(|(_, s)| s)
                .collect();
            let test: Vec<&Session> = of_jitter
                .iter()
                .filter(|(k, _)| k % 5 == fold)
                .map(|(_, s)| s)
                .collect();
            let pull = best_pull(&train).map(|(p, _)| p);
            chosen.push(pull);
            let t = Pooled::of(test.iter().copied(), pull.unwrap_or(CLOCK_PULL));
            let inc = Pooled::of(test.iter().copied(), CLOCK_PULL);
            oof_sq += t.rms * t.rms * t.frames as f64;
            inc_sq += inc.rms * inc.rms * inc.frames as f64;
            n += t.frames;
        }
        let best = best_pull(&all);
        strata.push(json!({
            "jitter_ms": jitter * 1000.0,
            "sessions": all.len(),
            "pulls": table,
            "best_feasible": best.map(|(p, b)| json!({"pull": p, "rms_ms": b.rms * 1000.0})),
            "incumbent": {"pull": CLOCK_PULL, "feasible": Pooled::of(all.iter().copied(), CLOCK_PULL).feasible()},
            "fold_choice": chosen,
            "oof_rms_ms": (oof_sq / n as f64).sqrt() * 1000.0,
            "incumbent_rms_ms": (inc_sq / n as f64).sqrt() * 1000.0,
        }));
    }
    json!({
        "kind": "scripted sessions, not a recording of the engine (no truth: clock control)",
        "frame_rates": FRAME_RATES,
        "jitters_ms": FIT_JITTERS.iter().map(|j| j * 1000.0).collect::<Vec<_>>(),
        "seeds": SEEDS,
        "script": "play 8 s, seek, play 6 s, pause 3 s, play 5 s, seek, pause 1 s, play 6 s",
        "constraints": "no frame runs backwards; no frame jumps out of +45 ms / -125 ms (BT.1359-1)",
        "incumbent": CLOCK_PULL,
        "strata": strata,
    })
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, path] if cmd == "record" => fs::write(path, to_text(&record()))?,
        [cmd, path] if cmd == "fit" => {
            print!("{}", fit(&from_text(&fs::read_to_string(path)?)?));
        }
        [cmd, flag, path] if cmd == "fit" && flag == "--json" => {
            fs::write(
                path,
                serde_json::to_string_pretty(&fit_json(&fit_sessions()))? + "\n",
            )?;
        }
        _ => bail!(
            "usage: clock_record record FILE | clock_record fit FILE | clock_record fit --json FILE"
        ),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_without_jitter_follows_the_truth_closely() {
        let s = simulate("t", 60.0, 0.0, 1, &SCRIPT);
        let sc = score(&s, CLOCK_PULL);
        assert!(sc.frames > 1000);
        // The reports are exact, so the shown time lags by no more than the report step.
        assert!(sc.rms < 0.06, "rms {}", sc.rms);
        assert_eq!(sc.backwards, 0.0);
    }

    #[test]
    fn more_jitter_costs_error_and_the_text_round_trips() {
        let a = score(&simulate("a", 60.0, 0.0, 1, &SCRIPT), CLOCK_PULL);
        let b = score(&simulate("b", 60.0, 0.08, 1, &SCRIPT), CLOCK_PULL);
        assert!(b.rms >= a.rms);
        let sessions = vec![simulate("x", 30.0, 0.03, 7, &SCRIPT)];
        let back = from_text(&to_text(&sessions)).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(score(&back[0], 0.1).frames, score(&sessions[0], 0.1).frames);
    }

    #[test]
    fn a_seek_is_a_discontinuity_and_is_not_scored() {
        let s = simulate("t", 60.0, 0.0, 1, &SCRIPT);
        assert!(s.frames.iter().any(|f| f.disc));
        assert!(from_text("F 1 2 1 0\n").is_err(), "a frame needs a session");
    }

    /// The `CLOCK_PULL` here is the one `SongClock::tick` of the player runs: over a whole session the
    /// two clocks show the same bits.
    #[test]
    fn the_pull_here_is_the_players() {
        let s = simulate("t", 30.0, 0.03, 5, &SCRIPT);
        let (mut mine, mut theirs) = (Clock::default(), SongClock::default());
        let base = mine.base;
        let mut reports = s.reports.iter().peekable();
        let (mut position, mut at, mut heard) = (0.0, 0.0, false);
        for f in &s.frames {
            while let Some(r) = reports.next_if(|r| r.arrival <= f.t) {
                position = r.position;
                at = r.arrival;
                heard = true;
            }
            if !heard {
                continue;
            }
            let a = mine.tick(f.t, position, at, f.playing, CLOCK_PULL);
            let playback = Playback {
                position: Duration::from_secs_f64(position),
                playing: f.playing,
                at: Some(base + Duration::from_secs_f64(at)),
                ..Playback::default()
            };
            let b = theirs.tick(&playback, base + Duration::from_secs_f64(f.t));
            assert_eq!(a.to_bits(), b.to_bits(), "frame at {}", f.t);
        }
    }

    #[test]
    fn the_fit_json_has_a_stratum_per_jitter_and_no_jitter_is_exact() {
        let sessions: Vec<(usize, Session)> = fit_sessions()
            .into_iter()
            .filter(|(seed, s)| *seed < 5 && s.fps == 60.0)
            .collect();
        let v = fit_json(&sessions);
        let strata = v["strata"].as_array().unwrap();
        assert_eq!(strata.len(), FIT_JITTERS.len());
        // With exact reports every pull is right about the position (a pull of 0 free-runs, and a free
        // run of an exact clock is exact): the best error is under a hundredth of a millisecond.
        let best = &strata[0]["best_feasible"];
        assert!(best["rms_ms"].as_f64().unwrap() < 0.01, "{best}");
        // Every row says whether it keeps the constraints.
        assert!(
            strata[3]["pulls"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["feasible"].is_boolean())
        );
        assert_eq!(v["incumbent"], CLOCK_PULL);
    }

    #[test]
    fn fit_prints_a_row_per_pull() {
        let out = fit(&[simulate("t", 60.0, 0.03, 3, &SCRIPT)]);
        assert_eq!(out.lines().count(), 43);
        assert!(out.contains("best (no backwards frame, no visible jump)"));
    }
}
