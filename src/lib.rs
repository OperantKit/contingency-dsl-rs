//! Rust reference parser for contingency-dsl.
//!
//! See `../contingency-dsl/` for the language specification. The Python
//! reference implementation lives in `../contingency-dsl-py`.

mod advance;
pub mod algebra;
pub mod annotations;
pub mod ast;
mod criterion;
pub mod enums;
pub mod errors;
pub mod experiment;
pub mod extensions;
pub mod lexer;
pub mod nested;
pub mod parser;
mod progressive;
pub mod representations;
pub mod respondent_parser;
pub mod serializer;
pub mod tokens;
mod trampoline;

pub use algebra::simplify_algebra;
pub use annotations::{
    ApparatusExtension, ComposedExtension, ContextExtension, DesignExtension,
    MeasurementExtension, StimulusExtension, SubjectsExtension, TemporalExtension,
};
pub use errors::{DslError, DslErrorKind, Result, SourceSpan};
pub use extensions::{
    AnnotationExtension, CyclicDependencyError, ExtensionRegistry, KeywordConflictError,
    RegistryError,
};
pub use lexer::tokenize;
pub use parser::{collect_warnings, expand_bindings, parse, parse_top_level, TopLevel};
pub use representations::{
    approximate_ttau, from_ttau, to_ttau, IrtAssumption, TTauApprox, TTauError, TTauParams,
};
pub use serializer::{
    expr_to_json, json_to_string, paper_to_json, phase_sequence_to_json, program_to_json,
};
pub use tokens::{Token, TokenType};

/// Compiles and runs every `rust` code block in `README.md` as a doctest.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
pub struct ReadmeDoctests;

/// Compiles and runs every `rust` code block in `README.ja.md` as a doctest.
#[cfg(doctest)]
#[doc = include_str!("../README.ja.md")]
pub struct ReadmeJaDoctests;

/// Compiles and runs every `rust` code block in `docs/en/usage.md` as a doctest.
#[cfg(doctest)]
#[doc = include_str!("../docs/en/usage.md")]
pub struct UsageDoctests;

/// Compiles and runs every `rust` code block in `docs/ja/usage.md` as a doctest.
#[cfg(doctest)]
#[doc = include_str!("../docs/ja/usage.md")]
pub struct UsageJaDoctests;
