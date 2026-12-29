//! The annotations checked by the table in `annotations/rules.rs`, and full names.
//! The inputs are those of `tests/annotations/test_method_annotations.py` in contingency-dsl-py.

use contingency_dsl::{
    parse, ApparatusExtension, DesignExtension, ExtensionRegistry, MeasurementExtension,
    StimulusExtension, SubjectsExtension, TemporalExtension,
};

fn codes(text: &str) -> Vec<String> {
    let registry = ExtensionRegistry::build(vec![
        Box::new(ApparatusExtension),
        Box::new(DesignExtension),
        Box::new(MeasurementExtension),
        Box::new(StimulusExtension),
        Box::new(SubjectsExtension),
        Box::new(TemporalExtension),
    ])
    .expect("composes");
    // The parser itself reports some of the values of @iti, with the same codes.
    let found = match parse(&format!("{text}\n\nFI 10-s")) {
        Ok(program) => registry.validate(&program.program_annotations),
        Err(error) => vec![error.message],
    };
    found.iter().map(|m| m.split(':').next().unwrap_or_default().to_string()).collect()
}

#[test]
fn accepted() {
    for text in [
        r#"@sex("male") @age("3 months") @housing("individual", light_dark="12:12")"#,
        r#"@prefeeding(amount="30 g", before=30-min)"#,
        r#"@body_weight("80%", basis="free-feeding", tolerance="15 g")"#,
        r#"@pretraining(magazine=2, lever=3, criterion="50 presses/session")"#,
        r#"@pretraining(magazine="response-independent pellets", lever="none")"#,
        r#"@feeder("hopper", min_cycle=500-ms, position="below the key", light="white")"#,
        r#"@feeder("pellet dispenser", min_cycle=0.5) @feeder("dipper")"#,
        r#"@retracted("both levers", during="the intertrial interval")"#,
        r#"@post_blackout(duration=300)"#,
        r#"@iti(distribution="exponential", mean=60-s, jitter=10-s)"#,
        r#"@iti(mean=3-s, jitter=0)"#,
        r#"@random_timer(every=1-s, p=0.0333)"#,
        r#"@session_days(7) @exposures(3) @counterbalance("order of the tests")"#,
        r#"@session_days("daily")"#,
        r#"@signal("tone", level="105 dB", duration=0.5-s)"#,
        r#"@session(trials=72)"#,
        r#"@probe_policy(baseline_reinforced=true, probe_ratio=0.5)"#,
    ] {
        assert_eq!(codes(text), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn refused() {
    for (text, code) in [
        (r#"@sex"#, "SEX_MISSING_VALUE"),
        (r#"@age(3)"#, "AGE_INVALID_VALUE"),
        (r#"@sex("male") @sex("female")"#, "SEX_MULTIPLE"),
        (r#"@housing("individual", light_dark=12)"#, "HOUSING_INVALID_LIGHT_DARK"),
        (r#"@prefeeding(before=30-min)"#, "PREFEEDING_MISSING_AMOUNT"),
        (r#"@body_weight(80)"#, "BODY_WEIGHT_INVALID_VALUE"),
        (r#"@pretraining"#, "PRETRAINING_EMPTY"),
        (r#"@pretraining(magazine=-1)"#, "PRETRAINING_INVALID_MAGAZINE"),
        (r#"@feeder(min_cycle=0.5)"#, "FEEDER_MISSING_VALUE"),
        (r#"@feeder("hopper", min_cycle="fast")"#, "FEEDER_INVALID_MIN_CYCLE"),
        (r#"@retracted"#, "RETRACTED_MISSING_VALUE"),
        (r#"@post_blackout"#, "POST_BLACKOUT_MISSING_DURATION"),
        (r#"@post_blackout(duration=0)"#, "POST_BLACKOUT_INVALID_DURATION"),
        (r#"@iti(duration=10)"#, "ITI_MISSING_MEAN"),
        (r#"@iti(mean=0-s)"#, "ITI_MEAN_NONPOSITIVE"),
        (r#"@iti(mean=3-s, jitter=-1)"#, "ITI_JITTER_NEGATIVE"),
        (r#"@iti(distribution="normal", mean=3-s)"#, "ITI_INVALID_DISTRIBUTION"),
        (r#"@random_timer(p=0.5)"#, "RANDOM_TIMER_MISSING_EVERY"),
        (r#"@random_timer(every=1-s, p=1.5)"#, "RANDOM_TIMER_INVALID_P"),
        (r#"@session_days(8)"#, "SESSION_DAYS_INVALID_VALUE"),
        (r#"@exposures(1.5)"#, "EXPOSURES_INVALID_VALUE"),
        (r#"@exposures(0)"#, "EXPOSURES_INVALID_VALUE"),
        (r#"@counterbalance"#, "COUNTERBALANCE_MISSING_VALUE"),
        (r#"@signal("tone", duration=0-s)"#, "SIGNAL_INVALID_DURATION"),
        (r#"@session(blocks=6)"#, "SESSION_BLOCKS_WITHOUT_BLOCK_SIZE"),
    ] {
        assert_eq!(codes(text), [code], "{text}");
    }
}

#[test]
fn full_names() {
    let short = parse("@species(\"rat\")\n\nFR 1 @operandum(\"left\")").unwrap();
    let full = parse("@subjects.species(\"rat\")\n\nFR 1 @apparatus.operandum(\"left\")").unwrap();
    assert_eq!(short, full);
    let refused = parse("@subjects.chamber(\"x\")\n\nFR 1").unwrap_err();
    assert!(refused.to_string().contains("'@apparatus.chamber'"), "{refused}");
    assert!(parse("import subjects\n\nFR 1").is_err());
}
