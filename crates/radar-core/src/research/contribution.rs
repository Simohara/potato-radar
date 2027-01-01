//! On-demand, in-memory projection of an already settled replay. No upload, cache or profile.
use super::results;
use crate::live::replay::{final_xp, xp_columns};
use serde_json::{json, Value};
use std::collections::HashMap;

pub mod local;
pub mod panel;
pub mod pending;

#[derive(Clone, Copy)]
pub struct Member<'a> {
    pub account: i64,
    pub ship: u32,
    pub team: u8,
    pub viewer: bool,
    pub human: bool,
    pub tier: u8,
    pub kind: &'a str,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Fact {
    pub slot: usize,
    pub base: Option<i64>,
    pub scoreboard: Option<u64>,
    pub damage: Option<u64>,
    pub spotting: Option<u64>,
    pub kills: Option<u64>,
}

/// No account IDs, actual XP, result or rank. All edges derived directly from the same rows.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Actions(Value);
impl Actions {
    pub fn input(&self) -> &Value {
        &self.0
    }
}

#[derive(Debug, PartialEq)]
pub struct Settlement {
    pub facts: Vec<Fact>,
    pub actions: Option<Actions>,
}

pub struct Source<'a> {
    pub settled: bool,
    pub session: u64,
    pub revision: u64,
    pub arena_id: u64,
    pub arena: &'a Value,
    pub results: &'a Value,
    pub roster: &'a [Member<'a>],
}

impl Source<'_> {
    pub fn project(&self) -> Option<Settlement> {
        let r = self.results;
        if !self.settled
            || self.arena_id == 0
            || r["arenaUniqueID"].as_u64()? != self.arena_id
            || self.arena["matchGroup"] != "pvp"
            || self.arena["gameType"] != "RandomBattle"
            || r["commonList"][5] != 0
            || self.roster.len() != 24
            || r["playersPublicInfo"].as_object()?.len() != 24
        {
            return None;
        }
        let mut seats = HashMap::new();
        let mut teams = [0; 2];
        for (i, m) in self.roster.iter().enumerate() {
            let row = &r["playersPublicInfo"][m.account.to_string()];
            if m.account <= 0
                || m.ship == 0
                || seats.insert(m.account, i as i64 + 1).is_some()
                || row[7] != m.ship
                || row[6] != m.team
                || m.viewer != (r["accountDBID"] == m.account)
            {
                return None;
            }
            *teams.get_mut(m.team as usize)? += 1;
        }
        if teams != [12, 12] {
            return None;
        }
        let x = results::extract(self.arena, r, &seats)?;
        let host = final_xp(r);
        let mut facts = Vec::new();
        for p in x["results"]["players"].as_array()? {
            let slot = p["seat_id"].as_u64()?.checked_sub(1)? as usize;
            facts.push(Fact {
                slot,
                base: host
                    .as_ref()
                    .and_then(|h| h.get(&self.roster.get(slot)?.account))
                    .copied(),
                scoreboard: p["exp"].as_u64(),
                damage: p["damage"].as_u64(),
                spotting: p["spotting"].as_u64(),
                kills: p["kills"].as_u64(),
            });
        }
        facts.sort_by_key(|p| p.slot);
        let actions = self.actions(&x, &facts);
        Some(Settlement { facts, actions })
    }

    fn actions(&self, x: &Value, facts: &[Fact]) -> Option<Actions> {
        let h = self.arena;
        let r = self.results;
        let version = h["clientVersionFromExe"].as_str()?;
        let scenario = h["scenario"].as_str()?;
        let time = x["results"]["duration_sec"].as_f64()?;
        if self.session == 0
            || self.revision == 0
            || time.fract() != 0.
            || !(1.0..=1200.0).contains(&time)
            || !matches!(
                scenario,
                "domination_2point"
                    | "armsrace"
                    | "domination_3point"
                    | "domination_4point"
                    | "domination_4point_alt"
                    | "domination_localweather_3point_Ocean"
                    | "domination_localweather_3point"
            )
            || !matches!(version, "15,11,0,13699633" | "15,11,0,13699747")
            || h["clientVersionFromXml"] != version
            || x["schema_layout"] != "wg-15.11-550"
            || !xp_columns(r)?.eq([415])
            || x["interaction_check"] != json!({"attacker":true,"victim":true,"kills":true})
        {
            return None;
        }
        let mut edges = Vec::new();
        let mut totals = [[0u64; 6]; 24];
        let mut detected = [0u64; 24];
        let mut players = Vec::new();
        let number = |v: &Value| v.as_u64().filter(|&k| k <= u32::MAX as u64);
        let whole = |v: &Value| {
            v.as_f64()
                .filter(|n| n.fract() == 0. && (0.0..=u32::MAX as f64).contains(n))
                .map(|n| n as u64)
        };
        let pair = |a: &Value, b: &Value| Some(number(a)? + number(b)?);
        for e in x["interactions"].as_array()? {
            let source = e["source_seat"].as_u64()?.checked_sub(1)? as usize;
            let target = e["target_seat"].as_u64()?.checked_sub(1)? as usize;
            let (a, b) = (self.roster.get(source)?, self.roster.get(target)?);
            if e["source_account"] != a.account || e["target_account"] != b.account {
                return None;
            }
            let edge = &r["playersPublicInfo"][a.account.to_string()][417][b.account.to_string()];
            if edge.as_array()?.len() != 238 {
                return None;
            }
            let counts = [
                number(&e["damage_total"])?,
                number(&e["spotting"])?,
                u64::from(e["killed"].as_bool()?),
                pair(&edge[235], &edge[236])?,
                pair(&edge[0], &edge[1])?,
                number(&e["planes_killed"])?,
            ];
            if a.team == b.team {
                if counts != [0; 6] {
                    return None;
                }
                continue;
            }
            detected[target] += counts[4];
            if detected[target] > 1 {
                return None;
            }
            for (n, k) in totals[source].iter_mut().zip(counts) {
                *n += k;
            }
            edges.push(json!({"source":source,"target":target,"counts":counts}));
        }
        if edges.is_empty() {
            return None;
        }
        for p in x["results"]["players"].as_array()? {
            let slot = p["seat_id"].as_u64()?.checked_sub(1)? as usize;
            let m = self.roster.get(slot)?;
            let row = &r["playersPublicInfo"][m.account.to_string()];
            let hp = number(&p["hp_max_result"])?;
            if !m.human
                || hp == 0
                || !(5..=11).contains(&m.tier)
                || !matches!(
                    m.kind,
                    "Submarine" | "Destroyer" | "Battleship" | "Cruiser" | "AirCarrier"
                )
                || self
                    .roster
                    .iter()
                    .any(|v| v.ship == m.ship && (v.kind != m.kind || v.tier != m.tier))
                || facts.get(slot)?.base? as f64 != p["raw_exp"].as_f64()?
            {
                return None;
            }
            let counts = [
                number(&p["damage"])?,
                number(&p["spotting"])?,
                number(&p["kills"])?,
                pair(&row[434], &row[435])?,
                pair(&p["first_ships_spotted"][0], &p["first_ships_spotted"][1])?,
                pair(&p["planes_killed"][0], &p["planes_killed"][1])?,
            ];
            // Spotting already includes all targets. Never add edge credit a second time.
            if totals[slot] != counts {
                return None;
            }
            let potential = ["agro_art", "agro_tpd", "agro_air", "agro_dbomb"]
                .iter()
                .map(|k| {
                    p[*k]
                        .as_f64()
                        .filter(|n| (0.0..=u32::MAX as f64).contains(n))
                })
                .sum::<Option<f64>>()?;
            players.push(json!({"slot":slot,"side":m.team,"ship":m.ship,"kind":m.kind,"tier":m.tier,"hp":hp,
                "totals":counts,"cap":whole(&p["cp_capture_points"])?,"defend":whole(&p["cp_dropped_points"])?,
                "potential":potential,"planes":pair(&row[28],&row[29])?,"drops":number(&row[289])?,"torp":number(&row[423])?}));
        }
        Some(Actions(
            json!({"session":self.session,"revision":self.revision,"stage":"settled","service":"wg",
            "version":version,"mode":"RandomBattle/pvp","all_human":true,"scenario":scenario,"duration":time as u32,
            "players":players,"edges":edges,"complete":true}),
        ))
    }
}

/// The calculator only sees the checked action projection. The host retains
/// the original roster binding and both actual columns across failures.
pub struct Detail {
    pending: pending::Pending<Revision, [u32; 24]>,
}

#[derive(PartialEq, Eq, Clone)]
struct Revision {
    arena: u64,
    roster: Vec<(i64, bool)>,
    actual: Vec<Fact>,
    actions: Actions,
    model: String,
}
impl Detail {
    pub fn open(session: Option<u64>) -> Self {
        let mut pending = pending::Pending::empty();
        pending.reset(session);
        Self { pending }
    }
    pub fn reset(&mut self, session: Option<u64>) {
        self.pending.reset(session);
    }
    pub fn request(
        &mut self,
        src: &Source<'_>,
        approved_model: Option<&str>,
    ) -> Option<(pending::Ticket, Actions)> {
        let input = approved_model.filter(|m| !m.is_empty()).and_then(|model| {
            let settled = src.project()?;
            Some(Revision {
                arena: src.arena_id,
                roster: src.roster.iter().map(|m| (m.account, m.viewer)).collect(),
                actual: settled.facts,
                actions: settled.actions?,
                model: model.to_owned(),
            })
        });
        let pending::Decision::Compute(ticket) =
            self.pending.submit(src.session, src.revision, input)
        else {
            return None;
        };
        Some((ticket, self.pending.key()?.actions.clone()))
    }
    /// Each result must echo the exact directed action table. Totals alone
    /// cannot detect a swap of two targets on a submarine spotting row.
    pub fn finish(
        &mut self,
        ticket: pending::Ticket,
        model: &str,
        echo: &Actions,
        values: Option<[u32; 24]>,
    ) -> bool {
        let matches = self
            .pending
            .key()
            .is_some_and(|v| &v.actions == echo && v.model == model);
        self.pending.finish(ticket, values.filter(|_| matches))
    }
    pub fn estimates(&self) -> Option<&[u32; 24]> {
        self.pending.show()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> (Value, Value, Vec<Member<'static>>) {
        let h = json!({"matchGroup":"pvp","gameType":"RandomBattle","scenario":"domination_3point",
            "clientVersionFromExe":"15,11,0,13699633","clientVersionFromXml":"15,11,0,13699633"});
        let mut r = json!({"commonList":[1,1,1777777777,0,13,0,"",0,900,1,"",0,0,"",{},0,0,0],
            "arenaUniqueID":99,"accountDBID":1,"playersPublicInfo":{}});
        let mut roster = vec![];
        for id in 1..=24 {
            let team = u8::from(id > 12);
            let mut v = vec![json!(0); 550];
            v[0] = json!(id);
            v[6] = json!(team);
            v[7] = json!(100 + id);
            v[15] = json!(15000);
            v[21] = json!(true);
            v[415] = json!(400);
            v[416] = json!(if team == 0 { 600 } else { 400 });
            v[417] = json!({});
            if id == 1 {
                for (target, spot) in [("13", 1100), ("14", 2200)] {
                    let mut e = vec![json!(0); 238];
                    e[237] = json!(spot);
                    v[417][target] = json!(e);
                }
                v[424] = json!(3300);
            }
            r["playersPublicInfo"][id.to_string()] = json!(v);
            roster.push(Member {
                account: id,
                team,
                ship: 100 + id as u32,
                viewer: id == 1,
                human: true,
                tier: 8,
                kind: if id == 1 { "Submarine" } else { "Cruiser" },
            });
        }
        (h, r, roster)
    }
    #[test]
    fn adoption_settled_only_and_target_swap_with_identical_totals() {
        let (h, r, m) = fixture();
        let mut src = Source {
            session: 7,
            revision: 1,
            settled: false,
            arena_id: 99,
            arena: &h,
            results: &r,
            roster: &m,
        };
        assert!(src.project().is_none());
        src.settled = true;
        let facts = src.project().unwrap();
        assert_eq!(
            (
                facts.facts[0].base,
                facts.facts[0].scoreboard,
                facts.facts[0].spotting
            ),
            (Some(400), Some(600), Some(3300))
        );
        let mut d = Detail::open(Some(7));
        let (t, a) = d.request(&src, Some("fixture")).unwrap();
        assert!(a.input()["players"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["kind"] == "Submarine" && p["totals"][1] == 3300));
        assert!(d.finish(t, "fixture", &a, Some([999; 24])));
        let mut changed = r.clone();
        changed["playersPublicInfo"]["1"][417]["13"][237] = json!(2200);
        changed["playersPublicInfo"]["1"][417]["14"][237] = json!(1100);
        src.results = &changed;
        src.revision += 1;
        let (new, _) = d.request(&src, Some("fixture")).unwrap();
        assert!(d.estimates().is_none());
        assert!(!d.finish(t, "fixture", &a, Some([999; 24])));
        assert!(!d.finish(new, "fixture", &a, Some([999; 24])));
        assert_eq!(src.project().unwrap().facts, facts.facts);
        let mut r = r.clone();
        for (key, row) in r["playersPublicInfo"].as_object_mut().unwrap() {
            row[410] = json!(400);
            row[411] = json!(if key.parse::<i32>().unwrap() <= 12 {
                600
            } else {
                400
            });
        }
        let src = Source { results: &r, ..src };
        let ambiguous = src.project().unwrap();
        assert_eq!(ambiguous.facts, facts.facts);
        assert!(ambiguous.actions.is_none());
    }
    #[test]
    fn adoption_same_revision_new_actuals_revoke_only_estimate() {
        let (h, r, m) = fixture();
        let src = Source {
            session: 1,
            revision: 2,
            settled: true,
            arena_id: 99,
            arena: &h,
            results: &r,
            roster: &m,
        };
        let mut d = Detail::open(Some(1));
        let (ticket, actions) = d.request(&src, Some("fixture")).unwrap();
        assert!(d.finish(ticket, "fixture", &actions, Some([1; 24])));
        assert!(d.request(&src, Some("fixture")).is_none());
        assert!(d.estimates().is_some());
        let mut updated = r.clone();
        updated["playersPublicInfo"]["1"][415] = json!(402);
        updated["playersPublicInfo"]["1"][416] = json!(603);
        let src = Source {
            results: &updated,
            ..src
        };
        assert_eq!(src.project().unwrap().actions, Some(actions));
        assert!(d.request(&src, Some("fixture")).is_none());
        assert!(d.estimates().is_none());
        assert_eq!(src.project().unwrap().facts[0].base, Some(402));
    }
    #[test]
    fn adoption_reject_missing_tail_wrong_version_and_duplicate_credit() {
        let (h, r, m) = fixture();
        for k in 0..4 {
            let (mut h, mut r) = (h.clone(), r.clone());
            match k {
                0 => r["playersPublicInfo"]["1"][289] = Value::Null,
                1 => r["playersPublicInfo"]["1"][424] = json!(6600),
                2 => {
                    h["clientVersionFromXml"] = json!("15,11,0,3");
                    h["clientVersionFromExe"] = h["clientVersionFromXml"].clone();
                }
                _ => r["playersPublicInfo"]["1"][417]["13"][237] = json!(0),
            }
            let src = Source {
                session: 7,
                revision: 1,
                settled: true,
                arena_id: 99,
                arena: &h,
                results: &r,
                roster: &m,
            };
            let view = src.project().unwrap();
            assert_eq!(view.facts[0].base, Some(400));
            assert!(view.actions.is_none());
        }
    }
    #[test]
    fn contribution_panel_from_packet_and_packed_log() {
        use super::panel::from_review;
        let (arena, results, roster) = fixture();
        let team = |side: u8| {
            roster.iter().filter(|m|m.team==side).map(|m|json!({
            "account_id":m.account.to_string(), "ship":{"id":m.ship.to_string()}, "is_self":m.viewer
        })).collect::<Vec<_>>()
        };
        let battle = json!({"mode":"pvp","date_time":"28.12.2026 01:02:03","allies":{"players":team(0)},"enemies":{"players":team(1)}});
        let players = roster
            .iter()
            .map(|m| json!({"account":m.account,"xp":400,"damage":0,"exact":true}))
            .collect::<Vec<_>>();
        let settled = json!({"settled":true,"players":players});
        let replay = (arena, results);
        let panel = from_review(&battle, &settled, Some((&replay.0, &replay.1)), None).unwrap();
        assert_eq!(panel.rows.len(), 24);
        assert_eq!(panel.rows[0].spot, Some(3300));
        assert_eq!(
            panel.rows[0]
                .targets
                .as_ref()
                .unwrap()
                .iter()
                .map(|e| (e.account, e.spot))
                .collect::<Vec<_>>(),
            [(14, Some(2200)), (13, Some(1100))]
        );
        assert_eq!(
            (panel.rows[11].xp, panel.rows[12].xp),
            (Some(600), Some(400))
        );
        assert_eq!(panel.rows[12].targets, Some(vec![]));
        let seats = roster.iter().map(|m| (m.account, m.account)).collect();
        let mut saved = results::extract(&replay.0, &replay.1, &seats).unwrap();
        saved["results"]["players"]
            .as_array_mut()
            .unwrap()
            .reverse();
        let header = json!({"battle":battle});
        let tail = json!({"clock":901,"live":settled,"research_labels":saved.to_string()});
        let log = format!("{header}\n{tail}\n");
        let dir = std::env::temp_dir().join(format!(
            "radar-panel-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("20261228_010203.pack");
        std::fs::write(&file, crate::log_pack::pack(log.as_bytes()).unwrap()).unwrap();
        let review =
            crate::history::review(&dir, "20261228_010203", &[], &dir.join("none"), &[], None);
        let dirs = std::slice::from_ref(&dir);
        let id = "20261228_010203";
        let replay_file = dir.join("20261228_010203_synthetic.wowsreplay");
        // WG puts the settlement in the packet stream, not a header block.
        let write_replay = |packet: &Value| {
            let body = serde_json::to_vec(packet).unwrap();
            let mut stream = ((body.len() + 4) as u32).to_le_bytes().to_vec();
            stream.extend([0; 8]);
            stream.extend((body.len() as u32).to_le_bytes());
            stream.extend(body);
            let header = serde_json::to_vec(&replay.0).unwrap();
            let bytes = crate::live::replay::tests::build(&[&header, b"1.123"], &stream);
            std::fs::write(&replay_file, bytes).unwrap();
        };
        write_replay(&replay.1);
        let live = crate::history::review(&dir, id, dirs, &dir.join("none"), &[], None)
            .unwrap()
            .contribution
            .unwrap();
        assert_eq!(live.rows, panel.rows);
        assert!(live.packet.is_some());
        let ships = roster
            .iter()
            .map(|m| local::Ship {
                kind: m.kind.to_owned(),
                tier: m.tier,
            })
            .collect::<Vec<_>>();
        let calc = |account| local::calculate(dirs, id, &live, &ships, account, 8);
        if !radar_model_sys::is_stub() {
            let mine = calc(1).unwrap();
            assert_eq!(
                (mine.raw, mine.board, mine.without_spot),
                (91, 137, Some(25))
            );
            let ally = calc(2).unwrap();
            assert_eq!((ally.raw, ally.board, ally.without_spot), (47, 70, None));
            let theirs = calc(13).unwrap();
            assert_eq!(
                (theirs.raw, theirs.board, theirs.without_spot),
                (42, 42, None)
            );
        }
        let mut revised = replay.1.clone();
        revised["arenaUniqueID"] = json!(100);
        write_replay(&revised);
        assert!(calc(1).is_none());
        std::fs::remove_file(replay_file).unwrap();
        assert!(calc(1).is_none());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
        let stored = review.unwrap().contribution.unwrap();
        assert_eq!(
            (&stored.date, stored.viewer, &stored.rows),
            (&panel.date, panel.viewer, &panel.rows)
        );
        assert!(panel.packet.is_some());
        assert_eq!(stored.packet, None);
        let mut incomplete = saved.clone();
        incomplete["results"]["players"][23]["spotting"] = Value::Null;
        incomplete["interactions"][0]["spotting"] = Value::Null;
        let partial = from_review(&battle, &settled, None, Some(&incomplete)).unwrap();
        assert!(partial.rows[0].spot.is_none());
        assert!(partial.rows[0]
            .targets
            .as_ref()
            .unwrap()
            .iter()
            .all(|e| e.spot.is_none()));
        assert_eq!(partial.rows[12].targets, Some(vec![]));
        let mut duplicate = saved.clone();
        duplicate["results"]["players"][0]["seat_id"] =
            duplicate["results"]["players"][1]["seat_id"].clone();
        let bad = from_review(&battle, &settled, None, Some(&duplicate)).unwrap();
        assert_eq!(bad.rows[0].spot, Some(3300));
        assert!(bad.rows.iter().all(|p| p.targets.is_none()));
        saved["interactions"][0]["target_seat"] = json!(14);
        let bad = from_review(&battle, &settled, None, Some(&saved)).unwrap();
        assert_eq!(bad.rows[0].spot, Some(3300));
        assert!(bad.rows.iter().all(|p| p.targets.is_none()));
        let mut partial = settled.clone();
        partial["players"][0]["exact"] = false.into();
        let plain = from_review(&battle, &partial, None, None).unwrap();
        assert!(plain.rows[0].damage.is_none() && plain.rows[0].xp.is_none());
        assert_eq!(plain.rows[0].raw, Some(400));
        partial["settled"] = false.into();
        assert!(from_review(&battle, &partial, Some((&replay.0, &replay.1)), None).is_none());
        let mut wrong = replay.clone();
        wrong.1["accountDBID"] = json!(2);
        assert!(from_review(&battle, &settled, Some((&wrong.0, &wrong.1)), None).is_none());
    }
    #[test]
    fn contribution_private_xp01() {
        let (h, r, m) = fixture();
        let src = Source {
            settled: true,
            session: 7,
            revision: 1,
            arena_id: 99,
            arena: &h,
            results: &r,
            roster: &m,
        };
        if radar_model_sys::is_stub() {
            assert!(local::run(&src, 0).is_none());
            return;
        }
        local::check_edges(&src);
        let e = local::run(&src, 0).unwrap();
        assert!(e.board > e.raw && e.without_spot.is_some_and(|n| n < e.raw));
        let other = local::run(&src, 12).unwrap();
        assert_eq!(other.board, other.raw);
        assert_eq!(other.without_spot, None);
        assert!(local::run(
            &Source {
                settled: false,
                ..src
            },
            0
        )
        .is_none());
    }
}
