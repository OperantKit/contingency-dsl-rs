# contingency-dsl-rs

:jp: [日本語版 README](README.ja.md)

Rust reference parser for [contingency-dsl](https://github.com/OperantKit/contingency-dsl):
text in, syntax tree out. It is the second reference parser, reading the
same grammar as the Python one
([contingency-dsl-py](https://github.com/OperantKit/contingency-dsl-py)). The
two count as the same language by passing the conformance cases of
contingency-dsl.

Zero external runtime dependencies. The eight core annotation extensions
are included.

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
])?;
```

The `AnnotationExtension` trait plus `ExtensionRegistry` (Kahn
topological sort over `requires()`, keyword-disjointness enforcement)
live in [`src/extensions.rs`](src/extensions.rs). Third-party crates can
implement the trait and compose alongside the built-ins.

A standard annotation also has a full name that begins with its section of the Method. `@subjects.species("rat")` and `@species("rat")` give the same `Annotation`.

## Imports

A file can begin with `import Name from "source"`. A schedule of that module, `Name.Schedule(...)`, becomes `ScheduleExpr::ExtensionCall` with its arguments as written, and `@Name.keyword(...)` an annotation. The parser needs no definition of the module and never loads the source.

## Conformance

The test suite reads the language-independent cases in
[contingency-dsl's `conformance/`](https://github.com/OperantKit/contingency-dsl/tree/main/conformance)
and checks seven channels. A case that does not match fails the tests:

- **shape** — fixtures with `expected` / `pre_expansion` produce the
  matching JSON shape (with both, `expected` is the tree after
  `expand_bindings` and, where needed, `simplify_algebra`)
- **warning** — fixtures with `warnings` emit each listed code via
  `collect_warnings()`
- **error** — fixtures with `error` / `expected_error` produce a
  `DslError` whose kind and code match, or a diagnostic with that code.
  The values of `@clock`, `@warmup`, `@algorithm`, `@deprivation` and `@n`
  are accepted by the parser and reported by the annotation validators;
  for these, the code comes from the validators
- **diagnostics** — annotation fixtures with `expected_diagnostics` parse,
  and the extension registry reports each listed code (four cases whose
  code neither this crate nor the Python validators report are listed in
  [`tests/conformance_annotations.rs`](tests/conformance_annotations.rs))
- **algebra** — fixtures with `lhs` / `rhs` / `relation`: both sides are
  simplified, and for `equivalent` the results are the same up to the order
  of the components of Conc / Alt / Conj (for `not_equivalent`, they differ)
- **t-tau** — fixtures under `representations/t-tau/` convert to the expected
  T-τ parameters or schedule, keep their annotations, and are rejected with
  the expected error
- **outcome** — fixtures with a list of `errors` or an `expected_error`
  object are rejected with one of the listed errors (the parser stops at the
  first error, so the rest of a list is not compared), and fixtures with
  `expected_phase_count` / `expected_labels` / `expected_sessions_per_phase` /
  `expected_clone_annotations` / `expected_advance` expand to those phases

A case this crate does not match has to be named in `KNOWN_MISMATCHES` in
[`tests/conformance.rs`](tests/conformance.rs), which is empty. The tests also
fail when a listed case matches, and when a case is of a form no channel reads.

Not read:

- `equivalence/` (programs compared by running them)
- `resolved` (the tree after limited-hold propagation)

Exercised fixture categories:

- **Operant core** — atomic, special (EXT/CRF), second-order, compound
  (all combinators; positional args, scalar kwargs COD/FRCO/BO,
  PUNISH in all three forms, directional COD, Overlay target,
  Interpolate count/onset), DR / PR / Pctl / Lag / Repeat modifiers,
  LimitedHold postfix, TO and ResponseCost postfix, let bindings,
  program-level parameter declarations
- **Aversive** — Sidman, DiscrimAv, Escape with canonical parameters
  and aliases
- **Stateful** — Adjusting, Interlocking, Percentile
- **Trial-based** — MTS, GoNoGo with defaults and correction-mode
- **Respondent Tier A** — Pair.{ForwardDelay, ForwardTrace,
  Simultaneous, Backward}, Extinction, CSOnly, USOnly, Contingency
  (all three signature forms), TrulyRandom (with optional p),
  ExplicitlyUnpaired, Compound (with mode), Serial, ITI, Differential
  (both full and short form)
- **Annotations** — `@keyword(...)` in program and schedule scope with
  positional strings, keyword arguments, numeric values with time-unit
  or percent suffix, list and object literals, negative numbers, and
  keyword aliases (punisher → reinforcer, hw → hardware, subject →
  subjects). Schedule-scoped routing for `trial_mix` and for
  `training` / `testing` on declaration-mode MTS
- **Experiment** — `phase <Label>:` blocks with FixedSessions,
  Stability (visual / cv / rate / iri / latency methods), and
  ExperimenterJudgment criteria; `shaping <Label>:` blocks with
  artful / percentile / staged methods (staged expands into one phase per
  stage), stable() and sessions criteria;
  `progressive <Label>:` blocks with `steps v = [...]` template
  expansion into N labelled phases (`<Label>_1`..`<Label>_N`), per-step
  session counts (`sessions = {v}`), and `interleave <Label>
  [no_trailing]`, which puts a clone of an earlier phase after each of
  them (with several `interleave` lines, `no_trailing` on the last one
  holds for all, as the language specification defines;
  contingency-dsl-py applies it line by line);
  `advance when manual | criterion(...) | all(...) | any(...)`, which every
  phase the block generates carries as `Phase::advance` (not written to JSON:
  the schema has no field for it);
  `experiment <Label>:` paper blocks (single-schedule or phase-
  sequence body, with per-experiment annotation overrides); `use
  <Label>` phase-reference resolution; digit-form phase and experiment
  labels
- **Experiment checks** — duplicate labels, undefined references, `steps` and
  placeholders, `sessions` and `stable`, and `advance when`. They give a
  `SemanticError` with the code of the language specification once the whole
  source is read, so a `ParseError` comes first; `shaping` and the schedules
  themselves are checked as they are read. `metric` takes the names of the
  specification and those contingency-dsl-py registers (`accuracy`,
  `avoidance_rate`, `iri`, `irt`, `latency`, `rate`, `reinforcers`,
  `sessions`). contingency-dsl-py gives a `ParseError` for most of these
  problems, and takes a `criterion(...)` without a comparison operator, a
  window unit or one of its arguments, which this crate rejects
- **Composed** — autoshape, omission, two-process-theory,
  conditioned-suppression, pit (phase-wrapped respondent / compound
  procedures)
- **Analyzer** — binding-expansion pass that substitutes `let`-bound
  IdentifierRef nodes with their values throughout the schedule tree,
  including inside `SecondOrder` overall and unit slots; and, on request,
  `simplify_algebra`, which applies the rewrite rules of the operant theory
  (identity and annihilator elements, flattening of nested compounds,
  `Repeat` expansion). Parsing never simplifies. Compounds with keyword
  arguments are not flattened or collapsed, and a CRF link of a Chain is
  kept (a CRF link costs one response, so `Chain` has no identity element).
  contingency-dsl-py's `analyze` also rewrites compounds with keyword
  arguments, so the two can differ there
- **Representations** — `to_ttau` converts an atomic Interval / Time
  schedule to the T-τ parameters, and `from_ttau` back (with a limited hold
  when τ < T); both keep annotations. `approximate_ttau` turns a Ratio
  schedule into an approximation under a declared inter-response time, and
  takes no annotations. T and τ are in seconds: a schedule in `ms` or `min`
  is rejected, where contingency-dsl-py takes its number as it is. Values
  that are not finite, and Interval / Time schedules given to
  `approximate_ttau`, are rejected; contingency-dsl-py accepts these too

## Usage

```rust
use contingency_dsl::{parse_top_level, program_to_json, json_to_string, TopLevel};

match parse_top_level("let baseline = VI60s\nbaseline").unwrap() {
    TopLevel::Program(p) => println!("{}", json_to_string(&program_to_json(&p))),
    TopLevel::PhaseSequence(_) | TopLevel::Paper(_) => unreachable!(),
}
```

For single-schedule inputs the legacy `parse(..)` → `Program` API is
still available:

```rust
use contingency_dsl::{parse, program_to_json, json_to_string};

let program = parse("FR5").unwrap();
println!("{}", json_to_string(&program_to_json(&program)));
```

Lexer-only use is still available:

```rust
use contingency_dsl::lexer::tokenize;

let tokens = tokenize("FR 10").unwrap();
```

### Command line

`contingency-dsl-rs check -` reads one input from standard input and judges
its syntax. It exits with 0 when the syntax is accepted (an input refused only
with a `SemanticError` is accepted syntax), with 1 on a `ParseError` or
`LexError`, and with 2 when nothing was judged:

```bash
echo 'Conc(VI 30-s, VI 60-s, COD=2-s)' | cargo run --quiet -- check -
```

Annotation keywords are not checked against a registry here: an annotation
that no extension declares is accepted.

## Testing

The conformance tests read a clone of contingency-dsl placed next to this
repository:

```bash
git clone https://github.com/OperantKit/contingency-dsl
git clone https://github.com/OperantKit/contingency-dsl-rs
cd contingency-dsl-rs
cargo test
```

The conformance harness at [`tests/conformance.rs`](tests/conformance.rs)
fails on a case that does not match and prints a per-file pass rate. To see
the report:

```bash
cargo test --test conformance -- --nocapture
```
