//! Estimate the chance of discovering a new state, conditional on at most
//! the last two controller masks. No cartridge identity, RAM or judge here.
use crate::chords::schedule;
use crate::weave::Graph;
use std::cmp::Reverse;
use std::collections::BTreeMap;

const MAX_VISITS: u32 = 1_000_000;
const SCALE: u64 = 1_000_000;

/// Context, number of complete menus, and sparse counts of new destinations.
/// An unlisted key had zero discoveries in those menus.
pub type Rows = Vec<(Vec<u8>, u32, Vec<(u8, u32)>)>;

#[derive(Clone, Default)]
pub struct Model {
    rows: BTreeMap<Vec<u8>, (u32, BTreeMap<u8, u32>)>,
    visits: u32,
}

impl Model {
    pub fn visits(&self) -> u32 {
        self.visits
    }

    pub fn rows(&self) -> Rows {
        self.rows
            .iter()
            .map(|(ctx, (n, wins))| {
                (
                    ctx.clone(),
                    *n,
                    wins.iter().map(|(&k, &v)| (k, v)).collect(),
                )
            })
            .collect()
    }

    pub fn from_rows(rows: Rows) -> Result<Self, String> {
        let actions = schedule(&[], false)?;
        let mut model = Self::default();
        for (ctx, n, counts) in rows {
            if !(1..=2).contains(&ctx.len())
                || ctx.iter().any(|k| !actions.contains(k))
                || model.rows.keys().next_back().is_some_and(|v| v >= &ctx)
                || n == 0
                || n > MAX_VISITS - model.visits
                || counts.windows(2).any(|w| w[0].0 >= w[1].0)
                || counts
                    .iter()
                    .any(|(k, v)| !actions.contains(k) || *v == 0 || *v > n)
            {
                return Err("invalid Stride statistics".into());
            }
            model.visits += n;
            model.rows.insert(ctx, (n, counts.into_iter().collect()));
        }
        Ok(model)
    }

    /// Merge only completed, full-menu scans. The root calibration is fixed.
    /// A discovery is credited only to the edge that first introduced a node.
    pub fn learn(&mut self, graph: &Graph) -> Result<(), String> {
        let keys = schedule(&[], false)?;
        if graph.stop != "complete"
            || graph.nodes.iter().any(|node| {
                node.edges.len() != keys.len()
                    || node.keys.len() != keys.len()
                    || node.edges.iter().any(|&i| i >= graph.nodes.len())
                    || !keys.iter().all(|k| node.keys.contains(k))
            })
            || graph.nodes.len() as u32 > MAX_VISITS - self.visits + 1
        {
            return Err("Stride needs a completed full-menu graph and free capacity".into());
        }
        for node in graph.nodes.iter().skip(1) {
            let ctx = &node.route[node.route.len().saturating_sub(2)..];
            let (visits, wins) = self.rows.entry(ctx.to_vec()).or_default();
            self.visits += 1;
            *visits += 1;
            for (&key, &dest) in node.keys.iter().zip(&node.edges) {
                let route = &graph.nodes[dest].route;
                if route.split_last() == Some((&key, node.route.as_slice())) {
                    *wins.entry(key).or_default() += 1;
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Count {
    discoveries: u32,
    attempts: u32,
}

pub struct Policy {
    counts: BTreeMap<Vec<u8>, BTreeMap<u8, Count>>,
    online: bool,
}

fn suffixes(route: &[u8]) -> impl Iterator<Item = &[u8]> {
    (0..=route.len().min(2)).map(|n| &route[route.len() - n..])
}

impl Policy {
    pub fn new(model: &Model, online: bool) -> Self {
        let mut policy = Self {
            counts: BTreeMap::new(),
            online,
        };
        let keys = schedule(&[], false).expect("fixed chord menu");
        for (ctx, (n, wins)) in &model.rows {
            for &k in &keys {
                policy.add(ctx, k, *n, wins.get(&k).copied().unwrap_or(0));
            }
        }
        policy
    }

    fn add(&mut self, route: &[u8], key: u8, n: u32, hits: u32) {
        for ctx in suffixes(route) {
            let row = self.counts.entry(ctx.to_vec()).or_default();
            let count = row.entry(key).or_default();
            count.attempts += n;
            count.discoveries += hits;
        }
    }

    pub(crate) fn feedback(&mut self, route: &[u8], key: u8, novel: bool) {
        if self.online {
            self.add(route, key, 1, u32::from(novel));
        }
    }

    // Beta(1,1) at the global level. Each longer context borrows four
    // pseudo-observations from the preceding level. Fixed point keeps ties
    // and checkpoint reconstruction independent of floating-point details.
    fn score(&self, route: &[u8], key: u8) -> u64 {
        let mut p = SCALE / 2;
        for ctx in suffixes(route) {
            if let Some(c) = self.counts.get(ctx).and_then(|r| r.get(&key)) {
                let weight = if ctx.is_empty() { 2 } else { 4 };
                p = (SCALE * u64::from(c.discoveries) + weight * p)
                    / (u64::from(c.attempts) + weight);
            }
        }
        p
    }

    pub(crate) fn rank(&self, route: &[u8], keys: &mut [u8]) {
        keys.sort_by_cached_key(|&key| Reverse(self.score(route, key)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_and_reset_change_priority_but_cannot_remove_keys() {
        let mut p = Policy::new(&Model::default(), true);
        let mut keys = vec![0, 1, 2, 3];
        p.rank(&[1], &mut keys);
        assert_eq!(keys, [0, 1, 2, 3]);
        p.feedback(&[1], 0, false);
        p.feedback(&[1], 3, true);
        p.rank(&[1], &mut keys);
        assert_eq!(keys, [3, 1, 2, 0]);
        assert!(p.score(&[1], 3) > p.score(&[2], 3));
        assert_eq!(p.score(&[2, 1], 0), p.score(&[4, 2, 1], 0));
    }

    #[test]
    fn frozen_policy_and_bounded_canonical_input() {
        let rows = vec![(vec![1], 7, vec![(3, 5)]), (vec![2, 1], 6, vec![(4, 6)])];
        let model = Model::from_rows(rows.clone()).unwrap();
        assert_eq!(model.rows(), rows);
        let mut p = Policy::new(&model, false);
        let mut keys = vec![0, 1, 2, 3, 4];
        for _ in 0..50 {
            p.feedback(&[2, 1], 1, true);
        }
        p.rank(&[2, 1], &mut keys);
        assert_eq!(keys[0], 4);
        for invalid in [
            vec![(vec![], 1, vec![])],
            vec![(vec![1], 1, vec![(2, 2)])],
            vec![(vec![1], 0, vec![])],
            vec![(vec![48], 1, vec![])],
            vec![(vec![1], MAX_VISITS + 1, vec![])],
            vec![(vec![1], 2, vec![(2, 1), (2, 1)])],
            vec![(vec![1], 2, vec![]), (vec![1], 1, vec![])],
        ] {
            assert!(Model::from_rows(invalid).is_err());
        }
    }
}
