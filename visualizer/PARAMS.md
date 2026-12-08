# Parameter ledger of the analysis-to-signal path

A ledger only: the visualizer has no `Params` struct. It covers `src/chart.rs` (how the chart is
read), `src/scene/signals.rs` and `src/scene/inputs.rs` (the signals made from the chart or the live
audio) and `src/moments.rs` (which effects play where; there is no `scene/moments.rs`), and the
decisions of `runtime.toml`. Stage 0a of the visualizer analysis work (plan-v4, TASK-4.39).

`tests/ledger.rs` checks that every `const` in those four source files (outside their test modules) and
every number key of `when` and every `fallback` of `runtime.toml` has exactly one row here, that no
row names something that is gone, and that a row's `file:line` is the line that declares it. The
constraint table is not checked.

## Classes

- **A**: a published standard or paper gives the value.
- **C**: a derivation from other rows.
- **E (pending hand test)**: editorial, a visual design choice: cut cadences, effect chances, decay
  feel, motion speed. The owner approved this class; each value is the one in use today and has not yet
  been set by a recorded hand test. A row moves to `E` with a date when it is.
- **none**: no source: guards, structural numbers, and copies of analyzer values.

A value that mirrors an analyzer value (`SILENT_LOUDNESS`, `PULSE_CONFIDENCE`) is classed with the
analyzer's value, which is `none`.

## Constraint

| name | where | value | source | class | note |
|---|---|---|---|---|---|
| WCAG 2.3.1 Three Flashes or Below Threshold | every scene | at most 3 flashes in any 1 s period, or the flash below the general flash and red flash thresholds | W3C, WCAG 2.2, Success Criterion 2.3.1 (Level A), https://www.w3.org/TR/WCAG22/ (read 2026-12-08) | A | Holds on top of every `E` row, in every cell of the coverage matrix. No code enforces it yet. `HIT_GAP` (0.25 s) allows 4 hits per second. |

## Constants

| name | file:line | value and unit | in s or Hz | class | source | note |
|---|---|---|---|---|---|---|
| `STREAMS` | `chart.rs:36` | 5 names |  | C | derivation: the analyzer's stream order (`chart_analyzer::chart::Streams`) | A lead of `i + 1` is stream `i`. Structural. |
| `EVENT_DECAY` | `chart.rs:38` | 0.12, 0.12, 0.08, 0.15, 0.6 s | e-folding time of an onset's fade, per stream (low, mid, high, harmonic, phrase) | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Decay feel of the chart's events. |
| `SEEK_THRESHOLD` | `chart.rs:41` | 0.3 s |  | none | none | A song time that differs from the shown one by more than this is a seek. A guard against the player's 100 ms report steps; no record of how it was chosen. |
| `CLOCK_PULL` | `chart.rs:44` | 0.1 per frame | about 0.16 s time constant at 60 fps | none | none | Smooths the 100 ms steps of the player's reports. No record of how it was chosen. |
| `SILENT_LOUDNESS` | `chart.rs:47` | 0.05 | loudness 0 to 1 against the song's range | none | none | Copy of the analyzer's `silence` (`chart-analyzer/src/params.rs`, hand-tuned 2026-10, TASK-4.7), "as the analyzer's streams take it". A change there needs the same change here. |
| `SILENT_SPAN` | `chart.rs:50` | 1.0 s |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How long the loudness must stay under `SILENT_LOUDNESS` for the song to count as silent, so that a staccato rest keeps the beat. |
| `LEVEL_RANK` | `chart.rs:76` | 0.5 |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How much of a section's level is its rank in the song rather than its loudness. Also pinned by the comment of `director.cadence`. |
| `STREAM_KINDS` | `chart.rs:350` | 3 pairs |  | C | derivation: the analyzer's low, mid and high streams are the kick, snare and hat | Maps stream indices to event kinds, in `ChartState::events`. Structural. |
| `HIT_DECAY` | `scene/signals.rs:19` | 0.2 s | time constant of `hit` fading | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A swell gone within about half a second, slower than a kick's own envelope so that it reads on a screen. |
| `HIT_GAP` | `scene/signals.rs:22` | 0.25 s | at most 4 hits per second | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The least time between two hits made from onsets. Two of them are 4 per second. Note for stage 4: WCAG 2.3.1 allows 3 flashes per second (see the constraint row below). A hit is not always a flash, but the limit has to hold in every scene that flashes on a hit. |
| `CHART_HIT_MIN` | `scene/signals.rs:25` | 0.3 | onset strength relative to the song | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Onsets of the chart weaker than this are not hits: "ornaments and noise, not moments". |
| `LIVE_HIT_MIN` | `scene/signals.rs:28` | 0.5 | 1 is as strong as the recent strongest | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A live onset must rise above this to be a hit. |
| `HIT_MAX_FRAME` | `scene/signals.rs:31` | 2.0 s |  | none | none | A song time that moves by more than this between frames is a seek or a stall: no hit. A guard. |
| `FALLBACK_STREAM` | `scene/signals.rs:34` | 3 |  | C | derivation: index of the harmonic stream in `ChartState::latest` | The stream that makes hits when there is no beat. Structural. |
| `PHRASE_STREAM` | `scene/signals.rs:35` | 4 |  | C | derivation: index of the phrase stream in `ChartState::latest` | Structural. |
| `TEMPO_GLIDE` | `scene/signals.rs:157` | 1.0 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How `tempo` glides to a new target: motion speed follows it. |
| `TEMPO_STEP` | `scene/signals.rs:161` | 2.0 bpm |  | none | none | A glide starts when the target steps by more than this in one frame. A guard; no record. |
| `TEMPO_EXACT` | `scene/signals.rs:164` | 0.5 bpm |  | none | none | A glide ends within this of its target. A guard; no record. |
| `TEMPO_GLIDE_TIME` | `scene/signals.rs:165` | 5.0 s |  | C | derivation: 5 time constants of `TEMPO_GLIDE`, exp(-5) = 0.67 %, under the 1 % the comment names | Longest a glide lasts. |
| `TEMPO_DEFAULT` | `scene/signals.rs:167` | 90 bpm | 1.5 beats per second | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The tempo told when nothing is known of how fast the music is. Sets the motion speed of an unknown song. |
| `TEMPO_FEEL_SLOW` | `scene/signals.rs:170` | 70 bpm | for a `feel` of 3 Hz | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Without a beat to trust, slow music is told as slow. Motion speed (the 2026-10-24 decision that speed follows how fast the music sounds, TASK-4.7). |
| `TEMPO_FEEL_FAST` | `scene/signals.rs:171` | 110 bpm | for a `feel` of 7 Hz | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | As `TEMPO_FEEL_SLOW`, for fast music. |
| `CLOCK_STEP` | `scene/signals.rs:174` | 0.08 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Without a beat each hit moves `clock` on to the next whole beat, easing with this. |
| `CLOCK_ARRIVED` | `scene/signals.rs:175` | 0.002 | beats | none | none | The clock is put on the beat once this close. Numeric guard. |
| `FLOW_MAX` | `scene/signals.rs:178` | 3.0 | bands are about 1 on average, up to 4 on a burst | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The most `flow` moves on in a beat's time. |
| `METER_MIN` | `scene/signals.rs:180` | 2.0 beats |  | none | none | The fewest beats a bar of `meter` has. No record; the analyzer tries 3 and 4 only. |
| `METER_MAX` | `scene/signals.rs:181` | 7.0 beats |  | none | none | The most beats a bar of `meter` has. No record. |
| `METER_DEFAULT` | `scene/signals.rs:182` | 4.0 beats |  | C | derivation: the analyzer's `beats_per_bar` when it finds no meter is 4 | The meter without a chart. |
| `LOCK_BEATS` | `scene/signals.rs:184` | 2.5 beats |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How long without a beat `locked` holds before it falls. |
| `LOCK_SMOOTH` | `scene/signals.rs:186` | 0.3 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `locked` following its raw value. |
| `DRIVE_BARS` | `scene/signals.rs:189` | 4 bars |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How many bars before the end of a section `drive` starts to ramp to the next section's energy. |
| `DRIVE_SECONDS` | `scene/signals.rs:190` | 8 s |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The same when there is no beat to count bars with. |
| `DRIVE_SMOOTH_CHART` | `scene/signals.rs:193` | 0.3 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `drive` with a chart: rounds the steps at section edges. |
| `DRIVE_SMOOTH_LIVE` | `scene/signals.rs:194` | 1.5 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `drive` without a chart: the loudness, slowly. |
| `INTENSITY_SMOOTH` | `scene/signals.rs:197` | 0.8 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `intensity`. |
| `LEVEL_BINS` | `scene/signals.rs:201` | 16 bins |  | none | none | Histogram size of the live energy's rank. Structural. |
| `LEVEL_MEMORY` | `scene/signals.rs:202` | 180 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The histogram forgets with this, so a new song takes over within minutes. |
| `INTENSITY_ENERGY_FLOOR` | `scene/signals.rs:203` | 0.6 | live energy (about 1 on average) that stands for 0 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Without a chart. |
| `INTENSITY_ENERGY_SPAN` | `scene/signals.rs:204` | 1.0 | live energy span from the floor up to 1 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Without a chart. |
| `CUE_LIFT` | `scene/signals.rs:207` | 0.1 | section energy | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A section more than this above the one before is a lift: a cue of 1 rather than 0.5. |
| `CUE_BARS` | `scene/signals.rs:212` | 8 bars |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Every this many bars since the last cue is a cue while the beat is locked. |
| `CUE_IDLE` | `scene/signals.rs:213` | 16 s |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | After this long since the last cue the next hit is one when the beat is not locked. |
| `CUE_BAR_STRENGTH` | `scene/signals.rs:214` | 0.3 |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Strength of a bar cue. |
| `CUE_IDLE_STRENGTH` | `scene/signals.rs:215` | 0.2 |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Strength of an idle cue. |
| `CUE_LOCKED` | `scene/signals.rs:217` | 0.5 | `locked` from which the beat counts as steady | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Same number as the `locked` above 0.5 of `runtime.toml`. |
| `CUE_GAP` | `scene/signals.rs:219` | 4.0 s |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The least time between two cues. |
| `CUE_DECAY` | `scene/signals.rs:221` | 1.0 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `cue` fading. |
| `NOTE_RISE` | `scene/signals.rs:224` | 0.35 | rise of `mids` over its slow average | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Without a chart, a melody note. |
| `NOTE_SLOW` | `scene/signals.rs:226` | 0.6 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The slow average of `mids` the rise is measured against. |
| `NOTE_GAP` | `scene/signals.rs:228` | 0.1 s | at most 10 notes per second | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The least time between two notes. |
| `NOTE_MIN_STRENGTH` | `scene/signals.rs:231` | 0.4 |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The weakest note strength told from a rise. |
| `CHART_NOTE_MIN` | `scene/signals.rs:232` | 0.3 | onset strength | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The weakest harmonic-stream onset of the chart that is a note. |
| `NOTE_STREAM` | `scene/signals.rs:235` | 3 |  | C | derivation: index of the harmonic stream in `ChartState::latest` | Structural. |
| `NOTE_DECAY` | `scene/signals.rs:237` | 0.2 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `note` fading. |
| `BAND_ATTACK` | `scene/signals.rs:240` | 0.03 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Quick to rise so that a hit shows. |
| `BAND_RELEASE` | `scene/signals.rs:241` | 0.2 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Slow to fall so that it does not flicker. |
| `IMPACT_LEVEL` | `scene/signals.rs:244` | 0.95 | 1 is as strong as the recent strongest | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The low onset must rise above this. |
| `IMPACT_DRIVE` | `scene/signals.rs:245` | 0.55 | `drive` | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `drive` must be above this for an impact. |
| `IMPACT_GAP` | `scene/signals.rs:246` | 6.0 s |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | At least this long after the last impact. |
| `IMPACT_DECAY` | `scene/signals.rs:248` | 0.35 s | time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `impact` fading. |
| `PULSE_CONFIDENCE` | `scene/inputs.rs:19` | 0.3 |  | none | none | The live tracker's confidence from which its beats count. The same value as the analyzer's `min_pulse` (hand-tuned 2026-10, TASK-4.7), so that both agree on what a steady beat is. A change there needs the same change here. |
| `MAX_WALL_DT` | `scene/inputs.rs:21` | 1.0 s |  | none | none | The longest wall time one frame fades `hit` by, so a long pause empties it. A guard. |
| `MAX_JUMP` | `scene/inputs.rs:247` | 8.0 | beats, bars or sections | none | none | The largest jump of a counter that still counts crossings. A guard. |
| `STRONG` | `moments.rs:27` | flash, glitch, mosaic, cutin | names | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The effects that play only at a strong moment. |
| `CUT_DRESSINGS` | `moments.rs:29` | flash, glitch, mosaic, dissolve, fade | names, strong first | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The transitions that may dress a cut. |
| `LENS` | `moments.rs:32` | glitch, mosaic, flare, leak | names, strong first | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The lens effects. |

## `runtime.toml`

One row per number key of each `when` and per `fallback`. A bind is named by its target, with `@source` added where a target has more than one bind. Sources (`source =`, `how =`) are part of the binding, not a number, and have no row.

| name | file:line | value and unit | in s or Hz | class | source | note |
|---|---|---|---|---|---|---|
| `moments.strong.strength` | `runtime.toml:28` | 0.8 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A strong moment is a cue of 0.8 or more. |
| `moments.medium@cues.strength` | `runtime.toml:39` | 0.5 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A medium moment is a cue of 0.5 or more. |
| `moments.medium@impacts.strength` | `runtime.toml:45` | 0.0 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `moments.gap.every` | `runtime.toml:54` | 8 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Bars between two effects (a medium moment does not play sooner). |
| `moments.gap.fallback` | `runtime.toml:55` | { value = 2.0 } | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Seconds between effects when the beat is not followed. |
| `director.cadence.below` | `runtime.toml:74` | 0.35 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Below this a section is quiet. |
| `director.cadence.above` | `runtime.toml:74` | 0.71 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | 0.71 so that the first chorus of a pop song loud throughout (0.73) is high (the file's comment). Fitted to one example. |
| `director.cadence.seconds` | `runtime.toml:74` | [24.0, 16.0, 10.0] | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Time between two cuts, [quiet, normal, high] (24, 16, 10 s); a scene's `pace` scales it. |
| `director.cadence.gap` | `runtime.toml:74` | 6.0 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Shortest time between two cuts that are not inside one burst. |
| `director.cadence.lead` | `runtime.toml:74` | 4.0 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A cadence cut due this many seconds before a section start waits for it. |
| `director.sizes.quiet` | `runtime.toml:84` | [3, 3, 1, 0, 1] | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.sizes.normal` | `runtime.toml:84` | [2, 3, 2, 1, 1] | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.sizes.high` | `runtime.toml:84` | [1, 2, 3, 2, 1] | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.cut.grace` | `runtime.toml:92` | 2.0 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.cut.fallback` | `runtime.toml:93` | "hits" | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.burst.on` | `runtime.toml:113` | "beats" | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.burst.from` | `runtime.toml:113` | "section_energy" | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.burst.to` | `runtime.toml:113` | "next_energy" | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.burst.lift` | `runtime.toml:113` | 0.1 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The energy lift from which a burst may play (same number as `CUE_LIFT`). |
| `director.burst.chance` | `runtime.toml:113` | 0.5 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How likely a lifting section start is to get its burst. |
| `look.change.strength` | `runtime.toml:130` | 0.5 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `look.change.gap` | `runtime.toml:130` | 8.0 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `look.change.strength_unlabelled` | `runtime.toml:130` | 0.0 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `look.change.gap_unlabelled` | `runtime.toml:130` | 30.0 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `look.change.fade` | `runtime.toml:130` | 1.0 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `look.change.fade_seconds` | `runtime.toml:130` | 0.5 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.length.phrase` | `runtime.toml:141` | 4 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.length.least` | `runtime.toml:141` | 2 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.length.most` | `runtime.toml:141` | 8 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.length.fallback` | `runtime.toml:142` | { value = 4.0 } | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.amount.least` | `runtime.toml:150` | 0.35 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.motion.phase` | `runtime.toml:160` | "clock" | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.motion.push_least` | `runtime.toml:160` | 0.3 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.motion.beat_seconds` | `runtime.toml:160` | 0.5 | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.motion.fallback` | `runtime.toml:161` | "hits" | | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |

## Class counts

A / B / C / D / E / none over the constant and `runtime.toml` rows: **A 0 / B 0 / C 7 / D 0 / E 81 / none 13**. The constraint row is class A and is not in these counts.
