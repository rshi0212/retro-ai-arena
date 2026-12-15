//! Player-facing diagnostic data. No goal, cartridge identity or scoring fields.

pub const RAM_BYTES: usize = 2048;
pub const LIMIT: u32 = 3600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    pub boundary: u32,
    pub ram: Box<[u8; RAM_BYTES]>,
}

/// NES controller bit order. Reject simultaneous opposing directions.
pub fn legal(buttons: u8) -> bool {
    buttons & 0x30 != 0x30 && buttons & 0xc0 != 0xc0
}

#[test]
fn valid_combinations() {
    assert!(legal(0x81));
    assert!(!legal(0xc1));
    assert!(!legal(0x34));
}
