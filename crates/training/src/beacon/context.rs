//! Learn from historical, complete maps with a unique Fusion hit. No labels
//! from a judge, ROM identifiers, addresses, route lengths or actions.
use super::{regions::Regions, validate, MAX_EXAMPLES, PIXELS};
use crate::weave::MAX_STATES;
use std::collections::BTreeMap;

// Counts of each distinct template shape before and after the last input.
pub type Scene = (Vec<u16>, Vec<u16>);
// The two columns count unique-hit routes and competing terminal routes.
pub type Counts = [u16; 2];
pub type Rows = Vec<(Scene, Counts)>;

pub fn scene(regions: &Regions, frames: &[&[u8]]) -> Result<Scene, String> {
    let end = validate(frames)?;
    if end == 0 || frames.iter().any(|f| f.iter().any(|&p| p >= 64)) {
        return Err("need a valid preceding Context frame".into());
    }
    Ok((
        regions.census(frames[0], &frames[end - 1..end]),
        regions.census(frames[0], &frames[end..]),
    ))
}

#[derive(Default)]
pub struct Learner {
    examples: usize,
    votes: BTreeMap<Scene, Counts>,
}

impl Learner {
    /// The caller supplies every terminal route with a preceding frame on
    /// one complete map. Skip ambiguous maps as a unit.
    pub fn add(&mut self, sinks: Vec<(Scene, bool)>) -> Result<bool, String> {
        if sinks.len() >= MAX_STATES || self.examples >= MAX_EXAMPLES {
            return Err("too many Context examples".into());
        }
        if sinks.len() < 2 || sinks.iter().filter(|(_, hit)| *hit).count() != 1 {
            return Ok(false);
        }
        for (pair, hit) in sinks {
            self.votes.entry(pair).or_default()[usize::from(!hit)] += 1;
        }
        self.examples += 1;
        Ok(true)
    }

    pub fn finish(self, regions: &Regions) -> Result<Model, String> {
        Model::from_rows(regions, self.examples, self.votes.into_iter().collect())
    }
}

pub struct Model {
    examples: usize,
    rows: Rows,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Decision {
    pub before: Counts,
    pub after: Counts,
    pub pair: Counts,
    pub status: &'static str,
}

impl Decision {
    pub fn accepts(&self) -> bool {
        self.status == "supported"
    }
}

impl Model {
    pub fn from_rows(regions: &Regions, examples: usize, rows: Rows) -> Result<Self, String> {
        let sizes = regions.sizes();
        let valid = |counts: &[u16]| {
            counts.len() == sizes.len()
                && counts
                    .iter()
                    .zip(&sizes)
                    .map(|(&n, &k)| u64::from(n) * k as u64)
                    .sum::<u64>()
                    <= PIXELS as u64
        };
        if !(2..=MAX_EXAMPLES).contains(&examples)
            || rows.len() > examples * (MAX_STATES - 1)
            || rows.windows(2).any(|r| r[0].0 >= r[1].0)
            || rows
                .iter()
                .any(|((a, b), v)| *v == [0, 0] || !valid(a) || !valid(b))
            || rows.iter().map(|r| usize::from(r.1[0])).sum::<usize>() != examples
            || !(examples..=examples * (MAX_STATES - 2))
                .contains(&rows.iter().map(|r| usize::from(r.1[1])).sum::<usize>())
        {
            return Err("invalid Context model or insufficient unambiguous maps".into());
        }
        Ok(Self { examples, rows })
    }

    pub fn examples(&self) -> usize {
        self.examples
    }

    pub fn rows(&self) -> &Rows {
        &self.rows
    }

    /// Do not combine independent marginal counts into a positive. Require
    /// the same pair on at least two maps, with no competing route.
    pub fn predict(&self, query: &Scene) -> Decision {
        let (mut before, mut after, mut pair) = ([0; 2], [0; 2], [0; 2]);
        for ((a, b), votes) in &self.rows {
            for i in 0..2 {
                if a == &query.0 {
                    before[i] += votes[i];
                }
                if b == &query.1 {
                    after[i] += votes[i];
                }
            }
            if a == &query.0 && b == &query.1 {
                pair = *votes;
            }
        }
        let status = match pair {
            [2..=u16::MAX, 0] => "supported",
            [1..=u16::MAX, 1..=u16::MAX] => "conflict",
            [0, 2..=u16::MAX] => "opposed",
            _ => match (before, after) {
                ([0, 2..=u16::MAX], [2..=u16::MAX, 0]) | ([2..=u16::MAX, 0], [0, 2..=u16::MAX]) => {
                    "conflict"
                }
                ([0, 2..=u16::MAX], _) | (_, [0, 2..=u16::MAX]) => "opposed",
                _ => "unknown",
            },
        };
        Decision {
            before,
            after,
            pair,
            status,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beacon::Template;

    fn goal() -> Regions {
        let points = (0..16).map(|i| (i + i / 8, 1 + (i % 2) as u8)).collect();
        Regions::new(&Template::new(2, points).unwrap()).unwrap()
    }

    fn pair(a: u16, b: u16) -> Scene {
        (vec![a], vec![b])
    }

    #[test]
    fn counts_repeated_shapes_across_palette_and_position_changes() {
        let regions = goal();
        let mut frames = vec![vec![0; PIXELS]; 5];
        for (t, f) in frames.iter_mut().enumerate().skip(1) {
            for i in 0..if t == 1 { 2 } else { 3 } {
                f[600 + i * 12..608 + i * 12].copy_from_slice(&[9, 5, 9, 5, 9, 5, 9, 5]);
            }
        }
        let inspect =
            |v: &[Vec<u8>]| scene(&regions, &v.iter().map(Vec::as_slice).collect::<Vec<_>>());
        assert_eq!(inspect(&frames), Ok(pair(2, 3)));
        frames[4][600] = 0;
        assert_eq!(inspect(&frames), Ok(pair(2, 2)));
        frames[0][600] = 64;
        assert!(inspect(&frames).is_err());
        assert!(inspect(&frames[1..4]).is_err());
    }

    #[test]
    fn whole_map_eligibility_and_competing_examples() {
        let mut l = Learner::default();
        for flag in [true, false] {
            assert!(!l.add(vec![(pair(0, 1), flag), (pair(2, 3), flag)]).unwrap());
        }
        assert!(!l.add(vec![(pair(2, 3), true)]).unwrap());
        for _ in 0..2 {
            assert!(l
                .add(vec![
                    (pair(2, 3), true),
                    (pair(0, 1), false),
                    (pair(2, 2), false)
                ])
                .unwrap());
        }
        let model = l.finish(&goal()).unwrap();
        assert_eq!(model.examples(), 2);
        assert_eq!(
            model.predict(&pair(2, 3)),
            Decision {
                before: [2, 2],
                after: [2, 0],
                pair: [2, 0],
                status: "supported"
            }
        );
        assert_eq!(model.predict(&pair(0, 3)).status, "conflict");
        assert_eq!(model.predict(&pair(0, 4)).status, "opposed");
        assert_eq!(model.predict(&pair(3, 3)).status, "unknown");
    }

    #[test]
    fn cannot_invent_unseen_pairs_or_override_a_conflict() {
        let model = Model::from_rows(
            &goal(),
            5,
            vec![
                (pair(1, 1), [0, 4]),
                (pair(2, 3), [2, 1]),
                (pair(3, 4), [2, 0]),
                (pair(4, 4), [1, 0]),
            ],
        )
        .unwrap();
        assert_eq!(model.predict(&pair(2, 3)).status, "conflict");
        assert!(!model.predict(&pair(2, 4)).accepts());
        assert!(!model.predict(&pair(4, 4)).accepts());
        for bad in [
            vec![],
            vec![(pair(1, 2), [2, 0])],
            vec![(pair(1, 2), [2, 2]); 2],
            vec![(pair(1, u16::MAX), [2, 2])],
            vec![((vec![], vec![2]), [2, 2])],
            vec![(pair(1, 2), [2, u16::MAX])],
        ] {
            assert!(Model::from_rows(&goal(), 2, bad).is_err());
        }
    }
}
