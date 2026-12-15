use arena_competition::pacing::Pace;
use std::collections::BTreeSet;
use std::path::PathBuf;

const HELP:&str="arena-studio HOST [--echo] [--learn] [--node PORT MODEL]... [--challenge 0..255] [--jobs 1..8] [--matches 1..8] [--fps 1..60] [--local MODEL]... [--cloud MODEL]... [--ollama-port PORT] [--vision] [--baselines] [--memory DIR] [--port PORT | --export NEW.html] OR arena-studio HOST --inspect-rom FILE [--skip FRAMES]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub group: &'static str,
    pub name: String,
    pub node: Option<u16>,
}
pub struct Options {
    pub host: PathBuf,
    pub id: u8,
    pub echo: bool,
    pub port: u16,
    pub local: u16,
    pub jobs: usize,
    pub matches: usize,
    pub pace: Pace,
    pub vision: bool,
    pub memory: Option<PathBuf>,
    pub export: Option<PathBuf>,
    pub players: Vec<Player>,
}
pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Options, String> {
    let host = args.next().filter(|s| !s.starts_with("--")).ok_or(HELP)?;
    let mut o = Options {
        host: host.into(),
        id: 37,
        echo: false,
        port: 8790,
        local: 11434,
        jobs: 2,
        matches: 1,
        pace: Pace::Step,
        vision: false,
        memory: None,
        export: None,
        players: vec![],
    };
    let mut seen = BTreeSet::new();
    while let Some(flag) = args.next() {
        if !matches!(flag.as_str(), "--local" | "--cloud" | "--node") && !seen.insert(flag.clone())
        {
            return Err(HELP.into());
        }
        let mut arg = || {
            args.next()
                .filter(|s| !s.is_empty() && !s.starts_with("--"))
                .ok_or(HELP)
        };
        match flag.as_str() {
            "--challenge" => o.id = arg()?.parse().map_err(|_| HELP)?,
            "--fps" => o.pace = Pace::realtime(arg()?.parse().map_err(|_| HELP)?)?,
            "--port" => o.port = arg()?.parse().map_err(|_| HELP)?,
            "--ollama-port" => o.local = arg()?.parse().map_err(|_| HELP)?,
            "--vision" => o.vision = true,
            "--jobs" => o.jobs = arg()?.parse().map_err(|_| HELP)?,
            "--matches" => o.matches = arg()?.parse().map_err(|_| HELP)?,
            "--memory" => o.memory = Some(arg()?.into()),
            "--export" => o.export = Some(arg()?.into()),
            "--echo" => o.echo = true,
            "--baselines" | "--learn" => {}
            "--local" | "--cloud" | "--node" => {
                let node = if flag == "--node" {
                    let port = arg()?.parse::<u16>().map_err(|_| HELP)?;
                    if port == 0 {
                        return Err(HELP.into());
                    }
                    Some(port)
                } else {
                    None
                };
                let player = Player {
                    node,
                    group: if flag == "--cloud" { "Cloud" } else { "Local" },
                    name: arg()?,
                };
                if player.name.len() > 160
                    || player.name.trim().is_empty()
                    || player.name.chars().any(char::is_control)
                    || o.players.contains(&player)
                    || o.players.len() >= 8
                {
                    return Err(HELP.into());
                }
                o.players.push(player);
            }
            _ => return Err(HELP.into()),
        }
    }
    if !(1..=8).contains(&o.jobs)
        || !(1..=8).contains(&o.matches)
        || o.local == 0
        || (o.vision && o.players.is_empty())
        || (seen.contains("--ollama-port")
            && !o
                .players
                .iter()
                .any(|p| p.group == "Local" && p.node.is_none()))
        || (o.export.is_some() && (o.matches != 1 || seen.contains("--port")))
    {
        return Err(HELP.into());
    }
    let mut local = BTreeSet::new();
    if o.players
        .iter()
        .any(|p| p.group == "Local" && !local.insert((p.node.unwrap_or(o.local), p.name.clone())))
    {
        return Err(HELP.into());
    }
    if seen.contains("--learn") {
        o.players.push(Player {
            group: "Research",
            name: "impulse".into(),
            node: None,
        });
    }
    if o.players.is_empty() || seen.contains("--baselines") {
        for name in ["tracker", "probe", "idle"] {
            o.players.push(Player {
                group: "Baseline",
                node: None,
                name: name.into(),
            });
        }
    }
    Ok(o)
}

#[test]
fn no_cloud_or_repeated_starts_by_default() {
    let p = |s: &str| parse(s.split_whitespace().map(str::to_owned));
    let o = p("host").unwrap();
    assert_eq!(o.matches, 1);
    assert!(o.players.iter().all(|p| p.group == "Baseline"));
    for bad in [
        "host --node 0 a",
        "host --local a --node 11434 a",
        "host --node 9000 a --local a --ollama-port 9000",
        "host --jobs 0",
        "host --matches 9",
        "host --export x --matches 3",
        "host --local a --local a",
        "host --vision",
        "host --cloud x --ollama-port 7",
    ] {
        assert!(p(bad).is_err());
    }
}
