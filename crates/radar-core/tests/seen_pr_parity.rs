//! the account PR and every class, to 1e-9.
use radar_core::seen::{models, Fact, Pr, ShipFacts};
use serde_json::Value;

#[test]
fn the_estimated_pr_is_what_seen_pr_py_computes() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/seen_pr_parity.json")).unwrap();
    let ships = &fixture["ships"];
    let ship = |id: u64| {
        let s = &ships[id.to_string()];
        let class = s["cls"].as_str().and_then(|c| ["dd", "ca", "bb", "cv", "ss"].into_iter().find(|k| *k == c));
        ShipFacts { expected_damage: s["dmg"].as_f64().unwrap_or(0.0), tier: s["tier"].as_f64().unwrap_or(0.0), class }
    };
    let num = |v: &Value| v.as_f64().unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 50);
    for case in cases {
        let facts: Vec<Fact> = case["battles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| Fact {
                ship: b["ship"].as_str().map_or_else(|| b["ship"].as_u64().unwrap(), |s| s.parse().unwrap()),
                win: num(&b["win"]) == 1.0,
                damage: num(&b["damage"]),
                place: num(&b["place"]),
                xpr: num(&b["xpr"]),
                life: num(&b["life"]),
            })
            .collect();
        let expect = |e: &Value| (!e.is_null()).then(|| (Pr { estimate: num(&e["estimate"]), low: num(&e["low"]), high: num(&e["high"]) }, e["n"].as_u64().unwrap() as usize));
        let check = |class: Option<&str>, e: &Value| {
            let got = models().estimate(&facts, class, ship);
            match (got, expect(e)) {
                (None, None) => {}
                (Some(g), Some((w, n))) => {
                    assert_eq!(n, facts.len());
                    let off = [g.estimate - w.estimate, g.low - w.low, g.high - w.high].map(f64::abs);
                    assert!(off.iter().all(|d| *d < 1e-9), "{} {class:?}: {g:?} vs {w:?}", case["name"]);
                }
                (g, w) => panic!("{} {class:?}: {g:?} vs {w:?}", case["name"]),
            }
        };
        check(None, &case["expected"]);
        for (class, e) in case["by_class"].as_object().unwrap() {
            check(Some(class), e);
        }
    }
}
