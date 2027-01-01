//! Public snapshot stub: no private native library is linked.
use crate::wire::Wire;

pub const LIB_ID: &str = env!("RADAR_MODEL_LIB_ID");

pub const XP_LIB_ID: &str = "public-stub";

pub fn settled_xp(_: &[u64]) -> Option<[u64; 266]> {
    None
}

pub fn is_stub() -> bool {
    true
}

pub fn stamp_lib_id() -> &'static str {
    LIB_ID
}

pub fn call<I: Wire, O: Wire>(_op: u32, _input: &I) -> Option<O> {
    None
}

pub struct Feed(());

impl Feed {
    pub fn new() -> Option<Self> {
        None
    }

    pub fn call<I: Wire, O: Wire>(&mut self, _op: u32, _input: &I) -> Option<O> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_stub_has_no_native_backend() {
        assert!(is_stub());
        assert_eq!(LIB_ID, "public-stub");
        assert_eq!(stamp_lib_id(), "public-stub");
        assert!(Feed::new().is_none());
        assert!(call::<(), ()>(1, &()).is_none());
    }
}
