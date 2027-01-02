//! `Compound(...)` as the CS of Pair.*, Extinction and CSOnly.

use contingency_dsl::{parse, program_to_json};
use serde_json::{json, Value};

const SPELLINGS: [&str; 3] = [
    "Compound([tone, light])",
    "Compound(cs_list=[tone, light])",
    "Compound([tone, light], mode=Simultaneous)",
];

fn schedule(src: &str) -> Value {
    let program = parse(src).unwrap_or_else(|e| panic!("{src}: {e}"));
    let text = contingency_dsl::json_to_string(&program_to_json(&program));
    serde_json::from_str::<Value>(&text).unwrap()["schedule"].clone()
}

#[test]
fn every_primitive_with_one_cs_per_trial_takes_a_compound() {
    let cs = json!({"type": "Compound", "cs_list": ["tone", "light"], "mode": "Simultaneous"});
    for spelling in SPELLINGS {
        for (head, tail) in [
            ("Pair.ForwardDelay(", ", shock, isi=10s, cs_duration=15s)"),
            ("Pair.ForwardTrace(", ", shock, trace_interval=5s)"),
            ("Pair.Simultaneous(", ", shock)"),
            ("Pair.Simultaneous(cs=", ", us=shock)"),
            ("Pair.Backward(shock, ", ", isi=2s)"),
            ("Extinction(", ")"),
            ("Extinction(cs=", ")"),
            ("CSOnly(", ", trials=8)"),
        ] {
            let src = format!("{head}{spelling}{tail}");
            assert_eq!(schedule(&src)["cs"], cs, "{src}");
        }
    }
}

#[test]
fn a_compound_is_refused_where_a_label_is_required() {
    for src in [
        "Extinction(Compound([Compound([tone, light]), clicker]))",
        "Pair.Simultaneous(tone, Compound([shock, airpuff]))",
        "Pair.Backward(Compound([shock, airpuff]), tone, isi=2s)",
        "USOnly(Compound([shock, airpuff]), trials=8)",
        "TrulyRandom(Compound([tone, light]), shock)",
        "ExplicitlyUnpaired(Compound([tone, light]), shock, min_separation=30s)",
        "Differential(cs_positive=tone, cs_negative=Compound([tone, light]), us=shock)",
        "Extinction(Serial([tone, light], isi=2s))",
        "Pair.Backward(shock, Serial([tone, light], isi=2s), isi=2s)",
    ] {
        assert!(parse(src).is_err(), "{src}");
    }
}
