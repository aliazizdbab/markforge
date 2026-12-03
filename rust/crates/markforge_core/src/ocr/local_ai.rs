use crate::types::{LocalAiConfig, LocalAiDetectionResult, LocalAiProviderKind, LocalProviderInfo};
use anyhow::{anyhow, bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::{json, Value};
use std::time::Duration;
use url::Url;

pub fn validate_local_endpoint(endpoint: &str) -> Result<Url> {
    let parsed = Url::parse(endpoint.trim()).context("Invalid local AI endpoint URL")?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        bail!("Only http/https schemes allowed for local AI endpoint");
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow!("Endpoint URL missing host"))?
        .to_ascii_lowercase();
    let host_clean = host.trim_start_matches('[').trim_end_matches(']');
    if !matches!(host_clean, "localhost" | "127.0.0.1" | "::1") {
        bail!(
            "Privacy guard: '{}' is not a loopback address. MarkForge only permits localhost / 127.0.0.1 / ::1.",
            host
        );
    }
    Ok(parsed)
}

pub fn is_likely_vision_model(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let hints = [
        "vision",
        "vl",
        "llava",
        "minicpm-v",
        "moondream",
        "pixtral",
        "gemma4",
        "gemma-4",
        "gemma3",
        "gemma-3",
        "qwen2.5vl",
        "qwen2-vl",
        "qwen3-vl",
        "ocr",
        "bakllava",
        "internvl",
    ];
    hints.iter().any(|h| lower.contains(h))
}

pub async fn detect_local_providers() -> LocalAiDetectionResult {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(900))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    let (ollama, lmstudio, llama_cpp) = tokio::join!(
        probe_ollama(&client, "http://127.0.0.1:11434"),
        probe_openai_compat(&client, "LM Studio", "http://127.0.0.1:1234"),
        probe_openai_compat(&client, "llama.cpp server", "http://127.0.0.1:8080"),
    );

    let providers = vec![ollama, lmstudio, llama_cpp];
    let mut rec_kind = None;
    let mut rec_endpoint = None;
    let mut rec_vision = None;
    let mut rec_text = None;

    for p in &providers {
        if p.available && !p.models.is_empty() {
            rec_kind = Some(p.kind);
            rec_endpoint = Some(p.endpoint.clone());
            rec_vision = p.vision_models.first().cloned();
            rec_text = p.models.first().cloned();
            break;
        }
    }

    LocalAiDetectionResult {
        providers,
        recommended_provider: rec_kind,
        recommended_endpoint: rec_endpoint,
        recommended_vision_model: rec_vision,
        recommended_text_model: rec_text,
    }
}

async fn probe_ollama(client: &reqwest::Client, endpoint: &str) -> LocalProviderInfo {
    let url = format!("{}/api/tags", endpoint.trim_end_matches('/'));
    let mut models = Vec::new();
    let mut available = false;

    if let Ok(resp) = client.get(&url).send().await {
        if resp.status().is_success() {
            available = true;
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(arr) = v.get("models").and_then(|m| m.as_array()) {
                    for item in arr {
                        if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                            models.push(name.to_string());
                        }
                    }
                }
            }
        }
    }

    let vision_models = models
        .iter()
        .filter(|m| is_likely_vision_model(m))
        .cloned()
        .collect();

    LocalProviderInfo {
        name: "Ollama".to_string(),
        kind: LocalAiProviderKind::Ollama,
        endpoint: endpoint.to_string(),
        available,
        models,
        vision_models,
    }
}

async fn probe_openai_compat(
    client: &reqwest::Client,
    name: &str,
    endpoint: &str,
) -> LocalProviderInfo {
    let url = format!("{}/v1/models", endpoint.trim_end_matches('/'));
    let mut models = Vec::new();
    let mut available = false;

    if let Ok(resp) = client.get(&url).send().await {
        if resp.status().is_success() {
            available = true;
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(arr) = v.get("data").and_then(|m| m.as_array()) {
                    for item in arr {
                        if let Some(id) = item.get("id").and_then(|n| n.as_str()) {
                            models.push(id.to_string());
                        }
                    }
                }
            }
        }
    }

    let vision_models = models
        .iter()
        .filter(|m| is_likely_vision_model(m))
        .cloned()
        .collect();

    LocalProviderInfo {
        name: name.to_string(),
        kind: LocalAiProviderKind::OpenAiCompat,
        endpoint: endpoint.to_string(),
        available,
        models,
        vision_models,
    }
}

async fn resolve_endpoint_and_model(
    cfg: &LocalAiConfig,
    need_vision: bool,
) -> Result<(LocalAiProviderKind, String, String)> {
    let mut endpoint = cfg.endpoint.trim().to_string();
    let mut kind = cfg.provider;
    let mut model = if need_vision {
        cfg.vision_model.clone().unwrap_or_default()
    } else {
        cfg.text_model
            .clone()
            .or_else(|| cfg.vision_model.clone())
            .unwrap_or_default()
    };

    if endpoint.is_empty() || kind == LocalAiProviderKind::Auto || model.trim().is_empty() {
        let detected = detect_local_providers().await;
        if endpoint.is_empty() {
            endpoint = detected
                .recommended_endpoint
                .clone()
                .ok_or_else(|| anyhow!("No local AI server detected on localhost"))?;
        }
        if kind == LocalAiProviderKind::Auto {
            kind = if endpoint.contains("11434") {
                LocalAiProviderKind::Ollama
            } else {
                detected
                    .recommended_provider
                    .unwrap_or(LocalAiProviderKind::OpenAiCompat)
            };
        }
        if model.trim().is_empty() {
            model = if need_vision {
                detected
                    .recommended_vision_model
                    .or(detected.recommended_text_model)
                    .ok_or_else(|| anyhow!("No local model found on {}", endpoint))?
            } else {
                detected
                    .recommended_text_model
                    .ok_or_else(|| anyhow!("No local model found on {}", endpoint))?
            };
        }
    }

    validate_local_endpoint(&endpoint)?;
    Ok((kind, endpoint, model))
}

pub async fn vision_to_markdown(
    image_bytes: &[u8],
    mime: &str,
    cfg: &LocalAiConfig,
) -> Result<String> {
    let (kind, endpoint, model) = resolve_endpoint_and_model(cfg, true).await?;
    let b64 = B64.encode(image_bytes);
    let prompt = "Transcribe all content from this document image into clean, faithful GitHub-Flavored Markdown. Preserve the original language (Arabic, English, or mixed RTL/LTR) accurately without translating. Format headings with #, lists with -, and tables as Markdown tables. Output ONLY the Markdown content with no commentary or outer code fence.";

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .build()?;

    match kind {
        LocalAiProviderKind::Ollama | LocalAiProviderKind::Auto => {
            let url = format!("{}/api/chat", endpoint.trim_end_matches('/'));
            let body = json!({
                "model": model,
                "stream": false,
                "messages": [
                    {
                        "role": "user",
                        "content": prompt,
                        "images": [b64]
                    }
                ]
            });
            let resp = client.post(&url).json(&body).send().await?.error_for_status()?;
            let v: Value = resp.json().await?;
            let text = v
                .pointer("/message/content")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            Ok(strip_markdown_fence(&text))
        }
        LocalAiProviderKind::OpenAiCompat => {
            let url = format!("{}/v1/chat/completions", endpoint.trim_end_matches('/'));
            let data_url = format!("data:{};base64,{}", mime, b64);
            let body = json!({
                "model": model,
                "temperature": 0.1,
                "messages": [
                    {
                        "role": "user",
                        "content": [
                            {"type": "text", "text": prompt},
                            {"type": "image_url", "image_url": {"url": data_url}}
                        ]
                    }
                ]
            });
            let resp = client.post(&url).json(&body).send().await?.error_for_status()?;
            let v: Value = resp.json().await?;
            let text = v
                .pointer("/choices/0/message/content")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            Ok(strip_markdown_fence(&text))
        }
    }
}

pub async fn refine_markdown(raw_ocr: &str, cfg: &LocalAiConfig) -> Result<String> {
    let (kind, endpoint, model) = resolve_endpoint_and_model(cfg, false).await?;
    let prompt = format!(
        "Clean and structure the following OCR text into clean GitHub-Flavored Markdown. Fix broken line wraps and format headings, lists, and tables, while strictly preserving every fact and the original language (Arabic/English) without translating or inventing text. Output ONLY Markdown:\n\n{}",
        raw_ocr
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;

    match kind {
        LocalAiProviderKind::Ollama | LocalAiProviderKind::Auto => {
            let url = format!("{}/api/chat", endpoint.trim_end_matches('/'));
            let body = json!({
                "model": model,
                "stream": false,
                "messages": [{"role": "user", "content": prompt}]
            });
            let resp = client.post(&url).json(&body).send().await?.error_for_status()?;
            let v: Value = resp.json().await?;
            let text = v
                .pointer("/message/content")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            Ok(strip_markdown_fence(&text))
        }
        LocalAiProviderKind::OpenAiCompat => {
            let url = format!("{}/v1/chat/completions", endpoint.trim_end_matches('/'));
            let body = json!({
                "model": model,
                "temperature": 0.1,
                "messages": [{"role": "user", "content": prompt}]
            });
            let resp = client.post(&url).json(&body).send().await?.error_for_status()?;
            let v: Value = resp.json().await?;
            let text = v
                .pointer("/choices/0/message/content")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            Ok(strip_markdown_fence(&text))
        }
    }
}

fn strip_markdown_fence(s: &str) -> String {
    let trimmed = s.trim();
    if let Some(rest) = trimmed.strip_prefix("```markdown") {
        if let Some(inner) = rest.strip_suffix("```") {
            return inner.trim().to_string();
        }
    }
    if let Some(rest) = trimmed.strip_prefix("```md") {
        if let Some(inner) = rest.strip_suffix("```") {
            return inner.trim().to_string();
        }
    }
    trimmed.to_string()
}
