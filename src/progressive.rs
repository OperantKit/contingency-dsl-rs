//! Expansion of a `progressive` block: the values of one step, and the clones
//! `interleave` puts between the generated phases.

use crate::errors::{DslError, Result, SourceSpan};
use crate::experiment::Phase;
use crate::tokens::{Token, TokenType};

/// The `steps <name> = [...]` lists of one block. They are read in lockstep.
#[derive(Default)]
pub(crate) struct Steps {
    lists: Vec<(Token, Vec<f64>)>,
}

impl Steps {
    pub(crate) fn declare(&mut self, name: Token, values: Vec<f64>) -> Result<()> {
        if self.values(&name.value).is_some() {
            return Err(DslError::parse(
                format!("duplicate steps variable '{}'", name.value),
                name.span(),
            ));
        }
        self.lists.push((name, values));
        Ok(())
    }

    /// The number of steps, which is that of every list once [`Steps::check`]
    /// passed.
    pub(crate) fn len(&self) -> usize {
        self.lists.first().map_or(0, |(_, values)| values.len())
    }

    /// The block at `block` declares lists of one length, with a value or more.
    pub(crate) fn check(&self, block: &Token) -> Result<()> {
        if self.lists.is_empty() {
            return Err(empty_steps(&block.value, block.span()));
        }
        for (name, values) in &self.lists {
            if values.is_empty() {
                return Err(empty_steps(&name.value, name.span()));
            }
            if values.len() != self.len() {
                return Err(DslError::semantic(
                    format!(
                        "PROGRESSIVE_STEPS_LENGTH_MISMATCH: '{}' has {} values, not {}",
                        name.value,
                        values.len(),
                        self.len()
                    ),
                    name.span(),
                ));
            }
        }
        Ok(())
    }

    /// Every placeholder of the template, also of those inside string
    /// literals, names a list.
    pub(crate) fn check_placeholders(&self, template: &[Token]) -> Result<()> {
        for tok in template {
            let names = match tok.ty {
                TokenType::Placeholder => vec![tok.value.as_str()],
                TokenType::StringLiteral => placeholders_in(&tok.value),
                _ => Vec::new(),
            };
            if let Some(name) = names.into_iter().find(|name| self.values(name).is_none()) {
                return Err(undefined_variable(name, tok.span()));
            }
        }
        Ok(())
    }

    /// The value of the placeholder `tok` at step `index`.
    pub(crate) fn value_of(&self, tok: &Token, index: usize) -> Result<f64> {
        self.values(&tok.value)
            .and_then(|values| values.get(index).copied())
            .ok_or_else(|| undefined_variable(&tok.value, tok.span()))
    }

    /// The template tokens with the values of step `index` in place of the
    /// placeholders, also of those inside string literals. A placeholder
    /// without a value becomes 1, so that the syntax of a template whose
    /// placeholders are wrong can be read.
    pub(crate) fn substitute(&self, template: &[Token], index: usize) -> Vec<Token> {
        template
            .iter()
            .map(|tok| match tok.ty {
                TokenType::Placeholder => {
                    let value = self.value_of(tok, index).unwrap_or(1.0);
                    Token::new(TokenType::Number, text_of(value), tok.line, tok.col)
                }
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
                Some(v) => text.replace(&format!("{{{}}}", name.value), &text_of(*v)),
                None => text,
            }
        })
    }

    fn values(&self, name: &str) -> Option<&[f64]> {
        let (_, values) = self.lists.iter().find(|(n, _)| n.value == name)?;
        Some(values)
    }
}

fn empty_steps(name: &str, span: SourceSpan) -> DslError {
    DslError::semantic(format!("PROGRESSIVE_EMPTY_STEPS: '{name}' has no step values"), span)
}

fn undefined_variable(name: &str, span: SourceSpan) -> DslError {
    DslError::semantic(
        format!("PROGRESSIVE_UNDEFINED_VARIABLE: placeholder '{{{name}}}' has no steps declaration"),
        span,
    )
}

/// The names in `{name}` in a text. A name starts with a lower-case letter or
/// an underscore, as a steps variable does.
fn placeholders_in(text: &str) -> Vec<&str> {
    text.split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name)
        .filter(|name| {
            name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
        .collect()
}

/// A step value as it is written in the source: `2` rather than `2.0`.
fn text_of(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{}", value)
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
                advance: None,
                ..template.clone()
            })
            .collect();
        out.push(phase);
        out.extend(clones);
    }
    out
}
