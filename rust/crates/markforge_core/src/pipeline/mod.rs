pub mod batch;
pub mod frontmatter;
pub mod search;

use crate::converters::{docx, image, notes, pdf, xlsx, ConvertedDocument};
use crate::types::{ConversionOptions, ConvertResult, OutputMode};
use anyhow::{anyhow, Context, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub fn compute_file_sha256(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("Read file for hash: {}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(hex::encode(hasher.finalize()))
}

pub fn resolve_output_path(
    input_path: &Path,
    root_input_dir: Option<&Path>,
    options: &ConversionOptions,
) -> Option<PathBuf> {
    match options.output_mode {
        OutputMode::SideBySide => Some(input_path.with_extension("md")),
        OutputMode::Mirrored => {
            let out_base = options
                .output_dir
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(PathBuf::from)
                .or_else(|| input_path.parent().map(|p| p.join("markforge_output")))?;

            if let Some(root) = root_input_dir {
                if let Ok(rel) = input_path.strip_prefix(root) {
                    return Some(out_base.join(rel).with_extension("md"));
                }
            }
            let file_name = input_path.file_stem()?.to_string_lossy().to_string();
            Some(out_base.join(format!("{}.md", file_name)))
        }
        OutputMode::MergedKnowledgeBase => None,
    }
}

pub async fn convert_file_to_markdown(
    input_path: &Path,
    root_input_dir: Option<&Path>,
    options: &ConversionOptions,
    write_to_disk: bool,
) -> Result<ConvertResult> {
    let start = Instant::now();
    if !input_path.exists() || !input_path.is_file() {
        return Err(anyhow!("Input file does not exist: {}", input_path.display()));
    }

    let sha256 = compute_file_sha256(input_path)?;
    let out_path = if write_to_disk {
        resolve_output_path(input_path, root_input_dir, options)
    } else {
        None
    };

    // Incremental skip check
    if write_to_disk && options.skip_unchanged && !options.force_overwrite {
        if let Some(ref target_md) = out_path {
            if target_md.exists() {
                if let Some(existing_hash) = frontmatter::read_frontmatter_sha256(target_md) {
                    if existing_hash == sha256 {
                        let existing_md = std::fs::read_to_string(target_md).unwrap_or_default();
                        return Ok(ConvertResult {
                            source_path: input_path.to_string_lossy().to_string(),
                            output_path: Some(target_md.to_string_lossy().to_string()),
                            markdown: existing_md,
                            format: input_path
                                .extension()
                                .and_then(|s| s.to_str())
                                .unwrap_or("")
                                .to_ascii_lowercase(),
                            title: input_path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Document")
                                .to_string(),
                            pages: None,
                            sha256,
                            skipped_unchanged: true,
                            used_ocr: false,
                            used_local_ai: false,
                            extracted_assets: Vec::new(),
                            warnings: Vec::new(),
                            duration_ms: start.elapsed().as_millis() as u64,
                        });
                    }
                }
            }
        }
    }

    let ext = input_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let converted: ConvertedDocument = match ext.as_str() {
        "docx" => docx::convert_docx(input_path, options.extract_images)?,
        "xlsx" | "xls" => xlsx::convert_xlsx(input_path)?,
        "csv" => xlsx::convert_csv(input_path)?,
        "txt" => notes::convert_txt(input_path)?,
        "rtf" => notes::convert_rtf(input_path)?,
        "html" | "htm" => notes::convert_html(input_path)?,
        "pdf" => {
            pdf::convert_pdf(
                input_path,
                options.extract_images,
                &options.ocr,
                &options.local_ai,
            )
            .await?
        }
        "png" | "jpg" | "jpeg" | "webp" | "tiff" | "tif" | "bmp" => {
            image::convert_image(input_path, &options.ocr, &options.local_ai).await?
        }
        _ => return Err(anyhow!("Unsupported file extension: .{}", ext)),
    };

    let final_markdown = if options.include_frontmatter {
        let fm = frontmatter::build_frontmatter(
            input_path,
            &converted.title,
            &converted.format,
            converted.pages,
            &sha256,
        );
        format!("{}\n{}", fm, converted.markdown)
    } else {
        converted.markdown.clone()
    };

    let mut extracted_assets = Vec::new();
    if write_to_disk {
        if let Some(ref target_md) = out_path {
            if let Some(parent) = target_md.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("Create output dir: {}", parent.display()))?;
                if !converted.assets.is_empty() && options.extract_images {
                    let assets_dir = parent.join("assets");
                    std::fs::create_dir_all(&assets_dir)?;
                    for asset in &converted.assets {
                        let asset_path = assets_dir.join(&asset.filename);
                        std::fs::write(&asset_path, &asset.bytes)?;
                        extracted_assets.push(asset_path.to_string_lossy().to_string());
                    }
                }
            }
            std::fs::write(target_md, &final_markdown)
                .with_context(|| format!("Write markdown output: {}", target_md.display()))?;
        }
    }

    Ok(ConvertResult {
        source_path: input_path.to_string_lossy().to_string(),
        output_path: out_path.map(|p| p.to_string_lossy().to_string()),
        markdown: final_markdown,
        format: converted.format,
        title: converted.title,
        pages: converted.pages,
        sha256,
        skipped_unchanged: false,
        used_ocr: converted.used_ocr,
        used_local_ai: converted.used_local_ai,
        extracted_assets,
        warnings: converted.warnings,
        duration_ms: start.elapsed().as_millis() as u64,
    })
}
