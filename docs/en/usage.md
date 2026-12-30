# Using the parser

:jp: [日本語版](../ja/usage.md)

## Programs, phases, and papers

```rust
use contingency_dsl::{parse_top_level, program_to_json, json_to_string, TopLevel};

match parse_top_level("let baseline = VI 60-s\nbaseline").unwrap() {
    TopLevel::Program(p) => println!("{}", json_to_string(&program_to_json(&p))),
    TopLevel::PhaseSequence(_) | TopLevel::Paper(_) => unreachable!(),
}
```

For a single schedule, `parse(..)` returns a `Program`:

```rust
use contingency_dsl::{parse, program_to_json, json_to_string};

let program = parse("FR 5").unwrap();
println!("{}", json_to_string(&program_to_json(&program)));
```

The lexer can be used by itself:

```rust
use contingency_dsl::lexer::tokenize;

let tokens = tokenize("FR 10").unwrap();
```

## Annotation extensions

Eight core annotation modules ship under `contingency_dsl::annotations`
— `stimulus`, `temporal`, `subjects`, `apparatus`, `composed`,
`context`, `design`, `measurement` — the same eight as in contingency-dsl-py:

```rust
use contingency_dsl::annotations::{StimulusExtension, MeasurementExtension};
use contingency_dsl::extensions::ExtensionRegistry;

let registry = ExtensionRegistry::build(vec![
    Box::new(StimulusExtension::default()),
    Box::new(MeasurementExtension::default()),
]).unwrap();
```

The `AnnotationExtension` trait plus `ExtensionRegistry` (Kahn
topological sort over `requires()`, keyword-disjointness enforcement)
live in [`src/extensions.rs`](../../src/extensions.rs). Third-party crates can
implement the trait and compose alongside the built-ins.

A standard annotation also has a full name that begins with its section of the Method. `@subjects.species("rat")` and `@species("rat")` give the same `Annotation`.

## Imports

A file can begin with `import Name from "source"`. A schedule of that module, `Name.Schedule(...)`, becomes `ScheduleExpr::ExtensionCall` with its arguments as written, and `@Name.keyword(...)` an annotation. The parser needs no definition of the module and never loads the source.
