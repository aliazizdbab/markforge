pub mod docx;
pub mod image;
pub mod notes;
pub mod pdf;
pub mod xlsx;

use std::path::Path;

#[derive(Debug, Clone)]
pub struct ExtractedAsset {
    pub filename: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ConvertedDocument {
    pub title: String,
    pub format: String,
    pub pages: Option<u32>,
    pub markdown: String,
    pub used_ocr: bool,
    pub used_local_ai: bool,
    pub assets: Vec<ExtractedAsset>,
    pub warnings: Vec<String>,
}

pub fn file_title_fallback(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Document")
        .to_string()
}

pub fn sanitize_asset_stem(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else if ch.is_whitespace() {
            out.push('_');
        }
    }
    if out.is_empty() {
        "doc".to_string()
    } else {
        out
    }
}
