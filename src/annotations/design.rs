//! `design-ext` annotation extension: how the conditions of an experiment were run.
//!
//! Ported from `contingency_dsl/annotations/design/`. Contributes
//! `@session_days`, `@exposures`, `@counterbalance`.

use crate::annotations::rules;
use crate::ast::Annotation;
use crate::extensions::AnnotationExtension;

#[derive(Debug, Default, Clone, Copy)]
pub struct DesignExtension;

impl DesignExtension {
    pub const NAME: &'static str = "design-ext";
    pub const VERSION: &'static str = "0.1.0";
    pub const KEYWORDS: &'static [&'static str] = &["session_days", "exposures", "counterbalance"];
}

impl AnnotationExtension for DesignExtension {
    fn name(&self) -> &'static str {
        Self::NAME
    }
    fn version(&self) -> &'static str {
        Self::VERSION
    }
    fn annotation_keywords(&self) -> &'static [&'static str] {
        Self::KEYWORDS
    }
    fn validate(&self, annotations: &[Annotation]) -> Vec<String> {
        rules::validate(annotations)
    }
}
