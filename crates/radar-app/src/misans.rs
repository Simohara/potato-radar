//! "在程序更新后静默下载字体，多加几个后备地址，下载好后自动刷新界面换上，且没下到就用默认的微软雅黑", "如果系统是繁体则下载繁体
//! 字体"). 20 MB is too much for the exe, so the one the language on show wants is fetched into the data folder out of
//! sight; till then, and when no address has it, the system's font draws as before. The figures are the exe's own
use crate::lang::{self, Lang};
use crate::update::{self, Asset, Pace};
use ring::digest;
use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};

/// One font file, every weight in it, version 4.009.
pub struct Font {
    /// The family the file gives itself.
    pub family: &'static str,
    file: Asset<'static>,
    /// The same, deflated, inside Xiaomi's own zip of 114 or 228 MB: that part alone is asked for. It is on their network
    /// in mainland China, so it is tried first; once they put up another zip this part no longer has its hash, and
    /// `PLAIN` still has the file.
    packed: Asset<'static>,
    official: &'static str,
    /// Where it is under each of `PLAIN`.
    at: &'static str,
    /// Where the file has its weights (`weights`).
    fvar: usize,
}
static MAINLAND: Font = Font {
    family: "MiSans VF",
    file: Asset { name: "MiSansVF.ttf", size: 20_093_424, sha256: "0ddef90648998900175cfdca9a6f087a2544c182f130b0ad4f7e94a03a115e79", from: None },
    packed: Asset { name: "MiSansVF.ttf", size: 14_410_630, sha256: "4edeacb9ec0015aa67e4d48376b7615f642655ce8e01e5cdff1fec60ddd1ca91", from: Some(213_458_546) },
    official: "https://hyperos.mi.com/font-download/MiSans.zip",
    at: "Normal/MiSansVF.ttf",
    fvar: 147_832,
};
/// The one above has the Traditional characters too, but writes them and sets the punctuation as the mainland does.
static TAIWAN: Font = Font {
    family: "Misans TC VF",
    file: Asset { name: "MiSansTCVF.ttf", size: 9_921_712, sha256: "4236ee573cdc4fd7ef631e9b884fc112c8c2125824e3a4f3b47dc6c496e7467f", from: None },
    packed: Asset { name: "MiSansTCVF.ttf", size: 7_024_651, sha256: "8356cf1cecd24fc61ca2513dba04b047ac4147630a1a216c058a1e6941efaec4", from: Some(106_981_242) },
    official: "https://hyperos.mi.com/font-download/MiSans_TC.zip",
    at: "TC/MiSansTCVF.ttf",
    fvar: 160_412,
};

macro_rules! github {
    () => {
        "github.com/dsrkafuu/misans/raw/c5657fe0aad88377fbfa785f5ff7c3eae9d88def/raw/"
    };
}
macro_rules! jsdelivr {
    ($node:literal) => {
        concat!("https://", $node, ".jsdelivr.net/gh/dsrkafuu/misans@5.0.0/raw/")
    };
}
/// The files as they are, at one version for good. On 2026-12-31 each answered with both, but for crashmc, which had
/// only the first (its origin was down).
const PLAIN: [&str; 9] = [
    jsdelivr!("fastly"),
    jsdelivr!("testingcf"),
    jsdelivr!("gcore"),
    jsdelivr!("cdn"),
    concat!("https://gh-proxy.org/https://", github!()),
    concat!("https://cdn.gh-proxy.org/https://", github!()),
    concat!("https://cdn.crashmc.com/https://", github!()),
    jsdelivr!("quantil"),
    concat!("https://", github!()),
];

/// MiSans counts its weights lower than others do: Medium is 380 and Bold 630, so that 500 drew nearly as heavy as 600.
/// All of them moved up by this, 500 is its Medium, 600 its Semibold and 700 its Bold.
const HEAVIER: u16 = 120;
/// Where a file with its `fvar` table at `fvar` has its weights, a big-endian u16 each: the axis's least, usual and most,
/// then the ten named ones.
fn weights(fvar: usize) -> impl Iterator<Item = usize> {
    [20, 24, 28].into_iter().chain((0..10).map(|i| 40 + 8 * i)).map(move |at| fvar + at)
}

thread_local! {
    /// The families this thread's windows have (`kit::renderer::add_font_file` is by thread too).
    static HERE: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// The font for the language on show; Japanese keeps the system's, which writes the characters its way.
pub fn wanted() -> Option<&'static Font> {
    match lang::now() {
        Lang::Zh | Lang::En => Some(&MAINLAND),
        Lang::Tw => Some(&TAIWAN),
        Lang::Ja => None,
    }
}
/// The family to name in `Look::face`, once it is there.
pub fn family() -> Option<&'static str> {
    wanted().map(|f| f.family).filter(|f| HERE.with_borrow(|h| h.contains(f)))
}

pub fn dir() -> PathBuf {
    radar_core::data::dir().join("fonts")
}

impl Font {
    /// Has this thread's windows draw with the font in `dir`, if it is there: whether they do. Only its size is looked
    /// at: under its name there is never anything but what `fetch` had checked.
    pub fn load(&self, dir: &Path) -> bool {
        if HERE.with_borrow(|h| h.contains(&self.family)) {
            return true;
        }
        let path = dir.join(self.file.name);
        let whole = radar_core::own::dir(dir) && std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() == self.file.size);
        let got = whole && kit::renderer::add_font_file(&path).is_ok();
        if got {
            HERE.with_borrow_mut(|h| h.push(self.family));
        }
        got
    }

    /// Puts the font into `dir`, from the first address that has it: whether it did. Blocks: for a thread of its own.
    pub fn fetch(&self, dir: &Path) -> bool {
        self.fetch_from(dir, self.official, &PLAIN.map(|p| format!("{p}{}", self.at)), update::PACE)
    }

    fn fetch_from(&self, dir: &Path, official: &str, plain: &[String], pace: Pace) -> bool {
        if radar_core::own::create_plain_dir_all(dir).is_err() || !radar_core::own::dir(dir) {
            return false;
        }
        let Ok(client) = update::client() else { return false };
        let part = dir.join(self.file.name).with_extension("part");
        let get = |urls: &[String], asset: &Asset<'_>| matches!(update::block(update::first_of(&client, urls, asset, &part, pace, &|_| ())), Some(Ok(())));
        let right = |ttf: &Vec<u8>| update::hex(digest::digest(&digest::SHA256, ttf).as_ref()) == self.file.sha256;
        let read = || std::fs::read(&part).ok();
        let unpacked = get(&[official.to_owned()], &self.packed).then(read).flatten().and_then(|z| radar_core::zip::inflate(&z, self.file.size).ok()).filter(right);
        let ttf = unpacked.or_else(|| get(plain, &self.file).then(read).flatten().filter(right));
        let got = ttf.is_some_and(|mut ttf| {
            for at in weights(self.fvar) {
                if let Some([a, b]) = ttf.get_mut(at..at + 2) {
                    [*a, *b] = (u16::from_be_bytes([*a, *b]) + HEAVIER).to_be_bytes();
                }
            }
            // under its name only once it is whole: `load` asks no more
            update::alone(&part).and_then(|mut f| f.write_all(&ttf)).is_ok() && std::fs::rename(&part, dir.join(self.file.name)).is_ok()
        });
        if !got {
            let _ = update::unlink(&part);
        }
        got
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha(bytes: &[u8]) -> String {
        update::hex(digest::digest(&digest::SHA256, bytes).as_ref())
    }

    /// The official part first; when that is gone or changed, the others in turn; nothing is left when none has it.
    #[test]
    fn the_font_comes_from_the_first_address_that_has_the_right_one() {
        let ttf: Vec<u8> = (0..5000u32).map(|i| (i * i / 7) as u8).collect();
        // a zip as Xiaomi's: the part asked for is what the entry deflates to
        let zip = update::tests::zipped(&[("else.txt", b"else"), ("MiSansVF.ttf", &ttf)]);
        let name = zip.windows(12).position(|w| w == b"MiSansVF.ttf").unwrap();
        let from = name + 12;
        let size = u32::from_le_bytes(zip[name - 12..name - 8].try_into().unwrap()) as usize;
        let slice = &zip[from..from + size];
        let kept = |bytes: &[u8]| -> &'static str { Box::leak(sha(bytes).into_boxed_str()) };
        let font = Font {
            file: Asset { name: "MiSansVF.ttf", size: ttf.len() as u64, sha256: kept(&ttf), from: None },
            packed: Asset { name: "MiSansVF.ttf", size: size as u64, sha256: kept(slice), from: Some(from as u64) },
            ..MAINLAND
        };
        let mut bent = ttf.clone();
        bent[9] ^= 1;
        let (at, done) = update::tests::serve(vec![("/zip".into(), zip.clone()), ("/other-zip".into(), vec![7; zip.len()]), ("/bent".into(), bent), ("/good".into(), ttf.clone())]);
        let pace = Pace { answer: 2.0, probe: 1.0, slow: 1.0, stall: 2.0, grace: 1.0 };
        let dir = std::env::temp_dir().join(format!("potato-misans-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let get = |official: &str, plain: &[&str]| {
            done.lock().unwrap().clear();
            let plain: Vec<String> = plain.iter().map(|p| format!("{at}{p}")).collect();
            let got = font.fetch_from(&dir, &format!("{at}{official}"), &plain, pace);
            let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
            let right = std::fs::read(dir.join("MiSansVF.ttf")).is_ok_and(|b| b == ttf);
            let _ = std::fs::remove_file(dir.join("MiSansVF.ttf"));
            (got, right, left, done.lock().unwrap().clone())
        };
        let whole = vec!["MiSansVF.ttf".to_owned()];
        assert_eq!(get("/zip", &["/good"]), (true, true, whole.clone(), vec!["/zip".into()]));
        assert_eq!(get("/other-zip", &["/gone", "/bent", "/good"]), (true, true, whole.clone(), vec!["/other-zip".into(), "/bent".into(), "/good".into()]));
        assert_eq!(get("/gone", &["/good"]), (true, true, whole, vec!["/good".into()]));
        assert_eq!(get("/gone", &["/gone", "/bent"]), (false, false, vec![], vec!["/bent".into()]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What is not the font leaves the windows with the system's.
    #[test]
    fn a_missing_or_short_file_is_not_drawn_with() {
        let dir = std::env::temp_dir().join(format!("potato-misans-load-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for font in [&MAINLAND, &TAIWAN] {
            assert!(!font.load(&dir));
            std::fs::write(dir.join(font.file.name), b"short").unwrap();
            assert!(!font.load(&dir));
            // the right size and not a font
            std::fs::File::create(dir.join(font.file.name)).unwrap().set_len(font.file.size).unwrap();
            assert!(!font.load(&dir));
        }
        assert_eq!(family(), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Each language names the font that writes its way, and only once that very one is there.
    #[test]
    fn each_language_has_its_own_font() {
        let of = |l: Lang| {
            lang::set(l);
            (wanted().map(|f| f.file.name), family())
        };
        assert_eq!(of(Lang::Tw), (Some("MiSansTCVF.ttf"), None));
        HERE.with_borrow_mut(|h| h.push(MAINLAND.family));
        assert_eq!(of(Lang::Zh), (Some("MiSansVF.ttf"), Some("MiSans VF")));
        assert_eq!(of(Lang::En), (Some("MiSansVF.ttf"), Some("MiSans VF")));
        assert_eq!(of(Lang::Tw), (Some("MiSansTCVF.ttf"), None));
        assert_eq!(of(Lang::Ja), (None, None));
        HERE.with_borrow_mut(|h| h.push(TAIWAN.family));
        assert_eq!(of(Lang::Tw), (Some("MiSansTCVF.ttf"), Some("Misans TC VF")));
    }

    /// --nocapture the_real_addresses
    fn each_address(font: &Font) {
        let dir = std::env::temp_dir().join(format!("potato-misans-real-{}-{}", font.fvar, std::process::id()));
        let one = |official: &str, plain: &[String]| {
            let start = std::time::Instant::now();
            let got = font.fetch_from(&dir, official, plain, update::PACE);
            println!("{} {:.1}s {}", if got { "ok  " } else { "FAIL" }, start.elapsed().as_secs_f64(), plain.first().map_or(official, String::as_str));
            let ttf = std::fs::read(dir.join(font.file.name)).unwrap_or_default();
            assert!(!got || weights(font.fvar).map(|at| u16::from_be_bytes([ttf[at], ttf[at + 1]])).eq([270, 450, 820, 270, 320, 370, 425, 450, 500, 570, 640, 750, 820]));
            got && font.load(&dir)
        };
        let got = [one(font.official, &[])].into_iter().chain(PLAIN.iter().map(|p| one("http://127.0.0.1:9", &[format!("{p}{}", font.at)]))).filter(|ok| *ok).count();
        println!("{} {got} of {}", font.family, PLAIN.len() + 1);
        // still mapped by this process: the folder is left to the system
        let _ = std::fs::remove_dir_all(&dir);
        assert!(got > 0);
    }
    #[test]
    #[ignore]
    fn the_real_addresses_hand_over_the_font() {
        each_address(&MAINLAND);
    }
    #[test]
    #[ignore]
    fn the_real_addresses_hand_over_the_traditional_font() {
        each_address(&TAIWAN);
    }
}
