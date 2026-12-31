//! The depth of the input is bounded by memory, not by the call stack:
//! everything a caller does with a deep tree works on a small stack.

use contingency_dsl::algebra::simplify_algebra;
use contingency_dsl::nested::Nested;
use contingency_dsl::parser::{collect_warnings, expand_bindings, TopLevel};
use contingency_dsl::serializer::{json_to_string, program_to_json};
use contingency_dsl::{parse, parse_top_level, DslErrorKind};

const LEVELS: usize = 10_000;

/// (name, opening of one level, innermost expression, closing of one level,
/// text before, text after)
type Kind = (&'static str, &'static str, &'static str, &'static str, &'static str, &'static str);

const KINDS: [Kind; 12] = [
    ("paren", "(", "FR5", ")", "", ""),
    ("compound", "Conc(FR1, ", "FR5", ")", "", ""),
    ("compound first", "Chain(", "FR5", ", FR1)", "", ""),
    ("punish", "Conc(FR1, FR1, PUNISH(1)=", "FR5", ")", "", ""),
    ("repeat", "Repeat(1, ", "FR5", ")", "", ""),
    ("limited hold", "(", "FR5", ") LH 5-s", "", ""),
    ("annotated", "(", "FR5", " @x(1))", "", ""),
    ("respondent", "Conc(Pair.Simultaneous(a, b), ", "Pair.Simultaneous(a, b)", ")", "", ""),
    ("annotation array", "[", "1", "]", "FR5 @x(a=", ")"),
    ("annotation object", "{a=", "1", "}", "FR5 @x(a=", ")"),
    ("binding", "Alt(FR1, ", "FR5", ")", "let a = ", "\na"),
    ("phase", "Conc(FR1, ", "FR5", ")", "phase A:\n  sessions = 1\n  ", "\n"),
];

fn nested(kind: &Kind, levels: usize) -> String {
    let (_, open, inner, close, before, after) = kind;
    format!("{before}{}{inner}{}{after}", open.repeat(levels), close.repeat(levels))
}

fn on_a_small_stack(work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(work)
        .expect("start a thread")
        .join()
        .expect("the work passes")
}

#[test]
fn deep_input_is_read_copied_compared_and_dropped() {
    on_a_small_stack(|| {
        for kind in &KINDS {
            let parsed = parse_top_level(&nested(kind, LEVELS));
            let tree = parsed.unwrap_or_else(|e| panic!("{}: {e}", kind.0));
            let other = parse_top_level(&nested(kind, LEVELS - 1)).unwrap();
            assert!(tree == tree.clone(), "{}", kind.0);
            assert_eq!(tree == other, kind.0 == "paren", "{}", kind.0);
        }
    });
}

#[test]
fn deep_input_is_checked_expanded_simplified_and_written() {
    on_a_small_stack(|| {
        for kind in &KINDS {
            let TopLevel::Program(program) = parse_top_level(&nested(kind, LEVELS)).unwrap() else {
                continue;
            };
            collect_warnings(&program);
            expand_bindings(program.clone());
            simplify_algebra(program.clone());
            let json = json_to_string(&program_to_json(&program));
            assert!(kind.0 == "paren" || json.len() > LEVELS, "{}", kind.0);
            assert!(format!("{program:?}").len() > 200, "{}", kind.0);
        }
    });
}

#[test]
fn a_long_chain_of_bindings_is_expanded() {
    on_a_small_stack(|| {
        let mut source = String::from("let x0 = FR5\n");
        for i in 1..2_000 {
            source += &format!("let x{i} = Alt(FR1, x{})\n", i - 1);
        }
        let program = parse(&(source + "x1999")).unwrap();
        let json = json_to_string(&program_to_json(&expand_bindings(program)));
        assert_eq!(json.matches("\"Alt\"").count(), 1_999);
    });
}

#[test]
fn a_changed_copy_leaves_the_original_as_it_was() {
    let program = parse("Conc(FR5, FR5 LH 5-s, COD=2-s)").unwrap();
    let mut copy = program.clone();
    let contingency_dsl::ast::ProgramSchedule::Operant(
        contingency_dsl::ast::ScheduleExpr::Compound(c),
    ) = &mut copy.schedule
    else {
        panic!("a compound");
    };
    c.components.pop();
    assert_eq!(c.components.len(), 1);
    assert_eq!(program, parse("Conc(FR5, FR5 LH 5-s, COD=2-s)").unwrap());
    assert_ne!(program, copy);
}

#[test]
fn the_pretty_form_is_the_one_of_a_box() {
    // What `{:#?}` writes with `Box` in the place of `Nested`.
    #[derive(Debug)]
    #[allow(dead_code)]
    struct Boxed {
        inner: Box<Option<Box<(i32, &'static str)>>>,
    }
    #[derive(Debug)]
    #[allow(dead_code)]
    struct Held {
        inner: Nested<Option<Nested<(i32, &'static str)>>>,
    }
    let boxed = Boxed { inner: Box::new(Some(Box::new((1, "a\n\u{E000}")))) };
    let held = Held { inner: Nested::new(Some(Nested::new((1, "a\n\u{E000}")))) };
    assert_eq!(format!("{:#?}", (&held, 2)), format!("{:#?}", (&boxed, 2)).replace("Boxed", "Held"));
    assert_eq!(format!("{held:?}"), format!("{boxed:?}").replace("Boxed", "Held"));
}

#[test]
fn unclosed_brackets_are_a_parse_error() {
    for n in [100, 100_000] {
        assert_eq!(parse_top_level(&"(".repeat(n)).unwrap_err().kind, DslErrorKind::Parse);
    }
}

#[test]
fn a_mistake_deep_inside_keeps_its_own_error() {
    let source = format!("{}FR0{}", "Conc(FR1, ".repeat(5_000), ")".repeat(5_000));
    let error = parse_top_level(&source).unwrap_err();
    assert_eq!(error.code(), Some("ATOMIC_NONPOSITIVE_VALUE"));
}
