use markforge_core::mcp::protocol::handle_jsonrpc_message;
use markforge_core::mcp::tools::McpToolContext;
use markforge_core::ocr::local_ai::validate_local_endpoint;
use markforge_core::pipeline::batch::JobManager;
use markforge_core::pipeline::convert_file_to_markdown;
use markforge_core::types::{BatchJobRequest, ConversionOptions, McpConfig, OutputMode};
use serde_json::json;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn temp_test_dir(label: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("markforge_test_{}_{}", label, uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn create_sample_docx(path: &Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default();

    zip.start_file("word/_rels/document.xml.rels", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
        <Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
            <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/logo.png"/>
        </Relationships>"#,
    )
    .unwrap();

    // 1x1 valid PNG bytes
    let mut png_buf = std::io::Cursor::new(Vec::new());
    let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut png_buf, image::ImageFormat::Png)
        .unwrap();
    zip.start_file("word/media/logo.png", opts).unwrap();
    zip.write_all(&png_buf.into_inner()).unwrap();

    zip.start_file("word/document.xml", opts).unwrap();
    let doc_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
    <w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"
                xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
      <w:body>
        <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>تقرير المشروع</w:t></w:r></w:p>
        <w:p><w:r><w:rPr><w:b/></w:rPr><w:t>MarkForge</w:t></w:r><w:r><w:t> test paragraph.</w:t></w:r></w:p>
        <w:p><w:r><w:drawing><a:blip r:embed="rId1"/></w:drawing></w:r></w:p>
        <w:tbl>
          <w:tr>
            <w:tc><w:p><w:r><w:t>Name</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>Status</w:t></w:r></w:p></w:tc>
          </w:tr>
          <w:tr>
            <w:tc><w:p><w:r><w:t>Core</w:t></w:r></w:p></w:tc>
            <w:tc><w:p><w:r><w:t>Ready</w:t></w:r></w:p></w:tc>
          </w:tr>
        </w:tbl>
      </w:body>
    </w:document>"#;
    zip.write_all(doc_xml.as_bytes()).unwrap();
    zip.finish().unwrap();
}

#[tokio::test]
async fn test_docx_conversion_and_assets_and_incremental_skip() {
    let dir = temp_test_dir("docx");
    let docx_path = dir.join("report.docx");
    let out_dir = dir.join("out");
    create_sample_docx(&docx_path);

    let mut opts = ConversionOptions::default();
    opts.output_mode = OutputMode::Mirrored;
    opts.output_dir = Some(out_dir.to_string_lossy().to_string());
    opts.include_frontmatter = true;
    opts.extract_images = true;
    opts.skip_unchanged = true;

    let res = convert_file_to_markdown(&docx_path, Some(&dir), &opts, true)
        .await
        .unwrap();

    assert!(!res.skipped_unchanged);
    assert!(res.markdown.contains("# تقرير المشروع"));
    assert!(res.markdown.contains("**MarkForge**"));
    assert!(res.markdown.contains("| Name | Status |"));
    assert!(res.markdown.contains("assets/report_logo.png"));
    assert_eq!(res.extracted_assets.len(), 1);
    assert!(Path::new(&res.extracted_assets[0]).exists());

    // Second run with unchanged file must skip
    let res2 = convert_file_to_markdown(&docx_path, Some(&dir), &opts, true)
        .await
        .unwrap();
    assert!(res2.skipped_unchanged);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn test_notes_and_csv_and_merged_knowledge_base() {
    let dir = temp_test_dir("batch");
    let sub = dir.join("sub");
    std::fs::create_dir_all(&sub).unwrap();

    let csv_path = dir.join("data.csv");
    std::fs::write(&csv_path, "City,Count\nRiyadh,42\nCairo,18\n").unwrap();

    let rtf_path = sub.join("note.rtf");
    // \u1605?\u1585?\u1581?\u1576?\u1575? = مرحبا
    std::fs::write(
        &rtf_path,
        r#"{\rtf1\ansi\ansicpg1256{\fonttbl{\f0 Arial;}}\uc1\u1605?\u1585?\u1581?\u1576?\u1575? World\par Second line}"#,
    )
    .unwrap();

    let html_path = sub.join("web.html");
    std::fs::write(
        &html_path,
        "<html><head><title>Web Note</title></head><body><h2>Section</h2><p>Hello <b>HTML</b></p></body></html>",
    )
    .unwrap();

    let out_dir = dir.join("out");
    let mut opts = ConversionOptions::default();
    opts.output_mode = OutputMode::MergedKnowledgeBase;
    opts.output_dir = Some(out_dir.to_string_lossy().to_string());
    opts.merged_filename = "kb.md".to_string();

    let jm = JobManager::new();
    let job = jm
        .run_batch_and_wait(BatchJobRequest {
            files: vec![],
            folder: Some(dir.to_string_lossy().to_string()),
            recursive: true,
            options: opts,
        })
        .await;

    assert_eq!(job.completed_files, 3);
    assert_eq!(job.failed_files, 0);
    let kb_path = job.merged_output_path.unwrap();
    let kb_text = std::fs::read_to_string(&kb_path).unwrap();
    assert!(kb_text.contains("Table of Contents"));
    assert!(kb_text.contains("| Riyadh | 42 |"));
    assert!(kb_text.contains("مرحبا World"));
    assert!(kb_text.contains("Hello **HTML**"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_privacy_loopback_guard() {
    assert!(validate_local_endpoint("http://127.0.0.1:11434").is_ok());
    assert!(validate_local_endpoint("http://localhost:1234").is_ok());
    assert!(validate_local_endpoint("http://[::1]:8080").is_ok());
    assert!(validate_local_endpoint("https://api.openai.com/v1").is_err());
    assert!(validate_local_endpoint("http://192.168.1.50:11434").is_err());
}

#[tokio::test]
async fn test_mcp_protocol_and_directory_sandbox() {
    let dir = temp_test_dir("mcp");
    let allowed = dir.join("allowed");
    let outside = dir.join("outside");
    std::fs::create_dir_all(&allowed).unwrap();
    std::fs::create_dir_all(&outside).unwrap();

    let txt_ok = allowed.join("hello.txt");
    std::fs::write(&txt_ok, "السلام عليكم\nHello MarkForge MCP").unwrap();

    let txt_secret = outside.join("secret.txt");
    std::fs::write(&txt_secret, "TOP SECRET").unwrap();

    let mut cfg = McpConfig::default();
    cfg.allowed_directories = vec![allowed.to_string_lossy().to_string()];

    let ctx = McpToolContext::new(cfg, JobManager::new());

    // initialize
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "2025-03-26" }
    })
    .to_string();
    let init_resp = handle_jsonrpc_message(&init_req, &ctx, "test").await.unwrap();
    assert_eq!(
        init_resp.result.unwrap()["serverInfo"]["name"],
        "MarkForge"
    );

    // tools/call convert_file on allowed file
    let call_ok = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "convert_file",
            "arguments": {
                "path": txt_ok.to_string_lossy(),
                "output_mode": "side_by_side",
                "use_ocr": false
            }
        }
    })
    .to_string();
    let resp_ok = handle_jsonrpc_message(&call_ok, &ctx, "test").await.unwrap();
    let res_val = resp_ok.result.unwrap();
    assert_eq!(res_val["isError"], false);
    assert!(allowed.join("hello.md").exists());

    // tools/call convert_file on outside directory MUST be denied
    let call_denied = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "convert_file",
            "arguments": {
                "path": txt_secret.to_string_lossy()
            }
        }
    })
    .to_string();
    let resp_denied = handle_jsonrpc_message(&call_denied, &ctx, "test")
        .await
        .unwrap();
    assert_eq!(resp_denied.result.unwrap()["isError"], true);

    let _ = std::fs::remove_dir_all(&dir);
}
