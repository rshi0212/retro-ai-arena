//! Bounded, versioned evidence for a single diagnostic. This format is unsigned.
//! Imported timestamps are informational and must not be ranked as trusted time.

use arena_protocol::{legal, Observation, LIMIT, RAM_BYTES};
use std::io::{self, Read, Write};

const MAGIC: &[u8; 8] = b"RAEDIAG1";

#[derive(Debug, Clone)]
pub struct Frame {
    pub buttons: u8,
    pub elapsed_us: u64,
    pub after: Observation,
}

#[derive(Debug, Clone)]
pub struct Trace {
    initial: Observation,
    frames: Vec<Frame>,
}

pub struct Verified<'a>(&'a Trace);

impl Verified<'_> {
    pub fn frames(&self) -> &[Frame] {
        &self.0.frames
    }
}

impl Trace {
    pub fn new(initial: Observation, frames: Vec<Frame>) -> Result<Self, &'static str> {
        if initial.boundary != 0 || frames.is_empty() || frames.len() > LIMIT as usize {
            return Err("invalid start or length");
        }
        let mut last = 0;
        for (i, row) in frames.iter().enumerate() {
            if !legal(row.buttons) || row.after.boundary as usize != i + 1 || row.elapsed_us < last
            {
                return Err("bad input, boundary or clock");
            }
            last = row.elapsed_us;
        }
        Ok(Self { initial, frames })
    }

    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    pub fn initial(&self) -> &Observation {
        &self.initial
    }

    /// Compare original observations with an independently executed input trace.
    /// Report the first mismatching boundary. Replay latency is irrelevant.
    pub fn compare(&self, replay: &Trace) -> Result<Verified<'_>, u32> {
        if self.initial != replay.initial {
            return Err(0);
        }
        for (i, (a, b)) in self.frames.iter().zip(&replay.frames).enumerate() {
            if a.buttons != b.buttons || a.after != b.after {
                return Err(i as u32 + 1);
            }
        }
        if self.frames.len() != replay.frames.len() {
            return Err(self.frames.len().min(replay.frames.len()) as u32 + 1);
        }
        Ok(Verified(self))
    }

    pub fn write(&self, mut out: impl Write) -> io::Result<()> {
        out.write_all(MAGIC)?;
        out.write_all(&(self.frames.len() as u32).to_le_bytes())?;
        out.write_all(self.initial.ram.as_slice())?;
        for row in &self.frames {
            out.write_all(&[row.buttons])?;
            out.write_all(&row.elapsed_us.to_le_bytes())?;
            out.write_all(row.after.ram.as_slice())?;
        }
        out.flush()
    }

    pub fn read(mut input: impl Read) -> io::Result<Self> {
        let invalid = |why| io::Error::new(io::ErrorKind::InvalidData, why);
        if &read_array::<8>(&mut input)? != MAGIC {
            return Err(invalid("expected RAEDIAG1"));
        }
        let len = u32::from_le_bytes(read_array(&mut input)?);
        if !(1..=LIMIT).contains(&len) {
            return Err(invalid("invalid trace size"));
        }
        let initial = observation(&mut input, 0)?;
        let mut frames = Vec::with_capacity(len as usize);
        for boundary in 1..=len {
            frames.push(Frame {
                buttons: read_array::<1>(&mut input)?[0],
                elapsed_us: u64::from_le_bytes(read_array(&mut input)?),
                after: observation(&mut input, boundary)?,
            });
        }
        if input.read(&mut [0])? != 0 {
            return Err(invalid("trailing bytes"));
        }
        Self::new(initial, frames).map_err(invalid)
    }
}

fn read_array<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut data = [0; N];
    input.read_exact(&mut data)?;
    Ok(data)
}

fn observation(input: &mut impl Read, boundary: u32) -> io::Result<Observation> {
    Ok(Observation {
        boundary,
        ram: Box::new(read_array::<RAM_BYTES>(input)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Trace {
        let view = |boundary| Observation {
            boundary,
            ram: Box::new([0; RAM_BYTES]),
        };
        let frames = (1..=3)
            .map(|i| Frame {
                buttons: 1,
                elapsed_us: u64::from(i),
                after: view(i),
            })
            .collect();
        Trace::new(view(0), frames).unwrap()
    }

    #[test]
    fn round_trip_and_malformed_evidence() {
        let trace = sample();
        let mut bytes = Vec::new();
        trace.write(&mut bytes).unwrap();
        let decoded = Trace::read(&bytes[..]).unwrap();
        assert!(trace.compare(&decoded).is_ok());
        assert!(Trace::read(&bytes[..bytes.len() - 1]).is_err());
        bytes.push(0);
        assert!(Trace::read(&bytes[..]).is_err());
        bytes[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Trace::read(&bytes[..]).is_err());
    }

    #[test]
    fn mismatches_are_localized() {
        let t = sample();
        let mut other = t.clone();
        other.frames[1].after.ram[32] = 7;
        assert_eq!(t.compare(&other).err(), Some(2));
        other.frames[0].buttons = 0;
        assert_eq!(t.compare(&other).err(), Some(1));
        other.initial.ram[7] = 9;
        assert_eq!(t.compare(&other).err(), Some(0));
        let mut shorter = t.clone();
        shorter.frames.pop();
        assert_eq!(t.compare(&shorter).err(), Some(3));
    }

    #[test]
    fn refuses_clock_reversal_and_illegal_buttons() {
        let mut t = sample();
        t.frames[1].elapsed_us = 0;
        assert!(Trace::new(t.initial.clone(), t.frames.clone()).is_err());
        t.frames[1].elapsed_us = 2;
        t.frames[0].buttons = 0xc0;
        assert!(Trace::new(t.initial, t.frames).is_err());
    }
}
