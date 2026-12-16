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
//! The law below is a copy of `SongClock::tick` (`visualizer/src/chart.rs`) in plain seconds, since
//! the clock is not part of the crate's public interface; the constants are those of `chart.rs`.

use std::env;
use std::fmt::Write as _;
use std::fs;

use anyhow::{Context, Result, bail};

/// `SEEK_THRESHOLD` of `chart.rs`.
const SEEK_THRESHOLD: f64 = 0.3;
/// `CLOCK_PULL` of `chart.rs`.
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

/// The display clock, `SongClock::tick` of `chart.rs` with `pull` for `CLOCK_PULL`.
#[derive(Default)]
struct Clock {
    shown: Option<f64>,
    last: Option<f64>,
    was_playing: bool,
}

impl Clock {
    fn tick(&mut self, now: f64, position: f64, at: f64, playing: bool, pull: f64) -> f64 {
        let mut reported = position;
        if playing {
            reported += (now - at).max(0.0);
        }
        let shown = match (self.shown, self.last) {
            (Some(shown), Some(last))
                if playing
                    && self.was_playing
                    && (now - last).max(0.0) <= SEEK_THRESHOLD
                    && (reported - shown).abs() <= SEEK_THRESHOLD =>
            {
                let step = (now - last).max(0.0);
                let ahead = shown + step;
                ahead + (reported - ahead) * (1.0 - (1.0 - pull).powf(60.0 * step))
            }
            _ => reported,
        };
        self.shown = Some(shown);
        self.last = Some(now);
        self.was_playing = playing;
        shown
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
        // The constraint: the shown time never runs backwards while it plays.
        if share(back) == 0.0 && rms < best.0 {
            best = (rms, pull);
        }
    }
    let _ = writeln!(
        out,
        "best (no backwards frame): pull {:.3}, rms {:.3} ms; chart.rs has {CLOCK_PULL}",
        best.1,
        best.0 * 1000.0
    );
    out
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, path] if cmd == "record" => fs::write(path, to_text(&record()))?,
        [cmd, path] if cmd == "fit" => {
            print!("{}", fit(&from_text(&fs::read_to_string(path)?)?));
        }
        _ => bail!("usage: clock_record record FILE | clock_record fit FILE"),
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

    #[test]
    fn fit_prints_a_row_per_pull() {
        let out = fit(&[simulate("t", 60.0, 0.03, 3, &SCRIPT)]);
        assert_eq!(out.lines().count(), 43);
        assert!(out.contains("best (no backwards frame)"));
    }
}
