use crate::config::{default_models_dir, get_runtime_config};
use crate::ocr::models::list_ocr_packs;
use crate::types::OcrConfig;
use anyhow::{anyhow, Context, Result};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

pub fn is_tesseract_cli_available() -> bool {
    Command::new("tesseract")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn is_windows_ocr_available() -> bool {
    cfg!(target_os = "windows")
}

pub async fn recognize_image_bytes(image_bytes: &[u8], cfg: &OcrConfig) -> Result<String> {
    let tmp_dir = std::env::temp_dir().join(format!("mf_ocr_{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&tmp_dir)?;
    let img_path = tmp_dir.join("input.png");

    // Normalize into PNG for broad OCR compatibility
    if let Ok(dyn_img) = image::load_from_memory(image_bytes) {
        dyn_img.save_with_format(&img_path, image::ImageFormat::Png)?;
    } else {
        std::fs::write(&img_path, image_bytes)?;
    }

    let res = recognize_image_file(&img_path, cfg).await;
    let _ = std::fs::remove_dir_all(&tmp_dir);
    res
}

pub async fn recognize_image_file(image_path: &Path, cfg: &OcrConfig) -> Result<String> {
    let rt = get_runtime_config();

    // 1. Android / Flutter Native Bridge (tesseract4android)
    if let Some(bridge_url) = &rt.native_bridge_url {
        if !bridge_url.trim().is_empty() {
            if let Ok(text) = call_native_bridge_ocr(
                bridge_url,
                rt.native_bridge_secret.as_deref().unwrap_or(""),
                image_path,
                cfg,
            )
            .await
            {
                if !text.trim().is_empty() {
                    return Ok(text);
                }
            }
        }
    }

    // 2. Local tesseract CLI (if installed on PATH) using downloaded tessdata_dir if present
    if is_tesseract_cli_available() {
        if let Ok(text) = run_tesseract_cli(image_path, cfg) {
            if !text.trim().is_empty() {
                return Ok(text);
            }
        }
    }

    // 3. Windows native WinRT OCR (works out of the box offline)
    #[cfg(target_os = "windows")]
    {
        if let Ok(text) = run_windows_winrt_ocr(image_path, &cfg.languages).await {
            if !text.trim().is_empty() {
                return Ok(text);
            }
        }
    }

    Err(anyhow!(
        "No offline OCR engine succeeded. Download Arabic/English OCR packs or enable a local Vision model."
    ))
}

async fn call_native_bridge_ocr(
    bridge_url: &str,
    secret: &str,
    image_path: &Path,
    cfg: &OcrConfig,
) -> Result<String> {
    let tessdata = cfg
        .tessdata_dir
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_models_dir().to_string_lossy().to_string());

    let models_dir = PathBuf::from(&tessdata);
    let installed: Vec<String> = list_ocr_packs(&models_dir)
        .into_iter()
        .filter(|p| p.installed)
        .map(|p| p.id)
        .collect();

    let langs: Vec<String> = cfg
        .languages
        .iter()
        .filter(|l| installed.is_empty() || installed.contains(l))
        .cloned()
        .collect();
    let lang_arg = if langs.is_empty() {
        "eng".to_string()
    } else {
        langs.join("+")
    };

    let tess_parent = models_dir
        .parent()
        .unwrap_or(&models_dir)
        .to_string_lossy()
        .to_string();

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .build()?;
    let url = format!("{}/ocr", bridge_url.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .header("X-MarkForge-Bridge", secret)
        .json(&json!({
            "image_path": image_path.to_string_lossy(),
            "tessdata_parent_dir": tess_parent,
            "lang": lang_arg
        }))
        .send()
        .await?
        .error_for_status()?;

    let val: serde_json::Value = resp.json().await?;
    Ok(val
        .get("text")
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .to_string())
}

pub async fn render_pdf_via_bridge_or_windows(
    pdf_path: &Path,
    out_dir: &Path,
    dpi: u32,
) -> Result<Vec<PathBuf>> {
    let rt = get_runtime_config();
    if let Some(bridge_url) = &rt.native_bridge_url {
        if !bridge_url.trim().is_empty() {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(180))
                .build()?;
            let url = format!("{}/render-pdf", bridge_url.trim_end_matches('/'));
            let resp = client
                .post(&url)
                .header(
                    "X-MarkForge-Bridge",
                    rt.native_bridge_secret.as_deref().unwrap_or(""),
                )
                .json(&json!({
                    "pdf_path": pdf_path.to_string_lossy(),
                    "out_dir": out_dir.to_string_lossy(),
                    "dpi": dpi
                }))
                .send()
                .await?
                .error_for_status()?;
            let val: serde_json::Value = resp.json().await?;
            if let Some(arr) = val.get("pages").and_then(|a| a.as_array()) {
                let paths = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(PathBuf::from))
                    .collect::<Vec<_>>();
                if !paths.is_empty() {
                    return Ok(paths);
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        return render_pdf_windows_winrt(pdf_path, out_dir, dpi).await;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (pdf_path, out_dir, dpi);
        Ok(Vec::new())
    }
}

fn run_tesseract_cli(image_path: &Path, cfg: &OcrConfig) -> Result<String> {
    let tessdata = cfg
        .tessdata_dir
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_models_dir().to_string_lossy().to_string());
    let models_dir = PathBuf::from(&tessdata);

    let mut cmd = Command::new("tesseract");
    cmd.arg(image_path).arg("stdout");

    let has_local_packs = models_dir.join("ara.traineddata").exists()
        || models_dir.join("eng.traineddata").exists();
    if has_local_packs {
        cmd.arg("--tessdata-dir").arg(&models_dir);
        let available: Vec<String> = cfg
            .languages
            .iter()
            .filter(|l| models_dir.join(format!("{}.traineddata", l)).exists())
            .cloned()
            .collect();
        if !available.is_empty() {
            cmd.arg("-l").arg(available.join("+"));
        }
    } else if !cfg.languages.is_empty() {
        cmd.arg("-l").arg(cfg.languages.join("+"));
    }

    let output = cmd.output().context("Failed to execute tesseract")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("tesseract failed: {}", stderr));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(target_os = "windows")]
async fn run_windows_winrt_ocr(image_path: &Path, languages: &[String]) -> Result<String> {
    let path_b64 = B64.encode(image_path.to_string_lossy().as_bytes());
    let prefer_ar = languages.iter().any(|l| l.starts_with("ar"));
    let lang_tag = if prefer_ar { "ar" } else { "en" };

    let script = format!(
        r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$imgPath = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{path_b64}'))
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
function Await($WinRtTask, $ResultType) {{
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}}
[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime] | Out-Null
[Windows.Globalization.Language,Windows.Foundation,ContentType=WindowsRuntime] | Out-Null

$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($imgPath)) ([Windows.Storage.StorageFile])
$stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bitmap = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])

$engine = $null
foreach ($tag in @('{lang_tag}', 'en-US', 'ar-SA')) {{
    try {{
        $lang = [Windows.Globalization.Language]::new($tag)
        if ([Windows.Media.Ocr.OcrEngine]::IsLanguageSupported($lang)) {{
            $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($lang)
            if ($engine) {{ break }}
        }}
    }} catch {{}}
}}
if (-not $engine) {{
    $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
}}
if (-not $engine) {{
    throw "Windows OCR language engine unavailable"
}}
$res = Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
Write-Output $res.Text
"#,
        path_b64 = path_b64,
        lang_tag = lang_tag
    );

    let out = tokio::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .await
        .context("Failed to run Windows OCR")?;

    if !out.status.success() {
        return Err(anyhow!(
            "WinRT OCR failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(target_os = "windows")]
async fn render_pdf_windows_winrt(
    pdf_path: &Path,
    out_dir: &Path,
    dpi: u32,
) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(out_dir)?;
    let pdf_b64 = B64.encode(pdf_path.to_string_lossy().as_bytes());
    let out_b64 = B64.encode(out_dir.to_string_lossy().as_bytes());
    let scale = (dpi as f64 / 96.0).clamp(1.0, 3.0);

    let script = format!(
        r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$pdfPath = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{pdf_b64}'))
$outDir = [System.Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{out_b64}'))
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }})[0]
$asTaskAction = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' }})[0]
function Await($WinRtTask, $ResultType) {{
    $asTask = $asTaskGeneric.MakeGenericMethod($ResultType)
    $netTask = $asTask.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
    $netTask.Result
}}
function AwaitAction($WinRtTask) {{
    $netTask = $asTaskAction.Invoke($null, @($WinRtTask))
    $netTask.Wait(-1) | Out-Null
}}
[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime] | Out-Null
[Windows.Data.Pdf.PdfDocument,Windows.Data.Pdf,ContentType=WindowsRuntime] | Out-Null
[Windows.Storage.StorageFolder,Windows.Storage,ContentType=WindowsRuntime] | Out-Null

$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($pdfPath)) ([Windows.Storage.StorageFile])
$pdf = Await ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
$folder = Await ([Windows.Storage.StorageFolder]::GetFolderFromPathAsync($outDir)) ([Windows.Storage.StorageFolder])

$count = $pdf.PageCount
for ($i = 0; $i -lt $count; $i++) {{
    $page = $pdf.GetPage($i)
    $name = "page_$($i + 1).png"
    $outFile = Await ($folder.CreateFileAsync($name, [Windows.Storage.CreationCollisionOption]::ReplaceExisting)) ([Windows.Storage.StorageFile])
    $stream = Await ($outFile.OpenAsync([Windows.Storage.FileAccessMode]::ReadWrite)) ([Windows.Storage.Streams.IRandomAccessStream])
    $opts = [Windows.Data.Pdf.PdfPageRenderOptions]::new()
    $opts.DestinationWidth = [uint32]($page.Size.Width * {scale})
    AwaitAction ($page.RenderToStreamAsync($stream, $opts))
    $stream.Dispose()
    $page.Dispose()
    Write-Output (Join-Path $outDir $name)
}}
"#,
        pdf_b64 = pdf_b64,
        out_b64 = out_b64,
        scale = scale
    );

    let out = tokio::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .await
        .context("Failed to execute WinRT PDF renderer")?;

    if !out.status.success() {
        return Err(anyhow!(
            "WinRT PDF render failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }

    let paths = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect();
    Ok(paths)
}
