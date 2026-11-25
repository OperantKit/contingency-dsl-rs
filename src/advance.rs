//! `advance when ...` of a `progressive` block.

use crate::errors::{DslError, Result};
use crate::experiment::{AdvanceCondition, AdvanceCriterion, Comparison, WindowUnit};
use crate::parser::Parser;
use crate::tokens::{Token, TokenType};

/// The names `metric` takes: those of the language specification and those
/// contingency-dsl-py registers.
const METRICS: &[&str] = &[
    "accuracy",
    "avoidance_rate",
    "iri",
    "irt",
    "latency",
    "rate",
    "reinforcers",
    "sessions",
];

/// The arguments of one `criterion(...)` call, as they are read.
#[derive(Default)]
struct Arguments {
    metric: Option<String>,
    threshold: Option<(Comparison, f64)>,
    window: Option<(i64, WindowUnit)>,
    consecutive: Option<i64>,
}

impl Parser {
    /// `advance when manual | criterion(...) | all(...) | any(...)`.
    pub(crate) fn parse_advance(&mut self) -> Result<AdvanceCondition> {
        self.expect(TokenType::Advance, "advance")?;
        self.expect(TokenType::When, "when after advance")?;
        let kind = self.expect(TokenType::Identifier, "advance condition")?;
        match kind.value.as_str() {
            "manual" => Ok(AdvanceCondition::Manual),
            "criterion" => Ok(AdvanceCondition::Criterion(self.parse_criterion_arguments(&kind)?)),
            "all" => Ok(AdvanceCondition::All(self.parse_criterion_list()?)),
            "any" => Ok(AdvanceCondition::Any(self.parse_criterion_list()?)),
            other => Err(DslError::parse(
                format!("'{other}' is not manual, criterion(...), all(...) or any(...)"),
                kind.span(),
            )),
        }
    }

    /// The arguments of all(...) / any(...), which are criterion calls only.
    fn parse_criterion_list(&mut self) -> Result<Vec<AdvanceCriterion>> {
        self.expect(TokenType::LParen, "( of a list of criteria")?;
        let mut criteria = vec![self.parse_criterion_call()?];
        while self.at(TokenType::Comma) {
            self.advance();
            criteria.push(self.parse_criterion_call()?);
        }
        self.expect(TokenType::RParen, ") of a list of criteria")?;
        Ok(criteria)
    }

    fn parse_criterion_call(&mut self) -> Result<AdvanceCriterion> {
        let name = self.expect(TokenType::Identifier, "criterion call")?;
        if name.value != "criterion" {
            return Err(DslError::parse(
                format!("expected a criterion call, got '{}'", name.value),
                name.span(),
            ));
        }
        self.parse_criterion_arguments(&name)
    }

    fn parse_criterion_arguments(&mut self, call: &Token) -> Result<AdvanceCriterion> {
        self.expect(TokenType::LParen, "( after criterion")?;
        let mut arguments = Arguments::default();
        self.parse_criterion_argument(&mut arguments)?;
        while self.at(TokenType::Comma) {
            self.advance();
            self.parse_criterion_argument(&mut arguments)?;
        }
        self.expect(TokenType::RParen, ") on criterion")?;
        match arguments {
            Arguments {
                metric: Some(metric),
                threshold: Some((comparison, threshold)),
                window: Some((window, window_unit)),
                consecutive,
            } => Ok(AdvanceCriterion {
                metric,
                comparison,
                threshold,
                window,
                window_unit,
                consecutive,
            }),
            _ => Err(DslError::parse(
                "criterion(...) needs metric, threshold and window",
                call.span(),
            )),
        }
    }

    fn parse_criterion_argument(&mut self, arguments: &mut Arguments) -> Result<()> {
        let key = self.expect(TokenType::Identifier, "criterion argument")?;
        self.expect(TokenType::Equals, "= after a criterion argument")?;
        match key.value.as_str() {
            "metric" => {
                let metric = self.parse_metric()?;
                set_once(&mut arguments.metric, metric, &key)
            }
            "threshold" => {
                let threshold = (self.parse_comparison()?, self.parse_threshold()?);
                set_once(&mut arguments.threshold, threshold, &key)
            }
            "window" => {
                let window = (self.parse_positive_integer(&key)?, self.parse_window_unit()?);
                set_once(&mut arguments.window, window, &key)
            }
            "consecutive" => {
                let consecutive = self.parse_positive_integer(&key)?;
                set_once(&mut arguments.consecutive, consecutive, &key)
            }
            other => Err(DslError::parse(
                format!("unknown criterion argument '{other}'"),
                key.span(),
            )),
        }
    }

    fn parse_metric(&mut self) -> Result<String> {
        let tok = self.expect(TokenType::StringLiteral, "metric name")?;
        if !METRICS.contains(&tok.value.as_str()) {
            self.note(DslError::semantic(
                format!("UNDEFINED_CRITERION_METRIC: '{}' is not one of {METRICS:?}", tok.value),
                tok.span(),
            ));
        }
        Ok(tok.value)
    }

    fn parse_comparison(&mut self) -> Result<Comparison> {
        let comparison = match self.peek().ty {
            TokenType::Gte => Comparison::Ge,
            TokenType::Lte => Comparison::Le,
            TokenType::Gt => Comparison::Gt,
            TokenType::Lt => Comparison::Lt,
            TokenType::Equals => Comparison::Eq,
            _ => {
                let t = self.peek();
                return Err(DslError::parse(
                    format!("expected '>=', '<=', '>', '<' or '=', got {:?} '{}'", t.ty, t.value),
                    t.span(),
                ));
            }
        };
        self.advance();
        Ok(comparison)
    }

    fn parse_threshold(&mut self) -> Result<f64> {
        self.expect(TokenType::Number, "threshold")?.number()
    }

    fn parse_positive_integer(&mut self, key: &Token) -> Result<i64> {
        let tok = self.expect(TokenType::Number, &key.value)?;
        match tok.value.parse::<i64>() {
            Ok(value) if value >= 1 => Ok(value),
            _ => Err(DslError::parse(
                format!("'{}' of '{}' is not a positive integer", tok.value, key.value),
                tok.span(),
            )),
        }
    }

    fn parse_window_unit(&mut self) -> Result<WindowUnit> {
        let tok = self.advance();
        match (tok.ty, tok.value.as_str()) {
            (TokenType::Sessions, _) => Ok(WindowUnit::Sessions),
            (TokenType::Identifier, "blocks") => Ok(WindowUnit::Blocks),
            (TokenType::Identifier, "trials") => Ok(WindowUnit::Trials),
            _ => Err(DslError::parse(
                format!("expected sessions, blocks or trials, got {:?} '{}'", tok.ty, tok.value),
                tok.span(),
            )),
        }
    }
}

fn set_once<T>(slot: &mut Option<T>, value: T, key: &Token) -> Result<()> {
    if slot.replace(value).is_some() {
        return Err(DslError::parse(
            format!("criterion argument '{}' is given more than once", key.value),
            key.span(),
        ));
    }
    Ok(())
}
