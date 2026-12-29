//! `context-ext` annotation extension.
//!
//! Ported from `contingency_dsl/annotations/context/`. Contributes
//! `@context`, the environmental context a phase or schedule is run in.

use crate::ast::{Annotation, AnnotationValue};
use crate::extensions::AnnotationExtension;

#[derive(Debug, Default, Clone, Copy)]
pub struct ContextExtension;

impl ContextExtension {
    pub const NAME: &'static str = "context-ext";
    pub const VERSION: &'static str = "0.1.0";
    pub const KEYWORDS: &'static [&'static str] = &["context"];
}

impl AnnotationExtension for ContextExtension {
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
        annotations.iter().filter(|a| a.keyword == "context").flat_map(validate_context).collect()
    }
}

fn validate_context(ann: &Annotation) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if !matches!(&ann.positional, Some(AnnotationValue::Str(s)) if !s.is_empty()) {
        diagnostics.push("@context requires a string label".into());
    }
    let mut unknown = Vec::new();
    for (key, value) in ann.params.iter().flatten() {
        if key != "cues" {
            unknown.push(format!("'{key}'"));
        } else if !matches!(value, AnnotationValue::Str(_)) {
            diagnostics.push("@context 'cues' must be a string".into());
        }
    }
    if !unknown.is_empty() {
        diagnostics.push(format!("@context has unknown parameter(s): [{}]", unknown.join(", ")));
    }
    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diagnostics(text: &str) -> Vec<String> {
        ContextExtension.validate(&crate::parse(text).unwrap().program_annotations)
    }

    #[test]
    fn reads_a_label_and_cues() {
        assert!(diagnostics("@context(\"A\")\nVI60s").is_empty());
        assert!(diagnostics("@context(\"A\", cues=\"stripes\")\nVI60s").is_empty());
    }

    #[test]
    fn refuses_what_the_schema_does_not_have() {
        for (text, word) in [
            ("@context\nVI60s", "label"),
            ("@context(\"\")\nVI60s", "label"),
            ("@context(\"A\", cues=3)\nVI60s", "cues"),
            ("@context(\"A\", odor=\"mint\")\nVI60s", "odor"),
        ] {
            let found = diagnostics(text);
            assert!(found.len() == 1 && found[0].contains(word), "{text}: {found:?}");
        }
    }
}
