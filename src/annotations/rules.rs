//! Annotations that are checked by their arguments alone.
//!
//! Ported from `contingency_dsl/annotations/_rules.py`: a table of what each
//! annotation takes. The definitions are in contingency-dsl's
//! `schema/annotations/`.

use std::collections::BTreeMap;

use crate::annotations::util::{coerce_duration_unit, coerce_duration_value, repr_annotation_value};
use crate::ast::{Annotation, AnnotationValue};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Integer,
    Number,
    /// `5-min`, or a number in the unit of `@clock`.
    Time,
}
use Kind::{Integer, Number, Text, Time};

/// An argument: its name, what it accepts, and the lowest and highest number.
struct Arg {
    name: &'static str,
    kinds: &'static [Kind],
    required: bool,
    min: f64,
    /// `min` itself is not accepted.
    above: bool,
    max: f64,
    choices: &'static [&'static str],
    /// The code of a value that is not accepted, when it is not `<KEYWORD>_INVALID_<ARGUMENT>`.
    code: Option<&'static str>,
}

const fn arg(name: &'static str, kinds: &'static [Kind]) -> Arg {
    Arg { name, kinds, required: false, min: f64::NEG_INFINITY, above: false, max: f64::INFINITY, choices: &[], code: None }
}

impl Arg {
    const fn required(self) -> Self {
        Self { required: true, ..self }
    }
    const fn from(self, min: f64) -> Self {
        Self { min, ..self }
    }
    const fn above(self, min: f64) -> Self {
        Self { min, above: true, ..self }
    }
    const fn to(self, max: f64) -> Self {
        Self { max, ..self }
    }
    const fn one_of(self, choices: &'static [&'static str]) -> Self {
        Self { choices, ..self }
    }
    const fn code(self, code: &'static str) -> Self {
        Self { code: Some(code), ..self }
    }

    fn accepts(&self, value: &AnnotationValue) -> bool {
        let number = match value {
            AnnotationValue::Str(s) => {
                return self.kinds.contains(&Text)
                    && !s.is_empty()
                    && (self.choices.is_empty() || self.choices.contains(&s.as_str()));
            }
            AnnotationValue::Json(_) if self.kinds.contains(&Time) => {
                match (coerce_duration_value(value), coerce_duration_unit(value)) {
                    (Some(n), Some("ms" | "s" | "min")) => n,
                    _ => return false,
                }
            }
            AnnotationValue::Int(i) => *i as f64,
            AnnotationValue::Float(f) => *f,
            _ => return false,
        };
        let kind = self.kinds.iter().any(|k| match k {
            Number | Time => true,
            Integer => number.fract() == 0.0,
            Text => false,
        });
        kind && number <= self.max && if self.above { number > self.min } else { number >= self.min }
    }
}

/// What an annotation takes. The positional argument is called `value`.
struct Rule {
    keyword: &'static str,
    args: &'static [Arg],
    /// At most one in a program.
    once: bool,
    /// At least one argument.
    some: bool,
    /// An argument that needs `order="random"`.
    random: Option<&'static str>,
}

const fn rule(keyword: &'static str, args: &'static [Arg]) -> Rule {
    Rule { keyword, args, once: false, some: false, random: None }
}
const fn once(keyword: &'static str, args: &'static [Arg]) -> Rule {
    Rule { keyword, args, once: true, some: false, random: None }
}

const VALUE: Arg = arg("value", &[Text]).required();
const DAYS: &[Kind] = &[Number, Text];

const RULES: &[Rule] = &[
    once("sex", &[VALUE]),
    once("age", &[VALUE]),
    once("housing", &[VALUE, arg("light_dark", &[Text])]),
    once("body_weight", &[VALUE, arg("basis", &[Text]), arg("tolerance", &[Text])]),
    once("prefeeding", &[arg("amount", &[Text]).required(), arg("before", &[Time]).from(0.0)]),
    Rule {
        keyword: "pretraining",
        args: &[arg("magazine", DAYS).from(0.0), arg("lever", DAYS).from(0.0), arg("criterion", &[Text])],
        once: true,
        some: true,
        random: None,
    },
    rule("feeder", &[VALUE, arg("min_cycle", &[Time]).from(0.0), arg("position", &[Text]), arg("light", &[Text])]),
    rule("retracted", &[VALUE, arg("during", &[Text])]),
    rule("reinforcer", &[arg("clock_resume", &[Text]).one_of(&["delivery", "availability", "post_consumption"])]),
    rule("signal", &[VALUE, arg("level", &[Text]), arg("duration", &[Time]).above(0.0)]),
    rule("post_blackout", &[arg("duration", &[Time]).required().above(0.0)]),
    rule(
        "iti",
        &[
            arg("distribution", &[Text]).one_of(&["fixed", "uniform", "exponential"]),
            arg("mean", &[Time]).required().above(0.0).code("ITI_MEAN_NONPOSITIVE"),
            arg("jitter", &[Time]).from(0.0).code("ITI_JITTER_NEGATIVE"),
        ],
    ),
    rule("random_timer", &[arg("every", &[Time]).required().above(0.0), arg("p", &[Number]).required().above(0.0).to(1.0)]),
    Rule {
        keyword: "components",
        args: &[
            arg("duration", &[Time]).above(0.0),
            arg("order", &[Text]).one_of(&["fixed", "random"]),
            arg("max_in_a_row", &[Integer]).from(1.0),
            arg("per_session", &[Integer]).from(1.0),
            arg("at_end", &[Text]).one_of(&["finish", "cut"]),
            arg("unobtained", &[Text]).one_of(&["keep", "cancel"]),
        ],
        once: true,
        some: true,
        random: Some("max_in_a_row"),
    },
    rule("session_days", &[arg("value", &[Integer, Text]).required().from(1.0).to(7.0)]),
    rule("exposures", &[arg("value", &[Integer]).required().from(1.0)]),
    rule("counterbalance", &[VALUE]),
];

/// The diagnostics of the annotations that are in the table.
pub(crate) fn validate(annotations: &[Annotation]) -> Vec<String> {
    let mut diagnostics = Vec::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for ann in annotations {
        if let Some(rule) = RULES.iter().find(|r| r.keyword == ann.keyword) {
            check(ann, rule, &mut diagnostics);
            if rule.once {
                *counts.entry(rule.keyword).or_default() += 1;
            }
        }
    }
    for (keyword, _) in counts.iter().filter(|(_, count)| **count > 1) {
        diagnostics.push(format!(
            "{}_MULTIPLE: at most one @{keyword} is permitted per program",
            keyword.to_uppercase()
        ));
    }
    diagnostics
}

fn check(ann: &Annotation, rule: &Rule, diagnostics: &mut Vec<String>) {
    let (keyword, prefix) = (rule.keyword, rule.keyword.to_uppercase());
    let given = |arg: &Arg| match arg.name {
        "value" => ann.positional.as_ref(),
        name => ann.params.as_ref().and_then(|p| p.get(name)),
    };
    if rule.some && rule.args.iter().all(|a| given(a).is_none()) {
        diagnostics.push(format!("{prefix}_EMPTY: @{keyword} requires at least one argument"));
        return;
    }
    for arg in rule.args {
        let name = arg.name;
        match given(arg) {
            None if arg.required => diagnostics.push(format!(
                "{prefix}_MISSING_{}: @{keyword} requires its {name}",
                name.to_uppercase()
            )),
            Some(value) if !arg.accepts(value) => {
                let code = match arg.code {
                    Some(code) => code.to_string(),
                    None => format!("{prefix}_INVALID_{}", name.to_uppercase()),
                };
                diagnostics.push(format!(
                    "{code}: @{keyword} does not accept {} as its {name}",
                    repr_annotation_value(value)
                ));
            }
            _ => {}
        }
    }
    let param = |name: &str| ann.params.as_ref().and_then(|p| p.get(name));
    if let Some(name) = rule.random.filter(|name| param(name).is_some()) {
        if !matches!(param("order"), Some(AnnotationValue::Str(s)) if s == "random") {
            diagnostics.push(format!(
                "{prefix}_{}_WITHOUT_RANDOM: {name} requires order=\"random\"",
                name.to_uppercase()
            ));
        }
    }
}
