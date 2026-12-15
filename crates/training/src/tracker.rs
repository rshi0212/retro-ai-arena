//! Baseline for the public LAB/1 layout. Probe single buttons and repeat
//! one whose application is followed by a rightward movement. No RAM labels,
//! game identifier or referee feedback are available here.
use crate::vision::{measure, Reading};

#[derive(Default)]
pub struct Tracker {
    x: Option<u8>,
    learned: Option<u8>,
    next: u8,
}
impl Tracker {
    /// Start another episode without carrying the last position across resets.
    pub fn reset_position(&mut self) {
        self.x = None;
        self.next = 0;
    }
    pub fn learn(&mut self, reading: &Reading, action: u8) {
        if let (Some(a), Some(b)) = (self.x, reading.0[0]) {
            if b > a && action.count_ones() == 1 {
                self.learned = Some(action);
            }
        }
        self.x = reading.0[0];
    }
    pub fn act(&mut self, pixels: Option<&[u8]>, last: u8) -> u8 {
        if let Some(pixels) = pixels {
            self.learn(&measure(pixels), last);
        }
        if let Some(key) = self.learned {
            return key;
        }
        if self.x.is_none() {
            return 0;
        }
        let key = 1 << self.next;
        self.next = (self.next + 1) % 8;
        key
    }
}
