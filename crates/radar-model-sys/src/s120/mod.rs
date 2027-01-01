//! Public snapshot stub: no private native library is linked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidFrame,
    Internal,
}

pub struct DualSession(());
impl DualSession {
    pub fn open(_data: &[u8]) -> Option<Self> { None }
    pub fn push<'a>(&mut self, _data: &[u8], _buf: &'a mut [u8]) -> Option<&'a [u8]> { None }
}

pub struct Session(());

impl Session {
    pub fn new(_data: &[u8]) -> Result<Self, &'static str> {
        Err("unsupported")
    }

    pub fn issued(&self) -> u64 {
        0
    }

    pub fn apply<'a>(&mut self, _data: &[u8], _out: &'a mut [u8; 2048]) -> Result<Option<&'a [u8]>, Error> {
        Ok(None)
    }
}
