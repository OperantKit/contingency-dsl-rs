# contingency-dsl-rs

:gb: [English README](README.md)

**contingency-dsl の Rust 実装。**

[contingency-dsl](https://github.com/OperantKit/contingency-dsl) の式を構文木に写し、共通のスキーマに従う JSON として直列化する。[contingency-rs](https://github.com/OperantKit/contingency-rs) と `operant-rs` は、この crate を通じて式を受け取る。

```text
parse           : &str → Result<Program, DslError>
program_to_json : &Program → JSON
```

## 保証

| 性質 | 内容 |
|---|---|
| **適合性** | 構文木・エラー・警告を、contingency-dsl の[適合テスト](https://github.com/OperantKit/contingency-dsl/tree/main/conformance)と照合する。不一致の一覧は空である。 |
| **相互運用性** | JSON は [contingency-dsl-py](https://github.com/OperantKit/contingency-dsl-py) と同じスキーマに従う。 |
| **位置の特定** | 字句と構文のエラーは行と列を持つ。 |
| **早期の拒否** | `FR 0` のような無効な値と、未定義の名前は、`parse` がエラーとする。 |
| **独立性** | 実行時に、ほかの crate に依存しない。 |

照合の範囲と、読まないテストは[適合テストと対応範囲](docs/ja/conformance.md)に定める。

## インタフェース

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

フェーズの列と論文は `parse_top_level` が読む。

```rust
use contingency_dsl::{parse_top_level, TopLevel};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let design = parse_top_level("phase Baseline:\n  sessions = 10\n  VI 60-s\n\nphase Extinction:\n  sessions = 5\n  EXT\n")?;
    assert!(matches!(design, TopLevel::PhaseSequence(_)));
    Ok(())
}
```

## 注釈

注釈は、名前を問わず構文木に残す。値の検査は `AnnotationExtension` の実装が担い、登録した拡張だけが働く。[注釈の拡張](docs/ja/usage.md#アノテーション拡張)

## 導入

Rust 1.84 以上を要する。

```toml
[dependencies]
contingency-dsl = { git = "https://github.com/OperantKit/contingency-dsl-rs" }
```

コマンドは、標準入力かファイルの構文を検査する。構文が正しければ 0、誤りがあれば 1 で終わる。

```bash
git clone https://github.com/OperantKit/contingency-dsl-rs
cd contingency-dsl-rs
echo 'Conc(VI 30-s, VI 60-s, COD=2-s)' | cargo run --quiet -- check -
```

## 境界

- スケジュールを実行しない。
- 同時に開いてよい括弧は 200 個までである。contingency-dsl-py と同じ上限で、越えた入力は位置つきの `ParseError` となる。WebAssembly 向けの debug ビルドでは、それより手前でスタックが尽きる。
- `let` 束縛の連鎖の長さは制限しない。`expand_bindings` と `collect_warnings` は連鎖の長さだけ入れ子になり、数百の連鎖はスタックを使い果たしうる。
- 一部の入力を contingency-dsl-py より厳しく扱う。[違い](docs/ja/conformance.md)

## 位置

| 層 | パッケージ |
|---|---|
| 仕様 | [contingency-dsl](https://github.com/OperantKit/contingency-dsl) |
| **式の解析** | **contingency-dsl-rs**、[contingency-dsl-py](https://github.com/OperantKit/contingency-dsl-py) |
| 強化の判定 | [contingency-rs](https://github.com/OperantKit/contingency-rs) (`dsl` 機能がこの crate を含む) |
| セッションの進行 | [experiment-core-rs](https://github.com/OperantKit/experiment-core-rs) |

## 検証

適合テストは contingency-dsl が持つ。隣に clone して `cargo test` を実行する。[手順](docs/ja/conformance.md#テストの走らせ方)

## 文書

- [フェーズ・論文・注釈・`import`](docs/ja/usage.md)
- [適合テストと対応範囲](docs/ja/conformance.md)

MIT ライセンス。[LICENSE](LICENSE)
