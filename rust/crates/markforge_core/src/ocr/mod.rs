pub mod local_ai;
pub mod models;
pub mod system_ocr;

use crate::types::{LocalAiConfig, OcrConfig};
use anyhow::Result;

#[derive(Debug, Clone)]
pub struct OcrOutcome {
    pub markdown: String,
    pub used_ocr: bool,
    pub used_local_ai: bool,
    pub warnings: Vec<String>,
}

/// Hybrid local pipeline for an image (or rendered PDF page):
/// 1) If local_ai is enabled & a vision model is selected/detected -> try Local VLM directly to Markdown.
/// 2) Otherwise (or as fallback) -> run offline System/Tesseract OCR, then optionally refine with local text LLM.
pub async fn image_bytes_to_markdown(
    image_bytes: &[u8],
    mime: &str,
    ocr_cfg: &OcrConfig,
    ai_cfg: &LocalAiConfig,
    is_pdf_page: bool,
) -> Result<OcrOutcome> {
    let mut warnings = Vec::new();
    let use_vision = ai_cfg.enabled
        && ((is_pdf_page && ai_cfg.use_vision_for_scanned_pdf)
            || (!is_pdf_page && ai_cfg.use_vision_for_images));

    if use_vision {
        match local_ai::vision_to_markdown(image_bytes, mime, ai_cfg).await {
            Ok(md) if !md.trim().is_empty() => {
                return Ok(OcrOutcome {
                    markdown: md,
                    used_ocr: false,
                    used_local_ai: true,
                    warnings,
                });
            }
            Ok(_) => warnings.push("Local VLM returned empty output; falling back to offline OCR.".to_string()),
            Err(e) => warnings.push(format!("Local VLM skipped ({}); falling back to offline OCR.", e)),
        }
    }

    if !ocr_cfg.enabled {
        return Ok(OcrOutcome {
            markdown: String::new(),
            used_ocr: false,
            used_local_ai: false,
            warnings,
        });
    }

    let raw_text = system_ocr::recognize_image_bytes(image_bytes, ocr_cfg).await?;
    let mut used_local_ai = false;
    let final_md = if ai_cfg.enabled && ai_cfg.refine_ocr_markdown && !raw_text.trim().is_empty() {
        match local_ai::refine_markdown(&raw_text, ai_cfg).await {
            Ok(refined) if !refined.trim().is_empty() => {
                used_local_ai = true;
                refined
            }
            Ok(_) => raw_text,
            Err(e) => {
                warnings.push(format!("Local AI refinement skipped: {}", e));
                raw_text
            }
        }
    } else {
        raw_text
    };

    Ok(OcrOutcome {
        markdown: final_md,
        used_ocr: true,
        used_local_ai,
        warnings,
    })
}
