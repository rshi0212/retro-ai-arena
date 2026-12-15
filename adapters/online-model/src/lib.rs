//! Explicit cloud mode. The key is read at startup and never enters observations.

pub fn ollama(model: &str, budget: u32) -> Result<arena_ollama::Chat, String> {
    let key = std::env::var("OLLAMA_API_KEY").map_err(|_| "set OLLAMA_API_KEY for cloud mode")?;
    arena_ollama::Chat::cloud(model, key, budget)
}
