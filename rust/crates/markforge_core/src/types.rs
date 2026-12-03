use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OutputMode {
    #[default]
    Mirrored,
    SideBySide,
    MergedKnowledgeBase,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LocalAiProviderKind {
    #[default]
    Auto,
    Ollama,
    OpenAiCompat,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalAiConfig {
    pub enabled: bool,
    pub provider: LocalAiProviderKind,
    /// Must strictly be localhost / 127.0.0.1 / ::1
    pub endpoint: String,
    pub vision_model: Option<String>,
    pub text_model: Option<String>,
    pub use_vision_for_images: bool,
    pub use_vision_for_scanned_pdf: bool,
    pub refine_ocr_markdown: bool,
}

impl Default for LocalAiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: LocalAiProviderKind::Auto,
            endpoint: "http://127.0.0.1:11434".to_string(),
            vision_model: None,
            text_model: None,
            use_vision_for_images: true,
            use_vision_for_scanned_pdf: true,
            refine_ocr_markdown: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OcrConfig {
    pub enabled: bool,
    pub languages: Vec<String>,
    pub tessdata_dir: Option<String>,
    pub dpi: u32,
}

impl Default for OcrConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            languages: vec!["ara".to_string(), "eng".to_string()],
            tessdata_dir: None,
            dpi: 200,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ConversionOptions {
    pub output_mode: OutputMode,
    pub output_dir: Option<String>,
    pub include_frontmatter: bool,
    pub extract_images: bool,
    pub skip_unchanged: bool,
    pub force_overwrite: bool,
    pub merged_filename: String,
    pub ocr: OcrConfig,
    pub local_ai: LocalAiConfig,
}

impl Default for ConversionOptions {
    fn default() -> Self {
        Self {
            output_mode: OutputMode::Mirrored,
            output_dir: None,
            include_frontmatter: true,
            extract_images: true,
            skip_unchanged: true,
            force_overwrite: false,
            merged_filename: "knowledge_base.md".to_string(),
            ocr: OcrConfig::default(),
            local_ai: LocalAiConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertSingleRequest {
    pub input_path: String,
    #[serde(default)]
    pub options: ConversionOptions,
    #[serde(default)]
    pub root_input_dir: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertResult {
    pub source_path: String,
    pub output_path: Option<String>,
    pub markdown: String,
    pub format: String,
    pub title: String,
    pub pages: Option<u32>,
    pub sha256: String,
    pub skipped_unchanged: bool,
    pub used_ocr: bool,
    pub used_local_ai: bool,
    pub extracted_assets: Vec<String>,
    pub warnings: Vec<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchJobRequest {
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default = "default_true")]
    pub recursive: bool,
    #[serde(default)]
    pub options: ConversionOptions,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobStatusKind {
    Queued,
    Running,
    Paused,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FileItemState {
    Pending,
    Processing,
    Done,
    Skipped,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTaskStatus {
    pub source_path: String,
    pub output_path: Option<String>,
    pub state: FileItemState,
    pub used_ocr: bool,
    pub used_local_ai: bool,
    pub error: Option<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobState {
    pub job_id: String,
    pub status: JobStatusKind,
    pub total_files: usize,
    pub completed_files: usize,
    pub skipped_files: usize,
    pub failed_files: usize,
    pub current_file: Option<String>,
    pub merged_output_path: Option<String>,
    pub items: Vec<FileTaskStatus>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppRuntimeConfig {
    pub data_dir: String,
    pub models_dir: String,
    pub native_bridge_url: Option<String>,
    pub native_bridge_secret: Option<String>,
}

impl Default for AppRuntimeConfig {
    fn default() -> Self {
        Self {
            data_dir: String::new(),
            models_dir: String::new(),
            native_bridge_url: None,
            native_bridge_secret: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct McpConfig {
    pub host: String,
    pub port: u16,
    pub require_auth: bool,
    pub bearer_token: String,
    pub allowed_directories: Vec<String>,
    pub default_output_dir: Option<String>,
    pub ocr: OcrConfig,
    pub local_ai: LocalAiConfig,
}

impl Default for McpConfig {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 3847,
            require_auth: false,
            bearer_token: String::new(),
            allowed_directories: Vec::new(),
            default_output_dir: None,
            ocr: OcrConfig::default(),
            local_ai: LocalAiConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpStatus {
    pub running: bool,
    pub host: String,
    pub port: u16,
    pub endpoint_mcp: String,
    pub endpoint_sse: String,
    pub auth_enabled: bool,
    pub active_requests: usize,
    pub total_requests: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpLogEntry {
    pub timestamp: String,
    pub transport: String,
    pub method: String,
    pub tool_name: Option<String>,
    pub status: String,
    pub detail: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalProviderInfo {
    pub name: String,
    pub kind: LocalAiProviderKind,
    pub endpoint: String,
    pub available: bool,
    pub models: Vec<String>,
    pub vision_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAiDetectionResult {
    pub providers: Vec<LocalProviderInfo>,
    pub recommended_provider: Option<LocalAiProviderKind>,
    pub recommended_endpoint: Option<String>,
    pub recommended_vision_model: Option<String>,
    pub recommended_text_model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrPackInfo {
    pub id: String,
    pub name_en: String,
    pub name_ar: String,
    pub filename: String,
    pub url: String,
    pub sha256: String,
    pub approx_size_mb: f64,
    pub installed: bool,
    pub installed_bytes: u64,
    pub local_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportedFormatInfo {
    pub category: String,
    pub extensions: Vec<String>,
    pub description: String,
    pub requires_ocr_when_scanned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub version: String,
    pub platform: String,
    pub tesseract_cli_available: bool,
    pub windows_ocr_available: bool,
    pub native_bridge_configured: bool,
    pub installed_ocr_packs: Vec<String>,
    pub local_ai: LocalAiDetectionResult,
    pub active_jobs: usize,
    pub extra: HashMap<String, String>,
}
