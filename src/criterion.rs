//! The `sessions` and `stable(...)` clauses, which phase, shaping and
//! progressive blocks share.

use crate::errors::{DslError, Result, SourceSpan};
use crate::experiment::{Criterion, ExperimenterJudgment, FixedSessions, Stability};
use crate::parser::Parser;
use crate::progressive::Steps;
use crate::tokens::{Token, TokenType};

/// The largest count held without loss.
const MAX_SESSIONS: f64 = 9_007_199_254_740_992.0;

/// The right-hand side of `sessions = ...` / `sessions >= ...`.
enum SessionCount {
    Literal(f64, SourceSpan),
    Placeholder(Token),
}

impl SessionCount {
    fn at_step(&self, steps: &Steps, index: usize) -> Result<i64> {
        let (value, span) = match self {
            SessionCount::Literal(value, span) => (*value, *span),
            SessionCount::Placeholder(tok) => (steps.value_of(tok, index)?, tok.span()),
        };
        if value < 1.0 || value.fract() != 0.0 {
            return Err(DslError::semantic(
                format!("SESSION_NONPOSITIVE: {value} is not a positive integer"),
                span,
            ));
        }
        Ok(value as i64)
    }
}

struct SessionSpec {
    exact: bool,
    count: SessionCount,
}

/// The clauses of one block, before the values of a step are put in.
#[derive(Default)]
pub(crate) struct CriterionClauses {
    sessions: Vec<(SourceSpan, SessionSpec)>,
    stability: Vec<(SourceSpan, Stability)>,
}

impl CriterionClauses {
    pub(crate) fn has_exact_count(&self) -> bool {
        self.sessions.iter().any(|(_, spec)| spec.exact)
    }

    /// The criterion of one step. A block without steps has one criterion, that
    /// of any step.
    pub(crate) fn at_step(&self, steps: &Steps, index: usize) -> Result<Criterion> {
        let sessions = at_most_one(&self.sessions, "DUPLICATE_SESSION_SPEC: 'sessions'")?;
        let stability = at_most_one(&self.stability, "DUPLICATE_STABILITY_SPEC: 'stable'")?;
        let count = match sessions {
            Some(spec) => Some(spec.count.at_step(steps, index)?),
            None => None,
        };
        Ok(match (stability, count) {
            (None, Some(count)) if self.has_exact_count() => {
                Criterion::FixedSessions(FixedSessions { count })
            }
            (Some(stability), min_sessions) => {
                Criterion::Stability(Stability { min_sessions, ..stability.clone() })
            }
            (None, Some(minimum)) => Criterion::Stability(Stability {
                method: String::new(),
                window_sessions: None,
                max_change_pct: None,
                min_sessions: Some(minimum),
                measure: None,
            }),
            (None, None) => Criterion::ExperimenterJudgment(ExperimenterJudgment),
        })
    }
}

fn at_most_one<'a, T>(clauses: &'a [(SourceSpan, T)], code: &str) -> Result<Option<&'a T>> {
    match clauses.get(1) {
        Some((span, _)) => {
            Err(DslError::semantic(format!("{code} is given more than once in one block"), *span))
        }
        None => Ok(clauses.first().map(|(_, clause)| clause)),
    }
}

impl Parser {
    /// Read a `sessions` or `stable(...)` clause into `clauses`. False when
    /// neither is here. `placeholder` is whether the count of `sessions` can
    /// be a steps variable.
    pub(crate) fn parse_criterion_clause(
        &mut self,
        clauses: &mut CriterionClauses,
        placeholder: bool,
    ) -> Result<bool> {
        let span = self.peek().span();
        if self.at(TokenType::Sessions) {
            clauses.sessions.push((span, self.parse_sessions(placeholder)?));
        } else if self.at(TokenType::Stable) {
            clauses.stability.push((span, self.parse_stable()?));
        } else {
            return Ok(false);
        }
        if clauses.has_exact_count() && !clauses.stability.is_empty() {
            return Err(DslError::parse(
                "'sessions = N' cannot be combined with 'stable(...)'; \
                 use 'sessions >= N' for a minimum",
                span,
            ));
        }
        Ok(true)
    }

    /// `sessions = N` / `sessions >= N`.
    fn parse_sessions(&mut self, placeholder: bool) -> Result<SessionSpec> {
        self.expect(TokenType::Sessions, "sessions")?;
        let exact = self.at(TokenType::Equals);
        if !exact && !self.at(TokenType::Gte) {
            let t = self.peek();
            return Err(DslError::parse(
                format!("expected '=' or '>=' after 'sessions', got {:?} '{}'", t.ty, t.value),
                t.span(),
            ));
        }
        self.advance();
        if placeholder && self.at(TokenType::Placeholder) {
            return Ok(SessionSpec { exact, count: SessionCount::Placeholder(self.advance()) });
        }
        let tok = self.expect(TokenType::Number, "sessions count")?;
        let value = tok.number()?;
        if value > MAX_SESSIONS {
            return Err(DslError::parse(format!("invalid sessions: {}", tok.value), tok.span()));
        }
        Ok(SessionSpec { exact, count: SessionCount::Literal(value, tok.span()) })
    }

    /// `stable(method[, window=N][, threshold=M%][, measure=name])`.
    fn parse_stable(&mut self) -> Result<Stability> {
        self.expect(TokenType::Stable, "stable")?;
        self.expect(TokenType::LParen, "( after stable")?;
        let method = self.expect(TokenType::Identifier, "stability method")?.value;
        let mut stability = Stability {
            method,
            window_sessions: None,
            max_change_pct: None,
            min_sessions: None,
            measure: None,
        };
        while self.at(TokenType::Comma) {
            self.advance();
            let key = self.expect(TokenType::Identifier, "stable kwarg")?;
            self.expect(TokenType::Equals, "=")?;
            match key.value.as_str() {
                "window" => {
                    let tok = self.expect(TokenType::Number, "window")?;
                    stability.window_sessions = Some(tok.value.parse().unwrap_or(0));
                }
                "threshold" => {
                    let tok = self.expect(TokenType::Number, "threshold")?;
                    if self.at(TokenType::Percent) {
                        self.advance();
                    }
                    stability.max_change_pct = Some(tok.number()?);
                }
                "measure" => {
                    let tok = self.expect(TokenType::Identifier, "measure value")?;
                    stability.measure = Some(tok.value);
                }
                _ => {
                    return Err(DslError::parse(
                        format!("unknown stable kwarg '{}'", key.value),
                        key.span(),
                    ))
                }
            }
        }
        self.expect(TokenType::RParen, ") on stable")?;
        Ok(stability)
    }
}
