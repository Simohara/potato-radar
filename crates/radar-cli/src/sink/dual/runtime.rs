//! The private library receives the same inputs as the original S120 list.
//! Only the selected rows, not the full scores, cross the library boundary.
use super::*;
use radar_joint::s120::DualSession;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub(crate) struct Projection {
    pub version: u8,
    pub sec: u32,
    pub rows: Vec<SinkRow>,
    pub mini: Option<SinkRow>,
}

pub(crate) struct Runtime {
    state: Dual,
    engine: Engine,
    seq: u64,
}
struct Engine {
    handle: Option<DualSession>,
    header: Value,
    ranked: Option<Ranked>,
}

impl Provider for Engine {
    fn negotiate(&mut self, binding: Binding, version: u8, masks: [u8; 2], library: &str) -> bool {
        if library != radar_joint::LIB_ID { return false; }
        let req = json!({"token":binding.token,"abi":version,"masks":masks,"seats":binding.seats,"head":self.header.take()});
        self.handle = DualSession::open(&serde_json::to_vec(&req).unwrap_or_default());
        self.handle.is_some()
    }
    fn advance(&mut self, _: Frame, _: &[SinkObservation]) -> Result<Option<Ranked>, &'static str> {
        Ok(self.ranked.take())
    }
}

type Reply = (
    u64,
    u32,
    u32,
    bool,
    Vec<(u8, f64, f64)>,
    Option<(u8, f64)>,
    Vec<(i64, f64)>,
);

impl Runtime {
    pub(crate) fn open(region: &str, head: &Value) -> Option<Self> {
        let meta = &head["battle_meta"];
        let roster = head["roster"].as_array()?;
        let me = roster.iter().find(|r| r["is_self"] == true)?;
        let mut ordered = roster.iter().collect::<Vec<_>>();
        ordered.sort_by_key(|r| r["team_id"] != me["team_id"]);
        let seats = ordered
            .into_iter()
            .map(|r| Some((r["account_id"].as_i64()?, r["vehicle_id"].as_i64()?)))
            .collect::<Option<Vec<_>>>()?
            .try_into()
            .ok()?;
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let binding = Binding {
            token: NEXT.fetch_add(1, Ordering::Relaxed),
            viewer: me["account_id"].as_i64()?,
            seats,
        };
        let mut engine = Engine {
            handle: None,
            header: head.clone(),
            ranked: None,
        };
        let state = Dual::open(
            Some(&mut engine),
            binding,
            true,
            2,
            meta["source_kind"] == "live",
            region,
            meta["match_group"].as_str()?,
            &meta["game_version_xml"].as_str()?.replace(' ', ""),
            radar_joint::LIB_ID,
        );
        state.binding?;
        Some(Self {
            state,
            engine,
            seq: 0,
        })
    }

    pub(crate) fn take(
        &mut self,
        decoder: &Decoder,
        wm: Option<&JointWatermark>,
        clock: f64,
        live: &Value,
        callbacks: &[Value],
        inputs: &[Value],
        maxima: &[Value],
        fresh: bool,
        issued: bool,
        original: &[SinkRow],
    ) -> Option<Update> {
        let b = self.state.binding?;
        let ms = clock * 1000.;
        if !(0.0..=f64::from(u32::MAX)).contains(&ms) {
            return None;
        }
        let ms = ms as u32;
        // Countdown packets can be held while the roster resolves. They carry opening
        // inputs but may never certify positions or consumables of a later snapshot.
        let mut events = vec![];
        if live["stage"] == 0 && !live["sec"].is_null() {
            let sec = u32::try_from(live["sec"].as_i64()?).ok()?;
            if !b.matches(decoder) {
                return None;
            }
            let obs = decoder.sink_prefix(&mut self.state.cursor, b.token, wm?, sec, ms)?;
            for o in obs {
                if !b.seats.iter().any(|s| s.1 == o.vehicle) {
                    return None;
                }
                let event = match o.event {
                    SinkEvent::Use { kind, work } => {
                        json!([o.vehicle, o.sec, o.ms, "u", kind, work])
                    }
                    SinkEvent::Position(x, z) => json!([o.vehicle, o.sec, o.ms, "p", x, z]),
                    SinkEvent::Status { .. } => continue,
                };
                events.push((o.sequence, event));
            }
            for v in callbacks.iter().filter(|v| v[0] == "visibility") {
                let at = v[2].as_u64()?;
                let t = v[1].as_u64().or_else(|| (at == 0).then_some(0))?;
                if at >= ms.into() || t > sec.into() {
                    return None;
                }
                events.push((
                    u32::try_from(v[3].as_u64()?).ok()?,
                    json!([v[4], t, at, "v"]),
                ));
            }
            events.sort_unstable_by_key(|v| v.0);
        } else if self.state.last.is_some() {
            return None;
        }
        let events = events.into_iter().map(|v| v.1).collect::<Vec<_>>();
        let msg=serde_json::to_vec(&json!({"token":b.token,"clock":clock,"live":live,"inputs":inputs,"callbacks":callbacks,"fresh":fresh,"maxima":maxima,"events":events})).ok()?;
        let mut buf = [0; 2048];
        let data = self.engine.handle.as_mut()?.push(&msg, &mut buf)?;
        let reply: Option<Reply> = serde_json::from_slice(data).ok()?;
        self.consume(reply, ms, live, issued, fresh, original)
    }

    fn consume(
        &mut self,
        reply: Option<Reply>,
        ms: u32,
        live: &Value,
        issued: bool,
        fresh: bool,
        original: &[SinkRow],
    ) -> Option<Update> {
        let Some((token, sec, alive, new, page, mini, base)) = reply else {
            return (!issued).then_some(Update::Unchanged);
        };
        if issued != new
            || live["sec"] != sec
            || original.len() != base.len()
            || original
                .iter()
                .zip(base)
                .any(|(r, (a, p))| r.account != a || (r.probability - p).abs() > 1e-6)
        {
            return None;
        }
        self.seq += 1;
        let frame = Frame {
            token,
            seq: self.seq,
            sec,
            ms,
            alive,
            fresh,
            issued,
        };
        if issued {
            let page = page
                .into_iter()
                .map(|(seat, page, mini)| Pick { seat, page, mini })
                .collect();
            self.engine.ranked = Some(Ranked { frame, page, mini });
        } else if !page.is_empty() || mini.is_some() {
            return None;
        }
        Some(self.state.step(frame, &[], &mut self.engine))
    }
}
