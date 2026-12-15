# Parameter ledger of the analysis-to-signal path

A ledger only: the visualizer has no `Params` struct. It covers `src/chart.rs` (how the chart is
read), `src/scene/signals.rs` and `src/scene/inputs.rs` (the signals made from the chart or the live
audio), `src/moments.rs` (which effects play where; there is no `scene/moments.rs`),
`src/switching.rs`, `src/bind/sources.rs`, `src/scene/audio.rs`, the consumers of `beat_tempo` as a beat
length (`src/course.rs`, `src/scene/director.rs`, `src/bind/runtime.rs`, `src/bind/eval.rs`), and the
decisions of `runtime.toml`. The live tracker `src/rhythm.rs` is ledgered at the end as out of scope.
Stage 0a of the visualizer analysis work (plan-v4, TASK-4.39), revised after the stage-0 reviews.

`tests/ledger.rs` checks that every `const` in those source files (outside their test modules) and
every number key of `when` and every `fallback` of `runtime.toml` has exactly one row here, that no
row names something that is gone, that a row's `file:line` is the line that declares it, that the
value cell is the code's own (the right-hand side of a constant; `(long)` over 80 characters; the text
after `=` for a toml key), and that the class is one of A, B, C, D, E or none. The constraint table is not checked. The inline table is checked
where it cites a `file:line` and where the Phase 5 migration table names a row (see the intro of that table). A constant that two files share a name for is written `file.rs::NAME`.

## Classes

- **A**: a published standard or paper gives the value.
- **C**: a derivation from other rows, or routing and structure (names, tables, array lengths).
- **E (pending hand test)**: editorial, a visual design choice: cut cadences, effect chances, decay
  feel, transition times, look. The owner approved class E on 2026-12-08; each E row still needs the
  owner's hand test. A row moves to `E` with a date and a track list when it has had one.
- **none**: no source. This includes detection and filtering thresholds (what counts as an onset, a
  hit, silence, a lock, a lift), which are not design choices and stay open to a later class-D sweep;
  guards; and copies of analyzer values.

A value that mirrors an analyzer value (`SILENT_LOUDNESS`) is classed with the
analyzer's value, which is `none`.

### Labels of Phase 5

Phase 5 (TASK-4.39) moves the `none` rows. Each `none` row has a stable ID and one destination in the
table `P5_MIGRATION` of `tests/ledger.rs`: `keep-none(<reason>)`, `class(<label>)`, `delete` or
`relocate(<path>)`. The frozen history (`FROZEN_NONE`, `FROZEN_NONE_INLINE`) is never edited. The
checks of `tests/p5_ledger/mod.rs` hold each destination against the code: every frozen ID is in
the table once; a row has the class (or reason) and value the table says; a deleted symbol and its
row are gone; a moved symbol is at its new path; the evidence of an entry (a real `#[test] fn` that
names the symbol, a heading of `P5-PARAMS.md` with text under it, a commit, a line of a document)
resolves. A row that becomes C carries one of these brackets, and a bare `C` is refused for it.
Legacy rows keep their labels (a bare `C` stays valid for a row that is not a `class(...)` target).

- **`C (contract: compat_v1)`**: the shared `compat_v1` code reads the value, a parity test pins it,
  and a change alters the input of the Semantic Tone model. The ID is on `CONTRACT_COMPAT` and a
  file `compat_v1::Extractor` builds on (`compat_v1.rs`, `front.rs`, `decode.rs`, `ndimage.rs`,
  `np.rs`) names the symbol (an inline row: its `file:line` cell holds the literal).
- **`C (contract: scene API)`**: the value is scene ABI, documented at `visualizer/docs/scenes.md:<line>`.
  That line exists and holds the value.
- **`C (policy-frozen: v1_frozen)`**: a front field of `Params::default()` that reaches the model only
  through the literal `Params::v1_frozen()`. The policy is one shared front and no double run; the
  note keeps "prototype choice, no tuning record". `policy_frozen_fields_equal_v1_frozen` checks
  `default == v1_frozen` for each field of `POLICY_FROZEN`.
- **`C (structural: <test>)`**: the constant is injected (made a parameter of the code under test)
  and two other values give bit-identical output in every output field. The named test exists and
  names the constant.
- **`C (guard: <test>)`**: the value rejects or neutralises an input outside the musical domain. The
  note holds the domain interval (the lower end the largest normal input, with a citation; the
  upper end the smallest input outside the domain), a unit test pins both ends, an integration test
  runs through the real consumer, and `P5-PARAMS.md#guards` has the dev executions and triggers
  (zero executions is written as zero executions, never as "0 triggers").
- **`C (derivation: ...)` and `C (routing: ...)`**: the formula or the routing table is in the note
  and a named test asserts it.
- **`C (mirror: <path>)`**: the code defines the constant as its target, with the conversion written
  out (`const X: T = <path> [as T];`). The value cell is the path, and the class word follows the
  target.
- **`D (fit)`, `D (fit: incumbent confirmed)`, `D (plateau)`, `D (normalisation)`**: swept under the
  pre-registered protocol (nested selection in grouped outer folds, a response and enough power
  first). Each names `P5-PARAMS.md#<anchor>`, which holds the pre-registration commit and the
  results table. A factor that fails stays `none`.
- **`E (pending hand test)`**: display only. A code trace in `P5-PARAMS.md#e-trace` shows that every
  consumer of the value only shapes something already decided (easing, a display floor or range, a
  mapping from a measured level to a visual pace); nothing it feeds decides whether or when an
  onset, hit, note, impact, silence, beat, lock or section is emitted, and nothing sets the song
  time used for lookups.
- **`none (<reason>)`**: the honest residual, with a reason: `no truth: drum onsets`, `no truth: live
  onsets`, `no truth: sections`, `no truth: silence`, `no truth: lift/energy`, `no truth: lead
  stream`, `masked in production: trusted_rhythm`, `diagnosed, not tuned: ...`, or a failed sweep
  (`no response`, `underpowered`, `swept, unstable`). The class cell may say `none (<reason>)` only
  for an ID whose destination is `keep-none` with that same reason. From Phase 5b a row that no data and no trace can move says its reason (`no truth: clock control`, `no truth: live feel`, `no truth: lock` are the others of this file),
  and `P5-PARAMS.md#residual` groups them and says what would lift each group. A bare `none` is a row still
  `keep-none("pending")`: a class D candidate that waits for its sweep (5c, 5d).

## Constraint

| name | where | value | source | class | note |
|---|---|---|---|---|---|
| WCAG 2.3.1 Three Flashes or Below Threshold | every scene | at most 3 flashes in any 1 s period, or the flash below the general flash and red flash thresholds | W3C, WCAG 2.2, Success Criterion 2.3.1 (Level A), https://www.w3.org/TR/WCAG22/ (read 2026-12-08) | A | Holds on top of every `E` row, in every cell of the coverage matrix. No code enforces it yet. `HIT_GAP` (0.25 s) allows 4 hits per second, and the director's bursts of 3 to 4 hard cuts within a second are above the limit today (stage-0 review P1-7). |

## Where `beat_tempo` is a beat length

`tempo` is the motion speed and `beat_tempo` the length of a beat (docs/music.md). While `locked` is
above `FOLLOWED`, `beat_tempo` is the grid's tempo, and these files turn beats into seconds with
`60 / beat_tempo`: `switching.rs:46`, `course.rs:195`, `scene/director.rs:846`, `:892` and `:989`,
`bind/runtime.rs:594` and `:864`, `bind/eval.rs:1267` and `:1260`, and the built-in scenes whose
`tempo` input reads `beat_tempo` (Emoji Tunnel, Neon Street, Paperclip and Torii Sea), Armillary's `beat_tempo` (its fades and counted beats) CRT Wall's `beat_pace` (the least gap between steps), Growth's `beat_tempo` (the lockout between ticks) and Neon Street's `beat_pace` (the sway and scroll lockouts). Their rows say
"Uses `beat_tempo` as a beat length". Where `motion_octave` is 0 the two are equal.

## Constants (analysis to signal)

| name | file:line | value | unit and conversion | class | source | note |
|---|---|---|---|---|---|---|
| `STREAMS` | `chart.rs:37` | `["low", "mid", "high", "harmonic", "phrase"]` | 5 names | C | derivation: the analyzer's stream order (`chart_analyzer::chart::Streams`) | A lead of `i + 1` is stream `i`. Structural. |
| `EVENT_DECAY` | `chart.rs:39` | `[0.12, 0.12, 0.08, 0.15, 0.6]` | 0.12, 0.12, 0.08, 0.15, 0.6 s; e-folding time of an onset's fade, per stream (low, mid, high, harmonic, phrase) | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Decay feel of the chart's events. |
| `SEEK_THRESHOLD` | `chart.rs:42` | `0.3` | 0.3 s | none (no truth: clock control) | none | A song time that differs from the shown one by more than this is a seek. Lifted by recorded play sessions with a known song position, to score the played clock against; the player accepts any seek position, so there is no objective boundary between a normal frame and a seek. |
| `CLOCK_PULL` | `chart.rs:45` | `0.1` | 0.1 per frame; about 0.16 s time constant at 60 fps | none (no truth: clock control) | none | Smooths the 100 ms steps of the player's reports. No record of how it was chosen. Lifted by recorded play sessions with a known song position, to score the played clock against. |
| `SILENT_LOUDNESS` | `chart.rs:48` | `0.05` | 0.05; loudness 0 to 1 against the song's range | none (no truth: silence) | none | Copy of the analyzer's `silence` (`chart-analyzer/src/params.rs`, hand-tuned 2026-10, TASK-4.7), "as the analyzer's streams take it". A change there needs the same change here. Lifted by licensed audio with annotated silent spans and fades, so that a silence decision could be scored. |
| `SILENT_SPAN` | `chart.rs:51` | `1.0` | 1.0 s | none (no truth: silence) | none | How long the loudness must stay under `SILENT_LOUDNESS` for the song to count as silent, so that a staccato rest keeps the beat. Lifted by licensed audio with annotated silent spans and fades, so that a silence decision could be scored. |
| `LEVEL_RANK` | `chart.rs:77` | `0.5` | 0.5 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | How much of a section's level is its rank in the song rather than its loudness. Also pinned by the comment of `director.cadence`. It decides no event: the level only picks the director's tier (how often it cuts, which shot sizes and looks suit) and the scenes' `level` input. Trace: `P5-PARAMS.md#e-trace`. |
| `MAGIC` | `chart.rs:347` | `*b"\xFFRCH"` | 4 bytes | C | derivation: plan-v4 section 7.7: 0xFF is never a valid first byte of a `bincode::config::standard()` v1 chart (a varint tag stops at 254), so an old decoder fails and a new one tells the versions apart | The prefix of a feed chart of version 2 and later. A wire format, not a tuned number. |
| `VERSION` | `chart.rs:349` | `4` | version of the feed layout | C | derivation: plan-v4 section 7.7 (schema v3: meter segments, architecture-v3 section 3); version 4 adds the anticipation curve (phase 4, `phase4-design.md` 3.1) | The byte after `MAGIC`. A wire format, not a tuned number. Versions 1 to 3 still decode (frozen `ChartV1` to `ChartV3`). |
| `DRUMLESS_BELOW` | `chart.rs:351` | `0.5` | drum weight, 0 to 1 | E (pending hand test) | editorial: the middle of the 0 to 1 drum weight; the analysis writes 0 or 1 unless `drum_a < drum_b` | A chart whose drum weight is under this has no kick of its own in the beat grid (`Chart::drumless`): `Aquarium` and `Endless Subway` make no kick of a beat that no low onset covers. Named in phase 4a (it was the inline row "drumless chart"); the value is unchanged. |
| `MOTION_OCTAVE_MAX` | `chart.rs:353` | `3` | 3 octaves | C (guard: motion_octave_guard_bounds) | guard (G2): tests `motion_octave_guard_bounds`; domain interval and dev counts in `P5-PARAMS.md#guards` | The most a decoded chart's `motion_octave` may be from 0 (the analyzer writes -1, 0 or 1). A guard against a garbage feed (2^k stays finite). Domain interval and dev counts: `P5-PARAMS.md#guards`. |
| `STREAM_KINDS` | `chart.rs:1005` | `(long)` | 3 pairs | C | derivation: the analyzer's low, mid and high streams are the kick, snare and hat | Maps stream indices to event kinds, in `ChartState::events`. Structural. |
| `HIT_DECAY` | `scene/signals.rs:19` | `0.2` | 0.2 s; time constant of `hit` fading | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A swell gone within about half a second, slower than a kick's own envelope so that it reads on a screen. |
| `HIT_GAP` | `scene/signals.rs:22` | `0.25` | 0.25 s; at most 4 hits per second | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The least time between two hits made from onsets. Two of them are 4 per second. Note for stage 4: WCAG 2.3.1 allows 3 flashes per second (see the constraint row below). A hit is not always a flash, but the limit has to hold in every scene that flashes on a hit. Since phase 4 the same gap holds between a beat hit and a note on a frame the drums leave, and on the path that drumless A frames take. |
| `CHART_HIT_MIN` | `scene/signals.rs:25` | `0.3` | 0.3; onset strength relative to the song | none (no truth: lead stream) | none | Onsets of the chart weaker than this are not hits: "ornaments and noise, not moments".  Since phase 4 it also decides which notes are hits where the song has no drums but a beat grid (`hits`, `docs/music.md`). Lifted by annotations of which stream leads each passage, so that a lead decision could be scored. |
| `LIVE_HIT_MIN` | `scene/signals.rs:28` | `0.5` | 0.5; 1 is as strong as the recent strongest | none (no truth: live onsets) | none | A live onset must rise above this to be a hit. Lifted by onset annotations scored through `live_eval`, the live path. |
| `HIT_MAX_FRAME` | `scene/signals.rs:31` | `2.0` | 2.0 s | none (no truth: clock control) | none | A song time that moves by more than this between frames is a seek or a stall: no hit. Lifted by recorded play sessions with a known song position, to score the played clock against; the player accepts any seek position, so there is no objective boundary between a normal frame and a seek. |
| `FALLBACK_STREAM` | `scene/signals.rs:34` | `3` | 3 | C | derivation: index of the harmonic stream in `ChartState::latest` | The stream that makes hits when there is no beat. Structural. |
| `PHRASE_STREAM` | `scene/signals.rs:35` | `4` | 4 | C | derivation: index of the phrase stream in `ChartState::latest` | Structural. |
| `TEMPO_GLIDE` | `scene/signals.rs:191` | `1.0` | 1.0 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How `tempo` and `beat_tempo` glide to a new target: motion speed follows it. Also the glide of `dynamics` to the range of a new song. |
| `LRA_HALF` | `scene/signals.rs:196` | `5.57` | 5.57 LU | D | protocol: `P4-SIGNALS.md` (`plan_eval stats --field lra`, median over the 864 tracks of the pinned dev split) | The range that `dynamics` reads as one half: `lra / (lra + LRA_HALF)`. A normalisation (a median), not a fitted value, so no cross-validation; the doc records the command, the date and the histogram. |
| `DYNAMICS_UNKNOWN` | `scene/signals.rs:199` | `0.5` | 0 to 1 | C | derivation: `x / (x + m)` at `x = m`, the dev-median song | What `dynamics` says where no range was measured (no chart, a chart of version 1, `lra` 0). |
| `TEMPO_STEP` | `scene/signals.rs:203` | `2.0` | 2.0 bpm | none (no truth: clock control) | none | A glide starts when the target steps by more than this in one frame. A guard; no record. Lifted by recorded play sessions with a known song position, to score the played clock against. |
| `TEMPO_EXACT` | `scene/signals.rs:206` | `0.5` | 0.5 bpm | none (no truth: clock control) | none | A glide ends within this of its target. A guard; no record. Lifted by recorded play sessions with a known song position, to score the played clock against. |
| `TEMPO_GLIDE_TIME` | `scene/signals.rs:207` | `5.0` | 5.0 s | C | derivation: 5 time constants of `TEMPO_GLIDE`, exp(-5) = 0.67 %, under the 1 % the comment names | Longest a glide lasts. |
| `TEMPO_DEFAULT` | `scene/signals.rs:209` | `90.0` | 90 bpm; 1.5 beats per second | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The tempo told when nothing is known of how fast the music is. Sets the motion speed of an unknown song. |
| `TEMPO_FEEL_SLOW` | `scene/signals.rs:212` | `70.0` | 70 bpm; for a `feel` of 3 Hz | none (diagnosed, not tuned: feel to tempo (O9)) | none | Without a beat to trust, slow music is told as slow. Motion speed (the 2026-10-24 decision that speed follows how fast the music sounds, TASK-4.7). P5 reports only the incumbent's out-of-fold error on dev; the four parameters of the map are collinear and the `plan_eval` tempo gates block a fit. |
| `TEMPO_FEEL_FAST` | `scene/signals.rs:213` | `110.0` | 110 bpm; for a `feel` of 7 Hz | none (diagnosed, not tuned: feel to tempo (O9)) | none | As `TEMPO_FEEL_SLOW`, for fast music. P5 reports only the incumbent's out-of-fold error on dev; the four parameters of the map are collinear and the `plan_eval` tempo gates block a fit. |
| `CLOCK_STEP` | `scene/signals.rs:216` | `0.08` | 0.08 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Without a beat each hit moves `clock` on to the next whole beat, easing with this. |
| `CLOCK_ARRIVED` | `scene/signals.rs:217` | `0.002` | 0.002; beats | none (no truth: clock control) | none | The clock is put on the beat once this close. Numeric guard. Lifted by recorded play sessions with a known song position, to score the played clock against. |
| `FLOW_MAX` | `scene/signals.rs:220` | `3.0` | 3.0; bands are about 1 on average, up to 4 on a burst | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The most `flow` moves on in a beat's time. |
| `METER_MIN` | `scene/signals.rs:222` | `chart_analyzer::MIN_LAG_BEATS` | 2.0 beats | C (mirror: chart_analyzer::MIN_LAG_BEATS) | mirror: the constant is defined as the analyzer's `MIN_LAG_BEATS`, so the two cannot drift apart | The fewest beats a bar of `meter` has. No record; the analyzer tries 3 and 4 only. |
| `METER_MAX` | `scene/signals.rs:223` | `chart_analyzer::MAX_LAG_BEATS` | 7.0 beats | C (mirror: chart_analyzer::MAX_LAG_BEATS) | mirror: the constant is defined as the analyzer's `MAX_LAG_BEATS`, so the two cannot drift apart | The most beats a bar of `meter` has. No record. |
| `METER_DEFAULT` | `scene/signals.rs:224` | `4.0` | 4.0 beats | C | derivation: the analyzer's `beats_per_bar` when it finds no meter is 4 | The meter without a chart. |
| `LOCK_BEATS` | `scene/signals.rs:226` | `2.5` | 2.5 beats | none (no truth: lock) | none | How long without a beat `locked` holds before it falls. Lifted only by a valid per-frame lock target, which does not exist in chart mode (`raw` is true on any beat grid). |
| `LOCK_SMOOTH` | `scene/signals.rs:228` | `0.3` | 0.3 s; time constant | none (no truth: lock) | none | `locked` following its raw value. Lifted only by a valid per-frame lock target, which does not exist in chart mode (`raw` is true on any beat grid). |
| `DRIVE_BARS` | `scene/signals.rs:231` | `4.0` | 4 bars | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How many bars before the end of a section `drive` starts to ramp to the next section's energy. |
| `DRIVE_SECONDS` | `scene/signals.rs:232` | `8.0` | 8 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The same when there is no beat to count bars with. |
| `DRIVE_SMOOTH_CHART` | `scene/signals.rs:235` | `0.3` | 0.3 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `drive` with a chart: rounds the steps at section edges. |
| `DRIVE_SMOOTH_LIVE` | `scene/signals.rs:236` | `1.5` | 1.5 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `drive` without a chart: the loudness, slowly. |
| `INTENSITY_SMOOTH` | `scene/signals.rs:239` | `0.8` | 0.8 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `intensity`. |
| `LEVEL_BINS` | `scene/signals.rs:243` | `16` | 16 bins | none (no truth: lift/energy) | none | Histogram size of the live energy's rank. Structural. Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| `LEVEL_MEMORY` | `scene/signals.rs:244` | `180.0` | 180 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | The histogram forgets with this, so a new song takes over within minutes. It only forgets the live level histogram, which gives the rank of `level`; `drive`, the hits and the impacts do not read it. Trace: `P5-PARAMS.md#e-trace`. |
| `INTENSITY_ENERGY_FLOOR` | `scene/signals.rs:245` | `0.6` | 0.6; live energy (about 1 on average) that stands for 0 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | Without a chart. Without a chart, a mapping from the live energy to the visual `intensity`; `drive` (the impact gate) reads the loudness, not this. Trace: `P5-PARAMS.md#e-trace`. |
| `INTENSITY_ENERGY_SPAN` | `scene/signals.rs:246` | `1.0` | 1.0; live energy span from the floor up to 1 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | Without a chart. Without a chart, a mapping from the live energy to the visual `intensity`; `drive` (the impact gate) reads the loudness, not this. Trace: `P5-PARAMS.md#e-trace`. |
| `CUE_LIFT` | `scene/signals.rs:249` | `0.1` | 0.1; section energy | none (no truth: lift/energy) | none | A section more than this above the one before is a lift: a cue of 1 rather than 0.5. Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| `CUE_BARS` | `scene/signals.rs:254` | `8` | 8 bars | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Every this many bars since the last cue is a cue while the beat is locked. |
| `CUE_IDLE` | `scene/signals.rs:255` | `16.0` | 16 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | After this long since the last cue the next hit is one when the beat is not locked. |
| `CUE_BAR_STRENGTH` | `scene/signals.rs:256` | `0.3` | 0.3 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Strength of a bar cue. |
| `CUE_IDLE_STRENGTH` | `scene/signals.rs:257` | `0.2` | 0.2 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Strength of an idle cue. |
| `CUE_LOCKED` | `scene/signals.rs:264` | `crate::switching::FOLLOWED as f64` | 0.5; `locked` from which the beat counts as steady | C (mirror: crate::switching::FOLLOWED) | mirror: the constant is defined as `switching::FOLLOWED`, so the two cannot drift apart | Same number as the `locked` above 0.5 of `runtime.toml`. A detection or filtering threshold, open to a later class-D sweep; not a visual-design choice. |
| `CUE_GAP` | `scene/signals.rs:266` | `4.0` | 4.0 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The least time between two cues. |
| `CUE_DECAY` | `scene/signals.rs:268` | `1.0` | 1.0 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `cue` fading. |
| `NOTE_RISE` | `scene/signals.rs:271` | `0.35` | 0.35; rise of `mids` over its slow average | none | none | Without a chart, a melody note. A detection or filtering threshold, open to a later class-D sweep; not a visual-design choice. |
| `NOTE_SLOW` | `scene/signals.rs:273` | `0.6` | 0.6 s; time constant | none | none | The slow average of `mids` the rise is measured against. A detection or filtering threshold, open to a later class-D sweep; not a visual-design choice. |
| `NOTE_GAP` | `scene/signals.rs:275` | `0.1` | 0.1 s; at most 10 notes per second | none | none | The least time between two notes. A detection or filtering threshold, open to a later class-D sweep; not a visual-design choice. |
| `NOTE_MIN_STRENGTH` | `scene/signals.rs:278` | `0.4` | 0.4 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | The weakest note strength told from a rise. It is the lowest strength a live note shows. Whether a note comes is decided before it (the rise against `NOTE_RISE`), and no shipped scene or `runtime.toml` bind thresholds the strength of `notes`. Trace: `P5-PARAMS.md#e-trace`. |
| `CHART_NOTE_MIN` | `scene/signals.rs:279` | `0.3` | 0.3; onset strength | none | none | The weakest harmonic-stream onset of the chart that is a note. A detection or filtering threshold, open to a later class-D sweep; not a visual-design choice. |
| `NOTE_STREAM` | `scene/signals.rs:282` | `3` | 3 | C | derivation: index of the harmonic stream in `ChartState::latest` | Structural. |
| `NOTE_DECAY` | `scene/signals.rs:284` | `0.2` | 0.2 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `note` fading. |
| `BAND_ATTACK` | `scene/signals.rs:287` | `0.03` | 0.03 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | Quick to rise so that a hit shows. Easing of the displayed bands and of `flow`; the notes and the impacts read the raw bands before this smoothing. Trace: `P5-PARAMS.md#e-trace`. |
| `BAND_RELEASE` | `scene/signals.rs:288` | `0.2` | 0.2 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | Slow to fall so that it does not flicker. Easing of the displayed bands and of `flow`; the notes and the impacts read the raw bands before this smoothing. Trace: `P5-PARAMS.md#e-trace`. |
| `IMPACT_LEVEL` | `scene/signals.rs:291` | `0.95` | 0.95; 1 is as strong as the recent strongest | none (no truth: lift/energy) | none | The low onset must rise above this. Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| `IMPACT_DRIVE` | `scene/signals.rs:292` | `0.55` | 0.55; `drive` | none (no truth: lift/energy) | none | `drive` must be above this for an impact. Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| `IMPACT_GAP` | `scene/signals.rs:293` | `6.0` | 6.0 s | none (no truth: lift/energy) | none | At least this long after the last impact. Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| `IMPACT_DECAY` | `scene/signals.rs:295` | `0.35` | 0.35 s; time constant | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `impact` fading. |
| `MAX_WALL_DT` | `scene/inputs.rs:18` | `1.0` | 1.0 s | none (no truth: clock control) | none | The longest wall time one frame fades `hit` by, so a long pause empties it. Lifted by recorded play sessions with a known song position, to score the played clock against; the player accepts any seek position, so there is no objective boundary between a normal frame and a seek. |
| `MAX_JUMP` | `scene/inputs.rs:287` | `8.0` | 8.0; beats, bars or sections | none (no truth: clock control) | none | The largest jump of a counter that still counts crossings. Lifted by recorded play sessions with a known song position, to score the played clock against; the player accepts any seek position, so there is no objective boundary between a normal frame and a seek. |
| `STRONG` | `moments.rs:27` | `&["flash", "glitch", "mosaic", "cutin"]` | flash, glitch, mosaic, cutin | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The effects that play only at a strong moment. |
| `CUT_DRESSINGS` | `moments.rs:29` | `&["flash", "glitch", "mosaic", "dissolve", "fade"]` | flash, glitch, mosaic, dissolve, fade | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The transitions that may dress a cut, strong first. |
| `LENS` | `moments.rs:32` | `&["glitch", "mosaic", "flare", "leak"]` | glitch, mosaic, flare, leak | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The lens effects, strong first. |
| `FOLLOWED` | `switching.rs:10` | `0.5` | 0.5 | C (derivation: the symmetric crossing of the low-passed 0/1 lock) | derivation: `locked` is the raw 0/1 lock through a one-pole low-pass, so on and off are mirror images and 0.5 is the level both cross at the same time (`tau * ln 2`); test `followed_is_the_symmetric_crossing_of_the_low_passed_lock` | `locked` above this means the beat is followed, so that `beat_tempo` can be used for durations. Not a tuned threshold: the midpoint of the lock's 0 to 1 range. The same number as `CUE_LOCKED` (a mirror) and the `locked` above 0.5 of `runtime.toml`. |
| `UNFOLLOWED_FADE_SECONDS` | `switching.rs:12` | `0.4` | 0.4 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time without a followed beat.  |
| `UNFOLLOWED_DISSOLVE_SECONDS` | `switching.rs:14` | `1.2` | 1.2 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time without a followed beat.  |
| `FADE_BEATS` | `switching.rs:16` | `1.0` | 1 beat | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time in beats. Uses `beat_tempo` as a beat length. (`switching.rs:46`: 60 / `beat_tempo` while `locked` is above `FOLLOWED`.) |
| `DISSOLVE_BEATS` | `switching.rs:18` | `2.0` | 2 beats | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time in beats. Uses `beat_tempo` as a beat length. (`switching.rs:46`: 60 / `beat_tempo` while `locked` is above `FOLLOWED`.) |
| `CUTIN_HOLD_BEATS` | `switching.rs:20` | `1.0` | 1 beat | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time in beats. Uses `beat_tempo` as a beat length. (`switching.rs:46`: 60 / `beat_tempo` while `locked` is above `FOLLOWED`.) |
| `UNFOLLOWED_CUTIN_HOLD_SECONDS` | `switching.rs:22` | `0.6` | 0.6 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time without a followed beat.  |
| `CUTIN_TEAR_SECONDS` | `switching.rs:25` | `10.0 / 60.0` | 10 frames at 60 fps = 0.1667 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How long the band of a cut-in tears away: ten frames at 60 fps, from the reference. |
| `FLASH_RISE_BEATS` | `switching.rs:27` | `1.0` | 1 beat | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time in beats. Uses `beat_tempo` as a beat length. (`switching.rs:46`: 60 / `beat_tempo` while `locked` is above `FOLLOWED`.) The flash is bound by WCAG 2.3.1 (constraint row). |
| `FLASH_FALL_BEATS` | `switching.rs:28` | `2.0` | 2 beats | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time in beats. Uses `beat_tempo` as a beat length. (`switching.rs:46`: 60 / `beat_tempo` while `locked` is above `FOLLOWED`.) The flash is bound by WCAG 2.3.1 (constraint row). |
| `UNFOLLOWED_FLASH_SECONDS` | `switching.rs:30` | `(0.4, 0.8)` | 0.4 s to rise, 0.8 s to fall | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time without a followed beat. The flash is bound by WCAG 2.3.1 (constraint row). |
| `MOSAIC_BEATS` | `switching.rs:32` | `1.0` | 1 beat | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time in beats. Uses `beat_tempo` as a beat length. (`switching.rs:46`: 60 / `beat_tempo` while `locked` is above `FOLLOWED`.) |
| `UNFOLLOWED_MOSAIC_SECONDS` | `switching.rs:33` | `0.5` | 0.5 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time without a followed beat.  |
| `GLITCH_BEATS` | `switching.rs:36` | `1.0` | 1 beat | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time in beats. Uses `beat_tempo` as a beat length. (`switching.rs:46`: 60 / `beat_tempo` while `locked` is above `FOLLOWED`.) |
| `UNFOLLOWED_GLITCH_SECONDS` | `switching.rs:37` | `0.5` | 0.5 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time without a followed beat.  |
| `DRESSED_SHARE` | `switching.rs:40` | `0.5` | 0.5 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A transition that dresses a cut takes this share of what the same transition takes for a switch, so that it stays on the beat. |
| `DRESSED_FLASH_RISE_BEATS` | `switching.rs:42` | `0.25` | 0.25 beat | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Transition time in beats. Uses `beat_tempo` as a beat length. (`switching.rs:46`: 60 / `beat_tempo` while `locked` is above `FOLLOWED`.) The flash is bound by WCAG 2.3.1 (constraint row). |
| `AUDIBLE_FULL` | `bind/sources.rs:21` | `0.25` | 0.25 (loudness 0 to 1) | none (no truth: silence) | none | The loudness from which the music counts as fully heard for `audible`. Lifted by licensed audio with annotated silent spans and fades, so that a silence decision could be scored. |
| `ALL` | `bind/sources.rs:113` | `[true, true, true]` | the levels (A, B, C) a source is available at | C | derivation: the three fallback levels of `docs/music.md` (A chart and a followed beat, B chart alone, C none) | Structural: which levels a source reads at. |
| `A_ONLY` | `bind/sources.rs:114` | `[true, false, false]` | the levels (A, B, C) a source is available at | C | derivation: the three fallback levels of `docs/music.md` (A chart and a followed beat, B chart alone, C none) | Structural: which levels a source reads at. |
| `A_AND_B` | `bind/sources.rs:115` | `[true, true, false]` | the levels (A, B, C) a source is available at | C | derivation: the three fallback levels of `docs/music.md` (A chart and a followed beat, B chart alone, C none) | Structural: which levels a source reads at. |
| `SPECTRUM_WIDTH` | `scene/audio.rs:13` | `256` | 256 columns | C (contract: scene API) | contract: the scene API, `docs/scenes.md:305` (256 columns) | Spectrum columns, 30 Hz to 16 kHz on a log scale. Scene ABI: a scene's shader reads the texture at this size, so a change breaks every scene. |
| `SPECTRUM_ROWS` | `scene/audio.rs:15` | `128` | 128 rows | C (contract: scene API) | contract: the scene API, `docs/scenes.md:305` (128 rows) | Spectrum rows, one per frame. Scene ABI: a scene's shader reads the texture at this size, so a change breaks every scene. |
| `WAVEFORM_WIDTH` | `scene/audio.rs:16` | `1024` | 1024 samples | C (contract: scene API) | contract: the scene API, `docs/scenes.md:306` (1024 stereo samples) |  Scene ABI: a scene's shader reads the texture at this size, so a change breaks every scene. |
| `FFT_SIZE` | `scene/audio.rs:17` | `2048` | 2048 samples | none (no truth: live onsets) | none | The live spectrum's FFT size. Structural; not the analyzer's (`N` 1024, `CN` 4096). Lifted by onset annotations scored through `live_eval`, the live path. |
| `LOW_HZ` | `scene/audio.rs:18` | `30.0` | 30 Hz | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Lowest frequency of the displayed spectrum. |
| `HIGH_HZ` | `scene/audio.rs:19` | `16_000.0` | 16 kHz | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Highest frequency of the displayed spectrum. |
| `RANGE_DB` | `scene/audio.rs:21` | `70.0` | 70 dB | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The range of decibels shown under the recent peak. |
| `PEAK_FALL_DB` | `scene/audio.rs:23` | `3.0` | 3 dB per second | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How fast the peak the spectrum is scaled to falls. |
| `scene/audio.rs::BANDS` | `scene/audio.rs:25` | `[(20.0, 250.0), (250.0, 4_000.0), (4_000.0, 16_000.0)]` | 20 to 250 Hz, 250 to 4000 Hz, 4 to 16 kHz | none (no truth: live onsets) | none | Bands of the live levels. Not the analyzer's bands (30 to 160, 160 to 4000, 5000 to 11000 Hz), so `band_low`, `band_mid` and `band_high` are a different measure from the chart's streams. Lifted by onset annotations scored through `live_eval`, the live path. |
| `LEVEL_ATTACK` | `scene/audio.rs:27` | `0.03` | 0.03 s | none | none | Time constant of the live level rising. No record of how it was chosen. |
| `LEVEL_RELEASE` | `scene/audio.rs:28` | `0.15` | 0.15 s | none | none | Time constant of the live level falling. No record. |
| `LEVEL_AVERAGE` | `scene/audio.rs:29` | `5.0` | 5.0 s | none | none | The long average the live levels are measured against. No record. |
| `FEEL_WINDOW` | `scene/audio.rs:32` | `8.0` | 8.0 s | none (no truth: live feel) | none | The live `feel`: the spectrum's change over this long. The same number as the analyzer's `feel_win` (`chart-analyzer/PARAMS.md`, hand-tuned 2026-10, TASK-4.7); the live value is meant to agree with the chart's (TASK-4.7: 21 songs, difference 0.0 to 0.5). Lifted by a truth for the live modulation feel (a rate annotated per passage). |
| `FEEL_EVERY` | `scene/audio.rs:33` | `0.5` | 0.5 s | none (no truth: live feel) | none | How often the live `feel` is measured. The analyzer measures every 2 s (`feel_step`). Lifted by a truth for the live modulation feel (a rate annotated per passage). |
| `FEEL_TOP_HZ` | `scene/audio.rs:34` | `11_025.0` | 11025 Hz | C | derivation: the Nyquist frequency of the analyzer's 22050 Hz audio | The analyzer's audio ends there. |
| `FEEL_RATE` | `scene/audio.rs:36` | `100.0` | 100 Hz | none (no truth: live feel) | none | The live change is resampled at this rate for its modulation spectrum: about the analyzer's frame rate of 100.23 frames/s. Lifted by a truth for the live modulation feel (a rate annotated per passage). |
| `FEEL_FFT` | `scene/audio.rs:37` | `1024` | 1024 samples | C (derivation: next_pow2 of FEEL_WINDOW x FEEL_RATE) | derivation: `next_pow2(FEEL_WINDOW * FEEL_RATE)` = `next_pow2(800)` = 1024, the smallest FFT size that does not truncate the window (`scene/audio.rs:111`); test `feel_fft_is_the_smallest_power_of_two_that_holds_the_window` | FFT size of the live modulation spectrum. Follows `FEEL_WINDOW` and `FEEL_RATE` (both `none`). |
| `PEAK` | `course.rs:26` | `1.0 / 3.0` | 1/3 of the course | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Where the course is at its most. |
| `UNFOLLOWED_SECONDS` | `course.rs:29` | `4.0` | 4.0 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How long a course lasts without a followed beat. Uses `beat_tempo` as a beat length. (A followed course is measured in beats: `course.rs:195`, 60 / `beat_tempo`, eased onto `clock`.) |
| `UNFOLLOWED_BEAT_SECONDS` | `course.rs:30` | `0.5` | 0.5 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A beat counts as this long without a followed beat (for the smoothing). Uses `beat_tempo` as a beat length. (`course.rs:195` while followed.) |
| `PUSH_SHARPNESS` | `course.rs:34` | `10.0` | 10 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How sharp the push on each beat is: 86 % of a beat's motion in its first fifth. |
| `ACCENT_RISE` | `course.rs:36` | `0.05` | 0.05 beat | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The accent of a push rises over about this much of a beat. |
| `ACCENT_SETTLE` | `course.rs:37` | `4.0` | 4.0 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How fast the accent settles over the rest of the beat. |
| `ACCENT_PEAK` | `course.rs:39` | `0.5332` | 0.5332 | C | derivation: the peak of the accent curve for `ACCENT_RISE` and `ACCENT_SETTLE`, so that the curve is scaled to peak at 1 | Follows from the two rows above; changes with them. |
| `PACE_FACTOR` | `scene/director.rs:23` | `1.5` | 1.5 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How much a calm pace stretches the seconds between cuts, and a busy one shortens them. |
| `FORCED_BURST_SECONDS` | `scene/director.rs:25` | `0.25` | 0.25 s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Without a followed beat, how long a burst a scene lab started waits between its cuts. Uses `beat_tempo` as a beat length. (With a followed beat a burst is `bursts * 60 / beat_tempo` long: `director.rs:846`, and a burst's position is `cue_in * beat_tempo / 60`: `director.rs:892`.) |
| `PHRASE_BARS` | `scene/director.rs:27` | `8` | 8 bars | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The length of a phrase in a high section, in bars from the section's start. |
| `PHRASE_BURSTS` | `scene/director.rs:31` | `false` | false | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Whether the end of every phrase of a high section gets a burst of cuts. |
| `BURST_ROLL` | `scene/director.rs:35` | `0xb057` | 0xb057 | C | derivation: a salt, so that the roll of a section's burst is not the roll of the moment at the same section start | Structural. |
| `ROLL_LEAST` | `scene/director.rs:37` | `0.5` | 0.5 | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | The share of the dutch angle a shot with seed 0 gets. |
| `PACE_CYCLE` | `scene/director.rs:40` | `[Pace::Sections, Pace::Calm, Pace::Normal, Pace::Busy]` | 4 paces | C | derivation: the paces a scene lab steps through, from the least often cutting to the most | Structural. |
| `EMBEDDED` | `bind/runtime.rs:28` | `include_str!("../../runtime.toml")` | include_str!(runtime.toml) | C | derivation: the file the runtime starts with | Structural. |
| `TRIGGER` | `bind/runtime.rs:157` | `&["trigger"]` | routing string | C | derivation: the `how`s a target accepts | Routing, structural. |
| `FOLLOW` | `bind/runtime.rs:158` | `&["follow"]` | routing string | C | derivation: the `how`s a target accepts | Routing, structural. |
| `STEP` | `bind/runtime.rs:159` | `&["step"]` | routing string | C | derivation: the `how`s a target accepts | Routing, structural. |
| `SPECS` | `bind/runtime.rs:162` | `(long)` | table of targets | C | derivation: every decision the runtime opens | Routing, structural. Uses `beat_tempo` as a beat length. (Gaps and fades written in beats or bars become seconds with `60 / beat_tempo` while `locked` is above `FOLLOWED`: `bind/runtime.rs:594`, `:864`.) |
| `HOWS` | `bind/eval.rs:26` | `&["follow", "trigger", "step", "pick", "accumulate"]` | the `how`s a binding knows | C | derivation: follow, trigger, step, pick, accumulate | Routing, structural. Uses `beat_tempo` as a beat length. (`accumulate per = beat` moves by `beat_tempo / 60` per second: `bind/eval.rs:1267`, `:1260`.) |
| `MAX_OPTIONS` | `bind/eval.rs:28` | `64` | 64 | C (guard: max_options_guard_bounds) | guard (G2): tests `max_options_guard_bounds`; domain interval and dev counts in `P5-PARAMS.md#guards` | The most options a `pick` has. A guard on the bind. Domain interval and dev counts: `P5-PARAMS.md#guards`. |
| `NAMES` | `bind/eval.rs:43` | `"linear, smooth, in, out"` | interpolation names | C | derivation: the names of the easings the bindings accept | Structural. |

## `runtime.toml`

One row per number key of each `when` and per `fallback`. A bind is named by its target, with `@source` added where a target has more than one bind. Sources (`source =`, `how =`) are part of the binding, not a number, and have no row. Strings inside a `when` and string fallbacks are routing: class C.

| name | file:line | value | unit and conversion | class | source | note |
|---|---|---|---|---|---|---|
| `moments.strong.strength` | `runtime.toml:28` | `0.8` |  | C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0}; interval (0.5, 1.0]) | routing: test `the_cue_thresholds_route_the_discrete_cue_set` pins the selected set at both ends of the interval | A strong moment is a cue in (0.5, 1.0]: the cues of the scene are 1.0, 0.5, 0.3 and 0.2 (`scene/signals.rs`, `cues`), so any threshold in the interval selects {1.0}. 0.8 stays as the explicit gate. |
| `moments.medium@cues.strength` | `runtime.toml:39` | `0.5` |  | C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0, 0.5}; interval (0.3, 0.5]) | routing: test `the_cue_thresholds_route_the_discrete_cue_set` pins the selected set at both ends of the interval | A medium moment of a cue: any threshold in (0.3, 0.5] selects {1.0, 0.5}. |
| `moments.medium@impacts.strength` | `runtime.toml:45` | `0.0` |  | C (derivation: the lower bound of a non-negative strength) | derivation: test `the_cue_thresholds_route_the_discrete_cue_set` pins the selected set at both ends of the interval | The impact of a frame carries a strength of 0 or more, so a threshold of 0.0 is true for every impact that came; it does not read the cue set. |
| `moments.gap.every` | `runtime.toml:54` | `8` | bars | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Bars between two effects (a medium moment does not play sooner). |
| `moments.gap.fallback` | `runtime.toml:55` | `{ value = 2.0 }` | s per bar | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Seconds between effects when the beat is not followed. The unit is seconds per bar: where the beat is not followed one bar counts as this many seconds, so the gap of 8 bars is 16 s. |
| `director.cadence.below` | `runtime.toml:74` | `0.35` |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | Below this a section is quiet. The tier it makes only sets the director's cut interval, the shot sizes wanted and the looks that suit; it emits no onset, hit, note, impact, silence, beat, lock or section. Trace: `P5-PARAMS.md#e-trace`. |
| `director.cadence.above` | `runtime.toml:74` | `0.71` |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | 0.71 so that the first chorus of a pop song loud throughout (0.73) is high (the file's comment). Fitted to one example. As `below`: the tier only sets the director's cut interval, the shot sizes wanted and the looks that suit. Trace: `P5-PARAMS.md#e-trace`. |
| `director.cadence.seconds` | `runtime.toml:74` | `[24.0, 16.0, 10.0]` | s between cuts [quiet, normal, high] | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Time between two cuts, [quiet, normal, high] (24, 16, 10 s); a scene's `pace` scales it. |
| `director.cadence.gap` | `runtime.toml:74` | `6.0` | s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | Shortest time between two cuts that are not inside one burst. |
| `director.cadence.lead` | `runtime.toml:74` | `4.0` | s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | A cadence cut due this many seconds before a section start waits for it. |
| `director.sizes.quiet` | `runtime.toml:84` | `[3, 3, 1, 0, 1]` |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.sizes.normal` | `runtime.toml:84` | `[2, 3, 2, 1, 1]` |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.sizes.high` | `runtime.toml:84` | `[1, 2, 3, 2, 1]` |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.cut.grace` | `runtime.toml:92` | `2.0` | s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `director.cut.fallback` | `runtime.toml:93` | `"hits"` |  | C | derivation: a source, counter or phase named in `docs/music.md` | Routing string, structural. |
| `director.burst.on` | `runtime.toml:113` | `"beats"` |  | C | derivation: a source, counter or phase named in `docs/music.md` | Routing string, structural. |
| `director.burst.from` | `runtime.toml:113` | `"section_energy"` |  | C | derivation: a source, counter or phase named in `docs/music.md` | Routing string, structural. |
| `director.burst.to` | `runtime.toml:113` | `"next_energy"` |  | C | derivation: a source, counter or phase named in `docs/music.md` | Routing string, structural. |
| `director.burst.lift` | `runtime.toml:113` | `0.1` |  | none (no truth: lift/energy) | none | The energy lift from which a burst may play (same number as `CUE_LIFT`). Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| `director.burst.chance` | `runtime.toml:113` | `0.5` |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | How likely a lifting section start is to get its burst. |
| `look.change.strength` | `runtime.toml:130` | `0.5` |  | C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to {1.0, 0.5}; interval (0.3, 0.5]) | routing: test `the_cue_thresholds_route_the_discrete_cue_set` pins the selected set at both ends of the interval | With a chart, the cues that change the look: any threshold in (0.3, 0.5] selects {1.0, 0.5}. |
| `look.change.gap` | `runtime.toml:130` | `8.0` | s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `look.change.strength_unlabelled` | `runtime.toml:130` | `0.0` |  | C (routing: the cue set {1.0, 0.5, 0.3, 0.2} to all; interval [0.0, 0.2]) | routing: test `the_cue_thresholds_route_the_discrete_cue_set` pins the selected set at both ends of the interval | Without a chart every cue changes the look: any threshold in [0, 0.2] selects all of the set. |
| `look.change.gap_unlabelled` | `runtime.toml:130` | `30.0` | s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `look.change.fade` | `runtime.toml:130` | `1.0` | beats | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `look.change.fade_seconds` | `runtime.toml:130` | `0.5` | s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.length.phrase` | `runtime.toml:141` | `4` | bars | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.length.least` | `runtime.toml:141` | `2` | bars | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.length.most` | `runtime.toml:141` | `8` | bars | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.length.fallback` | `runtime.toml:142` | `{ value = 4.0 }` | s | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.amount.least` | `runtime.toml:150` | `0.35` |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.motion.phase` | `runtime.toml:160` | `"clock"` |  | C | derivation: a source, counter or phase named in `docs/music.md` | Routing string, structural. |
| `course.motion.push_least` | `runtime.toml:160` | `0.3` |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.motion.beat_seconds` | `runtime.toml:160` | `0.5` | s per beat | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) |  |
| `course.motion.fallback` | `runtime.toml:161` | `"hits"` |  | C | derivation: a source, counter or phase named in `docs/music.md` | Routing string, structural. |

## Inline literals

Numbers written inside functions, not named constants. A row whose `where` cell cites `file:line` has its value checked against those lines by the ledger test (comments do not count, a cell that shows a line number it cannot parse is an error). A cell with a space after the colon (`file.rs: 4`) is an error, not a cell that cites nothing. A row that lives (`none` or any class) is held by name, value and function in the Phase 5 migration table: the function must still exist and still hold every number and constant of the value cell, as a deleted row's literal must be gone. The other cells (unit, source, note) are not checked.

| name | where | value | in s or Hz | class | source | note |
|---|---|---|---|---|---|---|
| beat event strength | chart.rs:1000 | clamp(0.0, 1.0) |  | C | derivation: the clamp to the 0 to 1 range the chart documents for a strength (`Beat.strength`) | Strength of a beat event, from the analyzer's `Beat.strength`. The floor of 0.1 this row once recorded is gone (since `611b97266`): a beat the semantic prior's beatless hint took to nothing reaches a scene as nothing (see `silent beat`). |
| silent beat | chart.rs (`ChartEvent::beat_is_silent`) | `strength < 0.02` |  | E (pending hand test) | editorial: a beat the hint has taken to nothing; `Chart::events_in` hands a beat's strength as the chart has it (0 to 1, no floor), so the attenuated beat reaches the scene as it is. A chart of no prior has 0.5 % of its beats under 0.1 (443 of 87,826 in the 864-dev charts), which these scenes now play at that strength (a kick under 0.02 is dropped) | `Aquarium` and `Endless Subway` make no kick of a beat whose strength is gone; a real low onset is a kick at any strength. |
| onset event strength | chart.rs:1019 | clamp(0.05, 1.0) |  | none (no truth: drum onsets) | none | Strength of a low, mid or high onset event handed to the scenes by `events_in`. Endless Subway decides a snare by it (`ev.strength < 0.25`, `endless_subway/sim.rs:142`), so the value reaches a drum decision. Lifted by licensed drum onset annotations, to score what the floor decides. |
| section accent strength | chart.rs:1032 | clamp(0.5, 1.0) |  | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour); the trace is `P5-PARAMS.md#e-trace` | Strength of a section start's accent from its energy. No record. No shipped scene filters accents by strength. Trace: `P5-PARAMS.md#e-trace`. |
| envelope cut-off | chart.rs:1279 | 6 time constants | e^-6 = 0.25 % | C | derivation: an onset older than 6 decays has faded below 0.25 % and is left out of the envelope | Performance cut-off, no visible effect. |
| feel to tempo, 3 Hz and 7 Hz | scene/signals.rs:318 | (feel - 3) / 4, clamped to 0..1 | 3 Hz is slow, 7 Hz is fast | none (diagnosed, not tuned: feel to tempo (O9)) | none | The `feel` values that `TEMPO_FEEL_SLOW` and `TEMPO_FEEL_FAST` stand for. The analyzer's own measurements are 3 to 4 Hz for ballads and classical and 6 to 7.4 for drum and bass, dubstep, hardcore and metal (TASK-4.7). A detection-side mapping, open to a later class-D sweep. P5 reports only the incumbent's out-of-fold error on dev; the four parameters of the map are collinear and the `plan_eval` tempo gates block a fit. |
| effect chances, default | moments.rs:50/:51 | strong 0.4, medium 0.15 | 40 % of strong moments, 15 % of medium ones | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `EffectLevel::Default`: about two effects in a song. |
| effect chances, more | moments.rs:54/:55 | strong 0.6, medium 0.3 | 60 % and 30 % | E (pending hand test) | the owner's hand test, pending (the value is today's behaviour) | `EffectLevel::More`. |

## Out of scope (live tracker), ledger only

`src/rhythm.rs` is the real-time onset tracker that works when there is no chart: the onsets of three bands (`kick`, `snare`, `hat`) and the `energy`. The stages of the plan do not change it. Its numbers were tuned by hand in 2026-10 (TASK-4.7), with no public dataset and no protocol, so each is class `none (no truth: ...)`. It had a tempo and beat-clock half too; production never read it (`trusted_rhythm` replaces `bpm`, `beat` and `confidence`), and Phase 5d-0 deleted it (Owner decision O6, `P5-PARAMS.md#o6`).

| name | file:line | value | unit and conversion | class | source | note |
|---|---|---|---|---|---|---|
| `HOPS_PER_SECOND` | `rhythm.rs:48` | `100.0` | 100 per s | none (no truth: live onsets) | none | Onset strengths per second: the analyzer's fine frames run at 100.23 per s. Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `WINDOW_SECONDS` | `rhythm.rs:50` | `0.02` | 0.02 s | none (no truth: live onsets) | none | Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `FLUX_LAG` | `rhythm.rs:52` | `2` | 2 hops | none (no truth: live onsets) | none | SuperFlux compares with the spectrum this many hops before; the same number as the analyzer's `raw_*` lags (`chart-analyzer/PARAMS.md`). Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `rhythm.rs::BANDS` | `rhythm.rs:54` | `[(30.0, 160.0), (160.0, 4_000.0), (5_000.0, 16_000.0)]` | 30 to 160, 160 to 4000, 5000 to 16000 Hz | none (no truth: live onsets) | none | Band edges; the top edge is 16 kHz, not the analyzer's 11 kHz. Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `COMPRESSION` | `rhythm.rs:56` | `1_000.0` | 1000 | none (no truth: live onsets) | none | As the analyzer's `compression`. Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `FLUX_FLOOR` | `rhythm.rs:58` | `0.02` | 0.02 | none (no truth: live onsets) | none | Average flux per bin below which a band counts as silent. Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `FLUX_AVERAGE_SECONDS` | `rhythm.rs:60` | `3.0` | 3.0 s | none (no truth: live onsets) | none | The analyzer's `local_seconds` is 3 s too. Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `ONSET_DECAY_SECONDS` | `rhythm.rs:63` | `0.06` | 0.06 s | none (no truth: live onsets) | none | Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `PEAK_DECAY_SECONDS` | `rhythm.rs:64` | `5.0` | 5 s | none (no truth: live onsets) | none | Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `MIN_PEAK` | `rhythm.rs:67` | `3.0` | 3.0 (units of the band's average flux) | none (no truth: live onsets) | none | Live tracker, out of scope: no source, no record of how it was chosen. Lifted by onset annotations scored through `live_eval`, the live path. |
| `ENERGY_SHORT_SECONDS` | `rhythm.rs:69` | `1.0` | 1 s | none (no truth: lift/energy) | none | Live tracker, out of scope: no source, no record of how it was chosen. Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| `ENERGY_LONG_SECONDS` | `rhythm.rs:70` | `20.0` | 20 s | none (no truth: lift/energy) | none | Live tracker, out of scope: no source, no record of how it was chosen. Lifted by annotations of energy lifts and section energy, to score what the value decides. |
| `SILENT_POWER` | `rhythm.rs:71` | `1e-7` | 1e-7 (power) | none (no truth: silence) | none | Live tracker, out of scope: no source, no record of how it was chosen. Lifted by licensed audio with annotated silent spans and fades, so that a silence decision could be scored. |

The four `C (routing)` rows (`moments.strong.strength`, `moments.medium@cues.strength`, `look.change.strength`, `look.change.strength_unlabelled`) depend on the cue strengths of `scene/signals.rs`: `section_cue_strengths()` `[1.0, 0.5]`, `CUE_BAR_STRENGTH` 0.3 and `CUE_IDLE_STRENGTH` 0.2 (`pub(crate)`). Their test `the_cue_thresholds_route_the_discrete_cue_set` (`bind/runtime.rs`) reads these four constants, so a change of one of them, or a fifth cue, breaks it instead of leaving it green.

## Class counts

A / B / C / D / E / none, constants, `runtime.toml` and inline rows: **A 0 / B 0 / C 47 / D 1 / E 89 / none 37**. Phase 5b-4 moves 10 display rows from `none` to `E (pending hand test)` after the trace of `P5-PARAMS.md#e-trace` (`LEVEL_RANK`, `LEVEL_MEMORY`, `INTENSITY_ENERGY_FLOOR`, `INTENSITY_ENERGY_SPAN`, `NOTE_MIN_STRENGTH`, `BAND_ATTACK`, `BAND_RELEASE`, `director.cadence.below`, `director.cadence.above` and the inline `section accent strength`); `AUDIBLE_FULL` fails the trace and stays `none (no truth: silence)`; `onset event strength` also stays `none (no truth: drum onsets)`, because Endless Subway decides a snare by it (`sim.rs:142`). Phase 5b R2 retires the four clock guards `SEEK_THRESHOLD`, `HIT_MAX_FRAME`, `MAX_WALL_DT` and `MAX_JUMP` to `none (no truth: clock control)`: the player accepts any seek position, so no objective domain bound exists for them. The constraint row is class A and is not in these counts. A ledger test recomputes them. Out of scope (`rhythm.rs`): **A 0 / B 0 / C 0 / D 0 / E 0 / none 13**.

Phase 5a adds a `P5_MIGRATION` table to `tests/ledger.rs` (102 stable IDs, 99 named and 3 inline, all `keep-none("pending")`) and changes no class. Phase 5b-1 moves `PRIOR_OCTAVES` (out of scope, `rhythm.rs`) from `none` to class B.
