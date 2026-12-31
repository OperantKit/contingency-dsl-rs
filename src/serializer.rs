//! AST → JSON-shaped value serializer.
//!
//! Mirrors `contingency_dsl/serializer.py`. Produces [`JsonValue`] trees that
//! match the conformance test format under
//! `contingency-dsl/conformance/**/*.json` (`expected` field).

use std::collections::BTreeMap;

use crate::ast::{
    AdjustingSchedule, AnnotatedRespondent, AnnotatedSchedule, Annotation, AnnotationValue,
    Atomic, AversiveSchedule, Binding, CombinatorParamValue, Compound, CompoundParam,
    Contingency, CsArg, CsArgKind, CsOnly, DirRef, DirectionalCOD, DirectionalEntry, Duration,
    ExplicitlyUnpaired, ExtensionCall, ExtensionValue, Extinction, IdentifierRef, Import, InterlockingSchedule, JsonValue, LimitedHold,
    Modifier, NumericPayload, PairBackward, PairForwardDelay, PairForwardTrace,
    PairSimultaneous, ParamDecl, Program, ProgramSchedule, PunishParam, RespondentCompound,
    RespondentDifferential, RespondentExpr, RespondentExtensionCall, RespondentIti,
    RespondentSerial, ResponseCost, ResponseCostWrapped, ScheduleExpr, ScheduleType, SecondOrder,
    Special, Timeout, TimeoutWrapped, TrialBased, TrialParam, TrulyRandom, UsOnly,
};
use crate::enums::Combinator;
use crate::nested::Nested;
use crate::trampoline::{Call, Trampoline};
use crate::experiment::{
    Criterion, CumulativeReinforcements, Experiment, ExperimenterJudgment, FixedSessions, Paper,
    PerformanceCriterion, Phase, PhaseRef, PhaseSchedule, PhaseSequence, Stability,
};

/// Serialize a Program to a JSON value matching the conformance fixture shape.
pub fn program_to_json(program: &Program) -> JsonValue {
    let schedule = &program.schedule;
    let mut hoisted: Option<Vec<JsonValue>> = None;

    let schedule_json = match schedule {
        ProgramSchedule::Operant(expr) => {
            // Hoist trailing annotations from stateful / trial-based / modifier
            // leaves onto the program per serializer.py.
            if let ScheduleExpr::Annotated(boxed) = expr {
                let AnnotatedSchedule { expr: inner, annotations } = boxed.as_ref();
                let hoistable = matches!(
                    inner,
                    ScheduleExpr::AdjustingSchedule(_)
                        | ScheduleExpr::InterlockingSchedule(_)
                        | ScheduleExpr::Modifier(_)
                        | ScheduleExpr::TrialBased(_)
                );
                // Declaration-mode MTS keeps annotations inline.
                let mts_decl = matches!(inner, ScheduleExpr::TrialBased(tb)
                    if tb.trial_type == "MTS" && tb.params.contains_key("samples"));
                if hoistable && !mts_decl {
                    hoisted = Some(
                        annotations
                            .iter()
                            .map(annotation_to_json)
                            .collect(),
                    );
                    expr_to_json(inner)
                } else {
                    expr_to_json(expr)
                }
            } else {
                expr_to_json(expr)
            }
        }
        ProgramSchedule::Respondent(r) => respondent_to_json(r),
        ProgramSchedule::None => JsonValue::Null,
    };

    let mut map = BTreeMap::new();
    map.insert("type".into(), JsonValue::String("Program".into()));
    map.insert(
        "program_annotations".into(),
        JsonValue::Array(
            program.program_annotations.iter().map(annotation_to_json).collect(),
        ),
    );
    map.insert(
        "param_decls".into(),
        JsonValue::Array(program.param_decls.iter().map(param_decl_to_json).collect()),
    );
    map.insert(
        "bindings".into(),
        JsonValue::Array(program.bindings.iter().map(binding_to_json).collect()),
    );
    map.insert("schedule".into(), schedule_json);
    if let Some(anns) = hoisted {
        map.insert("annotations".into(), JsonValue::Array(anns.into()));
    }
    insert_imports(&mut map, &program.imports);
    JsonValue::Object(map.into())
}

pub fn phase_sequence_to_json(seq: &PhaseSequence) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("PhaseSequence".into()));
    m.insert(
        "shared_annotations".into(),
        JsonValue::Array(seq.program_annotations.iter().map(annotation_to_json).collect()),
    );
    m.insert("shared_param_decls".into(), JsonValue::Array(Nested::default()));
    m.insert(
        "phases".into(),
        JsonValue::Array(seq.phases.iter().map(phase_to_json).collect()),
    );
    insert_imports(&mut m, &seq.imports);
    JsonValue::Object(m.into())
}

pub fn paper_to_json(paper: &Paper) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("Paper".into()));
    m.insert(
        "shared_annotations".into(),
        JsonValue::Array(paper.shared_annotations.iter().map(annotation_to_json).collect()),
    );
    m.insert(
        "experiments".into(),
        JsonValue::Array(paper.experiments.iter().map(experiment_to_json).collect()),
    );
    insert_imports(&mut m, &paper.imports);
    JsonValue::Object(m.into())
}

fn experiment_to_json(exp: &Experiment) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("Experiment".into()));
    m.insert("label".into(), JsonValue::String(exp.label.clone()));
    // Emit body as a plain Program when the experiment is a single
    // synthetic phase (i.e. the source text was a bare schedule under
    // `experiment <label>:`). Otherwise emit it as a PhaseSequence.
    let single_schedule = exp.phases.len() == 1
        && matches!(
            exp.phases[0].criterion,
            crate::experiment::Criterion::ExperimenterJudgment(_)
        )
        && exp.phases[0].annotations.is_empty()
        && exp.phases[0].label == exp.label;
    let body = if single_schedule {
        let phase = &exp.phases[0];
        let mut b = BTreeMap::new();
        b.insert("type".into(), JsonValue::String("Program".into()));
        b.insert(
            "program_annotations".into(),
            JsonValue::Array(exp.annotations.iter().map(annotation_to_json).collect()),
        );
        b.insert("param_decls".into(), JsonValue::Array(Nested::default()));
        b.insert("bindings".into(), JsonValue::Array(Nested::default()));
        b.insert(
            "schedule".into(),
            phase_schedule_to_json(&phase.schedule),
        );
        JsonValue::Object(b.into())
    } else {
        let phases: Vec<JsonValue> = exp.phases.iter().map(phase_to_json).collect();
        let mut b = BTreeMap::new();
        b.insert("type".into(), JsonValue::String("PhaseSequence".into()));
        b.insert(
            "shared_annotations".into(),
            JsonValue::Array(exp.annotations.iter().map(annotation_to_json).collect()),
        );
        b.insert("shared_param_decls".into(), JsonValue::Array(Nested::default()));
        b.insert("phases".into(), JsonValue::Array(phases.into()));
        JsonValue::Object(b.into())
    };
    m.insert("body".into(), body);
    JsonValue::Object(m.into())
}

fn phase_to_json(phase: &Phase) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("Phase".into()));
    m.insert("label".into(), JsonValue::String(phase.label.clone()));
    m.insert("criterion".into(), criterion_to_json(&phase.criterion));
    m.insert("schedule".into(), phase_schedule_to_json(&phase.schedule));
    if !phase.annotations.is_empty() {
        m.insert(
            "phase_annotations".into(),
            JsonValue::Array(phase.annotations.iter().map(annotation_to_json).collect()),
        );
    }
    JsonValue::Object(m.into())
}

fn phase_schedule_to_json(s: &PhaseSchedule) -> JsonValue {
    match s {
        PhaseSchedule::Operant(e) => expr_to_json(e),
        PhaseSchedule::Respondent(r) => respondent_to_json(r),
        PhaseSchedule::PhaseRef(PhaseRef { target_label }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("PhaseRef".into()));
            m.insert("ref".into(), JsonValue::String(target_label.clone()));
            JsonValue::Object(m.into())
        }
        PhaseSchedule::None => JsonValue::Null,
    }
}

fn criterion_to_json(c: &Criterion) -> JsonValue {
    let mut m = BTreeMap::new();
    match c {
        Criterion::FixedSessions(FixedSessions { count }) => {
            m.insert("type".into(), JsonValue::String("FixedSessions".into()));
            m.insert("count".into(), JsonValue::Int(*count));
        }
        Criterion::Stability(Stability {
            method,
            window_sessions,
            max_change_pct,
            min_sessions,
            measure,
        }) => {
            m.insert("type".into(), JsonValue::String("Stability".into()));
            m.insert("method".into(), JsonValue::String(method.clone()));
            if let Some(v) = min_sessions {
                m.insert("min_sessions".into(), JsonValue::Int(*v));
            }
            if let Some(v) = window_sessions {
                m.insert("window_sessions".into(), JsonValue::Int(*v));
            }
            if let Some(v) = max_change_pct {
                m.insert("max_change_pct".into(), JsonValue::Float(*v));
            }
            if let Some(v) = measure {
                m.insert("measure".into(), JsonValue::String(v.clone()));
            }
        }
        Criterion::ExperimenterJudgment(ExperimenterJudgment) => {
            m.insert("type".into(), JsonValue::String("ExperimenterJudgment".into()));
        }
        Criterion::CumulativeReinforcements(CumulativeReinforcements { count }) => {
            m.insert(
                "type".into(),
                JsonValue::String("CumulativeReinforcements".into()),
            );
            m.insert("count".into(), JsonValue::Int(*count));
        }
        Criterion::PerformanceCriterion(PerformanceCriterion {
            measure,
            threshold,
            window_sessions,
            threshold_unit: _,
            comparator,
        }) => {
            m.insert("type".into(), JsonValue::String("PerformanceCriterion".into()));
            m.insert("measure".into(), JsonValue::String(measure.clone()));
            m.insert("threshold".into(), JsonValue::Float(*threshold));
            if let Some(op) = comparator {
                m.insert("op".into(), JsonValue::String(op.clone()));
            }
            if let Some(v) = window_sessions {
                m.insert("window_sessions".into(), JsonValue::Int(*v));
            }
        }
    }
    JsonValue::Object(m.into())
}

fn param_decl_to_json(p: &ParamDecl) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("ParamDecl".into()));
    m.insert("name".into(), JsonValue::String(p.name.clone()));
    m.insert("value".into(), JsonValue::Float(p.value));
    if let Some(u) = &p.time_unit {
        m.insert("time_unit".into(), JsonValue::String(u.clone()));
    }
    JsonValue::Object(m.into())
}

fn binding_to_json(b: &Binding) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("Binding".into()));
    m.insert("name".into(), JsonValue::String(b.name.clone()));
    m.insert("value".into(), expr_to_json(&b.value));
    JsonValue::Object(m.into())
}

/// Serialize a ScheduleExpr to its JSON shape.
pub fn expr_to_json(expr: &ScheduleExpr) -> JsonValue {
    let calls = Trampoline::default();
    calls.run(node_to_json(&calls, expr))
}

/// Serialize a schedule inside another one.
async fn inner_to_json(calls: &Trampoline, expr: &ScheduleExpr) -> JsonValue {
    let (of_inner, expr) = (calls.clone(), expr.clone());
    let call: Call<JsonValue> = Box::pin(async move { node_to_json(&of_inner, &expr).await });
    calls.enter(call).await
}

async fn node_to_json(calls: &Trampoline, expr: &ScheduleExpr) -> JsonValue {
    match expr {
        ScheduleExpr::Atomic(a) => atomic_to_json(a),
        ScheduleExpr::Special(s) => special_to_json(s),
        ScheduleExpr::Compound(c) => compound_to_json(calls, c).await,
        ScheduleExpr::Modifier(m) => modifier_to_json(calls, m).await,
        ScheduleExpr::LimitedHold(lh) => limited_hold_to_json(calls, lh).await,
        ScheduleExpr::SecondOrder(so) => second_order_to_json(so),
        ScheduleExpr::IdentifierRef(r) => identifier_ref_to_json(r),
        ScheduleExpr::AversiveSchedule(av) => aversive_to_json(av),
        ScheduleExpr::TimeoutWrapped(tw) => timeout_wrapped_to_json(calls, tw).await,
        ScheduleExpr::ResponseCostWrapped(rw) => response_cost_wrapped_to_json(calls, rw).await,
        ScheduleExpr::TrialBased(tb) => trial_based_to_json(calls, tb).await,
        ScheduleExpr::AdjustingSchedule(adj) => adjusting_to_json(adj),
        ScheduleExpr::InterlockingSchedule(il) => interlocking_to_json(il),
        ScheduleExpr::ExtensionCall(call) => extension_call_to_json(calls, call).await,
        ScheduleExpr::Respondent(r) => respondent_to_json(r),
        ScheduleExpr::RespondentExtension(rx) => respondent_extension_to_json(rx),
        ScheduleExpr::Annotated(boxed) => annotated_schedule_to_json(calls, boxed).await,
    }
}

fn atomic_to_json(a: &Atomic) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("Atomic".into()));
    m.insert(
        "dist".into(),
        JsonValue::String(a.schedule_type.distribution.code().to_string()),
    );
    m.insert(
        "domain".into(),
        JsonValue::String(a.schedule_type.domain.code().to_string()),
    );
    m.insert("value".into(), JsonValue::Float(a.value));
    if let Some(u) = &a.time_unit {
        m.insert("time_unit".into(), JsonValue::String(u.clone()));
    }
    JsonValue::Object(m.into())
}

fn special_to_json(s: &Special) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("Special".into()));
    m.insert("kind".into(), JsonValue::String(s.kind.as_str().into()));
    JsonValue::Object(m.into())
}

async fn compound_to_json(calls: &Trampoline, c: &Compound) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("Compound".into()));
    m.insert(
        "combinator".into(),
        JsonValue::String(c.combinator.as_str().into()),
    );
    let mut components = Vec::with_capacity(c.components.len());
    for component in &c.components {
        components.push(inner_to_json(calls, component).await);
    }
    m.insert(
        "components".into(),
        JsonValue::Array(components.into()),
    );
    if let Some(params) = &c.params {
        let mut pm = BTreeMap::new();
        for (k, v) in params {
            pm.insert(k.clone(), combinator_param_to_json(v));
        }
        m.insert("params".into(), JsonValue::Object(pm.into()));
    }
    JsonValue::Object(m.into())
}

fn combinator_param_to_json(v: &CombinatorParamValue) -> JsonValue {
    match v {
        CombinatorParamValue::Scalar(cp) => compound_param_to_json(cp),
        CombinatorParamValue::Directional(DirectionalCOD { base, directional }) => {
            let mut m = BTreeMap::new();
            if let Some(b) = base {
                m.insert("base".into(), compound_param_to_json(b));
            }
            m.insert(
                "directional".into(),
                JsonValue::Array(directional.iter().map(directional_entry_to_json).collect()),
            );
            JsonValue::Object(m.into())
        }
        CombinatorParamValue::Punish(PunishParam { payload }) => payload.clone(),
        CombinatorParamValue::Raw(v) => v.clone(),
    }
}

fn compound_param_to_json(p: &CompoundParam) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("value".into(), JsonValue::Float(p.value));
    if let Some(u) = &p.time_unit {
        m.insert("time_unit".into(), JsonValue::String(u.clone()));
    }
    JsonValue::Object(m.into())
}

fn directional_entry_to_json(e: &DirectionalEntry) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("from".into(), dir_ref_to_json(&e.from_ref));
    m.insert("to".into(), dir_ref_to_json(&e.to_ref));
    m.insert("value".into(), JsonValue::Float(e.value));
    if let Some(u) = &e.time_unit {
        m.insert("time_unit".into(), JsonValue::String(u.clone()));
    }
    JsonValue::Object(m.into())
}

fn dir_ref_to_json(d: &DirRef) -> JsonValue {
    match d {
        DirRef::Index(i) => JsonValue::Int(*i),
        DirRef::Name(s) => JsonValue::String(s.clone()),
    }
}

async fn modifier_to_json(calls: &Trampoline, m: &Modifier) -> JsonValue {
    let mut map = BTreeMap::new();
    map.insert("type".into(), JsonValue::String("Modifier".into()));
    map.insert(
        "modifier".into(),
        JsonValue::String(m.kind.as_str().into()),
    );
    if let Some(v) = m.value {
        map.insert("value".into(), JsonValue::Float(v));
    }
    if let Some(u) = &m.time_unit {
        map.insert("time_unit".into(), JsonValue::String(u.clone()));
    }
    if let Some(inner) = &m.inner {
        map.insert("inner".into(), inner_to_json(calls, inner).await);
    }
    if let Some(s) = &m.pr_step {
        map.insert("pr_step".into(), JsonValue::String(s.clone()));
    }
    if let Some(v) = m.pr_start {
        map.insert("pr_start".into(), JsonValue::Float(v));
    }
    if let Some(v) = m.pr_increment {
        map.insert("pr_increment".into(), JsonValue::Float(v));
    }
    if let Some(v) = m.pr_ratio {
        map.insert("pr_ratio".into(), JsonValue::Float(v));
    }
    if let Some(s) = &m.pctl_target {
        map.insert("pctl_target".into(), JsonValue::String(s.clone()));
    }
    if let Some(v) = m.pctl_rank {
        map.insert("pctl_rank".into(), JsonValue::Int(v));
    }
    if let Some(v) = m.pctl_window {
        map.insert("pctl_window".into(), JsonValue::Int(v));
    }
    if let Some(s) = &m.pctl_dir {
        map.insert("pctl_dir".into(), JsonValue::String(s.clone()));
    }
    if let Some(v) = m.length {
        map.insert("length".into(), JsonValue::Int(v));
    }
    JsonValue::Object(map.into())
}

async fn limited_hold_to_json(calls: &Trampoline, lh: &LimitedHold) -> JsonValue {
    // Flatten onto leaf when the inner is a leaf per schema/operant/ast.schema.json.
    let inner_ref = lh.inner.as_ref();
    let is_leaf = matches!(
        inner_ref,
        ScheduleExpr::Atomic(_)
            | ScheduleExpr::Special(_)
            | ScheduleExpr::Modifier(_)
            | ScheduleExpr::SecondOrder(_)
            | ScheduleExpr::AdjustingSchedule(_)
            | ScheduleExpr::InterlockingSchedule(_)
            | ScheduleExpr::AversiveSchedule(_)
            | ScheduleExpr::TrialBased(_)
    );
    let mut inner_json = inner_to_json(calls, inner_ref).await;
    if is_leaf {
        if let JsonValue::Object(map) = &mut inner_json {
            map.insert("limitedHold".into(), JsonValue::Float(lh.hold_duration));
            if let Some(u) = &lh.time_unit {
                map.insert("limitedHoldUnit".into(), JsonValue::String(u.clone()));
            }
        }
        return inner_json;
    }
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("LimitedHold".into()));
    m.insert("hold_duration".into(), JsonValue::Float(lh.hold_duration));
    m.insert("inner".into(), inner_json);
    if let Some(u) = &lh.time_unit {
        m.insert("time_unit".into(), JsonValue::String(u.clone()));
    }
    JsonValue::Object(m.into())
}

fn second_order_to_json(so: &SecondOrder) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("SecondOrder".into()));
    m.insert("overall".into(), second_order_slot_to_json(&so.overall));
    m.insert("unit".into(), second_order_slot_to_json(&so.unit));
    JsonValue::Object(m.into())
}

fn second_order_slot_to_json(slot: &crate::ast::SecondOrderSlot) -> JsonValue {
    match slot {
        crate::ast::SecondOrderSlot::Atomic(a) => atomic_to_json(a),
        crate::ast::SecondOrderSlot::Ref(name) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("IdentifierRef".into()));
            m.insert("name".into(), JsonValue::String(name.clone()));
            JsonValue::Object(m.into())
        }
    }
}

/// Add `imports` when there are any; a file without them has no field.
fn insert_imports(map: &mut BTreeMap<String, JsonValue>, imports: &[Import]) {
    if imports.is_empty() {
        return;
    }
    let list = imports.iter().map(|i| {
        let mut m = BTreeMap::new();
        m.insert("type".into(), JsonValue::String("Import".into()));
        m.insert("name".into(), JsonValue::String(i.name.clone()));
        if let Some(source) = &i.source {
            m.insert("source".into(), JsonValue::String(source.clone()));
        }
        JsonValue::Object(m.into())
    });
    map.insert("imports".into(), JsonValue::Array(list.collect()));
}

async fn extension_value_to_json(calls: &Trampoline, value: &ExtensionValue) -> JsonValue {
    match value {
        ExtensionValue::Plain(plain) => annotation_value_to_json(plain),
        ExtensionValue::Schedule(expr) => inner_to_json(calls, expr).await,
    }
}

async fn extension_call_to_json(calls: &Trampoline, call: &ExtensionCall) -> JsonValue {
    let mut args = Vec::with_capacity(call.args.len());
    for value in &call.args {
        args.push(extension_value_to_json(calls, value).await);
    }
    let mut params = BTreeMap::new();
    for (key, value) in &call.params {
        params.insert(key.clone(), extension_value_to_json(calls, value).await);
    }
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("ExtensionCall".into()));
    m.insert("module".into(), JsonValue::String(call.module.clone()));
    m.insert("name".into(), JsonValue::String(call.name.clone()));
    m.insert("args".into(), JsonValue::Array(args.into()));
    m.insert("params".into(), JsonValue::Object(params.into()));
    JsonValue::Object(m.into())
}

fn identifier_ref_to_json(r: &IdentifierRef) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("IdentifierRef".into()));
    m.insert("name".into(), JsonValue::String(r.name.clone()));
    JsonValue::Object(m.into())
}

fn aversive_to_json(av: &AversiveSchedule) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("AversiveSchedule".into()));
    m.insert("kind".into(), JsonValue::String(av.kind.as_str().into()));
    let mut pm = BTreeMap::new();
    for (k, v) in &av.params {
        let entry = match v {
            crate::ast::AversiveParam::Numeric(NumericPayload { value, time_unit }) => {
                let mut nm = BTreeMap::new();
                nm.insert("value".into(), JsonValue::Float(*value));
                if let Some(u) = time_unit {
                    nm.insert("time_unit".into(), JsonValue::String(u.clone()));
                }
                JsonValue::Object(nm.into())
            }
            crate::ast::AversiveParam::Str(s) => JsonValue::String(s.clone()),
        };
        pm.insert(k.clone(), entry);
    }
    m.insert("params".into(), JsonValue::Object(pm.into()));
    JsonValue::Object(m.into())
}

async fn timeout_wrapped_to_json(calls: &Trampoline, tw: &TimeoutWrapped) -> JsonValue {
    let mut inner = inner_to_json(calls, tw.inner.as_ref()).await;
    if let JsonValue::Object(map) = &mut inner {
        let Timeout { duration, duration_unit, reset_on_response } = &tw.timeout;
        let mut tm = BTreeMap::new();
        tm.insert("duration".into(), JsonValue::Float(*duration));
        if let Some(u) = duration_unit {
            tm.insert("durationUnit".into(), JsonValue::String(u.clone()));
        }
        tm.insert("resetOnResponse".into(), JsonValue::Bool(*reset_on_response));
        map.insert("timeout".into(), JsonValue::Object(tm.into()));
    }
    inner
}

async fn response_cost_wrapped_to_json(calls: &Trampoline, rw: &ResponseCostWrapped) -> JsonValue {
    let mut inner = inner_to_json(calls, rw.inner.as_ref()).await;
    if let JsonValue::Object(map) = &mut inner {
        let ResponseCost { amount, unit } = &rw.response_cost;
        let mut rcm = BTreeMap::new();
        rcm.insert("amount".into(), JsonValue::Float(*amount));
        rcm.insert("unit".into(), JsonValue::String(unit.clone()));
        map.insert("responseCost".into(), JsonValue::Object(rcm.into()));
    }
    inner
}

async fn trial_based_to_json(calls: &Trampoline, tb: &TrialBased) -> JsonValue {
    let mut m = BTreeMap::new();
    if tb.trial_type == "MTS" && tb.params.contains_key("samples") {
        m.insert("type".into(), JsonValue::String("MTS".into()));
        let mut pm = BTreeMap::new();
        for key in ["samples", "comparisons"] {
            if let Some(v) = tb.params.get(key) {
                pm.insert(key.into(), trial_param_to_json(calls, v).await);
            }
        }
        m.insert("params".into(), JsonValue::Object(pm.into()));
        return JsonValue::Object(m.into());
    }
    m.insert("type".into(), JsonValue::String("TrialBased".into()));
    m.insert("trial_type".into(), JsonValue::String(tb.trial_type.clone()));
    for (k, v) in &tb.params {
        m.insert(k.clone(), trial_param_to_json(calls, v).await);
    }
    JsonValue::Object(m.into())
}

async fn trial_param_to_json(calls: &Trampoline, p: &TrialParam) -> JsonValue {
    match p {
        TrialParam::Int(i) => JsonValue::Int(*i),
        TrialParam::Float(f) => JsonValue::Float(*f),
        TrialParam::Str(s) => JsonValue::String(s.clone()),
        TrialParam::Numeric(NumericPayload { value, time_unit }) => {
            let mut m = BTreeMap::new();
            m.insert("value".into(), JsonValue::Float(*value));
            if let Some(u) = time_unit {
                m.insert("time_unit".into(), JsonValue::String(u.clone()));
            }
            JsonValue::Object(m.into())
        }
        TrialParam::Schedule(s) => inner_to_json(calls, s).await,
        TrialParam::Json(j) => j.clone(),
    }
}

fn adjusting_to_json(a: &AdjustingSchedule) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("AdjustingSchedule".into()));
    m.insert("adj_target".into(), JsonValue::String(a.adj_target.clone()));
    m.insert("adj_start".into(), numeric_payload_to_json(&a.adj_start));
    m.insert("adj_step".into(), numeric_payload_to_json(&a.adj_step));
    m.insert(
        "adj_min".into(),
        a.adj_min
            .as_ref()
            .map_or(JsonValue::Null, numeric_payload_to_json),
    );
    m.insert(
        "adj_max".into(),
        a.adj_max
            .as_ref()
            .map_or(JsonValue::Null, numeric_payload_to_json),
    );
    JsonValue::Object(m.into())
}

fn interlocking_to_json(il: &InterlockingSchedule) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("InterlockingSchedule".into()));
    m.insert("interlock_R0".into(), JsonValue::Int(il.interlock_r0));
    m.insert("interlock_T".into(), numeric_payload_to_json(&il.interlock_t));
    JsonValue::Object(m.into())
}

fn numeric_payload_to_json(n: &NumericPayload) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("value".into(), JsonValue::Float(n.value));
    m.insert(
        "time_unit".into(),
        n.time_unit
            .as_ref()
            .map_or(JsonValue::Null, |u| JsonValue::String(u.clone())),
    );
    JsonValue::Object(m.into())
}

async fn annotated_schedule_to_json(calls: &Trampoline, a: &AnnotatedSchedule) -> JsonValue {
    let mut inner = inner_to_json(calls, &a.expr).await;
    let ann_list: Vec<JsonValue> = a.annotations.iter().map(annotation_to_json).collect();
    let is_leaf = matches!(
        &a.expr,
        ScheduleExpr::Atomic(_)
            | ScheduleExpr::Special(_)
            | ScheduleExpr::Modifier(_)
            | ScheduleExpr::SecondOrder(_)
            | ScheduleExpr::LimitedHold(_)
            | ScheduleExpr::Compound(_)
            | ScheduleExpr::AdjustingSchedule(_)
            | ScheduleExpr::InterlockingSchedule(_)
            | ScheduleExpr::AversiveSchedule(_)
            | ScheduleExpr::TrialBased(_)
            | ScheduleExpr::TimeoutWrapped(_)
            | ScheduleExpr::ResponseCostWrapped(_)
            | ScheduleExpr::ExtensionCall(_)
    );
    if is_leaf {
        if let JsonValue::Object(map) = &mut inner {
            let combined = match map.remove("annotations") {
                Some(JsonValue::Array(existing)) => {
                    let mut v = ann_list;
                    v.extend(existing);
                    v
                }
                _ => ann_list,
            };
            map.insert("annotations".into(), JsonValue::Array(combined.into()));
        }
        return inner;
    }
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("AnnotatedSchedule".into()));
    m.insert("expr".into(), inner);
    m.insert("annotations".into(), JsonValue::Array(ann_list.into()));
    JsonValue::Object(m.into())
}

fn annotation_to_json(a: &Annotation) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String("Annotation".into()));
    m.insert("keyword".into(), JsonValue::String(a.keyword.clone()));
    if let Some(pos) = &a.positional {
        m.insert("positional".into(), annotation_value_to_json(pos));
    }
    // Emit `params` (and the paper-layer alias `kwargs`) whenever kwargs
    // bag is set, even if empty. Fixtures like @probe_policy() expect
    // params: {} to be present.
    let pm = match &a.params {
        Some(params) => {
            let mut out = BTreeMap::new();
            for (k, v) in params {
                out.insert(k.clone(), annotation_value_to_json(v));
            }
            Some(out)
        }
        None => None,
    };
    if let Some(pm) = pm {
        m.insert("params".into(), JsonValue::Object(pm.clone().into()));
        m.insert("kwargs".into(), JsonValue::Object(pm.into()));
    }
    if let Some(label) = &a.label {
        m.insert("label".into(), JsonValue::String(label.clone()));
    }
    JsonValue::Object(m.into())
}

fn annotation_value_to_json(v: &AnnotationValue) -> JsonValue {
    match v {
        AnnotationValue::Str(s) => JsonValue::String(s.clone()),
        AnnotationValue::Int(i) => JsonValue::Int(*i),
        AnnotationValue::Float(f) => JsonValue::Float(*f),
        AnnotationValue::Json(j) => j.clone(),
    }
}

fn respondent_to_json(r: &RespondentExpr) -> JsonValue {
    match r {
        RespondentExpr::PairForwardDelay(PairForwardDelay { cs, us, isi, cs_duration }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("PairForwardDelay".into()));
            m.insert("cs".into(), cs_arg_to_json(cs));
            m.insert("us".into(), JsonValue::String(us.clone()));
            m.insert("isi".into(), duration_to_json(isi));
            m.insert("cs_duration".into(), duration_to_json(cs_duration));
            JsonValue::Object(m.into())
        }
        RespondentExpr::PairForwardTrace(PairForwardTrace {
            cs,
            us,
            cs_duration,
            trace_interval,
        }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("PairForwardTrace".into()));
            m.insert("cs".into(), cs_arg_to_json(cs));
            m.insert("us".into(), JsonValue::String(us.clone()));
            m.insert("trace_interval".into(), duration_to_json(trace_interval));
            if cs_duration.value != 0.0 {
                m.insert("cs_duration".into(), duration_to_json(cs_duration));
            }
            JsonValue::Object(m.into())
        }
        RespondentExpr::PairSimultaneous(PairSimultaneous { cs, us, duration: _ }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("PairSimultaneous".into()));
            m.insert("cs".into(), cs_arg_to_json(cs));
            m.insert("us".into(), JsonValue::String(us.clone()));
            JsonValue::Object(m.into())
        }
        RespondentExpr::PairBackward(PairBackward { cs, us, cs_duration: _, backward_interval }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("PairBackward".into()));
            m.insert("us".into(), JsonValue::String(us.clone()));
            m.insert("cs".into(), cs_arg_to_json(cs));
            m.insert("isi".into(), duration_to_json(backward_interval));
            JsonValue::Object(m.into())
        }
        RespondentExpr::Extinction(Extinction { cs, trials, iti }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("Extinction".into()));
            m.insert("cs".into(), JsonValue::String(cs.clone()));
            if let Some(t) = trials {
                m.insert("trials".into(), JsonValue::Int(*t));
            }
            if let Some(i) = iti {
                m.insert("iti".into(), duration_to_json(i));
            }
            JsonValue::Object(m.into())
        }
        RespondentExpr::CsOnly(CsOnly { cs, cs_duration, trials }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("CSOnly".into()));
            m.insert("cs".into(), JsonValue::String(cs.clone()));
            if cs_duration.value != 0.0 {
                m.insert("cs_duration".into(), duration_to_json(cs_duration));
            }
            if let Some(t) = trials {
                m.insert("trials".into(), JsonValue::Int(*t));
            }
            JsonValue::Object(m.into())
        }
        RespondentExpr::UsOnly(UsOnly { us, trials }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("USOnly".into()));
            m.insert("us".into(), JsonValue::String(us.clone()));
            if let Some(t) = trials {
                m.insert("trials".into(), JsonValue::Int(*t));
            }
            JsonValue::Object(m.into())
        }
        RespondentExpr::Contingency(Contingency { cs, us, p_us_given_cs, p_us_no_cs }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("Contingency".into()));
            if !cs.is_empty() {
                m.insert("cs".into(), JsonValue::String(cs.clone()));
            }
            if !us.is_empty() {
                m.insert("us".into(), JsonValue::String(us.clone()));
            }
            m.insert("p_us_given_cs".into(), JsonValue::Float(*p_us_given_cs));
            m.insert("p_us_given_no_cs".into(), JsonValue::Float(*p_us_no_cs));
            JsonValue::Object(m.into())
        }
        RespondentExpr::TrulyRandom(TrulyRandom { cs, us, p, .. }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("TrulyRandom".into()));
            m.insert("cs".into(), JsonValue::String(cs.clone()));
            m.insert("us".into(), JsonValue::String(us.clone()));
            if let Some(pv) = p {
                m.insert("p".into(), JsonValue::Float(*pv));
            }
            JsonValue::Object(m.into())
        }
        RespondentExpr::ExplicitlyUnpaired(ExplicitlyUnpaired { cs, us, min_separation }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("ExplicitlyUnpaired".into()));
            m.insert("cs".into(), JsonValue::String(cs.clone()));
            m.insert("us".into(), JsonValue::String(us.clone()));
            m.insert("min_separation".into(), duration_to_json(min_separation));
            JsonValue::Object(m.into())
        }
        RespondentExpr::Compound(RespondentCompound { stimuli, mode }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("Compound".into()));
            m.insert(
                "cs_list".into(),
                JsonValue::Array(stimuli.iter().cloned().map(JsonValue::String).collect()),
            );
            m.insert("mode".into(), JsonValue::String(mode.clone()));
            JsonValue::Object(m.into())
        }
        RespondentExpr::Serial(RespondentSerial { stimuli, isis }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("Serial".into()));
            m.insert(
                "cs_list".into(),
                JsonValue::Array(stimuli.iter().cloned().map(JsonValue::String).collect()),
            );
            if let Some(first) = isis.first() {
                m.insert("isi".into(), duration_to_json(first));
            }
            JsonValue::Object(m.into())
        }
        RespondentExpr::Iti(RespondentIti { mode, mean, .. }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("ITI".into()));
            m.insert("distribution".into(), JsonValue::String(mode.clone()));
            if let Some(d) = mean {
                m.insert("mean".into(), duration_to_json(d));
            }
            JsonValue::Object(m.into())
        }
        RespondentExpr::Differential(RespondentDifferential {
            cs_plus,
            cs_minus,
            us,
            isi: _,
            cs_duration: _,
        }) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("Differential".into()));
            m.insert("cs_positive".into(), JsonValue::String(cs_plus.clone()));
            m.insert("cs_negative".into(), JsonValue::String(cs_minus.clone()));
            if !us.is_empty() {
                m.insert("us".into(), JsonValue::String(us.clone()));
            }
            JsonValue::Object(m.into())
        }
        RespondentExpr::Extension(ext) => respondent_extension_to_json(ext),
        RespondentExpr::Annotated(boxed) => {
            let AnnotatedRespondent { expr, annotations } = boxed.as_ref();
            let mut inner = respondent_to_json(expr);
            if let JsonValue::Object(map) = &mut inner {
                let ann_list: Vec<JsonValue> =
                    annotations.iter().map(annotation_to_json).collect();
                map.insert("annotations".into(), JsonValue::Array(ann_list.into()));
            }
            inner
        }
    }
}

fn respondent_extension_to_json(ext: &RespondentExtensionCall) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("type".into(), JsonValue::String(ext.identifier.clone()));
    for (k, v) in &ext.keyword {
        m.insert(k.clone(), v.clone());
    }
    if !ext.positional.is_empty() {
        m.insert("positional".into(), JsonValue::Array(ext.positional.clone().into()));
    }
    JsonValue::Object(m.into())
}

fn cs_arg_to_json(cs: &CsArg) -> JsonValue {
    match &cs.kind {
        CsArgKind::Ref(s) => JsonValue::String(s.clone()),
        CsArgKind::Compound(xs) => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("Compound".into()));
            m.insert(
                "cs_list".into(),
                JsonValue::Array(xs.iter().cloned().map(JsonValue::String).collect()),
            );
            JsonValue::Object(m.into())
        }
        CsArgKind::Serial { stimuli, isis } => {
            let mut m = BTreeMap::new();
            m.insert("type".into(), JsonValue::String("Serial".into()));
            m.insert(
                "cs_list".into(),
                JsonValue::Array(stimuli.iter().cloned().map(JsonValue::String).collect()),
            );
            if let Some(first) = isis.first() {
                m.insert("isi".into(), duration_to_json(first));
            }
            JsonValue::Object(m.into())
        }
    }
}

fn duration_to_json(d: &Duration) -> JsonValue {
    let mut m = BTreeMap::new();
    m.insert("value".into(), JsonValue::Float(d.value));
    m.insert("unit".into(), JsonValue::String(d.unit.clone()));
    JsonValue::Object(m.into())
}

// --- JSON emission (AST JsonValue → string) ---

pub fn json_to_string(v: &JsonValue) -> String {
    let mut out = String::new();
    emit(v, &mut out);
    out
}

/// What is left to write.
enum Rest<'a> {
    Value(&'a JsonValue),
    Items(std::slice::Iter<'a, JsonValue>),
    Entries(std::collections::btree_map::Iter<'a, String, JsonValue>),
}

fn emit(v: &JsonValue, out: &mut String) {
    let mut rest = vec![Rest::Value(v)];
    while let Some(next) = rest.pop() {
        match next {
            Rest::Value(JsonValue::Array(xs)) => {
                out.push('[');
                rest.push(Rest::Items(xs.iter()));
            }
            Rest::Value(JsonValue::Object(m)) => {
                out.push('{');
                rest.push(Rest::Entries(m.iter()));
            }
            Rest::Value(v) => emit_scalar(v, out),
            Rest::Items(mut items) => match items.next() {
                Some(item) => {
                    if !out.ends_with('[') {
                        out.push(',');
                    }
                    rest.push(Rest::Items(items));
                    rest.push(Rest::Value(item));
                }
                None => out.push(']'),
            },
            Rest::Entries(mut entries) => match entries.next() {
                Some((key, value)) => {
                    if !out.ends_with('{') {
                        out.push(',');
                    }
                    emit_string(key, out);
                    out.push(':');
                    rest.push(Rest::Entries(entries));
                    rest.push(Rest::Value(value));
                }
                None => out.push('}'),
            },
        }
    }
}

fn emit_scalar(v: &JsonValue, out: &mut String) {
    match v {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Int(i) => out.push_str(&i.to_string()),
        JsonValue::Float(f) => {
            if f.is_nan() || f.is_infinite() {
                out.push_str("null");
            } else if f.fract() == 0.0 && f.abs() < 1e16 {
                out.push_str(&format!("{:.1}", f));
            } else {
                out.push_str(&format!("{}", f));
            }
        }
        JsonValue::String(s) => emit_string(s, out),
        JsonValue::Array(_) | JsonValue::Object(_) => unreachable!("written by emit"),
    }
}

fn emit_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

impl Combinator {
    pub fn as_str(self) -> &'static str {
        match self {
            Combinator::Conc => "Conc",
            Combinator::Alt => "Alt",
            Combinator::Conj => "Conj",
            Combinator::Chain => "Chain",
            Combinator::Tand => "Tand",
            Combinator::Mult => "Mult",
            Combinator::Mix => "Mix",
            Combinator::Overlay => "Overlay",
            Combinator::Interpolate => "Interpolate",
            Combinator::Interp => "Interp",
        }
    }
}

impl ScheduleType {
    /// 2-char canonical name: `dist.code()` + `domain.code()`.
    pub fn canonical(&self) -> String {
        let mut s = String::with_capacity(2);
        s.push(self.distribution.code());
        s.push(self.domain.code());
        s
    }
}
