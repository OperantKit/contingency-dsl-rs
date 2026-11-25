//! `contingency-dsl-rs check -` reads one input from standard input and
//! judges its syntax. Exit status: 0 when the syntax is accepted (an input
//! that is refused only with a `SemanticError` is accepted syntax), 1 on a
//! `ParseError` or `LexError`, 2 when nothing was judged (usage, or input
//! that cannot be read as UTF-8).

use std::io::Read;
use std::process::ExitCode;

use contingency_dsl::{parse_top_level, DslErrorKind};

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args != ["check", "-"] {
        eprintln!("usage: contingency-dsl-rs check -");
        return ExitCode::from(2);
    }
    let mut source = String::new();
    if let Err(e) = std::io::stdin().read_to_string(&mut source) {
        eprintln!("standard input: {e}");
        return ExitCode::from(2);
    }
    match parse_top_level(&source) {
        Err(e) if e.kind != DslErrorKind::Semantic => {
            eprintln!("{}: {e}", e.kind_str());
            ExitCode::FAILURE
        }
        _ => ExitCode::SUCCESS,
    }
}
