//! Annotation extension modules ported from
//! `contingency_dsl/annotations/` in the Python reference implementation.
//!
//! Each submodule provides a typed dataclass-equivalent representation of
//! parsed annotations, a `XxxExtension` struct implementing
//! [`crate::extensions::AnnotationExtension`], and where the Python module
//! carried an analyzer/validator helper, the same helper re-ported.

pub mod apparatus;
pub mod composed;
pub mod context;
pub mod design;
pub mod measurement;
pub mod stimulus;
pub mod subjects;
pub mod temporal;

pub(crate) mod rules;
pub(crate) mod util;

pub use apparatus::ApparatusExtension;
pub use composed::ComposedExtension;
pub use context::ContextExtension;
pub use design::DesignExtension;
pub use measurement::MeasurementExtension;
pub use stimulus::StimulusExtension;
pub use subjects::SubjectsExtension;
pub use temporal::TemporalExtension;

/// The sections of a Method that classify the standard annotations. Each is
/// also the first part of a full name: `@subjects.species` is `@species`.
pub const CATEGORIES: &[&str] = &["subjects", "apparatus", "procedure", "measurement"];

/// The category of a standard annotation.
pub fn category_of(keyword: &str) -> Option<&'static str> {
    Some(match keyword {
        "species" | "strain" | "deprivation" | "history" | "n" | "sex" | "age" | "housing"
        | "body_weight" | "prefeeding" | "pretraining" => "subjects",
        "chamber" | "interface" | "hardware" | "hw" | "operandum" | "feeder" | "retracted" => {
            "apparatus"
        }
        "reinforcer" | "punisher" | "consequentStimulus" | "sd" | "brief" | "signal" | "clock" | "warmup" | "algorithm"
        | "post_blackout" | "iti" | "random_timer" | "components" | "context" | "session_days" | "exposures"
        | "counterbalance" => "procedure",
        "session_end" | "baseline" | "steady_state" | "dependent_measure" | "training_volume"
        | "microstructure" | "phase_end" | "logging" | "iri_window" | "warmup_exclude"
        | "session" | "probe_policy" => "measurement",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::AnnotationExtension;

    #[test]
    fn every_annotation_of_the_four_sections_has_a_category() {
        let extensions: [&dyn AnnotationExtension; 7] = [
            &ApparatusExtension,
            &ContextExtension,
            &DesignExtension,
            &MeasurementExtension,
            &StimulusExtension,
            &SubjectsExtension,
            &TemporalExtension,
        ];
        for keyword in extensions.iter().flat_map(|e| e.annotation_keywords()) {
            assert!(category_of(keyword).is_some_and(|c| CATEGORIES.contains(&c)), "{keyword}");
        }
    }
}
