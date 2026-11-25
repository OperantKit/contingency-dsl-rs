//! Expansion of `progressive` (with `interleave` and a placeholder in
//! `sessions`) and of staged `shaping`, where the cases in
//! `conformance/experiment/` do not reach.

use contingency_dsl::ast::{Annotation, AnnotationValue, ScheduleExpr};
use contingency_dsl::experiment::{Criterion, Phase, PhaseSchedule};
use contingency_dsl::{parse_top_level, DslError, TopLevel};

const RECOVERY: &str = "phase Recovery:\n  sessions >= 3\n  stable(visual)\n  FI60s\n";

fn phases(source: &str) -> Vec<Phase> {
    match parse_top_level(source) {
        Ok(TopLevel::PhaseSequence(sequence)) => sequence.phases,
        Ok(_) => panic!("not a phase sequence: {source}"),
        Err(e) => panic!("{source}\n{e}"),
    }
}

fn labels(phases: &[Phase]) -> Vec<&str> {
    phases.iter().map(|p| p.label.as_str()).collect()
}

/// The schedule `source` parses to as the body of a phase.
fn schedule(source: &str) -> PhaseSchedule {
    phases(&format!("phase P:\n  {source}")).remove(0).schedule
}

#[track_caller]
fn assert_rejected(source: &str, kind: &str, code: Option<&str>) {
    let error: DslError = match parse_top_level(source) {
        Err(e) => e,
        Ok(_) => panic!("accepted: {source}"),
    };
    assert_eq!((error.kind_str(), error.code()), (kind, code), "{source}\n{error}");
}

#[track_caller]
fn assert_semantic(source: &str, code: &str) {
    assert_rejected(source, "SemanticError", Some(code));
}

fn session_counts(source: &str) -> Vec<Option<i64>> {
    phases(source)
        .iter()
        .map(|p| match &p.criterion {
            Criterion::FixedSessions(fixed) => Some(fixed.count),
            _ => None,
        })
        .collect()
}

/// The annotations written on the schedule of a phase.
fn schedule_annotations(phase: &Phase) -> &[Annotation] {
    match &phase.schedule {
        PhaseSchedule::Operant(ScheduleExpr::Annotated(a)) => &a.annotations,
        _ => &[],
    }
}

// --- interleave ---

#[test]
fn a_clone_differs_from_its_template_only_in_the_label() {
    let template = phases(&format!("{RECOVERY}  @reinforcer(\"food\")\n")).remove(0);
    let all = phases(&format!(
        "{RECOVERY}  @reinforcer(\"food\")\n\nprogressive DR:\n  steps v = [2, 4]\n  \
         interleave Recovery\n  sessions = 5\n  FR {{v}}"
    ));
    for (index, label) in [(1, "Recovery_after_DR_1"), (3, "Recovery_after_DR_2")] {
        let want = Phase { label: label.into(), ..template.clone() };
        assert_eq!(all[index], want);
    }
}

#[test]
fn the_flag_of_the_last_entry_holds_for_the_whole_gap_block() {
    let expand = |first: &str, last: &str| {
        phases(&format!(
            "{RECOVERY}\nphase Probe:\n  EXT\n\nprogressive DR:\n  steps v = [2, 4]\n  \
             interleave Recovery{first}\n  interleave Probe{last}\n  FR {{v}}"
        ))
    };
    let without = ["DR_1", "Recovery_after_DR_1", "Probe_after_DR_1", "DR_2"];
    let with = [&without[..], &["Recovery_after_DR_2", "Probe_after_DR_2"]].concat();
    assert_eq!(labels(&expand("", " no_trailing")), without);
    assert_eq!(labels(&expand(" no_trailing", " no_trailing")), without);
    assert_eq!(labels(&expand(" no_trailing", "")), with);
    assert_eq!(labels(&expand("", "")), with);
}

#[test]
fn interleave_of_a_later_progressive_block_is_a_self_interleave() {
    assert_semantic(
        "progressive A:\n  steps v = [2]\n  interleave B\n  FR {v}\n\n\
         progressive B:\n  steps v = [4]\n  FR {v}",
        "PROGRESSIVE_SELF_INTERLEAVE",
    );
}

#[test]
fn one_template_serves_two_progressive_blocks() {
    let all = phases(&format!(
        "{RECOVERY}\nprogressive A:\n  steps v = [2]\n  interleave Recovery\n  FR {{v}}\n\n\
         progressive B:\n  steps v = [4]\n  interleave Recovery\n  FR {{v}}"
    ));
    assert_eq!(labels(&all), ["A_1", "Recovery_after_A_1", "B_1", "Recovery_after_B_1"]);
}

#[test]
fn a_template_can_be_named_by_use() {
    let all = phases(&format!(
        "{RECOVERY}\nprogressive DR:\n  steps v = [2]\n  interleave Recovery\n  FR {{v}}\n\n\
         phase Final:\n  use Recovery"
    ));
    assert_eq!(labels(&all), ["DR_1", "Recovery_after_DR_1", "Final"]);
    assert_eq!(all[2].schedule, schedule("FI60s"));
}

#[test]
fn a_template_can_name_an_earlier_phase_by_use() {
    let all = phases(
        "phase Baseline:\n  VI30s\n\nphase Return:\n  use Baseline\n\n\
         progressive DR:\n  steps v = [2]\n  interleave Return\n  FR {v}",
    );
    assert_eq!(labels(&all), ["Baseline", "DR_1", "Return_after_DR_1"]);
    assert_eq!(all[2].schedule, schedule("VI30s"));
}

#[test]
fn a_clone_label_collides_with_a_phase_declared_later() {
    assert_semantic(
        &format!(
            "{RECOVERY}\nprogressive DR:\n  steps v = [2]\n  interleave Recovery\n  FR {{v}}\n\n\
             phase Recovery_after_DR_1:\n  EXT"
        ),
        "DUPLICATE_PHASE_NAME",
    );
}

#[test]
fn one_template_named_twice_in_one_block_collides_with_itself() {
    assert_semantic(
        &format!(
            "{RECOVERY}\nprogressive DR:\n  steps v = [2]\n  interleave Recovery\n  \
             interleave Recovery\n  FR {{v}}"
        ),
        "DUPLICATE_PHASE_NAME",
    );
}

#[test]
fn interleave_needs_a_phase_name() {
    assert_rejected(
        "progressive DR:\n  steps v = [2]\n  interleave\n  FR {v}",
        "ParseError",
        Some("UNEXPECTED_TOKEN"),
    );
}

#[test]
fn an_experiment_body_expands_progressive_blocks() {
    let paper = format!(
        "experiment 1:\n{RECOVERY}\nprogressive DR:\n  steps v = [2]\n  \
         interleave Recovery\n  FR {{v}}\n\nexperiment 2:\n  FR5"
    );
    let Ok(TopLevel::Paper(paper)) = parse_top_level(&paper) else {
        panic!("not a paper");
    };
    assert_eq!(labels(&paper.experiments[0].phases), ["DR_1", "Recovery_after_DR_1"]);
    assert_eq!(paper.experiments.len(), 2);
}

#[test]
fn a_template_is_looked_up_in_its_own_experiment() {
    assert_semantic(
        &format!(
            "experiment 1:\n{RECOVERY}\nexperiment 2:\nprogressive DR:\n  steps v = [2]\n  \
             interleave Recovery\n  FR {{v}}"
        ),
        "UNDEFINED_PHASE_REF",
    );
}

// --- the schedule template ---

#[test]
fn step_values_reach_the_annotations_of_the_template() {
    let all = phases(
        "progressive DR:\n  steps dose = [0.003, 1]\n  steps n = [10, 20]\n  sessions = 5\n  \
         FR {n}\n  @reinforcer(\"drug\", dose=\"{dose}mg/kg, {n}\")",
    );
    let doses: Vec<_> = all
        .iter()
        .map(|p| {
            assert!(p.annotations.is_empty());
            let [reinforcer] = schedule_annotations(p) else {
                panic!("want one annotation: {p:?}");
            };
            assert_eq!(reinforcer.positional, Some(AnnotationValue::Str("drug".into())));
            reinforcer.params.as_ref().and_then(|m| m.get("dose")).cloned()
        })
        .collect();
    let text = |s: &str| Some(AnnotationValue::Str(s.into()));
    assert_eq!(doses, [text("0.003mg/kg, 10"), text("1mg/kg, 20")]);
}

#[test]
fn annotations_on_the_schedule_line_and_after_it_are_joined() {
    let all = phases(
        "progressive DR:\n  steps v = [2]\n  FR {v} @reinforcer(\"food\")\n  @operandum(\"lever\")",
    );
    let keywords: Vec<_> =
        schedule_annotations(&all[0]).iter().map(|a| a.keyword.as_str()).collect();
    assert_eq!(keywords, ["reinforcer", "operandum"]);
}

#[test]
fn a_second_schedule_in_the_template_is_rejected() {
    assert_rejected("progressive DR:\n  steps v = [2]\n  FR {v}\n  EXT", "ParseError", None);
}

// --- a placeholder in `sessions` ---

#[test]
fn a_session_minimum_takes_a_placeholder() {
    let all = phases(
        "progressive T:\n  steps v = [2, 4]\n  steps s = [3, 6]\n  sessions >= {s}\n  \
         stable(visual)\n  FI {v}s",
    );
    let minimums: Vec<_> = all
        .iter()
        .map(|p| match &p.criterion {
            Criterion::Stability(s) => (s.method.as_str(), s.min_sessions),
            other => panic!("not a stability criterion: {other:?}"),
        })
        .collect();
    assert_eq!(minimums, [("visual", Some(3)), ("visual", Some(6))]);
}

#[test]
fn a_placeholder_can_name_a_steps_variable_declared_after_it() {
    let source = "progressive T:\n  steps v = [2, 4]\n  sessions = {s}\n  steps s = [3, 6]\n  FI {v}s";
    assert_eq!(session_counts(source), [Some(3), Some(6)]);
}

#[test]
fn a_session_count_without_a_placeholder_is_shared() {
    let source = "progressive T:\n  steps v = [2, 4]\n  sessions = 7\n  FI {v}s";
    assert_eq!(session_counts(source), [Some(7), Some(7)]);
}

#[test]
fn a_session_placeholder_needs_a_steps_variable() {
    for operator in ["=", ">="] {
        assert_semantic(
            &format!("progressive T:\n  steps v = [2]\n  sessions {operator} {{w}}\n  FI {{v}}s"),
            "PROGRESSIVE_UNDEFINED_VARIABLE",
        );
    }
}

#[test]
fn a_session_placeholder_stands_for_a_positive_integer() {
    for value in ["0", "2.5"] {
        assert_semantic(
            &format!("progressive T:\n  steps s = [3, {value}]\n  sessions = {{s}}\n  FI5s"),
            "SESSION_NONPOSITIVE",
        );
    }
}

#[test]
fn sessions_takes_a_number_or_a_placeholder() {
    assert_rejected(
        "progressive T:\n  steps v = [2]\n  sessions = many\n  FI {v}s",
        "ParseError",
        Some("EXPECTED_VALUE"),
    );
}

#[test]
fn a_session_placeholder_outside_a_progressive_block_is_rejected() {
    for block in ["phase P:\n  sessions = {s}\n  FI5s", "phase P:\n  sessions >= {s}\n  FI5s"] {
        assert_rejected(block, "ParseError", Some("EXPECTED_VALUE"));
    }
}

// --- staged shaping ---

#[test]
fn each_stage_is_a_phase_with_the_shared_criterion() {
    let all = phases(
        "shaping Lever:\n  target = \"LeverPress\"\n  method = staged\n  \
         stages = [CRF, DRH2s, Conc(VI30s, EXT)]\n  sessions >= 3\n  stable(visual)",
    );
    assert_eq!(labels(&all), ["Lever_1", "Lever_2", "Lever_3"]);
    let want = ["CRF", "DRH2s", "Conc(VI30s, EXT)"].map(schedule);
    let got: Vec<_> = all.iter().map(|p| p.schedule.clone()).collect();
    assert_eq!(got, want);
    for phase in &all {
        assert_eq!(phase.criterion, all[0].criterion);
        assert_eq!(phase.annotations, all[0].annotations);
        let [procedure] = phase.annotations.as_slice() else {
            panic!("want one annotation: {phase:?}");
        };
        let method = procedure.params.as_ref().and_then(|m| m.get("method"));
        assert_eq!(method, Some(&AnnotationValue::Str("staged".into())));
    }
    let Criterion::Stability(stability) = &all[0].criterion else {
        panic!("not a stability criterion");
    };
    assert_eq!((stability.method.as_str(), stability.min_sessions), ("visual", Some(3)));
}

#[test]
fn staged_shaping_forbids_the_percentile_parameters() {
    for parameter in
        ["dimension = force", "percentile_rank = 50", "percentile_window = 20", "percentile_dir = below"]
    {
        assert_semantic(
            &format!(
                "shaping L:\n  target = \"X\"\n  method = staged\n  stages = [CRF, FR2]\n  {parameter}"
            ),
            "SHAPING_META_METHOD_MISMATCH",
        );
    }
}

#[test]
fn artful_shaping_forbids_stages_whatever_their_number() {
    for stages in ["[CRF]", "[CRF, FR2]"] {
        assert_semantic(
            &format!("shaping L:\n  target = \"X\"\n  stages = {stages}"),
            "SHAPING_META_METHOD_MISMATCH",
        );
    }
}

#[test]
fn stages_are_schedules() {
    assert!(parse_top_level(
        "shaping L:\n  target = \"X\"\n  method = staged\n  stages = [\"CRF\", \"FR2\"]"
    )
    .is_err());
}

#[test]
fn stages_are_given_once() {
    assert_semantic(
        "shaping L:\n  target = \"X\"\n  method = staged\n  stages = [CRF, FR2]\n  stages = [CRF, FR3]",
        "DUPLICATE_SHAPING_META",
    );
}
