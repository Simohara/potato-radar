//! time, each value the difference from the frame before, runs of no change folded, all of it gzipped. `unpack` gives
//! the JSONL back: the numbers of `SCALES` rounded to their step, everything else as it was, whatever fields the frames
//! have.

mod obs_cols;

use anyhow::{bail, ensure, Context, Result};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::io::{BufReader, Cursor, Read, Write};

const MAGIC: &[u8] = b"PRLOG1\n";
const MAGIC_V2: &[u8] = b"PRLOG2\n";
const ZSTD_LEVEL: i32 = 9;
/// Upper bounds on untrusted packed logs so crafted inputs cannot trigger GiB allocations or deep recursion.
const MAX_HEAD: usize = 16 << 20;
const MAX_RAW: u64 = 64 << 20;
const MAX_OUT: usize = 64 << 20;
const MAX_CELLS: usize = 16 << 20;
const MAX_DEPTH: usize = 64;

/// The numbers kept as a whole number of steps, found by the keys on the way to them (positions in arrays left out):
/// `round(value × scale)`, or for a scale below zero `round(value / -scale)`. What the game said, in steps finer than
/// any window shows; what the model computed, at the precision the windows show it with (the user, 2026-12-13:
/// "只保存界面里面显示的内容"): chances to 0.1 %, 「该打伤害」 to 0.1 万, 「发挥」 to 1 %. A number not listed is kept bit
/// for bit, and so is every number of the settled frame, the one a finished battle is shown by.
const SCALES: &[(&str, i64)] = &[
    ("clock", 100),
    (HP, 10_000),
    ("live.zones", 10_000),
    // finer than shown: `live::swings` finds the swings again from it, and a swing begins where it has moved by 8 %
    ("live.p", 1_000_000),
    (DP, 1000),
    (PER_BAR, 1000),
    ("live.zone_weights.if_ours", 1000),
    ("live.zone_weights.if_theirs", 1000),
    ("live.zone_weights.points", 10),
    ("live.risk.after", 1000),
    ("live.risk.ours", 1000),
    ("live.risk.theirs", 1000),
    // the two chances from before the battle hardly move, and WG偏心率 is twice the second one
    ("live.own.with", 1_000_000),
    ("live.own.without", 1_000_000),
    ("live.own.target", 1),
    ("live.own.even", 1),
    ("live.own.sure", 1),
    ("live.own.credit", 1),
    ("live.named", 1000),
    ("live.players.ratio", 100),
    ("live.players.due", -1000),
    ("live.alerts.value", 100),
    // points of chance, to 0.1
    ("live.pulls.points", 10),
    ("live.divisions.points", 10),
    ("live.divisions.record", 10),
    ("rest.p", 1000),
    // the game's units to 0.1, as `Decoder::places` rounds them: kept exactly
    ("live.places.x", 10),
    ("live.places.z", 10),
];
const SHIP: &str = "live.ship_weights";
const HP: &str = "live.ship_weights.hp";
const DP: &str = "live.ship_weights.dp";
const PER_BAR: &str = "live.ship_weights.per_bar";
/// A ship's per_bar is its `dp / max(hp, 0.1)` (`live::model`), so it is not stored where the dp and hp that are stored
/// give it back this closely; the two round a little differently when the ship is nearly sunk.
const PER_BAR_SLACK: f64 = 0.01;

/// What a cell of a column holds in one frame.
const ABSENT: u8 = 0;
const INT: u8 = 1;
/// A float as steps of the column's scale.
const SCALED: u8 = 2;
/// The bits of a float.
const FLOAT: u8 = 3;
/// Anything else (null, a string, an empty array, …): its place among the file's words.
const WORD: u8 = 4;
/// An integer as steps of the column's scale.
const COARSE: u8 = 5;
/// A per_bar to be made from the ship's dp and hp.
const DERIVED: u8 = 6;

/// One step on the way from a frame to a value in it.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Step {
    Key(String),
    At(usize),
    /// The element with this account, in an array of players: when a ship sinks and leaves the array the others keep
    /// their columns.
    Account(i64),
    /// The accounts of such an array, in its order.
    Order,
}

#[derive(Serialize, Deserialize)]
struct Meta {
    frames: usize,
    /// Per column: a string for a key, a number for a position, `[account]`, null for the order.
    paths: Vec<Vec<Value>>,
    /// Per column; 0 for none.
    scales: Vec<i64>,
    words: Vec<Value>,
}

fn scale(rule: &str) -> i64 {
    SCALES.iter().find(|(r, _)| *r == rule).map_or(0, |(_, s)| *s)
}

/// `f` in steps of `scale`; None when there is none, or the number is too large for it.
fn steps(f: f64, scale: i64) -> Option<i64> {
    let n = if scale > 0 { f * scale as f64 } else { f / -scale as f64 }.round();
    (scale != 0 && n.abs() < 9e15).then_some(n as i64)
}

/// The number that `n` steps of `scale` are.
fn back(n: i64, scale: i64) -> f64 {
    if scale > 0 { n as f64 / scale as f64 } else { n as f64 * -scale as f64 }
}

/// The per_bar of a ship with this dp and hp, both in steps as stored.
fn per_bar(dp: i64, hp: i64) -> f64 {
    back(steps(back(dp, scale(DP)) / back(hp, scale(HP)).max(0.1), scale(PER_BAR)).unwrap_or_default(), scale(PER_BAR))
}

/// What the per_bar of `ship`, an element of `live.ship_weights`, comes back as when it is left out; None when the one
/// in the log is not what its dp and hp give, and is stored like any number.
fn derived(ship: &Map<String, Value>) -> Option<f64> {
    let float = |key: &str| ship.get(key).filter(|v| v.is_f64()).and_then(Value::as_f64);
    let made = per_bar(steps(float("dp")?, scale(DP))?, steps(float("hp")?, scale(HP))?);
    ((float("per_bar")? - made).abs() <= PER_BAR_SLACK).then_some(made)
}

/// The keys on the way to the numbers of `SCALES`, each path a state: 0 the frame itself, `OFF` where the keys so far
/// begin no rule. `canonical` asks once a key, not once a number, and compares no whole path.
struct Rules {
    /// Per state: its path, its scale (0 for none), and where each next key leads.
    states: Vec<(&'static str, i64, Vec<(&'static str, u8)>)>,
    ship: u8,
}
const OFF: u8 = u8::MAX;

fn rules() -> &'static Rules {
    static RULES: std::sync::OnceLock<Rules> = std::sync::OnceLock::new();
    RULES.get_or_init(|| {
        let mut states: Vec<(&'static str, i64, Vec<(&'static str, u8)>)> = vec![("", 0, Vec::new())];
        for (rule, scale) in SCALES.iter().copied().chain([(SHIP, 0)]) {
            let (mut at, mut from) = (0, 0);
            for end in rule.match_indices('.').map(|(i, _)| i).chain([rule.len()]) {
                let path = &rule[..end];
                at = states.iter().position(|s| s.0 == path).unwrap_or_else(|| {
                    let new = states.len();
                    states.push((path, 0, Vec::new()));
                    states[at].2.push((&rule[from..end], new as u8));
                    new
                });
                from = end + 1;
            }
            if scale != 0 {
                states[at].1 = scale;
            }
        }
        let ship = states.iter().position(|s| s.0 == SHIP).unwrap_or_default() as u8;
        Rules { states, ship }
    })
}

impl Rules {
    fn scale(&self, state: u8) -> i64 {
        self.states.get(state as usize).map_or(0, |s| s.1)
    }

    /// The state `key` leads to from `state`.
    fn next(&self, state: u8, key: &str) -> u8 {
        let Some((path, _, next)) = self.states.get(state as usize) else { return OFF };
        if !key.is_empty() && !key.contains('.') {
            return next.iter().find(|(k, _)| *k == key).map_or(OFF, |(_, to)| *to);
        }
        // a rule is the keys joined by dots, whatever is in them
        let rule = if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") };
        self.states.iter().position(|s| s.0 == rule).map_or(OFF, |to| to as u8)
    }
}

/// What a float read back from its text can differ by and still be told from it: `steady` asks for this much room,
/// relative, around every place where `canonical` would write other bytes. A serde_json without float_roundtrip reads
/// the shortest text of a float back within 2^-50 of it (at most 17 digits as an integer, a power of ten from a table
/// and one multiplication or division, each rounded once, for a number between 1e-280 and 1e280).
const ROOM: f64 = 1.0 / (1u64 << 44) as f64;

/// Whether `f` goes into `canonical` as the same bytes whatever it is read back as from its text. Where it says no, the
/// caller reads it back (`reread`).
fn steady(f: f64, scale: i64) -> bool {
    let size = f.abs();
    if f == 0.0 {
        return true; // "0.0" and "-0.0" are read back as they were
    }
    if !(1e-280..1e280).contains(&size) {
        return false;
    }
    if scale != 0 {
        // `steps` rounds to another whole number where the steps cross a half
        let n = if scale > 0 { size * scale as f64 } else { size / -scale as f64 };
        return n < 8e15 && (n - n.floor() - 0.5).abs() > n * ROOM;
    }
    if size >= 9e14 {
        return false;
    }
    if f.fract() == 0.0 {
        return true; // a whole number this small is read back exactly: its digits and the ten are exact, the division rounds once
    }
    let room = size * ROOM;
    // not whole: it must not become whole, nor round to another single-precision number
    let single = f as f32;
    let beyond = if (single as f64) < f { single.next_up() } else { single.next_down() };
    let half = (single as f64 + beyond as f64) / 2.0;
    (f - f.round()).abs() > room && (single as f64 == f || (f - half).abs() > room)
}

/// `f` as it is read back from the text it is logged as.
pub(crate) fn reread(f: f64) -> Option<f64> {
    let mut text = [0u8; 32];
    let mut rest = &mut text[..];
    serde_json::to_writer(&mut rest, &f).ok()?;
    let len = 32 - rest.len();
    serde_json::from_slice(&text[..len]).ok()
}

/// A frame as `pack` keeps it, in bytes that are the same before packing and after (`seal::digest`): the numbers of
/// `SCALES` as their steps, any other whole number as itself, any other float to single precision; keys in order; no stake at
/// the top, and no per_bar, which `unpack` works out again.
pub(crate) fn canonical(v: &Value, out: &mut Vec<u8>) {
    walk(v, rules(), 0, None, out);
}

/// floats a last bit off as the reader has them, and None where the text would not be read back (nested too deep, or a
/// float out of range).
pub(crate) fn canonical_reread(v: &Value, out: &mut Vec<u8>) -> Option<()> {
    walk(v, rules(), 0, Some(0), out)
}

/// serde_json reads no text nested deeper than this.
const DEPTH: u8 = 127;

/// `reread`: how many arrays and objects `v` is in, when it is to be taken as read back from its text.
fn walk(v: &Value, rules: &Rules, state: u8, reread_at: Option<u8>, out: &mut Vec<u8>) -> Option<()> {
    let bytes = |tag: u8, b: &[u8], out: &mut Vec<u8>| {
        out.push(tag);
        out.extend_from_slice(&(b.len() as u64).to_le_bytes());
        out.extend_from_slice(b);
    };
    let inside = match reread_at {
        Some(depth) if v.is_array() || v.is_object() => Some(depth.checked_add(1).filter(|d| *d <= DEPTH)?),
        depth => depth,
    };
    match v {
        Value::Null => out.push(0),
        Value::Bool(b) => out.push(1 + *b as u8),
        Value::Number(n) => {
            let scale = rules.scale(state);
            let float = match n.as_f64().filter(|_| n.is_f64()) {
                Some(f) if reread_at.is_some() && !steady(f, scale) => Some(reread(f)?),
                f => f,
            };
            let stepped = match float {
                Some(f) => steps(f, scale),
                None => n.as_i64().filter(|_| scale < 0).and_then(|i| steps(i as f64, scale)),
            };
            let whole = n.as_i64().or_else(|| float.filter(|f| f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64));
            match (stepped, whole, n.as_u64()) {
                (Some(k), _, _) => bytes(3, &k.to_le_bytes(), out),
                (None, Some(i), _) => bytes(4, &i.to_le_bytes(), out),
                (None, None, Some(u)) => bytes(5, &u.to_le_bytes(), out),
                // to single precision: the app reads a float back from text a last bit off now and then (its
                // serde_json is without float_roundtrip), the author's side reads it exactly
                _ => bytes(6, &(float.unwrap_or_default() as f32).to_bits().to_le_bytes(), out),
            }
        }
        Value::String(s) => bytes(7, s.as_bytes(), out),
        Value::Array(list) => {
            bytes(8, &(list.len() as u64).to_le_bytes(), out);
            for x in list {
                walk(x, rules, state, inside, out)?;
            }
        }
        Value::Object(map) => {
            let left_out = if state == 0 { "stake" } else { "per_bar" };
            let leaves = state == 0 || state == rules.ship;
            let kept = map.len() - usize::from(leaves && map.contains_key(left_out));
            bytes(9, &(kept as u64).to_le_bytes(), out);
            // the keys come in order: serde_json's map is a BTreeMap here
            for (key, x) in map {
                if leaves && key == left_out {
                    // not in the bytes, but in the text that has to be read back
                    if inside.is_some() {
                        let len = out.len();
                        walk(x, rules, OFF, inside, out)?;
                        out.truncate(len);
                    }
                    continue;
                }
                bytes(7, key.as_bytes(), out);
                walk(x, rules, rules.next(state, key), inside, out)?;
            }
        }
    }
    Some(())
}

fn varint(mut n: u64, out: &mut Vec<u8>) {
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn read_varint(rest: &mut &[u8]) -> Result<u64> {
    let (mut n, mut shift) = (0, 0);
    loop {
        let (byte, after) = rest.split_first().context("压缩的日志不完整")?;
        *rest = after;
        ensure!(shift < 64, "压缩的日志坏了");
        n |= u64::from(byte & 0x7f) << shift;
        shift += 7;
        if byte & 0x80 == 0 {
            return Ok(n);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PackStep {
    Key(u32),
    At(usize),
    Account(i64),
    Order,
}

#[derive(Default)]
struct PackNode {
    column: Option<usize>,
    kids: Vec<(PackStep, usize)>,
}

struct Packer {
    nodes: Vec<PackNode>,
    keys: Vec<String>,
    key_ids: HashMap<String, u32>,
    paths: Vec<Vec<Step>>,
    scales: Vec<i64>,
    /// Per column: (frame, kind, value), the frames rising.
    cells: Vec<Vec<(usize, u8, i64)>>,
    words: Vec<Value>,
    word_ids: HashMap<Vec<u8>, i64>,
    word_buf: Vec<u8>,
    /// The frame being taken in is the settled one: nothing in it is rounded.
    exact: bool,
}

impl Default for Packer {
    fn default() -> Self {
        Self {
            nodes: vec![PackNode::default()],
            keys: Vec::new(),
            key_ids: HashMap::new(),
            paths: Vec::new(),
            scales: Vec::new(),
            cells: Vec::new(),
            words: Vec::new(),
            word_ids: HashMap::new(),
            word_buf: Vec::new(),
            exact: false,
        }
    }
}

impl Packer {
    fn intern_key(&mut self, key: &str) -> u32 {
        if let Some(&id) = self.key_ids.get(key) {
            return id;
        }
        let id = self.keys.len() as u32;
        let owned = key.to_owned();
        self.keys.push(owned.clone());
        self.key_ids.insert(owned, id);
        id
    }

    fn child(&mut self, node: usize, step: PackStep) -> usize {
        if let Some(&(_, kid)) = self.nodes[node].kids.iter().find(|(s, _)| *s == step) {
            return kid;
        }
        let kid = self.nodes.len();
        self.nodes.push(PackNode::default());
        self.nodes[node].kids.push((step, kid));
        kid
    }

    fn column(&mut self, node: usize, path: &[PackStep], rule: &str) -> usize {
        if let Some(c) = self.nodes[node].column {
            return c;
        }
        let materialized = path
            .iter()
            .map(|s| match *s {
                PackStep::Key(k) => Step::Key(self.keys[k as usize].clone()),
                PackStep::At(i) => Step::At(i),
                PackStep::Account(a) => Step::Account(a),
                PackStep::Order => Step::Order,
            })
            .collect();
        let c = self.paths.len();
        self.paths.push(materialized);
        self.scales.push(scale(rule));
        self.cells.push(Vec::new());
        self.nodes[node].column = Some(c);
        c
    }

    fn word(&mut self, v: &Value) -> i64 {
        self.word_buf.clear();
        if serde_json::to_writer(&mut self.word_buf, v).is_err() {
            self.word_buf.clear();
        }
        if let Some(&id) = self.word_ids.get(&self.word_buf) {
            return id;
        }
        let next = self.words.len() as i64;
        self.words.push(v.clone());
        self.word_ids.insert(self.word_buf.clone(), next);
        next
    }

    fn word_ids_list(&mut self, ids: &[i64]) -> i64 {
        self.word_buf.clear();
        let _ = serde_json::to_writer(&mut self.word_buf, ids);
        if let Some(&id) = self.word_ids.get(&self.word_buf) {
            return id;
        }
        let next = self.words.len() as i64;
        self.words.push(json!(ids));
        self.word_ids.insert(self.word_buf.clone(), next);
        next
    }

    /// Every value of `v`, which `node`/`path` lead to in frame `frame`, into its column.
    fn walk(&mut self, v: &Value, node: usize, path: &mut Vec<PackStep>, rule: &mut String, frame: usize) {
        match v {
            Value::Object(map) if !map.is_empty() => {
                let made = !self.exact && rule == SHIP && derived(map).is_some();
                for (key, x) in map {
                    let len = rule.len();
                    if len > 0 {
                        rule.push('.');
                    }
                    rule.push_str(key);
                    let step = PackStep::Key(self.intern_key(key));
                    let kid = self.child(node, step);
                    path.push(step);
                    if made && key == "per_bar" {
                        let c = self.column(kid, path, rule);
                        self.cells[c].push((frame, DERIVED, 0));
                    } else {
                        self.walk(x, kid, path, rule, frame);
                    }
                    path.pop();
                    rule.truncate(len);
                }
                return;
            }
            Value::Array(list) if !list.is_empty() => {
                let accounts = accounts(list);
                if let Some(ids) = &accounts {
                    let kid = self.child(node, PackStep::Order);
                    path.push(PackStep::Order);
                    let (c, word) = (self.column(kid, path, rule), self.word_ids_list(ids));
                    self.cells[c].push((frame, WORD, word));
                    path.pop();
                }
                for (i, x) in list.iter().enumerate() {
                    let step = accounts.as_ref().map_or(PackStep::At(i), |ids| PackStep::Account(ids[i]));
                    let kid = self.child(node, step);
                    path.push(step);
                    self.walk(x, kid, path, rule, frame);
                    path.pop();
                }
                return;
            }
            _ => {}
        }
        let c = self.column(node, path, rule);
        let scale = self.scales[c];
        let (kind, value) = match v {
            Value::Number(n) if n.is_i64() => {
                let i = n.as_i64().unwrap_or_default();
                steps(i as f64, scale).filter(|_| scale < 0 && !self.exact).map_or((INT, i), |n| (COARSE, n))
            }
            Value::Number(n) if n.is_f64() => {
                let f = n.as_f64().unwrap_or_default();
                steps(f, scale).filter(|_| !self.exact).map_or((FLOAT, f.to_bits() as i64), |n| (SCALED, n))
            }
            _ => (WORD, self.word(v)),
        };
        self.cells[c].push((frame, kind, value));
    }
}

/// The accounts of an array whose elements are all objects with one, no two the same.
fn accounts(list: &[Value]) -> Option<Vec<i64>> {
    let ids: Vec<i64> = list.iter().map(|x| x.as_object()?.get("account")?.as_i64()).collect::<Option<_>>()?;
    let unique = if ids.len() <= 32 {
        (0..ids.len()).all(|i| !ids[i + 1..].contains(&ids[i]))
    } else {
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.windows(2).all(|w| w[0] != w[1])
    };
    unique.then_some(ids)
}

/// Whether `frame` is the one `history::Settler` closes a log with.
fn settled(frame: &Value) -> bool {
    frame["live"]["settled"] == true
}

/// The log `jsonl` (`serve`'s: the battle on the first line, then a frame a line) packed. Lines after the first that are
/// not JSON (one cut off when the program was killed) are left out: no reader takes them for frames either.
pub fn pack(jsonl: &[u8]) -> Result<Vec<u8>> {
    let mut lines = jsonl.split(|b| *b == b'\n');
    let head = lines.next().unwrap_or_default();
    ensure!(head.len() <= MAX_HEAD && jsonl.len() <= MAX_OUT, "日志太大");
    let (mut packer, mut frames, mut path, mut rule) = (Packer::default(), 0, Vec::new(), String::new());
    for frame in lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok()) {
        packer.exact = settled(&frame);
        packer.walk(&frame, 0, &mut path, &mut rule, frames);
        frames += 1;
    }
    let step = |s: &Step| match s {
        Step::Key(k) => json!(k),
        Step::At(i) => json!(i),
        Step::Account(a) => json!([a]),
        Step::Order => Value::Null,
    };
    let meta = Meta { frames, paths: packer.paths.iter().map(|p| p.iter().map(step).collect()).collect(), scales: packer.scales, words: packer.words };
    let meta = serde_json::to_vec(&meta)?;
    // column after column, a cell per frame: what does not change is a long run of zeros
    let cells = packer.cells.len().checked_mul(frames).filter(|n| *n <= MAX_CELLS).context("日志列数过多")?;
    let (mut kinds, mut changes) = (vec![ABSENT; cells], vec![0i64; cells]);
    for (c, cells) in packer.cells.iter().enumerate() {
        let mut last = 0i64;
        for &(frame, kind, value) in cells {
            (kinds[c * frames + frame], changes[c * frames + frame]) = (kind, value.wrapping_sub(last));
            last = value;
        }
    }
    // the kinds as (kind, how many more of it); the changes as zigzag varints, a zero followed by how many more zeros
    let (mut runs, mut values) = (Vec::new(), Vec::new());
    for run in kinds.chunk_by(|a, b| a == b) {
        runs.push(run[0]);
        varint(run.len() as u64 - 1, &mut runs);
    }
    for run in changes.chunk_by(|a, b| *a == 0 && *b == 0) {
        varint(((run[0] << 1) ^ (run[0] >> 63)) as u64, &mut values);
        if run[0] == 0 {
            varint(run.len() as u64 - 1, &mut values);
        }
    }
    let mut raw = Vec::new();
    if let Some((head_stripped, obs_cols)) = obs_cols::encode(head) {
        raw.extend_from_slice(MAGIC_V2);
        for chunk in [&head_stripped, &obs_cols, &meta, &runs] {
            raw.extend_from_slice(&u32::try_from(chunk.len())?.to_le_bytes());
            raw.extend_from_slice(chunk);
        }
    } else {
        raw.extend_from_slice(MAGIC);
        for chunk in [head, &meta, &runs] {
            raw.extend_from_slice(&u32::try_from(chunk.len())?.to_le_bytes());
            raw.extend_from_slice(chunk);
        }
    }
    raw.extend_from_slice(&values);
    compress(&raw)
}

fn compress(raw: &[u8]) -> Result<Vec<u8>> {
    let mut enc = zstd::stream::Encoder::new(Vec::new(), ZSTD_LEVEL)?;
    enc.include_checksum(true)?;
    enc.write_all(raw)?;
    Ok(enc.finish()?)
}

enum Decompress<R: Read> {
    Gz(GzDecoder<std::io::Chain<Cursor<[u8; 4]>, R>>),
    Zstd(zstd::stream::read::Decoder<'static, BufReader<std::io::Chain<Cursor<[u8; 4]>, R>>>),
}

impl<R: Read> Read for Decompress<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Gz(d) => d.read(buf),
            Self::Zstd(d) => d.read(buf),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    V1,
    V2,
}

/// The first line of a packed log, without reading the rest.
pub fn head(packed: impl Read) -> Result<Vec<u8>> {
    let (mut reader, format, head_len) = head_reader(packed)?;
    let mut head = Vec::new();
    (&mut reader).take(head_len as u64).read_to_end(&mut head)?;
    ensure!(head.len() == head_len, "压缩的日志不完整");
    if format == Format::V1 {
        return Ok(head);
    }
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).context("压缩的日志不完整")?;
    let obs_len = u32::from_le_bytes(len_buf) as usize;
    ensure!(obs_len <= MAX_HEAD, "压缩的日志太大");
    let mut obs_cols = Vec::new();
    (&mut reader).take(obs_len as u64).read_to_end(&mut obs_cols)?;
    ensure!(obs_cols.len() == obs_len, "压缩的日志不完整");
    obs_cols::reconstruct(&head, &obs_cols)
}

fn head_reader<R: Read>(mut packed: R) -> Result<(Decompress<R>, Format, usize)> {
    let mut prefix = [0u8; 4];
    packed.read_exact(&mut prefix).context("压缩的日志不完整")?;
    let chained = Cursor::new(prefix).chain(packed);
    let mut dec = match prefix {
        [0x1f, 0x8b, ..] => Decompress::Gz(GzDecoder::new(chained)),
        [0x28, 0xb5, 0x2f, 0xfd] => Decompress::Zstd(zstd::stream::read::Decoder::with_buffer(BufReader::with_capacity(256, chained))?),
        _ => bail!("不是压缩的日志"),
    };
    let mut start = [0; MAGIC.len() + 4];
    dec.read_exact(&mut start).context("压缩的日志不完整")?;
    let (magic, len) = start.split_at(MAGIC.len());
    let format = if magic == MAGIC {
        Format::V1
    } else if magic == MAGIC_V2 {
        Format::V2
    } else {
        bail!("不是压缩的日志");
    };
    let len = u32::from_le_bytes(len.try_into()?) as usize;
    ensure!(len <= MAX_HEAD, "压缩的日志太大");
    Ok((dec, format, len))
}

/// Listing only. Like head(), this is a preview, never a validation for uploads or file changes.
pub(crate) fn listing_head(packed: impl Read) -> Result<Value> {
    use std::io::BufRead;
    const EXTRA: &[u8] = b",\"research\":{";
    let (dec, _, head_len) = head_reader(packed)?;
    let mut reader = BufReader::with_capacity(256, dec.take(head_len as u64));
    let mut line = Vec::new();
    let mut nested = false;
    while reader.read_until(b'{', &mut line)? > 0 {
        if line.ends_with(EXTRA) {
            line.truncate(line.len() - EXTRA.len());
            line.push(b'}');
            if let Ok(head) = serde_json::from_slice::<Value>(&line) {
                if head["battle"].is_object() && head.get("seats").is_some() {
                    return Ok(head);
                }
            }
            // One nested key is harmless. With more, read the full line rather
            // than repeatedly reparsing a growing prefix of an untrusted log.
            line.pop();
            line.extend_from_slice(EXTRA);
            if nested {
                reader.read_to_end(&mut line)?;
                break;
            }
            nested = true;
        }
    }
    ensure!(reader.get_ref().limit() == 0, "压缩的日志不完整");
    Ok(serde_json::from_slice(&line)?)
}

/// Where a path leads in the frames: a value in some (`leaf`), an array of players in some (`order`), an object or an
/// array of what `kids` lead to in the others.
#[derive(Default)]
struct Node {
    /// `"key":` when the step here is a key.
    label: Vec<u8>,
    leaf: Option<usize>,
    order: Option<usize>,
    /// For a per_bar: the columns of the same ship's dp and hp.
    from: Option<(usize, usize)>,
    /// Keys first, in the order `serde_json` writes them, then positions.
    kids: Vec<(Step, usize)>,
}

struct Unpacker {
    frames: usize,
    scales: Vec<i64>,
    /// Each word as JSON, and as the accounts of an array when it is that.
    words: Vec<(String, Vec<i64>)>,
    kinds: Vec<u8>,
    values: Vec<i64>,
    nodes: Vec<Node>,
}

impl Unpacker {
    /// Writes what node `n` is in frame `t`; false, with nothing written, when it is not in that frame.
    fn write(&self, n: usize, t: usize, out: &mut Vec<u8>) -> Result<bool> {
        ensure!(out.len() <= MAX_OUT, "压缩的日志太大");
        let node = &self.nodes[n];
        let cell = |c: usize| (self.kinds[c * self.frames + t], self.values[c * self.frames + t]);
        // serde_json writes a float as it does inside a `Value`: 1.0, not 1
        let float = |f: f64, out: &mut Vec<u8>| -> Result<bool> {
            let ok = serde_json::to_writer(&mut *out, &f).is_ok();
            ensure!(out.len() <= MAX_OUT, "压缩的日志太大");
            Ok(ok)
        };
        if let Some(c) = node.leaf {
            match cell(c) {
                (INT, v) => {
                    let ok = write!(out, "{v}").is_ok();
                    ensure!(out.len() <= MAX_OUT, "压缩的日志太大");
                    return Ok(ok);
                }
                (COARSE, v) => {
                    let ok = write!(out, "{}", v.wrapping_mul(-self.scales[c])).is_ok();
                    ensure!(out.len() <= MAX_OUT, "压缩的日志太大");
                    return Ok(ok);
                }
                (SCALED, v) => return float(back(v, self.scales[c]), out),
                (FLOAT, v) => return float(f64::from_bits(v as u64), out),
                (DERIVED, _) => {
                    return match node.from {
                        Some((dp, hp)) => float(per_bar(cell(dp).1, cell(hp).1), out),
                        None => Ok(false),
                    };
                }
                (WORD, v) => {
                    let word = self.words[v as usize].0.as_bytes();
                    ensure!(out.len().saturating_add(word.len()) <= MAX_OUT, "压缩的日志太大");
                    out.extend_from_slice(word);
                    return Ok(true);
                }
                _ => {}
            }
        }
        if let Some((WORD, word)) = node.order.map(cell) {
            ensure!(out.len().saturating_add(1) <= MAX_OUT, "压缩的日志太大");
            out.push(b'[');
            for (i, account) in self.words[word as usize].1.iter().enumerate() {
                if i > 0 {
                    ensure!(out.len().saturating_add(1) <= MAX_OUT, "压缩的日志太大");
                    out.push(b',');
                }
                let kid = node.kids.iter().find(|(step, _)| *step == Step::Account(*account));
                let wrote = match kid {
                    Some((_, kid)) => self.write(*kid, t, out)?,
                    None => false,
                };
                if !wrote {
                    ensure!(out.len().saturating_add(4) <= MAX_OUT, "压缩的日志太大");
                    out.extend_from_slice(b"null"); // not from `pack`: every element has its account at least
                }
            }
            ensure!(out.len().saturating_add(1) <= MAX_OUT, "压缩的日志太大");
            out.push(b']');
            return Ok(true);
        }
        // an object of the keys this frame has, else an array of the positions it has
        let start = out.len();
        for (open, close) in [(b'{', b'}'), (b'[', b']')] {
            ensure!(out.len().saturating_add(1) <= MAX_OUT, "压缩的日志太大");
            out.push(open);
            let mut any = false;
            for (step, kid) in &node.kids {
                if matches!(step, Step::Account(_)) || matches!(step, Step::Key(_)) != (open == b'{') {
                    continue;
                }
                let mark = out.len();
                if any {
                    ensure!(out.len().saturating_add(1) <= MAX_OUT, "压缩的日志太大");
                    out.push(b',');
                }
                let label = &self.nodes[*kid].label;
                ensure!(out.len().saturating_add(label.len()) <= MAX_OUT, "压缩的日志太大");
                out.extend_from_slice(label);
                if self.write(*kid, t, out)? {
                    any = true;
                } else {
                    out.truncate(mark);
                }
            }
            if any {
                ensure!(out.len().saturating_add(1) <= MAX_OUT, "压缩的日志太大");
                out.push(close);
                return Ok(true);
            }
            out.truncate(start);
        }
        Ok(false)
    }
}

fn inflate(packed: &[u8]) -> Result<Vec<u8>> {
    let mut raw = Vec::new();
    match packed.get(..4) {
        Some([0x28, 0xb5, 0x2f, 0xfd]) => {
            zstd::stream::read::Decoder::with_buffer(packed)?
                .take(MAX_RAW + 1)
                .read_to_end(&mut raw)
                .context("压缩的日志不完整或者坏了")?;
        }
        Some([0x1f, 0x8b, ..]) => {
            GzDecoder::new(packed).take(MAX_RAW + 1).read_to_end(&mut raw).context("压缩的日志不完整或者坏了")?;
        }
        _ => bail!("压缩的日志不完整或者坏了"),
    }
    ensure!(raw.len() as u64 <= MAX_RAW, "压缩的日志太大");
    Ok(raw)
}

fn split_head_and_frames(raw: &[u8]) -> Result<(Vec<u8>, &[u8])> {
    let (format, mut rest) = if let Some(after) = raw.strip_prefix(MAGIC) {
        (Format::V1, after)
    } else if let Some(after) = raw.strip_prefix(MAGIC_V2) {
        (Format::V2, after)
    } else {
        bail!("不是压缩的日志");
    };
    let mut take_chunk = || -> Result<&[u8]> {
        let (len, after) = rest.split_first_chunk::<4>().context("压缩的日志不完整")?;
        let len = u32::from_le_bytes(*len) as usize;
        ensure!(after.len() >= len, "压缩的日志不完整");
        let (chunk, after) = after.split_at(len);
        rest = after;
        Ok(chunk)
    };
    let head_part = take_chunk()?;
    ensure!(head_part.len() <= MAX_HEAD, "压缩的日志太大");
    let head = if format == Format::V2 {
        let obs_cols = take_chunk()?;
        obs_cols::reconstruct(head_part, obs_cols)?
    } else {
        head_part.to_vec()
    };
    Ok((head, rest))
}

/// Recompress only for an oversize upload. Copy the original frame streams verbatim:
/// a second quantization pass would risk changing what the stakes cover.
pub(crate) fn with_head(packed: &[u8], original: &[u8], replacement: &[u8]) -> Result<Vec<u8>> {
    let raw = inflate(packed)?;
    let (old_head, frames) = split_head_and_frames(&raw)?;
    ensure!(old_head == original && original.len() <= MAX_HEAD && replacement.len() < original.len(), "日志首行不匹配");
    let mut out = Vec::with_capacity(raw.len());
    if let Some((head_stripped, obs_cols)) = obs_cols::encode(replacement) {
        out.extend_from_slice(MAGIC_V2);
        for chunk in [&head_stripped, &obs_cols] {
            out.extend_from_slice(&u32::try_from(chunk.len())?.to_le_bytes());
            out.extend_from_slice(chunk);
        }
    } else {
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&u32::try_from(replacement.len())?.to_le_bytes());
        out.extend_from_slice(replacement);
    }
    out.extend_from_slice(frames);
    compress(&out)
}

/// The JSONL a packed log was made from (see `pack`). An error for one that is cut off or damaged: the outer frame
/// carries a checksum.
pub fn unpack(packed: &[u8]) -> Result<Vec<u8>> {
    let raw = inflate(packed)?;
    let (head, mut rest) = split_head_and_frames(&raw)?;
    let mut chunk = || {
        let (len, after) = rest.split_first_chunk::<4>().context("压缩的日志不完整")?;
        let len = u32::from_le_bytes(*len) as usize;
        ensure!(after.len() >= len, "压缩的日志不完整");
        let (chunk, after) = after.split_at(len);
        rest = after;
        Ok(chunk)
    };
    let (meta, mut runs) = (chunk()?, chunk()?);
    let meta: Meta = serde_json::from_slice(meta)?;
    let (columns, frames) = (meta.paths.len(), meta.frames);
    // no real log comes near this: 600 columns by 2,000 frames
    let cells = columns.checked_mul(frames).filter(|n| *n <= MAX_CELLS).context("压缩的日志坏了")?;
    ensure!(meta.scales.len() == columns, "压缩的日志坏了");
    let (mut kinds, mut values) = (Vec::new(), Vec::new());
    while let Some((kind, after)) = runs.split_first() {
        runs = after;
        let extra = read_varint(&mut runs)?;
        ensure!(*kind <= DERIVED && extra < (cells - kinds.len()) as u64, "压缩的日志坏了");
        kinds.resize(kinds.len() + extra as usize + 1, *kind);
    }
    while !rest.is_empty() {
        let zigzag = read_varint(&mut rest)?;
        let extra = if zigzag == 0 { read_varint(&mut rest)? } else { 0 };
        ensure!(extra < (cells - values.len()) as u64, "压缩的日志坏了");
        values.resize(values.len() + extra as usize + 1, (zigzag >> 1) as i64 ^ -((zigzag & 1) as i64));
    }
    ensure!(kinds.len() == cells && values.len() == cells, "压缩的日志坏了");
    for column in values.chunks_mut(frames.max(1)) {
        let mut last = 0i64;
        for v in column {
            last = last.wrapping_add(*v);
            *v = last;
        }
    }
    let words = 0..meta.words.len() as i64;
    ensure!(kinds.iter().zip(&values).all(|(kind, v)| *kind != WORD || words.contains(v)), "压缩的日志坏了");

    let mut nodes = vec![Node::default()];
    for (c, path) in meta.paths.iter().enumerate() {
        ensure!(path.len() <= MAX_DEPTH, "压缩的日志坏了");
        let mut n = 0;
        for step in path {
            let step = match step {
                Value::String(key) => Step::Key(key.clone()),
                Value::Number(i) => Step::At(i.as_u64().context("压缩的日志坏了")? as usize),
                Value::Array(a) => Step::Account(a.first().and_then(Value::as_i64).context("压缩的日志坏了")?),
                _ => Step::Order,
            };
            n = match nodes[n].kids.iter().find(|(s, _)| *s == step) {
                Some((_, kid)) => *kid,
                None => {
                    let label = if let Step::Key(key) = &step { format!("{}:", json!(key)).into_bytes() } else { Vec::new() };
                    nodes.push(Node { label, ..Node::default() });
                    let kid = nodes.len() - 1;
                    nodes[n].kids.push((step, kid));
                    kid
                }
            };
        }
        nodes[n].leaf = Some(c);
    }
    for n in 0..nodes.len() {
        // the order is a value of the array's own node, not a place in it
        if let Some(i) = nodes[n].kids.iter().position(|(step, _)| *step == Step::Order) {
            let (_, kid) = nodes[n].kids.remove(i);
            nodes[n].order = nodes[kid].leaf;
        }
        nodes[n].kids.sort();
        let kid = |key: &str| nodes[n].kids.iter().find(|(step, _)| *step == Step::Key(key.into())).map(|(_, kid)| *kid);
        if let (Some(made), Some(dp), Some(hp)) = (kid("per_bar"), kid("dp").and_then(|k| nodes[k].leaf), kid("hp").and_then(|k| nodes[k].leaf)) {
            nodes[made].from = Some((dp, hp));
        }
    }
    let words = meta.words.iter().map(|w| (w.to_string(), w.as_array().into_iter().flatten().filter_map(Value::as_i64).collect())).collect();
    let unpacker = Unpacker { frames, scales: meta.scales, words, kinds, values, nodes };
    let mut out = head.to_vec();
    out.push(b'\n');
    ensure!(out.len() <= MAX_OUT, "压缩的日志太大");
    for t in 0..frames {
        ensure!(unpacker.write(0, t, &mut out)?, "压缩的日志坏了");
        out.push(b'\n');
        ensure!(out.len() <= MAX_OUT, "压缩的日志太大");
    }
    Ok(out)
}

/// An error unless `unpacked` holds what `jsonl` does: the same first line, then frame for frame the same values, the
/// numbers of `SCALES` rounded to their step (see `pack`). Floats may differ by what reading them back from text adds.
pub fn same(jsonl: &[u8], unpacked: &[u8]) -> Result<()> {
    fn rounded(v: &mut Value, rule: &mut String) {
        match v {
            Value::Object(map) => {
                // from the dp and hp as logged; on the 0.001 grid, so the rounding below leaves it as it is
                if let Some(made) = derived(map).filter(|_| rule == SHIP) {
                    map["per_bar"] = json!(made);
                }
                for (key, x) in map {
                    let len = rule.len();
                    if len > 0 {
                        rule.push('.');
                    }
                    rule.push_str(key);
                    rounded(x, rule);
                    rule.truncate(len);
                }
            }
            Value::Array(list) => list.iter_mut().for_each(|x| rounded(x, rule)),
            Value::Number(n) => {
                let scale = scale(rule);
                let coarse = n.as_i64().filter(|_| scale < 0).and_then(|i| steps(i as f64, scale)).map(|n| json!(n.wrapping_mul(-scale)));
                let scaled = n.as_f64().filter(|_| n.is_f64()).and_then(|f| steps(f, scale)).map(|n| json!(back(n, scale)));
                if let Some(r) = coarse.or(scaled) {
                    *v = r;
                }
            }
            _ => {}
        }
    }
    fn alike(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) if x.is_f64() && y.is_f64() => {
                let (x, y) = (x.as_f64().unwrap_or_default(), y.as_f64().unwrap_or_default());
                (x - y).abs() <= 1e-12 * x.abs().max(1.0)
            }
            (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| alike(x, y)),
            (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().zip(y).all(|((j, x), (k, y))| j == k && alike(x, y)),
            _ => a == b,
        }
    }
    let (mut a, mut b) = (jsonl.split(|c| *c == b'\n'), unpacked.split(|c| *c == b'\n'));
    ensure!(a.next() == b.next(), "第一行不一样");
    let mut b = b.filter(|l| !l.is_empty());
    for (n, mut want) in a.filter_map(|l| serde_json::from_slice::<Value>(l).ok()).enumerate() {
        if !settled(&want) {
            rounded(&mut want, &mut String::new());
        }
        let got: Value = serde_json::from_slice(b.next().with_context(|| format!("只有 {n} 帧"))?)?;
        if !alike(&want, &got) {
            bail!("第 {} 帧不一样", n + 1);
        }
    }
    ensure!(b.next().is_none(), "多出了帧");
    Ok(())
}

/// Selective extraction mode for `extract_mode` (avoids expanding high-density channels unless requested).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtractMode {
    /// Identical to `unpack`: full head (including reconstructed `obs_cols`) and every frame.
    Full,
    /// Head stripped of high-density `research.observations` / `research.inputs`, plus every frame.
    Legacy,
    /// Only the stripped head line (battle, seats, lightweight metadata), skipping `obs_cols` and frames.
    HeadOnly,
    /// High-density research payload only (full `research` with `obs_cols` reconstructed + final `research_labels`),
    /// skipping all repetitive per-second `live` frames.
    ObsOnly,
}

/// Compact per-battle summary extracted directly from columnar `PRLOG1`/`PRLOG2` streams without reconstructing JSONL.
#[derive(Clone, Debug, Serialize)]
pub struct FastSummary {
    pub format: &'static str,
    pub has_obs_cols: bool,
    pub obs_cols_bytes: usize,
    pub head_stripped_bytes: usize,
    pub frames: usize,
    pub has_legacy_places: bool,
    pub duration_sec: Option<i64>,
    pub my_team: Option<i64>,
    pub has_settled: bool,
    pub pre: Option<f64>,
    pub with: Option<f64>,
    pub without: Option<f64>,
    pub margin: Option<f64>,
    pub p5: Option<f64>,
    pub p8: Option<f64>,
    pub p10: Option<f64>,
    pub p12: Option<f64>,
    pub last_p: Option<f64>,
    pub last_score: Option<[i64; 2]>,
    pub first_1000_sec: Option<i64>,
    pub first_1000_team: Option<u8>,
    pub first_0_sec: Option<i64>,
    pub first_0_team: Option<u8>,
    pub native_result: Option<String>,
    pub native_result_source: Option<String>,
    pub arena_id: Option<String>,
    pub game_version: Option<String>,
    pub start_utc: Option<i64>,
    pub scenario: Option<String>,
    pub winner_team: Option<i64>,
}

/// Output of `inspect_fast`: compact frame summary plus the raw head bytes (`head_stripped` for PRLOG2, `head` for PRLOG1).
pub struct FastInspect {
    pub summary: FastSummary,
    pub head_stripped: Vec<u8>,
}

fn split_raw_chunks(raw: &[u8]) -> Result<(Format, &[u8], &[u8], &[u8])> {
    let (format, mut rest) = if let Some(after) = raw.strip_prefix(MAGIC) {
        (Format::V1, after)
    } else if let Some(after) = raw.strip_prefix(MAGIC_V2) {
        (Format::V2, after)
    } else {
        bail!("不是压缩的日志");
    };
    let mut take_chunk = || -> Result<&[u8]> {
        let (len, after) = rest.split_first_chunk::<4>().context("压缩的日志不完整")?;
        let len = u32::from_le_bytes(*len) as usize;
        ensure!(after.len() >= len, "压缩的日志不完整");
        let (chunk, after) = after.split_at(len);
        rest = after;
        Ok(chunk)
    };
    let head_part = take_chunk()?;
    ensure!(head_part.len() <= MAX_HEAD, "压缩的日志太大");
    let obs_cols = if format == Format::V2 { take_chunk()? } else { &[][..] };
    Ok((format, head_part, obs_cols, rest))
}

fn decode_columns(frames_rest: &[u8]) -> Result<(Meta, Vec<u8>, Vec<i64>)> {
    let mut rest = frames_rest;
    let mut chunk = || {
        let (len, after) = rest.split_first_chunk::<4>().context("压缩的日志不完整")?;
        let len = u32::from_le_bytes(*len) as usize;
        ensure!(after.len() >= len, "压缩的日志不完整");
        let (chunk, after) = after.split_at(len);
        rest = after;
        Ok(chunk)
    };
    let (meta_bytes, mut runs) = (chunk()?, chunk()?);
    let meta: Meta = serde_json::from_slice(meta_bytes)?;
    let (columns, frames) = (meta.paths.len(), meta.frames);
    let cells = columns.checked_mul(frames).filter(|n| *n <= MAX_CELLS).context("压缩的日志坏了")?;
    ensure!(meta.scales.len() == columns, "压缩的日志坏了");
    let (mut kinds, mut values) = (Vec::with_capacity(cells), Vec::with_capacity(cells));
    while let Some((kind, after)) = runs.split_first() {
        runs = after;
        let extra = read_varint(&mut runs)?;
        ensure!(*kind <= DERIVED && extra < (cells - kinds.len()) as u64, "压缩的日志坏了");
        kinds.resize(kinds.len() + extra as usize + 1, *kind);
    }
    while !rest.is_empty() {
        let zigzag = read_varint(&mut rest)?;
        let extra = if zigzag == 0 { read_varint(&mut rest)? } else { 0 };
        ensure!(extra < (cells - values.len()) as u64, "压缩的日志坏了");
        values.resize(values.len() + extra as usize + 1, (zigzag >> 1) as i64 ^ -((zigzag & 1) as i64));
    }
    ensure!(kinds.len() == cells && values.len() == cells, "压缩的日志坏了");
    Ok((meta, kinds, values))
}

fn prefix_sum_col(values: &mut [i64], col: usize, frames: usize) {
    let start = col * frames;
    let mut last = 0i64;
    for v in &mut values[start..start + frames] {
        last = last.wrapping_add(*v);
        *v = last;
    }
}

fn cell_f64(kinds: &[u8], values: &[i64], scales: &[i64], col: usize, frames: usize, t: usize) -> Option<f64> {
    let i = col * frames + t;
    match kinds[i] {
        SCALED => Some(back(values[i], scales[col])),
        FLOAT => Some(f64::from_bits(values[i] as u64)),
        INT => Some(values[i] as f64),
        COARSE => Some(values[i].wrapping_mul(-scales[col]) as f64),
        _ => None,
    }
}

fn cell_i64(kinds: &[u8], values: &[i64], scales: &[i64], col: usize, frames: usize, t: usize) -> Option<i64> {
    let i = col * frames + t;
    match kinds[i] {
        INT => Some(values[i]),
        COARSE => Some(values[i].wrapping_mul(-scales[col])),
        SCALED => Some(back(values[i], scales[col]).round() as i64),
        FLOAT => Some(f64::from_bits(values[i] as u64).round() as i64),
        _ => None,
    }
}

fn cell_word<'a>(kinds: &[u8], values: &[i64], words: &'a [Value], col: usize, frames: usize, t: usize) -> Option<&'a Value> {
    let i = col * frames + t;
    if kinds[i] == WORD {
        usize::try_from(values[i]).ok().and_then(|idx| words.get(idx))
    } else {
        None
    }
}

fn path_eq(path: &[Value], want: &[&str]) -> bool {
    path.len() == want.len() && path.iter().zip(want).all(|(v, w)| v.as_str() == Some(*w))
}

/// Fast columnar inspection: skips `obs_cols` reconstruction and only scans scalar summary columns.
pub fn inspect_fast(packed: &[u8]) -> Result<FastInspect> {
    let raw = inflate(packed)?;
    let (format, head_part, obs_cols, frames_rest) = split_raw_chunks(&raw)?;
    let (meta, kinds, mut values) = decode_columns(frames_rest)?;
    let frames = meta.frames;

    let mut col_sec = None;
    let mut col_p = None;
    let mut col_my_team = None;
    let mut col_with = None;
    let mut col_without = None;
    let mut col_margin = None;
    let mut col_s0 = None;
    let mut col_s1 = None;
    let mut col_settled = None;
    let mut col_result = None;
    let mut col_rl = None;
    let mut has_legacy_places = false;

    for (c, path) in meta.paths.iter().enumerate() {
        if path.len() >= 2 && path[0].as_str() == Some("live") && path[1].as_str() == Some("places") {
            has_legacy_places = true;
            continue;
        }
        if path_eq(path, &["live", "sec"]) {
            col_sec = Some(c);
        } else if path_eq(path, &["live", "p"]) {
            col_p = Some(c);
        } else if path_eq(path, &["live", "my_team"]) {
            col_my_team = Some(c);
        } else if path_eq(path, &["live", "own", "with"]) {
            col_with = Some(c);
        } else if path_eq(path, &["live", "own", "without"]) {
            col_without = Some(c);
        } else if path_eq(path, &["live", "own", "margin"]) {
            col_margin = Some(c);
        } else if path_eq(path, &["live", "settled"]) {
            col_settled = Some(c);
        } else if path_eq(path, &["live", "result"]) {
            col_result = Some(c);
        } else if path_eq(path, &["research_labels"]) {
            col_rl = Some(c);
        } else if path.len() == 3 && path[0].as_str() == Some("live") && path[1].as_str() == Some("score") {
            if path[2].as_u64() == Some(0) {
                col_s0 = Some(c);
            } else if path[2].as_u64() == Some(1) {
                col_s1 = Some(c);
            }
        }
    }

    for col in [col_sec, col_p, col_my_team, col_with, col_without, col_margin, col_s0, col_s1, col_settled, col_result, col_rl].into_iter().flatten() {
        prefix_sum_col(&mut values, col, frames);
    }

    let mut duration_sec: Option<i64> = None;
    let mut my_team: Option<i64> = None;
    let mut has_settled = false;
    let mut pre: Option<f64> = None;
    let mut with: Option<f64> = None;
    let mut without: Option<f64> = None;
    let mut margin: Option<f64> = None;
    let mut p5: Option<f64> = None;
    let mut p8: Option<f64> = None;
    let mut p10: Option<f64> = None;
    let mut p12: Option<f64> = None;
    let mut last_p: Option<f64> = None;
    let mut last_score: Option<[i64; 2]> = None;
    let mut first_1000_sec: Option<i64> = None;
    let mut first_1000_team: Option<u8> = None;
    let mut first_0_sec: Option<i64> = None;
    let mut first_0_team: Option<u8> = None;
    let mut live_result: Option<String> = None;

    for t in 0..frames {
        let settled_here = col_settled.and_then(|c| cell_word(&kinds, &values, &meta.words, c, frames, t)).and_then(Value::as_bool).unwrap_or(false);
        if settled_here {
            has_settled = true;
        }
        if let Some(res) = col_result.and_then(|c| cell_word(&kinds, &values, &meta.words, c, frames, t)).and_then(Value::as_str) {
            live_result = Some(res.to_string());
        }
        if let Some(mt) = col_my_team.and_then(|c| cell_i64(&kinds, &values, &meta.scales, c, frames, t)) {
            my_team = Some(mt);
        }
        if let Some(w) = col_with.and_then(|c| cell_f64(&kinds, &values, &meta.scales, c, frames, t)) {
            with = Some(w);
        }
        if let Some(wo) = col_without.and_then(|c| cell_f64(&kinds, &values, &meta.scales, c, frames, t)) {
            without = Some(wo);
        }
        if let Some(m) = col_margin.and_then(|c| cell_f64(&kinds, &values, &meta.scales, c, frames, t)) {
            margin = Some(m);
        }
        let sec = col_sec.and_then(|c| cell_i64(&kinds, &values, &meta.scales, c, frames, t));
        if let Some(s) = sec {
            if duration_sec.is_none_or(|d| s > d) {
                duration_sec = Some(s);
            }
        }
        if let Some(p) = col_p.and_then(|c| cell_f64(&kinds, &values, &meta.scales, c, frames, t)) {
            if !settled_here {
                last_p = Some(p);
                if let Some(s) = sec {
                    if s < 120 {
                        pre = Some(p);
                    }
                    if p5.is_none() && s >= 300 {
                        p5 = Some(p);
                    }
                    if p8.is_none() && s >= 480 {
                        p8 = Some(p);
                    }
                    if p10.is_none() && s >= 600 {
                        p10 = Some(p);
                    }
                    if p12.is_none() && s >= 720 {
                        p12 = Some(p);
                    }
                }
            }
        }
        if let (Some(s0), Some(s1)) = (
            col_s0.and_then(|c| cell_i64(&kinds, &values, &meta.scales, c, frames, t)),
            col_s1.and_then(|c| cell_i64(&kinds, &values, &meta.scales, c, frames, t)),
        ) {
            last_score = Some([s0, s1]);
            if let Some(s) = sec {
                if first_1000_sec.is_none() && (s0 >= 1000 || s1 >= 1000) && s0 != s1 {
                    first_1000_sec = Some(s);
                    first_1000_team = Some(if s0 >= 1000 { 0 } else { 1 });
                }
                if first_0_sec.is_none() && s > 30 && (s0 <= 0 || s1 <= 0) && s0 != s1 {
                    first_0_sec = Some(s);
                    first_0_team = Some(if s0 <= 0 { 1 } else { 0 });
                }
            }
        }
    }

    let mut native_result = live_result;
    let mut native_result_source = native_result.as_ref().map(|_| "native".to_string());
    let mut arena_id = None;
    let mut game_version = None;
    let mut start_utc = None;
    let mut scenario = None;
    let mut winner_team = None;

    if let Some(c) = col_rl {
        for t in (0..frames).rev() {
            if let Some(rl) = cell_word(&kinds, &values, &meta.words, c, frames, t) {
                let parsed;
                let obj = match rl {
                    Value::Object(m) => Some(m),
                    Value::String(s) => {
                        parsed = serde_json::from_str::<Value>(s).ok();
                        parsed.as_ref().and_then(Value::as_object)
                    }
                    _ => None,
                };
                if let Some(obj) = obj {
                    if let Some(bm) = obj.get("battle_meta").and_then(Value::as_object) {
                        arena_id = bm.get("arena_unique_id").and_then(Value::as_str).map(str::to_string);
                        game_version = bm.get("game_version_exe").and_then(Value::as_str).map(str::to_string);
                        start_utc = bm.get("start_utc").and_then(Value::as_i64);
                        scenario = bm.get("scenario").and_then(Value::as_str).map(str::to_string);
                    }
                    if let Some(res_obj) = obj.get("results").and_then(Value::as_object) {
                        winner_team = res_obj.get("winner_team").and_then(Value::as_i64);
                        if native_result.is_none() {
                            if let Some(r) = res_obj.get("result").and_then(Value::as_str) {
                                native_result = Some(r.to_string());
                                native_result_source = Some(
                                    res_obj.get("result_source").and_then(Value::as_str).unwrap_or("research_labels").to_string(),
                                );
                            }
                        }
                    } else if native_result.is_none() {
                        if let Some(r) = obj.get("result").and_then(Value::as_str) {
                            native_result = Some(r.to_string());
                            native_result_source = Some("research_labels".to_string());
                        }
                    }
                    break;
                }
            }
        }
    }

    Ok(FastInspect {
        summary: FastSummary {
            format: if format == Format::V2 { "PRLOG2" } else { "PRLOG1" },
            has_obs_cols: !obs_cols.is_empty(),
            obs_cols_bytes: obs_cols.len(),
            head_stripped_bytes: head_part.len(),
            frames,
            has_legacy_places,
            duration_sec,
            my_team,
            has_settled,
            pre,
            with,
            without,
            margin,
            p5,
            p8,
            p10,
            p12,
            last_p,
            last_score,
            first_1000_sec,
            first_1000_team,
            first_0_sec,
            first_0_team,
            native_result,
            native_result_source,
            arena_id,
            game_version,
            start_utc,
            scenario,
            winner_team,
        },
        head_stripped: head_part.to_vec(),
    })
}

/// Remove high-density `research.observations` and `research.inputs` from a head JSON line, returning
/// `(stripped_value, has_research, had_high_density_in_head)`.
pub fn strip_high_density_head(head_bytes: &[u8]) -> Result<(Value, bool, bool)> {
    let mut head: Value = serde_json::from_slice(head_bytes).context("解析日志首行失败")?;
    let mut has_research = false;
    let mut had_dense = false;
    if let Some(research) = head.get_mut("research").and_then(Value::as_object_mut) {
        has_research = true;
        if research.remove("observations").is_some_and(|v| !v.is_null()) {
            had_dense = true;
        }
        if research.remove("inputs").is_some_and(|v| !v.is_null()) {
            had_dense = true;
        }
    }
    Ok((head, has_research, had_dense))
}

/// Selective extraction from a `.pack` without always expanding every high-density channel.
pub fn extract_mode(packed: &[u8], mode: ExtractMode) -> Result<Vec<u8>> {
    match mode {
        ExtractMode::Full => unpack(packed),
        ExtractMode::HeadOnly => {
            let raw = inflate(packed)?;
            let (_, head_part, _, _) = split_raw_chunks(&raw)?;
            let (stripped, _, _) = strip_high_density_head(head_part)?;
            let mut out = serde_json::to_vec(&stripped)?;
            out.push(b'\n');
            Ok(out)
        }
        ExtractMode::Legacy => {
            let raw = inflate(packed)?;
            let (_, head_part, _, frames_rest) = split_raw_chunks(&raw)?;
            let (stripped, _, _) = strip_high_density_head(head_part)?;
            let head_bytes = serde_json::to_vec(&stripped)?;
            unpack_frames_with_head(&head_bytes, frames_rest)
        }
        ExtractMode::ObsOnly => {
            let raw = inflate(packed)?;
            let (format, head_part, obs_cols, frames_rest) = split_raw_chunks(&raw)?;
            let full_head = if format == Format::V2 {
                obs_cols::reconstruct(head_part, obs_cols)?
            } else {
                head_part.to_vec()
            };
            let mut head_val: Value = serde_json::from_slice(&full_head)?;
            let research = head_val.as_object_mut().and_then(|m| m.remove("research")).unwrap_or(Value::Null);
            let battle_meta = head_val
                .get("battle")
                .and_then(Value::as_object)
                .map(|b| {
                    json!({
                        "map": b.get("map"),
                        "mode": b.get("mode"),
                        "region": b.get("region"),
                        "date_time": b.get("date_time"),
                    })
                })
                .unwrap_or(Value::Null);
            // Pull only the last `research_labels` word without unpacking live frames
            let (meta, kinds, mut values) = decode_columns(frames_rest)?;
            let mut rl = Value::Null;
            if let Some(c) = meta.paths.iter().position(|p| path_eq(p, &["research_labels"])) {
                prefix_sum_col(&mut values, c, meta.frames);
                for t in (0..meta.frames).rev() {
                    if let Some(w) = cell_word(&kinds, &values, &meta.words, c, meta.frames, t) {
                        rl = match w {
                            Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| w.clone()),
                            _ => w.clone(),
                        };
                        break;
                    }
                }
            }
            let mut out = serde_json::to_vec(&json!({
                "battle": battle_meta,
                "research": research,
                "research_labels": rl,
            }))?;
            out.push(b'\n');
            Ok(out)
        }
    }
}

fn unpack_frames_with_head(head: &[u8], frames_rest: &[u8]) -> Result<Vec<u8>> {
    let (meta, kinds, mut values) = decode_columns(frames_rest)?;
    let frames = meta.frames;
    for column in values.chunks_mut(frames.max(1)) {
        let mut last = 0i64;
        for v in column {
            last = last.wrapping_add(*v);
            *v = last;
        }
    }
    let words = 0..meta.words.len() as i64;
    ensure!(kinds.iter().zip(&values).all(|(kind, v)| *kind != WORD || words.contains(v)), "压缩的日志坏了");

    let mut nodes = vec![Node::default()];
    for (c, path) in meta.paths.iter().enumerate() {
        ensure!(path.len() <= MAX_DEPTH, "压缩的日志坏了");
        let mut n = 0;
        for step in path {
            let step = match step {
                Value::String(key) => Step::Key(key.clone()),
                Value::Number(i) => Step::At(i.as_u64().context("压缩的日志坏了")? as usize),
                Value::Array(a) => Step::Account(a.first().and_then(Value::as_i64).context("压缩的日志坏了")?),
                _ => Step::Order,
            };
            n = match nodes[n].kids.iter().find(|(s, _)| *s == step) {
                Some((_, kid)) => *kid,
                None => {
                    let label = if let Step::Key(key) = &step { format!("{}:", json!(key)).into_bytes() } else { Vec::new() };
                    nodes.push(Node { label, ..Node::default() });
                    let kid = nodes.len() - 1;
                    nodes[n].kids.push((step, kid));
                    kid
                }
            };
        }
        nodes[n].leaf = Some(c);
    }
    for n in 0..nodes.len() {
        if let Some(i) = nodes[n].kids.iter().position(|(step, _)| *step == Step::Order) {
            let (_, kid) = nodes[n].kids.remove(i);
            nodes[n].order = nodes[kid].leaf;
        }
        nodes[n].kids.sort();
        let kid = |key: &str| nodes[n].kids.iter().find(|(step, _)| *step == Step::Key(key.into())).map(|(_, kid)| *kid);
        if let (Some(made), Some(dp), Some(hp)) = (kid("per_bar"), kid("dp").and_then(|k| nodes[k].leaf), kid("hp").and_then(|k| nodes[k].leaf)) {
            nodes[made].from = Some((dp, hp));
        }
    }
    let words = meta.words.iter().map(|w| (w.to_string(), w.as_array().into_iter().flatten().filter_map(Value::as_i64).collect())).collect();
    let unpacker = Unpacker { frames, scales: meta.scales, words, kinds, values, nodes };
    let mut out = head.to_vec();
    out.push(b'\n');
    ensure!(out.len() <= MAX_OUT, "压缩的日志太大");
    for t in 0..frames {
        ensure!(unpacker.write(0, t, &mut out)?, "压缩的日志坏了");
        out.push(b'\n');
        ensure!(out.len() <= MAX_OUT, "压缩的日志太大");
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
