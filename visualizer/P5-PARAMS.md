# P5-PARAMS: the Phase 5 record of the `none` rows of `visualizer`

The record that the `evidence` of a row of `P5_MIGRATION` (`tests/ledger.rs`) points to. phase5-design.md (TASK-4.39 Phase 5, v2), section numbers below refer to it.
At Phase 5a this file is a skeleton: each section says what later fills it, and
`tests/ledger.rs` is the analyzer's twin in what it checks of an anchor. The only section with data
at 5a is `#audit`.

## Guards

Phase 5b-2 (design 3.2), tightened in R2. A guard rejects or neutralises an input outside the musical
domain; the four conditions of G2 are met for each row of the table: a domain interval with an objective
citation, a unit test that pins both ends, a test through the real consumer, and the counts of a dev replay.

R2 retires four guards to `none (no truth: clock control)`: `SEEK_THRESHOLD`, `HIT_MAX_FRAME`,
`MAX_WALL_DT` and `MAX_JUMP`. Each of them is a threshold on how a song position or a frame time moves
(what is a seek, a stall or a pause). The player accepts any seek position, so there is no objective
boundary between a normal frame and a seek, and the old "a seek is taken as 5 s" bounds were assumptions.
Their unit tests stay as regression tests of today's behaviour, not as guard evidence, and their
probes are removed. `MAX_WALL_DT` has no objective bound either, so it is retired too.

How the counts are made (`scene/inputs.rs` test `dev_guard_counts`, run by hand on the 864 dev charts
of the `eval` dump `/Volumes/SSD2T2/tmp/viz-arch/p5a-base/none/eval/charts`; the raw result is
`/Volumes/SSD2T2/tmp/viz-arch/p5b-work/guards/visualizer-r2.json`):

- every chart goes through `Chart::from_analysis`, `encode` and `Chart::decode` (`MOTION_OCTAVE_MAX`);
- every built-in scene is parsed (`MAX_OPTIONS`).

A `#[cfg(test)]` probe (`src/probe.rs`) sits before each comparison and counts how often it ran
(executions) and how often it took the guard branch (triggers); the production build has none of it.

| constant | value | domain interval | unit and consumer tests | dev executions | dev triggers |
|---|---|---|---|---|---|
| `MOTION_OCTAVE_MAX` | 3 | [1, 126] octaves: the analyzer writes -1, 0 or 1 (`chart.rs:344`), so 1 is the largest a chart can say; 126 is the symmetric bound of the normal `f32` exponents (`2^127` is still normal), not the largest octave the consumer can use: `follow_tempo` computes `grid * 2f64.powi(octave)` and stores an `f32` (`signals.rs:550` to `:497`), which is infinite from octave 121 on at 220 BPM, so the consumer's own upper end is 120 there. All 864 dev charts have a value of 0. A corrupt file can say any `i32` | `motion_octave_guard_bounds` (1, -1, 3 and -3 decoded; 4, -4, 126, -126, 127 and -127 refused; `2^-126` is the last normal `f32`; the test also holds that `220 * 2^120` is a finite `f32` and `220 * 2^121` is infinite), through `Chart::decode`; the existing test that refuses the extremes of `i32` | 864 | 0 |
| `MAX_OPTIONS` | 64 | [5, 2^24]: the largest `pick` of a built-in scene has 5 options (the peak of the replay, over the 4 `pick` binds of the built-in scenes); an index is a `u32` read from an `f32`, exact up to 2^24 | `max_options_guard_bounds` (5 and 64 accepted; 65, 0, 1.5, -3, 16777216 = 2^24 and 16777218 = 2^24 + 2 refused; 2^24 + 1 is not an `f32`, it rounds to 2^24), through `Evaluator::new` | 4 `pick` binds | 0 |

`SILENT_POWER` (`rhythm.rs`) is not a guard, by the rule of design 4.4: it gates `energy`, which the
live path uses. `silent_power_decides_the_energy_at_a_fade_in` shows that the series steps from exactly 0
to a positive value where the long power average crosses it (by about 0.2 in a 6 s fade-in and about 0.1 in
a song that starts at once, against an energy of about 1 for a steady song). The threshold changes the
live output on normal audio, so the row stays `none (no truth: silence)`.

## E-trace

The criterion of design 3.4: every consumer of the value only shapes something already decided (an easing or decay, a display floor or range, a mapping from a measured level to a visual pace or intensity). It fails when a consumer decides whether, or when, an onset, hit, note, impact, silence, beat, lock or section is emitted, or sets the song time used for lookups.

How the trace was made. For each value: every use in `src/` (by name), the field it ends in (`MusicValues` or a chart event), every source of `src/bind/sources.rs` that reads the field, every `[[bind]]` of `runtime.toml` and of the 11 shipped `scene.toml` files that reads such a source (with its `how` and `when`), and every comparison a shipped scene's Rust state makes on the input the bind feeds. A consumer that is a scene's own visual choice (a mood, a pose, a pace, a size) is a consumer that "shapes"; the event sets of the criterion are the ones `Signals` and `Chart` emit. Open to a scene a user writes: an event source can always be read with a `when.strength`, and a `level` source can be compared in a scene's code; the trace covers the shipped files, and the owner's hand test (O3) covers the look. Result: 10 rows pass, 1 fails (`AUDIBLE_FULL`). `onset event strength` was a row of this table at 5b-4 and is retired in R2 to `none (no truth: drum onsets)`: `endless_subway/sim.rs:142` decides a snare by `ev.strength < 0.25`, so the value reaches a drum decision, and the earlier argument that the floor lies below that filter did not hold for the bind of the value (the clamp sets what is compared).

| row | value | consumers | what they decide | verdict |
|---|---|---|---|---|
| `LEVEL_RANK` | 0.5 | `section_level` (`chart.rs:72`) → `Signals::level` (`signals.rs:658`, `m.level` at 513) and `SongSection.level` (`chart.rs:719`) → `Decider::tier_at` (`bind/runtime.rs:710`; `director.rs:503`, `looks.rs:218`, `plan.rs:183`), `last_chance` (`chart.rs:93`), the `level` source (`bind/sources.rs:229`) | the tier (quiet, normal, high) of a section: how often the director cuts, which shot sizes and looks are wanted. Which section gets a promised shot or look. The scenes' `level` input (a mood in `paperclip.rs:734`). It emits no onset, hit, note, impact, silence, beat, lock or section, and sets no song time | passes: shapes the director's own scheduling and the look |
| `LEVEL_MEMORY` | 180 s | `Signals::level` (`signals.rs:661`), the forgetting of the heard-level histogram that gives the live `rank` | only the live `rank`, so only `level` above. `drive` and the hit, note and impact gates do not read the histogram (`drive` is made in `follow_energy`, `signals.rs:620`) | passes |
| `INTENSITY_ENERGY_FLOOR` | 0.6 | `follow_energy` (`signals.rs:641-645`), without a chart only; the `intensity` source (`bind/sources.rs:218`) and the input `intensity` (`inputs.rs:205`) | `self.intensity`, eased by `INTENSITY_SMOOTH`: 10 of the 11 shipped scenes bind it with `follow` to their `energy` input (a scale of motion and light), `course.amount` follows it (`runtime.toml:147`). `drive`, which gates the impacts (`signals.rs:794`), reads the loudness, not `intensity`. `endless_subway/sim.rs:177` calls the live grid `silent` where the input is 0.01 or less, and only to choose the strength of the beats it still makes (0.5, 0.3, 0.35); the beats are made in either case | passes |
| `INTENSITY_ENERGY_SPAN` | 1.0 | as `INTENSITY_ENERGY_FLOOR` | as `INTENSITY_ENERGY_FLOOR` | passes |
| `NOTE_MIN_STRENGTH` | 0.4 | `Signals::notes` (`signals.rs:752`): the lower clamp of the strength of a live note; `self.note` (`signals.rs:760`), the `notes` and `note` sources (`bind/sources.rs:320,327`) | the strength of a note. The note comes before the clamp: the rise against `NOTE_RISE` (`signals.rs:745`) and the gap `NOTE_GAP` decide it. The two scenes that bind `notes` (`bellamy`, `emoji-tunnel`) give no `when.strength`, so every note counts and its strength only scales the effect | passes (a scene that sets `when.strength` of `notes` at 0.4 or less would be a consumer that filters) |
| `BAND_ATTACK` | 0.03 s | `follow_bands` (`signals.rs:769-779`), the displayed `band_low`, `band_mid`, `band_high` (`m.band_*` at 519-521) and `follow_flow` (`signals.rs:601-604`, `m.flow` at 524) | the easing of the bands and of `flow`. `notes` read the raw `m.mids` (`signals.rs:741`), `impacts` the raw `m.low` or `rhythm.kick` (`signals.rs:786-788`), so no event reads the smoothed bands. The shipped scenes bind the bands with `follow` only; no scene binds `flow` | passes |
| `BAND_RELEASE` | 0.2 s | as `BAND_ATTACK` | as `BAND_ATTACK` | passes |
| `AUDIBLE_FULL` | 0.25 | `audible` (`bind/sources.rs:25`) → the `audible` input of `armillary`, `crt-wall`, `emoji-tunnel`, `growth`, `neon-street`, `paperclip` and `torii-sea` | `heard = audible > 0.3` (`armillary.rs:756`, `crt_wall.rs:758`, `emoji_tunnel.rs:782`, `neon_street.rs:729`): a discrete move or a beat step is made only while it holds. So the value decides at which loudness the scenes treat the music as silent | fails: it decides silence, so the row is `none (no truth: silence)` |
| `director.cadence.below` | 0.35 | `Decider::tier_at` (`bind/runtime.rs:710`) → `tier` (`runtime.rs:700`) | the tier: `seconds`, `sizes`, `suits` (class E rows of this file) | passes: the cut interval and the look are the director's own scheduling; the tier emits none of the events of the criterion |
| `director.cadence.above` | 0.71 | as `below` | as `below` | passes |
| `section accent strength` | clamp(0.5, 1.0) | `Chart::events_in` (`chart.rs:1167`), the accent events of the three scenes above | the strength of a section start's accent. No shipped scene filters an accent by its strength (`.max(0.1)` or `clamp(0.1, 1.0)` only). The section itself is emitted by the chart, not by this clamp | passes |

The cadence rows `seconds`, `gap` and `lead` of the same file are already class E (Phase 4); the two thresholds here are the ones that choose the tier they apply to.

### The invariance replays (R2, redone)

The replay of 5b-4 was invalid: its script ran BSD `sed -i -e`, which took `-e` as the backup suffix, so the constants never changed and the "0 differ" was a run of an unchanged binary against itself. It is redone, one value at a time, by `/Volumes/SSD2T2/tmp/viz-arch/p5b-r2-inv/inv2.py`. For each value and each factor (x1/2, x2) the script: (1) edits the constant with python in a scratch worktree `wt-viz-inv2` at `a8a2469ec` (the head that has the `--events` digest; `signals.rs` and `chart.rs` are the same at the R2 head); (2) asserts that `git diff --stat` is not empty, that the old and the new literal are in the diff, and that the rebuilt `live_eval` binary has another SHA-256 than the base (and `plan_eval` too, where a `plan_eval` run is made); (3) runs and restores the tree. The proof of each run is `diffstat-<value>-<half|double>.txt` (diffstat and the zero-context diff) and `proof-<...>.json` (old and new value, binary hashes) in `/Volumes/SSD2T2/tmp/viz-arch/p5b-r2-inv/`, every diffstat of the 20 runs is `1 file changed, 1 insertion(+), 1 deletion(-)` (`signals.rs`, `chart.rs` or `runtime.toml`), the log is `inv2.log`, and the comparison is `inv2_cmp.py` (`result.txt`, `result.json`). The script requires the changed binary of the tool that is run: for the live values the `live_eval` binary (the `plan_eval` binary of `INTENSITY_ENERGY_FLOOR` half is byte-identical to the base, as that value is not reached by it, which stopped the first run of the script until the assertion was narrowed to the tool that is run); for `LEVEL_RANK` and the cadence values both.

**Live path (`live_eval run --events`, 16 tracks (`bench-tracks.txt`) x 8 settings = 128 rows, `live/same.json` regenerated by the base binary).** `--events` adds to each row `events.decisions`, the SHA-256 of the five event counts of every frame (`hits`, `notes`, `impacts`, `cues`, `beats`: so of the frame of every one of them), the totals of `impacts` and `cues`, and `shape`, the SHA-256 of `level`, `intensity`, `drive`, the three smoothed bands, `flow`, `note`, `hit`, `impact` and `cue` of every frame. Rows that differ from `same` (half/double):

| value | rows | decisions differ | totals differ (hits, notes, impacts, cues) | shape differs |
|---|---|---|---|---|
| `BAND_ATTACK` | 128 | 0/0 | 0/0 | 128/128 |
| `BAND_RELEASE` | 128 | 0/0 | 0/0 | 128/128 |
| `INTENSITY_ENERGY_FLOOR` | 128 | 0/0 | 0/0 | 128/128 |
| `INTENSITY_ENERGY_SPAN` | 128 | 0/0 | 0/0 | 128/128 |
| `NOTE_MIN_STRENGTH` | 128 | 0/0 | 0/0 | 0/128 |
| `LEVEL_MEMORY` | 128 | 0/0 | 0/0 | 128/128 |
| `LEVEL_RANK` | 128 | 0/0 | 0/0 | 128/128 |

Result: **no value changes any hit, note, impact, cue or beat in any frame of any of the 128 rows, at half or at twice**, while the shape digest moves in all 128 rows for every value but one: the perturbation took effect. The exception is `NOTE_MIN_STRENGTH` at half (0.2): it moves no row (0 of 128), so in these 128 rows the lower clamp of 0.2 never took effect on a note; at twice (0.8) it moves all 128. So half is an equal run and not a proof, and twice is the proof. `LEVEL_RANK` has no chart in `live_eval`, so this run is the `section_level` call of the no-chart branch (`signals.rs:665-685`); the raw rhythm and the masked rhythm digests are equal for every value (the beat tracker is not touched), and so is the `music` digest of 5a (hits, notes and energy). No value falls back to `none`.

**Chart side (`plan_eval`, the 864 dev charts of `p5a-base/none/eval`, 5 seeds, `--effects always`, the run `plan/same` made by the base binary).** The decision columns compared are the series `hits`, `impacts`, `notes`, `cues` and `locked` of every track, and the row's `hits`, `hits_max_per_s`, `chart.sections`, `moments_strong` and the Pixel City event counts (`beat`, `low`, `mid`, `high`, `accent`: the beats and the sections). The cuts are recorded apart. `director.cadence.below` and `above` are edited in `runtime.toml` (read by `include_bytes!`). Tracks that differ (half/double):

| value | tracks | decision series differ | hits, sections, Pixel City events differ | shape series differ | tracks with other cuts |
|---|---|---|---|---|---|
| `LEVEL_RANK` | 864 | 0/0 | 0/0 | 0/0 | 49/55 |
| `director.cadence.below` | 864 | 0/0 | 0/0 | 0/0 | 29/320 |
| `director.cadence.above` | 864 | 0/0 | 0/0 | 0/0 | 607/72 |

Result: **no decision column of any of the 864 tracks changes, at half or at twice, for any of the three**; what changes is the number of cuts (the director's own scheduling, which the criterion lets a tier shape). `LEVEL_RANK` and the cadence values move 29 to 607 tracks' cuts, so the perturbation took effect. The `level` series of the plan does not move for `LEVEL_RANK` (the section tier it makes is used by the director, not by the signals' `level` in chart mode). `section accent strength` has no replay: it only sets the strength of an accent that `events_in` emits for a section start, which the chart decides; the trace above rests on the code. `AUDIBLE_FULL` was not replayed: it fails the trace.

## Residual

Phase 5b rewrites every row that no data and no trace can move as `none (<reason>)`: its destination in `P5_MIGRATION` is `keep-none(<reason>)`, and the class cell of `PARAMS.md` says the same reason. The note of each row says which data, or which decision, would lift it, and the table below groups the rows by reason. Rows still `keep-none("pending")` are the class D candidates of 5c and 5d (and the rows of the other crate's `Dc` list), which wait for their sweeps.

| reason | rows | what would lift them |
|---|---|---|
| no truth: silence | 3: `SILENT_SPAN`, `AUDIBLE_FULL`, `SILENT_POWER` | Lifted by licensed audio with annotated silent spans and fades, so that a silence decision could be scored. |
| no truth: lift/energy | 7: `CUE_LIFT`, `IMPACT_LEVEL`, `IMPACT_DRIVE`, `IMPACT_GAP`, `LEVEL_BINS`, `ENERGY_SHORT_SECONDS`, `ENERGY_LONG_SECONDS` | Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| no truth: clock control | 8: `TEMPO_STEP`, `TEMPO_EXACT`, `CLOCK_ARRIVED`, `CLOCK_PULL`, `SEEK_THRESHOLD`, `HIT_MAX_FRAME`, `MAX_WALL_DT`, `MAX_JUMP` | Lifted by recorded play sessions with a known song position, to score the played clock against. The last four were guards at 5b-2 and are retired in R2: the player accepts any seek position, so there is no objective boundary between a normal frame and a seek or a stall. |
| no truth: drum onsets | 1: `onset event strength` | Lifted by licensed drum onset annotations (kick, snare, hat) scored through the scenes, because `endless_subway/sim.rs:142` decides a snare by `ev.strength < 0.25`. |
| no truth: live feel | 3: `FEEL_WINDOW`, `FEEL_RATE`, `FEEL_EVERY` | Lifted by a truth for the live modulation feel (a rate annotated per passage). |
| no truth: live onsets | 13: `LIVE_HIT_MIN`, `FFT_SIZE`, `scene/audio.rs::BANDS`, `HOPS_PER_SECOND`, `WINDOW_SECONDS`, `FLUX_LAG`, `rhythm.rs::BANDS`, `COMPRESSION`, `FLUX_FLOOR`, `FLUX_AVERAGE_SECONDS`, `ONSET_DECAY_SECONDS`, `PEAK_DECAY_SECONDS`, `MIN_PEAK` | Lifted by onset annotations scored through `live_eval`, the live path. |
| no truth: lead stream | 1: `CHART_HIT_MIN` | Lifted by annotations of which stream leads each passage, so that a lead decision could be scored. |
| no truth: lock | 2: `LOCK_BEATS`, `LOCK_SMOOTH` | Lifted only by a valid per-frame lock target, which does not exist in chart mode (`raw` is true on any beat grid). |
| diagnosed, not tuned: feel to tempo (O9) | 3: `TEMPO_FEEL_SLOW`, `TEMPO_FEEL_FAST`, `feel to tempo, 3 Hz and 7 Hz` | P5 reports only the incumbent's out-of-fold error on dev; the four parameters of the map are collinear and the `plan_eval` tempo gates block a fit. |

Total: 43 rows. The 26 rows of the reason `masked in production: trusted_rhythm` (the live tempo and beat clock) were deleted with their code in Phase 5d-0 (Owner decision O6, `#o6`); no row has that reason now.

`AUDIBLE_FULL` is a display candidate that fails the trace of `#e-trace`: `audible` is the gate of the scenes' discrete moves (`heard = audible > 0.3` in `armillary.rs`, `crt_wall.rs`, `emoji_tunnel.rs` and `neon_street.rs`), so the value decides at which loudness the scenes treat the music as silent.

`HISTORY_SECONDS` could not be kept as structural (a longer history read a slow period differently), so it was a masked row, like the tempo rows around it, and went with them at 5d-0 (`#o6`).

`SILENT_POWER` could not be kept as a guard: it changes the energy of fade-ins, which the live path uses (`silent_power_decides_the_energy_at_a_fade_in`, the paragraph under `#guards`). After 5d-0 the energy is the only thing it gates (it also gated the beat clock's `audible`, which is deleted).

## Audit

The usage audit of all 224 IDs of class `none` of Phase 5 (design 5a step 8): 102 of this crate (60
named constants and `runtime.toml` keys and 3 inline rows in scope, and the 39 rows of `rhythm.rs`),
122 of `chart-analyzer` (its table is in `chart-analyzer/P5-PARAMS.md#audit`). Each row says where
the ID is declared, every consumer found by reading the code, and whether production masks it. A
consumer is a line of `src/` that reads the value, one line for each function that reads it (`+n`
counts the other lines of that function). A value that nothing reads says "no consumer found":
that is a candidate for deletion in 5b, and nothing is deleted at 5a. This crate has none.

The live tracker `rhythm.rs` had three of its outputs masked in production at the time of this audit:
`chart::trusted_rhythm` replaces `bpm`, `beat` and `confidence` by the chart's values, or by 0 when there
is no chart, and `kick`, `snare`, `hat` and `energy` pass through (`..live`). Phase 5d-0 (`#o6`) deleted the
26 rows that fed only the masked three, and `PULSE_CONFIDENCE`; their rows below say `deleted` and keep what
the audit found at `5f85f39e8`. The rows of the live code that stays (`HOPS_PER_SECOND` to `SILENT_POWER`)
are read at the head; each feeds `kick`, `snare`, `hat` or `energy` and none is masked.

`tests/ledger.rs::audit_covers_every_frozen_id_once` checks the table: one row per frozen ID, the
`declared at` line holds the name, and every cited consumer line exists and holds the name (for a
`runtime.toml` key, its last part; for an inline row, a number of its value cell).

| ID | crate | declared at (file:line) | consumers (file:line, with what the value controls) | masked in production? |
|---|---|---|---|---|
| `SEEK_THRESHOLD` | visualizer | `src/chart.rs:42` | a song time this far from the shown one is a seek, not a follow (clock): `src/chart.rs:1694` (tick +1) | no |
| `CLOCK_PULL` | visualizer | `src/chart.rs:45` | how strongly the shown song time is pulled to the reported one (clock): `src/chart.rs:1675` (tick) | no |
| `SILENT_LOUDNESS` | visualizer | deleted (was `src/chart.rs:48` at `60f0c667d`) | at that commit: loudness under which a span counts as silent: `src/chart.rs:1305` (silent); deleted in Wave A A2a (a dedup): `silent` reads `chart_analyzer::SILENCE`, the default of `Params::silence` | no |
| `SILENT_SPAN` | visualizer | deleted (was `src/chart.rs:51` at `c0ae77750`) | at that commit: the span of loudness under the silence that made the song silent; deleted in Wave C C1c (`P5-PARAMS.md#wc-c1c`): the chart carries its silent spans | no |
| `LEVEL_RANK` | visualizer | `src/chart.rs:70` | weight of a section's rank against its energy in the section level: `src/chart.rs:75` (section_level) | no |
| `MOTION_OCTAVE_MAX` | visualizer | `src/chart.rs:421` | largest motion octave a decoded chart may carry: `src/chart.rs:747` (decode) | no |
| `CHART_HIT_MIN` | visualizer | `src/scene/signals.rs:26` | chart lead-stream onset strength that makes a hit: `src/scene/signals.rs:192` (chart_onsets) | no |
| `LIVE_HIT_MIN` | visualizer | `src/scene/signals.rs:29` | live onset level that makes a hit: `src/scene/signals.rs:205` (live_onset +1) | no |
| `HIT_MAX_FRAME` | visualizer | `src/scene/signals.rs:32` | largest song-time step in one frame in which hits are still counted: `src/scene/signals.rs:124` (tick +1) | no |
| `TEMPO_STEP` | visualizer | deleted (was `src/scene/signals.rs:230` at `960119f3c`) | at that commit: tempo change that restarts the tempo glide; deleted in Wave C C1b (pre-registered, `P5-PARAMS.md#wc-c1b`): replaced by a share of the tempo, `TEMPO_JND` | no |
| `TEMPO_EXACT` | visualizer | deleted (was `src/scene/signals.rs:233` at `960119f3c`) | at that commit: distance under which the tempo counts as reached; deleted in Wave C C1b (pre-registered, `P5-PARAMS.md#wc-c1b`): replaced by a share of the tempo, `TEMPO_JND` | no |
| `TEMPO_FEEL_SLOW` | visualizer | `src/scene/signals.rs:239` | tempo (bpm) that the slowest feel stands for: `src/scene/signals.rs:457` (tempo_from_feel) | no |
| `TEMPO_FEEL_FAST` | visualizer | `src/scene/signals.rs:240` | tempo (bpm) that the fastest feel stands for: `src/scene/signals.rs:457` (tempo_from_feel) | no |
| `CLOCK_ARRIVED` | visualizer | deleted (was `src/scene/signals.rs:244` at `960119f3c`) | at that commit: distance under which the clock counts as arrived at its target; deleted in Wave C C1b (pre-registered, `P5-PARAMS.md#wc-c1b`): replaced by a Hermite ease that ends on the beat exactly | no |
| `METER_MIN` | visualizer | `src/scene/signals.rs:249` | lowest beats per bar a chart's bar may be clamped to (a mirror of the analyzer's meter range): `src/scene/signals.rs:642` (tick +1) | no |
| `METER_MAX` | visualizer | `src/scene/signals.rs:250` | highest beats per bar a chart's bar may be clamped to (a mirror of the analyzer's meter range): `src/scene/signals.rs:642` (tick +1) | no |
| `LOCK_BEATS` | visualizer | `src/scene/signals.rs:254` | beats without a beat event after which the lock is lost: `src/scene/signals.rs:802` (follow_lock) | no |
| `LOCK_SMOOTH` | visualizer | `src/scene/signals.rs:256` | time constant of the smoothed `locked` value: `src/scene/signals.rs:803` (follow_lock) | no |
| `LEVEL_BINS` | visualizer | deleted (was `src/scene/signals.rs:270` at `960119f3c`) | at that commit: bins of the heard-level history that the level rank reads; deleted in Wave C C1b (pre-registered, `P5-PARAMS.md#wc-c1b`): replaced by a 1024-level time-weighted empirical distribution | no |
| `LEVEL_MEMORY` | visualizer | `src/scene/signals.rs:271` | time constant of the level history's forgetting: `src/scene/signals.rs:397` (LevelHistory::hear) | no |
| `INTENSITY_ENERGY_FLOOR` | visualizer | `src/scene/signals.rs:272` | section energy that reads 0 intensity: `src/scene/signals.rs:831` (follow_energy) | no |
| `INTENSITY_ENERGY_SPAN` | visualizer | `src/scene/signals.rs:273` | section energy span that reads full intensity: `src/scene/signals.rs:831` (follow_energy) | no |
| `CUE_LIFT` | visualizer | `src/scene/signals.rs:276` | rise of the section energy that makes a cue a lift: `src/chart.rs:2289` (`lifts`, which the cue of the signal layer and `Chart::section_lifts` both call) | no |
| `CUE_LOCKED` | visualizer | `src/scene/signals.rs:291` | `locked` above which a cue is on the followed beat (a mirror of `FOLLOWED`): `src/scene/signals.rs:873` (cues) | no |
| `NOTE_RISE` | visualizer | `src/scene/signals.rs:298` | rise of the mids over their slow average that makes a live note: `src/scene/signals.rs:919` (notes +4) | no |
| `NOTE_SLOW` | visualizer | `src/scene/signals.rs:300` | time constant of the slow average of the mids: `src/scene/signals.rs:933` (notes) | no |
| `NOTE_GAP` | visualizer | `src/scene/signals.rs:302` | least time between two notes (chart and live): `src/scene/signals.rs:907` (notes +15) | no |
| `NOTE_MIN_STRENGTH` | visualizer | `src/scene/signals.rs:305` | weakest strength a live note gets: `src/scene/signals.rs:929` (notes) | no |
| `CHART_NOTE_MIN` | visualizer | `src/scene/signals.rs:306` | chart harmonic onset strength that makes a chart note: `src/scene/signals.rs:906` (notes) | no |
| `BAND_ATTACK` | visualizer | `src/scene/signals.rs:314` | attack time of the smoothed band levels: `src/scene/signals.rs:951` (follow_bands) | no |
| `BAND_RELEASE` | visualizer | `src/scene/signals.rs:315` | release time of the smoothed band levels: `src/scene/signals.rs:953` (follow_bands) | no |
| `IMPACT_LEVEL` | visualizer | `src/scene/signals.rs:318` | onset level above which an impact can fire: `src/scene/signals.rs:967` (impacts +1) | no |
| `IMPACT_DRIVE` | visualizer | `src/scene/signals.rs:319` | drive above which an impact can fire: `src/scene/signals.rs:971` (impacts) | no |
| `IMPACT_GAP` | visualizer | `src/scene/signals.rs:320` | least time between two impacts: `src/scene/signals.rs:972` (impacts) | no |
| `PULSE_CONFIDENCE` | visualizer | deleted (was `src/scene/inputs.rs:17` at `5f85f39e8`) | at that commit: live confidence from which the live beat counts as trusted: `src/scene/inputs.rs:321` (beat_trusted); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: `rhythm.confidence` is 0 without a chart after `trusted_rhythm`, so the `>=` never decides there; with a chart `has_chart` short-circuits it |
| `MAX_WALL_DT` | visualizer | `src/scene/signals.rs:58` | longest wall-clock step the fades of the signals take of one frame: `src/scene/signals.rs:631` (Signals::tick), `src/scene/signals.rs:133` (HitCounter::tick) | no |
| `MAX_JUMP` | visualizer | `src/scene/inputs.rs:291` | most beats, bars or sections one frame may cross before the jump is counted as a seek: `src/scene/inputs.rs:297` (tick) | no |
| `FOLLOWED` | visualizer | `src/switching.rs:10` | `locked` above which the beat is followed and `beat_tempo` is used for durations: `src/bind/level.rs:30` (of), `src/bind/runtime.rs:35` (counts_here), `src/bind/runtime.rs:904` (fade_length), `src/course.rs:90` (followed), `src/inspect.rs:545` (of), `src/scene/director.rs:667` (tick), `src/scene/director.rs:997` (enter), `src/switching.rs:46` (beat_seconds) | no |
| `AUDIBLE_FULL` | visualizer | deleted (was `src/bind/sources.rs:21` at `c0ae77750`) | at that commit: the loudness that read as fully audible; deleted in Wave C C1c (`P5-PARAMS.md#wc-c1c`): `audible` is on the scale of the song's 10th percentile | no |
| `SPECTRUM_WIDTH` | visualizer | `src/scene/audio.rs:14` | bins of the display spectrum a scene reads (scene API): `src/scene/audio.rs:197` (new), `src/scene/audio.rs:286` (update +5), `src/scene/mod.rs:921` (downsample_spectrum) | no |
| `SPECTRUM_ROWS` | visualizer | `src/scene/audio.rs:16` | rows of the spectrogram history a scene reads (scene API): `src/scene/audio.rs:197` (new), `src/scene/audio.rs:286` (update) | no |
| `WAVEFORM_WIDTH` | visualizer | `src/scene/audio.rs:17` | samples of the waveform a scene reads (scene API): `src/scene/audio.rs:198` (new), `src/scene/audio.rs:326` (update +1), `src/scene/mod.rs:940` (downsample_waveform) | no |
| `scene/audio.rs::BANDS` | visualizer | `src/scene/audio.rs:26` | edges of the three live level bands (low, mid, high): `src/scene/audio.rs:337` (update) | no |
| `LEVEL_ATTACK` | visualizer | `src/scene/audio.rs:28` | attack time of the live band levels: `src/scene/audio.rs:342` (update) | no |
| `LEVEL_RELEASE` | visualizer | `src/scene/audio.rs:29` | release time of the live band levels: `src/scene/audio.rs:344` (update) | no |
| `LEVEL_AVERAGE` | visualizer | `src/scene/audio.rs:30` | time constant of the live level average that notes read: `src/scene/audio.rs:348` (update) | no |
| `FEEL_WINDOW` | visualizer | `src/scene/audio.rs:33` | span of the live feel measure: `src/scene/audio.rs:100` (push +1) | no |
| `FEEL_EVERY` | visualizer | `src/scene/audio.rs:34` | least time between live feel measures: `src/scene/audio.rs:104` (push) | no |
| `FEEL_RATE` | visualizer | `src/scene/audio.rs:37` | rate the live level change is resampled to for the feel: `src/scene/audio.rs:112` (measure +2) | no |
| `FEEL_FFT` | visualizer | `src/scene/audio.rs:38` | FFT size of the live feel measure: `src/scene/audio.rs:62` (new), `src/scene/audio.rs:112` (measure +1) | no |
| `MAX_OPTIONS` | visualizer | `src/bind/eval.rs:28` | most options a `when.options` may declare: `src/bind/eval.rs:773` (compile +1) | no |
| `moments.strong.strength` | visualizer | `runtime.toml:28` | how strong a cue must be to count as a strong moment: `src/bind/runtime.rs:517` (Trigger::of reads `strength`), `src/bind/runtime.rs:526` (Trigger::fires: a reading at or above it is a strong moment) | no |
| `moments.medium@cues.strength` | visualizer | `runtime.toml:39` | how strong a cue must be to count as a medium moment: `src/bind/runtime.rs:517` (Trigger::of reads `strength`), `src/bind/runtime.rs:526` (Trigger::fires: a cue at or above it is a medium moment) | no |
| `moments.medium@impacts.strength` | visualizer | `runtime.toml:45` | how strong an impact must be to count as a medium moment: `src/bind/runtime.rs:517` (Trigger::of reads `strength`), `src/bind/runtime.rs:526` (Trigger::fires: an impact at or above it is a medium moment) | no |
| `director.cadence.below` | visualizer | `runtime.toml:74` | the section level under which a section is quiet (cut cadence tier): `src/bind/runtime.rs:666` (reads `below`), `src/bind/runtime.rs:718` (tier: a section level below it is quiet) | no |
| `director.cadence.above` | visualizer | `runtime.toml:74` | the section level over which a section is high (cut cadence tier): `src/bind/runtime.rs:666` (reads `above`), `src/bind/runtime.rs:720` (tier: a section level above it is high) | no |
| `director.burst.lift` | visualizer | deleted (was `runtime.toml:113` at `60f0c667d`) | at that commit: the energy lift of the next section that starts a burst of cuts: `src/bind/runtime.rs:693` (reads `lift`), `src/bind/runtime.rs:758`; deleted in Wave A A2a (a dedup): the file leaves `lift` out and `src/bind/runtime.rs` reads `CUE_LIFT` as its default (the key stays for a file that sets it) | no |
| `look.change.strength` | visualizer | `runtime.toml:130` | the cue strength that changes the look at a labelled section: `src/bind/runtime.rs:856` (reads `strength`), `src/bind/runtime.rs:889` (a labelled section cue at or above it changes the look) | no |
| `look.change.strength_unlabelled` | visualizer | `runtime.toml:130` | the cue strength that changes the look at an unlabelled cue: `src/bind/runtime.rs:857` (reads `strength_unlabelled`), `src/bind/runtime.rs:887` (a cue with no section label at or above it changes the look) | no |
| `HOPS_PER_SECOND` | visualizer | `src/rhythm.rs:59` | hop rate of the live tracker (every output: the hop and `rate` that every time constant divides by): `src/rhythm.rs:315` (new) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `WINDOW_SECONDS` | visualizer | `src/rhythm.rs:61` | window of the live tracker's spectrum (kick, snare, hat): `src/rhythm.rs:318` (new) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `FLUX_LAG` | visualizer | `src/rhythm.rs:63` | frames back the live flux compares with (kick, snare, hat): `src/rhythm.rs:349` (new), `src/rhythm.rs:485` (flux) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `rhythm.rs::BANDS` | visualizer | `src/rhythm.rs:65` | edges of the live tracker's three onset bands (kick, snare, hat): `src/rhythm.rs:328` (new) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `COMPRESSION` | visualizer | `src/rhythm.rs:67` | log compression of the live spectrum (kick, snare, hat): `src/rhythm.rs:483` (flux) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `FLUX_FLOOR` | visualizer | deleted (was `src/rhythm.rs:58` at `c0ae77750`) | at that commit: floor of a band's running flux average (kick, snare, hat); deleted in Wave C C1c (`P5-PARAMS.md#wc-c1c`): the absolute gate decides silence | no |
| `FFT_SIZE` | visualizer | `src/scene/audio.rs:18` | FFT size of the display spectrum and of the live bands: `src/scene/audio.rs:186` (new +3), `src/scene/audio.rs:235` (push), `src/scene/audio.rs:264` (update +3) | no |
| `FLUX_AVERAGE_SECONDS` | visualizer | `src/rhythm.rs:69` | time constant of a band's running flux average (kick, snare, hat): `src/rhythm.rs:433` (step) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `HISTORY_SECONDS` | visualizer | deleted (was `src/rhythm.rs:70` at `5f85f39e8`) | at that commit: length of the live onset history [the length of the onset history that only tempo and the clock read: bpm/beat/confidence (masked)]: `src/rhythm.rs:267` (new); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `TEMPO_WINDOW_SECONDS` | visualizer | deleted (was `src/rhythm.rs:72` at `5f85f39e8`) | at that commit: span of the history the live tempo reads [bpm/beat/confidence (masked)]: `src/rhythm.rs:478` (estimate_tempo); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `TEMPO_MIN_SECONDS` | visualizer | deleted (was `src/rhythm.rs:74` at `5f85f39e8`) | at that commit: history needed before the live tempo is estimated [bpm/beat/confidence (masked)]: `src/rhythm.rs:473` (estimate_tempo); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `TEMPO_EVERY` | visualizer | deleted (was `src/rhythm.rs:76` at `5f85f39e8`) | at that commit: hops between live tempo estimates [bpm/beat/confidence (masked)]: `src/rhythm.rs:418` (step); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MIN_BPM` | visualizer | deleted (was `src/rhythm.rs:77` at `5f85f39e8`) | at that commit: slowest live tempo (the longest lag) [bpm/beat/confidence (masked)]: `src/rhythm.rs:501` (estimate_tempo); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MAX_BPM` | visualizer | deleted (was `src/rhythm.rs:78` at `5f85f39e8`) | at that commit: fastest live tempo (the shortest lag) [bpm/beat/confidence (masked)]: `src/rhythm.rs:500` (estimate_tempo); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `PRIOR_BPM` | visualizer | deleted (was `src/rhythm.rs:82` at `5f85f39e8`) | at that commit: centre of the live tempo prior [bpm/beat/confidence (masked)]: `src/rhythm.rs:610` (tempo_score); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `PRIOR_OCTAVES` | visualizer | deleted (was `src/rhythm.rs:83` at `5f85f39e8`) | at that commit: width of the live tempo prior in octaves [bpm/beat/confidence (masked)]: `src/rhythm.rs:610` (tempo_score); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MULTIPLES` | visualizer | deleted (was `src/rhythm.rs:87` at `5f85f39e8`) | at that commit: multiples of a live lag scored, with their weights [bpm/beat/confidence (masked)]: `src/rhythm.rs:596` (tempo_score); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `SAME_TEMPO` | visualizer | deleted (was `src/rhythm.rs:89` at `5f85f39e8`) | at that commit: lag ratio under which two live tempi are the same [bpm/beat/confidence (masked)]: `src/rhythm.rs:558` (estimate_tempo +2); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `KEEP_SHARE` | visualizer | deleted (was `src/rhythm.rs:101` at `5f85f39e8`) | at that commit: share of the best score a current live tempo keeps to stay [bpm/beat/confidence (masked)]: `src/rhythm.rs:569` (estimate_tempo); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `RIVAL_ESTIMATES` | visualizer | deleted (was `src/rhythm.rs:103` at `5f85f39e8`) | at that commit: estimates in a row that a rival tempo needs to take over [bpm/beat/confidence (masked)]: `src/rhythm.rs:578` (estimate_tempo); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `TEMPO_FOLLOW` | visualizer | deleted (was `src/rhythm.rs:105` at `5f85f39e8`) | at that commit: how fast the live period follows a new estimate [bpm/beat/confidence (masked)]: `src/rhythm.rs:571` (estimate_tempo); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `COMB_BEATS` | visualizer | deleted (was `src/rhythm.rs:108` at `5f85f39e8`) | at that commit: beats in the phase comb [bpm/beat/confidence (masked)]: `src/rhythm.rs:624` (score_phases); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `COMB_DECAY` | visualizer | deleted (was `src/rhythm.rs:109` at `5f85f39e8`) | at that commit: decay of the comb's weight per beat back [bpm/beat/confidence (masked)]: `src/rhythm.rs:634` (score_phases); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `LOCK_GAIN` | visualizer | deleted (was `src/rhythm.rs:112` at `5f85f39e8`) | at that commit: gain of the phase correction of the live beat clock [bpm/beat/confidence (masked)]: `src/rhythm.rs:723` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `RATE_GAIN` | visualizer | deleted (was `src/rhythm.rs:113` at `5f85f39e8`) | at that commit: gain of the rate correction of the live beat clock [bpm/beat/confidence (masked)]: `src/rhythm.rs:720` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MAX_RATE_CHANGE` | visualizer | deleted (was `src/rhythm.rs:114` at `5f85f39e8`) | at that commit: most the clock's rate changes in one correction [bpm/beat/confidence (masked)]: `src/rhythm.rs:723` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `MAX_RATE_DRIFT` | visualizer | deleted (was `src/rhythm.rs:115` at `5f85f39e8`) | at that commit: most the clock's rate drifts from the tempo [bpm/beat/confidence (masked)]: `src/rhythm.rs:722` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `DRIFT_LEAK_SECONDS` | visualizer | deleted (was `src/rhythm.rs:117` at `5f85f39e8`) | at that commit: time constant at which the drift leaks back to 1 [bpm/beat/confidence (masked)]: `src/rhythm.rs:721` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `PHASE_REACH` | visualizer | deleted (was `src/rhythm.rs:119` at `5f85f39e8`) | at that commit: fraction of a beat the clock looks around its expected phase [bpm/beat/confidence (masked)]: `src/rhythm.rs:683` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `RIVAL_PHASE` | visualizer | deleted (was `src/rhythm.rs:124` at `5f85f39e8`) | at that commit: score ratio at which a rival phase beats the near one [bpm/beat/confidence (masked)]: `src/rhythm.rs:699` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `RIVAL_PHASE_SECONDS` | visualizer | deleted (was `src/rhythm.rs:125` at `5f85f39e8`) | at that commit: time a rival phase must lead to take over [bpm/beat/confidence (masked)]: `src/rhythm.rs:701` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `CONFIDENCE_SECONDS` | visualizer | deleted (was `src/rhythm.rs:129` at `5f85f39e8`) | at that commit: time constant of the live confidence [bpm/beat/confidence (masked)]: `src/rhythm.rs:688` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `UNSURE` | visualizer | deleted (was `src/rhythm.rs:132` at `5f85f39e8`) | at that commit: confidence under which the live clock starts to unlock [bpm/beat/confidence (masked)]: `src/rhythm.rs:690` (advance_clock +1); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `UNLOCK_SECONDS` | visualizer | deleted (was `src/rhythm.rs:134` at `5f85f39e8`) | at that commit: time unsure before the clock unlocks [bpm/beat/confidence (masked)]: `src/rhythm.rs:692` (advance_clock); deleted in Phase 5d-0 (Owner decision O6, `#o6`) | yes: feeds only bpm/beat/confidence, which `chart::trusted_rhythm` (`chart.rs:1227-1251`, called at `lib.rs:1535`) replaces |
| `ONSET_DECAY_SECONDS` | visualizer | `src/rhythm.rs:72` | decay time of a live onset level (kick, snare, hat): `src/rhythm.rs:435` (step) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `PEAK_DECAY_SECONDS` | visualizer | `src/rhythm.rs:73` | decay time of the peak a live hit is scaled by (kick, snare, hat): `src/rhythm.rs:436` (step) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `MIN_PEAK` | visualizer | `src/rhythm.rs:76` | smallest peak a live hit is scaled by (kick, snare, hat): `src/rhythm.rs:356` (new), `src/rhythm.rs:458` (step) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `ENERGY_SHORT_SECONDS` | visualizer | `src/rhythm.rs:80` | time constant of the short live power average (energy): `src/rhythm.rs:428` (step) | no: kick/snare/hat/energy pass through `trusted_rhythm` unchanged |
| `ENERGY_LONG_SECONDS` | visualizer | deleted (was `src/rhythm.rs:80` at `ddf3c5b99`) | at that commit: time constant of the long live power average (energy); deleted in Wave C C2e (`P5-PARAMS.md#wc-c2e`): the long energy is the loudness integrated since the song began | no |
| `SILENT_POWER` | visualizer | deleted (was `src/rhythm.rs:71` at `c0ae77750`) | at that commit: power under which the live energy was 0; deleted in Wave C C1c (`P5-PARAMS.md#wc-c1c`): the K-weighted absolute gate `silent_power()` | no |
| `onset event strength` | visualizer | deleted (was `src/chart.rs:1019` at `b35c79c93`) | at that commit: the strength a scene gets for a low, mid or high chart onset event, clamped to 0.05..1: `src/chart.rs:1019` (events_in); deleted in Wave C C1a (bytes-identical): the chart's own event strength is at least `pick_floor` (0.2), so the 0.05 never bound; `events_in` clamps to 0..1 as it does a beat's (`P5-PARAMS.md#wc-c1a`) | no |
| `section accent strength` | visualizer | `src/chart.rs:1212` | the strength a scene gets for a section-start accent event: `src/chart.rs:1212` (events_in: a section start's accent strength is the section energy clamped to 0.5..1), read as `ev.strength` by the same three scenes for the `Accent` kind (EV_ACCENT) | no |
| `feel to tempo, 3 Hz and 7 Hz` | visualizer | `src/scene/signals.rs:456` | the feel values that stand for the slowest and the fastest tempo when no beat is trusted: `src/scene/signals.rs:456` (tempo_from_feel: (feel - 3) / 4 clamped to 0..1; called from `follow` at line 546) | no |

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

**Phase 5c.** The only change of 5c in these files is `#[inline]` on `section_cue_strengths` (`scene/signals.rs`, 5c-0): no change of logic, and `live_eval compare` is equal row for row (80 rows, 0 differ, `p5c-gates/live/compare.txt`). The Lead approved a static-equivalence perf waiver for this one attribute; it does not carry over: 5d must run the `rhythm_bench` A/A calibration and the 5 ABBA rounds described above before it gates any change to live code.

**Phase 5d (the gate for O6 and the note constants).** The only live code that changed since `f57974b46` is `rhythm.rs`: O6 deleted the tempo, the comb filter and the beat clock (27 constants, `#o6`); `scene/signals.rs` and `scene/audio.rs` read their seven note constants through `sweep::knob`, which returns the constant when the cargo feature `sweep-literals` is off (the player's build) and is `#[inline(always)]`; no value changed (`#v3`, `#l4`). `rhythm_bench` is the 5a/5b harness unchanged (`git diff e700c154c..HEAD -- visualizer/examples/rhythm_bench.rs` is empty); the base binary is the one built from `f57974b46` with that harness (`p5a-r2-bins/rhythm_bench-f57974b46`), the head binary is a release build of the head of 5d.

Host: the machine was not quiet (load average 6 to 43 during the runs, other users' processes; none of them mine except these runs). The numbers below are the CPU time of the thread, not the wall time, and the A/A shows the noise they have on this host.

Every run (`order`, exit code, load average at its end), 10 tracks, 8 settings, `--reps 3`. `load before:  6:07 up 2 days, load averages: 13.39 19.52 25.38`, `load after:  6:42, load averages: 30.05 30.03 26.32`.

```text
load before:  6:07  up 2 days,  5:51, 2 users, load averages: 13.39 19.52 25.38
aa a r1 rc=0 load averages: 8.43 16.16 23.43
aa b r1 rc=0 load averages: 9.92 14.52 21.97
aa b r2 rc=0 load averages: 10.05 13.33 20.69
aa a r2 rc=0 load averages: 19.22 15.79 20.81
aa a r3 rc=0 load averages: 36.87 24.18 23.28
aa b r3 rc=0 load averages: 30.55 26.49 24.36
aa b r4 rc=0 load averages: 33.29 29.23 25.90
aa a r4 rc=0 load averages: 27.49 27.92 25.89
aa a r5 rc=0 load averages: 20.93 26.64 25.82
aa b r5 rc=0 load averages: 29.18 27.63 26.26
aa-verdict rc=0
ab base r1 rc=0 load averages: 14.66 23.12 24.66
ab head r1 rc=0 load averages: 10.79 20.56 23.60
ab head r2 rc=0 load averages: 7.94 18.06 22.46
ab base r2 rc=0 load averages: 6.35 14.83 20.75
ab base r3 rc=0 load averages: 24.01 18.60 21.52
ab head r3 rc=0 load averages: 28.87 21.31 22.33
ab head r4 rc=0 load averages: 22.65 21.11 22.21
ab base r4 rc=0 load averages: 42.53 27.98 24.70
ab base r5 rc=0 load averages: 32.82 30.78 26.30
ab head r5 rc=0 load averages: 30.05 30.03 26.32
ab-verdict rc=0
load after:  6:42  up 2 days,  6:27, 2 users, load averages: 30.05 30.03 26.32
RHYTHM-DONE
```

**A/A calibration** (`f57974b46` binary against a second copy of itself, 5 paired ABBA rounds, `verdict`):

| setting | mean x | p99 x | max x | p99 ms (base, new) |
|---|---|---|---|---|
| 44100hz_20fps_steady | 0.996 | 1.001 | 0.888 | 0.3079, 0.3689 |
| 44100hz_30fps_steady | 0.992 | 0.963 | 0.745 | 0.5128, 0.3438 |
| 44100hz_60fps_backlog | 0.968 | 0.994 | 0.926 | 0.7853, 0.7473 |
| 44100hz_60fps_empty | 0.995 | 0.989 | 0.711 | 0.3645, 0.2383 |
| 44100hz_60fps_steady | 0.995 | 0.972 | 1.038 | 0.4379, 0.3600 |
| 48000hz_20fps_steady | 0.989 | 0.993 | 0.999 | 0.4638, 0.3095 |
| 48000hz_30fps_steady | 1.006 | 0.999 | 0.850 | 0.2973, 0.3650 |
| 48000hz_60fps_steady | 0.995 | 0.999 | 1.039 | 0.2574, 0.2448 |

RESULT: PASS

It clears the gate at every setting (mean at most 1.02, p99 at most 1.05, worst frame at most 1.10): the host's noise floor is under the gate, so the A/B run counts.

**A/B, 5d head against `f57974b46`** (5 paired ABBA rounds, the median over the pairs of NEW / BASE):

| setting | mean x | p99 x | max x | p99 ms (base, new) |
|---|---|---|---|---|
| 44100hz_20fps_steady | 0.525 | 0.223 | 0.355 | 0.2743, 0.0614 |
| 44100hz_30fps_steady | 0.554 | 0.184 | 0.361 | 0.2546, 0.0475 |
| 44100hz_60fps_backlog | 0.590 | 0.445 | 0.385 | 0.7487, 0.3335 |
| 44100hz_60fps_empty | 0.642 | 0.152 | 0.308 | 0.2315, 0.0351 |
| 44100hz_60fps_steady | 0.638 | 0.146 | 0.302 | 0.2333, 0.0341 |
| 48000hz_20fps_steady | 0.523 | 0.216 | 0.393 | 0.2751, 0.0595 |
| 48000hz_30fps_steady | 0.555 | 0.188 | 0.320 | 0.2547, 0.0481 |
| 48000hz_60fps_steady | 0.638 | 0.149 | 0.239 | 0.2338, 0.0347 |

RESULT: PASS

All 8 settings pass, with a wide margin: the mean is 0.52 to 0.64 of the base, the p99 0.15 to 0.45 and the worst frame 0.24 to 0.39. That is the cost of the tempo estimate and the beat clock that O6 removed. At 60 fps the p99 is 0.034 ms (steady) and 0.035 ms (empty) against the gate of 0.25 ms. The raw `run` files of every round are in `/Volumes/SSD2T2/tmp/viz-arch/p5d/rhythm/` (`aa-*.json`, `ab-*.json`, with their logs and `head-built`).

**Every round, compact** (ratio NEW / BASE inside each pair, as `CPU mean / CPU p99 / wall p99 / wall max`; the verdict above is the median of the CPU columns, the wall columns are kept for the record and are not gated). From the raw `run` files, no re-run. **Deviation of the host:** the pre-registered condition was a quiet host; the real load average was 6.35 to 42.53 while the runs went. The pass of the A/A at 8 of 8 settings (above) is what calibrates the A/B run on this host, not the quiet host.

A/A (`aa-b` / `aa-a`):

| setting | round 1 | round 2 | round 3 | round 4 | round 5 |
|---|---|---|---|---|---|
| 44100hz_20fps_steady | 1.00/1.00/0.99/0.67 | 1.00/0.98/0.97/0.84 | 1.14/1.20/1.20/2.50 | 0.91/1.15/1.15/5.43 | 0.92/0.76/0.77/0.10 |
| 44100hz_30fps_steady | 1.00/1.01/1.00/0.62 | 0.99/0.98/0.97/1.18 | 0.91/0.87/0.70/0.19 | 0.99/0.96/1.00/2.38 | 0.77/0.66/0.59/0.01 |
| 44100hz_60fps_backlog | 1.00/1.01/1.01/0.87 | 0.99/0.99/0.99/1.47 | 0.97/1.01/0.97/0.67 | 0.90/0.99/0.82/0.09 | 0.79/0.93/0.85/0.02 |
| 44100hz_60fps_empty | 1.00/0.99/0.99/0.83 | 0.99/0.99/0.98/0.03 | 1.24/1.34/1.18/0.28 | 0.78/0.66/0.69/0.82 | 0.71/0.59/0.58/0.02 |
| 44100hz_60fps_steady | 1.00/1.00/1.00/21.09 | 0.99/0.97/0.97/0.86 | 0.78/0.75/0.98/4.47 | 1.05/1.02/1.00/0.91 | 1.00/0.97/0.76/0.13 |
| 48000hz_20fps_steady | 1.01/0.99/1.00/1.23 | 0.99/0.99/0.97/0.94 | 0.79/0.99/0.28/5.92 | 1.07/1.17/1.46/95.64 | 0.74/0.57/0.54/0.98 |
| 48000hz_30fps_steady | 1.01/1.00/1.02/0.47 | 0.94/0.96/0.94/0.37 | 0.84/0.84/0.83/0.15 | 1.04/1.00/1.03/1.67 | 1.05/1.23/1.26/0.68 |
| 48000hz_60fps_steady | 1.01/1.01/1.01/1.53 | 1.00/1.00/1.00/1.00 | 0.82/0.62/0.57/0.03 | 1.06/1.03/1.06/2.64 | 0.97/0.95/0.94/1.18 |

A/B (`head` / `base`):

| setting | round 1 | round 2 | round 3 | round 4 | round 5 |
|---|---|---|---|---|---|
| 44100hz_20fps_steady | 0.52/0.22/0.25/0.22 | 0.53/0.22/0.24/0.49 | 0.55/0.24/0.28/1.28 | 0.52/0.23/0.25/0.55 | 0.55/0.22/0.23/0.35 |
| 44100hz_30fps_steady | 0.55/0.19/0.21/0.96 | 0.56/0.18/0.18/0.48 | 0.56/0.20/0.24/1.18 | 0.55/0.18/0.20/0.31 | 0.55/0.18/0.18/0.40 |
| 44100hz_60fps_backlog | 0.58/0.44/0.44/0.57 | 0.59/0.46/0.46/0.47 | 0.59/0.44/0.44/0.26 | 0.60/0.45/0.45/0.40 | 0.58/0.45/0.45/0.33 |
| 44100hz_60fps_empty | 0.64/0.15/0.16/0.55 | 0.64/0.14/0.14/0.37 | 0.64/0.15/0.16/0.38 | 0.66/0.15/0.16/0.49 | 0.65/0.17/0.20/5.19 |
| 44100hz_60fps_steady | 0.63/0.14/0.15/1.00 | 0.63/0.14/0.15/0.26 | 0.68/0.15/0.16/0.27 | 0.64/0.15/0.16/0.39 | 0.65/0.15/0.15/0.32 |
| 48000hz_20fps_steady | 0.51/0.22/0.22/0.16 | 0.52/0.21/0.22/0.50 | 0.53/0.22/0.25/0.23 | 0.52/0.23/0.25/0.43 | 0.53/0.22/0.23/0.42 |
| 48000hz_30fps_steady | 0.55/0.18/0.18/0.16 | 0.55/0.18/0.18/0.30 | 0.59/0.19/0.22/0.39 | 0.55/0.19/0.20/0.33 | 0.56/0.20/0.25/0.61 |
| 48000hz_60fps_steady | 0.64/0.17/0.22/0.76 | 0.63/0.15/0.15/0.19 | 0.62/0.14/0.15/0.13 | 0.65/0.16/0.17/0.58 | 0.65/0.15/0.16/0.37 |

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

### The production code of 5b against `377e8dfa1` (R2)

The item-by-item list of the differences of `git diff 377e8dfa1..HEAD -- chart-analyzer/src visualizer/src database/src` under `cfg(not(test))` is in `chart-analyzer/P5-PARAMS.md#perf` (section "The production code of 5b against `377e8dfa1`"). For the live path: `rhythm.rs` has `let history = HISTORY_SECONDS;` in `BeatTracker::new` (a local with the value of the constant); `scene/signals.rs` has `METER_MIN`, `METER_MAX` and `CUE_LOCKED` as compile-time mirrors, the named cue strengths and no other change; `scene/audio.rs` is unchanged. `live_eval compare` of the R2 head against `f57974b46` (`p5b-r2-gates/live/compare.txt`) is the check that no row of the live digest differs.

Waiver (Phase 5b, `ad8df1136`): the Lead approved a static-equivalence performance waiver for Phase 5b only (the production diff of 5b is the table in `chart-analyzer/P5-PARAMS.md#perf`: constants into locals, re-exports, `#[inline]` and visibility, with no change of values or of control flow). The waiver does not extend to 5c: the full `perf_gate` is measured at the end of 5c.

## O6

Phase 5d-0: Owner decision O6 (2026-12-14, the owner answered "那就去掉？" to the proposal to delete what production never reads): the live tempo and beat clock of `rhythm.rs` are deleted. Production masks them for good: `chart::trusted_rhythm` replaces `bpm`, `beat` and `confidence` by the chart's values or by 0 (`lib.rs:1535`), so nothing the tempo path computed was ever read. The commits are `5d-0a` (`live_eval` digests only the fields production reads; no production change) and `5d-0` (the deletion).

**What is deleted: 27 constants.** `PULSE_CONFIDENCE` (`scene/inputs.rs`), and in `rhythm.rs` the 24 rows of tempo and the beat clock of design 4.4 (`TEMPO_WINDOW_SECONDS`, `TEMPO_MIN_SECONDS`, `TEMPO_EVERY`, `MIN_BPM`, `MAX_BPM`, `PRIOR_BPM`, `MULTIPLES`, `SAME_TEMPO`, `KEEP_SHARE`, `RIVAL_ESTIMATES`, `TEMPO_FOLLOW`, `COMB_BEATS`, `COMB_DECAY`, `LOCK_GAIN`, `RATE_GAIN`, `MAX_RATE_CHANGE`, `MAX_RATE_DRIFT`, `DRIFT_LEAK_SECONDS`, `PHASE_REACH`, `RIVAL_PHASE`, `RIVAL_PHASE_SECONDS`, `CONFIDENCE_SECONDS`, `UNSURE`, `UNLOCK_SECONDS`), `HISTORY_SECONDS` and `PRIOR_OCTAVES` (class B at 5b-1, but its only reader was the deleted `tempo_score`; the B claim, librosa's `std_bpm`, has nothing left to back). `P5_MIGRATION` has them as `delete(..., "anchor:P5-PARAMS.md#o6")`; their rows are gone from `PARAMS.md`, and the symbols are gone from `src/` (the ledger's rule 3 checks both). `FROZEN_NONE` and `FROZEN_NONE_INLINE` are unchanged. (`chart-analyzer/P5-SOURCES.md#prior_octaves`, the source note of `PRIOR_OCTAVES`, is in the frozen `chart-analyzer/` and is left as history.)

**What else is deleted with them** (nothing else read it): the fields of `BeatTracker` for the onset-strength history (`odf`, `odf_pos`, `odf_len`), the tempo (`period`, `tempo_confidence`, `rival`, `since_tempo`, `acf`) and the clock (`beat`, `drift`, `beat_rate`, `locked`, `unsure_hops`, `rival_hops`, `comb`, `confidence`); the methods `odf_at`, `estimate_tempo`, `set_period`, `tempo_score`, `acf_at`, `score_phases`, `best_phase`, `advance_clock`, and the test-only `TEST_HISTORY` and `with_history`; the sum `strength` that fed the onset curve. In `scene/inputs.rs`, `beat_trusted` lost its `has_chart` parameter (`rhythm.bpm > 0.0`: with no chart `trusted_rhythm` gives `bpm` 0, with a chart the chart's). The fields `bpm`, `beat` and `confidence` of `Rhythm` stay: `trusted_rhythm` fills them from the chart, and the tracker leaves them 0. The tests of the tempo (`locks_to_a_steady_beat`, `off_beat_hats_give_the_double`, `follows_a_tempo_change`, `the_beat_only_grows`, `an_unsure_clock_never_races`, the `HISTORY_SECONDS` test, and the confidence half of `is_unsure_of_silence_and_noise`) went with the code; `the_live_tracker_is_trusted_only_when_sure_...` and `an_unsure_tracker_tells_no_beats_...` in `inputs.rs` became `a_beat_is_trusted_when_there_is_a_tempo_...` and `a_rhythm_without_a_tempo_tells_no_beats_...`; `the_tracker_has_onsets_and_energy_and_no_tempo` is new. `examples/beat_track.rs` prints `state <t> <kick> <snare> <hat> <energy>` (no `tick` lines, no `bpm`, `confidence`). No caller outside `visualizer/` uses the tracker (`native/` has none).

**What stays** (the live path production reads): `kick`, `snare`, `hat` (the SuperFlux onsets of three bands: `HOPS_PER_SECOND`, `WINDOW_SECONDS`, `FLUX_LAG`, `BANDS`, `COMPRESSION`, `FLUX_FLOOR`, `FLUX_AVERAGE_SECONDS`, `ONSET_DECAY_SECONDS`, `PEAK_DECAY_SECONDS`, `MIN_PEAK`) and `energy` (`ENERGY_SHORT_SECONDS`, `ENERGY_LONG_SECONDS`, `SILENT_POWER`): 13 rows, all `none (no truth: ...)`, unchanged in value. The arithmetic of these outputs is the code of `f57974b46`, line for line.

**Zero difference of the production surface, field by field.** What production reads of the tracker is `kick`, `snare`, `hat` and `energy` (through `trusted_rhythm`: `bpm`, `beat` and `confidence` are replaced) and nothing else. `live_eval` at `5d-0a` (the tree before the deletion, with the digest changed to those four fields) against `5d-0` (the head), 10 tracks of `p5c-gates/live/tracks.txt` (dev), 8 settings (44.1 and 48 kHz, 20, 30 and 60 fps, a backlog pattern and an empty-frame pattern), run with `--events`:

- `raw` (the tracker's `kick`, `snare`, `hat`, `energy` as bits after every frame), `masked` (all seven fields of the rhythm the scene is given), `music` (hits, notes, energy of every frame), `hits`, `notes`, `events` (impacts, cues and `decisions`, the SHA-256 of the five event counts of every frame) and `shape` (the SHA-256 of the envelopes and levels of every frame): **80 rows, 0 differ** (`live_eval compare`, `PASS`). `p5d-gates/live/compare-5d0a.txt`.
- `5d-0a` against `5f85f39e8` (the 5c head, its own run `p5c-gates/live/head.json`, with the schema it had): `frames`, `masked`, `music`, `hits` and `notes` are equal in all 80 rows. Only `raw` differs, in all 80, because its digest held `bpm`, `beat` and `confidence` and now does not: that is the change of schema, and the four fields it keeps are those of the first item. The totals are 26,424 hits and 14,035 notes.
- The `live_eval` equivalence check (the replay's raw rhythm is the tracker's own, frame by frame) runs inside every `run`.

Gates: `rhythm_bench` is in `#live-cpu` (Phase 5d); `chart-analyzer/` has no change (`git diff 5f85f39e8..HEAD -- chart-analyzer/` is empty).

## V3

Phase 5d, V3 (design 5.3): the chart's notes, `CHART_NOTE_MIN` (`scene/signals.rs`, 0.3: the weakest onset of the chart's harmonic stream, `NOTE_STREAM` = 3, that is a note) and `NOTE_GAP` (0.1 s: the least time between two notes, chart and live). Both are `keep-none` now: the results below.

### Pre-registration (committed before any candidate is run)

**Commit of this text:** the commit that adds it (`5d-2`, the one that also adds `visualizer/tools/p5d/notes_protocol.py`, the protocol as code, with `selftest`, which runs its judging rules on synthetic scores). The tooling is the commit before (`5d-1`: `examples/note_eval.rs`, `src/sweep.rs` with the cargo feature `sweep-literals`, `SongPlan::notes`). **What was run before this text:** `note_eval` on the incumbent only, to see that it works and what it costs: chart notes, the 25 SMD dev tracks, mean F at 50 ms 0.7935 (70 ms 0.7992); live notes, 44.1 kHz at 60 fps, mean F at 50 ms 0.2264 (20 fps 0.1809, 30 fps 0.2104; 48 kHz 0.1897 / 0.2220 / 0.2384); about 32 s of wall time for the six live settings at load 40. No candidate value was run.

**Data.** The 25 SMD tracks of the 864-dev split: the `smd/piano-onsets` cell of `chart-analyzer/P5-FOLDS.json` (hash `99fbdb0e2446e38cda905e8f43ddcdb6b540e10a777a915e74c4c5b96f1b5e52`, seed 1592590341, 5 outer folds of 5 SMD tracks each). The truth is the `Start` column of each track's `onsets_csv`, a chord (notes within 30 ms) one onset, as `eval` merges it. The 888-test split is not read: `note_eval` refuses anything but `--split dev` with the pinned split and manifest. The charts are those of `eval` with no prior (`p5c-r2-gates/head-run/none/eval/charts`, the analyzer is frozen at the 5c head); a changed value would be checked on prior None and Some by `plan_eval compare`.

**Objective.** The mean over the 25 tracks of the per-track onset F at 50 ms (`eval`'s `ONSET_WINDOW`, one-to-one matching), of the chart notes (`SongPlan::notes`, the time of each note is the 1/60 s plan step it was told in) played through the built-in scene Armillary with `always` effects (the notes do not depend on either). F at 70 ms is reported. Every SMD track is its own group: the bootstrap resamples tracks (2000 draws, one fixed index matrix per sample size from the fold seed).

**Factors and screened values** (design 5.1.4, x0.5, x0.75, x1.5, x2 rounded):

| factor | incumbent | screened |
|---|---|---|
| `CHART_NOTE_MIN` | 0.3 | 0.15, 0.22, 0.45, 0.6 |
| `NOTE_GAP` | 0.1 | 0.05, 0.075, 0.15, 0.2 |

**Grid.** One coupled pair, `CHART_NOTE_MIN` x `NOTE_GAP`: the incumbent and the four screened values of each, so 25 points; a factor that did not enter keeps only its incumbent.

**Nested selection** (design 5.1.2; `notes_protocol.py select`). For each outer fold k the whole pipeline runs on the other four folds (20 tracks) and is scored once on fold k. A factor enters the grid when one of its screened points beats the incumbent with a 95 % paired-bootstrap interval of the training tracks above 0. The grid's best point by training mean F is the choice if its gain over the incumbent exceeds `MIN_GAIN` 0.002, else the incumbent stays. The final value is the same procedure on all 25 tracks.

**Guard.** `NOTE_GAP` is shared with the live notes (L4). The guard objective is the live note F (44.1 kHz, 60 fps) with the `NOTE_GAP` that fold k chose, on fold k's tracks, against the incumbent's, put together over the folds (`#l4` starts from the same choices: strictly no use of an outer fold's scores in its own choice).

**Outcome of each parameter** (design 5.1.3, 5.1.5, 5.1.7, in this order; the first that applies decides):

1. `none (no response)`: no screened value changes the per-track F on at least 5 % of the tracks (2 of 25) (the same tracks are counted where the number of notes told changes, as the instrument that the branch fired).
2. `none (underpowered)`: for a changed final value, the half-width of the 90 % bootstrap interval of the OOF difference (the pipeline restricted to this parameter, minus the incumbent, over the 25 tracks) is above delta = 0.005; for an unchanged one, the widest 90 % half-width over its four screened values (value minus incumbent, 25 tracks) is above delta.
3. `D (fit)`: the final value differs from the incumbent and (i) at least 4 of 5 outer folds chose that value, (ii) the lower 90 % bound of the OOF gain is above 0.002, (iii) the guard has a lower 90 % bound of at least -0.002, (iv) `plan_eval compare` (prior None and Some, `--strict` is not expected: the value changes) passes with `same_beat_presence` and the existing quality gates, and (v) the perf gate passes and at most 3 fields change. (i) to (iii) are computed by `notes_protocol.py`; (iv) and (v) are run for a candidate that passes them, and the result is written here.
4. `D (fit: incumbent confirmed)`: the incumbent is the strict best of its factor in the training tracks of all 5 folds, and for each screened value the lower 90 % bound of (incumbent minus value) over the 25 tracks is above 0.
5. `D (plateau)`: for every screened value the 90 % interval of (value minus incumbent) lies inside (-0.005, +0.005) (TOST at alpha = 0.05, delta = half of the 0.01 margin of design 5.1.5).
6. Otherwise `none (swept, unstable: <which of (i) to (iii), or "not equivalent">)`.

Every candidate's measured numbers and the reason it was not taken are written below, whichever label it gets. A positive gain is not hidden under a weaker label, and a label is not stretched to `D`.

**Commands.** `P5_NOTE_EVAL=<note_eval built with --features sweep-literals> P5_EVAL_DATA=/Volumes/SSD2T2/rune-eval-data P5_FOLDS=chart-analyzer/P5-FOLDS.json P5_CHARTS=<eval charts, no prior> python3 visualizer/tools/p5d/notes_protocol.py run WORK` (then `judge WORK` reads the cache only). The raw `note_eval` outputs of every configuration are in `WORK/cache` (`/Volumes/SSD2T2/tmp/viz-arch/p5d/work`, a pointer only).

### Results

Run of `notes_protocol.py run` on the pre-registered commit `31b6c84a5` (the 25 SMD dev tracks, 68 cached `note_eval` runs (25 chart, 43 live; 136 files with the `.json.cfg` sidecars), the data in `/Volumes/SSD2T2/tmp/viz-arch/p5d/work/result-run.json`). Chart F50 over the 25 tracks: incumbent 0.7935; the nested pipeline (both parameters at the screened edge) 0.8206.

| parameter | incumbent | chosen in the 5 folds | OOF gain (90 % CI), half-width | screened values: gain vs incumbent | label |
|---|---|---|---|---|---|
| `CHART_NOTE_MIN` | 0.3 | 0.15 in 5/5 | +0.0190 (+0.0150, +0.0230), 0.0040 | 0.15 +0.0190; 0.22 +0.0169; 0.45 -0.0626; 0.6 -0.1537 | `none (swept, unstable: optimum 0.15 at the x0.5 screening edge in 5/5 folds, not bracketed)` |
| `NOTE_GAP` | 0.1 | 0.05 in 5/5 | +0.0082 (+0.0025, +0.0146), 0.0061 | 0.05 +0.0082; 0.075 +0.0060; 0.15 -0.0432; 0.2 -0.0953 | `none (underpowered)` |

Both had a response (25 of 25 tracks change; a proxy count of the tracks whose F or number of notes moves, not a counter inside the branch, so a branch counter is needed before any `D` is claimed). `NOTE_GAP` is `underpowered` first, by the order of design 5.1.7: the 90 % half-width 0.0061 is above delta 0.005, although 5 of 5 folds chose 0.05 and the lower bound is above 0.002. The live guard of `NOTE_GAP` (live F50 at 44.1 kHz and 60 fps, the fold's `NOTE_GAP` against 0.1) is +0.0001 (90 % CI -0.000003, +0.00016): it does not constrain.

**Three layers for `CHART_NOTE_MIN`.** (1) The script's own output is `D (fit) pending gates (iv) and (v)`: 5 of 5 folds chose 0.15, the lower 90 % bound of the OOF gain is 0.0150 (above 0.002) and the half-width 0.0040 is at most delta, so (i) to (iii) pass. (2) Gates (iv) (`plan_eval compare`, `same_beat_presence`) and (v) (perf) were not run: the Lead decided to keep the production value (option C) before they were due. (3) After the decision, two remarks that are not conditions of the pre-registration: the optimum 0.15 is on the lowest screened value (x0.5), so it is not bracketed; and the truth is solo piano only. The cell in `PARAMS.md` and `tests/ledger.rs` says it in the same words. The gain is not hidden: +0.019 of chart F50.

**Decision of the Lead (5d, option C).** No value changes. Lifting condition: a new pre-registration with a grid that reaches below x0.5 (x0.25), the same folds, and an owner hand test of the note density on non-piano music (SMD is solo piano only; the notes of `emoji-tunnel` and `bellamy` and the Phase 4c rule `notes -> hits` for drumless music show it). Until then `CHART_NOTE_MIN` stays 0.3 and `NOTE_GAP` 0.1, the player is unchanged, and `plan_eval compare --strict` of 5d against the 5a base is zero diff.

## L4

Phase 5d, L4 (design 5.4): the live notes, `NOTE_RISE` (`scene/signals.rs`, 0.35), `NOTE_SLOW` (0.6 s), `LEVEL_ATTACK` (`scene/audio.rs`, 0.03 s), `LEVEL_RELEASE` (0.15 s) and `LEVEL_AVERAGE` (5.0 s). All are `keep-none` now: the results below.

### Pre-registration (committed before any candidate is run)

**Same commit, data, folds, bootstrap and guard rules as `#v3`**, with these differences.

**Objective.** The live note F: the track goes through the player's own live path (`LiveReplay`, the replay of `live_eval`: the tracker, the scene's audio and `inputs::music`, with no chart) in steady frames, and the time of a note is the end of the frame that told it. The main objective is the mean per-track F at 50 ms at **44.1 kHz and 60 fps**. The same is computed at 20, 30 and 60 fps at 44.1 and 48 kHz (six settings), and F at 70 ms and the median offset are recorded.

**Multi-setting guard** (design 5.4). A candidate whose mean F at any of the other five settings falls by more than 0.005 against the base is refused: inside the pipeline it is not admissible (training tracks), and in the judgement a changed value is refused when the OOF mean difference at any other setting is below -0.005. (The same numbers are reported for every parameter.)

**Base.** In fold k the base is the incumbent with the `NOTE_GAP` that `#v3` chose in that fold (zero leakage); the all-dev base has `#v3`'s final `NOTE_GAP`. L4's gain is measured against that base.

**Factors and screened values:**

| factor | incumbent | screened |
|---|---|---|
| `NOTE_RISE` | 0.35 | 0.18, 0.26, 0.52, 0.70 |
| `NOTE_SLOW` | 0.6 | 0.3, 0.45, 0.9, 1.2 |
| `LEVEL_ATTACK` | 0.03 | 0.015, 0.022, 0.045, 0.06 |
| `LEVEL_RELEASE` | 0.15 | 0.075, 0.11, 0.22, 0.3 |
| `LEVEL_AVERAGE` | 5.0 | 2.5, 3.8, 7.5, 10.0 |

**Grids** (design 5.1.6: at most two, at most 25 points each; a factor that did not enter keeps only its incumbent). Grid A, the coupled pair `NOTE_RISE` x `NOTE_SLOW` (the rise is measured against the slow average). Grid B, the smoothing of the level, `LEVEL_ATTACK`, `LEVEL_RELEASE` and `LEVEL_AVERAGE`: with one or two of them entered, the incumbent and four screened values of each (at most 25 points); with all three entered, each axis has the incumbent and the best screened value of the training tracks (8 points). The candidates of the pipeline are the base, the best admissible point of each grid, and the two together (at most 3 fields change in a fold: a grid changes at most 3, the pipeline takes the combination only when it scores best); the choice must beat the base by `MIN_GAIN` 0.002 on the training tracks.

**Outcome rules** are those of `#v3` with delta = 0.01 (the live note F margin of design 5.1.5, so TOST is +-0.01), the guard (iii) being the multi-setting guard above, and (iv) no plan or chart gate (the live path has none): (iv) is `live_eval compare` of the candidate against the base on the 10 tracks of `p5c-gates/live/tracks.txt` for the record, and (v) is the `rhythm_bench` gate with the 5 paired ABBA rounds.

**Commands.** As `#v3` (`notes_protocol.py run` runs both groups; the live configurations are cached by configuration).

### Results

**Base of the run (correction).** The pre-registered chain V3 -> L4 ran as written: in each fold k, and in the all-dev run, the base of L4 is the incumbent with the `NOTE_GAP` that V3 chose, which is **0.05** in 5 of 5 folds and in the all-dev run (`result-run.json`, `L4.bases`, `L4.final_base`). So every single-parameter gain and 90 % CI in the table is conditional on `NOTE_GAP` = 0.05, not on the production 0.1. V3 then left `NOTE_GAP` at 0.1 (`underpowered`), so the production value is still 0.1 and no gain below is claimed at 0.1.

Live F50 over the 25 tracks, 44.1 kHz at 20/30/60 fps and 48 kHz at 20/30/60 fps:

| tree | 44.1 kHz 20 / 30 / 60 | 48 kHz 20 / 30 / 60 |
|---|---|---|
| production (`NOTE_GAP` 0.1, all six fields at their values) | 0.1809 / 0.2104 / 0.2264 | 0.1897 / 0.2220 / 0.2384 |
| L4 base (`NOTE_GAP` 0.05 only) | 0.1811 / 0.2109 / 0.2265 | 0.1900 / 0.2224 / 0.2385 |
| the nested pipeline: `NOTE_GAP` 0.05 and the five L4 fields at the screened edge | 0.2916 / 0.3598 / 0.4173 | 0.3044 / 0.3771 / 0.4357 |

At 44.1 kHz and 60 fps that is 0.226448 (production), 0.226514 (`NOTE_GAP` alone), 0.417299 (all six). The step 0.2264 to 0.4173 is therefore the joint change of six fields (the five L4 fields and `NOTE_GAP`) against the production, nearly all of it from the five L4 fields. No setting falls (the guard of 0.005 holds everywhere). Every fold chose the same five values. The "worst other setting" column is also against the `NOTE_GAP` 0.05 base.

| parameter | incumbent | chosen in the 5 folds | OOF gain at 44.1 kHz, 60 fps (90 % CI), half-width | worst other setting | screened values: gain vs incumbent | label |
|---|---|---|---|---|---|---|
| `NOTE_RISE` | 0.35 | 0.18 in 5/5 | +0.0375 (+0.0333, +0.0418), 0.0043 | +0.0249 | 0.18 +0.0375; 0.26 +0.0186; 0.52 -0.0294; 0.7 -0.0598 | swept, unstable |
| `NOTE_SLOW` | 0.6 | 0.3 in 5/5 | +0.0212 (+0.0167, +0.0263), 0.0048 | +0.0186 | 0.3 +0.0212; 0.45 +0.0076; 0.9 -0.0091; 1.2 -0.0188 | swept, unstable |
| `LEVEL_ATTACK` | 0.03 | 0.015 in 5/5 | +0.0381 (+0.0337, +0.0423), 0.0043 | +0.0085 | 0.015 +0.0381; 0.022 +0.0178; 0.045 -0.0271; 0.06 -0.0435 | swept, unstable |
| `LEVEL_RELEASE` | 0.15 | 0.075 in 5/5 | +0.0431 (+0.0369, +0.0488), 0.0059 | +0.0372 | 0.075 +0.0431; 0.11 +0.0213; 0.22 -0.0231; 0.3 -0.0428 | swept, unstable |
| `LEVEL_AVERAGE` | 5.0 | 2.5 in 5/5 | +0.0090 (+0.0047, +0.0140), 0.0047 | +0.0093 | 2.5 +0.0090; 3.8 +0.0057; 7.5 -0.0059; 10.0 -0.0063 | swept, unstable |

**Three layers, kept apart.**

1. *The script's own output* (`result-run.json`, `judge`): all five L4 fields, and `CHART_NOTE_MIN` of `#v3`, come out as `D (fit) pending gates (iv) and (v)`: the same value in 5 of 5 folds, the lower 90 % bound of the OOF gain above 0.002 (`CHART_NOTE_MIN` 0.0150, `NOTE_RISE` 0.0333, `NOTE_SLOW` 0.0167, `LEVEL_ATTACK` 0.0337, `LEVEL_RELEASE` 0.0369, `LEVEL_AVERAGE` 0.0047) and the half-width at most delta. The protocol did not call any of them unstable.
2. *A deviation from the pre-registration (L4).* The pre-registration says at most three fields change. `notes_protocol.py` merged the winners of its two grids and so produced a candidate of five fields (six with `NOTE_GAP`). That candidate is out of the cap (v), and it is an exploratory result, not a pre-registered one. Next time the pre-registration must either cap the pool at three fields or say how the acceptance trims it.
3. *The Lead's decision after the run (option C): keep the production values.* For the five L4 fields the stated reason is (v): five fields above the cap of three. Two remarks come after it and are not conditions of the pre-registration: the optimum of each is on the lowest screened value (x0.5), so no value is bracketed; and the truth is 25 solo piano tracks (about 1286 onsets each; the incumbent tells about 235 notes per track, the lower values tell many more), with no truth for a flicker of the visuals on rock, pop or electronic music, while the live notes change the density of `notes` and `hits` in the 11 scenes (the Phase 4c rule `notes -> hits` for drumless music).

The exact cells are in `PARAMS.md` and `tests/ledger.rs`, in the same words. *Response count:* "25 of 25 tracks change" is a count of tracks whose F or number of notes moves, a proxy, not a counter inside the branch. Before any `D` is claimed, a branch counter must be added.

**Decision of the Lead (5d, option C).** No value changes; the numbers above are the complete record, none of the gains is hidden. Lifting condition: a new pre-registration that extends the grid below x0.5 (x0.25) and picks at most three fields, with the owner's hand test of the note and hit density on non-piano music (design 3.5, with the Phase 4d hand test). `LEVEL_*` are `scene/audio.rs` constants that also feed the other live levels; their effect on `live_eval` digests would be visible in every scene.

## wc-c1a

Wave C C1a (TASK-4.39), **bytes-identical**: the inline row `onset event strength` (`chart.rs:1019`, `clamp(0.05, 1.0)`) is deleted. The analyzer gives a low, mid or high stream event the strength `round(odf, 2)` of a peak that `pick` accepted only at `pick_floor` (0.2) or above, and `drum.rs` keeps a `mid` event only while its strength times the weight stays at `pick_floor` or above, so the floor of 0.05 never bound on a chart the analyzer made, and `pick_floor` has been 0.2 since the port (`40f8e9ad0`). `events_in` clamps to 0..1 as it does a beat's strength (`chart.rs:1000`). The test `onset_event_strengths_are_the_streams_own_and_at_least_the_pick_floor` checks a chart made from audio and the pinned V1 to V4 charts: every stream event is at or above `pick_floor`, and the event told to a scene is the stream's own. The 864 dev charts are held to the base run byte for byte (`chart-analyzer/P5-PARAMS.md#wc-c1a`).

## wc-c1b

Wave C C1b (TASK-4.39), **pre-registered behaviour changes** of the visualizer's clock and level signals, in the sub-phase's own commit (never with a bytes-identical change): what moves and why. The analyzer's `eval` and the 285-D do not read these values (they are byte-equal to the base); `plan_eval` and `live_eval` do, and their sizes against the W_B base are in `#wc-c1b-data`.

- `TEMPO_STEP` (2 bpm) and `TEMPO_EXACT` (0.5 bpm) are deleted and replaced by one share of the tempo, `TEMPO_JND` (0.04): a glide of `tempo` or `beat_tempo` starts when the target steps by more than 4 % and ends within 4 % of the target. The class is `C (derivation)`: the 2 % to 6 % range of tempo discrimination is quoted from the literature (Drake and Botte 1993 as quoted; the paper was not read), so there is no standard to conform to and the row is not class A. Test `the_tempo_glide_starts_and_ends_at_one_share_of_the_tempo`.
- `CLOCK_ARRIVED` (0.002 beats) is deleted. The ease of `clock` between two beats, without a beat to trust, is a cubic Hermite curve of twice `CLOCK_STEP` that ends on the beat exactly and at rest, starts from where the clock is and as fast as it moves (the start speed held to `3 (to - from) / T`, the Fritsch and Carlson bound, and not below 0, so it never goes back and never passes the beat), and so has no distance at which to snap. Test `the_clock_eases_to_the_beat_and_stops_there_without_an_arrival_distance`.
- `LOCK_BEATS` 2.5 to 1.5 (`C (derivation)`): 1.5 periods are the edge between a beat on time and a beat missed (the same edge as `Params::skipped_beat`). The edge is counted in the beats of the meter's grid (`m.beats`), whose length in quarter notes (`bpm` is in quarters) is `bar_quarters / beats_per_bar`: 1.125 s at 120 bpm in 9/8, 0.75 s in 4/4 (test `locked_holds_in_a_compound_meter_through_a_jittering_beat`). `LOCK_SMOOTH` (row 84) is untouched. Test `locked_falls_to_zero_after_one_and_a_half_beats_without_one`.
- `LEVEL_BINS` (16) is deleted. The rank of the slow energy without a chart is the share of the time heard below it (plus half of that at it) in a 1024-level empirical distribution held in a Fenwick tree, with the time heard weighting a sample by `d e^(age / LEVEL_MEMORY)` (the same forgetting as before, kept in exponent form and scaled back when the exponent passes 500, so that it never overflows). Only the music heard adds to it: a pause, a seek or a new song adds no time, where the wall seconds of a paused frame did. Test `the_level_history_is_a_time_weighted_empirical_distribution`.

## wc-c1b-2

Wave C C1b-2 (TASK-4.39), **pre-registered**: the frame's wall time has two readers, and `MAX_WALL_DT` (row 94) is derived. `WallClock::tick` no longer cuts a frame at 1 s. `Signals::tick` and `HitCounter::tick` take `min(wall_dt, MAX_WALL_DT)` for every fade (`approach` and the exponential decays: the envelopes, the smoothings, the bands) and the whole frame for what counts time (`now` and so the cooldowns, the tempo glide, `since_beat`, the phases of `clock` and `flow`, the ease of `clock`). `MAX_WALL_DT` is the slowest time constant of `decays` (a test holds the list to every time constant of the file) times `ln 510`, 9.3516 s, rounded up to 9.36 s so that `exp(-MAX_WALL_DT / 1.5)` is 1/512.9, under 1/510, with no tolerance in the test. Tests `max_wall_dt_is_the_slowest_fade_to_half_a_display_step` (it counts the readers, two, and fails if a third appears) and `a_frame_longer_than_the_cap_fades_as_the_cap_and_counts_all_its_time` (a frame of `MAX_WALL_DT` and one of ten times that leave every output the same to the bit; a frame of 30 s lets a cooldown of 16 s run out where one of 1 s does not).

After the app was away (a frame of minutes): the fades are over; `flow` and `clock` read the real elapsed time (`flow` adds `elapsed * tempo / 60 * activity`, and a trusted `clock` adds `elapsed * beat_tempo / 60` and then takes the beat's phase and the nearest whole beat, so it lands on the beat of the chart, not on a count of the stall); `since_beat` and the glide count the stall in full, so `locked` is down and a tempo glide is over. The events (beats, hits) are not counted over the stall: `EventCounter::MAX_JUMP` and `HIT_MAX_FRAME` still refuse a jump of the song time (they stay `none`).

Not done, and why (lead's rule: keep a row `none` when a source cannot signal a seek, with the code that shows it): `SEEK_THRESHOLD` (row 72), `HIT_MAX_FRAME` (row 77) and `MAX_JUMP` (row 95) stay `none`. They stand in for "the song time broke", which no source tells explicitly. The report of the player a visualizer gets is a position and a state: `set_playback_with_prior` and `set_stream_playback` (`native/hub/src/session/mod.rs`, from `PlayerStatus`, which has no seek field), `set_feed_playback` (`native/hub/src/backends/remote/mod.rs:702`, a remote renderer's progress), and the seeks of the OS media controls and a restore, which `playback/src/controller.rs:200` and `playback/src/player.rs:536,623` make inside the player. A seek counter would need a field in `PlayerStatus` (15 literals in the hub tests) and in the feed's wire message, and it would still not exist for the remote feed. Inferring the break from two reports (the new position against the old plus the time between them) is not parameter-free either: a report's own jitter is as large as the gap that tells a seek from a late report, which the 0.3 s of `SEEK_THRESHOLD` papers over.

## wc-c1b-data

What the sub-phase C1b moves, measured on the 864 dev tracks of the gates run of `70a1ac3f4` (`wave-c1ab-gates-r0`), against the W_B base (`6c22f7570`). The analyzer is the same: the 864-dev `eval` (none and some) and the 285-D features are byte-equal (`eval compare --strict` finds 0 differences, `cmp` of the features is 0). What moves is what the signals of `visualizer` give.

**`plan_eval`** (the plan of the scenes runs the visualizer's decider, so it reads `level`, `locked` and `tempo`). 864 tracks paired, 0 missing or failed; the grid beats of the charts are unchanged in 864 of 864. `tempo` is identical in 208 tracks and differs in 656, by at most 0.12 of the base in any cell (0.1215 at most, smd/piano-onsets; 0.04 to 0.09 in most genres): this is `TEMPO_JND` replacing the 2 bpm step, a glide that now starts at 4 % of the tempo instead of 2 bpm. In every cell `KS(hit)` is 0.0000 and `hits/min`, `hits max/s`, `strong/min` and `r(intensity)` are +0.000; the cells that move are `cuts/min` (-0.146 gtzan/pop, -0.124 corpus/built, +0.081 smd/piano-onsets, +0.059 asap/piano-classical), `effects/min` (at most 0.06), `lvl chg/min` (+0.107 asap/piano-classical, +0.010 smd/piano-onsets) and `locked` (at most 0.001). The plan's own tempo gate (made for analyzer changes) therefore fails for 656 tracks, and `--strict` cannot hold; `tools/wave-c/plan_structure.py` holds what must not move.

**`live_eval series-diff`** (10 tracks, 80 rows, 625,077 frames): 19 of 21 fields have 0 frames that differ (`energy`, `kick`, `snare`, `hat`, `music_energy`, `hits`, `notes`, `impacts`, `cues`, `beats`, `intensity`, `drive`, `band_low`, `band_mid`, `band_high` and the others). `level`: 80 of 80 rows, 621,675 frames differ, max 0.246, mean 0.0217, sum 277,993.0 to 276,266.3 (the rank is now a 1024-level distribution; the 16-bin histogram stepped by 1/16). `flow`: 80 of 80 rows, 599,956 frames, max 1.054, mean 0.136, sum 121,470,085.8 to 121,500,556.2 (+0.025 %; the tempo glide ends earlier or later). The limits of the tool (any other envelope 0.05) are for a change that is meant to move one field, so its verdict is FAIL for `level` and `flow`, as it should be.

**`rhythm_bench`** (5 paired ABBA rounds, 8 settings, base against head; A/A is the base against itself). A/B, ratio new / base: mean 0.998 to 1.002; p99 0.975 to 1.015 (44100 Hz 20 fps steady 0.995, 30 fps 1.001, 60 fps backlog 1.000, empty 0.991, steady 0.975; 48000 Hz 20 fps 0.993, 30 fps 1.003, 60 fps steady 1.015); max 0.920 to 1.065; the p99 of the 60 fps steady cell is 0.0310 ms for the base and 0.0317 ms for the head. A/A of the same binary: mean 0.999 to 1.002, p99 0.991 to 1.013 (44100 Hz 60 fps steady 1.013), so the noise floor of this host at a 31 microsecond frame is 1.013, and a +1 % limit cannot tell a head from itself there. The gate is therefore: every p99 at most 1.01, or at most the largest p99 of the A/A pairs plus 0.005 (here 1.018), with both verdicts PASS and every mean at most 1.005 (`tools/wave-c/bench_noise_floor.py`, which prints every value and the floor it held it to). The Lead ruled on the 1.015 of 48000 Hz 60 fps steady (0.7 microseconds) as inside the A/A noise.

R2 note (Opus, the only P2 of C1b R2): the floor of the p99 gate is taken across the rounds and the cells (the largest A/A p99 of any cell, here 1.013 at 44100 Hz 60 fps steady, plus 0.005), not cell by cell, so a cell is held to the noise of the host and not to that of its own five rounds. The Lead's ruling stands: the 31 microsecond frame is the same work at either rate, 0.7 microseconds of it is under the noise of one run of the same binary against itself, and the CP3 run (`wave-c1cde-gates`, the same script) measures the head again.

## wc-c1c

Wave C C1c (TASK-4.39), **pre-registered behaviour changes** of the loudness framework S1 (EBU Tech 3341 and 3342, BS.1770-5), visualizer side; the analyzer side is `chart-analyzer/P5-PARAMS.md#wc-c1c`, which also records what the stop-loss of design section 10 kept (the old `loud01` curve, so `Params::local_floor` and the percentile fields stay `none`).

- **ChartV5** (`VERSION` 5): the chart carries `section_loudness_lu` (a section's gated loudness in LU against the song's gate, one per section), `loudness_p10` (the 10th percentile of `curves.loudness`, **on the scale of that curve**, 0 to 1, over the frames whose momentary K-weighted loudness is at or over the Tech 3342 relative gate; 0 where there is none) and `silent_spans` (`[start, end)` where the S-weighted power, a time constant of 1 s, is at or under the song's gate: the Tech 3342 relative gate of -20 LU, never under the absolute gate of -70 LUFS). `ChartV1` to `ChartV4` are frozen copies of the layouts of the earlier versions. A chart of version 4 and under (`version < 3`, lengths that do not fit, or a curve with none of the three fields) has no number that was measured on the version 5 scale, and none is made up for it: `with_frozen_loudness` gives it 0 LU for each section (nothing reads them: `CUE_LIFT` is deferred), the 10th percentile of its own curve over the frames above 0 and, as its silent spans, the runs where its curve is 0 (the curve's own floor; there is no `FROZEN_SILENCE` and no `FROZEN_LOUD_RANGE_DB`, they were new rows of the first C1c commit and are gone). Tests `the_version_4_layout_is_pinned_byte_by_byte`, `the_version_5_layout_is_pinned_byte_by_byte`, `the_loudness_of_a_chart_that_does_not_fit_is_refused`, `a_decoder_of_version_4_refuses_a_version_5_chart`, `the_silent_floor_is_the_analyzers_silence`, `the_audible_is_one_at_the_percentile_of_a_song_of_narrow_dynamics` and `a_bundle_with_no_section_and_no_loudness_fields_is_made_from_its_curve`.
- `SILENT_SPAN` (1 s, a hold time of the player's) is deleted: what is silent is what the chart's spans say (`a_silent_span_of_the_chart_is_silent_to_its_end_and_no_longer`). `SILENT_LOUDNESS` (class `none`, a duplicate of `Params::silence` since Wave A) stays in the Wave A table as it was; its parent is deleted by the analyzer's C1c, and a deleted parent is legal for a dedup of an earlier wave.
- `AUDIBLE_FULL` (0.25 of the curve) is deleted: `MusicValues.audible` (a field appended to the ABI, 62 words of 64) is the loudness over the song's 10th percentile on the chart's scale, 0 to 1, from the chart (`audible_of`) or from the live tracker's histogram (`LiveLoudness`, 400 ms blocks every 100 ms, a gate 20 LU under the power mean of the blocks, and the 10th percentile above it). Until three seconds of blocks are above the absolute gate, `audible` is 1 over the gate and 0 under it. Test `audible_is_what_the_music_says_is_heard_and_stays_in_0_to_1` and `the_live_loudness_reads_a_tone_in_the_blocks_and_bins_of_ebur128`.
- Live tracker (out of scope): `FLUX_FLOOR` and `SILENT_POWER` are deleted (the K-weighted absolute gate of the analyzer, `silent_power()` = 1.17246530458e-7, takes both; `nothing_is_an_onset_under_the_absolute_gate`, `silent_power_decides_the_energy_at_a_fade_in`); `ENERGY_SHORT_SECONDS` is the analyzer's `S_WEIGHTING_S` (`C (mirror)`, `the_live_constants_mirror_the_analyzer_s`) and is read as the exact discrete step of an exponential average of that time constant over a K-weighted power (`the_short_energy_is_the_s_weighting_with_the_exact_discrete_step`); `BLOCK_OVERLAP`, `BINS` and `BIN_LU` are new rows.
- `CUE_LIFT` is **deferred**: reading a lift as a rise of `section_loudness_lu` of at least a loudness JND is not in this commit; the row stays `none` and the cue still reads `section_energy`, while the chart now carries `section_loudness_lu` for it.

## wc-c1e

Wave C C1e (TASK-4.39): the live tracker takes the chart analyzer's frame rate (S11, S6 live). The analyzer side has nothing: `chart-analyzer/P5-PARAMS.md#wc-c1d`.

- `HOPS_PER_SECOND` is `chart_analyzer::front::FPS` (100.2273) and `FEEL_RATE` is the same (`C (mirror)`): a hop was 441 samples at 44.1 kHz and 480 at 48 kHz (100 per s, not the analyzer's 100.23). The hops are now cut where the running sum of `sample_rate / FPS` crosses a sample (440 samples at 44.1 kHz, 478.9 at 48 kHz); the tracker's time constants are counted in this rate. Test `the_hops_come_at_the_frame_rate_of_the_analyzer_at_any_sample_rate`.
- `FLUX_LAG` (2 hops) and `COMPRESSION` (1000) are the analyzer's `raw_low` lag and `compression` (`C (derivation)`, pinned equal by `the_live_constants_mirror_the_analyzer_s`): a `C (mirror)` label needs a constant to define the row as, and these two are fields of `Params`.
- **`WINDOW_SECONDS` (rows 108) and `FFT_SIZE` (row 97) stay `none`: the stop-loss.** The design moves the live window from 20 ms (1024 samples) to the 46.44 ms frame (2048 samples at 44.1 kHz; 48 kHz in the order 2229, 2250, 2048, never 4096). The pre-check on `rhythm_bench` (48 kHz, 2 rounds) was run while the six-worker dev eval ran on the same host and was wrong about the base (its base runs were slowed by that load): the CP3 gate run (quiet apart from the host's always-on processes, 5 paired ABBA rounds of the base against the head, mean ratio) shows the head at 1.33 to 1.53 times the base in all 8 settings, and `44100hz_60fps_backlog` p99 0.5923 ms (1.787 times, over the 0.3481 ms budget). The split by commit (the gate's base copy, the same 10 tracks, interleaved): 48 kHz 20 fps mean 0.00087 (base), 0.00102 (C1c and C1d, 1.17 times), 0.00134 (C1e with the 2048 window, 1.54 times); 44.1 kHz 60 fps 0.00138, 0.00153, 0.00185. So the 2048 window alone costs about 30 % of the base; it is reverted (the window stays 0.02 s rounded up to a power of two, the display FFT 2048), with both rows `none`.
- **What is left of the cost is C1c's** (`P5-PARAMS.md#wc-c1c`): the live K-weighting, two `f64` biquads per sample, is 3 ns per sample (12 cycles of dependent latency per sample), 11 to 17 % of the base's mean (0.00015 CPU seconds per second of audio, 0.0085 ms of the p99 of a frame at 20 fps). Holding the filter state in registers over a hop and summing each state update so that the term that waits for the output is last (`KWeighting::add_squares`; the numbers of `process` to rounding) takes it to 1.03 to 1.05 times the base's mean and 1.01 to 1.07 times its p99 (`44100hz_60fps_backlog` p99 0.3544 ms against the budget of 0.3481 ms, which is 1.05 times the base's own 0.3315 ms), measured with the gate's copies of the binaries, 2 pairs, interleaved. The I-rhythm gate (mean ratio at most 1.02, p99 at most 1.05) cannot hold with a per-sample K-weighting; see the report of the CP3 run for the absolute numbers against the 0.25 ms budget.

`none` in the visualizer 26 to 25 (`FEEL_RATE`), in the live tracker (out of scope) 10 to 7 (`HOPS_PER_SECOND`, `FLUX_LAG`, `COMPRESSION`).

## wc-c2d

Wave C C2d (TASK-4.39), the melody-note and level fit of S12. This section grows with each commit of the sub-phase.

### C2d-0: the signal-layer flash limiter (pre-registered behaviour change)

- In `Signals::tick`, cues (a section's lift is a cue), impacts and notes share one limiter: at most `FLASH_COUNT` (3) in any closed window of `FLASH_WINDOW` (1.0 s) of wall time. A fourth is dropped: its count stays 0 and its envelope (`cue`, `impact`, `note`) is not raised. A cue the bar grid asks for and the limiter drops is asked for again on the next frame (the count of bars is not cleared); an idle cue, an impact and a note that are dropped are gone. The grant order inside a frame is cue, impact, note (notes are the most frequent, so a burst of them cannot starve a cue).
- **What it is not.** `FrameSnapshot` is CPU data without pixels, so this is a count of events, a proxy for those three kinds of event. The 10-degree luminance and red-flash test of WCAG 2.2 SC 2.3.1 is a separate Flutter and shader track. Hits (`HIT_GAP`, 4 per s: a beat or a drum, not a jump in brightness) and the director's hard cuts (a layer of its own, for that pixel track) are outside this limiter by the Lead's ruling; it does not bound them.
- **Class.** `C` for both constants: the count and the window are the success criterion's own; the label is a derivation, not a conformance claim (R11).
- Tests: `tests/wave_c_c2d.rs`: in a dense burst (a rise of the mids every 0.1 s plus a kick every 0.5 s for 30 s) no closed 1.0 s window holds more than 3 events and the burst still makes at least 60; a note every second is not touched (all 30 of the 30 rises are told). `scene/signals.rs`: `the_flash_window_is_closed_at_both_ends`, and `the_places_of_the_window_go_to_a_cue_then_an_impact_then_a_note` (with one place left a frame that has a cue, an impact and a note gives it to the cue; with two, the cue and the impact; the dropped ones raise no envelope).

### C2d-1: the melody-note and level fit (pre-registered, then run once)

**Pre-registration** (fixed before any grid was run; `tools/wave-c/build_melody_tracks.py`, `gen_grid.py`, `calib_select.py`, `examples/note_calib.rs`).

- **Truth, three domains, `dev` splits only** (`aux-dev` through `guard::open_aux`, SMD `dev` through `guard::open`; `888-test` and `aux-holdout` are never opened; the build has no `final-test-confirm`). `guitarset`: the 120 `_solo` recordings of `aux-dev` (CC BY 4.0), note onsets of the six strings, a chord (30 ms) one onset. `slakh`: the first 120 tracks of `aux-dev` in the order of `sha256("wc-c2d-slakh|" + key)` that have a melody stem (CC BY 4.0; 5 tracks of the order had none and were passed over). `smd`: the 25 dev tracks of `P5-FOLDS.json`. Every track is scored over its first 90 s. The tracks file hash: `sha256 0d8b6c40ba9b6a8fa44487d1c7faea6bcff75df80a7bf0279abe55ee8d811ef4` (`tracks.json`, frozen with the fits in `tests/data/wave_c2d_fits.json`, built by `build_melody_tracks.py`, it lists the truth inline).
- **Melody stem rule, `C (routing)`** (Slakh): among the rendered pitched stems of a track, over the first 90 s: (1) near-monophonic, at most 10 % of the stem's notes start while the note before still sounds by more than 50 ms; (2) active, the notes cover at least 30 % of the window; (3) of those the stem with the highest median pitch, ties to the longer active time. No stem passing: the track is left out.
- **Objective**: F at 50 ms of the estimated notes against the melody onsets; a point scores the macro mean over the three domains of the domain mean F. Chart notes (`CHART_NOTE_MIN`, `NOTE_GAP`): the chart of the track (the analyzer's own, `analyze_file`) through `plan_builtin`; live notes (the rest): the player's live path, 44.1 kHz at 30 fps, no chart.
- **Groups of at most 3 fields**: `CHART_NOTE_MIN` x `NOTE_GAP` (chart); `NOTE_RISE` x `NOTE_SLOW` (live); `LEVEL_ATTACK` x `LEVEL_RELEASE` x `LEVEL_AVERAGE` (live). Grids: the incumbent times {0.25, 0.35, 0.5, 0.7, 1, 1.4, 2} for the first two groups (49 points each), times {0.25, 0.5, 1, 2, 4} for the levels (125 points). Fields outside a group stay at their value.
- **Gates** (all must hold, else the values and the reason stay): the best point is **interior** (in no field the least or the greatest value of the grid; an edge is `swept, unstable`); at least 4 of the 5 outer folds (groups of tracks, by `sha256("wc-c2d-fold|" + group) mod 5`) choose the same point from the other four folds; response at least 5 % (the share of tracks whose number of notes differs from the incumbent's, counted in the branch); the out-of-fold macro change above 0.002 with a one-sided cluster bootstrap (the `group` of a track - a GuitarSet player, a Slakh song, an SMD piece - resampled as one within each domain, 2000 resamples, fixed seed) H0 `delta <= 0.002`, Holm step-down over the three groups at alpha 0.025; the lower 2.5 % bound of the change on the `guitarset` and `smd` domains above -0.01. `LEVEL_ATTACK`/`LEVEL_RELEASE` fallback: when the group has no accepted point, the IEC 61672-1 time constants I (35 ms rise) and F (125 ms fall) are tried against the incumbent with the same non-inferiority bound (no fit, no selection among them).

**Results** (`wave-c2de-calib/grp/g1..g3-out.json`: the cached grids with each track's `group` filled in from `tracks.json`; F = macro mean of the three domains; incumbent 0.5913 for the chart notes and 0.2455 for the live notes). The clusters: 4 GuitarSet players, 120 Slakh songs, 25 SMD pieces. The first run of this section resampled single tracks (the `group` was not read); the numbers below are the cluster bootstrap the pre-registration names.

| group | best point | F at it | folds that choose it | response | out-of-fold change [95 % CI] | domain change (lower bound): smd / guitarset / slakh | Holm p (threshold) | verdict |
|---|---|---|---|---|---|---|---|---|
| `CHART_NOTE_MIN` x `NOTE_GAP` | 0.15, 0.14 (interior) | 0.5940 | 3 of 5 | 63% | +0.0020 [-0.0009, +0.0049] | +0.0136 (+0.0082) / -0.0068 (-0.0126) / -0.0009 (-0.0027) | 0.49 (0.025) | `swept, unstable`: folds, Holm, guitar bound. The F is flat in `CHART_NOTE_MIN` (0.075 to 0.15 tie). |
| `NOTE_RISE` x `NOTE_SLOW` | 0.0875, 0.15 (both x0.25, the edge) | 0.3567 | 5 of 5 | 100% | +0.1112 [+0.1004, +0.1227] | +0.1146 (+0.1009) / +0.1512 (+0.1273) / +0.0677 (+0.0586) | 0.0005 (0.0083) | `swept, unstable`: at the edge again, with the grid taken to x0.25. The F climbs while the notes get denser (15,289 to 24,993 over the tracks): the target is every note of the melody and the estimate is a threshold crossing, so the more it fires the more it matches. |
| `LEVEL_ATTACK` x `LEVEL_RELEASE` x `LEVEL_AVERAGE` | 0.0075, 0.0375, 1.25 (x0.25 and the edge) | 0.3610 | 3 of 5 | 100% | +0.1105 [+0.1043, +0.1165] | +0.1079 (+0.0954) / +0.1601 (+0.1503) / +0.0634 (+0.0555) | 0.0005 (0.0125) | `swept, unstable`: at the edge, 3 of 5 folds. |

The limiter of C2d-0 (3 events per second) is not what stops the fit: the best points still sit at the edge of the grid with it in place. The honest reading is that this truth rewards density and that no interior optimum exists on it, so the density constants stay `none`.

**IEC fallback** (`LEVEL_ATTACK` and `LEVEL_RELEASE`; paired change against the incumbent, no fit; cluster bootstrap, the lower bound of the 95 % interval of each domain):

| point | F change [95 % CI] | lower bound smd / guitarset / slakh | notes | verdict |
|---|---|---|---|---|
| attack 0.035 s, release 0.125 s (I and F) | +0.0032 [+0.0017, +0.0047] | +0.0006 / +0.0021 / -0.0006 | 15,289 to 16,001 | not taken as a pair: its gain is the release's, the attack costs it (see the next two rows) |
| attack 0.035 s alone (I) | -0.0077 [-0.0091, -0.0061] | -0.0091 / -0.0141 / -0.0067 | 15,289 to 15,037 | guitarset lower bound under -0.01: **not taken** (`LEVEL_ATTACK` stays 0.03, `none`) |
| release 0.125 s alone (F) | +0.0112 [+0.0097, +0.0128] | +0.0072 / +0.0165 / +0.0025 | 15,289 to 16,253 | non-inferior on all three domains, the gain positive on all three: **taken** |

`LEVEL_RELEASE` 0.15 to 0.125, `C (derivation: IEC 61672-1 F time weighting, 125 ms; class C pending the verbatim standard, R11)`. The clause of IEC 61672-1 is not opened, so the row is not A. `LEVEL_ATTACK` stays 0.03: the standard's I rise (35 ms) alone is worse than the incumbent on the real recordings, and the pair is not claimed. Test `the_level_release_is_the_iec_fast_fall`. The live outputs `band_*`, `mids` and so `notes` change with it (pre-registered behaviour change); `live_eval` fields and series and `rhythm_bench` are in the gates of the sub-phase. `LEVEL_AVERAGE` stays `none` (swept, unstable).

`none` in the visualizer 25 to 24 (`LEVEL_RELEASE`); `LEVEL_ATTACK`, `NOTE_RISE`, `NOTE_SLOW`, `NOTE_GAP`, `CHART_NOTE_MIN` and `LEVEL_AVERAGE` stay `none`.

## wc-c2e

Wave C C2e (TASK-4.39), the live tracker: S11 (the drum-onset constants) and S1 (the long energy). This section grows with the results below.

### S1: the long energy is the integrated loudness since the song began (pre-registered behaviour change)

- `ENERGY_LONG_SECONDS` (20 s) is deleted. `energy` of the live tracker is `10^((L_S - L_I) / 20)` (the amplitude ratio, the offsets of both loudnesses cancel), capped at 4 as before, with `L_S` the S-weighted loudness (`ENERGY_SHORT_SECONDS`, the exact discrete step) and `L_I` the integrated loudness since the song began: the mean power of the 400 ms blocks over the relative gate `INTEGRATED_GATE_LU` (-10 LU under the mean of the blocks over the absolute gate), read from the histogram of C1c (`BIN_LU` 0.1 LU) at each bin's lower edge, updated on each block (every 100 ms, a scan of at most `BINS` bins). Cold start: until 3 s of blocks are over the absolute gate the mean over the absolute gate alone stands in for `L_I`; before the first block the energy is 1 if the sound is over `silent_power()` and 0 otherwise. A new song restarts the tracker (A2b-1), so the integration starts again.
- `INTEGRATED_GATE_LU` is a new row, `C (derivation)`: the clause of BS.1770-5 is not opened (R11), so the row is not A, and no row of this change is claimed as A. The mechanism is the existing histogram of C1c (`BLOCK_OVERLAP` C, `BINS` C, `BIN_LU` B), so the delete has a labelled parent (W-C2).
- Tests: `conformance_the_live_integrated_loudness_leaves_out_blocks_under_the_relative_gate` (30 s at -23 LUFS and 10 s at about -50 LUFS read -23.0 integrated, against -24.2 over the absolute gate alone), `the_long_energy_is_the_integrated_loudness_since_the_song_began` (the constant is named nowhere), and the tracker tests (`silent_power_decides_the_energy_at_a_fade_in`, `a_new_song_at_the_same_rate_starts_the_tracker_over`, `the_tracker_has_onsets_and_energy_and_no_tempo`) pass unchanged but for the name of the long average.
- `live_eval` (fields and series-diff) and `rhythm_bench` of the sub-phase are in `wave-c2de-gates/` (see the end of this section).


### S11: the live drum-onset constants (fit on `aux-dev`, none accepted)

Tracks: 120 Groove MIDI and 120 Slakh drum-stem mixes (truth: the drum onsets by class), 60 GuitarSet recordings with no drums (their hits are false alarms); 90 s each, `LiveReplay` at 44100:60 (`drum_calib`, `tools/wave-c/build_drum_tracks.py`, tracks sha256 `6bb593744b05bc69b2e466b629276bbb467a1d08ee7685a8568c17520902432c`); only `aux-dev` is opened. Selection as C2d (nested out-of-fold, 5 folds, cluster bootstrap B=2000 over the `group` of a track: 13 Groove groups, 120 Slakh songs; Holm across the three groups). The GuitarSet recordings have no truth, so they are not part of the objective or the bootstrap: they only enter the false-alarm gate, at most x1.10 of the incumbent's hits. Frozen data: `tests/data/wave_c2e_fits.json`.

| group | fields | chosen | interior | folds agree | OOF dF | 95 % CI | p (Holm) | false alarms (GuitarSet) | why not taken |
|---|---|---|---|---|---|---|---|---|---|
| d1 | BAND_KICK_HIGH, BAND_SNARE_HIGH, BAND_HAT_LOW | `BAND_KICK_HIGH=112,BAND_SNARE_HIGH=5600,BAND_HAT_LOW=7000` | yes | 2/5 | +0.0051 | [+0.0010, +0.0105] | 0.0745 (Holm 0.0250) | x1.00 | only 2 of 5 folds choose it; Holm: p 0.0745 over 0.0250 |
| d2 | FLUX_AVERAGE_SECONDS, MIN_PEAK, LIVE_HIT_MIN | `FLUX_AVERAGE_SECONDS=6,MIN_PEAK=4.2,LIVE_HIT_MIN=0.25` | no | 3/5 | +0.0149 | [+0.0090, +0.0225] | 0.0005 (Holm 0.0083) | x1.15 | the optimum is at an edge of the grid; only 3 of 5 folds choose it; false alarms on the real recordings x1.15, over x1.10 |
| d3 | ONSET_DECAY_SECONDS, PEAK_DECAY_SECONDS | `ONSET_DECAY_SECONDS=0.06,PEAK_DECAY_SECONDS=1.25` | no | 2/5 | +0.0063 | [+0.0014, +0.0120] | 0.0420 (Holm 0.0125) | x1.14 | the optimum is at an edge of the grid; only 2 of 5 folds choose it; Holm: p 0.0420 over 0.0125; false alarms on the real recordings x1.14, over x1.10 |

No group is taken: `LIVE_HIT_MIN`, `rhythm.rs::BANDS` (edges), `FLUX_AVERAGE_SECONDS`, `ONSET_DECAY_SECONDS`, `PEAK_DECAY_SECONDS` and `MIN_PEAK` keep their values and stay `none`. d2 has the largest gain (the hit threshold falls to the edge 0.25) but buys it with more false alarms on real recordings (×1.15), so the gain is not a better detector. `scene/audio.rs::BANDS` has no onset truth of its own (levels, not onsets) and no fit here; it stays `none`. The gates of the sub-phase (`live_eval`, `rhythm_bench`) are in `wave-c2de-gates/`.

## wc-c2h

Wave C C2h (TASK-4.39), S9: the fit of `CLOCK_PULL` against recorded play sessions. **No fit: the row stays `none (no truth: clock control)`, and no real session was recorded.**

**What exists.** `examples/clock_record.rs` records and scores scripted sessions of the player's own clock law. Since this commit it does not copy the law: it drives `SongClock::tick_with` (the code `SongClock::tick` runs with `CLOCK_PULL`, reached through `visualizer::wave_c_probe`), and `tick_is_tick_with_the_pull_constant` (`chart.rs`) and `the_pull_here_is_the_players` (the example) hold the equality to the bit. The older copy of the example had been left with the law of C0; it is gone. (The explicit seek event and the deletion of `SEEK_THRESHOLD`, `HIT_MAX_FRAME` and `MAX_JUMP` that the design of S9 describes are not in the code: `SEEK_THRESHOLD` is still a row, `none (no truth: clock control)`, and `SongClock::tick` still uses it. The fit below is of the clock as it is.)

**What is not.** A real session needs the output stream's sample count as the truth and the reports as the engine sends them. The `playback` engine reports the position from a tokio interval (`PROGRESS_INTERVAL`, 100 ms, `MissedTickBehavior::Skip`, `playback/src/internal.rs`), and its tests run on a virtual clock; this station has no audio session a script can drive and read the callbacks of. Nothing here is a recording, and no jitter or drift of the real reports has been measured. The sessions are generated: the song position is exact and each report arrives up to the stated jitter early or late (a uniform generator); the script is play 8 s, seek, play 6 s, pause 3 s, play 5 s, seek, pause 1 s, play 6 s, at 20, 30, 60 and 120 frames a second, 10 seeds per cell.

**Scripted result** (`tests/data/wave_c2h_fits.json`, 4 jitters x 4 frame rates x 10 seeds = 160 sessions; the score is the RMS of the shown time against the truth over the playing frames outside the second after a seek or a pause; the constraints are that no frame runs backwards and none jumps out of +45 ms / -125 ms (ITU-R BT.1359-1, class C: the standard was not read here); the pull is chosen on 4 folds of seeds and scored on the fifth):

| jitter | best feasible pull | RMS at the best | RMS at 0.1 (today) | RMS out of fold | frames running backwards at pull 1 |
|---|---|---|---|---|---|
| 0 ms | any (exact reports) | 0.0 ms | 0.0 ms | 0.0 ms | 0 |
| 10 ms | 0.02 (interior) | 1.6 ms | 3.0 ms | 1.6 ms | 0.8 % |
| 30 ms | 0.02 | 5.5 ms | 9.5 ms | 5.5 ms | 3.2 % |
| 80 ms | 0.02 | 16.6 ms | 28.6 ms | 16.6 ms | 5.3 % |

**Why it is not a fit.** In every jittered stratum the best feasible pull is 0.02, on all five folds, and it is an interior optimum of the scripted world: a pull of 0 (never follow a report) is worse (RMS 3.8, 11.1 and 30.9 ms at 10, 30 and 80 ms of jitter against 1.6, 5.5 and 16.6 ms), and so is 0.05 (2.2, 7.4 and 22.5 ms). But where that optimum lies is set by two numbers nobody measured: the jitter (the generator's amplitude) and the drift, which is zero here. A real output clock drifts against the wall clock (the sample clock of the device, underruns, a resampler) and a pull has to follow that drift, which would move the optimum up; the simulation cannot have it without making its size up. So 0.02 is the optimum of an assumed jitter and no drift, not of the engine, and the ledger keeps `none (no truth: clock control)` because the file is `scripted` (no recording of the engine's sample count). What the constraints allow is a ceiling: no frame runs backwards up to a pull of 0.5 at 10 ms of jitter, 0.2 at 30 ms and 0.1 at 80 ms (0.15 runs 0.6 % of the frames backwards); 0.1 is feasible at every scripted jitter, at the ceiling of the largest. Outcome 3 of the pre-registration (no truth: the row stays) holds; outcome 2 (deleting the smoothing) is excluded as well, since at 10 ms jitter or more a pull of 1 breaks the zero-backward constraint.

**To lift it:** record the engine (`clock_record` reads the same text format: `S`, `R`, `F` lines; a file from a real run scores with `clock_record fit FILE`) with the reports as the visualizer gets them and the device's sample count as the truth. The state `none` stays 24 in `visualizer/PARAMS.md`.

## wc-c3

The C3 close of the ledger (W-C3, the mirror rule, held at C3). The inline row `live feel band` (`scene/audio.rs:150`) was missed before Wave C and was registered at C0 as `C (mirror: Params::feel_band)`, on the expectation that C2c would move `Params::feel_band` out of `none`. C2c refused the one candidate that would have made it a derivation, `(0.5, 10.0)` (the 100 ms to 2 s synchronisation band): it fails 22 rules on 864-dev and 1 on aux-dev (`chart-analyzer/P5-PARAMS.md#wc-c2c`), and `Params::feel_band` stays `none (underpowered)` in `chart-analyzer/PARAMS.md`. A mirror of a `none` row is `none`, and W-C3 is not relaxed. So the row is `none (no truth: feel; mirrors Params::feel_band, which stayed none in C2c)`.

Counts. The row is a C0 add of a row that was already `none`-class in substance, so it is not a Wave C move: the in-scope start (`NONE_START_VZ`) is 36 (the 35 rows of Wave C C0 plus this one), the ceiling (`NONE_CEILING_VZ`) is 25, and the equation `36 - 11 = 25` holds (11 rows left `none` in scope in Wave C). `FROZEN_NONE` and `FROZEN_NONE_INLINE` are history and are not edited: the row is not a frozen row, so `none_rows_are_frozen` lists it as a row born after the freeze that is `none` (see `C0_ADDED_NONE_INLINE` in `visualizer/tests/ledger.rs`). The test `the_live_feel_band_is_the_analyzers_feel_band` stays: the two literals are held equal, so that if `Params::feel_band` is ever moved out of `none`, this row can follow it. `visualizer/PARAMS.md`: C 57 to 56, `none` 24 to 25.

No other mirror targets a `none` row: the ledger's W-C3 check passes for every other `Mirror` row of both crates.
