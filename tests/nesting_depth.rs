//! Deeply nested input is refused with a positioned error; it does not
//! exhaust the stack, also when the stack of the caller is small.

use contingency_dsl::parser::MAX_NESTING_DEPTH;
use contingency_dsl::{parse_top_level, DslErrorKind};

/// (name, opening of one level, innermost expression, closing of one level,
/// text before, text after, brackets that are open around the levels)
type Kind = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str, usize);

const KINDS: [Kind; 12] = [
    ("paren", "(", "FR5", ")", "", "", 0),
    ("compound", "Conc(FR1, ", "FR5", ")", "", "", 0),
    ("compound first", "Chain(", "FR5", ", FR1)", "", "", 0),
    ("punish", "Conc(FR1, FR1, PUNISH(1)=", "FR5", ")", "", "", 1),
    ("repeat", "Repeat(1, ", "FR5", ")", "", "", 0),
    ("limited hold", "(", "FR5", ") LH 5-s", "", "", 0),
    ("annotated", "(", "FR5", " @x(1))", "", "", 1),
    ("respondent", "Conc(Pair.Simultaneous(a, b), ", "Pair.Simultaneous(a, b)", ")", "", "", 1),
    ("annotation array", "[", "1", "]", "FR5 @x(a=", ")", 1),
    ("annotation object", "{a=", "1", "}", "FR5 @x(a=", ")", 1),
    ("binding", "Alt(FR1, ", "FR5", ")", "let a = ", "\na", 0),
    ("phase", "Conc(FR1, ", "FR5", ")", "phase A:\n  sessions = 1\n  ", "\n", 0),
];

fn nested(kind: &Kind, levels: usize) -> String {
    let (_, open, inner, close, before, after, _) = kind;
    format!("{before}{}{inner}{}{after}", open.repeat(levels), close.repeat(levels))
}

fn on_a_small_stack<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(work)
        .expect("start a thread")
        .join()
        .expect("the work passes")
}

#[test]
fn the_limit_is_the_one_of_the_python_parser() {
    assert_eq!(MAX_NESTING_DEPTH, 200);
}

#[test]
fn the_deepest_input_within_the_limit_parses_on_a_small_stack() {
    for kind in &KINDS {
        let source = nested(kind, MAX_NESTING_DEPTH - kind.6);
        // The tree is dropped here, on a stack of the default size.
        let parsed = on_a_small_stack(move || parse_top_level(&source));
        assert!(parsed.is_ok(), "{}: {:?}", kind.0, parsed.err());
    }
}

#[test]
fn deeper_input_is_a_parse_error() {
    on_a_small_stack(|| {
        for kind in &KINDS {
            for levels in [MAX_NESTING_DEPTH - kind.6 + 1, 2_000] {
                let error = parse_top_level(&nested(kind, levels)).expect_err(kind.0);
                assert_eq!(error.kind, DslErrorKind::Parse, "{}", kind.0);
                assert!(error.message.contains("limit of 200"), "{}: {error}", kind.0);
            }
        }
    });
}

#[test]
fn the_error_points_at_the_bracket_that_exceeds_the_limit() {
    let source = format!("let a = FR5\n{}a{}", "(".repeat(300), ")".repeat(300));
    let span = parse_top_level(&source).unwrap_err().span.expect("a position");
    assert_eq!((span.line, span.col), (2, MAX_NESTING_DEPTH + 1));
}

#[test]
fn unclosed_brackets_are_a_parse_error() {
    for n in [100, 100_000] {
        assert_eq!(parse_top_level(&"(".repeat(n)).unwrap_err().kind, DslErrorKind::Parse);
    }
}

#[test]
fn closed_brackets_do_not_add_up() {
    let source = format!("Conc({})", vec!["(FR5)"; 1_000].join(", "));
    assert!(parse_top_level(&source).is_ok());
}

#[test]
fn a_mistake_deep_inside_keeps_its_own_error() {
    let source = format!("{}FR0{}", "Conc(FR1, ".repeat(50), ")".repeat(50));
    let error = parse_top_level(&source).unwrap_err();
    assert_eq!(error.code(), Some("ATOMIC_NONPOSITIVE_VALUE"));
}
