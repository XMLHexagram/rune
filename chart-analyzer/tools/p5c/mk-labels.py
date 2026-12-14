import json

NR = "no response"
UP = "underpowered"
SU = "swept, unstable"
GATED = "swept, gated out"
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
json.dump(L, open("/Volumes/SSD2T2/tmp/viz-arch/p5/g-labels.json", "w"), indent=1)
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
json.dump(N, open("/Volumes/SSD2T2/tmp/viz-arch/p5/g-notes.json", "w"), indent=1)
