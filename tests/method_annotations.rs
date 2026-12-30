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
    let found = match parse(&format!("{text}\n\nMult(FI 10-s, EXT)")) {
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
        r#"@components(duration=60-s, order="random", max_in_a_row=2, per_session=12, at_end="finish", unobtained="keep")"#,
        r#"@components(duration=180, order="fixed", at_end="cut", unobtained="cancel")"#,
        r#"@reinforcer("food", duration=2, clock_resume="post_consumption")"#,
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
        (r#"@components"#, "COMPONENTS_EMPTY"),
        (r#"@components(duration=0-s)"#, "COMPONENTS_INVALID_DURATION"),
        (r#"@components(order="strict")"#, "COMPONENTS_INVALID_ORDER"),
        (r#"@components(order="random", max_in_a_row=0)"#, "COMPONENTS_INVALID_MAX_IN_A_ROW"),
        (r#"@components(order="fixed", max_in_a_row=2)"#, "COMPONENTS_MAX_IN_A_ROW_WITHOUT_RANDOM"),
        (r#"@components(max_in_a_row=2)"#, "COMPONENTS_MAX_IN_A_ROW_WITHOUT_RANDOM"),
        (r#"@components(per_session=1.5)"#, "COMPONENTS_INVALID_PER_SESSION"),
        (r#"@components(at_end="stop")"#, "COMPONENTS_INVALID_AT_END"),
        (r#"@components(unobtained="lost")"#, "COMPONENTS_INVALID_UNOBTAINED"),
        (r#"@components(order="fixed") @components(order="fixed")"#, "COMPONENTS_MULTIPLE"),
        (r#"@reinforcer("food", clock_resume="later")"#, "REINFORCER_INVALID_CLOCK_RESUME"),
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

#[test]
fn components_belong_to_an_alternating_schedule() {
    for text in [
        "Mult(FI 5-s, EXT) @components(duration=60-s)",
        "Mix(FI 5-s, EXT) @components(duration=60-s)",
        "@components(duration=60-s)\n\nMult(FI 5-s, EXT)",
        "let m = Mult(FI 5-s, EXT)\nm @components(duration=60-s)",
        "Chain(FR 1, Mult(FI 5-s, EXT) @components(duration=60-s))",
    ] {
        assert!(parse(text).is_ok(), "{text}: {:?}", parse(text));
    }
    for text in [
        "FI 5-s @components(duration=60-s)",
        "Conc(FI 5-s, EXT, COD=0-s) @components(duration=60-s)",
        "@components(duration=60-s)\n\nFI 5-s",
        "Mult(FI 5-s @components(duration=60-s), EXT)",
    ] {
        let error = parse(text).expect_err(text);
        assert!(error.message.starts_with("COMPONENTS_WRONG_SCHEDULE"), "{text}: {error}");
    }
}
