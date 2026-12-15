//! Connect to a local Ollama daemon. This adapter never reads cloud credentials.

pub fn ollama(model: &str, port: u16, budget: u32) -> Result<arena_ollama::Chat, String> {
    arena_ollama::Chat::local(model, port, budget)
}
