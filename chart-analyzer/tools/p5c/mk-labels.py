import os
import json

NR = "no response"
UP = "underpowered"
SU = "swept, unstable"
GATED = "swept, unstable: OOF Youden threshold 0.95 in 5/5 folds rejected by the hard drum-beatless gate, 56 drum-tagged tracks drop to beatless"
PL = "D (plateau)"


def nr(p, w="no candidate changes 5 % of the tracks (response precondition), the nested protocol stops"):
    return [p, f"none ({NR})", w]


def up(p, w="the out-of-fold 90 % half-width is above 0.005, so neither a gain nor a plateau is proved"):
    return [p, f"none ({UP})", w]


L = {
    "G1": [
        up("Params::local_seconds", "14.5 % of the out-of-fold tracks change, the half-width is above 0.005; no candidate beats the incumbent with a lower bound above +0.002"),
        nr("Params::local_floor", "0.0 % of the tracks change at the chosen values"),
    ],
    "G2": [
        nr("Params::min_bpm", "the 4 x 4 joint grid (incl. madmom 40/250 and 55/215) changes 1.0 % (acc1) and 0.0 % (acc2) of the out-of-fold tracks"),
        nr("Params::max_bpm", "same joint grid"),
    ],
    "G3": [
        up("Params::prior_bpm", "the values change tracks, but the half-width is above 0.005 and no value beats the incumbent"),
        up("Params::feel_fast"),
        nr("Params::fast_below", "3.7 % of the tracks change at most, below the 5 % bar"),
    ],
    "G4": [
        up("Params::tempo_win"),
        nr("Params::tempo_step", "0.0 % of the tracks change at the chosen values"),
        nr("tempo lag window", "all four values (2, 3, 6, 8 beats) leave every chart byte-equal"),
    ],
    "G5": [
        nr("Params::tempo_change"),
        nr("Params::anchor_width"),
        up("Params::multiples", "the three variants change charts (162 to 240 of 838), but no variant has a half-width of 0.005 or a gain above the incumbent"),
        nr("Params::double_tolerance", "all four values leave every chart byte-equal"),
        nr("Params::evidence_floor"),
        nr("Params::bpm_span"),
        nr("multiple search half-width", "128 to 238 charts change at the swept values, but the acc1 objective does not move by 5 % of the tracks"),
    ],
    "G6": [
        nr("Params::feel_win"),
        nr("Params::feel_step"),
        up("Params::feel_band"),
    ],
    "G7": [
        [ "Params::beat_tightness", f"none ({SU})", "28.0 % of the tracks change and the power is enough, but no value is stable in 4 of 5 folds with a gain above MIN_GAIN" ],
        nr("Params::skipped_beat"),
        [ "Params::half_beat_span", f"none ({SU})", "15.6 % of the tracks change and the power is enough, but the choice is not stable in 4 of 5 folds" ],
        nr("Params::half_beat_min"),
        [ "Params::near_frames", PL, "response, power and TOST within +-0.005 hold for every value (fold choices 0,1,0,0,0)" ],
        [ "beat tail", PL, "25.5 % of the tracks change, power holds and TOST within +-0.005 holds for every value (the best, 4, gains +0.0014 < MIN_GAIN 0.002)" ],
    ],
    "G8": [
        up("Params::clarity_from", "71.1 % of the tracks change, the half-width is above 0.005; no value of the joint grid proves a gain"),
        up("Params::clarity_range", "same joint grid as `clarity_from`"),
        [ "clarity peak half-width", PL, "response, power and TOST within +-0.005 hold for all four values (fold choices 3,0,0,0,0)" ],
    ],
    "G9": [
        up("Params::pulse_percentile", "the OOF Youden objective has a half-width above 0.005 for every percentile"),
        ["Params::min_pulse", f"none ({GATED})", "the OOF Youden threshold is 0.95 in 5 of 5 folds (the song pulse is clamped to 1), but the run at 0.95 sends 56 drum-tagged tracks to no beat and changes the tempo class of 56 drum tracks: the drum-track gate rejects it"],
    ],
    "G10": [
        up("Params::downbeat_weights", "the grouped logistic fit is stable (cosine with the all-dev fit >= 0.9996 in 5 of 5 folds) but its direction differs from the incumbent (cosine 0.905) and the nested OOF `down_f` falls by 0.0164 (interval [-0.0362, +0.0032]); the incumbent stays"),
        up("Params::meters", "the OOF `down_f` and `meter_acc` half-widths are above 0.005 (no value within TOST except 0.6 for `down_f`, a plateau that is not powered for `meter_acc`)"),
        nr("Params::meter_min_beats", "0.0 % of the tracks change (every swept value leaves every chart byte-equal)"),
    ],
    "G11": [
        up("Params::meter_margin", "53.1 % of the tracks change, but the 90 % half-width of the ECE is above 0.005; 0.3 and 0.45 lower the ECE by 0.10 and 0.05 (intervals [+0.078, +0.119] and [+0.039, +0.061]) but fail the step and cumulative gates on ballroom/VienneseWaltz (beat F, down F, CMLt, AMLt lower bounds beyond the margin) and the plan_eval tempo gate, so the incumbent stays"),
    ],
}
# R2: the whys that name the rejecting rule (taken from P5-PARAMS.md)
R2_WHY = {'Params::local_seconds': '14.5 % of the out-of-fold tracks change. 4.5 gains +0.0091 [+0.0035, +0.0156] and 6 gains +0.0089 [+0.0023, +0.0155], both above MIN_GAIN 0.002, but the 90 % half-widths (0.0052 and 0.0058) are above 0.005 (the precondition `underpowered`), only 3 of 5 folds choose one value, and every candidate fails the `eval compare` step and cumulative gates (56 and 78 lines), `plan_eval` and `same_beat_presence`; the incumbent stays', 'Params::beat_tightness': '28.0 % of the tracks change and the power holds. 200 is chosen in 5 of 5 folds with +0.0046 [+0.0022, +0.0070] (lower bound above 0.002), but the `eval compare` step and cumulative gates fail on 35 lines (ASAP `tempo_acc2` lower bound -0.158, Ballroom `down_f` and others) and `plan_eval` fails, so the candidate is not eligible; response and power hold, the rejection is by the gates, hence `swept, unstable`', 'Params::half_beat_span': '15.6 % of the tracks change and the power holds. 32 is chosen in 5 of 5 folds, but its gain +0.0031 [+0.0016, +0.0048] has a lower bound below MIN_GAIN 0.002, and the `eval compare` gates fail on 12 and 13 lines and `plan_eval` fails; hence `swept, unstable`', 'Params::feel_band': '3.7 % of the tracks change at the chosen value (the response precondition holds through another run) and the half-width is 0.0097. The chosen band 0.5 to 6 Hz gains +0.0318 [+0.0191, +0.0430] in 5 of 5 folds, but power is missing (`underpowered`); it also fails the O8 drum-track gate (15 gate lines, for example beat F fell by more than 0.1 on a Samba and a hiphop drum track) and `plan_eval`', 'Params::feel_fast': '3.7 % of the tracks change at the chosen value. 11.6 (and 8.7) gains +0.0318 [+0.0191, +0.0430] in 5 of 5 folds, but the half-width is 0.0098 to 0.0101 (`underpowered`), and the same 15 gate lines (O8 drum-track beat F drop, tempo class) and `plan_eval` fail; it is the same 3.7 % of tracks as `feel_band` 0.5 to 6 and `fast_below` 54 and 81', 'Params::fast_below': '3.7 % of the tracks change, below the 5 % response bar, so the nested protocol stops with `no response`; 54 and 81 give +0.0318 [+0.0191, +0.0430] on those tracks (the same tracks as `feel_fast`), with a half-width of 0.0099 and 0.0103 and the same O8 drum-track and `plan_eval` failures', 'Params::downbeat_weights': 'the grouped logistic fit is stable (cosine with the all-dev fit at least 0.9996 in 5 of 5 folds) but its direction differs from the incumbent (cosine 0.905). Nested OOF `down_f` -0.0164 [-0.0362, +0.0032] (half-width 0.0164, `underpowered`), and `meter_acc` +0.0222 [+0.0045, +0.0433] chosen in 5 of 5 folds, which the `eval compare` gates stop (Ballroom `down_f` lower bounds -0.143 ChaChaCha, -0.219 Jive, -0.163 Rumba-International and others, 32 gate lines) and `plan_eval` fails; the incumbent stays', 'Params::meter_margin': '53.1 % of the tracks change. 0.3 and 0.45 lower the ECE by +0.1031 [+0.0779, +0.1188] and +0.0512 [+0.0388, +0.0613] in 5 of 5 folds, but the 90 % half-widths (0.0176 and 0.0094) are above 0.005 (`underpowered`), and each flips `slow_taken` on one track, `ballroom/VienneseWaltz/Media-104409.wav` (0 to 1, 181.2 to 91.29 BPM, beat F 0.92973 to 0.60870), which fails the step and cumulative gates on that cell (beat F, down F, CMLt, AMLt) and `plan_eval`; `meter_acc` stays 301 of 352. What would lift it: a larger dev sample for the ECE half-width, and a fix for the VienneseWaltz track (or the cell) that the gate protects'}
for _g in L.values():
    for _row in _g:
        if _row[0] in R2_WHY:
            _row[2] = R2_WHY[_row[0]]
json.dump(L, open(os.environ["P5_WORK"] + "/g-labels.json", "w"), indent=1)
N = {g: "" for g in L}
N["G10"] = ("`downbeat_weights` fit (design 5.2): table of the four z-scored beat features of `back::meter_and_downbeats` for every beat the analysis found, "
            "built by `eval --beat-features` (763 tracks with a meter; the features reproduce the meter of all 763 from the incumbent weights), "
            "label = a truth downbeat within 70 ms (760 tracks with truth downbeats, 61372 beats, 19.6 % positive); IRLS logistic, L2 1e-3, rescaled to the incumbent L1 norm 2.7. "
            "All-dev weights [0.7925, 1.1723, -0.3277, 0.4075] (incumbent [1.0, 0.7, -0.7, 0.3]); per-fold cosines with the all-dev fit 0.99976, 0.99988, 0.99991, 0.99990, 0.99968 (5/5 stable). "
            "The nested check runs each outer fold with the weights fitted without that fold (`oof`, composite of five runs) and goes through `eval select` as one candidate. "
            "Raw: `5c/G10/{fit.json,feat/,w0..w4/,wall/,oof/}`; tools `tools/p5c/p5c-fit.py`.")
N["G9"] = ("`min_pulse`: the song pulse is clamped to 1, 233 of 813 beat-annotated tracks lie below it. The OOF Youden thresholds against the fixed `usable_grid` label are 0.95 in every fold on a 0.05 grid (in-sample J 0.17 at 0.3, 0.43 at 1.0). "
           "The select objective reads the run's own `pulse`, not the beat presence, so it shows 0.0 % response for the `min_pulse` run; the run itself changes 182 charts (1 pulse value differs) and the gates below decide.")
N["G11"] = "`slow_taken` is set on only 2 dev tracks, so no flip was logged at the incumbent; the candidates are judged by the ECE of the meter confidence (`meter_ece`)."
json.dump(N, open(os.environ["P5_WORK"] + "/g-notes.json", "w"), indent=1)
