//! Online tabular Q-learning with a novelty bonus and no goal labels.
//! Retain observed state transitions for a separate shortest-path proposal.
use arena_protocol::{Observation, RAM_BYTES};
use std::collections::{BTreeMap, VecDeque};

const KEYS: [u8; 9] = [1, 2, 4, 8, 16, 32, 64, 128, 0];
const WARM: u32 = 8;

struct Node {
    q: [f64; 9],
    visits: [u32; 9],
    next: [Option<usize>; 9],
    unstable: [bool; 9],
}

impl Default for Node {
    fn default() -> Self {
        Self {
            q: [1.0; 9],
            visits: [0; 9],
            next: [None; 9],
            unstable: [false; 9],
        }
    }
}

impl Node {
    fn choose(&self) -> usize {
        let mut best = 0;
        for i in 1..KEYS.len() {
            let priority = |k: usize| {
                (
                    self.visits[k] == 0,
                    self.q[k],
                    std::cmp::Reverse(self.visits[k]),
                )
            };
            if priority(i) > priority(best) {
                best = i;
            }
        }
        best
    }
}

#[derive(Default)]
pub struct Explorer {
    baseline: Option<Observation>,
    varying: Vec<usize>,
    states: BTreeMap<Vec<u8>, usize>,
    nodes: Vec<Node>,
    pending: Option<(usize, usize)>,
    boundary: u32,
}

impl Explorer {
    pub fn states(&self) -> usize {
        self.nodes.len()
    }
    pub fn ignored(&self) -> &[usize] {
        &self.varying
    }

    pub fn decide(&mut self, v: &Observation) -> Result<u8, String> {
        if v.boundary != self.boundary || v.boundary > arena_protocol::LIMIT {
            return Err("invalid explorer observation order".into());
        }
        self.boundary += 1;
        if v.boundary == 1 {
            self.baseline = Some(v.clone());
        }
        if v.boundary > 1 && v.boundary <= WARM {
            let base = self.baseline.as_ref().unwrap();
            for i in 0..RAM_BYTES {
                if v.ram[i] != base.ram[i] && !self.varying.contains(&i) {
                    self.varying.push(i);
                }
            }
        }
        if v.boundary < WARM {
            return Ok(0);
        }
        let mut key = v.ram.to_vec();
        for &i in &self.varying {
            key[i] = 0;
        }
        let count = self.nodes.len();
        let index = *self.states.entry(key).or_insert(count);
        let new = index == count;
        if new {
            self.nodes.push(Node::default());
        }
        if let Some((prev, a)) = self.pending {
            let future = self.nodes[index].q.into_iter().reduce(f64::max).unwrap();
            let node = &mut self.nodes[prev];
            let reward = if new {
                0.45
            } else if prev == index {
                -0.10
            } else {
                -0.03
            };
            node.q[a] += 0.65 * (reward + 0.85 * future - node.q[a]);
            node.visits[a] += 1;
            if node.next[a].is_some_and(|x| x != index) {
                node.unstable[a] = true;
            }
            node.next[a] = Some(index);
        }
        let a = self.nodes[index].choose();
        self.pending = Some((index, a));
        Ok(KEYS[a])
    }

    /// A new absorbing state is only a hypothesis. Neither success nor a
    /// global optimum is implied. Skip edges with conflicting observations.
    pub fn proposal(&self) -> Option<Vec<u8>> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut queue = VecDeque::from([0]);
        let mut parent = vec![None; self.nodes.len()];
        parent[0] = Some((0, 0));
        let mut candidate = None;
        while let Some(i) = queue.pop_front() {
            let n = &self.nodes[i];
            if i != 0 && (0..9).all(|a| !n.unstable[a] && n.next[a] == Some(i)) {
                if candidate.is_some() {
                    return None;
                }
                candidate = Some(i);
            }
            for (a, &key) in KEYS.iter().enumerate() {
                if n.unstable[a] {
                    continue;
                }
                if let Some(j) = n.next[a] {
                    if parent[j].is_none() {
                        parent[j] = Some((i, key));
                        queue.push_back(j);
                    }
                }
            }
        }
        let mut current = candidate?;
        let mut path = Vec::new();
        while current != 0 {
            let (prev, key) = parent[current]?;
            path.push(key);
            current = prev;
        }
        path.reverse();
        Some(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn excludes_automatic_changes_and_rejects_the_start_as_a_goal() {
        let mut e = Explorer::default();
        let mut obs = Observation {
            boundary: 0,
            ram: Box::new([0; RAM_BYTES]),
        };
        for t in 0..128 {
            obs.boundary = t;
            obs.ram[700] = (t / 2) as u8;
            e.decide(&obs).unwrap();
        }
        assert_eq!(e.states(), 1);
        assert_eq!(e.ignored(), &[700]);
        assert!(e.proposal().is_none());
        assert!(e.decide(&obs).is_err());
    }

    #[test]
    fn loop_erasure_proposes_only_observed_edges() {
        let mut e = Explorer::default();
        let mut obs = Observation {
            boundary: 0,
            ram: Box::new([0; RAM_BYTES]),
        };
        for t in 0..85 {
            obs.boundary = t;
            let k = e.decide(&obs).unwrap();
            if (obs.ram[1300] == 0 && k == 32) || (obs.ram[1300] == 1 && k == 2) {
                obs.ram[1300] += 1;
            }
        }
        assert_eq!(e.proposal(), Some(vec![32, 2]));
        e.nodes[1].unstable[1] = true;
        assert!(e.proposal().is_none());
    }
}
