//! Resolve a pair of supported sinks by testing substitutions at their
//! first fork. This is a hypothesis about repeated controller wiring, not
//! a scoring rule. No cartridge metadata or referee results enter the test.
use super::{until_single_candidate, Graph, RAM_BYTES};
use crate::beacon::HOLD;

#[derive(Debug)]
pub struct Intervention {
    pub keys: Vec<u8>,
    pub expected: usize,
    pub observed: Option<usize>,
}

#[derive(Debug)]
pub struct Evidence {
    pub hits: Vec<usize>,
    pub selected: Option<usize>,
    pub reason: &'static str,
    /// One-based position of the first divergent input, when comparable.
    pub fork: Option<usize>,
    /// Rows in hit order, one eight-key role string per transition.
    pub profiles: Vec<Vec<String>>,
    /// The relaxed, counts-only baseline and the stricter pre-test choice.
    pub counts: Option<usize>,
    pub proposal: Option<usize>,
    pub map_trials: usize,
    pub map_frames: usize,
    pub planned: usize,
    pub tests: Vec<Intervention>,
    pub prism: Option<super::prism::Audit>,
    pub cascade: Option<super::prism::Audit>,
}

impl Evidence {
    pub fn status(&self) -> &'static str {
        match self.reason {
            "verified-pattern" | "repaired" => "resolved",
            "single" => "unique",
            "budget" | "states" => "incomplete",
            "no-match" => "none",
            _ => "ambiguous",
        }
    }
}

pub(super) fn edge(graph: &Graph, from: usize, key: u8) -> usize {
    // Only called after all nine entries of each menu have been observed.
    graph.nodes[from].edges[if key == 0 {
        0
    } else {
        key.trailing_zeros() as usize + 1
    }]
}

pub(super) fn roles(graph: &Graph, route: &[u8]) -> Vec<String> {
    let mut from = 0;
    route
        .iter()
        .map(|&key| {
            let to = edge(graph, from, key);
            let row = graph.nodes[from].edges[1..]
                .iter()
                .map(|&end| {
                    if end == from {
                        '.'
                    } else if end == to {
                        '+'
                    } else {
                        'x'
                    }
                })
                .collect();
            from = to;
            row
        })
        .collect()
}

// Require two other decisions as witnesses. Counting alone ignores
// button order for the ablation. A rotation preserves the relative roles.
fn consistent(rows: &[String], ordered: bool) -> bool {
    let Some(first) = rows.first() else {
        return false;
    };
    if rows.len() < 3 || !first.contains('+') || !first.contains('x') {
        return false;
    }
    if ordered {
        let ring = first.repeat(2);
        rows.iter().all(|row| ring.contains(row.as_str()))
    } else {
        let counts = |row: &str| (row.matches('+').count(), row.matches('x').count());
        rows.iter().all(|row| counts(row) == counts(first))
    }
}

fn pick(e: &Evidence, ordered: bool) -> Option<usize> {
    let mut matches = e
        .hits
        .iter()
        .zip(&e.profiles)
        .filter(|(_, rows)| consistent(rows, ordered));
    let (&id, _) = matches.next()?;
    matches.next().is_none().then_some(id)
}

pub(super) fn substitutions(left: &[u8], right: &[u8], split: usize) -> Vec<Vec<u8>> {
    let mut plan = vec![];
    for route in [left, right] {
        for bit in 0..8 {
            let mut keys = route.to_vec();
            keys[split] = 1 << bit;
            keys.extend([0; HOLD]);
            if !plan.contains(&keys) {
                plan.push(keys);
            }
        }
    }
    plan
}

fn resolve(
    graph: &mut Graph,
    e: &mut Evidence,
    limit: usize,
    mut observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
) -> Result<&'static str, String> {
    if graph.stop != "complete" {
        return Ok(graph.stop);
    }
    let (a, b) = match e.hits.as_slice() {
        [] => return Ok("no-match"),
        &[id] => {
            e.selected = Some(id);
            return Ok("single");
        }
        &[a, b] => (a, b),
        _ => return Ok("many"),
    };
    let left = &graph.nodes[a].route;
    let right = &graph.nodes[b].route;
    if left.len() != right.len() || left.contains(&0) || right.contains(&0) {
        return Ok("incomparable");
    }
    let split = left
        .iter()
        .zip(right)
        .position(|(a, b)| a != b)
        .ok_or("identical Pivot routes")?;
    e.fork = Some(split + 1);
    e.profiles = vec![roles(graph, left), roles(graph, right)];
    e.counts = pick(e, false);
    e.proposal = pick(e, true);
    let Some(id) = e.proposal else {
        return Ok("no-consensus");
    };

    // Substitute every single key and keep both remaining suffixes. Equal
    // suffixes share the same experiment. Include release frames so a
    // transient RAM match at the fork cannot by itself validate the route.
    let plan = substitutions(left, right, split);
    e.planned = plan.len();
    for keys in plan {
        if graph.trials == limit {
            return Ok("budget");
        }
        let expected = keys.iter().fold(0, |from, &k| edge(graph, from, k));
        let mut sample = observe(&keys)?;
        if sample.len() != RAM_BYTES {
            return Err("invalid Pivot sample".into());
        }
        graph.trials += 1;
        graph.frames += keys.len();
        for &i in &graph.excluded {
            sample[i] = 0;
        }
        let observed = graph.nodes.iter().position(|n| n.ram == sample);
        e.tests.push(Intervention {
            keys,
            expected,
            observed,
        });
        if observed != Some(expected) {
            return Ok("diverged");
        }
    }
    // Both candidate routes must reproduce exactly their proposed set of
    // interchangeable keys. A detour rejoining later invalidates that model.
    for (&target, profile) in e.hits.iter().zip(&e.profiles) {
        let suffix = &graph.nodes[target].route[split + 1..];
        for test in &e.tests {
            if test.keys[split + 1..left.len()] == *suffix {
                let bit = test.keys[split].trailing_zeros() as usize;
                if (profile[split].as_bytes()[bit] == b'+') != (test.observed == Some(target)) {
                    return Ok("rejoined");
                }
            }
        }
    }
    e.selected = Some(id);
    Ok("verified-pattern")
}

/// Close the single-button graph, then challenge a repeated action pattern.
/// The same probe limit and deterministic observation stream cover both phases.
pub fn search(
    limit: usize,
    mut observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    mut check: impl FnMut(&[u8], usize) -> Result<bool, String>,
) -> Result<(Graph, Evidence), String> {
    let mut routes = vec![];
    let mut graph = until_single_candidate(limit, &mut observe, |route, at| {
        if check(route, at)? {
            routes.push(route.to_vec());
        }
        Ok(false)
    })?;
    let hits = routes
        .iter()
        .map(|route| {
            graph
                .nodes
                .iter()
                .position(|n| n.route == *route)
                .ok_or("missing Pivot node")
        })
        .collect::<Result<_, _>>()?;
    let mut e = Evidence {
        hits,
        selected: None,
        reason: "",
        fork: None,
        profiles: vec![],
        counts: None,
        proposal: None,
        map_trials: graph.trials,
        map_frames: graph.frames,
        planned: 0,
        tests: vec![],
        prism: None,
        cascade: None,
    };
    e.reason = resolve(&mut graph, &mut e, limit, observe)?;
    graph.stop = match e.status() {
        "incomplete" => e.reason,
        "none" => "complete",
        "ambiguous" => "ambiguous",
        _ => "candidate",
    };
    Ok((graph, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weave::MAX_TRIALS;

    // A and B lead to different supported sinks after two checkpoints.
    // Earlier forks lead to a third, unsupported sink. Two keys alias B.
    fn sample(route: &[u8], longer: bool) -> Result<Vec<u8>, String> {
        let mut ram = vec![0; RAM_BYTES];
        ram[7] = route.iter().fold(0, |s, &k| match (s, k) {
            (0..=2, 1) => s + 1,
            (0..=1, 2 | 4) => 4,
            (2, 2 | 4) => 5,
            (3, 1) if longer => 6,
            (3, 2 | 4) if longer => 4,
            (5, 2) if longer => 7,
            _ => s,
        });
        Ok(ram)
    }

    #[test]
    fn compare_rotations_not_just_role_counts() {
        let mut rows = vec!["+xx.....".into(), "x.....+x".into(), ".....+xx".into()];
        assert!(consistent(&rows, true));
        assert!(!consistent(&rows[..2], true));
        rows[1] = "x.....x+".into();
        assert!(consistent(&rows, false));
        assert!(!consistent(&rows, true));
        assert!(!consistent(&vec!["++++++++".into(); 3], true));
    }

    #[test]
    fn each_budget_preserves_the_probe_prefix_and_both_suffixes_are_tested() {
        for longer in [false, true] {
            let run = |limit| {
                let mut stream = vec![];
                let (g, e) = search(
                    limit,
                    |r| {
                        stream.push(r.to_vec());
                        sample(r, longer)
                    },
                    |r, _| Ok(r.len() >= 3),
                )
                .unwrap();
                assert_eq!(g.trials, stream.len());
                assert_eq!(g.frames, stream.iter().map(Vec::len).sum::<usize>());
                (g, e, stream)
            };
            let (g, e, stream) = run(MAX_TRIALS);
            assert_eq!(g.stop, "candidate");
            assert_eq!(e.status(), "resolved");
            assert_eq!(e.fork, Some(3));
            assert_eq!(
                g.nodes[e.selected.unwrap()].route,
                vec![1; 3 + usize::from(longer)]
            );
            assert_eq!(e.tests.len(), if longer { 16 } else { 8 });
            assert_eq!(e.tests.len(), e.planned);
            assert!(e
                .tests
                .iter()
                .all(|t| t.keys.ends_with(&[0, 0]) && Some(t.expected) == t.observed));
            for cap in 11..=g.trials {
                let (cut, row, history) = run(cap);
                assert_eq!(history, stream[..cap]);
                if cap == g.trials {
                    assert_eq!(row.selected, e.selected);
                } else {
                    assert!(row.selected.is_none());
                    assert_eq!(cut.stop, "budget");
                    assert_eq!(row.status(), "incomplete");
                    assert_eq!(row.tests.len(), cap.saturating_sub(e.map_trials));
                }
            }
        }
    }

    #[test]
    fn substitute_disagreement_vetoes_the_proposal_and_bad_samples_fail() {
        let (g, e) = search(
            MAX_TRIALS,
            |r| {
                let mut ram = sample(r, false)?;
                if r == [1, 1, 4, 0, 0] {
                    ram[7] = 88;
                }
                Ok(ram)
            },
            |r, _| Ok(r.len() == 3),
        )
        .unwrap();
        assert_eq!(g.stop, "ambiguous");
        assert!(e.proposal.is_some() && e.selected.is_none());
        assert_eq!(e.reason, "diverged");
        assert_eq!(e.tests.len(), 3);
        assert_eq!(e.tests[2].observed, None);
        for error in [false, true] {
            let result = search(
                MAX_TRIALS,
                |r| {
                    if r.len() < 5 {
                        sample(r, false)
                    } else if error {
                        Err("lost probe".into())
                    } else {
                        Ok(vec![])
                    }
                },
                |r, _| Ok(r.len() == 3),
            );
            assert_eq!(
                result.unwrap_err(),
                if error {
                    "lost probe"
                } else {
                    "invalid Pivot sample"
                }
            );
        }
    }

    #[test]
    fn incomplete_maps_many_hits_and_different_lengths_cannot_resolve() {
        for (n, reason) in [
            (0, "no-match"),
            (1, "single"),
            (2, "incomparable"),
            (3, "many"),
        ] {
            let mut hits = 0;
            let (_, e) = search(
                MAX_TRIALS,
                |r| sample(r, false),
                |r, _| {
                    let take = match n {
                        2 => r.len() == 1 || r.last() == Some(&1),
                        _ => hits < n,
                    };
                    hits += usize::from(take);
                    Ok(take)
                },
            )
            .unwrap();
            assert_eq!(e.reason, reason);
            assert_eq!(e.selected.is_some(), n == 1);
            assert!(e.tests.is_empty());
        }
        let (g, e) = search(
            MAX_TRIALS,
            |r| {
                let mut ram = vec![0; RAM_BYTES];
                ram[3] = r.iter().fold(0, |s, &k| match (s, k) {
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
        assert_eq!(e.status(), "incomplete");
        assert!(e.selected.is_none());
    }
}
