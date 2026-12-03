use crate::types::OcrPackInfo;
use anyhow::{anyhow, Context, Result};
use sha2::{Digest, Sha256};
use std::path::Path;

pub fn pack_catalog() -> Vec<(&'static str, &'static str, &'static str, &'static str, &'static str, f64)> {
    vec![
        (
            "ara",
            "Arabic (tessdata_fast)",
            "العربية (حزمة OCR السريعة)",
            "ara.traineddata",
            "https://github.com/tesseract-ocr/tessdata_fast/raw/main/ara.traineddata",
            1.4,
        ),
        (
            "eng",
            "English (tessdata_fast)",
            "الإنجليزية (حزمة OCR السريعة)",
            "eng.traineddata",
            "https://github.com/tesseract-ocr/tessdata_fast/raw/main/eng.traineddata",
            4.1,
        ),
    ]
}

pub fn list_ocr_packs(models_dir: &Path) -> Vec<OcrPackInfo> {
    pack_catalog()
        .into_iter()
        .map(|(id, name_en, name_ar, filename, url, approx_mb)| {
            let local_path = models_dir.join(filename);
            let (installed, installed_bytes) = match std::fs::metadata(&local_path) {
                Ok(meta) if meta.len() > 10_000 => (true, meta.len()),
                _ => (false, 0),
            };
            OcrPackInfo {
                id: id.to_string(),
                name_en: name_en.to_string(),
                name_ar: name_ar.to_string(),
                filename: filename.to_string(),
                url: url.to_string(),
                sha256: String::new(),
                approx_size_mb: approx_mb,
                installed,
                installed_bytes,
                local_path: local_path.to_string_lossy().to_string(),
            }
        })
        .collect()
}

pub async fn download_ocr_pack(pack_id: &str, models_dir: &Path) -> Result<OcrPackInfo> {
    let entry = pack_catalog()
        .into_iter()
        .find(|(id, ..)| *id == pack_id)
        .ok_or_else(|| anyhow!("Unknown OCR pack id: {}", pack_id))?;

    std::fs::create_dir_all(models_dir).context("Create models directory")?;
    let target = models_dir.join(entry.3);
    let tmp = models_dir.join(format!("{}.part", entry.3));

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()?;
    let bytes = client
        .get(entry.4)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    if bytes.len() < 10_000 {
        return Err(anyhow!("Downloaded OCR pack looks incomplete ({} bytes)", bytes.len()));
    }

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = hex::encode(hasher.finalize());

    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, &target)?;

    Ok(OcrPackInfo {
        id: entry.0.to_string(),
        name_en: entry.1.to_string(),
        name_ar: entry.2.to_string(),
        filename: entry.3.to_string(),
        url: entry.4.to_string(),
        sha256: digest,
        approx_size_mb: entry.5,
        installed: true,
        installed_bytes: bytes.len() as u64,
        local_path: target.to_string_lossy().to_string(),
    })
}

pub fn delete_ocr_pack(pack_id: &str, models_dir: &Path) -> Result<()> {
    let entry = pack_catalog()
        .into_iter()
        .find(|(id, ..)| *id == pack_id)
        .ok_or_else(|| anyhow!("Unknown OCR pack id: {}", pack_id))?;
    let target = models_dir.join(entry.3);
    if target.exists() {
        std::fs::remove_file(target)?;
    }
    Ok(())
}
