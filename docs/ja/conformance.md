# 適合テストと対応範囲

:gb: [English](../en/conformance.md)

テストは、言語に依存しない [contingency-dsl の `conformance/`](https://github.com/OperantKit/contingency-dsl/tree/main/conformance) のケースを読み、7 つの面を調べる。一致しないケースがあればテストは失敗する:

- **shape** — `expected` / `pre_expansion` のあるケースが、対応する JSON の形になる (両方あるとき、`expected` は `expand_bindings` と、必要なら `simplify_algebra` を当てた後の木)
- **warning** — `warnings` のあるケースで、挙げられた各コードが `collect_warnings()` から出る
- **error** — `error` / `expected_error` のあるケースが、kind と code の一致する `DslError` になるか、そのコードの診断が出る。`@clock`・`@warmup`・`@algorithm`・`@deprivation`・`@n` の値はパーサが受理し、注釈の検査器が報告する。これらのコードは検査器から出る
- **diagnostics** — 注釈のケースで `expected_diagnostics` のあるものは構文解析が通り、挙げられた各コードを拡張の registry が報告する (この crate でも Python の検査器でも出ない 4 件は [`tests/conformance_annotations.rs`](../../tests/conformance_annotations.rs) に並べてある)
- **algebra** — `lhs` / `rhs` / `relation` のあるケースで両辺を簡約し、`equivalent` なら Conc / Alt / Conj の成分の順序を除いて同じ結果になる (`not_equivalent` なら異なる)
- **t-tau** — `representations/t-tau/` のケースが、対応する T-τ のパラメータかスケジュールに変換され、注釈を保ち、誤りのケースは対応する誤りで拒否される
- **outcome** — `errors` の一覧か `expected_error` のオブジェクトのあるケースが、挙げられた誤りのどれかで拒否される (パーサは最初の誤りで止まるので、一覧の残りは比べない)。`expected_phase_count` / `expected_labels` / `expected_sessions_per_phase` / `expected_clone_annotations` / `expected_advance` のあるケースは、そのフェーズに展開される

この crate が一致しないケースは、[`tests/conformance.rs`](../../tests/conformance.rs) の `KNOWN_MISMATCHES` に並べる決まりで、今は空である。並べたケースが一致するようになったときと、どの面も読まない形のケースがあるときも、テストは失敗する。

読んでいない物:

- `equivalence/` (実行して比べるプログラムの組)
- `resolved` (limited hold を伝播した後の木)

対応カテゴリ：

- **Operant コア** — atomic、special (EXT / CRF)、second-order、compound
  (全 combinator、位置引数、スカラー kwargs COD / FRCO / BO、PUNISH の 3 形式、
  directional COD、Overlay target、Interpolate count / onset)、
  DR / PR / Pctl / Lag / Repeat modifier、LimitedHold 後置、
  TO / ResponseCost 後置、`let` バインディング、プログラム単位パラメータ宣言
- **嫌悪スケジュール** — Sidman、DiscrimAv、Escape と別名、必須パラメータ検証
- **状態依存** — Adjusting、Interlocking、Percentile
- **試行ベース** — MTS、GoNoGo (デフォルト値・correction-mode まで)
- **Respondent Tier A** — Pair.{ForwardDelay, ForwardTrace, Simultaneous,
  Backward}、Extinction、CSOnly、USOnly、Contingency (3 形式)、
  TrulyRandom (p 対応)、ExplicitlyUnpaired、Compound (mode 付)、Serial、
  ITI、Differential (full / short)
- **Annotation** — `@keyword(...)` をプログラム／スケジュールスコープで解析。
  位置文字列、kwarg、時間単位／パーセント付き数値、リスト／オブジェクトリテラル、
  負の数値、別名正規化 (punisher → reinforcer など) に対応。
  `trial_mix`／declaration-mode MTS 上の `training`・`testing` は
  schedule-scope にルーティング
- **Experiment** — `phase <Label>:` ブロック (FixedSessions、Stability、
  ExperimenterJudgment)、`shaping <Label>:` ブロック (artful / percentile /
  staged (段階ごとに 1 フェーズへ展開)、stable()、sessions 基準対応)、`progressive <Label>:` ブロック
  (`steps v = [...]` テンプレート展開で N 個の `<Label>_1`..`<Label>_N`
  フェーズを生成。段階ごとの `sessions = {v}` と、各フェーズの後に前の
  フェーズの写しを入れる `interleave <Label> [no_trailing]` に対応。
  `interleave` が複数あるときの `no_trailing` は、言語仕様の定義のとおり
  最後の行の指定が全体に効く。contingency-dsl-py は行ごとに効かせる。
  `advance when manual | criterion(...) | all(...) | any(...)` は、その
  ブロックから作る各フェーズが `Phase::advance` に持つ。schema に欄が無いので
  JSON には書かない)、
  `experiment <Label>:` paper ブロック (単一スケジュール／
  phase-sequence body、experiment 単位の注釈オーバーライド対応)、
  `use <Label>` フェーズ参照の解決、digit-form label
- **Experiment の検査** — ラベルの重複、未定義の参照、`steps` とプレースホルダー、
  `sessions` と `stable`、`advance when`。入力を最後まで読んでから、言語仕様の
  コードの `SemanticError` を返すので、`ParseError` が先に出る。`shaping` と
  スケジュール自体の検査は、読みながら行う。`metric` は、仕様の名前と
  contingency-dsl-py が登録している名前 (`accuracy`、`avoidance_rate`、`iri`、
  `irt`、`latency`、`rate`、`reinforcers`、`sessions`) を受け取る。
  contingency-dsl-py は、これらの問題の多くを `ParseError` にする。また、
  比較演算子・window の単位・引数のどれかが無い `criterion(...)` を受理するが、
  この crate は拒否する
- **Composed** — autoshape、omission、two-process-theory、
  conditioned-suppression、pit
- **Analyzer** — `let` 束縛を schedule ツリー全体および `SecondOrder`
  overall / unit 位置に展開する binding 展開。呼んだときだけ働く
  `simplify_algebra` は、オペラントの理論の書き換え規則 (単位元・零元、
  入れ子の複合スケジュールの平坦化、`Repeat` の展開) を当てる。構文解析は
  簡約しない。キーワード引数のある複合スケジュールは平坦化も縮約もせず、
  Chain の CRF のリンクは落とさない (CRF のリンクは 1 反応を要するので、
  `Chain` には単位元が無い)。contingency-dsl-py の `analyze` はキーワード
  引数のある複合スケジュールも書き換えるので、そこでは結果が異なることがある
- **Representations** — `to_ttau` は Interval / Time のアトミックスケジュールを
  T-τ のパラメータに変換し、`from_ttau` は元に戻す (τ < T なら limited hold が
  付く)。どちらも注釈を保つ。`approximate_ttau` は Ratio のスケジュールを、
  宣言した反応間時間の下で近似し、注釈は受け取らない。T と τ は秒で、`ms` や
  `min` のスケジュールは拒否する (contingency-dsl-py は数値をそのまま使う)。
  有限でない値と、`approximate_ttau` に渡した Interval / Time も拒否する
  (contingency-dsl-py はこれらも受理する)

## テストの走らせ方

適合テストは、このリポジトリの隣に置いた contingency-dsl の clone を読む:

```bash
git clone https://github.com/OperantKit/contingency-dsl
git clone https://github.com/OperantKit/contingency-dsl-rs
cd contingency-dsl-rs
cargo test
```

[`tests/conformance.rs`](../../tests/conformance.rs) の検証環境 (harness) は、一致しないケースがあれば失敗し、ファイル単位の通過率を出力する。出力を見るには:

```bash
cargo test --test conformance -- --nocapture
```
