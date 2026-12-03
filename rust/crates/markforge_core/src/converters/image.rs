use crate::converters::{file_title_fallback, ConvertedDocument};
use crate::ocr;
use crate::types::{LocalAiConfig, OcrConfig};
use anyhow::{Context, Result};
use std::path::Path;

pub async fn convert_image(
    path: &Path,
    ocr_cfg: &OcrConfig,
    ai_cfg: &LocalAiConfig,
) -> Result<ConvertedDocument> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("Failed to read image: {}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "tiff" | "tif" => "image/tiff",
        "bmp" => "image/bmp",
        _ => "image/png",
    };

    let title = file_title_fallback(path);
    let outcome = ocr::image_bytes_to_markdown(&bytes, mime, ocr_cfg, ai_cfg, false).await?;

    let body = outcome.markdown.trim();
    let md = if body.is_empty() {
        format!("# {}\n\n_No text detected in image_\n", title)
    } else if body.starts_with("# ") {
        format!("{}\n", body)
    } else {
        format!("# {}\n\n{}\n", title, body)
    };

    Ok(ConvertedDocument {
        title,
        format: ext,
        pages: Some(1),
        markdown: md,
        used_ocr: outcome.used_ocr,
        used_local_ai: outcome.used_local_ai,
        assets: Vec::new(),
        warnings: outcome.warnings,
    })
}
