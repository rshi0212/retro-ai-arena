//! Two visual paddle controllers. The caller supplies a calibrated playfield
//! and palette indices only. Both decisions use the same pre-input frame.
pub mod scout;

#[derive(Clone, Copy)]
pub struct Court<'a> {
    /// Horizontal paddle strips, inclusive.
    pub strips: [(i32, i32); 2],
    pub rows: (i32, i32),
    /// Minimum and maximum vertical ball centre.
    pub rails: (i32, i32),
    pub speed: i32,
    pub paddle_colors: &'a [u8],
    pub ball_colors: &'a [u8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub ball: Option<(i32, i32)>,
    pub paddles: [Option<i32>; 2],
}

#[derive(Default)]
struct Bounds(Option<(i32, i32, i32, i32)>);

impl Bounds {
    fn add(&mut self, x: i32, y: i32) {
        let (l, t, r, b) = self.0.unwrap_or((x, y, x, y));
        self.0 = Some((l.min(x), t.min(y), r.max(x), b.max(y)));
    }
}

impl Court<'_> {
    pub fn read(&self, pixels: &[u8]) -> Result<View, String> {
        let [(l, r), (u, v)] = self.strips;
        let (top, bottom) = self.rows;
        if pixels.len() != 256 * 240
            || !(0 <= l
                && l <= r
                && r < u
                && u <= v
                && v < 256
                && 0 <= top
                && top <= bottom
                && bottom < 240)
        {
            return Err("invalid court or frame".into());
        }
        let mut ball = Bounds::default();
        let mut pads = [Bounds::default(), Bounds::default()];
        for y in top..=bottom {
            let row = &pixels[y as usize * 256..][..256];
            for (i, &(left, right)) in self.strips.iter().enumerate() {
                for x in left..=right {
                    if self.paddle_colors.contains(&row[x as usize]) {
                        pads[i].add(x, y);
                    }
                }
            }
            for x in r + 1..u {
                if self.ball_colors.contains(&row[x as usize]) {
                    ball.add(x, y);
                }
            }
        }
        Ok(View {
            ball: ball
                .0
                .filter(|&(x, y, r, b)| (2..=8).contains(&(r - x)) && (2..=8).contains(&(b - y)))
                .map(|(x, y, r, b)| ((x + r) / 2, (y + b) / 2)),
            paddles: pads.map(|p| {
                p.0.filter(|&(_, t, _, b)| (18..=36).contains(&(b - t)))
                    .map(|(_, t, _, b)| (t + b) / 2)
            }),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Idle,
    Follow,
    Predict,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Move {
    pub target: Option<i32>,
    /// Signed duration. Positive is down.
    pub frames: i32,
}

impl Move {
    pub fn button(self, elapsed: u32) -> u8 {
        if elapsed >= self.frames.unsigned_abs() {
            0
        } else if self.frames < 0 {
            16
        } else {
            32
        }
    }
}

fn reflect(y: i32, (lo, hi): (i32, i32)) -> i32 {
    let span = hi - lo;
    let phase = (y - lo).rem_euclid(2 * span);
    hi - (phase - span).abs()
}

pub struct Coach<'a> {
    court: Court<'a>,
    policy: Policy,
    last: Option<(i32, i32)>,
}

impl<'a> Coach<'a> {
    pub fn new(court: Court<'a>, policy: Policy) -> Self {
        assert!(
            court.speed > 0
                && 0 <= court.rails.0
                && court.rails.0 < court.rails.1
                && court.rails.1 < 240
        );
        Self {
            court,
            policy,
            last: None,
        }
    }

    /// Sample once per decision interval. Ignore jumps such as a new serve.
    pub fn decide(&mut self, pixels: &[u8]) -> Result<[Move; 2], String> {
        let view = self.court.read(pixels)?;
        let last = std::mem::replace(&mut self.last, view.ball);
        let mut moves = [Move::default(); 2];
        let Some((x, y)) = view.ball else {
            return Ok(moves);
        };
        if self.policy == Policy::Idle {
            return Ok(moves);
        }
        for (i, m) in moves.iter_mut().enumerate() {
            let Some(paddle) = view.paddles[i] else {
                continue;
            };
            let mut target = y;
            if let (Policy::Predict, Some((lx, ly))) = (self.policy, last) {
                let (vx, vy) = (x - lx, y - ly);
                let plane = if i == 0 {
                    self.court.strips[0].1 + 4
                } else {
                    self.court.strips[1].0 - 4
                };
                if (plane - x) * vx > 0 && (2..=80).contains(&vx.abs()) && vy.abs() <= 80 {
                    target = reflect(y + (plane - x) * vy / vx, self.court.rails);
                }
            }
            let error = target - paddle;
            let speed = self.court.speed;
            *m = Move {
                target: Some(target),
                frames: error.signum() * ((error.abs() + speed / 2) / speed),
            };
        }
        Ok(moves)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const COURT: Court = Court {
        strips: [(0, 7), (248, 255)],
        rows: (10, 230),
        rails: (20, 220),
        speed: 3,
        paddle_colors: &[2],
        ball_colors: &[3],
    };
    fn frame(x: usize, y: usize) -> Vec<u8> {
        let mut v = vec![0; 256 * 240];
        for i in 110..=130 {
            v[i * 256] = 2;
            v[i * 256 + 255] = 2;
        }
        for i in y - 2..=y + 2 {
            v[i * 256 + x - 2..=i * 256 + x + 2].fill(3);
        }
        v
    }
    #[test]
    fn reflection_handles_both_walls_and_repeated_bounces() {
        for (y, expected) in [
            (0, 40),
            (20, 20),
            (220, 220),
            (230, 210),
            (450, 50),
            (-390, 30),
        ] {
            assert_eq!(reflect(y, (20, 220)), expected);
        }
    }
    #[test]
    fn project_only_for_incoming_side_and_reset_on_loss() {
        let mut c = Coach::new(COURT, Policy::Predict);
        c.decide(&frame(100, 110)).unwrap();
        let m = c.decide(&frame(110, 120)).unwrap();
        assert_eq!((m[0].target, m[1].target), (Some(120), Some(186)));
        assert_eq!((m[1].button(21), m[1].button(22)), (32, 0));
        assert!(c.decide(&[0; 3]).is_err());
        assert_eq!(c.decide(&vec![0; 61440]).unwrap()[0].target, None);
        assert_eq!(c.decide(&frame(130, 70)).unwrap()[1].target, Some(70));
    }
    #[test]
    fn competing_blobs_prevent_motion() {
        let mut p = frame(52, 40);
        p[100 * 256 + 150] = 3;
        assert!(COURT.read(&p).unwrap().ball.is_none());
        assert_eq!(
            Coach::new(COURT, Policy::Follow).decide(&p).unwrap()[0].button(0),
            0
        );
    }
}
