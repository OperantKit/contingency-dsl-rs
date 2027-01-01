//! The type of an error, for inputs the conformance suite does not contain.
//! A value out of range, a repeated or missing argument, and a wrong time unit
//! are a `SemanticError`; text that does not follow the grammar is a
//! `ParseError`.

use contingency_dsl::parse_top_level;

const CASES: &[(&str, &str)] = &[
    ("MTS(comparisons=3, consequence=CRF, ITI=5s, LH=0s)", "SemanticError"),
    ("MTS(comparisons=3, consequence=CRF, ITI=5s, LH=-3s)", "SemanticError"),
    ("MTS(comparisons=3, consequence=CRF, ITI=5s, LH=3)", "SemanticError"),
    ("MTS(comparisons=3, consequence=CRF, ITI=5s, correction=maybe)", "SemanticError"),
    ("GoNoGo(responseWindow=-5s, consequence=CRF, ITI=10s)", "SemanticError"),
    ("Adj(delay, start=10s, step=1s, min=-5s)", "SemanticError"),
    ("Interlock(R0=250, T=-5s)", "SemanticError"),
    ("Lag(5s)", "SemanticError"),
    ("LH = -5s\nFR5", "SemanticError"),
    ("COD = -2s\nConc(FR5, FR6)", "SemanticError"),
    ("FR5(EXT)", "SemanticError"),
    ("FR5(CRF)", "SemanticError"),
    ("DRL5s MTS(comparisons=3, consequence=CRF, ITI=5s)", "SemanticError"),
    ("progressive A:\n  steps v = [1, 2]\n  sessions = 5\n  sessions = 6\n  FR {v}", "SemanticError"),
    ("FR -5", "ParseError"),
    ("Conc(FR5)", "ParseError"),
    ("Overlay(FR5)", "ParseError"),
    ("Interpolate(FR5, count=3)", "ParseError"),
    ("Lag(5, size=2)", "ParseError"),
    ("Adj(delay, start=10s, step=1s, size=3s)", "ParseError"),
    ("DiscrimAv()", "ParseError"),
    ("Pctl(IRT, 50, window=5.5)", "SemanticError"),
];

#[test]
fn each_input_gives_its_error_type() {
    for (source, kind) in CASES {
        let error = parse_top_level(source).expect_err(source);
        assert_eq!(error.kind_str(), *kind, "{source}\n{error}");
        assert!(error.span.is_some(), "{source}");
    }
}

#[test]
fn a_modifier_on_the_next_line_is_another_expression() {
    for next in ["DRL5s", "Lag5", "PR 5", "Pctl(IRT, 50)"] {
        let source = format!("let a = MTS(comparisons=3, consequence=CRF, ITI=5s)\n{next}");
        assert!(parse_top_level(&source).is_ok(), "{source}");
    }
}
