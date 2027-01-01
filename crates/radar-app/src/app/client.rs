//! Talking to the server: one request at a time over a fresh connection (keep-alive for live polling), and the thread that follows the battle.
use crate::battle::{Battle, Frame, JointDisplay, Past, PlayerNow, Playback, Swing};
use crate::recent::{self, Answer};
use serde::de::DeserializeOwned;
use std::io::{BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The body of a 200 answer; None for anything else, or when the server is not there.
pub(super) fn ask(port: u16, request: &str) -> Option<String> {
    ask_since(port, request, "").map(|(body, _)| body)
}

/// A 304 keeps the previous lineup, but the live frame may still have changed.
fn ask_since(port: u16, request: &str, tag: &str) -> Option<(String, String)> {
    // long: the first /history after a battle decodes its replay
    ask_since_with(port, request, tag, Duration::from_secs(30))
}

fn parse_since(answer: Option<(String, String)>, tag: &str) -> Option<(String, String)> {
    let (head, body) = answer?;
    if head.starts_with("HTTP/1.1 304") && !tag.is_empty() {
        return Some((String::new(), String::new()));
    }
    let etag = head.lines().find_map(|l| l.strip_prefix("ETag: ")).unwrap_or_default();
    head.starts_with("HTTP/1.1 200").then(|| (body, etag.to_string()))
}

fn ask_since_with(port: u16, request: &str, tag: &str, wait: Duration) -> Option<(String, String)> {
    let condition = if tag.is_empty() { String::new() } else { format!("If-None-Match: {tag}\r\n") };
    parse_since(exchange(port, request, &condition, "", wait), tag)
}

fn remaining(deadline: std::time::Instant) -> Option<Duration> {
    let rem = deadline.checked_duration_since(std::time::Instant::now())?;
    (!rem.is_zero()).then_some(rem)
}

fn write_all_by_deadline(stream: &mut TcpStream, mut data: &[u8], deadline: std::time::Instant) -> std::io::Result<()> {
    while !data.is_empty() {
        let Some(rem) = remaining(deadline) else {
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "write deadline exceeded"));
        };
        stream.set_write_timeout(Some(rem))?;
        match stream.write(data) {
            Ok(0) => return Err(std::io::Error::new(std::io::ErrorKind::WriteZero, "failed to write request")),
            Ok(n) => data = &data[n..],
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// One request and the (head, body) of its answer, waited for at most `wait`.
fn exchange(port: u16, request: &str, headers: &str, body: &str, wait: Duration) -> Option<(String, String)> {
    exchange_with(
        &|cap| crate::port_with_wait(port, cap),
        request,
        headers,
        body,
        wait,
        &KEY_CACHE,
        &|| crate::STARTS.load(Ordering::Acquire),
        &read_local_key,
    )
}

fn exchange_with(
    resolve_port: &impl Fn(Duration) -> Option<u16>,
    request: &str,
    headers: &str,
    body: &str,
    wait: Duration,
    cache: &Mutex<KeyCache>,
    starts_now: &impl Fn() -> u64,
    read_key: &impl Fn() -> String,
) -> Option<(String, String)> {
    let deadline = std::time::Instant::now() + wait;
    let resolve = || resolve_port(remaining(deadline)?.min(crate::PORT_WAIT));
    if request.starts_with("GET ") {
        let port = resolve()?;
        return exchange_once(port, request, headers, body, None, deadline);
    }
    // Snapshot STARTS before waiting for port readiness so a concurrent restart cannot stamp an old key under a newer generation.
    let starts = starts_now();
    let port = resolve()?;
    let key = cached_local_key(cache, starts, read_key);
    let answer = exchange_once(port, request, headers, body, Some(&key), deadline)?;
    if answer.0.starts_with("HTTP/1.1 403") && remaining(deadline).is_some() {
        let retry_starts = starts_now();
        if let Some(retry_port) = resolve()
            && remaining(deadline).is_some()
            && let Some(fresh) = refresh_local_key(cache, retry_starts, &key, read_key)
        {
            return exchange_once(retry_port, request, headers, body, Some(&fresh), deadline);
        }
    }
    Some(answer)
}

fn exchange_once(port: u16, request: &str, headers: &str, body: &str, key: Option<&str>, deadline: std::time::Instant) -> Option<(String, String)> {
    let rem = remaining(deadline)?;
    let mut conn = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), rem.min(Duration::from_secs(1))).ok()?;
    let _ = conn.set_nodelay(true);
    // A POST is open to the app's own page only, known by its origin and the server's key of this run.
    let length = if body.is_empty() { String::new() } else { format!("Content-Length: {}\r\n", body.len()) };
    let key = key.map(|k| format!("{}: {k}\r\n", radar_cli::KEY_HEADER)).unwrap_or_default();
    let text = format!("{request} HTTP/1.1\r\n{headers}{length}{key}Host: 127.0.0.1\r\nOrigin: http://tauri.localhost\r\nConnection: close\r\n\r\n{body}");
    write_all_by_deadline(&mut conn, text.as_bytes(), deadline).ok()?;
    let mut reader = BufReader::new(conn);
    let (head, body, _) = read_http_response(&mut reader, deadline).ok()?;
    Some((head, body))
}

struct KeyCache {
    starts: u64,
    key: Option<String>,
}

impl KeyCache {
    const fn new() -> Self {
        Self { starts: 0, key: None }
    }

    fn get(&mut self, starts: u64, read: impl FnOnce() -> String) -> String {
        if starts < self.starts {
            return read();
        }
        if self.starts != starts || self.key.is_none() {
            self.starts = starts;
            let val = read();
            self.key = (!val.is_empty()).then_some(val);
        }
        self.key.clone().unwrap_or_default()
    }

    fn refresh(&mut self, starts: u64, prev: &str, read: impl FnOnce() -> String) -> Option<String> {
        let val = read();
        if starts >= self.starts {
            self.starts = starts;
            self.key = (!val.is_empty()).then_some(val.clone());
        }
        (!val.is_empty() && val != prev).then_some(val)
    }
}

static KEY_CACHE: Mutex<KeyCache> = Mutex::new(KeyCache::new());

fn read_local_key() -> String {
    std::fs::read_to_string(radar_core::data::dir().join(radar_cli::KEY_FILE)).unwrap_or_default()
}

fn cached_local_key(cache: &Mutex<KeyCache>, starts: u64, read: impl FnOnce() -> String) -> String {
    cache.lock().unwrap_or_else(|e| e.into_inner()).get(starts, read)
}

fn refresh_local_key(cache: &Mutex<KeyCache>, starts: u64, prev: &str, read: impl FnOnce() -> String) -> Option<String> {
    cache.lock().unwrap_or_else(|e| e.into_inner()).refresh(starts, prev, read)
}

/// Scoped key for the browser layout page (`radar_cli::LAYOUT_KEY_FILE`), read on demand when opening the editor.
pub(super) fn layout_key() -> String {
    std::fs::read_to_string(radar_core::data::dir().join(radar_cli::LAYOUT_KEY_FILE)).unwrap_or_default().trim().to_owned()
}

const MAX_RESP_HEAD: usize = 1 << 16;
const MAX_RESP_BODY: usize = 64 << 20;

#[derive(Debug)]
enum ReadErr {
    Disconnect,
    Timeout,
    Bad,
}

fn arm_read_timeout(reader: &BufReader<TcpStream>, deadline: std::time::Instant) -> Result<(), ReadErr> {
    let Some(rem) = remaining(deadline) else {
        return Err(ReadErr::Timeout);
    };
    reader.get_ref().set_read_timeout(Some(rem)).map_err(|_| ReadErr::Disconnect)
}

fn read_exact_by_deadline(reader: &mut BufReader<TcpStream>, mut dst: &mut [u8], deadline: std::time::Instant) -> Result<(), ReadErr> {
    while !dst.is_empty() {
        arm_read_timeout(reader, deadline)?;
        match reader.read(dst) {
            Ok(0) => return Err(ReadErr::Disconnect),
            Ok(n) => dst = &mut dst[n..],
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => {
                return Err(ReadErr::Timeout);
            }
            Err(_) => return Err(ReadErr::Disconnect),
        }
    }
    Ok(())
}

fn read_to_end_bounded(reader: &mut BufReader<TcpStream>, out: &mut Vec<u8>, max_len: usize, deadline: std::time::Instant) -> Result<(), ReadErr> {
    if out.len() > max_len {
        return Err(ReadErr::Bad);
    }
    let mut buf = [0u8; 8192];
    loop {
        arm_read_timeout(reader, deadline)?;
        let allow = buf.len().min(max_len + 1 - out.len());
        match reader.read(&mut buf[..allow]) {
            Ok(0) => return Ok(()),
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                if out.len() > max_len {
                    return Err(ReadErr::Bad);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => {
                return Err(ReadErr::Timeout);
            }
            Err(_) => return Err(ReadErr::Disconnect),
        }
    }
}

fn read_bounded_head(reader: &mut BufReader<TcpStream>, deadline: std::time::Instant) -> Result<(String, Vec<u8>), ReadErr> {
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    let (split, sep_len) = loop {
        if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            break (i, 4);
        }
        if let Some(i) = got.windows(2).position(|w| w == b"\n\n") {
            break (i, 2);
        }
        if got.len() >= MAX_RESP_HEAD {
            return Err(ReadErr::Bad);
        }
        arm_read_timeout(reader, deadline)?;
        let allow = buf.len().min(MAX_RESP_HEAD + 1 - got.len());
        match reader.read(&mut buf[..allow]) {
            Ok(0) => return Err(ReadErr::Disconnect),
            Ok(n) => got.extend_from_slice(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => {
                return Err(ReadErr::Timeout);
            }
            Err(_) => return Err(ReadErr::Disconnect),
        }
    };
    if split > MAX_RESP_HEAD {
        return Err(ReadErr::Bad);
    }
    let rest = got.split_off(split + sep_len);
    got.truncate(split);
    let head = String::from_utf8(got).map_err(|_| ReadErr::Bad)?;
    Ok((head, rest))
}

fn read_http_response(reader: &mut BufReader<TcpStream>, deadline: std::time::Instant) -> Result<(String, String, bool), ReadErr> {
    let (head, mut rest) = read_bounded_head(reader, deadline)?;
    let first = head.lines().next().unwrap_or_default();
    let Some(status) = first.split_whitespace().nth(1).and_then(|s| s.parse::<u16>().ok()) else {
        return Err(ReadErr::Bad);
    };
    let mut content_length: Option<usize> = None;
    let mut bad_cl = false;
    let mut has_te = false;
    let (mut saw_keep, mut saw_close) = (false, false);
    for l in head.lines().skip(1) {
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim();
        if k.eq_ignore_ascii_case("content-length") {
            let parsed = (!v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
                .then(|| v.parse::<usize>().ok())
                .flatten();
            match (content_length, parsed) {
                (None, Some(n)) if n <= MAX_RESP_BODY => content_length = Some(n),
                (Some(prev), Some(n)) if prev == n => {}
                _ => bad_cl = true,
            }
        } else if k.eq_ignore_ascii_case("transfer-encoding") {
            has_te = true;
        } else if k.eq_ignore_ascii_case("connection") {
            for tok in v.split(',').map(str::trim) {
                if tok.eq_ignore_ascii_case("keep-alive") {
                    saw_keep = true;
                } else if tok.eq_ignore_ascii_case("close") {
                    saw_close = true;
                }
            }
        }
    }
    if bad_cl || has_te {
        return Err(ReadErr::Bad);
    }
    let is_1xx = (100..200).contains(&status);
    let mut keep_alive = !is_1xx && first.starts_with("HTTP/1.1 ") && saw_keep && !saw_close;
    let no_body = matches!(status, 204 | 304) || is_1xx;
    let body = if no_body {
        if content_length.is_some_and(|n| n != 0) || !rest.is_empty() {
            keep_alive = false;
        }
        String::new()
    } else if let Some(len) = content_length {
        if rest.len() > len {
            // Unexpected trailing bytes past Content-Length: close rather than desync.
            rest.truncate(len);
            keep_alive = false;
        }
        let mut buf = rest;
        if buf.len() < len {
            let have = buf.len();
            buf.resize(len, 0);
            read_exact_by_deadline(reader, &mut buf[have..len], deadline)?;
        }
        String::from_utf8(buf).map_err(|_| ReadErr::Bad)?
    } else if keep_alive {
        // Cannot frame a body without Content-Length on a persistent socket.
        return Err(ReadErr::Bad);
    } else {
        read_to_end_bounded(reader, &mut rest, MAX_RESP_BODY, deadline)?;
        String::from_utf8(rest).map_err(|_| ReadErr::Bad)?
    };
    Ok((head, body, keep_alive))
}

/// Persistent HTTP/1.1 connection for idempotent GETs inside `PollState`.
struct KeepAliveConn {
    addr: Option<SocketAddr>,
    reader: Option<BufReader<TcpStream>>,
    #[cfg(test)]
    prepared: std::collections::VecDeque<TcpStream>,
}

impl KeepAliveConn {
    fn new() -> Self {
        Self {
            addr: None,
            reader: None,
            #[cfg(test)]
            prepared: Default::default(),
        }
    }

    fn close(&mut self) {
        self.reader = None;
        self.addr = None;
    }

    fn get(&mut self, port: u16, request: &str, headers: &str, wait: Duration) -> Option<(String, String)> {
        let deadline = std::time::Instant::now() + wait;
        let cap = remaining(deadline)?.min(crate::PORT_WAIT);
        let resolved = crate::port_with_wait(port, cap)?;
        let addr = SocketAddr::from(([127, 0, 0, 1], resolved));
        if self.addr != Some(addr) {
            self.close();
        }
        self.send_get(addr, request, headers, deadline)
    }

    fn send_get(&mut self, addr: SocketAddr, request: &str, headers: &str, deadline: std::time::Instant) -> Option<(String, String)> {
        let text = format!(
            "{request} HTTP/1.1\r\n{headers}Host: 127.0.0.1\r\nOrigin: http://tauri.localhost\r\nConnection: keep-alive\r\n\r\n"
        );
        for _ in 0..2 {
            let rem = remaining(deadline)?;
            let reused = self.reader.is_some();
            if !reused {
                let connect = || TcpStream::connect_timeout(&addr, rem.min(Duration::from_secs(1))).ok();
                #[cfg(test)]
                let stream = self.prepared.pop_front().or_else(connect)?;
                #[cfg(not(test))]
                let stream = connect()?;
                let _ = stream.set_nodelay(true);
                self.reader = Some(BufReader::new(stream));
                self.addr = Some(addr);
            }
            let reader = self.reader.as_mut().unwrap();
            if let Err(e) = write_all_by_deadline(reader.get_mut(), text.as_bytes(), deadline) {
                self.close();
                if reused && !matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) {
                    continue;
                }
                return None;
            }
            match read_http_response(reader, deadline) {
                Ok((head, body, keep_alive)) => {
                    if !keep_alive {
                        self.close();
                    }
                    return Some((head, body));
                }
                Err(ReadErr::Disconnect) if reused => {
                    self.close();
                    continue;
                }
                Err(_) => {
                    self.close();
                    return None;
                }
            }
        }
        None
    }

    fn ask_since(&mut self, port: u16, request: &str, tag: &str, wait: Duration) -> Option<(String, String)> {
        let condition = if tag.is_empty() { String::new() } else { format!("If-None-Match: {tag}\r\n") };
        parse_since(self.get(port, request, &condition, wait), tag)
    }

    fn get_json<T: DeserializeOwned>(&mut self, port: u16, path: &str, wait: Duration) -> Option<T> {
        let (body, _) = self.ask_since(port, &format!("GET {path}"), "", wait)?;
        serde_json::from_str(&body).ok()
    }
}

/// the row in 设置, and whether 设置 itself came in (`ui`: this machine had none). Waits long: hundreds of battle logs go
/// through deflate.
pub(super) fn backup(port: u16, import: bool, zip: &Path) -> News {
    let path = if import { "/backup/import" } else { "/backup/export" };
    let answer = exchange(port, &format!("POST {path}"), "", &zip.to_string_lossy(), Duration::from_secs(900));
    let answer: Option<serde_json::Value> = answer.filter(|(head, _)| head.starts_with("HTTP/1.1 200")).and_then(|(_, body)| serde_json::from_str(&body).ok());
    let settings = answer.as_ref().is_some_and(|v| v["ui"] == true);
    News::Backup(import, backup_note(import, answer), settings)
}

/// How much of the replay that `replay` waits for is prepared, in percent.
pub(super) fn replay_at(port: u16) -> Option<u8> {
    ask(port, "GET /replay-view")?.trim().parse().ok()
}

/// 录像回放: has the server find or make the log of `replay`, a path or `id:<battle id>` (`import::view`), and reads it
/// with its swings. Waits long: a replay without a log is looked up and run through the live pipeline.
pub(super) fn replay(port: u16, replay: &str) -> News {
    let answer = exchange(port, "POST /replay-view", "", replay, Duration::from_secs(600));
    let answer: Option<serde_json::Value> = answer.filter(|(head, _)| head.starts_with("HTTP/1.1 200")).and_then(|(_, body)| serde_json::from_str(&body).ok());
    let Some(mut v) = answer else { return News::Replay(Err("没打开：后台没有回应".into())) };
    if let Some(why) = v["error"].as_str() {
        return News::Replay(Err(format!("没打开：{why}")));
    }
    let (joint, no_replay) = (v["joint"].take(), v["no_replay"] == true);
    let (dir, id) = (Path::new(v["dir"].as_str().unwrap_or_default()), v["id"].as_str().unwrap_or_default());
    let swings = radar_core::history::swings(dir, id).and_then(|s| serde_json::from_value(serde_json::to_value(s).ok()?).ok()).unwrap_or_default();
    let played = radar_core::history::read_log(dir, id).and_then(|log| Playback::of_log(&log, swings)).map(|p| {
        let mut p = p.with_joint(joint);
        p.no_replay = no_replay;
        p
    });
    // opened with whoever was found: the row says who was not, and why
    let note = v["missed"].as_str().map(|m| format!("已打开，{m}")).unwrap_or_default();
    News::Replay(played.map(|p| (p, note)).ok_or_else(|| "没打开：这局的记录读不懂".into()))
}

/// One click can ask for either or both pieces. The lineup generation stays local.
pub(super) struct SevenQuery {
    pub generation: u64,
    pub id: String,
    pub ship_id: Option<String>,
    pub yuyuko: bool,
}

/// 近7天 and on-demand per-ship division modes of one account, asked for when his row is opened (POST /recent7).
pub(super) fn seven(port: u16, query: SevenQuery, region: Option<String>) -> News {
    // Yuyuko takes up to a minute at times, and the server tries again after a failure
    let payload = serde_json::json!({
        "id": query.id,
        "ship_id": query.ship_id,
        "region": region,
        "yuyuko": query.yuyuko,
    })
    .to_string();
    let answer = exchange(port, "POST /recent7", "", &payload, Duration::from_secs(120));
    let answer: Option<serde_json::Value> = answer.filter(|(head, _)| head.starts_with("HTTP/1.1 200")).and_then(|(_, body)| serde_json::from_str(&body).ok());
    let recent = if query.yuyuko {
        answer
            .as_ref()
            .filter(|v| v.get("error").is_none())
            .and_then(|v| serde_json::from_value(v["recent"].clone()).ok())
    } else {
        None
    };
    let modes = answer.as_ref().and_then(|v| serde_json::from_value(v["ship_modes"].clone()).ok());
    News::Seven(query, recent, modes)
}

#[derive(Debug, Clone)]
pub(super) enum FeedbackReply {
    Sent { id: String, remaining: usize },
    Quota,
    Failed(String),
}

pub(super) const FEEDBACK_TIMEOUT: Duration = Duration::from_secs(90);

/// How much of 胜率解读 the server works out (`Radar::explain`).
pub(super) fn explain(port: u16, level: u8) -> Option<News> {
    exchange(port, "POST /explain", "", &level.to_string(), POLL_TIMEOUT);
    None
}

pub(super) fn send_feedback(port: u16, text: &str, app_version: &str, ui_lang: &str, ship_name_lang: &str) -> News {
    let payload = serde_json::json!({
        "text": text,
        "app_version": app_version,
        "ui_lang": ui_lang,
        "ship_name_lang": ship_name_lang,
    })
    .to_string();
    let answer = exchange(port, "POST /feedback", "", &payload, FEEDBACK_TIMEOUT);
    let v: Option<serde_json::Value> = answer
        .filter(|(head, _)| head.starts_with("HTTP/1.1 200"))
        .and_then(|(_, body)| serde_json::from_str(&body).ok());
    let reply = match v {
        None => FeedbackReply::Failed("后台没有回应".into()),
        Some(v) => {
            if let Some(id) = v["id"].as_str() {
                let remaining = v["remaining"].as_u64().map(|n| n as usize).unwrap_or(0);
                FeedbackReply::Sent { id: id.to_string(), remaining }
            } else if v["kind"].as_str() == Some("quota") {
                FeedbackReply::Quota
            } else {
                FeedbackReply::Failed(v["error"].as_str().unwrap_or("连不上服务器").to_string())
            }
        }
    };
    News::FeedbackDone(reply)
}

const REPLIES_EVERY: u32 = 15;

#[derive(serde::Deserialize)]
struct RepliesJson {
    replies: Vec<radar_core::feedback::ReplyEntry>,
}

pub(super) fn get_feedback_replies(port: u16, starts: u64) -> Option<News> {
    let (body, _) = ask_since_with(port, "GET /feedback/replies", "", POLL_TIMEOUT)?;
    let parsed: RepliesJson = serde_json::from_str(&body).ok()?;
    Some(News::FeedbackReplies { starts, items: parsed.replies, from_mark_read: false })
}

pub(super) fn mark_replies_read(port: u16, starts: u64, items: Vec<(String, u32)>) -> Option<News> {
    let body = serde_json::json!({
        "items": items.into_iter().map(|(id, rev)| serde_json::json!({ "id": id, "rev": rev })).collect::<Vec<_>>()
    })
    .to_string();
    mark_replies_read_with(
        starts,
        || crate::STARTS.load(Ordering::Acquire),
        || exchange(port, "POST /feedback/replies/read", "", &body, POLL_TIMEOUT),
        std::thread::sleep,
    )
}

fn mark_replies_read_with(
    starts: u64,
    starts_now: impl Fn() -> u64,
    mut send: impl FnMut() -> Option<(String, String)>,
    pause: impl Fn(Duration),
) -> Option<News> {
    // The same (id, rev) is idempotent. Only retry on this background thread, never across server restarts.
    for delay in [0, 250, 1000] {
        if delay > 0 {
            pause(Duration::from_millis(delay));
        }
        if starts_now() != starts {
            return None;
        }
        if let Some((head, body)) = send()
            && head.starts_with("HTTP/1.1 200")
            && let Ok(parsed) = serde_json::from_str::<RepliesJson>(&body)
        {
            return (starts_now() == starts).then_some(News::FeedbackReplies { starts, items: parsed.replies, from_mark_read: true });
        }
    }
    None
}

/// How 导出诊断日志 went, as its row says it.
pub(super) fn log_note(saved: &std::io::Result<()>) -> &'static str {
    match saved.as_ref().map_err(std::io::Error::kind) {
        Ok(()) => "已导出",
        Err(std::io::ErrorKind::NotFound) => "没导出成：还没有日志",
        Err(std::io::ErrorKind::AlreadyExists) => "没导出成：已有同名文件，换个名字",
        Err(_) => "没导出成：写不进去，换个文件夹",
    }
}

/// The server's answer to a backup as the row says it; None: it did not answer.
pub(super) fn backup_note(import: bool, answer: Option<serde_json::Value>) -> String {
    let did = if import { "导入" } else { "导出" };
    let Some(v) = answer else { return format!("没{did}成：后台没有回应") };
    if let Some(why) = v["error"].as_str() {
        if import && v["partial"] == true {
            return why.to_owned();
        }
        return format!("没{did}成：{why}");
    }
    let battles = v["battles"].as_u64().unwrap_or(0);
    match (import, battles) {
        (false, _) => match v["bytes"].as_f64().unwrap_or(0.0) / 1024.0 {
            kb if kb < 1000.0 => format!("导出了 {battles} 局 · {kb:.0} KB"),
            kb => format!("导出了 {battles} 局 · {:.1} MB", kb / 1024.0),
        },
        (true, 0) if v["other"] == true => "对局都已有，补上了其余记录".into(),
        (true, 0) => "没有新东西，什么都没动".into(),
        (true, _) => format!("导入了 {battles} 局"),
    }
}
pub(super) fn get<T: DeserializeOwned>(port: u16, path: &str) -> Option<T> {
    serde_json::from_str(&ask(port, &format!("GET {path}"))?).ok()
}
/// 全部账号, where 战绩 and 历史 say whose battles they show; no account has this id.
pub(super) const ALL: i64 = -1;
/// /recent of one account, of `ALL`, or (None) of the one last played.
fn recent_path(account: Option<i64>, days: u16) -> String {
    let mut path = match account {
        Some(ALL) => "/recent?account=all".into(),
        Some(id) => format!("/recent?account={id}"),
        None => "/recent".into(),
    };
    if days != recent::DEFAULT_DAYS {
        path.push(if account.is_some() { '&' } else { '?' });
        path.push_str(&format!("days={days}"));
    }
    path
}
/// One snapshot for both the background poller and explicit refreshes. The revision
/// also distinguishes a slow reply for A after the user switched A → B → A.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RecentQuery {
    pub account: Option<i64>,
    pub days: u16,
    revision: u64,
}

impl Default for RecentQuery {
    fn default() -> Self {
        Self { account: None, days: recent::DEFAULT_DAYS, revision: 0 }
    }
}

#[derive(Default)]
pub(super) struct RecentSelection(Mutex<RecentQuery>);

impl RecentSelection {
    pub fn get(&self) -> RecentQuery {
        *self.0.lock().unwrap()
    }

    pub fn choose(&self, account: Option<i64>, days: u16) {
        let mut q = self.0.lock().unwrap();
        if (q.account, q.days) != (account, days) {
            *q = RecentQuery { account, days, revision: q.revision.wrapping_add(1) };
        }
    }
}

/// An older server may ignore days. Never label its default week as the requested period.
pub(super) fn get_recent(port: u16, query: RecentQuery) -> News {
    let answer = ask(port, &format!("GET {}", recent_path(query.account, query.days)))
        .and_then(|t| recent::parse(&t).ok())
        .filter(|a| a.window_days() == query.days);
    News::Recent(query, answer)
}

/// What the threads that talk to the server bring back.
pub(super) enum News {
    /// A battle and its frames so far: a new one, or the window opened in the middle of it.
    Battle(u64, Battle, Vec<Frame>),
    /// The same battle as more players' data landed.
    Update(u64, Battle),
    /// Independent J04 + D19 display revision, delivered outside clock-dedup.
    Joint(u64, JointDisplay),
    Frame(u64, Frame),
    History(u64, Option<Vec<Past>>),
    Recent(RecentQuery, Option<Answer>),
    PeriodText(u64, String),
    Curve(String, Vec<(f64, f64)>),
    Pulls(String, Vec<radar_core::live::divisions::PlayerPull>),
    Did(String, Vec<PlayerNow>),
    /// Of the past battle with this id, or of the live one (tagged with its `STARTS` generation).
    Swings(Option<String>, u64, Vec<Swing>),
    /// What 导入数据 (true) or 导出数据 has to say now, and whether an import has just put a ui.json where there was none.
    Backup(bool, String, bool),
    /// How 导出诊断日志 went.
    LogExported(String),
    /// What a look for a newer release found: one and the lines to fetch it from, none, or why it failed.
    Checked(Result<Option<(Vec<usize>, crate::update::Release)>, &'static str>),
    /// Bytes of the download so far; then whether it is in the running one's place.
    Loaded(u64),
    Taken(Result<(), &'static str>),
    /// 匿名统计: the account, and whether a line took its count.
    Counted(String, bool),
    /// The newest release as the shared cache told the server (`GET /latest`): a hint to look for an update.
    Hint(String),
    /// The pictures of the window after the update are in (`news::fetch`): drawn again with them.
    Pictures,
    /// This MiSans is in the data folder (`misans::Font::fetch`): drawn with from now on.
    Font(&'static crate::misans::Font),
    /// Of the battle with this id, the live one once it is over or a past one.
    Review(String, crate::review::Review),
    Contribution(u64, Option<radar_core::research::contribution::local::Estimate>),
    /// 录像回放: the battle to step through, or why it could not be opened.
    /// The replay with what the 设置 row says of it then.
    Replay(Result<(Playback, String), String>),
    /// How much of the picked replay is prepared, in percent.
    Replaying(u8),
    /// The folder picked in 游戏目录.
    GameDir(std::path::PathBuf),
    /// 近7天 and per-ship division modes of an account.
    Seven(SevenQuery, Option<Option<crate::battle::Recent>>, Option<crate::battle::ShipModes>),
    /// 小本本's box was left with this typed: by account and name, and what it was for.
    Noted(String, String, Typed, String),
    /// Change `seq` of 小本本 is in `notes.json`, which now has `notes`; or it is not (no lock, unreadable, not
    /// replaced), and the file still has `notes`, None when it cannot be read.
    NotesSynced { seq: u64, notes: radar_core::notes::Notes },
    NotesFailed { seq: u64, notes: Option<radar_core::notes::Notes> },
    /// ApeRadar `WatchList.json` read in the background for 小本本's group picker.
    WatchList(Result<Vec<radar_core::notes::Group>, String>),
    /// 帮助和反馈: live typing sync, box closed with draft or Ctrl+Enter send, Esc canceled, or server reply arrived.
    FeedbackLive { seq: u64, text: String },
    FeedbackEdited { seq: u64, text: String, send: bool },
    FeedbackCanceled { seq: u64 },
    FeedbackDone(FeedbackReply),
    FeedbackReplies {
        starts: u64,
        items: Vec<radar_core::feedback::ReplyEntry>,
        from_mark_read: bool,
    },
    /// Background `layout.json` check result.
    Layout {
        epoch: u64,
        at: Option<std::time::SystemTime>,
        layout: Option<crate::view::Layout>,
    },
    /// Background friends-mod scan result for 设置.
    Friends {
        epoch: u64,
        game: Option<std::path::PathBuf>,
        streamer: bool,
        link: radar_core::streamer::Link,
        mod_in: bool,
        maybe_in: bool,
    },
    /// Events from the independent always-on-top mini window.
    Mini(super::mini_win::MiniEvent),
}

/// What 小本本's box was opened for: a tag of the user's own, one put on nobody (标签's ＋新标签), a new line (written in
/// this battle), the line it was, or the tag WatchList group `n` goes on as, with the list it is in (`Radar::found_rev`).
#[derive(Debug)]
pub enum Typed {
    Tag,
    NewTag,
    Add(radar_core::notes::Place),
    Edit(radar_core::notes::Line),
    MapTag(u64, usize),
}

/// How many looks at the battle between two asks for /recent while 战绩 or 历史 is on show.
const RECENT_EVERY: u32 = 5;
/// How many looks between two asks for /latest: the shared cache tells it once a battle.
const LATEST_EVERY: u32 = 10;
/// Read timeout for live polling requests (`/poll`, `/feedback/replies`, and legacy fallback).
const POLL_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(serde::Deserialize)]
struct PollReply {
    cursor: String,
    reset: bool,
    battle: Option<Battle>,
    frames: Option<Vec<Frame>>,
    live: Option<Frame>,
    swings: Option<Vec<Swing>>,
    latest: Option<String>,
    #[serde(default)]
    joint: Option<JointDisplay>,
}

struct PollState {
    conn: KeepAliveConn,
    cursor: String,
    starts: u64,
    clock: Option<f64>,
    has_battle: bool,
    legacy: bool,
    n: u32,
    replies_due: bool,
    // Fallback state when talking to an older server that does not serve /poll.
    shown: String,
    date: String,
    tag: String,
}

impl PollState {
    fn new(starts: u64) -> Self {
        Self {
            conn: KeepAliveConn::new(),
            cursor: String::new(),
            starts,
            clock: None,
            has_battle: false,
            legacy: false,
            n: 0,
            replies_due: true,
            shown: String::new(),
            date: String::new(),
            tag: String::new(),
        }
    }

    fn reset_for_server(&mut self, starts: u64) {
        self.conn.close();
        self.starts = starts;
        self.cursor.clear();
        self.clock = None;
        self.has_battle = false;
        self.legacy = false;
        self.replies_due = true;
        self.shown.clear();
        self.date.clear();
        self.tag.clear();
    }

    fn poll_once(&mut self, port: u16, starts_now: &impl Fn() -> u64, post: &impl Fn(News) -> bool) -> bool {
        self.n = self.n.wrapping_add(1);
        let now = starts_now();
        if now != self.starts {
            self.reset_for_server(now);
        }
        if self.legacy {
            return self.legacy_poll_once(port, starts_now, post);
        }
        let headers = if self.cursor.is_empty() {
            String::new()
        } else {
            format!("X-Radar-Cursor: {}\r\n", self.cursor)
        };
        let starts = self.starts;
        let answer = self.conn.get(port, "GET /poll", &headers, POLL_TIMEOUT);
        let after = starts_now();
        if after != starts {
            self.reset_for_server(after);
            return true;
        }
        let Some((head, body)) = answer else { return true };
        if head.starts_with("HTTP/1.1 204") || head.starts_with("HTTP/1.1 404") {
            self.legacy = true;
            return self.legacy_poll_once(port, starts_now, post);
        }
        if !head.starts_with("HTTP/1.1 200") {
            return true;
        }
        let Ok(reply) = serde_json::from_str::<PollReply>(&body) else { return true };
        if reply.reset {
            let (Some(battle), Some(frames)) = (reply.battle, reply.frames) else { return true };
            let next_clock = frames.last().map(|f| f.clock);
            if !post(News::Battle(starts, battle, frames)) {
                return false;
            }
            self.has_battle = true;
            self.clock = next_clock;
        } else {
            if let Some(battle) = reply.battle {
                if !post(News::Update(starts, battle)) {
                    return false;
                }
                self.has_battle = true;
            }
            if let Some(frame) = reply.live
                && self.clock != Some(frame.clock)
            {
                self.clock = Some(frame.clock);
                if !post(News::Frame(starts, frame)) {
                    return false;
                }
            }
        }
        if let Some(j) = reply.joint
            && !post(News::Joint(starts, j))
        {
            return false;
        }
        if let Some(swings) = reply.swings
            && !post(News::Swings(None, starts, swings))
        {
            return false;
        }
        if self.n.is_multiple_of(LATEST_EVERY)
            && let Some(v) = reply.latest
            && !post(News::Hint(v))
        {
            return false;
        }
        self.cursor = reply.cursor;
        true
    }

    fn legacy_poll_once(&mut self, port: u16, starts_now: &impl Fn() -> u64, post: &impl Fn(News) -> bool) -> bool {
        if self.n.is_multiple_of(LATEST_EVERY) {
            let latest = self.conn.get_json::<String>(port, "/latest", POLL_TIMEOUT);
            let after = starts_now();
            if after != self.starts {
                self.reset_for_server(after);
                return true;
            }
            if let Some(v) = latest
                && !post(News::Hint(v))
            {
                return false;
            }
        }
        let Some((text, next_tag)) = self.conn.ask_since(port, "GET /battle", &self.tag, POLL_TIMEOUT) else { return true };
        let after = starts_now();
        if after != self.starts {
            self.reset_for_server(after);
            return true;
        }
        if !text.is_empty() && text != self.shown {
            let Ok(b) = serde_json::from_str::<Battle>(&text) else { return true };
            self.tag = next_tag;
            self.shown = text;
            self.has_battle = true;
            if b.date_time != self.date {
                self.date = b.date_time.clone();
                let frames: Vec<Frame> = self.conn.get_json(port, "/frames", POLL_TIMEOUT).unwrap_or_default();
                let swings: Vec<Swing> = self.conn.get_json(port, "/swings", POLL_TIMEOUT).unwrap_or_default();
                let after = starts_now();
                if after != self.starts {
                    self.reset_for_server(after);
                    return true;
                }
                self.clock = frames.last().map(|f| f.clock);
                return post(News::Battle(self.starts, b, frames)) && post(News::Swings(None, self.starts, swings));
            }
            if !post(News::Update(self.starts, b)) {
                return false;
            }
        } else if !text.is_empty() {
            self.tag = next_tag;
        }
        let live = self.conn.get_json::<Frame>(port, "/live", POLL_TIMEOUT);
        let after = starts_now();
        if after != self.starts {
            self.reset_for_server(after);
            return true;
        }
        match live {
            Some(f) if self.clock != Some(f.clock) => {
                self.clock = Some(f.clock);
                let swings: Vec<Swing> = self.conn.get_json(port, "/swings", POLL_TIMEOUT).unwrap_or_default();
                let after = starts_now();
                if after != self.starts {
                    self.reset_for_server(after);
                    return true;
                }
                post(News::Frame(self.starts, f)) && post(News::Swings(None, self.starts, swings))
            }
            _ => true,
        }
    }
}

type RecentJob = std::thread::JoinHandle<(u64, RecentQuery, News)>;

struct Follower {
    poll: PollState,
    recent_job: Option<RecentJob>,
}

impl Follower {
    fn new(starts: u64) -> Self {
        Self { poll: PollState::new(starts), recent_job: None }
    }

    fn step(
        &mut self,
        port: u16,
        recent: &AtomicBool,
        selection: &RecentSelection,
        starts_now: &impl Fn() -> u64,
        post: &impl Fn(News) -> bool,
    ) -> bool {
        if self.recent_job.as_ref().is_some_and(|h| h.is_finished()) {
            let job = self.recent_job.take().unwrap();
            if let Ok((job_starts, query, news)) = job.join()
                && job_starts == starts_now()
                && query == selection.get()
                && !post(news)
            {
                return false;
            }
        }
        if !self.poll.poll_once(port, starts_now, post) {
            return false;
        }
        if self.poll.n.is_multiple_of(RECENT_EVERY) && recent.load(Ordering::Relaxed) && self.recent_job.is_none() {
            let req_starts = starts_now();
            let query = selection.get();
            self.recent_job = Some(std::thread::spawn(move || (req_starts, query, get_recent(port, query))));
        }
        if self.poll.replies_due || self.poll.n.is_multiple_of(REPLIES_EVERY) {
            let before = starts_now();
            if before != self.poll.starts {
                self.poll.reset_for_server(before);
            } else {
                let req_starts = self.poll.starts;
                let news = get_feedback_replies(port, req_starts);
                let after = starts_now();
                if after != req_starts {
                    self.poll.reset_for_server(after);
                } else {
                    self.poll.replies_due = false;
                    if let Some(news) = news
                        && !post(news)
                    {
                        return false;
                    }
                }
            }
        }
        true
    }
}

/// Follows the server for as long as the window is there, one look a second; /recent runs asynchronously every few
/// looks while `recent` says a page shows it.
pub(super) fn follow(port: u16, recent: &AtomicBool, selection: &RecentSelection, post: impl Fn(News) -> bool) {
    let starts_now = || crate::STARTS.load(Ordering::Acquire);
    let mut follower = Follower::new(starts_now());
    while follower.step(port, recent, selection, &starts_now, &post) {
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead;
    use std::net::TcpListener;
    use std::sync::atomic::AtomicU64;
    use std::sync::Arc;

    fn fixture_battle() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/fixtures/battle-with-win.json");
        std::fs::read_to_string(path).unwrap()
    }

    fn fixture_frames() -> Vec<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/fixtures/live-watch-sample.jsonl");
        std::fs::read_to_string(path).unwrap().lines().take(3).map(str::to_string).collect()
    }

    fn read_http_request(conn: &mut TcpStream) -> (String, Vec<(String, String)>) {
        let _ = conn.set_read_timeout(Some(Duration::from_secs(2)));
        let (mut got, mut buf) = (Vec::new(), [0u8; 4096]);
        while !got.windows(4).any(|w| w == b"\r\n\r\n") {
            let Ok(n @ 1..) = conn.read(&mut buf) else { break };
            got.extend_from_slice(&buf[..n]);
        }
        let text = String::from_utf8_lossy(&got);
        let mut lines = text.lines();
        let first = lines.next().unwrap_or_default().to_string();
        let headers = lines
            .take_while(|l| !l.is_empty())
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
            .collect();
        (first, headers)
    }

    fn write_http(conn: &mut TcpStream, status: &str, body: &str) {
        let _ = conn.write_all(
            format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
                .as_bytes(),
        );
    }

    fn spawn_mock(
        handler: impl Fn(String, Vec<(String, String)>, TcpStream) + Send + Sync + 'static,
    ) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handler = Arc::new(handler);
        std::thread::spawn(move || {
            for mut conn in listener.incoming().flatten() {
                let (line, headers) = read_http_request(&mut conn);
                let h = handler.clone();
                std::thread::spawn(move || h(line, headers, conn));
            }
        });
        port
    }

    // One ready connection per server generation. Poll, reset, HTTP framing and fallback still
    // run through the client, with their normal deadlines and no retry of a missing tick.
    fn poll_fixture(
        state: &mut PollState,
        generations: usize,
        mut answer: impl FnMut(String, Vec<(String, String)>) -> (&'static str, String) + Send + 'static,
    ) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let mut peers = Vec::new();
        for _ in 0..generations {
            let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(15)).unwrap();
            let (mut peer, _) = listener.accept().unwrap();
            peer.set_nodelay(true).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
            peer.write_all(b"ready").unwrap();
            let mut ready = [0; 5];
            stream.read_exact(&mut ready).unwrap();
            assert_eq!(&ready, b"ready");
            state.conn.prepared.push_back(stream);
            peers.push(peer);
        }
        std::thread::spawn(move || {
            for mut peer in peers {
                loop {
                    let (line, headers) = read_http_request(&mut peer);
                    if line.is_empty() {
                        break;
                    }
                    let (status, body) = answer(line, headers);
                    let reply = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                        body.len()
                    );
                    peer.write_all(reply.as_bytes()).unwrap();
                }
            }
        });
        addr.port()
    }
    #[test]
    fn poll_ten_normal_ticks_make_ten_poll_requests_without_extra_latest() {
        let battle = fixture_battle();
        let frames = fixture_frames();
        let seen_paths = Arc::new(Mutex::new(Vec::<String>::new()));
        let paths_c = seen_paths.clone();
        let port = spawn_mock(move |line, headers, mut conn| {
            let path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
            paths_c.lock().unwrap().push(path.clone());
            let cursor = headers.iter().find(|(k, _)| k == "x-radar-cursor").map(|(_, v)| v.as_str());
            let body = if cursor.is_none() {
                format!(
                    r#"{{"cursor":"1.1.1.1","reset":true,"battle":{battle},"frames":[{}],"live":null,"swings":[],"latest":"0.1.15"}}"#,
                    frames[0]
                )
            } else {
                r#"{"cursor":"1.1.1.1","reset":false,"battle":null,"frames":null,"live":null,"swings":null,"latest":"0.1.15"}"#.into()
            };
            write_http(&mut conn, "200 OK", &body);
        });

        let starts = || 1u64;
        let mut state = PollState::new(1);
        let events = Mutex::new(Vec::<&'static str>::new());
        for _ in 0..10 {
            assert!(state.poll_once(port, &starts, &|n| {
                let tag = match n {
                    News::Battle(1, _, _) => "battle",
                    News::Update(1, _) => "update",
                    News::Frame(1, _) => "frame",
                    News::Swings(None, 1, _) => "swings",
                    News::Hint(_) => "hint",
                    _ => "other",
                };
                events.lock().unwrap().push(tag);
                true
            }));
        }
        let paths = seen_paths.lock().unwrap().clone();
        assert_eq!(paths.len(), 10);
        assert!(paths.iter().all(|p| p == "/poll"), "{paths:?}");
        let ev = events.lock().unwrap().clone();
        assert_eq!(ev, vec!["battle", "swings", "hint"]);
    }

    #[test]
    fn poll_initial_frames_and_incremental_frame_do_not_duplicate_and_accept_zero_clock() {
        let battle = fixture_battle();
        let frames = fixture_frames();
        let f0_zero = frames[0].replacen("42.59773635864258", "0.0", 1);
        let f1 = frames[1].clone();
        let step = Arc::new(AtomicU64::new(0));
        let step_c = step.clone();
        let mut state = PollState::new(1);
        let port = poll_fixture(&mut state, 1, move |line, _headers| {
            assert!(line.starts_with("GET /poll "));
            let n = step_c.fetch_add(1, Ordering::SeqCst);
            let body = match n {
                // First battle with no frames yet.
                0 => format!(r#"{{"cursor":"1.1.1.0","reset":true,"battle":{battle},"frames":[],"live":null,"swings":[],"latest":null}}"#),
                // First incremental frame has clock == 0.0: must be accepted!
                1 => format!(r#"{{"cursor":"1.1.1.1","reset":false,"battle":null,"frames":null,"live":{f0_zero},"swings":[],"latest":null}}"#),
                // Duplicate clock 0.0 must be skipped.
                2 => format!(r#"{{"cursor":"1.1.1.2","reset":false,"battle":null,"frames":null,"live":{f0_zero},"swings":[],"latest":null}}"#),
                // New incremental frame with later clock must arrive.
                _ => format!(r#"{{"cursor":"1.1.1.3","reset":false,"battle":null,"frames":null,"live":{f1},"swings":[],"latest":null}}"#),
            };
            ("200 OK", body)
        });

        let starts = || 1u64;
        let clocks = Mutex::new(Vec::<f64>::new());
        for _ in 0..4 {
            assert!(state.poll_once(port, &starts, &|n| {
                if let News::Frame(1, f) = n {
                    clocks.lock().unwrap().push(f.clock);
                }
                true
            }));
        }
        let got = clocks.lock().unwrap().clone();
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0], 0.0);
        assert!(got[1] > 60.0);
    }

    #[test]
    fn poll_corrupt_json_does_not_advance_cursor() {
        let battle = fixture_battle();
        let cursors = Arc::new(Mutex::new(Vec::<Option<String>>::new()));
        let cursors_c = cursors.clone();
        let call = Arc::new(AtomicU64::new(0));
        let call_c = call.clone();
        let mut state = PollState::new(1);
        let port = poll_fixture(&mut state, 1, move |line, headers| {
            assert!(line.starts_with("GET /poll "));
            let cur = headers.iter().find(|(k, _)| k == "x-radar-cursor").map(|(_, v)| v.clone());
            cursors_c.lock().unwrap().push(cur);
            let n = call_c.fetch_add(1, Ordering::SeqCst);
            let body = match n {
                0 => format!(r#"{{"cursor":"1.1.1.0","reset":true,"battle":{battle},"frames":[],"live":null,"swings":[],"latest":null}}"#),
                1 => "{not valid json".into(),
                _ => r#"{"cursor":"1.1.2.0","reset":false,"battle":null,"frames":null,"live":null,"swings":null,"latest":null}"#.into(),
            };
            ("200 OK", body)
        });

        let starts = || 1u64;
        for _ in 0..3 {
            assert!(state.poll_once(port, &starts, &|_| true));
        }
        let seen = cursors.lock().unwrap().clone();
        assert_eq!(seen, vec![None, Some("1.1.1.0".into()), Some("1.1.1.0".into())]);
        assert_eq!(state.cursor, "1.1.2.0");
    }

    #[test]
    fn poll_server_restart_discards_stale_in_flight_reply() {
        let battle = fixture_battle();
        let starts_val = Arc::new(AtomicU64::new(1));
        let starts_in_server = starts_val.clone();
        let port = spawn_mock(move |_line, _headers, mut conn| {
            // Simulate server restart occurring while the HTTP request is in flight.
            starts_in_server.store(2, Ordering::SeqCst);
            let body = format!(r#"{{"cursor":"1.1.1.0","reset":true,"battle":{battle},"frames":[],"live":null,"swings":[],"latest":null}}"#);
            write_http(&mut conn, "200 OK", &body);
        });

        let starts_now = || starts_val.load(Ordering::SeqCst);
        let mut state = PollState::new(1);
        let posted = AtomicBool::new(false);
        assert!(state.poll_once(port, &starts_now, &|_| {
            posted.store(true, Ordering::SeqCst);
            true
        }));
        assert!(!posted.load(Ordering::SeqCst), "stale reply before server restart must be discarded");
        assert!(state.cursor.is_empty());
        assert_eq!(state.starts, 2);
    }

    #[test]
    fn poll_204_falls_back_to_legacy_while_500_and_drop_retry_poll() {
        let battle = fixture_battle();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_c = seen.clone();
        let step = Arc::new(AtomicU64::new(0));
        let step_c = step.clone();
        let port = spawn_mock(move |line, _headers, mut conn| {
            let path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
            seen_c.lock().unwrap().push(path.clone());
            if path == "/poll" {
                let n = step_c.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    // Simulate closed/timed-out connection (exchange returns None).
                    drop(conn);
                } else if n == 1 {
                    write_http(&mut conn, "500 Internal Server Error", "");
                } else {
                    write_http(&mut conn, "204 No Content", "");
                }
            } else if path == "/battle" {
                write_http(&mut conn, "200 OK", &battle);
            } else if path == "/frames" || path == "/swings" {
                write_http(&mut conn, "200 OK", "[]");
            } else {
                write_http(&mut conn, "204 No Content", "");
            }
        });

        let starts = || 1u64;
        let mut state = PollState::new(1);
        // Tick 1: dropped/timed-out connection must NOT switch to legacy.
        assert!(state.poll_once(port, &starts, &|_| true));
        assert!(!state.legacy);
        // Tick 2: 500 must NOT switch to legacy.
        assert!(state.poll_once(port, &starts, &|_| true));
        assert!(!state.legacy);
        // Tick 3: 204 switches to legacy and fetches /battle, /frames, /swings.
        let got_battle = AtomicBool::new(false);
        assert!(state.poll_once(port, &starts, &|n| {
            if matches!(n, News::Battle(1, _, _)) {
                got_battle.store(true, Ordering::SeqCst);
            }
            true
        }));
        assert!(state.legacy);
        assert!(got_battle.load(Ordering::SeqCst));
        let paths = seen.lock().unwrap().clone();
        assert_eq!(paths[0], "/poll");
        assert_eq!(paths[1], "/poll");
        assert_eq!(paths[2], "/poll");
        assert!(paths.iter().any(|p| p == "/battle"), "{paths:?}");
    }

    #[test]
    fn poll_keeps_running_while_recent_is_blocked_and_drops_stale_account() {
        let battle = fixture_battle();
        let (block_tx, block_rx) = std::sync::mpsc::channel::<()>();
        let block_rx = Arc::new(Mutex::new(block_rx));
        let (recent_entered_tx, recent_entered_rx) = std::sync::mpsc::channel::<()>();
        let recent_entered = Arc::new(Mutex::new(Some(recent_entered_tx)));
        let poll_count = Arc::new(AtomicU64::new(0));
        let poll_count_c = poll_count.clone();

        let port = spawn_mock(move |line, _headers, mut conn| {
            let path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
            if path.starts_with("/recent") {
                if let Some(tx) = recent_entered.lock().unwrap().take() {
                    let _ = tx.send(());
                }
                let _ = block_rx.lock().unwrap().recv();
                let body = r#"{"summary":{"periods":{"today":null,"3d":null,"7d":null},"days":{},"verdicts":{}},"battles":{},"ships":{},"now":"2026-12-19T12:00:00","syncing":false}"#;
                write_http(&mut conn, "200 OK", body);
            } else if path == "/poll" {
                let n = poll_count_c.fetch_add(1, Ordering::SeqCst);
                let body = if n == 0 {
                    format!(r#"{{"cursor":"1.1.1.0","reset":true,"battle":{battle},"frames":[],"live":null,"swings":[],"latest":null}}"#)
                } else {
                    r#"{"cursor":"1.1.1.0","reset":false,"battle":null,"frames":null,"live":null,"swings":null,"latest":null}"#.into()
                };
                write_http(&mut conn, "200 OK", &body);
            } else {
                write_http(&mut conn, "204 No Content", "");
            }
        });

        let recent_on = AtomicBool::new(true);
        let selection = RecentSelection::default();
        selection.choose(Some(1001), 7);
        let starts = || 1u64;
        let mut follower = Follower::new(1);
        let recent_posts = Mutex::new(0usize);

        // Run 5 ticks: tick 5 spawns async /recent for account 1001.
        for _ in 0..RECENT_EVERY {
            assert!(follower.step(port, &recent_on, &selection, &starts, &|n| {
                if matches!(n, News::Recent(..)) {
                    *recent_posts.lock().unwrap() += 1;
                }
                true
            }));
        }
        recent_entered_rx.recv_timeout(Duration::from_secs(2)).expect("/recent should start asynchronously");

        // While /recent is blocked, live /poll continues unhindered.
        for _ in 0..3 {
            assert!(follower.step(port, &recent_on, &selection, &starts, &|_| true));
        }
        assert_eq!(poll_count.load(Ordering::SeqCst), u64::from(RECENT_EVERY) + 3);

        // Switch account before /recent finishes: stale result for 1001 must be dropped.
        selection.choose(Some(2002), 7);
        block_tx.send(()).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while follower.recent_job.as_ref().is_some_and(|h| !h.is_finished()) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(follower.step(port, &recent_on, &selection, &starts, &|n| {
            if matches!(n, News::Recent(..)) {
                *recent_posts.lock().unwrap() += 1;
            }
            true
        }));
        assert_eq!(*recent_posts.lock().unwrap(), 0, "stale /recent response after account switch must be dropped");
    }

    #[test]
    fn recent_is_asked_for_the_account_last_played_one_picked_or_all() {
        let paths = |days| [None, Some(2002), Some(ALL)].map(|a| recent_path(a, days));
        assert_eq!(paths(7), ["/recent", "/recent?account=2002", "/recent?account=all"]);
        assert_eq!(paths(23), ["/recent?days=23", "/recent?account=2002&days=23", "/recent?account=all&days=23"]);
        assert_eq!(recent_path(None, 1), "/recent?days=1");
        assert_eq!(recent_path(None, 365), "/recent?days=365");
    }

    #[test]
    fn recent_rejects_an_unexpected_window_including_an_older_servers_week() {
        let port = spawn_mock(|line, _, mut conn| {
            let body = if line.contains("account=all") { r#"{"stats_days":14}"# } else { "{}" };
            write_http(&mut conn, "200 OK", body);
        });
        let ask = |account, days| get_recent(port, RecentQuery { account, days, revision: 0 });
        assert!(matches!(ask(None, 7), News::Recent(_, Some(_))));
        assert!(matches!(ask(None, 14), News::Recent(_, None)));
        assert!(matches!(ask(Some(ALL), 14), News::Recent(_, Some(_))));
        assert!(matches!(ask(Some(ALL), 30), News::Recent(_, None)));
        assert!(matches!(ask(Some(ALL), 7), News::Recent(_, None)));
    }

    #[test]
    fn recent_poll_discards_a_previous_period_and_loads_the_new_one() {
        let port = spawn_mock(|line, _, mut conn| {
            let body = match line.split_whitespace().nth(1) {
                Some("/poll") => r#"{"cursor":"1","reset":false,"battle":null,"frames":null,"live":null,"swings":null,"latest":null}"#,
                Some("/recent?account=all&days=14") => r#"{"stats_days":14}"#,
                Some("/recent?account=all&days=23") => r#"{"stats_days":23}"#,
                _ => "{}",
            };
            write_http(&mut conn, "200 OK", body);
        });
        let recent_on = AtomicBool::new(true);
        let selection = RecentSelection::default();
        selection.choose(Some(ALL), 14);
        let delivered = Mutex::new(Vec::new());
        let post = |n| {
            match n {
                News::Recent(requested, Some(answer)) => delivered.lock().unwrap().push((requested.days, answer.window_days())),
                News::Recent(_, None) => panic!("unexpected /recent reply"),
                _ => {}
            }
            true
        };
        let mut follower = Follower::new(1);
        for pass in 0..2 {
            follower.poll.n = RECENT_EVERY - 1;
            assert!(follower.step(port, &recent_on, &selection, &|| 1, &post));
            let job = follower.recent_job.as_ref().unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(2);
            while !job.is_finished() {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(5));
            }
            // Change the window before the follower picks up the finished 14-day request.
            selection.choose(Some(ALL), 23);
            assert!(follower.step(port, &recent_on, &selection, &|| 1, &post));
            assert_eq!(delivered.lock().unwrap().len(), pass);
        }
        assert_eq!(*delivered.lock().unwrap(), [(23, 23)]);
    }

    #[test]
    fn local_key_cache_reuses_until_gen_bump_or_403() {
        let reads = AtomicU64::new(0);
        let disk_key = Mutex::new(String::new());
        let cache = Mutex::new(KeyCache::new());
        let read = || {
            reads.fetch_add(1, Ordering::SeqCst);
            disk_key.lock().unwrap().clone()
        };

        // Empty reads are not cached.
        assert_eq!(cached_local_key(&cache, 1, read), "");
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        *disk_key.lock().unwrap() = "key-1".into();
        assert_eq!(cached_local_key(&cache, 1, read), "key-1");
        assert_eq!(cached_local_key(&cache, 1, read), "key-1");
        assert_eq!(reads.load(Ordering::SeqCst), 2);

        // Generation bump refreshes from disk.
        *disk_key.lock().unwrap() = "key-2".into();
        assert_eq!(cached_local_key(&cache, 2, read), "key-2");
        assert_eq!(reads.load(Ordering::SeqCst), 3);

        // 403 invalidates, re-reads once, and retries once only when the key changed.
        let seen_keys = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_c = seen_keys.clone();
        let port = spawn_mock(move |_line, headers, mut conn| {
            let key = headers.iter().find(|(k, _)| k == "x-radar-key").map(|(_, v)| v.clone()).unwrap_or_default();
            seen_c.lock().unwrap().push(key.clone());
            if key == "key-3" {
                write_http(&mut conn, "200 OK", "ok");
            } else {
                write_http(&mut conn, "403 Forbidden", "");
            }
        });
        let starts = || 2u64;
        let resolve = |_| Some(port);
        // Same key on disk -> no retry.
        let (head, _) = exchange_with(&resolve, "POST /refresh", "", "", POLL_TIMEOUT, &cache, &starts, &read).unwrap();
        assert!(head.starts_with("HTTP/1.1 403"));
        assert_eq!(reads.load(Ordering::SeqCst), 4);
        assert_eq!(seen_keys.lock().unwrap().as_slice(), ["key-2"]);

        // Updated key on disk -> retries once with key-3 and succeeds.
        *disk_key.lock().unwrap() = "key-3".into();
        let (head, body) = exchange_with(&resolve, "POST /refresh", "", "", POLL_TIMEOUT, &cache, &starts, &read).unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        assert_eq!(body, "ok");
        assert_eq!(reads.load(Ordering::SeqCst), 5);
        assert_eq!(seen_keys.lock().unwrap().as_slice(), ["key-2", "key-2", "key-3"]);
    }

    #[test]
    fn get_requests_omit_key_header_and_do_not_poison_key_cache() {
        let seen_key_headers = Arc::new(Mutex::new(Vec::<Option<String>>::new()));
        let seen_c = seen_key_headers.clone();
        let port = spawn_mock(move |_line, headers, mut conn| {
            let key = headers.iter().find(|(k, _)| k == "x-radar-key").map(|(_, v)| v.clone());
            seen_c.lock().unwrap().push(key);
            write_http(&mut conn, "200 OK", "ok");
        });

        let reads = AtomicU64::new(0);
        let disk_key = Mutex::new("old-key".to_string());
        let cache = Mutex::new(KeyCache::new());
        let read = || {
            reads.fetch_add(1, Ordering::SeqCst);
            disk_key.lock().unwrap().clone()
        };
        let starts = || 2u64;
        let resolve = |_| {
            // Simulate server writing its fresh key before reporting its port.
            *disk_key.lock().unwrap() = "new-key".into();
            Some(port)
        };

        let (head, body) = exchange_with(&resolve, "GET /history", "", "", POLL_TIMEOUT, &cache, &starts, &read).unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        assert_eq!(body, "ok");
        assert_eq!(reads.load(Ordering::SeqCst), 0, "GET must not read or cache local-api.key");

        let mut ka = KeepAliveConn::new();
        let (head, body) = ka.get(port, "GET /poll", "", POLL_TIMEOUT).unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        assert_eq!(body, "ok");

        assert_eq!(*seen_key_headers.lock().unwrap(), vec![None, None], "GET requests must not send X-Radar-Key");
        assert_eq!(cached_local_key(&cache, 2, read), "new-key", "KEY_CACHE must remain unpoisoned for subsequent layout/POST key reads");
        assert_eq!(reads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn post_resolves_port_before_reading_key_and_snapshots_starts_before_wait() {
        // 1. POST waits for port resolution before reading local-api.key, so it reads the new server's key on first try.
        let seen_keys = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen_c = seen_keys.clone();
        let port = spawn_mock(move |_line, headers, mut conn| {
            let key = headers.iter().find(|(k, _)| k == "x-radar-key").map(|(_, v)| v.clone()).unwrap_or_default();
            seen_c.lock().unwrap().push(key.clone());
            if key == "key-2" || key == "key-1" {
                write_http(&mut conn, "200 OK", "ok");
            } else {
                write_http(&mut conn, "403 Forbidden", "");
            }
        });

        let reads = AtomicU64::new(0);
        let disk_key = Mutex::new("key-1".to_string());
        let cache = Mutex::new(KeyCache::new());
        let read = || {
            reads.fetch_add(1, Ordering::SeqCst);
            disk_key.lock().unwrap().clone()
        };
        let starts = || 2u64;
        let resolve_ready = |_| {
            *disk_key.lock().unwrap() = "key-2".into();
            Some(port)
        };
        let (head, body) = exchange_with(&resolve_ready, "POST /refresh", "", "", POLL_TIMEOUT, &cache, &starts, &read).unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        assert_eq!(body, "ok");
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert_eq!(seen_keys.lock().unwrap().as_slice(), ["key-2"]);
        assert_eq!(cached_local_key(&cache, 2, read), "key-2");
        assert_eq!(reads.load(Ordering::SeqCst), 1);

        // 2. If port resolution returns None, key is never read or cached.
        let empty_cache = Mutex::new(KeyCache::new());
        let no_reads = AtomicU64::new(0);
        assert!(exchange_with(&|_| None, "POST /refresh", "", "", POLL_TIMEOUT, &empty_cache, &|| 1, &|| {
            no_reads.fetch_add(1, Ordering::SeqCst);
            "stale".into()
        })
        .is_none());
        assert_eq!(no_reads.load(Ordering::SeqCst), 0);

        // 3. Concurrent restart bumping STARTS during port_with_wait must not stamp the prior server's key under the newer generation.
        let race_cache = Mutex::new(KeyCache::new());
        let race_starts = AtomicU64::new(1);
        let race_disk = Mutex::new("key-1".to_string());
        let race_reads = AtomicU64::new(0);
        let race_read = || {
            race_reads.fetch_add(1, Ordering::SeqCst);
            race_disk.lock().unwrap().clone()
        };
        let race_resolve = |_| {
            // Restart starts after STARTS=1 was snapshotted, before server 2 writes key-2.
            race_starts.store(2, Ordering::SeqCst);
            Some(port)
        };
        let (head, _) = exchange_with(
            &race_resolve,
            "POST /refresh",
            "",
            "",
            POLL_TIMEOUT,
            &race_cache,
            &|| race_starts.load(Ordering::SeqCst),
            &race_read,
        )
        .unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        // Server 2 now writes key-2; gen 2 lookup must miss gen 1's cached key and read key-2.
        *race_disk.lock().unwrap() = "key-2".into();
        assert_eq!(cached_local_key(&race_cache, 2, race_read), "key-2");
        assert_eq!(race_reads.load(Ordering::SeqCst), 2);

        // 4. A lagging older generation must not downgrade an already-cached newer generation.
        assert_eq!(cached_local_key(&race_cache, 1, || "lagging-key".into()), "lagging-key");
        assert_eq!(cached_local_key(&race_cache, 2, race_read), "key-2");
        assert_eq!(race_reads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn post_403_retry_resolves_port_and_snapshots_starts_before_refresh() {
        let port = spawn_mock(move |_line, headers, mut conn| {
            let key = headers.iter().find(|(k, _)| k == "x-radar-key").map(|(_, v)| v.clone()).unwrap_or_default();
            if key == "key-2" {
                write_http(&mut conn, "200 OK", "retried");
            } else {
                write_http(&mut conn, "403 Forbidden", "");
            }
        });

        let cache = Mutex::new(KeyCache::new());
        let starts = AtomicU64::new(1);
        let disk_key = Mutex::new("key-1".to_string());
        let calls = AtomicU64::new(0);
        let read = || disk_key.lock().unwrap().clone();
        // Seed gen 1 with stale key-1.
        assert_eq!(cached_local_key(&cache, 1, read), "key-1");

        let resolve = |_| {
            let n = calls.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                // First attempt runs under gen 1; before retry begins, server 2 starts.
                starts.store(2, Ordering::SeqCst);
            } else {
                // Retry waits for server 2's key-2, while a concurrent restart bumps STARTS to 3 before key-3 exists.
                *disk_key.lock().unwrap() = "key-2".into();
                starts.store(3, Ordering::SeqCst);
            }
            Some(port)
        };
        let (head, body) = exchange_with(
            &resolve,
            "POST /refresh",
            "",
            "",
            POLL_TIMEOUT,
            &cache,
            &|| starts.load(Ordering::SeqCst),
            &read,
        )
        .unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        assert_eq!(body, "retried");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        // Server 3 now writes key-3; gen 3 must not be poisoned by key-2 from retry_starts == 2.
        *disk_key.lock().unwrap() = "key-3".into();
        assert_eq!(cached_local_key(&cache, 3, read), "key-3");
    }

    #[test]
    fn poll_reuses_keep_alive_connection_and_reconnects_after_drop() {
        let battle = fixture_battle();
        let accepts = Arc::new(AtomicU64::new(0));
        let reqs = Arc::new(AtomicU64::new(0));
        let cursors = Arc::new(Mutex::new(Vec::<Option<String>>::new()));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (accepts_c, reqs_c, cursors_c) = (accepts.clone(), reqs.clone(), cursors.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming().flatten() {
                let conn_no = accepts_c.fetch_add(1, Ordering::SeqCst);
                let mut reader = BufReader::new(conn);
                loop {
                    let mut head = String::new();
                    let mut line = String::new();
                    let mut eof = false;
                    loop {
                        line.clear();
                        match reader.read_line(&mut line) {
                            Ok(0) | Err(_) => {
                                eof = true;
                                break;
                            }
                            Ok(_) if line == "\r\n" || line == "\n" => break,
                            Ok(_) => head.push_str(&line),
                        }
                    }
                    if eof {
                        break;
                    }
                    let cur = head
                        .lines()
                        .skip(1)
                        .filter_map(|l| l.split_once(':'))
                        .find(|(k, _)| k.eq_ignore_ascii_case("x-radar-cursor"))
                        .map(|(_, v)| v.trim().to_string());
                    cursors_c.lock().unwrap().push(cur);
                    let n = reqs_c.fetch_add(1, Ordering::SeqCst);
                    let body = if n == 0 {
                        format!(r#"{{"cursor":"1.1.1.0","reset":true,"battle":{battle},"frames":[],"live":null,"swings":[],"latest":null}}"#)
                    } else {
                        format!(r#"{{"cursor":"1.1.1.{n}","reset":false,"battle":null,"frames":null,"live":null,"swings":null,"latest":null}}"#)
                    };
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
                        body.len()
                    );
                    if reader.get_mut().write_all(reply.as_bytes()).is_err() {
                        break;
                    }
                    // Drop the first connection after serving 3 requests to force a transparent reconnect.
                    if conn_no == 0 && n == 2 {
                        break;
                    }
                }
            }
        });

        let starts = || 1u64;
        let mut state = PollState::new(1);
        for _ in 0..4 {
            assert!(state.poll_once(port, &starts, &|_| true));
        }
        assert_eq!(accepts.load(Ordering::SeqCst), 2, "first 3 polls reuse 1 conn, 4th reconnects cleanly");
        assert_eq!(state.cursor, "1.1.1.3");
        assert_eq!(
            *cursors.lock().unwrap(),
            vec![None, Some("1.1.1.0".into()), Some("1.1.1.1".into()), Some("1.1.1.2".into())]
        );

        // Connection: close without Content-Length reads body until EOF.
        let eof_port = spawn_mock(|_line, _headers, mut conn| {
            let _ = conn.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nhello-eof");
        });
        let mut ka = KeepAliveConn::new();
        let (head, body) = ka.get(eof_port, "GET /raw", "", POLL_TIMEOUT).unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        assert_eq!(body, "hello-eof");
        assert!(ka.reader.is_none());
    }

    #[test]
    fn read_http_response_rejects_oversized_te_and_1xx_desync() {
        let feed = |bytes: &'static [u8]| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let handle = std::thread::spawn(move || {
                if let Ok((mut s, _)) = listener.accept() {
                    let _ = s.write_all(bytes);
                }
            });
            let client = TcpStream::connect(addr).unwrap();
            client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let res = read_http_response(&mut BufReader::new(client), std::time::Instant::now() + Duration::from_secs(2));
            let _ = handle.join();
            res
        };
        assert!(matches!(feed(b"HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551615\r\nConnection: keep-alive\r\n\r\n"), Err(ReadErr::Bad)));
        assert!(matches!(feed(b"HTTP/1.1 200 OK\r\nContent-Length: 67108865\r\nConnection: close\r\n\r\n"), Err(ReadErr::Bad)));
        assert!(matches!(feed(b"HTTP/1.1 200 OK\r\nContent-Length: +5\r\nConnection: close\r\n\r\nhello"), Err(ReadErr::Bad)));
        assert!(matches!(feed(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5\r\nhello\r\n0\r\n\r\n"), Err(ReadErr::Bad)));

        let (_, _, keep) = feed(b"HTTP/1.1 100 Continue\r\nConnection: keep-alive\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").unwrap();
        assert!(!keep, "1xx must never stay keep-alive and desync following response");

        // Unterminated header exceeding MAX_RESP_HEAD is rejected without unbounded growth.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let chunk = vec![b'a'; 8192];
                for _ in 0..16 {
                    if s.write_all(&chunk).is_err() {
                        break;
                    }
                }
            }
        });
        let client = TcpStream::connect(addr).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        assert!(matches!(read_http_response(&mut BufReader::new(client), std::time::Instant::now() + Duration::from_secs(2)), Err(ReadErr::Bad)));
        let _ = handle.join();
    }

    #[test]
    fn poll_and_legacy_tag_live_news_with_starts_generation() {
        let battle = fixture_battle();
        let frames = fixture_frames();
        let step = Arc::new(AtomicU64::new(0));
        let step_c = step.clone();
        let joint = r#"{"rev":3,"active":true,"lib_id":"m","p":0.6,"opening":0.55,"five":0.58,"has_credit":false,"curve":[],"damage_est":[],"d19_stop":null}"#;
        let mut state = PollState::new(5);
        let port = poll_fixture(&mut state, 2, move |line, _headers| {
            let path = line.split_whitespace().nth(1).unwrap_or_default().to_string();
            if path == "/poll" {
                let n = step_c.fetch_add(1, Ordering::SeqCst);
                let body = match n {
                    0 => format!(r#"{{"cursor":"1","reset":true,"battle":{battle},"frames":[],"live":null,"swings":[],"latest":null,"joint":{joint}}}"#),
                    1 => format!(r#"{{"cursor":"2","reset":false,"battle":{battle},"frames":null,"live":{},"swings":[],"latest":null,"joint":{joint}}}"#, frames[0]),
                    _ => return ("204 No Content", String::new()),
                };
                ("200 OK", body)
            } else if path == "/battle" {
                ("200 OK", battle.clone())
            } else if path == "/frames" || path == "/swings" {
                ("200 OK", "[]".into())
            } else if path == "/live" {
                ("200 OK", frames[1].clone())
            } else {
                ("204 No Content", String::new())
            }
        });

        let starts_val = AtomicU64::new(5);
        let starts_now = || starts_val.load(Ordering::SeqCst);
        let seen = Mutex::new(Vec::<(&'static str, u64)>::new());
        let record = |n: News| {
            let tag = match n {
                News::Battle(g, _, _) => ("battle", g),
                News::Update(g, _) => ("update", g),
                News::Frame(g, _) => ("frame", g),
                News::Joint(g, _) => ("joint", g),
                News::Swings(None, g, _) => ("swings", g),
                _ => return true,
            };
            seen.lock().unwrap().push(tag);
            true
        };
        assert!(state.poll_once(port, &starts_now, &record));
        assert!(state.poll_once(port, &starts_now, &record));
        // Advance generation and fall back to legacy polling: every live News carries generation 6.
        starts_val.store(6, Ordering::SeqCst);
        assert!(state.poll_once(port, &starts_now, &record));
        assert!(state.poll_once(port, &starts_now, &record));
        assert!(state.conn.prepared.is_empty(), "the new generation must reconnect");
        let got = seen.lock().unwrap().clone();
        assert_eq!(
            got,
            vec![
                ("battle", 5),
                ("joint", 5),
                ("swings", 5),
                ("update", 5),
                ("frame", 5),
                ("joint", 5),
                ("swings", 5),
                ("battle", 6),
                ("swings", 6),
                ("frame", 6),
                ("swings", 6),
            ]
        );
    }

    #[test]
    fn read_receipt_retries_transient_failures_but_stops_on_success_or_restart() {
        let ok = || Some(("HTTP/1.1 200 OK".to_owned(), r#"{"replies":[]}"#.to_owned()));
        let mut attempts = 0;
        let result = mark_replies_read_with(7, || 7, || {
            attempts += 1;
            match attempts {
                1 => None,
                2 => Some(("HTTP/1.1 200 OK".to_owned(), r#"{"error":"busy"}"#.to_owned())),
                _ => ok(),
            }
        }, |_| {});
        assert!(matches!(result, Some(News::FeedbackReplies { starts: 7, from_mark_read: true, .. })));
        assert_eq!(attempts, 3);

        let mut attempts = 0;
        assert!(mark_replies_read_with(7, || 7, || { attempts += 1; None }, |_| {}).is_none());
        assert_eq!(attempts, 3);
        let generation = std::cell::Cell::new(7);
        let mut attempts = 0;
        let stale = mark_replies_read_with(7, || generation.get(), || {
            attempts += 1;
            generation.set(8);
            ok()
        }, |_| {});
        assert!(stale.is_none());
        assert_eq!(attempts, 1);
    }

    #[test]
    fn feedback_replies_uses_poll_timeout_instead_of_30s() {
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let release_rx = Arc::new(Mutex::new(release_rx));
        let replies_hits = Arc::new(AtomicU64::new(0));
        let replies_hits_c = replies_hits.clone();
        let port = spawn_mock(move |line, _headers, mut conn| {
            let path = line.split_whitespace().nth(1).unwrap_or_default();
            if path == "/poll" {
                let body = r#"{"cursor":"1","reset":false,"battle":null,"frames":null,"live":null,"swings":null,"latest":null}"#;
                write_http(&mut conn, "200 OK", body);
            } else if path == "/feedback/replies" {
                replies_hits_c.fetch_add(1, Ordering::SeqCst);
                if matches!(
                    release_rx.lock().unwrap().recv_timeout(POLL_TIMEOUT + Duration::from_secs(3)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ) {
                    write_http(&mut conn, "200 OK", r#"{"replies":[]}"#);
                }
            } else {
                write_http(&mut conn, "204 No Content", "");
            }
        });

        let recent_on = AtomicBool::new(false);
        let selection = RecentSelection::default();
        let starts = || 1u64;
        let mut follower = Follower::new(1);
        let got_replies = AtomicBool::new(false);

        let t0 = std::time::Instant::now();
        assert!(follower.step(port, &recent_on, &selection, &starts, &|n| {
            if matches!(n, News::FeedbackReplies { .. }) {
                got_replies.store(true, Ordering::SeqCst);
            }
            true
        }));
        let elapsed = t0.elapsed();
        let _ = release_tx.send(());

        assert_eq!(replies_hits.load(Ordering::SeqCst), 1);
        assert!(!got_replies.load(Ordering::SeqCst), "slow /feedback/replies must time out instead of delivering late reply");
        assert!(
            elapsed >= Duration::from_secs(1) && elapsed < POLL_TIMEOUT + Duration::from_secs(3),
            "expected /feedback/replies timeout near POLL_TIMEOUT ({POLL_TIMEOUT:?}), got {elapsed:?}"
        );
    }

    #[test]
    fn feedback_replies_drops_stale_reply_when_starts_changes() {
        let reply_json = r#"{"replies":[{"id":"F20261226-0123abcd","rev":1,"text":"收到","replied_at_utc":"2026-12-26T00:00:00Z","orig_text":"测试","unread":true}]}"#;
        let starts_val = Arc::new(AtomicU64::new(1));
        let starts_in_server = starts_val.clone();
        let bump_on_replies = Arc::new(AtomicBool::new(false));
        let bump_c = bump_on_replies.clone();
        let send_swings = Arc::new(AtomicBool::new(false));
        let send_swings_c = send_swings.clone();
        let replies_hits = Arc::new(AtomicU64::new(0));
        let replies_hits_c = replies_hits.clone();

        let port = spawn_mock(move |line, _headers, mut conn| {
            let path = line.split_whitespace().nth(1).unwrap_or_default();
            if path == "/poll" {
                let body = if send_swings_c.load(Ordering::SeqCst) {
                    r#"{"cursor":"1","reset":false,"battle":null,"frames":null,"live":null,"swings":[],"latest":null}"#
                } else {
                    r#"{"cursor":"1","reset":false,"battle":null,"frames":null,"live":null,"swings":null,"latest":null}"#
                };
                write_http(&mut conn, "200 OK", body);
            } else if path == "/feedback/replies" {
                replies_hits_c.fetch_add(1, Ordering::SeqCst);
                if bump_c.load(Ordering::SeqCst) {
                    starts_in_server.fetch_add(1, Ordering::SeqCst);
                }
                write_http(&mut conn, "200 OK", reply_json);
            } else {
                write_http(&mut conn, "204 No Content", "");
            }
        });

        let recent_on = AtomicBool::new(false);
        let selection = RecentSelection::default();
        let starts_now = || starts_val.load(Ordering::SeqCst);

        // 1. Same generation: replies are delivered normally with matching starts tag.
        let mut same_gen = Follower::new(1);
        let delivered = Mutex::new(Vec::<(u64, String, bool)>::new());
        assert!(same_gen.step(port, &recent_on, &selection, &starts_now, &|n| {
            if let News::FeedbackReplies { starts, items, from_mark_read } = n {
                delivered.lock().unwrap().extend(items.into_iter().map(|r| (starts, r.id, from_mark_read)));
            }
            true
        }));
        assert_eq!(delivered.lock().unwrap().as_slice(), [(1, "F20261226-0123abcd".into(), false)]);
        assert_eq!(replies_hits.load(Ordering::SeqCst), 1);

        // 2. Generation bumps while GET /feedback/replies is in flight: stale reply must be dropped.
        bump_on_replies.store(true, Ordering::SeqCst);
        let mut mid_flight = Follower::new(1);
        let posted_stale = AtomicBool::new(false);
        assert!(mid_flight.step(port, &recent_on, &selection, &starts_now, &|n| {
            if matches!(n, News::FeedbackReplies { .. }) {
                posted_stale.store(true, Ordering::SeqCst);
            }
            true
        }));
        assert_eq!(replies_hits.load(Ordering::SeqCst), 2);
        assert!(!posted_stale.load(Ordering::SeqCst), "stale /feedback/replies after restart must not be posted");
        assert_eq!(mid_flight.poll.starts, 2);

        // 3. Generation bumps after /poll finishes and before /feedback/replies starts: skip request and do not post.
        bump_on_replies.store(false, Ordering::SeqCst);
        send_swings.store(true, Ordering::SeqCst);
        let mut pre_check = Follower::new(2);
        let posted_pre = AtomicBool::new(false);
        assert!(pre_check.step(port, &recent_on, &selection, &starts_now, &|n| {
            match n {
                News::Swings(..) => starts_val.store(3, Ordering::SeqCst),
                News::FeedbackReplies { .. } => posted_pre.store(true, Ordering::SeqCst),
                _ => {}
            }
            true
        }));
        assert_eq!(replies_hits.load(Ordering::SeqCst), 2, "must skip /feedback/replies when starts already changed");
        assert!(!posted_pre.load(Ordering::SeqCst));
        assert_eq!(pre_check.poll.starts, 3);
    }

    #[test]
    fn feedback_replies_slow_drip_enforces_total_deadline() {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_c = stop.clone();
        let port = spawn_mock(move |line, _headers, mut conn| {
            let _ = conn.set_nodelay(true);
            let path = line.split_whitespace().nth(1).unwrap_or_default();
            if path == "/feedback/replies" {
                let body = br#"{"replies":[]}"#;
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                if conn.write_all(head.as_bytes()).is_err() {
                    return;
                }
                for &b in body {
                    if stop_c.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(350));
                    if conn.write_all(&[b]).is_err() {
                        return;
                    }
                }
            } else if path == "/slow-head" {
                let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                for &b in raw {
                    if stop_c.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                    if conn.write_all(&[b]).is_err() {
                        return;
                    }
                }
            } else if path == "/slow-eof" {
                if conn.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").is_err() {
                    return;
                }
                for _ in 0..12 {
                    if stop_c.load(Ordering::SeqCst) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                    if conn.write_all(b"x").is_err() {
                        return;
                    }
                }
            } else {
                write_http(&mut conn, "204 No Content", "");
            }
        });

        // 1. Slow-drip body on GET /feedback/replies (14 * 350ms = 4.9s) must abort near POLL_TIMEOUT (2s).
        let t0 = std::time::Instant::now();
        let got = get_feedback_replies(port, 1);
        let elapsed = t0.elapsed();
        assert!(got.is_none(), "slow-drip /feedback/replies must time out at total deadline");
        assert!(
            elapsed >= Duration::from_millis(1500) && elapsed < Duration::from_millis(3500),
            "expected slow-drip timeout near POLL_TIMEOUT ({POLL_TIMEOUT:?}), got {elapsed:?}"
        );

        // 2. Slow-drip header and EOF-framed body also obey the total deadline instead of resetting per read.
        let cache = Mutex::new(KeyCache::new());
        let short_wait = Duration::from_millis(350);
        for path in ["GET /slow-head", "GET /slow-eof"] {
            let t1 = std::time::Instant::now();
            let res = exchange_with(&|_| Some(port), path, "", "", short_wait, &cache, &|| 1, &String::new);
            let dt = t1.elapsed();
            assert!(res.is_none(), "{path} slow-drip must time out");
            assert!(dt < Duration::from_millis(900), "{path} exceeded total deadline budget: {dt:?}");
        }
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn exchange_port_wait_budget_is_capped_by_request_wait_and_deadline() {
        let cache = Mutex::new(KeyCache::new());

        // 1. Short wait (POLL_TIMEOUT = 2s) caps port_with_wait to <= 2s, never PORT_WAIT (15s).
        let seen_short = Mutex::new(Vec::<Duration>::new());
        let res = exchange_with(
            &|cap| {
                seen_short.lock().unwrap().push(cap);
                None
            },
            "GET /feedback/replies",
            "",
            "",
            POLL_TIMEOUT,
            &cache,
            &|| 1,
            &String::new,
        );
        assert!(res.is_none());
        let caps = seen_short.lock().unwrap().clone();
        assert_eq!(caps.len(), 1);
        assert!(caps[0] > Duration::ZERO && caps[0] <= POLL_TIMEOUT && caps[0] < crate::PORT_WAIT, "got {caps:?}");

        // 2. Long wait (> PORT_WAIT) still caps port_with_wait at PORT_WAIT (15s).
        let seen_long = Mutex::new(Vec::<Duration>::new());
        let res = exchange_with(
            &|cap| {
                seen_long.lock().unwrap().push(cap);
                None
            },
            "GET /history",
            "",
            "",
            Duration::from_secs(30),
            &cache,
            &|| 1,
            &String::new,
        );
        assert!(res.is_none());
        let long_caps = seen_long.lock().unwrap().clone();
        assert_eq!(long_caps.len(), 1);
        assert!(long_caps[0] <= crate::PORT_WAIT, "got {long_caps:?}");

        // 3. Time spent resolving port == 0 is charged against the same end-to-end deadline.
        let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
        let done_rx = Arc::new(Mutex::new(done_rx));
        let slow_port = spawn_mock(move |_line, _headers, mut conn| {
            if matches!(done_rx.lock().unwrap().recv_timeout(Duration::from_millis(550)), Err(std::sync::mpsc::RecvTimeoutError::Timeout)) {
                write_http(&mut conn, "200 OK", "late");
            }
        });
        let t0 = std::time::Instant::now();
        let res = exchange_with(
            &|cap| {
                assert!(cap <= Duration::from_millis(400));
                std::thread::sleep(Duration::from_millis(250));
                Some(slow_port)
            },
            "GET /feedback/replies",
            "",
            "",
            Duration::from_millis(400),
            &cache,
            &|| 1,
            &String::new,
        );
        let elapsed = t0.elapsed();
        let _ = done_tx.send(());
        assert!(res.is_none(), "port wait + response read exceeding wait must time out");
        assert!(elapsed < Duration::from_millis(700), "port wait must share the total deadline, got {elapsed:?}");

        // 4. POST 403 retry also passes the shrunken remaining budget to the second port resolution.
        let attempt = Arc::new(AtomicU64::new(0));
        let attempt_c = attempt.clone();
        let retry_port = spawn_mock(move |_line, _headers, mut conn| {
            let n = attempt_c.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                std::thread::sleep(Duration::from_millis(120));
                write_http(&mut conn, "403 Forbidden", "");
            } else {
                write_http(&mut conn, "200 OK", "ok");
            }
        });
        let retry_cache = Mutex::new(KeyCache::new());
        let key_seq = AtomicU64::new(0);
        let retry_caps = Mutex::new(Vec::<Duration>::new());
        let (head, body) = exchange_with(
            &|cap| {
                retry_caps.lock().unwrap().push(cap);
                Some(retry_port)
            },
            "POST /feedback/replies/read",
            "",
            "{}",
            Duration::from_millis(800),
            &retry_cache,
            &|| 1,
            &|| format!("k-{}", key_seq.fetch_add(1, Ordering::SeqCst)),
        )
        .unwrap();
        assert!(head.starts_with("HTTP/1.1 200"));
        assert_eq!(body, "ok");
        let caps = retry_caps.lock().unwrap().clone();
        assert_eq!(caps.len(), 2);
        assert!(caps[1] < caps[0], "403 retry must deduct elapsed time from port wait cap: {caps:?}");
    }

    #[test]
    fn feedback_replies_fetches_immediately_on_next_step_after_starts_reset() {
        let reply_json = r#"{"replies":[{"id":"F20261226-feedbeef","rev":1,"text":"重启后新回信","replied_at_utc":"2026-12-26T03:00:00Z","orig_text":null,"unread":true}]}"#;
        let starts_val = Arc::new(AtomicU64::new(2));
        let send_swings = Arc::new(AtomicBool::new(true));
        let send_swings_c = send_swings.clone();
        let replies_hits = Arc::new(AtomicU64::new(0));
        let replies_hits_c = replies_hits.clone();

        let port = spawn_mock(move |line, _headers, mut conn| {
            let path = line.split_whitespace().nth(1).unwrap_or_default();
            if path == "/poll" {
                let body = if send_swings_c.swap(false, Ordering::SeqCst) {
                    r#"{"cursor":"1","reset":false,"battle":null,"frames":null,"live":null,"swings":[],"latest":null}"#
                } else {
                    r#"{"cursor":"1","reset":false,"battle":null,"frames":null,"live":null,"swings":null,"latest":null}"#
                };
                write_http(&mut conn, "200 OK", body);
            } else if path == "/feedback/replies" {
                replies_hits_c.fetch_add(1, Ordering::SeqCst);
                write_http(&mut conn, "200 OK", reply_json);
            } else {
                write_http(&mut conn, "204 No Content", "");
            }
        });

        let recent_on = AtomicBool::new(false);
        let selection = RecentSelection::default();
        let starts_now = || starts_val.load(Ordering::SeqCst);
        let mut follower = Follower::new(2);

        // Tick 1: starts changes to 3 right after /poll finishes -> /feedback/replies is skipped and reset runs.
        let delivered = Mutex::new(Vec::<(u64, String)>::new());
        assert!(follower.step(port, &recent_on, &selection, &starts_now, &|n| {
            match n {
                News::Swings(..) => starts_val.store(3, Ordering::SeqCst),
                News::FeedbackReplies { starts, items, .. } => {
                    delivered.lock().unwrap().extend(items.into_iter().map(|r| (starts, r.id)));
                }
                _ => {}
            }
            true
        }));
        assert_eq!(replies_hits.load(Ordering::SeqCst), 0);
        assert_eq!(follower.poll.starts, 3);
        assert!(follower.poll.replies_due);

        // Tick 2 (n == 2, well before REPLIES_EVERY == 15): immediately fetches replies for generation 3.
        assert!(follower.step(port, &recent_on, &selection, &starts_now, &|n| {
            if let News::FeedbackReplies { starts, items, from_mark_read } = n {
                assert!(!from_mark_read);
                delivered.lock().unwrap().extend(items.into_iter().map(|r| (starts, r.id)));
            }
            true
        }));
        assert_eq!(replies_hits.load(Ordering::SeqCst), 1);
        assert!(!follower.poll.replies_due);
        assert_eq!(delivered.lock().unwrap().as_slice(), [(3, "F20261226-feedbeef".into())]);

        // Tick 3 (n == 3): replies_due is now cleared, so normal cadence resumes without fetching every tick.
        assert!(follower.step(port, &recent_on, &selection, &starts_now, &|_| true));
        assert_eq!(replies_hits.load(Ordering::SeqCst), 1);
    }
}
