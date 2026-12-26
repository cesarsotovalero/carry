//! Asks a model behind an interface like that of OpenAI: llama.cpp, Ollama, LM Studio, vLLM.

use anyhow::{Context, Result};
use carry::contract::Form;
use clap::Args;
use serde_json::{Map, Value, json};
use std::{fs, path::PathBuf, time::Duration};

#[derive(Args)]
pub struct Model {
    /// The address of the model server. The passages of the contract go there, and nowhere else
    #[arg(long, env = "CARRY_MODEL_URL", default_value = "http://localhost:11434/v1")]
    model_url: String,
    /// The model that reads
    #[arg(long, env = "CARRY_MODEL", default_value = "gemma4:e4b-it-qat")]
    model: String,
    /// A key, if the server needs one
    #[arg(long, env = "CARRY_MODEL_KEY", hide_env_values = true)]
    model_key: Option<String>,
    /// A file for the replies of the model. A question that is already in it is not asked again
    #[arg(long)]
    replies: Option<PathBuf>,
}

impl Model {
    pub fn ask(&self, form: &Form) -> Result<String> {
        let mut known: Map<String, Value> = match &self.replies {
            Some(path) if path.exists() => serde_json::from_str(&fs::read_to_string(path)?)
                .with_context(|| format!("can't read {}", path.display()))?,
            _ => Map::new(),
        };
        let key = form.key();
        if let Some(reply) = known.get(&key).and_then(Value::as_str) {
            return Ok(reply.into());
        }
        let reply = self.request(form)?;
        if let Some(path) = &self.replies {
            known.insert(key, reply.clone().into());
            fs::write(path, serde_json::to_string_pretty(&known)? + "\n")
                .with_context(|| format!("can't write {}", path.display()))?;
        }
        Ok(reply)
    }

    fn request(&self, form: &Form) -> Result<String> {
        let url = format!("{}/chat/completions", self.model_url.trim_end_matches('/'));
        // A small model on a slow computer needs minutes for one form.
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(1200))).build();
        let mut request = ureq::Agent::new_with_config(config).post(&url);
        if let Some(key) = &self.model_key {
            request = request.header("authorization", format!("Bearer {key}"));
        }
        let mut answer = request
            .send_json(json!({
                "model": self.model,
                "messages": [{"role": "system", "content": form.system}, {"role": "user", "content": form.user}],
                "temperature": 0,
                // A model that goes on for longer than this repeats itself.
                "max_tokens": 2000,
            }))
            .with_context(|| format!("no answer from the model {} at {}", self.model, self.model_url))?;
        let answer: Value =
            answer.body_mut().read_json().context("the model server didn't answer in JSON")?;
        let text = answer["choices"][0]["message"]["content"].as_str();
        Ok(text.context("the model gave no answer")?.into())
    }
}
