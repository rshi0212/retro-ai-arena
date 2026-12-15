use arena_benchmark::Group;
use arena_competition::pacing::Pace;
use std::collections::BTreeSet;
use std::path::PathBuf;

const USAGE: &str = "arena-league HOST [--challenge 0..255] [--rounds 1..8] [--fps 1..60] [--baselines] [--local MODEL]... [--cloud MODEL]... [--ollama-port PORT] [--vision] [--out NEW_DIR] | arena-league HOST --challenge ID --verify FILE";

pub struct Options {
    pub host: PathBuf,
    pub id: u8,
    pub rounds: u8,
    pub pace: Pace,
    pub vision: bool,
    pub port: u16,
    pub players: Vec<(Group, String)>,
    pub out: Option<PathBuf>,
}

pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let host = args.next().filter(|s| !s.starts_with("--")).ok_or(USAGE)?;
    let mut o = Options {
        host: host.into(),
        id: 37,
        rounds: 1,
        pace: Pace::Step,
        vision: false,
        port: 11434,
        players: vec![],
        out: None,
    };
    let mut seen = BTreeSet::new();
    while let Some(flag) = args.next() {
        if !matches!(flag.as_str(), "--local" | "--cloud") && !seen.insert(flag.clone()) {
            return Err(USAGE.into());
        }
        let mut value = || args.next().filter(|s| !s.starts_with("--")).ok_or(USAGE);
        match flag.as_str() {
            "--rounds" => o.rounds = value()?.parse().map_err(|_| USAGE)?,
            "--challenge" => o.id = value()?.parse().map_err(|_| USAGE)?,
            "--fps" => o.pace = Pace::realtime(value()?.parse().map_err(|_| USAGE)?)?,
            "--vision" => o.vision = true,
            "--baselines" => {}
            "--ollama-port" => o.port = value()?.parse().map_err(|_| USAGE)?,
            "--out" => o.out = Some(value()?.into()),
            "--local" | "--cloud" => {
                let name = value()?;
                if name.trim().is_empty() || name.len() > 160 || name.chars().any(char::is_control)
                {
                    return Err("invalid model name".into());
                }
                let group = if flag == "--local" {
                    Group::Local
                } else {
                    Group::Cloud
                };
                let entry = (group, name);
                if o.players.contains(&entry) || o.players.len() >= 16 {
                    return Err("duplicate or too many models".into());
                }
                o.players.push(entry);
            }
            _ => return Err(USAGE.into()),
        }
    }
    if o.port == 0
        || !(1..=8).contains(&o.rounds)
        || (o.vision && o.players.is_empty())
        || (seen.contains("--ollama-port") && !o.players.iter().any(|(g, _)| *g == Group::Local))
    {
        return Err(USAGE.into());
    }
    if o.players.is_empty() && !seen.contains("--rounds") {
        o.rounds = 3;
    }
    if o.players.is_empty() || seen.contains("--baselines") {
        for name in ["learner", "probe", "idle"] {
            o.players.push((Group::Baseline, name.into()));
        }
    }
    Ok(o)
}

#[test]
fn defaults_never_use_a_service_and_model_calls_need_explicit_rounds() {
    let options = |s: &str| parse(s.split_whitespace().map(str::to_owned));
    assert_eq!(options("host").unwrap().rounds, 3);
    assert_eq!(options("host --local one --cloud one").unwrap().rounds, 1);
    for bad in [
        "host --vision",
        "host --local a --local a",
        "host --rounds 9",
        "host --fps 0",
        "host --challenge 256",
        "host --cloud a --ollama-port 80",
    ] {
        assert!(options(bad).is_err());
    }
}
