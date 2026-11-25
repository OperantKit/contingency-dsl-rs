//! Expansion of a `progressive` block: the values of one step, and the clones
//! `interleave` puts between the generated phases.

use crate::errors::{DslError, Result, SourceSpan};
use crate::experiment::{
    Criterion, ExperimenterJudgment, FixedSessions, Phase, Stability,
};
use crate::tokens::{Token, TokenType};

/// The `steps <name> = [...]` lists of one block. They are read in lockstep.
#[derive(Default)]
pub(crate) struct Steps {
    lists: Vec<(String, Vec<f64>)>,
}

impl Steps {
    pub(crate) fn declare(&mut self, name: String, values: Vec<f64>) {
        self.lists.push((name, values));
    }

    /// The number of steps, which is that of the first list.
    pub(crate) fn len(&self) -> usize {
        self.lists.first().map_or(0, |(_, values)| values.len())
    }

    /// The template tokens with the values of step `index` in place of the
    /// placeholders, also of those inside string literals.
    pub(crate) fn substitute(&self, template: &[Token], index: usize) -> Vec<Token> {
        template
            .iter()
            .map(|tok| match tok.ty {
                TokenType::Placeholder => match self.value(&tok.value, index) {
                    Some(v) => Token::new(TokenType::Number, text_of(v), tok.line, tok.col),
                    None => tok.clone(),
                },
                TokenType::StringLiteral => {
                    Token { value: self.substitute_text(&tok.value, index), ..tok.clone() }
                }
                _ => tok.clone(),
            })
            .collect()
    }

    fn substitute_text(&self, text: &str, index: usize) -> String {
        self.lists.iter().fold(text.to_string(), |text, (name, values)| {
            match values.get(index) {
                Some(v) => text.replace(&format!("{{{name}}}"), &text_of(*v)),
                None => text,
            }
        })
    }

    fn value(&self, name: &str, index: usize) -> Option<f64> {
        let (_, values) = self.lists.iter().find(|(n, _)| n == name)?;
        values.get(index).copied()
    }
}

/// A step value as it is written in the source: `2` rather than `2.0`.
fn text_of(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{}", value)
    }
}

/// The right-hand side of `sessions = ...` / `sessions >= ...`.
pub(crate) enum SessionCount {
    Literal(i64),
    Placeholder(Token),
}

impl SessionCount {
    fn at_step(&self, steps: &Steps, index: usize) -> Result<i64> {
        let tok = match self {
            SessionCount::Literal(n) => return Ok(*n),
            SessionCount::Placeholder(tok) => tok,
        };
        let span = SourceSpan::new(tok.line, tok.col);
        let Some((_, values)) = steps.lists.iter().find(|(name, _)| *name == tok.value) else {
            return Err(DslError::semantic(
                format!(
                    "PROGRESSIVE_UNDEFINED_VARIABLE: placeholder '{{{}}}' has no steps declaration",
                    tok.value
                ),
                span,
            ));
        };
        let Some(value) = values.get(index).copied() else {
            return Err(DslError::semantic(
                format!("PROGRESSIVE_STEPS_LENGTH_MISMATCH: '{}' is too short", tok.value),
                span,
            ));
        };
        if value < 1.0 || value.fract() != 0.0 {
            return Err(DslError::semantic(
                format!(
                    "SESSION_NONPOSITIVE: step {} of '{}' is {}, not a positive integer",
                    index + 1,
                    tok.value,
                    text_of(value)
                ),
                span,
            ));
        }
        Ok(value as i64)
    }
}

/// The criterion clauses of a block, before the values of a step are put in.
#[derive(Default)]
pub(crate) struct CriterionTemplate {
    main: Option<Main>,
    minimum: Option<SessionCount>,
}

enum Main {
    Exactly(SessionCount),
    Stable(Stability),
}

impl CriterionTemplate {
    pub(crate) fn exactly(&mut self, count: SessionCount) {
        self.main = Some(Main::Exactly(count));
    }

    pub(crate) fn at_least(&mut self, count: SessionCount) {
        self.minimum = Some(count);
    }

    pub(crate) fn stable(&mut self, stability: Stability) {
        self.main = Some(Main::Stable(stability));
    }

    pub(crate) fn at_step(&self, steps: &Steps, index: usize) -> Result<Criterion> {
        let min_sessions = match &self.minimum {
            Some(count) => Some(count.at_step(steps, index)?),
            None => None,
        };
        Ok(match &self.main {
            Some(Main::Exactly(count)) => {
                Criterion::FixedSessions(FixedSessions { count: count.at_step(steps, index)? })
            }
            Some(Main::Stable(stability)) => {
                Criterion::Stability(Stability { min_sessions, ..stability.clone() })
            }
            None if min_sessions.is_some() => Criterion::Stability(Stability {
                method: String::new(),
                window_sessions: None,
                max_change_pct: None,
                min_sessions,
                measure: None,
            }),
            None => Criterion::ExperimenterJudgment(ExperimenterJudgment),
        })
    }
}

/// One `interleave <target> [no_trailing]` line.
pub(crate) struct Interleave {
    pub(crate) target: Token,
    pub(crate) no_trailing: bool,
}

/// Put a clone of every template after each generated phase, in the order of
/// the `interleave` lines. With `trailing` false, none after the last phase.
pub(crate) fn intercalate(
    generated: Vec<Phase>,
    templates: &[Phase],
    trailing: bool,
) -> Vec<Phase> {
    let count = generated.len();
    let mut out = Vec::with_capacity(count * (1 + templates.len()));
    for (index, phase) in generated.into_iter().enumerate() {
        let with_gap = trailing || index + 1 < count;
        let clones: Vec<Phase> = templates
            .iter()
            .filter(|_| with_gap)
            .map(|template| Phase {
                label: format!("{}_after_{}", template.label, phase.label),
                ..template.clone()
            })
            .collect();
        out.push(phase);
        out.extend(clones);
    }
    out
}
