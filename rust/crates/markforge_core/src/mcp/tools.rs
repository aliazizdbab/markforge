use crate::pipeline::batch::JobManager;
use crate::pipeline::{convert_file_to_markdown, search};
use crate::types::{BatchJobRequest, ConversionOptions, McpConfig, McpLogEntry, OutputMode};
use anyhow::{anyhow, bail, Result};
use chrono::Utc;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

pub struct ToolExecution {
    pub text: String,
    pub is_error: bool,
    pub summary: String,
}

#[derive(Clone)]
pub struct McpToolContext {
    pub config: Arc<RwLock<McpConfig>>,
    pub job_manager: JobManager,
    pub logs: Arc<RwLock<VecDeque<McpLogEntry>>>,
}

impl McpToolContext {
    pub fn new(config: McpConfig, job_manager: JobManager) -> Self {
        Self {
            config: Arc::new(RwLock::new(config)),
            job_manager,
            logs: Arc::new(RwLock::new(VecDeque::with_capacity(200))),
        }
    }

    pub fn update_config(&self, new_cfg: McpConfig) {
        if let Ok(mut guard) = self.config.write() {
            *guard = new_cfg;
        }
    }

    pub fn get_config(&self) -> McpConfig {
        self.config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn record_log(
        &self,
        transport: &str,
        method: &str,
        tool_name: Option<&str>,
        status: &str,
        detail: &str,
        duration_ms: u64,
    ) {
        if let Ok(mut logs) = self.logs.write() {
            if logs.len() >= 200 {
                logs.pop_front();
            }
            logs.push_back(McpLogEntry {
                timestamp: Utc::now().to_rfc3339(),
                transport: transport.to_string(),
                method: method.to_string(),
                tool_name: tool_name.map(|s| s.to_string()),
                status: status.to_string(),
                detail: detail.to_string(),
                duration_ms,
            });
        }
    }

    pub fn get_logs(&self) -> Vec<McpLogEntry> {
        self.logs
            .read()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub async fn execute_tool(&self, name: &str, args: Value) -> ToolExecution {
        match self.dispatch_tool(name, args).await {
            Ok((val, summary)) => ToolExecution {
                text: serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_string()),
                is_error: false,
                summary,
            },
            Err(e) => ToolExecution {
                text: json!({ "error": e.to_string() }).to_string(),
                is_error: true,
                summary: e.to_string(),
            },
        }
    }

    async fn dispatch_tool(&self, name: &str, args: Value) -> Result<(Value, String)> {
        let cfg = self.get_config();

        match name {
            "list_supported_formats" => {
                let formats = crate::supported_formats();
                Ok((
                    serde_json::to_value(formats)?,
                    "listed supported formats".to_string(),
                ))
            }
            "get_engine_status" => {
                let status = crate::get_engine_status(self.job_manager.active_count()).await;
                Ok((
                    serde_json::to_value(status)?,
                    "returned engine status".to_string(),
                ))
            }
            "get_job_status" => {
                let job_id = args
                    .get("job_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing job_id"))?;
                let job = self
                    .job_manager
                    .get_job(job_id)
                    .ok_or_else(|| anyhow!("Job not found: {}", job_id))?;
                Ok((
                    serde_json::to_value(job)?,
                    format!("checked job {}", job_id),
                ))
            }
            "convert_file" => {
                let raw_path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing path"))?;
                let safe_in = ensure_allowed_path(Path::new(raw_path), &cfg.allowed_directories, true)?;

                let mut options = build_options_from_args(&args, &cfg);
                if let Some(ref od) = options.output_dir {
                    let safe_out = ensure_allowed_path(Path::new(od), &cfg.allowed_directories, false)?;
                    options.output_dir = Some(safe_out.to_string_lossy().to_string());
                }

                let write_to_disk = args
                    .get("write_to_disk")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let return_content = args
                    .get("return_content")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);

                let mut res = convert_file_to_markdown(&safe_in, None, &options, write_to_disk).await?;
                if !return_content {
                    res.markdown = format!("[omitted; {} chars]", res.markdown.len());
                }
                let summary = format!("converted {}", safe_in.display());
                Ok((serde_json::to_value(res)?, summary))
            }
            "convert_batch" => {
                let arr = args
                    .get("paths")
                    .and_then(|v| v.as_array())
                    .ok_or_else(|| anyhow!("Missing paths array"))?;
                let mut safe_paths = Vec::with_capacity(arr.len());
                for item in arr {
                    let p = item
                        .as_str()
                        .ok_or_else(|| anyhow!("Non-string element in paths"))?;
                    let safe = ensure_allowed_path(Path::new(p), &cfg.allowed_directories, true)?;
                    safe_paths.push(safe.to_string_lossy().to_string());
                }

                let mut options = build_options_from_args(&args, &cfg);
                if let Some(ref od) = options.output_dir {
                    let safe_out = ensure_allowed_path(Path::new(od), &cfg.allowed_directories, false)?;
                    options.output_dir = Some(safe_out.to_string_lossy().to_string());
                }

                let wait = args.get("wait").and_then(|v| v.as_bool()).unwrap_or(true);
                let req = BatchJobRequest {
                    files: safe_paths,
                    folder: None,
                    recursive: false,
                    options,
                };

                let job = if wait {
                    self.job_manager.run_batch_and_wait(req).await
                } else {
                    self.job_manager.start_batch_job(req)
                };
                let summary = format!("batch job {} ({} files)", job.job_id, job.total_files);
                Ok((serde_json::to_value(job)?, summary))
            }
            "scan_folder" => {
                let raw_folder = args
                    .get("folder_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing folder_path"))?;
                let safe_folder =
                    ensure_allowed_path(Path::new(raw_folder), &cfg.allowed_directories, true)?;

                let mut options = build_options_from_args(&args, &cfg);
                if let Some(ref od) = options.output_dir {
                    let safe_out = ensure_allowed_path(Path::new(od), &cfg.allowed_directories, false)?;
                    options.output_dir = Some(safe_out.to_string_lossy().to_string());
                }

                let recursive = args
                    .get("recursive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let wait = args.get("wait").and_then(|v| v.as_bool()).unwrap_or(true);

                let req = BatchJobRequest {
                    files: Vec::new(),
                    folder: Some(safe_folder.to_string_lossy().to_string()),
                    recursive,
                    options,
                };
                let job = if wait {
                    self.job_manager.run_batch_and_wait(req).await
                } else {
                    self.job_manager.start_batch_job(req)
                };
                let summary = format!(
                    "scan_folder {} ({} files)",
                    safe_folder.display(),
                    job.total_files
                );
                Ok((serde_json::to_value(job)?, summary))
            }
            "read_converted_markdown" => {
                let raw_path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing path"))?;
                let safe_path =
                    ensure_allowed_path(Path::new(raw_path), &cfg.allowed_directories, true)?;
                let offset = args
                    .get("offset_lines")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let limit = args
                    .get("limit_lines")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(200) as usize;
                let (content, total_lines, has_more) =
                    search::read_markdown_paginated(&safe_path, offset, limit)?;
                Ok((
                    json!({
                        "path": safe_path.to_string_lossy(),
                        "offset_lines": offset,
                        "total_lines": total_lines,
                        "has_more": has_more,
                        "content": content
                    }),
                    format!("read {} lines from {}", limit, safe_path.display()),
                ))
            }
            "search_converted_docs" => {
                let raw_dir = args
                    .get("directory")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing directory"))?;
                let safe_dir =
                    ensure_allowed_path(Path::new(raw_dir), &cfg.allowed_directories, true)?;
                let query = args
                    .get("query")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow!("Missing query"))?;
                let max_results = args
                    .get("max_results")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20) as usize;
                let hits = search::search_markdown_directory(&safe_dir, query, max_results)?;
                let count = hits.len();
                Ok((
                    json!({
                        "directory": safe_dir.to_string_lossy(),
                        "query": query,
                        "hits": hits
                    }),
                    format!("searched '{}' -> {} hits", query, count),
                ))
            }
            other => Err(anyhow!("Unknown tool: {}", other)),
        }
    }
}

fn build_options_from_args(args: &Value, cfg: &McpConfig) -> ConversionOptions {
    let mut opts = ConversionOptions::default();
    opts.ocr = cfg.ocr.clone();
    opts.local_ai = cfg.local_ai.clone();
    opts.output_dir = cfg.default_output_dir.clone();

    if let Some(mode) = args.get("output_mode").and_then(|v| v.as_str()) {
        opts.output_mode = match mode {
            "side_by_side" => OutputMode::SideBySide,
            "merged_knowledge_base" => OutputMode::MergedKnowledgeBase,
            _ => OutputMode::Mirrored,
        };
    }
    if let Some(od) = args.get("output_dir").and_then(|v| v.as_str()) {
        if !od.trim().is_empty() {
            opts.output_dir = Some(od.to_string());
        }
    }
    if let Some(mf) = args.get("merged_filename").and_then(|v| v.as_str()) {
        if !mf.trim().is_empty() {
            opts.merged_filename = mf.to_string();
        }
    }
    if let Some(b) = args.get("use_ocr").and_then(|v| v.as_bool()) {
        opts.ocr.enabled = b;
    }
    if let Some(b) = args.get("use_local_ai").and_then(|v| v.as_bool()) {
        opts.local_ai.enabled = b;
    }
    if let Some(b) = args.get("include_frontmatter").and_then(|v| v.as_bool()) {
        opts.include_frontmatter = b;
    }
    if let Some(b) = args.get("extract_images").and_then(|v| v.as_bool()) {
        opts.extract_images = b;
    }
    if let Some(b) = args.get("skip_unchanged").and_then(|v| v.as_bool()) {
        opts.skip_unchanged = b;
    }

    opts
}

pub fn ensure_allowed_path(
    target: &Path,
    allowed_dirs: &[String],
    must_exist: bool,
) -> Result<PathBuf> {
    if allowed_dirs.is_empty() {
        bail!("Access denied: no allowed_directories configured in MarkForge MCP settings.");
    }

    let canon_target = if target.exists() {
        std::fs::canonicalize(target)?
    } else if must_exist {
        bail!("Path does not exist: {}", target.display());
    } else {
        // Canonicalize nearest existing ancestor + remaining tail, rejecting '..' components
        let mut remainder = Vec::new();
        let mut cur = target.to_path_buf();
        loop {
            if cur.exists() {
                let mut base = std::fs::canonicalize(&cur)?;
                for comp in remainder.into_iter().rev() {
                    base.push(comp);
                }
                break base;
            }
            let Some(name) = cur.file_name().map(|s| s.to_os_string()) else {
                bail!("Invalid target path: {}", target.display());
            };
            if name == ".." {
                bail!("Path traversal ('..') is not permitted");
            }
            remainder.push(name);
            if !cur.pop() {
                bail!("Invalid target path: {}", target.display());
            }
        }
    };

    for allowed in allowed_dirs {
        let allowed_path = Path::new(allowed);
        if let Ok(canon_allowed) = std::fs::canonicalize(allowed_path) {
            if canon_target.starts_with(&canon_allowed) {
                return Ok(canon_target);
            }
        }
    }

    bail!(
        "Access denied: '{}' is outside configured allowed_directories.",
        target.display()
    )
}
