//! words and the line on how many wins the rooms gave. The judging (bands, cells) is the core's; this only says it.
use super::*;

/// A card's `lean`, as `radar_core::recent::summary::Lean` sends it.
#[derive(Deserialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Lean {
    pub n: u32,
    /// 制裁分 A, 躺赢分 B.
    pub punish: f64,
    pub carry: f64,
    /// 偏心度 R, 0..1.
    pub spread: f64,
    pub bias: f64,
    pub net: f64,
    /// [row 1..=7, column 1..=5]; `None` under three battles.
    pub cell: Option<[u8; 2]>,
    /// Wins the rooms gave, the wins, and how far the wins stray by chance.
    pub expected: f64,
    pub wins: u32,
    pub sd: f64,
}

impl Lean {
    /// Several days' rooms as one set of battles, each battle weighing the same: what the core's `lean` gives for
    /// them all together. No `cell`: a week or a month has no line of its own.
    pub fn pooled(days: &[Lean]) -> Option<Lean> {
        let n: u32 = days.iter().map(|l| l.n).sum();
        if n == 0 {
            return None;
        }
        let mean = |part: fn(&Lean) -> f64| days.iter().map(|l| f64::from(l.n) * part(l)).sum::<f64>() / f64::from(n);
        let (punish, carry) = (mean(|l| l.punish), mean(|l| l.carry));
        let spread = ((punish + carry) / 100.0).sqrt();
        let bias = if punish + carry > 0.0 { (carry - punish) / (punish + carry) } else { 0.0 };
        Some(Lean {
            n,
            punish,
            carry,
            spread,
            bias,
            net: bias * spread,
            cell: None,
            expected: days.iter().map(|l| l.expected).sum(),
            wins: days.iter().map(|l| l.wins).sum(),
            sd: days.iter().map(|l| l.sd * l.sd).sum::<f64>().sqrt(),
        })
    }
}

/// Up to this many battles a cell's line says it rests on few.
const FEW_UP_TO: u32 = 5;

/// than won, otherwise].
pub const LEAN_COPY: [[[&str; 2]; 5]; 7] = [
    [
        ["发牌员今天挺老实，这口锅得自己背", "分房公道还略吃亏，赢的全是硬实力"],
        ["分房几乎均势，输了纯是今天手冷", "这点小劣，还用喊大腿？"],
        ["今天分房真公道，输了赖不着发牌员", "纯均势局稳稳吃肉，水表自己会说话"],
        ["分房够意思了，我差点意思", "均势微顺绝不翻车，稳如老舰长"],
        ["发牌员稍微放点水，愣是没游过去", "借了点顺风，赢得挺像回事"],
    ],
    [
        ["小劣也能叠伤害是吧", "小逆风一路打穿，这点阻力不够看"],
        ["逆风局稍多就崩，抗压还得再练练", "微微受阻反倒带飞，这就是大腿成色"],
        ["小亏小赚，怎么就我赔本", "顺风稳赢逆风能扛，今天就是稳"],
        ["略占上风，愣是打成了下风", "顺风绝不手软，稳稳把胜率揣兜里"],
        ["局局小优还能输多，今天操作真下饭", "局局小优稳稳收割，今天体验拉满"],
    ],
    [
        ["局局小劣，温水煮青蛙", "小劣分房当热身，紫表成色藏不住"],
        ["逆风局扎堆上门，打得血压蹭蹭涨", "偏压分房硬打赢，这波纯属带飞局"],
        ["赢的局不够赔的，发牌员太会拉扯", "顺风带节奏，逆风扛得住"],
        ["分房把肉端嘴边，你光顾着逛街了", "顺风局打出海王味，裸经验场场霸榜"],
        ["一路顺风都能翻车，真把好牌打稀碎", "把把顺风毫不手软，对面只剩拖刀份"],
    ],
    [
        ["实打实进了制裁局，怎么打都在坐牢", "顶着系统制裁硬赢，你就是全队大腿"],
        ["躺赢偶尔来，坐牢倒是常客", "制裁多过福利照样赢，纯纯海王水平"],
        ["分房今天仰卧起坐，折腾完还亏胜率", "顺风跟我推，逆风有我扛"],
        ["大半福利局还输，优势翻车成日常了", "顺风居多，正好给我刷紫"],
        ["系统喂饭喂到嘴边，愣是全给吐了", "把把顺风像逛鱼塘，躺着也能笑出声"],
    ],
    [
        ["纯纯单方面制裁，建议直接交工单", "天崩开局硬生生翻盘，紫表仙人下凡"],
        ["这匹配拿你当配平工具，快下线保命吧", "重度逆风照样杀穿，今天你就是海王"],
        ["吃肉赶不上趟，坐牢全勤", "能躺的我躺，该带的我真带"],
        ["躺赢局没少排，躺姿可能不对", "大腿分我这边，结果我更粗"],
        ["满手天胡，我打出了满屏过穿", "大腿都在我家，肉还让我抢了"],
    ],
    [
        ["战斗按钮改成入狱得了", "单人硬扛全队胜率，彩表大佬不过如此"],
        ["从头坐牢到尾，今天还是趁早关游戏", "牢坐得多了，越狱都能带团了"],
        ["天堂地狱连着切，血压直接干到顶", "局局拉扯到极致，唯独你赢到最后"],
        ["躺赢占大头，我躺到了水底", "顺风局抢输出，绝境局抢风头"],
        ["发牌员抬我上分，我挂倒挡", "今天像进了高级鱼塘，闭着眼都能赢"],
    ],
    [
        ["WG把你挂黑名单了，绝望到想笑", "地狱制裁都按不住，真就逆天改命呗"],
        ["天胡得靠开箱，天崩登录就送", "满屏绝境照样赢多，直接把系统打沉默"],
        ["天胡天崩轮着炸，损管救不了血压", "极端分房乱流里称王，稳得不像凡人"],
        ["发牌员快替你开炮了，还是没赢下来", "顺风局打出无双割草感，爽到不想下线"],
        ["系统跪着送分都送不赢，真乃翻车之王", "今天就是WG亲选之子，呼吸都在上分"],
    ],
];

/// What follows `12 局里 5 局…` on a day with rooms two tiers apart (user, 2026-12-30: "全部做进去"): the user's ship
/// at the bottom in under half of the battles, in half or more, at the top, and both in one day.
pub const TIER_COPY: [[&str; 7]; 4] = [
    [
        "全场就我坐小孩那桌",
        "像小学生误入高考考场",
        "别人开大炮，我拿呲水枪",
        "进门先喊了一圈叔叔好",
        "说好来凑人数，还真有人打我",
        "对面的炮弹都比我个头大",
        "像拿着儿童票进了鬼屋",
    ],
    [
        "门卫都认识我了",
        "就差给我办张月卡",
        "食堂阿姨都记得我不吃香菜",
        "拖鞋和牙刷都放那边了",
        "再抓下去该给我交社保了",
        "点名册上都有我学号了",
        "我妈以为我换单位了",
    ],
    [
        "满级大号回了新手村",
        "像高三学长混进初中运动会",
        "对面看我像看教导主任",
        "进门就有人给我让座",
        "像开着挖掘机进了小孩的沙坑",
        "像家长亲自下场拔河",
        "像在儿童泳池里游蝶泳",
    ],
    [
        "WG 拿我当电梯使",
        "辈分算是捋不清了",
        "挂号都不知道该挂儿科还是老年科",
        "工牌都来不及换",
        "跷跷板两头都让我坐了",
        "上下铺我都睡了一遍",
        "匹配员今天是抓阄排的班",
    ],
];

/// The four tiles under a card's rooms (user 2026-12-14: "这几个就行"; names and hover lines picked from
pub const LEAN_TILES: [(&str, &str); 4] = [
    ("分房波动", "每局两边实力平均差多远，不管谁占优；越小越五五开，越大局越一边倒。"),
    ("整体优劣", "顺风和逆风抵消后的总体结果，相当于每局净占优或吃亏这么多；正顺负逆。"),
    ("预期 / 实赢", "左边是按分房本来该赢的局数，右边是你实际赢的局数，越超左边打得越好。"),
    ("超出预期", "实际比预期多赢或少赢的程度，含实力和运气；±1σ内算正常，超±2σ算明显。"),
];

/// `−16%` of the net lean, `0%` when it rounds to nothing.
pub fn net_text(l: &Lean) -> String {
    let net = (l.net * 100.0).round();
    if net == 0.0 { "0%".into() } else { format!("{}{}%", if net < 0.0 { "−" } else { "+" }, net.abs()) }
}

/// The tiles' figures, in `LEAN_TILES`' order: `50%`, `−8%`, `4.3 / 6`, `+1.2σ`.
pub fn lean_figures(l: &Lean) -> [String; 4] {
    let signed = |v: f64, unit: &str| if v.abs() < 0.05 { format!("0{unit}") } else { format!("{}{:.1}{unit}", if v < 0.0 { "−" } else { "+" }, v.abs()) };
    [
        spread_text(l),
        net_text(l),
        format!("{:.1} / {}", l.expected, l.wins),
        if l.sd > 0.0 { signed((f64::from(l.wins) - l.expected) / l.sd, "σ") } else { "—".into() },
    ]
}

/// `53%` of the spread.
pub fn spread_text(l: &Lean) -> String {
    format!("{}%", (l.spread * 100.0).round())
}

/// More losses than wins in a card: the cell's line mocks, else it brags (draws are neither).
pub fn lost_more(c: &Card) -> bool {
    let losses = c.rows.iter().filter(|r| r.win == 0 && !r.is_draw()).count();
    losses > c.rows.iter().filter(|r| r.win == 1).count()
}

/// The cell's line, `（局数少，仅供参考）` after it on few battles; `None` under three.
pub fn cell_line(l: &Lean, lost_more: bool) -> Option<String> {
    let [row, col] = l.cell?;
    let line = LEAN_COPY[usize::from(row.clamp(1, 7)) - 1][usize::from(col.clamp(1, 5)) - 1][usize::from(!lost_more)];
    Some(if l.n <= FEW_UP_TO { format!("{line}（局数少，仅供参考）") } else { line.to_string() })
}

