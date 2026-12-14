//! ships a player sank, and the share of a side's known loss of health that has an attacker's name on it.
//!
//! Needs the replays of the fixture in %LOCALAPPDATA%\potato-radar\model\replays and export\defs; a battle whose
use radar_core::live::{replay, Decoder, Defs};
use serde_json::Value;

#[test]
fn credit_for_sinkings_and_named_share_match_python() {
    let model = radar_core::data::dir().join("model");
    let fixture = std::env::var("LEAK_PARITY").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/leak_parity.json").into());
    let want: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(fixture).unwrap()).unwrap();
    let (mut checked, mut players) = (0, 0);
    for w in &want {
        let path = model.join("replays").join(w["file"].as_str().unwrap());
        let Ok((arena, stream)) = replay::read(&path) else { continue };
        let Ok(defs) = Defs::load(&model.join("export").join("defs"), arena["clientVersionFromXml"].as_str().unwrap_or_default()) else { continue };
        let mut dec = Decoder::new(defs);
        let mut pos = 0;
        while let Some(p) = replay::next_packet(&stream, &mut pos) {
            let _ = dec.packet(p.kind, p.data);
        }
        for p in dec.players() {
            let Some(row) = w["players"].as_array().unwrap().iter().find(|r| r["account"].as_i64() == p.account) else { continue };
            let credit = row["credit"].as_i64().unwrap();
            assert!((dec.credit(p) - credit).abs() <= 1, "{}: account {:?} credit {} python {credit}", w["file"], p.account, dec.credit(p));
            players += 1;
        }
        for (team, share) in w["named"].as_object().unwrap() {
            let (got, want) = (dec.named(team.parse().unwrap()), share.as_f64());
            assert!(got.is_some() == want.is_some() && (got.unwrap_or(0.0) - want.unwrap_or(0.0)).abs() < 1e-4, "{}: team {team} named {got:?} python {want:?}", w["file"]);
        }
        checked += 1;
    }
    eprintln!("leak parity: {checked} of {} battles, {players} players", want.len());
}
