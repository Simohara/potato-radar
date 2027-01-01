//! every text as it draws it: a whole string in `assets/lang.json`, else a sentence with figures in it against the
//! table's templates (`"按分房该赢 {} 局"`), its figures carried over and its words looked up in turn.
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{LazyLock, OnceLock};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Lang {
    #[default]
    Zh,
    En,
    Ja,
    /// Traditional Chinese, in Taiwan's words (for the Bahamut board).
    Tw,
}
impl Lang {
    /// In the order 设置 lists them, each in its own words.
    pub const ALL: [(Lang, &'static str); 4] = [(Lang::Zh, "简体中文"), (Lang::Tw, "繁體中文"), (Lang::En, "English"), (Lang::Ja, "日本語")];
    /// The system's display language: Chinese of Taiwan, Hong Kong and Macao in Traditional, other Chinese in
    /// Simplified, Japanese, and anything else English.
    pub fn system() -> Lang {
        // SAFETY: takes nothing
        let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        match (id & 0x3ff, id >> 10) {
            (0x04, 1 | 3 | 5) => Lang::Tw,
            (0x04, _) => Lang::Zh,
            (0x11, _) => Lang::Ja,
            _ => Lang::En,
        }
    }
    /// The `?lang=` the 界面设置 page takes (radar-cli layout.html `LANG`).
    pub fn code(self) -> &'static str {
        match self {
            Lang::Zh => "zh",
            Lang::Tw => "tw",
            Lang::En => "en",
            Lang::Ja => "ja",
        }
    }
}

const CACHE_MAX_ENTRIES: usize = 2048;
const CACHE_MAX_BYTES: usize = 512 * 1024;

/// Bounded FIFO translation cache: lookups borrow `&str` without allocating.
struct BoundedCache {
    entries: [HashMap<Rc<str>, String>; 3],
    order: VecDeque<(usize, Rc<str>)>,
    bytes: usize,
    max_entries: usize,
    max_bytes: usize,
}
impl Default for BoundedCache {
    fn default() -> Self {
        Self::new(CACHE_MAX_ENTRIES, CACHE_MAX_BYTES)
    }
}
impl BoundedCache {
    fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self { entries: Default::default(), order: VecDeque::new(), bytes: 0, max_entries, max_bytes }
    }
    fn get(&self, lang: Lang, key: &str) -> Option<&str> {
        self.entries[lang as usize - 1].get(key).map(String::as_str)
    }
    fn insert(&mut self, lang: Lang, key: &str, val: &str) {
        let col = lang as usize - 1;
        let added = key.len().saturating_add(val.len());
        if self.max_entries == 0 || added > self.max_bytes {
            return;
        }
        if let Some(old) = self.entries[col].get_mut(key) {
            let old_bytes = key.len().saturating_add(old.len());
            old.clear();
            old.push_str(val);
            self.bytes = self.bytes.saturating_sub(old_bytes).saturating_add(added);
            while self.bytes > self.max_bytes {
                if !self.evict_one() {
                    break;
                }
            }
            return;
        }
        while self.order.len() >= self.max_entries || self.bytes.saturating_add(added) > self.max_bytes {
            if !self.evict_one() {
                break;
            }
        }
        let k: Rc<str> = Rc::from(key);
        self.entries[col].insert(Rc::clone(&k), val.to_string());
        self.order.push_back((col, k));
        self.bytes = self.bytes.saturating_add(added);
    }
    fn evict_one(&mut self) -> bool {
        while let Some((col, old_key)) = self.order.pop_front() {
            if let Some(old_val) = self.entries[col].remove(old_key.as_ref()) {
                self.bytes = self.bytes.saturating_sub(old_key.len().saturating_add(old_val.len()));
                return true;
            }
        }
        false
    }
    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.iter().map(HashMap::len).sum()
    }
}

thread_local! {
    /// Per thread: the window's sets it at every frame (`Pen::new`), a dialog's thread when it starts.
    static NOW: Cell<Lang> = const { Cell::new(Lang::Zh) };
    /// Sentences already worded: the same few are drawn every frame, bounded by entry count and bytes.
    static SEEN: RefCell<BoundedCache> = RefCell::default();
}
#[cfg(test)]
thread_local! {
    /// What an English window still drew in Chinese, as the code wrote it: what lang.json lacks.
    pub(crate) static MISSED: RefCell<std::collections::BTreeSet<String>> = RefCell::default();
}
pub fn set(lang: Lang) {
    NOW.set(lang);
}
pub fn now() -> Lang {
    NOW.get()
}

/// `zh` in the language of this thread.
pub fn t(zh: &str) -> Cow<'_, str> {
    let lang = now();
    if lang == Lang::Zh || !zh.chars().any(han) {
        return Cow::Borrowed(zh);
    }
    if let Some(to) = TABLE.exact.get(zh) {
        return Cow::Borrowed(&to[lang as usize - 1]);
    }
    if let Some(said) = SEEN.with_borrow(|s| s.get(lang, zh).map(str::to_owned)) {
        return Cow::Owned(said);
    }
    let said = TABLE.word(zh, lang, 3).into_owned();
    #[cfg(test)]
    if said.chars().any(han) && lang == Lang::En {
        MISSED.with_borrow_mut(|m| m.insert(zh.to_string()));
    }
    SEEN.with_borrow_mut(|s| s.insert(lang, zh, &said));
    Cow::Owned(said)
}

/// `zh` in the language of this thread, with `args` filled into its template holes verbatim.
pub fn fmt(zh: &str, args: &[&str]) -> String {
    TABLE.fmt(zh, args, now())
}

/// How many characters of `zh` the language of this thread still says in Chinese; kanji are not counted for it.
#[cfg(test)]
pub(crate) fn left(zh: &str) -> usize {
    TABLE.said(zh, now(), 3).1
}

/// Chinese and Japanese script, and their punctuation: what a Chinese text has and an English one has not.
fn han(c: char) -> bool {
    c >= '\u{2e80}'
}

/// New headings and 小本本 copy merged into `TABLE` so `assets/lang.json` stays untouched.
const EXTRA: &[(&str, [&str; 3])] = &[
    ("本地累计胜率", ["Local total WR", "ローカル累計勝率", "本機累計勝率"]),
    ("本地累计 PR", ["Local total PR", "ローカル累計 PR", "本機累計 PR"]),
    ("生涯总胜率", ["Career WR", "通算勝率", "生涯總勝率"]),
    ("生涯总 PR", ["Career PR", "通算 PR", "生涯總 PR"]),
    ("已记录首个数据点", ["First snapshot saved", "初回データ記録済み", "已記錄首個資料點"]),
    ("区间变化", ["Change", "期間内の変化", "區間變化"]),
    ("本地每日胜率", ["Daily WR · Local", "日別勝率（ローカル）", "本機每日勝率"]),
    ("本地每日 PR", ["Daily PR · Local", "日別 PR（ローカル）", "本機每日 PR"]),
    ("周一起算", ["Mon start", "月曜始まり", "週一起算"]),
    ("本地周胜率", ["Weekly WR · Local", "週間勝率（ローカル）", "本機週勝率"]),
    ("本地周 PR", ["Weekly PR · Local", "週間 PR（ローカル）", "本機週 PR"]),
    ("目标线", ["Goal", "目標", "目標線"]),
    ("手动", ["Set", "手入力", "手動"]),
    ("请输入高于起点且不超过 100% 的胜率，最多两位小数", ["Enter a WR above the start, up to 100% (2 decimals).", "開始値を超え100%以下の勝率を入力（小数2桁まで）", "請輸入高於起點且不超過 100% 的勝率，最多兩位小數"]),
    ("请输入高于起点的整数 PR", ["Enter a whole PR above the start.", "開始値を超える整数の PR を入力", "請輸入高於起點的整數 PR"]),
    ("实际胜率与分房波动按对局统计，虚线为目标", ["Actual win rate and matchmaking spread by battle. The dashed line marks your goal.", "実際の勝率とマッチングのばらつきを表示します。破線は目標です。", "實際勝率與分房波動按對局統計，虛線為目標"]),
    ("账号概览", ["Account overview", "アカウント概要", "帳號概覽"]),
    ("每日表现", ["Daily performance", "日別成績", "每日表現"]),
    ("每周表现", ["Weekly performance", "週間成績", "每週表現"]),
    ("柱为本地表现，实线为累计表现，虚线为目标", ["Bars show local results, the solid line shows overall results, and the dashed line marks your goal.", "棒はローカル成績、実線は通算成績、破線は目標です。", "柱狀為本機表現，實線為累計表現，虛線為目標"]),
    ("本地录像", ["Replays", "録画", "本機錄影"]),
    ("账号生涯", ["Career", "通算", "帳號生涯"]),
    ("场均击沉", ["Avg. kills", "平均撃沈", "場均擊沉"]),
    ("场均伤害", ["Avg. damage", "平均ダメージ", "場均傷害"]),
    ("场均经验", ["Avg. XP", "平均経験値", "場均經驗"]),
    ("无账号缓存，仅统计本机随机战", ["No account cache · Local random battles only", "キャッシュなし・ローカルのランダム戦のみ", "無帳號快取，僅統計本機隨機戰"]),
    ("本机随机战", ["Local random battles", "ローカルのランダム戦", "本機隨機戰"]),
    ("随机战缓存距今", ["Random stats age", "ランダム戦の経過時間", "隨機戰快取距今"]),
    ("PR 有基准场次", ["Rated battles", "PR 対象戦数", "PR 有基準場次"]),
    ("近 7 天", ["7 days", "直近7日", "近 7 天"]),
    ("近 14 天", ["14 days", "直近14日", "近 14 天"]),
    ("近 30 天", ["30 days", "直近30日", "近 30 天"]),
    ("近 90 天", ["90 days", "直近90日", "近 90 天"]),
    ("本地近 7 天", ["Local 7d", "直近7日", "本機近 7 天"]),
    ("本地今天", ["Local today", "本日（ローカル）", "本機今天"]),
    ("本地近 14 天", ["Local 14d", "直近14日", "本機近 14 天"]),
    ("本地近 30 天", ["Local 30d", "直近30日", "本機近 30 天"]),
    ("本地近 90 天", ["Local 90d", "直近90日", "本機近 90 天"]),
    ("按近期表现推算未来 100 场，非达成概率", ["Next 100 at recent pace, not a probability", "直近の成績で次の100戦を試算（確率ではありません）", "按近期表現推算未來 100 場，非達成機率"]),
    ("胜率目标（百分点）", ["Win rate (pp)", "勝率目標（pt）", "勝率目標（百分點）"]),
    ("PR 目标", ["PR goal", "PR 目標", "PR 目標"]),
    ("暂无随机战数据", ["No random battles yet", "ランダム戦なし", "暫無隨機戰資料"]),
    ("缺少分船数据或 PR 基准", ["Missing ship stats or PR reference", "艦別データまたはPR基準なし", "缺少分船資料或 PR 基準"]),
    ("已达成", ["Reached", "達成", "已達成"]),
    ("100 场内无法达成", ["Out of reach in 100", "100戦では達成不可", "100 場內無法達成"]),
    ("所选时段不足 10 场", ["Under 10 games", "期間内10戦未満", "所選時段不足 10 場"]),
    ("按近期表现可达", ["On track", "この調子で達成可能", "按近期表現可達"]),
    ("需提高近期表现", ["Above current pace", "成績向上が必要", "需提高近期表現"]),
    ("进度", ["Progress", "進捗", "進度"]),
    ("需胜", ["Wins needed", "必要勝数", "需勝"]),
    ("预计", ["Projected", "予測", "預計"]),
    ("现在查到的战绩，不是开局那时的。", ["Stats as of now, not from when the battle started.", "現在の戦績です。開戦時点のものではありません。", "現在查到的戰績，不是開局那時的。"]),
    ("支援有功", ["Key Support", "支援で貢献", "支援有功"]),
    ("战术贡献突出", ["Tactical contribution", "戦術面での貢献", "戰術貢獻突出"]),
    ("对驱逐侦察伤害 {}", ["Spotting damage against destroyers {}", "駆逐艦への観測ダメージ {}", "對驅逐艦的偵察傷害 {}"]),
    ("对驱逐伤害 {}", ["Damage to destroyers {}", "駆逐艦へのダメージ {}", "對驅逐艦傷害 {}"]),
    ("侦察协助相当于 {}% 舰船血量", ["Spotting damage equivalent to {}% of ship HP", "観測ダメージは艦艇 HP の {}% 相当", "偵察協助相當於 {}% 艦艇血量"]),
    ("占点 {} 分", ["Capture points {}", "占領ポイント {}", "佔領 {} 分"]),
    ("断占 {} 分", ["Defense points {}", "防衛ポイント {}", "防守 {} 分"]),
    ("本局获胜，基础经验队内第 {}。", ["Victory. Ranked #{} on the team by base XP.", "勝利。基本経験値はチーム内 {} 位。", "本場獲勝，基礎經驗隊內第 {}。"]),
    ("本局落败，基础经验队内第 {}。", ["Defeat. Ranked #{} on the team by base XP.", "敗北。基本経験値はチーム内 {} 位。", "本場落敗，基礎經驗隊內第 {}。"]),
    ("隐藏小窗", ["Hide Mini", "簡易を隠す", "隱藏小窗"]),
    ("显示", ["Display", "表示", "顯示"]),
    ("备份与录像", ["Backup & Replays", "バックアップとリプレイ", "備份與錄像"]),
    ("上传与统计", ["Upload & Stats", "送信と統計", "上傳與統計"]),
    ("胜率模型", ["Win Model", "勝率モデル", "勝率模型"]),
    ("更新与反馈", ["Updates & Feedback", "更新と要望", "更新與回報"]),
    ("实验", ["Experimental", "実験機能", "實驗"]),
    ("界面缩放", ["UI Scale", "UI倍率", "介面縮放"]),
    ("快捷键", ["Hotkeys", "ショートカット", "快捷鍵"]),
    ("呼出/收起大窗", ["Show/Hide Main Window", "メイン画面の表示切替", "呼出/收起大窗"]),
    ("切换重点/阵容", ["Switch Focus/Roster", "注目/編成切替", "切換重點/陣容"]),
    ("未绑定", ["Unbound", "未設定", "未綁定"]),
    ("请按键（字母、数字要配 Ctrl 或 Alt）", ["Press key (Ctrl/Alt+letter)", "キー入力（文字は Ctrl/Alt と）","請按鍵（字母、數字要配 Ctrl 或 Alt）"]),
    ("清除", ["Clear", "解除", "清除"]),
    ("快捷键冲突", ["Hotkey conflict", "キー競合", "快捷鍵衝突"]),
    (
        "按 80% 到 200% 整体缩放界面文字与窗口大小，方便高分屏或小屏观看。",
        [
            "Scale the entire UI and window from 80% to 200% for high-DPI or compact screens.",
            "UI全体とウィンドウサイズを80%〜200%で拡大縮小します。",
            "按 80% 到 200% 整體縮放介面文字與視窗大小，方便高分屏或小螢幕觀看。",
        ],
    ),
    ("最近", ["Recent", "最近", "最近"]),
    ("未贴标签", ["Untagged", "タグなし", "未貼標籤"]),
    ("莱服暂不支持主播模式", ["Streamer mode is not supported on Lesta", "Lesta では配信者モード非対応", "萊服暫不支援主播模式"]),
    ("莱服暂不支持导入好友分组", ["Importing friend groups is not supported on Lesta", "Lesta ではフレンドグループの取り込み非対応", "萊服暫不支援匯入好友分組"]),
    ("导入 ApeRadar 名单", ["Import ApeRadar WatchList", "ApeRadar リスト取込", "匯入 ApeRadar 名單"]),
    ("ApeRadar 关注名单 (*.json)", ["ApeRadar WatchList (*.json)", "ApeRadar ウォッチリスト (*.json)", "ApeRadar 關注名單 (*.json)"]),
    ("正面", ["Positive", "好印象", "正面"]),
    ("负面", ["Negative", "要注意", "負面"]),
    ("外挂/脚本", ["Cheater", "チーター", "外掛/腳本"]),
    ("文件里没有可导入的名单", ["No watch list entries found in file", "取り込める項目がありません", "檔案裡沒有可匯入的名單"]),
    (
        "文件格式不对，请选 ApeRadar 的 WatchList.json",
        [
            "Invalid format; pick ApeRadar WatchList.json",
            "形式が不正です。WatchList.json を選んでください",
            "檔案格式不對，請選 ApeRadar 的 WatchList.json",
        ],
    ),
    ("文件没读出来", ["Could not read file", "ファイルを読み込めませんでした", "檔案沒讀出來"]),
    (
        "点一下选 ApeRadar（海猴雷达） 的 WatchList.json 文件（明文直接保存在程序同级目录下），按类别勾选后导入小本本标签（正面、负面、外挂/脚本）。",
        [
            "Pick ApeRadar's WatchList.json file (stored as plain JSON next to ApeRadar.exe) and choose categories to import as notebook tags (Positive, Negative, Cheater).",
            "ApeRadar の WatchList.json（実行ファイルと同階層に平文保存）を選び、区分を選んでメモ帳のタグ（好印象・要注意・チーター）として取り込みます。",
            "點一下選 ApeRadar（海猴雷達） 的 WatchList.json 檔案（明文直接儲存在程式同級目錄下），按類別勾選後匯入小本本標籤（正面、負面、外掛/腳本）。",
        ],
    ),
    ("删掉这组", ["Delete group", "グループ削除", "刪掉這組"]),
    ("从小本本删除", ["Remove from notebook", "メモ帳から削除", "從小本本刪除"]),
    ("删除", ["Delete", "削除", "刪除"]),
    ("删掉标签「{}」", ["Delete tag \"{}\"", "タグ「{}」を削除", "刪掉標籤「{}」"]),
    ("从小本本删除 {}", ["Remove {} from notebook", "{} をメモ帳から削除", "從小本本刪除 {}"]),
    ("小本本没存上", ["Notebook not saved", "メモ帳を保存できませんでした", "小本本沒存上"]),
    ("没导入成：小本本没存上", ["Not imported: notebook not saved", "取り込めませんでした：メモ帳を保存できません", "沒匯入成：小本本沒存上"]),
    (
        "没导出成：小本本有改动没存上，备份会不全",
        [
            "Not exported: notebook changes aren't saved yet, the backup would be incomplete",
            "書き出し中止：メモ帳に未保存の変更があり、バックアップが不完全になります",
            "沒匯出成：小本本有改動沒存上，備份會不全",
        ],
    ),
    (
        "刚才的改动没写进硬盘，小本本会退回硬盘里存着的内容，要的话请再记一次。",
        [
            "Your last change was not written to disk. The notebook goes back to what is saved there; make the change again if you want it.",
            "直前の変更をディスクに書き込めませんでした。メモ帳は保存済みの内容に戻ります。必要ならもう一度入力してください。",
            "剛才的改動沒寫進硬碟，小本本會退回硬碟裡存著的內容，要的話請再記一次。",
        ],
    ),
    (
        "一直存不上，就看看数据目录里的 notes.json 和 notes.lock 是不是只读，或者正被别的程序占着。",
        [
            "If this keeps happening, check whether notes.json and notes.lock in the data folder are read-only or in use by another program.",
            "何度も失敗する場合は、データフォルダーの notes.json と notes.lock が読み取り専用か、他のプログラムで使用中でないか確認してください。",
            "一直存不上，就看看資料目錄裡的 notes.json 和 notes.lock 是不是唯讀，或者正被別的程式占著。",
        ],
    ),
    (
        "{} 人会去掉「{}」标签，其中 {} 人没有别的标签和记录，会从小本本删除。",
        [
            "{} players will lose the \"{}\" tag; {} of them have no other tags or lines and will leave the notebook.",
            "{} 人から「{}」タグを外します。そのうち {} 人は他のタグもメモもないためメモ帳から削除されます。",
            "{} 人會去掉「{}」標籤，其中 {} 人沒有別的標籤和記錄，會從小本本刪除。",
        ],
    ),
    (
        "{} 人会去掉「{}」标签，没人会从小本本删除。",
        [
            "{} players will lose the \"{}\" tag; nobody will leave the notebook.",
            "{} 人から「{}」タグを外します。メモ帳から削除される人はいません。",
            "{} 人會去掉「{}」標籤，沒人會從小本本刪除。",
        ],
    ),
    (
        "会删掉他的全部 {} 个标签和 {} 条记录，把他从小本本删除。",
        [
            "All {} tags and {} lines for this player will be removed from the notebook.",
            "このプレイヤーのタグ {} 件とメモ {} 件をすべてメモ帳から削除します。",
            "會刪掉他的全部 {} 個標籤和 {} 條記錄，把他從小本本刪除。",
        ],
    ),
    (
        "名单",
        ["Players", "一覧", "名單"],
    ),
    (
        "标签",
        ["Tags", "タグ", "標籤"],
    ),
    (
        "按住一行上下拖就能排序。顺序影响：",
        ["Drag a row up or down to sort. The order decides:", "行を上下にドラッグして並べ替え。順番が決めること：", "按住一行上下拖就能排序。順序影響："],
    ),
    (
        "1. 阵容里右键玩家，弹出最上面 5 个标签",
        ["1. Right-clicking a player in the roster offers the top 5 tags", "1. 編成でプレイヤーを右クリックすると上から 5 個のタグが出ます", "1. 陣容裡右鍵玩家，彈出最上面 5 個標籤"],
    ),
    (
        "2. 一个人有几个标签时，阵容的小牌子写最靠上的那个",
        ["2. A player with several tags shows the highest one on the roster badge", "2. タグが複数あるプレイヤーは、編成の札に一番上のタグが出ます", "2. 一個人有幾個標籤時，陣容的小牌子寫最靠上的那個"],
    ),
    (
        "3. 点开玩家后的标签、名单里的分组，都照这个顺序排",
        ["3. Tags on an opened player and groups under Players follow this order", "3. プレイヤーを開いたときのタグと、一覧のグループもこの順です", "3. 點開玩家後的標籤、名單裡的分組，都照這個順序排"],
    ),
    (
        "只管显示，不影响评分和胜率。",
        ["Display only: ratings and win chances are not affected.", "表示だけで、評価や勝率には影響しません。", "只管顯示，不影響評分和勝率。"],
    ),
    (
        "右键菜单里有这几个",
        ["In the right-click menu", "右クリックメニューに出るタグ", "右鍵選單裡有這幾個"],
    ),
    (
        "这些点开玩家后才能贴",
        ["Only on an opened player", "プレイヤーを開いたときだけ付けられるタグ", "這些點開玩家後才能貼"],
    ),
    (
        "＋新标签",
        ["+ New tag", "＋新しいタグ", "＋新標籤"],
    ),
    (
        "没有人贴着「{}」。",
        ["Nobody has the \"{}\" tag.", "「{}」タグが付いた人はいません。", "沒有人貼著「{}」。"],
    ),
    (
        "以后贴标签时不再列出它，想要就再新建一个同名的。",
        ["It will no longer be offered; make a tag of the same name to bring it back.", "今後は候補に出ません。同じ名前で作り直すと戻ります。", "以後貼標籤時不再列出它，想要就再新建一個同名的。"],
    ),
    (
        "删了没法撤销，只能从之前「导出数据」的备份里恢复。",
        [
            "This cannot be undone, except by restoring from a backup made with Export Data.",
            "取り消せません。「データ書出」のバックアップからのみ復元できます。",
            "刪了沒法撤銷，只能從之前「匯出資料」的備份裡恢復。",
        ],
    ),
    ("帮助和反馈", ["Help & Feedback", "ヘルプとご意見", "說明與回饋"]),
    ("帮助/赞赏", ["Help/Tip", "ヘルプ/支援", "說明/贊賞"]),
    ("赞赏", ["Tip", "支援", "贊賞"]),
    ("支持海猴通鉴", ["Support Potato Radar", "海猿図鑑を支援", "支持海猴通鑑"]),
    ("免费 · 无广告 · 永无付费墙", ["Free · Ad-free · No paywalls", "無料・広告なし・課金要素なし", "免費 · 無廣告 · 永無付費牆"]),
    (
        "海猴通鉴最初只是我业余时间写给自己打随机战用的小工具。它一直免费、无广告，以后也不会设任何付费门槛，所有功能大家放心使用。",
        [
            "Potato Radar started as a little side tool I wrote for my own Random Battles. It has always been free and ad-free, and no feature will ever be paywalled — feel free to use everything.",
            "海猿図鑑は元々自分のランダム戦用に趣味で作った小さなツールです。ずっと無料・広告なしで、今後も有料機能を設けることはありません。全機能を気兼ねなくお使いください。",
            "海猴通鑑最初只是我業餘時間寫給自己打隨機戰用的小工具。它一直免費、無廣告，以後也不會設任何付費門檻，所有功能大家放心使用。",
        ],
    ),
    (
        "不过缓存服务器和 AI 订阅每月都有固定开销。如果它曾帮你避过坑、看过局，方便的话可以请我喝杯咖啡，顺便给服务器续口命。赞赏全凭自愿，玩得开心最重要，祝各位舰长把把顺风！",
        [
            "The cache server and AI subscriptions still bring fixed monthly costs. If it has ever helped you dodge a trap or read a match, feel free to buy me a coffee to help keep the server alive. Tipping is completely optional — having fun comes first. Fair seas, Captains!",
            "ただ、キャッシュサーバーと AI のサブスクには毎月固定の維持費がかかります。地雷回避や戦況把握のお役に立てていれば、サーバー維持のためコーヒー一杯おごっていただけると嬉しいです。支援は完全に任意です。楽しむのが一番、艦長の皆さんに良き戦果を！",
            "不過快取伺服器與 AI 訂閱每月都有固定開銷。如果它曾幫你避過坑、看過局，方便的話可以請我喝杯咖啡，順便給伺服器續口命。贊賞全憑自願，玩得開心最重要，祝各位艦長把把順風！",
        ],
    ),
    ("微信赞赏", ["WeChat Tip", "WeChat 支援", "微信贊賞"]),
    ("微信扫一扫，金额随意", ["Scan with WeChat · any amount", "WeChat でスキャン（金額自由）", "微信掃一掃，金額隨意"]),
    ("爱发电", ["Afdian", "Afdian（愛発電）", "愛發電"]),
    (
        "支持微信 / 支付宝 · 单次或按月",
        [
            "WeChat / Alipay · one-time or monthly",
            "WeChat・Alipay 対応・単発／月額",
            "支援微信 / 支付寶 · 單次或按月",
        ],
    ),
    ("前往爱发电 ›", ["Open Afdian ›", "Afdian を開く ›", "前往愛發電 ›"]),
    (
        "在浏览器打开作者的爱发电主页",
        [
            "Open the author's Afdian page in your browser",
            "ブラウザで作者の Afdian ページを開きます",
            "在瀏覽器開啟作者的愛發電主頁",
        ],
    ),
    (
        "支持国际卡 / Apple Pay / Google Pay",
        [
            "Cards / Apple Pay / Google Pay",
            "クレカ・Apple Pay・Google Pay 対応",
            "支援國際卡 / Apple Pay / Google Pay",
        ],
    ),
    (
        "在浏览器打开作者的 Buy Me a Coffee 主页",
        [
            "Open the author's Buy Me a Coffee page in your browser",
            "ブラウザで作者の Buy Me a Coffee ページを開きます",
            "在瀏覽器開啟作者的 Buy Me a Coffee 主頁",
        ],
    ),
    ("反馈 ›", ["Feedback ›", "ご意見 ›", "回饋 ›"]),
    ("收起反馈", ["Close feedback", "閉じる", "收起回饋"]),
    (
        "输入建议、吐槽或遇到的问题（最多 500 字，Ctrl+Enter 发送）",
        [
            "Share a feature idea, feedback, or bug (up to 500 chars, Ctrl+Enter to send)",
            "ご要望・ご意見・不具合を入力（最大 500 文字、Ctrl+Enter で送信）",
            "輸入建議、想法或遇到的問題（最多 500 字，Ctrl+Enter 發送）",
        ],
    ),
    (
        "会附上：程序日志、设置、版本和系统信息、游戏账号名和区服",
        [
            "Attached: app log, settings, version & OS info, player name & region",
            "添付：ログ、設定、バージョンとOS情報、プレイヤー名とサーバー",
            "會附上：程式日誌、設定、版本與系統資訊、遊戲帳號名與伺服器",
        ],
    ),
    ("今天还能发 {} 条", ["{} left today", "本日あと {} 件", "今天還能發 {} 則"]),
    ("发送", ["Send", "送信", "發送"]),
    ("正在发送…", ["Sending…", "送信中…", "正在發送…"]),
    ("已发送，编号 {}", ["Sent, ID {}", "送信済み、ID {}", "已發送，編號 {}"]),
    (
        "今天已经发了 3 条，明天再来",
        [
            "3 sent today — try again tomorrow",
            "本日は 3 件送信済みです。明日またお試しください",
            "今天已經發了 3 則，明天再來",
        ],
    ),
    (
        "没发出去：{}，文字已保留，稍后再试",
        [
            "Not sent: {} — text kept, try again later",
            "送信できませんでした：{}（入力内容は保持しています）",
            "沒發出去：{}，文字已保留，稍後再試",
        ],
    ),
    ("后台没有回应", ["no response from local service", "ローカルサービスが応答しません", "後台沒有回應"]),
    ("连不上服务器", ["cannot reach server", "サーバーに接続できません", "連不上伺服器"]),
    ("服务器暂不可用 ({})", ["server unavailable ({})", "サーバー一時利用不可 ({})", "伺服器暫時無法使用 ({})"]),
    ("无法加密反馈", ["cannot seal feedback", "暗号化できません", "無法加密回饋"]),
    ("内容超出限制", ["content exceeds limit", "サイズ上限を超えています", "內容超出限制"]),
    ("内容不能为空", ["message is empty", "内容が空です", "內容不能為空"]),
    ("字数不能超过 500 字", ["over 500 chars", "500 文字以内にしてください", "字數不能超過 500 字"]),
    ("行数不能超过 30 行", ["over 30 lines", "30 行以内にしてください", "行數不能超過 30 行"]),
    ("请 {} 秒后再试", ["wait {} s", "{} 秒後にお試しください", "請 {} 秒後再試"]),
    ("输入超 500 字或 30 行", ["over 500 chars or 30 lines", "500 文字または 30 行を超えています", "輸入超過 500 字或 30 行"]),
    ("内容序列化失败", ["failed to encode message", "内容のエンコードに失敗しました", "內容序列化失敗"]),
    ("内容超出大小限制", ["message exceeds size limit", "内容がサイズ上限を超えています", "內容超出大小限制"]),
    ("日志打包失败", ["failed to pack logs", "ログの圧縮に失敗しました", "日誌打包失敗"]),
    ("配置打包失败", ["failed to pack settings", "設定の圧縮に失敗しました", "設定打包失敗"]),
    ("日志超出大小限制", ["logs exceed size limit", "ログがサイズ上限を超えています", "日誌超出大小限制"]),
    ("请求格式不对", ["invalid request", "リクエスト形式が不正です", "請求格式不對"]),
    (
        "点击写意见或报 bug：会自动附上程序日志、设置、版本和系统信息、当前账号和区服，加密后发给作者。每天最多 3 条。",
        [
            "Send feedback or report a bug: attaches app log, settings, version/OS, and current account/region, encrypted for the author. Up to 3 per day.",
            "ご意見や不具合を送信します：ログ、設定、バージョン/OS、現在のアカウントとサーバーを暗号化して作者へ送ります（1日3件まで）。",
            "點擊寫意見或回報 bug：會自動附上程式日誌、設定、版本與系統資訊、目前帳號與伺服器，加密後發給作者。每天最多 3 則。",
        ],
    ),
    (
        "请先在「对局数据上传」弹窗点确定，再发送反馈。",
        [
            "Please confirm the upload notice dialog before sending feedback.",
            "フィードバックを送る前に、まずデータ送信の確認ウィンドウで「OK」を押してください。",
            "請先在「對局資料上傳」視窗點確定，再發送回饋。",
        ],
    ),
    ("海猴通鉴 v{} 已准备就绪", ["Potato Radar v{} is ready", "海猿図鑑 v{} の準備ができました", "海猴通鑑 v{} 已準備就緒"]),
    ("海猴通鉴 v{} 的更新内容", ["What's new in Potato Radar v{}", "海猿図鑑 v{} の更新内容", "海猴通鑑 v{} 的更新內容"]),
    ("{} 发布", ["Released {}", "{} 公開", "{} 發布"]),
    ("当前版本", ["Current", "現在のバージョン", "目前版本"]),
    ("新版本", ["New", "新バージョン", "新版本"]),
    ("更新日志", ["Release notes", "更新履歴", "更新日誌"]),
    ("更新日志 ›", ["Release notes ›", "更新履歴 ›", "更新日誌 ›"]),
    ("更新前", ["Before", "更新前", "更新前"]),
    ("旧版", ["Older", "旧版", "舊版"]),
    ("下载 {} MB", ["{} MB download", "ダウンロード {} MB", "下載 {} MB"]),
    ("发布签名有效", ["Release signature valid", "リリース署名は有効", "發布簽章有效"]),
    ("优先 GitHub", ["GitHub first", "GitHub を優先", "優先 GitHub"]),
    ("优先加速站", ["Mirror first", "ミラーを優先", "優先加速站"]),
    ("展开所有", ["Expand all", "すべて展開", "展開所有"]),
    ("折叠所有", ["Collapse all", "すべて折りたたむ", "摺疊所有"]),
    ("{} 项更改", ["{} changes", "{} 件の変更", "{} 項更改"]),
    ("在 GitHub 上查看", ["View on GitHub", "GitHub で見る", "在 GitHub 上查看"]),
    ("重启并更新", ["Restart and update", "再起動して更新", "重新啟動並更新"]),
    ("稍后", ["Later", "後で", "稍後"]),
    ("新功能", ["New", "新機能", "新功能"]),
    ("改进", ["Improved", "改善", "改進"]),
    ("修复", ["Fixed", "修正", "修復"]),
    ("注意", ["Note", "注意", "注意"]),
    // 重点 of a finished battle; the pennants are Chinese only (`flags.rs`)
    ("胜方 MVP", ["Winners' MVP", "勝利側 MVP", "勝方 MVP"]),
    ("败方 MVP", ["Losers' MVP", "敗北側 MVP", "敗方 MVP"]),
    ("我方 MVP", ["Our MVP", "味方 MVP", "我方 MVP"]),
    ("敌方 MVP", ["Enemy MVP", "敵側 MVP", "敵方 MVP"]),
    ("等结算", ["Awaiting results", "結果待ち", "等結算"]),
    ("沉 {} 条", ["{} sunk", "{} 隻撃沈", "擊沉 {} 艘"]),
    ("赛前胜率贡献第 {}", ["Pre-battle WR Impact #{}", "開戦前の勝率貢献 {}位", "賽前勝率貢獻第 {}"]),
    ("发挥是平时的 {}倍", ["{}x own usual", "普段の {}倍", "發揮是平時的 {}倍"]),
    ("发挥是普通玩家的 {}倍", ["{}x an average player", "平均プレイヤーの {}倍", "發揮是普通玩家的 {}倍"]),
    ("队内经验第 {} / {}", ["Team XP #{} / {}", "チームEXP {} / {}位", "隊內經驗第 {} / {}"]),
    (
        "看不到战绩，不知道平时打多少，发挥是跟开同一条船的普通玩家比。",
        [
            "No stats to go by, so the multiple is against an average player in the same ship.",
            "戦績が見られないため、倍率は同じ艦の平均的なプレイヤーと比べたものです。",
            "看不到戰績，不知道平時打多少，發揮是跟開同一條船的普通玩家比。",
        ],
    ),
    ("命中", ["Hit Rate", "命中", "命中"]),
    ("侦察", ["Spotting", "偵察", "偵察"]),
    ("本机不足 3 场", ["<3 battles on this PC", "このPCに3戦未満", "本機不足 3 場"]),
    ("第二名", ["Runner-up", "2位", "第二名"]),
    (
        "这局和你开这条船平时的平均比。竖线是平时，条过了竖线就是比平时高，条满是平时的2倍。写着「本机不足 3 场」的，是这局之前本机记下的这条船的随机战不到3场，算不出平时；可到设置页「导入录像」补齐，录像已删的补不回来。",
        [
            "This battle against your usual average in this ship. The upright mark is your average; a full bar is twice that. \"<3 battles on this PC\" means too few random battles in this ship were on record here before this one to average; Import Replays in Settings adds those whose replay files still exist.",
            "この艦での普段の平均との比較です。縦線が普段の値で、バーが線を越えれば普段より上、満タンで普段の2倍です。「このPCに3戦未満」は、この戦闘より前にこのPCに記録されたこの艦のランダム戦が3戦に満たず、普段の値を出せないという意味です。設定の「リプレイ取込」で補えますが、削除済みのリプレイは戻せません。",
            "這局和你開這艘船平時的平均比。直線是平時，條過了直線就是比平時高，條滿是平時的2倍。寫著「本機不足 3 場」的，是這局之前本機記下的這艘船的隨機戰不到3場，算不出平時；可到設定頁「匯入重播」補齊，重播已刪的補不回來。",
        ],
    ),
    ("全部账号", ["All accounts", "全アカウント", "全部帳號"]),
    // Matchmaking tier spread: badges, MVP, room labels, verdicts, reasons, daily cross-roast
    ("拉", ["-3", "-3", "拉"]),
    ("壮", ["-2", "-2", "壯"]),
    ("班", ["Top", "優", "班"]),
    ("班长", ["Top Tier", "トップ", "班長"]),
    ("分房等级", ["MM Tier", "マッチ帯", "分房等級"]),
    ("胜方 · 越级 MVP", ["Winners' Underdog MVP", "勝利側 · 格上MVP", "勝方 · 越級 MVP"]),
    ("败方 · 越级 MVP", ["Losers' Underdog MVP", "敗北側 · 格上MVP", "敗方 · 越級 MVP"]),
    ("我方 · 越级 MVP", ["Our Underdog MVP", "味方 · 格上MVP", "我方 · 越級 MVP"]),
    ("敌方 · 越级 MVP", ["Enemy Underdog MVP", "敵側 · 格上MVP", "敵方 · 越級 MVP"]),
    ("以下克上", ["Giant Killer", "格上食い", "以下克上"]),
    ("越级吃肉", ["Uptier Feast", "格上狩り", "越級吃肉"]),
    ("班长炸鱼", ["Top Bully", "トップ無双", "班長炸魚"]),
    ("壮丁尽力", ["Uptier Grit", "格下奮闘", "壯丁盡力"]),
    ("白当班长", ["Wasted Top", "トップ失格", "白當班長"]),
    ("壮丁坐牢", ["Uptier Grind", "格下苦行", "壯丁坐牢"]),
    ("全 {} 房", ["All-T{} room", "全{}戦", "全 {} 房"]),
    ("{}–{} 房", ["T{}–{} room", "{}–{}戦", "{}–{} 房"]),
    ("拉壮丁", ["Pulled +3", "格上+3", "拉壯丁"]),
    ("大壮丁", ["Big Bottom", "大格下", "大壯丁"]),
    ("小壮丁", ["Bottom Tier", "小格下", "小壯丁"]),
    ("大班长", ["Big Top", "大トップ", "大班長"]),
    ("小班长", ["Top Tier", "小トップ", "小班長"]),
    ("大班长局", ["Big top-tier room", "大トップ戦", "大班長局"]),
    ("{} 级进 {} 级房", ["T{} in T{} room", "{}で{}戦", "{} 級進 {} 級房"]),
    ("{} 级进超战房", ["T{} in supership room", "{}で超艦艇戦", "{} 級進超級艦艇房"]),
    ("{}–超战房", ["T{}–supership room", "{}–超艦艇戦", "{}–超級艦艇房"]),
    ("全超战房", ["All-supership room", "全超艦艇戦", "全超級艦艇房"]),
    ("壮丁房", ["Bottom-tier room", "格下戦", "壯丁房"]),
    // reasons with the room in them, each sentence whole: put together from clauses they read as scraps, and one
    // clause without its line stays in Chinese
    ("赢了，{}，伤害打到同船平均 {} 倍、裸经验全队第一，硬生生以下克上。", ["Won ({}) with {}× ship average damage and the team's top Base XP — true giant killer.", "勝利（{}）。同艦平均の {} 倍のダメージに基本EXPもチーム1位、見事な格上食い。", "贏了，{}，傷害打到同船平均 {} 倍、基本經驗全隊第一，硬生生以下克上。"]),
    ("赢了，{}，伤害同船平均 {} 倍，队内经验打到第 {rank}。", ["Won ({}) with {}× ship average damage, #{rank} on team XP.", "勝利（{}）。与ダメは同艦平均の {} 倍、味方内EXP {rank}位。", "贏了，{}，傷害同船平均 {} 倍，隊內經驗打到第 {rank}。"]),
    ("赢了，{}，伤害打到同船平均 {} 倍。", ["Won ({}), dealing {}× ship average damage.", "勝利（{}）。同艦平均の {} 倍のダメージ。", "贏了，{}，傷害打到同船平均 {} 倍。"]),
    ("赢了，{}，带走 {} 条船。", ["Won ({}) with {} kills.", "勝利（{}）。{} 隻撃沈。", "贏了，{}，擊沉 {} 艘船。"]),
    ("赢了，{}，伤害打到同船平均 {} 倍，带走 {} 条船。", ["Won ({}) with {}× ship average damage and {} kills.", "勝利（{}）。同艦平均の {} 倍のダメージで {} 隻撃沈。", "贏了，{}，傷害打到同船平均 {} 倍，擊沉 {} 艘船。"]),
    ("输了，{}，伤害打到同船平均 {} 倍，经验排第 {rank} 尽力了。", ["Lost ({}) despite {}× ship average damage and #{rank} on team XP — tried hard.", "敗北（{}）。同艦平均の {} 倍のダメージ、EXP {rank}位で十分健闘した。", "輸了，{}，傷害打到同船平均 {} 倍，經驗排第 {rank} 盡力了。"]),
    ("输了，{}，才 {life} 就白给了，拿着班长船先回港。", ["Lost ({}), sunk at {life} — first back to port in a top-tier ship.", "敗北（{}）。わずか {life} で沈没、トップ艦で真っ先に帰港。", "輸了，{}，才 {life} 就送頭，拿著班長船先回港。"]),
    ("输了，{}，伤害才同船平均 {} 倍，白当班长了。", ["Lost ({}) with only {}× ship average damage — wasted top tier.", "敗北（{}）。与ダメは同艦平均の {} 倍止まり、トップ艦を活かせず。", "輸了，{}，傷害才同船平均 {} 倍，白當班長了。"]),
    ("输了，{}，这局白当班长还背了锅。", ["Lost ({}), tagged Thrower despite sailing top tier.", "敗北（{}）。トップ艦を活かせず戦犯判定。", "輸了，{}，這局白當班長還背了鍋。"]),
    ("输了，{room_txt}，{life} 遭 {} 船集火，潜在 {} 后早沉，不算背锅。", ["Lost ({room_txt}), sunk early at {life}, focused by {} ships after {} potential damage — not to blame.", "敗北（{room_txt}）。{life} に {} 隻の集中砲火、潜在 {} を受けて早期沈没、戦犯免除。", "輸了，{room_txt}，{life} 遭 {} 船集火，潛在 {} 後早沉，不算背鍋。"]),
    ("输了，{room_txt}，{life} 遭 {} 船集火早沉，不算背锅。", ["Lost ({room_txt}), sunk early at {life}, focused by {} ships — not to blame.", "敗北（{room_txt}）。{life} に {} 隻の集中砲火で早期沈没、戦犯免除。", "輸了，{room_txt}，{life} 遭 {} 船集火早沉，不算背鍋。"]),
    ("输了，{room_txt}，{life} 抗压潜在 {} 后早沉，不算背锅。", ["Lost ({room_txt}), sunk early at {life} after {} potential damage — not to blame.", "敗北（{room_txt}）。{life} に潜在 {} を受けて早期沈没、戦犯免除。", "輸了，{room_txt}，{life} 抗壓潛在 {} 後早沉，不算背鍋。"]),
    ("输了，{room_txt}，分房优劣 {}，双重坐牢。", ["Lost ({room_txt}) with {} MM Balance — double grind.", "敗北（{room_txt}）。マッチ運 {} との二重苦。", "輸了，{room_txt}，分房優劣 {}，雙重坐牢。"]),
    ("输了，{room_txt}，{life} 被高级船送走，小船难扛。", ["Lost ({room_txt}), sunk at {life} by higher tiers — rough as bottom tier.", "敗北（{room_txt}）。{life} に格上艦に撃沈され、格下では耐えきれず。", "輸了，{room_txt}，{life} 被高級船送走，小船難扛。"]),
    ("输了，{room_txt}，队内经验排第 {rank}（倒数 {bottom_n} 名）。", ["Lost ({room_txt}), finishing #{rank} on team XP (bottom {bottom_n}).", "敗北（{room_txt}）。味方内EXP {rank}位（下位{bottom_n}名）。", "輸了，{room_txt}，隊內經驗排第 {rank}（倒數 {bottom_n} 名）。"]),
    ("输了，{room_txt}，伤害才打到同船平均 {} 倍。", ["Lost ({room_txt}) with only {}× ship average damage.", "敗北（{room_txt}）。与ダメが同艦平均の {} 倍止まり。", "輸了，{room_txt}，傷害才打到同船平均 {} 倍。"]),
    ("输了，{room_txt}，小船纯坐牢。", ["Lost ({room_txt}) — a rough bottom-tier grind.", "敗北（{room_txt}）。格下で苦戦。", "輸了，{room_txt}，小船純坐牢。"]),
    ("（班长打低级船吃经验惩罚，裸经验会偏低）", ["(top-tier XP penalty lowers Base XP)", "（格下への与ダメはEXP補正で低めに出ます）", "（班長打低級船吃經驗懲罰，裸經驗會偏低）"]),
    ("顺风 {} 局全赢", ["{} favored (all won)", "順風 {} 戦全勝", "順風 {} 場全贏"]),
    ("顺风 {} 局全输", ["{} favored (all lost)", "順風 {} 戦全敗", "順風 {} 場全輸"]),
    ("顺风 {} 局赢了", ["{} favored (won)", "順風 {} 戦は勝ち", "順風 {} 場贏了"]),
    ("顺风 {} 局输了", ["{} favored (lost)", "順風 {} 戦は負け", "順風 {} 場輸了"]),
    ("顺风 {} 局赢 {} 局", ["{} favored ({} won)", "順風 {} 戦 {} 勝", "順風 {} 場贏 {} 場"]),
    ("逆风 {} 局全赢", ["{} uphill (all won)", "逆風 {} 戦全勝", "逆風 {} 場全贏"]),
    ("逆风 {} 局全输", ["{} uphill (all lost)", "逆風 {} 戦全敗", "逆風 {} 場全輸"]),
    ("逆风 {} 局赢了", ["{} uphill (won)", "逆風 {} 戦は勝ち", "逆風 {} 場贏了"]),
    ("逆风 {} 局输了", ["{} uphill (lost)", "逆風 {} 戦は負け", "逆風 {} 場輸了"]),
    ("逆风 {} 局赢 {} 局", ["{} uphill ({} won)", "逆風 {} 戦 {} 勝", "逆風 {} 場贏 {} 場"]),
    ("{} 局里 {} 局被抓去高级房当壮丁", ["Of {} battles, {} had me bottom tier", "{} 戦中 {} 戦が大格下", "{} 場裡 {} 場被抓去高階房當壯丁"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，全场就我坐小孩那桌", ["Of {} battles, {} had me bottom tier: just me at the kids' table", "{} 戦中 {} 戦が大格下、一人だけお子様席", "{} 場裡 {} 場被抓去高階房當壯丁，全場就我坐小孩那桌"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，像小学生误入高考考场", ["Of {} battles, {} had me bottom tier: a first grader sitting the college entrance exam", "{} 戦中 {} 戦が大格下、大学入試に迷い込んだ小学生の気分", "{} 場裡 {} 場被抓去高階房當壯丁，像小學生誤入學測考場"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，别人开大炮，我拿呲水枪", ["Of {} battles, {} had me bottom tier: they brought cannons, I brought a squirt gun", "{} 戦中 {} 戦が大格下、相手は大砲、こちらは水鉄砲", "{} 場裡 {} 場被抓去高階房當壯丁，別人開大砲，我拿水槍"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，进门先喊了一圈叔叔好", ["Of {} battles, {} had me bottom tier: I said \"good evening, sir\" to everyone on the way in", "{} 戦中 {} 戦が大格下、まずは先輩方への挨拶回りから", "{} 場裡 {} 場被抓去高階房當壯丁，進門先喊了一圈叔叔好"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，说好来凑人数，还真有人打我", ["Of {} battles, {} had me bottom tier: I was only there to fill a seat, and they actually shot me", "{} 戦中 {} 戦が大格下、数合わせのはずが、本当に撃たれた", "{} 場裡 {} 場被抓去高階房當壯丁，說好來湊人數，還真有人打我"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，对面的炮弹都比我个头大", ["Of {} battles, {} had me bottom tier: even their shells are bigger than me", "{} 戦中 {} 戦が大格下、飛んでくる砲弾のほうが自分より大きい", "{} 場裡 {} 場被抓去高階房當壯丁，對面的砲彈都比我個頭大"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，像拿着儿童票进了鬼屋", ["Of {} battles, {} had me bottom tier: a haunted house on a child ticket", "{} 戦中 {} 戦が大格下、子ども料金でお化け屋敷に入った気分", "{} 場裡 {} 場被抓去高階房當壯丁，像拿著兒童票進了鬼屋"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，门卫都认识我了", ["Of {} battles, {} had me bottom tier: the doorman knows me by now", "{} 戦中 {} 戦が大格下、もう守衛さんに顔を覚えられた", "{} 場裡 {} 場被抓去高階房當壯丁，警衛都認識我了"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，就差给我办张月卡", ["Of {} battles, {} had me bottom tier: they might as well sell me a monthly pass", "{} 戦中 {} 戦が大格下、そろそろ定期券を発行してほしい", "{} 場裡 {} 場被抓去高階房當壯丁，就差給我辦張月票"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，食堂阿姨都记得我不吃香菜", ["Of {} battles, {} had me bottom tier: the lunch lady knows I skip the cilantro", "{} 戦中 {} 戦が大格下、食堂のおばちゃんがパクチー抜きを覚えてくれた", "{} 場裡 {} 場被抓去高階房當壯丁，自助餐阿姨都記得我不吃香菜"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，拖鞋和牙刷都放那边了", ["Of {} battles, {} had me bottom tier: my slippers and toothbrush live there now", "{} 戦中 {} 戦が大格下、スリッパと歯ブラシも向こうに置いてある", "{} 場裡 {} 場被抓去高階房當壯丁，拖鞋和牙刷都放那邊了"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，再抓下去该给我交社保了", ["Of {} battles, {} had me bottom tier: any more and they owe me a pension", "{} 戦中 {} 戦が大格下、これ以上続くなら社会保険に入れてほしい", "{} 場裡 {} 場被抓去高階房當壯丁，再抓下去該幫我保勞保了"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，点名册上都有我学号了", ["Of {} battles, {} had me bottom tier: I'm on their class roster now", "{} 戦中 {} 戦が大格下、出席簿に自分の名前が載っていた", "{} 場裡 {} 場被抓去高階房當壯丁，點名簿上都有我的學號了"]),
    ("{} 局里 {} 局被抓去高级房当壮丁，我妈以为我换单位了", ["Of {} battles, {} had me bottom tier: my mom thinks I changed jobs", "{} 戦中 {} 戦が大格下、母に転職したと思われている", "{} 場裡 {} 場被抓去高階房當壯丁，我媽以為我換工作了"]),
    ("{} 局里 {} 局当班长", ["Of {} battles, {} had me top tier", "{} 戦中 {} 戦が大トップ", "{} 場裡 {} 場當班長"]),
    ("{} 局里 {} 局当班长，满级大号回了新手村", ["Of {} battles, {} had me top tier: a maxed-out main back in the starter village", "{} 戦中 {} 戦が大トップ、レベルカンストで始まりの村に帰ってきた", "{} 場裡 {} 場當班長，滿級大號回了新手村"]),
    ("{} 局里 {} 局当班长，像高三学长混进初中运动会", ["Of {} battles, {} had me top tier: a high school senior at a middle school track meet", "{} 戦中 {} 戦が大トップ、中学の運動会に紛れ込んだ高校三年生", "{} 場裡 {} 場當班長，像高三學長混進國中運動會"]),
    ("{} 局里 {} 局当班长，对面看我像看教导主任", ["Of {} battles, {} had me top tier: they look at me like I'm the principal", "{} 戦中 {} 戦が大トップ、相手の目が、教頭先生を見る目", "{} 場裡 {} 場當班長，對面看我像看訓導主任"]),
    ("{} 局里 {} 局当班长，进门就有人给我让座", ["Of {} battles, {} had me top tier: people give up their seats when I walk in", "{} 戦中 {} 戦が大トップ、入った途端に席を譲られた", "{} 場裡 {} 場當班長，進門就有人讓座給我"]),
    ("{} 局里 {} 局当班长，像开着挖掘机进了小孩的沙坑", ["Of {} battles, {} had me top tier: an excavator in the kids' sandbox", "{} 戦中 {} 戦が大トップ、子どもの砂場にショベルカーで乗り込んだ気分", "{} 場裡 {} 場當班長，像開著挖土機進了小孩的沙坑"]),
    ("{} 局里 {} 局当班长，像家长亲自下场拔河", ["Of {} battles, {} had me top tier: a parent joining the kids' tug-of-war", "{} 戦中 {} 戦が大トップ、子どもの綱引きに親が本気で参戦", "{} 場裡 {} 場當班長，像家長親自下場拔河"]),
    ("{} 局里 {} 局当班长，像在儿童泳池里游蝶泳", ["Of {} battles, {} had me top tier: butterfly stroke in the kiddie pool", "{} 戦中 {} 戦が大トップ、子ども用プールで全力バタフライ", "{} 場裡 {} 場當班長，像在兒童池裡游蝶式"]),
    ("{} 局里 {} 局当壮丁、{} 局当班长", ["Of {} battles, {} had me bottom tier and {} top tier", "{} 戦中 {} 戦が大格下、{} 戦が大トップ", "{} 場裡 {} 場當壯丁、{} 場當班長"]),
    ("{} 局里 {} 局当壮丁、{} 局当班长，WG 拿我当电梯使", ["Of {} battles, {} had me bottom tier and {} top tier: WG is using me as an elevator", "{} 戦中 {} 戦が大格下、{} 戦が大トップ、WG にエレベーター扱いされている", "{} 場裡 {} 場當壯丁、{} 場當班長，WG 拿我當電梯用"]),
    ("{} 局里 {} 局当壮丁、{} 局当班长，辈分算是捋不清了", ["Of {} battles, {} had me bottom tier and {} top tier: I can't tell if I'm the grandkid or the grandpa", "{} 戦中 {} 戦が大格下、{} 戦が大トップ、もう年上なのか年下なのか分からない", "{} 場裡 {} 場當壯丁、{} 場當班長，輩分算是理不清了"]),
    ("{} 局里 {} 局当壮丁、{} 局当班长，挂号都不知道该挂儿科还是老年科", ["Of {} battles, {} had me bottom tier and {} top tier: the clinic can't decide between pediatrics and geriatrics", "{} 戦中 {} 戦が大格下、{} 戦が大トップ、病院の受付で小児科か老年科か迷われた", "{} 場裡 {} 場當壯丁、{} 場當班長，掛號都不知道該掛小兒科還是老年科"]),
    ("{} 局里 {} 局当壮丁、{} 局当班长，工牌都来不及换", ["Of {} battles, {} had me bottom tier and {} top tier: no time to swap my name tag", "{} 戦中 {} 戦が大格下、{} 戦が大トップ、名札を替える暇もない", "{} 場裡 {} 場當壯丁、{} 場當班長，識別證都來不及換"]),
    ("{} 局里 {} 局当壮丁、{} 局当班长，跷跷板两头都让我坐了", ["Of {} battles, {} had me bottom tier and {} top tier: I've sat on both ends of the seesaw", "{} 戦中 {} 戦が大格下、{} 戦が大トップ、シーソーの両端に座らされた", "{} 場裡 {} 場當壯丁、{} 場當班長，蹺蹺板兩頭都讓我坐了"]),
    ("{} 局里 {} 局当壮丁、{} 局当班长，上下铺我都睡了一遍", ["Of {} battles, {} had me bottom tier and {} top tier: I've slept in both the top and bottom bunk", "{} 戦中 {} 戦が大格下、{} 戦が大トップ、二段ベッドの上も下も寝てみた", "{} 場裡 {} 場當壯丁、{} 場當班長，上下鋪我都睡了一遍"]),
    ("{} 局里 {} 局当壮丁、{} 局当班长，匹配员今天是抓阄排的班", ["Of {} battles, {} had me bottom tier and {} top tier: the matchmaker is drawing names out of a hat today", "{} 戦中 {} 戦が大格下、{} 戦が大トップ、今日のマッチング担当はくじ引きで決めている", "{} 場裡 {} 場當壯丁、{} 場當班長，配對員今天是抽籤排的班"]),
    ("又被抓壮丁又分菜队友，今天双重坐牢", ["Uptiered and matched with weak teammates — double grind today", "大格下＋劣勢マッチの二重苦", "又被抓壯丁又分菜隊友，今天雙重坐牢"]),
    ("天天进壮丁房还能正胜率，硬骨头", ["Positive WR despite heavy uptiers — tough grit", "大格下続きでも勝ち越し、お見事", "天天進壯丁房還能正勝率，硬骨頭"]),
    ("把把当班长都能输，今天真怪不了 WG 了", ["Losing even as top tier — can't blame WG today", "トップ続きでも負け越し、今日は言い訳不可", "把把當班長都能輸，今天真怪不了 WG 了"]),
    ("班长位拿到手软，今天纯属降维打击", ["Swimming in top-tier rooms — effortless stomping today", "トップ引きまくりで圧倒的有利", "班長位拿到手軟，今天純屬降維打擊"]),
    ("实况估算", ["Live est.", "実況推定", "實況估算"]),
    ("已打够 {}（实况估算）", ["{} done (live est.)", "{} 達成（実況推定）", "已打夠 {}（實況估算）"]),
    ("目标{} · 实况估算", ["Goal {} · Live est.", "目標 {} · 実況推定", "目標{} · 實況估算"]),
    ("车队还要打 {} · 实况估算", ["Div needs {} · Live est.", "分隊あと {} · 実況推定", "車隊還要打 {} · 實況估算"]),
    ("个人还要打 {} · 实况估算", ["You need {} · Live est.", "あと {} · 実況推定", "個人還要打 {} · 實況估算"]),
    ("车队目标伤害", ["Division Damage Goal", "分隊の目標ダメージ", "車隊目標傷害"]),
    ("个人目标伤害", ["Personal Damage Goal", "個人の目標ダメージ", "個人目標傷害"]),
    ("目标", ["Goal", "目標", "目標"]),
    ("直接伤害", ["Direct dmg", "直接ダメージ", "直接傷害"]),
    ("侦察/潜伤折算", ["Spot/Pot credit", "観測/潜在換算", "偵察/潛傷折算"]),
    ("合计", ["Total", "合計", "合計"]),
    ("完成", ["Progress", "達成率", "完成"]),
    ("还差", ["Remaining", "残り", "還差"]),
    ("已按最终结算直接伤害与重算折算更新", ["Updated from final settled damage and recomputed credit.", "最終リザルトの直接ダメージと再計算換算で更新済みです。", "已按最終結算直接傷害與重算折算更新"]),
    ("结算未能重算最终折算，保留最后一次完整实况估算", ["Could not recompute settled credit; keeping last complete live estimate.", "最終換算を再計算できないため、最終実況推定を保持しています。", "結算未能重算最終折算，保留最後一次完整實況估算"]),
    ("2:00 起计直接伤害与侦察/潜伤折算，目标按开局整局估算", ["From 2:00, counts direct damage plus spot/potential credit against opening goal.", "2:00以降は直接ダメージと観測/潜在換算を開局目標に対して集計します。", "2:00 起計直接傷害與偵察/潛傷折算，目標按開局整局估算"]),
    ("没导出成：无法列出数据目录，未导出备份", ["Export failed: cannot list the data folder", "書き出せませんでした：データフォルダーを読み取れません", "沒匯出成：無法列出資料目錄，未匯出備份"]),
    ("没导出成：无法列出对局日志目录，未导出备份", ["Export failed: cannot list the battle log folder", "書き出せませんでした：戦闘ログのフォルダーを読み取れません", "沒匯出成：無法列出對局日誌目錄，未匯出備份"]),
];

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    let mut rows: HashMap<String, [String; 3]> = serde_json::from_str(include_str!("../assets/lang.json")).unwrap_or_default();
    for (zh, to) in EXTRA {
        rows.entry((*zh).into()).or_insert_with(|| to.map(String::from));
    }
    Table::new(rows)
});

/// `{"中文": ["English", "日本語"]}`; a key with `{…}` in it is a template.
pub(crate) struct Table {
    exact: HashMap<String, [String; 3]>,
    /// The ones with the most fixed text first: the most particular wins.
    templates: Vec<Template>,
    /// Maps each template's Chinese pattern to its index in `templates` for O(1) `fmt()` lookup.
    by_zh: HashMap<String, usize>,
}
struct ParsedTo {
    pieces: Vec<String>,
    holes: Vec<String>,
    /// Pre-parsed `{@n}` (0-based index, `n.wrapping_sub(1)`).
    explicit: Vec<Option<usize>>,
    /// Pre-resolved hole indices for the common `values.len() == template.holes.len()` case.
    resolved: Vec<Option<usize>>,
}
impl ParsedTo {
    fn parse(to: &str, src_holes: &[String]) -> Self {
        let (pieces, holes) = split(to);
        Self::from_parts(pieces, holes, src_holes)
    }
    fn from_parts(pieces: Vec<String>, holes: Vec<String>, src_holes: &[String]) -> Self {
        let explicit: Vec<Option<usize>> = holes
            .iter()
            .map(|h| h.strip_prefix("{@").and_then(|s| s.strip_suffix('}')).and_then(|n| n.parse::<usize>().ok()).map(|n| n.wrapping_sub(1)))
            .collect();
        let mut used = vec![false; src_holes.len()];
        let resolved = holes
            .iter()
            .zip(&explicit)
            .map(|(hole, &exp)| {
                let at = exp
                    .or_else(|| (0..src_holes.len()).find(|&i| !used[i] && src_holes[i] == *hole))
                    .or_else(|| used.iter().position(|u| !u))
                    .filter(|&i| i < src_holes.len());
                if let Some(i) = at {
                    used[i] = true;
                }
                at
            })
            .collect();
        ParsedTo { pieces, holes, explicit, resolved }
    }
    fn fill(&self, src_holes: &[String], values: &[Cow<'_, str>]) -> String {
        let extra_len: usize = values.iter().map(|v| v.len()).sum();
        let fixed_len: usize = self.pieces.iter().map(String::len).sum();
        let mut out = String::with_capacity(fixed_len + extra_len);
        out.push_str(&self.pieces[0]);
        if values.len() == src_holes.len() {
            for (slot, piece) in self.resolved.iter().zip(&self.pieces[1..]) {
                if let Some(i) = *slot {
                    out.push_str(&values[i]);
                }
                out.push_str(piece);
            }
            return out;
        }
        let mut used = vec![false; values.len()];
        for ((hole, &exp), piece) in self.holes.iter().zip(&self.explicit).zip(&self.pieces[1..]) {
            let at = exp
                .or_else(|| (0..values.len()).find(|&i| !used[i] && src_holes.get(i).is_some_and(|sh| sh == hole)))
                .or_else(|| used.iter().position(|u| !u));
            if let Some(i) = at.filter(|&i| i < values.len()) {
                used[i] = true;
                out.push_str(&values[i]);
            }
            out.push_str(piece);
        }
        out
    }
}
struct Template {
    zh: String,
    /// The fixed text around the holes: one more than there are holes.
    pieces: Vec<String>,
    holes: Vec<String>,
    fixed_han: usize,
    min_len: usize,
    to: [String; 3],
    to_parsed: [OnceLock<ParsedTo>; 3],
    zh_parsed: OnceLock<ParsedTo>,
}

impl Table {
    pub(crate) fn new(rows: HashMap<String, [String; 3]>) -> Table {
        let (mut exact, mut templates) = (HashMap::new(), Vec::new());
        let count_han = |s: &str| s.chars().filter(|c| han(*c)).count();
        for (zh, to) in rows {
            let (pieces, holes) = split(&zh);
            if holes.is_empty() {
                exact.insert(zh, to);
            } else if pieces[1..pieces.len() - 1].iter().all(|p| !p.is_empty()) && pieces.iter().any(|p| !p.is_empty()) {
                // two holes side by side cannot be told apart, and holes alone say nothing
                let fixed_han = pieces.iter().map(|p| count_han(p)).sum();
                let min_len = pieces.iter().map(String::len).sum::<usize>() + holes.len();
                templates.push(Template {
                    zh,
                    pieces,
                    holes,
                    fixed_han,
                    min_len,
                    to,
                    to_parsed: Default::default(),
                    zh_parsed: OnceLock::new(),
                });
            }
        }
        // ties by the text itself: the rows come from a map, and the same sentence must read the same every run
        templates.sort_by_cached_key(|t| (std::cmp::Reverse(t.pieces.iter().map(|p| p.chars().count()).sum::<usize>()), t.pieces.clone()));
        let by_zh = templates.iter().enumerate().map(|(i, t)| (t.zh.clone(), i)).collect();
        Table { exact, templates, by_zh }
    }

    /// Translates the template pattern `zh` to `lang` and fills its holes with `args` verbatim.
    pub(crate) fn fmt(&self, zh: &str, args: &[&str], lang: Lang) -> String {
        let vals: Vec<Cow<'_, str>> = args.iter().map(|&a| Cow::Borrowed(a)).collect();
        if let Some(&idx) = self.by_zh.get(zh) {
            return self.templates[idx].fill_lang(lang, &vals);
        }
        #[cfg(test)]
        if lang == Lang::En && zh.chars().any(han) {
            MISSED.with_borrow_mut(|m| m.insert(zh.to_string()));
        }
        let (pieces, holes) = split(zh);
        let src = holes.clone();
        ParsedTo::from_parts(pieces, holes, &src).fill(&src, &vals)
    }

    /// `s` in `lang`; `depth` how many times a figure's own words may be looked up again.
    pub(crate) fn word<'a>(&'a self, s: &'a str, lang: Lang, depth: u8) -> Cow<'a, str> {
        self.said(s, lang, depth).0
    }

    /// `word`, and how many of the Chinese characters of `s` it still says in Chinese.
    fn said<'a>(&'a self, s: &'a str, lang: Lang, depth: u8) -> (Cow<'a, str>, usize) {
        // a ship's or a map's own name in that language is said as it is
        if lang == Lang::Zh
            || !s.chars().any(han)
            || (matches!(lang, Lang::Ja | Lang::Tw) && crate::battle::is_ship_name(s))
            || (lang == Lang::Ja && crate::battle::is_map_name(s))
        {
            return (Cow::Borrowed(s), 0);
        }
        let col = lang as usize - 1;
        if let Some(to) = self.exact.get(s) {
            return (Cow::Borrowed(&to[col]), 0);
        }
        let count = |s: &str| s.chars().filter(|c| han(*c)).count();
        if depth == 0 {
            return (Cow::Borrowed(s), count(s));
        }
        // a template whose figures are all worded wins; else the one that leaves the fewest characters in Chinese,
        // as long as it says more Chinese of its own than it leaves: `{}点{}` is no way to read a long sentence. Then
        // `a · b`, each part on its own. A figure half worded counts what it left, not nothing.
        let mut best: Option<(usize, String)> = None;
        for t in &self.templates {
            let Some(values) = t.find(s) else { continue };
            let parts: Vec<_> = values.into_iter().map(|v| self.said(v, lang, depth - 1)).collect();
            let n = parts.iter().map(|p| p.1).sum::<usize>();
            if n <= t.fixed_han && best.as_ref().is_none_or(|b| n < b.0) {
                let worded: Vec<_> = parts.into_iter().map(|p| p.0).collect();
                best = Some((n, t.fill_lang(lang, &worded)));
            }
            if n == 0 {
                break;
            }
        }
        if s.contains(" · ") && best.as_ref().is_none_or(|b| b.0 > 0) {
            let parts: Vec<_> = s.split(" · ").map(|p| self.said(p, lang, depth - 1)).collect();
            let n = parts.iter().map(|p| p.1).sum::<usize>();
            if best.as_ref().is_none_or(|b| n < b.0) {
                best = Some((n, parts.into_iter().map(|p| p.0).collect::<Vec<_>>().join(" · ")));
            }
        }
        // sentences put together (a day's few lines), then, if that still leaves Chinese, clauses or a list
        // (`战列、巡洋线输了，驱逐线赢了`): each on its own, an English one ended the English way
        for ends in [&['。', '；'][..], &['，', '、'][..]] {
            // a sentence alone is looked up without its full stop
            let alone = ends[0] == '。' && s.ends_with('。');
            if !(alone || s.trim_end_matches(ends).contains(ends)) || best.as_ref().is_some_and(|b| b.0 == 0) {
                continue;
            }
            let parts: Vec<_> = s.split_inclusive(ends).map(|p| {
                let (body, end) = p.strip_suffix(ends).map_or((p, ""), |b| (b, &p[b.len()..]));
                // a sentence the table has whole, its full stop and all, is said that way
                if end == "。" && p.len() < s.len() {
                    let (whole, n) = self.said(p, lang, depth - 1);
                    if n == 0 {
                        return ((Cow::Owned(whole.trim_end_matches(['.', '。']).to_string()), 0), end);
                    }
                }
                (self.said(body, lang, depth - 1), end)
            }).collect();
            let n = parts.iter().map(|p| p.0 .1).sum::<usize>();
            if best.as_ref().is_none_or(|b| n < b.0) {
                let said = parts.iter().map(|((w, _), end)| match (lang, *end) {
                    (Lang::En, "") => w.to_string(),
                    (Lang::En, "。") => format!("{}. ", w.trim_end_matches('.')),
                    (Lang::En, "；") => format!("{}; ", w.trim_end_matches(['.', ';'])),
                    (Lang::En, _) => format!("{}, ", w.trim_end_matches(['.', ','])),
                    (Lang::Ja, "，") => format!("{w}、"),
                    _ => format!("{w}{end}"),
                });
                best = Some((n, said.collect::<String>().trim_end().to_string()));
            }
        }
        best.map_or((Cow::Borrowed(s), count(s)), |b| (Cow::Owned(b.1), b.0))
    }
}

impl Template {
    /// What fills each hole when `s` is this template filled in.
    fn find<'a>(&self, s: &'a str) -> Option<Vec<&'a str>> {
        if s.len() < self.min_len {
            return None;
        }
        let last = self.pieces.len() - 1;
        let rest = s.strip_prefix(self.pieces[0].as_str())?;
        let mut rest = rest.strip_suffix(self.pieces[last].as_str())?;
        if last == 1 {
            return (!rest.is_empty()).then(|| vec![rest]);
        }
        let mut values = Vec::with_capacity(last);
        for piece in &self.pieces[1..last] {
            let at = rest.find(piece.as_str())?;
            // a hole left empty is another sentence: `我方{} {}` is not `我方 大和`
            if at == 0 {
                return None;
            }
            values.push(&rest[..at]);
            rest = &rest[at + piece.len()..];
        }
        if rest.is_empty() {
            return None;
        }
        values.push(rest);
        Some(values)
    }

    fn parsed(&self, lang: Lang) -> &ParsedTo {
        if lang == Lang::Zh {
            self.zh_parsed.get_or_init(|| ParsedTo::from_parts(self.pieces.clone(), self.holes.clone(), &self.holes))
        } else {
            let col = lang as usize - 1;
            self.to_parsed[col].get_or_init(|| ParsedTo::parse(&self.to[col], &self.holes))
        }
    }

    /// `to` with the values put in its holes: `{@2}` is the second hole of the Chinese, any other hole the next one
    /// written the same way, else the next one not used yet.
    fn fill_lang(&self, lang: Lang, values: &[Cow<'_, str>]) -> String {
        self.parsed(lang).fill(&self.holes, values)
    }
}

/// The fixed pieces of a format string and its holes (`{}`, `{name}`, `{:.1}`, `{@2}`); `{{` and `}}` are braces.
fn split(s: &str) -> (Vec<String>, Vec<String>) {
    let (mut pieces, mut holes, mut piece) = (Vec::new(), Vec::new(), String::new());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                piece.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                piece.push('}');
            }
            '{' => {
                let mut hole = String::from("{");
                for c in chars.by_ref() {
                    hole.push(c);
                    if c == '}' {
                        break;
                    }
                }
                pieces.push(std::mem::take(&mut piece));
                holes.push(hole);
            }
            c => piece.push(c),
        }
    }
    pieces.push(piece);
    (pieces, holes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        let rows = [
            ("胜", ["W", "勝"]),
            ("逆风", ["Uphill", "逆風"]),
            ("按分房该赢 {} 局，实际赢了 {} 局", ["MM said {} wins, you got {}", "期待 {} 勝、実際 {} 勝"]),
            ("{who} 只打出该打的 {:.0}%", ["{who} did just {:.0}% of par", "{who}は期待の{:.0}%だけ"]),
            ("{}线{word}", ["{word} on the {} flank", "{}側で{word}"]),
            ("第 {} 帧和第 {} 帧", ["frame {@2} before {@1}", "{}と{}"]),
            ("{}{why}", ["x", "x"]),
            ("{}：{}", ["{}: {}", "{}：{}"]),
            ("没打开：{why}", ["Can't open: {why}", "開けない：{why}"]),
        ];
        // Traditional Chinese: the key itself, enough for the matching
        Table::new(rows.into_iter().map(|(k, [en, ja])| (k.to_string(), [en.into(), ja.into(), k.into()])).collect())
    }

    #[test]
    fn words_and_sentences_are_looked_up() {
        let t = table();
        assert_eq!(t.word("胜", Lang::En, 2), "W");
        assert_eq!(t.word("胜", Lang::Zh, 2), "胜");
        assert_eq!(t.word("按分房该赢 5.2 局，实际赢了 7 局", Lang::En, 2), "MM said 5.2 wins, you got 7");
        assert_eq!(t.word("按分房该赢 5.2 局，实际赢了 7 局", Lang::Ja, 2), "期待 5.2 勝、実際 7 勝");
        // a figure that is a word is looked up too; holes are put back by their names, and by `{@n}`
        assert_eq!(t.word("逆风线胜", Lang::En, 2), "W on the Uphill flank");
        assert_eq!(t.word("第 3 帧和第 9 帧", Lang::En, 2), "frame 9 before 3");
        // the more particular template wins over `{}：{}`; one that would leave Chinese in a figure loses to one that
        // does not, else it is the best there is unless it leaves more Chinese than it has of its own
        assert_eq!(t.word("没打开：逆风", Lang::En, 2), "Can't open: Uphill");
        assert_eq!(t.word("别：胜", Lang::En, 2), "别: W");
        assert_eq!(t.word("没打开：别的", Lang::En, 2), "Can't open: 别的");
        assert_eq!(t.word("别的：胜", Lang::En, 2), "别的：胜");
        assert_eq!(t.word("逆风线赢了", Lang::En, 2), "逆风线赢了");
        // sentences one by one
        assert_eq!(t.word("胜。逆风；没打开：逆风。", Lang::En, 2), "W. Uphill; Can't open: Uphill.");
        assert_eq!(t.word("胜。逆风；没打开：逆风。", Lang::Ja, 2), "勝。逆風；開けない：逆風。");
        // parts of `a · b`, and what is not in the table stays
        assert_eq!(t.word("胜 · 逆风 · 12.3k", Lang::En, 2), "W · Uphill · 12.3k");
        assert_eq!(t.word("Missouri", Lang::En, 2), "Missouri");
        assert_eq!(t.word("不在表里", Lang::Ja, 2), "不在表里");
    }

    #[test]
    fn format_strings_split_into_pieces_and_holes() {
        assert_eq!(split("{a} 和 {:.1}s{{x}}"), (vec!["".into(), " 和 ".into(), "s{x}".into()], vec!["{a}".into(), "{:.1}".into()]));
    }

    /// 拐点's rows, as view::focus::cause and turns write them, read whole in the real table.
    #[test]
    fn swing_causes_are_translated_whole() {
        let rows = ["敌方 Musashi 血量 67%→21%", "敌方 Bismarck 血量 100%→20%(刚点亮) 等", "我方 Salem 沉了 等", "我方 Takahashi 被秒(100%血)"];
        for row in rows {
            set(Lang::En);
            assert!(!t(row).chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)), "en: {row} → {}", t(row));
            set(Lang::Ja);
            assert!(["血量", "刚", "敌方", "我方", "等"].iter().all(|w| !t(row).contains(w)), "ja: {row} → {}", t(row));
            set(Lang::Tw);
            assert!(["刚", "敌"].iter().all(|w| !t(row).contains(w)), "tw: {row} → {}", t(row));
        }
        // the side is not `我方{} {}` with a hole left empty; a ship named in kanji is a name, not Chinese left over
        set(Lang::En);
        assert_eq!(t("我方 Izumo 沉了"), "Ally Izumo sunk");
        set(Lang::Ja);
        assert_eq!(t("敌方 五ヶ瀬 沉了"), "敵 五ヶ瀬 沈没");
        set(Lang::Tw);
        assert_eq!(t("我方 諸葛巧思 被秒(100%血)"), "我方 諸葛巧思 被秒(100%血)");
        assert_eq!(t("敌方 諸葛巧思 血量 80%→10%(刚点亮)"), "敵方 諸葛巧思 血量 80%→10%(剛點亮)");
        set(Lang::Zh);
    }

    #[test]
    fn fmt_translates_pattern_and_keeps_args_verbatim() {
        for (lang, expected_tag, expected_person, expected_ranked) in [
            (Lang::Zh, "删掉标签「亚服开黑车队分组」", "从小本本删除 戦艦大和の艦長さん", "删掉标签「排位」"),
            (Lang::En, "Delete tag \"亚服开黑车队分组\"", "Remove 戦艦大和の艦長さん from notebook", "Delete tag \"排位\""),
            (Lang::Ja, "タグ「亚服开黑车队分组」を削除", "戦艦大和の艦長さん をメモ帳から削除", "タグ「排位」を削除"),
            (Lang::Tw, "刪掉標籤「亚服开黑车队分组」", "從小本本刪除 戦艦大和の艦長さん", "刪掉標籤「排位」"),
        ] {
            set(lang);
            assert_eq!(fmt("删掉标签「{}」", &["亚服开黑车队分组"]), expected_tag);
            assert_eq!(fmt("从小本本删除 {}", &["戦艦大和の艦長さん"]), expected_person);
            assert_eq!(fmt("删掉标签「{}」", &["排位"]), expected_ranked);
        }
        set(Lang::Zh);
    }

    #[test]
    fn pre_parsed_template_matches_and_lazy_caches_per_lang() {
        let mut rows = HashMap::new();
        rows.insert(
            "第 {} 帧和第 {} 帧".to_string(),
            ["frame {@2} before {@1}".into(), "{}と{}".into(), "第 {} 影格與第 {} 影格".into()],
        );
        rows.insert("{who} 命中 {n} 次".to_string(), ["{n} hits by {who} ({@0}/{@9})".into(), "{who}が{n}回".into(), "{who} 命中 {n} 次".into()]);
        let tbl = Table::new(rows);
        let idx = tbl.by_zh["第 {} 帧和第 {} 帧"];
        assert!(tbl.templates[idx].to_parsed[0].get().is_none());
        assert_eq!(tbl.fmt("第 {} 帧和第 {} 帧", &["3", "9"], Lang::En), "frame 9 before 3");
        assert!(tbl.templates[idx].to_parsed[0].get().is_some());
        assert!(tbl.templates[idx].to_parsed[1].get().is_none());
        assert_eq!(tbl.fmt("第 {} 帧和第 {} 帧", &["3", "9"], Lang::Zh), "第 3 帧和第 9 帧");
        // mismatched arg counts and out-of-range {@n} fall back without panicking
        assert_eq!(tbl.fmt("{who} 命中 {n} 次", &["Alice", "4"], Lang::En), "4 hits by Alice (/)");
        assert_eq!(tbl.fmt("{who} 命中 {n} 次", &["Alice"], Lang::En), "Alice hits by  (/)");
        assert_eq!(tbl.fmt("{who} 命中 {n} 次", &["Alice", "4", "extra"], Lang::Ja), "Aliceが4回");
        // unknown template pattern falls back to formatting `zh` verbatim
        assert_eq!(tbl.fmt("未知 {} -> {}", &["a", "b"], Lang::En), "未知 a -> b");
    }

    #[test]
    fn bounded_cache_evicts_fifo_and_respects_byte_cap() {
        let mut cache = BoundedCache::new(3, 24);
        cache.insert(Lang::En, "甲", "one"); // 3 + 3 = 6
        cache.insert(Lang::En, "乙", "two"); // 6 + 6 = 12
        cache.insert(Lang::Ja, "甲", "いち"); // 3 + 6 = 9 -> total 21
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get(Lang::En, "甲"), Some("one"));
        assert_eq!(cache.get(Lang::Ja, "甲"), Some("いち"));
        // 4th entry exceeds max_entries (3) -> oldest (En, "甲") evicted
        cache.insert(Lang::Tw, "丙", "三"); // 3 + 3 = 6 -> evict En:"甲" (21-6+6=21)
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get(Lang::En, "甲"), None);
        assert_eq!(cache.get(Lang::En, "乙"), Some("two"));
        assert_eq!(cache.get(Lang::Ja, "甲"), Some("いち"));
        assert_eq!(cache.get(Lang::Tw, "丙"), Some("三"));
        // oversized entry (> 24 bytes) is ignored without clearing existing entries
        cache.insert(Lang::En, "长", "012345678901234567890123");
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get(Lang::En, "乙"), Some("two"));
        // byte-cap eviction: adding 12 bytes to 21 evicts oldest until <= 24
        cache.insert(Lang::En, "丁", "123456789"); // 3 + 9 = 12
        assert!(cache.bytes <= 24);
        assert_eq!(cache.get(Lang::En, "乙"), None);
        assert_eq!(cache.get(Lang::En, "丁"), Some("123456789"));
        // updating existing key updates value and stays within cap
        cache.insert(Lang::En, "丁", "abcdefghi");
        assert_eq!(cache.get(Lang::En, "丁"), Some("abcdefghi"));
        assert!(cache.bytes <= 24);
        // zero-entry cache stores nothing
        let mut zero = BoundedCache::new(0, 24);
        zero.insert(Lang::En, "甲", "one");
        assert_eq!(zero.len(), 0);
    }
}
