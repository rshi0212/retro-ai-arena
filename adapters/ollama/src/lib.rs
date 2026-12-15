//! One bounded chat request per decision. No tools, streaming, retries or
//! automatic switch between local and hosted inference.

use arena_protocol::{legal, Observation, RAM_BYTES};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::time::Duration;

const CLOUD: &str = "https://ollama.com/api/chat";
const SYSTEM: &str = "You play an unfamiliar game. Try to reach the finish quickly. Explore by observing RAM changes. Only controller input is allowed. Return only a JSON object with one unsigned integer field called buttons. Mask bits: A=1 B=2 Select=4 Start=8 Up=16 Down=32 Left=64 Right=128. Add bits to combine; no opposite directions. 0 waits one frame. History rows show boundary, mask that led there, and all nonzero RAM bytes as [offset,value]. Omitted bytes are zero. An optional picture shows the current boundary.";

enum Target {
    Loopback(u16),
    Cloud(String),
}

pub struct Chat {
    target: Target,
    agent: ureq::Agent,
    model: String,
    history: Vec<Value>,
    prior: Vec<Value>,
    previous: u8,
    remaining: u32,
}

impl Chat {
    pub fn local(model: &str, port: u16, budget: u32) -> Result<Self, String> {
        if port == 0 || model.to_ascii_lowercase().contains("cloud") {
            return Err("local mode requires a port and a non-cloud model name".into());
        }
        Self::new(Target::Loopback(port), model, budget)
    }

    pub fn cloud(model: &str, token: String, budget: u32) -> Result<Self, String> {
        if token.is_empty() || !token.bytes().all(|c| c.is_ascii_graphic()) {
            return Err("missing or malformed OLLAMA_API_KEY".into());
        }
        Self::new(Target::Cloud(token), model, budget)
    }

    fn new(target: Target, model: &str, budget: u32) -> Result<Self, String> {
        if model.trim().is_empty() || model.len() > 160 || !(1..=16).contains(&budget) {
            return Err("invalid model name or request budget".into());
        }
        let agent = ureq::Agent::config_builder()
            .proxy(None)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(90)))
            .build()
            .into();
        Ok(Self {
            target,
            agent,
            model: model.into(),
            history: Vec::new(),
            prior: Vec::new(),
            previous: 0,
            remaining: budget,
        })
    }

    /// Prior observation deltas only. No adjudication, ROM id or derived hints.
    pub fn remember(&mut self, episodes: &[Vec<(u8, Vec<[usize; 2]>)>]) -> Result<(), String> {
        if episodes.len() > 7
            || episodes.iter().any(|ep| {
                ep.len() != 16
                    || ep.iter().any(|(mask, changes)| {
                        !legal(*mask)
                            || changes.len() > 32
                            || changes
                                .iter()
                                .any(|[offset, byte]| *offset >= RAM_BYTES || *byte > 255)
                    })
            })
        {
            return Err("invalid diagnostic history".into());
        }
        self.prior = episodes.iter().map(|ep| json!(ep)).collect();
        Ok(())
    }

    fn payload(&self, view: &Observation, png: Option<&[u8]>) -> Value {
        let nonzero: Vec<_> = view
            .ram
            .iter()
            .enumerate()
            .filter(|(_, v)| **v != 0)
            .map(|(i, b)| [i, usize::from(*b)])
            .collect();
        let mut state = json!({
            "remaining":self.remaining,"ram_bytes":RAM_BYTES,
            "history":self.history, "boundary":view.boundary,
            "previous_buttons":self.previous, "ram":nonzero
        });
        if !self.prior.is_empty() {
            state["prior_episodes"] = json!(&self.prior);
        }
        let mut request = json!({
            "model": self.model, "stream": false,
            "messages":[{"role":"system","content":SYSTEM},
                        {"role":"user","content":state.to_string()}]
        });
        if !self.prior.is_empty() {
            request["messages"][0]["content"] = json!(format!("{SYSTEM} prior_episodes contains previous attempts, each a sequence of [applied buttons, list of [changed offset, new value]] from the same game. Use the observations to improve your next attempt."));
        }
        if let Some(bytes) = png {
            request["messages"][1]["images"] = json!([STANDARD.encode(bytes)]);
        }
        request
    }

    fn request(&mut self, view: &Observation, png: Option<&[u8]>) -> Result<u8, String> {
        if self.remaining == 0 {
            return Err("model request budget exhausted".into());
        }
        let payload = self.payload(view, png);
        self.remaining -= 1;
        let request = match &self.target {
            Target::Loopback(port) => self.agent.post(format!("http://127.0.0.1:{port}/api/chat")),
            Target::Cloud(token) => self
                .agent
                .post(CLOUD)
                .header("Authorization", format!("Bearer {token}")),
        };
        let mut response = request
            .header("Content-Type", "application/json")
            .send(payload.to_string().as_bytes())
            .map_err(|err| match err {
                ureq::Error::StatusCode(code) => format!("Ollama HTTP {code}"),
                _ => "Ollama connection failed or timed out".to_owned(),
            })?;
        if !response.status().is_success() {
            return Err("unexpected Ollama redirect or status".into());
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(65536)
            .read_to_vec()
            .map_err(|_| "Ollama response too large or unreadable")?;
        let mask = parse(&bytes)?;
        let nonzero: Vec<_> = view
            .ram
            .iter()
            .enumerate()
            .filter(|(_, v)| **v != 0)
            .map(|(i, b)| [i, usize::from(*b)])
            .collect();
        self.history
            .push(json!([view.boundary, self.previous, nonzero]));
        self.previous = mask;
        Ok(mask)
    }
}

impl arena_model::Policy for Chat {
    fn decide(&mut self, view: &Observation) -> Result<u8, String> {
        self.request(view, None)
    }

    fn decide_applied(
        &mut self,
        view: &Observation,
        png: Option<&[u8]>,
        previous: u8,
    ) -> Result<u8, String> {
        self.previous = previous;
        self.request(view, png)
    }

    fn decide_with_frame(&mut self, view: &Observation, png: Option<&[u8]>) -> Result<u8, String> {
        self.request(view, png)
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Action {
    buttons: u8,
}

fn parse(bytes: &[u8]) -> Result<u8, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| "invalid Ollama response")?;
    if v["done"] != true || !v["error"].is_null() || !v["message"]["tool_calls"].is_null() {
        return Err("incomplete or unsupported Ollama response".into());
    }
    let message = v["message"]["content"]
        .as_str()
        .ok_or("missing model content")?;
    if !message.trim_start().starts_with('{') {
        return Err("action must be an object".into());
    }
    let Action { buttons } =
        serde_json::from_str(message).map_err(|_| "model must return one JSON action")?;
    if !legal(buttons) {
        return Err("invalid button mask".into());
    }
    Ok(buttons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_legal_actions_are_accepted() {
        let reply = |content: &str| {
            parse(
                json!({"done":true,"message":{"content":content}})
                    .to_string()
                    .as_bytes(),
            )
        };
        assert_eq!(reply(r#"{"buttons":129}"#), Ok(129));
        for bad in [
            "128",
            "[128]",
            r#"{"buttons":1,"buttons":128}"#,
            r#"{"buttons":-1}"#,
            r#"{"buttons":256}"#,
            r#"{"buttons":192}"#,
            r#"{"buttons":1,"note":0}"#,
            "up",
        ] {
            assert!(reply(bad).is_err());
        }
        assert!(parse(br#"{"done":false}"#).is_err());
    }

    #[test]
    fn cloud_key_is_separate_from_payload_and_images_are_opt_in() {
        let chat = Chat::cloud("example", "example-secret".into(), 16).unwrap();
        let mut obs = Observation {
            boundary: 1,
            ram: Box::new([0; RAM_BYTES]),
        };
        obs.ram[100] = 23;
        let plain = chat.payload(&obs, None);
        assert!(!plain.to_string().contains("example-secret"));
        assert!(!plain.to_string().contains("images"));
        assert!(plain.to_string().contains("[100,23]"));
        let vision = chat.payload(&obs, Some(b"png"));
        assert_eq!(vision["messages"][1]["images"][0], "cG5n");
        assert!(Chat::cloud("name", "x\ny".into(), 16).is_err());
        assert!(Chat::local("model:cloud", 11434, 16).is_err());
        assert!(Chat::local("model", 11434, 17).is_err());
    }
}
