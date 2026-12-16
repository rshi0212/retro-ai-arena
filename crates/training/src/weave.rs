//! Anonymous, bounded transition search. A state is the stable part of RAM.
//! A sink is a hypothesis, never a score. No ROM metadata enters this module.
use crate::chords::schedule;
use crate::stride::{Model, Policy};
use arena_protocol::{legal, RAM_BYTES};
use std::collections::VecDeque;

pub const MAX_STATES: usize = 32;
pub const MAX_TRIALS: usize = MAX_STATES * 35 + 2;

pub fn valid_phrases(parts: &[Vec<u8>]) -> bool {
    parts.len() <= 8
        && parts.windows(2).all(|p| p[0] < p[1])
        && parts.iter().all(|p| {
            (1..=8).contains(&p.len())
                && p.iter().any(|&k| k != 0)
                && p.iter().all(|&k| legal(k) && k.count_ones() <= 2)
        })
}

// A prefix can end inside a phrase or at any number of phrase boundaries.
// No sequence of phrases is prescribed. Failed matches restore the full menu.
fn menu(route: &[u8], parts: &[Vec<u8>], actions: &[u8]) -> Vec<u8> {
    let mut reachable = vec![false; route.len() + 1];
    reachable[0] = true;
    let mut keys = vec![];
    for start in 0..=route.len() {
        if !reachable[start] {
            continue;
        }
        let tail = &route[start..];
        for part in parts {
            if tail.starts_with(part) {
                reachable[start + part.len()] = true;
            } else if part.starts_with(tail) && !keys.contains(&part[tail.len()]) {
                keys.push(part[tail.len()]);
            }
        }
    }
    for &key in actions {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

#[derive(Debug)]
pub struct Node {
    pub route: Vec<u8>,
    pub first: usize,
    pub keys: Vec<u8>,
    pub edges: Vec<usize>,
    ram: Vec<u8>,
}

#[derive(Debug)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub excluded: Vec<usize>,
    pub trials: usize,
    pub frames: usize,
    pub stop: &'static str,
    pub challenge: Option<Challenge>,
}

/// The first hit is provisional until the local search is exhausted. Costs
/// at the split point exclude video and control replays, like Graph::frames.
#[derive(Debug)]
pub struct Challenge {
    pub anchor: usize,
    pub first: usize,
    pub trials: usize,
    pub frames: usize,
    pub rival: Option<usize>,
}

impl Challenge {
    // At most 32 states. Recompute distances on the growing graph so a new
    // shortcut can never leave a relevant node outside the search. Inside
    // the radius we need every edge. At its boundary, one escape already
    // disproves a sink. Reuse all probes, including the root calibration.
    fn next(&self, nodes: &[Node], depth: usize) -> Option<usize> {
        let mut seen = [false; MAX_STATES];
        seen[self.anchor] = true;
        let mut queue = VecDeque::from([(self.anchor, 0usize)]);
        while let Some((i, distance)) = queue.pop_front() {
            let node = &nodes[i];
            if node.edges.len() < node.keys.len()
                && (distance < depth || node.edges.iter().all(|&v| v == i))
            {
                return Some(i);
            }
            if distance < depth {
                for &v in &node.edges {
                    if !seen[v] {
                        seen[v] = true;
                        queue.push_back((v, distance + 1));
                    }
                }
            }
        }
        None
    }
}

impl Graph {
    pub fn sinks(&self) -> Vec<usize> {
        if self.stop != "complete" {
            return vec![];
        }
        (1..self.nodes.len())
            .filter(|&i| self.nodes[i].edges.iter().all(|&v| v == i))
            .collect()
    }

    /// Most inputs return to an ancestor, including the current node at a
    /// checkpoint. Abstain on partial coverage, sinks and non-majorities.
    pub fn rollback(&self, id: usize) -> Option<usize> {
        let node = self.nodes.get(id)?;
        if self.stop != "complete" || node.edges.iter().all(|&e| e == id) {
            return None;
        }
        let mut counts = [0usize; MAX_STATES];
        for &end in &node.edges {
            counts[end] += 1;
        }
        counts
            .iter()
            .position(|&n| n > node.keys.len() / 2)
            .filter(|&i| node.route.starts_with(&self.nodes[i].route))
    }

    /// Split a route where the dominant rewind destination changes. Export
    /// controller masks only. Never use a judge to choose between two sinks.
    pub fn phrases(&self) -> Vec<Vec<u8>> {
        let sinks = self.sinks();
        let &[end] = sinks.as_slice() else {
            return vec![];
        };
        let route = &self.nodes[end].route;
        let mut parts = vec![];
        let mut start = 0;
        for n in 0..route.len() {
            let Some(i) = self.nodes.iter().position(|v| v.route == route[..n]) else {
                return vec![];
            };
            let Some(anchor) = self.rollback(i) else {
                return vec![];
            };
            if anchor == i && n != 0 {
                parts.push(route[start..n].to_vec());
                start = n;
            }
            if self.nodes[anchor].route != route[..start] {
                return vec![];
            }
        }
        parts.push(route[start..].to_vec());
        parts.sort();
        parts.dedup();
        if valid_phrases(&parts) {
            parts
        } else {
            vec![]
        }
    }
}

/// Each observation is the RAM at the end of a fresh route. Require an idle
/// start. The two extra neutral probes and full root scan count in the budget.
pub fn explore(
    prior: &[Vec<u8>],
    singles: bool,
    limit: usize,
    observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
) -> Result<Graph, String> {
    search(prior, singles, limit, None, 0, observe, |_, _| Ok(false))
}

/// Start every run from the same immutable model, including journal replay.
pub fn adaptive(
    model: &Model,
    online: bool,
    limit: usize,
    observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
) -> Result<Graph, String> {
    search(
        &[],
        false,
        limit,
        Some(Policy::new(model, online)),
        0,
        observe,
        |_, _| Ok(false),
    )
}

/// Only a fully expanded non-root self-loop can trigger an external visual
/// observation. The callback receives the route and the cumulative probe
/// count. A positive result freezes an incomplete graph, never a verdict.
pub fn until_candidate(
    prior: &[Vec<u8>],
    adaptive: Option<(&Model, bool)>,
    limit: usize,
    observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    check: impl FnMut(&[u8], usize) -> Result<bool, String>,
) -> Result<Graph, String> {
    if !prior.is_empty() && adaptive.is_some() {
        return Err("incompatible search policies".into());
    }
    let policy = adaptive.map(|(model, online)| Policy::new(model, online));
    search(prior, false, limit, policy, 0, observe, check)
}

/// Keep the nine-action calibration and expansion menu together. Some hosts
/// mirror just one of the pressed keys even when given a two-button chord.
pub fn until_single_candidate(
    limit: usize,
    observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    check: impl FnMut(&[u8], usize) -> Result<bool, String>,
) -> Result<Graph, String> {
    search(&[], true, limit, None, 0, observe, check)
}

/// After a first match, rewind up to `depth` edges on its discovery route.
/// Seek a second distinct supported sink within that many transitions of
/// the resulting anchor. A candidate is unique only within that scope.
pub fn challenge_candidate(
    prior: &[Vec<u8>],
    adaptive: Option<(&Model, bool)>,
    singles: bool,
    limit: usize,
    depth: usize,
    observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    check: impl FnMut(&[u8], usize) -> Result<bool, String>,
) -> Result<Graph, String> {
    if !(1..MAX_STATES).contains(&depth) || adaptive.is_some() && (singles || !prior.is_empty()) {
        return Err("invalid challenge depth or policy".into());
    }
    let policy = adaptive.map(|(model, online)| Policy::new(model, online));
    search(prior, singles, limit, policy, depth, observe, check)
}

fn search(
    prior: &[Vec<u8>],
    singles: bool,
    limit: usize,
    mut policy: Option<Policy>,
    depth: usize,
    mut observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    mut check: impl FnMut(&[u8], usize) -> Result<bool, String>,
) -> Result<Graph, String> {
    let actions = schedule(&[], singles)?;
    let initial = actions.len() + 2;
    if !valid_phrases(prior)
        || singles && !prior.is_empty()
        || !(initial..=MAX_TRIALS).contains(&limit)
    {
        return Err("invalid mixed-input experiment".into());
    }
    let mut probe = |keys: &[u8]| {
        let row = observe(keys)?;
        if row.len() != RAM_BYTES {
            return Err("invalid RAM sample".to_string());
        }
        Ok(row)
    };
    let idle = [probe(&[0, 0])?, probe(&[0, 0, 0])?];
    let mut root = vec![];
    for &key in &actions {
        root.push(probe(&[key])?);
    }
    let excluded: Vec<_> = (0..RAM_BYTES)
        .filter(|&i| {
            idle.iter().any(|s| s[i] != root[0][i])
                || root.iter().zip(&actions).all(|(s, &k)| s[i] == k)
        })
        .collect();
    let stable = |mut ram: Vec<u8>| {
        for &i in &excluded {
            ram[i] = 0;
        }
        ram
    };
    // The root uses the same fixed calibration order in all conditions.
    let mut nodes = vec![Node {
        route: vec![],
        first: 0,
        keys: actions.clone(),
        edges: vec![],
        ram: stable(root[0].clone()),
    }];
    let mut trials = initial;
    let mut frames = actions.len() + 5;
    let mut challenge: Option<Challenge> = None;
    let stop = loop {
        let source = if let Some(active) = &challenge {
            let Some(next) = active.next(&nodes, depth) else {
                break "candidate";
            };
            next
        } else if nodes[0].edges.len() < actions.len() {
            0
        } else if let Some(i) = nodes.iter().rposition(|n| n.edges.len() < actions.len()) {
            i
        } else {
            break "complete";
        };
        // Freeze one menu at its first expansion. Never reorder consumed
        // keys when a deeper branch yields additional feedback.
        if source != 0 && nodes[source].edges.is_empty() && trials < limit {
            if let Some(p) = policy.as_ref() {
                let node = &mut nodes[source];
                p.rank(&node.route, &mut node.keys);
            }
        }
        let node = &nodes[source];
        let index = node.edges.len();
        let mut route = node.route.clone();
        route.push(node.keys[index]);
        let (sample, first) = if source == 0 {
            (root[index].clone(), index + 3)
        } else {
            if trials == limit {
                break "budget";
            }
            trials += 1;
            frames += route.len();
            (probe(&route)?, trials)
        };
        let ram = stable(sample);
        let before = nodes.len();
        let target = if let Some(i) = nodes.iter().position(|n| n.ram == ram) {
            i
        } else {
            if nodes.len() == MAX_STATES {
                break "states";
            }
            let keys = menu(&route, prior, &actions);
            nodes.push(Node {
                route,
                first,
                keys,
                edges: vec![],
                ram,
            });
            nodes.len() - 1
        };
        if source != 0 {
            if let Some(p) = policy.as_mut() {
                let node = &nodes[source];
                p.feedback(&node.route, node.keys[index], target == before);
            }
        }
        let node = &mut nodes[source];
        node.edges.push(target);
        if source != 0
            && node.edges.len() == actions.len()
            && node.edges.iter().all(|&end| end == source)
            && check(&node.route, trials)?
        {
            if depth == 0 {
                break "candidate";
            }
            if let Some(active) = &mut challenge {
                active.rival = Some(source);
                break "ambiguous";
            }
            let length = node.route.len().saturating_sub(depth);
            let anchor = nodes
                .iter()
                .position(|n| n.route == nodes[source].route[..length])
                .ok_or("missing challenge prefix")?;
            challenge = Some(Challenge {
                anchor,
                first: source,
                trials,
                frames,
                rival: None,
            });
        }
    };
    Ok(Graph {
        nodes,
        excluded,
        trials,
        frames,
        stop,
        challenge,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Two branches share the first step. The last action can reach one
    // stable state through two different keys. Only states 4 and 5 match.
    fn fork(route: &[u8]) -> Result<Vec<u8>, String> {
        let mut ram = vec![0; RAM_BYTES];
        ram[9] = route.iter().fold(0, |s, &k| match (s, k) {
            (0, 1) => 1,
            (1, 1) => 2,
            (1, 2) => 3,
            (2, 1 | 2) => 4,
            (3, 1) => 5,
            (3, 2) => 6,
            (6, 1) => 1,
            _ => s,
        });
        Ok(ram)
    }

    #[test]
    fn only_a_second_distinct_sink_blocks_a_local_submission() {
        use std::collections::BTreeSet;
        let run = |depth| {
            let mut routes = BTreeSet::new();
            let mut hits = vec![];
            let g = challenge_candidate(
                &[],
                None,
                true,
                MAX_TRIALS,
                depth,
                |r| {
                    assert!(routes.insert(r.to_vec()));
                    fork(r)
                },
                |r, at| {
                    hits.push((r.to_vec(), at));
                    Ok(true)
                },
            )
            .unwrap();
            assert_eq!(routes.len(), g.trials);
            assert_eq!(routes.iter().map(Vec::len).sum::<usize>(), g.frames);
            assert!(g.sinks().is_empty() && g.phrases().is_empty());
            (g, hits)
        };
        let (one, hits) = run(1);
        let a = one.challenge.as_ref().unwrap();
        assert_eq!(one.stop, "candidate");
        assert_eq!(hits, [(vec![1, 1, 1], a.trials)]);
        assert_eq!(one.nodes[a.anchor].route, [1, 1]);
        assert_eq!(one.trials - a.trials, 7);
        let (two, hits) = run(2);
        let b = two.challenge.as_ref().unwrap();
        assert_eq!(two.stop, "ambiguous");
        assert_eq!(two.nodes[b.anchor].route, [1]);
        assert_eq!(two.nodes[b.rival.unwrap()].route, [1, 2, 1]);
        assert_eq!(
            hits,
            [(vec![1, 1, 1], a.trials), (vec![1, 2, 1], two.trials)]
        );
        assert!(two.trials < explore(&[], true, MAX_TRIALS, fork).unwrap().trials);
    }

    #[test]
    fn provisional_until_scope_is_closed_even_at_exact_budget() {
        let run = |n| challenge_candidate(&[], None, true, n, 1, fork, |_, _| Ok(true)).unwrap();
        let full = run(MAX_TRIALS);
        let at = full.challenge.unwrap().trials;
        assert!(run(at - 1).challenge.is_none());
        for n in at..full.trials {
            let g = run(n);
            assert_eq!(g.stop, "budget");
            assert_eq!(g.challenge.unwrap().trials, at);
        }
        assert_eq!(run(full.trials).stop, "candidate");
        let g = challenge_candidate(&[], None, true, MAX_TRIALS, 2, fork, |r, _| Ok(r[1] == 1))
            .unwrap();
        assert_eq!(g.stop, "candidate");
        assert!(g.challenge.unwrap().rival.is_none());
        let g =
            challenge_candidate(&[], None, true, MAX_TRIALS, 2, fork, |_, _| Ok(false)).unwrap();
        assert_eq!(g.stop, "complete");
        assert!(g.challenge.is_none());
        assert_eq!(g.sinks().len(), 2);
    }

    #[test]
    fn challenge_does_not_hide_exhaustion_or_camera_errors() {
        for depth in [0, MAX_STATES] {
            assert!(challenge_candidate(
                &[],
                None,
                true,
                MAX_TRIALS,
                depth,
                |_| panic!(),
                |_, _| panic!()
            )
            .is_err());
        }
        let g = challenge_candidate(
            &[],
            None,
            true,
            MAX_TRIALS,
            MAX_STATES - 1,
            |r| {
                let mut ram = vec![0; RAM_BYTES];
                ram[4] = r.iter().fold(0, |s, &k| match (s, k) {
                    (0, 2) => 1,
                    (0, 1) => 2,
                    (2.., 1) => s + 1,
                    _ => s,
                });
                Ok(ram)
            },
            |_, _| Ok(true),
        )
        .unwrap();
        assert_eq!(g.stop, "states");
        assert!(g.challenge.unwrap().rival.is_none());
        let err = challenge_candidate(&[], None, true, MAX_TRIALS, 2, fork, |r, _| {
            if r[1] == 1 {
                Ok(true)
            } else {
                Err("lost video".into())
            }
        });
        assert_eq!(err.unwrap_err(), "lost video");
    }

    #[test]
    fn a_boundary_escape_does_not_require_expanding_its_children() {
        let g = challenge_candidate(
            &[],
            None,
            false,
            MAX_TRIALS,
            1,
            |r| {
                let mut ram = vec![0; RAM_BYTES];
                ram[4] = r.iter().fold(0, |s, &k| match (s, k) {
                    (0, 1) => 1,
                    (1, 1) => 2,
                    (1, 2) => 3,
                    (3, 1) => 4,
                    _ => s,
                });
                Ok(ram)
            },
            |r, _| {
                assert_eq!(r, [1, 1]);
                Ok(true)
            },
        )
        .unwrap();
        assert_eq!(g.stop, "candidate");
        assert_eq!(g.nodes[3].edges, [3, 4]);
        assert!(g.nodes[4].edges.is_empty());
    }

    #[test]
    fn only_confirmed_self_loops_can_pause_and_never_export() {
        let sample = |keys: &[u8]| {
            let mut ram = vec![0; RAM_BYTES];
            ram[7] = keys
                .iter()
                .copied()
                .find(|&k| k == 1 || k == 2)
                .unwrap_or(0);
            Ok(ram)
        };
        let limited = until_candidate(&[], None, 71, sample, |_, _| panic!()).unwrap();
        assert_eq!(limited.stop, "budget");
        let mut calls = vec![];
        let graph = until_candidate(&[], None, 107, sample, |route, trial| {
            calls.push((route[0], trial));
            Ok(route == [1])
        })
        .unwrap();
        assert_eq!(calls, [(2, 72), (1, 107)]);
        assert_eq!(graph.stop, "candidate");
        assert!(graph.sinks().is_empty() && graph.phrases().is_empty());
        assert_eq!(graph.rollback(0), None);
        let full = until_candidate(&[], None, 107, sample, |_, _| Ok(false)).unwrap();
        assert_eq!(full.stop, "complete");
        assert_eq!(full.sinks().len(), 2);
        let err = until_candidate(&[], None, 72, sample, |_, _| Err("camera".into()));
        assert_eq!(err.unwrap_err(), "camera");
    }

    #[test]
    fn phrase_order_is_not_a_script() {
        let p = vec![vec![3, 2], vec![8, 8, 0, 16]];
        let base = schedule(&[], false).unwrap();
        assert_eq!(menu(&[8, 8], &p, &base)[0], 0);
        assert_eq!(menu(&[8, 8, 0, 16, 3], &p, &base)[0], 2);
        assert_eq!(menu(&[3, 2, 8], &p, &base)[0], 8);
        assert_eq!(menu(&[1], &p, &base), base);
        assert!(!valid_phrases(&[vec![3], vec![1]]));
        assert!(!valid_phrases(&[vec![48]]));
        assert!(!valid_phrases(&[vec![7]]));
        assert!(!valid_phrases(&[vec![0; 2]]));
        assert!(explore(&[], false, 37, |_| Ok(vec![])).is_err());
    }

    #[test]
    fn incomplete_and_ambiguous_maps_never_export_a_route_hint() {
        let sample = |keys: &[u8]| {
            let mut r = vec![0; RAM_BYTES];
            r[4] = keys.len() as u8;
            r[5] = *keys.last().unwrap();
            r[8] = keys
                .iter()
                .copied()
                .find(|&k| k == 3 || k == 5)
                .unwrap_or(0);
            Ok(r)
        };
        let partial = explore(&[], false, 37, sample).unwrap();
        assert_eq!(partial.stop, "budget");
        assert!(partial.sinks().is_empty() && partial.phrases().is_empty());
        let full = explore(&[], false, MAX_TRIALS, sample).unwrap();
        assert_eq!(full.excluded, [4, 5]);
        assert_eq!(full.sinks().len(), 2);
        assert_eq!(full.trials, 107);
        assert!(full.phrases().is_empty());
        let single = explore(&[], true, MAX_TRIALS, sample).unwrap();
        assert_eq!(single.nodes.len(), 1);
        assert!(single.sinks().is_empty());
    }
}
