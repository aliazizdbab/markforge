use crate::types::{AppRuntimeConfig, McpConfig};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

static RUNTIME_CONFIG: RwLock<Option<AppRuntimeConfig>> = RwLock::new(None);

pub fn set_runtime_config(cfg: AppRuntimeConfig) {
    if let Ok(mut guard) = RUNTIME_CONFIG.write() {
        *guard = Some(cfg);
    }
}

pub fn get_runtime_config() -> AppRuntimeConfig {
    if let Ok(guard) = RUNTIME_CONFIG.read() {
        if let Some(cfg) = guard.as_ref() {
            return cfg.clone();
        }
    }
    let data_dir = default_data_dir();
    let models_dir = data_dir.join("models").join("tessdata");
    AppRuntimeConfig {
        data_dir: data_dir.to_string_lossy().to_string(),
        models_dir: models_dir.to_string_lossy().to_string(),
        native_bridge_url: None,
        native_bridge_secret: None,
    }
}

pub fn default_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("MarkForge");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".markforge");
    }
    std::env::temp_dir().join("MarkForge")
}

pub fn default_models_dir() -> PathBuf {
    let rt = get_runtime_config();
    if !rt.models_dir.trim().is_empty() {
        return PathBuf::from(rt.models_dir);
    }
    default_data_dir().join("models").join("tessdata")
}

pub fn shared_mcp_config_path() -> PathBuf {
    let rt = get_runtime_config();
    let base = if !rt.data_dir.trim().is_empty() {
        PathBuf::from(rt.data_dir)
    } else {
        default_data_dir()
    };
    base.join("mcp_config.json")
}

pub fn load_shared_mcp_config() -> McpConfig {
    let path = shared_mcp_config_path();
    if let Ok(content) = std::fs::read_to_string(&path) {
        if let Ok(cfg) = serde_json::from_str::<McpConfig>(&content) {
            return cfg;
        }
    }
    McpConfig::default()
}

pub fn save_shared_mcp_config(cfg: &McpConfig, path_override: Option<&Path>) -> Result<()> {
    let target = path_override
        .map(PathBuf::from)
        .unwrap_or_else(shared_mcp_config_path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).context("create mcp config directory")?;
    }
    let json = serde_json::to_string_pretty(cfg)?;
    std::fs::write(&target, json).context("write mcp config file")?;
    Ok(())
}
