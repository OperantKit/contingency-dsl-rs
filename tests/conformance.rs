//! Conformance harness: run every fixture under
//! `../contingency-dsl/conformance/**/*.json` and fail when a case does not
//! match.
//!
//! The cases this crate does not match are named in [`KNOWN_MISMATCHES`]. The
//! test fails on a mismatch that is not in the list, on a listed case that
//! matches, and on a case that no channel reads. Two kinds of expectation are
//! outside this harness: `equivalence/` (programs compared by running them)
//! and `resolved` (the tree after limited-hold propagation).
//! `expected_diagnostics` is checked in `conformance_annotations.rs`.
//!
//! The harness checks six conformance channels. A shape / error / warning
//! case is identified by its `input`, an algebra case by `lhs` / `rhs`, a
//! T-τ case by its directory:
//!
//! 1. shape match — fixtures with `expected` or `pre_expansion` must parse
//!    successfully and produce the matching JSON shape under subset
//!    comparison (with both, `expected` is the tree after the rewrites);
//! 2. error channel — fixtures with an `error` object (or `expected_error`)
//!    must produce a DslError whose `kind` and `code` match, or a diagnostic
//!    with that code (for `annotations/errors.json`, one from the annotation
//!    validators);
//! 3. warning channel — fixtures with a `warnings` list must accumulate a
//!    diagnostic containing each listed code during analyzer expansion;
//! 4. algebra channel — fixtures with `lhs` / `rhs` / `relation` must parse
//!    on both sides, and the two simplified programs must (or, for
//!    `not_equivalent`, must not) be the same up to the order of the
//!    components of Conc / Alt / Conj;
//! 5. t-tau channel — fixtures under `representations/t-tau/` must convert to
//!    the expected T-τ parameters or schedule, keep their annotations, or be
//!    rejected with the expected error;
//! 6. outcome channel — fixtures with a list of `errors` or an
//!    `expected_error` object must be rejected with one of the listed errors
//!    (the parser stops at the first error, so the rest of a list is not
//!    compared), and fixtures with `expected_phase_count` / `expected_labels`
//!    / `expected_sessions_per_phase` / `expected_clone_annotations` /
//!    `expected_advance` must expand to those phases.

use contingency_dsl::nested::Nested;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use contingency_dsl::annotations::measurement::{
    validate_measurement_annotation, AnnotationScope,
};
use contingency_dsl::ast::{
    AnnotatedSchedule, Annotation, AnnotationValue, Atomic, JsonValue as AstValue, Program,
    ScheduleExpr, ScheduleType,
};
use contingency_dsl::enums::{Distribution, Domain};
use contingency_dsl::experiment::{
    AdvanceCondition, AdvanceCriterion, Criterion, Phase, PhaseSchedule,
};
use contingency_dsl::{
    approximate_ttau, expand_bindings, expr_to_json, from_ttau, paper_to_json, parse,
    parse_top_level, phase_sequence_to_json, program_to_json, simplify_algebra, to_ttau, TTauError,
    TTauParams, TopLevel,
};
use serde_json::Value as JsonV;

fn conformance_root() -> PathBuf {
    // crate dir is `.../apps/core/contingency-dsl-rs`; the DSL spec lives in
    // `.../apps/core/contingency-dsl/conformance`.
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.parent()
        .map(|p| p.join("contingency-dsl").join("conformance"))
        .expect("conformance dir lookup")
}

fn collect_fixtures(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(root, &mut out);
    out.sort();
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("json") {
            out.push(path);
        }
    }
}

fn ast_value_to_serde(v: &AstValue) -> JsonV {
    match v {
        AstValue::Null => JsonV::Null,
        AstValue::Bool(b) => JsonV::Bool(*b),
        AstValue::Int(i) => JsonV::Number((*i).into()),
        AstValue::Float(f) => serde_json::Number::from_f64(*f)
            .map(JsonV::Number)
            .unwrap_or(JsonV::Null),
        AstValue::String(s) => JsonV::String(s.clone()),
        AstValue::Array(xs) => JsonV::Array(xs.iter().map(ast_value_to_serde).collect()),
        AstValue::Object(m) => {
            let mut out = serde_json::Map::new();
            for (k, v) in m {
                out.insert(k.clone(), ast_value_to_serde(v));
            }
            JsonV::Object(out)
        }
    }
}

/// Subset-structural match: every key in `expected` must exist in `actual`
/// with an equal value, but `actual` may carry additional keys. This mirrors
/// `_compare` in the Python conformance runner.
fn json_subset(actual: &JsonV, expected: &JsonV) -> bool {
    match (actual, expected) {
        (JsonV::Number(x), JsonV::Number(y)) => {
            let xf = x.as_f64();
            let yf = y.as_f64();
            match (xf, yf) {
                (Some(xv), Some(yv)) => (xv - yv).abs() < 1e-9,
                _ => x == y,
            }
        }
        (JsonV::Array(xs), JsonV::Array(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys.iter()).all(|(a, e)| json_subset(a, e))
        }
        (JsonV::Object(actual_map), JsonV::Object(expected_map)) => expected_map
            .iter()
            .all(|(k, v)| actual_map.get(k).map_or(false, |w| json_subset(w, v))),
        _ => actual == expected,
    }
}

/// Sort the components of Conc / Alt / Conj (Theorem 1) so that two orders
/// compare equal. The components of the other combinators keep their order.
fn commutative_canonical(v: &JsonV) -> JsonV {
    match v {
        JsonV::Array(xs) => JsonV::Array(xs.iter().map(commutative_canonical).collect()),
        JsonV::Object(m) => {
            let mut out: serde_json::Map<String, JsonV> = m
                .iter()
                .map(|(k, x)| (k.clone(), commutative_canonical(x)))
                .collect();
            let commutative = out.get("type").and_then(|t| t.as_str()) == Some("Compound")
                && matches!(
                    out.get("combinator").and_then(|c| c.as_str()),
                    Some("Conc" | "Alt" | "Conj")
                );
            if commutative {
                if let Some(JsonV::Array(components)) = out.get_mut("components") {
                    components.sort_by_key(|c| c.to_string());
                }
            }
            JsonV::Object(out)
        }
        _ => v.clone(),
    }
}

/// Check one `lhs` / `rhs` / `relation` case. A side that does not parse or
/// an unknown relation is a mismatch, also for `not_equivalent`.
fn algebra_case_matches(lhs: &str, rhs: &str, relation: &str) -> bool {
    let normal_form = |source: &str| {
        parse(source).ok().map(|p| {
            let simplified = simplify_algebra(p);
            commutative_canonical(&ast_value_to_serde(&program_to_json(&simplified)))
        })
    };
    let (Some(l), Some(r)) = (normal_form(lhs), normal_form(rhs)) else {
        return false;
    };
    match relation {
        "equivalent" => l == r,
        "not_equivalent" => l != r,
        _ => false,
    }
}

/// Check one case of `representations/t-tau/<file>`. A case the reader does
/// not understand is a mismatch, so no case is passed over in silence.
fn ttau_case_matches(file: &str, case: &JsonV) -> bool {
    let matched = match file {
        "to_ttau.json" => ttau_forward(case),
        "from_ttau.json" => ttau_backward(case),
        "roundtrip.json" => ttau_roundtrip(case),
        "annotation_preservation.json" => ttau_annotations(case),
        "errors.json" => ttau_error(case),
        _ => None,
    };
    matched.unwrap_or(false)
}

fn ttau_forward(case: &JsonV) -> Option<bool> {
    let result = to_ttau(&schedule_from_json(case.get("input")?)?);
    match case.get("expected") {
        Some(want) => {
            let params = result.ok()?;
            Some(
                ttau_matches(&params, want)?
                    && near(params.duty_cycle(), want.get("duty_cycle")?.as_f64()?),
            )
        }
        None => ttau_error_matches(&result.err()?, case),
    }
}

fn ttau_backward(case: &JsonV) -> Option<bool> {
    let params = params_from_json(case.get("input")?)?.ok()?;
    let (domain, distribution) = axes(case.get("disambiguation")?, "distribution")?;
    let result = from_ttau(&params, domain, distribution);
    match case.get("expected") {
        Some(want) => Some(schedule_to_json(&result.ok()?) == normalized(want)),
        None => ttau_error_matches(&result.err()?, case),
    }
}

/// The schedule comes back unchanged except for its time unit, which the T-τ
/// parameters do not carry.
fn ttau_roundtrip(case: &JsonV) -> Option<bool> {
    if case.get("expected_identical") != Some(&JsonV::Bool(true)) {
        return None;
    }
    let input = case.get("input")?;
    ttau_there_and_back(input, axes(input, "dist")?)
}

fn ttau_there_and_back(
    input: &JsonV,
    (domain, distribution): (Domain, Distribution),
) -> Option<bool> {
    let params = to_ttau(&schedule_from_json(input)?).ok()?;
    let back = from_ttau(&params, domain, distribution).ok()?;
    let mut want = normalized(input);
    want.as_object_mut()?.remove("time_unit");
    Some(schedule_to_json(&back) == want)
}

fn ttau_annotations(case: &JsonV) -> Option<bool> {
    match case.get("law")?.as_str()? {
        "forward_preservation" => {
            let params = to_ttau(&schedule_from_json(case.get("input")?)?).ok()?;
            ttau_matches(&params, case.get("expected_ttau")?)
        }
        "backward_preservation" => {
            let params = params_from_json(case.get("input_ttau")?)?.ok()?;
            let (domain, distribution) = axes(case.get("disambig")?, "distribution")?;
            let schedule = from_ttau(&params, domain, distribution).ok()?;
            Some(schedule_to_json(&schedule) == normalized(case.get("expected")?))
        }
        "roundtrip_preservation" => {
            if case.get("expected_annotations_identical") != Some(&JsonV::Bool(true)) {
                return None;
            }
            let target = axes(case.get("disambig")?, "distribution")?;
            ttau_there_and_back(case.get("input")?, target)
        }
        _ => None,
    }
}

fn ttau_error(case: &JsonV) -> Option<bool> {
    let input = case.get("input")?;
    let error = if let Some(irt) = case.get("approximate_irt") {
        approximate_ttau(&atomic_from_json(input)?, irt.as_f64()?).err()?
    } else if input.get("type").is_some() {
        to_ttau(&schedule_from_json(input)?).err()?
    } else {
        params_from_json(input)?.err()?
    };
    ttau_error_matches(&error, case)
}

fn ttau_error_matches(error: &TTauError, case: &JsonV) -> Option<bool> {
    let want = case.get("expected_error")?;
    Some(
        error.kind_str() == want.get("type")?.as_str()?
            && error.to_string().contains(want.get("message_contains")?.as_str()?),
    )
}

fn ttau_matches(params: &TTauParams, want: &JsonV) -> Option<bool> {
    let annotations: Vec<JsonV> = params.annotations().iter().map(annotation_json).collect();
    let want_annotations = match want.get("annotations") {
        Some(list) => list.as_array()?.clone(),
        None => Vec::new(),
    };
    Some(
        near(params.t(), want.get("T")?.as_f64()?)
            && near(params.tau(), want.get("tau")?.as_f64()?)
            && JsonV::Array(annotations)
                == normalized(&JsonV::Array(want_annotations)),
    )
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn axes(v: &JsonV, distribution_key: &str) -> Option<(Domain, Distribution)> {
    let domain = v.get("domain")?.as_str()?;
    let distribution = v.get(distribution_key)?.as_str()?;
    Some((
        Domain::ALL.into_iter().find(|d| d.code().to_string() == domain)?,
        Distribution::ALL.into_iter().find(|d| d.code().to_string() == distribution)?,
    ))
}

fn atomic_from_json(v: &JsonV) -> Option<Atomic> {
    let known = ["type", "dist", "domain", "value", "time_unit", "annotations"];
    let atomic = v.get("type")?.as_str()? == "Atomic";
    if !atomic || v.as_object()?.keys().any(|k| !known.contains(&k.as_str())) {
        return None;
    }
    let (domain, distribution) = axes(v, "dist")?;
    Some(Atomic {
        schedule_type: ScheduleType::new(distribution, domain),
        value: v.get("value")?.as_f64()?,
        time_unit: match v.get("time_unit") {
            Some(unit) => Some(unit.as_str()?.to_string()),
            None => None,
        },
    })
}

fn schedule_from_json(v: &JsonV) -> Option<ScheduleExpr> {
    let expr = ScheduleExpr::Atomic(atomic_from_json(v)?);
    let annotations = annotations_from_json(v)?;
    if annotations.is_empty() {
        return Some(expr);
    }
    Some(ScheduleExpr::Annotated(Nested::new(AnnotatedSchedule { expr, annotations })))
}

fn params_from_json(v: &JsonV) -> Option<Result<TTauParams, TTauError>> {
    let annotations = annotations_from_json(v)?;
    let params = TTauParams::new(v.get("T")?.as_f64()?, v.get("tau")?.as_f64()?);
    Some(params.map(|p| p.with_annotations(annotations)))
}

fn annotations_from_json(v: &JsonV) -> Option<Vec<Annotation>> {
    let Some(list) = v.get("annotations") else {
        return Some(Vec::new());
    };
    list.as_array()?.iter().map(annotation_from_json).collect()
}

fn annotation_from_json(v: &JsonV) -> Option<Annotation> {
    let params = match v.get("params") {
        Some(params) => Some(
            params
                .as_object()?
                .iter()
                .map(|(k, x)| Some((k.clone(), annotation_value(x)?)))
                .collect::<Option<BTreeMap<_, _>>>()?,
        ),
        None => None,
    };
    let positional = match v.get("positional") {
        Some(x) => Some(annotation_value(x)?),
        None => None,
    };
    Some(Annotation {
        keyword: v.get("keyword")?.as_str()?.to_string(),
        positional,
        params,
        label: None,
    })
}

fn annotation_value(v: &JsonV) -> Option<AnnotationValue> {
    match v {
        JsonV::String(s) => Some(AnnotationValue::Str(s.clone())),
        JsonV::Number(n) => match n.as_i64() {
            Some(i) => Some(AnnotationValue::Int(i)),
            None => n.as_f64().map(AnnotationValue::Float),
        },
        _ => None,
    }
}

/// The fixture form of an annotation.
fn annotation_json(a: &Annotation) -> JsonV {
    let value = |v: &AnnotationValue| match v {
        AnnotationValue::Str(s) => JsonV::from(s.clone()),
        AnnotationValue::Int(i) => JsonV::from(*i as f64),
        AnnotationValue::Float(f) => JsonV::from(*f),
        AnnotationValue::Json(j) => normalized(&ast_value_to_serde(j)),
    };
    let mut out = serde_json::Map::new();
    out.insert("type".into(), "Annotation".into());
    out.insert("keyword".into(), a.keyword.clone().into());
    if let Some(positional) = &a.positional {
        out.insert("positional".into(), value(positional));
    }
    if let Some(params) = &a.params {
        let params = params.iter().map(|(k, v)| (k.clone(), value(v))).collect();
        out.insert("params".into(), JsonV::Object(params));
    }
    if let Some(label) = &a.label {
        out.insert("label".into(), label.clone().into());
    }
    JsonV::Object(out)
}

/// The fixture form of a schedule. `expr_to_json` writes the arguments of an
/// annotation under `kwargs` as well as `params`, so the annotations are put
/// in from the tree.
fn schedule_to_json(expr: &ScheduleExpr) -> JsonV {
    let mut out = normalized(&ast_value_to_serde(&expr_to_json(expr)));
    if let (ScheduleExpr::Annotated(a), Some(map)) = (expr, out.as_object_mut()) {
        let annotations = a.annotations.iter().map(annotation_json).collect();
        map.insert("annotations".into(), JsonV::Array(annotations));
    }
    out
}

/// Every number as a float, so that `80` and `80.0` compare equal.
fn normalized(v: &JsonV) -> JsonV {
    match v {
        JsonV::Number(n) => n.as_f64().map_or_else(|| v.clone(), JsonV::from),
        JsonV::Array(xs) => JsonV::Array(xs.iter().map(normalized).collect()),
        JsonV::Object(m) => {
            JsonV::Object(m.iter().map(|(k, x)| (k.clone(), normalized(x))).collect())
        }
        _ => v.clone(),
    }
}

/// Cases this crate does not match, as (file, id).
const KNOWN_MISMATCHES: &[(&str, &str)] = &[];

/// Keys of a case that state an expectation and are read by a channel, by
/// `conformance_annotations.rs` (`expected_diagnostics`), or only describe
/// the case (`expected_note`, `expected_phase`). Any other `expected*` key
/// makes the case a mismatch.
const READ_EXPECTATIONS: &[&str] = &[
    "expected",
    "expected_advance",
    "expected_clone_annotations",
    "expected_diagnostics",
    "expected_error",
    "expected_labels",
    "expected_note",
    "expected_phase",
    "expected_phase_count",
    "expected_sessions_per_phase",
    "expected_warning",
    "expected_warnings",
];

/// Check the outcome channel. `None` when the case states no such outcome.
fn outcome_matches(input: &str, obj: &serde_json::Map<String, JsonV>) -> Option<bool> {
    let errors: Option<Vec<&JsonV>> = match (obj.get("errors"), obj.get("expected_error")) {
        (Some(JsonV::Array(list)), _) => Some(list.iter().collect()),
        (_, Some(one @ JsonV::Object(_))) => Some(vec![one]),
        _ => None,
    };
    if let Some(wanted) = errors {
        return Some(match parse_top_level(input) {
            Err(e) => wanted.iter().any(|want| {
                let text = |key: &str| want.get(key).and_then(|v| v.as_str());
                let kind = text("type").or(text("category")).or(text("severity"));
                kind == Some(e.kind_str()) && text("code").is_some() && text("code") == e.code()
            }),
            Ok(_) => false,
        });
    }
    let count = obj.get("expected_phase_count");
    let labels = obj.get("expected_labels");
    let sessions = obj.get("expected_sessions_per_phase");
    let clones = obj.get("expected_clone_annotations");
    let advance = obj.get("expected_advance");
    if [count, labels, sessions, clones, advance].iter().all(Option::is_none) {
        return None;
    }
    let Ok(TopLevel::PhaseSequence(sequence)) = parse_top_level(input) else {
        return Some(false);
    };
    let phases = &sequence.phases;
    let got_labels: JsonV = phases.iter().map(|p: &Phase| p.label.clone()).collect();
    let got_sessions: JsonV = phases
        .iter()
        .map(|p: &Phase| match &p.criterion {
            Criterion::FixedSessions(fixed) => Some(fixed.count),
            _ => None,
        })
        .collect();
    Some(
        count.map_or(true, |want| want.as_u64() == Some(phases.len() as u64))
            && labels.map_or(true, |want| *want == got_labels)
            && sessions.map_or(true, |want| *want == got_sessions)
            && clones.map_or(true, |want| clone_annotations_match(phases, want))
            && advance.map_or(true, |want| advance_matches(phases, want)),
    )
}

/// `expected_advance` is the condition of every phase the block generates.
/// The keys a case does not name must be absent.
fn advance_matches(phases: &[Phase], want: &JsonV) -> bool {
    !phases.is_empty()
        && phases
            .iter()
            .all(|p| p.advance.as_ref().map(advance_json) == Some(normalized(want)))
}

/// The fixture form of an advance condition.
fn advance_json(advance: &AdvanceCondition) -> JsonV {
    let mut out = serde_json::Map::new();
    match advance {
        AdvanceCondition::Manual => {}
        AdvanceCondition::Criterion(criterion) => out = criterion_json(criterion),
        AdvanceCondition::All(criteria) | AdvanceCondition::Any(criteria) => {
            let list = criteria.iter().map(|c| JsonV::Object(criterion_json(c))).collect();
            out.insert("criteria".into(), JsonV::Array(list));
        }
    }
    out.insert("type".into(), "AdvanceCondition".into());
    let kind = match advance {
        AdvanceCondition::Manual => "manual",
        AdvanceCondition::Criterion(_) => "criterion",
        AdvanceCondition::All(_) => "all",
        AdvanceCondition::Any(_) => "any",
    };
    out.insert("kind".into(), kind.into());
    JsonV::Object(out)
}

fn criterion_json(criterion: &AdvanceCriterion) -> serde_json::Map<String, JsonV> {
    let mut out = serde_json::Map::new();
    out.insert("metric".into(), criterion.metric.clone().into());
    out.insert("comparison".into(), criterion.comparison.symbol().into());
    out.insert("threshold".into(), criterion.threshold.into());
    out.insert("window".into(), (criterion.window as f64).into());
    out.insert("window_unit".into(), criterion.window_unit.name().into());
    if let Some(consecutive) = criterion.consecutive {
        out.insert("consecutive".into(), (consecutive as f64).into());
    }
    out
}

/// `expected_clone_annotations` names, for each clone, all annotations it
/// carries: the keyword, then `name` for the positional argument and the
/// keyword arguments.
fn clone_annotations_match(phases: &[Phase], want: &JsonV) -> bool {
    let Some(want) = want.as_object() else { return false };
    want.iter().all(|(label, annotations)| {
        phases
            .iter()
            .find(|p| p.label == *label)
            .map_or(false, |p| annotations_by_keyword(p) == normalized(annotations))
    })
}

fn annotations_by_keyword(phase: &Phase) -> JsonV {
    let on_schedule = match &phase.schedule {
        PhaseSchedule::Operant(ScheduleExpr::Annotated(a)) => a.annotations.as_slice(),
        _ => &[],
    };
    let entry = |a: &Annotation| {
        let annotation = annotation_json(a);
        let mut arguments = match annotation.get("params") {
            Some(JsonV::Object(params)) => params.clone(),
            _ => serde_json::Map::new(),
        };
        if let Some(positional) = annotation.get("positional") {
            arguments.insert("name".into(), positional.clone());
        }
        (a.keyword.clone(), JsonV::Object(arguments))
    };
    JsonV::Object(phase.annotations.iter().chain(on_schedule).map(entry).collect())
}

/// Passed / total counts of one channel.
#[derive(Default, Clone, Copy)]
struct Count {
    pass: usize,
    total: usize,
}

impl Count {
    fn add(&mut self, matched: bool) {
        self.total += 1;
        if matched {
            self.pass += 1;
        }
    }

    fn merge(&mut self, other: Count) {
        self.pass += other.pass;
        self.total += other.total;
    }
}

#[derive(Default, Clone, Copy)]
struct Stats {
    shape: Count,
    error: Count,
    warning: Count,
    algebra: Count,
    ttau: Count,
    outcome: Count,
}

impl Stats {
    fn merge(&mut self, other: Stats) {
        self.shape.merge(other.shape);
        self.error.merge(other.error);
        self.warning.merge(other.warning);
        self.algebra.merge(other.algebra);
        self.ttau.merge(other.ttau);
        self.outcome.merge(other.outcome);
    }

    fn grand(&self) -> Count {
        let mut all = self.shape;
        all.merge(self.error);
        all.merge(self.warning);
        all.merge(self.algebra);
        all.merge(self.ttau);
        all.merge(self.outcome);
        all
    }
}

/// Run one case of the fixture file `rel` and count it in `row`. A case no
/// channel reads leaves `row` as it was.
fn read_case(rel: &str, case: &JsonV, row: &mut Stats) {
    if let Some(file) = rel.strip_prefix("representations/t-tau/") {
        row.ttau.add(ttau_case_matches(file, case));
        return;
    }

    let JsonV::Object(obj) = case else { return };

    // Algebra channel: a pair of expressions instead of one `input`.
    if obj.contains_key("lhs") && obj.contains_key("rhs") {
        let text = |key: &str| obj.get(key).and_then(|v| v.as_str()).unwrap_or("");
        row.algebra.add(algebra_case_matches(text("lhs"), text("rhs"), text("relation")));
        return;
    }

    let Some(JsonV::String(input)) = obj.get("input") else { return };

    // An expectation no channel reads cannot be counted as a match.
    let is_unread =
        |k: &str| k.starts_with("expected") && !READ_EXPECTATIONS.contains(&k);
    if obj.keys().any(|k| is_unread(k)) {
        row.outcome.add(false);
        return;
    }

    if let Some(matched) = outcome_matches(input, obj) {
        row.outcome.add(matched);
        // Fall through — a case may also have an `expected` shape.
    }

    // Error channel: fixture has an `error` object or `expected_error`.
    let error_info = normalize_error(obj);
    let expected_warnings = normalize_warnings(obj);

    if let Some((etype, ecode)) = error_info {
        let parse_result = parse_top_level(input);
        let matched = match &parse_result {
            Err(e) => {
                let kind_ok = etype.is_empty() || e.kind_str() == etype;
                let code_ok = ecode
                    .as_deref()
                    .map(|want| {
                        // Generic "PARSE_ERROR" / "SEMANTIC_ERROR" /
                        // "LEX_ERROR" codes match any error of that
                        // kind — the fixture is only asserting the
                        // error channel fired, not a specific code.
                        match want {
                            // Generic kind buckets accept any
                            // error whose kind matches OR any
                            // semantic error (many "PARSE_ERROR"
                            // fixtures predate the
                            // parse/semantic split).
                            "PARSE_ERROR" => matches!(
                                e.kind_str(),
                                "ParseError" | "SemanticError"
                            ),
                            "SEMANTIC_ERROR" => e.kind_str() == "SemanticError",
                            "LEX_ERROR" => e.kind_str() == "LexError",
                            _ => e.code().map_or(false, |c| c == want),
                        }
                    })
                    .unwrap_or(true);
                kind_ok && code_ok
            }
            Ok(top) => {
                // Parse succeeded; some codes surface only at the
                // analyzer pass — check collected diagnostics.
                let mut diags = collect_diagnostics(top);
                if rel == "annotations/errors.json" && etype == "SemanticError" {
                    // Annotation values are checked by the annotation
                    // validators, not by the parser.
                    diags.extend(program_annotation_codes(top));
                }
                ecode
                    .as_deref()
                    .map(|want| diags.iter().any(|d| d == want))
                    .unwrap_or(false)
            }
        };
        row.error.add(matched);
        return;
    }

    if !expected_warnings.is_empty() {
        let diags = match parse_top_level(input) {
            Ok(top) => collect_diagnostics(&top),
            Err(_) => Vec::new(),
        };
        let matched = expected_warnings
            .iter()
            .all(|code| diags.iter().any(|d| d == code));
        row.warning.add(matched);
        // Fall through — some warning fixtures also have an
        // `expected` shape that should be verified.
    }

    let pre_expansion = obj.get("pre_expansion");
    let expected = obj.get("expected");
    if pre_expansion.is_none() && expected.is_none() {
        return;
    }
    let top = match parse_top_level(input) {
        Ok(t) => t,
        Err(_) => {
            row.shape.add(false);
            return;
        }
    };
    let got_ast = match &top {
        TopLevel::Program(p) => program_to_json(p),
        TopLevel::PhaseSequence(s) => phase_sequence_to_json(s),
        TopLevel::Paper(p) => paper_to_json(p),
    };
    let got = ast_value_to_serde(&got_ast);
    // With `pre_expansion`, `expected` is the tree after the rewrites of
    // `expand_bindings` and, for `Repeat` and nested compounds,
    // `simplify_algebra`.
    let rewrites_to = |want: &JsonV| match &top {
        TopLevel::Program(p) => {
            let is = |p: &Program| json_subset(&ast_value_to_serde(&program_to_json(p)), want);
            let expanded = expand_bindings(p.clone());
            is(&expanded) || (pre_expansion.is_some() && is(&simplify_algebra(expanded)))
        }
        _ => false,
    };
    row.shape.add(
        pre_expansion.map_or(true, |want| json_subset(&got, want))
            && expected.map_or(true, |want| json_subset(&got, want) || rewrites_to(want)),
    );
}

#[test]
fn every_conformance_case_matches() {
    let root = conformance_root();
    assert!(
        root.is_dir(),
        "clone https://github.com/OperantKit/contingency-dsl next to this crate: {} is missing",
        root.display()
    );
    let fixtures = collect_fixtures(&root);
    assert!(!fixtures.is_empty(), "no fixtures under {}", root.display());
    let mut mismatches: BTreeSet<(String, String)> = BTreeSet::new();
    let mut per_file: BTreeMap<String, Stats> = BTreeMap::new();

    for path in &fixtures {
        let data = fs::read_to_string(path).expect("read fixture");
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        if rel.starts_with("equivalence/") {
            continue;
        }
        let cases: Vec<JsonV> = serde_json::from_str(&data)
            .unwrap_or_else(|e| panic!("{rel}: not a JSON array of cases: {e}"));
        let mut row = Stats::default();

        for case in cases {
            let id = case.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let counted = row.grand().total;
            let passed = row.grand().pass;
            read_case(&rel, &case, &mut row);
            let after = row.grand();
            let comment = case.as_object().map_or(false, |o| o.keys().all(|k| k == "_comment"));
            let unread = after.total == counted && !comment;
            if unread || after.total - counted != after.pass - passed {
                let why = if unread { "no channel reads it" } else { "does not match" };
                eprintln!("{rel}: {id}: {why}");
                mismatches.insert((rel.clone(), id));
            }
        }

        if row.grand().total > 0 {
            per_file.insert(rel, row);
        }
    }

    let mut stats = Stats::default();
    for row in per_file.values() {
        stats.merge(*row);
    }
    let total = |c: Count| format!("{} / {}", c.pass, c.total);
    eprintln!();
    eprintln!("== contingency-dsl-rs conformance report ==");
    eprintln!("shape channel   : {}", total(stats.shape));
    eprintln!("error channel   : {}", total(stats.error));
    eprintln!("warning channel : {}", total(stats.warning));
    eprintln!("algebra channel : {}", total(stats.algebra));
    eprintln!("t-tau channel   : {}", total(stats.ttau));
    eprintln!("outcome channel : {}", total(stats.outcome));
    eprintln!("grand total     : {}", total(stats.grand()));
    eprintln!();
    eprintln!("per-file pass rate (shape | error | warning | algebra | t-tau | outcome):");
    for (file, row) in &per_file {
        let seg = |c: Count| {
            if c.total == 0 {
                "     -".to_string()
            } else {
                format!("{:>3}/{:>3}", c.pass, c.total)
            }
        };
        eprintln!(
            "  {} | {} | {} | {} | {} | {}   {}",
            seg(row.shape),
            seg(row.error),
            seg(row.warning),
            seg(row.algebra),
            seg(row.ttau),
            seg(row.outcome),
            file
        );
    }

    let known: BTreeSet<(String, String)> = KNOWN_MISMATCHES
        .iter()
        .map(|(file, id)| (file.to_string(), id.to_string()))
        .collect();
    let new: Vec<_> = mismatches.difference(&known).collect();
    let stale: Vec<_> = known.difference(&mismatches).collect();
    assert!(
        new.is_empty() && stale.is_empty(),
        "cases that do not match: {new:#?}\n\
         cases in KNOWN_MISMATCHES that match, or are not there: {stale:#?}"
    );
}

fn normalize_error(obj: &serde_json::Map<String, JsonV>) -> Option<(String, Option<String>)> {
    // Shorthand:
    //   "error": "ParseError"             → kind shorthand
    //   "error": "MISSING_SIDMAN_PARAM"   → code shorthand
    //   "error": { "type": "...", "code": "..." }
    if let Some(v) = obj.get("error") {
        match v {
            JsonV::String(s) => {
                let is_kind = matches!(s.as_str(), "ParseError" | "LexError" | "SemanticError");
                if is_kind {
                    return Some((s.clone(), None));
                } else {
                    return Some((String::new(), Some(s.clone())));
                }
            }
            JsonV::Object(m) => {
                let etype = m
                    .get("type")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                let ecode = m.get("code").and_then(|x| x.as_str()).map(str::to_string);
                // If `type` doesn't look like a kind name, it is itself a
                // code shorthand (fixtures like `{"type": "PCTL_INVALID_RANK"}`).
                let kind_ok = matches!(etype.as_str(), "" | "ParseError" | "LexError" | "SemanticError");
                if !kind_ok {
                    return Some((String::new(), Some(etype)));
                }
                return Some((etype, ecode));
            }
            _ => {}
        }
    }
    if let Some(JsonV::String(code)) = obj.get("expected_error") {
        return Some((String::new(), Some(code.clone())));
    }
    None
}

fn normalize_warnings(obj: &serde_json::Map<String, JsonV>) -> Vec<String> {
    let pick = obj
        .get("warnings")
        .or_else(|| obj.get("expected_warnings"))
        .or_else(|| obj.get("expected_warning"))
        .or_else(|| obj.get("warning"));
    match pick {
        Some(JsonV::Array(xs)) => xs
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        Some(JsonV::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn collect_diagnostics(top: &TopLevel) -> Vec<String> {
    match top {
        TopLevel::Program(p) => contingency_dsl::collect_warnings(p),
        TopLevel::PhaseSequence(s) => s.warnings.clone(),
        TopLevel::Paper(_) => Vec::new(),
    }
}

/// Codes the annotation validators report for program-level annotations.
fn program_annotation_codes(top: &TopLevel) -> Vec<String> {
    let TopLevel::Program(p) = top else {
        return Vec::new();
    };
    p.program_annotations
        .iter()
        .flat_map(|a| {
            validate_measurement_annotation(&a.keyword, a, Some(AnnotationScope::Program))
        })
        .map(|d| d.code.to_string())
        .collect()
}
