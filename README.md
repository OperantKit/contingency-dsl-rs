# contingency-dsl-rs

:jp: [日本語版 README](README.ja.md)

**The Rust implementation of contingency-dsl.**

It maps a [contingency-dsl](https://github.com/OperantKit/contingency-dsl) expression to a syntax tree and serializes the tree as JSON under a shared schema. [contingency-rs](https://github.com/OperantKit/contingency-rs) and `operant-rs` receive expressions through this crate.

```text
parse           : &str → Result<Program, DslError>
program_to_json : &Program → JSON
```

## Guarantees

| Property | Statement |
|---|---|
| **Conformance** | Trees, errors, and warnings are checked against the [conformance suite](https://github.com/OperantKit/contingency-dsl/tree/main/conformance) of contingency-dsl. The list of known mismatches is empty. |
| **Interoperability** | The JSON follows the same schema as that of [contingency-dsl-py](https://github.com/OperantKit/contingency-dsl-py). |
| **Location** | Lexical and syntax errors carry a line and a column. |
| **Early refusal** | `parse` refuses invalid values such as `FR 0`, and names that are not defined. |
| **Independence** | At run time the crate depends on no other crate. |

What is compared, and which tests are not read, is set out in [Conformance and coverage](docs/en/conformance.md).

## Interface

```rust
use contingency_dsl::{json_to_string, parse, program_to_json};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let program = parse("FR 5")?;
    println!("{}", json_to_string(&program_to_json(&program)));
    // {"bindings":[],"param_decls":[],"program_annotations":[],"schedule":{"dist":"F","domain":"R","type":"Atomic","value":5.0},"type":"Program"}

    println!("{}", parse("Conc(VI 30-s, VI 60-s").unwrap_err());
    // line 1, col 22: EXPECTED_RPAREN: expected RParen (compound closing paren), got Eof ''
    Ok(())
}
```

`parse_top_level` reads sequences of phases and papers.

```rust
use contingency_dsl::{parse_top_level, TopLevel};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let design = parse_top_level("phase Baseline:\n  sessions = 10\n  VI 60-s\n\nphase Extinction:\n  sessions = 5\n  EXT\n")?;
    assert!(matches!(design, TopLevel::PhaseSequence(_)));
    Ok(())
}
```

## Annotations

An annotation stays in the tree whatever its name. Checking its values is the work of an `AnnotationExtension`, and only registered extensions act. [Annotation extensions](docs/en/usage.md#annotation-extensions)

## Installation

Rust 1.84 or newer is required.

```toml
[dependencies]
contingency-dsl = { git = "https://github.com/OperantKit/contingency-dsl-rs" }
```

A command checks the syntax of a file or of standard input. It exits with 0 when the syntax is right and with 1 when it is not.

```bash
git clone https://github.com/OperantKit/contingency-dsl-rs
cd contingency-dsl-rs
echo 'Conc(VI 30-s, VI 60-s, COD=2-s)' | cargo run --quiet -- check -
```

## Scope

- Schedules are not executed.
- At most 200 brackets may be open at once, as in contingency-dsl-py. Deeper input is a `ParseError` with its position. In a debug build for WebAssembly the stack ends earlier.
- The length of a chain of `let` bindings is not limited. `expand_bindings` and `collect_warnings` nest as deep as the chain, and a chain of hundreds can exhaust the stack.
- Some input is treated more strictly than in contingency-dsl-py. [Differences](docs/en/conformance.md)

## Position

| Layer | Package |
|---|---|
| Specification | [contingency-dsl](https://github.com/OperantKit/contingency-dsl) |
| **Parsing expressions** | **contingency-dsl-rs**, [contingency-dsl-py](https://github.com/OperantKit/contingency-dsl-py) |
| Deciding reinforcement | [contingency-rs](https://github.com/OperantKit/contingency-rs) (its `dsl` feature includes this crate) |
| Running sessions | [experiment-core-rs](https://github.com/OperantKit/experiment-core-rs) |

## Verification

The conformance suite belongs to contingency-dsl. Clone it next to this repository and run `cargo test`. [Procedure](docs/en/conformance.md#running-the-tests)

## Documents

- [Phases, papers, annotations, and `import`](docs/en/usage.md)
- [Conformance and coverage](docs/en/conformance.md)

MIT License. [LICENSE](LICENSE)
