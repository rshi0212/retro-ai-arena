//! Breadth-first cold-start experiments, independent of platform, cartridge
//! identifier, labels, addresses, scores and the terminal condition.
use std::collections::BTreeMap;

pub const ACTIONS: [u8; 9] = [0, 1, 2, 4, 8, 16, 32, 64, 128];
pub const MAX_PROBES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sense {
    Ram,
    Video,
    Fused,
}

/// One sample consists of unlabelled RAM followed by raw palette indices.
pub struct Survey {
    ignored: Vec<bool>,
    sense: Sense,
    ram: usize,
    keys: BTreeMap<Vec<u8>, usize>,
    nodes: Vec<Node>,
    trials: usize,
}

pub struct Node {
    pub route: Vec<u8>,
    pub edges: Vec<usize>,
}

impl Survey {
    pub fn new(sense: Sense, ram: usize, idle: &[Vec<u8>]) -> Result<Self, String> {
        let first = idle.first().ok_or("no baseline")?;
        if idle.len() < 2
            || ram == 0
            || ram >= first.len()
            || idle.iter().any(|s| s.len() != first.len())
        {
            return Err("invalid baseline dimensions".into());
        }
        let ignored = (0..first.len())
            .map(|i| idle[1..].iter().any(|s| s[i] != first[i]))
            .collect();
        let mut survey = Self {
            ignored,
            sense,
            ram,
            keys: BTreeMap::new(),
            nodes: vec![Node {
                route: vec![],
                edges: vec![],
            }],
            trials: 0,
        };
        let key = survey.key(first)?;
        survey.keys.insert(key, 0);
        Ok(survey)
    }

    pub fn excluded(&self) -> (usize, usize) {
        let count = |s: &[bool]| s.iter().filter(|&&b| b).count();
        (
            count(&self.ignored[..self.ram]),
            count(&self.ignored[self.ram..]),
        )
    }

    /// Post-run diagnostics across both channels, independent of policy input.
    pub fn differences(&self, a: &[u8], b: &[u8]) -> Result<(usize, usize), String> {
        if a.len() != self.ignored.len() || b.len() != a.len() {
            return Err("inconsistent sample".into());
        }
        let changed = |i: &usize| !self.ignored[*i] && a[*i] != b[*i];
        Ok((
            (0..self.ram).filter(changed).count(),
            (self.ram..a.len()).filter(changed).count(),
        ))
    }

    /// Strip automatic changes before handing history to an external planner.
    pub fn stable_ram(&self, sample: &[u8]) -> Result<Vec<[usize; 2]>, String> {
        if sample.len() != self.ignored.len() {
            return Err("inconsistent sample".into());
        }
        Ok((0..self.ram)
            .filter(|&i| !self.ignored[i] && sample[i] != 0)
            .map(|i| [i, usize::from(sample[i])])
            .collect())
    }

    pub fn key(&self, sample: &[u8]) -> Result<Vec<u8>, String> {
        if sample.len() != self.ignored.len() {
            return Err("inconsistent sample".into());
        }
        let range = match self.sense {
            Sense::Fused => 0..sample.len(),
            Sense::Ram => 0..self.ram,
            Sense::Video => self.ram..sample.len(),
        };
        let mut key = sample[range.clone()].to_vec();
        for (v, skip) in key.iter_mut().zip(&self.ignored[range]) {
            if *skip {
                *v = 0;
            }
        }
        Ok(key)
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }
    pub fn trials(&self) -> usize {
        self.trials
    }
    pub fn exhaustive(&self) -> bool {
        self.trials == self.nodes.len() * ACTIONS.len()
    }

    pub fn next_route(&self) -> Option<Vec<u8>> {
        if self.exhaustive() || self.trials >= MAX_PROBES {
            return None;
        }
        let mut route = self.nodes[self.trials / ACTIONS.len()].route.clone();
        route.push(ACTIONS[self.trials % ACTIONS.len()]);
        Some(route)
    }

    /// Observe the endpoint of the exact scheduled probe. Failed observations
    /// leave the schedule intact, so retries cannot skip an edge.
    pub fn observe(&mut self, route: &[u8], sample: &[u8]) -> Result<usize, String> {
        if self.next_route().as_deref() != Some(route) {
            return Err("unexpected probe".into());
        }
        let k = self.key(sample)?;
        let count = self.nodes.len();
        let index = *self.keys.entry(k).or_insert(count);
        if index == count {
            self.nodes.push(Node {
                route: route.to_vec(),
                edges: vec![],
            });
        }
        self.nodes[self.trials / ACTIONS.len()].edges.push(index);
        self.trials += 1;
        Ok(index)
    }

    /// An absorbing state may also be a loss, a pause screen, or a dead end.
    /// Only return a hypothesis when all known nodes have been tested.
    pub fn hypothesis(&self) -> Option<usize> {
        if !self.exhaustive() {
            return None;
        }
        let mut sinks = (1..self.nodes.len())
            .filter(|&i| self.nodes[i].edges.iter().all(|&target| target == i));
        let candidate = sinks.next()?;
        sinks.next().is_none().then_some(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_observations_resolve_aliases_and_ignore_idle_noise() {
        let mut s = Survey::new(Sense::Fused, 2, &[vec![0, 0, 0, 0], vec![1, 0, 1, 0]]).unwrap();
        assert_eq!(s.excluded(), (1, 1));
        assert!(s.observe(&[2], &[0; 4]).is_err());
        assert!(s.observe(&[0], &[0; 3]).is_err());
        assert_eq!(s.observe(&[0], &[7, 0, 8, 0]).unwrap(), 0);
        assert_eq!(s.observe(&[1], &[7, 0, 9, 1]).unwrap(), 1);
        assert_eq!(s.observe(&[2], &[7, 1, 8, 1]).unwrap(), 2);
        assert_eq!(s.hypothesis(), None);
    }

    #[test]
    fn refuses_ambiguous_sinks_and_partial_search() {
        for sinks in [0, 1, 2] {
            let mut s = Survey::new(Sense::Ram, 1, &[vec![0, 0], vec![0, 0]]).unwrap();
            while let Some(p) = s.next_route() {
                assert_eq!(s.hypothesis(), None);
                s.observe(&p, &[p[0].min(sinks), 0]).unwrap();
            }
            assert_eq!(s.hypothesis(), if sinks == 1 { Some(1) } else { None });
            assert_eq!(s.trials(), 9 * (sinks as usize + 1));
        }
    }
}
