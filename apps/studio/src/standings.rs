//! Build a live board from independently verified attempts only. Group by
//! provider and number of recalled episodes. Never rank an unfinished entry.
use arena_benchmark::{Board, Group, Metric};
use arena_results::Verdict;
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub fn update(state: &mut Value) {
    let mut boards = BTreeMap::new();
    for p in state["players"].as_array().unwrap() {
        if p["status"] != "verified" {
            continue;
        }
        let label = p["group"].as_str().unwrap();
        let group = match label {
            "Local" => Group::Local,
            "Cloud" => Group::Cloud,
            _ => Group::Baseline,
        };
        let memory = p["memory"].as_u64().unwrap();
        let board = boards
            .entry((label, memory, group))
            .or_insert_with(Board::default);
        let verdict = match (p["finish"].as_u64(), p["clear_us"].as_u64()) {
            (Some(n), Some(us)) => Verdict::Cleared {
                boundary: n as u32,
                elapsed_us: us,
            },
            _ => Verdict::Unfinished,
        };
        board
            .record(group, p["label"].as_str().unwrap(), 0, verdict)
            .unwrap();
    }
    let mut tables = Vec::new();
    for ((label, memory, g), board) in boards {
        for (key, metric) in [
            ("frames", Metric::Shortest),
            ("time_us", Metric::FirstClear),
        ] {
            let rows: Vec<_> = board
                .standings(g, metric)
                .into_iter()
                .map(|rank| json!({"name":rank.name, "place":rank.place, "value":rank.value}))
                .collect();
            tables.push(json!({"group":label, "memory":memory, "metric":key, "rows":rows}));
        }
    }
    state["tables"] = json!(tables);
}
