//! Auto Mode: the visualizer changes the scene by itself, at the start of a section of the song's
//! chart, by a dissolve. It is off until the user turns it on, a hand on the scene takes it off
//! for the song, and it needs a chart.
//!
//! Two parts, both pure (no clock of their own, no I/O), so that the same chart, seed, pool and
//! device tier always give the same switches:
//!
//! - [`plan`] decides, for a song, which scene each section start switches to, if any. A section
//!   start switches when the scene on screen does not suit the section (its tier or its drums:
//!   `[auto]` of the scene's manifest) or when the section lifts the energy (the cue's own
//!   [`crate::chart::lifts`]); a label keeps the scene it got, so every chorus has the same one.
//! - [`AutoState`] runs the plan: once a frame, before the engine steps, it reads the song time
//!   and says what to do ([`AutoAction`]): build the next scene ahead, or switch to it.
//!
//! The only criterion is the song time passing a switch's time. The section-start signal of the
//! frame is not read: it is the frame before's (the signals are made inside the engine's step),
//! never fires for the first section, and a cue within [`crate::CUE_GAP`] of another is dropped.
//! Two switches are at least `gap` seconds of shown time apart (`auto.switch` of `runtime.toml`),
//! across songs too, so the dissolves cannot flash faster than 1 / `gap` Hz.

use std::collections::BTreeMap;

use crate::bind::{AutoBinds, DirectorBinds};
use crate::chart::{Chart, DRUMLESS_BELOW};
use crate::presets::Location;
use crate::scene::{AutoFit, DeviceTier, song_seed, suits};
use crate::transition::Transition;

/// A section of the song as Auto Mode reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct AutoSection {
    /// Song seconds.
    pub start: f32,
    pub end: f32,
    pub label: String,
    /// How lively it is: 0 quiet, 1 normal, 2 high (`director.cadence`'s tiers).
    pub tier: usize,
    /// Whether the chart's drum weight at its middle is not under [`DRUMLESS_BELOW`].
    pub drums: bool,
    /// Whether its energy lifts over the section before it (see [`Chart::section_lifts`]).
    pub lift: bool,
}

/// The sections of `chart` for the planner: the chart's sections zipped with the song's levels
/// the way `plan.rs` does, the tier of each by the director's cadence.
pub fn sections_of(chart: &Chart, director: &DirectorBinds) -> Vec<AutoSection> {
    let levels: Vec<f32> = chart
        .at(0.0)
        .song
        .map_or_else(Vec::new, |song| song.iter().map(|s| s.level).collect());
    chart
        .sections()
        .into_iter()
        .zip(&levels)
        .zip(chart.section_lifts())
        .map(|((section, &level), lift)| AutoSection {
            start: section.start as f32,
            end: section.end as f32,
            label: section.label,
            tier: director.tier_at(level),
            drums: chart.drum_at((section.start + section.end) / 2.0) >= DRUMLESS_BELOW,
            lift,
        })
        .collect()
}

/// A scene Auto Mode may pick, and how it fits.
#[derive(Clone, Debug, PartialEq)]
pub struct AutoScene {
    pub location: Location,
    pub fit: AutoFit,
}

impl AutoScene {
    /// Whether the scene suits `section`: its tier and its drums.
    fn fits(&self, section: &AutoSection) -> bool {
        suits(&self.fit.tiers, section.tier) && self.fit.drums.suits(section.drums)
    }

    /// Whether a device of tier `device` may run the scene.
    fn runs_on(&self, device: DeviceTier) -> bool {
        self.fit.min_device <= device
    }
}

/// A switch the plan makes: at song time `at` (the start of a section) to scene `to`.
#[derive(Clone, Debug, PartialEq)]
pub struct AutoSwitch {
    pub at: f32,
    pub to: Location,
    /// The label of the section it lands in.
    pub label: String,
}

/// What [`plan`] reads.
#[derive(Clone, Copy, Debug)]
pub struct PlanInput<'a> {
    pub sections: &'a [AutoSection],
    /// The scenes it may pick, already filtered by device tier, in the order of the scene list.
    pub pool: &'a [AutoScene],
    /// The least song seconds between two switches.
    pub gap: f32,
    /// The song's seed (see [`song_seed`]).
    pub seed: u32,
    /// The scene on screen.
    pub current: &'a Location,
    /// The song time the plan starts at.
    pub from: f32,
    /// Whether the section `from` is in may switch at `from` itself. Only the first plan of a
    /// song says yes (a chart that arrives late is in the middle of a section); every plan made
    /// later (a skipped switch, a seek, a change of pool or tier) starts at the next section
    /// start, so it never cuts in the middle of a section and never plans the frame it is made.
    pub include_current: bool,
    /// No switch before this song time (the cooldown, in song seconds).
    pub earliest_at: f32,
    /// The song time of the last switch of this song, `f32::NEG_INFINITY` for none.
    pub last: f32,
    /// What labels have picked in this song so far.
    pub memo: &'a BTreeMap<String, Location>,
}

/// The switches of the rest of a song, by time.
///
/// A section start switches if the scene on screen does not suit the section, or the section
/// lifts. The scene is the label's if it has one and it still suits (and is not on screen); else
/// the first time a label is met, a pick of the scenes that suit, made by the seed and the label.
/// The label's scene being the one on screen keeps it, unless it does not suit. With no scene to
/// switch to (an empty pool, or the one scene being on screen) the scene stays.
pub fn plan(input: &PlanInput) -> Vec<AutoSwitch> {
    let sections = input.sections;
    let mut out = Vec::new();
    if sections.is_empty() {
        return out;
    }
    let i0 = sections
        .partition_point(|s| s.start <= input.from)
        .saturating_sub(1);
    let mut memo = input.memo.clone();
    let mut current = input.current.clone();
    let mut last = input.last;
    if !input.include_current {
        memo.entry(sections[i0].label.clone())
            .or_insert_with(|| current.clone());
    }
    let first = if input.include_current { i0 } else { i0 + 1 };
    for (i, section) in sections.iter().enumerate().skip(first) {
        let at = if i == i0 {
            section.start.max(input.from)
        } else {
            section.start
        };
        let must = !input
            .pool
            .iter()
            .any(|scene| scene.location == current && scene.fits(section));
        if !(must || section.lift) || at < input.earliest_at || at - last < input.gap {
            memo.entry(section.label.clone())
                .or_insert_with(|| current.clone());
            continue;
        }
        let candidates: Vec<&Location> = input
            .pool
            .iter()
            .filter(|scene| scene.fits(section) && scene.location != current)
            .map(|scene| &scene.location)
            .collect();
        let to = match memo.get(&section.label) {
            Some(known) if candidates.contains(&known) => Some(known.clone()),
            Some(known) if *known == current && !must => None,
            _ if candidates.is_empty() => None,
            _ => {
                let pick = song_seed(&format!("{:08x}/{}", input.seed, section.label));
                Some(candidates[pick as usize % candidates.len()].clone())
            }
        };
        match to {
            Some(to) => {
                memo.insert(section.label.clone(), to.clone());
                out.push(AutoSwitch {
                    at,
                    to: to.clone(),
                    label: section.label.clone(),
                });
                current = to;
                last = at;
            }
            None => {
                memo.entry(section.label.clone())
                    .or_insert_with(|| current.clone());
            }
        }
    }
    out
}

/// What the executor is told in a frame, ahead of the engine's step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoInput {
    /// Whether the user has Auto Mode on.
    pub enabled: bool,
    /// The engine's time in seconds, frozen while paused.
    pub visual_time: f64,
    /// The chart follower's song time of this frame (`ChartFollower::song_time`).
    pub song_time: f64,
    /// Which song is playing (`Playback::generation`).
    pub generation: u64,
    /// Whether the song time jumped this frame: a seek, not a pause or a late frame.
    pub sought: bool,
    pub has_chart: bool,
    /// Whether the music is silent (the chart's silent span).
    pub silent: bool,
    pub playing: bool,
    pub hidden: bool,
    /// The version of the list of scenes; it changes when the user changes the scenes.
    pub pool_version: u64,
    pub device_tier: DeviceTier,
}

/// What the executor reads of the song and the scenes in a frame.
#[derive(Clone, Copy, Debug)]
pub struct AutoWorld<'a> {
    pub sections: &'a [AutoSection],
    /// Every scene Auto Mode may use, with its fit: the executor takes out those the device
    /// tier cannot run.
    pub pool: &'a [AutoScene],
    pub current: &'a Location,
    pub seed: u32,
}

/// A scene built ahead, by the background job `job` of song `generation`, for `target`. The
/// result is used only while [`AutoState::token_holds`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrebuildToken {
    pub generation: u64,
    pub job: u64,
    pub target: Location,
}

/// What the worker does in a frame.
#[derive(Clone, Debug, PartialEq)]
pub enum AutoAction {
    /// Start building `token.target` in the background, in the lead before a switch (not on the
    /// weakest device tier, and not while the switch could not be made: paused, hidden, silent).
    Prebuild(PrebuildToken),
    /// Change the scene to `to` with `transition` (always a dissolve), by the scene the token
    /// names if it was built in time and the token holds; else build it now.
    Switch {
        to: Location,
        transition: Transition,
        token: Option<PrebuildToken>,
    },
}

/// What the app shows of Auto Mode.
#[derive(Clone, Debug, PartialEq)]
pub struct AutoStatus {
    pub enabled: bool,
    /// Whether a hand on the scene took it off for this song.
    pub held: bool,
    /// The next scene and the song time it comes at.
    pub next: Option<(Location, f32)>,
}

/// The executor: the plan of the song that plays and where it has got to.
#[derive(Clone, Debug)]
pub struct AutoState {
    gap: f32,
    lead: f32,
    on: bool,
    held: bool,
    generation: Option<u64>,
    /// Whether the first plan of the song may switch in the section it is made in.
    fresh: bool,
    plan: Option<Vec<AutoSwitch>>,
    next: usize,
    memo: BTreeMap<String, Location>,
    /// The shown time of the last switch, kept across songs.
    visual_last: Option<f64>,
    last_song: f32,
    pool_version: u64,
    device_tier: Option<DeviceTier>,
    job: u64,
    prebuilt: Option<PrebuildToken>,
    live_job: Option<u64>,
    replans: u32,
}

impl AutoState {
    pub fn new(binds: AutoBinds) -> Self {
        Self {
            gap: binds.gap(),
            lead: binds.lead(),
            on: false,
            held: false,
            generation: None,
            fresh: false,
            plan: None,
            next: 0,
            memo: BTreeMap::new(),
            visual_last: None,
            last_song: f32::NEG_INFINITY,
            pool_version: 0,
            device_tier: None,
            job: 0,
            prebuilt: None,
            live_job: None,
            replans: 0,
        }
    }

    /// Starts with Auto Mode already on, as the user left it, so that a hand on the scene before
    /// the first frame of the worker holds it.
    pub fn start_on(&mut self, on: bool) {
        self.on = on;
    }

    /// Takes the cooldown and the lead of new bindings (a hot edit of `runtime.toml`).
    pub fn set_binds(&mut self, binds: AutoBinds) {
        self.gap = binds.gap();
        self.lead = binds.lead();
    }

    /// How many times the plan was made again (the first plan counts), for the tests.
    #[cfg(test)]
    pub fn plans_made(&self) -> u32 {
        self.replans
    }

    /// What to do in this frame. Call it after the chart follower ticked and before the engine
    /// steps.
    pub fn tick(&mut self, input: &AutoInput, world: &AutoWorld) -> Vec<AutoAction> {
        let mut actions = Vec::new();
        if !input.enabled {
            self.turn_off();
            // The song is followed while Auto Mode is off, so that turning it on in the middle
            // of a song is not a song that begins.
            self.generation = Some(input.generation);
            return actions;
        }
        if !self.on {
            // Turning it on in the middle of a song never changes the scene on screen at once:
            // the plan starts at the next section start. At the first frame of the worker the
            // song is new to it (see below).
            self.on = true;
            self.clear_song();
            self.sync(input);
        }
        if self.generation != Some(input.generation) {
            // A new song: its own plan and labels. The shown time of the last switch stays, so
            // that songs changed quickly do not change the scene each. A hand on the scene
            // before the very first frame of the worker (`start_on`) holds that first song.
            if self.generation.is_some() {
                self.held = false;
            }
            self.generation = Some(input.generation);
            self.fresh = true;
            self.clear_song();
        }
        if self.held {
            return actions;
        }
        if !input.has_chart || world.sections.is_empty() {
            self.plan = None;
            self.invalidate();
            return actions;
        }
        let wait = self.wait(input.visual_time);
        let earliest = (input.song_time + wait) as f32;
        if input.sought {
            self.visual_last = Some(input.visual_time);
            self.last_song = f32::NEG_INFINITY;
            self.fresh = false;
            self.sync(input);
            let after = (input.song_time + f64::from(self.gap)) as f32;
            self.replan(input, world, false, after);
            return actions;
        }
        if (self.pool_version, self.device_tier) != (input.pool_version, Some(input.device_tier)) {
            self.sync(input);
            if self.plan.is_some() {
                self.replan(input, world, false, earliest);
                return actions;
            }
        }
        if self.plan.is_none() {
            let include_current = std::mem::replace(&mut self.fresh, false);
            self.replan(input, world, include_current, earliest);
        }
        let plan = self.plan.as_ref().expect("planned above");
        let Some(next) = plan.get(self.next).cloned() else {
            return actions;
        };
        // A switch the song time has passed by a whole section (a hidden window, a jump the
        // follower did not flag as a seek) is stale: it never cuts in the middle of a section.
        if world
            .sections
            .iter()
            .any(|s| s.start > next.at && f64::from(s.start) <= input.song_time)
        {
            self.replan(input, world, false, earliest);
            return actions;
        }
        let ahead = f64::from(next.at) - input.song_time;
        if input.device_tier != DeviceTier::T0
            && self.prebuilt.is_none()
            && input.playing
            && !input.hidden
            && !input.silent
            && (0.0..=f64::from(self.lead)).contains(&ahead)
            && wait <= ahead
        {
            self.job += 1;
            let token = PrebuildToken {
                generation: input.generation,
                job: self.job,
                target: next.to.clone(),
            };
            self.prebuilt = Some(token.clone());
            self.live_job = Some(token.job);
            actions.push(AutoAction::Prebuild(token));
        }
        if input.song_time >= f64::from(next.at) {
            let ready = wait == 0.0 && input.playing && !input.hidden && !input.silent;
            if ready {
                let token = self.prebuilt.take().filter(|t| t.target == next.to);
                actions.push(AutoAction::Switch {
                    to: next.to.clone(),
                    transition: Transition::Dissolve,
                    token,
                });
                self.visual_last = Some(input.visual_time);
                self.last_song = input.song_time as f32;
                self.live_job = None;
                self.next += 1;
                self.memo.insert(next.label, next.to);
            } else {
                // Due, but not now: that switch is dropped and the plan is made again from the
                // next section start on, with the cooldown that is left. Never the one at this
                // very time, so it cannot be planned again and again.
                self.replan(input, world, false, earliest);
            }
        }
        actions
    }

    /// A hand on the scene (a load, next, previous, random): Auto Mode does nothing for the rest
    /// of the song. A song that follows starts it again.
    pub fn hold(&mut self) {
        if self.on {
            self.held = true;
            self.invalidate();
        }
    }

    /// What the app shows.
    pub fn status(&self) -> AutoStatus {
        AutoStatus {
            enabled: self.on,
            held: self.held,
            next: self
                .plan
                .as_ref()
                .filter(|_| !self.held)
                .and_then(|plan| plan.get(self.next))
                .map(|switch| (switch.to.clone(), switch.at)),
        }
    }

    /// Whether a scene built ahead for `token` may be put on screen: it is of the song that plays
    /// and of the last job, its target is still in the pool and runs on the device, and Auto Mode
    /// is on and not held.
    pub fn token_holds(
        &self,
        token: &PrebuildToken,
        pool: &[AutoScene],
        device_tier: DeviceTier,
    ) -> bool {
        self.on
            && !self.held
            && self.generation == Some(token.generation)
            && self.live_job == Some(token.job)
            && pool
                .iter()
                .any(|scene| scene.location == token.target && scene.runs_on(device_tier))
    }

    fn turn_off(&mut self) {
        self.on = false;
        self.held = false;
        self.fresh = false;
        self.clear_song();
    }

    /// Forget the plan and everything the song picked.
    fn clear_song(&mut self) {
        self.plan = None;
        self.next = 0;
        self.memo.clear();
        self.last_song = f32::NEG_INFINITY;
        self.invalidate();
    }

    /// A scene built ahead is no longer wanted.
    fn invalidate(&mut self) {
        self.prebuilt = None;
        self.live_job = None;
    }

    fn sync(&mut self, input: &AutoInput) {
        self.pool_version = input.pool_version;
        self.device_tier = Some(input.device_tier);
    }

    /// Shown seconds left of the cooldown.
    fn wait(&self, visual_time: f64) -> f64 {
        self.visual_last.map_or(0.0, |last| {
            (f64::from(self.gap) - (visual_time - last)).max(0.0)
        })
    }

    fn replan(
        &mut self,
        input: &AutoInput,
        world: &AutoWorld,
        include_current: bool,
        earliest_at: f32,
    ) {
        let pool: Vec<AutoScene> = world
            .pool
            .iter()
            .filter(|scene| scene.runs_on(input.device_tier))
            .cloned()
            .collect();
        let plan = plan(&PlanInput {
            sections: world.sections,
            pool: &pool,
            gap: self.gap,
            seed: world.seed,
            current: world.current,
            from: input.song_time as f32,
            include_current,
            earliest_at,
            last: self.last_song,
            memo: &self.memo,
        });
        self.plan = Some(plan);
        self.next = 0;
        self.replans += 1;
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bind::RuntimeBindings;
    use crate::test_songs::{drum_chart, drumless_chart};

    const GAP: f32 = 24.0;

    fn loc(name: &str) -> Location {
        Location::Builtin(name.to_string())
    }

    fn scene(name: &str, tiers: &[&str], drums: &str, min_device: &str) -> AutoScene {
        let fit: AutoFit = toml::from_str(&format!(
            "tiers = {tiers:?}\ndrums = {drums:?}\nmin_device = {min_device:?}"
        ))
        .unwrap();
        AutoScene {
            location: loc(name),
            fit,
        }
    }

    /// Four scenes of different fit: calm (quiet and normal), bright (normal and high, with
    /// drums), piano (any tier, no drums) and heavy (high, a device of tier 2 or more).
    fn pool() -> Vec<AutoScene> {
        vec![
            scene("Calm", &["quiet", "normal"], "any", "t0"),
            scene("Bright", &["normal", "high"], "with", "t0"),
            scene("Piano", &[], "without", "t0"),
            scene("Heavy", &["high"], "any", "t2"),
        ]
    }

    fn section(
        start: f32,
        end: f32,
        label: &str,
        tier: usize,
        drums: bool,
        lift: bool,
    ) -> AutoSection {
        AutoSection {
            start,
            end,
            label: label.to_string(),
            tier,
            drums,
            lift,
        }
    }

    /// A B A B, 30 s each: quiet, high (a lift), quiet, high (a lift); with drums.
    fn abab() -> Vec<AutoSection> {
        (0..4)
            .map(|i| {
                let (label, tier) = if i % 2 == 0 { ("A", 0) } else { ("B", 2) };
                section(
                    i as f32 * 30.0,
                    (i + 1) as f32 * 30.0,
                    label,
                    tier,
                    true,
                    i % 2 == 1,
                )
            })
            .collect()
    }

    /// 400 s of one quiet section: a long silence has no section starts.
    fn long_silence() -> Vec<AutoSection> {
        vec![section(0.0, 400.0, "A", 0, false, false)]
    }

    fn single() -> Vec<AutoSection> {
        vec![section(0.0, 60.0, "A", 1, true, false)]
    }

    /// Twenty sections of 5 s, tiers and lifts in turns.
    fn short_sections() -> Vec<AutoSection> {
        (0..20)
            .map(|i| {
                let label = ["A", "B", "C"][i % 3];
                section(
                    i as f32 * 5.0,
                    (i + 1) as f32 * 5.0,
                    label,
                    [0, 2, 1][i % 3],
                    i % 4 != 3,
                    i % 2 == 1,
                )
            })
            .collect()
    }

    /// Sections 3 s apart: closer than the 4 s a cue holds off another.
    fn near_sections() -> Vec<AutoSection> {
        (0..10)
            .map(|i| {
                let label = if i % 2 == 0 { "A" } else { "B" };
                section(
                    i as f32 * 3.0,
                    (i + 1) as f32 * 3.0,
                    label,
                    if i % 2 == 0 { 0 } else { 2 },
                    true,
                    i % 2 == 1,
                )
            })
            .collect()
    }

    /// A fixed-seed generator for timelines: no clock, no `rand`.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u32 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as u32
        }

        fn below(&mut self, n: u32) -> u32 {
            self.next() % n
        }
    }

    #[derive(Clone, Copy)]
    struct Flags {
        enabled: bool,
        playing: bool,
        hidden: bool,
        silent: bool,
        has_chart: bool,
        sought: bool,
    }

    impl Default for Flags {
        fn default() -> Self {
            Self {
                enabled: true,
                playing: true,
                hidden: false,
                silent: false,
                has_chart: true,
                sought: false,
            }
        }
    }

    struct Logged {
        visual: f64,
        song: f64,
        action: AutoAction,
    }

    /// The worker's loop, as far as Auto Mode is concerned.
    struct Sim {
        auto: AutoState,
        sections: Vec<AutoSection>,
        pool: Vec<AutoScene>,
        current: Location,
        seed: u32,
        visual: f64,
        song: f64,
        generation: u64,
        pool_version: u64,
        device: DeviceTier,
        log: Vec<Logged>,
    }

    impl Sim {
        fn new(sections: Vec<AutoSection>, current: &str) -> Self {
            Self {
                auto: AutoState::new(RuntimeBindings::embedded().auto),
                sections,
                pool: pool(),
                current: loc(current),
                seed: 7,
                visual: 0.0,
                song: 0.0,
                generation: 1,
                pool_version: 1,
                device: DeviceTier::T3,
                log: Vec::new(),
            }
        }

        fn frame(&mut self, dt: f64, flags: Flags) -> Vec<AutoAction> {
            if flags.playing {
                self.visual += dt;
                self.song += dt;
            }
            let input = AutoInput {
                enabled: flags.enabled,
                visual_time: self.visual,
                song_time: self.song,
                generation: self.generation,
                sought: flags.sought,
                has_chart: flags.has_chart,
                silent: flags.silent,
                playing: flags.playing,
                hidden: flags.hidden,
                pool_version: self.pool_version,
                device_tier: self.device,
            };
            let world = AutoWorld {
                sections: &self.sections,
                pool: &self.pool,
                current: &self.current,
                seed: self.seed,
            };
            let actions = self.auto.tick(&input, &world);
            for action in &actions {
                if let AutoAction::Switch { to, .. } = action {
                    self.current = to.clone();
                }
                self.log.push(Logged {
                    visual: self.visual,
                    song: self.song,
                    action: action.clone(),
                });
            }
            actions
        }

        /// Frames of `dt` until the song time reaches `until`.
        fn run(&mut self, dt: f64, until: f64, flags: Flags) {
            while self.song < until {
                self.frame(dt, flags);
            }
        }

        fn seek(&mut self, to: f64) {
            self.song = to;
            self.frame(
                0.0,
                Flags {
                    sought: true,
                    ..Flags::default()
                },
            );
        }

        fn next_song(&mut self, sections: Vec<AutoSection>) {
            self.generation += 1;
            self.song = 0.0;
            self.sections = sections;
        }

        fn switches(&self) -> Vec<&Logged> {
            self.log
                .iter()
                .filter(|l| matches!(l.action, AutoAction::Switch { .. }))
                .collect()
        }

        fn targets(&self) -> Vec<Location> {
            self.switches()
                .iter()
                .map(|l| match &l.action {
                    AutoAction::Switch { to, .. } => to.clone(),
                    AutoAction::Prebuild(_) => unreachable!(),
                })
                .collect()
        }
    }

    fn input_of(
        sections: &[AutoSection],
        pool: &[AutoScene],
        current: &Location,
    ) -> Vec<AutoSwitch> {
        let memo = BTreeMap::new();
        plan(&PlanInput {
            sections,
            pool,
            gap: GAP,
            seed: 7,
            current,
            from: 0.0,
            include_current: true,
            earliest_at: 0.0,
            last: f32::NEG_INFINITY,
            memo: &memo,
        })
    }

    fn section_at(sections: &[AutoSection], t: f64) -> &AutoSection {
        let i = sections
            .partition_point(|s| f64::from(s.start) <= t)
            .saturating_sub(1);
        &sections[i]
    }

    fn fits(pool: &[AutoScene], to: &Location, section: &AutoSection) -> bool {
        pool.iter().any(|s| &s.location == to && s.fits(section))
    }

    #[test]
    fn the_fixture_charts_make_the_sections_the_planner_reads() {
        let director = RuntimeBindings::embedded().director.clone();
        let drums = sections_of(&drum_chart(), &director);
        assert_eq!(drums.len(), 4);
        assert_eq!(
            drums.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(),
            ["A", "B", "A", "B"]
        );
        assert_eq!(
            drums.iter().map(|s| s.lift).collect::<Vec<_>>(),
            [false, true, false, true]
        );
        assert!(drums.iter().all(|s| s.drums));
        assert!(drums[0].tier < drums[3].tier);
        assert_eq!(drums[1].start, 22.5);
        assert!(
            sections_of(&drumless_chart(), &director)
                .iter()
                .all(|s| !s.drums)
        );
    }

    #[test]
    fn a1_the_same_input_gives_the_same_actions() {
        let run = || {
            let mut sim = Sim::new(abab(), "Calm");
            sim.run(0.0625, 120.0, Flags::default());
            sim.log
                .into_iter()
                .map(|l| (l.visual.to_bits(), l.action))
                .collect::<Vec<_>>()
        };
        let (a, b) = (run(), run());
        assert!(!a.is_empty());
        assert_eq!(a, b);
    }

    /// A timeline of pauses, hides, silences, seeks and song changes from a fixed seed.
    fn random_timeline(seed: u64, sections: &[Vec<AutoSection>]) -> Sim {
        let mut rng = Lcg(seed);
        let mut sim = Sim::new(sections[0].clone(), "Calm");
        for _ in 0..4000 {
            let flags = Flags {
                playing: rng.below(10) != 0,
                hidden: rng.below(12) == 0,
                silent: rng.below(15) == 0,
                ..Flags::default()
            };
            match rng.below(400) {
                0 => {
                    let to = f64::from(rng.below(100));
                    sim.seek(to);
                }
                1 => sim.next_song(sections[rng.below(sections.len() as u32) as usize].clone()),
                2 => sim.pool_version += 1,
                _ => {
                    sim.frame(0.25, flags);
                }
            }
        }
        sim
    }

    #[test]
    fn a2_two_switches_are_at_least_the_gap_apart_in_shown_time() {
        let songs = [abab(), short_sections(), near_sections(), single()];
        for seed in 1..=20 {
            let sim = random_timeline(seed, &songs);
            let switches = sim.switches();
            for pair in switches.windows(2) {
                assert!(
                    pair[1].visual - pair[0].visual >= f64::from(GAP) - 1e-9,
                    "seed {seed}: {} then {}",
                    pair[0].visual,
                    pair[1].visual
                );
            }
        }
        // The timelines do switch: the claim is not an empty one.
        assert!((1..=20).any(|seed| random_timeline(seed, &songs).switches().len() > 1));
    }

    #[test]
    fn a3_a_switch_goes_to_a_scene_that_suits_the_section_and_a_must_to_one_that_did_not() {
        let mut sim = Sim::new(abab(), "Piano");
        // Piano suits no drums only: the A section has drums, so the first switch is forced.
        let before = sim.current.clone();
        sim.run(0.0625, 120.0, Flags::default());
        let switches = sim.switches();
        assert!(!switches.is_empty());
        let mut previous = before;
        for logged in &switches {
            let AutoAction::Switch { to, .. } = &logged.action else {
                unreachable!()
            };
            let section = section_at(&sim.sections, logged.song);
            assert!(
                fits(&sim.pool, to, section),
                "{to} does not suit {section:?}"
            );
            if !section.lift {
                assert!(
                    !fits(&sim.pool, &previous, section),
                    "an unforced switch without a lift"
                );
            }
            previous = to.clone();
        }
    }

    #[test]
    fn a4_a_label_keeps_its_scene_in_a_song() {
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(0.0625, 120.0, Flags::default());
        let mut by_label: BTreeMap<String, Location> = BTreeMap::new();
        for logged in sim.switches() {
            let AutoAction::Switch { to, .. } = &logged.action else {
                unreachable!()
            };
            let label = section_at(&sim.sections, logged.song).label.clone();
            assert_eq!(by_label.entry(label).or_insert_with(|| to.clone()), to);
        }
        // Even over a plan made again in the middle of the song (a change of the pool).
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(0.0625, 40.0, Flags::default());
        sim.pool_version += 1;
        sim.run(0.0625, 120.0, Flags::default());
        let mut by_label: BTreeMap<String, Location> = BTreeMap::new();
        for logged in sim.switches() {
            let AutoAction::Switch { to, .. } = &logged.action else {
                unreachable!()
            };
            let label = section_at(&sim.sections, logged.song).label.clone();
            assert_eq!(by_label.entry(label).or_insert_with(|| to.clone()), to);
        }
    }

    #[test]
    fn a5_nothing_switches_while_the_music_is_silent() {
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(
            0.0625,
            120.0,
            Flags {
                silent: true,
                ..Flags::default()
            },
        );
        assert!(sim.switches().is_empty());
        let mut sim = Sim::new(long_silence(), "Bright");
        sim.run(
            0.25,
            400.0,
            Flags {
                silent: true,
                ..Flags::default()
            },
        );
        assert!(sim.log.is_empty());
    }

    #[test]
    fn a6_songs_changed_quickly_switch_the_scene_at_most_every_gap() {
        let mut sim = Sim::new(abab(), "Piano");
        for _ in 0..10 {
            sim.run(0.0625, 3.0, Flags::default());
            sim.next_song(abab());
        }
        assert!(sim.switches().len() <= (30.0 / GAP).ceil() as usize);
        // The cooldown held across songs; it was not the plan alone that kept it to that.
        assert!(!sim.switches().is_empty());
    }

    #[test]
    fn a7_a_seek_does_not_switch_and_the_gap_holds_either_way() {
        for to in [10.0, 100.0] {
            let mut sim = Sim::new(abab(), "Piano");
            sim.run(0.0625, 50.0, Flags::default());
            let before = sim.log.len();
            let switches_before = sim.switches().len();
            sim.seek(to);
            assert_eq!(sim.log.len(), before, "a switch in the frame of the seek");
            sim.run(0.0625, 120.0, Flags::default());
            for pair in sim.switches().windows(2) {
                assert!(pair[1].visual - pair[0].visual >= f64::from(GAP) - 1e-9);
            }
            // The cooldown ran from the seek: a switch after it is a gap past the one before.
            let all = sim.switches();
            if to > 90.0 {
                // The last section: nothing is left to switch at.
                assert_eq!(all.len(), switches_before);
                continue;
            }
            assert!(
                all.len() > switches_before,
                "no switch after the seek to {to}"
            );
            assert!(
                all[switches_before].visual - all[switches_before - 1].visual
                    >= f64::from(GAP) - 1e-9
            );
        }
    }

    #[test]
    fn a8_every_switch_is_a_dissolve() {
        let songs = [abab(), short_sections(), near_sections()];
        for seed in 1..=5 {
            for logged in random_timeline(seed, &songs).log {
                if let AutoAction::Switch { transition, .. } = logged.action {
                    assert_eq!(transition, Transition::Dissolve);
                }
            }
        }
    }

    #[test]
    fn a9_a_scene_the_device_cannot_run_is_never_picked_and_a_drop_does_not_cut() {
        for device in [DeviceTier::T0, DeviceTier::T1, DeviceTier::T2] {
            let mut sim = Sim::new(abab(), "Calm");
            sim.device = device;
            sim.run(0.0625, 120.0, Flags::default());
            for target in sim.targets() {
                let scene = sim.pool.iter().find(|s| s.location == target).unwrap();
                assert!(scene.runs_on(device), "{target} on {device:?}");
            }
        }
        // On the best tier, Heavy is in the pool; a drop to T0 while it is on screen does not cut.
        let high_then_quiet = vec![
            section(0.0, 30.0, "B", 2, true, false),
            section(30.0, 60.0, "A", 0, true, false),
        ];
        let mut sim = Sim::new(high_then_quiet, "Heavy");
        sim.run(0.0625, 10.0, Flags::default());
        sim.device = DeviceTier::T0;
        let before = sim.log.len();
        sim.frame(0.0625, Flags::default());
        assert_eq!(sim.log.len(), before);
        assert_eq!(sim.current, loc("Heavy"));
        // Only the next section start moves it, to a scene that runs on T0.
        sim.run(0.0625, 120.0, Flags::default());
        let first = sim.switches()[0];
        assert!(first.song >= 30.0);
        let AutoAction::Switch { to, .. } = &first.action else {
            unreachable!()
        };
        assert_ne!(to, &loc("Heavy"));
    }

    #[test]
    fn a10_a_hand_on_the_scene_stops_it_for_the_song_and_off_stops_everything() {
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(0.0625, 5.0, Flags::default());
        sim.auto.hold();
        let held_at = sim.log.len();
        assert!(sim.auto.status().held);
        sim.run(0.0625, 120.0, Flags::default());
        assert_eq!(sim.log.len(), held_at, "a switch or a prebuild while held");
        // The next song starts it again.
        sim.next_song(abab());
        sim.run(0.0625, 60.0, Flags::default());
        assert!(sim.log.len() > held_at);
        assert!(!sim.auto.status().held);
        // Off: no output at all, and the status says so.
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(
            0.0625,
            120.0,
            Flags {
                enabled: false,
                ..Flags::default()
            },
        );
        assert!(sim.log.is_empty());
        assert!(!sim.auto.status().enabled);
        // Off in the middle drops the plan.
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(0.0625, 10.0, Flags::default());
        sim.frame(
            0.0625,
            Flags {
                enabled: false,
                ..Flags::default()
            },
        );
        assert_eq!(sim.auto.status().next, None);
    }

    #[test]
    fn a11_without_a_chart_nothing_switches() {
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(
            0.0625,
            120.0,
            Flags {
                has_chart: false,
                ..Flags::default()
            },
        );
        assert!(sim.log.is_empty());
        assert_eq!(sim.auto.status().next, None);
    }

    #[test]
    fn a12_each_switch_has_one_prebuild_before_it_with_its_token_within_the_lead() {
        let lead = f64::from(RuntimeBindings::embedded().auto.lead());
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(0.0625, 120.0, Flags::default());
        let switches = sim.switches();
        assert!(switches.len() >= 2);
        for logged in &switches {
            let AutoAction::Switch { to, token, .. } = &logged.action else {
                unreachable!()
            };
            let token = token
                .as_ref()
                .expect("a switch built ahead carries its token");
            assert_eq!(&token.target, to);
            let builds: Vec<&Logged> = sim
                .log
                .iter()
                .filter(|l| matches!(&l.action, AutoAction::Prebuild(t) if t == token))
                .collect();
            assert_eq!(builds.len(), 1);
            assert!(builds[0].song <= logged.song && logged.song - builds[0].song <= lead + 0.07);
        }
        // Prebuilds are not left over for switches that did not happen.
        let prebuilds = sim.log.len() - switches.len();
        assert_eq!(prebuilds, switches.len());
        // The weakest tier builds nothing ahead.
        let mut weak = Sim::new(abab(), "Piano");
        weak.device = DeviceTier::T0;
        weak.run(0.0625, 120.0, Flags::default());
        assert!(!weak.switches().is_empty());
        assert!(
            weak.log
                .iter()
                .all(|l| matches!(&l.action, AutoAction::Switch { token: None, .. }))
        );
    }

    #[test]
    fn a21_a_switch_due_in_a_hidden_window_is_planned_again_and_never_fires_in_a_section() {
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(0.0625, 20.0, Flags::default());
        let before = sim.switches().len();
        let hidden = Flags {
            hidden: true,
            ..Flags::default()
        };
        sim.run(0.0625, 50.0, hidden);
        assert_eq!(sim.switches().len(), before, "no switch while hidden");
        let at = sim.auto.status().next.map(|(_, at)| at);
        assert!(
            at.is_none_or(|at| at >= 60.0),
            "planned again ahead: {at:?}"
        );
        sim.run(0.0625, 59.0, Flags::default());
        assert_eq!(
            sim.switches().len(),
            before,
            "none in the middle of a section"
        );
    }

    #[test]
    fn a22_a_song_time_that_jumps_a_section_without_a_seek_drops_the_stale_switch() {
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(0.0625, 10.0, Flags::default());
        let before = sim.switches().len();
        sim.song = 100.0;
        let actions = sim.frame(0.0, Flags::default());
        assert!(
            !actions
                .iter()
                .any(|a| matches!(a, AutoAction::Switch { .. }))
        );
        assert_eq!(sim.switches().len(), before);
        let at = sim.auto.status().next.map(|(_, at)| at);
        assert!(at.is_none_or(|at| at > 100.0), "{at:?}");
    }

    #[test]
    fn a23_a_late_token_does_not_hold_after_its_switch() {
        let mut sim = Sim::new(abab(), "Piano");
        let mut token = None;
        while sim.switches().is_empty() {
            for action in sim.frame(0.0625, Flags::default()) {
                if let AutoAction::Prebuild(t) = action {
                    token = Some(t);
                }
            }
            assert!(sim.song < 100.0, "the song never switched");
        }
        let token = token.expect("a prebuild came before the switch");
        assert!(!sim.auto.token_holds(&token, &pool(), DeviceTier::T3));
    }

    #[test]
    fn a24_a_hand_on_the_scene_before_the_first_frame_holds_when_it_starts_on() {
        let mut sim = Sim::new(abab(), "Piano");
        sim.auto.start_on(true);
        sim.auto.hold();
        sim.run(0.0625, 100.0, Flags::default());
        assert!(sim.switches().is_empty());
        assert!(sim.auto.status().held);
    }

    #[test]
    fn a12_a_token_holds_only_for_its_song_job_and_target() {
        let mut sim = Sim::new(abab(), "Piano");
        let mut token = None;
        while token.is_none() {
            let actions = sim.frame(0.0625, Flags::default());
            // A prebuild of a switch that is due in the same frame is spent at once.
            if actions
                .iter()
                .any(|a| matches!(a, AutoAction::Switch { .. }))
            {
                continue;
            }
            for action in actions {
                if let AutoAction::Prebuild(t) = action {
                    token = Some(t);
                }
            }
        }
        let token = token.unwrap();
        let pool = pool();
        assert!(sim.auto.token_holds(&token, &pool, DeviceTier::T3));
        // The target left the pool, or the device cannot run it.
        let without: Vec<AutoScene> = pool
            .iter()
            .filter(|s| s.location != token.target)
            .cloned()
            .collect();
        assert!(!sim.auto.token_holds(&token, &without, DeviceTier::T3));
        let mut other = token.clone();
        other.job += 1;
        assert!(!sim.auto.token_holds(&other, &pool, DeviceTier::T3));
        let mut other = token.clone();
        other.generation += 1;
        assert!(!sim.auto.token_holds(&other, &pool, DeviceTier::T3));
        // A hand on the scene, or a plan made again, voids it.
        let mut held = sim.auto.clone();
        held.hold();
        assert!(!held.token_holds(&token, &pool, DeviceTier::T3));
        sim.pool_version += 1;
        sim.frame(0.0625, Flags::default());
        assert!(!sim.auto.token_holds(&token, &pool, DeviceTier::T3));
    }

    #[test]
    fn a15_an_empty_pool_or_the_only_scene_on_screen_plans_nothing() {
        let sections = abab();
        assert!(input_of(&sections, &[], &loc("Calm")).is_empty());
        let one = [scene("Calm", &[], "any", "t0")];
        assert!(input_of(&sections, &one, &loc("Calm")).is_empty());
        // A scene that does not suit but has no other to go to stays too.
        let picky = [scene("Calm", &["quiet"], "any", "t0")];
        assert!(input_of(&sections, &picky, &loc("Calm")).is_empty());
        // No sections: nothing.
        assert!(input_of(&[], &pool(), &loc("Calm")).is_empty());
        // The executor with an empty pool does not panic either.
        let mut sim = Sim::new(abab(), "Calm");
        sim.pool.clear();
        sim.run(0.0625, 120.0, Flags::default());
        assert!(sim.log.is_empty());
    }

    #[test]
    fn a16_the_first_section_switches_in_the_frame_of_the_first_plan() {
        let sections = vec![
            section(0.0, 30.0, "A", 2, true, false),
            section(30.0, 60.0, "B", 0, true, true),
        ];
        let mut sim = Sim::new(sections, "Calm");
        sim.pool.retain(|s| s.location != loc("Heavy"));
        let actions = sim.frame(0.0625, Flags::default());
        let switch = actions.iter().find_map(|a| match a {
            AutoAction::Switch { to, .. } => Some(to.clone()),
            AutoAction::Prebuild(_) => None,
        });
        assert_eq!(
            switch,
            Some(loc("Bright")),
            "a quiet scene on a high first section"
        );
        assert!(sim.song < 0.1);
        // A chart that arrives late is in the middle of a section and switches at once too.
        let mut sim = Sim::new(abab(), "Calm");
        sim.run(
            0.25,
            40.0,
            Flags {
                has_chart: false,
                ..Flags::default()
            },
        );
        assert!(sim.log.is_empty());
        let actions = sim.frame(0.25, Flags::default());
        assert!(
            actions
                .iter()
                .any(|a| matches!(a, AutoAction::Switch { .. }))
        );
    }

    #[test]
    fn a16_sections_closer_than_a_cue_gap_land_on_the_right_section() {
        let mut sim = Sim::new(near_sections(), "Calm");
        // The cooldown forbids all but the first: the rest are dropped and planned again.
        sim.run(0.0625, 30.0, Flags::default());
        let switches = sim.switches();
        assert!(!switches.is_empty());
        for logged in &switches {
            let AutoAction::Switch { to, .. } = &logged.action else {
                unreachable!()
            };
            let section = section_at(&sim.sections, logged.song);
            assert!(fits(&sim.pool, to, section));
            // It is at the start of its section, not a later one.
            assert!(logged.song - f64::from(section.start) < 0.1);
        }
        // After a skip, nothing planned is in the past.
        let plan = sim.auto.plan.as_ref().unwrap();
        assert!(
            plan[sim.auto.next..]
                .iter()
                .all(|s| f64::from(s.at) > sim.song - 0.07)
        );
    }

    #[test]
    fn a17_only_the_song_time_decides_the_frame() {
        // The switch comes in the first frame whose song time is at or past the plan's, whatever
        // the frame before said of the section (the signals are a frame behind): the section
        // start of a lagging `MusicValues` is not an input at all.
        let mut sim = Sim::new(abab(), "Piano");
        sim.run(0.0625, 5.0, Flags::default());
        let at = f64::from(sim.auto.plan.as_ref().unwrap()[sim.auto.next].at);
        let mut seen = None;
        while seen.is_none() && sim.song < 60.0 {
            let before = sim.song;
            let actions = sim.frame(0.0625, Flags::default());
            if actions
                .iter()
                .any(|a| matches!(a, AutoAction::Switch { .. }))
            {
                seen = Some((before, sim.song));
            }
        }
        let (before, now) = seen.expect("a switch");
        assert!(before < at && now >= at, "{before} < {at} <= {now}");
    }

    #[test]
    fn a20_a_plan_made_again_is_made_once_per_event_and_looks_only_ahead() {
        // A silence over a section start, a seek, a change of pool, a change of tier: 120 frames
        // after each, and the plan is made again once, not every frame.
        type Event = (&'static str, f64, fn(&mut Sim));
        let events: [Event; 4] = [
            ("silence", 29.0, |_| {}),
            ("seek", 5.0, |sim| sim.seek(20.0)),
            ("pool", 5.0, |sim| sim.pool_version += 1),
            ("tier", 5.0, |sim| sim.device = DeviceTier::T1),
        ];
        for (name, start, event) in events {
            let mut sim = Sim::new(abab(), "Piano");
            sim.run(0.0625, start, Flags::default());
            let (made, logged) = (sim.auto.plans_made(), sim.log.len());
            event(&mut sim);
            let at_event = sim.song;
            for _ in 0..120 {
                let silent = name == "silence";
                sim.frame(
                    1.0 / 60.0,
                    Flags {
                        silent,
                        ..Flags::default()
                    },
                );
            }
            assert_eq!(
                sim.auto.plans_made(),
                made + 1,
                "{name}: not made again once"
            );
            if name == "silence" {
                // The switch that fell due in the silence is dropped.
                assert_eq!(sim.log.len(), logged, "{name}: a switch in the silence");
            }
            // Nothing is planned but at a section start, and at a later one than the event's
            // frame (a plan for the section the event is in would cut in the middle of it).
            for switch in &sim.auto.plan.as_ref().unwrap()[sim.auto.next..] {
                let section = section_at(&sim.sections, f64::from(switch.at));
                assert_eq!(
                    switch.at, section.start,
                    "{name}: a plan in the middle of a section"
                );
                assert!(
                    f64::from(switch.at) > at_event,
                    "{name}: a plan in the past"
                );
            }
            if name != "silence" {
                assert_eq!(
                    sim.log.len(),
                    logged,
                    "{name}: a switch within 2 s of the event"
                );
            }
        }
        // Sections closer than the cooldown: each dropped switch is planned again once.
        let mut sim = Sim::new(near_sections(), "Calm");
        sim.run(1.0 / 60.0, 30.0, Flags::default());
        assert!(sim.auto.plans_made() <= 12);
    }

    #[test]
    fn the_plan_picks_by_seed_and_label_and_keeps_the_scene_it_has() {
        let pool = vec![
            scene("One", &[], "any", "t0"),
            scene("Two", &[], "any", "t0"),
            scene("Three", &[], "any", "t0"),
        ];
        // A lifting B section from a scene that suits: a switch, the same one every time.
        let sections = abab();
        let a = input_of(&sections, &pool, &loc("One"));
        assert_eq!(a, input_of(&sections, &pool, &loc("One")));
        assert_eq!(a.iter().map(|s| s.at).collect::<Vec<_>>(), [30.0]);
        // The second B finds its label's scene on screen and keeps it.
        // Another seed may pick another scene, but is as steady.
        let memo = BTreeMap::new();
        let picks: Vec<Location> = (0..16)
            .map(|seed| {
                plan(&PlanInput {
                    sections: &sections,
                    pool: &pool,
                    gap: GAP,
                    seed,
                    current: &loc("One"),
                    from: 0.0,
                    include_current: true,
                    earliest_at: 0.0,
                    last: f32::NEG_INFINITY,
                    memo: &memo,
                })[0]
                    .to
                    .clone()
            })
            .collect();
        assert!(picks.iter().all(|p| *p != loc("One")));
        assert!(picks.contains(&loc("Two")) && picks.contains(&loc("Three")));
        // A section that does not lift and suits stays.
        let calm = vec![
            section(0.0, 30.0, "A", 1, true, false),
            section(30.0, 60.0, "B", 1, true, false),
        ];
        assert!(input_of(&calm, &pool, &loc("One")).is_empty());
    }

    #[test]
    fn a_plan_made_in_a_section_starts_at_the_next_one_and_honours_the_gap_and_the_floor() {
        let pool = pool();
        let sections = abab();
        let memo = BTreeMap::new();
        let make = |from: f32, include_current: bool, earliest_at: f32, last: f32| {
            plan(&PlanInput {
                sections: &sections,
                pool: &pool,
                gap: GAP,
                seed: 7,
                current: &loc("Piano"),
                from,
                include_current,
                earliest_at,
                last,
                memo: &memo,
            })
        };
        // In the middle of section 0 with the current one unsuited: now, or from the next start.
        assert_eq!(make(10.0, true, 0.0, f32::NEG_INFINITY)[0].at, 10.0);
        assert_eq!(make(10.0, false, 0.0, f32::NEG_INFINITY)[0].at, 30.0);
        // The floor drops the sections before it; the gap from the last switch too.
        assert_eq!(make(10.0, false, 31.0, f32::NEG_INFINITY)[0].at, 60.0);
        assert_eq!(make(10.0, false, 0.0, 20.0)[0].at, 60.0);
        // Exactly on a start counts as being in that section.
        assert_eq!(make(30.0, false, 0.0, f32::NEG_INFINITY)[0].at, 60.0);
        // The plan only has what is after `from`.
        assert!(make(95.0, false, 0.0, f32::NEG_INFINITY).is_empty());
    }

    #[test]
    fn the_cue_lift_of_the_chart_is_the_one_the_signals_use() {
        // `section_lifts` and the cue of the signal layer read one `lifts`.
        let chart = drum_chart();
        assert_eq!(chart.section_lifts(), [false, true, false, true]);
        assert!(crate::chart::lifts(0.35, 0.75) && !crate::chart::lifts(0.75, 0.4));
        assert!(!crate::chart::lifts(0.5, 0.5 + 0.1));
        assert!(crate::chart::lifts(0.5, 0.5 + 0.1 + 1e-9));
    }
}
