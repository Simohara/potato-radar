//! One roster player's ordinary ship and career stats, in one line for chat.
use crate::battle::{Player, wan};
use crate::lang::{fmt, t};
use windows::Win32::Foundation::{E_FAIL, GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::{Error, Result};

fn win_rate(rate: Option<f64>) -> String {
    let Some(n) = rate.filter(|n| (0.0..=100.0).contains(n)) else {
        return t("暂无数据").into_owned();
    };
    let pct = format!("{n:.1}");
    format!("{}%", pct.trim_end_matches(".0"))
}

pub(super) fn summary(p: &Player, local_ships: bool) -> String {
    // Column order changes during battle. In ranked, the second row is a league, not the account.
    let valid = |n: f64| p.status == "ready" && n >= 0.0 && n.fract() == 0.0;
    let overall = p.overall.as_ref().filter(|o| valid(o.battles));
    // Keep a ship-only result, but don't report more battles on one ship than on the whole account.
    let stats = p
        .ship_stats
        .as_ref()
        .filter(|s| valid(s.battles) && overall.is_none_or(|o| s.battles <= o.battles));
    let ship = match stats {
        Some(s) => {
            let wr = win_rate(s.win_rate.filter(|_| s.battles > 0.0));
            let damage = s
                .avg_damage
                .filter(|d| s.battles > 0.0 && d.is_finite() && *d >= 0.0)
                .map_or_else(|| t("暂无数据").into_owned(), |d| wan(Some(d)));
            fmt(
                "{}场 胜率{} 场均{}",
                &[&s.battles.to_string(), &wr, &damage],
            )
        }
        None => t("暂无数据").into_owned(),
    };
    let account = match overall {
        Some(o) => fmt(
            "账号{}场 胜率{}",
            &[
                &o.battles.to_string(),
                &win_rate((o.battles > 0.0).then_some(o.win_rate)),
            ],
        ),
        None => t("账号暂无数据").into_owned(),
    };
    format!(
        "{}｜{} {ship}｜{account}",
        p.shown_name(),
        p.ship_name(local_ships)
    )
    .replace(
        |ch: char| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}'),
        " ",
    )
}

/// Prepare the text before opening the clipboard. Windows owns the allocation only after a successful transfer.
pub(super) fn write(text: &str) -> Result<()> {
    let owner = HWND(super::dialog::owner() as _);
    if owner.0.is_null() {
        return Err(E_FAIL.into());
    }
    let data: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the locked block has room for every UTF-16 unit including the terminator. Each successful
    // lock/open is paired with an unlock/close, and failed transfers release our block exactly once.
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(data.as_slice()))?;
        let result = (|| {
            let dst = GlobalLock(mem).cast::<u16>();
            if dst.is_null() {
                return Err(Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
            let _ = GlobalUnlock(mem);
            OpenClipboard(Some(owner))?;
            let transfer = EmptyClipboard()
                .and_then(|()| SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(mem.0))));
            let _ = CloseClipboard();
            transfer.map(|_| ())
        })();
        if result.is_err() {
            let _ = GlobalFree(Some(mem));
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battle::{Model, streamer};
    use crate::lang::{self, Lang};

    fn player() -> Player {
        lang::set(Lang::Zh);
        streamer(&Model::default(), false);
        let mut p = crate::view::tests::fixture().allies.players.remove(0);
        p.name = "玩家A".into();
        p.is_self = false;
        p.ship.id.clear(); // use the supplied name instead of the fixture's entry in the ship tables
        p.ship.name = "大和".into();
        let s = p.ship_stats.as_mut().unwrap();
        (s.battles, s.win_rate, s.avg_damage) = (120.0, Some(55.0), Some(86_000.0));
        let o = p.overall.as_mut().unwrap();
        (o.battles, o.win_rate) = (3500.0, 52.0);
        p
    }

    #[test]
    fn full_and_partial_stats_fit_one_line() {
        let mut p = player();
        assert_eq!(
            summary(&p, false),
            "玩家A｜大和 120场 胜率55% 场均8.6万｜账号3500场 胜率52%"
        );
        p.ship_stats.as_mut().unwrap().win_rate = None;
        p.overall.as_mut().unwrap().win_rate = 52.31;
        assert_eq!(
            summary(&p, false),
            "玩家A｜大和 120场 胜率暂无数据 场均8.6万｜账号3500场 胜率52.3%"
        );
        p.ship_stats = None;
        assert_eq!(
            summary(&p, false),
            "玩家A｜大和 暂无数据｜账号3500场 胜率52.3%"
        );
        p.overall = None;
        assert_eq!(summary(&p, false), "玩家A｜大和 暂无数据｜账号暂无数据");
    }

    #[test]
    fn no_fabricated_numbers_or_old_hidden_stats() {
        let mut p = player();
        p.ship_stats.as_mut().unwrap().battles = 3501.0;
        assert_eq!(
            summary(&p, false),
            "玩家A｜大和 暂无数据｜账号3500场 胜率52%"
        );
        p.ship_stats.as_mut().unwrap().battles = 0.0;
        assert_eq!(
            summary(&p, false),
            "玩家A｜大和 0场 胜率暂无数据 场均暂无数据｜账号3500场 胜率52%"
        );
        p.status = "hidden".into();
        assert_eq!(summary(&p, false), "玩家A｜大和 暂无数据｜账号暂无数据");
    }

    #[test]
    fn ship_only_result_distinguishes_zero_from_invalid_values() {
        let mut p = player();
        p.overall = None;
        let s = p.ship_stats.as_mut().unwrap();
        (s.win_rate, s.avg_damage) = (Some(0.0), Some(0.0));
        assert_eq!(
            summary(&p, false),
            "玩家A｜大和 120场 胜率0% 场均0.0万｜账号暂无数据"
        );
        let s = p.ship_stats.as_mut().unwrap();
        (s.win_rate, s.avg_damage) = (Some(101.0), Some(f64::NAN));
        assert_eq!(
            summary(&p, false),
            "玩家A｜大和 120场 胜率暂无数据 场均暂无数据｜账号暂无数据"
        );
    }

    #[test]
    fn uses_the_streamer_alias_and_localized_labels() {
        let mut p = player();
        p.name = "Secret".into();
        p.ship.name = "大和\nX".into();
        streamer(&Model::default(), true);
        assert_eq!(
            summary(&p, false),
            "Player_???｜大和 X 120场 胜率55% 场均8.6万｜账号3500场 胜率52%"
        );
        lang::set(Lang::En);
        assert_eq!(
            summary(&p, false),
            "Player_???｜大和 X 120 battles, WR 55%, avg dmg 86k｜Account: 3500 battles, WR 52%"
        );
        lang::set(Lang::Ja);
        assert_eq!(
            summary(&p, false),
            "Player_???｜大和 X 120戦 勝率55% 平均ダメージ86k｜アカウント3500戦 勝率52%"
        );
        lang::set(Lang::Tw);
        assert_eq!(
            summary(&p, false),
            "Player_???｜大和 X 120場 勝率55% 場均8.6萬｜帳號3500場 勝率52%"
        );
        streamer(&Model::default(), false);
        lang::set(Lang::Zh);
    }
}
