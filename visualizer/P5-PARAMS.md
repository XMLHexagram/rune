# P5-PARAMS: the Phase 5 record of the `none` rows of `visualizer`

The record that the `evidence` of a row of `P5_MIGRATION` (`tests/ledger.rs`) points to. phase5-design.md (TASK-4.39 Phase 5, v2), section numbers below refer to it.
At Phase 5a this file is a skeleton: each section says what later fills it, and
`tests/ledger.rs` is the analyzer's twin in what it checks of an anchor. The only section with data
at 5a is `#audit`.

## Guards

Phase 5b-2 (design 3.2). A guard rejects or neutralises an input outside the musical domain; the
four conditions of G2 are met for each row of the table: a domain interval with a citation, a unit
test that pins both ends, a test through the real consumer, and the counts of a dev replay.

How the counts are made (`scene/inputs.rs` test `dev_guard_counts`, run by hand on the 864 dev charts
of the `eval` dump `/Volumes/SSD2T2/tmp/viz-arch/p5a-base/none/eval/charts`; the raw result is
`/Volumes/SSD2T2/tmp/viz-arch/p5b-work/guards/visualizer.json`):

- every chart goes through `Chart::from_analysis`, `encode` and `Chart::decode` (`MOTION_OCTAVE_MAX`);
- the song is played ahead by `plan_builtin` (scene `Armillary`, the plan's fixed step), which runs
  `Signals`, `HitCounter` and `EventCounter` on the chart (`HIT_MAX_FRAME`, `MAX_JUMP`);
- the whole song is played as a normal play: the player reports its position every 0.1 s, frames at
  60 Hz, through `SongClock` and `WallClock` (`SEEK_THRESHOLD`, `MAX_WALL_DT`), 2,542,964 frames in all;
- every built-in scene is parsed (`MAX_OPTIONS`).

A `#[cfg(test)]` probe (`src/probe.rs`) sits before each comparison and counts how often it ran
(executions) and how often it took the guard branch (triggers); the production build has none of it.
`plan_eval` does not run `SongClock`, `WallClock` or `Chart::decode`, so it is not evidence for these rows.
A replay of normal play has no seeks and no stalls: zero triggers is what a guard that does not touch
normal audio gives, and the unit tests are where the other side is shown.

| constant | value | domain interval | unit and consumer tests | dev executions | dev triggers |
|---|---|---|---|---|---|
| `SEEK_THRESHOLD` | 0.3 s | (0.15, 1) s: the largest normal gap between the clock and a report is the player's 100 ms status step (`chart.rs:43`, `lib/screens/lyrics/lyrics.dart:70`) plus a frame or two (about 0.15 s); a seek moves by a second or more (assumed: the smallest seek of the player is not measured here) | `seek_threshold_guard_bounds` (a report 0.299 and 0.301 s from the clock; a frame 0.299 and 0.301 s after the last), through `SongClock::tick`; `the_song_clock_in_normal_play_never_takes_a_report_for_a_seek` | 2,542,100 | 0 |
| `MOTION_OCTAVE_MAX` | 3 | [-1, 1] octaves: the analyzer writes -1, 0 or 1 (`chart.rs:353`); a corrupt file can say any `i32` | `motion_octave_guard_bounds` (3 and -3 decoded, 4 and -4 refused), through `Chart::decode`; the existing test that refuses the extremes of `i32` | 864 | 0 |
| `HIT_MAX_FRAME` | 2.0 s | (1, 5) s: song time moves by a frame, at most `MAX_WALL_DT` (1 s) in a stall; a seek is taken as 5 s or more (assumed, not measured) | `hit_max_frame_guard_bounds` (a new onset 2.0 s after the last frame counts, 2.001 s after fires nothing, a seek back fires nothing), through `HitCounter::tick` | 2,542,843 (`HitCounter`) and 2,542,843 (`Signals`) | 0 and 0 |
| `MAX_WALL_DT` | 1.0 s | (0.5, 60) s: the longest frame of the replay is 16.7 ms and a stall of 0.5 s is already a visible freeze; a pause of a minute is not a frame time | `max_wall_dt_guard_bounds` (0.999 s counts as it was, 1.001 s and an hour count 1 s), through `WallClock::tick`; `the_wall_clock_counts_the_time_between_frames_and_caps_a_long_pause` | 2,542,100 | 0 |
| `MAX_JUMP` | 8.0 | (3.7, 10) crossings of the beat counter: a slow frame of `MAX_WALL_DT` at 220 bpm moves it by 3.7; a seek of 5 s at 120 bpm moves it by 10 (assumed, as for `HIT_MAX_FRAME`) | `max_jump_guard_bounds` (a jump of 8 counts 8, 9 counts nothing, back counts nothing), through `EventCounter::tick` | 7,628,529 (three counters, 2,542,843 frames) | 0 |
| `MAX_OPTIONS` | 64 | [1, 5]: no built-in scene has a `pick` of more than 5 options (the peak of the replay); an index is a `u32` read from an `f32`, exact below 2^24 | `max_options_guard_bounds` (64 accepted; 65, 0, 1.5 and -3 refused), through `Evaluator::new` | 1,732 picks parsed | 0 |

`SILENT_POWER` (`rhythm.rs`) is not a guard, by the rule of design 4.4: it gates `energy`, which the
live path uses. `silent_power_decides_the_energy_at_a_fade_in` shows that the series steps from exactly 0
to a positive value where the long power average crosses it (by about 0.2 in a 6 s fade-in and about 0.1 in
a song that starts at once, against an energy of about 1 for a steady song). The threshold changes the
live output on normal audio, so the row stays `none (no truth: silence)`.

## E-trace

The criterion of design 3.4: every consumer of the value only shapes something already decided (an easing or decay, a display floor or range, a mapping from a measured level to a visual pace or intensity). It fails when a consumer decides whether, or when, an onset, hit, note, impact, silence, beat, lock or section is emitted, or sets the song time used for lookups.

How the trace was made. For each value: every use in `src/` (by name), the field it ends in (`MusicValues` or a chart event), every source of `src/bind/sources.rs` that reads the field, every `[[bind]]` of `runtime.toml` and of the 11 shipped `scene.toml` files that reads such a source (with its `how` and `when`), and every comparison a shipped scene's Rust state makes on the input the bind feeds. A consumer that is a scene's own visual choice (a mood, a pose, a pace, a size) is a consumer that "shapes"; the event sets of the criterion are the ones `Signals` and `Chart` emit. Open to a scene a user writes: an event source can always be read with a `when.strength`, and a `level` source can be compared in a scene's code; the trace covers the shipped files, and the owner's hand test (O3) covers the look. Result: 11 rows pass, 1 fails (`AUDIBLE_FULL`).

| row | value | consumers | what they decide | verdict |
|---|---|---|---|---|
| `LEVEL_RANK` | 0.5 | `section_level` (`chart.rs:81`) → `Signals::level` (`signals.rs:663`, `m.level` at 513) and `SongSection.level` (`chart.rs:728`) → `Decider::tier_at` (`bind/runtime.rs:710`; `director.rs:503`, `looks.rs:218`, `plan.rs:183`), `last_chance` (`chart.rs:102`), the `level` source (`bind/sources.rs:229`) | the tier (quiet, normal, high) of a section: how often the director cuts, which shot sizes and looks are wanted. Which section gets a promised shot or look. The scenes' `level` input (a mood in `paperclip.rs:734`). It emits no onset, hit, note, impact, silence, beat, lock or section, and sets no song time | passes: shapes the director's own scheduling and the look |
| `LEVEL_MEMORY` | 180 s | `Signals::level` (`signals.rs:667`), the forgetting of the heard-level histogram that gives the live `rank` | only the live `rank`, so only `level` above. `drive` and the hit, note and impact gates do not read the histogram (`drive` is made in `follow_energy`, `signals.rs:626`) | passes |
| `INTENSITY_ENERGY_FLOOR` | 0.6 | `follow_energy` (`signals.rs:647-651`), without a chart only; the `intensity` source (`bind/sources.rs:218`) and the input `intensity` (`inputs.rs:208`) | `self.intensity`, eased by `INTENSITY_SMOOTH`: 10 of the 11 shipped scenes bind it with `follow` to their `energy` input (a scale of motion and light), `course.amount` follows it (`runtime.toml:147`). `drive`, which gates the impacts (`signals.rs:793`), reads the loudness, not `intensity`. `endless_subway/sim.rs:177` calls the live grid `silent` where the input is 0.01 or less, and only to choose the strength of the beats it still makes (0.5, 0.3, 0.35); the beats are made in either case | passes |
| `INTENSITY_ENERGY_SPAN` | 1.0 | as `INTENSITY_ENERGY_FLOOR` | as `INTENSITY_ENERGY_FLOOR` | passes |
| `NOTE_MIN_STRENGTH` | 0.4 | `Signals::notes` (`signals.rs:752`): the lower clamp of the strength of a live note; `self.note` (`signals.rs:759`), the `notes` and `note` sources (`bind/sources.rs:320,327`) | the strength of a note. The note comes before the clamp: the rise against `NOTE_RISE` (`signals.rs:748`) and the gap `NOTE_GAP` decide it. The two scenes that bind `notes` (`bellamy`, `emoji-tunnel`) give no `when.strength`, so every note counts and its strength only scales the effect | passes (a scene that sets `when.strength` of `notes` at 0.4 or less would be a consumer that filters) |
| `BAND_ATTACK` | 0.03 s | `follow_bands` (`signals.rs:768-778`), the displayed `band_low`, `band_mid`, `band_high` (`m.band_*` at 519-521) and `follow_flow` (`signals.rs:608-611`, `m.flow` at 524) | the easing of the bands and of `flow`. `notes` read the raw `m.mids` (`signals.rs:743`), `impacts` the raw `m.low` or `rhythm.kick` (`signals.rs:785-787`), so no event reads the smoothed bands. The shipped scenes bind the bands with `follow` only; no scene binds `flow` | passes |
| `BAND_RELEASE` | 0.2 s | as `BAND_ATTACK` | as `BAND_ATTACK` | passes |
| `AUDIBLE_FULL` | 0.25 | `audible` (`bind/sources.rs:25`) → the `audible` input of `armillary`, `crt-wall`, `emoji-tunnel`, `growth`, `neon-street`, `paperclip` and `torii-sea` | `heard = audible > 0.3` (`armillary.rs:756`, `crt_wall.rs:758`, `emoji_tunnel.rs:782`, `neon_street.rs:729`): a discrete move or a beat step is made only while it holds. So the value decides at which loudness the scenes treat the music as silent | fails: it decides silence, so the row is `none (no truth: silence)` |
| `director.cadence.below` | 0.35 | `Decider::tier_at` (`bind/runtime.rs:710`) → `tier` (`runtime.rs:700`) | the tier: `seconds`, `sizes`, `suits` (class E rows of this file) | passes: the cut interval and the look are the director's own scheduling; the tier emits none of the events of the criterion |
| `director.cadence.above` | 0.71 | as `below` | as `below` | passes |
| `onset event strength` | clamp(0.05, 1.0) | `Chart::events_in` (`chart.rs:1019`): used by `endless_subway/sim.rs:116`, `pixel_city/schedule.rs:128`, `aquarium/mod.rs:394` | the strength of a low, mid or high event, never whether it is there or when. All three scenes lift an onset to 0.1 or more (`sim.rs:158`, `schedule.rs:153`, `aquarium/mod.rs:252`), and the one filter on it (`sim.rs:142`, a snare under 0.25 is dropped) lies above the floor. So no value of the floor in [0, 0.1] reaches a decision | passes |
| `section accent strength` | clamp(0.5, 1.0) | `Chart::events_in` (`chart.rs:1032`), the accent events of the three scenes above | the strength of a section start's accent. No shipped scene filters an accent by its strength (`.max(0.1)` or `clamp(0.1, 1.0)` only). The section itself is emitted by the chart, not by this clamp | passes |

The cadence rows `seconds`, `gap` and `lead` of the same file are already class E (Phase 4); the two thresholds here are the ones that choose the tier they apply to.

The invariance replay. The six live-path values (`BAND_ATTACK`, `BAND_RELEASE`, `INTENSITY_ENERGY_FLOOR`, `INTENSITY_ENERGY_SPAN`, `NOTE_MIN_STRENGTH`, `LEVEL_MEMORY`) were set together to half and to twice their value in a scratch tree of the 5b head, and `live_eval run` (16 tracks, 8 settings: 44.1 and 48 kHz, 20, 30 and 60 fps, a backlog and an empty-frame pattern; the digest has the `hits` and `notes` counts and the energy of every frame, so it moves if any hit or note changes its count or its frame) was compared with the run at the unchanged values: **128 rows, 0 differ, for half and for twice**. The replay has no chart, so it covers the live branches only. `LEVEL_RANK`, `director.cadence.below` and `above`, `onset event strength` and `section accent strength` are read on the chart side (the director, `events_in`) and have no replay in `live_eval`; their trace above rests on the code and the shipped scenes. `AUDIBLE_FULL` was not replayed: it fails the trace.


## Residual

Phase 5b rewrites every row that no data and no trace can move as `none (<reason>)`: its destination in `P5_MIGRATION` is `keep-none(<reason>)`, and the class cell of `PARAMS.md` says the same reason. The note of each row says which data, or which decision, would lift it, and the table below groups the rows by reason. Rows still `keep-none("pending")` are the class D candidates of 5c and 5d (and the rows of the other crate's `Dc` list), which wait for their sweeps.

| reason | rows | what would lift them |
|---|---|---|
| no truth: silence | 4: `SILENT_SPAN`, `SILENT_LOUDNESS`, `AUDIBLE_FULL`, `SILENT_POWER` | Lifted by licensed audio with annotated silent spans and fades, so that a silence decision could be scored. |
| no truth: lift/energy | 8: `CUE_LIFT`, `director.burst.lift`, `IMPACT_LEVEL`, `IMPACT_DRIVE`, `IMPACT_GAP`, `LEVEL_BINS`, `ENERGY_SHORT_SECONDS`, `ENERGY_LONG_SECONDS` | Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| no truth: clock control | 4: `TEMPO_STEP`, `TEMPO_EXACT`, `CLOCK_ARRIVED`, `CLOCK_PULL` | Lifted by recorded play sessions with a known song position, to score the played clock against. |
| no truth: live feel | 3: `FEEL_WINDOW`, `FEEL_RATE`, `FEEL_EVERY` | Lifted by a truth for the live modulation feel (a rate annotated per passage). |
| no truth: live onsets | 13: `LIVE_HIT_MIN`, `FFT_SIZE`, `scene/audio.rs::BANDS`, `HOPS_PER_SECOND`, `WINDOW_SECONDS`, `FLUX_LAG`, `rhythm.rs::BANDS`, `COMPRESSION`, `FLUX_FLOOR`, `FLUX_AVERAGE_SECONDS`, `ONSET_DECAY_SECONDS`, `PEAK_DECAY_SECONDS`, `MIN_PEAK` | Lifted by onset annotations scored through `live_eval`, the live path. |
| no truth: lead stream | 1: `CHART_HIT_MIN` | Lifted by annotations of which stream leads each passage, so that a lead decision could be scored. |
| no truth: lock | 2: `LOCK_BEATS`, `LOCK_SMOOTH` | Lifted only by a valid per-frame lock target, which does not exist in chart mode (`raw` is true on any beat grid). |
| diagnosed, not tuned: feel to tempo (O9) | 3: `TEMPO_FEEL_SLOW`, `TEMPO_FEEL_FAST`, `feel to tempo, 3 Hz and 7 Hz` | P5 reports only the incumbent's out-of-fold error on dev; the four parameters of the map are collinear and the `plan_eval` tempo gates block a fit. |
| masked in production: trusted_rhythm | 26: `PULSE_CONFIDENCE`, `HISTORY_SECONDS`, `TEMPO_WINDOW_SECONDS`, `TEMPO_MIN_SECONDS`, `TEMPO_EVERY`, `MIN_BPM`, `MAX_BPM`, `PRIOR_BPM`, `MULTIPLES`, `SAME_TEMPO`, `KEEP_SHARE`, `RIVAL_ESTIMATES`, `TEMPO_FOLLOW`, `COMB_BEATS`, `COMB_DECAY`, `LOCK_GAIN`, `RATE_GAIN`, `MAX_RATE_CHANGE`, `MAX_RATE_DRIFT`, `DRIFT_LEAK_SECONDS`, `PHASE_REACH`, `RIVAL_PHASE`, `RIVAL_PHASE_SECONDS`, `CONFIDENCE_SECONDS`, `UNSURE`, `UNLOCK_SECONDS` | Lifted when production stops replacing the live rhythm by `trusted_rhythm`; until then it feeds nothing a scene sees. |

Total: 64 rows.

`AUDIBLE_FULL` is a display candidate that fails the trace of `#e-trace`: `audible` is the gate of the scenes' discrete moves (`heard = audible > 0.3` in `armillary.rs`, `crt_wall.rs`, `emoji_tunnel.rs` and `neon_street.rs`), so the value decides at which loudness the scenes treat the music as silent.

`HISTORY_SECONDS` could not be kept as structural (`history_seconds_is_not_structural_a_period_over_125_hops_reads_a_longer_history_differently` in `rhythm.rs`: a longer history reads a slow period differently), so it is a masked row, like the tempo rows around it: it feeds only `bpm`, `beat` and `confidence`.

`SILENT_POWER` could not be kept as a guard: it changes the energy of fade-ins, which the live path uses (`silent_power_decides_the_energy_at_a_fade_in`, the paragraph under `#guards`).

## Audit

The usage audit of all 224 IDs of class `none` of Phase 5 (design 5a step 8): 102 of this crate (60
named constants and `runtime.toml` keys and 3 inline rows in scope, and the 39 rows of `rhythm.rs`),
122 of `chart-analyzer` (its table is in `chart-analyzer/P5-PARAMS.md#audit`). Each row says where
the ID is declared, every consumer found by reading the code, and whether production masks it. A
consumer is a line of `src/` that reads the value, one line for each function that reads it (`+n`
counts the other lines of that function). A value that nothing reads says "no consumer found":
that is a candidate for deletion in 5b, and nothing is deleted at 5a. This crate has none.

The live tracker `rhythm.rs` has three of its outputs masked in production: `chart::trusted_rhythm`
(`src/chart.rs:1227-1251`, called at `src/lib.rs:1535`) replaces `bpm`, `beat` and `confidence` by the
chart's values, or by 0 when there is no chart. `kick`, `snare`, `hat` and `energy` pass through
(`..live`). For each of the 39 rows the table says which of these it feeds: 26 rows (the 24
rows of tempo and the beat clock of design 4.4, `PRIOR_OCTAVES` and `HISTORY_SECONDS`) feed only
the masked three; ten rows (`HOPS_PER_SECOND` to `MIN_PEAK`) feed `kick`, `snare` and `hat` (some
also, through the onset curve, the masked three); `ENERGY_SHORT_SECONDS` and `ENERGY_LONG_SECONDS`
feed `energy` (the short one also the clock's `audible`); `SILENT_POWER` feeds `energy` and the
clock's `audible`.

`tests/ledger.rs::audit_covers_every_frozen_id_once` checks the table: one row per frozen ID, the
`declared at` line holds the name, and every cited consumer line exists and holds the name (for a
`runtime.toml` key, its last part; for an inline row, a number of its value cell).

| ID | crate | declared at (file:line) | consumers (file:line, with what the value controls) | masked in production? |
|---|---|---|---|---|
| `SEEK_THRESHOLD` | visualizer | `src/chart.rs:42` | a song time this far from the shown one is a seek, not a follow (clock): `src/chart.rs:1499` (tick +1) | no |
| `CLOCK_PULL` | visualizer | `src/chart.rs:45` | how strongly the shown song time is pulled to the reported one (clock): `src/chart.rs:1503` (tick) | no |
| `SILENT_LOUDNESS` | visualizer | `src/chart.rs:48` | loudness under which a span counts as silent: `src/chart.rs:1305` (silent) | no |
| `SILENT_SPAN` | visualizer | `src/chart.rs:51` | length of the span before a time that must all be silent: `src/chart.rs:1303` (silent) | no |
| `LEVEL_RANK` | visualizer | `src/chart.rs:77` | weight of a section's rank against its energy in the section level: `src/chart.rs:82` (section_level) | no |
| `MOTION_OCTAVE_MAX` | visualizer | `src/chart.rs:353` | largest motion octave a decoded chart may carry: `src/chart.rs:662` (decode) | no |
| `CHART_HIT_MIN` | visualizer | `src/scene/signals.rs:25` | chart lead-stream onset strength that makes a hit: `src/scene/signals.rs:172` (chart_onsets) | no |
| `LIVE_HIT_MIN` | visualizer | `src/scene/signals.rs:28` | live onset level that makes a hit: `src/scene/signals.rs:185` (live_onset +1) | no |
| `HIT_MAX_FRAME` | visualizer | `src/scene/signals.rs:31` | largest song-time step in one frame in which hits are still counted: `src/scene/signals.rs:104` (tick +1) | no |
| `TEMPO_STEP` | visualizer | `src/scene/signals.rs:210` | tempo change that restarts the tempo glide: `src/scene/signals.rs:353` (follow) | no |
| `TEMPO_EXACT` | visualizer | `src/scene/signals.rs:213` | distance under which the tempo counts as reached: `src/scene/signals.rs:359` (follow) | no |
| `TEMPO_FEEL_SLOW` | visualizer | `src/scene/signals.rs:219` | tempo (bpm) that the slowest feel stands for: `src/scene/signals.rs:321` (tempo_from_feel) | no |
| `TEMPO_FEEL_FAST` | visualizer | `src/scene/signals.rs:220` | tempo (bpm) that the fastest feel stands for: `src/scene/signals.rs:321` (tempo_from_feel) | no |
| `CLOCK_ARRIVED` | visualizer | `src/scene/signals.rs:224` | distance under which the clock counts as arrived at its target: `src/scene/signals.rs:599` (run_clock) | no |
| `METER_MIN` | visualizer | `src/scene/signals.rs:229` | lowest beats per bar a chart's bar may be clamped to (a mirror of the analyzer's meter range): `src/scene/signals.rs:484` (tick +1) | no |
| `METER_MAX` | visualizer | `src/scene/signals.rs:230` | highest beats per bar a chart's bar may be clamped to (a mirror of the analyzer's meter range): `src/scene/signals.rs:484` (tick +1) | no |
| `LOCK_BEATS` | visualizer | `src/scene/signals.rs:233` | beats without a beat event after which the lock is lost: `src/scene/signals.rs:621` (follow_lock) | no |
| `LOCK_SMOOTH` | visualizer | `src/scene/signals.rs:235` | time constant of the smoothed `locked` value: `src/scene/signals.rs:622` (follow_lock) | no |
| `LEVEL_BINS` | visualizer | `src/scene/signals.rs:250` | bins of the heard-level history that the level rank reads: `src/scene/signals.rs:399` (follow), `src/scene/signals.rs:437` (default), `src/scene/signals.rs:671` (level) | no |
| `LEVEL_MEMORY` | visualizer | `src/scene/signals.rs:251` | time constant of the level history's forgetting: `src/scene/signals.rs:667` (level) | no |
| `INTENSITY_ENERGY_FLOOR` | visualizer | `src/scene/signals.rs:252` | section energy that reads 0 intensity: `src/scene/signals.rs:650` (follow_energy) | no |
| `INTENSITY_ENERGY_SPAN` | visualizer | `src/scene/signals.rs:253` | section energy span that reads full intensity: `src/scene/signals.rs:650` (follow_energy) | no |
| `CUE_LIFT` | visualizer | `src/scene/signals.rs:256` | rise of the section energy that makes a cue a lift: `src/scene/signals.rs:694` (cues) | no |
| `CUE_LOCKED` | visualizer | `src/scene/signals.rs:266` | `locked` above which a cue is on the followed beat (a mirror of `FOLLOWED`): `src/scene/signals.rs:703` (cues) | no |
| `NOTE_RISE` | visualizer | `src/scene/signals.rs:273` | rise of the mids over their slow average that makes a live note: `src/scene/signals.rs:746` (notes +2) | no |
| `NOTE_SLOW` | visualizer | `src/scene/signals.rs:275` | time constant of the slow average of the mids: `src/scene/signals.rs:755` (notes) | no |
| `NOTE_GAP` | visualizer | `src/scene/signals.rs:277` | least time between two notes (chart and live): `src/scene/signals.rs:735` (notes +1) | no |
| `NOTE_MIN_STRENGTH` | visualizer | `src/scene/signals.rs:280` | weakest strength a live note gets: `src/scene/signals.rs:752` (notes) | no |
| `CHART_NOTE_MIN` | visualizer | `src/scene/signals.rs:281` | chart harmonic onset strength that makes a chart note: `src/scene/signals.rs:734` (notes) | no |
| `BAND_ATTACK` | visualizer | `src/scene/signals.rs:289` | attack time of the smoothed band levels: `src/scene/signals.rs:773` (follow_bands) | no |
| `BAND_RELEASE` | visualizer | `src/scene/signals.rs:290` | release time of the smoothed band levels: `src/scene/signals.rs:775` (follow_bands) | no |
| `IMPACT_LEVEL` | visualizer | `src/scene/signals.rs:293` | onset level above which an impact can fire: `src/scene/signals.rs:789` (impacts +1) | no |
| `IMPACT_DRIVE` | visualizer | `src/scene/signals.rs:294` | drive above which an impact can fire: `src/scene/signals.rs:793` (impacts) | no |
| `IMPACT_GAP` | visualizer | `src/scene/signals.rs:295` | least time between two impacts: `src/scene/signals.rs:794` (impacts) | no |
| `PULSE_CONFIDENCE` | visualizer | `src/scene/inputs.rs:19` | live confidence from which the live beat counts as trusted: `src/scene/inputs.rs:328` (beat_trusted) | yes: `rhythm.confidence` is 0 without a chart after `trusted_rhythm`, so the `>=` never decides there; with a chart `has_chart` short-circuits it |
| `MAX_WALL_DT` | visualizer | `src/scene/inputs.rs:21` | longest wall-clock step one frame advances: `src/scene/inputs.rs:289` (tick) | no |
| `MAX_JUMP` | visualizer | `src/scene/inputs.rs:294` | most beats, bars or sections one frame may cross before the jump is counted as a seek: `src/scene/inputs.rs:302` (tick) | no |
| `FOLLOWED` | visualizer | `src/switching.rs:10` | `locked` above which the beat is followed and `beat_tempo` is used for durations: `src/bind/level.rs:30` (of), `src/bind/runtime.rs:35` (counts_here), `src/bind/runtime.rs:863` (fade_length), `src/course.rs:90` (followed), `src/inspect.rs:545` (of), `src/scene/director.rs:667` (tick), `src/scene/director.rs:997` (enter), `src/switching.rs:46` (beat_seconds) | no |
| `AUDIBLE_FULL` | visualizer | `src/bind/sources.rs:21` | loudness that reads as fully audible: `src/bind/sources.rs:26` (audible) | no |
| `SPECTRUM_WIDTH` | visualizer | `src/scene/audio.rs:13` | bins of the display spectrum a scene reads (scene API): `src/scene/audio.rs:196` (new), `src/scene/audio.rs:285` (update +5), `src/scene/mod.rs:921` (downsample_spectrum) | no |
| `SPECTRUM_ROWS` | visualizer | `src/scene/audio.rs:15` | rows of the spectrogram history a scene reads (scene API): `src/scene/audio.rs:196` (new), `src/scene/audio.rs:285` (update) | no |
| `WAVEFORM_WIDTH` | visualizer | `src/scene/audio.rs:16` | samples of the waveform a scene reads (scene API): `src/scene/audio.rs:197` (new), `src/scene/audio.rs:325` (update +1), `src/scene/mod.rs:940` (downsample_waveform) | no |
| `FFT_SIZE` | visualizer | `src/scene/audio.rs:17` | FFT size of the display spectrum and of the live bands: `src/scene/audio.rs:185` (new +3), `src/scene/audio.rs:234` (push), `src/scene/audio.rs:263` (update +3) | no |
| `scene/audio.rs::BANDS` | visualizer | `src/scene/audio.rs:25` | edges of the three live level bands (low, mid, high): `src/scene/audio.rs:336` (update) | no |
| `LEVEL_ATTACK` | visualizer | `src/scene/audio.rs:27` | attack time of the live band levels: `src/scene/audio.rs:341` (update) | no |
| `LEVEL_RELEASE` | visualizer | `src/scene/audio.rs:28` | release time of the live band levels: `src/scene/audio.rs:343` (update) | no |
| `LEVEL_AVERAGE` | visualizer | `src/scene/audio.rs:29` | time constant of the live level average that notes read: `src/scene/audio.rs:347` (update) | no |
| `FEEL_WINDOW` | visualizer | `src/scene/audio.rs:32` | span of the live feel measure: `src/scene/audio.rs:99` (push +1) | no |
| `FEEL_EVERY` | visualizer | `src/scene/audio.rs:33` | least time between live feel measures: `src/scene/audio.rs:103` (push) | no |
| `FEEL_RATE` | visualizer | `src/scene/audio.rs:36` | rate the live level change is resampled to for the feel: `src/scene/audio.rs:111` (measure +2) | no |
| `FEEL_FFT` | visualizer | `src/scene/audio.rs:37` | FFT size of the live feel measure: `src/scene/audio.rs:61` (new), `src/scene/audio.rs:111` (measure +1) | no |
| `MAX_OPTIONS` | visualizer | `src/bind/eval.rs:28` | most options a `when.options` may declare: `src/bind/eval.rs:745` (compile +1) | no |
| `moments.strong.strength` | visualizer | `runtime.toml:28` | how strong a cue must be to count as a strong moment: `src/bind/runtime.rs:510` (Trigger::of reads `strength`), `src/bind/runtime.rs:519` (Trigger::fires: a reading at or above it is a strong moment) | no |
| `moments.medium@cues.strength` | visualizer | `runtime.toml:39` | how strong a cue must be to count as a medium moment: `src/bind/runtime.rs:510` (Trigger::of reads `strength`), `src/bind/runtime.rs:519` (Trigger::fires: a cue at or above it is a medium moment) | no |
| `moments.medium@impacts.strength` | visualizer | `runtime.toml:45` | how strong an impact must be to count as a medium moment: `src/bind/runtime.rs:510` (Trigger::of reads `strength`), `src/bind/runtime.rs:519` (Trigger::fires: an impact at or above it is a medium moment) | no |
| `director.cadence.below` | visualizer | `runtime.toml:74` | the section level under which a section is quiet (cut cadence tier): `src/bind/runtime.rs:659` (reads `below`), `src/bind/runtime.rs:711` (tier: a section level below it is quiet) | no |
| `director.cadence.above` | visualizer | `runtime.toml:74` | the section level over which a section is high (cut cadence tier): `src/bind/runtime.rs:659` (reads `above`), `src/bind/runtime.rs:713` (tier: a section level above it is high) | no |
| `director.burst.lift` | visualizer | `runtime.toml:113` | the energy lift of the next section that starts a burst of cuts: `src/bind/runtime.rs:693` (reads `lift`), `src/bind/runtime.rs:758` (the burst fires when the next section lifts the energy by at least it) | no |
| `look.change.strength` | visualizer | `runtime.toml:130` | the cue strength that changes the look at a labelled section: `src/bind/runtime.rs:815` (reads `strength`), `src/bind/runtime.rs:848` (a labelled section cue at or above it changes the look) | no |
| `look.change.strength_unlabelled` | visualizer | `runtime.toml:130` | the cue strength that changes the look at an unlabelled cue: `src/bind/runtime.rs:816` (reads `strength_unlabelled`), `src/bind/runtime.rs:846` (a cue with no section label at or above it changes the look) | no |
| `HOPS_PER_SECOND` | visualizer | `src/rhythm.rs:55` | hop rate of the live tracker [every output: the hop and `rate` that every time constant divides by: kick/snare/hat/energy (kept) and bpm/beat/confidence (masked)]: `src/rhythm.rs:200` (new) | partly: kick/snare/hat/energy are kept, bpm/beat/confidence are masked |
| `WINDOW_SECONDS` | visualizer | `src/rhythm.rs:57` | window of the live tracker's spectrum [kick/snare/hat (kept) and, through the onset curve, bpm/beat/confidence (masked)]: `src/rhythm.rs:201` (new) | partly: kick/snare/hat are kept (`..live`), the onset curve that feeds tempo and beat is masked |
| `FLUX_LAG` | visualizer | `src/rhythm.rs:59` | frames back the live flux compares with [kick/snare/hat (kept) and, through the onset curve, bpm/beat/confidence (masked)]: `src/rhythm.rs:230` (new), `src/rhythm.rs:374` (flux) | partly: kick/snare/hat are kept (`..live`), the onset curve that feeds tempo and beat is masked |
| `rhythm.rs::BANDS` | visualizer | `src/rhythm.rs:61` | edges of the live tracker's three onset bands [kick/snare/hat (kept) and, through the onset curve, bpm/beat/confidence (masked)]: `src/rhythm.rs:211` (new) | partly: kick/snare/hat are kept (`..live`), the onset curve that feeds tempo and beat is masked |
| `COMPRESSION` | visualizer | `src/rhythm.rs:63` | log compression of the live spectrum [kick/snare/hat (kept) and, through the onset curve, bpm/beat/confidence (masked)]: `src/rhythm.rs:372` (flux) | partly: kick/snare/hat are kept (`..live`), the onset curve that feeds tempo and beat is masked |
| `FLUX_FLOOR` | visualizer | `src/rhythm.rs:65` | floor of a band's running flux average [kick/snare/hat (kept) and, through the onset curve, bpm/beat/confidence (masked)]: `src/rhythm.rs:326` (step) | partly: kick/snare/hat are kept (`..live`), the onset curve that feeds tempo and beat is masked |
| `FLUX_AVERAGE_SECONDS` | visualizer | `src/rhythm.rs:67` | time constant of a band's running flux average [kick/snare/hat (kept) and, through the onset curve, bpm/beat/confidence (masked)]: `src/rhythm.rs:320` (step) | partly: kick/snare/hat are kept (`..live`), the onset curve that feeds tempo and beat is masked |
| `HISTORY_SECONDS` | visualizer | `src/rhythm.rs:70` | length of the live onset history [the length of the onset history that only tempo and the clock read: bpm/beat/confidence (masked)]: `src/rhythm.rs:194` (new) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `TEMPO_WINDOW_SECONDS` | visualizer | `src/rhythm.rs:72` | span of the history the live tempo reads [bpm/beat/confidence (masked)]: `src/rhythm.rs:409` (estimate_tempo) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `TEMPO_MIN_SECONDS` | visualizer | `src/rhythm.rs:74` | history needed before the live tempo is estimated [bpm/beat/confidence (masked)]: `src/rhythm.rs:404` (estimate_tempo) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `TEMPO_EVERY` | visualizer | `src/rhythm.rs:76` | hops between live tempo estimates [bpm/beat/confidence (masked)]: `src/rhythm.rs:346` (step) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MIN_BPM` | visualizer | `src/rhythm.rs:77` | slowest live tempo (the longest lag) [bpm/beat/confidence (masked)]: `src/rhythm.rs:432` (estimate_tempo) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MAX_BPM` | visualizer | `src/rhythm.rs:78` | fastest live tempo (the shortest lag) [bpm/beat/confidence (masked)]: `src/rhythm.rs:431` (estimate_tempo) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `PRIOR_BPM` | visualizer | `src/rhythm.rs:81` | centre of the live tempo prior [bpm/beat/confidence (masked)]: `src/rhythm.rs:506` (tempo_score) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `PRIOR_OCTAVES` | visualizer | `src/rhythm.rs:82` | width of the live tempo prior in octaves [bpm/beat/confidence (masked)]: `src/rhythm.rs:506` (tempo_score) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MULTIPLES` | visualizer | `src/rhythm.rs:86` | multiples of a live lag scored, with their weights [bpm/beat/confidence (masked)]: `src/rhythm.rs:492` (tempo_score) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `SAME_TEMPO` | visualizer | `src/rhythm.rs:88` | lag ratio under which two live tempi are the same [bpm/beat/confidence (masked)]: `src/rhythm.rs:454` (estimate_tempo +2) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `KEEP_SHARE` | visualizer | `src/rhythm.rs:90` | share of the best score a current live tempo keeps to stay [bpm/beat/confidence (masked)]: `src/rhythm.rs:465` (estimate_tempo) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `RIVAL_ESTIMATES` | visualizer | `src/rhythm.rs:92` | estimates in a row that a rival tempo needs to take over [bpm/beat/confidence (masked)]: `src/rhythm.rs:474` (estimate_tempo) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `TEMPO_FOLLOW` | visualizer | `src/rhythm.rs:94` | how fast the live period follows a new estimate [bpm/beat/confidence (masked)]: `src/rhythm.rs:467` (estimate_tempo) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `COMB_BEATS` | visualizer | `src/rhythm.rs:97` | beats in the phase comb [bpm/beat/confidence (masked)]: `src/rhythm.rs:520` (score_phases) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `COMB_DECAY` | visualizer | `src/rhythm.rs:98` | decay of the comb's weight per beat back [bpm/beat/confidence (masked)]: `src/rhythm.rs:530` (score_phases) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `LOCK_GAIN` | visualizer | `src/rhythm.rs:101` | gain of the phase correction of the live beat clock [bpm/beat/confidence (masked)]: `src/rhythm.rs:619` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `RATE_GAIN` | visualizer | `src/rhythm.rs:102` | gain of the rate correction of the live beat clock [bpm/beat/confidence (masked)]: `src/rhythm.rs:616` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MAX_RATE_CHANGE` | visualizer | `src/rhythm.rs:103` | most the clock's rate changes in one correction [bpm/beat/confidence (masked)]: `src/rhythm.rs:619` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MAX_RATE_DRIFT` | visualizer | `src/rhythm.rs:104` | most the clock's rate drifts from the tempo [bpm/beat/confidence (masked)]: `src/rhythm.rs:618` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `DRIFT_LEAK_SECONDS` | visualizer | `src/rhythm.rs:106` | time constant at which the drift leaks back to 1 [bpm/beat/confidence (masked)]: `src/rhythm.rs:617` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `PHASE_REACH` | visualizer | `src/rhythm.rs:108` | fraction of a beat the clock looks around its expected phase [bpm/beat/confidence (masked)]: `src/rhythm.rs:579` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `RIVAL_PHASE` | visualizer | `src/rhythm.rs:110` | score ratio at which a rival phase beats the near one [bpm/beat/confidence (masked)]: `src/rhythm.rs:595` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `RIVAL_PHASE_SECONDS` | visualizer | `src/rhythm.rs:111` | time a rival phase must lead to take over [bpm/beat/confidence (masked)]: `src/rhythm.rs:597` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `CONFIDENCE_SECONDS` | visualizer | `src/rhythm.rs:113` | time constant of the live confidence [bpm/beat/confidence (masked)]: `src/rhythm.rs:584` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `UNSURE` | visualizer | `src/rhythm.rs:116` | confidence under which the live clock starts to unlock [bpm/beat/confidence (masked)]: `src/rhythm.rs:586` (advance_clock +1) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `UNLOCK_SECONDS` | visualizer | `src/rhythm.rs:118` | time unsure before the clock unlocks [bpm/beat/confidence (masked)]: `src/rhythm.rs:588` (advance_clock) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `ONSET_DECAY_SECONDS` | visualizer | `src/rhythm.rs:121` | decay time of a live onset level (kick, snare, hat) [kick/snare/hat (kept)]: `src/rhythm.rs:321` (step) | no: kick/snare/hat pass through `trusted_rhythm` unchanged |
| `PEAK_DECAY_SECONDS` | visualizer | `src/rhythm.rs:122` | decay time of the peak a live hit is scaled by [kick/snare/hat (kept)]: `src/rhythm.rs:322` (step) | no: kick/snare/hat pass through `trusted_rhythm` unchanged |
| `MIN_PEAK` | visualizer | `src/rhythm.rs:125` | smallest peak a live hit is scaled by [kick/snare/hat (kept)]: `src/rhythm.rs:237` (new), `src/rhythm.rs:337` (step) | no: kick/snare/hat pass through `trusted_rhythm` unchanged |
| `ENERGY_SHORT_SECONDS` | visualizer | `src/rhythm.rs:127` | time constant of the short live power average [energy (kept); `power_short` also gates `audible` of the beat clock (masked)]: `src/rhythm.rs:309` (step) | partly: energy is kept, the clock's use is masked |
| `ENERGY_LONG_SECONDS` | visualizer | `src/rhythm.rs:128` | time constant of the long live power average [energy (kept)]: `src/rhythm.rs:310` (step) | no: energy passes through `trusted_rhythm` unchanged |
| `SILENT_POWER` | visualizer | `src/rhythm.rs:129` | power under which the live energy is 0 and the clock hears nothing [energy (kept) and `audible` of the beat clock (masked)]: `src/rhythm.rs:282` (rhythm), `src/rhythm.rs:582` (advance_clock) | partly: energy is kept, the clock's use is masked |
| `onset event strength` | visualizer | `src/chart.rs:1019` | the strength a scene gets for a low, mid or high chart onset event: `src/chart.rs:1019` (events_in: a low, mid or high onset event's strength is clamped to 0.05..1), read as `ev.strength` by three scenes: Endless Subway (sim.rs, lines 142 and 156), Aquarium (mod.rs, line 252) and Pixel City (schedule.rs, line 153) | no |
| `section accent strength` | visualizer | `src/chart.rs:1032` | the strength a scene gets for a section-start accent event: `src/chart.rs:1032` (events_in: a section start's accent strength is the section energy clamped to 0.5..1), read as `ev.strength` by the same three scenes for the `Accent` kind (EV_ACCENT) | no |
| `feel to tempo, 3 Hz and 7 Hz` | visualizer | `src/scene/signals.rs:320` | the feel values that stand for the slowest and the fastest tempo when no beat is trusted: `src/scene/signals.rs:320` (tempo_from_feel: (feel - 3) / 4 clamped to 0..1; called from `follow` at line 546) | no |

## Live CPU

The `rhythm_bench` gate of the live path (`LiveReplay`: the beat tracker and `scene::audio`, no chart). It is a gate for
any change to `rhythm.rs`, `scene/audio.rs` or `scene/signals.rs`: per setting, mean at most 1.02x, p99 at most 1.05x,
worst frame at most 1.10x, and at 60 fps a p99 of at most 0.25 ms (when the base is above that, the base + 5 %).
Phase 5a changes none of those files (`git diff f57974b46..HEAD` over them is empty) and `live_eval compare` of the two
trees is equal row for row (80 rows, 0 differ); the library files it does change (`median_filter1d`) are not on the
live path. All data below were taken on a machine with other heavy processes running (load average 10 to 38, the
heaviest being CleanMyMac, a `tsc`, and a Python job; none of them mine).

**Preconditions for 5d (Opus R2 waiver condition, enforced by `rhythm_bench verdict` since 5b).** `verdict` now refuses
anything but a complete experiment: 5 distinct paired ABBA rounds, all 8 fixed settings in every run (an empty or short
set is a failure, never "nothing to compare"), the same 10 tracks and the same pinned identity in every run of both
trees. Before 5d gates any change to live code (`rhythm.rs`, `scene/audio.rs`, `scene/signals.rs`) it must first run an
**A/A calibration** (`base` against `base`, 5 paired ABBA rounds, on the same quiet host) and show that the noise floor
clears the gate (median mean ratio <= 1.02, p99 <= 1.05, worst frame <= 1.10 at every setting). An A/A that does not
clear it means the host is too loaded to gate; the A/B run waits.

### History of the measurement (every run is kept)

1. **R1: the lowest of each statistic over 6 interleaved runs** (`rhythm_bench min`). It took statistics of different runs
   apart, and `run --reps` also took the minimum of each field over its repetitions. Result at the time: all ratios
   0.925 to 1.098 (worst frame 1.098 at `44100hz_20fps_steady`), PASS. Superseded: the method is not valid.
2. **R2, first try: 3 paired rounds ABBA, wall time per frame, `--reps 5`** (`rhythm/r2-wall-abba3-failed/`). Verdict
   (median of the 3 paired ratios), RESULT FAIL, load average 25 to 33; round 2 (head first) had the head at 1.15 to 1.37x:

| setting | mean x | p99 x | max x | p99 ms (base, new) |
|---|---|---|---|---|
| 44100hz_20fps_steady | 0.982 | 0.963 | 0.828 | 0.2557, 0.2464 |
| 44100hz_30fps_steady | 0.989 | 0.983 | 1.017 | 0.2435, 0.2409 |
| 44100hz_60fps_backlog | 1.001 | 1.002 | 0.980 | 0.7562, 0.7432 |
| 44100hz_60fps_empty | 1.037 | 1.044 | 1.532 | 0.2200, 0.2295 |
| 44100hz_60fps_steady | 1.000 | 0.996 | 0.971 | 0.2253, 0.2248 |
| 48000hz_20fps_steady | 1.012 | 1.008 | 0.893 | 0.2585, 0.2607 |
| 48000hz_30fps_steady | 1.034 | 1.044 | 0.820 | 0.2434, 0.2547 |
| 48000hz_60fps_steady | 1.001 | 0.998 | 1.322 | 0.2254, 0.2254 |
FAIL 44100hz_60fps_empty: mean 1.037x
FAIL 44100hz_60fps_empty: worst frame 1.532x
FAIL 48000hz_30fps_steady: mean 1.034x
FAIL 48000hz_60fps_steady: worst frame 1.322x

RESULT: FAIL

3. **R2, second try: 5 paired rounds ABBA, CPU time per frame, `--reps 3`** (`rhythm/`), the best pass kept whole.
   `run` now records p50, p99 and max of the thread CPU time of a frame (a busy host cannot stretch it by scheduling
   the thread out) and keeps the wall p99 and max of the same pass in the JSON.

The tree order of each round is ABBA (base head, head base, base head, head base, base head); `rhythm/run.log` has the load
average after each run (10 to 24).

Verdict of the second try (median over 5 rounds of the head / base ratio inside each round):

| setting | mean x | p99 x | max x | p99 ms (base, new) |
|---|---|---|---|---|
| 44100hz_20fps_steady | 0.948 | 0.894 | 0.997 | 0.2883, 0.2589 |
| 44100hz_30fps_steady | 1.000 | 0.995 | 0.949 | 0.2455, 0.2434 |
| 44100hz_60fps_backlog | 0.999 | 1.002 | 0.972 | 0.7420, 0.7432 |
| 44100hz_60fps_empty | 1.022 | 1.038 | 1.039 | 0.2248, 0.2338 |
| 44100hz_60fps_steady | 1.000 | 1.000 | 0.975 | 0.2248, 0.2245 |
| 48000hz_20fps_steady | 1.005 | 1.009 | 0.938 | 0.2598, 0.2608 |
| 48000hz_30fps_steady | 1.001 | 1.000 | 1.007 | 0.2438, 0.2430 |
| 48000hz_60fps_steady | 1.004 | 1.007 | 1.158 | 0.2245, 0.2247 |
FAIL 44100hz_60fps_empty: mean 1.022x
FAIL 48000hz_60fps_steady: worst frame 1.158x

RESULT: FAIL

Per-round ratios of the settings that fail (head / base, rounds 1 to 5):

- `44100hz_60fps_empty` mean: 1.048, 1.022, 0.984, 1.001, 1.365; worst frame: 0.941, 1.039, 1.071, 0.987, 1.201
- `48000hz_60fps_steady` worst frame: 1.039, 1.254, 1.014, 1.158, 1.196

The code on both sides is the same, so the ratios scatter around 1.0 with the load; the mean of the round with 1.365 is
a single loaded run. The gate as pre-registered is not met in these two cells, and this document does not claim it is.

### Raw rounds of the second try (mean is CPU seconds per audio second; p50, p99, max are ms of CPU per frame)

| setting | round | tree | mean | p50 | p99 | max |
|---|---|---|---|---|---|---|
| 44100hz_20fps_steady | 1 | base | 0.00179 | 0.0510 | 0.2883 | 0.3298 |
| 44100hz_20fps_steady | 1 | head | 0.00167 | 0.0457 | 0.2576 | 0.3313 |
| 44100hz_20fps_steady | 2 | base | 0.00211 | 0.0597 | 0.3334 | 0.3999 |
| 44100hz_20fps_steady | 2 | head | 0.00200 | 0.0560 | 0.2953 | 0.3589 |
| 44100hz_20fps_steady | 3 | base | 0.00213 | 0.0598 | 0.3145 | 0.3810 |
| 44100hz_20fps_steady | 3 | head | 0.00168 | 0.0457 | 0.2599 | 0.3260 |
| 44100hz_20fps_steady | 4 | base | 0.00167 | 0.0455 | 0.2575 | 0.3322 |
| 44100hz_20fps_steady | 4 | head | 0.00167 | 0.0458 | 0.2586 | 0.3333 |
| 44100hz_20fps_steady | 5 | base | 0.00167 | 0.0457 | 0.2576 | 0.3197 |
| 44100hz_20fps_steady | 5 | head | 0.00167 | 0.0458 | 0.2589 | 0.3188 |
| 44100hz_30fps_steady | 1 | base | 0.00181 | 0.0358 | 0.2455 | 0.4737 |
| 44100hz_30fps_steady | 1 | head | 0.00180 | 0.0355 | 0.2419 | 0.3117 |
| 44100hz_30fps_steady | 2 | base | 0.00199 | 0.0388 | 0.2655 | 0.3137 |
| 44100hz_30fps_steady | 2 | head | 0.00232 | 0.0463 | 0.3182 | 0.3658 |
| 44100hz_30fps_steady | 3 | base | 0.00219 | 0.0435 | 0.2977 | 0.3727 |
| 44100hz_30fps_steady | 3 | head | 0.00180 | 0.0356 | 0.2434 | 0.3041 |
| 44100hz_30fps_steady | 4 | base | 0.00180 | 0.0353 | 0.2418 | 0.3130 |
| 44100hz_30fps_steady | 4 | head | 0.00180 | 0.0354 | 0.2405 | 0.2970 |
| 44100hz_30fps_steady | 5 | base | 0.00180 | 0.0356 | 0.2433 | 0.3103 |
| 44100hz_30fps_steady | 5 | head | 0.00181 | 0.0357 | 0.2435 | 0.2962 |
| 44100hz_60fps_backlog | 1 | base | 0.00197 | 0.0247 | 0.7416 | 1.1660 |
| 44100hz_60fps_backlog | 1 | head | 0.00196 | 0.0247 | 0.7422 | 1.1948 |
| 44100hz_60fps_backlog | 2 | base | 0.00278 | 0.0358 | 0.8487 | 1.6555 |
| 44100hz_60fps_backlog | 2 | head | 0.00281 | 0.0360 | 0.9333 | 1.5422 |
| 44100hz_60fps_backlog | 3 | base | 0.00205 | 0.0260 | 0.7803 | 1.1321 |
| 44100hz_60fps_backlog | 3 | head | 0.00196 | 0.0247 | 0.7417 | 1.1000 |
| 44100hz_60fps_backlog | 4 | base | 0.00197 | 0.0247 | 0.7414 | 1.1868 |
| 44100hz_60fps_backlog | 4 | head | 0.00196 | 0.0247 | 0.7432 | 1.0768 |
| 44100hz_60fps_backlog | 5 | base | 0.00197 | 0.0247 | 0.7420 | 1.1596 |
| 44100hz_60fps_backlog | 5 | head | 0.00268 | 0.0350 | 0.9327 | 1.4097 |
| 44100hz_60fps_empty | 1 | base | 0.00224 | 0.0247 | 0.2252 | 0.3060 |
| 44100hz_60fps_empty | 1 | head | 0.00235 | 0.0264 | 0.2338 | 0.2881 |
| 44100hz_60fps_empty | 2 | base | 0.00306 | 0.0349 | 0.3066 | 0.3745 |
| 44100hz_60fps_empty | 2 | head | 0.00312 | 0.0353 | 0.3291 | 0.3890 |
| 44100hz_60fps_empty | 3 | base | 0.00227 | 0.0252 | 0.2248 | 0.2957 |
| 44100hz_60fps_empty | 3 | head | 0.00223 | 0.0246 | 0.2243 | 0.3168 |
| 44100hz_60fps_empty | 4 | base | 0.00223 | 0.0246 | 0.2233 | 0.3109 |
| 44100hz_60fps_empty | 4 | head | 0.00223 | 0.0247 | 0.2226 | 0.3070 |
| 44100hz_60fps_empty | 5 | base | 0.00224 | 0.0247 | 0.2245 | 0.3331 |
| 44100hz_60fps_empty | 5 | head | 0.00305 | 0.0348 | 0.3263 | 0.4001 |
| 44100hz_60fps_steady | 1 | base | 0.00220 | 0.0247 | 0.2248 | 0.3107 |
| 44100hz_60fps_steady | 1 | head | 0.00220 | 0.0247 | 0.2235 | 0.3073 |
| 44100hz_60fps_steady | 2 | base | 0.00297 | 0.0348 | 0.3070 | 0.3977 |
| 44100hz_60fps_steady | 2 | head | 0.00299 | 0.0350 | 0.3086 | 0.3878 |
| 44100hz_60fps_steady | 3 | base | 0.00264 | 0.0304 | 0.2664 | 0.3587 |
| 44100hz_60fps_steady | 3 | head | 0.00220 | 0.0247 | 0.2245 | 0.2988 |
| 44100hz_60fps_steady | 4 | base | 0.00220 | 0.0247 | 0.2230 | 0.3102 |
| 44100hz_60fps_steady | 4 | head | 0.00220 | 0.0248 | 0.2237 | 0.2961 |
| 44100hz_60fps_steady | 5 | base | 0.00221 | 0.0247 | 0.2248 | 0.3004 |
| 44100hz_60fps_steady | 5 | head | 0.00221 | 0.0247 | 0.2248 | 0.2996 |
| 48000hz_20fps_steady | 1 | base | 0.00169 | 0.0463 | 0.2588 | 0.3434 |
| 48000hz_20fps_steady | 1 | head | 0.00168 | 0.0463 | 0.2572 | 0.3118 |
| 48000hz_20fps_steady | 2 | base | 0.00231 | 0.0654 | 0.3584 | 0.4023 |
| 48000hz_20fps_steady | 2 | head | 0.00236 | 0.0690 | 0.3650 | 0.4285 |
| 48000hz_20fps_steady | 3 | base | 0.00189 | 0.0531 | 0.2799 | 0.3376 |
| 48000hz_20fps_steady | 3 | head | 0.00169 | 0.0463 | 0.2587 | 0.3168 |
| 48000hz_20fps_steady | 4 | base | 0.00168 | 0.0463 | 0.2585 | 0.3342 |
| 48000hz_20fps_steady | 4 | head | 0.00169 | 0.0465 | 0.2608 | 0.3107 |
| 48000hz_20fps_steady | 5 | base | 0.00170 | 0.0472 | 0.2598 | 0.3539 |
| 48000hz_20fps_steady | 5 | head | 0.00188 | 0.0523 | 0.2778 | 0.3590 |
| 48000hz_30fps_steady | 1 | base | 0.00181 | 0.0359 | 0.2421 | 0.3378 |
| 48000hz_30fps_steady | 1 | head | 0.00181 | 0.0360 | 0.2420 | 0.3073 |
| 48000hz_30fps_steady | 2 | base | 0.00248 | 0.0500 | 0.3435 | 0.4106 |
| 48000hz_30fps_steady | 2 | head | 0.00252 | 0.0512 | 0.3455 | 0.4134 |
| 48000hz_30fps_steady | 3 | base | 0.00200 | 0.0388 | 0.2578 | 0.3400 |
| 48000hz_30fps_steady | 3 | head | 0.00181 | 0.0359 | 0.2429 | 0.3039 |
| 48000hz_30fps_steady | 4 | base | 0.00181 | 0.0360 | 0.2438 | 0.2870 |
| 48000hz_30fps_steady | 4 | head | 0.00181 | 0.0359 | 0.2430 | 0.3245 |
| 48000hz_30fps_steady | 5 | base | 0.00182 | 0.0362 | 0.2435 | 0.2999 |
| 48000hz_30fps_steady | 5 | head | 0.00211 | 0.0415 | 0.2800 | 0.3415 |
| 48000hz_60fps_steady | 1 | base | 0.00220 | 0.0247 | 0.2231 | 0.2990 |
| 48000hz_60fps_steady | 1 | head | 0.00221 | 0.0248 | 0.2247 | 0.3106 |
| 48000hz_60fps_steady | 2 | base | 0.00301 | 0.0352 | 0.3064 | 0.3851 |
| 48000hz_60fps_steady | 2 | head | 0.00313 | 0.0359 | 0.3649 | 0.4827 |
| 48000hz_60fps_steady | 3 | base | 0.00236 | 0.0270 | 0.2356 | 0.2819 |
| 48000hz_60fps_steady | 3 | head | 0.00221 | 0.0248 | 0.2240 | 0.2858 |
| 48000hz_60fps_steady | 4 | base | 0.00221 | 0.0248 | 0.2243 | 0.3025 |
| 48000hz_60fps_steady | 4 | head | 0.00221 | 0.0248 | 0.2227 | 0.3502 |
| 48000hz_60fps_steady | 5 | base | 0.00221 | 0.0248 | 0.2245 | 0.2954 |
| 48000hz_60fps_steady | 5 | head | 0.00283 | 0.0327 | 0.3027 | 0.3533 |

### Raw rounds of the first R2 try (wall time per frame)

| setting | round | tree | mean | p50 | p99 | max |
|---|---|---|---|---|---|---|
| 44100hz_20fps_steady | 1 | base | 0.00168 | 0.0460 | 0.2584 | 0.4006 |
| 44100hz_20fps_steady | 1 | head | 0.00167 | 0.0457 | 0.2547 | 0.5464 |
| 44100hz_20fps_steady | 2 | base | 0.00167 | 0.0457 | 0.2557 | 0.3810 |
| 44100hz_20fps_steady | 2 | head | 0.00164 | 0.0450 | 0.2464 | 0.3154 |
| 44100hz_20fps_steady | 3 | base | 0.00169 | 0.0464 | 0.2542 | 0.5109 |
| 44100hz_20fps_steady | 3 | head | 0.00163 | 0.0446 | 0.2441 | 0.3465 |
| 44100hz_30fps_steady | 1 | base | 0.00180 | 0.0358 | 0.2435 | 0.3568 |
| 44100hz_30fps_steady | 1 | head | 0.00180 | 0.0355 | 0.2393 | 0.5031 |
| 44100hz_30fps_steady | 2 | base | 0.00209 | 0.0386 | 0.4442 | 6.4020 |
| 44100hz_30fps_steady | 2 | head | 0.00206 | 0.0398 | 0.2692 | 0.4247 |
| 44100hz_30fps_steady | 3 | base | 0.00182 | 0.0360 | 0.2410 | 0.4945 |
| 44100hz_30fps_steady | 3 | head | 0.00180 | 0.0358 | 0.2409 | 0.5031 |
| 44100hz_60fps_backlog | 1 | base | 0.00197 | 0.0248 | 0.7411 | 1.1041 |
| 44100hz_60fps_backlog | 1 | head | 0.00197 | 0.0249 | 0.7426 | 1.0816 |
| 44100hz_60fps_backlog | 2 | base | 0.00200 | 0.0254 | 0.7562 | 1.1995 |
| 44100hz_60fps_backlog | 2 | head | 0.00240 | 0.0310 | 0.8619 | 1.3261 |
| 44100hz_60fps_backlog | 3 | base | 0.00235 | 0.0307 | 0.8207 | 1.3425 |
| 44100hz_60fps_backlog | 3 | head | 0.00197 | 0.0250 | 0.7432 | 1.1165 |
| 44100hz_60fps_empty | 1 | base | 0.00220 | 0.0245 | 0.2200 | 0.2975 |
| 44100hz_60fps_empty | 1 | head | 0.00228 | 0.0253 | 0.2295 | 0.5378 |
| 44100hz_60fps_empty | 2 | base | 0.00226 | 0.0253 | 0.2230 | 0.4622 |
| 44100hz_60fps_empty | 2 | head | 0.00260 | 0.0292 | 0.2652 | 0.4145 |
| 44100hz_60fps_empty | 3 | base | 0.00219 | 0.0245 | 0.2183 | 0.3116 |
| 44100hz_60fps_empty | 3 | head | 0.00224 | 0.0248 | 0.2236 | 0.4774 |
| 44100hz_60fps_steady | 1 | base | 0.00221 | 0.0248 | 0.2253 | 0.5012 |
| 44100hz_60fps_steady | 1 | head | 0.00221 | 0.0249 | 0.2245 | 0.4866 |
| 44100hz_60fps_steady | 2 | base | 0.00221 | 0.0249 | 0.2247 | 0.4884 |
| 44100hz_60fps_steady | 2 | head | 0.00315 | 0.0355 | 0.3294 | 0.5832 |
| 44100hz_60fps_steady | 3 | base | 0.00224 | 0.0253 | 0.2257 | 0.5332 |
| 44100hz_60fps_steady | 3 | head | 0.00221 | 0.0250 | 0.2248 | 0.4630 |
| 48000hz_20fps_steady | 1 | base | 0.00169 | 0.0467 | 0.2587 | 0.3171 |
| 48000hz_20fps_steady | 1 | head | 0.00171 | 0.0474 | 0.2607 | 0.5424 |
| 48000hz_20fps_steady | 2 | base | 0.00167 | 0.0460 | 0.2547 | 0.4763 |
| 48000hz_20fps_steady | 2 | head | 0.00226 | 0.0655 | 0.3570 | 0.4255 |
| 48000hz_20fps_steady | 3 | base | 0.00169 | 0.0466 | 0.2585 | 0.5332 |
| 48000hz_20fps_steady | 3 | head | 0.00169 | 0.0467 | 0.2564 | 0.3266 |
| 48000hz_30fps_steady | 1 | base | 0.00182 | 0.0362 | 0.2438 | 0.5447 |
| 48000hz_30fps_steady | 1 | head | 0.00188 | 0.0375 | 0.2547 | 0.4820 |
| 48000hz_30fps_steady | 2 | base | 0.00183 | 0.0359 | 0.2411 | 0.5987 |
| 48000hz_30fps_steady | 2 | head | 0.00251 | 0.0513 | 0.3459 | 0.4700 |
| 48000hz_30fps_steady | 3 | base | 0.00182 | 0.0361 | 0.2434 | 0.4979 |
| 48000hz_30fps_steady | 3 | head | 0.00182 | 0.0363 | 0.2420 | 0.4085 |
| 48000hz_60fps_steady | 1 | base | 0.00221 | 0.0249 | 0.2254 | 0.3370 |
| 48000hz_60fps_steady | 1 | head | 0.00221 | 0.0250 | 0.2232 | 0.5248 |
| 48000hz_60fps_steady | 2 | base | 0.00224 | 0.0254 | 0.2240 | 0.4647 |
| 48000hz_60fps_steady | 2 | head | 0.00301 | 0.0353 | 0.3054 | 0.4531 |
| 48000hz_60fps_steady | 3 | base | 0.00221 | 0.0249 | 0.2258 | 0.3636 |
| 48000hz_60fps_steady | 3 | head | 0.00221 | 0.0250 | 0.2254 | 0.4806 |

## V3

Pending 5d (design 5.3): the chart notes, `CHART_NOTE_MIN` and `NOTE_GAP`, on SMD (25 dev tracks),
pre-registration pending.

## L4

Pending 5d (design 5.4): the live notes, `NOTE_RISE`, `NOTE_SLOW`, `LEVEL_ATTACK`, `LEVEL_RELEASE`
and `LEVEL_AVERAGE`, through `live_eval`, pre-registration pending.
