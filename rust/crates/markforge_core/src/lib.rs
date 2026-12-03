pub mod config;
pub mod converters;
pub mod mcp;
pub mod ocr;
pub mod pipeline;
pub mod types;

use crate::types::{EngineStatus, SupportedFormatInfo};
use std::collections::HashMap;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn supported_formats() -> Vec<SupportedFormatInfo> {
    vec![
        SupportedFormatInfo {
            category: "Word".to_string(),
            extensions: vec!["docx".to_string()],
            description: "Microsoft Word documents (headings, lists, tables, embedded images)"
                .to_string(),
            requires_ocr_when_scanned: false,
        },
        SupportedFormatInfo {
            category: "Excel & Tabular".to_string(),
            extensions: vec!["xlsx".to_string(), "xls".to_string(), "csv".to_string()],
            description: "Spreadsheets and CSV tables converted to GFM Markdown tables"
                .to_string(),
            requires_ocr_when_scanned: false,
        },
        SupportedFormatInfo {
            category: "PDF".to_string(),
            extensions: vec!["pdf".to_string()],
            description: "Digital text PDFs and scanned/image PDFs via hybrid local OCR & VLM"
                .to_string(),
            requires_ocr_when_scanned: true,
        },
        SupportedFormatInfo {
            category: "Images".to_string(),
            extensions: vec![
                "png".to_string(),
                "jpg".to_string(),
                "jpeg".to_string(),
                "webp".to_string(),
                "tiff".to_string(),
                "tif".to_string(),
                "bmp".to_string(),
            ],
            description: "Images converted via offline Arabic+English OCR or local VLM"
                .to_string(),
            requires_ocr_when_scanned: true,
        },
        SupportedFormatInfo {
            category: "Notes & Web".to_string(),
            extensions: vec![
                "txt".to_string(),
                "rtf".to_string(),
                "html".to_string(),
                "htm".to_string(),
            ],
            description: "Plain text, Rich Text (RTF with Arabic Unicode), and HTML notes"
                .to_string(),
            requires_ocr_when_scanned: false,
        },
    ]
}

pub fn is_supported_extension(ext: &str) -> bool {
    let lower = ext.trim_start_matches('.').to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "docx"
            | "xlsx"
            | "xls"
            | "csv"
            | "pdf"
            | "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "tiff"
            | "tif"
            | "bmp"
            | "txt"
            | "rtf"
            | "html"
            | "htm"
    )
}

pub async fn get_engine_status(active_jobs: usize) -> EngineStatus {
    let rt = config::get_runtime_config();
    let models_dir = config::default_models_dir();
    let packs = ocr::models::list_ocr_packs(&models_dir);
    let installed_ocr_packs = packs
        .into_iter()
        .filter(|p| p.installed)
        .map(|p| p.id)
        .collect();
    let local_ai = ocr::local_ai::detect_local_providers().await;
    EngineStatus {
        version: VERSION.to_string(),
        platform: std::env::consts::OS.to_string(),
        tesseract_cli_available: ocr::system_ocr::is_tesseract_cli_available(),
        windows_ocr_available: ocr::system_ocr::is_windows_ocr_available(),
        native_bridge_configured: rt.native_bridge_url.is_some(),
        installed_ocr_packs,
        local_ai,
        active_jobs,
        extra: HashMap::new(),
    }
}
