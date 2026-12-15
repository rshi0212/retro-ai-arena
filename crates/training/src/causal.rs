//! Matched trials from a common prefix. No cartridge identity, score or
//! terminal labels enter this module. Observations contain RAM and pixels.
use crate::survey::{Sense, Survey, ACTIONS};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Adaptive,
    Rare,
    Fifo,
}

#[derive(Debug)]
pub struct Node {
    pub route: Vec<u8>,
    pub after: Vec<u8>,
    /// Number of single buttons reaching this observation at first discovery.
    pub multiplicity: usize,
    pub expanded: bool,
}

#[derive(Debug)]
pub struct Outcome {
    pub targets: Vec<usize>,
    pub responsive: bool,
    pub changes: Vec<Vec<Change>>,
    pub pixels: Vec<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub offset: usize,
    /// Control and intervention on the press frame, then the release frame.
    pub values: [u8; 4],
}

impl Change {
    pub fn kind(&self) -> &'static str {
        let [a, b, c, d] = self.values;
        match (a != b, c != d) {
            (true, false) => "transient",
            (false, true) => "delayed",
            (true, true) => "persistent",
            _ => "unchanged",
        }
    }
}

pub struct Learner {
    filter: Survey,
    ram: usize,
    keys: BTreeMap<Vec<u8>, usize>,
    nodes: Vec<Node>,
    // Rows count previously responsive nodes and total expanded nodes of
    // each multiplicity. Root has no incoming transition and is excluded.
    counts: [[usize; 2]; 9],
}

impl Learner {
    pub fn new(sense: Sense, ram: usize, idle: &[Vec<u8>], boot: usize) -> Result<Self, String> {
        let filter = Survey::new(sense, ram, idle)?;
        let root = Node {
            route: vec![0; boot],
            after: idle[0].clone(),
            multiplicity: 0,
            expanded: false,
        };
        Ok(Self {
            keys: BTreeMap::from([(filter.key(&root.after)?, 0)]),
            nodes: vec![root],
            ram,
            filter,
            counts: [[0; 2]; 9],
        })
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn filter(&self) -> &Survey {
        &self.filter
    }

    pub fn counts(&self) -> &[[usize; 2]; 9] {
        &self.counts
    }

    /// Laplace-smoothed estimate that at least one key still has an effect.
    /// This does not estimate the probability of winning.
    pub fn estimate(&self, id: usize) -> (usize, usize) {
        let [yes, total] = self.counts[self.nodes[id].multiplicity];
        (yes + 1, total + 2)
    }

    pub fn pending(&self, order: Order) -> Vec<usize> {
        let mut open: Vec<_> = (0..self.nodes.len())
            .filter(|&i| !self.nodes[i].expanded)
            .collect();
        if order != Order::Fifo {
            open.sort_by(|&a, &b| {
                let (pa, na) = self.estimate(a);
                let (pb, nb) = self.estimate(b);
                let rarity = |i: usize| self.nodes[i].multiplicity;
                let tie = rarity(a).cmp(&rarity(b)).then(a.cmp(&b));
                if order == Order::Adaptive {
                    (pb * na).cmp(&(pa * nb)).then(tie)
                } else {
                    tie
                }
            });
        }
        open
    }

    /// Inputs are in ACTIONS order. Every pair holds a press and release.
    /// Validate the entire batch before committing a graph update.
    pub fn observe(&mut self, id: usize, pairs: &[[Vec<u8>; 2]]) -> Result<Outcome, String> {
        if self.nodes.get(id).is_none_or(|n| n.expanded) || pairs.len() != ACTIONS.len() {
            return Err("invalid or repeated intervention".into());
        }
        let prefix = self.nodes[id].route.clone();
        let mut pixels = vec![];
        let mut changes = vec![];
        let mut keys = vec![];
        for pair in pairs {
            let [press, release] = pair;
            self.filter.differences(&pairs[0][0], press)?;
            pixels.push(self.filter.differences(&pairs[0][1], release)?.1);
            keys.push(self.filter.key(release)?);
            let mut effects = Vec::new();
            for offset in 0..self.ram {
                let values = [
                    pairs[0][0][offset],
                    press[offset],
                    pairs[0][1][offset],
                    release[offset],
                ];
                if values[0] != values[1] || values[2] != values[3] {
                    effects.push(Change { offset, values });
                }
            }
            changes.push(effects);
        }
        let before = self.nodes.len();
        let mut targets = vec![];
        for ((key, pair), mask) in keys.into_iter().zip(pairs).zip(ACTIONS) {
            let target = *self.keys.entry(key).or_insert(self.nodes.len());
            if target == self.nodes.len() {
                let mut route = prefix.clone();
                route.extend([mask, 0]);
                self.nodes.push(Node {
                    route,
                    after: pair[1].clone(),
                    multiplicity: 0,
                    expanded: false,
                });
            }
            if target >= before && mask != 0 {
                self.nodes[target].multiplicity += 1;
            }
            targets.push(target);
        }
        let responsive = targets[1..].iter().any(|&v| v != targets[0]);
        let m = self.nodes[id].multiplicity;
        if m > 0 {
            self.counts[m][0] += usize::from(responsive);
            self.counts[m][1] += 1;
        }
        self.nodes[id].expanded = true;
        Ok(Outcome {
            targets,
            responsive,
            changes,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent() -> Learner {
        Learner::new(Sense::Fused, 3, &[vec![0; 4], vec![1, 0, 0, 0]], 0).unwrap()
    }

    fn batch(base: u8) -> Vec<[Vec<u8>; 2]> {
        ACTIONS
            .iter()
            .map(|&key| {
                let next = match key {
                    1 => base + 1,
                    2 | 4 | 8 => base + 2,
                    _ => base,
                };
                [vec![1, key, base, 0], vec![2, 0, next, 0]]
            })
            .collect()
    }

    #[test]
    fn a_single_press_can_have_a_transient_and_a_delayed_effect() {
        let mut a = agent();
        let result = a.observe(0, &batch(0)).unwrap();
        assert_eq!(result.targets, [0, 1, 2, 2, 2, 0, 0, 0, 0]);
        assert_eq!(result.changes[1][0].kind(), "transient");
        assert_eq!(result.changes[1][1].kind(), "delayed");
        assert_eq!(a.nodes().len(), 3);
        assert!(a.observe(0, &batch(0)).is_err());
    }

    #[test]
    fn failed_hypothesis_changes_priority_without_a_game_label() {
        let mut a = agent();
        a.observe(0, &batch(0)).unwrap();
        let locked = vec![[vec![3, 0, 1, 0], vec![4, 0, 1, 0]]; 9];
        assert!(!a.observe(1, &locked).unwrap().responsive);
        a.observe(2, &batch(2)).unwrap();
        assert_eq!(a.estimate(3), (1, 3));
        assert_eq!(a.estimate(4), (2, 3));
        assert_eq!(a.pending(Order::Adaptive), [4, 3]);
        assert_eq!(a.pending(Order::Rare), [3, 4]);
    }

    #[test]
    fn invalid_last_sample_leaves_graph_untouched() {
        let mut a = agent();
        let mut incomplete = batch(0);
        incomplete[8][1].clear();
        assert!(a.observe(0, &incomplete).is_err());
        assert_eq!(a.nodes().len(), 1);
        assert_eq!(a.pending(Order::Fifo), [0]);
    }
}
