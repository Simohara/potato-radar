//! The damage estimate a session hands back, by the place in its roster.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct DamageSnapshot {
    pub second: i32,
    pub observed_ms: i64,
    pub seq: i64,
    /// -1 is self, 0 is not reported yet.
    pub points: [i32; 24],
}
crate::wire!(DamageSnapshot { second, observed_ms, seq, points });
