//! cache and a few made-up corner cases, each sailing one ship, with the expected values and tiers of every ship.
//! Every quantity the models are fed must agree to 1e-9, so must the score and PR the row shows, and every flag.
use radar_core::battle::player_view;
use radar_core::expected::ExpectedMap;
use radar_core::fetch::{Combat, RawPlayer, Status};
use radar_core::ships::Catalog;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Case {
    name: String,
    ship: String,
    overall: Combat,
    solo: Combat,
    ships: HashMap<String, Combat>,
    want: HashMap<String, Option<f64>>,
    flags: HashMap<String, bool>,
}

#[derive(Deserialize)]
struct Fixture {
    expected: ExpectedMap,
    tiers: HashMap<String, u8>,
    /// Ship classes: the strength of a ship is taken among its tier and class.
    kinds: HashMap<String, String>,
    cases: Vec<Case>,
}

#[test]
fn scores_and_marks_match_python() {
    let f: Fixture = serde_json::from_str(include_str!("fixtures/rating_parity.json")).unwrap();
    // the fixture's tiers as a catalogue cache file: over the bundled table, as the radar reads its own
    let file = std::env::temp_dir().join(format!("potato-radar-rating-parity-{}.json", std::process::id()));
    let ships: HashMap<&String, serde_json::Value> = f.tiers.iter().map(|(id, t)| (id, serde_json::json!({"name_en-us": id, "nation": "", "tier": t, "type": f.kinds[id]}))).collect();
    std::fs::write(&file, serde_json::to_string(&ships).unwrap()).unwrap();
    let catalog = Catalog::load(Some(file.clone()));
    let _ = std::fs::remove_file(&file);
    let close = |got: Option<f64>, want: Option<f64>| match (got, want) {
        (Some(g), Some(w)) => (g - w).abs() <= 1e-9 * w.abs().max(1.0),
        (g, w) => g == w,
    };
    for c in &f.cases {
        let raw = RawPlayer { status: Status::Ready, overall: c.overall, solo: c.solo, ships: c.ships.clone(), ..RawPlayer::new(&c.name) };
        let view = player_view(raw, catalog.get(&c.ship), false, &catalog, &f.expected);
        let token = radar_core::win::token(&view, true);
        for (key, want) in &c.want {
            let got = match key.as_str() {
                "hidden" => Some(token.hidden),
                "afk" => Some(token.afk),
                "shown_score" => view.score,
                "shown_pr" => view.overall.as_ref().and_then(|o| o.pr),
                k => token.vals.get(k).copied().flatten(),
            };
            assert!(close(got, *want), "{} {key}: rust {got:?} python {want:?}", c.name);
        }
        // by the JSON names the UI reads
        let flags = serde_json::to_value(&view.flags).unwrap();
        for (key, want) in &c.flags {
            assert_eq!(flags[key].as_bool(), Some(*want), "{} {key}", c.name);
        }
    }
}
