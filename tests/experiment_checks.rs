//! The semantic checks of the experiment layer and the advance condition of
//! `progressive`, where the cases in `conformance/experiment/` do not reach.

use contingency_dsl::experiment::{
    AdvanceCondition, AdvanceCriterion, Comparison, Criterion, Phase, Stability, WindowUnit,
};
use contingency_dsl::{parse_top_level, TopLevel};

fn phases(source: &str) -> Vec<Phase> {
    match parse_top_level(source) {
        Ok(TopLevel::PhaseSequence(sequence)) => sequence.phases,
        Ok(_) => panic!("not a phase sequence: {source}"),
        Err(e) => panic!("{source}\n{e}"),
    }
}

fn warnings(source: &str) -> Vec<String> {
    match parse_top_level(source) {
        Ok(TopLevel::PhaseSequence(sequence)) => sequence.warnings,
        _ => panic!("not a phase sequence: {source}"),
    }
}

#[track_caller]
fn assert_rejected(source: &str, kind: &str, code: Option<&str>) {
    match parse_top_level(source) {
        Err(e) => assert_eq!((e.kind_str(), e.code()), (kind, code), "{source}\n{e}"),
        Ok(_) => panic!("accepted: {source}"),
    }
}

#[track_caller]
fn assert_semantic(source: &str, code: &str) {
    assert_rejected(source, "SemanticError", Some(code));
}

#[track_caller]
fn assert_parse_error(source: &str) {
    match parse_top_level(source) {
        Err(e) => assert_eq!(e.kind_str(), "ParseError", "{source}\n{e}"),
        Ok(_) => panic!("accepted: {source}"),
    }
}

/// The three blocks that take `sessions` and `stable(...)`, with `clauses` in
/// them.
fn blocks_with(clauses: &str) -> [String; 3] {
    [
        format!("phase P:\n  {clauses}\n  FR5"),
        format!("shaping P:\n  target = \"KeyPeck\"\n  {clauses}"),
        format!("progressive P:\n  steps v = [1, 2]\n  {clauses}\n  FR {{v}}"),
    ]
}

/// A `progressive` block that advances on `condition`.
fn advancing(condition: &str) -> String {
    format!("progressive T:\n  steps v = [2, 4]\n  advance when {condition}\n  FI {{v}}s")
}

fn advance(source: &str) -> Vec<Option<AdvanceCondition>> {
    phases(source).into_iter().map(|p| p.advance).collect()
}

const RATE: &str = "criterion(metric=\"rate\", threshold=>=10, window=3 sessions)";

fn rate() -> AdvanceCriterion {
    AdvanceCriterion {
        metric: "rate".into(),
        comparison: Comparison::Ge,
        threshold: 10.0,
        window: 3,
        window_unit: WindowUnit::Sessions,
        consecutive: None,
    }
}

// --- sessions and stable(...) ---

#[test]
fn one_sessions_clause_per_block() {
    for (first, second) in [("=", "="), ("=", ">="), (">=", "="), (">=", ">=")] {
        for block in blocks_with(&format!("sessions {first} 5\n  sessions {second} 5")) {
            assert_semantic(&block, "DUPLICATE_SESSION_SPEC");
        }
    }
}

#[test]
fn one_stable_clause_per_block() {
    for block in blocks_with("stable(visual)\n  stable(visual)") {
        assert_semantic(&block, "DUPLICATE_STABILITY_SPEC");
    }
}

#[test]
fn a_session_count_is_a_positive_integer() {
    for operator in ["=", ">="] {
        for count in ["0", "2.5", "0.5"] {
            for block in blocks_with(&format!("sessions {operator} {count}")) {
                assert_semantic(&block, "SESSION_NONPOSITIVE");
            }
        }
        for block in blocks_with(&format!("sessions {operator} 1")) {
            assert!(parse_top_level(&block).is_ok(), "{block}");
        }
    }
}

#[test]
fn a_session_count_too_large_to_hold_is_rejected() {
    for block in blocks_with(&format!("sessions = 1{}", "0".repeat(20))) {
        assert_parse_error(&block);
    }
}

#[test]
fn an_exact_count_and_a_stability_criterion_exclude_each_other() {
    for clauses in ["sessions = 5\n  stable(visual)", "stable(visual)\n  sessions = 5"] {
        for block in blocks_with(clauses) {
            assert_parse_error(&block);
        }
    }
}

#[test]
fn sessions_needs_an_operator() {
    for clause in ["sessions 5", "sessions < 5"] {
        for block in blocks_with(clause) {
            assert_parse_error(&block);
        }
    }
}

#[test]
fn every_block_reads_the_same_stability_criterion() {
    let want = Criterion::Stability(Stability {
        method: "cv".into(),
        window_sessions: Some(5),
        max_change_pct: Some(10.0),
        min_sessions: Some(20),
        measure: Some("rate".into()),
    });
    for clauses in [
        "sessions >= 20\n  stable(cv, window=5, threshold=10%, measure=rate)",
        "stable(cv, window=5, threshold=10%, measure=rate)\n  sessions >= 20",
    ] {
        for block in blocks_with(clauses) {
            for phase in phases(&block) {
                assert_eq!(phase.criterion, want, "{block}");
            }
        }
    }
}

#[test]
fn an_unknown_argument_of_stable_is_rejected() {
    for block in blocks_with("stable(cv, size=5)") {
        assert_parse_error(&block);
    }
}

#[test]
fn a_minimum_alone_is_kept() {
    for block in blocks_with("sessions >= 4") {
        for phase in phases(&block) {
            let Criterion::Stability(stability) = &phase.criterion else {
                panic!("{block}\n{:?}", phase.criterion);
            };
            assert_eq!((stability.method.as_str(), stability.min_sessions), ("", Some(4)));
        }
    }
}

// --- labels and references ---

#[test]
fn every_generated_label_takes_part_in_the_check() {
    for source in [
        "phase T_1:\n  FR5\n\nshaping T:\n  target = \"X\"\n  method = staged\n  \
         stages = [CRF, FR2]\n  sessions >= 3",
        "progressive T:\n  steps v = [1]\n  FR {v}\n\nphase T_1:\n  FR5",
        "shaping S:\n  target = \"X\"\n\nphase S:\n  FR5",
        "progressive T:\n  steps v = [1]\n  FR {v}\n\nprogressive T:\n  steps v = [2]\n  FR {v}",
    ] {
        assert_semantic(source, "DUPLICATE_PHASE_NAME");
    }
}

#[test]
fn a_template_keeps_its_label() {
    for source in [
        "phase R:\n  FR5\n\nphase R:\n  FR9\n\nprogressive T:\n  steps v = [1]\n  interleave R\n  FR {v}",
        "phase R:\n  FR5\n\nprogressive T:\n  steps v = [1]\n  interleave R\n  FR {v}\n\nphase R:\n  FR9",
    ] {
        assert_semantic(source, "DUPLICATE_PHASE_NAME");
    }
}

#[test]
fn a_phase_cannot_use_itself() {
    assert_semantic("phase A:\n  use A", "UNDEFINED_PHASE_REF");
}

#[test]
fn use_looks_in_its_own_experiment() {
    assert_semantic(
        "experiment 1:\nphase A:\n  FR5\n\nexperiment 2:\nphase B:\n  use A",
        "UNDEFINED_PHASE_REF",
    );
}

#[test]
fn two_experiments_can_have_phases_of_the_same_name() {
    let source = "experiment 1:\nphase A:\n  FR5\n\nexperiment 2:\nphase A:\n  FR9";
    assert!(parse_top_level(source).is_ok());
}

#[test]
fn experiment_labels_are_compared_as_text() {
    assert_semantic("experiment A:\n  FR5\n\nexperiment A:\n  FR9", "DUPLICATE_EXPERIMENT_LABEL");
    assert!(parse_top_level("experiment 1:\n  FR5\n\nexperiment 01:\n  FR9").is_ok());
}

// --- steps ---

#[test]
fn a_progressive_block_needs_steps() {
    assert_semantic("progressive T:\n  sessions = 5\n  FR5", "PROGRESSIVE_EMPTY_STEPS");
    assert_semantic(
        "progressive T:\n  steps v = [1]\n  steps w = []\n  FR {v}",
        "PROGRESSIVE_EMPTY_STEPS",
    );
}

#[test]
fn a_steps_variable_is_declared_once() {
    assert_parse_error("progressive T:\n  steps v = [1]\n  steps v = [2]\n  FR {v}");
}

#[test]
fn steps_lists_have_one_length_in_either_order() {
    for lists in ["steps v = [1]\n  steps w = [2, 3]", "steps v = [2, 3]\n  steps w = [1]"] {
        assert_semantic(
            &format!("progressive T:\n  {lists}\n  Conc(VI {{v}}s, VI {{w}}s)"),
            "PROGRESSIVE_STEPS_LENGTH_MISMATCH",
        );
    }
}

#[test]
fn a_placeholder_in_a_string_needs_a_steps_variable() {
    let block = |dose: &str| {
        format!("progressive T:\n  steps v = [1]\n  FR {{v}}\n  @reinforcer(\"drug\", dose=\"{dose}\")")
    };
    assert_semantic(&block("{w}mg/kg"), "PROGRESSIVE_UNDEFINED_VARIABLE");
    assert_semantic(&block("{v} to {w}"), "PROGRESSIVE_UNDEFINED_VARIABLE");
    for text in ["{v}mg/kg", "{}", "{two words}", "{W}", "{1}", "{v", "v}"] {
        assert!(parse_top_level(&block(text)).is_ok(), "{text}");
    }
}

// --- the order of the checks ---

#[test]
fn a_syntax_error_is_reported_before_the_checks() {
    for source in [
        "phase A:\n  sessions = 0\n  FR5\n\nphase B:\n  FR(",
        "phase A:\n  FR5\n\nphase A:\n  FR5\n\nphase B:\n  FR(",
        "phase A:\n  use B\n\nphase C:\n  FR(",
        "progressive T:\n  steps v = []\n  FR {v} ]",
        "progressive T:\n  steps v = []\n  FR0\n\nphase B:\n  FR(",
        "progressive T:\n  steps v = [1]\n  FR {w} ]",
        "progressive T:\n  steps v = [1]\n  interleave X\n  FR {v}\n\nphase B:\n  FR(",
        "progressive T:\n  steps v = [1]\n  interleave T\n  FR {v}\n\nphase B:\n  FR(",
        "progressive T:\n  steps v = [1]\n  advance when manual\n  advance when manual\n  FR {v} ]",
        "experiment 1:\n  FR5\n\nexperiment 1:\n  FR9\n\nexperiment 2:\n  FR(",
    ] {
        assert_parse_error(source);
    }
}

#[test]
fn the_first_problem_is_the_one_reported() {
    assert_semantic(
        "phase A:\n  sessions = 0\n  FR5\n\nprogressive T:\n  steps v = []\n  FR {v}",
        "SESSION_NONPOSITIVE",
    );
    assert_semantic(
        "phase A:\n  sessions = 0\n  FR5\n\nshaping S:\n  method = artful",
        "SESSION_NONPOSITIVE",
    );
}

// --- advance when ---

#[test]
fn each_generated_phase_carries_the_condition() {
    let want = Some(AdvanceCondition::Criterion(rate()));
    assert_eq!(advance(&advancing(RATE)), [want.clone(), want]);
    assert_eq!(
        advance(&advancing("manual")),
        [Some(AdvanceCondition::Manual), Some(AdvanceCondition::Manual)]
    );
}

#[test]
fn other_phases_carry_no_condition() {
    let source = format!(
        "phase R:\n  FR5\n\nphase S:\n  FR9\n\n{}\n\nphase U:\n  FR2",
        advancing(RATE).replace("FI {v}s", "interleave R\n  FI {v}s")
    );
    let got: Vec<_> =
        phases(&source).into_iter().map(|p| (p.label, p.advance.is_some())).collect();
    let want = [
        ("S", false),
        ("T_1", true),
        ("R_after_T_1", false),
        ("T_2", true),
        ("R_after_T_2", false),
        ("U", false),
    ];
    assert_eq!(got, want.map(|(label, has)| (label.to_string(), has)));
    assert_eq!(advance("progressive T:\n  steps v = [1]\n  FR {v}"), [None]);
}

#[test]
fn a_clone_of_a_generated_phase_carries_no_condition() {
    let source = format!(
        "{}\n\nprogressive U:\n  steps v = [1]\n  interleave T_1\n  FR {{v}}",
        advancing("manual")
    );
    let got: Vec<_> =
        phases(&source).into_iter().map(|p| (p.label, p.advance.is_some())).collect();
    let want = [("T_2", true), ("U_1", false), ("T_1_after_U_1", false)];
    assert_eq!(got, want.map(|(label, has)| (label.to_string(), has)));
}

#[test]
fn all_and_any_take_one_or_more_criteria() {
    let two = format!("{RATE}, {RATE}");
    assert_eq!(
        advance(&advancing(&format!("all({two})")))[0],
        Some(AdvanceCondition::All(vec![rate(), rate()]))
    );
    assert_eq!(
        advance(&advancing(&format!("any({RATE})")))[0],
        Some(AdvanceCondition::Any(vec![rate()]))
    );
}

#[test]
fn the_threshold_carries_the_comparison() {
    for (symbol, want) in [
        (">=", Comparison::Ge),
        ("<=", Comparison::Le),
        (">", Comparison::Gt),
        ("<", Comparison::Lt),
        ("=", Comparison::Eq),
    ] {
        let condition =
            format!("criterion(metric=\"rate\", threshold={symbol}0.5, window=3 sessions)");
        let Some(AdvanceCondition::Criterion(criterion)) = &advance(&advancing(&condition))[0]
        else {
            panic!("{condition}");
        };
        assert_eq!((criterion.comparison, criterion.threshold), (want, 0.5));
        assert_eq!(criterion.comparison.symbol(), symbol);
    }
}

#[test]
fn the_window_has_a_unit() {
    for (name, want) in [
        ("sessions", WindowUnit::Sessions),
        ("blocks", WindowUnit::Blocks),
        ("trials", WindowUnit::Trials),
    ] {
        let condition = format!("criterion(window=20 {name}, threshold=>1, metric=\"irt\")");
        let Some(AdvanceCondition::Criterion(criterion)) = &advance(&advancing(&condition))[0]
        else {
            panic!("{condition}");
        };
        assert_eq!((criterion.window, criterion.window_unit), (20, want));
        assert_eq!(criterion.window_unit.name(), name);
    }
}

#[test]
fn consecutive_is_optional() {
    let condition = RATE.replace(')', ", consecutive=2)");
    let want = AdvanceCriterion { consecutive: Some(2), ..rate() };
    assert_eq!(advance(&advancing(&condition))[0], Some(AdvanceCondition::Criterion(want)));
}

#[test]
fn the_condition_can_run_over_several_lines() {
    let condition = format!("all(\n    {RATE},\n    {RATE}\n  )");
    assert_eq!(
        advance(&advancing(&condition))[0],
        Some(AdvanceCondition::All(vec![rate(), rate()]))
    );
}

#[test]
fn what_is_not_an_advance_condition_is_a_syntax_error() {
    for condition in [
        "",
        "ready",
        "criterion",
        "criterion()",
        "all()",
        "all(manual)",
        "all(rate(metric=\"rate\", threshold=>=1, window=1 sessions))",
        "all(any(criterion(metric=\"rate\", threshold=>=1, window=1 sessions)))",
        "criterion(threshold=>=10, window=3 sessions)",
        "criterion(metric=\"rate\", window=3 sessions)",
        "criterion(metric=\"rate\", threshold=>=10)",
        "criterion(metric=rate, threshold=>=10, window=3 sessions)",
        "criterion(metric=\"rate\", threshold=10, window=3 sessions)",
        "criterion(metric=\"rate\", threshold=>=-1, window=3 sessions)",
        "criterion(metric=\"rate\", threshold=>=10, window=3)",
        "criterion(metric=\"rate\", threshold=>=10, window=3 weeks)",
        "criterion(metric=\"rate\", threshold=>=10, window=2.5 sessions)",
        "criterion(metric=\"rate\", threshold=>=10, window=0 sessions)",
        "criterion(metric=\"rate\", threshold=>=10, window=3 sessions, consecutive=0)",
        "criterion(metric=\"rate\", threshold=>=10, window=3 sessions, measure=1)",
        "criterion(metric=\"rate\", metric=\"rate\", threshold=>=10, window=3 sessions)",
        "criterion(metric=\"rate\" threshold=>=10, window=3 sessions)",
        "criterion(metric=\"rate\", threshold=>=10, window=3 sessions,)",
    ] {
        assert_parse_error(&advancing(condition));
    }
    assert_parse_error("progressive T:\n  steps v = [1, 2]\n  advance manual\n  FR {v}");
}

#[test]
fn every_metric_is_in_the_registry() {
    for metric in [
        "rate", "irt", "latency", "reinforcers", "avoidance_rate", "sessions", "iri", "accuracy",
    ] {
        assert!(parse_top_level(&advancing(&RATE.replace("rate", metric))).is_ok(), "{metric}");
    }
    let unknown = RATE.replace("rate", "Rate");
    assert_semantic(&advancing(&unknown), "UNDEFINED_CRITERION_METRIC");
    assert_semantic(&advancing(&format!("all({RATE}, {unknown})")), "UNDEFINED_CRITERION_METRIC");
}

#[test]
fn a_behavioral_condition_excludes_an_exact_session_count() {
    for condition in [RATE.to_string(), format!("all({RATE})"), format!("any({RATE})")] {
        for clauses in [
            format!("advance when {condition}\n  sessions = 5"),
            format!("sessions = 5\n  advance when {condition}"),
            format!("advance when {condition}\n  sessions = {{v}}"),
        ] {
            let source = format!("progressive T:\n  steps v = [2, 4]\n  {clauses}\n  FI {{v}}s");
            assert_semantic(&source, "ADVANCE_FIXED_SESSIONS_CONFLICT");
        }
        let source = format!(
            "progressive T:\n  steps v = [2, 4]\n  sessions >= 5\n  advance when {condition}\n  \
             FI {{v}}s"
        );
        assert!(parse_top_level(&source).is_ok(), "{source}");
    }
}

#[test]
fn advance_is_given_once_whatever_its_kind() {
    for second in ["manual", RATE] {
        assert_semantic(
            &advancing(&format!("manual\n  advance when {second}")),
            "DUPLICATE_PROGRESSIVE_ADVANCE",
        );
    }
}

#[test]
fn a_predicate_with_one_step_is_flagged_and_manual_is_not() {
    let one_step = |condition: &str| advancing(condition).replace("[2, 4]", "[2]");
    for condition in [RATE.to_string(), format!("all({RATE})"), format!("any({RATE})")] {
        assert_eq!(warnings(&one_step(&condition)), ["ADVANCE_SINGLE_STEP"]);
        assert!(warnings(&advancing(&condition)).is_empty());
    }
    assert!(warnings(&one_step("manual")).is_empty());
}
