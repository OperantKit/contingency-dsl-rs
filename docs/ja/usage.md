# パーサの使い方

:gb: [English](../en/usage.md)

## プログラム・フェーズ・論文

```rust
use contingency_dsl::{parse_top_level, program_to_json, json_to_string, TopLevel};

match parse_top_level("let baseline = VI 60-s\nbaseline").unwrap() {
    TopLevel::Program(p) => println!("{}", json_to_string(&program_to_json(&p))),
    TopLevel::PhaseSequence(_) | TopLevel::Paper(_) => unreachable!(),
}
```

単一のスケジュールなら、`parse(..)` が `Program` を返す:

```rust
use contingency_dsl::{parse, program_to_json, json_to_string};

let program = parse("FR 5").unwrap();
println!("{}", json_to_string(&program_to_json(&program)));
```

字句解析だけを使うこともできる:

```rust
use contingency_dsl::lexer::tokenize;

let tokens = tokenize("FR 10").unwrap();
```

## アノテーション拡張

8 種のコア annotator (`stimulus`, `temporal`, `subjects`, `apparatus`,
`composed`, `context`, `design`, `measurement`) は `contingency_dsl::annotations` 配下に
同梱されている。contingency-dsl-py と同じ 8 種である:

```rust
use contingency_dsl::annotations::{StimulusExtension, MeasurementExtension};
use contingency_dsl::extensions::ExtensionRegistry;

let registry = ExtensionRegistry::build(vec![
    Box::new(StimulusExtension::default()),
    Box::new(MeasurementExtension::default()),
]).unwrap();
```

`AnnotationExtension` trait と `ExtensionRegistry` は
[`src/extensions.rs`](../../src/extensions.rs) に定義されている
(Kahn 法による `requires()` トポロジカルソート、キーワード
disjointness 検査)。サードパーティの crate は本 trait を実装して
ビルトインと並列に登録できる。

標準の注釈には、方法の節から始まる正式な名前もある。`@subjects.species("rat")` と `@species("rat")` は同じ `Annotation` になる。

## import

ファイルは `import Name from "source"` で始められる。そのモジュールのスケジュール `Name.Schedule(...)` は、引数を書かれたまま持つ `ScheduleExpr::ExtensionCall` になり、`@Name.keyword(...)` は注釈になる。パーサはモジュールの定義を必要とせず、出どころを読み込まない。
