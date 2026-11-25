//! The exit status of `contingency-dsl-rs check -`.

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(args: &[&str], stdin: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_contingency-dsl-rs"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the binary");
    // The binary may exit before reading (a usage error closes the pipe).
    let _ = child.stdin.take().expect("stdin").write_all(stdin);
    child.wait_with_output().expect("wait for the binary")
}

fn check(source: &str) -> (Option<i32>, String) {
    let done = run(&["check", "-"], source.as_bytes());
    (done.status.code(), String::from_utf8_lossy(&done.stderr).into_owned())
}

#[test]
fn syntax_that_parses_exits_0_and_prints_nothing() {
    for source in ["FR5", "Conc(VI 30-s, VI 60-s, COD=2-s)\n", "phase A:\n  sessions = 10\n  FR5"] {
        assert_eq!(check(source), (Some(0), String::new()), "{source:?}");
    }
}

#[test]
fn a_parse_error_exits_1_and_names_the_error() {
    let (status, stderr) = check("Conc(FR, VI)");
    assert_eq!(status, Some(1));
    assert!(stderr.contains("ParseError") && stderr.contains("EXPECTED_VALUE"), "{stderr}");
}

#[test]
fn a_lex_error_exits_1() {
    let (status, stderr) = check("FR5 $");
    assert_eq!(status, Some(1));
    assert!(stderr.contains("LexError"), "{stderr}");
}

/// Only the syntax is judged: a value the semantic checks refuse still reads.
#[test]
fn a_semantic_error_is_accepted_syntax() {
    assert_eq!(check("FR0"), (Some(0), String::new()));
}

#[test]
fn anything_but_check_dash_is_a_usage_error() {
    for args in [&[][..], &["check"], &["check", "file.dsl"], &["check", "-", "x"], &["parse", "-"]] {
        let done = run(args, b"FR5");
        assert_eq!(done.status.code(), Some(2), "{args:?}");
        assert!(String::from_utf8_lossy(&done.stderr).contains("usage"), "{args:?}");
    }
}

#[test]
fn bytes_that_are_not_utf8_are_not_judged() {
    assert_eq!(run(&["check", "-"], b"FR5 \xff").status.code(), Some(2));
}
