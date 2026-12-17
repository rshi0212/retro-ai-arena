//! Controller sequences for three pinned NES games. Planners have no access
//! to machine memory, replay outcomes or test case labels.
use crate::pace::STEP;
use crate::vigil::{responded, Controls, THRUST};

/// (wait, move, reverse) in frames. Each pattern has two orientations.
pub const EXTRA: [(usize, usize, usize); 8] = [
    (12, 8, 0),
    (0, 4, 0),
    (24, 8, 0),
    (8, 12, 0),
    (0, 12, 12),
    (0, 20, 0),
    (16, 16, 0),
    (0, 28, 0),
];
pub const ROUTES: usize = THRUST.len() + EXTRA.len() * 2;
pub const MAX_REWINDS: usize = 5;

pub fn route(index: usize) -> Option<[u8; STEP]> {
    if index < THRUST.len() {
        return Some(Controls::Ship.plan(index)?[..STEP].try_into().unwrap());
    }
    let extra = index - THRUST.len();
    let &(wait, hold, reverse) = EXTRA.get(extra / 2)?;
    let mut keys = [0; STEP];
    let key = if extra % 2 == 0 { 16 } else { 32 };
    keys[wait..wait + hold].fill(key);
    keys[wait + hold..wait + hold + reverse].fill(key ^ 48);
    Some(keys)
}

/// Ship top rows at 48, 60, 72 frames and after the separate control check.
pub fn safe(samples: &[Option<u8>]) -> bool {
    matches!(samples, [Some(_), Some(_), Some(y), after] if responded(*y, *after))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Nudge,
    Retry,
    Detour,
}

impl Policy {
    pub fn count(self) -> usize {
        if self == Self::Detour {
            ROUTES
        } else {
            THRUST.len()
        }
    }
}

/// A depth-first search. Checkpoints are held by the simulator, not the
/// planner. On None the caller restores precisely one previous checkpoint.
pub struct Search {
    policy: Policy,
    path: Vec<usize>,
    first: usize,
    remaining: usize,
}

impl Search {
    pub fn new(policy: Policy) -> Self {
        Self {
            policy,
            path: vec![],
            first: 0,
            remaining: if policy == Policy::Nudge {
                0
            } else {
                MAX_REWINDS
            },
        }
    }

    pub fn first(&self) -> usize {
        self.first
    }

    /// Try only unvisited siblings after a rewind. When the budget runs out,
    /// keep the original prefix if there was one, otherwise release the pad.
    pub fn advance<E>(
        &mut self,
        mut test: impl FnMut(usize) -> Result<bool, E>,
    ) -> Result<Option<usize>, E> {
        let mut found = None;
        for i in self.first..self.policy.count() {
            if test(i)? {
                found = Some(i);
                break;
            }
        }
        if found.is_none() && self.remaining > 0 {
            if let Some(previous) = self.path.pop() {
                self.first = previous + 1;
                self.remaining -= 1;
                return Ok(None);
            }
        }
        let selected = found.unwrap_or_else(|| self.first.saturating_sub(1));
        self.first = 0;
        self.path.push(selected);
        Ok(Some(selected))
    }
}

/// Disk locations from smallest to largest. Only sample settled boards.
pub fn board(frame: &[u8]) -> Option<Vec<u8>> {
    if frame.len() != 256 * 240 {
        return None;
    }
    let colors = [36, 22, 39, 40, 42, 26, 28, 2];
    let mut pos = [None; 8];
    let mut total = 0;
    for peg in 0..3u8 {
        let mut last = 8;
        let mut empty = false;
        for height in 0..8 {
            let pixel = frame[(155 - 8 * height) * 256 + 44 + 72 * peg as usize];
            if pixel == 48 {
                empty = true;
                continue;
            }
            let size = colors.iter().position(|&c| c == pixel)?;
            if empty || size >= last || pos[size].replace(peg).is_some() {
                return None;
            }
            total += 1;
            last = size;
        }
    }
    if total == 0 {
        return None;
    }
    pos[..total].iter().copied().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub disk: u8,
    pub from: u8,
    pub to: u8,
}

/// Breadth-first search on all legal arrangements of up to eight disks.
/// The peg of disk i is ternary digit i. Larger disks cannot block smaller ones.
pub fn solve(pos: &[u8]) -> Option<Vec<Move>> {
    use std::collections::VecDeque;
    if !(1..=8).contains(&pos.len()) || pos.iter().any(|&p| p > 2) {
        return None;
    }
    let states = 3usize.pow(pos.len() as u32);
    let start = pos.iter().rev().fold(0, |s, &p| s * 3 + p as usize);
    let goal = states - 1;
    let mut parent = vec![None; states];
    let mut queue = VecDeque::from([start]);
    while let Some(state) = queue.pop_front() {
        if state == goal {
            break;
        }
        let mut top = [None; 3];
        let mut scale = 1;
        for disk in 1..=pos.len() {
            let peg = state / scale % 3;
            top[peg].get_or_insert((disk, scale));
            scale *= 3;
        }
        for (from, &item) in top.iter().enumerate() {
            let Some((disk, scale)) = item else { continue };
            for (to, &other) in top.iter().enumerate() {
                if other.is_some_and(|(n, _)| n <= disk) {
                    continue;
                }
                let next = state - from * scale + to * scale;
                if next != start && parent[next].is_none() {
                    parent[next] = Some((
                        state,
                        Move {
                            disk: disk as u8,
                            from: from as u8,
                            to: to as u8,
                        },
                    ));
                    queue.push_back(next);
                }
            }
        }
    }
    let mut path = vec![];
    let mut state = goal;
    while state != start {
        let (prev, action) = parent[state]?;
        path.push(action);
        state = prev;
    }
    path.reverse();
    Some(path)
}

/// Two-frame pulses separated by two released frames for edge-triggered input.
pub fn transfer(cursor: u8, action: Move) -> Vec<u8> {
    let mut cur = cursor;
    let mut keys = vec![];
    for goal in [action.from, action.to] {
        let dir = if cur < goal { 128 } else { 64 };
        for _ in 0..cur.abs_diff(goal) {
            keys.extend([dir, dir, 0, 0]);
        }
        keys.extend([1, 1, 0, 0]);
        cur = goal;
    }
    keys
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Serial,
    Diagonal,
    Combo,
}

/// Sprite origin for the pinned Space Shooter and first visible rocket pixel.
pub fn sight(frame: &[u8]) -> Option<([u8; 2], Option<[u8; 2]>)> {
    if frame.len() != 256 * 240 {
        return None;
    }
    let mut x = 256;
    let mut y = 240;
    let mut rocket = None;
    for (i, &c) in frame.iter().enumerate() {
        if c == 38 {
            x = x.min(i % 256);
            y = y.min(i / 256);
        }
        if c == 21 && rocket.is_none() {
            rocket = Some([(i % 256) as u8, (i / 256) as u8]);
        }
    }
    if x == 256 || y == 240 {
        return None;
    }
    Some(([(x + 7).try_into().ok()?, y.checked_sub(4)? as u8], rocket))
}

impl Aim {
    /// The ship moves one pixel along each pressed axis before attempting fire.
    pub fn pad(self, [x, y]: [u8; 2], [a, b]: [u8; 2]) -> u8 {
        let dx = x.abs_diff(a);
        let dy = y.abs_diff(b);
        let mut key = if x < a {
            128
        } else if x > a {
            64
        } else {
            0
        };
        if self != Self::Serial || dx == 0 {
            key |= if y < b {
                32
            } else if y > b {
                16
            } else {
                0
            };
        }
        if dx.max(dy) == 0 || (self == Self::Combo && dx.max(dy) == 1) {
            key |= 1;
        }
        key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_extend_the_original_without_duplicates() {
        let all: std::collections::HashSet<_> = (0..ROUTES).map(|i| route(i).unwrap()).collect();
        assert_eq!(all.len(), 23);
        assert!(route(ROUTES).is_none());
        assert!(route(usize::MAX).is_none());
        for i in 0..THRUST.len() {
            assert_eq!(route(i).unwrap(), Controls::Ship.plan(i).unwrap()[..STEP]);
        }
        assert_eq!(&route(7).unwrap()[11..14], &[0, 16, 16]);
        assert_eq!(&route(15).unwrap()[11..13], &[16, 32]);
        assert_eq!(&route(16).unwrap()[11..13], &[32, 16]);
    }

    #[test]
    fn only_a_complete_control_response_passes() {
        assert!(!safe(&[Some(50), None]));
        assert!(!safe(&[None, Some(60), Some(50), Some(54)]));
        assert!(!safe(&[Some(50); 4]));
        assert!(safe(&[Some(50), Some(60), Some(119), Some(125)]));
        assert!(safe(&[Some(50), Some(60), Some(120), Some(114)]));
    }

    fn choose(search: &mut Search, goal: usize) -> Option<usize> {
        search.advance(|i| Ok::<_, ()>(i == goal)).unwrap()
    }

    #[test]
    fn rewind_skips_visited_siblings_even_at_last_route() {
        let mut s = Search::new(Policy::Retry);
        assert_eq!(choose(&mut s, 2), Some(2));
        assert_eq!(choose(&mut s, 6), Some(6));
        assert_eq!(choose(&mut s, 7), None);
        assert_eq!(s.first(), 7);
        assert_eq!(s.advance::<()>(|_| unreachable!()), Ok(None));
        assert_eq!(s.first(), 3);
        assert_eq!(s.advance::<()>(|_| Err(())), Err(()));
        assert_eq!(s.first(), 3);
        assert_eq!(choose(&mut s, 4), Some(4));
        assert_eq!(s.first(), 0);
    }

    #[test]
    fn exhausted_budget_retains_original_action() {
        let mut s = Search::new(Policy::Detour);
        assert_eq!(choose(&mut s, 23), Some(0));
        for i in 1..=5 {
            assert_eq!(choose(&mut s, i), Some(i));
            assert_eq!(choose(&mut s, 23), None);
        }
        assert_eq!(choose(&mut s, 23), Some(5));
        assert_eq!(choose(&mut s, 23), Some(0));
        let mut s = Search::new(Policy::Nudge);
        assert_eq!(choose(&mut s, 6), Some(6));
        assert_eq!(choose(&mut s, 7), Some(0));
    }

    #[test]
    fn reject_gaps_duplicates_and_illegal_sizes() {
        let mut p = vec![48; 256 * 240];
        let base = 155 * 256 + 44;
        assert!(board(&p).is_none());
        p[base] = 22;
        assert!(board(&p).is_none());
        p[base + 72] = 36;
        assert_eq!(board(&p), Some(vec![1, 0]));
        p[base - 8 * 256] = 36;
        assert!(board(&p).is_none());
        p[base - 8 * 256] = 39;
        assert!(board(&p).is_none());
        p[base - 8 * 256] = 48;
        p[base - 16 * 256] = 36;
        p[base + 72] = 48;
        assert!(board(&p).is_none());
        assert!(board(&p[1..]).is_none());
    }

    #[test]
    fn shortest_paths_from_full_and_partial_towers() {
        assert!(solve(&[]).is_none() && solve(&[0; 9]).is_none() && solve(&[3]).is_none());
        assert_eq!(solve(&[2; 8]), Some(vec![]));
        for n in 1..=8 {
            assert_eq!(solve(&vec![0; n]).unwrap().len(), (1 << n) - 1);
        }
        let last = solve(&[1, 2, 2]).unwrap();
        assert_eq!(
            last,
            [Move {
                disk: 1,
                from: 1,
                to: 2
            }]
        );
        assert_eq!(
            transfer(2, last[0]),
            [64, 64, 0, 0, 1, 1, 0, 0, 128, 128, 0, 0, 1, 1, 0, 0]
        );
    }

    #[test]
    fn locate_ship_and_first_missile_pixel() {
        let mut p = vec![0; 256 * 240];
        assert!(sight(&p).is_none());
        p[68 * 256 + 90] = 38;
        p[69 * 256 + 81] = 38;
        assert_eq!(sight(&p), Some(([88, 64], None)));
        p[56 * 256 + 93] = 21;
        p[56 * 256 + 94] = 21;
        assert_eq!(sight(&p), Some(([88, 64], Some([93, 56]))));
        p[0] = 38;
        assert!(sight(&p).is_none());
    }

    #[test]
    fn fire_only_on_arrival_or_final_combo_step() {
        let goal = [32, 24];
        assert_eq!(Aim::Serial.pad([33, 25], goal), 64);
        assert_eq!(Aim::Diagonal.pad([33, 25], goal), 80);
        assert_eq!(Aim::Combo.pad([33, 25], goal), 81);
        assert_eq!(Aim::Combo.pad([30, 23], goal), 160);
        assert_eq!(Aim::Combo.pad([32, 23], goal), 33);
        for a in [Aim::Serial, Aim::Diagonal, Aim::Combo] {
            assert_eq!(a.pad(goal, goal), 1);
        }
    }
}
