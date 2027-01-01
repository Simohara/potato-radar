//! The host owns actual results. This instance holds only the disposable estimate.
//! Event keys must cover roster + actions + scoreboard revision + model identity.
#[derive(Debug, PartialEq, Eq, Copy, Clone)]
pub struct Ticket {
    epoch: u64,
    session: u64,
    revision: u64,
}
#[derive(Debug, PartialEq)]
pub enum Decision {
    Compute(Ticket),
    Reuse,
    Discard,
    Hide,
}

pub struct Pending<K, V> {
    last: Ticket,
    active: bool,
    key: Option<K>,
    value: Option<V>,
}
impl<K: Eq, V> Pending<K, V> {
    pub fn empty() -> Self {
        Self {
            last: Ticket {
                epoch: 0,
                session: 0,
                revision: 0,
            },
            active: false,
            key: None,
            value: None,
        }
    }
    // Called by the active view on open, close, revoke, session switch or model change.
    pub fn reset(&mut self, session: Option<u64>) {
        self.last = Ticket {
            epoch: self.last.epoch.checked_add(1).expect("view generation"),
            session: session.unwrap_or(0),
            revision: 0,
        };
        self.active = self.last.session > 0;
        self.clear()
    }
    fn clear(&mut self) {
        self.key = None;
        self.value = None;
    }
    pub(super) fn key(&self) -> Option<&K> {
        self.key.as_ref()
    }
    pub fn show(&self) -> Option<&V> {
        self.value.as_ref()
    }
    pub fn submit(&mut self, session: u64, revision: u64, key: Option<K>) -> Decision {
        if !self.active || self.last.session != session {
            return Decision::Discard;
        }
        if revision == 0 {
            self.reset(None);
            return Decision::Hide;
        }
        if revision < self.last.revision {
            return Decision::Discard;
        }
        if revision == self.last.revision {
            if key.is_some() && self.key == key {
                return Decision::Reuse;
            }
            // A revision collision is terminal until a newer revision or an explicit reset.
            self.clear();
            return Decision::Hide;
        }
        self.clear();
        self.last.revision = revision;
        self.key = key;
        if self.key.is_some() {
            Decision::Compute(self.last)
        } else {
            Decision::Hide
        }
    }
    pub fn finish(&mut self, ticket: Ticket, result: Option<V>) -> bool {
        if !self.active || ticket != self.last || self.key.is_none() || self.value.is_some() {
            return false;
        }
        match result {
            Some(v) => {
                self.value = Some(v);
                true
            }
            None => {
                self.clear();
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Decision::*, *};
    fn start() -> (Pending<u64, u32>, Ticket) {
        let mut gate = Pending::empty();
        gate.reset(Some(3));
        let Compute(first) = gate.submit(3, 1, Some(100)) else {
            panic!()
        };
        (gate, first)
    }
    #[test]
    fn duplicate_during_and_after() {
        let (mut g, t) = start();
        assert_eq!(g.submit(3, 1, Some(100)), Reuse);
        assert!(g.finish(t, Some(500)));
        assert!(!g.finish(t, Some(600)));
        assert_eq!(g.submit(3, 1, Some(100)), Reuse);
        assert_eq!(g.show(), Some(&500));
    }
    #[test]
    fn collision_does_not_resurrect() {
        let (mut g, t) = start();
        assert_eq!(g.submit(3, 1, Some(101)), Hide);
        assert_eq!(g.submit(3, 1, Some(100)), Hide);
        assert!(!g.finish(t, Some(500)));
        let Compute(new) = g.submit(3, 2, Some(101)) else {
            panic!()
        };
        assert!(g.finish(new, Some(501)));
        assert_eq!(g.show(), Some(&501));
        assert_eq!(g.submit(3, 2, Some(102)), Hide);
        assert!(g.show().is_none());
    }
    #[test]
    fn revision_and_late_result() {
        let (mut g, t) = start();
        let Compute(new) = g.submit(3, 2, Some(101)) else {
            panic!()
        };
        assert!(!g.finish(t, Some(500)));
        assert!(g.finish(new, Some(501)));
        assert_eq!(g.submit(3, 1, None), Discard);
        assert_eq!(g.submit(2, 9, None), Discard);
        assert_eq!(g.show(), Some(&501));
        assert_eq!(g.submit(3, 3, None), Hide);
        assert!(g.show().is_none());
        assert_eq!(g.submit(3, 3, Some(101)), Hide);
    }
    #[test]
    fn switch_off_reopen() {
        let (mut g, t) = start();
        g.reset(None);
        assert_eq!(g.submit(3, 1, Some(100)), Discard);
        g.reset(Some(3));
        let Compute(new) = g.submit(3, 1, Some(100)) else {
            panic!()
        };
        assert!(!g.finish(t, Some(500)));
        assert!(g.finish(new, Some(501)));
        g.reset(Some(4));
        assert!(g.show().is_none());
        assert!(!g.finish(new, Some(502)));
        assert_eq!(g.submit(3, 5, Some(103)), Discard);
    }
    #[test]
    fn error_and_revoke() {
        let (mut g, t) = start();
        assert!(!g.finish(t, None));
        assert!(!g.finish(t, Some(888)));
        assert_eq!(g.submit(3, 1, Some(100)), Hide);
        let Compute(new) = g.submit(3, 2, Some(101)) else {
            panic!()
        };
        assert_eq!(g.submit(3, 0, None), Hide);
        assert!(!g.finish(new, Some(444)));
        assert!(g.show().is_none());
    }
}
