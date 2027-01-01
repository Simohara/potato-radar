use super::*;
use crate::view::Foot;
use crate::view::tests::{Flat, answer, just_opened, logged, replayed};
use std::time::Duration;

/// Run alone with an isolated LOCALAPPDATA and RADAR_TEST_APP pointing at a built radar-app.
#[test]
#[ignore = "starts two real serve processes in succession"]
fn auto_port_follows_the_live_child_and_forgets_the_stopped_one() {
    use std::time::Instant;
    let source = std::env::var_os("RADAR_TEST_APP").expect("RADAR_TEST_APP");
    let game = std::env::temp_dir().join(format!("radar-auto-port-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()));
    std::fs::create_dir(&game).unwrap();
    let app = game.join("radar-app.exe");
    std::fs::copy(source, &app).unwrap();
    struct Stop;
    impl Drop for Stop {
        fn drop(&mut self) {
            crate::stop();
        }
    }
    let _stop = Stop;
    for explicit_zero in [false, true] {
        let mut cmd = std::process::Command::new(&app);
        cmd.env("LOCALAPPDATA", &game).arg("serve").arg("--game").arg(&game).args(["--region", "ASIA"]);
        if explicit_zero {
            cmd.args(["--port", "0"]);
        }
        let child = crate::launch(&mut cmd).unwrap();
        *crate::SERVER.lock().unwrap() = Some(crate::Server {
            child: Some(child), port: 0, game: Some(game.clone()), prefs: Prefs::default(), since: Instant::now(), fails: 0, due: None,
        });
        let since = Instant::now();
        while crate::server_port(0).is_none() {
            assert!(since.elapsed() < Duration::from_secs(15) && crate::running(), "no port from child");
            std::thread::sleep(Duration::from_millis(25));
        }
        let port = crate::server_port(0).unwrap();
        assert_ne!(port, 0);
        assert_eq!(crate::server_port(port), Some(port));
        // Hold the report back until the single history request is already in flight.
        let delayed = Arc::new(std::sync::OnceLock::new());
        crate::SERVER.lock().unwrap().as_mut().unwrap().child.as_mut().unwrap().bound = delayed.clone();
        let mut r = radar(800.0);
        r.click(Hit::Figs);
        r.click(Hit::Figs);
        assert!(r.take_layout_port().is_none());
        assert_eq!(crate::port_with_wait(0, Duration::from_millis(1)), None);
        let (sent, history) = channel();
        std::thread::spawn(move || sent.send(ask(0, "GET /history")).unwrap());
        assert!(matches!(history.recv_timeout(Duration::from_millis(150)), Err(std::sync::mpsc::RecvTimeoutError::Timeout)), "history click was lost before the port report");
        crate::report_port(&delayed, port);
        assert!(history.recv_timeout(Duration::from_secs(5)).unwrap().is_some());
        assert_eq!(r.take_layout_port(), Some(port));
        assert_eq!(r.take_layout_port(), None);
        assert!(ask(0, "GET /layout").is_some_and(|page| page.contains("<html")));
        assert!(ask(0, "GET /history").is_some());
        if !explicit_zero {
            // An abruptly closed parent does not get to call stop(). Its pipe still closes.
            drop(crate::SERVER.lock().unwrap().as_mut().unwrap().child.as_mut().unwrap().process.stdin.take());
            let since = Instant::now();
            while crate::running() && since.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(30));
            }
            assert!(!crate::running(), "orphaned backend would keep the data directory locked");
            assert_eq!(crate::server_port(0), None);
        }
        crate::stop();
        assert_eq!(crate::server_port(0), None);
    }
}

#[test]
fn auto_port_layout_click_expires_and_is_cancelled_on_navigation() {
    let mut r = radar(800.0);
    let launch = crate::STARTS.load(Ordering::Acquire);
    r.port = 12345;
    r.layout_pending = Some((launch, r.now));
    assert!(r.take_layout_port().is_none() && r.layout_pending.is_none());
    r.layout_pending = Some((launch.wrapping_add(1), r.now + 1.0));
    assert!(r.take_layout_port().is_none() && r.layout_pending.is_none());
    r.layout_pending = Some((launch, r.now + 1.0));
    r.go(Tab::History);
    assert!(r.layout_pending.is_none());
}

#[test]
fn the_friends_mod_goes_to_the_install_found_as_well_as_one_picked() {
    // the install found, none picked by hand (2026-12-17: the test exe skipped it, `chosen` being none)
    let game = std::env::temp_dir().join(format!("potato-radar-friends-app-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&game);
    std::fs::create_dir_all(game.join("bin").join("1")).unwrap();
    let ours = game.join(r"bin\1\res_mods\PnFMods\PotatoRadarFriends");
    let mut r = radar(1600.0);
    r.games = vec![Found { path: game.clone(), source: Source::GameCenter, played: None }];
    assert_eq!((r.saved.game.as_ref(), r.in_use()), (None, Some(0)));
    r.word_games();
    r.shelf(view::Topic::Display);
    // ticked: the window shared with 小本本 asks first (user, 2026-12-17: "换成共用确认窗"); 取消 leaves it all off
    use crate::view::Ask;
    use radar_core::streamer::Link;
    r.press(Hit::Toggle(Toggle::Streamer));
    assert_eq!((r.view.mod_ask, r.view.prefs.streamer), (Some(Ask::Streamer), false));
    assert!(r.mod_at.ends_with("PotatoRadarFriends") && !ours.exists());
    r.press(Hit::ModNo);
    assert_eq!((r.view.mod_ask, r.view.prefs.streamer, r.contacts.as_str()), (None, false, ""));
    assert!(!ours.exists());
    // 装并打开: on, the mod in; 设置 says it waits for the game
    r.press(Hit::Toggle(Toggle::Streamer));
    r.press(Hit::ModYes);
    assert!(r.view.prefs.streamer && r.view.mod_ask.is_none() && ours.join("Main.py").is_file());
    assert_eq!(r.lists().friends, Some(Link::Waiting));
    // the game started and wrote its friends: 设置 follows within seconds
    std::fs::write(ours.join("friends.json"), r#"{"time": 1, "friends": [1, 2, 3], "how": "hub", "error": ""}"#).unwrap();
    let later = r.now + 5.0;
    r.tick(later, r.view.size, 1.0);
    assert_eq!(r.lists().friends, Some(Link::Friends(3)));
    // unticked: no window, no row, the mod out
    r.press(Hit::Toggle(Toggle::Streamer));
    assert!(!ours.exists());
    assert_eq!((r.view.mod_ask, r.lists().friends), (None, None));
    // 删除 mod (user, 2026-12-18: "给个按钮可以删掉mod，就在主播模式那里"): shown only with the mod in, 小本本's
    // too, and it takes the mod out and 主播模式 off
    assert!(!r.lists().mod_in);
    r.press(Hit::Toggle(Toggle::Streamer));
    r.press(Hit::ModYes);
    radar_core::contacts::install(&game).unwrap();
    r.look_at_friends();
    assert!(r.lists().mod_in);
    // a file in it held: said in red, the mod still there; let go, a second click takes it out, and the groups read
    // and not yet put on with it
    use std::os::windows::fs::OpenOptionsExt;
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(ours.join("Main.py")).unwrap();
    r.found = vec![radar_core::notes::Group { tag: "队友".into(), people: vec![("1".into(), "a".into())] }];
    r.press(Hit::DropMod);
    assert!(r.lists().drop_failed && r.lists().mod_in && !r.view.prefs.streamer && r.found.len() == 1);
    drop(held);
    r.press(Hit::DropMod);
    assert!(!ours.exists() && !r.view.prefs.streamer && !r.lists().mod_in && !r.lists().drop_failed && r.found.is_empty());
}

#[test]
fn lesta_install_disables_streamer_mode_and_contacts_import() {
    use radar_core::streamer::Link;
    let game = std::env::temp_dir().join(format!("potato-radar-lesta-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&game);
    std::fs::create_dir_all(game.join("bin").join("8873943")).unwrap();
    std::fs::create_dir_all(game.join("replays")).unwrap();
    std::fs::write(game.join("replays").join("temp.korablireplay"), b"").unwrap();
    let ours = game.join(r"bin\8873943\res_mods\PnFMods\PotatoRadarFriends");
    let mut r = radar(1600.0);
    r.games = vec![Found { path: game.clone(), source: Source::Manual, played: None }];
    r.word_games();
    // Previously enabled streamer mode turns off automatically on switching to a Lesta install
    r.view.prefs.streamer = true;
    r.friends_mod();
    assert!(!r.view.prefs.streamer && !ours.exists() && r.lists().friends == Some(Link::Unsupported));
    // Ticking 主播模式 stays off without opening the install dialog
    r.go(Tab::Settings);
    r.settle();
    r.press(Hit::Toggle(Toggle::Streamer));
    assert!(!r.view.prefs.streamer && r.view.mod_ask.is_none() && !ours.exists() && r.lists().friends == Some(Link::Unsupported));
    // 小本本 导入好友分组 says unsupported without opening the install dialog
    r.go(Tab::Notebook);
    r.settle();
    r.press(Hit::Contacts);
    assert!(r.view.mod_ask.is_none() && r.contacts.contains("莱服") && !ours.exists());
    let _ = std::fs::remove_dir_all(&game);
}

#[test]
fn the_import_takes_the_mod_out_once_it_has_read() {
    // user, 2026-12-18: "那个mod应该用完一次就直接删掉，而不是永久留在游戏里面，除非你开着主播模式才会留着"
    use crate::view::Ask;
    use radar_core::contacts;
    let game = std::env::temp_dir().join(format!("potato-radar-import-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&game);
    for b in ["1", "2"] {
        std::fs::create_dir_all(game.join("bin").join(b).join(r"res_mods\PnFMods\TeamHP")).unwrap();
    }
    let (ours, older) = (game.join(r"bin\2\res_mods\PnFMods\PotatoRadarFriends"), game.join(r"bin\1\res_mods\PnFMods\PotatoRadarFriends"));
    let listed = r#"{"time": 1, "friends": [1, 2], "names": [[1, "a"], [2, "b"]], "groups": [], "how": "hub", "error": ""}"#;
    let mut r = radar(1110.0);
    r.games = vec![Found { path: game.clone(), source: Source::GameCenter, played: None }];
    // 主播模式 off: not read yet, it stays; read, the groups are offered and the mod is gone from every build, the
    // other mods and the loader left
    contacts::install(&game).unwrap();
    // one left by 小本本 in a build before the game's update
    std::fs::create_dir_all(&older).unwrap();
    std::fs::write(older.join(contacts::KEPT), "").unwrap();
    r.contacts();
    assert!(ours.join("Main.py").is_file() && r.found.is_empty());
    std::fs::write(ours.join("friends.json"), r#"{"time": 1, "friends": [], "how": "none", "error": "hub: x"}"#).unwrap();
    r.contacts();
    assert!(ours.join("Main.py").is_file() && r.found.is_empty(), "nothing read: kept to try again");
    // read, but nobody in it yet: kept for its read 5 minutes on (Gemini's review)
    std::fs::write(ours.join("friends.json"), r#"{"time": 1, "friends": [], "groups": [], "how": "hub", "error": ""}"#).unwrap();
    r.contacts();
    assert!(ours.join("Main.py").is_file() && r.found.is_empty() && !r.drop_failed);
    std::fs::write(ours.join("friends.json"), listed).unwrap();
    r.contacts();
    assert_eq!(r.found.len(), 1);
    assert!(!ours.exists() && !older.exists() && !r.mod_in && !r.drop_failed);
    for b in ["1", "2"] {
        assert!(game.join("bin").join(b).join(r"res_mods\PnFMods\TeamHP").is_dir());
    }
    assert!(game.join(r"bin\2\res_mods\PnFModsLoader.py").is_file());
    // the next import asks to put it in again
    r.contacts();
    assert_eq!(r.view.mod_ask, Some(Ask::Notes));
    r.view.mod_ask = None;
    // a file of it held: the groups are still offered, and the user told where to take it out
    contacts::install(&game).unwrap();
    std::fs::write(ours.join("friends.json"), listed).unwrap();
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(ours.join("friends.json.tmp")).unwrap()
    };
    r.found.clear();
    r.contacts();
    // told to import before 删除 mod, which lets the groups go (Gemini's review)
    assert!(r.found.len() == 1 && r.drop_failed && r.mod_in && r.contacts.contains("先导入"));
    r.view.pick = 1;
    r.click(Hit::Take);
    assert!(r.found.is_empty() && r.notes.get("1").is_some());
    drop(held);
    r.click(Hit::DropMod);
    assert!(!ours.exists() && !r.drop_failed && !r.mod_in);
    // 主播模式 on: kept for it, no longer 小本本's in any build, so unticking it takes it out of every one
    r.view.prefs.streamer = true;
    r.friends_mod();
    contacts::install(&game).unwrap();
    std::fs::create_dir_all(&older).unwrap();
    std::fs::write(older.join(contacts::KEPT), "").unwrap();
    std::fs::write(ours.join("friends.json"), listed).unwrap();
    r.contacts();
    assert!(r.found.len() == 1 && ours.join("Main.py").is_file() && ours.join("friends.json").is_file());
    assert!(!ours.join(contacts::KEPT).exists() && !older.join(contacts::KEPT).exists() && !r.drop_failed);
    // a mark that will not go (a folder of the name) is not "the mod not taken out": 主播模式 keeps it anyway
    std::fs::create_dir_all(ours.join(contacts::KEPT)).unwrap();
    r.contacts();
    assert!(ours.join("Main.py").is_file() && !r.drop_failed && !r.contacts.contains("没删掉"));
    std::fs::remove_dir(ours.join(contacts::KEPT)).unwrap();
    // unticked with a file held: said in red (it used to be dropped silently)
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(ours.join("friends.json.tmp")).unwrap()
    };
    r.view.prefs.streamer = false;
    r.friends_mod();
    assert!(r.drop_failed && r.mod_in);
    // ticked again: the mod is meant to be in, the red goes (Gemini's second review: it stuck)
    r.view.prefs.streamer = true;
    r.friends_mod();
    assert!(!r.drop_failed && r.mod_in);
    r.view.prefs.streamer = false;
    r.friends_mod();
    assert!(r.drop_failed);
    drop(held);
    r.friends_mod();
    assert!(!ours.exists() && !older.exists() && !r.mod_in && !r.drop_failed);
    std::fs::remove_dir_all(&game).unwrap();
}

#[test]
fn more_groups_than_listed_take_only_those_picked() {
    // 32 listed, a bit of `pick` each; a 33rd shifted past it and panicked (Gemini's review, 2026-12-18)
    let mut r = radar(1110.0);
    r.found = (0..40).map(|i| radar_core::notes::Group { tag: format!("g{i}"), people: vec![(format!("{}", 100 + i), "x".into())] }).collect();
    // a tick past the 32 changes nothing (and does not panic)
    r.click(Hit::Group(40));
    assert_eq!(r.view.pick, 0);
    r.click(Hit::Group(1));
    r.click(Hit::Take);
    assert!(r.notes.get("101").is_some() && ["100", "132", "133"].iter().all(|a| r.notes.get(a).is_none()));
}

#[test]
fn the_old_friends_mod_goes_from_every_install_once() {
    // user, 2026-12-18: "下次更新时自动去玩家的每个wows目录里删除旧的mod（不管有没有）"
    let root = std::env::temp_dir().join(format!("potato-radar-purge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (a, b, bare) = (root.join("a"), root.join("b"), root.join("bare"));
    let mods = |game: &std::path::Path, build: &str| game.join("bin").join(build).join(r"res_mods\PnFMods");
    for (game, build) in [(&a, "1"), (&a, "2"), (&b, "9")] {
        std::fs::create_dir_all(mods(game, build).join("PotatoRadarFriends")).unwrap();
        std::fs::write(mods(game, build).join(r"PotatoRadarFriends\Main.py"), "old").unwrap();
        std::fs::create_dir_all(mods(game, build).join("TeamHP")).unwrap();
    }
    std::fs::write(mods(&a, "2").join(r"PotatoRadarFriends\kept-for-notes"), "").unwrap();
    std::fs::create_dir_all(bare.join("bin")).unwrap();
    // a file of the name is not ours to take, nor a junction of it, nor what it points at (Gemini's second review:
    // nothing at or through a link is touched); and an install whose bin is a junction holds nothing to take, which is
    // no failure to be tried again at every start
    let junction = |at: &std::path::Path, to: &std::path::Path| {
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(at).arg(to).output().unwrap();
        assert!(made.status.success() && at.exists(), "{made:?}");
    };
    std::fs::create_dir_all(mods(&b, "3")).unwrap();
    std::fs::write(mods(&b, "3").join("PotatoRadarFriends"), "a file").unwrap();
    let outside = root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    for f in ["keep.txt", "Main.py", "kept-for-notes"] {
        std::fs::write(outside.join(f), "keep").unwrap();
    }
    std::fs::create_dir_all(mods(&b, "4")).unwrap();
    let link = mods(&b, "4").join("PotatoRadarFriends");
    junction(&link, &outside);
    let (linked, shared) = (root.join("linked"), root.join("shared-bin"));
    std::fs::create_dir_all(shared.join(r"7\res_mods\PnFMods\PotatoRadarFriends")).unwrap();
    std::fs::create_dir_all(&linked).unwrap();
    junction(&linked.join("bin"), &shared);
    let mut r = radar(1110.0);
    r.games = [&a, &b, &bare, &linked, &root.join("gone")].map(|p| Found { path: p.to_path_buf(), source: Source::GameCenter, played: None }).to_vec();
    r.view.prefs.streamer = true;
    // the old mod writing in a game left open: that install's is kept for the next start
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(mods(&b, "9").join(r"PotatoRadarFriends\friends.json")).unwrap()
    };
    r.purge_mods(true);
    for (game, build) in [(&a, "1"), (&a, "2")] {
        assert!(!mods(game, build).join("PotatoRadarFriends").exists() && mods(game, build).join("TeamHP").is_dir(), "{game:?} {build}");
    }
    assert!(mods(&b, "3").join("PotatoRadarFriends").is_file());
    assert!(link.exists() && ["keep.txt", "Main.py", "kept-for-notes"].iter().all(|f| outside.join(f).is_file()));
    assert!(shared.join(r"7\res_mods\PnFMods\PotatoRadarFriends").is_dir());
    assert!(!r.view.prefs.streamer && r.view.purged && !r.saved.mod_purged && r.saved.mod_told);
    // the next start: taken out then, 主播模式 ticked again in between left ticked, and nothing said twice
    drop(held);
    (r.view.prefs.streamer, r.view.purged) = (true, false);
    r.purge_mods(true);
    assert!(!mods(&b, "9").join("PotatoRadarFriends").exists() && mods(&b, "9").join("TeamHP").is_dir());
    assert!(r.view.prefs.streamer && !r.view.purged && r.saved.mod_purged);
    r.view.purged = true;
    // the window says so in red, and one click closes it
    r.settle();
    r.press(Hit::Told);
    assert!(!r.view.purged);
    // the junctions taken out by hand first: remove_dir on a junction takes the link alone
    std::fs::remove_dir(&link).unwrap();
    std::fs::remove_dir(linked.join("bin")).unwrap();
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_click_on_another_install_is_kept_and_followed() {
    let mut r = radar(1600.0);
    let ago = |days: u64| Some(std::time::SystemTime::now() - Duration::from_secs(days * 86_400));
    r.games = vec![
        Found { path: r"D:\wgc".into(), source: Source::GameCenter, played: ago(0) },
        Found { path: r"D:\steam".into(), source: Source::Steam, played: ago(400) },
    ];
    r.word_games();
    r.shelf(view::Topic::Game);
    assert!(r.want_recent.load(Ordering::Relaxed));
    assert_eq!((r.in_use(), r.game_rows[0].note.as_str(), r.game_rows[1].note.as_str()), (Some(0), "WG 游戏中心 · 最近一局：今天 · 自动选的", "Steam · 最近一局：1 年前"));
    r.press(Hit::Game(1));
    r.frame();
    assert_eq!((r.saved.game.as_deref(), r.in_use()), (Some(std::path::Path::new(r"D:\steam")), Some(1)));
    assert!(!r.game_rows.iter().any(|g| g.note.contains("自动")));
    r.saved.game = Some(r"D:\gone".into()); // uninstalled since: the one played last again
    assert_eq!(r.in_use(), Some(0));
    r.shelf(view::Topic::Display);
    // a map's name the way the China server has it, and kept
    r.press(Hit::Maps(crate::battle::Maps::China));
    assert_eq!((r.view.prefs.maps, r.saved.prefs.maps), (crate::battle::Maps::China, crate::battle::Maps::China));
    // and the win model: both on until unticked, kept like the rest
    assert_eq!((r.view.prefs.model, r.view.prefs.personal), (Mode::Full, true));
    r.shelf(view::Topic::Model);
    r.press(Hit::Toggle(Toggle::Full));
    assert_eq!((r.view.prefs.model, r.saved.prefs.model, r.view.prefs.personal), (Mode::NoApi, Mode::NoApi, true));
    r.press(Hit::Toggle(Toggle::Personal));
    assert_eq!((r.saved.prefs.model, r.saved.prefs.personal), (Mode::NoApi, false));
    assert!(r.at(Hit::Toggle(Toggle::PersonalOperator)).is_none(), "not without 个人修正");
    r.press(Hit::Toggle(Toggle::Personal));
    // 共享个人修正 is off until ticked, and kept
    assert!(!r.view.prefs.personal_operator);
    r.press(Hit::Toggle(Toggle::PersonalOperator));
    assert!(r.view.prefs.personal_operator && r.saved.prefs.personal_operator);
    r.go(Tab::Focus);
    assert!(!r.want_recent.load(Ordering::Relaxed));
}

/// The row in use, picked by itself, clicked again: the server is started when it is not running (2026-12-18: the
/// click did nothing, the player had to close the radar and open it again), left alone when it is.
#[test]
fn a_click_on_the_install_in_use_wakes_a_stopped_server() {
    let mut r = radar(1600.0);
    r.games = vec![Found { path: r"D:\wgc".into(), source: Source::GameCenter, played: None }, Found { path: r"D:\steam".into(), source: Source::Steam, played: None }];
    r.own = true;
    assert_eq!((r.chosen(), r.in_use()), (None, Some(0)));
    assert!(r.serves_on_pick(0, false) && !r.serves_on_pick(0, true));
    assert!(r.serves_on_pick(1, true));
    r.saved.game = Some(r"D:\wgc".into());
    assert!(r.serves_on_pick(0, false) && !r.serves_on_pick(0, true));
    // a window given a server of somebody else's starts none
    r.own = false;
    assert!(!r.serves_on_pick(0, false) && !r.serves_on_pick(1, false));
}

/// 手动选择: a folder without the client says so; a China server one that nothing finds is listed and followed.
#[test]
fn a_folder_picked_by_hand_is_listed_and_followed() {
    let mut r = radar(1600.0);
    let root = std::env::temp_dir().join(format!("potato-radar-pick-{}", std::process::id()));
    let cn = root.join("World_of_Warships_CN360");
    std::fs::create_dir_all(&cn).unwrap();
    std::fs::File::create(cn.join("WorldOfWarships.exe")).unwrap();
    r.take_game(root.join("nothing"));
    let refused = (r.game_pick.clone(), r.saved.game.clone());
    r.take_game(cn.clone());
    let picked = r.in_use().map(|i| (r.games[i].source, r.game_rows[i].note.clone()));
    r.shelf(view::Topic::Game);
    std::fs::remove_dir_all(&root).unwrap();
    assert!(refused.0.contains("WorldOfWarships.exe") && refused.1.is_none(), "{refused:?}");
    assert_eq!((r.game_pick.as_str(), r.saved.game.as_deref()), ("", Some(cn.as_path())));
    assert_eq!(picked, Some((Source::Manual, "手动选的 · 没有对局".into())));
    assert!(r.at(Hit::GameDir).is_some());
}

#[test]
fn a_replay_opens_at_its_start_and_goes_wherever_it_is_dragged_or_sent() {
    let mut r = radar(1600.0);
    r.view.why = Some(view::WhyTab::Origin);
    r.shelf(view::Topic::Lab);
    assert!(r.at(Hit::Replay).is_some());
    r.show_replay(just_opened());
    r.settle();
    let sec = |r: &Radar| r.model().frame.as_ref().and_then(|f| f.sec).unwrap();
    let shown = |r: &Radar| r.model().swings.len();
    // opened at the start of the battle, and not on a page of 胜率解读 it has not
    assert_eq!((r.view.tab, r.playback.as_ref().unwrap().at, shown(&r), r.view.why), (Tab::Focus, 0.0, 0, None));
    r.press(Hit::Node(0));
    assert_eq!((r.playback.as_ref().unwrap().at, shown(&r)), (200.0, 1));
    assert!(sec(&r) <= 200.0 && sec(&r) > 180.0, "{}", sec(&r));
    // a chip: to its second
    r.press(Hit::Node(1));
    assert_eq!((r.playback.as_ref().unwrap().at, shown(&r)), (400.0, 2));
    assert!(sec(&r) <= 400.0 && sec(&r) > 380.0);
    // the curve: held at its left end, dragged past its right one
    let c = r.at(Hit::Scrub).unwrap();
    r.pointer(Pointer::Down, c.x + 8.0, c.y + 20.0);
    assert_eq!((r.playback.as_ref().unwrap().at, shown(&r)), (0.0, 0));
    r.pointer(Pointer::Move, c.right() + 40.0, c.y - 300.0);
    r.pointer(Pointer::Up, c.right() + 40.0, c.y - 300.0);
    let end = r.playback.as_ref().unwrap().end;
    assert_eq!((r.playback.as_ref().unwrap().at, sec(&r), end), (576.0, 576.0, 576.0));
    // a move with nothing held moves nothing
    r.pointer(Pointer::Move, c.x + 8.0, c.y + 20.0);
    assert_eq!(r.playback.as_ref().unwrap().at, 576.0);
    // back to 设置, and the replay is gone
    r.press(Hit::Back);
    assert_eq!((r.view.tab, r.playback.is_none(), r.lists().playback.is_none()), (Tab::Settings, true, true));
    assert_eq!(r.view.topic, Some(view::Topic::Lab), "where it was opened from");
    // left for another page, 设置 starts on 快捷设置 again
    r.go(Tab::Focus);
    r.go(Tab::Settings);
    assert_eq!(r.view.topic, None);
}

#[test]
fn a_post_battle_turn_opens_fifteen_seconds_early_and_returns_to_the_same_row() {
    use crate::battle::Outcome;
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut p = just_opened();
    let id = p.battle.id().unwrap();
    let key = Id::of(&id);
    p.swings[1].to = 410.0;
    r.view.size = (1060.0, 520.0);
    r.history = Some(vec![Past { id: id.clone(), battle: p.battle.clone(), result: Some(Outcome::Win),
        duration: Some(p.end), account: None, replay_id: None, recovery: None }]);
    r.go(Tab::History);
    r.open(key);
    let m = &mut r.opened.as_mut().unwrap().1;
    m.review = Some(crate::view::tests::podium());
    // The display is ordered by time. Neither its index nor the replay's original index is the target.
    m.swings = p.swings.iter().rev().cloned().collect();
    r.settle();
    let bar = r.bars.get()[0].unwrap();
    r.view.pane.fit(bar.area.h, bar.content);
    r.view.pane.jump(bar.content);
    r.settle();
    let scroll = r.view.pane.offset();
    assert!(scroll > 0.);
    let hit = Hit::ReplayTurn(key, 410);
    let rect = r.at(hit).unwrap();
    assert!(rect.w > 600.);
    r.pointer(Pointer::Move, rect.right() - 18., rect.y + 19.);
    r.frame();
    assert!(r.hand());
    r.press(hit);
    assert_eq!(r.replay_target.as_ref().unwrap().turn, Some(410));
    r.click(Hit::ReplayTurn(key, 200));
    tell.send(News::Replaying(47)).unwrap();
    r.woken();
    r.settle();
    assert!(r.at(hit).is_none());
    assert_eq!(r.replay_target.as_ref().unwrap().turn, Some(410));
    p.no_replay = true;
    tell.send(News::Replay(Ok((p, String::new())))).unwrap();
    r.woken();
    r.settle();
    let playback = r.playback.as_ref().unwrap();
    assert_eq!((playback.at, playback.preview_turn, playback.no_replay), (395., Some(410), true));
    assert_eq!(r.view.replay_from, view::ReplayFrom::Detail);
    assert!(r.model().frame.as_ref().unwrap().sec.unwrap() <= 395.);
    assert!(r.scene().items.iter().any(|it| matches!(&it.kind, kit::scene::Kind::Text { text, .. } if text == "6:35")));
    assert!(r.at(hit).is_none());
    r.press(Hit::Node(1));
    let playback = r.playback.as_ref().unwrap();
    assert_eq!((playback.at, playback.preview_turn), (410., None));
    r.press(Hit::Back);
    assert_eq!((r.opened.as_ref().unwrap().0.as_str(), r.view.pane.offset()), (id.as_str(), scroll));
    assert!(r.at(hit).is_some());
    r.press(Hit::Back);
    assert_eq!(r.view.tab, Tab::History);
}

#[test]
fn turn_lead_in_stays_in_the_available_log_and_never_leaks_to_another_open() {
    for (to, at) in [(7_u32, 0.), (15, 0.), (16, 1.), (410, 395.), (700, 576.)] {
        let (tell, news) = channel();
        let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
        let p = just_opened();
        let id = Id::of(&p.battle.id().unwrap());
        r.view.size = (840., 1200.);
        r.live = Model { battle: Some(p.battle.clone()), ended: true, swings: p.swings.clone(), ..Default::default() };
        r.live.swings[0].to = f64::from(to) + 0.75;
        r.go(Tab::Focus);
        r.settle();
        let hit = Hit::ReplayTurn(id, to);
        r.press(hit);
        // A recomputed replay may have a different set of nodes.
        tell.send(News::Replay(Ok((p, String::new())))).unwrap();
        r.woken();
        r.settle();
        assert_eq!(r.playback.as_ref().unwrap().at, at);
        assert_eq!(r.playback.as_ref().unwrap().preview_turn, Some(to));
        assert_eq!(r.view.replay_from, view::ReplayFrom::After);
        r.press(Hit::Back);
        r.press(Hit::ReplayBattle);
        tell.send(News::Replay(Ok((just_opened(), String::new())))).unwrap();
        r.woken();
        let full = r.playback.as_ref().unwrap();
        assert_eq!((full.at, full.preview_turn), (0., None));
    }
}

#[test]
fn a_turn_request_is_scoped_to_the_finished_battle_including_failures() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let p = just_opened();
    let id = Id::of(&p.battle.id().unwrap());
    let hit = Hit::ReplayTurn(id, 400);
    r.view.size = (840., 1200.);
    r.live = Model { battle: Some(p.battle.clone()), ended: true, swings: p.swings.clone(), ..Default::default() };
    r.go(Tab::Focus);
    r.settle();
    r.click(Hit::ReplayTurn(Id::of("20260101_010000"), 400));
    r.click(Hit::ReplayTurn(id, 410));
    assert!(r.replay_target.is_none());
    r.press(hit);
    tell.send(News::Replay(Err("no log".into()))).unwrap();
    r.woken();
    r.settle();
    assert!(r.replay_target.is_none() && r.playback.is_none());
    assert_eq!(r.lists().battle_replay_err, "no log");
    r.press(hit);
    assert!(r.lists().battle_replay_err.is_empty());
    r.live.battle.as_mut().unwrap().date_time = "12.12.2026 09:24:35".into();
    tell.send(News::Replay(Ok((p, "ready".into())))).unwrap();
    r.woken();
    assert!(r.replay_target.is_none() && r.playback.is_none() && r.replay_return.is_none());
    assert!(!r.replaying.load(Ordering::Acquire));
    r.click(Hit::ReplayBattle);
    tell.send(News::Replay(Ok((just_opened(), String::new())))).unwrap();
    r.woken();
    assert_eq!(r.playback.as_ref().unwrap().at, 0.);
}

/// 录像回放 of a finished battle: ← goes back to it as it was, and from there to the list. What comes for it meanwhile
/// is not lost, and one that comes after the user has left does not pull them back.
#[test]
fn a_replay_opened_from_a_battle_goes_back_to_it_as_it_was() {
    use crate::battle::Outcome;
    let b = crate::view::tests::fixture();
    let (id, other) = (b.id().unwrap(), "20250101_120000");
    let past = |id: &str, result| Past { replay_id: None, recovery: None, id: id.into(), battle: b.clone(), result, duration: None, account: None };
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    r.history = Some(vec![past(&id, None), past(other, None)]);
    r.live = Model { battle: Some(b.clone()), ended: true, ..Default::default() };
    let hear = |r: &mut Radar, news: News| {
        tell.send(news).unwrap();
        r.woken();
        r.settle();
    };
    let ready = || News::Replay(Ok((replayed(), "已打开，1 人没查到".into())));

    // the live battle, over: asked for on 重点, the user is on 阵容 and has scrolled when it comes
    r.go(Tab::Focus);
    r.settle();
    r.press(Hit::ReplayBattle);
    assert_eq!(r.replay_target.as_ref().map(|target| &target.id), Some(&id));
    r.go(Tab::Roster);
    r.view.size.1 = 440.0;
    r.settle();
    r.click(Hit::Player(false, 1));
    r.settle();
    r.view.pane.jump(60.0);
    r.settle();
    let was = (Tab::Roster, r.view.pane.offset(), Some((false, 1)));
    assert!(was.1 > 0.0);
    hear(&mut r, News::Replaying(48));
    hear(&mut r, ready());
    assert_eq!((r.view.tab, r.view.replay_from, r.replay_at, r.view.pane.offset()), (Tab::Focus, view::ReplayFrom::After, None, 0.0));
    assert!(r.lists().playback.is_some());
    assert_eq!(r.replay, "已打开，1 人没查到", "not left at 补算中");
    r.press(Hit::Back);
    assert!(r.opened.is_none() && r.playback.is_none() && r.replay_return.is_none());
    assert_eq!((r.view.tab, r.view.pane.offset(), r.view.open), was);
    assert_eq!(r.view.replay_from, view::ReplayFrom::Settings);

    // one from 历史
    r.view.size.1 = 1500.0;
    r.go(Tab::History);
    r.settle();
    r.open(Id::of(&id));
    r.settle();
    r.press(Hit::ReplayBattle);
    hear(&mut r, ready());
    assert_eq!((r.opened.as_ref().unwrap().0.as_str(), r.view.replay_from), (REPLAY, view::ReplayFrom::Detail));
    // its curve and its result come while the playback is over it
    hear(&mut r, News::Curve(id.clone(), vec![(0.0, 0.5), (60.0, 0.6)]));
    hear(&mut r, News::History(0, Some(vec![past(&id, Some(Outcome::Win)), past(other, None)])));
    assert!(r.playback.is_some());
    r.press(Hit::Back);
    let (on, m) = r.opened.as_ref().unwrap();
    assert_eq!((on, m.curve.len(), m.past), (&id, 2, Some((Some(Outcome::Win), None))));
    assert_eq!((r.view.tab, r.view.from, r.playback.is_none()), (Tab::Focus, Tab::History, true));
    r.press(Hit::Back);
    assert!(r.opened.is_none() && r.replay_return.is_none());
    assert_eq!((r.view.tab, r.view.stats.flash), (Tab::History, Some(Id::of(&id))));

    // asked for on the live page, there when the same battle is open from 历史: the way back names what it leads to
    r.go(Tab::Focus);
    r.settle();
    r.press(Hit::ReplayBattle);
    r.go(Tab::History);
    r.open(Id::of(&id));
    r.settle();
    hear(&mut r, ready());
    assert_eq!(r.view.replay_from, view::ReplayFrom::Detail);
    r.press(Hit::Back);
    assert_eq!(r.opened.as_ref().unwrap().0, id);

    // left meanwhile: for a list, for another battle, on the way out, or by the next battle
    let dropped = |r: &mut Radar, why: &str| {
        hear(r, ready());
        assert!(r.playback.is_none() && r.replay_return.is_none() && r.replay_target.is_none(), "{why}");
        assert_eq!(r.replay, "", "{why}");
    };
    let ask = |r: &mut Radar| {
        r.go(Tab::Focus);
        r.settle();
        r.press(Hit::ReplayBattle);
    };
    ask(&mut r);
    r.go(Tab::Settings);
    dropped(&mut r, "设置");
    assert_eq!(r.view.tab, Tab::Settings);
    r.go(Tab::History);
    r.open(Id::of(&id));
    ask(&mut r);
    r.go(Tab::History);
    r.open(Id::of(other));
    dropped(&mut r, "another battle");
    assert_eq!(r.opened.as_ref().unwrap().0, other);
    r.settle();
    r.press(Hit::ReplayBattle);
    r.click(Hit::Back);
    dropped(&mut r, "going back");
    assert_eq!(r.view.tab, Tab::History);
    ask(&mut r);
    r.live = Model { battle: Some(Battle { date_time: "01.01.2027 12:00:00".into(), ..b.clone() }), ..Default::default() };
    dropped(&mut r, "the next battle");
    assert!(r.opened.is_none());
}

#[test]
fn why_a_battle_did_not_replay_is_said_of_that_battle_only() {
    let b = crate::view::tests::fixture();
    let (id, other) = (b.id().unwrap(), "20250101_120000");
    let past = |id: &str| Past { replay_id: None, recovery: None, id: id.into(), battle: b.clone(), result: None, duration: None, account: None };
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    r.history = Some(vec![past(&id), past(other)]);
    r.go(Tab::History);
    r.open(Id::of(&id));
    r.settle();
    r.press(Hit::ReplayBattle);
    let why = "没打开：找不到这局的录像和记录";
    for news in [News::Replaying(48), News::Replay(Err(why.into()))] {
        tell.send(news).unwrap();
        r.woken();
    }
    r.settle();
    assert_eq!((r.lists().battle_replay_err, r.replay.as_str(), r.replay_at), (why, "", None));
    r.go(Tab::History);
    assert_eq!(r.lists().battle_replay_err, "", "the live page, with no battle");
    r.open(Id::of(other));
    assert_eq!(r.lists().battle_replay_err, "", "another battle");
    // the same battle as the live one: said once it is over
    r.go(Tab::History);
    r.go(Tab::Focus);
    r.live = Model { battle: Some(b.clone()), ..Default::default() };
    assert_eq!(r.lists().battle_replay_err, "");
    r.live.ended = true;
    r.bump_scene();
    r.settle();
    assert_eq!(r.lists().battle_replay_err, why);
    // a new attempt takes it away
    r.press(Hit::ReplayBattle);
    assert_eq!(r.lists().battle_replay_err, "");
}

/// 战绩 over the saved /recent, in a window `h` high, asking nothing of a server.
fn radar(h: f32) -> Radar {
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let got = answer();
    r.history = Some(logged(&got));
    r.recent = Some(got);
    r.view.tab = Tab::Stats;
    r.view.size = (840.0, h);
    r.frame();
    r
}
impl Radar {
    fn frame(&mut self) {
        let (size, now) = (self.view.size, self.now + 1.0 / 60.0);
        self.tick(now, size, 1.0);
        self.scene();
    }
    /// Frames until nothing moves; at most three seconds of them.
    fn settle(&mut self) {
        for _ in 0..180 {
            self.frame();
            // a spinner or a breathing 有新版 moves for as long as it is on show: not a motion to wait out
            self.spinning.set(false);
            if !self.animating() {
                return;
            }
        }
        panic!("still moving after three seconds");
    }
    fn at(&self, hit: Hit) -> Option<Rect> {
        self.hits.borrow().iter().find(|h| h.1 == hit).map(|h| h.0)
    }
    /// To a category of 设置, as by a click on it.
    fn shelf(&mut self, topic: view::Topic) {
        self.go(Tab::Settings);
        self.settle();
        self.press(Hit::Topic(Some(topic)));
    }
    fn press(&mut self, hit: Hit) {
        let r = self.at(hit).unwrap_or_else(|| panic!("{hit:?} is not on the page"));
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        self.pointer(Pointer::Down, x, y);
        self.pointer(Pointer::Up, x, y);
        self.settle();
    }
    fn marker(&self) -> Rect {
        let mark = kit::scene::Color::hex(0xf0f2f4, 1.0);
        let scene = self.scene();
        scene.items.iter().find_map(|i| match i.kind {
            kit::scene::Kind::Fill { rect, color, .. } if color == mark && rect.h == 40.0 => Some(rect),
            _ => None,
        }).unwrap()
    }
}

#[test]
fn period_picker_validates_input_and_rejects_late_or_failed_responses() {
    let (tx, rx) = channel();
    let mut r = radar(720.);
    r.news = rx;
    r.settle();
    let week = r.selection.get();
    r.press(Hit::PeriodToggle);
    let seq = r.period_seq;
    for text in ["", "0", "-1", "1.5", "366", "3650", "not a number"] {
        tx.send(News::PeriodText(seq, text.into())).unwrap();
        r.woken();
        r.settle();
        assert!(r.view.stats.invalid_days && r.view.stats.period_open);
        assert_eq!(r.selection.get(), week);
    }
    tx.send(News::PeriodText(seq, " 21 ".into())).unwrap();
    r.woken();
    r.settle();
    let first = r.selection.get();
    assert_eq!((first.days, r.view.pending_days), (21, Some(21)));
    assert_eq!(r.recent.as_ref().unwrap().answer.window_days(), 7);
    r.press(Hit::PeriodToggle);
    r.press(Hit::PeriodDays(30));
    r.press(Hit::PeriodToggle);
    tx.send(News::PeriodText(r.period_seq, "21".into())).unwrap();
    r.woken();
    r.settle();
    let last = r.selection.get();
    assert_ne!(first, last);
    tx.send(News::Recent(first, None)).unwrap();
    tx.send(News::Recent(week, Some(answer().answer))).unwrap();
    r.woken();
    assert_eq!(r.view.pending_days, Some(21));
    assert!(!r.recent.as_ref().unwrap().down);
    tx.send(News::Recent(last, None)).unwrap();
    r.woken();
    r.settle();
    assert_eq!((r.requested_days(), r.view.pending_days), (7, None));
    assert!(r.recent.as_ref().unwrap().down);
    r.press(Hit::PeriodToggle);
    assert!(r.key_down(0x1B, 0));
    tx.send(News::PeriodText(seq, "90".into())).unwrap();
    r.woken();
    assert!(!r.view.stats.period_open);
    assert_eq!(r.requested_days(), 7);
}

#[test]
fn selected_window_empty_today_can_return_to_the_week_without_displaying_weekly_totals() {
    let (tx, rx) = channel();
    let mut r = radar(700.);
    r.news = rx;
    r.settle();
    r.press(Hit::PeriodToggle);
    r.press(Hit::PeriodDays(1));
    let mut empty = answer().answer;
    empty.stats_days = Some(1);
    for summary in std::iter::once(&mut empty.summary).chain(empty.summaries.values_mut()) {
        summary.periods.insert("selected".into(), None);
        summary.days.clear();
        assert!(summary.window().is_none());
    }
    tx.send(News::Recent(r.selection.get(), Some(empty))).unwrap();
    r.woken();
    r.settle();
    assert!(r.at(Hit::Day(None)).is_none());
    r.press(Hit::PeriodToggle);
    r.press(Hit::PeriodDays(7));
    tx.send(News::Recent(r.selection.get(), Some(answer().answer))).unwrap();
    r.woken();
    r.settle();
    assert!(r.at(Hit::Day(None)).is_some());
    assert_eq!(r.active_summary().unwrap().window().unwrap().total.battles, 67);
}

#[test]
fn period_pages_keep_totals_and_overflow_dates_reachable() {
    let (tx, rx) = channel();
    let mut r = radar(920.);
    r.news = rx;
    r.settle();
    r.press(Hit::PeriodToggle);
    r.press(Hit::PeriodDays(14));
    let mut longer = answer().answer;
    longer.stats_days = Some(14);
    let s = &mut longer.summary;
    let card = s.days.values().next().unwrap().clone();
    for day in 1..=9 { s.days.insert(format!("2026-12-{day:02}"), card.clone()); }
    let mut total = s.periods["7d"].clone().unwrap();
    total.total.battles = 101;
    s.periods.insert("selected".into(), Some(total));
    tx.send(News::Recent(r.selection.get(), Some(longer))).unwrap();
    r.woken();
    r.settle();
    let first = Day::of("2026-12-01");
    assert_eq!(r.active_summary().unwrap().window().unwrap().total.battles, 101);
    r.press(Hit::DayPage(1));
    r.press(Hit::Day(Some(first)));
    assert_eq!(r.view.stats.shown, Some(first));
    r.press(Hit::DayPage(0));
    assert_eq!((r.view.stats.shown, r.view.stats.day_page), (None, 0));
    // The curve can select a date outside the current page.
    r.click(Hit::Day(Some(first)));
    r.settle();
    assert_eq!((r.view.stats.shown, r.view.stats.day_page), (Some(first), 1));
    assert_eq!(r.marker().y, r.at(Hit::Day(Some(first))).unwrap().y);
}

#[test]
fn sparse_long_period_keeps_history_day_access_and_returns_to_the_summary() {
    let (tx, rx) = channel();
    let mut r = radar(720.);
    r.news = rx;
    r.view.size = (1060., 720.);
    r.settle();
    let deliver = |r: &mut Radar, days| {
        let mut a = answer().answer;
        if days != 7 {
            a.stats_days = Some(days);
            let period = a.summary.periods["7d"].clone();
            a.summary.periods.insert("selected".into(), period);
        }
        assert_eq!(r.selection.get().days, days);
        tx.send(News::Recent(r.selection.get(), Some(a))).unwrap();
        r.woken();
        r.settle();
    };
    let day_hits = |r: &Radar| r.hits.borrow().iter().filter(|(_, h)| matches!(h, Hit::Day(Some(_)) | Hit::DayPage(_))).count();
    // Both windows contain only two active days. The requested range decides the layout.
    r.press(Hit::PeriodToggle);
    r.press(Hit::PeriodDays(14));
    deliver(&mut r, 14);
    let daily = day_hits(&r);
    assert!(daily >= 2);
    r.press(Hit::PeriodToggle);
    tx.send(News::PeriodText(r.period_seq, "15".into())).unwrap();
    r.woken();
    r.settle();
    assert_eq!((r.view.pending_days, day_hits(&r)), (Some(15), daily));
    deliver(&mut r, 15);
    assert_eq!(day_hits(&r), 0);

    r.go(Tab::History);
    r.settle();
    let day = Day::of("2026-12-11");
    r.press(Hit::DayLink(day));
    assert_eq!((r.view.tab, r.view.stats.shown, day_hits(&r)), (Tab::Stats, Some(day), 1));
    assert_eq!(r.marker().y, r.at(Hit::Day(Some(day))).unwrap().y);
    r.press(Hit::Day(None));
    assert_eq!((r.view.stats.shown, r.requested_days(), day_hits(&r)), (None, 15, 0));
    r.press(Hit::PeriodToggle);
    r.press(Hit::PeriodDays(7));
    deliver(&mut r, 7);
    assert_eq!(day_hits(&r), daily);
}

#[test]
fn ship_history_waits_for_the_selected_period_but_includes_older_matches() {
    let (tx, rx) = channel();
    let mut r = radar(720.);
    r.view.size.0 = 1060.;
    r.news = rx;
    r.settle();
    let ship = Id::of("3552524080");
    r.press(Hit::PeriodToggle);
    r.press(Hit::PeriodDays(30));
    assert_eq!(r.view.pending_days, Some(30));
    r.click(Hit::ShipHistory(ship));
    assert_eq!(r.view.tab, Tab::Stats);

    let mut got = answer();
    got.answer.stats_days = Some(30);
    let period = got.answer.summary.periods["7d"].clone();
    got.answer.summary.periods.insert("selected".into(), period);
    got.answer.battles.clear();
    for (id, day, key) in [
        ("20241101_120000", "2024-11-01", ship.as_str()),
        ("20261212_120000", "2026-12-12", "4276041424"),
    ] {
        got.answer.battles.insert(id.into(), recent::Brief {
            id: id.into(), ship: key.into(), day: day.into(), t: "12:00".into(), div: 3,
            mode: "pvp".into(), margin: Some(0.53), win: 1, damage: 20000., ..Default::default()
        });
    }
    r.history = Some(logged(&got));
    tx.send(News::Recent(r.selection.get(), Some(got.answer))).unwrap();
    r.woken();
    r.settle();
    if let Some(pane) = r.bars.get()[0] {
        r.view.pane.fit(pane.area.h, pane.content);
        r.view.pane.jump(pane.content);
        r.settle();
    }
    r.press(Hit::ShipHistory(ship));
    r.press(Hit::ShipDivision(Some(3)));
    assert_eq!(r.view.tab, Tab::History);
    assert_eq!(r.requested_days(), 30);
    assert!(r.at(Hit::Open(Id::of("20241101_120000"))).is_some());
    assert!(r.at(Hit::Open(Id::of("20261212_120000"))).is_none());
}

#[test]
fn period_picker_and_paging_work_at_the_minimum_size() {
    for (lang, _) in Lang::ALL {
        let mut r = radar(400.);
        r.view.size = (480., 400.);
        r.view.prefs.lang = lang;
        r.settle();
        r.press(Hit::PeriodToggle);
        let custom = r.at(Hit::PeriodCustom).unwrap();
        assert!(custom.h >= 27.5);
        for days in [1, 7, 14, 30, 90] {
            let hit = Hit::PeriodDays(days);
            let b = r.at(hit).unwrap();
            assert_eq!(r.hit(b.x + b.w / 2., b.y + b.h / 2.), Some(hit));
            assert!(b.right() <= 480. && b.x >= 0. && b.h >= 27.5);
        }
        r.press(Hit::PeriodDays(90));
        assert_eq!(r.requested_days(), 90);
    }
}

#[test]
fn the_marker_follows_the_day_picked_and_back() {
    let mut r = radar(3000.0);
    let latest = Day::of(r.recent.as_ref().unwrap().answer.summary.days.keys().last().unwrap());
    assert_eq!(r.marker().y, r.at(Hit::Day(None)).unwrap().y);
    r.press(Hit::Day(Some(latest)));
    assert_eq!((r.view.stats.day, r.view.stats.shown), (Some(latest), Some(latest)));
    assert_eq!(r.marker().y, r.at(Hit::Day(Some(latest))).unwrap().y);
    r.press(Hit::Day(None));
    assert_eq!(r.marker().y, r.at(Hit::Day(None)).unwrap().y);
    assert!(r.at(Hit::Fold(Table::Rows)).is_none(), "the total has no per-battle table");
}

#[test]
fn a_bar_shows_its_battle_under_the_chart_and_the_page_stays() {
    let mut r = radar(600.0);
    r.press(Hit::Day(Some(Day::of(r.recent.as_ref().unwrap().answer.summary.days.keys().last().unwrap()))));
    r.view.pane.jump(250.0);
    r.settle();
    let bars: Vec<(Rect, Hit)> = r.hits.borrow().iter().filter(|h| matches!(h.1, Hit::Pick(_))).copied().collect();
    // the newest battle: the last column of the last line
    let (at, Hit::Pick(id)) = bars[bars.len() - 1] else { unreachable!() };
    r.press(Hit::Pick(id));
    assert_eq!((r.view.pane.offset(), r.at(Hit::Pick(id)).unwrap().y), (250.0, at.y));
    assert_eq!(r.view.stats.pick, Some(id));
    // the picked battle is a row under the bars that opens it
    let row = r.hits.borrow().iter().find(|h| h.1 == Hit::Open(id) && h.0.y > at.bottom() && h.0.y < at.bottom() + 120.0).map(|h| h.0);
    assert!(row.is_some());
    r.press(Hit::Pick(id));
    assert_eq!(r.view.stats.pick, None);
}

#[test]
fn coming_back_from_a_battle_restores_every_scroll() {
    let mut r = radar(600.0);
    r.press(Hit::Day(Some(Day::of(r.recent.as_ref().unwrap().answer.summary.days.keys().last().unwrap()))));
    r.view.pane.jump(430.0);
    r.view.stats.rows.jump(72.0);
    r.settle();
    let id = r.hits.borrow().iter().find_map(|h| match h.1 {
        Hit::Open(id) if h.0.y > 300.0 => Some(id),
        _ => None,
    }).unwrap();
    r.press(Hit::Open(id));
    assert!(r.opened.is_some() && r.view.tab == Tab::Focus && r.view.from == Tab::Stats);
    assert_eq!(r.view.pane.offset(), 0.0);
    r.press(Hit::Back);
    assert!(r.opened.is_none() && r.view.tab == Tab::Stats);
    assert_eq!((r.view.pane.offset(), r.view.stats.rows.offset(), r.view.stats.flash), (430.0, 72.0, Some(id)));
}

#[test]
fn a_folded_table_takes_the_wheel_only_when_all_of_it_is_seen() {
    let mut r = radar(600.0);
    r.press(Hit::Day(Some(Day::of(r.recent.as_ref().unwrap().answer.summary.days.keys().last().unwrap()))));
    let rows = |r: &Radar| r.bars.get()[2].unwrap();
    // the table runs off the bottom of the window: the page scrolls
    let pane_to = |r: &mut Radar, top: f32| {
        let off = r.view.pane.offset() + rows(r).area.y - top;
        r.view.pane.jump(off);
        r.settle();
    };
    pane_to(&mut r, 500.0);
    let (before, area) = (r.view.pane.offset(), rows(&r).area);
    r.wheel(area.x + 50.0, area.y + 20.0, -1.0);
    r.settle();
    assert!(r.view.pane.offset() > before && r.view.stats.rows.offset() == 0.0);
    // all of it in sight: the table scrolls, the page does not
    pane_to(&mut r, 200.0);
    let (before, area) = (r.view.pane.offset(), rows(&r).area);
    r.wheel(area.x + 50.0, area.y + 20.0, -1.0);
    r.settle();
    assert!(r.view.pane.offset() == before && r.view.stats.rows.offset() > 0.0);
    // at its end the wheel goes on to the page
    r.view.stats.rows.jump(1e6);
    r.settle();
    let area = rows(&r).area;
    r.wheel(area.x + 50.0, area.y + 20.0, -1.0);
    r.settle();
    assert!(r.view.pane.offset() > before);
}

#[test]
fn nothing_is_drawn_while_nothing_moves() {
    let mut r = radar(600.0);
    r.settle();
    assert!(!r.animating());
    // a new day moves things for a while, then the window is idle again
    let day = Day::of(r.recent.as_ref().unwrap().answer.summary.days.keys().next().unwrap());
    r.click(Hit::Day(Some(day)));
    r.frame();
    assert!(r.animating());
    r.settle();
    assert!(!r.animating());
    r.click(Hit::Fold(Table::Ships));
    r.frame();
    assert!(r.animating());
    r.settle();
    assert!(!r.animating() && r.view.stats.open[1]);
}

#[test]
fn the_backup_rows_word_what_the_server_said() {
    use serde_json::json;
    let note = |import: bool, answer: serde_json::Value| backup_note(import, Some(answer));
    assert_eq!(note(false, json!({ "battles": 115, "files": 120, "bytes": 40_055_603 })), "导出了 115 局 · 38.2 MB");
    assert_eq!(note(false, json!({ "battles": 44, "files": 2, "bytes": 3_696 })), "导出了 44 局 · 4 KB");
    assert_eq!(note(true, json!({ "battles": 37, "other": true })), "导入了 37 局");
    assert_eq!(note(true, json!({ "battles": 0, "other": true })), "对局都已有，补上了其余记录");
    assert_eq!(note(true, json!({ "battles": 0, "other": false })), "没有新东西，什么都没动");
    assert_eq!(note(true, json!({ "error": "不是海猴通鉴的备份" })), "没导入成：不是海猴通鉴的备份");
    let partial = "已导入部分记录，可重新导入补齐（近期战绩没存上）";
    assert_eq!(note(true, json!({ "partial": true, "battles": 1, "error": partial })), partial);
    assert_eq!(backup_note(false, None), "没导出成：后台没有回应");
    // what the thread brings back lands on its row; a click in the tests opens no dialog and asks nothing
    let mut r = radar(1000.0);
    r.shelf(view::Topic::Replays);
    r.press(Hit::ImportData);
    assert!(!r.backing.load(Ordering::Acquire) && r.backup[1].is_empty());
    r.backup[1] = "导入了 37 局".into();
    assert_eq!(r.lists().backup, ["", "导入了 37 局"]);
}

/// 导出诊断日志: the row can be clicked, and says how it went.
#[test]
fn the_log_row_says_how_the_export_went() {
    use std::io::{Error, ErrorKind};
    assert_eq!(log_note(&Ok(())), "已导出");
    assert_eq!(log_note(&Err(Error::from(ErrorKind::NotFound))), "没导出成：还没有日志");
    assert_eq!(log_note(&Err(Error::from(ErrorKind::AlreadyExists))), "没导出成：已有同名文件，换个名字");
    assert_eq!(log_note(&Err(Error::from(ErrorKind::PermissionDenied))), "没导出成：写不进去，换个文件夹");
    let mut r = radar(1500.0);
    r.shelf(view::Topic::Update);
    r.press(Hit::ExportLog);
    assert!(!r.backing.load(Ordering::Acquire) && r.log_note.is_empty());
    r.log_note = "已导出".into();
    assert_eq!(r.lists().log_note, "已导出");
}
/// A release newer than this program, as a look for one brings it.
fn release() -> Release {
    serde_json::from_value(serde_json::json!({"version": "9.9.9", "exe": "radar-app.exe", "size": 8_000_000, "sha256": "", "notes": ["修了一个问题"], "sig": ""})).unwrap()
}

#[test]
fn a_newer_release_asks_once_and_never_over_a_battle() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 1600.0);
    let hear = |r: &mut Radar, news: News| {
        tell.send(news).ok().unwrap();
        r.woken();
        r.frame();
    };
    // found while a battle is on: 设置 has it, its window waits
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    hear(&mut r, News::Checked(Ok(Some((vec![1], release())))));
    assert_eq!((r.view.update, r.owed, r.at(Hit::UpdateNow)), (Update::Found, true, None));
    // once it ends the window opens, whether or not the mini window is there
    r.mini(true);
    r.live.ended = true;
    r.frame();
    r.frame();
    assert!(r.saved.mini && r.view.update == Update::Asking && r.at(Hit::UpdateNow).is_some());
    assert!(r.at(Hit::Tab(Tab::Settings)).is_none(), "nothing under the window answers");
    r.mini(false);
    // 以后再说: not again while the program runs, but 设置 still opens it
    r.press(Hit::UpdateLater);
    assert_eq!((r.view.update, r.owed, r.at(Hit::UpdateNow)), (Update::Found, false, None));
    // 有新版 in the tab bar opens it from any page, over a battle too
    assert_eq!(r.view.tab, Tab::Focus);
    r.press(Hit::Check);
    assert_eq!(r.view.update, Update::Asking);
    r.press(Hit::UpdateLater);
    r.press(Hit::Tab(Tab::Settings));
    r.press(Hit::Check);
    assert_eq!(r.view.update, Update::Asking);
    // the download shows as it comes; one that fails says why and stays failed after 知道了
    hear(&mut r, News::Loaded(4_000_000));
    assert!(r.view.update == Update::Loading(4_000_000) && r.hits.borrow().is_empty());
    hear(&mut r, News::Taken(Err(update::BROKEN)));
    assert_eq!(r.view.update, Update::Broken(update::BROKEN));
    r.press(Hit::UpdateLater);
    assert_eq!((r.view.update, r.release.as_ref().map(|f| f.0.clone())), (Update::Failed(update::BROKEN), Some(vec![1])));
    // a look that fails, and one that finds nothing newer
    hear(&mut r, News::Checked(Err(update::DOWN)));
    assert_eq!(r.view.update, Update::Failed(update::DOWN));
    hear(&mut r, News::Checked(Ok(None)));
    assert_eq!(r.view.update, Update::Latest);
    r.press(Hit::Tab(Tab::Focus));
    assert!(r.at(Hit::Check).is_none(), "no 有新版 once nothing is newer");
    r.press(Hit::Tab(Tab::Settings));
    // 自动更新 is on until unticked, and kept
    assert!(r.saved.prefs.update);
    r.press(Hit::Topic(Some(view::Topic::Update)));
    r.press(Hit::Toggle(Toggle::Update));
    assert!(!r.saved.prefs.update && !r.view.prefs.update);
}

/// The server's word that a release is out starts a look for it: only a newer one, once per version told, with
#[test]
fn the_servers_hint_looks_for_a_newer_release_once() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.prefs.update = true;
    // not newer than this program, or not a version: nothing to look for
    assert!(!r.hint_wanted(update::running()) && !r.hint_wanted("0.0.1") && !r.hint_wanted("nonsense"));
    assert!(r.hint_wanted("999.0.0"));
    // looked for once: then only a higher one, so a server telling one and another in turn sets nothing going again
    // (Codex review); and not twice within HINT_GAP
    let base = std::time::Instant::now();
    (r.hinted, r.hint_at) = (Some("999.0.1".into()), Some(base));
    assert!(!r.hint_wanted_at("999.0.1", base + std::time::Duration::from_secs(1)));
    assert!(!r.hint_wanted_at("999.0.0", base + std::time::Duration::from_secs(1)));
    assert!(!r.hint_wanted_at("999.0.2", base + std::time::Duration::from_secs(1)));
    assert!(!r.hint_wanted_at("999.0.0", base + HINT_GAP));
    assert!(r.hint_wanted_at("999.0.2", base + HINT_GAP));
    // already found (and put off): not again; a later one is
    (r.hinted, r.hint_at, r.release, r.view.update) = (None, None, Some((vec![0], release())), Update::Found);
    assert!(!r.hint_wanted("9.9.9") && r.hint_wanted("10.0.0"));
    // while a look, the window or a download is on, or with 自动更新 off: no
    // nor over a failed update's window (Gemini review)
    for busy in [
        Update::Checking,
        Update::Asking,
        Update::Loading(1),
        Update::Waiting(true),
        Update::Waiting(false),
        Update::Broken("x"),
        Update::Broken(update::STUCK),
        Update::Failed(update::STUCK),
    ] {
        r.view.update = busy;
        assert!(!r.hint_wanted("10.0.0"), "hint_wanted must be false for {busy:?}");
    }
    r.view.update = Update::Latest;
    r.view.prefs.update = false;
    assert!(!r.hint_wanted("10.0.0"));
}

/// The Store version looks for no release, whoever asks: a start (`check`), the server's hint or a click; the ordinary
#[test]
fn the_store_version_never_looks_for_a_release() {
    for store in [false, true] {
        let (_tell, news) = channel();
        let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
        (r.check_hook, r.view.store) = (true, store);
        assert_eq!(r.hint_wanted("999.0.0"), !store);
        r.check();
        assert_eq!(r.checks, usize::from(!store));
        r.view.update = Update::Idle;
        r.click(Hit::Check);
        assert_eq!(r.checks, 2 * usize::from(!store));
    }
}

/// Its first window has 服务器代查 ticked and 匿名统计 not (user, 2026-12-24: "代查默认勾上"); an answer given is kept.
#[test]
fn the_store_version_starts_with_the_lookup_alone() {
    let fresh = Saved::default().for_store();
    assert!(fresh.prefs.relay && !fresh.prefs.stats && !fresh.prefs.share_asked);
    assert!(fresh.mod_purged, "its first start takes no mod out of the game: that one is the ordinary version's");
    let mut answered = Saved::default();
    (answered.prefs.share_asked, answered.prefs.relay) = (true, false);
    let kept = answered.for_store().prefs;
    assert!(kept.stats && !kept.relay);
}

/// Startup settings and self-update gate match the `msix` Cargo feature: default builds auto-update and purge old mods,
/// while `--features msix` starts in Store mode with no self-update and leaves ordinary mods alone.
#[test]
fn startup_mode_matches_msix_feature() {
    let store = radar_core::data::store();
    assert_eq!(store, cfg!(feature = "msix"));
    let saved = if store { Saved::default().for_store() } else { Saved::default() };
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, saved);
    r.view.store = store;
    if cfg!(feature = "msix") {
        assert!(!r.can_check());
        assert!(r.saved.mod_purged);
        assert!(r.view.prefs.relay && !r.view.prefs.stats);
    } else {
        assert!(r.can_check());
        assert!(!r.saved.mod_purged);
        assert!(r.view.prefs.relay && r.view.prefs.stats);
    }
}

#[test]
fn news_hint_drives_check_keeps_failed_state_and_clears_owed_on_manual_ask() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.prefs.update = true;
    r.check_hook = true;

    // 1. Live News::Hint through woken() passes want to check_for(), stamps hint_at/hint_from/hint_want, and does NOT
    // permanently lock `hinted` before a signed >= want release arrives.
    tell.send(News::Hint("999.0.1".into())).unwrap();
    r.woken();
    assert_eq!(r.checks, 1);
    assert_eq!(r.view.update, Update::Checking);
    assert_eq!(r.last_check_want.as_deref(), Some("999.0.1"));
    assert_eq!(r.hint_want.as_deref(), Some("999.0.1"));
    assert_eq!(r.hinted, None, "must not lock hinted before the target release is actually confirmed");
    let first_at = r.hint_at.expect("News::Hint must stamp monotonic hint_at");
    assert_eq!(r.hint_from, Some(Update::Idle));

    // When stale mirrors only return Ok(None), prior state returns and the same version may retry after HINT_GAP.
    tell.send(News::Checked(Ok(None))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Idle);
    assert_eq!(r.hint_from, None);
    assert_eq!(r.hint_want, None);
    assert_eq!(r.hinted, None);
    assert!(!r.hint_wanted_at("999.0.1", first_at + HINT_GAP - std::time::Duration::from_millis(1)));
    assert!(r.hint_wanted_at("999.0.1", first_at + HINT_GAP), "same hinted version must retry after HINT_GAP when stale/failed");

    // Same for network errors: still rate-limited by HINT_GAP, then retryable.
    r.hint_at = None;
    tell.send(News::Hint("999.0.1".into())).unwrap();
    r.woken();
    assert_eq!(r.checks, 2);
    let err_at = r.hint_at.unwrap();
    tell.send(News::Checked(Err(update::DOWN))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Idle);
    assert_eq!(r.hinted, None);
    assert!(!r.hint_wanted_at("999.0.1", err_at + HINT_GAP - std::time::Duration::from_millis(1)));
    assert!(r.hint_wanted_at("999.0.1", err_at + HINT_GAP));

    // Once a signed release >= want actually arrives, hinted locks out repeat checks for that version.
    r.hint_at = None;
    let confirmed: Release = serde_json::from_value(serde_json::json!({"version": "999.0.1", "exe": "radar-app.exe", "size": 1, "sha256": "", "notes": [], "sig": ""})).unwrap();
    tell.send(News::Hint("999.0.1".into())).unwrap();
    r.woken();
    assert_eq!(r.checks, 3);
    let ok_at = r.hint_at.unwrap();
    tell.send(News::Checked(Ok(Some((vec![1], confirmed))))).unwrap();
    r.woken();
    assert_eq!(r.hinted.as_deref(), Some("999.0.1"));
    assert_eq!(r.view.update, Update::Found);
    assert!(!r.hint_wanted_at("999.0.1", ok_at + HINT_GAP), "confirmed version must not re-check after HINT_GAP");
    // reset for the remaining checks below
    (r.release, r.owed, r.hinted, r.hint_at, r.view.update, r.checks) = (None, false, None, Some(first_at), Update::Idle, 1);

    // 2. Advancing r.now via tick() (minimize/restore jump) must NOT bypass monotonic HINT_GAP.
    r.tick(1000.0, SIZE, 1.0);
    tell.send(News::Hint("999.0.2".into())).unwrap();
    r.woken();
    assert_eq!(r.checks, 1, "monotonic HINT_GAP must still suppress second hint");
    assert_eq!(r.view.update, Update::Idle);
    assert!(!r.hint_wanted_at("999.0.2", first_at + HINT_GAP - std::time::Duration::from_millis(1)));
    assert!(r.hint_wanted_at("999.0.2", first_at + HINT_GAP));

    // 3. Dismissed Broken -> Failed(why): a hint returning the same stale already-failed release keeps Update::Failed(why) and !owed (4.1).
    r.hint_at = None;
    r.release = Some((vec![0], release()));
    r.owed = false;
    r.view.update = Update::Broken("boom");
    r.frame();
    r.press(Hit::UpdateLater);
    assert_eq!(r.view.update, Update::Failed("boom"));

    tell.send(News::Hint("999.0.2".into())).unwrap();
    r.woken();
    assert_eq!(r.checks, 2);
    assert_eq!(r.view.update, Update::Checking);
    assert_eq!(r.hint_from, Some(Update::Failed("boom")));

    tell.send(News::Checked(Ok(Some((vec![1], release()))))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Failed("boom"), "stale release from hint must not erase Failed state");
    assert!(!r.owed);

    // A genuinely newer release found by a later hint updates to Found and sets owed.
    r.hint_at = None;
    let later: Release = serde_json::from_value(serde_json::json!({"version": "9.9.10", "exe": "radar-app.exe", "size": 1, "sha256": "", "notes": [], "sig": ""})).unwrap();
    tell.send(News::Hint("999.0.3".into())).unwrap();
    r.woken();
    assert_eq!(r.checks, 3);
    tell.send(News::Checked(Ok(Some((vec![1], later))))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Found);
    assert!(r.owed);

    // 4. Mid-battle manual ask_update (Hit::Check -> Hit::UpdateLater) clears self.owed so post-battle frame() never re-pops (4.2).
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    r.frame();
    r.press(Hit::Check);
    assert_eq!(r.view.update, Update::Asking);
    assert!(!r.owed, "manual ask_update must clear self.owed");
    r.press(Hit::UpdateLater);
    assert_eq!(r.view.update, Update::Found);
    assert!(!r.owed);
    r.live.battle = None;
    r.frame();
    assert_eq!(r.view.update, Update::Found, "must not auto-open after battle once manually opened");

    // Subsequent hint returning same 9.9.10 keeps !owed and Found.
    r.hint_at = None;
    let later_again: Release = serde_json::from_value(serde_json::json!({"version": "9.9.10", "exe": "radar-app.exe", "size": 1, "sha256": "", "notes": [], "sig": ""})).unwrap();
    tell.send(News::Hint("999.0.4".into())).unwrap();
    r.woken();
    tell.send(News::Checked(Ok(Some((vec![1], later_again))))).unwrap();
    r.woken();
    assert!(!r.owed);
    assert_eq!(r.view.update, Update::Found);
}

/// 稍后 holds against a look the server's word started that finds the same release again; a look the user starts, or
/// one that finds a later release, offers it as before (Codex review).
#[test]
fn a_look_the_server_started_does_not_undo_later() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    // a battle on: the window stays shut, so what is owed can be read
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    let hear = |r: &mut Radar, news: News, by_hint: bool| {
        (r.release, r.owed, r.view.update, r.hint_from) = (Some((vec![0], release())), false, Update::Found, by_hint.then_some(Update::Found));
        tell.send(news).ok().unwrap();
        r.woken();
        r.frame();
        r.owed
    };
    let later: Release = serde_json::from_value(serde_json::json!({"version": "9.9.10", "exe": "radar-app.exe", "size": 1, "sha256": "", "notes": [], "sig": ""})).unwrap();
    assert!(!hear(&mut r, News::Checked(Ok(Some((vec![1], release())))), true));
    assert!(hear(&mut r, News::Checked(Ok(Some((vec![1], release())))), false));
    assert!(hear(&mut r, News::Checked(Ok(Some((vec![1], later)))), true));
    // a look the server's word started that fails or finds nothing keeps the release found and 有新版 (Gemini review);
    // one the user started reports what it got
    for news in [News::Checked(Err("x")), News::Checked(Ok(None))] {
        hear(&mut r, news, true);
        assert!(r.view.update == Update::Found && r.release.is_some() && r.hint_from.is_none());
    }
    hear(&mut r, News::Checked(Err("x")), false);
    assert_eq!(r.view.update, Update::Failed("x"));
    hear(&mut r, News::Checked(Ok(None)), false);
    assert_eq!(r.view.update, Update::Latest);
}

#[test]
fn checked_older_release_does_not_downgrade_verified_newer_release() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };

    let rel = |v: &str| -> Release {
        serde_json::from_value(serde_json::json!({"version": v, "exe": "radar-app.exe", "size": 1, "sha256": "", "notes": [], "sig": ""})).unwrap()
    };

    // 1. Hint check returning older 9.9.9 while verified 9.9.10 is owed keeps 9.9.10, owed=true, Update::Found.
    r.release = Some((vec![0], rel("9.9.10")));
    r.owed = true;
    r.view.update = Update::Checking;
    r.hint_from = Some(Update::Found);
    tell.send(News::Checked(Ok(Some((vec![1], rel("9.9.9")))))).unwrap();
    r.woken();
    assert_eq!(r.release.as_ref().map(|(l, r)| (l.clone(), r.version.clone())), Some((vec![0], "9.9.10".into())));
    assert!(r.owed);
    assert_eq!(r.view.update, Update::Found);
    assert_eq!(r.hint_from, None);

    // 2. Hint check returning older 9.9.9 while verified 9.9.10 was deferred keeps 9.9.10, !owed, Failed("boom").
    r.release = Some((vec![0], rel("9.9.10")));
    r.owed = false;
    r.view.update = Update::Checking;
    r.hint_from = Some(Update::Failed("boom"));
    tell.send(News::Checked(Ok(Some((vec![1], rel("9.9.9")))))).unwrap();
    r.woken();
    assert_eq!(r.release.as_ref().map(|(l, r)| (l.clone(), r.version.clone())), Some((vec![0], "9.9.10".into())));
    assert!(!r.owed);
    assert_eq!(r.view.update, Update::Failed("boom"));

    // 3. Manual check returning older 9.9.9 while 9.9.10 is already verified keeps 9.9.10 and offers it (owed=true, Found).
    r.release = Some((vec![0], rel("9.9.10")));
    r.owed = false;
    r.view.update = Update::Checking;
    r.hint_from = None;
    tell.send(News::Checked(Ok(Some((vec![1], rel("9.9.9")))))).unwrap();
    r.woken();
    assert_eq!(r.release.as_ref().map(|(l, r)| (l.clone(), r.version.clone())), Some((vec![0], "9.9.10".into())));
    assert!(r.owed);
    assert_eq!(r.view.update, Update::Found);
}

#[test]
fn ship_same_div_preserves_the_roster_until_details_arrive() {
    use crate::battle::{ShipModes, ShipModeCombat};
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    let who = &mut b.enemies.players[0];
    let key = (who.account_id.clone().unwrap(), who.ship.id.clone());
    let modes = |wins| ShipModes { solo: ShipModeCombat { battles: 24., wins, damage: 0. }, ..Default::default() };
    who.ship_modes = Some(modes(11.));
    r.live.battle = Some(b);
    let wins = |r: &Radar| r.live.battle.as_ref().unwrap().enemies.players[0].ship_modes.as_ref().map(|s| s.solo.wins);
    r.sevens_in();
    assert_eq!(wins(&r), Some(11.));
    r.ship_modes.insert(key, modes(12.));
    r.sevens_in();
    assert_eq!(wins(&r), Some(12.));
    // An older direct response must not discard updated or additional groups from the relay.
    let current = r.live.battle.as_mut().unwrap().enemies.players[0].ship_modes.as_mut().unwrap();
    current.solo = ShipModeCombat { battles: 25., wins: 13., ..Default::default() };
    current.div2 = ShipModeCombat { battles: 10., wins: 6., ..Default::default() };
    r.sevens_in();
    assert_eq!(wins(&r), Some(13.));
    assert_eq!(r.live.battle.as_ref().unwrap().enemies.players[0].ship_modes.as_ref().unwrap().div2.wins, 6.);
    r.live.battle.as_mut().unwrap().enemies.players[0].status = "hidden".into();
    r.sevens_in();
    assert_eq!(wins(&r), None);
}

/// 本船单排 / 双排 / 三排 of a battle of the past are looked up when a row is opened (user, 2026-12-30: "怎么这三列没有的");
/// 近7天 are not. A battle that starts meanwhile leaves no spinner, and a playback keeps them wherever it is dragged.
#[test]
fn ship_modes_are_asked_for_in_a_battle_of_the_past_and_in_a_playback() {
    use crate::battle::{ShipModeCombat, ShipModes};
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let b = crate::view::tests::fixture();
    let id = b.id().unwrap();
    let who = &b.enemies.players[0];
    let key = (who.account_id.clone().unwrap(), who.ship.id.clone());
    r.history = Some(vec![Past { replay_id: None, recovery: None, id: id.clone(), battle: b.clone(), result: None, duration: None, account: None }]);
    let first = |r: &Radar| r.opened.as_ref().unwrap().1.battle.as_ref().unwrap().enemies.players[0].clone();
    let wins = |r: &Radar| first(r).ship_modes.map(|m| m.solo.wins);
    let modes = |wins| ShipModes { solo: ShipModeCombat { battles: 24., wins, damage: 0. }, ..Default::default() };

    r.open(Id::of(&id));
    r.click(Hit::Player(true, 0));
    assert!(r.asking_modes.contains(&key) && first(&r).waits("ship_modes"));
    assert!(r.asking.is_empty(), "a battle of the past asks for no 近7天");
    let query = SevenQuery { generation: r.lineup_generation, id: key.0.clone(), ship_id: Some(key.1.clone()), yuyuko: false };
    tell.send(News::Seven(query, None, Some(modes(12.)))).unwrap();
    r.woken();
    assert_eq!((wins(&r), first(&r).waits("ship_modes")), (Some(12.), false));
    // opened again: from what is known
    r.open(Id::of(&id));
    r.click(Hit::Player(true, 0));
    assert_eq!((wins(&r), r.asking_modes.is_empty()), (Some(12.), true));

    // a battle starts while he is being looked up: that answer is not waited for
    r.ship_modes.clear();
    r.open(Id::of(&id));
    r.click(Hit::Player(true, 0));
    assert!(first(&r).waits("ship_modes"));
    tell.send(News::Battle(r.live_starts(), b.clone(), Vec::new())).unwrap();
    r.woken();
    assert!(r.opened.is_some() && !first(&r).waits("ship_modes"));

    let playback = just_opened();
    let who = &playback.battle.enemies.players[0];
    let key = (who.account_id.clone().unwrap(), who.ship.id.clone());
    r.show_replay(playback);
    r.click(Hit::Player(true, 0));
    assert!(r.asking_modes.contains(&key));
    r.asking_modes.clear();
    r.ship_modes.insert(key, modes(13.));
    r.seek(300.0);
    assert_eq!((wins(&r), first(&r).waits("ship_modes")), (Some(13.), false));
}

/// 近7天 is asked for when a live row is opened, once a battle, and the answer outlives the server's next lineups.
#[test]
fn seven_day_stats_are_asked_for_when_a_row_is_opened() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    b.enemies.players[0].account_id = Some("2001".into());
    r.live = Model { battle: Some(b.clone()), ..Default::default() };
    let first = |r: &Radar| r.live.battle.as_ref().unwrap().enemies.players[0].clone();
    r.click(Hit::Player(true, 0));
    assert!(r.asking.contains("2001") && first(&r).waits("seven") && first(&r).recent.is_none());
    r.click(Hit::Player(true, 0)); // closed and opened again: still on its way, not asked twice
    r.click(Hit::Player(true, 0));
    assert_eq!(r.asking.len(), 1);
    let recent = crate::battle::Recent { battles: 12.0, win_rate: 58.3, avg_damage: 61_000.0, ..Default::default() };
    let query = SevenQuery { generation: r.lineup_generation, id: "2001".into(), ship_id: None, yuyuko: true };
    tell.send(News::Seven(query, Some(Some(recent)), None)).unwrap();
    r.woken();
    assert!(r.asking.is_empty() && !first(&r).waits("seven") && first(&r).recent.as_ref().unwrap().battles == 12.0);
    tell.send(News::Update(r.live_starts(), b.clone())).unwrap(); // the server's rows come without it
    r.woken();
    assert_eq!(first(&r).recent.unwrap().battles, 12.0);
    // a failed ask keeps nothing; the next battle asks again
    let previous = r.lineup_generation;
    let query = SevenQuery { generation: previous, id: "2002".into(), ship_id: None, yuyuko: true };
    tell.send(News::Seven(query, None, None)).unwrap();
    tell.send(News::Battle(r.live_starts(), b.clone(), Vec::new())).unwrap();
    r.woken();
    assert!(r.sevens.is_empty() && first(&r).recent.is_none());
    // 近7天 off: nothing is asked for recent, and ship-only response never poisons sevens
    r.view.prefs.yuyuko = false;
    r.click(Hit::Player(true, 0));
    assert!(r.asking.is_empty());
    let key = ("2001".to_owned(), b.enemies.players[0].ship.id.clone());
    let response = |generation| {
        let query = SevenQuery { generation, id: key.0.clone(), ship_id: Some(key.1.clone()), yuyuko: false };
        News::Seven(query, None, Some(crate::battle::ShipModes::default()))
    };
    tell.send(response(previous)).unwrap();
    r.woken();
    assert!(r.asking_modes.contains(&key) && !r.ship_modes.contains_key(&key));
    tell.send(response(r.lineup_generation)).unwrap();
    r.woken();
    assert!(!r.asking_modes.contains(&key) && r.ship_modes.contains_key(&key));
    assert!(!r.sevens.contains_key("2001"), "ship-only response must not insert None into sevens");
    r.view.prefs.yuyuko = true;
    r.click(Hit::Player(true, 0)); // closes
    r.click(Hit::Player(true, 0)); // re-opens
    assert!(r.asking.contains("2001"));
}

#[test]
fn an_expanded_player_follows_the_account_and_a_press_does_not_follow_a_moved_row() {
    for swap in [false, true] {
        let (tell, news) = channel();
        let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
        let mut b = crate::view::tests::fixture();
        for (i, id) in ["2001", "2002"].into_iter().enumerate() {
            b.enemies.players[i].account_id = Some(id.into());
            r.notes.add(id, id, id, &Place::default(), 10);
        }
        r.live.battle = Some(b.clone());
        (r.view.tab, r.view.size) = (Tab::Roster, (1060., 1800.));
        r.click(Hit::Player(true, 0));
        r.settle();
        let (x, y) = middle(&r, Hit::NoteDel(0));
        r.pointer(Pointer::Down, x, y);
        if swap {
            b.enemies.players.swap(0, 1);
        }
        tell.send(News::Update(r.live_starts(), b)).unwrap();
        r.woken();
        r.pointer(Pointer::Up, x, y);
        assert_eq!(r.noted().unwrap().0, "2001");
        assert_eq!(r.notes.get("2001").is_some(), swap);
        assert!(r.notes.get("2002").is_some());
        if swap {
            r.settle();
            let (x, y) = middle(&r, Hit::NoteDel(0));
            r.pointer(Pointer::Down, x, y);
            r.pointer(Pointer::Up, x, y);
            assert!(r.notes.get("2001").is_none() && r.notes.get("2002").is_some());
        }
    }
}

#[test]
fn roster_update_only_asks_when_the_open_player_becomes_identifiable() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    let id = b.enemies.players[0].account_id.take().unwrap();
    let ship = b.enemies.players[0].ship.id.clone();
    r.live.battle = Some(b.clone());
    r.click(Hit::Player(true, 0));
    assert!(r.asking.is_empty() && r.asking_modes.is_empty());
    b.enemies.players[0].account_id = Some(id.clone());
    b.enemies.players.swap(0, 1);
    tell.send(News::Update(r.live_starts(), b.clone())).unwrap();
    r.woken();
    assert_eq!(r.view.open, Some((true, 1)));
    assert!(r.asking.contains(&id) && r.asking_modes.contains(&(id.clone(), ship.clone())));
    let query = SevenQuery { generation: r.lineup_generation, id, ship_id: Some(ship), yuyuko: true };
    tell.send(News::Seven(query, None, None)).unwrap();
    tell.send(News::Update(r.live_starts(), b.clone())).unwrap();
    r.woken();
    assert!(r.asking.is_empty() && r.asking_modes.is_empty(), "a lineup refresh should not retry a failed request");
    b.enemies.players[1].account_id = Some("2009".into());
    tell.send(News::Update(r.live_starts(), b)).unwrap();
    r.woken();
    assert!(r.view.open.is_none() && r.asking.is_empty() && r.asking_modes.is_empty());
}

#[test]
fn ambiguous_or_closed_rows_do_not_start_a_lookup() {
    for close in [false, true] {
        let mut b = crate::view::tests::fixture();
        let mut loading = b.clone();
        loading.enemies.players[0].account_id = None;
        let (tell, news) = channel();
        let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
        r.live.battle = Some(loading);
        r.click(Hit::Player(true, 0));
        if close {
            r.click(Hit::Player(true, 0));
        } else {
            b.enemies.players[1].name = b.enemies.players[0].name.clone();
            b.enemies.players[1].ship = b.enemies.players[0].ship.clone();
        }
        tell.send(News::Update(r.live_starts(), b)).unwrap();
        r.woken();
        assert!(r.view.open.is_none() && r.asking.is_empty() && r.asking_modes.is_empty());
    }
}

#[test]
fn a_previous_battles_answer_cannot_finish_or_overwrite_this_battles_requests() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let b = crate::view::tests::fixture();
    let id = b.enemies.players[0].account_id.clone().unwrap();
    let ship = b.enemies.players[0].ship.id.clone();
    let query = |generation, yuyuko| SevenQuery { generation, id: id.clone(), ship_id: Some(ship.clone()), yuyuko };
    let open = |r: &mut Radar| {
        tell.send(News::Battle(r.live_starts(), b.clone(), vec![])).unwrap();
        r.woken();
        r.click(Hit::Player(true, 0));
        r.lineup_generation
    };
    let old = open(&mut r);
    let current = open(&mut r);
    tell.send(News::Seven(query(old, true), Some(None), Some(Default::default()))).unwrap();
    r.woken();
    assert!(r.asking.contains(&id) && r.asking_modes.contains(&(id.clone(), ship.clone())));
    assert!(r.sevens.is_empty() && r.ship_modes.is_empty());
    tell.send(News::Seven(query(current, false), None, Some(Default::default()))).unwrap();
    r.woken();
    assert!(r.asking.contains(&id) && r.asking_modes.is_empty());
    let recent = crate::battle::Recent { battles: 12.0, ..Default::default() };
    let current = SevenQuery { ship_id: None, ..query(current, true) };
    tell.send(News::Seven(current, Some(Some(recent)), None)).unwrap();
    tell.send(News::Seven(query(old, true), Some(None), None)).unwrap();
    r.woken();
    assert_eq!(r.sevens[&id].as_ref().unwrap().battles, 12.0);
    assert!(r.asking.is_empty() && r.ship_modes.contains_key(&(id, ship)));
}

/// 玩家备注: a chip of the opened player ticks and unticks its tag, and what the box sends back is kept, by account.
#[test]
fn a_note_is_kept_on_the_opened_player() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    b.enemies.players[0].account_id = Some("2001".into());
    r.live = Model { battle: Some(b), ..Default::default() };
    r.click(Hit::NoteTag(0)); // nobody opened: nothing
    assert!(r.notes.people.is_empty());
    r.click(Hit::Player(true, 0));
    r.click(Hit::NoteTag(1));
    assert_eq!(r.notes.get("2001").unwrap().tags, [radar_core::notes::QUICK[1]]);
    // the place a line is written in comes from the battle on show
    let (_, _, place) = r.noted().unwrap();
    assert_eq!((place.map.as_str(), place.ship.as_str()), (r.live.battle.as_ref().unwrap().map.as_str(), r.live.battle.as_ref().unwrap().enemies.players[0].ship.id.as_str()));
    tell.send(News::Noted("2001".into(), "x".into(), Typed::Add(place.clone()), "会报点".into())).unwrap();
    r.woken();
    let first = r.notes.get("2001").unwrap().lines[0].clone();
    tell.send(News::Noted("2001".into(), "x".into(), Typed::Add(place), "又遇到了".into())).unwrap();
    tell.send(News::Noted("2001".into(), "x".into(), Typed::Tag, "打野王".into())).unwrap();
    tell.send(News::Noted("2001".into(), "x".into(), Typed::Edit(first), "很会报点".into())).unwrap();
    r.woken();
    let n = r.notes.get("2001").unwrap();
    assert_eq!(n.lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["又遇到了", "很会报点"]);
    assert_eq!((n.tags.len(), r.notes.custom.as_slice()), (2, &["打野王".to_string()][..]));
    r.click(Hit::NoteDel(0));
    r.click(Hit::NoteTag(1));
    assert_eq!(r.notes.get("2001").map(|n| (n.tags.clone(), n.lines.len())), Some((vec!["打野王".to_string()], 1)));
    // 小本本's page: whom it opens is the one noted, the battle's player or not
    r.click(Hit::Tab(Tab::Notebook));
    assert!(r.noted().is_none());
    r.click(Hit::Book(0, 2001));
    // by the name he had when last noted: the battle's, which the clicks there passed
    let name = r.live.battle.as_ref().unwrap().enemies.players[0].name.clone();
    assert_eq!(r.noted().map(|n| (n.0, n.1)), Some(("2001".into(), name)));
    r.click(Hit::NoteDel(0));
    r.click(Hit::NoteTag(QUICK_LEN));
    assert!(r.notes.people.is_empty(), "the last tag and line gone: he is out of 小本本");
}

const QUICK_LEN: usize = radar_core::notes::QUICK.len();

/// 阵容's right-click menu: the first tags offered, put on and taken off; another right click goes on to the next player.
#[test]
fn a_right_click_on_a_player_offers_the_first_tags() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    b.enemies.players[0].account_id = Some("2001".into());
    b.enemies.players[1].account_id = Some("2002".into());
    b.enemies.players[2].account_id = None;
    r.live = Model { battle: Some(b), ..Default::default() };
    (r.view.tab, r.view.size) = (Tab::Roster, (1060.0, 800.0));
    r.settle();
    let right = |r: &mut Radar, i: usize| {
        let at = r.at(Hit::Player(true, i)).unwrap();
        // not under a menu opened on the row above
        r.right_click(at.x + 4.0, at.y + at.h - 2.0);
        r.settle();
    };
    right(&mut r, 0);
    assert_eq!((0..9).filter(|i| r.at(Hit::QuickTag(*i)).is_some()).count(), 5);
    r.press(Hit::QuickTag(1));
    assert_eq!(r.notes.get("2001").unwrap().tags, [radar_core::notes::QUICK[1]]);
    assert!(r.quick.is_none() && r.at(Hit::QuickTag(0)).is_none() && r.view.open.is_none(), "closed, and nobody opened under it");
    right(&mut r, 0);
    r.press(Hit::QuickTag(1));
    assert!(r.notes.people.is_empty(), "ticked off again");
    // the order is the one of 标签
    r.notes.move_tag("挂机", Some("大佬"));
    right(&mut r, 0);
    let row = r.at(Hit::Player(true, 1)).unwrap();
    r.right_click(row.right() - 2.0, row.y + 2.0);
    assert_eq!(r.quick.as_ref().map(|q| q.account.as_str()), Some("2002"), "on to the next player with one click");
    r.settle();
    r.press(Hit::QuickTag(0));
    assert_eq!(r.notes.get("2002").unwrap().tags, ["挂机"]);
    // closed by a click beside it, Esc, the wheel, another window; not opened for one with no account, or under a window
    right(&mut r, 0);
    r.pointer(Pointer::Down, 2.0, r.view.size.1 - 2.0);
    r.pointer(Pointer::Up, 2.0, r.view.size.1 - 2.0);
    assert!(r.quick.is_none());
    right(&mut r, 0);
    assert!(r.key_down(0x1B, 0) && r.quick.is_none() && !r.key_down(0x1B, 0));
    right(&mut r, 0);
    r.wheel(2.0, 2.0, 1.0);
    assert!(r.quick.is_none());
    right(&mut r, 0);
    r.focus_lost();
    assert!(r.quick.is_none());
    right(&mut r, 2);
    assert!(r.quick.is_none());
    let at = r.at(Hit::Player(true, 0)).unwrap();
    r.view.mod_ask = Some(Ask::NotSaved);
    r.settle();
    r.right_click(at.x + 4.0, at.y + 4.0);
    assert!(r.quick.is_none());
}

/// 标签: a row dragged goes where it is let go, a click alone moves nothing, and a deleted tag is offered no more.
#[test]
fn a_tag_is_dragged_to_its_place() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let said = |r: &Radar| r.notes.offered().map(String::from).collect::<Vec<_>>();
    r.go(Tab::Notebook);
    r.settle();
    r.press(Hit::BookTags(true));
    let was = said(&r);
    r.press(Hit::TagRow(3));
    assert!(r.notes.order.is_none() && said(&r) == was);
    let row = |r: &Radar, i: usize| {
        let at = r.at(Hit::TagRow(i)).unwrap();
        (at.x + 60.0, at.y + at.h / 2.0)
    };
    // the last one up to the second place, over the line between the menu's and the rest
    let ((x, from), (_, to)) = (row(&r, 7), row(&r, 1));
    r.pointer(Pointer::Down, x, from);
    r.pointer(Pointer::Move, x, (from + to) / 2.0);
    r.pointer(Pointer::Leave, 0.0, 0.0); // out of the window: it stays where it was last seen
    r.settle();
    assert!(r.view.tag_drag.is_some_and(|d| d.0 == 7 && d.1 < 0.0));
    r.pointer(Pointer::Move, x, to);
    r.pointer(Pointer::Up, x, to);
    r.settle();
    let mut want = was.clone();
    let last = want.remove(7);
    want.insert(1, last);
    assert_eq!((said(&r), r.view.tag_drag, r.tag_drag.is_none()), (want.clone(), None, true));
    // and the first one down past the end
    let (x, from) = row(&r, 0);
    r.pointer(Pointer::Down, x, from);
    r.pointer(Pointer::Up, x, from + 5000.0);
    r.settle();
    want.rotate_left(1);
    assert_eq!(said(&r), want);
    // a new one comes last, with nobody noted for it
    tell.send(News::Noted(String::new(), String::new(), Typed::NewTag, "打野王".into())).unwrap();
    r.woken();
    r.settle();
    assert!(r.notes.people.is_empty() && said(&r).last().map(String::as_str) == Some("打野王"));
    // a quick one deleted, once asked
    r.press(Hit::TagDrop(0));
    assert_eq!((r.view.mod_ask, r.drop_tag.as_deref()), (Some(Ask::DropTag), Some(want[0].as_str())));
    r.press(Hit::ModYes);
    assert!(!said(&r).contains(&want[0]));
    r.press(Hit::Tab(Tab::Focus));
    r.press(Hit::Tab(Tab::Notebook));
    assert!(!r.view.book_tags);
}

/// 导入好友分组: the groups the mod wrote go on as tags, and the page says how many.
#[test]
fn the_games_groups_are_put_on() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let g = |tag: &str, ids: &[&str]| radar_core::notes::Group { tag: tag.into(), people: ids.iter().map(|i| (i.to_string(), format!("p{i}"))).collect() };
    // read from the game: listed, nothing put on until picked (user, 2026-12-17: "拉的时候没有让我选分组再导入")
    r.found(vec![g("好友", &["1", "2"]), g("黑名单", &["3"]), g("DAlao", &["1"])]);
    assert!(r.notes.people.is_empty() && r.found.len() == 3);
    r.click(Hit::Take);
    assert!(r.notes.people.is_empty(), "nothing picked");
    r.click(Hit::Group(1));
    r.click(Hit::Group(2));
    r.click(Hit::Group(0));
    r.click(Hit::Group(0));
    r.click(Hit::Take);
    assert_eq!(r.notes.people.len(), 2);
    assert_eq!(r.contacts, "新贴了 2 人 · 黑名单 1 · DAlao 1");
    assert!(r.found.is_empty() && r.view.pick == 0);
    // the window asking before the mod goes in: 不装 closes it and says so
    r.view.mod_ask = Some(crate::view::Ask::Notes);
    r.click(Hit::ModNo);
    assert!(r.view.mod_ask.is_none() && r.contacts == "没装 mod，没导入");
}

/// 导入 ApeRadar 名单: picked categories go on as 小本本 tags, and status updates the WatchList row without overwriting contacts.
#[test]
fn aperadar_watchlist_groups_are_picked_and_imported() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let json = br#"{"RU":{},"ASIA":{"9900000000000002":{"name":"Made_Up_Two","status":"Cheater"},"9900000000000001":{"name":"Made_Up_One","status":"Negtive"},"100":{"name":"GoodMate","status":"Positive"}}}"#;
    let groups = radar_core::notes::parse_aperadar_watchlist(json, "正面", "负面", "外挂/脚本").unwrap();
    tell.send(News::WatchList(Ok(groups))).unwrap();
    r.woken();
    assert_eq!(r.found.len(), 3);
    assert_eq!(r.watchlist, "读到了，选要导入的分组");
    assert!(r.contacts.is_empty());
    // pick 负面 (index 1) and 外挂/脚本 (index 2), leaving 正面 unticked
    r.click(Hit::Group(1));
    r.click(Hit::Group(2));
    r.click(Hit::Take);
    assert_eq!(r.notes.people.len(), 2);
    assert_eq!(r.notes.get("9900000000000001").unwrap().tags, ["负面"]);
    assert_eq!(r.notes.get("9900000000000002").unwrap().tags, ["外挂/脚本"]);
    assert!(r.notes.get("100").is_none());
    assert_eq!(r.watchlist, "新贴了 2 人 · 负面 1 · 外挂/脚本 1");
    assert!(r.contacts.is_empty() && r.found.is_empty() && r.view.pick == 0);
    // the error message lands on the watchlist row
    tell.send(News::WatchList(Err("文件格式不对，请选 ApeRadar 的 WatchList.json".into()))).unwrap();
    r.woken();
    assert_eq!(r.watchlist, "文件格式不对，请选 ApeRadar 的 WatchList.json");
}

/// A list file that cannot be read only says so on its row: what waits to be imported stays, with its ticks, its tags
/// and the panel open on it (reading the friends again would take the mod and a restart of the game).
#[test]
fn a_watchlist_that_cannot_be_read_leaves_the_groups_waiting() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.found(vec![watch_group("好友")]);
    r.click(Hit::Group(0));
    tell.send(News::WatchList(Err("文件没读出来".into()))).unwrap();
    r.woken();
    assert_eq!((r.found.len(), r.view.pick), (1, 1), "the friend groups went with a file that is not theirs");
    assert_eq!([r.contacts.as_str(), r.watchlist.as_str()], ["读到了，选要导入的分组", "文件没读出来"]);
    r.click(Hit::Take);
    assert_eq!(r.notes.get("7").unwrap().tags, ["好友"]);
    // a list read before the one that failed stays too
    r.found_watchlist(vec![watch_group("负面"), watch_group("外挂/脚本")]);
    r.found_targets[0] = "黑名单".into();
    r.click(Hit::Group(0));
    r.click(Hit::MapTag(1));
    tell.send(News::WatchList(Err("文件没读出来".into()))).unwrap();
    r.woken();
    assert_eq!((r.found.len(), r.view.pick, r.view.map_open), (2, 1, Some(1)));
    assert_eq!(r.found_targets, ["黑名单", "外挂/脚本"]);
}

/// 删除 mod takes the friend groups the mod read with it (user, 2026-12-18: "加上"), not an ApeRadar list, which never
/// came from the mod: that stays with its ticks, its tags and the panel open on it.
#[test]
fn taking_the_mod_out_leaves_an_aperadar_list_waiting() {
    let game = std::env::temp_dir().join(format!("potato-radar-drop-mod-list-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&game);
    std::fs::create_dir_all(game.join("bin").join("1")).unwrap();
    let ours = game.join(r"bin\1\res_mods\PnFMods\PotatoRadarFriends");
    let mut r = radar(1110.0);
    r.games = vec![Found { path: game.clone(), source: Source::GameCenter, played: None }];
    radar_core::contacts::install(&game).unwrap();
    r.found_watchlist(vec![watch_group("负面"), watch_group("外挂/脚本")]);
    r.found_targets[0] = "黑名单".into();
    r.click(Hit::Group(0));
    r.click(Hit::MapTag(1));
    r.click(Hit::DropMod);
    assert!(!ours.exists() && !r.mod_in && !r.drop_failed, "setup: the mod went");
    assert_eq!((r.found.len(), r.view.pick, r.view.map_open), (2, 1, Some(1)), "the ApeRadar list went with the mod");
    assert_eq!(r.found_targets, ["黑名单", "外挂/脚本"]);
    r.click(Hit::Take);
    assert_eq!(r.notes.get("7").unwrap().tags, ["黑名单"]);
    // the friend groups still go, and leave no tags behind
    radar_core::contacts::install(&game).unwrap();
    r.found(vec![watch_group("好友")]);
    r.click(Hit::Group(0));
    r.click(Hit::DropMod);
    assert!(r.found.is_empty() && r.found_targets.is_empty() && r.view.pick == 0 && r.view.map_open.is_none());
    let _ = std::fs::remove_dir_all(&game);
}

/// WatchList import can remap a category to an existing QUICK/custom tag or a newly typed custom tag.
#[test]
fn aperadar_watchlist_can_remap_target_tags() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.notes.make("999", "Existing", "黑名单", 1);
    let json = br#"{"ASIA":{"100":{"name":"GoodMate","status":"Positive"},"200":{"name":"BadMate","status":"Negtive"},"300":{"name":"Bot","status":"Cheater"}}}"#;
    let groups = radar_core::notes::parse_aperadar_watchlist(json, "正面", "负面", "外挂/脚本").unwrap();
    tell.send(News::WatchList(Ok(groups))).unwrap();
    r.woken();
    assert_eq!(r.found_targets, ["正面", "负面", "外挂/脚本"]);

    // remap 正面 (0) -> existing QUICK tag 大佬 (choice 1: [正面, 大佬, ...])
    r.click(Hit::MapTag(0));
    assert_eq!(r.view.map_open, Some(0));
    let choices0 = crate::view::watchlist_target_choices(&r.notes, "正面", "正面");
    let dalao = choices0.iter().position(|t| *t == "大佬").unwrap();
    r.click(Hit::PickTarget(0, dalao));
    assert_eq!(r.found_targets[0], "大佬");
    assert_eq!(r.view.map_open, None);
    assert_ne!(r.view.pick & 1, 0, "picking a target tag ticks the category");

    // remap 负面 (1) -> existing custom tag 黑名单
    let choices1 = crate::view::watchlist_target_choices(&r.notes, "负面", "负面");
    let black = choices1.iter().position(|t| *t == "黑名单").unwrap();
    r.click(Hit::PickTarget(1, black));
    assert_eq!(r.found_targets[1], "黑名单");

    // remap 外挂/脚本 (2) -> newly typed custom tag 挂哥 via News::Noted(Typed::MapTag(2))
    tell.send(News::Noted(String::new(), String::new(), typed_target(&r, 2), " 挂哥 ".into())).unwrap();
    r.woken();
    assert_eq!(r.found_targets[2], "挂哥");

    r.click(Hit::Take);
    assert_eq!(r.notes.get("100").unwrap().tags, ["大佬"]);
    assert_eq!(r.notes.get("200").unwrap().tags, ["黑名单"]);
    assert_eq!(r.notes.get("300").unwrap().tags, ["挂哥"]);
    assert!(!r.notes.custom.contains(&"大佬".to_string()), "QUICK tag must not duplicate into custom");
    assert!(r.notes.custom.contains(&"挂哥".to_string()));
    assert_eq!(r.watchlist, "新贴了 3 人 · 大佬 1 · 黑名单 1 · 挂哥 1");
    assert!(r.found_targets.is_empty());
}

#[test]
fn an_account_is_counted_once_and_only_with_the_switch_on() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    b.allies.players.iter_mut().find(|p| p.is_self).unwrap().account_id = Some("2000000901".into());
    r.live = Model { battle: Some(b), ..Default::default() };
    // not before the window about the author's server is answered
    r.woken();
    assert!(r.counting.is_empty());
    r.view.prefs.share_asked = true;
    r.woken();
    assert_eq!(r.counting, ["2000000901"]);
    // no line took it: not kept, and not asked again before the next start
    tell.send(News::Counted("2000000901".into(), false)).unwrap();
    r.woken();
    assert!(r.saved.counted.is_empty() && r.counting.len() == 1);
    // the next start asks again; a line takes it, and it is kept for good
    r.counting.clear();
    r.woken();
    tell.send(News::Counted("2000000901".into(), true)).unwrap();
    r.woken();
    assert_eq!(r.saved.counted, ["2000000901"]);
    r.counting.clear();
    r.woken();
    assert!(r.counting.is_empty());
    // 匿名统计 off: nothing is asked
    r.saved.counted.clear();
    r.view.size = (840.0, 1600.0);
    r.frame();
    r.press(Hit::Tab(Tab::Settings));
    r.press(Hit::Topic(Some(view::Topic::Share)));
    r.press(Hit::Toggle(Toggle::Stats));
    assert!(!r.view.prefs.stats);
    r.woken();
    assert!(r.counting.is_empty());
}

#[test]
fn a_window_kept_from_before_the_centre_line_roster_is_widened_once() {
    let read = |text: &str| serde_json::from_str::<Saved>(text).unwrap().upgraded();
    // a file from before 2026-12-16: brought up to the new width
    let old = read(r#"{"width": 840.0}"#);
    assert_eq!((old.width, old.wide), (SIZE.0, true));
    // narrowed again after that: it stays
    let after = read(&serde_json::to_string(&Saved { width: 900.0, ..old }).unwrap());
    assert_eq!(after.width, 900.0);
    // wider already: untouched
    assert_eq!(read(r#"{"width": 1300.0}"#).width, 1300.0);
}

#[test]
fn the_personal_correction_is_ticked_once_for_a_file_from_before() {
    let read = |text: &str| serde_json::from_str::<Saved>(text).unwrap().upgraded();
    // saved unticked before it was on by default: ticked
    let old = read(r#"{"prefs": {"personal": false}}"#);
    assert!(old.prefs.personal && old.personal_on);
    // unticked again after that: it stays
    let mut off = old;
    off.prefs.personal = false;
    assert!(!read(&serde_json::to_string(&off).unwrap()).prefs.personal);
    // a first start: on
    assert!(Saved::default().upgraded().prefs.personal);
}

/// 小窗's 不透明度 saved on the layout page is taken over with the rest of the file (`sync_mini` draws by it); the
/// settings' own ways of writing the file keep it.
#[test]
fn a_new_opacity_is_taken_over_and_kept_by_the_migration() {
    use crate::view::Band;
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let four = [Some(Band::Target1), Some(Band::Target2), Some(Band::Goal), Some(Band::Alert), None, None, None];
    let layout = Layout { mini: four, mini_opacity: 25, score: crate::view::Rating::Strength, ..Layout::default() };
    tell.send(News::Layout { epoch: r.layout_epoch, at: None, layout: Some(layout) }).unwrap();
    r.woken();
    assert_eq!(r.view.prefs.mini_opacity, 25);
    r.saved.ape_default_v1 = false;
    r.migrate_ape_default();
    assert!(r.saved.ape_default_v1);
    r.write_layout();
    assert_eq!(r.view.prefs.layout(), layout);
}

#[test]
fn account_first_is_for_new_installs_only() {
    use crate::view::Fig::*;
    let account = [Battles, Win, Pr, ShipBattles, ShipWin, ShipDamage].map(Some);
    let ship = [ShipBattles, ShipWin, ShipDamage, Battles, Win, Xp].map(Some);
    let fresh = Saved::default();
    assert_eq!(fresh.prefs.shown(false), account);
    assert_eq!(fresh.prefs.shown(true), account);
    assert_eq!(Layout::default().figs, account);
    let old: Saved = serde_json::from_str(r#"{"prefs":{"personal":true}}"#).unwrap();
    assert_eq!(old.upgraded().prefs.figs, ship);
    assert_eq!(serde_json::from_str::<Saved>("{}").unwrap().prefs.figs, ship);
    let old: Layout = serde_json::from_str(r#"{"ape":true}"#).unwrap();
    assert_eq!(old.figs, ship);
    let old: Layout = serde_json::from_str(r#"{"figs":[],"figs_live":["Hp"]}"#).unwrap();
    assert_eq!(old.figs, [None; 6]);
    assert_eq!(old.figs_live.unwrap()[0], Some(Hp));
}

/// 综合实力 is the default for who never set the layout; what others see stays (user, 2026-12-31).
#[test]
fn an_unset_layout_goes_to_overall_strength_and_a_set_one_stays() {
    use crate::view::Rating::{self, *};
    let first = |layout: &str| {
        let mut r = radar(1060.0);
        r.saved = serde_json::from_str::<Saved>("{}").unwrap().upgraded();
        r.view.prefs.set_layout(serde_json::from_str(layout).unwrap());
        r.migrate_score();
        assert!(r.saved.score_v1);
        r
    };
    let after = |layout: &str| first(layout).view.prefs.score;
    let six = r#"["ShipBattles","ShipWin","ShipDamage","Battles","Win","Xp"]"#;
    // as the program wrote them by itself: a new install of v0.1.19, and an older one
    assert_eq!(after(r#"{"ape":true,"figs":["Battles","Win","Pr","ShipBattles","ShipWin","ShipDamage"]}"#), Strength);
    assert_eq!(after(&format!(r#"{{"ape":true,"figs":{six}}}"#)), Strength);
    // saved from the page, though nothing was changed on it; its own pick; figures picked before there was a page
    assert_eq!(after(&format!(r#"{{"ape":true,"group":true,"figs":{six}}}"#)), Ship);
    assert_eq!(after(r#"{"group":true,"score":"account"}"#), Account);
    assert_eq!(after(r#"{"figs":["Pr","Win"]}"#), Ship);
    // once: 单船表现 picked after it stays, and a new install has nothing to go over
    let mut r = first("{}");
    r.view.prefs.score = Ship;
    r.migrate_score();
    assert_eq!(r.view.prefs.score, Ship);
    assert!(Saved::default().score_v1 && Layout::default().score == Strength);
    assert_eq!(Rating::default(), Ship, "what a file without the word reads as");
}

/// 界面设置 glints after the update, on 阵容 only, till it is clicked once; a new install has none of it.
#[test]
fn the_layout_button_glints_till_clicked() {
    use crate::view::figs_glint;
    assert!(!Radar::bare(0, Box::new(Flat), channel().1, None, Saved::default()).view.figs_new);
    let old = serde_json::from_str::<Saved>("{}").unwrap().upgraded();
    let mut r = Radar::bare(0, Box::new(Flat), channel().1, None, old);
    (r.view.tab, r.view.envelope) = (Tab::Roster, 0.07);
    assert!(figs_glint(&r.view) > 0.9 && r.next_wake().is_some_and(|s| s < 0.05));
    let lit = r.scene_key();
    r.view.envelope = 0.6;
    assert!(figs_glint(&r.view) == 0.0 && r.next_wake().is_some_and(|s| s > 0.5), "at rest it does not draw");
    assert!(lit != r.scene_key());
    r.view.envelope = 0.07;
    r.view.tab = Tab::Focus;
    assert!(!r.view.glints());
    r.view.tab = Tab::Roster;
    r.click(Hit::Figs);
    assert!(r.saved.figs_clicked && !r.view.figs_new && figs_glint(&r.view) == 0.0);
}

#[test]
fn hardware_acceleration_defaults_on_and_remembers_an_explicit_opt_out() {
    assert!(Saved::default().prefs.hardware_acceleration);
    for old in [r#"{}"#, r#"{"prefs":{"dark":true}}"#] {
        let saved: Saved = serde_json::from_str(old).unwrap();
        assert!(saved.upgraded().prefs.hardware_acceleration);
    }
    let mut r = radar(1060.0);
    r.click(Hit::Toggle(Toggle::HardwareAcceleration));
    assert!(!kit::renderer::hardware_acceleration());
    let text = serde_json::to_string(&r.saved).unwrap();
    let saved: Saved = serde_json::from_str(&text).unwrap();
    assert!(!saved.upgraded().prefs.hardware_acceleration);
    r.click(Hit::Toggle(Toggle::HardwareAcceleration));
    assert!(r.saved.prefs.hardware_acceleration);
    assert!(kit::renderer::hardware_acceleration());
}

#[test]
fn dark_mode_and_custom_roster_survive_each_others_updates() {
    let layout: Layout = serde_json::from_str(
        r#"{"ape":false,"group":false,"figs":["Win",null,"Pr"],"figs_live":["Hp"],"mini":["Goal"],"mini_opacity":41}"#,
    ).unwrap();
    let mut r = radar(900.0);
    r.click(Hit::Toggle(Toggle::Dark));
    r.apply_layout(None, Some(layout));
    assert!(r.view.prefs.dark);
    r.click(Hit::Toggle(Toggle::Dark));
    let p = r.view.prefs;
    assert!(!p.dark);
    assert_eq!(p.shown(false), layout.figs);
    assert_eq!(p.shown(true), layout.figs_live.unwrap());
    assert_eq!((p.ape, p.group, p.mini, p.mini_opacity), (layout.ape, layout.group, layout.mini, layout.mini_opacity));
}

#[test]
fn ape_default_migration_runs_once_and_preserves_custom_layout() {
    use crate::view::{Band, Fig};
    // fresh install defaults to 海猴式 with divisions grouped (`ape: true, group: None`, `together() == true`)
    let fresh = Saved::default();
    assert!(fresh.ape_default_v1 && fresh.prefs.ape && fresh.prefs.group.is_none() && fresh.prefs.together());
    let fresh_layout = Layout::default();
    assert!(fresh_layout.ape && fresh_layout.group.is_none());

    // existing user (`ape_default_v1` absent -> false) with custom layout (`ape: false, group: Some(true)`)
    let old: Saved = serde_json::from_str(r#"{"prefs": {"personal": true}}"#).unwrap();
    assert!(!old.ape_default_v1);
    let mut r = radar(900.0);
    r.saved = old.upgraded();
    r.view.prefs.ape = false;
    r.view.prefs.group = Some(true);
    r.view.prefs.figs = [Some(Fig::Pr), Some(Fig::Dealt), None, None, None, None];
    r.view.prefs.figs_live = Some([Some(Fig::Hp), None, None, None, None, None]);
    r.view.prefs.mini = [Some(Band::Goal), None, None, None, None, None, None];
    r.migrate_ape_default();
    assert!(r.saved.ape_default_v1);
    assert!(r.view.prefs.ape);
    assert_eq!(r.view.prefs.group, Some(true));
    assert!(r.view.prefs.together());
    assert_eq!(r.view.prefs.figs, [Some(Fig::Pr), Some(Fig::Dealt), None, None, None, None]);
    assert_eq!(r.view.prefs.figs_live, Some([Some(Fig::Hp), None, None, None, None, None]));
    assert_eq!(r.view.prefs.mini, [Some(Band::Goal), None, None, None, None, None, None]);

    // existing user with `ape: false, group: None` gets `ape: true, group: None, together() == true`
    let mut r_none = radar(900.0);
    r_none.saved = serde_json::from_str::<Saved>(r#"{"prefs": {"personal": true}}"#).unwrap().upgraded();
    r_none.view.prefs.ape = false;
    r_none.view.prefs.group = None;
    r_none.migrate_ape_default();
    assert!(r_none.view.prefs.ape && r_none.view.prefs.group.is_none() && r_none.view.prefs.together());

    // existing user who explicitly unticked grouping (`ape: false, group: Some(false)`) keeps it ungrouped
    let mut r_apart = radar(900.0);
    r_apart.saved = serde_json::from_str::<Saved>(r#"{"prefs": {"personal": true}}"#).unwrap().upgraded();
    r_apart.view.prefs.ape = false;
    r_apart.view.prefs.group = Some(false);
    r_apart.migrate_ape_default();
    assert!(r_apart.view.prefs.ape && r_apart.view.prefs.group == Some(false) && !r_apart.view.prefs.together());

    // user switches back to 自定义 (`ape: false`): subsequent restart keeps it
    r.view.prefs.ape = false;
    r.view.prefs.group = Some(true);
    r.migrate_ape_default();
    assert!(!r.view.prefs.ape);
    assert_eq!(r.view.prefs.group, Some(true));
}

#[test]
fn ship_row_opens_the_whole_history_and_keeps_the_division_on_back() {
    let ship = Id::of("3552524080");
    let mut r = radar(720.);
    r.view.size.0 = 1060.;
    let got = r.recent.as_mut().unwrap();
    // Keep the statistics cards intact. The third match is outside even the week.
    got.answer.battles.clear();
    for (id, day, div, key) in [
        ("20261211_120000", "2026-12-11", 1, ship.as_str()),
        ("20261210_120000", "2026-12-10", 2, ship.as_str()),
        ("20261101_120000", "2026-11-01", 3, ship.as_str()),
        ("20261209_120000", "2026-12-09", 1, "4276041424"),
    ] {
        got.answer.battles.insert(id.into(), recent::Brief {
            id: id.into(), ship: key.into(), day: day.into(), t: "12:00".into(), div,
            mode: "pvp".into(), margin: Some(0.55), ..Default::default()
        });
    }
    r.history = Some(logged(got));
    r.refresh_hist_days();
    r.settle();
    r.press(Hit::Day(Some(Day::of("2026-12-11"))));
    let pane = r.bars.get()[0].unwrap();
    r.view.pane.fit(pane.area.h, pane.content);
    r.view.pane.jump(pane.content);
    r.settle();
    let row = r.at(Hit::ShipHistory(ship)).unwrap();
    for x in [row.x + 4., row.right() - 4.] {
        assert_eq!(r.hit(x, row.y + row.h / 2.), Some(Hit::ShipHistory(ship)));
    }
    r.press(Hit::ShipHistory(ship));
    assert_eq!(r.view.tab, Tab::History);
    assert_eq!(r.view.ship_filter, Some(view::ShipFilter { ship, division: None }));
    let matches = |r: &Radar| r.hits.borrow().iter().filter_map(|(_, h)| match h {
        Hit::Open(id) => Some(*id),
        _ => None,
    }).collect::<Vec<_>>();
    let all = ["20261211_120000", "20261210_120000", "20261101_120000"].map(Id::of);
    assert_eq!(matches(&r), all);
    for (size, id) in [(1, all[0]), (2, all[1]), (3, all[2])] {
        r.press(Hit::ShipDivision(Some(size)));
        assert_eq!(matches(&r), [id]);
    }
    r.press(Hit::Open(all[2]));
    assert_eq!(r.opened.as_ref().unwrap().0, all[2].as_str());
    r.press(Hit::Back);
    assert_eq!(r.view.tab, Tab::History);
    assert_eq!(r.view.ship_filter, Some(view::ShipFilter { ship, division: Some(3) }));
    assert_eq!(matches(&r), [all[2]]);
    r.press(Hit::ShipDivision(None));
    assert_eq!(matches(&r), all);
    r.press(Hit::ClearShip);
    assert!(r.view.ship_filter.is_none() && r.at(Hit::ShipDivision(None)).is_none());
    assert!(r.at(Hit::Open(Id::of("20261209_120000"))).is_some());
}

#[test]
fn empty_ship_history_still_allows_clearing_and_switching_mode_or_account() {
    for exit in [Hit::ClearShip, Hit::Mode(recent::BattleMode::Ranked), Hit::Account] {
        let mut r = radar(1800.);
        let a = &mut r.recent.as_mut().unwrap().answer;
        a.accounts = vec![
            recent::Account { id: 2_000_000_910, region: "ASIA".into(), name: "alpha".into() },
            recent::Account { id: 500_000_901, region: "EU".into(), name: "bravo".into() },
        ];
        a.account = Some(a.accounts[0].id);
        for b in a.battles.values_mut() { b.div = 1; }
        r.refresh_hist_days();
        r.settle();
        r.press(Hit::ShipHistory(Id::of("3552524080")));
        r.press(Hit::ShipDivision(Some(2)));
        assert!(!r.hits.borrow().iter().any(|(_, h)| matches!(h, Hit::Open(_))));
        assert!(r.at(Hit::ShipDivision(None)).is_some());
        r.press(exit);
        assert!(r.view.ship_filter.is_none(), "{exit:?}");
        assert!(r.at(Hit::ClearShip).is_none());
    }
}

#[test]
fn clicking_account_switch_cycles_accounts_and_resets_stats_day() {
    let mut r = radar(900.0);
    let got = r.recent.as_mut().unwrap();
    got.answer.accounts = vec![
        recent::Account { id: 2_000_000_910, region: "ASIA".into(), name: "gasome".into() },
        recent::Account { id: 500_000_901, region: "EU".into(), name: "gasomeeuro".into() },
    ];
    got.answer.account = Some(2_000_000_910); // unasked, the server answers for the one last played
    let day = Day::of(got.answer.summary.days.keys().next().unwrap());
    r.view.stats.day = Some(day);
    r.view.stats.shown = Some(day);
    r.frame();
    let said = |r: &Radar| crate::view::account_label(&r.recent.as_ref().unwrap().answer).unwrap();
    assert_eq!((said(&r).as_str(), r.account), ("亚服 · gasome", None));
    r.press(Hit::Account);
    assert_eq!(r.account, Some(500_000_901));
    assert_eq!(r.selection.get().account.unwrap_or(0), 500_000_901);
    assert_eq!((r.view.stats.day, r.view.stats.shown), (None, None));
    assert_eq!(said(&r), "亚服 · gasome", "the battles on show are still gasome's: the switch must not name the account just picked");
    r.recent.as_mut().unwrap().answer.account = Some(500_000_901); // its answer is in
    assert_eq!(said(&r), "欧服 · gasomeeuro");
    // the next start: 全部账号 is remembered, one account is not (the account played since would stay out of sight)
    let restarted = |r: &Radar| Radar::bare(0, Box::new(Flat), channel().1, None, serde_json::from_str(&serde_json::to_string(&r.saved).unwrap()).unwrap()).account;
    assert_eq!(restarted(&r), None);
    r.press(Hit::Account);
    assert_eq!((r.account, r.selection.get().account.unwrap_or(0)), (Some(ALL), ALL));
    assert_eq!(restarted(&r), Some(ALL));
    r.press(Hit::Account);
    assert_eq!((r.account, r.selection.get().account.unwrap_or(0)), (None, 0));
    assert_eq!(restarted(&r), None);
}

#[test]
fn recent_opens_on_the_account_last_played_and_answers_for_another_are_dropped() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let acc_a = recent::Account { id: 1001, region: "ASIA".into(), name: "alpha".into() };
    let acc_b = recent::Account { id: 2002, region: "EU".into(), name: "beta".into() };
    let mut all = crate::view::tests::answer().answer;
    all.accounts = vec![acc_a.clone(), acc_b.clone()];
    all.account = None;
    let mut filtered_a = all.clone();
    filtered_a.account = Some(acc_a.id);

    let mut filtered_b = all.clone();
    filtered_b.account = Some(acc_b.id);
    let hear = |r: &mut Radar, answer: &recent::Answer| {
        tell.send(News::Recent(r.selection.get(), Some(answer.clone()))).unwrap();
        r.woken();
        r.recent.as_ref().map(|g| g.answer.account)
    };

    // Unpicked, only the answer for the account last played (the first listed) is taken.
    assert_eq!(hear(&mut r, &all), None, "everyone's battles were not asked for");
    assert_eq!(hear(&mut r, &filtered_b), None, "nor those of the other account");
    assert_eq!(hear(&mut r, &filtered_a), Some(Some(acc_a.id)));
    // Another account played since is the first listed from then on, and is followed.
    let mut played_b = filtered_b.clone();
    played_b.accounts.reverse();
    assert_eq!(hear(&mut r, &played_b), Some(Some(acc_b.id)));

    r.account = Some(ALL);
    r.selection.choose(r.account, recent::DEFAULT_DAYS);
    assert_eq!(hear(&mut r, &filtered_a), Some(Some(acc_b.id)), "one account's answer is stale now");
    assert_eq!(hear(&mut r, &all), Some(None));

    r.account = Some(acc_b.id);
    r.selection.choose(r.account, recent::DEFAULT_DAYS);
    assert_eq!(hear(&mut r, &all), Some(None), "the answer for all accounts is stale now");
    assert_eq!(hear(&mut r, &filtered_b), Some(Some(acc_b.id)));

    // An account picked that is gone from the records: back to the one last played, which is what the server answers.
    r.account = Some(9999);
    r.selection.choose(r.account, recent::DEFAULT_DAYS);
    assert_eq!(hear(&mut r, &filtered_a), Some(Some(acc_a.id)));
    assert_eq!((r.account, r.selection.get().account.unwrap_or(0)), (None, 0));
}

#[test]
fn history_refresh_upgrade_keeps_both_consent_choices_and_the_selected_modes() {
    for consent in [true, false] {
        let ui = serde_json::json!({"seen":"0.1.13","prefs":{
            "share_asked":true,"relay":consent,"stats":false,"uploads":[true,false,false,true]
        }});
        let first = serde_json::from_value::<Saved>(ui).unwrap().upgraded();
        let next = serde_json::from_slice::<Saved>(&serde_json::to_vec(&first).unwrap()).unwrap().upgraded();
        for saved in [first, next] {
            assert!(saved.prefs.share_asked);
            assert_eq!(saved.prefs.relay, consent);
            assert_eq!(saved.prefs.uploads, [true, false, false, true]);
            assert!(!saved.prefs.stats);
        }
    }
    let old = serde_json::from_str::<Saved>(r#"{"prefs":{"relay":true}}"#).unwrap();
    for saved in [old, Saved::default()] {
        assert!(!saved.upgraded().prefs.share_asked);
    }
}

#[test]
fn clicking_mode_switch_shares_mode_across_pages_and_falls_back_on_account_switch() {
    let mut r = radar(1060.0);
    r.go(Tab::Stats);
    r.settle();
    assert_eq!(r.view.mode, recent::BattleMode::Pvp);

    // Click 排位 on 战绩; switching to 历史 keeps 排位 selected
    r.press(Hit::Mode(recent::BattleMode::Ranked));
    assert_eq!(r.view.mode, recent::BattleMode::Ranked);
    assert_eq!((r.view.stats.day, r.view.stats.shown), (None, None));
    r.go(Tab::History);
    r.settle();
    assert_eq!(r.view.mode, recent::BattleMode::Ranked);
    assert!(r.hits.borrow().iter().any(|h| matches!(h.1, Hit::Mode(recent::BattleMode::Clan))));

    // Click 军团战 on 历史; switching back to 战绩 keeps 军团战 selected
    r.press(Hit::Mode(recent::BattleMode::Clan));
    assert_eq!(r.view.mode, recent::BattleMode::Clan);
    r.go(Tab::Stats);
    r.settle();
    assert_eq!(r.view.mode, recent::BattleMode::Clan);

    // Mode is session-only: Saved serialization must not include it
    let saved_val: serde_json::Value = serde_json::from_str(&serde_json::to_string(&r.saved).unwrap()).unwrap();
    assert!(saved_val.get("mode").is_none() && saved_val["prefs"].get("mode").is_none(), "{saved_val}");

    // Account switch delivering an answer with only pvp battles falls back to Pvp
    let (tell, news) = channel();
    let mut r2 = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r2.view.size = (1060.0, 720.0);
    r2.view.mode = recent::BattleMode::Clan;
    let mut pvp_only = crate::view::tests::answer().answer;
    pvp_only.summaries.clear();
    pvp_only.battles.retain(|_, b| recent::BattleMode::from_key(&b.mode) == Some(recent::BattleMode::Pvp));
    tell.send(News::Recent(r2.selection.get(), Some(pvp_only))).unwrap();
    r2.woken();
    assert_eq!(r2.view.mode, recent::BattleMode::Pvp);
}

#[test]
fn review_mt1_6_history_before_recent_does_not_hijack_default_random_mode() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 720.0);
    let mut rb = crate::view::tests::fixture();
    rb.mode = "ranked".into();
    rb.date_time = "11.12.2026 18:00:00".into();
    let ranked_only = vec![Past { replay_id: None, recovery: None, id: "20261211_180000".into(), battle: rb, result: Some(crate::battle::Outcome::Win), duration: Some(600.0), account: None }];
    tell.send(News::History(0, Some(ranked_only))).unwrap();
    r.woken();
    assert_eq!(r.view.mode, recent::BattleMode::Pvp, "News::History before /recent must keep default 随机");
    let full = crate::view::tests::answer().answer;
    tell.send(News::Recent(r.selection.get(), Some(full))).unwrap();
    r.woken();
    assert_eq!(r.view.mode, recent::BattleMode::Pvp, "first /recent with pvp battles must stay on 随机");
}

#[test]
fn review_mt1_7_account_click_with_two_account_history_falls_back_mode() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 720.0);
    let acc_a = recent::Account { id: 1001, region: "ASIA".into(), name: "alpha".into() };
    let acc_b = recent::Account { id: 2002, region: "EU".into(), name: "beta".into() };
    let mut ans_a = crate::view::tests::answer().answer;
    ans_a.accounts = vec![acc_a.clone(), acc_b.clone()];
    ans_a.account = Some(acc_a.id);
    let mut ans_b = ans_a.clone();
    ans_b.account = Some(acc_b.id);
    ans_b.summaries.clear();
    ans_b.battles.retain(|_, b| recent::BattleMode::from_key(&b.mode) == Some(recent::BattleMode::Pvp));
    let mut cb = crate::view::tests::fixture();
    cb.mode = "clan".into();
    cb.date_time = "11.12.2026 19:00:00".into();
    let mut pb = crate::view::tests::fixture();
    pb.mode = "pvp".into();
    pb.date_time = "12.12.2026 04:29:00".into();
    let hist = vec![
        Past { replay_id: None, recovery: None, id: "20261211_190000".into(), account: Some(acc_a.id), battle: cb, result: Some(crate::battle::Outcome::Win), duration: Some(600.0) },
        Past { replay_id: None, recovery: None, id: "20261212_042900".into(), account: Some(acc_b.id), battle: pb, result: Some(crate::battle::Outcome::Win), duration: Some(600.0) },
    ];
    r.account = Some(acc_a.id);
    r.selection.choose(r.account, recent::DEFAULT_DAYS);
    tell.send(News::History(0, Some(hist))).unwrap();
    tell.send(News::Recent(r.selection.get(), Some(ans_a))).unwrap();
    r.woken();
    r.go(Tab::History);
    r.settle();
    r.press(Hit::Mode(recent::BattleMode::Clan));
    assert_eq!(r.view.mode, recent::BattleMode::Clan);
    r.press(Hit::Account);
    assert_eq!(r.account, Some(acc_b.id));
    tell.send(News::Recent(r.selection.get(), Some(ans_b))).unwrap();
    r.woken();
    r.settle();
    assert_eq!(r.view.mode, recent::BattleMode::Pvp);
    assert!(!r.hits.borrow().iter().any(|h| matches!(h.1, Hit::Mode(_))));
    assert!(r.hits.borrow().iter().any(|h| h.1 == Hit::Open(Id::of("20261212_042900"))));
    assert!(!r.hits.borrow().iter().any(|h| h.1 == Hit::Open(Id::of("20261211_190000"))));
}

#[test]
fn review_mt2_3_clicking_fallback_selected_segment_on_stats_is_noop() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    let mut ans = crate::view::tests::answer().answer;
    // Remove clan from 7d summaries so it exists only in History (e.g. older than 7 days)
    ans.summaries.remove("clan");
    let day = Day::of(ans.summary.days.keys().next_back().unwrap());
    tell.send(News::Recent(r.selection.get(), Some(ans))).unwrap();
    r.woken();
    r.go(Tab::History);
    r.settle();
    r.press(Hit::Mode(recent::BattleMode::Clan));
    assert_eq!(r.view.mode, recent::BattleMode::Clan);
    r.go(Tab::Stats);
    r.settle();
    r.press(Hit::Day(Some(day)));
    assert_eq!(r.view.stats.day, Some(day));
    // Clicking the fallback-highlighted 随机 segment must not reset day/state or flip 历史's mode
    r.press(Hit::Mode(recent::BattleMode::Pvp));
    assert_eq!(r.view.stats.day, Some(day));
    assert_eq!(r.view.mode, recent::BattleMode::Clan);
    // Clicking the unselected 排位 segment still switches mode and resets day
    r.press(Hit::Mode(recent::BattleMode::Ranked));
    assert_eq!(r.view.mode, recent::BattleMode::Ranked);
    assert_eq!(r.view.stats.day, None);
}

#[test]
fn the_first_start_ends_on_settings_once_the_window_is_answered() {
    let mut r = radar(1060.0);
    r.view.share_ask = true;
    r.frame();
    r.press(Hit::Shared);
    assert!(r.view.prefs.share_asked && !r.view.share_ask);
    assert_eq!(r.view.tab, Tab::Settings);
}

#[test]
fn notebook_sections_fold_and_both_deletes_confirm_before_changing() {
    use crate::view::Ask;
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    r.notes.toggle("1", "Alpha", "黑名单", 10);
    r.notes.toggle("2", "Bravo", "黑名单", 20);
    r.notes.toggle("2", "Bravo", "大佬", 20);
    r.notes.add("3", "Charlie", "keeps me", &Place::default(), 30);
    r.notes.toggle("3", "Charlie", "黑名单", 30);
    r.go(Tab::Notebook);
    r.settle();

    // sections start folded; BookFold toggles open/closed and resets when leaving the tab
    let black_idx = crate::view::notebook_sections(&r.notes).iter().position(|k| k.as_deref() == Some("黑名单")).unwrap();
    assert!(r.book_open.is_empty());
    assert!(r.at(Hit::BookDropTag(black_idx)).is_none());
    r.press(Hit::BookFold(black_idx));
    assert!(r.book_open.contains(&Some("黑名单".to_string())));
    assert!(r.at(Hit::Book(black_idx + 1, 1)).is_some());
    assert!(r.at(Hit::BookDropTag(black_idx)).is_some());
    r.press(Hit::BookFold(black_idx));
    assert!(r.book_open.is_empty());
    assert!(r.at(Hit::Book(black_idx + 1, 1)).is_none());

    r.press(Hit::BookFold(black_idx));
    r.press(Hit::Tab(Tab::Focus));
    assert!(r.book_open.is_empty());
    r.press(Hit::Tab(Tab::Notebook));
    assert!(r.book_open.is_empty());

    // deleting a group asks first; 取消 changes nothing; 删除 drops the tag
    r.press(Hit::BookFold(black_idx));
    r.press(Hit::BookDropTag(black_idx));
    assert_eq!((r.view.mod_ask, r.drop_tag.as_deref()), (Some(Ask::DropTag), Some("黑名单")));
    r.press(Hit::ModNo);
    assert!(r.view.mod_ask.is_none() && r.drop_tag.is_none() && r.notes.get("1").is_some() && r.notes.get("2").unwrap().tags.contains(&"黑名单".to_string()));

    r.press(Hit::BookDropTag(black_idx));
    r.press(Hit::ModYes);
    assert!(r.view.mod_ask.is_none());
    assert!(r.notes.get("1").is_none());
    assert_eq!(r.notes.get("2").unwrap().tags, ["大佬"]);
    assert!(r.notes.get("3").unwrap().tags.is_empty() && r.notes.get("3").unwrap().lines.len() == 1);

    // deleting a person from his opened panel asks first; 取消 keeps him; 删除 removes him
    r.press(Hit::Book(0, 2));
    assert_eq!(r.book, Some((BookSec::Recent, 2)));
    r.press(Hit::BookDropPerson);
    assert_eq!(r.view.mod_ask, Some(Ask::DropPerson(2)));
    r.press(Hit::ModNo);
    assert!(r.view.mod_ask.is_none() && r.notes.get("2").is_some());

    r.press(Hit::BookDropPerson);
    r.press(Hit::ModYes);
    assert!(r.view.mod_ask.is_none() && r.book.is_none() && r.notes.get("2").is_none());
    assert!(r.notes.get("3").is_some());
}

#[test]
fn review_note_tag_shift_corrupts_book_open_and_open_panel() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    r.notes.toggle("1", "Alpha", "海猴", 10);
    r.notes.toggle("2", "Bravo", "黑名单", 20);
    r.go(Tab::Notebook);
    r.settle();

    // Initially sections are [Some("海猴"), Some("黑名单")] (indices 0 and 1).
    r.press(Hit::BookFold(1));
    r.press(Hit::Book(2, 2));
    // Ticking QUICK[0] ("大佬") inserts a new section at index 0, shifting "海猴"->1 and "黑名单"->2.
    r.press(Hit::NoteTag(0));

    let secs = crate::view::notebook_sections(&r.notes);
    let black_idx = secs.iter().position(|k| k.as_deref() == Some("黑名单")).unwrap();
    let monkey_idx = secs.iter().position(|k| k.as_deref() == Some("海猴")).unwrap();
    assert!(
        r.book_open.contains(&Some("黑名单".to_string()))
            && !r.book_open.contains(&Some("海猴".to_string()))
            && r.book == Some((BookSec::Tag("黑名单".into()), 2))
            && r.at(Hit::Book(black_idx + 1, 2)).is_some()
            && r.at(Hit::NoteAdd).is_some()
            && r.at(Hit::Book(monkey_idx + 1, 1)).is_none(),
        "toggling a tag shifted section indices without preserving open section or view.book: \
         secs={secs:?}, book_open={:?}, book={:?}",
        r.book_open,
        r.book
    );
}

#[test]
fn review_contacts_import_shifts_open_notebook_section() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    r.notes.add("1", "Alpha", "note only", &Place::default(), 10);
    r.go(Tab::Notebook);
    r.settle();

    // Only 未贴标签 exists at index 0; unfold it.
    r.press(Hit::BookFold(0));
    r.found = vec![radar_core::notes::Group { tag: "好友".into(), people: vec![("2".into(), "Bob".into())] }];
    r.settle();
    r.press(Hit::Group(0));
    r.press(Hit::Take);

    // After importing "好友", sections are [Some("好友"), None] (indices 0 and 1).
    assert!(
        r.book_open.contains(&None)
            && !r.book_open.contains(&Some("好友".to_string()))
            && r.at(Hit::Book(2, 1)).is_some()
            && r.at(Hit::Book(1, 2)).is_none(),
        "importing contacts shifted section indices without preserving open section: \
         secs={:?}, book_open={:?} (expected only 未贴标签 open)",
        crate::view::notebook_sections(&r.notes),
        r.book_open
    );
}

#[test]
fn review_long_tag_delete_truncates_and_hits_wrong_tag() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    let short = "a".repeat(64);
    let long = format!("{short}_extra");
    r.notes.toggle("1", "Alpha", &short, 10);
    r.notes.toggle("3", "Charlie", &short, 15);
    r.notes.toggle("2", "Bravo", &long, 20);
    r.go(Tab::Notebook);
    r.settle();

    let long_idx = crate::view::notebook_sections(&r.notes).iter().position(|k| k.as_deref() == Some(long.as_str())).unwrap();
    r.press(Hit::BookFold(long_idx));
    r.press(Hit::BookDropTag(long_idx));
    let scene = r.scene();
    let ask_texts: String = scene
        .items
        .iter()
        .filter_map(|i| match &i.kind {
            kit::scene::Kind::Text { text, .. } | kit::scene::Kind::Styled { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        ask_texts.contains(&format!("1 人会去掉「{long}」标签")),
        "confirm window should count only the full >64-byte tag (1 人), got: {ask_texts}"
    );
    r.press(Hit::ModYes);

    assert!(
        r.notes.get("2").is_none()
            && r.notes.get("1").is_some_and(|n| n.tags == vec![short.clone()])
            && r.notes.get("3").is_some_and(|n| n.tags == vec![short.clone()]),
        "Key<64> truncated the >64-byte tag and deleted the wrong 64-byte prefix tag instead: \
         person1={:?}, person2={:?}, person3={:?}",
        r.notes.get("1"),
        r.notes.get("2"),
        r.notes.get("3")
    );
}

#[test]
fn review_notebook_section_beyond_128_cannot_be_opened() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 9000.0);
    for i in 0..128 {
        r.notes.make(&format!("{}", i + 1), &format!("P{i}"), &format!("t{i:03}"), (i + 1) as u64);
    }
    r.notes.add("9999", "Untagged", "memo", &Place::default(), 200);
    r.go(Tab::Notebook);
    r.settle();

    let secs = crate::view::notebook_sections(&r.notes);
    assert_eq!(secs.len(), 129);
    assert_eq!(secs[128], None);
    r.press(Hit::BookFold(128));

    assert!(
        r.at(Hit::Book(129, 9999)).is_some(),
        "section 128 (未贴标签) could not be unfolded (book_open={:?})",
        r.book_open
    );
}

/// The sections of an opened player start folded; what is unfolded stays so for the next one opened and over another page.
#[test]
fn an_opened_players_sections_stay_as_left() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    r.go(Tab::Roster);
    r.settle();
    r.press(Hit::Player(true, 0));
    let next = |r: &Radar| r.at(Hit::Player(true, 1)).unwrap().y;
    let folded = next(&r);
    r.press(Hit::Section(2));
    r.settle();
    assert!(next(&r) > folded + 40.0 && r.view.sections == 1 << 2);
    r.press(Hit::Player(true, 1));
    r.go(Tab::Focus);
    r.go(Tab::Roster);
    r.settle();
    r.press(Hit::Player(true, 0));
    r.settle();
    assert!(next(&r) > folded + 40.0, "as it was left");
    r.press(Hit::Section(2));
    r.settle();
    assert_eq!((next(&r), r.view.sections), (folded, 0));
}

#[test]
fn review2_roster_note_mutation_collapses_note_all() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    let mut b = crate::view::tests::fixture();
    b.enemies.players[0].account_id = Some("2001".into());
    r.live = Model { battle: Some(b), ..Default::default() };
    for i in 1..=7 {
        r.notes.add("2001", "Target", &format!("line {i}"), &Place::default(), i);
    }
    r.go(Tab::Roster);
    r.settle();
    r.press(Hit::Player(true, 0));
    r.press(Hit::NoteAll);
    assert!(r.view.note_all && r.at(Hit::NoteDel(6)).is_some(), "precondition: all 7 lines expanded on Roster");

    // Toggling a tag on Roster calls self.note() -> self.prune_book(), which resets view.note_all because self.book is None.
    r.press(Hit::NoteTag(0));
    assert!(
        r.view.note_all && r.at(Hit::NoteDel(6)).is_some(),
        "toggling a tag in Roster's notebook panel collapsed 展开全部 back to 5 lines because \
         prune_book resets view.note_all whenever self.book is None (note_all={}, has_line6={})",
        r.view.note_all,
        r.at(Hit::NoteDel(6)).is_some()
    );
}

#[test]
fn review2_tab_transition_leaves_mod_ask_open_with_empty_drop_tag() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    r.notes.toggle("1", "Alpha", "黑名单", 10);
    r.go(Tab::Notebook);
    r.settle();
    r.press(Hit::BookFold(0));

    // Click 删掉这组 to open the delete modal, then switch directly to Stats (0ms immediate tab switch).
    let drop = r.at(Hit::BookDropTag(0)).expect("BookDropTag hit");
    r.pointer(Pointer::Down, drop.x + drop.w / 2.0, drop.y + drop.h / 2.0);
    r.pointer(Pointer::Up, drop.x + drop.w / 2.0, drop.y + drop.h / 2.0);
    assert_eq!((r.view.mod_ask, r.drop_tag.as_deref()), (Some(Ask::DropTag), Some("黑名单")));

    let tab = r.at(Hit::Tab(Tab::Stats)).expect("Stats tab hit");
    r.pointer(Pointer::Down, tab.x + tab.w / 2.0, tab.y + tab.h / 2.0);
    r.pointer(Pointer::Up, tab.x + tab.w / 2.0, tab.y + tab.h / 2.0);
    r.settle();
    let scene = r.scene();
    let modal_texts: Vec<&str> = scene
        .items
        .iter()
        .filter_map(|i| match &i.kind {
            kit::scene::Kind::Text { text, .. } | kit::scene::Kind::Styled { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        r.view.mod_ask.is_none(),
        "Radar::go cleared drop_tag ({:?}) without clearing view.mod_ask ({:?}), leaving a broken \
         empty-tag delete modal open on {:?}: texts={:?}",
        r.drop_tag,
        r.view.mod_ask,
        r.view.tab,
        modal_texts
    );
}

#[test]
fn prune_book_resets_note_all_when_notebook_person_pruned() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    for i in 1..=7 {
        r.notes.add("2001", "Target", &format!("line {i}"), &Place::default(), i);
    }
    r.notes.toggle("2001", "Target", "大佬", 10);
    r.go(Tab::Notebook);
    r.settle();

    let idx = crate::view::notebook_sections(&r.notes).iter().position(|k| k.as_deref() == Some("大佬")).unwrap();
    r.press(Hit::BookFold(idx));
    r.press(Hit::Book(idx + 1, 2001));
    r.press(Hit::NoteAll);
    assert!(r.view.note_all && r.book == Some((BookSec::Tag("大佬".into()), 2001)));

    // Unticking 大佬 moves 2001 out of that tag section, so prune_book closes both self.book and view.note_all.
    r.press(Hit::NoteTag(0));
    assert!(r.book.is_none() && !r.view.note_all);
}

#[test]
fn tab_transition_closes_drop_person_and_keeps_mod_asks() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 1500.0);
    r.notes.toggle("1", "Alpha", "黑名单", 10);
    r.go(Tab::Notebook);
    r.settle();
    r.press(Hit::Book(0, 1));
    r.press(Hit::BookDropPerson);
    assert_eq!(r.view.mod_ask, Some(Ask::DropPerson(1)));

    r.go(Tab::Stats);
    assert!(r.view.mod_ask.is_none());

    r.ask_mod(Ask::Notes);
    r.go(Tab::Settings);
    assert_eq!(r.view.mod_ask, Some(Ask::Notes));

    r.ask_mod(Ask::Streamer);
    r.go(Tab::Focus);
    assert_eq!(r.view.mod_ask, Some(Ask::Streamer));
}

#[test]
fn feedback_r1_5_click_send_and_cancel_while_editing_not_swallowed() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.view.prefs.share_asked = true;
    r.go(Tab::Help);
    r.settle();
    r.press(Hit::Feedback);
    assert!(r.feedback_open && r.feedback_draft.is_empty());

    // Live typing updates draft and activates Hit::FeedbackSend without leaving the EDIT box first.
    let seq = r.feedback_seq;
    tell.send(News::FeedbackLive { seq, text: "实时输入建议".into() }).unwrap();
    r.woken();
    r.frame();
    let send_rect = r.at(Hit::FeedbackSend).expect("send button enabled by live draft");

    // Simulate clicking 发送 while EDIT box is open: Down sets pressed, WM_KILLFOCUS posts FeedbackEdited, then Up fires.
    r.noting.store(true, Ordering::Release);
    let (sx, sy) = (send_rect.x + send_rect.w / 2.0, send_rect.y + send_rect.h / 2.0);
    r.pointer(Pointer::Down, sx, sy);
    tell.send(News::FeedbackEdited { seq, text: "实时输入建议".into(), send: false }).unwrap();
    r.woken();
    assert_eq!(r.pressed, Some(Hit::FeedbackSend));
    r.pointer(Pointer::Up, sx, sy);
    assert_eq!(r.feedback_status, FeedbackStatus::Sending);

    // Same focus-loss sequence when clicking 取消 must close the card on the first click.
    r.feedback_status = FeedbackStatus::Idle;
    r.frame();
    let cancel_rect = r.at(Hit::FeedbackCancel).expect("cancel button");
    let (cx, cy) = (cancel_rect.x + cancel_rect.w / 2.0, cancel_rect.y + cancel_rect.h / 2.0);
    r.noting.store(true, Ordering::Release);
    r.pointer(Pointer::Down, cx, cy);
    tell.send(News::FeedbackEdited { seq: r.feedback_seq, text: "实时输入建议".into(), send: false }).unwrap();
    r.woken();
    assert_eq!(r.pressed, Some(Hit::FeedbackCancel));
    r.pointer(Pointer::Up, cx, cy);
    assert!(!r.feedback_open);
}

#[test]
fn feedback_r1_6_dismisses_floating_input_on_scroll_resize_tab_and_modal() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 500.0);
    r.view.prefs.share_asked = true;
    r.go(Tab::Help);
    r.settle();
    r.press(Hit::Feedback);
    r.settle();

    // 1. Wheel scroll over the help pane clears the tracked HWND handle.
    r.feedback_hwnd.store(0x1234, Ordering::Release);
    let box_rect = r.at(Hit::FeedbackInput).unwrap();
    r.wheel(box_rect.x + 10.0, box_rect.y + 10.0, -1.0);
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);

    // 2. Window resize or DPI scale change in tick() clears it.
    r.feedback_hwnd.store(0x1234, Ordering::Release);
    r.tick(r.now + 0.1, (900.0, 900.0), 1.0);
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);

    r.feedback_hwnd.store(0x1234, Ordering::Release);
    r.tick(r.now + 0.1, (900.0, 900.0), 1.25);
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);

    // 3. Modal open (Update::Asking) clears it.
    r.feedback_hwnd.store(0x1234, Ordering::Release);
    r.release = Some((vec![0], release()));
    r.view.update = Update::Found;
    r.owed = true;
    r.tick(r.now + 0.1, (900.0, 900.0), 1.25);
    assert_eq!(r.view.update, Update::Asking);
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);

    // 4. Programmatic tab switch clears it.
    r.view.update = Update::Idle;
    r.feedback_hwnd.store(0x1234, Ordering::Release);
    r.go(Tab::Focus);
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);
}

#[test]
fn help_sponsor_subpage_switches_dismisses_feedback_and_resets_on_tab_reentry() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.view.prefs.share_asked = true;
    r.go(Tab::Help);
    r.settle();
    assert_eq!(r.view.help_tab, view::HelpTab::Help);

    r.press(Hit::Feedback);
    r.feedback_hwnd.store(0x1234, Ordering::Release);
    r.view.pane.jump(42.0);

    r.press(Hit::HelpTab(view::HelpTab::Sponsor));
    assert_eq!(r.view.help_tab, view::HelpTab::Sponsor);
    assert_eq!(r.view.pane.offset(), 0.0);
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);
    assert!(r.at(Hit::SponsorAfdian).is_some());
    assert!(r.at(Hit::SponsorBmc).is_none());
    r.view.prefs.lang = crate::lang::Lang::Tw;
    r.press(Hit::HelpTab(view::HelpTab::Sponsor));
    assert!(r.at(Hit::SponsorAfdian).is_some() && r.at(Hit::SponsorBmc).is_some());
    r.view.prefs.lang = crate::lang::Lang::Zh;
    r.press(Hit::HelpTab(view::HelpTab::Sponsor));

    r.press(Hit::HelpTab(view::HelpTab::Help));
    assert_eq!(r.view.help_tab, view::HelpTab::Help);

    r.press(Hit::HelpTab(view::HelpTab::Sponsor));
    assert_eq!(r.view.help_tab, view::HelpTab::Sponsor);
    r.go(Tab::Settings);
    r.go(Tab::Help);
    assert_eq!(r.view.help_tab, view::HelpTab::Help);
}

#[test]
fn help_category_switch_clears_opened_item_and_resets_on_tab_reentry() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.go(Tab::Help);
    r.settle();
    assert_eq!(r.view.help_cat, 0);

    r.press(Hit::Help(0));
    assert_eq!(r.view.help, Some(0));
    r.view.pane.jump(36.0);

    r.press(Hit::HelpCat(2));
    assert_eq!(r.view.help_cat, 2);
    assert_eq!(r.view.help, None);
    assert_eq!(r.view.pane.offset(), 0.0);
    assert!(r.at(Hit::Help(8)).is_some());

    r.go(Tab::Settings);
    r.go(Tab::Help);
    assert_eq!(r.view.help_cat, 0);
    assert_eq!(r.view.help, None);
}

#[test]
fn feedback_r1_8_local_timeout_covers_relay_fallback() {
    assert!(client::FEEDBACK_TIMEOUT >= Duration::from_secs(60));
}

#[test]
fn feedback_r1_10_day_rollover_clears_over_quota() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.feedback_remaining = 0;
    r.feedback_status = FeedbackStatus::OverQuota;

    r.apply_feedback_quota(0);
    assert_eq!(r.feedback_status, FeedbackStatus::OverQuota);

    r.apply_feedback_quota(3);
    assert_eq!(r.feedback_remaining, 3);
    assert_eq!(r.feedback_status, FeedbackStatus::Idle);
}

#[test]
fn feedback_r5_3_day_rollover_refreshes_quota_while_on_help_tab() {
    let dir = std::env::temp_dir().join(format!("potato-radar-r5-3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    radar_core::feedback::mark_today_full(&dir, "2026-12-18", 1_000).unwrap();

    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.view.prefs.share_asked = true;
    r.go(Tab::Help);
    r.settle();
    r.press(Hit::Feedback);
    r.feedback_draft = "hello".into();

    r.refresh_feedback_quota_for_day(&dir, "2026-12-18");
    r.feedback_status = FeedbackStatus::OverQuota;
    assert_eq!(r.feedback_remaining, 0);
    r.frame();
    assert!(r.at(Hit::FeedbackSend).is_none());

    // Throttled within 5 seconds -> does not refresh yet.
    r.check_feedback_day_rollover(r.now + 1.0, &dir, "2026-12-19");
    assert_eq!(r.feedback_remaining, 0);
    assert_eq!(r.feedback_status, FeedbackStatus::OverQuota);

    // Same day after 5 seconds -> still 0 and OverQuota.
    r.check_feedback_day_rollover(r.now + 6.0, &dir, "2026-12-18");
    assert_eq!(r.feedback_remaining, 0);
    assert_eq!(r.feedback_status, FeedbackStatus::OverQuota);

    // Next day after 5 seconds while staying on Tab::Help with card open -> refreshes to 3 and Idle.
    r.check_feedback_day_rollover(r.now + 12.0, &dir, "2026-12-19");
    assert_eq!(r.feedback_remaining, 3);
    assert_eq!(r.feedback_status, FeedbackStatus::Idle);
    assert_eq!(r.feedback_quota_day, "2026-12-19");
    r.frame();
    assert!(r.at(Hit::FeedbackSend).is_some());

    // Verify tick() does not refresh when card is closed, and does when open.
    r.feedback_open = false;
    r.feedback_quota_day = "1999-01-01".into();
    r.feedback_day_checked = 0.0;
    r.tick(20.0, (1060.0, 900.0), 1.0);
    assert_eq!(r.feedback_quota_day, "1999-01-01");

    r.feedback_open = true;
    r.feedback_remaining = 0;
    r.feedback_status = FeedbackStatus::OverQuota;
    let expected_today = radar_core::feedback::quota_remaining(&radar_core::data::dir(), &local_today());
    r.tick(20.0, (1060.0, 900.0), 1.0);
    assert_eq!(r.feedback_quota_day, local_today());
    assert_eq!(r.feedback_remaining, expected_today);
    if expected_today > 0 {
        assert_eq!(r.feedback_status, FeedbackStatus::Idle);
        r.frame();
        assert!(r.at(Hit::FeedbackSend).is_some());
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn feedback_r1_16_draft_kept_on_failure_cleared_on_success_and_consent_gate() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.go(Tab::Help);
    r.settle();

    // Consent gate: share_asked == false blocks Hit::Feedback and submit_feedback.
    r.view.prefs.share_asked = false;
    r.click(Hit::Feedback);
    assert!(!r.feedback_open);
    r.feedback_draft = "未确认前不能发".into();
    r.submit_feedback();
    assert_eq!(r.feedback_status, FeedbackStatus::Idle);

    // Failure keeps draft; quota keeps draft; success clears draft.
    r.view.prefs.share_asked = true;
    r.click(Hit::Feedback);
    r.submit_feedback();
    assert_eq!(r.feedback_status, FeedbackStatus::Sending);

    tell.send(News::FeedbackDone(client::FeedbackReply::Failed("连不上服务器".into()))).unwrap();
    r.woken();
    assert_eq!(r.feedback_draft, "未确认前不能发");
    assert_eq!(r.feedback_status, FeedbackStatus::Failed("连不上服务器".into()));

    tell.send(News::FeedbackDone(client::FeedbackReply::Quota)).unwrap();
    r.woken();
    assert_eq!(r.feedback_draft, "未确认前不能发");
    assert_eq!(r.feedback_remaining, 0);
    assert_eq!(r.feedback_status, FeedbackStatus::OverQuota);

    tell.send(News::FeedbackDone(client::FeedbackReply::Sent { id: "F20261218-01020304".into(), remaining: 2 })).unwrap();
    r.woken();
    assert!(r.feedback_draft.is_empty());
    assert_eq!(r.feedback_remaining, 2);
    assert_eq!(r.feedback_status, FeedbackStatus::Sent("F20261218-01020304".into()));
}

#[test]
fn feedback_r2_3_escape_restores_draft_and_status_and_clears_live() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.view.prefs.share_asked = true;
    r.feedback_open = true;
    r.feedback_draft = "old".into();
    r.feedback_status = FeedbackStatus::Failed("连不上服务器".into());

    let (seq, _) = r.begin_feedback_edit();
    r.noting.store(true, Ordering::Release);
    r.pressed = Some(Hit::FeedbackInput);

    *r.feedback_live.lock().unwrap() = Some("mistake".into());
    tell.send(News::FeedbackLive { seq, text: "mistake".into() }).unwrap();
    r.woken();
    assert_eq!(r.feedback_draft, "mistake");
    assert_eq!(r.feedback_status, FeedbackStatus::Idle);

    *r.feedback_live.lock().unwrap() = None;
    tell.send(News::FeedbackCanceled { seq }).unwrap();
    r.woken();
    assert_eq!(r.feedback_draft, "old");
    assert_eq!(r.feedback_status, FeedbackStatus::Failed("连不上服务器".into()));
    assert!(r.feedback_live.lock().unwrap().is_none());
    assert!(!r.noting.load(Ordering::Acquire));
    assert!(r.pressed.is_none());

    // Stale cancel from an older edit sequence must not overwrite a newer draft.
    r.feedback_seq = r.feedback_seq.wrapping_add(1);
    r.feedback_draft = "fresh".into();
    tell.send(News::FeedbackCanceled { seq }).unwrap();
    r.woken();
    assert_eq!(r.feedback_draft, "fresh");
}

#[test]
fn feedback_r2_6_smooth_scroll_momentum_dismisses_floating_input() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (720.0, 320.0);
    r.view.prefs.share_asked = true;
    r.go(Tab::Help);
    r.settle();
    r.press(Hit::Feedback);
    r.frame();

    r.view.pane.wheel(-4.0);
    r.tick(r.now + 0.016, (720.0, 320.0), 1.0);
    r.feedback_hwnd.store(0x1234, Ordering::Release);
    r.tick(r.now + 0.05, (720.0, 320.0), 1.0);
    assert!(r.view.pane.offset() > 0.5, "expected pane scroll momentum offset > 0.5, got {}", r.view.pane.offset());
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);
}

#[test]
fn feedback_r3_2_stale_edit_completion_keeps_active_session_and_noting_lock() {
    // 1. finish_feedback_edit keeps noting=true while the message is queued for woken(),
    // and only clears it on send failure (matching finish_note).
    let (tx, rx) = channel();
    let noting = AtomicBool::new(true);
    let mut woke = false;
    finish_feedback_edit(&tx, || woke = true, &noting, 1, input::MultiOutcome::Draft("s1".into()));
    assert!(woke);
    assert!(noting.load(Ordering::Acquire));
    assert!(matches!(rx.try_recv(), Ok(News::FeedbackEdited { seq: 1, text, send: false }) if text == "s1"));
    drop(rx);
    finish_feedback_edit(&tx, || {}, &noting, 2, input::MultiOutcome::Cancel);
    assert!(!noting.load(Ordering::Acquire));

    // 2. Stale FeedbackEdited / FeedbackCanceled from session 1 must not clobber session 2's
    // noting lock, pressed state, draft, live text, or before_edit snapshot.
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.view.prefs.share_asked = true;
    r.feedback_open = true;

    r.feedback_draft = "s1_orig".into();
    let (seq1, _) = r.begin_feedback_edit();
    r.feedback_draft = "s2".into();
    r.feedback_status = FeedbackStatus::Failed("连不上服务器".into());
    let (seq2, _) = r.begin_feedback_edit();
    assert_ne!(seq2, seq1);
    r.noting.store(true, Ordering::Release);
    r.pressed = Some(Hit::FeedbackInput);

    tell.send(News::FeedbackEdited { seq: seq1, text: "stale_edit".into(), send: false }).unwrap();
    tell.send(News::FeedbackCanceled { seq: seq1 }).unwrap();
    r.woken();

    assert!(r.noting.load(Ordering::Acquire), "stale completion must not unlock active session");
    assert_eq!(r.pressed, Some(Hit::FeedbackInput));
    assert_eq!(r.feedback_draft, "s2");
    assert_eq!(*r.feedback_live.lock().unwrap(), Some("s2".into()));
    assert_eq!(r.feedback_before_edit, Some(("s2".into(), FeedbackStatus::Failed("连不上服务器".into()))));

    // 3. Clicking FeedbackCancel while session 2 is open advances feedback_seq, yet session 2's
    // arriving completion still releases `noting` cleanly without applying the canceled edit.
    r.go(Tab::Help);
    r.settle();
    r.press(Hit::FeedbackCancel);
    assert!(!r.feedback_open);
    tell.send(News::FeedbackEdited { seq: seq2, text: "late_from_s2".into(), send: false }).unwrap();
    r.woken();
    assert!(!r.noting.load(Ordering::Acquire), "cancel during edit must not deadlock noting");
    assert_ne!(r.feedback_draft, "late_from_s2");
}

#[test]
fn feedback_r4_3_dismiss_before_hwnd_creation_aborts_popup() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 500.0);
    r.view.prefs.share_asked = true;
    r.go(Tab::Help);
    r.settle();
    r.press(Hit::Feedback);
    r.settle();

    // 1. Dismissing while idle leaves slot at 0 and does not poison the next edit session.
    r.dismiss_feedback_input();
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);

    // 2. Resize between begin_feedback_edit() and publish_multiline() aborts popup creation.
    let _ = r.begin_feedback_edit();
    r.tick(r.now + 0.1, (900.0, 900.0), 1.0);
    assert!(!input::publish_multiline(&r.feedback_hwnd, 0x1234));
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);

    // 3. Wheel scroll between begin_feedback_edit() and publish_multiline() aborts popup creation.
    let _ = r.begin_feedback_edit();
    let box_rect = r.at(Hit::FeedbackInput).unwrap();
    r.wheel(box_rect.x + 10.0, box_rect.y + 10.0, -1.0);
    assert!(!input::publish_multiline(&r.feedback_hwnd, 0x5678));
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);

    // 4. Normal path without dismissal publishes the HWND and a later dismiss claims it.
    let _ = r.begin_feedback_edit();
    assert!(input::publish_multiline(&r.feedback_hwnd, 0x9abc));
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0x9abc);
    assert_eq!(input::take_dismiss_target(&r.feedback_hwnd), Some(0x9abc));
    assert_eq!(r.feedback_hwnd.load(Ordering::Acquire), 0);
}

#[test]
fn update_dialogs_fold_scroll_wheel_and_startup_detection() {
    // after_update detection cases
    assert_eq!(after_update(false, "", "0.1.13"), None);
    assert_eq!(after_update(true, "", "0.1.13"), Some(""));
    assert_eq!(after_update(true, "0.1.10", "0.1.13"), Some("0.1.10"));
    assert_eq!(after_update(true, "0.1.13", "0.1.13"), None);
    assert_eq!(after_update(true, "9.9.9", "0.1.13"), None);
    assert_eq!(after_update(true, "0.0.1", "0.0.9"), None);

    let multi_log = "## 9.9.9 2026-12-20\n新功能 第一条：说明文字\n  en First: details\n修复 第二条：继续\n  en Second: more\n## 9.9.8 2026-12-19\n改进 第三条：更长的内容\n  en Third: longer line\n改进 第四条：再来一行\n改进 第五条：继续撑开高度以出现滚动条\n";
    let r_log: Release = serde_json::from_value(serde_json::json!({
        "version": "9.9.9",
        "exe": "radar-app.exe",
        "size": 8_252_416,
        "sha256": "",
        "notes": ["fallback"],
        "sig": "",
        "changelog": multi_log,
    }))
    .unwrap();
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (720.0, 400.0);
    r.go(Tab::Settings);
    r.settle();
    r.release = Some((vec![0], r_log));
    r.view.update = Update::Found;
    r.view.fold = 0b1111;
    r.view.log.fit(0.0, 1e6);
    r.view.log.jump(50.0);
    r.frame();
    // opening before-window resets fold = 1 and log = 0
    r.press(Hit::Check);
    assert_eq!((r.view.update, r.view.fold, r.view.log.offset()), (Update::Asking, 1, 0.0));

    // Release(0) collapses row 0 so row 1 comes into view at MIN height; Release(1) opens row 1; FoldAll expands all
    r.press(Hit::Release(0));
    assert_eq!(r.view.fold, 0);
    r.press(Hit::Release(1));
    assert_eq!(r.view.fold, 0b10);
    r.press(Hit::FoldAll);
    let n = view::before_entries(&r.release.as_ref().unwrap().1, update::running()).len();
    let mask = (1u64 << n) - 1;
    assert_eq!(r.view.fold, mask);

    // wheel goes only to view.log when over its area, never to view.pane beneath
    r.view.pane.fit(0.0, 1e6);
    r.view.pane.jump(100.0);
    let bar = r.bars.get()[4].expect("log bar at MIN");
    let before_pane = r.view.pane.offset();
    r.wheel(bar.area.x + 10.0, bar.area.y + 10.0, -3.0);
    r.settle();
    assert!(r.view.log.offset() > 0.0 && r.view.pane.offset() == before_pane);
    r.wheel(5.0, 5.0, -3.0);
    r.settle();
    assert_eq!(r.view.pane.offset(), before_pane);

    r.press(Hit::FoldAll);
    assert_eq!(r.view.fold, 0);
    r.press(Hit::UpdateLater);
    assert_eq!(r.view.update, Update::Found);

    // after-update dialog: wheel isolation and Seen closes it
    r.view.news = Some("0.1.10");
    r.view.fold = u64::MAX;
    r.view.log = Scroll::default();
    r.frame();
    let bar = r.bars.get()[4].expect("news log bar");
    r.wheel(bar.area.x + 10.0, bar.area.y + 10.0, -3.0);
    r.settle();
    assert!(r.view.log.offset() > 0.0 && r.view.pane.offset() == before_pane);
    r.press(Hit::Seen);
    assert_eq!((r.view.news, r.view.log.offset()), (None, 0.0));
}

#[test]
fn audit_i01_1_single_install_row_has_hit_and_wakes_stopped_server() {
    let mut r = radar(1600.0);
    r.games = vec![Found { path: r"D:\wgc".into(), source: Source::GameCenter, played: None }];
    r.word_games();
    r.shelf(view::Topic::Game);
    assert!(r.at(Hit::Game(0)).is_some(), "single listed install must expose Hit::Game(0)");
    r.press(Hit::Game(0));
    assert_eq!(r.saved.game.as_deref(), Some(std::path::Path::new(r"D:\wgc")));
    assert_eq!(r.chosen(), Some(0));
    r.own = true;
    assert!(r.serves_on_pick(0, false) && !r.serves_on_pick(0, true));
}

#[test]
fn audit_i01_4_after_update_seen_persists_only_on_dismiss_or_nothing_to_show() {
    let running = update::running();

    // Case 1: upgraded from 0.1.10, starts in mini mode -> after-update dialog is queued, seen is NOT persisted yet
    let (_tell, news) = channel();
    let saved = Saved { seen: "0.1.10".into(), mini: true, ..Default::default() };
    let mut r = Radar::bare(0, Box::new(Flat), news, None, saved);
    r.view.size = (340.0, 220.0);
    r.init_news(true, running);
    r.frame();
    assert_eq!(r.view.news, Some("0.1.10"));
    assert!(r.at(Hit::Seen).is_none(), "mini mode does not show the after-update dialog");
    assert_eq!(r.saved.seen, "0.1.10", "seen must not be persisted before the user dismisses the dialog");

    // Relaunch in full window -> dialog is still shown, and dismissing via Hit::Seen persists seen
    let (_tell, news) = channel();
    let mut saved2 = r.saved.clone();
    saved2.mini = false;
    let mut r2 = Radar::bare(0, Box::new(Flat), news, None, saved2);
    r2.view.size = (840.0, 900.0);
    r2.init_news(true, running);
    r2.frame();
    assert_eq!(r2.view.news, Some("0.1.10"));
    assert!(r2.at(Hit::Seen).is_some());
    r2.press(Hit::Seen);
    assert_eq!(r2.view.news, None);
    assert_eq!(r2.saved.seen, running);

    // Subsequent launch after dismissal -> shown once, not shown again
    let (_tell, news) = channel();
    let mut r3 = Radar::bare(0, Box::new(Flat), news, None, r2.saved.clone());
    r3.init_news(true, running);
    assert_eq!(r3.view.news, None);
    assert_eq!(r3.saved.seen, running);

    // Case 2: fresh install (had == false) -> nothing to show, seen persists immediately
    let (_tell, news) = channel();
    let mut r_fresh = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r_fresh.init_news(false, running);
    assert_eq!(r_fresh.view.news, None);
    assert_eq!(r_fresh.saved.seen, running);

    // Case 3: upgrade with no release notes to show -> seen persists immediately
    let (_tell, news) = channel();
    let saved_empty = Saved { seen: "0.0.1".into(), ..Default::default() };
    let mut r_empty = Radar::bare(0, Box::new(Flat), news, None, saved_empty);
    r_empty.init_news(true, "0.0.9");
    assert_eq!(r_empty.view.news, None);
    assert_eq!(r_empty.saved.seen, "0.0.9");
}

#[test]
fn audit_i01_7_dismissing_stuck_notice_restores_news_fold_and_scroll() {
    let r_log: Release = serde_json::from_value(serde_json::json!({
        "version": "9.9.9",
        "exe": "radar-app.exe",
        "size": 8_252_416,
        "sha256": "",
        "notes": ["note"],
        "sig": "",
    }))
    .unwrap();
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 600.0);
    r.release = Some((vec![0], r_log));
    r.view.news = Some("0.1.10");
    r.view.fold = u64::MAX;
    r.view.log = Scroll::default();

    r.ask_update();
    assert_eq!(r.view.fold, 1);
    r.view.log.fit(0.0, 1e6);
    r.view.log.jump(40.0);
    assert!(r.view.log.offset() > 0.0);

    r.view.update = Update::Broken(update::STUCK);
    r.frame();
    r.press(Hit::UpdateLater);

    assert_eq!(r.view.update, Update::Failed(update::STUCK));
    assert_eq!(r.view.fold, u64::MAX, "dismissing STUCK notice must restore fold = u64::MAX for waiting news dialog");
    assert_eq!(r.view.log.offset(), 0.0, "dismissing STUCK notice must reset news log scroll");
}

#[test]
fn failed_update_dismiss_stays_failed_without_badge_and_retries_on_check() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 1600.0);
    (r.view.tab, r.view.topic) = (Tab::Settings, Some(view::Topic::Update));
    let hear = |r: &mut Radar, msg: News| {
        tell.send(msg).ok().unwrap();
        r.woken();
        r.frame();
    };
    let drawn = |r: &Radar| {
        r.scene().items.into_iter().filter_map(|i| match i.kind {
            kit::scene::Kind::Text { text, .. } | kit::scene::Kind::Styled { text, .. } => Some(text),
            _ => None,
        }).collect::<Vec<_>>()
    };

    hear(&mut r, News::Checked(Ok(Some((vec![1], release())))));
    assert_eq!(r.view.update, Update::Asking);
    hear(&mut r, News::Loaded(4_000_000));
    hear(&mut r, News::Taken(Err(update::BROKEN)));
    assert_eq!(r.view.update, Update::Broken(update::BROKEN));

    r.press(Hit::UpdateLater);
    assert_eq!(r.view.update, Update::Failed(update::BROKEN));
    assert!(!drawn(&r).iter().any(|t| t == "有新版"), "no 有新版 badge after failed update");
    assert!(r.at(Hit::Manual).is_some(), "manual link stays on settings after failed update");
    assert!(drawn(&r).iter().any(|t| t.contains(update::BROKEN)));
    assert!(r.at(Hit::Check).is_some(), "检查更新 row stays clickable to retry");

    r.press(Hit::Tab(Tab::Focus));
    assert!(r.at(Hit::Check).is_none(), "no 有新版 hit on non-settings tab");
    r.press(Hit::Tab(Tab::Settings));

    // a bare Radar has no thread to look on (`post` is None): what is checked is that a look may start
    assert!(r.can_check(), "a failed update can be checked again");
}

#[test]
fn taken_update_waits_for_live_battle_then_restarts_once() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 1600.0);
    r.release = Some((vec![1], release()));
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    r.view.update = Update::Loading(8_000_000);
    let drawn = |r: &Radar| {
        r.scene().items.into_iter().filter_map(|i| match i.kind {
            kit::scene::Kind::Text { text, .. } | kit::scene::Kind::Styled { text, .. } => Some(text),
            _ => None,
        }).collect::<Vec<_>>()
    };

    tell.send(News::Taken(Ok(()))).ok().unwrap();
    r.woken();
    r.frame();

    assert_eq!(r.restarts, 0, "must not restart while a battle is running");
    assert!(!r.ops.iter().any(|op| matches!(op, Op::Quit)), "must not push Op::Quit during a live battle");
    assert_eq!(r.view.update, Update::Waiting(true));
    assert!(!r.can_check());
    let win_texts = drawn(&r);
    assert!(win_texts.iter().any(|t| t == "已更新到 v9.9.9") && win_texts.iter().any(|t| t == "这局打完后自动重启"));
    assert!(!win_texts.iter().any(|t| t == "更新没成功"));
    assert!(r.at(Hit::UpdateLater).is_some() && r.at(Hit::Manual).is_none());

    // dismissing 知道了 closes the waiting window and keeps it closed during the battle
    r.press(Hit::UpdateLater);
    assert_eq!(r.view.update, Update::Waiting(false));
    assert!(r.at(Hit::UpdateLater).is_none());
    r.frame();
    assert_eq!((r.view.update, r.restarts, r.at(Hit::UpdateLater)), (Update::Waiting(false), 0, None));
    assert!(!drawn(&r).iter().any(|t| t == "有新版"));

    // settings shows waiting status, not clickable, no manual link; new check/take cannot hijack state
    r.press(Hit::Tab(Tab::Settings));
    assert!(r.at(Hit::Check).is_none() && r.at(Hit::Manual).is_none() && !r.can_check());
    tell.send(News::Checked(Ok(Some((vec![1], release()))))).ok().unwrap();
    r.woken();
    r.take();
    assert_eq!(r.view.update, Update::Waiting(false));

    // once the battle ends, restart runs once and never loops; its frames come through woken, also while minimized
    // (no frame then)
    r.live.ended = true;
    r.woken();
    assert_eq!(r.restarts, 1);
    assert!(r.ops.iter().any(|op| matches!(op, Op::Quit)));
    r.frame();
    r.woken();
    assert_eq!(r.restarts, 1, "must restart exactly once");

    // failure path (restart_ok = false) and battle cleared while Waiting(true)
    let (tell2, news2) = channel();
    let mut r2 = Radar::bare(0, Box::new(Flat), news2, None, Saved::default());
    r2.view.size = (840.0, 1600.0);
    r2.release = Some((vec![1], release()));
    r2.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    r2.view.update = Update::Loading(8_000_000);
    r2.restart_ok = false;

    tell2.send(News::Taken(Ok(()))).ok().unwrap();
    r2.woken();
    r2.frame();
    assert_eq!((r2.view.update, r2.restarts), (Update::Waiting(true), 0));

    // a setting that restarts the server clears the battle from the page while it is still played: no restart
    // (Codex review: that used to read as the battle's end)
    r2.live = Model::default();
    r2.woken();
    r2.frame();
    assert_eq!((r2.view.update, r2.restarts), (Update::Waiting(true), 0), "a cleared page is not the battle's end");
    // followed again from its start, then over
    r2.live = Model { battle: Some(crate::view::tests::fixture()), ended: true, ..Default::default() };
    r2.woken();
    assert_eq!((r2.restarts, r2.view.update), (1, Update::Broken(update::STUCK)));
    assert!(!r2.ops.iter().any(|op| matches!(op, Op::Quit)));
    r2.frame();
    r2.woken();
    assert_eq!(r2.restarts, 1, "failed restart must not loop");
}

#[test]
fn audit_s18_c1_hint_check_preserves_found_release_and_owed_popup() {
    let mk_rel = |v: &str| -> Release {
        serde_json::from_value(serde_json::json!({
            "version": v,
            "exe": "radar-app.exe",
            "size": 1,
            "sha256": "",
            "notes": [],
            "sig": ""
        }))
        .unwrap()
    };

    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 900.0);
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };

    // 1. Err(update::DOWN) on hint check preserves already-found release, Update::Found, and owed popup.
    r.release = Some((vec![0], mk_rel("9.9.10")));
    r.owed = true;
    r.view.update = Update::Checking;
    r.hint_from = Some(Update::Found);
    tell.send(News::Checked(Err(update::DOWN))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Found);
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.10");
    assert!(r.owed);
    assert!(r.hint_from.is_none());
    r.live.ended = true;
    r.frame();
    assert_eq!(r.view.update, Update::Asking);

    // 2. Ok(None) on hint check preserves already-found release and keeps owed = false (稍后).
    r.live.ended = false;
    r.release = Some((vec![0], mk_rel("9.9.10")));
    r.owed = false;
    r.view.update = Update::Checking;
    r.hint_from = Some(Update::Found);
    tell.send(News::Checked(Ok(None))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Found);
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.10");
    assert!(!r.owed);
    assert!(r.hint_from.is_none());

    // 3. Stale mirror replay Ok(Some(older)) does not downgrade release, for both owed = true and owed = false.
    for owed in [true, false] {
        r.release = Some((vec![0], mk_rel("9.9.10")));
        r.owed = owed;
        r.view.update = Update::Checking;
        r.hint_from = Some(Update::Found);
        tell.send(News::Checked(Ok(Some((vec![1], mk_rel("9.9.9")))))).unwrap();
        r.woken();
        assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.10");
        assert_eq!(r.view.update, Update::Found);
        assert_eq!(r.owed, owed);
        assert!(r.hint_from.is_none());
    }

    // 4. A stuck update's window is not touched by a late answer (the next check() clears hint_from).
    r.view.update = Update::Failed(update::STUCK);
    r.hint_from = Some(Update::Found);
    tell.send(News::Checked(Err(update::DOWN))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Failed(update::STUCK));
}

#[test]
fn audit_s18_c2_hint_cooldown_uses_monotonic_clock_not_tick_now() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.prefs.update = true;
    // Window sits idle from t = 5s to t = 900s, so self.now stays 5.0 when News::Hint wakes it.
    r.tick(5.0, (840.0, 900.0), 1.0);
    tell.send(News::Hint("999.0.1".into())).unwrap();
    r.woken();
    r.tick(900.0, (840.0, 900.0), 1.0);
    r.tick(910.0, (840.0, 900.0), 1.0);
    assert!(!r.hint_wanted("999.0.2"), "hint 10s after prior hint must not bypass 10-minute cooldown");
    // Minimized window: self.now stays frozen at 910.0, yet monotonic elapsed >= 600s unblocks.
    let at = r.hint_at.expect("first hint must record Instant");
    assert!(!r.hint_wanted_at("999.0.2", at + std::time::Duration::from_secs(599)));
    assert!(r.hint_wanted_at("999.0.2", at + std::time::Duration::from_secs(600)));
}

#[test]
fn audit_s18_c3_hint_does_not_dismiss_broken_update_modal() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 900.0);
    r.view.prefs.update = true;
    r.release = Some((vec![0], release()));

    for why in [update::BROKEN, update::DOWN, update::SHUT, update::STUCK] {
        tell.send(News::Taken(Err(why))).unwrap();
        r.woken();
        assert_eq!(r.view.update, Update::Broken(why));
        assert!(!r.hint_wanted("999.0.0"));

        tell.send(News::Hint("999.0.0".into())).unwrap();
        r.woken();
        assert_eq!(r.view.update, Update::Broken(why));
        assert!(r.hinted.is_none());
    }

    r.view.update = Update::Failed(update::DOWN);
    assert!(r.can_check());
}

#[test]
fn audit_s19_c1_hint_stale_mirror_restores_failed_and_latest_state() {
    let mk_rel = |v: &str| -> Release {
        serde_json::from_value(serde_json::json!({
            "version": v,
            "exe": "radar-app.exe",
            "size": 1,
            "sha256": "",
            "notes": [],
            "sig": ""
        }))
        .unwrap()
    };

    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 900.0);
    r.view.prefs.update = true;
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };

    // 1. After dismissing a failed update during a battle (owed still true), a hint-triggered check answered
    //    by a stale mirror with the same version must restore Update::Failed(BROKEN), not clobber it to
    //    Update::Found (which would drop the failure state and auto-open Asking when the battle ends).
    r.release = Some((vec![0], mk_rel("9.9.10")));
    r.owed = true;
    r.view.update = Update::Failed(update::BROKEN);
    assert!(r.hint_wanted("9.9.11"));
    r.view.update = Update::Checking;
    r.hint_from = Some(Update::Failed(update::BROKEN));
    tell.send(News::Checked(Ok(Some((vec![1], mk_rel("9.9.10")))))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Failed(update::BROKEN));
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.10");
    assert_eq!(r.release.as_ref().unwrap().0, vec![0]);
    assert!(r.hint_from.is_none());
    r.live.ended = true;
    r.frame();
    assert_eq!(r.view.update, Update::Failed(update::BROKEN), "battle end must not auto-open Asking for failed release");
    assert!(r.at(Hit::Check).is_none(), "no 有新版 badge in tab bar for failed update");
    r.view.size = (840.0, 1600.0);
    r.press(Hit::Tab(Tab::Settings));
    r.press(Hit::Check);
    assert_eq!(r.view.update, Update::Failed(update::BROKEN), "Hit::Check on Settings must not open Asking as if Update::Found");

    // 2. Stale mirror answering with an older version also restores Update::Failed(DOWN).
    r.view.update = Update::Checking;
    r.hint_from = Some(Update::Failed(update::DOWN));
    tell.send(News::Checked(Ok(Some((vec![2], mk_rel("9.9.9")))))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Failed(update::DOWN));
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.10");
    assert!(r.hint_from.is_none());

    // 3. Prior Update::Latest (while release still holds 9.9.10) is also restored on stale mirror answer.
    r.view.update = Update::Latest;
    r.owed = false;
    assert!(r.hint_wanted("9.9.11"));
    r.view.update = Update::Checking;
    r.hint_from = Some(Update::Latest);
    tell.send(News::Checked(Ok(Some((vec![1], mk_rel("9.9.10")))))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Latest);
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.10");
    assert!(!r.owed);
    assert!(r.hint_from.is_none());

    // 4. Positive control: a hint check that finds a strictly newer release updates release and becomes Found.
    r.view.update = Update::Checking;
    r.hint_from = Some(Update::Failed(update::BROKEN));
    r.owed = false;
    tell.send(News::Checked(Ok(Some((vec![2], mk_rel("9.9.11")))))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Found);
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.11");
    assert!(r.owed);
    assert!(r.hint_from.is_none());
}

#[test]
fn audit_s19_c2_manual_check_stale_mirror_does_not_downgrade_release() {
    let mk_rel = |v: &str| -> Release {
        serde_json::from_value(serde_json::json!({
            "version": v,
            "exe": "radar-app.exe",
            "size": 1,
            "sha256": "",
            "notes": [],
            "sig": ""
        }))
        .unwrap()
    };

    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 900.0);
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };

    // 1. Manual check (hint_from == None) receiving a strictly older signed release from a stale mirror
    //    must keep the already-held newer release (no downgrade) while still offering Found/owed.
    r.release = Some((vec![0], mk_rel("9.9.10")));
    r.owed = false;
    r.view.update = Update::Checking;
    r.hint_from = None;
    tell.send(News::Checked(Ok(Some((vec![2], mk_rel("9.9.9")))))).unwrap();
    r.woken();
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.10", "manual check must not downgrade held release");
    assert_eq!(r.release.as_ref().unwrap().0, vec![0]);
    assert_eq!(r.view.update, Update::Found);
    assert!(r.owed);

    // 2. Manual check receiving the same version refreshes the mirror order and still offers Found/owed.
    r.owed = false;
    r.view.update = Update::Checking;
    r.hint_from = None;
    tell.send(News::Checked(Ok(Some((vec![2, 0], mk_rel("9.9.10")))))).unwrap();
    r.woken();
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.10");
    assert_eq!(r.release.as_ref().unwrap().0, vec![2, 0]);
    assert_eq!(r.view.update, Update::Found);
    assert!(r.owed);

    // 3. Manual check receiving a strictly newer version updates self.release and offers Found/owed.
    r.owed = false;
    r.view.update = Update::Checking;
    r.hint_from = None;
    tell.send(News::Checked(Ok(Some((vec![1], mk_rel("9.9.11")))))).unwrap();
    r.woken();
    assert_eq!(r.release.as_ref().unwrap().1.version, "9.9.11");
    assert_eq!(r.release.as_ref().unwrap().0, vec![1]);
    assert_eq!(r.view.update, Update::Found);
    assert!(r.owed);
}

#[test]
fn audit_s20_c1_manual_update_open_during_battle_clears_owed() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (840.0, 900.0);
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };

    // 1. Update check succeeds during an active battle -> deferred with owed = true.
    tell.send(News::Checked(Ok(Some((vec![0], release()))))).unwrap();
    r.woken();
    r.frame();
    assert_eq!(r.view.update, Update::Found);
    assert!(r.owed);

    // 2. User manually clicks 有新版 during the battle -> opens Asking and consumes owed.
    r.press(Hit::Check);
    assert_eq!(r.view.update, Update::Asking);
    assert!(!r.owed, "opening update dialog manually must clear self.owed");

    // 3. User dismisses with 稍后 -> returns to Found with owed = false.
    r.press(Hit::UpdateLater);
    assert_eq!(r.view.update, Update::Found);
    assert!(!r.owed);

    // 4. Battle ends -> must NOT auto-reopen Asking.
    r.live.ended = true;
    r.frame();
    assert_eq!(r.view.update, Update::Found, "dismissed update modal must not auto-reopen when battle ends");

    // 5. Same for UpdateNow -> Broken(DOWN) -> UpdateLater after manual open during another battle.
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    r.owed = true;
    r.frame();
    r.press(Hit::Check);
    assert_eq!(r.view.update, Update::Asking);
    assert!(!r.owed);
    tell.send(News::Taken(Err(update::DOWN))).unwrap();
    r.woken();
    assert_eq!(r.view.update, Update::Broken(update::DOWN));
    r.frame();
    r.press(Hit::UpdateLater);
    assert_eq!(r.view.update, Update::Failed(update::DOWN));
    assert!(!r.owed);
}

#[test]
fn feature14_scale_and_height_persistence() {
    let saved = Saved::default();
    assert_eq!(saved.ui_scale, 1.0);
    assert!(saved.height.is_none());

    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, saved);
    r.take_ops();
    r.tick(1.0, (900.0, 560.0), 1.0);
    assert_eq!(r.saved.width, 900.0);
    assert_eq!(r.saved.height, Some(560.0));

    r.go(Tab::Settings);
    r.frame();
    for (pct, scale) in [(80, 0.8), (90, 0.9), (110, 1.1), (150, 1.5), (200, 2.0), (100, 1.0)] {
        r.press(Hit::UiScale(pct));
        assert_eq!((r.saved.ui_scale, r.view.ui_scale), (scale, scale));
        let ops = r.take_ops();
        assert!(ops.iter().any(|op| matches!(op, Op::Scale(s) if *s == scale)));

        let json = serde_json::to_string(&r.saved).unwrap();
        let restored: Saved = serde_json::from_str(&json).unwrap();
        assert_eq!((restored.ui_scale, restored.height), (scale, Some(560.0)));
    }
}

/// A global hotkey takes its key from every program: a bare letter bound to one could not be typed anywhere, in game chat
/// or out.
#[test]
fn audit_pr9_1_a_key_one_types_with_is_no_hotkey_alone() {
    let [alt, ctrl, shift] = [1, 2, 4];
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.set_capturing_hotkey(Some(0));
    r.take_ops();
    for (vk, modifiers) in [(0x41, 0), (0x41, shift), (0x31, 0), (0x20, 0), (0x0D, 0), (0xBC, shift)] {
        assert!(r.key_down(vk, modifiers));
        assert_eq!((r.view.capturing_hotkey, r.saved.hotkey_toggle), (Some(0), None), "{vk:#x} with {modifiers}");
    }
    assert!(r.take_ops().is_empty());
    // with Ctrl or Alt they do, and the keys that type nothing do alone
    for (vk, modifiers) in [(0x41, ctrl), (0x31, alt | shift), (0x70, 0), (0x2D, 0), (0x65, 0)] {
        r.set_capturing_hotkey(Some(0));
        assert!(r.key_down(vk, modifiers));
        assert_eq!(r.saved.hotkey_toggle, Some(HotkeyBind { modifiers, vk }));
    }
    // one bound before goes when it is read back, and only that one
    let read = r#"{"hotkey_toggle": {"modifiers": 0, "vk": 65}, "hotkey_switch": {"modifiers": 0, "vk": 45}}"#;
    let read = serde_json::from_str::<Saved>(read).unwrap().upgraded();
    assert_eq!((read.hotkey_toggle, read.hotkey_switch), (None, Some(HotkeyBind { modifiers: 0, vk: 45 })));
}

#[test]
fn feature15_hotkey_state_machine_capture_and_conflict() {
    let saved = Saved::default();
    assert!(saved.hotkey_toggle.is_none() && saved.hotkey_switch.is_none());

    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, saved);
    r.take_ops();
    r.frame();

    // Capture toggle hotkey (slot 0) via Settings UI + key_down
    r.view.size = (1060.0, 1800.0);
    r.shelf(view::Topic::Keys);
    r.press(Hit::HotkeyRecord(0));
    assert_eq!(r.view.capturing_hotkey, Some(0));
    assert!(r.key_down(0x52, 0x0002 | 0x0004)); // Ctrl+Shift+R
    assert_eq!(r.view.capturing_hotkey, None);
    assert_eq!(r.saved.hotkey_toggle, Some(HotkeyBind { modifiers: 0x0006, vk: 0x52 }));
    assert!(r.take_ops().iter().any(|op| matches!(op, Op::RegisterHotKey { id: HK_TOGGLE, modifiers: 0x0006, vk: 0x52 })));

    // Conflict warning reported back from Win32
    r.hotkey_registered(HK_TOGGLE, false);
    assert!(r.view.hotkey_conflict[0]);
    r.hotkey_registered(HK_TOGGLE, true);
    assert!(!r.view.hotkey_conflict[0]);

    // The big window called up in a battle is on that battle: the tab last on show there, and no old battle over it.
    // Out of a battle it is as it was left.
    r.go(Tab::Roster);
    assert_eq!(r.last_battle_tab, Tab::Roster);
    r.go(Tab::Settings);
    r.hotkey(HK_TOGGLE);
    assert_eq!(r.view.tab, Tab::Settings);
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    r.hotkey(HK_TOGGLE);
    assert_eq!(r.view.tab, Tab::Roster);
    r.opened = Some(("old".into(), Model::default()));
    r.hotkey(HK_TOGGLE);
    assert!(r.opened.is_none() && r.view.tab == Tab::Roster);
    r.go(Tab::Numbers);
    r.hotkey(HK_TOGGLE);
    assert_eq!(r.view.tab, Tab::Numbers, "the battle's own pages stay");
    r.live = Model::default();
    r.go(Tab::Roster);

    // HK_SWITCH toggles Roster -> Focus
    r.hotkey(HK_SWITCH);
    assert_eq!(r.view.tab, Tab::Focus);
    assert_eq!(r.last_battle_tab, Tab::Focus);

    // Clear hotkey
    r.view.size = (1060.0, 1800.0);
    r.shelf(view::Topic::Keys);
    r.press(Hit::HotkeyClear(0));
    assert!(r.saved.hotkey_toggle.is_none());
    assert!(r.take_ops().iter().any(|op| matches!(op, Op::UnregisterHotKey(HK_TOGGLE))));

    // M7 & M8: hotkey() clears capturing_hotkey and pending page transition
    r.press(Hit::HotkeyRecord(1));
    assert_eq!(r.view.capturing_hotkey, Some(1));
    r.pending = Some(Go::Tab(Tab::Stats));
    r.hotkey(HK_SWITCH);
    assert_eq!(r.view.capturing_hotkey, None);
    assert_eq!(r.pending, None);
}

/// User, 2026-12-21: "大窗永远有标题栏"; 2026-12-23: "改成独立的吧，这样快捷键改成呼出大窗，小窗锁定了直接穿透就行，大窗和小窗
/// 不用联动了".
#[test]
fn audit_b0116_3_the_two_windows_leave_each_other_alone() {
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.take_ops();
    r.view.size = (1060.0, 720.0);
    r.frame();
    // what would make the big window a panel, take its title bar or let the mouse through it
    let changed = |r: &mut Radar| r.take_ops().iter().any(|op| matches!(op, Op::Panel(..) | Op::Framed(..) | Op::Through(_) | Op::OverlayExpand { .. } | Op::OverlayCollapse { .. }));

    // the hotkey is the big window's: no mini window opens or closes by it
    r.hotkey(HK_TOGGLE);
    assert!(!r.saved.mini && !changed(&mut r));
    r.press(Hit::Mini);
    assert!(r.saved.mini && !changed(&mut r));
    r.hotkey(HK_TOGGLE);
    r.hotkey(HK_TOGGLE);
    assert!(r.saved.mini && !changed(&mut r));

    // the padlock is the mini window's: none in the tab bar, and all of the big window still answers
    r.click(Hit::Lock);
    r.frame();
    assert!(r.saved.locked && !changed(&mut r) && r.at(Hit::Lock).is_none());
    r.press(Hit::Tab(Tab::Roster));
    assert_eq!(r.view.tab, Tab::Roster);

    // and closing one leaves the other, and the lock, as they were
    r.press(Hit::Mini);
    assert!(!r.saved.mini && r.saved.locked && r.view.tab == Tab::Roster && !changed(&mut r));
}

#[test]
fn roster_layout_button_press_rebounds_without_moving_the_target() {
    let mut r = radar(720.0);
    r.view.size.0 = 1060.0;
    r.go(Tab::Roster);
    r.settle();
    let rect = r.at(Hit::Figs).unwrap();
    r.pointer(Pointer::Down, rect.x + 8.0, rect.y + 12.0);
    r.frame();
    assert!(r.scene().items.iter().any(|i| matches!(i.kind, kit::scene::Kind::PushGroup { scale, .. } if scale < 1.0)));
    assert_eq!(r.at(Hit::Figs), Some(rect));
    // Release outside the button so the test never opens the browser.
    r.pointer(Pointer::Up, 0.0, 0.0);
    r.settle();
    assert_eq!(r.at(Hit::Figs), Some(rect));
    assert!(!r.scene().items.iter().any(|i| matches!(i.kind, kit::scene::Kind::PushGroup { scale, .. } if scale != 1.0)));
}

#[test]
fn nav_theme_switch_shares_the_setting_and_survives_overflow() {
    let mut r = radar(720.0);
    r.view.size.0 = 1200.0;
    r.go(Tab::Settings);
    r.settle();
    let settings = r.at(Hit::Tab(Tab::Settings)).unwrap();
    let mini = r.at(Hit::Mini).unwrap();
    let middle = (settings.right() + mini.x) / 2.0;
    let theme = r.hit(middle, mini.y + mini.h / 2.0).expect("theme button between Settings and Mini");
    let button = r.at(theme).unwrap();
    assert!(button.x >= settings.right() && button.right() <= mini.x);
    assert!(!r.view.prefs.dark);
    r.press(theme);
    assert!(r.view.prefs.dark && r.saved.prefs.dark);
    assert_eq!(r.view.tab, Tab::Settings);
    r.press(Hit::Toggle(Toggle::Dark));
    assert!(!r.view.prefs.dark && !r.saved.prefs.dark);
    // A 720-wide Chinese window has room for every link. No menu just for the theme.
    r.view.size.0 = 720.0;
    r.view.prefs.lang = Lang::Zh;
    r.settle();
    assert!(r.at(Hit::NavMore).is_none());
    r.press(theme);
    assert!(r.view.prefs.dark && r.saved.prefs.dark);

    // A short landscape window keeps the sidebar and needs a menu for other links.
    r.view.size = (640.0, 540.0);
    r.settle();
    assert!(r.at(theme).is_none());
    r.press(Hit::NavMore);
    assert!(r.at(theme).unwrap().y > mini.bottom());
    assert!(r.at(Hit::Tab(Tab::Help)).unwrap().y > mini.bottom());
    r.press(theme);
    assert!(!r.view.nav_menu);
    assert!(!r.view.prefs.dark && !r.saved.prefs.dark);
    assert_eq!(r.view.tab, Tab::Settings);
}

#[test]
fn dark_style_round_trips_without_changing_the_theme_switch() {
    use view::DarkStyle;
    for old in [r#"{"prefs":{"dark":true}}"#, r#"{"prefs":{"dark":true,"dark_style":"Future"}}"#] {
        let saved: Saved = serde_json::from_str(old).unwrap();
        assert!(saved.prefs.dark);
        assert_eq!(saved.prefs.dark_style, DarkStyle::Original);
    }
    let mut r = radar(720.0);
    r.go(Tab::Settings);
    r.settle();
    // the row under it stays where it is
    let below = r.at(Hit::Toggle(Toggle::Yuyuko)).unwrap();
    r.press(Hit::Toggle(Toggle::Dark));
    assert_eq!(r.at(Hit::Toggle(Toggle::Yuyuko)), Some(below));
    for style in [DarkStyle::Graphite, DarkStyle::Fog, DarkStyle::Original] {
        r.press(Hit::DarkStyle(style));
        assert!(r.view.prefs.dark && r.saved.prefs.dark);
        assert_eq!(r.saved.prefs.dark_style, style);
        r.press(Hit::NavTheme);
        assert!(r.at(Hit::DarkStyle(style)).is_none());
        let restored: Saved = serde_json::from_str(&serde_json::to_string(&r.saved).unwrap()).unwrap();
        assert!(!restored.prefs.dark);
        assert_eq!(restored.prefs.dark_style, style);
        r.press(Hit::Toggle(Toggle::Dark));
        assert!(r.view.prefs.dark);
        assert_eq!(r.view.prefs.dark_style, style);
    }
}

#[test]
fn dark_choices_fit_beside_the_switch_in_every_language() {
    use view::DarkStyle;
    let mut r = radar(720.0);
    r.go(Tab::Settings);
    r.view.prefs.dark = true;
    for (lang, _) in Lang::ALL {
        r.view.prefs.lang = lang;
        for size in [(480.0, 720.0), (640.0, 540.0), (1060.0, 720.0)] {
            r.view.size = size;
            r.bump_scene();
            r.settle();
            let switch = r.at(Hit::Toggle(Toggle::Dark)).unwrap();
            let mut x = switch.x;
            for style in [DarkStyle::Fog, DarkStyle::Graphite, DarkStyle::Original] {
                let hit = Hit::DarkStyle(style);
                let rect = r.at(hit).unwrap();
                assert!(rect.right() <= x && rect.y == switch.y && rect.h == 48.0, "{lang:?} {size:?} {rect:?}");
                assert_eq!(r.hit(rect.x + rect.w / 2.0, rect.y + 24.0), Some(hit));
                x = rect.x;
            }
            assert_eq!(r.hit(x - 10.0, switch.y + 24.0), Some(Hit::Toggle(Toggle::Dark)));
        }
    }
}

#[test]
fn h1_overflow_menu_click_does_not_pass_through() {
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (480.0, view::PAGE_H);
    r.view.prefs.lang = Lang::En;
    r.go(Tab::Settings);
    r.frame();
    r.press(Hit::NavMore);
    assert!(r.view.nav_menu);
    r.frame();
    let help_rect = r.hits.borrow().iter().find(|h| h.1 == Hit::Tab(Tab::Help)).expect("Help in overflow").0;
    let cx = help_rect.x + help_rect.w / 2.0;
    let cy = help_rect.y + help_rect.h / 2.0;
    assert_eq!(r.hit(cx, cy), Some(Hit::Tab(Tab::Help)));
    r.pointer(Pointer::Down, cx, cy);
    r.pointer(Pointer::Up, cx, cy);
    assert_eq!(r.view.tab, Tab::Help);
    assert!(!r.view.nav_menu);
}

#[test]
fn r2_m2_hotkey_resets_stale_page_state_via_go() {
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.take_ops();
    r.view.tab = Tab::Focus;
    r.view.capturing_hotkey = Some(0);
    r.pending = Some(Go::Tab(Tab::Stats));
    r.layout_pending = Some((1, 99.0));
    r.hotkey(HK_SWITCH);
    assert_eq!(r.view.tab, Tab::Roster);
    assert_eq!(r.view.capturing_hotkey, None);
    assert_eq!(r.pending, None);
    assert!(r.layout_pending.is_none());
}

#[test]
fn all_tabs_animate_directionally_and_settle_cleanly() {
    let mut r = radar(720.0);
    r.go(Tab::Focus);
    r.settle();
    let seq = [
        (Tab::Roster, 1.0),
        (Tab::Numbers, 1.0),
        (Tab::Help, 1.0),
        (Tab::Notebook, 1.0),
        (Tab::Stats, 1.0),
        (Tab::History, 1.0),
        (Tab::Settings, 1.0),
        (Tab::Focus, -1.0),
    ];
    for (tab, dir) in seq {
        let hit = r.at(Hit::Tab(tab)).unwrap_or_else(|| panic!("missing {tab:?}"));
        r.pointer(Pointer::Down, hit.x + hit.w / 2.0, hit.y + hit.h / 2.0);
        r.pointer(Pointer::Up, hit.x + hit.w / 2.0, hit.y + hit.h / 2.0);
        r.frame();
        assert_eq!(r.view.tab, tab, "immediate 0ms switch for {tab:?}");
        assert_eq!(r.view.fx.dir, dir, "direction for {tab:?}");
        assert!(r.animating(), "expected animation after switching to {tab:?}");
        r.settle();
        assert!(!r.animating());
    }
}

#[test]
fn mid_flight_tab_day_and_mode_overwrite_never_sticks() {
    let mut r = radar(720.0);
    r.settle();
    // Mid-flight tab overwrite: Stats -> History -> Settings
    r.click(Hit::Tab(Tab::History));
    r.frame();
    r.click(Hit::Tab(Tab::Settings));
    r.settle();
    assert_eq!(r.view.tab, Tab::Settings);
    assert!(!r.animating());

    // Mid-flight day & mode overwrite on Stats
    r.click(Hit::Tab(Tab::Stats));
    r.settle();
    let days: Vec<Day> = r.recent.as_ref().unwrap().answer.summary.days.keys().map(|k| Day::of(k)).collect();
    if days.len() >= 2 {
        r.click(Hit::Day(Some(days[0])));
        r.frame();
        r.click(Hit::Day(Some(days[1])));
        r.settle();
        assert_eq!((r.view.stats.day, r.view.stats.shown), (Some(days[1]), Some(days[1])));
    }
    r.click(Hit::Mode(recent::BattleMode::Ranked));
    r.frame();
    r.click(Hit::Mode(recent::BattleMode::Pvp));
    r.settle();
    assert_eq!(r.view.mode, recent::BattleMode::Pvp);
    assert!(!r.animating());
}

#[test]
fn hover_wait_uses_next_wake_without_spinning() {
    let mut r = radar(720.0);
    r.go(Tab::Settings);
    r.settle();
    let rect = r.tips.borrow().first().unwrap().0;
    r.pointer(Pointer::Move, rect.x + 10.0, rect.y + 10.0);
    r.frame();
    assert!(r.view.tip.is_none());
    assert!(!r.animating(), "hover wait must not spin at 60fps");
    let wake = r.next_wake().expect("hover wait should schedule next_wake");
    assert!(wake > 0.0 && wake <= REST);
}

#[test]
fn bar_hint_single_pass_matches_cold_layout() {
    let mut r = radar(500.0);
    r.go(Tab::Settings);
    r.settle();
    let cold_view = View { bar_hint: false, ..r.view };
    let warm_view = View { bar_hint: true, ..r.view };
    let lists = r.lists();
    let cold = view::page(r.model(), &lists, &cold_view, &Flat);
    let warm = view::page(r.model(), &lists, &warm_view, &Flat);
    assert_eq!(cold.pane, warm.pane);
    assert_eq!(cold.scene, warm.scene);
}

#[test]
fn h3_nav_underline_glides_to_new_tab_and_clears_on_resize_or_layout_change() {
    let nav_underline = |r: &Radar| -> Rect {
        let ink = kit::scene::Color::hex(0x14171a, 1.0);
        let scene = r.scene();
        scene
            .items
            .iter()
            .find_map(|i| match i.kind {
                kit::scene::Kind::Fill { rect, color, .. } if color == ink && (rect.y - 51.0).abs() < 0.5 && (rect.h - 2.0).abs() < 0.1 => Some(rect),
                _ => None,
            })
            .expect("nav underline")
    };
    let mut r = radar(720.0);
    r.view.size = (1060.0, 720.0);
    r.view.prefs.lang = Lang::En;
    r.go(Tab::Focus);
    r.settle();

    let focus = r.at(Hit::Tab(Tab::Focus)).unwrap();
    let roster = r.at(Hit::Tab(Tab::Roster)).unwrap();
    let numbers = r.at(Hit::Tab(Tab::Numbers)).unwrap();
    assert!(focus.x < roster.x && roster.x < numbers.x);
    assert!(numbers.w < focus.w && focus.w < roster.w);

    let at_focus = nav_underline(&r);
    assert!((at_focus.x - focus.x).abs() < 0.01 && (at_focus.w - focus.w).abs() < 0.01);

    // Switching Focus -> Roster must glide on the very first frame instead of pinning at Focus for 220ms.
    r.click(Hit::Tab(Tab::Roster));
    r.frame();
    let mid = nav_underline(&r);
    assert!(mid.x > focus.x + 1.0 && mid.x < roster.x, "expected x between {} and {}, got {}", focus.x, roster.x, mid.x);
    assert!(mid.w > focus.w + 0.5 && mid.w < roster.w, "expected w between {} and {}, got {}", focus.w, roster.w, mid.w);
    assert!(r.motion.borrow().gliding());
    assert!(r.animating());

    // Mid-flight switch Roster -> Numbers glides from current drawn position and settles onto Numbers.
    r.click(Hit::Tab(Tab::Numbers));
    r.frame();
    let mid2 = nav_underline(&r);
    assert!(mid2.x > mid.x && mid2.x < numbers.x, "expected mid-flight redirect from {} toward {}, got {}", mid.x, numbers.x, mid2.x);
    assert!(mid2.w < mid.w && mid2.w > numbers.w, "expected width shrinking from {} toward {}, got {}", mid.w, numbers.w, mid2.w);
    r.settle();
    let at_numbers = nav_underline(&r);
    assert!((at_numbers.x - numbers.x).abs() < 0.01 && (at_numbers.w - numbers.w).abs() < 0.01);
    assert!(!r.motion.borrow().gliding());

    // Resizing window mid-glide clears the tween immediately and draws at the new layout's live coordinates.
    r.click(Hit::Tab(Tab::Focus));
    r.frame();
    assert!(r.motion.borrow().gliding());
    let now = r.now + 1.0 / 60.0;
    r.tick(now, (500.0, 720.0), 1.0);
    let compact_bar = nav_underline(&r);
    let compact_focus = r.at(Hit::Tab(Tab::Focus)).unwrap();
    assert!(!r.motion.borrow().gliding());
    assert!(compact_focus.x < 100.0, "expected compact layout x, got {}", compact_focus.x);
    assert!((compact_bar.x - compact_focus.x).abs() < 0.01 && (compact_bar.w - compact_focus.w).abs() < 0.01);

    // Changing the layout, or 小窗 to 隐藏小窗 in the tab bar, clears an active nav glide.
    let now = r.now + 1.0 / 60.0;
    r.tick(now, (1060.0, 720.0), 1.0);
    r.settle();
    r.click(Hit::Tab(Tab::Roster));
    r.frame();
    assert!(r.motion.borrow().gliding());
    r.apply_layout(None, Some(Layout { ape: !r.view.prefs.ape, ..Layout::default() }));
    assert!(!r.motion.borrow().gliding());
    r.frame();
    let snapped = nav_underline(&r);
    assert!((snapped.x - roster.x).abs() < 0.01 && (snapped.w - roster.w).abs() < 0.01);

    r.click(Hit::Tab(Tab::Focus));
    r.frame();
    assert!(r.motion.borrow().gliding());
    r.mini(true);
    assert!(!r.motion.borrow().gliding());

    // and the underline is back with the next frame
    r.frame();
    nav_underline(&r);
}

#[test]
fn m5_zoomed_tick_and_mini_preserve_last_framed_size() {
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.take_ops();

    // Normal resize updates last_framed_size and saved dimensions.
    r.tick(1.0, (920.0, 580.0), 1.0);
    assert_eq!(r.last_framed_size, (920.0, 580.0));
    assert_eq!((r.saved.width, r.saved.height), (920.0, Some(580.0)));
    r.tick(1.5, (920.0, 580.0), 1.0);
    assert!(r.dirty_save_at.is_none());

    // Maximized window (even unfocused) must not overwrite saved or last_framed_size.
    r.zoomed_override = Some(true);
    r.tick(2.0, (1920.0, 1040.0), 1.0);
    assert_eq!(r.view.size, (1920.0, 1040.0));
    assert_eq!(r.last_framed_size, (920.0, 580.0));
    assert_eq!((r.saved.width, r.saved.height), (920.0, Some(580.0)));
    assert!(r.dirty_save_at.is_none());

    // Opening the mini window meanwhile keeps the size from before too.
    r.mini(true);
    assert_eq!((r.saved.width, r.saved.height), (920.0, Some(580.0)));

    // Unzoomed framed resize followed by mini(true) persists the new normal size.
    r.zoomed_override = Some(false);
    r.tick(3.0, (1000.0, 640.0), 1.0);
    r.mini(true);
    assert_eq!((r.saved.width, r.saved.height), (1000.0, Some(640.0)));
}

/// Its place, size and lock are as they were left, over a close and a restart.
#[test]
fn the_mini_window_is_kept_in_ui_json() {
    // a ui.json from before it was a window of its own
    let old: Saved = serde_json::from_str(r#"{"mini":true,"locked":true,"width":1060.0}"#).unwrap();
    assert!(old.mini && old.locked && old.mini_pos.is_none());
    assert_eq!((old.mini_width(), old.mini_scale()), (MINI.0, 1.0));
    // and one edited out of bounds
    let wild: Saved = serde_json::from_str(r#"{"mini_width":9000.0,"mini_scale":0.0}"#).unwrap();
    assert_eq!((wild.mini_width(), wild.mini_scale()), (view::MINI_MAX_W, view::MINI_MIN_SCALE));

    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, old);
    assert!(r.view.mini_open && r.take_ops().iter().any(|op| matches!(op, Op::Framed(..))), "the big window comes framed beside it");
    let say = |r: &mut Radar, ev: MiniEvent| {
        tell.send(News::Mini(ev)).unwrap();
        r.woken();
    };
    say(&mut r, MiniEvent::Sizing { width: 380.0, scale: 1.4 });
    say(&mut r, MiniEvent::Settled((500, 300)));
    say(&mut r, MiniEvent::Click(Hit::MiniClose));
    assert!(!r.saved.mini && !r.view.mini_open && r.saved.locked);
    let r: Saved = serde_json::from_str(&serde_json::to_string(&r.saved).unwrap()).unwrap();
    assert_eq!((r.mini_pos, r.mini_width(), r.mini_scale(), r.locked), (Some((500, 300)), 380.0, 1.4, true));
}

#[test]
fn m6_hotkey_capture_ignores_ime_keys_and_suspends_registered_hotkeys() {
    let bind_toggle = HotkeyBind { modifiers: 0x0006, vk: 0x52 }; // Ctrl+Shift+R
    let bind_switch = HotkeyBind { modifiers: 0x0006, vk: 0x53 }; // Ctrl+Shift+S
    let saved = Saved { hotkey_toggle: Some(bind_toggle), hotkey_switch: Some(bind_switch), ..Saved::default() };
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, saved);
    r.take_ops();
    r.view.size = (1060.0, 1800.0);
    r.shelf(view::Topic::Keys);
    r.take_ops();

    // Starting capture unregisters both active hotkeys so WM_HOTKEY cannot hijack capture.
    r.press(Hit::HotkeyRecord(0));
    assert_eq!(r.view.capturing_hotkey, Some(0));
    let ops = r.take_ops();
    assert!(ops.contains(&Op::UnregisterHotKey(HK_TOGGLE)));
    assert!(ops.contains(&Op::UnregisterHotKey(HK_SWITCH)));

    // Path A: 0, VK_PROCESSKEY (0xE5), and VK_PACKET (0xE7) are ignored while capturing.
    for vk in [0x00, 0xE5, 0xE7] {
        assert!(r.key_down(vk, 0));
        assert_eq!(r.view.capturing_hotkey, Some(0));
        assert_eq!(r.saved.hotkey_toggle, Some(bind_toggle));
        assert!(r.take_ops().is_empty());
    }

    // Switching capture to the other slot keeps hotkeys suspended without churn.
    r.press(Hit::HotkeyRecord(1));
    assert_eq!(r.view.capturing_hotkey, Some(1));
    assert!(r.take_ops().is_empty());

    // Esc cancels capture and re-registers both hotkeys.
    assert!(r.key_down(0x1B, 0));
    assert_eq!(r.view.capturing_hotkey, None);
    let ops = r.take_ops();
    assert!(ops.contains(&Op::RegisterHotKey { id: HK_TOGGLE, modifiers: bind_toggle.modifiers, vk: bind_toggle.vk }));
    assert!(ops.contains(&Op::RegisterHotKey { id: HK_SWITCH, modifiers: bind_switch.modifiers, vk: bind_switch.vk }));

    // Leaving Settings while capturing cancels capture and re-registers hotkeys.
    r.press(Hit::HotkeyRecord(0));
    r.take_ops();
    r.click(Hit::Tab(Tab::Focus));
    assert_eq!(r.view.capturing_hotkey, None);
    let ops = r.take_ops();
    assert!(ops.contains(&Op::RegisterHotKey { id: HK_TOGGLE, modifiers: bind_toggle.modifiers, vk: bind_toggle.vk }));
    assert!(ops.contains(&Op::RegisterHotKey { id: HK_SWITCH, modifiers: bind_switch.modifiers, vk: bind_switch.vk }));

    // Clicking empty background while capturing cancels capture and re-registers hotkeys.
    r.shelf(view::Topic::Keys);
    r.press(Hit::HotkeyRecord(0));
    r.take_ops();
    r.pointer(Pointer::Down, 1.0, 1.0);
    assert_eq!(r.view.capturing_hotkey, None);
    let ops = r.take_ops();
    assert!(ops.contains(&Op::RegisterHotKey { id: HK_TOGGLE, modifiers: bind_toggle.modifiers, vk: bind_toggle.vk }));
    assert!(ops.contains(&Op::RegisterHotKey { id: HK_SWITCH, modifiers: bind_switch.modifiers, vk: bind_switch.vk }));

    // Completing capture binds the new key and re-registers the untouched slot first, then the captured slot.
    let bind_new = HotkeyBind { modifiers: 0x0006, vk: 0x54 }; // Ctrl+Shift+T
    r.press(Hit::HotkeyRecord(0));
    r.take_ops();
    assert!(r.key_down(bind_new.vk, bind_new.modifiers));
    assert_eq!(r.view.capturing_hotkey, None);
    assert_eq!(r.saved.hotkey_toggle, Some(bind_new));
    let ops = r.take_ops();
    assert_eq!(
        ops,
        vec![
            Op::RegisterHotKey { id: HK_SWITCH, modifiers: bind_switch.modifiers, vk: bind_switch.vk },
            Op::RegisterHotKey { id: HK_TOGGLE, modifiers: bind_new.modifiers, vk: bind_new.vk },
        ]
    );

    // Clearing slot 0 while capturing does not re-register the cleared slot, and re-registers slot 1.
    r.press(Hit::HotkeyRecord(0));
    r.take_ops();
    r.press(Hit::HotkeyClear(0));
    assert_eq!(r.view.capturing_hotkey, None);
    assert!(r.saved.hotkey_toggle.is_none());
    let ops = r.take_ops();
    assert!(ops.contains(&Op::RegisterHotKey { id: HK_SWITCH, modifiers: bind_switch.modifiers, vk: bind_switch.vk }));
    assert!(ops.contains(&Op::UnregisterHotKey(HK_TOGGLE)));
    assert!(!ops.iter().any(|op| matches!(op, Op::RegisterHotKey { id: HK_TOGGLE, .. })));
}

#[test]
fn m6_focus_lost_cancels_hotkey_capture_and_reregisters_hotkeys() {
    let bind_toggle = HotkeyBind { modifiers: 0x0006, vk: 0x52 };
    let bind_switch = HotkeyBind { modifiers: 0x0006, vk: 0x53 };
    let saved = Saved { hotkey_toggle: Some(bind_toggle), hotkey_switch: Some(bind_switch), ..Saved::default() };
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, saved);
    r.take_ops();
    r.view.size = (1060.0, 1800.0);
    r.go(Tab::Settings);
    r.frame();
    r.take_ops();

    // No-op when not capturing.
    r.focus_lost();
    assert!(r.take_ops().is_empty());

    // Losing focus while capturing cancels capture and re-registers both bound hotkeys.
    r.press(Hit::HotkeyRecord(0));
    assert_eq!(r.view.capturing_hotkey, Some(0));
    let ops = r.take_ops();
    assert!(ops.contains(&Op::UnregisterHotKey(HK_TOGGLE)));
    assert!(ops.contains(&Op::UnregisterHotKey(HK_SWITCH)));

    r.focus_lost();
    assert_eq!(r.view.capturing_hotkey, None);
    let ops = r.take_ops();
    assert_eq!(
        ops,
        vec![
            Op::RegisterHotKey { id: HK_TOGGLE, modifiers: bind_toggle.modifiers, vk: bind_toggle.vk },
            Op::RegisterHotKey { id: HK_SWITCH, modifiers: bind_switch.modifiers, vk: bind_switch.vk },
        ]
    );
}

#[test]
fn m6_cancel_capture_preserves_shared_binding_ownership_and_conflict() {
    let shared = HotkeyBind { modifiers: 0x0006, vk: 0x52 }; // Ctrl+Shift+R
    let saved = Saved { hotkey_toggle: Some(shared), hotkey_switch: Some(shared), ..Saved::default() };
    let (_, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, saved);
    r.take_ops();
    r.view.size = (1060.0, 1800.0);
    r.go(Tab::Settings);
    r.frame();
    r.take_ops();

    // Case A: slot 0 owns the shared binding (conflict = [false, true]).
    r.hotkey_registered(HK_TOGGLE, true);
    r.hotkey_registered(HK_SWITCH, false);
    assert_eq!(r.view.hotkey_conflict, [false, true]);

    // Canceling capture on slot 0 with Esc must re-register HK_TOGGLE before HK_SWITCH so ownership does not flip.
    r.press(Hit::HotkeyRecord(0));
    r.take_ops();
    assert!(r.key_down(0x1B, 0));
    assert_eq!(r.view.capturing_hotkey, None);
    let ops = r.take_ops();
    assert_eq!(
        ops,
        vec![
            Op::RegisterHotKey { id: HK_TOGGLE, modifiers: shared.modifiers, vk: shared.vk },
            Op::RegisterHotKey { id: HK_SWITCH, modifiers: shared.modifiers, vk: shared.vk },
        ]
    );
    // Simulate Win32 results for that registration order (first wins, duplicate second conflicts).
    r.hotkey_registered(HK_TOGGLE, true);
    r.hotkey_registered(HK_SWITCH, false);
    assert_eq!(r.view.hotkey_conflict, [false, true]);

    // focus_lost on slot 0 also preserves [HK_TOGGLE, HK_SWITCH] priority.
    r.press(Hit::HotkeyRecord(0));
    r.take_ops();
    r.focus_lost();
    assert_eq!(
        r.take_ops(),
        vec![
            Op::RegisterHotKey { id: HK_TOGGLE, modifiers: shared.modifiers, vk: shared.vk },
            Op::RegisterHotKey { id: HK_SWITCH, modifiers: shared.modifiers, vk: shared.vk },
        ]
    );

    // Case B: slot 1 owns the shared binding (conflict = [true, false]).
    r.hotkey_registered(HK_SWITCH, true);
    r.hotkey_registered(HK_TOGGLE, false);
    assert_eq!(r.view.hotkey_conflict, [true, false]);

    // Canceling capture on slot 1 with Esc must re-register HK_SWITCH before HK_TOGGLE so ownership does not flip.
    r.press(Hit::HotkeyRecord(1));
    r.take_ops();
    assert!(r.key_down(0x1B, 0));
    assert_eq!(r.view.capturing_hotkey, None);
    let ops = r.take_ops();
    assert_eq!(
        ops,
        vec![
            Op::RegisterHotKey { id: HK_SWITCH, modifiers: shared.modifiers, vk: shared.vk },
            Op::RegisterHotKey { id: HK_TOGGLE, modifiers: shared.modifiers, vk: shared.vk },
        ]
    );
    r.hotkey_registered(HK_SWITCH, true);
    r.hotkey_registered(HK_TOGGLE, false);
    assert_eq!(r.view.hotkey_conflict, [true, false]);
}

#[test]
fn m8_lesta_poll_friends_and_news_preserve_unsupported_link() {
    use radar_core::streamer::Link;
    let game = std::env::temp_dir().join(format!("potato-radar-m8-lesta-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&game);
    let ours = game.join(r"bin\8873943\res_mods\PnFMods\PotatoRadarFriends");
    std::fs::create_dir_all(&ours).unwrap();
    std::fs::write(ours.join("Main.py"), "# leftover mod").unwrap();
    std::fs::create_dir_all(game.join("replays")).unwrap();
    std::fs::write(game.join("replays").join("temp.korablireplay"), b"").unwrap();

    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.games = vec![Found { path: game.clone(), source: Source::Manual, played: None }];
    r.word_games();
    r.look_at_friends();
    assert!(!r.view.prefs.streamer);
    assert!(r.mod_in);
    assert_eq!(r.friends.0, Some(Link::Unsupported));
    assert_eq!(r.lists().friends, Some(Link::Unsupported));

    // Background poll_friends worker must not report a bogus change erasing Link::Unsupported when streamer == false.
    assert!(check_friends_change(Some(game.clone()), false, false, r.friends_epoch, r.friends.0, r.mod_in, false).is_none());
    r.drop_failed = true;
    assert!(check_friends_change(Some(game.clone()), false, false, r.friends_epoch, r.friends.0, r.mod_in, true).is_none());

    // When the leftover mod is removed, News::Friends updates mod_in/drop_failed while preserving Link::Unsupported.
    std::fs::remove_dir_all(&ours).unwrap();
    let msg = check_friends_change(Some(game.clone()), false, false, r.friends_epoch, r.friends.0, r.mod_in, r.drop_failed)
        .expect("removing leftover mod must emit News::Friends");
    tell.send(msg).unwrap();
    r.woken();
    assert_eq!(r.friends.0, Some(Link::Unsupported));
    assert_eq!(r.lists().friends, Some(Link::Unsupported));
    assert!(!r.mod_in);
    assert!(!r.drop_failed);

    // Synchronous tick() poll fallback on Settings after 3s with drop_failed also preserves Link::Unsupported.
    r.go(Tab::Settings);
    r.drop_failed = true;
    let later = r.now + 5.0;
    r.tick(later, r.view.size, 1.0);
    assert_eq!(r.friends.0, Some(Link::Unsupported));
    assert_eq!(r.lists().friends, Some(Link::Unsupported));

    let _ = std::fs::remove_dir_all(&game);
}

#[test]
fn wr_pre_woken_drops_stale_generation_live_news_and_keeps_current_and_past_swings() {
    use crate::battle::{Frame, JointDisplay, Swing};
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.starts_override = Some(1);
    r.opened = Some(("past-1".into(), Model::default()));

    let stale_battle = crate::view::tests::fixture();
    let mut current_battle = stale_battle.clone();
    current_battle.map = "fresh_map".into();
    let frame: Frame = serde_json::from_str(
        include_str!("../../../../ui/fixtures/live-watch-sample.jsonl").lines().next().unwrap(),
    )
    .unwrap();
    let mk_joint = |rev| JointDisplay {
        rev,
        active: true,
        lib_id: "m".into(),
        p: Some(0.6),
        display_p: Some(0.6),
        opening: Some(0.55),
        five: Some(0.58),
        has_credit: false,
        curve: Vec::new(),
        damage_est: Vec::new(),
        d19_stop: None,
        ..Default::default()
    };
    let mk_swing = |to| Swing { to, p0: 0.5, p1: 0.65, causes: Vec::new(), score: Vec::new() };

    // Enqueue gen-1 live messages (plus a non-live past swings message), then restart to gen 2.
    tell.send(News::Battle(1, stale_battle.clone(), vec![frame.clone()])).unwrap();
    tell.send(News::Update(1, stale_battle)).unwrap();
    tell.send(News::Frame(1, frame.clone())).unwrap();
    tell.send(News::Joint(1, mk_joint(1))).unwrap();
    tell.send(News::Swings(None, 1, vec![mk_swing(90.0)])).unwrap();
    tell.send(News::Swings(Some("past-1".into()), 0, vec![mk_swing(120.0)])).unwrap();

    r.starts_override = Some(2);
    r.live = Model::default();
    r.woken();

    assert!(r.live.battle.is_none(), "stale Battle/Update must be dropped after restart");
    assert!(r.live.frame.is_none(), "stale Frame must be dropped after restart");
    assert!(r.live.joint.is_none(), "stale Joint must be dropped after restart");
    assert!(r.live.swings.is_empty(), "stale live Swings must be dropped after restart");
    let past_swings = &r.opened.as_ref().unwrap().1.swings;
    assert_eq!(past_swings.len(), 1, "non-live Swings(Some(id), ..) must not be dropped");
    assert_eq!(past_swings[0].to, 120.0);

    // Current-generation (gen 2) live messages must all be accepted.
    tell.send(News::Battle(2, crate::view::tests::fixture(), Vec::new())).unwrap();
    tell.send(News::Update(2, current_battle)).unwrap();
    tell.send(News::Frame(2, frame)).unwrap();
    tell.send(News::Joint(2, mk_joint(7))).unwrap();
    tell.send(News::Swings(None, 2, vec![mk_swing(240.0)])).unwrap();
    r.woken();

    assert_eq!(r.live.battle.as_ref().unwrap().map, "fresh_map");
    assert!(r.live.frame.is_some());
    assert_eq!(r.live.joint.as_ref().unwrap().rev, 7);
    assert_eq!(r.live.swings.len(), 1);
    assert_eq!(r.live.swings[0].to, 240.0);
}

/// The history lists the battle being played: opened from there its sunk ships are grey as in the live roster, and get
/// their colour when it ends. Every other battle without a result was left early or cut off: it is over.
#[test]
fn the_running_battle_opened_from_the_history_keeps_its_sunk_grey() {
    use crate::battle::{Frame, Outcome, Past, PlayerNow};
    use kit::scene::{Color, Kind};
    let frames: Vec<Frame> = include_str!("../../../../ui/fixtures/live-watch-sample.jsonl").lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let running = crate::view::tests::fixture();
    let id = running.id().unwrap();
    let old = "20250101_120000";
    let next = Battle { date_time: "01.01.2027 12:00:00".into(), ..running.clone() };
    let past = |id: &str, result, duration| Past { replay_id: None, recovery: None, id: id.into(), battle: running.clone(), result, duration, account: None };
    let account = running.allies.players[0].account_id.as_ref().unwrap().parse().unwrap();
    let did = vec![PlayerNow { account, damage: 50_000.0, exact: true, band: Some(3), sunk: Some(200.0), ..Default::default() }];
    // the page as the window paints it: is the block of the sunk one grey?
    let grey = |r: &mut Radar| {
        r.view.tab = Tab::Roster;
        let page = view::page(r.model(), &r.lists(), &r.view, &Flat);
        let green = page.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, color, .. } if text == "5.0w" && *color == Color::hex(0x24804a, 1.0)));
        let grey = page.scene.items.iter().any(|i| matches!(&i.kind, Kind::Text { text, color, .. } if text == "5.0w" && *color == Color::hex(0x9aa2ab, 1.0)));
        assert_ne!(grey, green, "grey, or the green of band 3");
        grey
    };
    let mut ended = frames.last().unwrap().clone();
    (ended.live.p, ended.live.sec, ended.clock) = (None, None, ended.clock + 1.0);
    // how the page of the running battle gets its colour: the battle ends, the next one takes its place (left early), or
    // the list has its result or its length without a live end frame
    let listed = |result, duration| News::History(0, Some(vec![past(&id, result, duration)]));
    for over in [News::Frame(1, ended), News::Battle(1, next, Vec::new()), listed(Some(Outcome::Win), None), listed(None, Some(600.0))] {
        let (tell, news) = channel();
        let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
        r.starts_override = Some(1);
        r.view.size = (1060.0, 1500.0);
        r.history = Some(vec![past(&id, None, None), past(old, None, None)]);
        tell.send(News::Battle(1, running.clone(), frames.clone())).ok().unwrap();
        r.woken();
        let open = |r: &mut Radar, id: &str| {
            r.open(Id::of(id));
            tell.send(News::Did(id.into(), did.clone())).ok().unwrap();
            r.woken();
            grey(r)
        };
        // an old log without a settlement, while another battle runs; then the running one
        assert!(!open(&mut r, old), "an old log without a result is over");
        assert!(open(&mut r, &id), "the running battle is not");
        tell.send(over).ok().unwrap();
        r.woken();
        assert!(!grey(&mut r), "over, with the page open");
        assert!(!open(&mut r, &id), "over, opened again");
    }
    // its result is in, whatever the live frames say (a one-sided battle never says it has ended)
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.live = Model { battle: Some(running.clone()), ..Default::default() };
    r.history = Some(vec![past(&id, Some(Outcome::Win), Some(600.0))]);
    r.open(Id::of(&id));
    assert!(!r.opened.as_ref().unwrap().1.playing);
}

#[test]
fn l2_collapsing_drawers_resets_bar_hint() {
    let mut r = radar(600.0);
    let set_hint = |r: &mut Radar| {
        r.bar_hint.set(true);
        r.view.bar_hint = true;
    };
    let assert_cleared = |r: &Radar, label: &str| {
        assert!(!r.bar_hint.get() && !r.view.bar_hint, "{label} must reset bar_hint to false");
    };

    // 1. Hit::Player collapse
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    r.click(Hit::Player(true, 0));
    assert_eq!(r.view.open, Some((true, 0)));
    set_hint(&mut r);
    r.click(Hit::Player(true, 0));
    assert_eq!(r.view.open, None);
    assert_cleared(&r, "Hit::Player");

    // 2. Hit::Help collapse
    r.click(Hit::Help(0));
    assert_eq!(r.view.help, Some(0));
    set_hint(&mut r);
    r.click(Hit::Help(0));
    assert_eq!(r.view.help, None);
    assert_cleared(&r, "Hit::Help");

    // 3. Hit::Feedback and Hit::FeedbackCancel collapse
    r.view.prefs.share_asked = true;
    r.click(Hit::Feedback);
    assert!(r.feedback_open);
    set_hint(&mut r);
    r.click(Hit::Feedback);
    assert!(!r.feedback_open);
    assert_cleared(&r, "Hit::Feedback");
    r.click(Hit::Feedback);
    assert!(r.feedback_open);
    set_hint(&mut r);
    r.click(Hit::FeedbackCancel);
    assert!(!r.feedback_open);
    assert_cleared(&r, "Hit::FeedbackCancel");

    // 4. Hit::BookFold collapse (and Hit::Book)
    r.notes.make("2001", "Alice", "朋友", 1);
    r.click(Hit::BookFold(0));
    assert!(!r.book_open.is_empty());
    set_hint(&mut r);
    r.click(Hit::BookFold(0));
    assert!(r.book_open.is_empty());
    assert_cleared(&r, "Hit::BookFold");

    // 5. Hit::Day collapse + swap_day after fade-out
    let latest = Day::of(r.recent.as_ref().unwrap().answer.summary.days.keys().last().unwrap());
    r.press(Hit::Day(Some(latest)));
    set_hint(&mut r);
    r.click(Hit::Day(None));
    assert_cleared(&r, "Hit::Day");
    // Even if an intermediate fade frame re-sets bar_hint before swap_day, swap_day clears it.
    set_hint(&mut r);
    let after_fade = r.now + FADE + 0.01;
    r.tick(after_fade, r.view.size, 1.0);
    assert_eq!(r.view.stats.shown, None);
    assert_cleared(&r, "swap_day after Hit::Day fade");

    // 6. Hit::Pick collapse
    let id = Id::of("battle-1");
    r.click(Hit::Pick(id));
    assert_eq!(r.view.stats.pick, Some(id));
    set_hint(&mut r);
    r.click(Hit::Pick(id));
    assert_eq!(r.view.stats.pick, None);
    assert_cleared(&r, "Hit::Pick");

    // 7. Hit::Fold collapse (both immediately and when close animation settles)
    r.click(Hit::Fold(Table::Rows));
    assert!(r.view.stats.open[0]);
    set_hint(&mut r);
    r.click(Hit::Fold(Table::Rows));
    assert!(!r.view.stats.open[0]);
    assert_cleared(&r, "Hit::Fold");
    // Even if an intermediate closing frame sets bar_hint = true, the settling tick clears it.
    set_hint(&mut r);
    let after_close = r.now + f64::from(view::anim::DRAWER_CLOSE_D) + 0.01;
    r.tick(after_close, r.view.size, 1.0);
    assert_cleared(&r, "Hit::Fold close animation settle");
}

#[test]
fn the_sinking_switch_is_kept_and_restarts_nothing() {
    let mut r = radar(1600.0);
    r.own = true;
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    let starts_before = crate::STARTS.load(std::sync::atomic::Ordering::Acquire);
    assert!(r.view.prefs.sink, "on at first");
    r.click(Hit::Toggle(Toggle::Sink));
    assert!(!r.view.prefs.sink && !r.saved.prefs.sink && r.live.battle.is_some());
    assert_eq!(crate::STARTS.load(std::sync::atomic::Ordering::Acquire), starts_before);
    // a ui.json from before the switch has it on; one with the old model switch still reads
    let old: Saved = serde_json::from_str(r#"{"prefs": {"personal": true, "new_win_model": false}}"#).unwrap();
    assert!(old.prefs.sink);
}

#[test]
fn the_podium_shows_medals_at_first_and_keeps_what_was_picked() {
    let mut r = radar(1600.0);
    // open, in medals (user, 2026-12-23: "默认显示吧", "默认是徽章的样式即可"), in a ui.json from before the switch too
    assert!(r.view.prefs.podium && r.view.prefs.medals);
    let old: Saved = serde_json::from_str(r#"{"prefs": {"personal": true}}"#).unwrap();
    assert!(old.prefs.podium && old.prefs.medals);
    r.click(Hit::Toggle(Toggle::Medals));
    assert!(r.saved.prefs.podium && !r.saved.prefs.medals);
    // it turns to the other look, and shut there is nothing to turn
    r.sample(r.now + 0.3);
    assert!(r.view.fx.moving() && (r.view.fx.podium - 0.3).abs() < 1e-3);
    // shut it is still in pennants
    r.click(Hit::Toggle(Toggle::Podium));
    assert!(!r.saved.prefs.podium && !r.saved.prefs.medals);
    r.sample(r.now + 0.3);
    assert!(!r.view.fx.moving());
    // and at the next start (user, 2026-12-23: "切换到其他样式下次还是")
    let next: Saved = serde_json::from_str(&serde_json::to_string(&r.saved).unwrap()).unwrap();
    assert!(!next.prefs.podium && !next.prefs.medals);
}

/// 局势易变 blinks for as long as it is high (user, 2026-12-24: "高的时候变色闪烁"): two frames a second and no more, over
/// a running game. It stops when it comes down or is out of date.
#[test]
fn a_high_volatility_blinks_twice_a_second_and_no_faster() {
    use crate::battle::JointDisplay;
    use crate::joint::Volatility;
    let mut r = radar(900.0);
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    let mut say = |level: u8, second: i32, now: f64| {
        let volatility = Some(Volatility { second: 125, probability: 0.8, level, first_alert: true });
        r.live.take_joint(JointDisplay { active: true, display_p: Some(0.5), curve: vec![(second, 0, 0.5, 0.5)], volatility, ..Default::default() });
        r.tick(now, r.view.size, 1.0);
        assert!(!r.view.fx.moving());
        (r.view.fx.blink(), r.view.fx.volatile.is_finite() && r.next_wake().is_some_and(|s| s <= f64::from(view::BLINK)))
    };
    assert_eq!(say(1, 125, 100.0), (false, false));
    assert_eq!([100.0, 100.4, 100.6, 101.1, 101.7].map(|now| say(2, 126, now)), [(true, true), (true, true), (false, true), (true, true), (false, true)]);
    assert_eq!(say(3, 127, 102.1), (true, true), "very high goes on in step");
    assert_eq!(say(3, 131, 103.1), (false, false), "out of date");
    assert_eq!(say(0, 125, 104.1), (false, false));
}

/// The open padlock asks from 0:00 to 1:00 and only while it is open; the big window needs no frames for it.
#[test]
fn the_open_padlock_asks_till_it_is_shut_or_the_minute_is_over() {
    let mut r = radar(900.0);
    r.live = Model { battle: Some(crate::view::tests::fixture()), ..Default::default() };
    crate::view::tests::play(&mut r.live);
    r.live.ended = false;
    let at = |r: &mut Radar, sec: Option<f64>, now: f64| {
        r.live.frame.as_mut().unwrap().sec = sec;
        r.tick(now, r.view.size, 1.0);
        assert!(!r.view.fx.moving());
        r.view.fx.lock
    };
    assert_eq!(at(&mut r, None, 100.0), f32::INFINITY, "the countdown");
    assert_eq!([(1.0, 101.0), (2.0, 102.0)].map(|(sec, now)| at(&mut r, Some(sec), now)), [0.0, 1.0]);
    r.click(Hit::Lock);
    assert_eq!(at(&mut r, Some(3.0), 103.0), f32::INFINITY, "shut");
    r.click(Hit::Lock);
    assert_eq!([(20.0, 120.0), (59.0, 159.0)].map(|(sec, now)| at(&mut r, Some(sec), now)), [0.0, 39.0], "open again");
    assert_eq!(at(&mut r, Some(60.0), 160.0), f32::INFINITY, "the minute is over");
    // the stream stands still at 0:30: a minute and no more
    assert_eq!([200.0, 259.0, 261.0].map(|now| at(&mut r, Some(30.0), now)), [0.0, 59.0, f32::INFINITY]);
}

#[test]
fn the_sinking_band_is_added_once() {
    use crate::view::{BANDS_MINI, Band};
    let four = [Some(Band::Target1), Some(Band::Target2), Some(Band::Goal), Some(Band::Alert), None, None, None];
    let moved = |mini| {
        let mut r = radar(900.0);
        (r.saved.sink_band_v1, r.view.prefs.mini) = (false, mini);
        r.migrate_sink_band();
        assert!(r.saved.sink_band_v1);
        r
    };
    let mut r = moved(four);
    assert_eq!(r.view.prefs.mini, BANDS_MINI);
    // taken out by the user, it stays out
    r.view.prefs.mini = four;
    r.migrate_sink_band();
    assert_eq!(r.view.prefs.mini, four);
    // a full panel, and one that has it already, are left as they are
    let mut seven = [Some(Band::Target1), Some(Band::Target2), Some(Band::Goal), Some(Band::Alert), Some(Band::Mate1), Some(Band::Why), Some(Band::Carry)];
    assert_eq!(moved(seven).view.prefs.mini, seven);
    let has = [Some(Band::Sink), Some(Band::Goal), None, None, None, None, None];
    assert_eq!(moved(has).view.prefs.mini, has);
    // the last free place is taken
    seven[6] = None;
    let got = moved(seven).view.prefs.mini;
    seven[6] = Some(Band::Sink);
    assert_eq!(got, seven);
}

/// The mini panel's 沉没风险 row pulses when another ship comes on it, not while the same one stays.
#[test]
fn another_ship_about_to_sink_pulses_its_row() {
    let mut r = radar(900.0);
    r.live = crate::view::tests::sinking(&[(0, 0.7, 1), (1, 0.8, 1)]);
    let step = |r: &mut Radar, now: f64, first: f64| {
        r.now = now;
        r.live.joint.as_mut().unwrap().sink_rows[0].probability = first;
        r.note_alert();
        r.sample(now);
        r.view.fx.sinker
    };
    assert_eq!(step(&mut r, 100.0, 0.7), 0.0);
    assert_eq!(step(&mut r, 105.0, 0.75), 5.0, "the same ship");
    assert_eq!(step(&mut r, 110.0, 0.9), 0.0, "the other one");
    r.view.prefs.sink = false;
    assert_eq!(step(&mut r, 115.0, 0.9), f32::INFINITY);
}

/// Each first warning of a battle lights up once; a ship back on the list does not, nor does a stream taken up again;
/// a new battle counts from 1. What a battle's first snapshot brings is old.
#[test]
fn a_first_warning_lights_up_once_a_battle() {
    use crate::battle::{JointDisplay, SinkRow};
    let mut r = radar(900.0);
    let (tx, rx) = std::sync::mpsc::channel();
    r.news = rx;
    let begin = |r: &mut Radar, at: &str| {
        let b = Battle { date_time: at.into(), ..crate::view::tests::fixture() };
        tx.send(News::Battle(r.live_starts(), b, Vec::new())).unwrap();
        r.woken();
    };
    let clock = std::cell::Cell::new(100.0);
    let tell = |r: &mut Radar, j: JointDisplay| {
        tx.send(News::Joint(r.live_starts(), j)).unwrap();
        clock.set(clock.get() + 5.0);
        r.tick(clock.get(), r.view.size, 1.0);
        r.woken();
        r.tick(clock.get() + 0.1, r.view.size, 1.0);
        r.view.fx
    };
    let say = |r: &mut Radar, alerts: &[u64]| {
        let sink_rows = alerts.iter().map(|&alert| SinkRow { alert, probability: 0.6, ..Default::default() }).collect();
        tell(r, JointDisplay { sink_rows, ..Default::default() }).sink
    };
    begin(&mut r, "10.12.2026 06:47:16");
    assert_eq!(say(&mut r, &[]).0, 0);
    let first = say(&mut r, &[1]);
    assert!(first.0 == 1 && first.1 < view::SINK_GLOW.0, "{first:?}");
    assert!(say(&mut r, &[1]).1 >= view::SINK_GLOW.0);
    assert!(say(&mut r, &[1, 2]).1 < view::SINK_GLOW.0);
    say(&mut r, &[]);
    assert!(say(&mut r, &[1]).1 >= view::SINK_GLOW.0, "back on the list");
    // the same battle again after a break: nothing said before it lights up, what is new does
    begin(&mut r, "10.12.2026 06:47:16");
    assert!(say(&mut r, &[1, 2]).1 >= view::SINK_GLOW.0);
    assert!(say(&mut r, &[2, 3]).1 < view::SINK_GLOW.0);
    // the next battle counts again from 1
    begin(&mut r, "10.12.2026 07:10:00");
    assert_eq!(say(&mut r, &[]).0, 0);
    let next = say(&mut r, &[1]);
    assert!(next.0 == 1 && next.1 < view::SINK_GLOW.0, "the next battle: {next:?}");
    // looked at from the middle on: what its first snapshot names is old
    begin(&mut r, "10.12.2026 07:40:00");
    assert!(say(&mut r, &[4]).1 >= view::SINK_GLOW.0 && say(&mut r, &[4, 5]).1 < view::SINK_GLOW.0);
}

/// No frame for ten seconds: the stream stands still, the window wakes to say so, and the next frame takes it back.
#[test]
fn a_stream_that_stands_still_is_noticed() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (900.0, 600.0);
    let lines: Vec<crate::battle::Frame> = include_str!("../../../../ui/fixtures/live-watch-sample.jsonl").lines().take(2).map(|l| serde_json::from_str(l).unwrap()).collect();
    let starts = r.live_starts();
    tell.send(News::Battle(starts, crate::view::tests::fixture(), Vec::new())).ok().unwrap();
    r.woken();
    for t in [10.0, 40.0] {
        r.tick(t, r.view.size, 1.0);
        assert!(!r.live.stalled, "no frame yet: nothing runs");
    }
    tell.send(News::Frame(starts, lines[0].clone())).ok().unwrap();
    r.woken();
    r.tick(50.0, r.view.size, 1.0);
    assert!(!r.live.stalled, "counted from the frame, however long the window slept");
    r.tick(59.0, r.view.size, 1.0);
    assert!(!r.live.stalled && r.next_wake().is_some_and(|s| s <= 1.01), "{:?}", r.next_wake());
    r.tick(60.0, r.view.size, 1.0);
    assert!(r.live.stalled);
    tell.send(News::Frame(starts, lines[1].clone())).ok().unwrap();
    r.woken();
    assert!(!r.live.stalled);
}

#[test]
fn settlement_refreshes_open_history_and_ignores_a_stale_list() {
    let (tell, news) = channel();
    let mut radar = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    radar.go(Tab::History);
    let mut got = answer();
    let mut past = logged(&got).pop().unwrap();
    past.result = None;
    tell.send(News::History(0, Some(vec![past.clone()]))).unwrap();
    radar.woken();
    radar.open(Id::of(&past.id));
    got.answer.history_revision = 1;
    tell.send(News::Recent(radar.selection.get(), Some(got.answer))).unwrap();
    radar.woken();
    assert_eq!(radar.history_revision, Some(1));
    past.result = Some(crate::battle::Outcome::Win);
    tell.send(News::History(1, Some(vec![past]))).unwrap();
    tell.send(News::History(0, Some(vec![]))).unwrap();
    radar.woken();
    assert_eq!(radar.history.as_ref().unwrap().len(), 1);
    assert_eq!(radar.opened.as_ref().unwrap().1.past.unwrap().0, Some(crate::battle::Outcome::Win));
}

#[test]
fn settlement_open_uses_replay_for_figures_and_log_for_detail() {
    for late in [false, true] {
        let (tell, news) = channel();
        let mut radar = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
        let got = answer();
        let mut past = logged(&got).pop().unwrap();
        let replay = past.id.clone();
        past.replay_id = Some(replay.clone());
        past.id = "20261212_041500".into();
        radar.history = Some(vec![past]);
        if !late {
            radar.recent = Some(got);
        }
        radar.open(Id::of("20261212_041500"));
        if late {
            tell.send(News::Recent(radar.selection.get(), Some(answer().answer))).unwrap();
            radar.woken();
        }
        let (id, m) = radar.opened.as_ref().unwrap();
        assert_eq!(id, "20261212_041500");
        assert_eq!(m.brief.as_ref().unwrap().id, replay);

        // A later settlement can add support to the replay row while the live log is still open.
        let mut fresh = answer().answer;
        let line = fresh.battles.get_mut(&replay).unwrap();
        line.support = Some(radar_core::support::Support { cap: 120.0, ..Default::default() });
        tell.send(News::Recent(radar.selection.get(), Some(fresh))).unwrap();
        radar.woken();
        assert_eq!(radar.opened.as_ref().unwrap().1.brief.as_ref().unwrap().support.unwrap().cap, 120.0);
    }
}

#[test]
fn a_battle_just_ended_gets_its_line_of_the_recent_battles() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.live = Model { battle: Some(crate::view::tests::fixture()), ended: true, ..Default::default() };
    let id = r.live.battle.as_ref().and_then(Battle::id).unwrap();
    let wants = |r: &Radar| r.want_recent.load(Ordering::Relaxed);
    let review = |settled| News::Review(id.clone(), crate::review::Review { settled, ..Default::default() });
    let mut without = answer().answer;
    without.battles.remove(&id);
    let recent = |battles: bool| {
        let mut a = without.clone();
        if battles {
            let line = a.battles.values().next().unwrap().clone();
            a.battles.insert(id.clone(), line);
        }
        News::Recent(RecentQuery::default(), Some(a))
    };

    // before the results nothing is asked for; from then on until the line is there, whatever page is on show
    tell.send(review(false)).ok().unwrap();
    r.woken();
    assert!(!wants(&r));
    tell.send(review(true)).ok().unwrap();
    tell.send(recent(false)).ok().unwrap();
    r.woken();
    assert!(wants(&r) && r.live.brief.is_none());
    r.go(Tab::Roster);
    assert!(wants(&r));
    tell.send(recent(true)).ok().unwrap();
    r.woken();
    assert!(!wants(&r) && r.live.brief.is_some());

    // The recent row can be present before the verified support arrives in the settlement.
    let mut told = crate::review::Review { settled: true, ..Default::default() };
    told.awards = Some(crate::review::Awards { personal_support: true, ..Default::default() });
    tell.send(News::Review(id.clone(), told)).unwrap();
    r.woken();
    assert!(wants(&r));
    let mut fresh = without.clone();
    let mut line = r.live.brief.clone().unwrap();
    line.v = "support".into();
    line.support = Some(radar_core::support::Support { cap: 120.0, ..Default::default() });
    fresh.battles.insert(id.clone(), line);
    let requests = r.asked.borrow().len();
    tell.send(News::Recent(r.selection.get(), Some(fresh))).unwrap();
    r.woken();
    assert_eq!(r.live.brief.as_ref().unwrap().v, "support");
    assert!(!wants(&r));
    assert_eq!(requests, r.asked.borrow().len(), "refresh must not request the review again");

    // a battle that never gets one is given up on
    r.live.brief = None;
    r.now = r.brief_until + 1.0;
    tell.send(recent(false)).ok().unwrap();
    r.woken();
    assert!(!wants(&r) && r.live.brief.is_none());
}

/// 命中 and 存活 have their 平时 only in a review told after the battle's line is in recent.jsonl, and the first review,
/// asked for as soon as the results are in, comes before it ("平时 –" on 重点, user 2026-12-24).
#[test]
fn a_review_told_before_the_battles_line_was_there_is_asked_for_again_once() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.live = Model { battle: Some(crate::view::tests::fixture()), ended: true, ..Default::default() };
    let live = r.live.battle.as_ref().and_then(Battle::id).unwrap();
    r.opened = Some(("20261224_161335".into(), Model::default()));
    let mut without = answer().answer;
    without.battles.remove(&live);
    let mut with = without.clone();
    let line = with.battles.values().next().unwrap().clone();
    with.battles.extend([(live.clone(), line.clone()), ("20261224_161335".into(), line)]);
    let mut asked = |answer: &recent::Answer| {
        tell.send(News::Recent(r.selection.get(), Some(answer.clone()))).ok().unwrap();
        r.woken();
        let mut all = r.asked.take();
        all.sort();
        all
    };
    assert_eq!(asked(&without), [""; 0]);
    let mut both = [format!("{live}/review"), "20261224_161335/review".into()];
    both.sort();
    assert_eq!(asked(&with), both);
    assert_eq!(asked(&with), [""; 0], "asked for again though the line was there");
}

#[test]
fn notebook_10k_expanded_scrolling_stays_fast() {
    use radar_core::notes::Group;
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 720.0);
    let black: Vec<(String, String)> = (100_000..110_000).map(|i| (i.to_string(), format!("Bad_{i}"))).collect();
    let mut groups = vec![Group { tag: "黑名单".into(), people: black }];
    for g in 0..10 {
        groups.push(Group { tag: format!("分组{g}"), people: vec![((200_000 + g).to_string(), format!("Friend_{g}"))] });
    }
    r.notes.import(&groups, 1_700_000_000);
    r.go(Tab::Notebook);
    r.settle();
    let black_idx = crate::view::notebook_sections(&r.notes).iter().position(|k| k.as_deref() == Some("黑名单")).unwrap();
    r.press(Hit::BookFold(black_idx));
    assert!(r.book_open.contains(&Some("黑名单".to_string())));

    let t0 = std::time::Instant::now();
    for step in 1..=120 {
        r.view.pane.jump(step as f32 * 400.0);
        r.scene();
    }
    let elapsed = t0.elapsed();
    assert!(r.view.pane.offset() > 10_000.0, "pane did not scroll: {}", r.view.pane.offset());
    assert!(elapsed < Duration::from_millis(50), "120 scrolled frames with 10k expanded notebook rows took {elapsed:?}");
}

#[test]
fn note_import_10k_does_not_block_ui_thread_on_disk_lock() {
    use radar_core::notes::Group;
    let dir = std::env::temp_dir().join(format!("potato-radar-note-bg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Pre-populate disk with one backup-merged note that UI memory doesn't have yet.
    let mut existing = Notes::default();
    existing.toggle("999999", "FromBackup", "大佬", 10);
    existing.write(&dir).unwrap();

    let (post, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.note_writer = Some(NoteWriter::new(dir.clone(), post, Box::new(|| {})));

    // Hold notes.lock on a background thread for 350ms to simulate contention / slow disk I/O.
    let lock = Notes::lock(&dir).unwrap();
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(350));
        drop(lock);
    });

    let black: Vec<(String, String)> = (100_000..110_000).map(|i| (i.to_string(), format!("Bad_{i}"))).collect();
    let t0 = std::time::Instant::now();
    r.took(vec![Group { tag: "黑名单".into(), people: black }]);
    let ui_elapsed = t0.elapsed();
    assert!(ui_elapsed < Duration::from_millis(150), "UI thread blocked for {ui_elapsed:?} during 10k import while notes.lock was held");
    assert_eq!(r.notes.people.len(), 10_000);

    // Follow up with a single-player edit while the 10k write is still queued behind the lock.
    r.note("100000", "Bad_100000", |n, now| n.toggle("100000", "Bad_100000", "坑", now));
    assert!(r.notes.get("100000").unwrap().tags.contains(&"坑".to_string()));

    releaser.join().unwrap();
    // Dropping NoteWriter drains both queued writes cleanly in FIFO order.
    r.note_writer.take();
    r.woken();

    let on_disk = Notes::read(&dir).unwrap();
    assert_eq!(on_disk.people.len(), 10_001, "disk must preserve backup note + 10k imported notes");
    assert!(on_disk.get("999999").is_some(), "existing on-disk note must not be lost");
    assert!(on_disk.get("100000").unwrap().tags.contains(&"坑".to_string()));
    assert_eq!(r.notes.people.len(), 10_001, "UI must sync merged on-disk state after background write");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A window with `writer` on `dir`, player 2001 of the live battle opened, showing what `dir` has.
fn noting_in(dir: &std::path::Path) -> (Radar, Sender<News>) {
    let (post, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    b.enemies.players[0].account_id = Some("2001".into());
    r.live = Model { battle: Some(b), ..Default::default() };
    r.click(Hit::Player(true, 0));
    r.notes = Notes::read(dir).unwrap();
    r.note_writer = Some(NoteWriter::new(dir.into(), post.clone(), Box::new(|| {})));
    (r, post)
}

/// Every write queued so far is done with (a new writer takes the next ones); what it posted is not read yet.
fn written(r: &mut Radar, dir: &std::path::Path, post: &Sender<News>) {
    r.note_writer.take();
    r.note_writer = Some(NoteWriter::new(dir.into(), post.clone(), Box::new(|| {})));
}

fn note_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("potato-radar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut n = Notes::default();
    n.add("2001", "x", "B", &Place::default(), 10);
    n.add("2001", "x", "A", &Place::default(), 20);
    n.write(&dir).unwrap();
    dir
}

fn lines_of(n: &Notes) -> Vec<String> {
    n.get("2001").map(|n| n.lines.iter().map(|l| l.text.clone()).collect()).unwrap_or_default()
}

/// `notes.json` cannot be read while `f` runs: a folder stands in its place.
fn unreadable(dir: &std::path::Path, f: impl FnOnce()) {
    let (file, aside) = (dir.join("notes.json"), dir.join("aside"));
    std::fs::rename(&file, &aside).unwrap();
    std::fs::create_dir(&file).unwrap();
    f();
    std::fs::remove_dir(&file).unwrap();
    std::fs::rename(&aside, &file).unwrap();
}

fn read_only(path: &std::path::Path) -> impl FnOnce() + use<> {
    let (path, was) = (path.to_path_buf(), std::fs::metadata(path).unwrap().permissions());
    let mut ro = was.clone();
    ro.set_readonly(true);
    std::fs::set_permissions(&path, ro).unwrap();
    move || std::fs::set_permissions(&path, was).unwrap()
}

/// 2026-12-23 review, 1: the read failed, C stayed on show, and A's ✕ took B out of the file.
#[test]
fn a_note_whose_read_failed_goes_from_the_window_and_the_next_delete_takes_its_own_line() {
    let dir = note_dir("note-read-fails");
    let (mut r, post) = noting_in(&dir);
    unreadable(&dir, || {
        post.send(News::Noted("2001".into(), "x".into(), Typed::Add(Place::default()), "C".into())).unwrap();
        r.woken();
        assert_eq!(lines_of(&r.notes), ["C", "A", "B"], "setup: on show at once");
        written(&mut r, &dir, &post);
    });
    r.woken();
    let (shown, told) = (lines_of(&r.notes), r.view.mod_ask.is_some());
    r.click(Hit::ModYes);
    r.click(Hit::NoteDel(shown.iter().position(|l| l == "A").unwrap()));
    written(&mut r, &dir, &post);
    r.woken();
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["B"], "deleting A took another line");
    assert_eq!(shown, ["A", "B"], "C is not in the file and must not stay on show");
    assert!(told, "the user is not told");
    assert_eq!(lines_of(&r.notes), ["B"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same, the later edits made before the window has heard of the failure: they name the line and the tag's state.
#[test]
fn edits_queued_behind_a_failed_note_change_only_what_they_were_made_on() {
    let dir = note_dir("note-queued");
    let (mut r, post) = noting_in(&dir);
    unreadable(&dir, || {
        post.send(News::Noted("2001".into(), "x".into(), Typed::Add(Place::default()), "C".into())).unwrap();
        r.woken();
        r.click(Hit::NoteTag(0));
        written(&mut r, &dir, &post);
    });
    r.click(Hit::NoteDel(1));
    r.click(Hit::NoteTag(0)); // on show it is on: this takes it off
    written(&mut r, &dir, &post);
    r.woken();
    let disk = Notes::read(&dir).unwrap();
    assert_eq!(lines_of(&disk), ["B"], "deleting A took another line");
    assert!(disk.get("2001").unwrap().tags.is_empty(), "taking the tag off put it on");
    assert_eq!(r.notes, disk);
    assert!(r.view.mod_ask.is_some(), "the user is not told");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 2026-12-23 review, 2: without the lock the writer read and wrote all the same, under an import holding it.
#[test]
fn a_note_is_not_written_without_the_lock() {
    let dir = note_dir("note-no-lock");
    let (mut r, post) = noting_in(&dir);
    let held = Notes::lock(&dir).unwrap();
    let again = read_only(&dir.join("notes.lock"));
    r.click(Hit::NoteTag(0));
    written(&mut r, &dir, &post);
    r.woken();
    let disk = Notes::read(&dir).unwrap();
    again();
    drop(held);
    assert!(disk.get("2001").unwrap().tags.is_empty(), "written without the lock");
    assert_eq!(r.notes, disk, "an unsaved tag stays on show");
    assert!(r.view.mod_ask.is_some(), "the user is not told");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 2026-12-23 review, 3: the replace failed and the window was told it was saved.
#[test]
fn an_import_that_cannot_be_written_is_not_shown_as_saved() {
    let dir = note_dir("note-no-write");
    let (mut r, post) = noting_in(&dir);
    let again = read_only(&dir.join("notes.json"));
    r.took(vec![radar_core::notes::Group { tag: "黑名单".into(), people: vec![("7".into(), "bad".into())] }]);
    assert!(r.notes.get("7").is_some(), "setup: on show at once");
    written(&mut r, &dir, &post);
    r.woken();
    again();
    assert_eq!(r.notes, Notes::read(&dir).unwrap(), "unsaved notes stay on show");
    assert!(r.view.mod_ask.is_some(), "the user is not told");
    assert!(!r.contacts.contains("新贴了"), "the import still claims its people: {}", r.contacts);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 2026-12-23 review, 4: an export begun behind queued notes read the file before they were in it.
#[test]
fn an_export_waits_for_the_notes_before_it_or_is_not_made() {
    let dir = note_dir("note-export");
    let (mut r, post) = noting_in(&dir);
    let export = |r: &Radar, wait: u64| {
        let made = Cell::new(false);
        let news = run_backup(false, r.notes_saved(), Duration::from_millis(wait), || {
            made.set(true);
            News::Backup(false, format!("{}", Notes::read(&dir).unwrap().people.len()), false)
        });
        let News::Backup(false, said, false) = news else { panic!("not a backup row") };
        (made.get(), said)
    };
    let held = Notes::lock(&dir).unwrap();
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });
    r.took(vec![radar_core::notes::Group { tag: "黑名单".into(), people: vec![("7".into(), "bad".into())] }]);
    assert_eq!(export(&r, 20_000), (true, "2".into()), "the export went without the note queued before it");
    releaser.join().unwrap();
    r.woken();

    // still not written when the wait runs out: no backup, and it says why
    let held = Notes::lock(&dir).unwrap();
    r.click(Hit::NoteTag(0));
    let (made, said) = export(&r, 50);
    assert!(!made && said.contains("没导出成") && said.contains("小本本"), "{said}");
    drop(held);
    written(&mut r, &dir, &post);
    r.woken();

    // failed, and the window has not heard yet: the same; once it has, it shows what is in the file, and exports it
    let again = read_only(&dir.join("notes.json"));
    r.click(Hit::NoteTag(1));
    let (made, said) = export(&r, 20_000);
    assert!(!made && said.contains("没导出成"), "{said}");
    r.woken();
    again();
    assert_eq!(export(&r, 20_000), (true, "2".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// [C,A,B] on show with C not saved and a later change still behind the lock, the window told of the failure; and
/// where A's ✕ is drawn. Letting the lock go puts [A,B] on show.
fn behind_a_failed_note(dir: &std::path::Path) -> (Radar, Sender<News>, std::fs::File, (f32, f32)) {
    let (mut r, post) = noting_in(dir);
    let again = read_only(&dir.join("notes.json"));
    r.note("2001", "x", |n, t| n.add("2001", "x", "C", &Place::default(), t));
    assert_eq!(r.notes_saved().unwrap().recv_timeout(Duration::from_secs(20)), Ok(false));
    again();
    let held = Notes::lock(dir).unwrap();
    r.note("2001", "x", |n, t| n.make("2001", "x", "坑", t));
    r.woken();
    r.click(Hit::ModYes);
    let cross = shown_cross(&mut r, "A");
    assert_eq!(lines_of(&r.notes), ["C", "A", "B"], "setup");
    (r, post, held, cross)
}

/// The middle of the ✕ of `text`'s line in 阵容, as drawn now.
fn shown_cross(r: &mut Radar, text: &str) -> (f32, f32) {
    (r.view.tab, r.view.size) = (Tab::Roster, (1060.0, 1500.0));
    r.settle();
    let at = r.at(Hit::NoteDel(lines_of(&r.notes).iter().position(|l| l == text).unwrap())).unwrap();
    (at.x + at.w / 2.0, at.y + at.h / 2.0)
}

/// Every change queued so far is in the file, and the window has heard so.
fn all_saved(r: &mut Radar) {
    assert_eq!(r.notes_saved().unwrap().recv_timeout(Duration::from_secs(20)), Ok(true));
    r.woken();
}

/// 2026-12-23 second review, P1 (a): the click comes after the lines changed under it, before they are drawn again.
#[test]
fn a_click_on_a_line_drawn_before_a_late_roll_back_deletes_nothing() {
    let dir = note_dir("note-stale-hit");
    let (mut r, _post, held, (x, y)) = behind_a_failed_note(&dir);
    drop(held);
    all_saved(&mut r);
    assert_eq!(lines_of(&r.notes), ["A", "B"], "setup");
    r.pointer(Pointer::Down, x, y);
    r.pointer(Pointer::Up, x, y);
    all_saved(&mut r);
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["A", "B"], "A's cross as drawn took B out");
    // drawn again, it works
    let (x, y) = shown_cross(&mut r, "A");
    r.pointer(Pointer::Down, x, y);
    r.pointer(Pointer::Up, x, y);
    all_saved(&mut r);
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["B"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// P1 (b): pressed before, let go after the lines have changed and been drawn again.
#[test]
fn a_press_held_over_a_late_roll_back_deletes_nothing() {
    let dir = note_dir("note-held-press");
    let (mut r, _post, held, (x, y)) = behind_a_failed_note(&dir);
    r.pointer(Pointer::Down, x, y);
    drop(held);
    all_saved(&mut r);
    r.settle();
    assert!(r.hits.borrow().iter().any(|h| h.1 == Hit::NoteDel(1) && h.0.contains(x, y)), "setup: B's cross is there now");
    r.pointer(Pointer::Up, x, y);
    all_saved(&mut r);
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["A", "B"], "a press on A took B out");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same with no failure: what was typed in the box comes in as a line above.
#[test]
fn a_click_on_a_line_drawn_before_a_typed_one_came_in_deletes_nothing() {
    let dir = note_dir("note-typed-hit");
    let (mut r, post) = noting_in(&dir);
    let (x, y) = shown_cross(&mut r, "A");
    post.send(News::Noted("2001".into(), "x".into(), Typed::Add(Place::default()), "C".into())).unwrap();
    r.woken();
    r.pointer(Pointer::Down, x, y);
    r.pointer(Pointer::Up, x, y);
    all_saved(&mut r);
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["C", "A", "B"], "A's cross as drawn took C out");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 2001 has [same, middle, same], all of one second, as a file written before 2026-12-23 may: the first and the last
/// cannot be told apart by what they say.
fn same_twice(name: &str) -> PathBuf {
    let dir = note_dir(name);
    let mut n = Notes::default();
    for text in ["same", "middle", "same"] {
        n.add("2001", "x", text, &Place::default(), 100);
    }
    n.people.get_mut("2001").unwrap().lines.iter_mut().for_each(|l| l.at = 100);
    n.write(&dir).unwrap();
    dir
}

fn typed_edit(r: &Radar, i: usize) -> Typed {
    Typed::Edit(r.notes.get("2001").unwrap().lines[i].clone())
}

/// 2026-12-23 second review, P2.
#[test]
fn deleting_one_of_two_equal_lines_takes_the_one_clicked() {
    let dir = same_twice("note-equal-delete");
    let (mut r, _post) = noting_in(&dir);
    r.click(Hit::NoteDel(2));
    all_saved(&mut r);
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["same", "middle"]);
    r.click(Hit::NoteDel(0));
    all_saved(&mut r);
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["middle"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn editing_one_of_two_equal_lines_changes_the_one_opened() {
    let dir = same_twice("note-equal-edit");
    let (mut r, post) = noting_in(&dir);
    post.send(News::Noted("2001".into(), "x".into(), typed_edit(&r, 2), "edited-bottom".into())).unwrap();
    r.woken();
    all_saved(&mut r);
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["same", "middle", "edited-bottom"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The copy on show that was never saved is above the saved one: deleting it leaves the saved one.
#[test]
fn deleting_an_unsaved_copy_of_a_line_leaves_the_saved_one() {
    let dir = note_dir("note-equal-unsaved");
    let (mut r, post) = noting_in(&dir);
    let again = read_only(&dir.join("notes.json"));
    r.note("2001", "x", |n, _| n.add("2001", "x", "A", &Place::default(), 20));
    written(&mut r, &dir, &post);
    again();
    assert_eq!(lines_of(&r.notes), ["A", "A", "B"], "setup");
    r.click(Hit::NoteDel(0));
    written(&mut r, &dir, &post);
    r.woken();
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["A", "B"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 2026-12-23 final review: the lower one's delete was not saved, the window had not heard, and the upper one's ✕ took
/// the lower one out of the file.
#[test]
fn deleting_the_upper_equal_line_after_the_lower_ones_delete_failed_leaves_the_lower() {
    let dir = same_twice("note-equal-failed");
    let (mut r, post) = noting_in(&dir);
    let again = read_only(&dir.join("notes.json"));
    r.click(Hit::NoteDel(2));
    written(&mut r, &dir, &post);
    again();
    assert_eq!(lines_of(&r.notes), ["same", "middle"], "setup: not heard yet");
    r.click(Hit::NoteDel(0));
    written(&mut r, &dir, &post);
    r.woken();
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["middle", "same"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same words written twice within a second, the first not saved: the first one's ✕ leaves the second in the file.
#[test]
fn deleting_an_unsaved_line_leaves_the_same_one_written_after_it() {
    let dir = note_dir("note-equal-written");
    let (mut r, post) = noting_in(&dir);
    let add = |r: &mut Radar| r.note("2001", "x", |n, t| n.add("2001", "x", "C", &Place::default(), t));
    let again = read_only(&dir.join("notes.json"));
    add(&mut r);
    written(&mut r, &dir, &post);
    again();
    add(&mut r);
    assert_eq!(lines_of(&r.notes), ["C", "C", "A", "B"], "setup: not heard yet");
    r.click(Hit::NoteDel(1));
    written(&mut r, &dir, &post);
    r.woken();
    assert_eq!(lines_of(&Notes::read(&dir).unwrap()), ["C", "A", "B"]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn watch_group(tag: &str) -> radar_core::notes::Group {
    radar_core::notes::Group { tag: tag.into(), people: vec![("7".into(), "bad".into())] }
}

fn middle(r: &Radar, hit: Hit) -> (f32, f32) {
    let at = r.at(hit).unwrap_or_else(|| panic!("{hit:?} is not on the page"));
    (at.x + at.w / 2.0, at.y + at.h / 2.0)
}

/// 导入 ApeRadar 名单 puts a tag of its own before those only he has: his chip as drawn is another tag's by then.
#[test]
fn a_click_on_a_tag_drawn_before_a_watchlist_import_changes_no_other_tag() {
    let dir = note_dir("note-watchlist-hit");
    let mut n = Notes::read(&dir).unwrap();
    n.toggle("2001", "x", "旧标签", 30); // his, and not offered to others
    n.write(&dir).unwrap();
    let (mut r, post) = noting_in(&dir);
    (r.view.tab, r.view.size, r.book) = (Tab::Notebook, (1060.0, 1800.0), Some((BookSec::Recent, 2001)));
    post.send(News::WatchList(Ok(vec![watch_group("负面")]))).unwrap();
    r.woken();
    r.click(Hit::Group(0));
    r.settle();
    let place = |r: &Radar, tag: &str| r.notes.choices("2001").iter().position(|t| *t == tag).unwrap();
    let old = place(&r, "旧标签");
    let ((x, y), (tx, ty)) = (middle(&r, Hit::NoteTag(old)), middle(&r, Hit::Take));
    r.pointer(Pointer::Down, tx, ty);
    r.pointer(Pointer::Up, tx, ty);
    assert_eq!(place(&r, "负面"), old, "setup: the imported tag is in its place now");
    r.pointer(Pointer::Down, x, y);
    r.pointer(Pointer::Up, x, y);
    all_saved(&mut r);
    let disk = Notes::read(&dir).unwrap();
    assert_eq!(disk.get("7").unwrap().tags, ["负面"], "setup: imported");
    assert_eq!(disk.get("2001").unwrap().tags, ["旧标签"], "his chip as drawn put the imported tag on him");
    // drawn again, it works
    r.settle();
    let hit = Hit::NoteTag(place(&r, "旧标签"));
    r.press(hit);
    all_saved(&mut r);
    assert!(Notes::read(&dir).unwrap().get("2001").unwrap().tags.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tag a WatchList group goes on as is picked by its place among the notebook's: 甲, never saved, goes from the list
/// between the picture and the click (or the press and its release), and 乙 has its place.
fn pick_target_over_a_late_roll_back(name: &str, held_down: bool) {
    let dir = note_dir(name);
    let (mut r, post) = noting_in(&dir);
    let again = read_only(&dir.join("notes.json"));
    r.note("2001", "x", |n, t| n.make("2001", "x", "甲", t));
    assert_eq!(r.notes_saved().unwrap().recv_timeout(Duration::from_secs(20)), Ok(false));
    again();
    let held = Notes::lock(&dir).unwrap();
    r.note("2001", "x", |n, t| n.make("2001", "x", "乙", t));
    r.woken();
    r.click(Hit::ModYes);
    (r.view.tab, r.view.size) = (Tab::Notebook, (1060.0, 1800.0));
    post.send(News::WatchList(Ok(vec![watch_group("负面")]))).unwrap();
    r.woken();
    r.click(Hit::MapTag(0));
    r.settle();
    let place = |r: &Radar, tag: &str| crate::view::watchlist_target_choices(&r.notes, "负面", "负面").iter().position(|t| *t == tag).unwrap();
    let was = place(&r, "甲");
    let (x, y) = middle(&r, Hit::PickTarget(0, was));
    if held_down {
        r.pointer(Pointer::Down, x, y);
    }
    drop(held);
    all_saved(&mut r);
    assert_eq!(place(&r, "乙"), was, "setup: 乙 is in its place now");
    if held_down {
        r.settle();
        assert_eq!(r.hit(x, y), Some(Hit::PickTarget(0, was)), "setup: and drawn there");
    } else {
        r.pointer(Pointer::Down, x, y);
    }
    r.pointer(Pointer::Up, x, y);
    r.view.pick = 1;
    r.click(Hit::Take);
    all_saved(&mut r);
    assert_eq!(Notes::read(&dir).unwrap().get("7").unwrap().tags, ["负面"], "a click on 甲 imported them as 乙");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_click_on_a_watchlist_target_drawn_before_a_late_roll_back_picks_no_other_tag() {
    pick_target_over_a_late_roll_back("note-target-hit", false);
}

#[test]
fn a_press_held_on_a_watchlist_target_over_a_late_roll_back_picks_no_other_tag() {
    pick_target_over_a_late_roll_back("note-target-press", true);
}

/// Each import row owns up to its own change, whichever was made last.
#[test]
fn both_import_rows_say_so_when_neither_could_be_written() {
    let dir = note_dir("note-two-imports");
    let (mut r, post) = noting_in(&dir);
    let again = read_only(&dir.join("notes.json"));
    r.took(vec![watch_group("黑名单")]);
    r.found_watchlist(vec![watch_group("负面")]);
    r.click(Hit::Group(0));
    r.click(Hit::Take);
    assert!(r.contacts.contains("新贴了") && r.watchlist.contains("新贴了"), "setup: {} / {}", r.contacts, r.watchlist);
    written(&mut r, &dir, &post);
    r.woken();
    again();
    assert_eq!([r.contacts.as_str(), r.watchlist.as_str()], ["没导入成：小本本没存上"; 2]);
    assert!(r.notes.get("7").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

const READY: &str = "读到了，选要导入的分组";

/// A made-up install for `r`, with the friends mod in it and 主播模式 on, so a read leaves the mod there; and the mod's
/// folder.
fn friends_game(r: &mut Radar, name: &str) -> (PathBuf, PathBuf) {
    let game = std::env::temp_dir().join(format!("potato-radar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&game);
    std::fs::create_dir_all(game.join("bin").join("1")).unwrap();
    let ours = radar_core::contacts::install(&game).unwrap();
    r.games = vec![Found { path: game.clone(), source: Source::GameCenter, played: None }];
    r.view.prefs.streamer = true;
    (game, ours)
}

/// 导入好友分组 clicked with these friends in the mod's file.
fn read_friends(r: &mut Radar, ours: &std::path::Path, friends: &str) {
    std::fs::write(ours.join("friends.json"), format!(r#"{{"time": 1, "friends": [{friends}], "groups": [], "how": "hub", "error": ""}}"#)).unwrap();
    r.click(Hit::Contacts);
}

fn read_list(r: &mut Radar, tell: &Sender<News>, groups: Vec<radar_core::notes::Group>) {
    tell.send(News::WatchList(Ok(groups))).unwrap();
    r.woken();
}

/// The list that waits: its groups, their tags, whose it is, the ticks and the panel open.
fn waiting(r: &Radar) -> (Vec<radar_core::notes::Group>, Vec<String>, usize, u32, Option<usize>) {
    (r.found.clone(), r.found_targets.clone(), r.found_from as usize, r.view.pick, r.view.map_open)
}

fn rows(r: &Radar) -> [&str; 2] {
    [&r.contacts, &r.watchlist]
}

/// Two groups read from a WatchList, the first ticked and going on as 黑名单, the panel open on the second.
fn list_half_picked(r: &mut Radar, tell: &Sender<News>) {
    read_list(r, tell, vec![watch_group("负面"), watch_group("外挂/脚本")]);
    r.found_targets[0] = "黑名单".into();
    r.click(Hit::Group(0));
    r.click(Hit::MapTag(1));
}

/// A file or a game with nobody in it only says so on its own row: what waits stays, the other kind's and its own.
#[test]
fn a_read_with_nobody_in_it_leaves_what_waits() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let (game, ours) = friends_game(&mut r, "empty-read");
    let nobody = || radar_core::notes::parse_aperadar_watchlist(br#"{"ASIA":{"7":{"name":"x","status":"None"}}}"#, "正面", "负面", "外挂/脚本").unwrap();
    // friends wait
    read_friends(&mut r, &ours, "8");
    r.click(Hit::Group(0));
    let was = waiting(&r);
    read_list(&mut r, &tell, nobody());
    assert_eq!(waiting(&r), was, "an empty file took the friend groups");
    assert_eq!(rows(&r), [READY, "文件里没有可导入的名单"]);
    read_friends(&mut r, &ours, "");
    assert_eq!(waiting(&r), was, "an empty second read took the friend groups");
    assert_eq!(rows(&r), ["游戏里没读到好友和分组", "文件里没有可导入的名单"]);
    r.click(Hit::Take);
    assert_eq!(r.notes.get("8").unwrap().tags, ["好友"]);
    // a WatchList waits
    list_half_picked(&mut r, &tell);
    let was = waiting(&r);
    read_friends(&mut r, &ours, "");
    assert_eq!(waiting(&r), was, "an empty friends list took the WatchList");
    assert_eq!(rows(&r), ["游戏里没读到好友和分组", READY]);
    read_list(&mut r, &tell, nobody());
    assert_eq!(waiting(&r), was, "an empty second file took the first");
    r.click(Hit::Take);
    assert_eq!(r.notes.get("7").unwrap().tags, ["黑名单"]);
    let _ = std::fs::remove_dir_all(&game);
}

/// What the box over ＋自定义 of group `idx` comes back with, opened now (`Radar::type_target`).
fn typed_target(r: &Radar, idx: usize) -> Typed {
    Typed::MapTag(r.found_rev, idx)
}

/// A tag typed for a list that another has replaced since changes nothing in the new one.
#[test]
fn a_tag_typed_for_a_replaced_list_changes_nothing_in_the_new_one() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    read_list(&mut r, &tell, vec![watch_group("负面")]);
    let what = typed_target(&r, 0);
    read_list(&mut r, &tell, vec![watch_group("正面"), watch_group("外挂/脚本")]);
    r.click(Hit::MapTag(1));
    let was = waiting(&r);
    tell.send(News::Noted(String::new(), String::new(), what, "给旧名单的".into())).unwrap();
    r.woken();
    assert_eq!(waiting(&r), was, "the old list's tag went on the new one");
}

/// What leaves the list on show leaves the box open on it good too: a read that failed, an empty one of either kind,
/// 删除 mod.
#[test]
fn a_tag_typed_over_reads_that_replace_nothing_still_goes_on() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let (game, ours) = friends_game(&mut r, "typed-over");
    read_list(&mut r, &tell, vec![watch_group("负面")]);
    let what = typed_target(&r, 0);
    tell.send(News::WatchList(Err("文件没读出来".into()))).unwrap();
    r.woken();
    read_list(&mut r, &tell, vec![]);
    read_friends(&mut r, &ours, "");
    r.click(Hit::DropMod);
    assert!(!r.mod_in, "setup: the mod went");
    tell.send(News::Noted(String::new(), String::new(), what, "挂哥".into())).unwrap();
    r.woken();
    assert_eq!((r.found_targets.clone(), r.view.pick), (vec!["挂哥".to_string()], 1));
    let _ = std::fs::remove_dir_all(&game);
}

/// Only one list waits: when the other kind's takes its place, the first one's row no longer says it does. Anything else
/// on that row stays.
#[test]
fn a_replaced_lists_row_no_longer_says_it_waits() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let (game, ours) = friends_game(&mut r, "replaced-row");
    read_friends(&mut r, &ours, "8");
    read_list(&mut r, &tell, vec![watch_group("负面")]);
    assert_eq!(rows(&r), ["", READY]);
    read_friends(&mut r, &ours, "8");
    assert_eq!(rows(&r), [READY, ""]);
    // read, the mod not taken out (主播模式 off): "先导入" goes with the groups it means; 设置 goes on saying the rest
    r.view.prefs.streamer = false;
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(ours.join("friends.json.tmp")).unwrap()
    };
    read_friends(&mut r, &ours, "8");
    assert!(r.contacts.contains("先导入") && r.drop_failed, "setup: {}", r.contacts);
    read_list(&mut r, &tell, vec![watch_group("负面")]);
    assert_eq!(rows(&r), ["", READY]);
    assert!(r.drop_failed);
    drop(held);
    // an error stays, and so does what an import did
    tell.send(News::WatchList(Err("文件没读出来".into()))).unwrap();
    r.woken();
    r.view.prefs.streamer = true;
    radar_core::contacts::install(&game).unwrap();
    read_friends(&mut r, &ours, "8");
    assert_eq!(rows(&r), [READY, "文件没读出来"]);
    r.click(Hit::Group(0));
    r.click(Hit::Take);
    read_list(&mut r, &tell, vec![watch_group("负面")]);
    assert_eq!(rows(&r), ["新贴了 1 人 · 好友 1", READY]);
    let _ = std::fs::remove_dir_all(&game);
}

/// 删除 mod takes the friend groups that wait, and their row no longer says they do; what else a row says stays.
#[test]
fn the_friends_row_no_longer_says_they_wait_once_the_mod_is_out() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let (game, ours) = friends_game(&mut r, "mod-row");
    read_friends(&mut r, &ours, "8");
    r.click(Hit::DropMod);
    assert!(r.found.is_empty() && !r.mod_in, "setup: gone");
    assert_eq!(rows(&r), ["", ""]);
    // told to import first, then the mod taken out all the same
    radar_core::contacts::install(&game).unwrap();
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(ours.join("friends.json.tmp")).unwrap()
    };
    read_friends(&mut r, &ours, "8");
    assert!(r.contacts.contains("先导入"), "setup: {}", r.contacts);
    // it will not go: the groups stay, and so does the row
    r.click(Hit::DropMod);
    assert!(r.drop_failed && r.found.len() == 1 && r.contacts.contains("先导入"));
    drop(held);
    r.click(Hit::DropMod);
    assert!(r.found.is_empty() && !r.mod_in, "setup: gone");
    assert_eq!(rows(&r), ["", ""]);
    // what an import did stays, and so does a WatchList with its row
    r.view.prefs.streamer = true;
    radar_core::contacts::install(&game).unwrap();
    read_friends(&mut r, &ours, "8");
    r.click(Hit::Group(0));
    r.click(Hit::Take);
    r.click(Hit::DropMod);
    assert_eq!(rows(&r), ["新贴了 1 人 · 好友 1", ""]);
    r.view.prefs.streamer = true;
    radar_core::contacts::install(&game).unwrap();
    read_list(&mut r, &tell, vec![watch_group("负面")]);
    r.click(Hit::DropMod);
    assert_eq!((rows(&r), r.found.len()), (["新贴了 1 人 · 好友 1", READY], 1));
    let _ = std::fs::remove_dir_all(&game);
}

const NOT_SAVED: &str = "没导入成：小本本没存上";

/// 导入选中的 clicked on what waits and the save bound to fail, held up until `meanwhile` is over; then the window hears
/// of the failure.
fn import_fails_after(r: &mut Radar, dir: &std::path::Path, post: &Sender<News>, meanwhile: impl FnOnce(&mut Radar)) {
    let again = read_only(&dir.join("notes.json"));
    let held = Notes::lock(dir).unwrap();
    let was = r.found_rev;
    r.click(Hit::Take);
    assert!(r.found.is_empty() && r.found_targets.is_empty() && r.view.pick == 0 && r.view.map_open.is_none() || r.found_rev != was, "setup: taken");
    meanwhile(r);
    assert!(r.view.mod_ask.is_none(), "setup: still being saved");
    drop(held);
    written(r, dir, post);
    r.woken();
    again();
    assert!(r.view.mod_ask.is_some(), "setup: not saved");
    r.click(Hit::ModYes);
}

/// The list goes for good only once it is in the file: an import that was not saved puts it back as it was, to try again.
#[test]
fn an_import_that_was_not_saved_puts_its_list_back() {
    let dir = note_dir("import-back");
    let (mut r, post) = noting_in(&dir);
    list_half_picked(&mut r, &post);
    let was = waiting(&r);
    import_fails_after(&mut r, &dir, &post, |_| {});
    assert_eq!(waiting(&r), was, "the list went with an import that was not made");
    assert_eq!(rows(&r), ["", NOT_SAVED]);
    // again, and this time it is written: gone, and a later change that fails does not bring it back
    r.click(Hit::Take);
    all_saved(&mut r);
    assert_eq!(Notes::read(&dir).unwrap().get("7").unwrap().tags, ["黑名单"]);
    let again = read_only(&dir.join("notes.json"));
    r.click(Hit::NoteTag(0));
    written(&mut r, &dir, &post);
    r.woken();
    again();
    assert!(r.view.mod_ask.is_some(), "setup: not saved");
    assert!(r.found.is_empty() && r.found_targets.is_empty() && r.view.pick == 0 && r.view.map_open.is_none());
    assert_eq!(rows(&r), ["", "新贴了 1 人 · 黑名单 1"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An empty or a failed read while the import is being saved is no newer list.
#[test]
fn an_empty_read_during_the_save_does_not_keep_the_list_from_coming_back() {
    let dir = note_dir("import-back-empty");
    let (mut r, post) = noting_in(&dir);
    let (game, ours) = friends_game(&mut r, "import-back-empty-game");
    list_half_picked(&mut r, &post);
    let was = waiting(&r);
    import_fails_after(&mut r, &dir, &post, |r| {
        read_friends(r, &ours, "");
        read_list(r, &post, vec![]);
        post.send(News::WatchList(Err("文件没读出来".into()))).unwrap();
        r.woken();
    });
    assert_eq!(waiting(&r), was);
    assert_eq!(rows(&r), ["游戏里没读到好友和分组", NOT_SAVED]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&game);
}

/// A list read while the import is being saved is the newer one: it stays as it is, of either kind.
#[test]
fn a_newer_list_stays_when_the_import_before_it_was_not_saved() {
    let dir = note_dir("import-newer");
    let (mut r, post) = noting_in(&dir);
    let (game, ours) = friends_game(&mut r, "import-newer-game");
    list_half_picked(&mut r, &post);
    let mut newer = None;
    import_fails_after(&mut r, &dir, &post, |r| {
        read_friends(r, &ours, "8");
        r.click(Hit::Group(0));
        newer = Some(waiting(r));
    });
    assert_eq!(Some(waiting(&r)), newer, "the older list came back over the newer");
    assert_eq!(rows(&r), [READY, NOT_SAVED]);
    // the friends' own import now, a WatchList read meanwhile
    import_fails_after(&mut r, &dir, &post, |r| {
        list_half_picked(r, &post);
        newer = Some(waiting(r));
    });
    assert_eq!(Some(waiting(&r)), newer, "the older list came back over the newer");
    assert_eq!(rows(&r), [NOT_SAVED, READY]);
    // and imported as well before either is heard of: the friends that failed before them are on show, the same ones
    import_fails_after(&mut r, &dir, &post, |r| {
        read_friends(r, &ours, "8");
        r.click(Hit::Group(0));
        newer = Some(waiting(r));
        r.click(Hit::Take);
    });
    assert_eq!(Some(waiting(&r)), newer);
    assert_eq!(rows(&r), [NOT_SAVED; 2]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&game);
}

/// 删除 mod takes the groups not asked for; these were: they come back though the mod is gone, as reading them again
/// takes the mod and a restart of the game.
#[test]
fn friend_groups_not_saved_come_back_though_the_mod_is_out() {
    let dir = note_dir("import-mod-out");
    let (mut r, post) = noting_in(&dir);
    let (game, ours) = friends_game(&mut r, "import-mod-out-game");
    read_friends(&mut r, &ours, "8");
    r.click(Hit::Group(0));
    let was = waiting(&r);
    import_fails_after(&mut r, &dir, &post, |r| {
        r.click(Hit::DropMod);
        assert!(!r.mod_in && !ours.exists(), "setup: the mod went");
        assert_eq!(rows(r), ["新贴了 1 人 · 好友 1", ""]);
    });
    assert_eq!(waiting(&r), was, "the groups the user asked for went with the mod");
    assert_eq!(rows(&r), [NOT_SAVED, ""]);
    r.click(Hit::Take);
    all_saved(&mut r);
    assert_eq!(Notes::read(&dir).unwrap().get("8").unwrap().tags, ["好友"]);
    // groups read during the save and gone with the mod before it failed are in no one's way
    let (_, ours) = friends_game(&mut r, "import-mod-out-game");
    list_half_picked(&mut r, &post);
    let was = waiting(&r);
    import_fails_after(&mut r, &dir, &post, |r| {
        read_friends(r, &ours, "8");
        r.click(Hit::DropMod);
        assert!(r.found.is_empty(), "setup: gone with the mod");
    });
    assert_eq!(waiting(&r), was);
    assert_eq!(rows(&r), ["", NOT_SAVED]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&game);
}

/// A tag typed for the list an import took: while it is being saved there is no list to put it on; put back, the list is
/// the same one, and the box open on it since before is good for it.
#[test]
fn a_tag_typed_for_a_list_that_came_back_goes_on_it() {
    let dir = note_dir("import-typed");
    let (mut r, post) = noting_in(&dir);
    list_half_picked(&mut r, &post);
    let was = waiting(&r);
    let (early, late) = (typed_target(&r, 1), typed_target(&r, 1));
    import_fails_after(&mut r, &dir, &post, |r| {
        post.send(News::Noted(String::new(), String::new(), early, "早的".into())).unwrap();
        r.woken();
    });
    assert_eq!(waiting(&r), was, "it comes back as it was when 导入选中的 was clicked");
    post.send(News::Noted(String::new(), String::new(), late, "晚的".into())).unwrap();
    r.woken();
    assert_eq!((r.found_targets.clone(), r.view.pick, r.view.map_open), (vec!["黑名单".to_string(), "晚的".into()], 3, None));
    let _ = std::fs::remove_dir_all(&dir);
}

/// One group with one player in it.
fn one(id: &str, tag: &str) -> radar_core::notes::Group {
    radar_core::notes::Group { tag: tag.into(), people: vec![(id.into(), format!("p{id}"))] }
}

/// What waits in short: whose accounts, and the ticks.
fn offered(r: &Radar) -> (Vec<&str>, u32) {
    (r.found.iter().map(|g| g.people[0].0.as_str()).collect(), r.view.pick)
}

/// 2026-12-24 review, 1: the first import could not be written, the second could, and the first was in neither place.
#[test]
fn an_import_that_failed_is_offered_again_though_a_later_one_was_saved() {
    let dir = note_dir("import-first-fails");
    let (mut r, post) = noting_in(&dir);
    let held = Notes::lock(&dir).unwrap();
    let again = read_only(&dir.join("notes.json"));
    r.found(vec![one("101", "甲")]);
    r.click(Hit::Group(0));
    r.click(Hit::Take);
    // the writer stops in this change, the first already refused, until the file can be written again
    let (entered, at) = channel();
    let (go, wait) = channel();
    let (wait, calls) = (std::sync::Mutex::new(wait), std::sync::atomic::AtomicUsize::new(0));
    r.note("", "", move |n, _| {
        if calls.fetch_add(1, Ordering::SeqCst) == 1 {
            entered.send(()).unwrap();
            wait.lock().unwrap().recv_timeout(Duration::from_secs(20)).unwrap();
        }
        n.new_tag("随后建的");
    });
    read_list(&mut r, &post, vec![one("202", "第二份")]);
    r.found_targets[0] = "乙".into();
    r.click(Hit::Group(0));
    r.click(Hit::Take);
    drop(held);
    at.recv_timeout(Duration::from_secs(20)).unwrap();
    again();
    go.send(()).unwrap();
    written(&mut r, &dir, &post);
    r.woken();
    let disk = Notes::read(&dir).unwrap();
    assert_eq!((disk.get("101").is_none(), &disk.get("202").unwrap().tags[..]), (true, &["乙".to_string()][..]), "setup: only the first failed");
    assert_eq!(offered(&r), (vec!["101"], 1), "the first import is in neither place");
    assert_eq!(rows(&r), [NOT_SAVED, "新贴了 1 人 · 乙 1"]);
    r.click(Hit::ModYes);
    r.click(Hit::Take);
    all_saved(&mut r);
    let disk = Notes::read(&dir).unwrap();
    assert_eq!([&disk.get("101").unwrap().tags[..], &disk.get("202").unwrap().tags[..]], [["甲".to_string()], ["乙".to_string()]]);
    assert!(r.found.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// 2026-12-24 review, 2: nothing picked, nothing written, and the list took the answer to the import before it.
#[test]
fn a_tick_on_no_group_imports_nothing_and_leaves_the_list() {
    let dir = note_dir("import-no-group");
    let (mut r, post) = noting_in(&dir);
    read_list(&mut r, &post, vec![one("101", "甲")]);
    r.click(Hit::Group(0));
    import_fails_after(&mut r, &dir, &post, |r| {
        read_list(r, &post, vec![one("404", "丁")]);
        r.click(Hit::Group(1)); // a row it does not have
        r.click(Hit::Take);
        assert_eq!(offered(r), (vec!["404"], 0), "the list went though none of it was picked");
        assert_eq!(rows(r), ["", READY]);
    });
    // the first failed: behind the one on show, and there once that is taken
    assert_eq!(offered(&r), (vec!["404"], 0));
    r.click(Hit::Group(0));
    r.click(Hit::Take);
    assert_eq!(offered(&r), (vec!["101"], 1));
    assert_eq!(rows(&r), ["", NOT_SAVED]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A click, or a press and its release, begun on a list as drawn before another took its place.
fn pick_over_a_replaced_list(held_down: bool) {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    (r.view.tab, r.view.size) = (Tab::Notebook, (1060.0, 1200.0));
    read_list(&mut r, &tell, vec![one("101", "旧")]);
    r.settle();
    let (x, y) = middle(&r, Hit::Group(0));
    if held_down {
        r.pointer(Pointer::Down, x, y);
    }
    read_list(&mut r, &tell, vec![one("202", "新")]);
    if held_down {
        r.settle();
        assert_eq!(r.hit(x, y), Some(Hit::Group(0)), "setup: the new list is drawn there");
    } else {
        r.pointer(Pointer::Down, x, y);
    }
    r.pointer(Pointer::Up, x, y);
    assert_eq!(offered(&r), (vec!["202"], 0), "a click on the old list ticked the new one");
    // drawn again, it works
    r.settle();
    r.press(Hit::Group(0));
    assert_eq!(r.view.pick, 1);
}

#[test]
fn a_click_on_a_list_drawn_before_another_came_ticks_nothing() {
    pick_over_a_replaced_list(false);
}

#[test]
fn a_press_held_on_a_list_while_another_came_ticks_nothing() {
    pick_over_a_replaced_list(true);
}

/// 删除 mod takes the friend groups nobody has clicked, not an import that failed: that one on show or behind them.
#[test]
fn taking_the_mod_out_leaves_a_friends_import_that_failed() {
    let dir = note_dir("import-failed-mod");
    let (mut r, post) = noting_in(&dir);
    let (game, ours) = friends_game(&mut r, "import-failed-mod-game");
    read_friends(&mut r, &ours, "8");
    r.click(Hit::Group(0));
    import_fails_after(&mut r, &dir, &post, |_| {});
    r.click(Hit::DropMod);
    assert!(!r.mod_in, "setup: the mod went");
    assert_eq!(offered(&r), (vec!["8"], 1), "the failed import went with the mod");
    assert_eq!(rows(&r), [NOT_SAVED, ""]);
    // behind groups nobody clicked: those go, and it is on show again
    let (_, ours) = friends_game(&mut r, "import-failed-mod-game");
    read_friends(&mut r, &ours, "9");
    assert_eq!(offered(&r), (vec!["9"], 0));
    assert_eq!(rows(&r), [READY, ""]);
    r.click(Hit::DropMod);
    assert_eq!(offered(&r), (vec!["8"], 1), "the failed import went with the groups before it");
    assert_eq!(rows(&r), [NOT_SAVED, ""]);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&game);
}

/// Lists take turns on show, and what is typed goes only on the one its box was opened on.
#[test]
fn a_typed_tag_goes_only_on_its_own_list_when_a_failed_one_comes_back() {
    let dir = note_dir("import-typed-turns");
    let (mut r, post) = noting_in(&dir);
    let typed = |r: &mut Radar, what: Typed, tag: &str| {
        post.send(News::Noted(String::new(), String::new(), what, tag.into())).unwrap();
        r.woken();
    };
    read_list(&mut r, &post, vec![one("101", "甲")]);
    r.click(Hit::Group(0));
    let first = typed_target(&r, 0);
    import_fails_after(&mut r, &dir, &post, |r| {
        read_list(r, &post, vec![one("202", "乙")]);
        r.click(Hit::Group(0));
    });
    let second = typed_target(&r, 0);
    r.click(Hit::Take);
    assert_eq!(offered(&r), (vec!["101"], 1), "setup: the failed one is on show");
    typed(&mut r, second, "给乙的");
    assert_eq!(r.found_targets, ["甲"], "the tag typed for the list taken went on the failed one");
    typed(&mut r, first, "给甲的");
    assert_eq!(r.found_targets, ["给甲的"], "its own box, open since before another list was read");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A failed list pushed behind by a new read keeps the ticks and tags it has by then.
#[test]
fn a_failed_list_behind_a_new_one_keeps_what_was_picked_since() {
    let dir = note_dir("import-behind");
    let (mut r, post) = noting_in(&dir);
    list_half_picked(&mut r, &post);
    import_fails_after(&mut r, &dir, &post, |_| {});
    r.click(Hit::Group(1));
    r.found_targets[1] = "挂哥".into();
    let was = waiting(&r);
    read_list(&mut r, &post, vec![one("202", "乙")]);
    assert_eq!((offered(&r), rows(&r)), ((vec!["202"], 0), ["", READY]));
    r.click(Hit::Group(0));
    r.click(Hit::Take);
    assert_eq!(waiting(&r), was);
    let _ = std::fs::remove_dir_all(&dir);
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Read(usize),
    Take,
    Answer(bool),
    /// Friends (true) or a WatchList nobody clicks.
    Unclicked(bool),
    Nothing,
    DropMod,
}

/// Every order of `n` imports and their answers, in the writer's order; the `i`th answer a failure when bit `i` of
/// `failing` is set.
fn orders(n: usize, failing: u32) -> Vec<Vec<Step>> {
    fn go(n: usize, failing: u32, done: usize, answered: usize, so_far: &mut Vec<Step>, out: &mut Vec<Vec<Step>>) {
        if answered == n {
            out.push(so_far.clone());
            return;
        }
        if done < 2 * n {
            so_far.push(if done.is_multiple_of(2) { Step::Read(done / 2) } else { Step::Take });
            go(n, failing, done + 1, answered, so_far, out);
            so_far.pop();
        }
        if answered < done / 2 {
            so_far.push(Step::Answer(failing & (1 << answered) == 0));
            go(n, failing, done, answered + 1, so_far, out);
            so_far.pop();
        }
    }
    let mut out = Vec::new();
    go(n, failing, 0, 0, &mut Vec::new(), &mut out);
    out
}

/// Runs `plan` with the file in memory (`friends`: whose list each import is) and checks the rule: every import clicked
/// ends in the notebook under its own tag or can be imported again, and none is offered once it is in.
fn every_import_ends_somewhere(plan: &[Step], friends: u32) {
    let (post, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let (tx, jobs) = channel();
    r.note_writer = Some(NoteWriter { tx: Some(tx), handle: None });
    let (mut disk, mut clicked) = (Notes::default(), Vec::<String>::new());
    let read = |r: &mut Radar, id: String, friends: bool| {
        if friends {
            r.found(vec![one(&id, &format!("t{id}"))]);
        } else {
            read_list(r, &post, vec![one(&id, "正面")]);
            r.found_targets[0] = format!("t{id}");
        }
    };
    let take = |r: &mut Radar, clicked: &mut Vec<String>| {
        let Some(g) = r.found.first() else { return };
        clicked.push(g.people[0].0.clone());
        if r.view.pick == 0 {
            r.click(Hit::Group(0));
        }
        r.click(Hit::Take);
    };
    let answer = |r: &mut Radar, disk: &mut Notes, saved: bool| {
        let Ok(NoteMsg::Edit(NoteJob { seq, now, edit, .. })) = jobs.try_recv() else { return false };
        post.send(if saved {
            edit(disk, now);
            News::NotesSynced { seq, notes: disk.clone() }
        } else {
            News::NotesFailed { seq, notes: Some(disk.clone()) }
        })
        .unwrap();
        r.woken();
        r.view.mod_ask = None;
        true
    };
    for step in plan {
        match *step {
            Step::Read(i) => read(&mut r, format!("{}", 101 + i), friends & (1 << i) != 0),
            Step::Take => take(&mut r, &mut clicked),
            Step::Answer(saved) => {
                answer(&mut r, &mut disk, saved);
            }
            Step::Unclicked(friends) => read(&mut r, "900".into(), friends),
            Step::Nothing => {
                let was = waiting(&r);
                r.found(vec![]);
                read_list(&mut r, &post, vec![]);
                post.send(News::WatchList(Err("文件没读出来".into()))).unwrap();
                r.woken();
                assert_eq!(waiting(&r), was, "{plan:?} {friends:b}");
            }
            Step::DropMod => r.click(Hit::DropMod),
        }
        assert!(r.found.iter().all(|g| disk.get(&g.people[0].0).is_none()), "offered though it is in: {plan:?} {friends:b}");
        assert_eq!(r.found_targets.len(), if r.found_from == ImportFrom::WatchList { r.found.len() } else { 0 });
    }
    // whatever is still offered is imported, and this time it is written
    while answer(&mut r, &mut disk, true) {}
    for _ in 0..9 {
        take(&mut r, &mut clicked);
        while answer(&mut r, &mut disk, true) {}
    }
    assert!(r.found.is_empty(), "never runs out: {plan:?} {friends:b}");
    for id in &clicked {
        assert_eq!(disk.get(id).map(|n| n.tags.clone()), Some(vec![format!("t{id}")]), "{id} is in neither place, or under another's tag: {plan:?} {friends:b}");
    }
    assert_eq!(r.notes, disk, "{plan:?} {friends:b}");
}

#[test]
fn every_import_clicked_ends_in_the_notebook_or_can_be_imported_again() {
    let mut ran = 0;
    // two in a row of either kind each, three of alternating kinds and all friends
    for (n, kinds) in [(2, &[0b00, 0b01, 0b10, 0b11][..]), (3, &[0b101, 0b010, 0b111][..])] {
        for failing in 0..1 << n {
            for order in orders(n, failing) {
                let mut plans = vec![order.clone()];
                for more in [Step::Unclicked(true), Step::Unclicked(false), Step::Nothing, Step::DropMod, Step::Take] {
                    plans.extend((1..=order.len()).map(|at| [&order[..at], &[more], &order[at..]].concat()));
                }
                for plan in &plans {
                    for &friends in kinds {
                        every_import_ends_somewhere(plan, friends);
                        ran += 1;
                    }
                }
            }
        }
    }
    assert!(ran > 5000, "{ran}");
}

/// 导出数据 itself, from the click to the request the server gets: that comes only once the notes are in the file, and
/// not at all when they could not be written.
#[test]
fn the_export_row_asks_the_server_only_once_the_notes_are_saved() {
    use std::io::{Read, Write};
    let dir = note_dir("note-export-row");
    let (mut r, post) = noting_in(&dir);
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    r.port = server.local_addr().unwrap().port();
    r.backup_hook = Some((post.clone(), dir.join("out.zip")));
    let (asked, had) = channel();
    let there = dir.clone();
    std::thread::spawn(move || {
        for conn in server.incoming() {
            let mut conn = conn.unwrap();
            let (mut got, mut buf) = (Vec::new(), [0; 4096]);
            while !String::from_utf8_lossy(&got).ends_with("out.zip") {
                let n = conn.read(&mut buf).unwrap();
                assert!(n > 0, "the request broke off");
                got.extend_from_slice(&buf[..n]);
            }
            asked.send((String::from_utf8_lossy(&got).starts_with("POST /backup/export "), Notes::read(&there).unwrap().people.len())).unwrap();
            let body = r#"{"battles":3,"files":1,"bytes":1024}"#;
            write!(conn, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let done = |r: &mut Radar| {
        let since = std::time::Instant::now();
        while r.backing.load(Ordering::Acquire) {
            assert!(since.elapsed() < Duration::from_secs(20), "the export never ended");
            std::thread::sleep(Duration::from_millis(5));
        }
        r.woken();
        r.backup[0].clone()
    };

    let held = Notes::lock(&dir).unwrap();
    r.took(vec![radar_core::notes::Group { tag: "黑名单".into(), people: vec![("7".into(), "bad".into())] }]);
    r.click(Hit::Export);
    std::thread::sleep(Duration::from_millis(200));
    drop(held);
    assert_eq!(done(&mut r), "导出了 3 局 · 1 KB");
    assert_eq!(had.try_recv(), Ok((true, 2)), "the server was asked before the note was in the file");

    let again = read_only(&dir.join("notes.json"));
    r.click(Hit::NoteTag(0));
    r.click(Hit::Export);
    let said = done(&mut r);
    again();
    assert!(said.contains("没导出成") && said.contains("小本本"), "{said}");
    assert!(had.try_recv().is_err(), "the server was asked all the same");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(test)] mod motion_tests;

#[test]
fn the_letter_opens_scrolls_to_its_end_and_closes() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 720.0);
    r.go(Tab::Settings);
    r.settle();
    r.view.pane.fit(0.0, 1e6);
    r.view.pane.jump(100.0);
    r.frame();
    let before = r.view.pane.offset();
    r.press(Hit::Foot(Foot::Letter));
    assert_eq!(r.view.foot, Some(Foot::Letter));
    assert!(r.at(Hit::Foot(Foot::Letter)).is_none() && r.at(Hit::Tab(Tab::Help)).is_none(), "only the letter answers");
    let bar = r.bars.get()[4].expect("the letter is longer than the window");
    for _ in 0..200 {
        r.wheel(bar.area.x + 10.0, bar.area.y + 10.0, -3.0);
        r.settle();
    }
    assert_eq!(r.view.pane.offset(), before, "the page under it stays");
    let scene = r.scene();
    let end = scene.items.iter().find_map(|i| match &i.kind {
        kit::scene::Kind::Text { text, y, .. } if text == "——《海猴通鉴》开发者" => Some(*y),
        _ => None,
    });
    assert!(end.is_some_and(|y| y > bar.area.y && y < bar.area.bottom()), "signature at {end:?} in {:?}", bar.area);
    r.press(Hit::FootClose);
    assert_eq!(r.view.foot, None);
    // opened again it starts at the top; the window about a newer release takes its place
    r.press(Hit::Foot(Foot::Letter));
    assert_eq!(r.view.log.offset(), 0.0);
    r.ask_update();
    assert_eq!(r.view.foot, None);
}

/// 更新日志 lists every release this build has notes of, the newest open, and folds and unfolds as the windows about an
/// update do.
#[test]
fn the_release_log_opens_on_the_newest_release_and_folds() {
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 720.0);
    r.view.fold = 0b110; // left by the window after an update
    r.frame();
    r.press(Hit::Foot(Foot::Log));
    r.settle();
    assert_eq!((r.view.foot, r.view.fold), (Some(Foot::Log), 1));
    let shown = |r: &mut Radar| {
        let scene = r.scene();
        let texts: Vec<String> = scene.items.iter().filter_map(|i| if let kit::scene::Kind::Text { text, .. } = &i.kind { Some(text.clone()) } else { None }).collect();
        texts
    };
    let newest = format!("v{}", view::OWN_LOG[0].version);
    assert!(shown(&mut r).iter().any(|t| t.contains(newest.trim_start_matches('v'))), "{newest} is on show");
    r.press(Hit::FoldAll);
    let all = (1u64 << view::OWN_LOG.len()) - 1;
    assert_eq!(r.view.fold & all, all);
    r.settle();
    let bar = r.bars.get()[4].expect("every release open is longer than the window");
    r.wheel(bar.area.x + 10.0, bar.area.y + 10.0, -3.0);
    r.settle();
    assert!(r.view.log.offset() > 0.0);
    r.press(Hit::FoldAll);
    assert_eq!(r.view.fold & all, 0);
    r.press(Hit::FootClose);
    assert_eq!(r.view.foot, None);
}

/// 胜率解读 asks the server for no more than is on show, starts nothing over, and forgets the battle before.
#[test]
fn the_reasons_are_worked_out_only_while_on_show() {
    use crate::view::WhyTab;
    let mut r = radar(1060.0);
    let (tx, rx) = std::sync::mpsc::channel();
    r.news = rx;
    r.own = true;
    r.view.tab = Tab::Focus;
    let mut now = 100.0;
    let mut asked = |r: &mut Radar| {
        now += 1.0;
        r.tick(now, r.view.size, 1.0);
        r.explained
    };
    assert!(r.view.prefs.why, "on at first");
    assert_eq!(asked(&mut r), None, "no battle, nothing to ask");
    r.live = crate::view::tests::explained();
    let starts = crate::STARTS.load(Ordering::Acquire);
    assert_eq!(asked(&mut r), Some(1));
    // the first pages come with the lines; only the two deep ones are worked out for themselves
    r.click(Hit::Why);
    assert_eq!((r.view.why, asked(&mut r)), (Some(WhyTab::Last), Some(1)));
    r.click(Hit::WhyTab(WhyTab::Origin));
    assert_eq!(asked(&mut r), Some(2));
    r.view.tab = Tab::Roster;
    assert_eq!(asked(&mut r), Some(1), "not seen, not worked out");
    r.view.tab = Tab::Focus;
    assert_eq!(asked(&mut r), Some(2));
    // tracked and let go; what is no ship and no zone is not
    for (key, pin) in [(3, Some(3)), (28, Some(28)), (28, None), (55, None), (7, Some(7))] {
        r.click(Hit::Pin(key));
        assert_eq!(r.view.pin, pin);
    }
    r.click(Hit::Toggle(Toggle::Why));
    assert_eq!((asked(&mut r), r.view.why, r.saved.prefs.why), (Some(0), None, false));
    r.click(Hit::Toggle(Toggle::Why));
    assert_eq!((asked(&mut r), crate::STARTS.load(Ordering::Acquire)), (Some(1), starts));
    // a ui.json from before the switch has it on
    assert!(serde_json::from_str::<Saved>(r#"{"prefs": {"personal": true}}"#).unwrap().prefs.why);
    // the next battle: nobody tracked, shut, asked again
    r.click(Hit::Why);
    let next = crate::view::tests::fixture();
    r.live.battle.as_mut().unwrap().date_time = "01.01.2020 00:00:00".into();
    tx.send(News::Battle(r.live_starts(), next, vec![])).unwrap();
    r.woken();
    r.tick(200.0, r.view.size, 1.0);
    assert_eq!((r.view.why, r.view.pin, r.marks.why.len()), (None, None, 0));
    assert!(r.live.joint.is_none());
}

/// 详情 moves for a moment and then asks for no frames. Turned round half way it goes on from the height it has; the page
/// it is on already, its switch and the next battle move nothing.
#[test]
fn the_pages_of_the_reasons_move_and_stop() {
    use crate::view::WhyTab;
    let mut r = radar(1060.0);
    let (tx, rx) = std::sync::mpsc::channel();
    r.news = rx;
    r.view.tab = Tab::Focus;
    r.live = crate::view::tests::explained();
    r.settle();
    let shut = r.heights.get()[2];
    r.click(Hit::Why);
    r.frame();
    assert!(r.animating());
    (0..3).for_each(|_| r.frame());
    let half = r.heights.get()[2];
    assert!(half > shut + 1.0, "{shut} {half}");
    r.click(Hit::Why);
    r.frame();
    assert!(r.view.why.is_none() && (r.heights.get()[2] - half).abs() < (half - shut) * 0.2, "{half} {}", r.heights.get()[2]);
    r.settle();
    assert_eq!((r.heights.get()[2], r.marks.why_turn), (shut, None));
    r.click(Hit::Why);
    r.settle();
    r.click(Hit::WhyTab(WhyTab::Last));
    r.frame();
    assert!(!r.animating(), "it is there already");
    // the bar at the right is worked out afresh till it has come to rest
    r.click(Hit::WhyTab(WhyTab::Stands));
    (r.view.bar_hint, _) = (true, r.bar_hint.replace(true));
    r.tick(r.now + f64::from(view::anim::WHY_D) + 0.01, r.view.size, 1.0);
    assert!(!r.view.bar_hint && r.marks.why_turn.is_none());
    r.click(Hit::WhyTab(WhyTab::Recent));
    r.click(Hit::Toggle(Toggle::Why));
    assert!(r.marks.why_turn.is_none());
    r.click(Hit::Toggle(Toggle::Why));
    r.click(Hit::Why);
    r.live.battle.as_mut().unwrap().date_time = "01.01.2020 00:00:00".into();
    tx.send(News::Battle(r.live_starts(), crate::view::tests::fixture(), vec![])).unwrap();
    r.woken();
    assert!(r.view.why.is_none() && r.marks.why_turn.is_none());
}

/// What a click sets going begins with the click: the window may have drawn nothing for a while, and a motion counted
/// from its last frame would be part way, or over, at its first.
#[test]
fn a_click_starts_its_motion_when_it_comes() {
    let mut r = radar(1060.0);
    r.live = crate::view::tests::explained();
    r.view.tab = Tab::Focus;
    r.settle();
    let idle = r.now;
    std::thread::sleep(std::time::Duration::from_millis(50));
    r.click(Hit::Why);
    assert!(r.marks.why_turn.unwrap() >= idle + 0.05);
}

/// Each warning lights its line once; the same ship again only after a while, unless it sank.
#[test]
fn a_reason_lights_up_once() {
    let mut r = radar(1060.0);
    let (tx, rx) = std::sync::mpsc::channel();
    r.news = rx;
    let joint = crate::view::tests::explained().joint.unwrap();
    let say = |r: &mut Radar, now: f64, key: usize, at: i32, sunk: bool| {
        let mut j = joint.clone();
        let story = j.story.as_mut().unwrap();
        story.t = at;
        story.extra.clear();
        story.rows.truncate(1);
        let f = story.rows[0].fact.as_mut().unwrap();
        (f.key, f.alert) = (key as u8, at);
        if !sunk {
            f.flags = vec![radar_cli::story::Flag::Burst];
        }
        tx.send(News::Joint(r.live_starts(), j)).unwrap();
        r.tick(now, r.view.size, 1.0);
        r.woken();
        r.tick(now + 0.1, r.view.size, 1.0);
        r.view.fx.why.iter().any(|w| usize::from(w.0) == key && w.1 < view::WHY_GLOW.1)
    };
    // what was said before the window looked is kept as heard
    assert!(!say(&mut r, 90.0, 9, 490, true));
    assert!(say(&mut r, 100.0, 3, 500, false));
    // it asks for no frames of its own: one for each step it fades by, and then none
    let at = |r: &mut Radar, now: f64| {
        r.tick(now, r.view.size, 1.0);
        assert!(!r.view.fx.moving());
        (r.scene_key().lit[0], r.next_wake())
    };
    let (lit, wake) = at(&mut r, 100.2);
    assert!(lit == (3, 6) && wake.is_some_and(|s| (s - 2.3).abs() < 0.2), "{wake:?}");
    assert_eq!(at(&mut r, 102.0).0, lit);
    let (paler, soon) = at(&mut r, 102.85);
    assert!(paler.1 > 0 && paler.1 < 6 && soon.is_some_and(|s| s <= 0.1 + 1e-3), "{paler:?} {soon:?}");
    assert_eq!(at(&mut r, 103.3).0.1, 0);
    assert!(!say(&mut r, 104.0, 3, 500, false), "told already");
    assert!(!say(&mut r, 106.0, 3, 506, false), "it goes on");
    assert!(say(&mut r, 107.0, 14, 507, false));
    assert!(say(&mut r, 109.0, 3, 509, true), "sunk");
    assert!(say(&mut r, 130.0, 14, 530, false), "long after");
}

#[test]
fn feedback_replies_open_clears_unread_guards_stale_poll_and_esc_closes() {
    let mut r = radar(1060.0);
    let (tx, rx) = std::sync::mpsc::channel();
    r.news = rx;
    let item = radar_core::feedback::ReplyEntry {
        id: "F20261226-0123abcd".into(),
        rev: 1,
        text: "收到，下版本修。".into(),
        replied_at_utc: "2026-12-26T02:00:00Z".into(),
        orig_text: Some("报错截图".into()),
        unread: true,
    };
    tx.send(News::FeedbackReplies { starts: r.live_starts(), items: vec![item.clone()], from_mark_read: false }).unwrap();
    r.woken();
    assert_eq!(r.view.replies_unread, 1);
    let _ = r.scene();

    // Opening clears unread immediately and keeps just_read highlight while modal is open.
    r.press(Hit::FeedbackReplies);
    assert!(r.view.replies_open);
    assert_eq!(r.view.replies_unread, 0);
    assert!(r.replies[0].just_read && !r.replies[0].unread);

    // A stale poll reporting the same rev=1 unread must NOT re-trigger the envelope.
    tx.send(News::FeedbackReplies { starts: r.live_starts(), items: vec![item.clone()], from_mark_read: false }).unwrap();
    r.woken();
    assert_eq!(r.view.replies_unread, 0);

    // Escape closes the modal and clears just_read.
    assert!(r.key_down(0x1B, 0));
    assert!(!r.view.replies_open);
    assert!(!r.replies[0].just_read);

    // A newer rev=2 re-triggers the unread envelope.
    let item_v2 = radar_core::feedback::ReplyEntry { rev: 2, text: "已修复。".into(), ..item };
    tx.send(News::FeedbackReplies { starts: r.live_starts(), items: vec![item_v2], from_mark_read: false }).unwrap();
    r.woken();
    assert_eq!(r.view.replies_unread, 1);
}

#[test]
fn feedback_replies_modal_wheel_scrolls_modal_and_blocks_background() {
    let (tx, rx) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), rx, None, Saved::default());
    r.view.size = (1060.0, 520.0);
    r.go(Tab::Settings);
    r.settle();
    let pane = r.bars.get()[0].expect("settings pane must scroll at 520px height");
    r.view.pane.fit(pane.area.h, pane.content);
    r.view.pane.jump(100.0);
    r.frame();
    let before_pane = r.view.pane.offset();
    assert!((before_pane - 100.0).abs() < 1.0);

    let entries: Vec<_> = (0..8)
        .map(|i| radar_core::feedback::ReplyEntry {
            id: format!("F20261226-{i:08x}"),
            rev: 1,
            text: format!("第 {i} 条作者回信内容，写长一点确保多条回复总高度远超弹窗可视区域。"),
            replied_at_utc: "2026-12-26T02:00:00Z".into(),
            orig_text: Some(format!("原始反馈内容 #{i}")),
            unread: true,
        })
        .collect();
    tx.send(News::FeedbackReplies { starts: r.live_starts(), items: entries, from_mark_read: false }).unwrap();
    r.woken();
    r.frame();

    r.press(Hit::FeedbackReplies);
    assert!(r.view.replies_open);
    let log_bar = r.bars.get()[4].expect("long replies list must have a log scrollbar");
    assert!(pane.area.contains(log_bar.area.x + 10.0, log_bar.area.y + 10.0));

    // Wheel inside the replies modal scrolls view.log without moving view.pane underneath.
    r.wheel(log_bar.area.x + 10.0, log_bar.area.y + 10.0, -3.0);
    r.settle();
    assert!(r.view.log.offset() > 0.0, "wheel inside replies modal must scroll replies");
    assert_eq!(r.view.pane.offset(), before_pane, "wheel inside replies modal must not scroll background pane");

    // Wheel over the backdrop outside the modal must not scroll either view.pane or view.log.
    let log_after_inner = r.view.log.offset();
    let outside_x = pane.area.right() - 15.0;
    let outside_y = pane.area.y + 10.0;
    assert!(pane.area.contains(outside_x, outside_y) && !log_bar.area.contains(outside_x, outside_y));
    r.wheel(outside_x, outside_y, -3.0);
    r.settle();
    assert_eq!(r.view.pane.offset(), before_pane, "wheel over modal backdrop must not scroll background pane");
    assert_eq!(r.view.log.offset(), log_after_inner);

    // Even when the replies list fits without a scrollbar, wheel must still not leak to the background pane.
    r.replies.truncate(1);
    r.bump_scene();
    r.frame();
    assert!(r.bars.get()[4].is_none(), "single short reply fits without scrollbar");
    r.wheel(pane.area.x + 100.0, pane.area.y + 100.0, -3.0);
    r.settle();
    assert_eq!(r.view.pane.offset(), before_pane, "wheel over short replies modal must not scroll background pane");
}

#[test]
fn auto_ask_update_defers_while_modal_is_open_and_opens_after_close() {
    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.view.replies_open = true;

    tell.send(News::Checked(Ok(Some((vec![1], release()))))).unwrap();
    r.woken();
    r.frame();
    assert_eq!(r.view.update, Update::Found, "tick must not auto-open update modal over replies_open");
    assert!(r.owed, "owed must remain set while deferred by an open modal");
    assert!(r.view.replies_open);

    // Other modals (mod_ask, share_ask) must also defer auto ask_update.
    r.view.replies_open = false;
    r.view.mod_ask = Some(Ask::Notes);
    r.frame();
    assert_eq!(r.view.update, Update::Found, "tick must not auto-open update modal over mod_ask");
    assert!(r.owed);

    r.view.mod_ask = None;
    r.view.share_ask = true;
    r.frame();
    assert_eq!(r.view.update, Update::Found, "tick must not auto-open update modal over share_ask");
    assert!(r.owed);

    // Once no modal is open, the deferred update dialog opens automatically on the next tick.
    r.view.share_ask = false;
    r.frame();
    assert_eq!(r.view.update, Update::Asking, "deferred update modal must open once blocking modal closes");
    assert!(!r.owed);

    // Manual Hit::Check still opens the update dialog directly.
    r.press(Hit::UpdateLater);
    assert_eq!(r.view.update, Update::Found);
    r.press(Hit::Check);
    assert_eq!(r.view.update, Update::Asking);
}

#[test]
fn esc_does_not_close_replies_when_upper_modal_covers_it() {
    let (tx, rx) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), rx, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    let item = radar_core::feedback::ReplyEntry {
        id: "F20261226-deadbeef".into(),
        rev: 1,
        text: "测试回信".into(),
        replied_at_utc: "2026-12-26T02:00:00Z".into(),
        orig_text: None,
        unread: true,
    };
    tx.send(News::FeedbackReplies { starts: r.live_starts(), items: vec![item], from_mark_read: false }).unwrap();
    r.woken();
    r.frame();
    r.press(Hit::FeedbackReplies);
    assert!(r.view.replies_open && r.replies[0].just_read);

    // Every modal drawn above help::replies_window in view::page must block Esc from closing replies_open.
    r.release = Some((vec![0], release()));
    for upper_update in [Update::Asking, Update::Loading(1024), Update::Broken(update::DOWN), Update::Waiting(true)] {
        r.view.update = upper_update;
        assert!(!r.key_down(0x1B, 0), "Esc must not close replies under {upper_update:?}");
        assert!(r.view.replies_open && r.replies[0].just_read);
    }
    r.view.update = Update::Idle;

    r.view.foot = Some(Foot::Log);
    assert!(!r.key_down(0x1B, 0), "Esc must not close replies under Foot::Log");
    assert!(r.view.replies_open && r.replies[0].just_read);
    r.view.foot = None;

    r.view.news = Some("0.1.10");
    assert!(!r.key_down(0x1B, 0), "Esc must not close replies under news");
    assert!(r.view.replies_open && r.replies[0].just_read);
    r.view.news = None;

    r.view.told = true;
    assert!(!r.key_down(0x1B, 0), "Esc must not close replies under told");
    assert!(r.view.replies_open && r.replies[0].just_read);
    r.view.told = false;

    r.view.purged = true;
    assert!(!r.key_down(0x1B, 0), "Esc must not close replies under purged");
    assert!(r.view.replies_open && r.replies[0].just_read);
    r.view.purged = false;

    r.view.share_ask = true;
    assert!(!r.key_down(0x1B, 0), "Esc must not close replies under share_ask");
    assert!(r.view.replies_open && r.replies[0].just_read);
    r.view.share_ask = false;

    r.view.mod_ask = Some(Ask::Notes);
    assert!(!r.key_down(0x1B, 0), "Esc must not close replies under mod_ask");
    assert!(r.view.replies_open && r.replies[0].just_read);
    r.view.mod_ask = None;

    // Foot::Letter is drawn below help::replies_window, so replies_open is still topmost and Esc closes it.
    r.view.foot = Some(Foot::Letter);
    assert!(r.key_down(0x1B, 0), "Esc must close replies when only a lower modal (Foot::Letter) is open");
    assert!(!r.view.replies_open && !r.replies[0].just_read);
    assert_eq!(r.view.foot, Some(Foot::Letter));
    r.view.foot = None;

    // Without any covering modal, Esc closes replies_open normally.
    r.view.replies_open = true;
    r.replies[0].just_read = true;
    assert!(r.key_down(0x1B, 0), "Esc must close replies when uncovered");
    assert!(!r.view.replies_open && !r.replies[0].just_read);
}

#[test]
fn upper_non_scrolling_modal_blocks_wheel_on_underlying_replies_and_background() {
    let (tx, rx) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), rx, None, Saved::default());
    r.view.size = (1060.0, 520.0);
    r.go(Tab::Settings);
    r.settle();
    let pane = r.bars.get()[0].expect("settings pane must scroll at 520px height");
    r.view.pane.fit(pane.area.h, pane.content);
    r.view.pane.jump(100.0);
    r.frame();
    let pane_before = r.view.pane.offset();
    assert!((pane_before - 100.0).abs() < 1.0);

    let entries: Vec<_> = (0..8)
        .map(|i| radar_core::feedback::ReplyEntry {
            id: format!("F20261226-{i:08x}"),
            rev: 1,
            text: format!("第 {i} 条作者回信内容，写长一点确保多条回复总高度远超弹窗可视区域。"),
            replied_at_utc: "2026-12-26T02:00:00Z".into(),
            orig_text: Some(format!("原始反馈内容 #{i}")),
            unread: true,
        })
        .collect();
    tx.send(News::FeedbackReplies { starts: r.live_starts(), items: entries, from_mark_read: false }).unwrap();
    r.woken();
    r.frame();
    r.press(Hit::FeedbackReplies);
    assert!(r.view.replies_open);
    let replies_bar = r.bars.get()[4].expect("long replies list must have a log scrollbar");
    let (wx, wy) = (replies_bar.area.x + 10.0, replies_bar.area.y + 10.0);
    let log_before = r.view.log.offset();

    // 1. Covering replies_open with non-scrolling upper modals clears pen.log and blocks wheel on both replies and background pane.
    r.view.mod_ask = Some(Ask::NotSaved);
    r.bump_scene();
    r.frame();
    assert!(r.bars.get()[4].is_none(), "Ask::NotSaved cover() must clear underlying replies pen.log");
    r.wheel(wx, wy, -3.0);
    r.settle();
    assert_eq!(r.view.log.offset(), log_before, "wheel under Ask::NotSaved must not scroll underlying replies");
    assert_eq!(r.view.pane.offset(), pane_before, "wheel under Ask::NotSaved must not scroll background pane");
    r.view.mod_ask = None;

    r.release = Some((vec![0], release()));
    for upper_update in [Update::Loading(1024), Update::Broken(update::DOWN), Update::Waiting(true), Update::Asking] {
        r.view.update = upper_update;
        r.bump_scene();
        r.frame();
        assert!(r.bars.get()[4].is_none(), "{upper_update:?} cover() must clear underlying replies pen.log");
        r.wheel(wx, wy, -3.0);
        r.settle();
        assert_eq!(r.view.log.offset(), log_before, "wheel under {upper_update:?} must not scroll underlying replies");
        assert_eq!(r.view.pane.offset(), pane_before, "wheel under {upper_update:?} must not scroll background pane");
    }
    r.view.update = Update::Idle;

    r.view.told = true;
    r.bump_scene();
    r.frame();
    assert!(r.bars.get()[4].is_none());
    r.wheel(wx, wy, -3.0);
    r.settle();
    assert_eq!(r.view.log.offset(), log_before);
    assert_eq!(r.view.pane.offset(), pane_before);
    r.view.told = false;

    r.view.share_ask = true;
    r.bump_scene();
    r.frame();
    assert!(r.bars.get()[4].is_none());
    r.wheel(wx, wy, -3.0);
    r.settle();
    assert_eq!(r.view.log.offset(), log_before);
    assert_eq!(r.view.pane.offset(), pane_before);
    r.view.share_ask = false;

    // 2. Single non-scrolling modal (replies_open = false) must also block wheel from leaking into background pane.
    r.view.replies_open = false;
    r.view.mod_ask = Some(Ask::NotSaved);
    r.bump_scene();
    r.frame();
    r.wheel(pane.area.x + 100.0, pane.area.y + 100.0, -3.0);
    r.settle();
    assert_eq!(r.view.pane.offset(), pane_before, "single Ask::NotSaved modal must block wheel on background pane");

    r.view.mod_ask = None;
    r.view.share_ask = true;
    r.bump_scene();
    r.frame();
    r.wheel(pane.area.x + 100.0, pane.area.y + 100.0, -3.0);
    r.settle();
    assert_eq!(r.view.pane.offset(), pane_before, "single share_ask modal must block wheel on background pane");
}

#[test]
fn feedback_replies_retry_unconfirmed_reads_after_restart_without_reading_new_revisions() {
    let mut r = radar(1060.0);
    let (tx, rx) = channel();
    r.news = rx;
    r.starts_override = Some(5);
    let item = radar_core::feedback::ReplyEntry {
        id: "F20261226-0000000a".into(),
        rev: 1,
        text: "初版回复".into(),
        replied_at_utc: "2026-12-26T02:00:00Z".into(),
        orig_text: None,
        unread: true,
    };
    let poll = |starts| tx.send(News::FeedbackReplies { starts, items: vec![item.clone()], from_mark_read: false }).unwrap();
    poll(5);
    r.woken();
    r.press(Hit::Tab(Tab::Help));
    r.press(Hit::FeedbackReplies);
    // No acknowledgement after the initial attempts. A restarted backend still reports v1 unread.
    let sent = r.replies_receipt_at.unwrap();
    r.starts_override = Some(6);
    poll(6);
    r.woken();
    assert_eq!(r.view.replies_unread, 0);
    assert_eq!(r.replies_receipt_at, Some(sent));
    let due = sent + std::time::Duration::from_secs(60);
    let revised = radar_core::feedback::ReplyEntry { rev: 2, ..item.clone() };
    let confirmed = radar_core::feedback::ReplyEntry { unread: false, ..item.clone() };
    assert!(r.receipts_due(&[revised, confirmed], due).is_empty());
    assert_eq!(r.receipts_due(std::slice::from_ref(&item), due), vec![(item.id.clone(), 1)]);
    assert!(r.receipts_due(std::slice::from_ref(&item), due).is_empty());
    r.replies_receipt_at = None;
    poll(5);
    r.woken();
    assert!(r.replies_receipt_at.is_none());
    poll(6);
    r.woken();
    assert!(r.replies_receipt_at.is_some());
    assert_eq!(r.view.replies_unread, 0);
}

#[test]
fn feedback_replies_drops_stale_starts_and_merges_late_mark_read_monotonically() {
    let mut r = radar(1060.0);
    let (tx, rx) = channel();
    r.news = rx;
    r.starts_override = Some(5);

    let item_a_v1 = radar_core::feedback::ReplyEntry {
        id: "F20261226-0000000a".into(),
        rev: 1,
        text: "初版回复".into(),
        replied_at_utc: "2026-12-26T02:00:00Z".into(),
        orig_text: Some("原反馈 A".into()),
        unread: true,
    };

    // 1. Stale starts generation is discarded for both poll and mark_read snapshots.
    tx.send(News::FeedbackReplies { starts: 4, items: vec![item_a_v1.clone()], from_mark_read: false }).unwrap();
    tx.send(News::FeedbackReplies { starts: 4, items: vec![item_a_v1.clone()], from_mark_read: true }).unwrap();
    r.woken();
    assert!(r.replies.is_empty());
    assert_eq!(r.view.replies_unread, 0);

    // 2. Current generation lands A(rev=1), user opens modal (starts async mark_read).
    tx.send(News::FeedbackReplies { starts: 5, items: vec![item_a_v1.clone()], from_mark_read: false }).unwrap();
    r.woken();
    assert_eq!(r.view.replies_unread, 1);
    r.press(Hit::Tab(Tab::Help));
    r.press(Hit::FeedbackReplies);
    assert_eq!(r.view.replies_unread, 0);

    // 3. Before mark_read returns, a newer poll delivers A(rev=2) + brand-new B(rev=1).
    let item_a_v2 = radar_core::feedback::ReplyEntry {
        rev: 2,
        text: "补充更新的回复".into(),
        replied_at_utc: "2026-12-26T03:00:00Z".into(),
        unread: true,
        ..item_a_v1.clone()
    };
    let item_b_v1 = radar_core::feedback::ReplyEntry {
        id: "F20261226-0000000b".into(),
        rev: 1,
        text: "第二条新回信".into(),
        replied_at_utc: "2026-12-26T04:00:00Z".into(),
        orig_text: Some("原反馈 B".into()),
        unread: true,
    };
    tx.send(News::FeedbackReplies { starts: 5, items: vec![item_b_v1, item_a_v2], from_mark_read: false }).unwrap();
    r.woken();
    assert_eq!(r.replies.len(), 2);
    assert_eq!(r.view.replies_unread, 2);

    // 4. Late mark_read snapshot with stale A(rev=1, unread=false) and missing B must NOT regress A or drop B.
    let stale_mark_read = radar_core::feedback::ReplyEntry { unread: false, ..item_a_v1 };
    tx.send(News::FeedbackReplies { starts: 5, items: vec![stale_mark_read], from_mark_read: true }).unwrap();
    r.woken();
    assert_eq!(r.replies.len(), 2, "late mark_read snapshot must not drop newer reply B");
    assert_eq!(r.view.replies_unread, 2, "late mark_read must keep A(rev=2) and B(rev=1) unread");
    let got_a = r.replies.iter().find(|it| it.id == "F20261226-0000000a").expect("A retained");
    assert_eq!(got_a.rev, 2);
    assert_eq!(got_a.text, "补充更新的回复");
    assert!(got_a.unread);
    let got_b = r.replies.iter().find(|it| it.id == "F20261226-0000000b").expect("B retained");
    assert_eq!(got_b.rev, 1);
    assert!(got_b.unread);
}

#[test]
fn update_modal_without_release_does_not_claim_modal_or_cover_replies() {
    let (tx, rx) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), rx, None, Saved::default());
    r.view.size = (1060.0, 900.0);
    r.release = None;
    let item = radar_core::feedback::ReplyEntry {
        id: "F20261226-cafebabe".into(),
        rev: 1,
        text: "测试回信".into(),
        replied_at_utc: "2026-12-26T02:00:00Z".into(),
        orig_text: None,
        unread: true,
    };
    tx.send(News::FeedbackReplies { starts: r.live_starts(), items: vec![item], from_mark_read: false }).unwrap();
    r.woken();

    for ghost_update in [Update::Asking, Update::Loading(1024), Update::Broken(update::DOWN), Update::Waiting(true)] {
        r.view.update = ghost_update;
        r.view.replies_open = false;
        assert!(!r.has_modal(), "{ghost_update:?} with release=None must not count as an open modal");

        r.view.replies_open = true;
        r.replies[0].just_read = true;
        assert!(!r.replies_covered(), "{ghost_update:?} with release=None must not claim to cover replies_open");
        assert!(r.key_down(0x1B, 0), "Esc must close replies_open when {ghost_update:?} has release=None");
        assert!(!r.view.replies_open && !r.replies[0].just_read);
    }
}

#[test]
fn store_version_hides_sponsor_links_privacy_and_never_touches_game_folder() {
    use crate::view::Ask;
    let root = std::env::temp_dir().join(format!("potato-radar-store-compliance-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let game = root.join("game");
    let data = root.join("data");
    let pnf = game.join(r"bin\13699633\res_mods\PnFMods");
    std::fs::create_dir_all(&pnf).unwrap();
    std::fs::create_dir_all(&data).unwrap();

    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default().for_store());
    r.view.store = true;
    r.view.size = (1060.0, 900.0);
    r.open_hook = true;
    r.data_dir_override = Some(data.clone());
    r.games = vec![Found { path: game.clone(), source: Source::GameCenter, played: None }];

    // 1. Sponsor tabs & donation links are ignored in Store mode.
    r.go(Tab::Help);
    r.settle();
    r.click(Hit::HelpTab(view::HelpTab::Sponsor));
    assert_eq!(r.view.help_tab, view::HelpTab::Help);
    r.click(Hit::SponsorAfdian);
    r.click(Hit::SponsorBmc);
    assert!(r.opened_urls.borrow().is_empty());

    // 2. The Privacy Policy and website links open the locale-matched Cloudflare Pages URLs.
    for (lang, expected) in [
        (crate::lang::Lang::Zh, "https://potatoradar.pages.dev/privacy"),
        (crate::lang::Lang::Tw, "https://potatoradar.pages.dev/zh-tw/privacy"),
        (crate::lang::Lang::En, "https://potatoradar.pages.dev/en/privacy"),
        (crate::lang::Lang::Ja, "https://potatoradar.pages.dev/ja/privacy"),
    ] {
        r.click(Hit::Lang(lang));
        r.click(Hit::Privacy);
        assert_eq!(r.opened_urls.borrow().last().map(String::as_str), Some(expected));
        r.click(Hit::Site);
        assert_eq!(r.opened_urls.borrow().last().map(String::as_str), expected.strip_suffix("privacy"));
    }
    r.click(Hit::Lang(crate::lang::Lang::Zh));
    r.opened_urls.borrow_mut().clear();

    // 3. Streamer mode & Notes import stage to data/friends-mod without ever writing/deleting in game dir.
    let ours = pnf.join(radar_core::contacts::MOD);
    r.go(Tab::Settings);
    r.settle();
    r.press(Hit::Toggle(Toggle::Streamer));
    assert_eq!(r.view.mod_ask, Some(Ask::Streamer));
    assert_eq!(r.mod_at, pnf.display().to_string());
    r.press(Hit::ModYes);
    assert!(r.view.prefs.streamer && r.view.mod_ask.is_none());
    assert!(!ours.exists(), "Store mode must not create mod in game dir");
    let staged = data.join("friends-mod");
    assert!(staged.join(radar_core::contacts::MOD).join("Main.py").is_file());
    assert!(staged.join("PnFModsLoader.py").is_file());
    assert!(staged.join("README.txt").is_file());
    assert_eq!(r.opened_urls.borrow().as_slice(), &[staged.display().to_string()]);

    r.opened_urls.borrow_mut().clear();
    r.press(Hit::OpenModFolder);
    assert_eq!(r.opened_urls.borrow().as_slice(), &[staged.display().to_string()]);

    // Notes import also stages instead of writing to game dir.
    r.opened_urls.borrow_mut().clear();
    r.go(Tab::Notebook);
    r.settle();
    r.press(Hit::Contacts);
    assert_eq!(r.view.mod_ask, Some(Ask::Notes));
    r.press(Hit::ModYes);
    assert!(!ours.exists(), "Store Notes import must not create mod in game dir");
    assert_eq!(r.opened_urls.borrow().as_slice(), &[staged.display().to_string()]);

    // When the user manually copies the mod & game writes friends.json, Store mode reads it and never deletes it.
    std::fs::create_dir_all(&ours).unwrap();
    std::fs::copy(staged.join(radar_core::contacts::MOD).join("Main.py"), ours.join("Main.py")).unwrap();
    std::fs::write(ours.join("friends.json"), r#"{"time": 1, "friends": [1], "names": [[1, "alice"]], "groups": [], "how": "hub", "error": ""}"#).unwrap();
    r.look_at_friends();
    assert!(r.mod_in);
    r.press(Hit::Contacts);
    assert_eq!(r.found.len(), 1);
    assert!(ours.join("Main.py").is_file(), "Store mode must not delete manually installed mod after import");
    r.click(Hit::Toggle(Toggle::Streamer));
    assert!(!r.view.prefs.streamer && ours.join("Main.py").is_file(), "turning off Streamer must not delete mod");
    r.click(Hit::DropMod);
    assert!(ours.join("Main.py").is_file(), "Hit::DropMod must be a no-op in Store mode");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn store_upgrade_detects_missing_latest_mod_and_keeps_open_folder_link() {
    use crate::view::Ask;
    let root = std::env::temp_dir().join(format!("potato-radar-store-upgrade-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let game = root.join("game");
    let data = root.join("data");
    let old = game.join(r"bin\100\res_mods\PnFMods\PotatoRadarFriends");
    let latest_bin = game.join(r"bin\200");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&latest_bin).unwrap();
    std::fs::write(old.join("Main.py"), "# old build mod").unwrap();
    std::fs::create_dir_all(&data).unwrap();

    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default().for_store());
    r.view.store = true;
    r.view.size = (1060.0, 900.0);
    r.open_hook = true;
    r.data_dir_override = Some(data.clone());
    r.games = vec![Found { path: game, source: Source::GameCenter, played: None }];
    r.look_at_friends();
    assert!(!r.mod_in, "Store mode must only treat newest build's mod as active");

    r.go(Tab::Settings);
    r.settle();
    r.press(Hit::Toggle(Toggle::Streamer));
    assert_eq!(r.view.mod_ask, Some(Ask::Streamer));
    assert!(matches!(r.lists().friends, Some(radar_core::streamer::Link::Missing) | None));
    r.press(Hit::ModYes);
    let staged = data.join("friends-mod");
    assert_eq!(r.opened_urls.borrow().as_slice(), &[staged.display().to_string()]);
    assert!(staged.join(radar_core::contacts::MOD).join("Main.py").is_file());
    let scene = r.lists();
    let page = crate::view::page(&r.live, &scene, &r.view, &Flat);
    assert!(page.hits.iter().any(|h| h.1 == Hit::OpenModFolder), "Settings must offer 打开插件文件夹 after upgrade");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn opened_live_history_switches_from_pr_to_live_when_battle_starts() {
    use crate::battle::{Frame, Past};
    use kit::scene::Kind;
    let texts_of = |p: &crate::view::Page| -> Vec<String> {
        p.scene.items.iter().filter_map(|i| match &i.kind {
            Kind::Text { text, .. } => Some(text.clone()),
            _ => None,
        }).collect()
    };
    let mut running = crate::view::tests::fixture();
    running.allies.players[1].score = Some(2347.0);
    let id = running.id().unwrap();
    let past = Past { replay_id: None, recovery: None, id: id.clone(), battle: running.clone(), result: None, duration: None, account: None };
    let account: i64 = running.allies.players[0].account_id.as_ref().unwrap().parse().unwrap();

    let (tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    r.starts_override = Some(1);
    r.view.size = (1060.0, 900.0);
    r.view.prefs.score = view::Rating::Ship;
    r.history = Some(vec![past]);

    tell.send(News::Battle(1, running, vec![])).unwrap();
    r.woken();
    r.open(Id::of(&id));
    r.view.tab = Tab::Roster;
    let before = texts_of(&crate::view::page(r.model(), &r.lists(), &r.view, &Flat));
    assert!(before.iter().any(|s| s == "单船表现") && before.iter().any(|s| s == "2,347") && !before.iter().any(|s| s == "本局伤害"), "pre-start opened battle must show PR: {before:?}");

    let frame: Frame = serde_json::from_value(serde_json::json!({
        "clock": 30.0,
        "live": {
            "stage": 0,
            "sec": 30.0,
            "p": 0.52,
            "score": [null, null],
            "ship_weights": [],
            "zone_weights": [],
            "players": [{ "account": account, "damage": 12000.0, "exact": true, "credit": 0.0 }]
        }
    }))
    .unwrap();
    tell.send(News::Frame(1, frame)).unwrap();
    r.woken();
    assert!(!r.opened.as_ref().unwrap().1.did.is_empty(), "opened live history must sync live did when battle starts");
    let after = texts_of(&crate::view::page(r.model(), &r.lists(), &r.view, &Flat));
    assert!(after.iter().any(|s| s == "本局伤害") && !after.iter().any(|s| s == "单船表现"), "started live battle must flip opened history page to 本局: {after:?}");
    assert!(after.iter().any(|s| s == "1.2w"), "started live battle must render live damage: {after:?}");

    let frame2: Frame = serde_json::from_value(serde_json::json!({
        "clock": 35.0,
        "live": {
            "stage": 0,
            "sec": 35.0,
            "p": 0.54,
            "score": [null, null],
            "ship_weights": [],
            "zone_weights": [],
            "players": [{ "account": account, "damage": 25000.0, "exact": true, "credit": 0.0 }]
        }
    }))
    .unwrap();
    tell.send(News::Frame(1, frame2)).unwrap();
    r.woken();
    let after2 = texts_of(&crate::view::page(r.model(), &r.lists(), &r.view, &Flat));
    assert!(after2.iter().any(|s| s == "2.5w"), "subsequent frames must update opened live damage: {after2:?}");
}

/// Sorted, the rows slide to their new places from the old ones, one after another (user, 2026-12-31: "动画也没做"); the
/// first picture has them where they were, a click in the middle goes on from there, and another battle's do not slide.
#[test]
fn sorted_rows_slide_from_where_they_were() {
    use crate::view::{anim, SortBy::Centre};
    use kit::scene::Kind;
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    let known = b.allies.players.iter().find_map(|p| p.overall.clone()).map(|o| crate::battle::Overall { battles: 1000.0, ..o });
    b.allies.players.iter_mut().enumerate().for_each(|(i, p)| (p.status, p.name, p.score, p.overall, p.flags, p.account_id) = ("ready".into(), format!("P{i}"), Some(1000.0 + i as f64), known.clone(), Default::default(), Some((i + 1).to_string())));
    let last = b.allies.players.len() - 1;
    r.live = Model { battle: Some(b), ..Default::default() };
    (r.view.tab, r.view.size) = (Tab::Roster, (1060.0, 900.0));
    r.view.prefs.score = view::Rating::Ship;
    r.settle();
    // where a row is seen: its place and what the group round its name moves it by
    let seen = |r: &Radar, i: usize| {
        let (scene, mut by) = (r.scene(), vec![0.0]);
        let name = format!("P{i}");
        scene.items.iter().find_map(|item| match &item.kind {
            Kind::PushGroup { dy, .. } => { by.push(by.last().unwrap() + dy); None }
            Kind::PopGroup => { by.pop(); None }
            Kind::Text { text, y, .. } | Kind::Styled { text, y, .. } if *text == name => Some(y + by.last().unwrap()),
            _ => None,
        }).unwrap()
    };
    let turn = |r: &mut Radar, secs: f64| { let (now, size) = (r.now + secs, r.view.size); r.tick(now, size, 1.0); r.scene(); };
    let (first, end) = (seen(&r, 0), seen(&r, last));
    r.click(Hit::Order(Centre));
    turn(&mut r, 0.0);
    assert!(r.view.fx.moving() && (seen(&r, 0) - first).abs() < 0.5 && (seen(&r, last) - end).abs() < 0.5);
    turn(&mut r, 0.1);
    let (a, z) = (seen(&r, 0), seen(&r, last));
    assert!(first < a && z < end, "{first} {a} {z} {end}");
    // the other way round before they are there: no jump
    r.click(Hit::Order(Centre));
    turn(&mut r, 0.0);
    assert!((seen(&r, 0) - a).abs() < 12.0 && (seen(&r, last) - z).abs() < 12.0, "{a} {} {z} {}", seen(&r, 0), seen(&r, last));
    turn(&mut r, f64::from(anim::ROWS_D) + 0.01);
    assert!(!r.view.fx.moving() && r.scene().items.iter().all(|i| !matches!(i.kind, Kind::PushGroup { .. })));
    // another battle comes in its order at once
    r.live.battle.as_mut().unwrap().date_time = "31.12.2026 20:00:00".into();
    r.live.battle.as_mut().unwrap().allies.players.iter_mut().for_each(|p| p.score = p.score.map(|s| 3000.0 - s));
    r.bump_scene();
    turn(&mut r, 0.1);
    assert!(r.view.fx.order >= anim::ROWS_D);
}

/// A click on a head of the roster sorts it and is kept; no row moves under the pointer or while a player is open.
#[test]
fn a_click_on_a_roster_head_sorts_it_and_rows_stay_under_the_pointer() {
    use crate::view::SortBy::Centre;
    let (_tell, news) = channel();
    let mut r = Radar::bare(0, Box::new(Flat), news, None, Saved::default());
    let mut b = crate::view::tests::fixture();
    let known = b.allies.players.iter().find_map(|p| p.overall.clone()).map(|o| crate::battle::Overall { battles: 1000.0, ..o });
    b.allies.players.iter_mut().enumerate().for_each(|(i, p)| (p.status, p.name, p.score, p.overall, p.flags, p.account_id) = ("ready".into(), format!("P{i}"), Some(1000.0 + i as f64), known.clone(), Default::default(), Some((i + 1).to_string())));
    let last = b.allies.players.len() - 1;
    r.live = Model { battle: Some(b), ..Default::default() };
    (r.view.tab, r.view.size) = (Tab::Roster, (1060.0, 900.0));
    r.view.prefs.score = view::Rating::Ship;
    r.settle();
    let y = |r: &Radar, i: usize| r.at(Hit::Player(false, i)).unwrap().y;
    assert!(y(&r, 0) < y(&r, last));
    r.press(Hit::Order(Centre));
    assert_eq!((r.view.prefs.sort, r.saved.prefs.sort), (Some((Centre, true)), Some((Centre, true))));
    assert!(y(&r, last) < y(&r, 0), "drawn anew, not from the scene kept");
    // the pointer on a row, then a player open: the order stands though its time is up
    let set = |r: &mut Radar, i: usize, x: f64| { r.live.battle.as_mut().unwrap().allies.players[i].score = Some(x); r.bump_scene(); };
    let at = r.at(Hit::Player(false, 1)).unwrap();
    r.pointer(Pointer::Move, at.x + 200.0, at.y + 20.0);
    set(&mut r, 0, 5000.0);
    r.now += 60.0;
    r.settle();
    assert!(y(&r, last) < y(&r, 0));
    r.click(Hit::Player(false, 1));
    r.pointer(Pointer::Leave, 0.0, 0.0);
    r.now += 60.0;
    r.settle();
    assert!(r.view.open == Some((false, 1)) && y(&r, last) < y(&r, 0));
    r.click(Hit::Player(false, 1));
    r.pointer(Pointer::Leave, 0.0, 0.0);
    r.now += 60.0;
    r.settle();
    assert!(y(&r, 0) < y(&r, last));
    // the third click is the game's order again
    r.press(Hit::Order(Centre));
    r.press(Hit::Order(Centre));
    set(&mut r, 0, 0.0);
    r.settle();
    assert!(r.view.prefs.sort.is_none() && r.view.order.is_none() && y(&r, 0) < y(&r, last));
}

#[test]
fn contribution_click_returns_to_scrolled_roster_and_rejects_late_selection() {
    let mut r = radar(440.);
    r.live = crate::view::tests::contribution_match();
    r.go(Tab::Roster);
    r.view.open = Some((false, 0));
    r.settle();
    r.view.pane.jump(100.);
    r.frame();
    let before = r.view.pane.offset();
    assert!(before > 0.);
    let (rect, hit) = r.hits.borrow().iter().copied().find(|h| matches!(h.1, Hit::Contribution(Some(_)))).unwrap();
    assert_eq!(r.hit(rect.x + rect.w / 2., rect.y + rect.h / 2.), Some(hit));
    r.click(hit);
    r.frame();
    assert_eq!(Hit::Contribution(r.view.contribution), hit);
    assert_eq!(r.view.pane.offset(), 0.);
    assert!(r.hits.borrow().iter().any(|h| h.1 == Hit::Contribution(None)));
    let another = r.hits.borrow().iter().find(|h| matches!(h.1, Hit::Contribution(Some(_))) && h.1 != hit).unwrap().1;
    r.click(another);
    r.frame();
    assert_eq!(Hit::Contribution(r.view.contribution), another);
    r.click(Hit::Contribution(None));
    r.frame();
    assert_eq!((r.view.pane.offset(), r.view.open), (before, Some((false, 0))));
    r.live.battle.as_mut().unwrap().date_time = "11.12.2026 12:30:15".into();
    r.click(hit);
    assert!(r.view.contribution.is_none());
}

#[test]
fn contribution_estimate_is_bound_to_selection_and_review_revision() {
    let mut r = radar(1060.);
    let (tx, rx) = channel();
    r.news = rx;
    r.live = crate::view::tests::contribution_match();
    r.go(Tab::Focus);
    r.settle();
    let id = r.live.battle.as_ref().unwrap().id().unwrap();
    let mut review = r.live.review.as_ref().unwrap().clone();
    let cards = r.hits.borrow().iter().filter_map(|h| matches!(h.1, Hit::Contribution(Some(_))).then_some(h.1)).collect::<Vec<_>>();
    let estimate = crate::view::tests::contribution_estimate();
    r.click(cards[0]);
    let first = r.view.estimate.generation;
    r.click(cards[1]);
    let second = r.view.estimate.generation;
    r.view.estimate.waiting = true;
    tx.send(News::Contribution(first, Some(estimate))).unwrap();
    r.woken();
    assert!(r.view.estimate.waiting && r.view.estimate.value.is_none());
    tx.send(News::Contribution(second, Some(estimate))).unwrap();
    r.woken();
    assert_eq!(r.view.estimate.value, Some(estimate));
    review.contribution.as_mut().unwrap().rows[7].xp = Some(2222);
    tx.send(News::Review(id, review.clone())).unwrap();
    tx.send(News::Contribution(second, Some(estimate))).unwrap();
    r.woken();
    assert!(r.view.estimate.value.is_none());
    assert_eq!(Hit::Contribution(r.view.contribution), cards[1]);
    assert_eq!(r.live.review.as_ref().unwrap().contribution, review.contribution);
    r.view.estimate.waiting = true;
    tx.send(News::Contribution(r.view.estimate.generation, None)).unwrap();
    r.woken();
    assert!(r.view.estimate.failed);
    assert_eq!(r.live.review.as_ref().unwrap().contribution, review.contribution);
    r.click(Hit::Tab(Tab::Roster));
    assert!(r.view.contribution.is_none());
}

#[test]
fn display_font_sliders_drag_snap_and_reset() {
    use crate::fonts::FontSlot;

    let mut r = radar(1060.);
    r.go(Tab::Settings);
    r.click(Hit::Topic(Some(view::Topic::Display)));
    r.frame();

    // Pick UI font and numeric font via modal pickers.
    assert!(!r.font_list.is_empty());
    r.click(Hit::FontPick(FontSlot::Ui));
    r.frame();
    assert_eq!(r.view.font_pick, Some(FontSlot::Ui));
    assert!(r.has_modal());
    let picked_ui = r.font_list[0].family;
    r.click(Hit::FontChoose(Some(0)));
    assert_eq!(r.view.prefs.ui_font.as_str(), Some(picked_ui));
    assert_eq!(r.saved.prefs.ui_font.as_str(), Some(picked_ui));
    assert_eq!(r.view.prefs.num_font.as_str(), None);
    assert!(r.key_down(0x1B, 0));
    assert_eq!(r.view.font_pick, None);
    r.frame();

    r.click(Hit::FontPick(FontSlot::Num));
    r.frame();
    let num_idx = r.font_list.len().min(2) - 1;
    let picked_num = r.font_list[num_idx].family;
    r.click(Hit::FontChoose(Some(num_idx)));
    assert_eq!(r.view.prefs.num_font.as_str(), Some(picked_num));
    assert_eq!(r.saved.prefs.num_font.as_str(), Some(picked_num));
    r.click(Hit::FontPickClose);
    assert_eq!(r.view.font_pick, None);
    r.frame();

    // Drag UI weight and UI size sliders.
    let ui_w_rect = r.hits.borrow().iter().find(|h| h.1 == Hit::UiFontWeight).unwrap().0;
    let ui_s_rect = r.hits.borrow().iter().find(|h| h.1 == Hit::UiFontSize).unwrap().0;
    let mid_uw = ui_w_rect.y + ui_w_rect.h / 2.0;
    r.pointer(Pointer::Down, ui_w_rect.x + 8.0 + (ui_w_rect.w - 16.0) * (200.0 / 500.0), mid_uw);
    r.pointer(Pointer::Up, ui_w_rect.x + 8.0 + (ui_w_rect.w - 16.0) * (200.0 / 500.0), mid_uw);
    assert_eq!(r.view.prefs.ui_font_weight, 500);
    assert_eq!(r.saved.prefs.ui_font_weight, 500);

    let mid_us = ui_s_rect.y + ui_s_rect.h / 2.0;
    let x_108 = ui_s_rect.x + 8.0 + (ui_s_rect.w - 16.0) * (23.0 / 40.0);
    r.pointer(Pointer::Down, x_108, mid_us);
    r.pointer(Pointer::Up, x_108, mid_us);
    assert_eq!(r.view.prefs.ui_font_size, 108);
    assert_eq!(r.saved.prefs.ui_font_size, 108);

    // Drag numeric weight and numeric size sliders.
    let w_rect = r.hits.borrow().iter().find(|h| h.1 == Hit::FontWeight).unwrap().0;
    let s_rect = r.hits.borrow().iter().find(|h| h.1 == Hit::FontSize).unwrap().0;
    let mid_w = w_rect.y + w_rect.h / 2.0;
    r.pointer(Pointer::Down, w_rect.x + 8.0, mid_w);
    assert_eq!(r.view.prefs.font_weight, 400);
    r.pointer(Pointer::Move, w_rect.right() + 50.0, mid_w);
    assert_eq!(r.view.prefs.font_weight, 800);
    r.pointer(Pointer::Up, w_rect.right() + 50.0, mid_w);
    assert_eq!(r.saved.prefs.font_weight, 800);

    let mid_s = s_rect.y + s_rect.h / 2.0;
    let x_113 = s_rect.x + 8.0 + (s_rect.w - 16.0) * (28.0 / 40.0);
    r.pointer(Pointer::Down, x_113, mid_s);
    r.pointer(Pointer::Up, x_113, mid_s);
    assert_eq!(r.view.prefs.font_size, 113);
    assert_eq!(r.saved.prefs.font_size, 113);

    let x_537 = w_rect.x + 8.0 + (w_rect.w - 16.0) * (137.0 / 400.0);
    r.pointer(Pointer::Down, x_537, mid_w);
    r.pointer(Pointer::Up, x_537, mid_w);
    assert_eq!(r.view.prefs.font_weight, 537);
    assert_eq!(r.saved.prefs.font_weight, 537);

    r.frame();
    assert!(r.hits.borrow().iter().any(|h| h.1 == Hit::FontReset));
    r.click(Hit::FontReset);
    assert!(!r.view.prefs.fonts_customized());
    assert!(!r.saved.prefs.fonts_customized());
    assert_eq!(r.saved.prefs.ui_font.as_str(), None);
    assert_eq!(r.saved.prefs.num_font.as_str(), None);
    assert_eq!(r.saved.prefs.ui_font_weight, view::UI_FONT_WEIGHT_DEFAULT);
    assert_eq!(r.saved.prefs.ui_font_size, view::FONT_SIZE_DEFAULT);
    assert_eq!(r.saved.prefs.font_weight, view::FONT_WEIGHT_DEFAULT);
    assert_eq!(r.saved.prefs.font_size, view::FONT_SIZE_DEFAULT);
}
