use crate::converters::{file_title_fallback, sanitize_asset_stem, ConvertedDocument, ExtractedAsset};
use crate::ocr;
use crate::types::{LocalAiConfig, OcrConfig};
use anyhow::{Context, Result};
use lopdf::{Document, Object};
use std::collections::BTreeMap;
use std::path::Path;

pub async fn convert_pdf(
    path: &Path,
    extract_images: bool,
    ocr_cfg: &OcrConfig,
    ai_cfg: &LocalAiConfig,
) -> Result<ConvertedDocument> {
    let doc = Document::load(path)
        .with_context(|| format!("Failed to load PDF: {}", path.display()))?;
    let pages: BTreeMap<u32, lopdf::ObjectId> = doc.get_pages();
    let total_pages = pages.len() as u32;
    let title = extract_pdf_title(&doc).unwrap_or_else(|| file_title_fallback(path));
    let doc_stem = sanitize_asset_stem(&file_title_fallback(path));

    let mut page_texts: Vec<(u32, String)> = Vec::with_capacity(pages.len());
    let mut scanned_pages: Vec<u32> = Vec::new();

    for (&page_num, _) in &pages {
        let raw_text = doc.extract_text(&[page_num]).unwrap_or_default();
        let cleaned = clean_pdf_text(&raw_text);
        if cleaned.chars().filter(|c| !c.is_whitespace()).count() < 25 {
            scanned_pages.push(page_num);
        }
        page_texts.push((page_num, cleaned));
    }

    let mut used_ocr = false;
    let mut used_local_ai = false;
    let mut warnings = Vec::new();
    let mut assets = Vec::new();

    if extract_images {
        let embedded = extract_embedded_pdf_images(&doc, &doc_stem);
        assets.extend(embedded);
    }

    if !scanned_pages.is_empty() && (ocr_cfg.enabled || ai_cfg.enabled) {
        let tmp_render_dir =
            std::env::temp_dir().join(format!("mf_pdf_{}", uuid::Uuid::new_v4()));
        let rendered = ocr::system_ocr::render_pdf_via_bridge_or_windows(
            path,
            &tmp_render_dir,
            ocr_cfg.dpi,
        )
        .await
        .unwrap_or_default();

        if !rendered.is_empty() {
            for (page_num, text_slot) in &mut page_texts {
                if !scanned_pages.contains(page_num) {
                    continue;
                }
                let idx = (*page_num as usize).saturating_sub(1);
                if let Some(img_path) = rendered.get(idx) {
                    if let Ok(bytes) = std::fs::read(img_path) {
                        match ocr::image_bytes_to_markdown(
                            &bytes,
                            "image/png",
                            ocr_cfg,
                            ai_cfg,
                            true,
                        )
                        .await
                        {
                            Ok(outcome) => {
                                if outcome.used_ocr {
                                    used_ocr = true;
                                }
                                if outcome.used_local_ai {
                                    used_local_ai = true;
                                }
                                warnings.extend(outcome.warnings);
                                if !outcome.markdown.trim().is_empty() {
                                    *text_slot = outcome.markdown;
                                }
                            }
                            Err(e) => warnings.push(format!("Page {} OCR error: {}", page_num, e)),
                        }
                    }
                }
            }
            let _ = std::fs::remove_dir_all(&tmp_render_dir);
        } else {
            // Fallback: extract embedded images per page from lopdf
            for (page_num, text_slot) in &mut page_texts {
                if !scanned_pages.contains(page_num) {
                    continue;
                }
                if let Some(&page_id) = pages.get(page_num) {
                    let page_imgs = extract_page_images(&doc, page_id);
                    let mut combined = Vec::new();
                    for (bytes, mime) in page_imgs {
                        match ocr::image_bytes_to_markdown(&bytes, mime, ocr_cfg, ai_cfg, true).await
                        {
                            Ok(outcome) => {
                                if outcome.used_ocr {
                                    used_ocr = true;
                                }
                                if outcome.used_local_ai {
                                    used_local_ai = true;
                                }
                                warnings.extend(outcome.warnings);
                                if !outcome.markdown.trim().is_empty() {
                                    combined.push(outcome.markdown);
                                }
                            }
                            Err(e) => warnings.push(format!("Page {} image OCR error: {}", page_num, e)),
                        }
                    }
                    if !combined.is_empty() {
                        *text_slot = combined.join("\n\n");
                    }
                }
            }
        }
    }

    let mut md = format!("# {}\n\n", title);
    for (page_num, content) in &page_texts {
        if total_pages > 1 {
            md.push_str(&format!("## Page {}\n\n", page_num));
        }
        let body = content.trim();
        if body.is_empty() {
            md.push_str("_No extractable text on this page_\n\n");
        } else {
            md.push_str(body);
            md.push_str("\n\n");
        }
    }

    if !assets.is_empty() {
        md.push_str("## Extracted Images\n\n");
        for asset in &assets {
            md.push_str(&format!("![{}](assets/{})\n\n", asset.filename, asset.filename));
        }
    }

    Ok(ConvertedDocument {
        title,
        format: "pdf".to_string(),
        pages: Some(total_pages),
        markdown: md.trim().to_string() + "\n",
        used_ocr,
        used_local_ai,
        assets,
        warnings,
    })
}

fn extract_pdf_title(doc: &Document) -> Option<String> {
    let info_id = doc.trailer.get(b"Info").ok()?.as_reference().ok()?;
    let info_dict = doc.get_object(info_id).ok()?.as_dict().ok()?;
    let title_obj = info_dict.get(b"Title").ok()?;
    if let Object::String(bytes, _) = title_obj {
        let s = String::from_utf8_lossy(bytes).trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    None
}

fn clean_pdf_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for line in raw.replace("\r\n", "\n").lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            out.push_str(trimmed);
            out.push('\n');
        } else if !out.ends_with("\n\n") && !out.is_empty() {
            out.push('\n');
        }
    }
    out.trim().to_string()
}

fn extract_embedded_pdf_images(doc: &Document, doc_stem: &str) -> Vec<ExtractedAsset> {
    let mut out = Vec::new();
    let mut idx = 0usize;
    for (&page_num, &page_id) in &doc.get_pages() {
        for (bytes, mime) in extract_page_images(doc, page_id) {
            idx += 1;
            let ext = if mime == "image/jpeg" { "jpg" } else { "png" };
            out.push(ExtractedAsset {
                filename: format!("{}_p{}_{}.{}", doc_stem, page_num, idx, ext),
                bytes,
            });
        }
    }
    out
}

fn extract_page_images(doc: &Document, page_id: lopdf::ObjectId) -> Vec<(Vec<u8>, &'static str)> {
    let mut out = Vec::new();
    let Ok((res_opt, _)) = doc.get_page_resources(page_id) else {
        return out;
    };
    let Some(res_dict) = res_opt else {
        return out;
    };
    let Ok(xobj) = res_dict.get(b"XObject") else {
        return out;
    };
    let xobjects = match xobj {
        Object::Reference(id) => match doc.get_object(*id).and_then(|o| o.as_dict()) {
            Ok(d) => d,
            Err(_) => return out,
        },
        Object::Dictionary(d) => d,
        _ => return out,
    };

    for (_, val) in xobjects.iter() {
        let Ok(obj_id) = val.as_reference() else {
            continue;
        };
        let Ok(Object::Stream(stream)) = doc.get_object(obj_id) else {
            continue;
        };
        let is_image = stream
            .dict
            .get(b"Subtype")
            .ok()
            .and_then(|o| o.as_name().ok())
            .map(|n| n == b"Image")
            .unwrap_or(false);
        if !is_image {
            continue;
        }
        let filter = stream
            .dict
            .get(b"Filter")
            .ok()
            .and_then(|o| o.as_name().ok())
            .unwrap_or(b"");

        if filter == b"DCTDecode" {
            out.push((stream.content.clone(), "image/jpeg"));
        } else if let Ok(decompressed) = stream.decompressed_content() {
            let width = stream
                .dict
                .get(b"Width")
                .ok()
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0) as u32;
            let height = stream
                .dict
                .get(b"Height")
                .ok()
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0) as u32;
            if width > 0 && height > 0 {
                if let Some(png_bytes) = raw_pixels_to_png(&decompressed, width, height) {
                    out.push((png_bytes, "image/png"));
                }
            }
        }
    }
    out
}

fn raw_pixels_to_png(raw: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let expected_rgb = (width as usize) * (height as usize) * 3;
    let expected_gray = (width as usize) * (height as usize);
    let dyn_img = if raw.len() == expected_rgb {
        image::RgbImage::from_raw(width, height, raw.to_vec()).map(image::DynamicImage::ImageRgb8)?
    } else if raw.len() == expected_gray {
        image::GrayImage::from_raw(width, height, raw.to_vec())
            .map(image::DynamicImage::ImageLuma8)?
    } else {
        return None;
    };
    let mut buf = std::io::Cursor::new(Vec::new());
    dyn_img
        .write_to(&mut buf, image::ImageFormat::Png)
        .ok()?;
    Some(buf.into_inner())
}
