//! Checks that `examples/support/params_set.rs` knows every field of `Params`, and sets them.

#[path = "../examples/support/params_set.rs"]
mod params_set;

use chart_analyzer::Params;

/// The top-level field names in the pretty `Debug` of `Params::default()`.
fn field_names() -> Vec<String> {
    format!("{:#?}", Params::default())
        .lines()
        .filter(|l| l.starts_with("    ") && !l.starts_with("     ") && l.contains(": "))
        .map(|l| l.trim().split(": ").next().unwrap_or("").to_string())
        .collect()
}

#[test]
fn every_field_of_params_can_be_set_by_name() {
    let names = field_names();
    assert_eq!(names.len(), 117, "the fields of Params changed: {names:?}");
    for n in &names {
        assert!(
            params_set::NAMES.contains(&n.as_str()),
            "{n} is not in params_set.rs"
        );
    }
    assert_eq!(params_set::NAMES.len(), names.len());
}

#[test]
fn set_changes_the_named_field_and_refuses_the_rest() {
    let mut p = Params::default();
    params_set::set(&mut p, "median_size", "21").unwrap();
    params_set::set(&mut p, "prior_bpm", "120").unwrap();
    params_set::set(&mut p, "chroma_range", "60:4000").unwrap();
    params_set::set(&mut p, "raw_low", "20:150:3").unwrap();
    params_set::set(&mut p, "pick_gaps", "0.1:0.1:0.1:0.1").unwrap();
    assert_eq!(p.median_size, 21);
    assert_eq!(p.prior_bpm, 120.0);
    assert_eq!(p.chroma_range, (60.0, 4000.0));
    assert_eq!(
        (p.raw_low.lo, p.raw_low.hi, p.raw_low.lag),
        (20.0, 150.0, 3)
    );
    assert_eq!(p.pick_gaps, [0.1; 4]);
    assert!(params_set::set(&mut p, "no_such_field", "1").is_err());
    assert!(params_set::set(&mut p, "median_size", "2.5").is_err());
    assert!(params_set::set(&mut p, "chroma_range", "1").is_err());
    assert!(params_set::set(&mut p, "median_size", "x").is_err());
    assert_eq!(params_set::with_sets(&[]).unwrap(), Params::default());
    assert_eq!(
        params_set::folder_name("chroma_range", "60:4000"),
        "chroma_range=60_4000"
    );
}
