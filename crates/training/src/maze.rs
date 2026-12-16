//! Chase-specific screen reader and grid planner. All coordinates use the
//! visible 16-column tile grid. Enemy centres stay in pixel coordinates.
use std::collections::{BTreeSet, VecDeque};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Policy {
    Nearest,
    Avoid,
    Corridor,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub player: usize,
    pub enemies: Vec<(usize, usize)>,
    pub gems: BTreeSet<usize>,
    pub walls: BTreeSet<usize>,
}

pub fn read(frame: &[u8]) -> Option<Scene> {
    if frame.len() != 256 * 240 {
        return None;
    }
    let mut actors = [(256usize, 240usize, 0usize, 0usize, 0usize); 4];
    let mut walls = BTreeSet::new();
    let mut gems = BTreeSet::new();
    for tile in 32..240 {
        let x = tile % 16 * 16;
        let y = tile / 16 * 16;
        let mut solid = 0;
        let mut gold = 0;
        for v in y..y + 16 {
            for u in x..x + 16 {
                let c = frame[v * 256 + u];
                match c {
                    39 | 56 => gold += 1,
                    28 | 44 | 60 | 17 | 49 | 19 | 35 | 51 | 21 | 37 | 53 => solid += 1,
                    _ => {}
                }
                let i = match c {
                    41 => 0,
                    38 => 1,
                    36 => 2,
                    33 => 3,
                    _ => continue,
                };
                let a = &mut actors[i];
                a.0 = a.0.min(u);
                a.1 = a.1.min(v);
                a.2 = a.2.max(u);
                a.3 = a.3.max(v);
                a.4 += 1;
            }
        }
        if solid > 100 {
            walls.insert(tile);
        }
        if gold >= 4 {
            gems.insert(tile);
        }
    }
    let center = |(x, y, r, b, n): (usize, usize, usize, usize, usize)| {
        (n >= 8 && r - x <= 15 && b - y <= 15).then_some(((x + r + 1) / 2, (y + b + 1) / 2))
    };
    let (x, y) = center(actors[0])?;
    let player = y / 16 * 16 + x / 16;
    let enemies = actors[1..].iter().copied().filter_map(center).collect();
    if walls.len() < 10 || walls.contains(&player) {
        return None;
    }
    Some(Scene {
        player,
        enemies,
        gems,
        walls,
    })
}

fn neighbors(p: usize) -> impl Iterator<Item = (u8, usize)> {
    [
        (16, p.wrapping_sub(16)),
        (32, p + 16),
        (64, p.wrapping_sub(1)),
        (128, p + 1),
    ]
    .into_iter()
    .filter(move |&(_, q)| (32..240).contains(&q) && (p % 16).abs_diff(q % 16) <= 1)
}

impl Scene {
    pub fn clearance(&self, p: usize) -> usize {
        self.enemies
            .iter()
            .map(|&(x, y)| x.abs_diff(p % 16 * 16 + 8).max(y.abs_diff(p / 16 * 16 + 8)))
            .min()
            .unwrap_or(256)
    }

    // A corridor offers no turn until the next junction. Penalize it if an
    // enemy is close enough to threaten a future tile along that corridor.
    fn trapped(&self, mut p: usize) -> bool {
        let mut prev = self.player;
        for step in 1..=6 {
            if self.clearance(p) < 10 + 4 * step {
                return true;
            }
            let mut exits = neighbors(p)
                .map(|(_, q)| q)
                .filter(|&q| q != prev && !self.walls.contains(&q));
            let Some(next) = exits.next() else {
                return false;
            };
            if exits.next().is_some() {
                return false;
            }
            prev = p;
            p = next;
        }
        false
    }

    pub fn choices(
        &self,
        remaining: &BTreeSet<usize>,
        visits: &[u16; 240],
        policy: Policy,
    ) -> Vec<(u8, usize)> {
        let mut options = vec![];
        for (button, q) in neighbors(self.player) {
            if self.walls.contains(&q) {
                continue;
            }
            let mut seen = [false; 240];
            seen[self.player] = true;
            seen[q] = true;
            let mut queue = VecDeque::from([(q, 0usize)]);
            let mut cost = 300;
            while let Some((p, d)) = queue.pop_front() {
                if remaining.contains(&p) {
                    cost = d;
                    break;
                }
                for (_, n) in neighbors(p) {
                    if !seen[n] && !self.walls.contains(&n) {
                        seen[n] = true;
                        queue.push_back((n, d + 1));
                    }
                }
            }
            let risk = if policy != Policy::Nearest {
                match self.clearance(q) {
                    0..=15 => 5000,
                    16..=24 => 60,
                    25..=32 => 6,
                    _ => 0,
                }
            } else {
                0
            };
            let trap = if policy == Policy::Corridor && self.trapped(q) {
                1600
            } else {
                0
            };
            options.push((trap + risk + cost * 4 + visits[q] as usize * 3, button, q));
        }
        options.sort_unstable();
        options.into_iter().map(|(_, k, q)| (k, q)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tile_features_and_rejects_ambiguous_players() {
        let mut image = vec![15; 256 * 240];
        let paint = |frame: &mut [u8], p: usize, c: u8| {
            for y in 0..16 {
                let start = (p / 16 * 16 + y) * 256 + p % 16 * 16;
                frame[start..start + 16].fill(c);
            }
        };
        assert!(read(&image).is_none());
        for p in 32..48 {
            paint(&mut image, p, 28);
        }
        paint(&mut image, 80, 41);
        paint(&mut image, 82, 38);
        paint(&mut image, 81, 39);
        let s = read(&image).unwrap();
        assert_eq!(s.player, 80);
        assert_eq!(s.enemies, [(40, 88)]);
        assert_eq!(s.gems, BTreeSet::from([81]));
        assert_eq!(s.walls.len(), 16);
        paint(&mut image, 90, 41);
        assert!(read(&image).is_none());
        assert!(read(&image[..61439]).is_none());
    }

    #[test]
    fn no_screen_wrap_or_hud_moves() {
        assert_eq!(neighbors(32).collect::<Vec<_>>(), [(32, 48), (128, 33)]);
        assert_eq!(neighbors(239).collect::<Vec<_>>(), [(16, 223), (64, 238)]);
    }

    #[test]
    fn corridor_penalty_changes_an_unsafe_turn() {
        let scene = Scene {
            player: 85,
            enemies: vec![(137, 88)],
            gems: BTreeSet::from([86, 83]),
            walls: (32..240).filter(|&i| !(82..=89).contains(&i)).collect(),
        };
        let choose = |policy| scene.choices(&scene.gems, &[0; 240], policy)[0];
        assert_eq!(choose(Policy::Nearest), (128, 86));
        assert_eq!(choose(Policy::Avoid), (128, 86));
        assert_eq!(choose(Policy::Corridor), (64, 84));
    }
}
