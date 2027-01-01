use super::*;
use flate2::{write::GzEncoder, Compression};

#[test]
fn history_listing_reads_the_original_prefix_without_inflating_observations() {
    let old = json!({"battle":{"research":{"nested":true},"map":"x"},"seats":{}});
    let mut x = 0x1234_5678_9abc_def0u64;
    let payload: String = (0..24_000)
        .map(|_| {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
            format!("{x:016x}")
        })
        .collect();
    let first = format!("{},\"research\":{{\"observations\":\"{payload}\"}}}}", old.to_string().strip_suffix('}').unwrap());
    let packed = pack(first.as_bytes()).unwrap();
    let mut reader = packed.as_slice();
    assert_eq!(listing_head(&mut reader).unwrap(), old);
    assert!(reader.len() > packed.len() / 2);
    assert_eq!(head(packed.as_slice()).unwrap(), first.as_bytes());
    let old_pack = pack(old.to_string().as_bytes()).unwrap();
    assert_eq!(listing_head(old_pack.as_slice()).unwrap(), old);
}

#[test]
fn a_log_comes_back_frame_for_frame() {
    let log = concat!(
        r#"{"battle":{"map":"x","名字":"舰"}}"#, "\n",
        r#"{"clock":5.405180931091309,"live":{"p":0.6426009287700893,"players":[],"score":[null,null],"sec":null}}"#, "\n",
        r#"{"clock":6.5,"live":{"p":0.5,"players":[{"account":2,"damage":7,"sunk":null},{"account":1,"damage":0,"sunk":null}],"score":[10,12],"sec":3}}"#, "\n",
        r#"{"clock":7.5,"live":{"p":0.5004,"players":[{"account":1,"damage":9,"sunk":41}],"score":[10,12],"sec":4}}"#, "\n",
    );
    let back = unpack(&pack(log.as_bytes()).unwrap()).unwrap();
    same(log.as_bytes(), &back).unwrap();
    let lines: Vec<&str> = std::str::from_utf8(&back).unwrap().lines().collect();
    assert_eq!(lines[0], log.lines().next().unwrap());
    assert_eq!(lines[1], r#"{"clock":5.41,"live":{"p":0.642601,"players":[],"score":[null,null],"sec":null}}"#);
    assert_eq!(lines[2..], log.lines().skip(2).collect::<Vec<_>>());
}

#[test]
fn the_models_numbers_as_the_windows_show_them_and_the_settled_frame_whole() {
    let log = concat!(
        r#"{"battle":{}}"#, "\n",
        // 该打伤害 to 0.1 万, 发挥 to 1 %; a per_bar that is dp / max(hp, 0.1) is made again from the two as stored, any other is stored
        r#"{"clock":1.5,"live":{"players":[{"account":1,"due":41499,"ratio":1.3045},{"account":2,"due":41500,"ratio":0.005}],"ship_weights":[{"account":1,"dp":0.0204,"hp":0.5,"per_bar":0.0408},{"account":2,"dp":-0.0301,"hp":0.05,"per_bar":-0.301},{"account":3,"dp":0.02,"hp":0.5,"per_bar":0.75}]}}"#, "\n",
        r#"{"clock":2.123456,"live":{"players":[{"account":1,"due":72242.0,"due_xp":1119.0,"ratio":1.5105387620528048,"xp":1482},{"account":2,"due":41499,"ratio":1.3045}],"settled":true,"ship_weights":[{"account":1,"dp":0.0204,"hp":0.123456,"per_bar":0.1652}]}}"#, "\n",
    );
    let back = unpack(&pack(log.as_bytes()).unwrap()).unwrap();
    same(log.as_bytes(), &back).unwrap();
    let lines: Vec<&str> = std::str::from_utf8(&back).unwrap().lines().collect();
    assert_eq!(
        lines[1],
        r#"{"clock":1.5,"live":{"players":[{"account":1,"due":41000,"ratio":1.3},{"account":2,"due":42000,"ratio":0.01}],"ship_weights":[{"account":1,"dp":0.02,"hp":0.5,"per_bar":0.04},{"account":2,"dp":-0.03,"hp":0.05,"per_bar":-0.3},{"account":3,"dp":0.02,"hp":0.5,"per_bar":0.75}]}}"#
    );
    assert_eq!(lines[2], log.lines().nth(2).unwrap());
}

#[test]
fn every_kind_of_value_round_trips() {
    let log = concat!(
        r#"{"battle":{"id":1}}"#, "\n",
        r#"{"clock":12.346,"live":{"p":0.6426009,"ship_weights":[{"account":1,"hp":0.123456}],"zone_weights":[{"points":3.16,"zone":0}],"zones":[[0,-1,0.49996]]},"vals":{"big":18446744073709551615,"empty_arr":[],"empty_obj":{},"exact_f":3.141592653589793,"flags":[true,false,null],"neg":-42,"nested":[[1,[2,3]],[]],"pos":99,"text":"舰\"a\\b"}}"#, "\n",
        r#"{"clock":13,"live":{"p":1}}"#, "\n",
        "0\n",
        "[]\n",
        "\"x\"\n",
    );
    let back = unpack(&pack(log.as_bytes()).unwrap()).unwrap();
    same(log.as_bytes(), &back).unwrap();
    let lines: Vec<&str> = std::str::from_utf8(&back).unwrap().lines().collect();
    assert_eq!(lines[0], r#"{"battle":{"id":1}}"#);
    assert_eq!(
        lines[1],
        r#"{"clock":12.35,"live":{"p":0.642601,"ship_weights":[{"account":1,"hp":0.1235}],"zone_weights":[{"points":3.2,"zone":0}],"zones":[[0,-1,0.5]]},"vals":{"big":18446744073709551615,"empty_arr":[],"empty_obj":{},"exact_f":3.141592653589793,"flags":[true,false,null],"neg":-42,"nested":[[1,[2,3]],[]],"pos":99,"text":"舰\"a\\b"}}"#,
    );
    // integers at SCALES paths stay integers, not 1.0
    assert_eq!(lines[2], r#"{"clock":13,"live":{"p":1}}"#);
    assert_eq!(&lines[3..], ["0", "[]", "\"x\""]);
}

#[test]
fn player_arrays_handle_churn_order_duplicates_and_missing_accounts() {
    let log = concat!(
        r#"{"battle":{}}"#, "\n",
        r#"{"clock":1,"live":{"players":[{"account":1,"damage":10},{"account":2,"damage":20},{"account":3,"damage":30}]}}"#, "\n",
        r#"{"clock":2,"live":{"players":[{"account":3,"damage":35},{"account":1,"damage":15}]}}"#, "\n",
        r#"{"clock":3,"live":{"players":[{"account":2,"damage":25},{"account":1,"damage":15}]}}"#, "\n",
        r#"{"clock":4,"live":{"players":[]}}"#, "\n",
        // duplicate, null, or missing accounts fall back to positional columns
        r#"{"clock":5,"live":{"players":[{"account":1,"damage":1},{"account":1,"damage":2}]}}"#, "\n",
        r#"{"clock":6,"live":{"players":[{"account":null,"damage":3},{"damage":4}]}}"#, "\n",
        r#"{"clock":7,"live":{"players":[{"account":2,"damage":40},{"account":3,"damage":50}]}}"#, "\n",
    );
    let back = unpack(&pack(log.as_bytes()).unwrap()).unwrap();
    same(log.as_bytes(), &back).unwrap();
    assert_eq!(back, log.as_bytes());
}

#[test]
fn fields_changing_type_between_frames_round_trip() {
    let log = concat!(
        r#"{"battle":{}}"#, "\n",
        r#"{"blame":null,"clock":1,"shape":{"a":1},"val":42}"#, "\n",
        r#"{"blame":[400.0,30000.0],"clock":2,"shape":[1,2],"val":"hi"}"#, "\n",
        r#"{"blame":null,"clock":3,"shape":{"b":3},"val":3.5}"#, "\n",
    );
    let back = unpack(&pack(log.as_bytes()).unwrap()).unwrap();
    same(log.as_bytes(), &back).unwrap();
    assert_eq!(back, log.as_bytes());
}

#[test]
fn unknown_fields_and_unusual_keys_survive() {
    let log = concat!(
        r#"{"battle":{}}"#, "\n",
        r#"{"clock":1,"extra":{"a.b":1,"c\"d":2,"e f":3,"中文键":4},"live":{"brand_new":{"deep":{"flag":true,"n":1.23456789}},"players":[{"account":1,"custom":"ok","damage":5}]}}"#, "\n",
        r#"{"clock":2,"extra":{"a.b":2,"c\"d":2,"e f":3,"中文键":5},"live":{"brand_new":{"deep":{"flag":false,"n":9.87654321}},"players":[{"account":1,"custom":"done","damage":9}]}}"#, "\n",
    );
    let back = unpack(&pack(log.as_bytes()).unwrap()).unwrap();
    same(log.as_bytes(), &back).unwrap();
    assert_eq!(back, log.as_bytes());
}

#[test]
fn non_frame_lines_and_degenerate_inputs() {
    let mut dirty = concat!(
        r#"{"battle":{"id":1}}"#, "\n",
        "\n",
        r#"{"clock":1}"#, "\n",
        "not json\n",
        r#"{"clock":2}"#, "\n",
    )
    .as_bytes()
    .to_vec();
    // simulate a crash mid-UTF-8 character on the final line
    dirty.extend_from_slice("{\"clock\":3,\"x\":\"舰".as_bytes().split_last().unwrap().1);
    let back = unpack(&pack(&dirty).unwrap()).unwrap();
    same(&dirty, &back).unwrap();
    assert_eq!(back, b"{\"battle\":{\"id\":1}}\n{\"clock\":1}\n{\"clock\":2}\n");

    // first line is kept verbatim even when it is not valid JSON
    let non_json_head = b"not json first line\n{\"clock\":1}\n";
    let packed = pack(non_json_head).unwrap();
    assert_eq!(head(packed.as_slice()).unwrap(), b"not json first line");
    assert_eq!(unpack(&packed).unwrap(), non_json_head);

    // first line only, with and without a trailing newline
    let head_nl = b"{\"battle\":{\"id\":1}}\n";
    let back_nl = unpack(&pack(head_nl).unwrap()).unwrap();
    same(head_nl, &back_nl).unwrap();
    assert_eq!(back_nl, head_nl);

    let head_no_nl = b"{\"battle\":{\"id\":1}}";
    let packed_no_nl = pack(head_no_nl).unwrap();
    assert_eq!(head(packed_no_nl.as_slice()).unwrap(), head_no_nl);
    let back_no_nl = unpack(&packed_no_nl).unwrap();
    same(head_no_nl, &back_no_nl).unwrap();
    assert_eq!(back_no_nl, head_nl);

    // empty input must not panic
    let packed_empty = pack(b"").unwrap();
    assert_eq!(head(packed_empty.as_slice()).unwrap(), b"");
    let back_empty = unpack(&packed_empty).unwrap();
    assert_eq!(back_empty, b"\n");
    same(b"", &back_empty).unwrap();
}

#[test]
fn damaged_or_invalid_packed_data_is_rejected() {
    let log = concat!(
        r#"{"battle":{"id":7}}"#, "\n",
        r#"{"clock":1.5,"live":{"p":0.5}}"#, "\n",
        r#"{"clock":2.5,"live":{"p":0.55}}"#, "\n",
    );
    let packed = pack(log.as_bytes()).unwrap();
    assert!(packed.len() > 20);
    assert_eq!(head(packed.as_slice()).unwrap(), br#"{"battle":{"id":7}}"#);

    for cut in [0, 1, packed.len() / 2, packed.len() - 1] {
        assert!(unpack(&packed[..cut]).is_err(), "prefix len {cut} should fail");
    }
    for pos in [10, packed.len() / 3, packed.len() / 2, packed.len() - 5, packed.len() - 1] {
        let mut flipped = packed.clone();
        flipped[pos] ^= 0xff;
        assert!(unpack(&flipped).is_err(), "flipped byte at {pos} should fail");
    }
    assert!(unpack(b"not a gzip stream").is_err());

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(b"not a radar log").unwrap();
    let other_gz = gz.finish().unwrap();
    assert!(unpack(&other_gz).is_err());
    assert!(head(other_gz.as_slice()).is_err());
    assert!(head(&b""[..]).is_err());
    assert!(head(&b"not gzip"[..]).is_err());
}

#[test]
fn same_reports_differences() {
    let log = concat!(
        r#"{"battle":{"id":1}}"#, "\n",
        r#"{"clock":1,"live":{"players":[{"account":1,"damage":9}]}}"#, "\n",
        r#"{"clock":2,"live":{"players":[{"account":1,"damage":15}]}}"#, "\n",
    );
    let unpacked = String::from_utf8(unpack(&pack(log.as_bytes()).unwrap()).unwrap()).unwrap();
    same(unpacked.as_bytes(), unpacked.as_bytes()).unwrap();

    let mut lines: Vec<&str> = unpacked.lines().collect();
    assert!(same(unpacked.as_bytes(), unpacked.replacen(r#""damage":9"#, r#""damage":10"#, 1).as_bytes()).is_err());

    let removed = format!("{}\n{}\n", lines[0], lines[1]);
    assert!(same(unpacked.as_bytes(), removed.as_bytes()).is_err());

    let added = format!("{unpacked}{}\n", lines[2]);
    assert!(same(unpacked.as_bytes(), added.as_bytes()).is_err());

    lines[0] = r#"{"battle":{"id":2}}"#;
    let diff_head = format!("{}\n", lines.join("\n"));
    assert!(same(unpacked.as_bytes(), diff_head.as_bytes()).is_err());
}

#[test]
fn large_synthetic_log_round_trips_and_packs_under_three_percent() {
    use std::fmt::Write as _;

    // deterministic xorshift64 PRNG without external crates
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next_u64 = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    let mut log = String::with_capacity(1 << 20);
    log.push_str(r#"{"battle":{"id":42,"map":"14_Atlantic"}}"#);
    log.push('\n');

    let mut hp = [1.0f64; 24];
    let mut damage = [0i64; 24];
    let mut sunk = [None::<i64>; 24];
    let mut blame = [false; 24];
    let mut seen = [true; 24];
    let mut dp = [0.02f64; 24];
    let mut zone_owner = [-1i64; 3];
    let mut zone_prog = [0.0f64; 3];

    for f in 0..400usize {
        let clock = 10.0 + f as f64 * 1.5;
        let sec = f as i64 * 2;
        // each frame only a couple of ships take damage or move so column deltas stay small
        for _ in 0..2 {
            let idx = (next_u64() % 24) as usize;
            if sunk[idx].is_none() {
                let hit = 0.04 + (next_u64() % 8) as f64 * 0.02;
                hp[idx] = (hp[idx] - hit).max(0.0);
                if hp[idx] <= 0.0 {
                    sunk[idx] = Some(sec);
                    blame[idx] = sec < 240 && damage[idx] < 15_000;
                }
            }
            let shooter = (next_u64() % 24) as usize;
            if sunk[shooter].is_none() {
                damage[shooter] += 1200 + (next_u64() % 3000) as i64;
                dp[shooter] = if shooter < 12 { -0.02 } else { 0.02 } * (1.0 + (next_u64() % 5) as f64 * 0.1);
            }
        }
        if f % 10 == 0 {
            let toggle = (next_u64() % 24) as usize;
            seen[toggle] = !seen[toggle];
            let z = (next_u64() % 3) as usize;
            zone_prog[z] = (zone_prog[z] + 0.125).min(1.0);
            if zone_prog[z] >= 1.0 && zone_owner[z] == -1 {
                zone_owner[z] = (next_u64() % 2) as i64;
            }
        }
        let alive_diff: f64 = (0..24).filter(|&i| sunk[i].is_none()).map(|i| if i < 12 { 1.0 } else { -1.0 }).sum();
        let p = (0.5 + alive_diff * 0.03).clamp(0.05, 0.95);

        write!(log, r#"{{"clock":{clock},"live":{{"p":{p},"players":["#).unwrap();
        for i in 0..24 {
            if i > 0 {
                log.push(',');
            }
            let account = 1000 + i as i64;
            let due = (sec * 120 + (i as i64 * 50)).max(1000);
            let ratio = (damage[i] as f64 + 5000.0) / (due as f64 + 5000.0);
            let band = ((ratio * 3.0) as u8).min(7);
            let credit = if i == 0 { 0 } else { (damage[i] / 20_000) * 2000 };
            let exact = i == 0;
            write!(log, r#"{{"account":{account},"band":{band},"blame":"#).unwrap();
            if blame[i] {
                log.push_str("[400.0,30000.0]");
            } else {
                log.push_str("null");
            }
            write!(log, r#","credit":{credit},"damage":{},"due":{due},"exact":{exact},"ratio":{ratio:.4},"sunk":"#, damage[i]).unwrap();
            match sunk[i] {
                Some(s) => write!(log, "{s}").unwrap(),
                None => log.push_str("null"),
            }
            log.push('}');
        }
        log.push_str(r#"],"ship_weights":["#);
        let mut first = true;
        for i in 0..24 {
            if sunk[i].is_some() {
                continue;
            }
            if !first {
                log.push(',');
            }
            first = false;
            let account = 1000 + i as i64;
            let ally = i < 12;
            let ship = 4_000_000 + i as i64;
            let per_bar = dp[i] / hp[i].max(0.1);
            write!(
                log,
                r#"{{"account":{account},"ally":{ally},"dp":{:.4},"hp":{:.5},"per_bar":{per_bar:.4},"seen":{},"ship":{ship}}}"#,
                dp[i], hp[i], seen[i]
            )
            .unwrap();
        }
        write!(
            log,
            r#"],"zones":[[0,{},{:.5}],[1,{},{:.5}],[2,{},{:.5}]]}}}}"#,
            zone_owner[0], zone_prog[0], zone_owner[1], zone_prog[1], zone_owner[2], zone_prog[2]
        )
        .unwrap();
        log.push('\n');
    }

    let packed = pack(log.as_bytes()).unwrap();
    let back = unpack(&packed).unwrap();
    same(log.as_bytes(), &back).unwrap();
    let pct = packed.len() as f64 * 100.0 / log.len() as f64;
    assert!(packed.len() * 100 < log.len() * 3, "packed {} bytes / {} bytes ({pct:.2}%)", packed.len(), log.len());
}

#[test]
fn ship_places_come_back_exactly() {
    // a clan or ranked battle's places (`live::model::ShipPlace`): to 0.1 of the game's units, which the pack keeps as it is
    let log = concat!(
        r#"{"battle":{}}"#, "\n",
        r#"{"clock":1,"live":{"places":[{"account":1,"seen":true,"x":-512.3,"z":88.1},{"account":2,"seen":false,"x":700,"z":-699.9}]}}"#, "\n",
        r#"{"clock":1.5,"live":{"places":[{"account":2,"seen":true,"x":699.6,"z":-699.4},{"account":1,"seen":true,"x":-512.1,"z":88.4}]}}"#, "\n",
        r#"{"clock":2,"live":{"p":0.5}}"#, "\n",
    );
    let back = unpack(&pack(log.as_bytes()).unwrap()).unwrap();
    assert_eq!(std::str::from_utf8(&back).unwrap(), log);
}

#[test]
fn corrupt_limits_reject_bombs_and_deep_paths() {
    let gz = |bytes: &[u8]| {
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(bytes).unwrap();
        enc.finish().unwrap()
    };
    let with_chunks = |head_bytes: &[u8], meta: Value, runs: &[u8], vals: &[u8]| {
        let meta = meta.to_string();
        let mut raw = MAGIC.to_vec();
        for chunk in [head_bytes, meta.as_bytes(), runs] {
            raw.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
            raw.extend_from_slice(chunk);
        }
        raw.extend_from_slice(vals);
        gz(&raw)
    };

    // head() refuses declared head lengths above MAX_HEAD
    let mut big_head = MAGIC.to_vec();
    big_head.extend_from_slice(&((MAX_HEAD as u32) + 1).to_le_bytes());
    assert!(head(gz(&big_head).as_slice()).is_err());

    // unpack() refuses gzip payloads inflating past MAX_RAW
    let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
    let chunk = vec![b'x'; 1 << 20];
    for _ in 0..(MAX_RAW >> 20) + 1 {
        enc.write_all(&chunk).unwrap();
    }
    let err = unpack(&enc.finish().unwrap()).unwrap_err();
    assert!(err.to_string().contains("太大"), "expected size cap error, got: {err:#}");

    // unpack() refuses declared cells above MAX_CELLS
    let huge_cells = with_chunks(b"{}", json!({ "frames": MAX_CELLS + 1, "paths": [["k"]], "scales": [0], "words": [] }), &[], &[]);
    assert!(unpack(&huge_cells).is_err());

    // unpack() refuses paths deeper than MAX_DEPTH
    let deep = with_chunks(b"{}", json!({ "frames": 1, "paths": [vec!["k"; MAX_DEPTH + 1]], "scales": [0], "words": [] }), &[1, 0], &[0, 0]);
    assert!(unpack(&deep).is_err());
}

#[test]
fn review_c07_1_unpack_caps_output_bytes() {
    let gz = |bytes: &[u8]| {
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(bytes).unwrap();
        enc.finish().unwrap()
    };
    let with_chunks = |head_bytes: &[u8], meta: Value, runs: &[u8], vals: &[u8]| {
        let meta = meta.to_string();
        let mut raw = MAGIC.to_vec();
        for chunk in [head_bytes, meta.as_bytes(), runs] {
            raw.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
            raw.extend_from_slice(chunk);
        }
        raw.extend_from_slice(vals);
        gz(&raw)
    };

    // Multi-frame RLE of one large word: ~223B packed -> ~95.4 MiB JSONL output
    let multi_frame = with_chunks(
        b"{}",
        json!({ "frames": 1000, "paths": [["k"]], "scales": [0], "words": ["a".repeat(100_000)] }),
        &[WORD, 0xe7, 0x07],
        &[0, 0xe7, 0x07],
    );
    assert!(unpack(&multi_frame).is_err());

    // Single-frame `order` array repeating one large word cell 1000 times inside `Unpacker::write`
    let single_frame = with_chunks(
        b"{}",
        json!({ "frames": 1, "paths": [[Value::Null], [[1]]], "scales": [0, 0], "words": [vec![1; 1000], "a".repeat(100_000)] }),
        &[WORD, 1],
        &[0, 2],
    );
    assert!(unpack(&single_frame).is_err());
}

#[test]
fn prlog2_obs_cols_roundtrips_byte_for_byte_and_supports_listing_and_with_head() {
    let trace = json!({
        "ship_state": {
            "positions": [
                [null, 0, 1, 1001, -800, -5000],
                [5, 2000, 2, 1001, -850, -4920],
                [null, 2010, 3, 1002, 1200, 3400]
            ],
            "attitude": [
                [null, 0, 4, 1001, (-1.25f32).to_bits(), (-0.0f32).to_bits(), (0.5f32).to_bits(), -1, (-0.125f32).to_bits(), 1],
                [2, 2000, 5, 1001, (1.25f32).to_bits(), (0.0f32).to_bits(), (0.5f32).to_bits(), null, null, 0]
            ],
            "motion": [
                [null, 0, 6, 1001, 0.0, 0.1, 0, 30.5, 32.0],
                [4, 2000, 7, 1001, 12.25, 0.1, 1, 0, null]
            ],
            "health": [[null, 0, 8, 1001, 50000.0, 1]]
        },
        "combat_events": {}
    });
    let obs = crate::research::encode_observations(trace).unwrap();
    let research_val = json!({
        "battle_meta": {"schema_version": 1},
        "time_deltas": true,
        "quality": {},
        "observations": obs
    });
    let head_str = format!(r#"{{"battle":{{"map":"spaces/ocean"}},"seats":{{}},"research":{research_val}}}"#);
    let log = format!("{head_str}\n{{\"clock\":1.5,\"live\":{{\"p\":0.5,\"sec\":1}}}}\n");
    let packed = pack(log.as_bytes()).unwrap();
    assert_eq!(&packed[..4], &[0x28, 0xb5, 0x2f, 0xfd]);
    assert!(inflate(&packed).unwrap().starts_with(MAGIC_V2));

    assert_eq!(head(packed.as_slice()).unwrap(), head_str.as_bytes());
    let listed = listing_head(packed.as_slice()).unwrap();
    assert_eq!(listed, json!({"battle": {"map": "spaces/ocean"}, "seats": {}}));

    let unpacked = unpack(&packed).unwrap();
    same(log.as_bytes(), &unpacked).unwrap();
    assert!(crate::research::read(&unpacked).is_some());

    let reduced_head = json!({
        "battle": {"map": "spaces/ocean"},
        "seats": {},
        "research": {
            "battle_meta": {"schema_version": 1},
            "time_deltas": true,
            "quality": {"truncated": true},
            "observations": "{\"ship_state\":{\"positions\":[[null,0,1,1001,-800,-5000]]},\"combat_events\":{}}"
        }
    })
    .to_string();
    let repacked = with_head(&packed, head_str.as_bytes(), reduced_head.as_bytes()).unwrap();
    assert_eq!(head(repacked.as_slice()).unwrap(), reduced_head.as_bytes());
    assert!(unpack(&repacked).is_ok());
}

#[test]
fn legacy_gzip_prlog1_remains_readable_and_upgradable_via_with_head() {
    let head_str = r#"{"battle":{"map":"x"},"seats":{}}"#;
    let frame = r#"{"clock":1.5,"live":{"p":0.5,"sec":1}}"#;
    let mut raw = MAGIC.to_vec();
    let meta = serde_json::to_vec(&json!({"frames": 1, "paths": [["clock"]], "scales": [100], "words": []})).unwrap();
    for chunk in [head_str.as_bytes(), meta.as_slice(), &[SCALED, 0]] {
        raw.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
        raw.extend_from_slice(chunk);
    }
    raw.extend_from_slice(&[0xac, 0x02]); // 150 zigzag = 300
    let mut gz = GzEncoder::new(Vec::new(), Compression::fast());
    gz.write_all(&raw).unwrap();
    let legacy = gz.finish().unwrap();

    assert_eq!(head(legacy.as_slice()).unwrap(), head_str.as_bytes());
    assert_eq!(listing_head(legacy.as_slice()).unwrap(), json!({"battle":{"map":"x"},"seats":{}}));
    let unpacked = String::from_utf8(unpack(&legacy).unwrap()).unwrap();
    assert!(unpacked.starts_with(head_str));
    assert!(unpacked.contains("\"clock\":1.5"));

    let smaller = r#"{"battle":{"map":"y"}}"#;
    let upgraded = with_head(&legacy, head_str.as_bytes(), smaller.as_bytes()).unwrap();
    assert_eq!(head(upgraded.as_slice()).unwrap(), smaller.as_bytes());
    let _ = frame;
}

#[test]
fn zstd_bomb_and_malicious_obs_cols_are_refused() {
    let mut enc = zstd::stream::Encoder::new(Vec::new(), 1).unwrap();
    let chunk = vec![b'x'; 1 << 20];
    for _ in 0..(MAX_RAW >> 20) + 1 {
        enc.write_all(&chunk).unwrap();
    }
    let err = unpack(&enc.finish().unwrap()).unwrap_err();
    assert!(err.to_string().contains("太大"), "expected size cap error, got: {err:#}");

    let head_stripped = br#"{"research":{"observations":"{\"ship_state\":{\"positions\":[]}}"}}"#;
    // Huge rows/ship_count
    assert!(obs_cols::reconstruct(head_stripped, &[1, 1, 0, 0, 0, 0, 10, 0xff, 0xff, 0x0f, 1]).is_err());
    // Invalid splice offset
    assert!(obs_cols::reconstruct(head_stripped, &[1, 1, 0, 0, 0, 0, 1, 0]).is_err());
    // Unknown channel
    let pos = head_stripped.windows(2).position(|w| w == b"[]").unwrap() as u32;
    let mut bad = vec![1, 99];
    bad.extend_from_slice(&pos.to_le_bytes());
    bad.extend_from_slice(&[1, 0]);
    assert!(obs_cols::reconstruct(head_stripped, &bad).is_err());
}

#[test]
fn obs_cols_falls_back_cleanly_when_channel_has_unexpected_type() {
    let first = json!({
        "battle": {"map": "x"},
        "seats": {},
        "research": {
            "observations": "{\"ship_state\":{\"motion\":[[0,0,1,1001,\"unexpected\",0,0,0,0]],\"positions\":[[0,0,1,1001,10,20]]},\"combat_events\":{}}"
        }
    })
    .to_string();
    let log = format!("{first}\n{{\"clock\":1}}\n");
    let packed = pack(log.as_bytes()).unwrap();
    assert_eq!(head(packed.as_slice()).unwrap(), first.as_bytes());
    same(log.as_bytes(), &unpack(&packed).unwrap()).unwrap();
}

#[test]
#[ignore = "reads RADAR_BENCH_PACKS dir for byte-exact & size benchmark"]
fn benchmark_local_real_packs() {
    let dir = std::path::PathBuf::from(std::env::var("RADAR_BENCH_PACKS").expect("set RADAR_BENCH_PACKS"));
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "pack"))
        .collect();
    paths.sort();
    let mut total_old = 0usize;
    let mut total_new = 0usize;
    let mut pack_ms = 0u128;
    let mut unpack_ms = 0u128;
    let mut v2_count = 0usize;
    for p in &paths {
        let orig = std::fs::read(p).unwrap();
        let jsonl = unpack(&orig).unwrap();
        let t0 = std::time::Instant::now();
        let repacked = pack(&jsonl).unwrap();
        pack_ms += t0.elapsed().as_millis();
        let t1 = std::time::Instant::now();
        let round = unpack(&repacked).unwrap();
        unpack_ms += t1.elapsed().as_millis();
        assert_eq!(jsonl, round, "byte-exact mismatch on {}", p.display());
        if inflate(&repacked).unwrap().starts_with(MAGIC_V2) {
            v2_count += 1;
        }
        total_old += orig.len();
        total_new += repacked.len();
        if p.file_name().is_some_and(|n| n == "20261220_051125.pack") {
            println!("SAMPLE 20261220_051125.pack: {} -> {} ({:.1}%)", orig.len(), repacked.len(), 100.0 * (1.0 - repacked.len() as f64 / orig.len() as f64));
        }
    }
    println!(
        "CORPUS n={} v2={} total_old={} total_new={} saved={:.1}% pack_ms={} unpack_ms={}",
        paths.len(),
        v2_count,
        total_old,
        total_new,
        100.0 * (1.0 - total_new as f64 / total_old as f64),
        pack_ms,
        unpack_ms
    );
}

#[test]
fn inspect_fast_and_extract_modes() {
    let head = json!({
        "battle": {
            "map": "38_Canada",
            "mode": "pvp",
            "region": "ASIA",
            "date_time": "21.12.2026 01:40:17",
            "allies": [{"account": 2000000001i64, "ship": 1001i64, "is_self": true}],
            "enemies": [{"account": 2000000002i64, "ship": 1002i64, "is_self": false}]
        },
        "seats": [{"account": 2000000001i64}],
        "research": {
            "battle_meta": {"arena_unique_id": "12345"},
            "inputs": {"big": [1, 2, 3]},
            "observations": {"ship_state": {"positions": [[1, 2, 3]]}}
        }
    });
    let f1 = json!({"clock": 1.0, "live": {"sec": 60, "stage": 0, "my_team": 0, "p": 0.55, "own": {"with": 0.52, "without": 0.50}, "score": [300, 300]}});
    let f2 = json!({"clock": 2.0, "live": {"sec": 300, "stage": 0, "my_team": 0, "p": 0.62, "own": {"with": 0.52, "without": 0.50}, "score": [500, 420]}});
    let rl_str = json!({"battle_meta": {"arena_unique_id": "12345", "game_version_exe": "15,11,0"}, "results": {"result": "win", "result_source": "commonList", "winner_team": 0}}).to_string();
    let f3 = json!({"clock": 3.0, "live": {"sec": 600, "stage": 0, "my_team": 0, "p": 0.91, "own": {"with": 0.52, "without": 0.50}, "score": [1000, 420]}});
    let f4 = json!({"clock": 4.0, "live": {"sec": 600, "stage": 0, "my_team": 0, "p": 0.91, "own": {"with": 0.52, "without": 0.50}, "score": [1000, 420], "settled": true, "result": "win"}, "research_labels": rl_str});
    let jsonl = format!("{head}\n{f1}\n{f2}\n{f3}\n{f4}\n");
    let packed = pack(jsonl.as_bytes()).unwrap();

    let fast = inspect_fast(&packed).unwrap();
    assert_eq!(fast.summary.frames, 4);
    assert_eq!(fast.summary.duration_sec, Some(600));
    assert!(fast.summary.has_settled);
    assert_eq!(fast.summary.native_result.as_deref(), Some("win"));
    assert_eq!(fast.summary.arena_id.as_deref(), Some("12345"));
    assert!((fast.summary.pre.unwrap() - 0.55).abs() < 1e-4);
    assert!((fast.summary.p5.unwrap() - 0.62).abs() < 1e-4);
    assert!((fast.summary.p10.unwrap() - 0.91).abs() < 1e-4);
    assert_eq!(fast.summary.first_1000_sec, Some(600));
    assert_eq!(fast.summary.first_1000_team, Some(0));

    let head_only: Value = serde_json::from_slice(&extract_mode(&packed, ExtractMode::HeadOnly).unwrap()).unwrap();
    assert!(head_only["research"].get("observations").is_none());
    assert!(head_only["research"].get("inputs").is_none());
    assert_eq!(head_only["research"]["battle_meta"]["arena_unique_id"], "12345");

    let obs_only: Value = serde_json::from_slice(&extract_mode(&packed, ExtractMode::ObsOnly).unwrap()).unwrap();
    assert!(obs_only["research"].get("observations").is_some());
    assert_eq!(obs_only["research_labels"]["results"]["winner_team"], 0);

    let full = extract_mode(&packed, ExtractMode::Full).unwrap();
    assert_eq!(full, unpack(&packed).unwrap());
}

/// What a frame's digest costs, part by part: RADAR_LINE_DUMP is a log of frames (one JSON line each).
#[test]
#[ignore = "RADAR_LINE_DUMP: times canonical_reread and the digest on real frames"]
fn canonical_speed() {
    use sha2::{Digest, Sha256};
    let text = std::fs::read_to_string(std::env::var_os("RADAR_LINE_DUMP").unwrap()).unwrap();
    let lines: Vec<Value> = text.lines().skip(1).filter_map(|l| serde_json::from_str(l).ok()).collect();
    fn count(v: &Value, n: &mut [usize; 4]) {
        match v {
            Value::Number(x) => n[usize::from(x.is_f64())] += 1,
            Value::Array(a) => a.iter().for_each(|x| count(x, n)),
            Value::Object(m) => m.values().for_each(|x| {
                n[2] += 1;
                count(x, n)
            }),
            _ => n[3] += 1,
        }
    }
    let mut n = [0; 4];
    lines.iter().for_each(|l| count(l, &mut n));
    let (mut out, mut bytes) = (Vec::new(), 0);
    let time = |f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        (0..20).for_each(|_| f());
        t.elapsed().as_secs_f64() * 1e6 / 20.0 / lines.len() as f64
    };
    let reread_us = time(&mut || {
        for l in &lines {
            out.clear();
            canonical_reread(l, &mut out).unwrap();
            bytes += out.len();
        }
    });
    let plain_us = time(&mut || {
        for l in &lines {
            out.clear();
            canonical(l, &mut out);
        }
    });
    let sha_us = time(&mut || {
        for _ in &lines {
            std::hint::black_box(Sha256::digest(&out));
        }
    });
    let unsteady = lines.iter().map(|l| {
        fn walk(v: &Value, n: &mut usize) {
            match v {
                Value::Number(x) if x.is_f64() => *n += usize::from(!steady(x.as_f64().unwrap(), 0)),
                Value::Array(a) => a.iter().for_each(|x| walk(x, n)),
                Value::Object(m) => m.values().for_each(|x| walk(x, n)),
                _ => {}
            }
        }
        let mut n = 0;
        walk(l, &mut n);
        n
    }).sum::<usize>();
    let per = |x: usize| x as f64 / lines.len() as f64;
    println!(
        "{} frames; per frame: {:.0} ints {:.0} floats {:.0} keys {:.0} others; {:.0} canonical bytes; reread {reread_us:.1} us, plain {plain_us:.1} us, sha256 {sha_us:.1} us; floats not steady without a scale {:.1}",
        lines.len(), per(n[0]), per(n[1]), per(n[2]), per(n[3]), bytes as f64 / 20.0 / lines.len() as f64, per(unsteady)
    );
}

/// `canonical` as it was before it went by states: the rule a string of the keys so far, looked up for every number.
/// The stakes of every log written so far were made of these bytes.
fn canonical_by_rule(v: &Value, rule: &mut String, out: &mut Vec<u8>) {
    let bytes = |tag: u8, b: &[u8], out: &mut Vec<u8>| {
        out.push(tag);
        out.extend_from_slice(&(b.len() as u64).to_le_bytes());
        out.extend_from_slice(b);
    };
    match v {
        Value::Null => out.push(0),
        Value::Bool(b) => out.push(1 + *b as u8),
        Value::Number(n) => {
            let scale = scale(rule);
            let stepped = match n.as_f64() {
                Some(f) if n.is_f64() => steps(f, scale),
                _ => n.as_i64().filter(|_| scale < 0).and_then(|i| steps(i as f64, scale)),
            };
            let whole = n.as_i64().or_else(|| n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64));
            match (stepped, whole, n.as_u64()) {
                (Some(k), _, _) => bytes(3, &k.to_le_bytes(), out),
                (None, Some(i), _) => bytes(4, &i.to_le_bytes(), out),
                (None, None, Some(u)) => bytes(5, &u.to_le_bytes(), out),
                _ => bytes(6, &(n.as_f64().unwrap_or_default() as f32).to_bits().to_le_bytes(), out),
            }
        }
        Value::String(s) => bytes(7, s.as_bytes(), out),
        Value::Array(list) => {
            bytes(8, &(list.len() as u64).to_le_bytes(), out);
            list.iter().for_each(|x| canonical_by_rule(x, rule, out));
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().filter(|k| !(rule.is_empty() && *k == "stake" || rule == SHIP && *k == "per_bar")).collect();
            keys.sort();
            bytes(9, &(keys.len() as u64).to_le_bytes(), out);
            for key in keys {
                bytes(7, key.as_bytes(), out);
                let len = rule.len();
                if len > 0 {
                    rule.push('.');
                }
                rule.push_str(key);
                canonical_by_rule(&map[key], rule, out);
                rule.truncate(len);
            }
        }
    }
}

fn by_rule(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    canonical_by_rule(v, &mut String::new(), &mut out);
    out
}

/// A frame with `x` under every rule, beside every rule, and under keys that only look like one: a rule is the keys
/// joined by dots, so a key with a dot in it or an empty key makes one too.
fn frame_of(x: &Value) -> Value {
    let leaf = json!([x, [x], { "inner": x }]);
    let mut frame = json!({
        "stake": "ab", "zz": x, "live.p": x, "rest.p": leaf, "live.ship_weights": {"hp": x, "per_bar": x}, "": {"stake": x, "clock": x, "": {"live.p": x}},
        "live": {"": x, "own.with": x, "ship_weights.hp": x, "stake": x, "per_bar": x, "p.q": x, "unknown": {"deep": leaf}, "ship_weights": [{"z": x, "per_bar": leaf, "hp": leaf, "dp": x, "a": {"hp": x}}, {"per_bar": x}]},
        "rest": {"q": x, "": {"p": x}},
    });
    for (rule, _) in SCALES.iter().filter(|(rule, _)| !rule.starts_with(SHIP)) {
        let mut at = &mut frame;
        for key in rule.split('.') {
            at = &mut at[key];
        }
        *at = leaf.clone();
    }
    frame
}

/// Numbers that reach every way `canonical` writes one, and a few thousand more.
fn numbers() -> Vec<Value> {
    let mut all = vec![json!(null), json!(true), json!("s"), json!(0), json!(-1), json!(7), json!(i64::MIN), json!(i64::MAX), json!(u64::MAX), json!(9_000_000_000_000_000_i64)];
    let floats = [0.0, -0.0, 0.5, 2.5, -2.5, 1e-7, 0.1 + 0.2, 123_456.789, 5.405180931091309, 1e15, 8.99e14, 9e14, 9e15, 1e16, 2f64.powi(53), 1e300, f64::MAX, f64::MIN_POSITIVE, 5e-324, 3.5e-46, 1.0000000000000002];
    all.extend(floats.iter().flat_map(|f| [json!(f), json!(-f)]));
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    for n in 0..3000 {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        match n % 3 {
            0 => all.extend(Some(f64::from_bits(x)).filter(|f| f.is_finite()).map(|f| json!(f))),
            1 => all.push(json!((x >> 11) as f64 / (1u64 << 53) as f64 * 3000.0)),
            _ => all.push(json!(x as i64 >> (x % 60))),
        }
    }
    all
}

#[test]
fn canonical_by_states_writes_the_bytes_it_wrote_by_rule() {
    for x in numbers() {
        let frame = frame_of(&x);
        let mut got = Vec::new();
        canonical(&frame, &mut got);
        assert!(got == by_rule(&frame), "{x}");
    }
    // every rule is a state with its scale, and the ship's is the one that leaves per_bar out
    let rules = rules();
    for (rule, scale) in SCALES {
        let state = rule.split('.').fold(0, |state, key| rules.next(state, key));
        assert_eq!(rules.scale(state), *scale, "{rule}");
    }
    assert_eq!(rules.next(rules.next(0, "live"), "ship_weights"), rules.ship);
}

#[test]
fn canonical_reread_is_canonical_of_the_text_read_back() {
    for x in numbers() {
        let frame = frame_of(&x);
        let back = serde_json::from_slice::<Value>(&serde_json::to_vec(&frame).unwrap()).ok().map(|v| by_rule(&v));
        let mut got = Vec::new();
        assert!(canonical_reread(&frame, &mut got).map(|()| got) == back, "{x}");
    }
    // serde_json reads back no text nested deeper than 127, wherever the nesting is: neither does this
    let nested = |depth: usize, inner: Value| (0..depth).fold(inner, |v, n| if n % 2 == 0 { json!([v]) } else { json!({ "live": v }) });
    for (depth, inner) in [(126, json!(1.5)), (127, json!(1.5)), (128, json!(1.5)), (126, json!({"per_bar": [1.5]})), (126, json!({"per_bar": [[1.5]]}))] {
        for top in [nested(depth, inner.clone()), json!({ "stake": nested(depth - 1, inner.clone()) }), json!({"live": {"ship_weights": {"per_bar": nested(depth - 2, inner.clone())}}})] {
            let back = serde_json::from_slice::<Value>(&serde_json::to_vec(&top).unwrap()).ok().map(|v| by_rule(&v));
            let mut got = Vec::new();
            assert!(canonical_reread(&top, &mut got).map(|()| got) == back, "depth {depth}");
        }
    }
    assert!(serde_json::from_slice::<Value>(&serde_json::to_vec(&nested(127, json!(1))).unwrap()).is_ok());
    assert!(serde_json::from_slice::<Value>(&serde_json::to_vec(&nested(128, json!(1))).unwrap()).is_err());
}
