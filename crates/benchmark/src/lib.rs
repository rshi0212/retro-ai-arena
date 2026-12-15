//! Separate first-clear and shortest-route tables, computed from adjudicated
//! attempts only. Each board is owned by one fixed challenge, pace and budget.
use arena_results::Verdict;
use arena_scoring::Best;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Baseline,
    Local,
    Cloud,
}

#[derive(Clone, Copy, Debug)]
pub enum Metric {
    FirstClear,
    Shortest,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Rank<'a> {
    pub name: &'a str,
    pub place: Option<usize>,
    pub value: Option<u64>,
}

#[derive(Default)]
pub struct Board {
    results: BTreeMap<(Group, String), Best>,
}

impl Board {
    pub fn record(
        &mut self,
        group: Group,
        name: &str,
        offset_us: u64,
        verdict: Verdict,
    ) -> Result<(), &'static str> {
        self.results
            .entry((group, name.to_owned()))
            .or_default()
            .record(offset_us, verdict)
    }

    pub fn standings(&self, group: Group, metric: Metric) -> Vec<Rank<'_>> {
        let mut rows: Vec<_> = self
            .results
            .iter()
            .filter(|((g, _), _)| *g == group)
            .map(|((_, name), best)| Rank {
                name: name.as_str(),
                place: None,
                value: match metric {
                    Metric::FirstClear => best.first_clear_us,
                    Metric::Shortest => best.speedrun_frames.map(u64::from),
                },
            })
            .collect();
        rows.sort_by_key(|row| (row.value.is_none(), row.value));
        let mut last = None;
        let mut place = None;
        for (i, row) in rows.iter_mut().enumerate() {
            let Some(v) = row.value else { continue };
            if last != Some(v) {
                place = Some(i + 1);
            }
            row.place = place;
            last = Some(v);
        }
        rows
    }
}

#[test]
fn tied_ranks_skip_places_and_never_mix_cloud_or_unfinished() {
    use Group::*;
    let mut b = Board::default();
    for (g, n, f, us) in [
        (Local, "a", 8, 120),
        (Local, "b", 8, 210),
        (Local, "c", 11, 99),
        (Cloud, "a", 6, 20),
    ] {
        b.record(
            g,
            n,
            0,
            Verdict::Cleared {
                boundary: f,
                elapsed_us: us,
            },
        )
        .unwrap();
    }
    b.record(Local, "d", 0, Verdict::Unfinished).unwrap();
    let rows = b.standings(Local, Metric::Shortest);
    assert_eq!(
        rows.iter().map(|r| r.place).collect::<Vec<_>>(),
        [Some(1), Some(1), Some(3), None]
    );
    assert_eq!(b.standings(Local, Metric::FirstClear)[0].name, "c");
    assert_eq!(b.standings(Cloud, Metric::Shortest)[0].value, Some(6));
}
