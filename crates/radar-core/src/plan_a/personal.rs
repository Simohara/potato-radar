use anyhow::{bail, Result};
use std::path::{Path, PathBuf};

pub use radar_model_sys::{Adapter, Hyper, Personal};

/// The rules the file's battles were learned under; with the module's build it is the file's `learned` (`stamp`).
/// 3 (2026-12-17): only from what the models were given while the battle was played (`history::seats`), and only
/// 4 separates errors with visible stats from errors with a hidden seat.
const RULES: u32 = 4;

/// What a file must carry as `learned` to be used: these rules and this build of the win module. The file is what
pub fn stamp() -> String {
    format!("{RULES}/{}", model())
}

/// The build whose forecasts this one gives, bit for bit: what was learned under that holds.
pub fn model() -> &'static str {
    radar_model_sys::stamp_lib_id()
}

pub fn blind(a: &Adapter) -> bool {
    radar_model_sys::prepared::number(10, &[a.hyper.gamma, a.n_battles as f64, a.h0]) != 0.
}
pub fn file(data: &Path, account: i64) -> PathBuf {
    data.join(format!("personal-{account}.json"))
}

/// Keep the original public filename. A hidden seat has a different baseline at both prediction times.
pub fn for_source(data: &Path, account: i64, hidden: bool) -> PathBuf {
    if hidden {
        data.join(format!("personal-hidden-{account}.json"))
    } else {
        file(data, account)
    }
}

pub fn source(view: &crate::battle::BattleView) -> Option<bool> {
    use crate::fetch::Status;
    match view.allies.players.iter().find(|p| p.is_self)?.status {
        Status::Ready => Some(false),
        Status::Hidden => Some(true),
        _ => None,
    }
}

pub fn account_of(file_name: &str) -> Option<u64> {
    let digits = file_name.strip_prefix("personal-hidden-").or_else(|| file_name.strip_prefix("personal-"))?.strip_suffix(".json")?;
    if digits.is_empty() || digits.len() > 20 || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// What is on disk for the estimates to use, or a fresh pair; a file that does not parse starts afresh too (it is
/// only learned numbers), and one learned blind is left out.
pub fn load(path: &Path, hyper: Hyper) -> Personal {
    match read(path, hyper) {
        Ok(p) if blind(&p.pre) => {
            eprintln!("{} 是在模型不认识玩家时学的（学习时的胜率都在五五开附近），这一局不用个人修正", path.display());
            Personal::new(hyper)
        }
        Ok(p) => p,
        Err(_) => Personal::new(hyper),
    }
}

pub fn parse(bytes: &[u8]) -> Result<Personal> {
    let v: serde_json::Value = serde_json::from_slice(bytes)?;
    if v["learned"].as_str() != Some(&stamp()) {
        bail!("是旧版或别的模型学的");
    }
    Ok(serde_json::from_value(v)?)
}

/// `load` for who writes the file back: a file that is there but cannot be read now (locked by a virus scanner, say)
/// is an error, so that it is not overwritten with a fresh pair.
pub fn read(path: &Path, hyper: Hyper) -> Result<Personal> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(parse(&bytes).unwrap_or_else(|e| {
            eprintln!("{} 用不了，个人修正从头学: {e}", path.display());
            Personal::new(hyper)
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Personal::new(hyper)),
        Err(e) => Err(e.into()),
    }
}

/// Written whole beside and swapped in, so a crash never leaves half a file.
pub fn save(p: &Personal, path: &Path) -> Result<()> {
    // Preserve the previous mixed file on the first write after the rules change.
    if let Ok(bytes) = std::fs::read(path) {
        if serde_json::from_slice::<serde_json::Value>(&bytes).ok().is_some_and(|v| v["learned"].as_str().is_some_and(|s| s.starts_with("3/"))) {
            let backup = path.with_extension("json.before-split");
            if crate::own::absent(&backup) {
                crate::cache::replace(&backup, bytes)?;
            }
        }
    }
    let mut v = serde_json::to_value(p)?;
    v["learned"] = stamp().into();
    crate::cache::replace(path, serde_json::to_vec(&v)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use radar_model_sys::{call, op, StepIn};

    fn hyper() -> Hyper {
        crate::plan_a::Mode::NoApi.hyper()
    }

    #[test]
    fn hidden_split_keeps_the_previous_mixed_adapter_but_never_uses_it() {
        let dir = std::env::temp_dir().join(format!("potato-personal-split-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (open, hidden) = (for_source(&dir, 7, false), for_source(&dir, 7, true));
        let old = serde_json::to_vec(&serde_json::json!({"learned":format!("3/{}",radar_model_sys::LIB_ID),"pre":{"n_battles":52}})).unwrap();
        std::fs::write(&open, &old).unwrap();
        let h = hyper();
        assert_eq!(load(&open, h).pre.n_battles, 0);
        let mut me = Personal::new(h);
        me.pre.n_battles = 2;
        save(&me, &hidden).unwrap();
        me.pre.n_battles = 1;
        save(&me, &open).unwrap();
        assert_eq!(std::fs::read(open.with_extension("json.before-split")).unwrap(), old);
        assert_eq!((load(&open, h).pre.n_battles, load(&hidden, h).pre.n_battles), (1, 2));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_learned_under_older_rules_starts_afresh() {
        let path = std::env::temp_dir().join(format!("potato-radar-personal-rules-{}.json", std::process::id()));
        let mut me = Personal::new(hyper());
        (me.pre.n_battles, me.pre.s0) = (3, 0.5);
        save(&me, &path).unwrap();
        assert_eq!(read(&path, hyper()).unwrap(), me);
        // as a version before 2026-12-16 wrote it: the same numbers without `learned`
        std::fs::write(&path, serde_json::to_vec(&me).unwrap()).unwrap();
        assert_eq!(read(&path, hyper()).unwrap(), Personal::new(hyper()));
        // as another build of the module, or the rules of 2026-12-16, left it
        for learned in [serde_json::json!(2), serde_json::json!(format!("{RULES}/0000000000000000"))] {
            let mut v = serde_json::to_value(&me).unwrap();
            v["learned"] = learned;
            std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
            assert_eq!(read(&path, hyper()).unwrap(), Personal::new(hyper()));
        }
        std::fs::remove_file(&path).unwrap();
    }

    fn after(n: usize, z: f64) -> Adapter {
        (0..n).fold(Adapter::new(hyper()), |a, i| {
            let one = StepIn { adapter: a, z, won: i % 3 > 0, cls: "ca".into(), in_div: false, worth: None, id: format!("battle-{i}") };
            call::<_, (bool, Adapter)>(op::STEP, &one).expect("the library takes a battle").1
        })
    }

    #[test]
    fn a_correction_learned_from_a_model_that_knew_nobody_is_not_used() {
        if radar_model_sys::is_stub() { return; }
        // a great many battles, every one called even
        let blinded = after(400, 0.0);
        assert!(blind(&blinded));
        // forecasts that told the battles apart, and too few battles to say anything
        assert!(!blind(&after(400, 2.0)) && !blind(&after(1, 0.0)) && !blind(&Adapter::new(hyper())));
        let path = std::env::temp_dir().join(format!("potato-radar-personal-blind-{}.json", std::process::id()));
        let mut me = Personal::new(blinded.hyper);
        me.pre = blinded;
        save(&me, &path).unwrap();
        // the learner goes on with it (later battles thin the blind ones out), the estimates leave it out
        assert_eq!(read(&path, me.pre.hyper).unwrap(), me);
        assert_eq!(load(&path, me.pre.hyper), Personal::new(me.pre.hyper));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn account_of_requires_canonical_positive_decimal() {
        assert_eq!(account_of("personal-2900000001.json"), Some(2900000001));
        assert_eq!(account_of("personal-1.json"), Some(1));
        assert_eq!(account_of("personal-18446744073709551615.json"), Some(u64::MAX));
        for bad in [
            "personal-+123.json",
            "personal--1.json",
            "personal-000123.json",
            "personal-0.json",
            "personal-.json",
            "personal-18446744073709551616.json",
            "personal-123456789012345678901.json",
            "personal-2900000001.json.tmp",
            "personal-x.json",
        ] {
            assert_eq!(account_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn save_does_not_use_fixed_tmp_name() {
        let dir = std::env::temp_dir().join(format!("potato-radar-personal-tmp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("personal-1.json");
        std::fs::create_dir(dir.join("personal-1.json.tmp")).unwrap();
        let mut me = Personal::new(hyper());
        me.pre.n_battles = 3;
        save(&me, &path).unwrap();
        assert_eq!(read(&path, hyper()).unwrap(), me);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
