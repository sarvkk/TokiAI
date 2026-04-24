use anyhow::{anyhow, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub provider: String,
    pub model: String,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
}

#[async_trait]
pub trait ModelProvider: Send + Sync {
    async fn send(&self, messages: &[ChatMessage]) -> Result<String>;
    async fn stream(&self, messages: &[ChatMessage]) -> Result<Vec<String>>;
    fn supports_tool_calls(&self) -> bool;
}

pub struct OpenAiProvider {
    pub config: ProviderConfig,
}

pub struct AnthropicProvider {
    pub config: ProviderConfig,
}

pub struct LocalProvider {
    pub config: ProviderConfig,
}

#[async_trait]
impl ModelProvider for OpenAiProvider {
    async fn send(&self, messages: &[ChatMessage]) -> Result<String> {
        let base = self
            .config
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.openai.com".to_string());
        let url = format!("{base}/v1/chat/completions");
        let payload = json!({
            "model": self.config.model,
            "messages": messages,
            "stream": false
        });
        let client = reqwest::Client::new();
        let mut req = client.post(url).json(&payload);
        if let Some(key) = &self.config.api_key {
            req = req.bearer_auth(key);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format_http_error(status.as_u16(), &body));
        }
        let value: serde_json::Value = serde_json::from_str(&body)?;
        Ok(value["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    }

    async fn stream(&self, messages: &[ChatMessage]) -> Result<Vec<String>> {
        let response = self.send(messages).await?;
        Ok(chunk_preserving_whitespace(&response, 24))
    }

    fn supports_tool_calls(&self) -> bool {
        true
    }
}

#[async_trait]
impl ModelProvider for AnthropicProvider {
    async fn send(&self, messages: &[ChatMessage]) -> Result<String> {
        let base = self
            .config
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.anthropic.com".to_string());
        let url = format!("{base}/v1/messages");
        let payload = json!({
            "model": self.config.model,
            "max_tokens": 1024,
            "messages": messages.iter().filter(|m| m.role != "system").collect::<Vec<_>>(),
        });
        let client = reqwest::Client::new();
        let mut req = client
            .post(url)
            .header("anthropic-version", "2023-06-01")
            .json(&payload);
        if let Some(key) = &self.config.api_key {
            req = req.header("x-api-key", key);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format_http_error(status.as_u16(), &body));
        }
        let value: serde_json::Value = serde_json::from_str(&body)?;
        Ok(value["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    }

    async fn stream(&self, messages: &[ChatMessage]) -> Result<Vec<String>> {
        let response = self.send(messages).await?;
        Ok(chunk_preserving_whitespace(&response, 24))
    }

    fn supports_tool_calls(&self) -> bool {
        true
    }
}

#[async_trait]
impl ModelProvider for LocalProvider {
    async fn send(&self, messages: &[ChatMessage]) -> Result<String> {
        let base = self
            .config
            .base_url
            .clone()
            .unwrap_or_else(|| "http://localhost:11434".to_string());
        let url = format!("{base}/v1/chat/completions");
        let payload = json!({
            "model": self.config.model,
            "messages": messages,
            "stream": false
        });
        let client = reqwest::Client::new();
        let resp = client
            .post(url)
            .json(&payload)
            .send()
            .await?;
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format_http_error(status.as_u16(), &body));
        }
        let value: serde_json::Value = serde_json::from_str(&body)?;
        Ok(value["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or_default()
            .to_string())
    }

    async fn stream(&self, messages: &[ChatMessage]) -> Result<Vec<String>> {
        let response = self.send(messages).await?;
        Ok(chunk_preserving_whitespace(&response, 24))
    }

    fn supports_tool_calls(&self) -> bool {
        true
    }
}

pub fn build_provider(config: ProviderConfig) -> Box<dyn ModelProvider> {
    match config.provider.as_str() {
        "anthropic" => Box::new(AnthropicProvider { config }),
        "local" => Box::new(LocalProvider { config }),
        _ => Box::new(OpenAiProvider { config }),
    }
}

fn format_http_error(status: u16, body: &str) -> anyhow::Error {
    if status == 429 {
        return anyhow!(
            "provider rate limit hit (429). Wait a bit and retry, or switch to another model/provider. Response: {}",
            truncate(body, 280)
        );
    }
    anyhow!("provider http error {}: {}", status, truncate(body, 280))
}

fn truncate(input: &str, max: usize) -> String {
    input.chars().take(max).collect::<String>()
}

fn chunk_preserving_whitespace(input: &str, chunk_size: usize) -> Vec<String> {
    if input.is_empty() {
        return vec![];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    let mut count = 0usize;
    for ch in input.chars() {
        current.push(ch);
        count += 1;
        if count >= chunk_size {
            out.push(current);
            current = String::new();
            count = 0;
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}
