//! Refine a single incoming edge when two histories share stable RAM but
//! respond differently. Only an independently tested absorbing alias is
//! supported. Ambiguous observations never identify a state by RAM alone.
use super::pivot::{self, edge, roles, substitutions, Evidence, Intervention};
use super::{Graph, Node, MAX_STATES, RAM_BYTES};

#[derive(Debug)]
pub struct Split {
    pub parent: usize,
    pub key: u8,
    /// One-based position that leaves the fork on the failed replay.
    pub trigger: usize,
    pub original: usize,
    pub witness: u8,
    pub added: Option<usize>,
}

#[derive(Debug)]
pub struct Audit {
    pub start: usize,
    pub frames: usize,
    pub split: Option<Split>,
    /// Input and observed RAM class, always in the original numbering.
    pub diagnostics: Vec<(Vec<u8>, Option<usize>)>,
    /// Prediction in the refined graph vs. observed original RAM class.
    pub replay: Vec<Intervention>,
}

fn follow(graph: &Graph, keys: &[u8]) -> usize {
    keys.iter().fold(0, |i, &k| edge(graph, i, k))
}

// Remove all evidence from the suspect button at the fork. The same
// candidate must still be the only one consistent with the other steps.
fn supported(rows: &[String], split: usize, masked: u8) -> bool {
    let reference = &rows[usize::from(split == 0)];
    reference.contains('+')
        && reference.contains('x')
        && rows.iter().enumerate().all(|(i, row)| {
            (0..8).any(|shift| {
                row.bytes().enumerate().all(|(j, v)| {
                    (i == split && masked & (1 << j) != 0)
                        || v == reference.as_bytes()[(j + shift) % 8]
                })
            })
        })
}

fn probe(
    graph: &mut Graph,
    keys: &[u8],
    observe: &mut impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
) -> Result<Option<usize>, String> {
    let mut sample = observe(keys)?;
    if sample.len() != RAM_BYTES {
        return Err("invalid Prism sample".into());
    }
    graph.trials += 1;
    graph.frames += keys.len();
    for &i in &graph.excluded {
        sample[i] = 0;
    }
    // A split node always follows its original. The first matching index
    // denotes an observation class, not a choice between aliased states.
    Ok(graph.nodes.iter().position(|n| n.ram == sample))
}

fn repair(
    graph: &mut Graph,
    e: &mut Evidence,
    audit: &mut Audit,
    limit: usize,
    mut observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    mut check: impl FnMut(&[u8], usize) -> Result<bool, String>,
) -> Result<&'static str, String> {
    if graph.nodes.len() == MAX_STATES {
        return Ok("states");
    }
    let split = e.fork.ok_or("missing Pivot fork")? - 1;
    // The second pass starts at the first unexplained replay. Never
    // replace an observation already contradicted by the same input.
    let previous = e.prism.as_ref();
    let prior_tests = previous.map_or(&e.tests, |a| &a.replay);
    let failure = prior_tests.last().ok_or("missing substitution")?;
    if previous.is_some() && prior_tests.len() <= e.tests.len() {
        return Ok("residual");
    }
    let failed = &failure.keys;
    let parent = follow(graph, &failed[..split]);
    // Some substitutions are self-loops. A later key in the retained
    // suffix can be the first actual departure from the fork. Test that
    // edge both with and without the intervening self-loops.
    let Some(exit) = (split..failed.len()).find(|&i| edge(graph, parent, failed[i]) != parent)
    else {
        return Ok("unlocalized");
    };
    let key = failed[exit];
    let masked = previous.and_then(|a| a.split.as_ref()).map_or(0, |s| s.key);
    if key == 0 || key & masked != 0 {
        return Ok("unlocalized");
    }
    let bit = key.trailing_zeros() as usize;
    let mut prefix = failed[..split].to_vec();
    prefix.push(key);
    let original = edge(graph, parent, key);
    let node = &graph.nodes[original];
    // Redirecting a discovery edge would invalidate canonical paths.
    if node.route == prefix || node.edges[0] != original {
        return Ok("unlocalized");
    }
    let Some(slot) = node.edges.iter().position(|&id| id != original) else {
        return Ok("unlocalized");
    };
    let witness = node.keys[slot];
    let destination = node.edges[slot];
    let mut canonical = node.route.clone();
    canonical.extend([0, witness]);
    let menu = node.keys.clone();
    let branch = audit.split.insert(Split {
        parent,
        key,
        trigger: exit + 1,
        original,
        witness,
        added: None,
    });
    // Confirm the fork observation, then prove the original can leave
    // after a neutral frame. Challenge the alternative with every action,
    // both immediately and followed by the same distinguishing input.
    let mut controls = vec![
        (prefix.clone(), original, "unstable"),
        (canonical, destination, "unstable"),
    ];
    if exit != split {
        let mut history = failed[..=exit].to_vec();
        controls.push((history.clone(), original, "unstable"));
        history.push(witness);
        controls.push((history, original, "unstable"));
    }
    for delayed in [false, true] {
        for &k in &menu {
            let mut route = prefix.clone();
            route.push(k);
            if delayed {
                route.push(witness);
            }
            controls.push((route, original, if delayed { "delayed" } else { "moving" }));
        }
    }
    for (keys, want, reason) in controls {
        if graph.trials == limit {
            return Ok("budget");
        }
        let observed = probe(graph, &keys, &mut observe)?;
        audit.diagnostics.push((keys, observed));
        if observed != Some(want) {
            return Ok(reason);
        }
    }
    // A stationary split must explain the *recorded* failure as well as
    // fresh replays. Never erase a transient contradiction by retrying.
    if failure.observed != Some(original) {
        return Ok("unexplained");
    }
    let added = graph.nodes.len();
    graph.nodes.push(Node {
        route: prefix.clone(),
        first: graph.trials,
        ram: graph.nodes[original].ram.clone(),
        edges: vec![added; menu.len()],
        keys: menu,
    });
    graph.nodes[parent].edges[bit + 1] = added;
    branch.added = Some(added);
    // The newly discovered sink must undergo the original visual gate.
    if check(&prefix, graph.trials)? {
        e.hits.push(added);
        return Ok("many");
    }
    let profiles: Vec<_> = e
        .hits
        .iter()
        .map(|&i| roles(graph, &graph.nodes[i].route))
        .collect();
    let remaining: Vec<_> = e
        .hits
        .iter()
        .zip(&profiles)
        .filter_map(|(&id, rows)| supported(rows, split, masked | key).then_some(id))
        .collect();
    if remaining.len() != 1 || Some(remaining[0]) != e.proposal {
        return Ok("uncertain");
    }

    // Re-run the *entire* plan, including the original contradiction.
    // The new state's address is inferred from the route, while the raw
    // observation is expected to remain identical to the original's.
    let plan = substitutions(
        &graph.nodes[e.hits[0]].route,
        &graph.nodes[e.hits[1]].route,
        split,
    );
    for keys in plan {
        if graph.trials == limit {
            return Ok("budget");
        }
        let expected = follow(graph, &keys);
        let observed = probe(graph, &keys, &mut observe)?;
        // Both redirected edges can now point to distinct logical
        // nodes with the same underlying observation.
        let class = graph
            .nodes
            .iter()
            .position(|n| n.ram == graph.nodes[expected].ram)
            .unwrap();
        audit.replay.push(Intervention {
            keys,
            expected,
            observed,
        });
        let prior = prior_tests.get(audit.replay.len() - 1);
        if observed != Some(class) || prior.is_some_and(|t| t.observed != observed) {
            return Ok("residual");
        }
    }
    for (&target, profile) in e.hits.iter().zip(&profiles) {
        let route = &graph.nodes[target].route;
        for t in &audit.replay {
            let bit = t.keys[split].trailing_zeros() as usize;
            if t.keys[split + 1..route.len()] == route[split + 1..]
                && (profile[split].as_bytes()[bit] == b'+') != (t.expected == target)
            {
                return Ok("rejoined");
            }
        }
    }
    e.selected = e.proposal;
    Ok("repaired")
}

/// Keep Pivot's observation stream as a prefix. Only an actual failed
/// prediction triggers additional probes, all under the original limit.
pub fn search(
    limit: usize,
    mut observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    mut check: impl FnMut(&[u8], usize) -> Result<bool, String>,
) -> Result<(Graph, Evidence), String> {
    let (mut graph, mut e) = pivot::search(limit, &mut observe, &mut check)?;
    let mut audit = Audit {
        start: graph.trials,
        frames: graph.frames,
        split: None,
        diagnostics: vec![],
        replay: vec![],
    };
    if e.reason == "diverged" {
        e.reason = repair(&mut graph, &mut e, &mut audit, limit, observe, check)?;
        graph.stop = match e.reason {
            "budget" | "states" => e.reason,
            "repaired" => "candidate",
            _ => "ambiguous",
        };
    }
    e.prism = Some(audit);
    Ok((graph, e))
}

/// Run Prism unchanged, then permit one more independently verified
/// entrance if a later substitution still contradicts the first split.
pub fn cascade(
    limit: usize,
    mut observe: impl FnMut(&[u8]) -> Result<Vec<u8>, String>,
    mut check: impl FnMut(&[u8], usize) -> Result<bool, String>,
) -> Result<(Graph, Evidence), String> {
    let (mut graph, mut e) = search(limit, &mut observe, &mut check)?;
    let mut audit = Audit {
        start: graph.trials,
        frames: graph.frames,
        split: None,
        diagnostics: vec![],
        replay: vec![],
    };
    if e.reason == "residual" {
        e.reason = repair(&mut graph, &mut e, &mut audit, limit, observe, check)?;
        graph.stop = match e.reason {
            "budget" | "states" => e.reason,
            "repaired" => "candidate",
            _ => "ambiguous",
        };
    }
    e.cascade = Some(audit);
    Ok((graph, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weave::MAX_TRIALS;

    // States 5 and 8 have identical RAM. Only 5 responds to B.
    fn sample(keys: &[u8]) -> Result<Vec<u8>, String> {
        let state = keys.iter().fold(0, |s, &key| match (s, key) {
            (0..=2, 1) => s + 1,
            (0..=1 | 3, 2 | 4) => 4,
            (2, 2) => 5,
            (2, 4) => 8,
            (3, 1) => 6,
            (5, 2) => 7,
            _ => s,
        });
        let mut bytes = vec![0; RAM_BYTES];
        bytes[13] = if state == 8 { 5 } else { state };
        bytes[9] = keys.len() as u8;
        bytes[24] = *keys.last().unwrap();
        Ok(bytes)
    }
    fn accept(route: &[u8], _: usize) -> Result<bool, String> {
        Ok(route.len() == 4)
    }

    #[test]
    fn redirects_only_the_noncanonical_edge_and_replays_both_suffixes() {
        let (old, prev) = pivot::search(MAX_TRIALS, sample, accept).unwrap();
        assert_eq!(prev.reason, "diverged");
        let (g, e) = search(MAX_TRIALS, sample, accept).unwrap();
        let audit = e.prism.as_ref().unwrap();
        let split = audit.split.as_ref().unwrap();
        let new = split.added.unwrap();
        assert_eq!(audit.start, old.trials);
        assert_eq!(audit.diagnostics.len(), 20);
        assert_eq!(audit.replay.len(), 16);
        assert_eq!(g.trials, old.trials + 36);
        assert_eq!(new, old.nodes.len());
        assert_eq!(split.witness, 2);
        assert_eq!(split.key, 4);
        assert_eq!(g.nodes[new].ram, g.nodes[split.original].ram);
        assert_eq!(follow(&g, &[1, 1, 4, 2]), new);
        assert_eq!(follow(&g, &[1, 1, 2, 2]), follow(&old, &[1, 1, 2, 2]));
        assert_eq!(g.nodes[e.selected.unwrap()].route, [1, 1, 1, 1]);
        assert_eq!(e.status(), "resolved");
        assert_eq!(g.stop, "candidate");
        assert_eq!(g.frontier().open, 0);
        let failed = prev.tests.last().unwrap();
        let t = &audit.replay[prev.tests.len() - 1];
        assert_eq!(t.keys, failed.keys);
        assert_eq!(t.observed, failed.observed);
        assert_eq!(t.expected, new);
    }

    #[test]
    fn all_cuts_preserve_the_stream_and_never_leak_a_proposal() {
        let run = |limit| {
            let mut stream = vec![];
            let (graph, e) = search(
                limit,
                |keys| {
                    stream.push(keys.to_vec());
                    sample(keys)
                },
                accept,
            )
            .unwrap();
            assert_eq!(stream.len(), graph.trials);
            assert_eq!(stream.iter().map(Vec::len).sum::<usize>(), graph.frames);
            (graph, e, stream)
        };
        let (g, e, full) = run(MAX_TRIALS);
        for cap in 11..g.trials {
            let (cut, ev, stream) = run(cap);
            assert_eq!(stream, full[..cap]);
            assert_eq!(cut.stop, "budget");
            assert!(ev.selected.is_none());
            assert_eq!(ev.status(), "incomplete");
        }
        assert_eq!(run(g.trials).1.selected, e.selected);
    }

    #[test]
    fn an_extra_hit_or_a_bad_observation_cannot_authorize_a_split_submission() {
        let (g, e) = search(
            MAX_TRIALS,
            sample,
            |r, _| Ok(r.len() == 4 || r == [1, 1, 4]),
        )
        .unwrap();
        assert_eq!((g.stop, e.reason, e.hits.len()), ("ambiguous", "many", 3));
        assert!(e.selected.is_none());
        let (base, _) = pivot::search(MAX_TRIALS, sample, accept).unwrap();
        for (offset, reason) in [
            (1, "unstable"),
            (4, "moving"),
            (14, "delayed"),
            (23, "residual"),
        ] {
            let mut n = 0;
            let (g, e) = search(
                MAX_TRIALS,
                |r| {
                    n += 1;
                    let mut ram = sample(r)?;
                    if n == base.trials + offset {
                        ram[13] = 90;
                    }
                    Ok(ram)
                },
                accept,
            )
            .unwrap();
            assert_eq!((g.stop, e.reason), ("ambiguous", reason));
            assert!(e.selected.is_none());
        }
        let mut n = 0;
        let err = search(
            MAX_TRIALS,
            |r| {
                n += 1;
                if n == base.trials + 1 {
                    Ok(vec![1])
                } else {
                    sample(r)
                }
            },
            accept,
        )
        .unwrap_err();
        assert_eq!(err, "invalid Prism sample");
    }

    #[test]
    fn one_transient_mismatch_cannot_be_erased_by_later_successes() {
        let (base, _) = pivot::search(MAX_TRIALS, sample, accept).unwrap();
        let mut n = 0;
        let (g, e) = search(
            MAX_TRIALS,
            |r| {
                n += 1;
                let mut ram = sample(r)?;
                if n == base.trials {
                    ram[13] = 99;
                }
                Ok(ram)
            },
            accept,
        )
        .unwrap();
        assert_eq!(e.reason, "unexplained");
        assert_eq!(g.nodes.len(), base.nodes.len());
        assert!(e.selected.is_none());
    }

    #[test]
    fn untouched_when_pivot_already_has_a_decision() {
        let gate = |r: &[u8], _: usize| Ok(r == [1, 1, 1, 1]);
        let (old, prev) = pivot::search(MAX_TRIALS, sample, gate).unwrap();
        let (g, e) = search(MAX_TRIALS, sample, gate).unwrap();
        assert_eq!(
            (g.stop, g.frames, g.trials),
            (old.stop, old.frames, old.trials)
        );
        assert_eq!(e.selected, prev.selected);
        assert!(e.prism.unwrap().split.is_none());
    }

    fn twin(keys: &[u8]) -> Result<Vec<u8>, String> {
        // A third sibling of B and Select shares their observed destination.
        let normalized: Vec<_> = keys.iter().map(|&k| if k == 8 { 4 } else { k }).collect();
        let mut bytes = sample(&normalized)?;
        bytes[24] = *keys.last().unwrap();
        Ok(bytes)
    }

    #[test]
    fn cascade_retests_both_entrances_under_one_budget() {
        let (old, first) = search(MAX_TRIALS, twin, accept).unwrap();
        assert_eq!(first.reason, "residual");
        let (g, e) = cascade(MAX_TRIALS, twin, accept).unwrap();
        assert_eq!(e.reason, "repaired");
        assert_eq!(g.trials, old.trials + 36);
        assert_eq!(g.nodes.len(), old.nodes.len() + 1);
        let a = follow(&g, &[1, 1, 4]);
        let b = follow(&g, &[1, 1, 8]);
        assert_ne!(a, b);
        assert_eq!(g.nodes[a].ram, g.nodes[b].ram);
        for cap in old.trials..g.trials {
            let (cut, report) = cascade(cap, twin, accept).unwrap();
            assert_eq!(cut.trials, cap);
            assert_eq!(report.reason, "budget");
            assert!(report.selected.is_none());
        }
    }

    #[test]
    fn second_split_cannot_hide_a_new_hit_or_a_late_conflict() {
        let (_, many) =
            cascade(MAX_TRIALS, twin, |r, _| Ok(r.len() == 4 || r == [1, 1, 8])).unwrap();
        assert_eq!(many.reason, "many");
        assert!(many.selected.is_none());
        let (g, _) = cascade(MAX_TRIALS, twin, accept).unwrap();
        let mut n = 0;
        let (_, bad) = cascade(
            MAX_TRIALS,
            |r| {
                n += 1;
                let mut observation = twin(r)?;
                if n == g.trials {
                    observation[13] = 99;
                }
                Ok(observation)
            },
            accept,
        )
        .unwrap();
        assert_eq!(bad.reason, "residual");
        assert!(bad.selected.is_none());
    }
}
