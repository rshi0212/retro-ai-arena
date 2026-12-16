//! Infer a two-paddle court from matched interventions. All observations
//! are rendered frames. No cartridge metadata or score feedback is used.
use super::{Coach, Court, Policy};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calibration {
    pub strips: [(i32, i32); 2],
    pub rows: (i32, i32),
    pub rails: (i32, i32),
    pub speed: i32,
    pub paddle_colors: Vec<u8>,
    pub ball_colors: Vec<u8>,
    pub track: Vec<(i32, i32)>,
    pub turns: Vec<(usize, i32)>,
}

impl Calibration {
    pub fn court(&self) -> Court<'_> {
        Court {
            strips: self.strips,
            rows: self.rows,
            rails: self.rails,
            speed: self.speed,
            paddle_colors: &self.paddle_colors,
            ball_colors: &self.ball_colors,
        }
    }
}

fn check(frame: &[u8]) -> Result<(), String> {
    if frame.len() != 256 * 240 || frame.iter().any(|&p| p >= 64) {
        return Err("invalid video".into());
    }
    Ok(())
}

fn bounds(points: &[usize]) -> Result<(i32, i32, i32, i32), String> {
    if points.is_empty() {
        return Err("no common motion".into());
    }
    Ok(points.iter().fold((256, 240, 0, 0), |(l, t, r, b), &i| {
        let (x, y) = ((i % 256) as i32, (i / 256) as i32);
        (l.min(x), t.min(y), r.max(x), b.max(y))
    }))
}

fn colors(frame: &[u8], points: &[usize]) -> Vec<u8> {
    let mut colors: Vec<_> = points.iter().map(|&i| frame[i]).collect();
    colors.sort_unstable();
    colors.dedup();
    colors
}

fn common(before: &[u8], middle: &[u8], after: &[u8]) -> Vec<usize> {
    (0..middle.len())
        .filter(|&i| before[i] != middle[i] && after[i] != middle[i])
        .collect()
}

fn shift(idle: &[u8], moved: &[u8], points: &[usize], up: bool) -> Result<i32, String> {
    let candidates: Vec<_> = (1..240i32)
        .map(|n| if up { -n } else { n })
        .filter(|&dy| {
            points
                .iter()
                .all(|&i| moved.get((i as i32 + 256 * dy) as usize) == Some(&idle[i]))
        })
        .collect();
    match candidates.as_slice() {
        [v] => Ok(*v),
        _ => Err("ambiguous paddle shift".into()),
    }
}

type BallTrack = (Vec<u8>, Vec<(i32, i32)>);

fn detect_ball(frames: &[Vec<u8>]) -> Result<BallTrack, String> {
    let mut track: Vec<(i32, i32)> = vec![];
    let mut palette = vec![];
    for w in frames.windows(3) {
        let points = common(&w[0], &w[1], &w[2]);
        if !(9..=81).contains(&points.len()) {
            track.clear();
            continue;
        }
        let (l, t, r, b) = bounds(&points)?;
        if !(2..=8).contains(&(r - l)) || !(2..=8).contains(&(b - t)) {
            track.clear();
            continue;
        }
        let p = colors(&w[1], &points);
        let center = ((l + r) / 2, (t + b) / 2);
        if p != palette
            || track
                .last()
                .is_some_and(|&(x, _)| !(3..=40).contains(&(center.0 - x).abs()))
        {
            track.clear();
        }
        palette = p;
        track.push(center);
        if track.len() == 4 {
            let right = track[1].0 > track[0].0;
            if !track.windows(2).all(|w| (w[1].0 > w[0].0) == right) {
                track.remove(0);
                continue;
            }
            return Ok((palette, track));
        }
    }
    Err("no moving ball".into())
}

/// Each call to reset must return the same ready-to-play state. The step
/// callback advances both ports one frame. A video is requested only when
/// needed. The caller supplies the game's fixed serve action separately.
pub fn learn<S>(
    mut reset: impl FnMut() -> S,
    mut step: impl FnMut(&mut S, [u8; 2], bool) -> Result<Vec<u8>, String>,
    serve: u8,
) -> Result<Calibration, String> {
    let mut probe = |pair: [u8; 2], duration: usize| {
        let mut s = reset();
        for _ in 0..duration {
            step(&mut s, pair, false)?;
        }
        for _ in 0..3 {
            step(&mut s, [0; 2], false)?;
        }
        let frame = step(&mut s, [0; 2], true)?;
        check(&frame)?;
        Ok::<_, String>(frame)
    };
    let idle = probe([0; 2], 12)?;
    let mut strips = [(0, 0); 2];
    let mut speed = 0;
    let mut rows = (0, 0);
    let mut paddle_colors = vec![];
    for side in 0..2 {
        let mut press = |key, duration| {
            let mut pair = [0; 2];
            pair[side] = key;
            probe(pair, duration)
        };
        let up = press(16, 12)?;
        let down = press(32, 12)?;
        let pts = common(&up, &idle, &down);
        let (l, t, r, b) = bounds(&pts)?;
        if r - l > 15 || !(18..=36).contains(&(b - t)) {
            return Err("invalid paddle shape".into());
        }
        strips[side] = (l, r);
        let delta = shift(&idle, &down, &pts, false)?;
        if delta % 12 != 0 || shift(&idle, &up, &pts, true)? != -delta {
            return Err("inconsistent speed".into());
        }
        let limits = (
            t + shift(&idle, &press(16, 42)?, &pts, true)?,
            b + shift(&idle, &press(32, 42)?, &pts, false)?,
        );
        let palette = colors(&idle, &pts);
        if side == 1
            && (speed != delta / 12
                || rows != limits
                || paddle_colors != palette
                || strips[0].1 >= l)
        {
            return Err("inconsistent controllers".into());
        }
        rows = limits;
        speed = delta / 12;
        paddle_colors = palette;
    }
    let mut launch = reset();
    let mut frames = vec![];
    for i in 1..=96 {
        let frame = step(&mut launch, [serve; 2], i % 6 == 0)?;
        if i % 6 == 0 {
            check(&frame)?;
            frames.push(frame);
        }
    }
    let (ball_colors, track) = detect_ball(&frames)?;
    let mut model = Calibration {
        strips,
        rows,
        rails: rows,
        speed,
        paddle_colors,
        ball_colors,
        track,
        turns: vec![],
    };
    let mut session = reset();
    let court = model.court();
    let mut follow = Coach::new(court, Policy::Follow);
    let mut pair = [serve; 2];
    let mut turns = vec![];
    let mut last: Option<(i32, i32)> = None;
    let mut direction = 0;
    for i in 1..=600 {
        let frame = step(&mut session, pair, true)?;
        check(&frame)?;
        let ball = court.read(&frame)?.ball;
        if let (Some((x, y)), Some((u, v))) = (last, ball) {
            let dy = v - y;
            if (x - u).abs() > 6 || dy.abs() > 6 {
                direction = 0;
            } else if dy != 0 {
                if dy.signum() == -direction {
                    turns.push((i - 1, y));
                }
                direction = dy.signum();
            }
        } else {
            direction = 0;
        }
        last = ball;
        pair = follow.decide(&frame)?.map(|m| serve | m.button(0));
    }
    let low = turns.iter().map(|&(_, y)| y).min().ok_or("no bounces")?;
    let high = turns.iter().map(|&(_, y)| y).max().unwrap();
    if high - low < (rows.1 - rows.0) * 3 / 4 {
        return Err("insufficient bounce coverage".into());
    }
    model.turns = turns;
    model.rails = (low, high);
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulate(second: bool, bounce: bool) -> Result<Calibration, String> {
        learn(
            || (0i32, [100i32; 2]),
            |(t, tops), keys, capture| {
                *t += 1;
                for (side, top) in tops.iter_mut().enumerate() {
                    if side == 0 || second {
                        *top = (*top
                            + match keys[side] {
                                16 => -3,
                                32 => 3,
                                _ => 0,
                            })
                        .clamp(25, 193);
                    }
                }
                if !capture {
                    return Ok(vec![]);
                }
                let mut pixels = vec![0; 256 * 240];
                let mut rect = |x: i32, y: i32, w: usize, h: i32, c| {
                    for j in y..y + h {
                        let start = (j * 256 + x) as usize;
                        pixels[start..start + w].fill(c);
                    }
                };
                rect(14, tops[0], 4, 24, 12);
                rect(230, tops[1], 4, 24, 12);
                let x = 42 + (168 - *t * 2 % 336).abs();
                let y = if bounce {
                    28 + (184 - *t * 2 % 368).abs()
                } else {
                    120
                };
                rect(x - 2, y - 2, 6, 6, 38);
                Ok(pixels)
            },
            0,
        )
    }

    #[test]
    fn measures_unseen_court() {
        let m = simulate(true, true).unwrap();
        assert_eq!(m.strips, [(14, 17), (230, 233)]);
        assert_eq!(m.rows, (25, 216));
        assert_eq!(m.rails, (28, 212));
        assert_eq!(m.speed, 3);
        assert_eq!(m.paddle_colors, [12]);
        assert_eq!(m.ball_colors, [38]);
    }

    #[test]
    fn rejects_missing_evidence() {
        assert_eq!(simulate(false, true).unwrap_err(), "no common motion");
        assert_eq!(simulate(true, false).unwrap_err(), "no bounces");
        assert!(learn(|| (), |_, _, _| Ok(vec![64; 256 * 240]), 0).is_err());
        assert!(check(&[]).is_err());
    }

    #[test]
    fn rejects_flicker_and_competing_objects() {
        for competing in [false, true] {
            let frames: Vec<_> = (0..10)
                .map(|i| {
                    let mut f = vec![0; 256 * 240];
                    let x = if competing { 10 * i } else { 10 * (i % 2) };
                    for y in 10..16 {
                        let j = y * 256 + x;
                        f[j..j + 6].fill(9);
                        if competing {
                            f[j + 100..j + 106].fill(9);
                        }
                    }
                    f
                })
                .collect();
            assert!(detect_ball(&frames).is_err());
        }
    }
}
