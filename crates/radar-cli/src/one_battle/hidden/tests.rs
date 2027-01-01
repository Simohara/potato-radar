use radar_joint::story::{Source, Stand, Story, Window};
use super::*;
use radar_core::{
    battle::{self, TeamView},
    expected::Expected,
    fetch::RawPlayer,
    game::Region,
    recent::store::Store,
};
use serde_json::{json, Value};

#[test]
fn opening_missing_ship_only_changes_the_local_random_roster() {
    if radar_model_sys::is_stub() { return; }
    let c = Catalog::load(None);
    let expected = [("10".to_owned(), Expected { damage: 50000., frags: 1., win_rate: 50. })].into();
    let overlay = Overlay::new(None, HashMap::new(), "");
    let mut row = RawPlayer::new("sample");
    row.status = Status::Ready;
    row.overall.battles = 500;
    row.overall.wins = 300;
    for count in [None, Some(0), Some(7)] {
        if let Some(battles) = count {
            row.ships.insert("10".into(), radar_core::fetch::Combat { battles, ..Default::default() });
        }
        let p = battle::player_view(row.clone(), c.get("10"), false, &c, &expected);
        assert!(p.score.is_some());
        let mut view = BattleView {
            region: Region::Eu, map: String::new(), mode: "pvp".into(), date_time: String::new(),
            allies: TeamView { players: vec![], avg_score: None, avg_win_rate: None, avg_damage_ratio: None },
            enemies: TeamView { players: vec![p], avg_score: None, avg_win_rate: None, avg_damage_ratio: None },
            win: Default::default(), pending: vec![],
        };
        for mode in ["pvp", "ranked"] {
            view.mode = mode.into();
            let raw = serde_json::to_string(&view).unwrap();
            let shown = overlay.local(&view, &raw, &c, &expected).unwrap();
            let mut wanted: Value = serde_json::from_str(&raw).unwrap();
            let ship = &mut wanted["enemies"]["players"][0]["ship_stats"];
            assert_eq!(ship["battles"], count.unwrap_or(0));
            assert!(ship.get("unconfirmed_zero").is_none());
            if mode == "pvp" && count.is_none() { *ship = Value::Null; }
            assert_eq!(serde_json::from_str::<Value>(&shown).unwrap(), wanted);
            assert_eq!(serde_json::to_string(&view).unwrap(), raw);
        }
    }
}

#[test]
fn hidden_local_projection_keeps_stats_status_and_log_raw() {
    if radar_model_sys::is_stub() { return; }
    let c = Catalog::load(None);
    let expected = [("10".to_owned(), Expected { damage: 50000., frags: 1., win_rate: 50. })].into();
    let side = |id: &str, me| {
        let mut raw = RawPlayer::new("unknown");
        raw.account_id = Some(id.into());
        raw.status = Status::Hidden;
        let mut ship = c.get("10");
        ship.kind = "Battleship".into();
        ship.tier = 10;
        let p = battle::player_view(raw, ship, me, &c, &expected);
        TeamView { players: vec![p], avg_score: None, avg_win_rate: None, avg_damage_ratio: None }
    };
    let mut view = BattleView {
        region: Region::Eu,
        map: String::new(),
        mode: "pvp".into(),
        date_time: "21.12.2026 01:00:00".into(),
        allies: side("900000001", true),
        enemies: side("900000002", false),
        win: Default::default(),
        pending: vec![],
    };
    let file = std::env::temp_dir().join(format!("radar-hidden-recent-{}.jsonl", std::process::id()));
    let old = json!({"id":"20220101_010000","start":"","mode":"pvp","version":"11.2","map":"","ship":"10","win":true,
        "draw":false,"duration":900,"damage":100000,"xp":1000,"xpw":1500,"kills":1,"alive":true,"life":900,"shots":50,
        "hits":20,"div":1,"kills_by":{},"rank":1,"team_n":12,"left":[1,1],"lost7":[0,0],"region":"EU","account":900000001});
    std::fs::write(&file, format!("{old}\ninvalid\n{old}\n")).unwrap();
    let history = Recent::open(Store::open(file.clone()));
    std::fs::remove_file(file).unwrap();
    view.win.margin = Some(0.5);
    let overlay = Overlay::new(Some(Arc::new(history)), HashMap::new(), "");
    let seat = RecordingSeat { id: 900000001, class: ShipClass::Bb };
    let ui = |o: &Overlay, v: &BattleView| {
        let raw = serde_json::to_string(v).unwrap();
        let text = o.local(v, &raw, &c, &expected).unwrap();
        let mut value: Value = serde_json::from_str(&text).unwrap();
        let p = value["win"]["margin"].as_f64().unwrap();
        value["win"]["margin"] = 0.5.into();
        // the estimates and the averages with them are all that is added, on hidden rows alone; the raw view has neither
        for side in ["allies", "enemies"] {
            let mut sum = Vec::new();
            for p in value[side]["players"].as_array_mut().unwrap() {
                if let Some(e) = p.as_object_mut().unwrap().remove("estimate") {
                    assert_eq!(p["status"], "hidden");
                    assert!(p["score"].is_null() && p["flags"]["super_boss"] == false);
                    sum.push(e["pr"].as_f64().unwrap());
                }
            }
            let average = (!sum.is_empty()).then(|| sum.iter().sum::<f64>() / sum.len() as f64);
            assert_eq!(value[side]["avg_score"].as_f64(), average);
            value[side]["avg_score"] = Value::Null;
        }
        assert!(!raw.contains("\"estimate\""));
        assert_eq!(value, serde_json::from_str::<Value>(&raw).unwrap());
        for key in ["hidden_estimate", "self_prior", "recording_seat", "seen"] {
            assert!(!text.contains(key), "{text}");
        }
        p
    };
    // Only ordinary past encounters can move a non-owner.
    let facts = vec![seen::Fact { ship: 4276041424, win: true, damage: Some(200000.), place: 0.04, xpr: 2., life: 1. }; 20];
    let strong = seen::Seen { n: 20, pct: 0.04, last: "20220101_010000".into(), facts, pr: None };
    let peers = Overlay::new(None, HashMap::from([(900000002, strong)]), "");
    let against = ui(&peers, &view);
    assert!(against < 0.5, "{against}");
    let shown = |o: &Overlay, v: &BattleView| -> Value { serde_json::from_str(&o.local(v, &serde_json::to_string(v).unwrap(), &c, &expected).unwrap()).unwrap() };
    let met = shown(&peers, &view)["enemies"]["players"][0]["estimate"].clone();
    assert_eq!(met["games"], 20);
    let [low, pr, high] = [&met["band"][0], &met["pr"], &met["band"][1]].map(|x| x.as_f64().unwrap());
    assert!(low < pr && pr < high, "{met}");
    // shown before the win chance is there too
    view.win.margin = None;
    assert_eq!(shown(&peers, &view)["enemies"]["players"][0]["estimate"], met);
    view.win.margin = Some(0.5);
    view.enemies.players[0].status = Status::Ready;
    assert_eq!(ui(&peers, &view), 0.5);
    view.enemies.players[0].status = Status::Hidden;
    let enemy = view.enemies.players[0].clone();
    view.enemies = side("900000003", false);
    view.allies.players.push(enemy);
    let alongside = ui(&peers, &view);
    assert!(alongside > 0.5, "{alongside}");
    view.allies.players.pop();
    view.enemies = side("900000002", false);
    let local = ui(&overlay, &view);
    assert!(local > 0.5, "{local}");
    let own = shown(&overlay, &view)["allies"]["players"][0]["estimate"].clone();
    assert!(own["games"] == 1 && own["band"].is_null() && own["pr"].as_f64().unwrap() > 0., "{own}");
    assert!(!overlay.late());
    overlay.self_prior.set((seat, 2400)).unwrap();
    assert!(overlay.late());
    let warm = ui(&overlay, &view);
    assert!(warm > 0.5);
    assert!(!overlay.late());
    let cold = Overlay::new(None, HashMap::new(), "");
    assert_eq!(ui(&cold, &view), 0.5);
    cold.self_prior.set((seat, 2400)).unwrap();
    let p = ui(&cold, &view);
    assert!(p > 0.5 && p < 0.75, "{p}");
    assert_eq!(ui(&cold, &view), p);
    // In a full roster, an identical personal effect is not applied for a second time.
    let mut full = view.clone();
    for k in 1..12 {
        full.allies.players.extend(side(&(900000100 + k).to_string(), false).players);
        full.enemies.players.extend(side(&(900000200 + k).to_string(), false).players);
    }
    let q = ui(&cold, &full);
    assert!(q > 0.5 && q < 0.75, "{q}");
    cold.personal(q, Some(0.5), 20.);
    assert!((ui(&cold, &full) - 0.5).abs() < 1e-10);
    cold.personal(0.5, Some(0.5), 20.);
    let learned = ui(&cold, &full);
    assert!(0.5 < learned && learned <= q, "{learned} {q}");
    cold.personal(0.5, None, 20.);
    assert_eq!(ui(&cold, &view), 0.5);
    cold.reset_personal();
    view.allies.players[0].ship.kind = "Cruiser".into();
    assert_eq!(ui(&cold, &view), 0.5);
    view.allies.players[0].ship.kind = "Battleship".into();
    view.allies.players[0].status = Status::Ready;
    assert_eq!(ui(&overlay, &view), 0.5);
    view.allies = side("900000002", true);
    view.enemies = side("900000001", false);
    assert_eq!(ui(&overlay, &view), 0.5);
    view.allies.players.push(view.enemies.players[0].clone());
    view.enemies = side("900000003", false);
    assert_eq!(ui(&overlay, &view), 0.5);
    view.allies = side("900000001", true);
    view.mode = "clan".into();
    assert_eq!(ui(&overlay, &view), 0.5);
}

/// Twelve hidden battleship players a side, the recorder first, and an overlay that knows only the server's estimate of
/// the recorder.
fn all_hidden() -> (Catalog, ExpectedMap, BattleView, Overlay) {
    let c = Catalog::load(None);
    let expected = ExpectedMap::new();
    let side = |first: i64| TeamView {
        players: (first..first + 12)
            .map(|id| {
                let mut raw = RawPlayer::new("unknown");
                raw.account_id = Some(id.to_string());
                raw.status = Status::Hidden;
                let mut ship = c.get("10");
                ship.kind = "Battleship".into();
                ship.tier = 10;
                battle::player_view(raw, ship, id == 900000001, &c, &expected)
            })
            .collect(),
        avg_score: None,
        avg_win_rate: None,
        avg_damage_ratio: None,
    };
    let view = BattleView {
        region: Region::Eu,
        map: String::new(),
        mode: "pvp".into(),
        date_time: "21.12.2026 01:00:00".into(),
        allies: side(900000001),
        enemies: side(900000101),
        win: Default::default(),
        pending: vec![],
    };
    let overlay = Overlay::new(None, HashMap::new(), "");
    let seat = RecordingSeat { id: 900000001, class: ShipClass::Bb };
    overlay.self_prior.set((seat, 2400)).unwrap();
    (c, expected, view, overlay)
}

/// T-20261222-03: 「个人修正」 moves the forecast before it has learned a battle, and that too has to be taken back.
#[test]
fn hidden_owner_reads_the_same_with_a_correction_that_has_learned_nothing() {
    if radar_model_sys::is_stub() { return; }
    use radar_core::plan_a::{seat::Session, Mode};
    let (c, expected, mut view, overlay) = all_hidden();
    let nothing_learned = std::env::temp_dir().join(format!("radar-hidden-none-{}", std::process::id()));
    let mut read = |personal| {
        let (map, session) = ("", Session::default());
        view.win = super::super::prediction_detail(Some(Mode::NoApi), &view, map, &session, personal, Some(&overlay)).0;
        let shown = overlay.local(&view, "", &c, &expected).unwrap();
        let shown: Value = serde_json::from_str(&shown).unwrap();
        [view.win.margin.unwrap(), shown["win"]["margin"].as_f64().unwrap()].map(|p| logit(p).unwrap())
    };
    let ([general, shown], [personal, shown_personal]) = (read(None), read(Some(nothing_learned.as_path())));
    assert!((personal - general).abs() > 0.01, "the correction moved nothing: {general} {personal}");
    assert!((shown_personal - shown).abs() < 1e-9, "{shown} {shown_personal}");
}

/// T-20261226-02: the forecast counts everyone as solo, the live number knows the divisions. What is taken back of the
/// personal correction is what the live number has of it.
#[test]
fn hidden_owner_in_a_division_has_that_divisions_correction_taken_back() {
    if radar_model_sys::is_stub() { return; }
    use radar_core::plan_a::{personal, seat, Mode};
    use radar_model_sys::{call, feed_op, op, Feed, FrameIn, FrameOut, FramePlayer, Personal, StepIn};
    let (c, expected, mut view, overlay) = all_hidden();
    let session = seat::Session::default();
    // battles learned, all in a division; each says little, or both corrections stand at the library's bound
    let mut me = Personal::new(Mode::NoApi.hyper());
    for i in 0..12 {
        let one = StepIn { adapter: me.pre, z: 2., won: true, cls: "Battleship".into(), in_div: true, worth: None, id: format!("battle-{i}") };
        me.pre = call::<_, (bool, personal::Adapter)>(op::STEP, &one).unwrap().1;
    }
    let n = me.pre.n_battles as f64;
    let data = std::env::temp_dir().join(format!("radar-hidden-division-{}", std::process::id()));
    std::fs::create_dir_all(&data).unwrap();
    personal::save(&me, &personal::for_source(&data, 900000001, true)).unwrap();
    view.win = super::super::prediction_detail(Some(Mode::NoApi), &view, "", &session, Some(&data), Some(&overlay)).0;
    std::fs::remove_dir_all(&data).unwrap();
    let solo = overlay.personal.get().unwrap();
    let forecast = |o: &Overlay| serde_json::from_str::<Value>(&o.local(&view, "", &c, &expected).unwrap()).unwrap()["win"]["margin"].as_f64().unwrap();
    let opening = forecast(&overlay);
    // the countdown as the model library reads it, the recorder with one mate
    let players: Vec<_> = view.allies.players.iter().map(|p| (p, 0)).chain(view.enemies.players.iter().map(|p| (p, 1))).collect();
    let account = |p: &battle::PlayerView| p.account_id.as_ref().unwrap().parse::<i64>().unwrap();
    let frame = FrameIn {
        stage: Some(1),
        my_team: Some(0),
        me: Some(1),
        group: vec![900000001, 900000002],
        players: (1..)
            .zip(&players)
            .map(|(id, (p, team))| FramePlayer {
                id,
                account: Some(account(p)),
                team: Some(*team),
                division: (id <= 2).then_some(1),
                max_hp: Some(60000),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let read = |adapters: Option<Personal>| {
        let mut feed = Feed::new().unwrap();
        assert!(feed.call::<_, bool>(feed_op::PLAN, &(Mode::NoApi.index(), true)).unwrap());
        let (seats, who) = (Vec::<(i64, radar_core::live::due::Seat)>::new(), Vec::<(i64, radar_core::live::alerts::Who)>::new());
        feed.call::<_, ()>(feed_op::PLAYERS, &(win::players(&view), seats, who)).unwrap();
        feed.call::<_, ()>(feed_op::PLAN_VIEW, &seat::plan_view(&view, &session)).unwrap();
        feed.call::<_, ()>(feed_op::PERSONAL, &adapters).unwrap();
        let out: FrameOut = feed.call(feed_op::FRAME, &frame).unwrap();
        (out.p.unwrap(), out.own.unwrap().with)
    };
    let ((p, with), (general, _)) = (read(Some(me)), read(None));
    // what this stands on: `own.with` is the number of the same frame without the correction
    assert!((with - general).abs() < 1e-12, "{with} {general}");
    let division = logit(p).unwrap() - logit(general).unwrap();
    assert!((division - solo.0).abs() > 0.02, "nothing to tell apart: {division} {}", solo.0);
    // an overlay told the division's correction outright
    let told = Overlay { mine: overlay.mine.clone(), ..Overlay::default() };
    told.personal.set(Some((division, n)));
    let shown = |o: &Overlay, p: f64, sec: Option<i32>, with: Option<f64>| {
        let line = json!({"live":{"p":p,"sec":sec,"own":{"with":with}}});
        let shown: Value = serde_json::from_str(&o.live(line.clone(), line.to_string()).0).unwrap();
        shown["live"]["p"].as_f64().unwrap()
    };
    // the countdown, the first two minutes, and after them, when a frame no longer has both numbers
    for (sec, with) in [(None, Some(with)), (Some(60), Some(with)), (Some(119), Some(with)), (Some(150), Some(0.9)), (Some(200), None)] {
        let (got, want) = (shown(&overlay, p, sec, with), shown(&told, p, sec, None));
        assert!((got - want).abs() < 1e-9, "{sec:?}: {got} {want}");
    }
    // the forecast keeps the correction it was made with
    assert_eq!(forecast(&overlay), opening);
}

/// A frame's two numbers are read only while the library still shows the one from before the battle.
#[test]
fn hidden_correction_is_locked_when_the_live_model_takes_over() {
    if radar_model_sys::is_stub() { return; }
    assert_eq!([0., 60., 119.].map(|s| model::number(34, &[s])), [0.; 3]);
    assert!(model::number(34, &[120.]) != 0.);
}

/// A recorder with a public profile keeps his correction, whoever else is hidden.
#[test]
fn hidden_estimates_of_others_take_no_correction_back() {
    if radar_model_sys::is_stub() { return; }
    let o = Overlay::default();
    o.reset_personal();
    let shown = |with: f64| -> Value {
        let line = json!({"live":{"p":0.6,"sec":30,"own":{"with":with}}});
        serde_json::from_str(&o.live(line.clone(), line.to_string()).0).unwrap()
    };
    assert_eq!(shown(0.5)["live"]["p"], 0.6);
    o.gap.set(0.2);
    assert!(shown(0.5)["live"]["p"].as_f64().unwrap() > 0.6);
    assert_eq!(shown(0.5)["live"]["p"], shown(0.6)["live"]["p"]);
}

fn sigmoid(z: f64) -> f64 {
    1. / (1. + (-z).exp())
}

/// What the overlay adds to an opening number of `z`, both in log odds.
fn opening_shift(o: &Overlay, (c, expected, view): (&Catalog, &ExpectedMap, &BattleView), z: f64) -> f64 {
    let mut view = view.clone();
    view.win.margin = Some(sigmoid(z));
    let shown = o.local(&view, &serde_json::to_string(&view).unwrap(), c, expected).unwrap();
    let shown: Value = serde_json::from_str(&shown).unwrap();
    logit(shown["win"]["margin"].as_f64().unwrap()).unwrap() - z
}

/// What it adds to a live number of `z` at `sec`.
fn live_shift(o: &Overlay, z: f64, sec: f64) -> f64 {
    let line = json!({"live":{"p":sigmoid(z),"sec":sec}});
    let shown: Value = serde_json::from_str(&o.live(line.clone(), line.to_string()).0).unwrap();
    logit(shown["live"]["p"].as_f64().unwrap()).unwrap() - z
}

#[test]
fn hidden_keeps_projection_bounded_when_profile_is_late() {
    if radar_model_sys::is_stub() { return; }
    let (c, expected, view, overlay) = all_hidden();
    let own = opening_shift(&overlay, (&c, &expected, &view), 0.);
    assert!(own.is_finite() && own > 0.);
    // bounded all the way, and gone well into the battle
    for sec in [0., 60., 180., 600., 1100.] {
        let x = live_shift(&overlay, 0.1, sec);
        assert!((-1e-9..=own + 1e-9).contains(&x), "{sec} {x} {own}");
    }
    assert!(live_shift(&overlay, 0.1, 1100.).abs() < 1e-9);
}
#[test]
fn hidden_projection_changes_win_only_and_fades_out() {
    if radar_model_sys::is_stub() { return; }
    let o = Overlay::default();
    o.gap.set(0.4);
    let p = o.adjust(0.5, 0.);
    assert!(p > 0.5);
    let fading: Vec<f64> = (0..20).map(|m| o.adjust(0.5, m as f64 * 60.)).collect();
    assert!(fading.windows(2).all(|w| w[1] <= w[0]) && fading[19] == 0.5, "{fading:?}");
    for sec in [None, Some(0), Some(1100)] {
        let line = json!({"live":{"p":0.5,"sec":sec,"own":{"with":0.5,"target":50000},"damage":33}});
        let mut projected: Value = serde_json::from_str(&o.live(line.clone(), line.to_string()).0).unwrap();
        let predicted = projected["live"]["p"].as_f64().unwrap();
        if sec.is_none_or(|s| s == 0) {
            assert!((predicted - p).abs() < 1e-12);
        }
        if sec == Some(1100) {
            assert_eq!(predicted, 0.5);
        }
        projected["live"]["p"] = 0.5.into();
        assert_eq!(projected, line);
    }
    assert_eq!(o.adjust(1., 30.), 1.);
    assert_eq!(o.adjust(0., 30.), 0.);
}

/// The joint model's readings move together: number, curve, countdown and the opening parts, which still add up.
#[test]
fn hidden_estimates_move_every_joint_reading_and_plan_as_correction_does_not() {
    if radar_model_sys::is_stub() { return; }
    let parts = crate::opening::Opening { p: 0.5, classes: vec![("Battleship".into(), 3.), ("Cruiser".into(), -5.)], rest: 2., joint: true, personal: 0. };
    let raw = JointDisplay {
        active: true,
        p: Some(0.5),
        display_p: Some(0.5),
        opening: Some(0.5),
        preview: Some(0.5),
        curve: vec![(0, 0, 0.5, 0.5), (30, 0, 0.5, 0.5)],
        parts: Some(parts),
        ..Default::default()
    };
    let o = Overlay::default();
    assert_eq!(o.joint(raw.clone()), raw);
    o.gap.set(0.4);
    let j = o.joint(raw.clone());
    let opening = o.adjust(0.5, 0.);
    assert!(opening > 0.5);
    assert_eq!((j.opening, j.preview, j.curve[0].3), (Some(opening), Some(opening), opening));
    assert_eq!(j.display_p, Some(j.curve[1].3));
    assert_eq!((j.p, j.curve[1].2, j.rev), (Some(0.5), 0.5, raw.rev));
    let parts = j.parts.clone().unwrap();
    assert_eq!(parts.p, opening);
    let sum: f64 = parts.classes.iter().map(|c| c.1).sum::<f64>() + parts.rest;
    assert!((0.5 + sum / 100. - parts.p).abs() < 1e-9, "{parts:?}");
    // 胜率解读 is of the number on screen: what the estimates add stands beside its ten amounts, a change still adds up
    let stand = |p| Stand { t: 30, p, amounts: [0.; 10], hidden: 0., personal: 0., since: None, lineup: 0., alive: [12; 2], score: [0; 2], held: vec![], fronts: [[0; 3]; 2], past: vec![] };
    let window = Window { from: 0, t: 30, p: [48., 50.], main: None, parts: vec![], rest: 2. };
    let story = Story { t: 30, window: Some(window), stand: Some(stand(50.)), origin: Some(Source { stand: stand(50.), seats: vec![] }), ..Default::default() };
    let told = std::sync::Arc::new(story);
    let seen = o.joint(JointDisplay { story: Some(told.clone()), ..raw.clone() });
    let s = seen.story.unwrap();
    for x in [s.stand.as_ref().unwrap(), &s.origin.as_ref().unwrap().stand] {
        assert!((x.p - seen.display_p.unwrap() * 100.).abs() < 1e-9 && x.hidden > 0.);
        assert!((50. + x.amounts.iter().sum::<f64>() + x.hidden - x.p).abs() < 1e-9);
    }
    let w = s.window.as_ref().unwrap();
    assert!((w.p[1] - w.p[0] - w.rest).abs() < 1e-9 && w.p[0] > 48. && (w.p[1] - seen.display_p.unwrap() * 100.).abs() < 1e-9);
    assert_eq!(told.stand.as_ref().unwrap().p, 50., "the runner's own is left as it is");
    // the joint numbers never had one, so none comes off (T-20261222-03)
    o.mine.set(Some(0.2));
    let own = o.joint(raw.clone());
    assert!(own.display_p > j.display_p);
    o.personal(0.6, Some(0.5), 3.);
    assert_eq!(o.joint(raw.clone()), own);
    // faded out well into the battle
    let late = JointDisplay { curve: vec![(1100, 0, 0.5, 0.5)], ..raw };
    assert_eq!(o.joint(late).display_p, Some(0.5));
}

#[test]
fn level_display_preserves_separate_seats_when_their_sum_cancels() {
    if radar_model_sys::is_stub() { return; }
    let (c, expected, view, o) = all_hidden();
    o.server.set(vec![(900000002, 0.12), (900000101, -0.12)]).unwrap();
    let raw = serde_json::to_string(&view).unwrap();
    let ui: Value = serde_json::from_str(&o.local(&view, &raw, &c, &expected).unwrap()).unwrap();
    let find = |side: &str, id: &str| ui[side]["players"].as_array().unwrap().iter()
        .find(|p| p["account_id"] == id).unwrap()["level_bias"].as_f64();
    assert_eq!(find("allies", "900000002"), Some(0.12));
    assert_eq!(find("enemies", "900000101"), Some(-0.12));
    assert!(!raw.contains("level_bias"));
    let raw = json!({"live":{"sec":200.0,"p":0.5,"players":[],"ship_weights":[{"account":900000101,"dp":0.05}]}});
    let shown: Value = serde_json::from_str(&o.live(raw.clone(),raw.to_string()).0).unwrap();
    assert_eq!(shown["live"]["level_base"],0.5);
    assert_eq!(shown["live"]["ship_weights"],raw["live"]["ship_weights"]);
    assert!(raw["live"]["level_base"].is_null());
}

/// kept; and only while he is afloat.
#[test]
fn what_the_server_says_of_each_moves_every_number_shown_until_he_sinks() {
    if radar_model_sys::is_stub() {
        return;
    }
    let (c, expected, view, overlay) = all_hidden();
    let own = opening_shift(&overlay, (&c, &expected, &view), 0.);
    overlay.gap.set(0.2);
    assert!(!overlay.late());
    overlay.server.set(vec![(900000002, -0.1), (900000101, -0.2)]).unwrap();
    assert!(overlay.late());
    let with = opening_shift(&overlay, (&c, &expected, &view), 0.);
    assert!((with - (own - 0.3)).abs() < 1e-9, "beside the recorder's own part, instead of the others': {with}");
    assert!(!overlay.late() && overlay.gap.get() == 0.);
    // the live line that tells of a ship sunk no longer has its player's part, and later ones neither
    let line = |sec: f64, sunk: Option<i64>| json!({"live": {"p": 0.5, "sec": sec, "players": [{"account": 900000101, "sunk": sunk}, {"account": null, "sunk": null}]}});
    let moved = |l: Value| logit(serde_json::from_str::<Value>(&overlay.live(l.clone(), l.to_string()).0).unwrap()["live"]["p"].as_f64().unwrap()).unwrap();
    assert!((moved(line(400., None)) + 0.3).abs() < 1e-9, "whole for as long as they are afloat");
    assert!((moved(line(410., Some(405))) + 0.1).abs() < 1e-9);
    assert!((moved(line(420., None)) + 0.1).abs() < 1e-9);
    assert!((overlay.told(404.) + 0.3).abs() < 1e-9, "what was shown before stays as it was");

    let o = Overlay::default();
    let stand = |t: i32| Stand { t, p: 60.0, amounts: [10., 0., 0., 0., 0., 0., 0., 0., 0., 0.], hidden: 0., personal: 0., since: None, lineup: 0.0, alive: [12, 12], score: [0, 0], held: vec![], fronts: [[0, 0, 0], [0, 0, 0]], past: vec![] };
    let window = Window { from: 300, t: 600, p: [50.0, 60.0], main: None, parts: vec![], rest: 10.0 };
    let story = Story { t: 300, window: Some(window), stand: Some(stand(300)), ..Default::default() };
    let raw = JointDisplay {
        rev: 7,
        active: true,
        p: Some(0.6),
        display_p: Some(0.6),
        opening: Some(0.6),
        preview: Some(0.6),
        curve: vec![(60, 0, 0.6, 0.6), (300, 0, 0.6, 0.6)],
        parts: Some(crate::opening::Opening { p: 0.6, classes: vec![("Cruiser".into(), 4.)], rest: 6., joint: true, personal: 0. }),
        story: Some(Arc::new(story)),
        ..Default::default()
    };
    assert_eq!(o.joint(raw.clone()), raw, "nothing said, nothing moved");
    o.server.set(vec![(1, 0.7), (2, -0.2)]).unwrap();
    let before_sunk = o.joint(raw.clone());
    assert_eq!(before_sunk.rev, 8);
    o.sunk.borrow_mut().insert(1, 300.);
    let j = o.joint(raw.clone());
    let at = |d: f64| shift(0.6, d);
    assert_eq!((j.rev, j.p), (9, raw.p), "the model's own raw p stays");
    let third = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a}, not {b}");
    third(j.opening.unwrap(), at(0.5));
    third(j.preview.unwrap(), at(0.5));
    third(j.curve[0].3, at(0.5));
    third(j.curve[1].3, at(-0.2));
    assert_eq!((j.curve[0].2, j.display_p), (0.6, Some(j.curve[1].3)));
    let parts = j.parts.unwrap();
    third(parts.p, at(0.5));
    third(50. + parts.classes[0].1 + parts.rest, 100. * parts.p);
    let story = j.story.unwrap();
    let (s, w) = (story.stand.as_ref().unwrap(), story.window.as_ref().unwrap());
    third(s.p, 100. * at(-0.2));
    third(50. + s.amounts.iter().sum::<f64>() + s.hidden, s.p);
    third(w.p[1], 100. * at(-0.2));
    third(w.rest, w.p[1] - w.p[0]);
}



struct OwnFolder(PathBuf);
impl Drop for OwnFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
impl OwnFolder {
    const ID: &str = "20261221_010000";
    fn new(tag: &str, strong: bool) -> Self {
        let dir = std::env::temp_dir().join(format!("radar-own-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (rank, damage, kills) = if strong { (1, 120_000, 3) } else { (12, 10_000, 0) };
        let row = |i: u32| json!({"id":format!("202612{:02}_{:02}0000", 1 + i / 20, i % 20),"start":"","mode":"pvp","version":"15.11","map":"","ship":"10",
            "win":strong,"draw":false,"duration":900,"damage":damage,"xp":1000,"xpw":1500,"kills":kills,"alive":true,"life":900,"shots":50,"hits":20,
            "div":1,"kills_by":{},"rank":rank,"team_n":12,"left":[1,1],"lost7":[0,0],"region":"EU","account":900000001});
        std::fs::write(dir.join("recent.jsonl"), (0..30).map(|i| format!("{}\n", row(i))).collect::<String>()).unwrap();
        Self(dir)
    }
    fn plain(&self) -> Overlay {
        Overlay::new(Some(Arc::new(Recent::open(Store::open(self.0.join("recent.jsonl"))))), HashMap::new(), "")
    }
    fn overlay(&self) -> Overlay {
        self.plain().with_own(Self::ID.into(), &self.0, false)
    }
    fn openings(&self) -> HashMap<String, f64> {
        recorder::openings(&self.0.join(recorder::FILE))
    }
}
fn own_view() -> (Catalog, ExpectedMap, BattleView) {
    let (c, _, mut view, _) = all_hidden();
    view.win.margin = Some(0.5);
    (c, [("10".to_owned(), Expected { damage: 60000., frags: 1., win_rate: 50. })].into(), view)
}
fn open_profile(view: &mut BattleView, win_rate: f64) {
    let me = &mut view.allies.players[0];
    me.status = Status::Ready;
    me.overall = Some(battle::Overall { battles: 1000, win_rate, avg_damage: 50000., survival: 40., pr: None, solo_battles: 0, solo_win_rate: None, avg_tier: None, avg_xp: None, div2_battles: None, div2_win_rate: None, div3_battles: None, div3_win_rate: None, battles_band: 0, win_rate_band: 0, damage_band: None, pr_band: None });
}
fn own_display(sec: i32) -> JointDisplay {
    let stand = |t| Stand { t, p: 60., amounts: [10., 0., 0., 0., 0., 0., 0., 0., 0., 0.], hidden: 0., personal: 0., since: None, lineup: 0., alive: [12; 2], score: [0; 2], held: vec![], fronts: [[0; 3]; 2], past: vec![] };
    let window = Window { from: 30, t: sec, p: [60., 60.], main: None, parts: vec![], rest: 0. };
    let story = Story { t: sec, window: Some(window), stand: Some(stand(sec)), origin: Some(Source { stand: stand(30), seats: vec![] }), ..Default::default() };
    JointDisplay {
        rev: 5,
        active: true,
        p: Some(0.6),
        display_p: Some(0.6),
        opening: Some(0.6),
        preview: Some(0.6),
        curve: vec![(30, 0, 0.6, 0.6), (sec, 0, 0.6, 0.6)],
        parts: Some(crate::opening::Opening { p: 0.6, classes: vec![("Cruiser".into(), 4.)], rest: 6., joint: true, personal: 0. }),
        story: Some(Arc::new(story)),
        ..Default::default()
    }
}

/// The user, 2026-12-26: "要加，先修问题". It is in every joint number shown, on a line of its own, and all still adds up with the
#[test]
fn the_users_own_battles_move_every_joint_number_shown_and_it_all_adds_up() {
    if radar_model_sys::is_stub() { return; }
    use radar_core::live::away::{self, Away};
    let third = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a}, not {b}");
    for (tag, strong, open) in [("strong", true, false), ("weak", false, false), ("open", true, true)] {
        let folder = OwnFolder::new(tag, strong);
        let (c, expected, mut view) = own_view();
        if open {
            open_profile(&mut view, 50.);
        }
        let (plain, o) = (folder.plain(), folder.overlay());
        let raw = serde_json::to_string(&view).unwrap();
        let read = |o: &Overlay| {
            let live = json!({"live": {"p": 0.5, "sec": 30.}});
            (o.local(&view, &raw, &c, &expected).unwrap(), o.live(live.clone(), live.to_string()))
        };
        assert_eq!(read(&plain), read(&o), "Plan A's numbers have their own correction");
        for x in [&plain, &o] {
            x.server.set(vec![(900000002, 0.2), (900000101, -0.1)]).unwrap();
        }
        let gone = vec![Away { account: 900000102, ally: false, from: 100, to: None, back: false }];
        for (sec, there) in [(200, true), (700, false)] {
            let mut given = own_display(sec);
            for c in &mut given.curve {
                c.3 = away::moved(c.2, away::shift(&gone, c.0.into()));
            }
            (given.display_p, given.away) = (Some(given.curve[1].3), gone.clone());
            let (without, with) = (plain.joint(given.clone()), o.joint(given.clone()));
            let up = |a: f64, b: f64| if strong { a > b } else { a < b };
            assert!(up(with.opening.unwrap(), without.opening.unwrap()) && up(with.preview.unwrap(), without.preview.unwrap()));
            assert!(up(with.curve[0].3, without.curve[0].3) && with.display_p == Some(with.curve[1].3));
            assert!(if there { up(with.display_p.unwrap(), without.display_p.unwrap()) } else { with.display_p == without.display_p });
            assert_eq!((with.p, with.curve[0].2, with.curve[1].2), (Some(0.6), 0.6, 0.6));
            let parts = with.parts.as_ref().unwrap();
            assert!(parts.p == with.opening.unwrap() && up(parts.personal, 0.));
            third(50. + parts.classes[0].1 + parts.rest + parts.personal, 100. * parts.p);
            third(parts.rest, without.parts.as_ref().unwrap().rest);
            let story = with.story.as_ref().unwrap();
            for s in [story.stand.as_ref().unwrap(), &story.origin.as_ref().unwrap().stand] {
                third(50. + s.amounts.iter().sum::<f64>() + s.hidden + s.personal, s.p);
                let shown = with.curve.iter().find(|c| c.0 == s.t).unwrap().3;
                third(away::moved(s.p / 100., away::shift(&gone, s.t.into())), shown);
                assert_eq!(s.personal != 0., s.t == 30 || there);
            }
            let w = story.window.as_ref().unwrap();
            third(w.rest, w.p[1] - w.p[0]);
        }
    }
}

/// The user, 2026-12-26: "隐藏玩家和个人估计会重复计算，这点应该修". The same battles make the estimate of his hidden record and the
/// correction: that has only what the estimate has not said.
#[test]
fn a_hidden_record_and_the_correction_do_not_say_the_same_twice() {
    if radar_model_sys::is_stub() { return; }
    let folder = OwnFolder::new("twice", true);
    let (c, expected, view) = own_view();
    let o = folder.overlay();
    o.local(&view, "", &c, &expected).unwrap();
    let part = || o.own_battles.as_ref().unwrap().part.get().unwrap();
    let alone = |estimate| {
        let who = recorder::Who { region: view.region, account: 900000001, win_rate: None, estimate };
        o.history.as_ref().unwrap().with_rows(|rows| recorder::correction(who, false, OwnFolder::ID, rows, |_| false, &HashMap::new(), &expected))
    };
    let (first, added) = (part(), logit(o.local_moved(0.5, 0., (0., 0.))).unwrap());
    let pr = o.own.borrow().as_ref().unwrap().2.unwrap().pr;
    assert!(added > 0. && o.mine.get().is_some());
    assert!(first < alone(None) - 0.01, "{first} {}", alone(None));
    assert!((first - alone(Some((pr, added)))).abs() < 1e-12);
    // the server puts him lower than these battles do, and says so late: the estimate goes down, more is left to add
    o.self_prior.set((RecordingSeat { id: 900000001, class: ShipClass::Bb }, 1200)).unwrap();
    assert!(o.late());
    o.local(&view, "", &c, &expected).unwrap();
    let now = logit(o.local_moved(0.5, 0., (0., 0.))).unwrap();
    assert!(now < added && part() > first, "{added} {now}, {first} {}", part());
}

/// The user, 2026-12-26: "服务器下发的修正和这个重复吗". The server leaves the recorder out; one that did not would count him twice.
#[test]
fn the_servers_number_never_has_the_recorder_in_it() {
    let said = || (vec![1, 2, 3, 4], vec![0.1, 0.2, 0.3, 0.4]);
    let ((ids, bias), (again, same)) = (said(), said());
    assert_eq!(biases(ids, bias, 2, Some(2)), [(1, 0.1), (3, -0.3), (4, -0.4)]);
    assert_eq!(biases(again, same, 2, None), [(1, 0.1), (2, 0.2), (3, -0.3), (4, -0.4)]);
}

/// M2 of the review of 2026-12-26: one place that showed the joint numbers past the overlay lost every estimate for a frame.
#[test]
fn every_joint_number_shown_goes_through_the_overlay() {
    let source = include_str!("../../one_battle.rs");
    let shown: Vec<_> = source.lines().map(str::trim).filter(|l| l.contains(".joint = ") && !l.starts_with("//")).collect();
    assert!(shown.len() >= 5 && shown.iter().all(|l| l.contains(".joint = hidden.joint(")), "{shown:#?}");
}

#[test]
fn whose_joint_number_has_the_correction() {
    if radar_model_sys::is_stub() { return; }
    let folder = OwnFolder::new("whose", true);
    let (c, expected, view) = own_view();
    let personal = |o: &Overlay, v: &BattleView| {
        o.local(v, "", &c, &expected).unwrap();
        o.joint(own_display(60)).parts.unwrap().personal
    };
    assert!(personal(&folder.overlay(), &view) > 0.);
    assert_eq!(personal(&folder.plain(), &view), 0., "个人修正 off");
    let no = |f: fn(&mut BattleView)| {
        let mut v = view.clone();
        f(&mut v);
        assert_eq!(personal(&folder.overlay(), &v), 0.);
    };
    no(|v| v.mode = "ranked".into());
    no(|v| v.mode = "clan".into());
    no(|v| v.allies.players[0].account_id = Some("900000009".into())); // another account of his, not shared
    no(|v| v.allies.players[0].is_self = false);
    no(|v| v.allies.players[1].is_self = true);
    no(|v| v.allies.players[0].status = Status::Unavailable);
    no(|v| v.allies.players[0].ship.stand_in = Some("x".into()));
    let mut other = view.clone();
    other.allies.players[0].account_id = Some("900000009".into());
    let shared = folder.plain().with_own(OwnFolder::ID.into(), &folder.0, true);
    assert!(personal(&shared, &other) > 0., "共享个人修正");
    // his own record comes late: the same numbers of the model are other ones on screen, which the window is told
    let (mut late, o) = (view.clone(), folder.overlay());
    late.allies.players[0].status = Status::Unavailable;
    assert_eq!(personal(&o, &late), 0.);
    let before = o.joint(own_display(400));
    open_profile(&mut late, 50.);
    assert!(personal(&o, &late) > 0.);
    let after = o.joint(own_display(400));
    assert!(after.rev != before.rev && after.display_p > before.display_p);
    assert_eq!(o.joint(own_display(400)).rev, after.rev);
}

/// What the results are held against: once a battle, from 2:00 on, with a hidden profile only, and without what 个人修正 and the
/// estimate of the user's own record add.
#[test]
fn the_opening_is_kept_once_and_tried_again_when_it_cannot_be() {
    if radar_model_sys::is_stub() { return; }
    let folder = OwnFolder::new("kept", true);
    let (c, expected, mut view) = own_view();
    let file = folder.0.join(recorder::FILE);
    let o = folder.overlay();
    o.server.set(vec![(900000002, 0.3)]).unwrap();
    o.local(&view, "", &c, &expected).unwrap();
    o.joint(own_display(119));
    assert!(!file.exists());
    std::fs::create_dir(&file).unwrap(); // cannot be written
    let shown = o.joint(own_display(120)).display_p;
    assert!(shown.is_some() && folder.openings().is_empty());
    std::fs::remove_dir(&file).unwrap();
    o.joint(own_display(130));
    let kept = folder.openings();
    assert!(kept.len() == 1 && (kept[OwnFolder::ID] - shift(0.6, 0.3)).abs() < 1e-9, "{kept:?}");
    assert!(shown.unwrap() > shift(0.6, 0.3) + 0.01);
    // the radar opened again in the same battle, with no opening to go by
    let again = folder.overlay();
    again.local(&view, "", &c, &expected).unwrap();
    again.joint(own_display(300));
    assert_eq!(folder.openings(), kept);
    std::fs::remove_file(&file).unwrap();
    let late = JointDisplay { opening: None, parts: None, curve: vec![(300, 0, 0.6, 0.6)], ..own_display(300) };
    let o = folder.overlay();
    o.local(&view, "", &c, &expected).unwrap();
    o.joint(late);
    assert!(!file.exists(), "a chance of 5:00 is no opening");
    // an open profile leaves none
    open_profile(&mut view, 50.);
    let o = folder.overlay();
    o.local(&view, "", &c, &expected).unwrap();
    o.joint(own_display(300));
    assert!(!file.exists());
}

#[test]
fn hidden_prior_pov_is_the_unique_live_recording_seat() {
    if radar_model_sys::is_stub() { return; }
    use super::super::Roster;
    let c = Catalog::load(None);
    let mut arena: radar_core::arena::Arena = serde_json::from_value(json!({
        "matchGroup":"pvp","playerName":"Recorder","vehicles":[
            {"id":1,"relation":1,"name":"Ally","shipId":7},
            {"id":2,"relation":0,"name":"Recorder","shipId":4276041424u64},
            {"id":3,"relation":2,"name":"Enemy","shipId":9}]
    }))
    .unwrap();
    let mut ids = std::collections::HashMap::from([
        ("Ally".into(), Roster { human: Some(900000001), ..Default::default() }),
        ("Recorder".into(), Roster { human: Some(900000002), ..Default::default() }),
        ("Enemy".into(), Roster { human: Some(900000003), ..Default::default() }),
    ]);
    assert_eq!(recording_account(&arena, &ids, Region::Eu, true, &c), Some(RecordingSeat { id: 900000002, class: ShipClass::Bb }));
    assert_eq!(recording_account(&arena, &ids, Region::Eu, false, &c), None);
    assert_eq!(recording_account(&arena, &ids, Region::Na, true, &c), None);
    arena.vehicles[0].relation = 0;
    assert_eq!(recording_account(&arena, &ids, Region::Eu, true, &c), None);
    arena.vehicles[0].relation = 1;
    arena.player_name = Some("Ally".into());
    assert_eq!(recording_account(&arena, &ids, Region::Eu, true, &c), None);
    arena.player_name = None;
    arena.match_group = Some("ranked".into());
    assert_eq!(recording_account(&arena, &ids, Region::Eu, true, &c), None);
    arena.match_group = Some("pvp".into());
    ids.remove("Recorder");
    assert_eq!(recording_account(&arena, &ids, Region::Eu, true, &c), None);
}

#[test]
fn transient_missing_own_with_before_takeover_preserves_aboard() {
    if radar_model_sys::is_stub() { return; }
    let o = Overlay::default();
    o.mine.set(Some(0.35));
    o.personal.set(Some((0.08, 12.)));
    let (p, with) = (sigmoid(0.5), sigmoid(0.2)); // division correction = +0.30 != solo 0.08
    let shown = |o: &Overlay, line: Value| -> f64 {
        serde_json::from_str::<Value>(&o.live(line.clone(), line.to_string()).0).unwrap()["live"]["p"].as_f64().unwrap()
    };
    let expected = Overlay::default();
    expected.mine.set(Some(0.35));
    expected.personal.set(Some((0.30, 12.)));

    let first = shown(&o, json!({"live":{"p":p,"sec":60,"own":{"with":with}}}));
    assert!((o.aboard.get().unwrap() - 0.30).abs() < 1e-12);
    // Transient frame before sec == 120 without own.with must keep previously captured aboard.
    let missing = shown(&o, json!({"live":{"p":p,"sec":90}}));
    assert!((o.aboard.get().unwrap() - 0.30).abs() < 1e-12);
    assert!((missing - shown(&expected, json!({"live":{"p":p,"sec":90}}))).abs() < 1e-9, "{first} {missing}");
    // At sec == 120, carried locks in the preserved aboard rather than falling back to solo 0.08.
    let locked = shown(&o, json!({"live":{"p":p,"sec":120}}));
    assert!((locked - shown(&expected, json!({"live":{"p":p,"sec":120}}))).abs() < 1e-9);
}

#[test]
fn reset_personal_clears_aboard() {
    if radar_model_sys::is_stub() { return; }
    let o = Overlay::default();
    o.mine.set(Some(0.35));
    o.personal.set(Some((0.08, 12.)));
    let (p, with) = (sigmoid(0.5), sigmoid(0.2));
    let _ = o.live(json!({"live":{"p":p,"sec":60,"own":{"with":with}}}), String::new());
    assert!(o.aboard.get().is_some());

    o.reset_personal();
    assert_eq!(o.aboard.get(), None);
    let fresh = Overlay::default();
    fresh.mine.set(Some(0.35));
    fresh.reset_personal();
    let line = json!({"live":{"p":p,"sec":90}});
    assert_eq!(o.live(line.clone(), line.to_string()).0, fresh.live(line.clone(), line.to_string()).0);
}

#[test]
fn late_self_prior_bumps_joint_rev_without_server() {
    if radar_model_sys::is_stub() { return; }
    let (c, expected, view, _) = all_hidden();
    let o = Overlay::new(None, HashMap::new(), "");
    let raw = JointDisplay {
        rev: 5,
        active: true,
        p: Some(0.5),
        display_p: Some(0.5),
        opening: Some(0.5),
        curve: vec![(30, 0, 0.5, 0.5)],
        ..Default::default()
    };
    let before = o.joint(raw.clone());
    assert_eq!(before.rev, 5);

    let seat = RecordingSeat { id: 900000001, class: ShipClass::Bb };
    o.self_prior.set((seat, 2400)).unwrap();
    let mut v = view;
    v.win.margin = Some(0.5);
    let _ = o.local(&v, "", &c, &expected).unwrap();
    assert!(o.server.get().is_none());

    let after = o.joint(raw.clone());
    assert!(after.rev > before.rev, "expected rev bump on late self_prior: {} -> {}", before.rev, after.rev);
    assert!(after.display_p > before.display_p);
}

#[test]
fn newly_sunk_ship_signals_joint_refresh_and_updates_state_even_without_advance_joint() {
    let o = Overlay::default();
    o.server.set(vec![(1, 0.7), (2, -0.2)]).unwrap();
    let raw = JointDisplay {
        rev: 7,
        active: true,
        p: Some(0.6),
        display_p: Some(0.6),
        opening: Some(0.6),
        curve: vec![(60, 0, 0.6, 0.6), (300, 0, 0.6, 0.6)],
        ..Default::default()
    };
    let mut state = crate::serve::Served { joint: o.joint(raw.clone()), ..Default::default() };
    let rev_afloat = state.joint.rev;
    let p_afloat = state.joint.display_p.unwrap();

    // Alive line does not trigger a joint refresh.
    let alive = json!({"live": {"p": 0.6, "sec": 295, "players": [{"account": 1, "sunk": null}]}});
    let (_, changed) = o.live(alive.clone(), alive.to_string());
    assert!(!changed);

    // Sunk line triggers a joint refresh even when advance_joint returns false (raw JointDisplay unchanged).
    let sunk = json!({"live": {"p": 0.6, "sec": 305, "players": [{"account": 1, "sunk": 300}]}});
    let (_, changed) = o.live(sunk.clone(), sunk.to_string());
    assert!(changed);
    let joint_next = changed.then(|| raw.clone());
    super::super::apply_live_joint(&mut state, &o, joint_next);
    assert!(state.joint.rev > rev_afloat, "rev did not advance: {rev_afloat} -> {}", state.joint.rev);
    assert!(state.joint.display_p.unwrap() < p_afloat, "sunk ally bias not removed");
    assert!((state.joint.display_p.unwrap() - shift(0.6, -0.2)).abs() < 1e-12);

    // Repeating the same sunk ship on a later line does not spuriously re-trigger.
    let repeat = json!({"live": {"p": 0.6, "sec": 310, "players": [{"account": 1, "sunk": 300}]}});
    let (_, changed) = o.live(repeat.clone(), repeat.to_string());
    assert!(!changed);

    // Without server bias, sinking a ship does not trigger a joint refresh.
    let no_server = Overlay::default();
    let (_, changed) = no_server.live(sunk.clone(), sunk.to_string());
    assert!(!changed);
}

#[test]
fn hidden_aboard_survives_missing_own_and_invalid_values_across_lock() {
    let (solo, div1, div2, n) = (0.05, 0.35, 0.28, 12.);
    let o = Overlay::default();
    o.mine.set(Some(0.4));
    o.personal(sigmoid(solo), Some(0.5), n);
    if radar_model_sys::is_stub() {
        // A displayed probability cannot imply a private division adjustment.
        for own in [json!({"with": 0.5}), Value::Null, json!({"with": -1.0})] {
            let line = json!({"live":{"p":0.7,"sec":30,"own":own}});
            let raw = line.to_string();
            assert_eq!(o.live(line, raw.clone()), (raw, false));
            assert!(o.aboard.get().is_none());
        }
        assert!(o.personal.get().is_none());
        return;
    }

    let reference = |delta: f64| {
        let r = Overlay { mine: o.mine.clone(), ..Overlay::default() };
        r.personal.set(Some((delta, n)));
        r
    };
    let (ref1, ref2, ref_solo) = (reference(div1), reference(div2), reference(solo));
    let shown = |ov: &Overlay, line: Value| -> f64 {
        serde_json::from_str::<Value>(&ov.live(line.clone(), line.to_string()).0).unwrap()["live"]["p"]
            .as_f64()
            .unwrap()
    };

    let base = 0.1;
    let p1 = sigmoid(base + div1);
    let with1 = sigmoid(base);
    let good1 = json!({"live":{"p":p1,"sec":30,"own":{"with":with1}}});
    assert!((shown(&o, good1) - shown(&ref1, json!({"live":{"p":p1,"sec":30}}))).abs() < 1e-12);
    assert!((o.aboard.get().unwrap() - div1).abs() < 1e-12);

    // Pre-2:00 frames with null/non-object own, missing/string/null/out-of-range own.with, or invalid p must not clear aboard.
    for bad in [
        json!({"live":{"p":p1,"sec":60,"own":null}}),
        json!({"live":{"p":p1,"sec":65,"own":123}}),
        json!({"live":{"p":p1,"sec":70,"own":{}}}),
        json!({"live":{"p":p1,"sec":72,"own":{"with":"str"}}}),
        json!({"live":{"p":p1,"sec":75,"own":{"with":Value::Null}}}),
        json!({"live":{"p":p1,"sec":80,"own":{"with":0.0}}}),
        json!({"live":{"p":p1,"sec":82,"own":{"with":-0.5}}}),
        json!({"live":{"p":p1,"sec":84,"own":{"with":1.5}}}),
        json!({"live":{"p":p1,"sec":85,"own":{"with":1.0}}}),
    ] {
        let sec = bad["live"]["sec"].as_i64().unwrap();
        let got = shown(&o, bad);
        let want = shown(&ref1, json!({"live":{"p":p1,"sec":sec}}));
        let solo_p = shown(&ref_solo, json!({"live":{"p":p1,"sec":sec}}));
        assert!((got - want).abs() < 1e-12, "sec={sec}: got {got}, want {want}");
        assert!((got - solo_p).abs() > 1e-4, "sec={sec}: fell back to solo {solo_p}");
        assert!((o.aboard.get().unwrap() - div1).abs() < 1e-12);
    }
    for bad_p in [
        json!({"live":{"p":0.0,"sec":86,"own":{"with":with1}}}),
        json!({"live":{"p":1.0,"sec":87,"own":{"with":with1}}}),
        json!({"live":{"p":Value::Null,"sec":88,"own":{"with":with1}}}),
    ] {
        let raw = bad_p.to_string();
        assert_eq!(o.live(bad_p, raw.clone()).0, raw);
        assert!((o.aboard.get().unwrap() - div1).abs() < 1e-12);
    }
    assert!(o.in_frame(&json!({"own":{"with":with1}}), f64::NAN, 89.).is_some());
    assert!((o.aboard.get().unwrap() - div1).abs() < 1e-12);

    // A later valid frame before 2:00 still updates aboard, and a broken frame right before 120s preserves it.
    let p2 = sigmoid(base + div2);
    let good2 = json!({"live":{"p":p2,"sec":95,"own":{"with":with1}}});
    assert!((shown(&o, good2) - shown(&ref2, json!({"live":{"p":p2,"sec":95}}))).abs() < 1e-12);
    assert!((o.aboard.get().unwrap() - div2).abs() < 1e-12);
    let broken_119 = json!({"live":{"p":p2,"sec":119,"own":null}});
    assert!((shown(&o, broken_119) - shown(&ref2, json!({"live":{"p":p2,"sec":119}}))).abs() < 1e-12);

    // Crossing 120s latches the last valid division delta (div2), ignoring both post-120 own.with and solo fallback.
    for (sec, own) in [(120, json!({"with":0.9})), (150, Value::Null)] {
        let got = shown(&o, json!({"live":{"p":p2,"sec":sec,"own":own}}));
        let want = shown(&ref2, json!({"live":{"p":p2,"sec":sec}}));
        let solo_p = shown(&ref_solo, json!({"live":{"p":p2,"sec":sec}}));
        assert!((got - want).abs() < 1e-12, "sec={sec}: got {got}, want {want}");
        assert!((got - solo_p).abs() > 1e-4, "sec={sec}: latched solo {solo_p}");
    }
    let Some((latched, latched_n)) = o.carried.get().copied().flatten() else {
        panic!("carried must latch division correction");
    };
    assert!((latched - div2).abs() < 1e-12 && latched_n == n);
}

#[test]
fn hidden_live_guards_non_finite_prob_stale_ready_aboard_and_unseparable_personal() {
    // Non-finite `moved()` output must return `raw` verbatim rather than writing JSON `null` to `live.p`.
    let nan_gap = Overlay::new(None, HashMap::new(), "");
    nan_gap.gap.set(f64::NAN);
    let line = json!({"live":{"p":0.5,"sec":30}});
    let raw = "verbatim-non-finite".to_owned();
    assert_eq!(nan_gap.live(line, raw.clone()).0, raw);

    // While `personal == Some((0., 0.))` (e.g. cached public recorder with another hidden peer), public `own.with`
    // must not pollute `aboard` if the recorder later refreshes to `Status::Hidden` before 2:00.
    let (solo, pub_delta, n) = (-0.12, 0.30, 12.);
    let stale = Overlay::new(None, HashMap::new(), "");
    stale.gap.set(0.2);
    let pub_frame = json!({"live":{"p":sigmoid(0.1 + pub_delta),"sec":30,"own":{"with":sigmoid(0.1)}}});
    let _ = stale.live(pub_frame.clone(), pub_frame.to_string());
    assert!(stale.aboard.get().is_none());
    stale.personal(sigmoid(solo), Some(0.5), n);
    stale.mine.set(Some(0.4));
    let at_120 = json!({"live":{"p":0.55,"sec":120,"own":null}});
    let shown = stale.live(at_120.clone(), at_120.to_string());
    if radar_model_sys::is_stub() {
        assert_eq!(shown, (at_120.to_string(), false));
        assert!(stale.personal.get().is_none() && stale.carried.get().is_none());
        assert!(stale.aboard.get().is_none());
        return;
    }
    let (latched, latched_n) = stale.carried.get().copied().flatten().unwrap();
    assert!((latched - solo).abs() < 1e-12 && latched_n == n);

    // When `personal` is `None` at 2:00 (unseparable base), `carried` locks `None` so a post-2:00 `reset_personal`
    // on `legacy_fallback` cannot falsely latch `(0., 0.)` and double-count `mine`.
    let unsep = Overlay::new(None, HashMap::new(), "");
    unsep.mine.set(Some(0.4));
    unsep.personal(0.6, None, 20.);
    let f120 = json!({"live":{"p":0.55,"sec":120}});
    assert_eq!(unsep.live(f120.clone(), "raw-120".into()).0, "raw-120");
    assert_eq!(unsep.carried.get(), Some(&None));
    unsep.reset_personal();
    let f150 = json!({"live":{"p":0.55,"sec":150}});
    assert_eq!(unsep.live(f150.clone(), "raw-150".into()).0, "raw-150");
}

#[test]
fn hidden_live_early_returns_raw_when_no_estimate_and_preserves_late_pvp_latches() {
    // 1. No hidden estimate and no hidden personal correction: `live()` returns `raw` verbatim without touching `aboard`.
    let idle = Overlay::new(None, HashMap::new(), "");
    for sec in [None, Some(30), Some(119), Some(120), Some(150)] {
        let line = json!({"live":{"p":0.62,"sec":sec,"own":{"with":0.55}}});
        let raw = format!("verbatim-raw-{sec:?}");
        assert_eq!(idle.live(line, raw.clone()).0, raw);
    }
    assert!(idle.aboard.get().is_none());
    if radar_model_sys::is_stub() {
        assert!(idle.carried.get().is_none());
        idle.personal(0.75, Some(0.5), 20.);
        idle.mine.set(Some(0.4));
        let late = json!({"live":{"p":0.55,"sec":150}});
        assert_eq!(idle.live(late.clone(), late.to_string()), (late.to_string(), false));
        assert!(idle.carried.get().is_none());
        return;
    }
    assert_eq!(idle.carried.get(), Some(&Some((0., 0.))));

    // 2. PvP recorder discovered hidden AFTER 2:00 with `gap == 0.`: `carried` already locked `(0., 0.)` at 2:00,
    let late_hidden = Overlay::new(None, HashMap::new(), "");
    let f120 = json!({"live":{"p":0.55,"sec":120,"own":{"with":0.55}}});
    assert_eq!(late_hidden.live(f120, "raw-before-hidden".into()).0, "raw-before-hidden");
    late_hidden.personal(sigmoid(0.35), Some(0.5), 20.);
    late_hidden.mine.set(Some(0.4));
    let no_sub = Overlay::new(None, HashMap::new(), "");
    no_sub.mine.set(Some(0.4));
    let wrong_sub = Overlay::new(None, HashMap::new(), "");
    wrong_sub.personal(sigmoid(0.35), Some(0.5), 20.);
    wrong_sub.mine.set(Some(0.4));
    let f150 = json!({"live":{"p":0.55,"sec":150}});
    let got: Value = serde_json::from_str(&late_hidden.live(f150.clone(), f150.to_string()).0).unwrap();
    let want: Value = serde_json::from_str(&no_sub.live(f150.clone(), f150.to_string()).0).unwrap();
    let wrong: Value = serde_json::from_str(&wrong_sub.live(f150.clone(), f150.to_string()).0).unwrap();
    let (got_p, want_p, wrong_p) = (
        got["live"]["p"].as_f64().unwrap(),
        want["live"]["p"].as_f64().unwrap(),
        wrong["live"]["p"].as_f64().unwrap(),
    );
    assert!((got_p - want_p).abs() < 1e-12 && (got_p - wrong_p).abs() > 1e-4, "{got_p} {want_p} {wrong_p}");

    // 3. PvP hidden recorder in a division whose `self_prior` arrives AFTER 2:00 with `gap == 0.`: pre-2:00 frames
    //    still captured `aboard` and latched it at 2:00 even while `mine` was `None`.
    let (solo, div, n) = (0.05, 0.32, 12.);
    let late_prior = Overlay::new(None, HashMap::new(), "");
    late_prior.personal(sigmoid(solo), Some(0.5), n);
    let (p, with) = (sigmoid(0.1 + div), sigmoid(0.1));
    assert_eq!(late_prior.live(json!({"live":{"p":p,"sec":60,"own":{"with":with}}}), "raw-60".into()).0, "raw-60");
    assert_eq!(late_prior.live(json!({"live":{"p":p,"sec":120}}), "raw-120".into()).0, "raw-120");
    late_prior.mine.set(Some(0.4));
    let ref_div = Overlay { mine: late_prior.mine.clone(), ..Overlay::default() };
    ref_div.personal.set(Some((div, n)));
    let ref_solo = Overlay { mine: late_prior.mine.clone(), ..Overlay::default() };
    ref_solo.personal.set(Some((solo, n)));
    let f150_div = json!({"live":{"p":p,"sec":150}});
    let got_div = serde_json::from_str::<Value>(&late_prior.live(f150_div.clone(), f150_div.to_string()).0).unwrap()["live"]["p"].as_f64().unwrap();
    let want_div = serde_json::from_str::<Value>(&ref_div.live(f150_div.clone(), f150_div.to_string()).0).unwrap()["live"]["p"].as_f64().unwrap();
    let solo_div = serde_json::from_str::<Value>(&ref_solo.live(f150_div.clone(), f150_div.to_string()).0).unwrap()["live"]["p"].as_f64().unwrap();
    assert!((got_div - want_div).abs() < 1e-12 && (got_div - solo_div).abs() > 1e-4, "{got_div} {want_div} {solo_div}");
}

#[test]
fn hidden_non_pvp_modes_isolate_local_and_live() {
    let (c, expected, mut view, _) = all_hidden();
    view.win.margin = Some(0.5);
    let facts = vec![seen::Fact { ship: 4276041424, win: true, damage: Some(200000.), place: 0.04, xpr: 2., life: 1. }; 20];
    let strong = seen::Seen { n: 20, pct: 0.04, last: "20220101_010000".into(), facts, pr: None };
    let seat = RecordingSeat { id: 900000001, class: ShipClass::Bb };
    let make_overlay = || {
        let o = Overlay::new(None, HashMap::from([(900000101, strong.clone())]), "");
        o.self_prior.set((seat, 2400)).unwrap();
        o.personal(0.6, Some(0.5), 12.);
        o
    };

    // Sanity check: the same lineup and overlay DO activate both gap and mine in pvp.
    let pvp = make_overlay();
    let raw_view = serde_json::to_string(&view).unwrap();
    let adjusted = pvp.local(&view, &raw_view, &c, &expected).unwrap();
    if radar_model_sys::is_stub() {
        assert_eq!(adjusted, raw_view);
        assert_eq!(pvp.gap.get(), 0.0);
        assert!(pvp.mine.get().is_none());
    } else {
        assert_ne!(adjusted, raw_view);
        assert!(pvp.gap.get() != 0. && pvp.mine.get().is_some());
    }

    // Non-pvp modes (ranked / clan / cooperative) never populate gap/mine and bypass `in_frame` completely.
    for mode in ["ranked", "clan", "cooperative"] {
        view.mode = mode.into();
        let o = make_overlay();
        assert_eq!(o.local(&view, "raw-local", &c, &expected).unwrap(), "raw-local");
        assert_eq!(o.gap.get(), 0.);
        assert!(o.mine.get().is_none());
        for sec in [60, 120, 150] {
            let line = json!({"live":{"p":0.62,"sec":sec,"own":{"with":0.55}}});
            let raw = format!("raw-live-{mode}-{sec}");
            assert_eq!(o.live(line, raw.clone()).0, raw);
        }
        assert!(o.aboard.get().is_none());
        assert!(o.carried.get().is_none());
    }

    // Even if an overlay previously held pvp estimates, a non-pvp local() clears them and live() bypasses `in_frame`.
    view.mode = "ranked".into();
    assert_eq!(pvp.local(&view, "raw-ranked", &c, &expected).unwrap(), "raw-ranked");
    assert_eq!(pvp.gap.get(), 0.);
    assert!(pvp.mine.get().is_none());
    let line = json!({"live":{"p":0.62,"sec":60,"own":{"with":0.55}}});
    assert_eq!(pvp.live(line, "raw-after-clear".into()).0, "raw-after-clear");
    assert!(pvp.aboard.get().is_none());
    assert!(pvp.carried.get().is_none());
}

#[test]
fn p20_display_card_does_not_affect_hidden_overlay() {
    if radar_core::p13::is_stub() || radar_core::p20::is_stub() {
        return;
    }
    use radar_core::{arena, fetch, p20};
    let c = Catalog::load(None);
    let exp: ExpectedMap = [("3761190608".to_string(), Expected { damage: 60_000.0, frags: 0.8, win_rate: 50.0 })].into();
    let arena: arena::Arena = serde_json::from_value(json!({
        "matchGroup": "pvp",
        "playersPerTeam": 12,
        "mapName": "spaces/16_OC_bees_to_honey",
        "dateTime": "27.12.2026 12:00:00",
        "vehicles": [
            {"id": 1, "name": "Me", "relation": 0, "shipId": 3761190608u64},
            {"id": 2, "name": "Ally1", "relation": 1, "shipId": 3761190608u64},
            {"id": 3, "name": "Enemy0", "relation": 2, "shipId": 3761190608u64},
            {"id": 4, "name": "Enemy1", "relation": 2, "shipId": 3761190608u64}
        ]
    }))
    .unwrap();
    let mk_ready = |name: &str, id: &str| fetch::RawPlayer {
        account_id: Some(id.into()),
        status: Status::Ready,
        overall: fetch::Combat { battles: 1000, wins: 560, damage: 70_000_000, frags: 1000, survived: 450 },
        solo: fetch::Combat { battles: 500, wins: 280, ..Default::default() },
        ships: HashMap::from([("3761190608".to_string(), fetch::Combat { battles: 80, wins: 48, damage: 5_600_000, frags: 90, survived: 40 })]),
        ..fetch::RawPlayer::new(name)
    };
    let mut raws = vec![
        mk_ready("Me", "100"),
        mk_ready("Ally1", "101"),
        mk_ready("Enemy0", "112"),
        mk_ready("Enemy1", "113"),
    ];
    raws[2].status = Status::Hidden;
    raws[2].overall = Default::default();
    raws[2].solo = Default::default();
    raws[2].ships.clear();

    let mut view_p20 = battle::build(&arena, Region::Asia, raws, &c, &exp);
    view_p20.win.margin = Some(0.5);
    assert!(view_p20.allies.players.iter().all(|p| p.p20.is_some()));
    assert!(view_p20.enemies.players[0].p20.is_none());
    assert!(view_p20.enemies.players[1].p20.is_some());

    let mut view_none = view_p20.clone();
    let mut view_flipped = view_p20.clone();
    for p in view_none.allies.players.iter_mut().chain(&mut view_none.enemies.players) {
        p.p20 = None;
    }
    for p in &mut view_flipped.allies.players {
        p.p20 = Some(p20::Card { band: 0, display: 100 });
    }
    view_flipped.enemies.players[1].p20 = Some(p20::Card { band: 6, display: 3500 });

    let run = |v: &BattleView| {
        let strong = seen::Seen {
            n: 20,
            pct: 0.04,
            last: "20261220_010000".into(),
            facts: vec![seen::Fact { ship: 3761190608, win: true, damage: Some(200_000.0), place: 0.04, xpr: 2.0, life: 1.0 }; 20],
            pr: None,
        };
        let overlay = Overlay::new(None, HashMap::from([(112i64, strong)]), "16_OC_bees_to_honey");
        let raw = serde_json::to_string(v).unwrap();
        let out: Value = serde_json::from_str(&overlay.local(v, &raw, &c, &exp).unwrap()).unwrap();
        assert!(out["enemies"]["players"][0]["estimate"]["pr"].is_number(), "{out}");
        assert!(out["win"]["margin"].is_number(), "{out}");
        (out["win"].clone(), out["enemies"]["players"][0]["estimate"].clone())
    };
    let base = run(&view_p20);
    assert_eq!(run(&view_none), base);
    assert_eq!(run(&view_flipped), base);
}
