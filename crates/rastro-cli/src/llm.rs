//! LLM por conta do usuário (BYOK, D-010): Anthropic, OpenRouter ou Ollama. Opt-in por
//! `RASTRO_LLM`; sem a variável, nada sai da máquina.

use serde_json::{Value, json};
use std::time::Duration;

pub struct Llm {
    provedor: String,
    pub modelo: String,
    url: String,
    chave: Option<String>,
}

fn var(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.trim().is_empty())
}

/// Lê o provedor do ambiente. Sem `RASTRO_LLM`: `Ok(None)`.
pub fn config() -> Result<Option<Llm>, String> {
    let Some(provedor) = var("RASTRO_LLM") else {
        return Ok(None);
    };
    let provedor = provedor.to_lowercase();
    let (url, chave) = match provedor.as_str() {
        "anthropic" => (
            "https://api.anthropic.com/v1/messages",
            Some("ANTHROPIC_API_KEY"),
        ),
        "openrouter" => (
            "https://openrouter.ai/api/v1/chat/completions",
            Some("OPENROUTER_API_KEY"),
        ),
        "ollama" => ("http://localhost:11434/v1/chat/completions", None),
        _ => {
            return Err(format!(
                "RASTRO_LLM={provedor} desconhecido: use anthropic, openrouter ou ollama"
            ));
        }
    };
    let modelo = var("RASTRO_LLM_MODEL").ok_or("defina RASTRO_LLM_MODEL com o nome do modelo")?;
    let chave = match chave {
        Some(k) => Some(var(k).ok_or(format!("defina {k} para RASTRO_LLM={provedor}"))?),
        None => None,
    };
    Ok(Some(Llm {
        url: var("RASTRO_LLM_URL").unwrap_or_else(|| url.to_string()),
        provedor,
        modelo,
        chave,
    }))
}

impl Llm {
    /// Envia o prompt e devolve o texto da resposta.
    pub fn gerar(&self, prompt: &str) -> Result<String, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .build()
            .into();
        let anthropic = self.provedor == "anthropic";
        let body = if anthropic {
            json!({"model": self.modelo, "max_tokens": 2048,
                   "messages": [{"role": "user", "content": prompt}]})
        } else {
            json!({"model": self.modelo, "messages": [{"role": "user", "content": prompt}]})
        };
        let mut req = agent.post(&self.url);
        if let Some(k) = &self.chave {
            req = if anthropic {
                req.header("x-api-key", k)
                    .header("anthropic-version", "2023-06-01")
            } else {
                req.header("Authorization", format!("Bearer {k}"))
            };
        }
        let mut resp = req
            .send_json(&body)
            .map_err(|e| format!("{}: {e}", self.url))?;
        let status = resp.status();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("{}: {e}", self.url))?;
        if !status.is_success() {
            let trecho: String = text.chars().take(300).collect();
            return Err(format!("{} respondeu {status}: {trecho}", self.url));
        }
        let v: Value =
            serde_json::from_str(&text).map_err(|e| format!("resposta não é JSON: {e}"))?;
        let out = if anthropic {
            v["content"].as_array().map(|c| {
                c.iter()
                    .filter_map(|b| b["text"].as_str())
                    .collect::<String>()
            })
        } else {
            v["choices"][0]["message"]["content"]
                .as_str()
                .map(String::from)
        };
        out.filter(|t| !t.trim().is_empty())
            .ok_or_else(|| "resposta sem texto".to_string())
    }
}
