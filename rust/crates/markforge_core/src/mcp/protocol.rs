use crate::mcp::tools::{McpToolContext, ToolExecution};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Instant;

#[derive(Debug, Clone, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonRpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl JsonRpcResponse {
    pub fn ok(id: Option<Value>, result: Value) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: Option<Value>, code: i32, message: impl Into<String>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
                data: None,
            }),
        }
    }
}

pub async fn handle_jsonrpc_message(
    raw: &str,
    ctx: &McpToolContext,
    transport: &str,
) -> Option<JsonRpcResponse> {
    let start = Instant::now();
    let cleaned = raw.trim().trim_start_matches('\u{FEFF}');
    let req: JsonRpcRequest = match serde_json::from_str(cleaned) {
        Ok(r) => r,
        Err(e) => {
            ctx.record_log(
                transport,
                "parse_error",
                None,
                "error",
                &format!("Invalid JSON: {}", e),
                start.elapsed().as_millis() as u64,
            );
            return Some(JsonRpcResponse::err(None, -32700, format!("Parse error: {}", e)));
        }
    };

    // Notifications (no id) do not get a response
    if req.id.is_none() && req.method.starts_with("notifications/") {
        ctx.record_log(
            transport,
            &req.method,
            None,
            "ok",
            "notification received",
            start.elapsed().as_millis() as u64,
        );
        return None;
    }

    let id = req.id.clone();
    let resp = match req.method.as_str() {
        "initialize" => {
            let requested_ver = req
                .params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-03-26");
            let negotiated = if requested_ver == "2024-11-05" {
                "2024-11-05"
            } else {
                "2025-03-26"
            };
            ctx.record_log(
                transport,
                "initialize",
                None,
                "ok",
                &format!("negotiated {}", negotiated),
                start.elapsed().as_millis() as u64,
            );
            JsonRpcResponse::ok(
                id,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": {
                            "listChanged": false
                        }
                    },
                    "serverInfo": {
                        "name": "MarkForge",
                        "version": crate::VERSION
                    },
                    "instructions": "MarkForge local Document-to-Markdown MCP server. All OCR and AI processing runs strictly locally on this device."
                }),
            )
        }
        "ping" => {
            ctx.record_log(transport, "ping", None, "ok", "pong", start.elapsed().as_millis() as u64);
            JsonRpcResponse::ok(id, json!({}))
        }
        "tools/list" => {
            ctx.record_log(
                transport,
                "tools/list",
                None,
                "ok",
                "listed 8 tools",
                start.elapsed().as_millis() as u64,
            );
            JsonRpcResponse::ok(id, json!({ "tools": tool_definitions() }))
        }
        "tools/call" => {
            let tool_name = req
                .params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let args = req.params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            if tool_name.is_empty() {
                ctx.record_log(
                    transport,
                    "tools/call",
                    None,
                    "error",
                    "Missing tool name",
                    start.elapsed().as_millis() as u64,
                );
                return Some(JsonRpcResponse::err(id, -32602, "Missing tool name"));
            }

            let exec: ToolExecution = ctx.execute_tool(&tool_name, args).await;
            let status = if exec.is_error { "error" } else { "ok" };
            ctx.record_log(
                transport,
                "tools/call",
                Some(&tool_name),
                status,
                &exec.summary,
                start.elapsed().as_millis() as u64,
            );

            JsonRpcResponse::ok(
                id,
                json!({
                    "content": [
                        {
                            "type": "text",
                            "text": exec.text
                        }
                    ],
                    "isError": exec.is_error
                }),
            )
        }
        other => {
            ctx.record_log(
                transport,
                other,
                None,
                "error",
                "Method not found",
                start.elapsed().as_millis() as u64,
            );
            JsonRpcResponse::err(id, -32601, format!("Method not found: {}", other))
        }
    };

    Some(resp)
}

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "convert_file",
            "description": "Convert a single document (DOCX, XLSX, XLS, CSV, PDF including scanned PDFs, PNG/JPG/WEBP/TIFF/BMP images, TXT, RTF, HTML) into Markdown locally.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Absolute path to the input document" },
                    "output_mode": { "type": "string", "enum": ["mirrored", "side_by_side", "merged_knowledge_base"], "default": "mirrored" },
                    "output_dir": { "type": "string", "description": "Target output folder when output_mode is mirrored" },
                    "write_to_disk": { "type": "boolean", "default": true },
                    "use_ocr": { "type": "boolean", "default": true },
                    "use_local_ai": { "type": "boolean", "default": false },
                    "include_frontmatter": { "type": "boolean", "default": true },
                    "extract_images": { "type": "boolean", "default": true },
                    "return_content": { "type": "boolean", "default": true }
                },
                "required": ["path"]
            }
        },
        {
            "name": "convert_batch",
            "description": "Convert multiple documents in one batch job, optionally merging all outputs into a single Knowledge Base Markdown file.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "List of input file paths" },
                    "output_mode": { "type": "string", "enum": ["mirrored", "side_by_side", "merged_knowledge_base"], "default": "mirrored" },
                    "output_dir": { "type": "string" },
                    "merged_filename": { "type": "string", "default": "knowledge_base.md" },
                    "use_ocr": { "type": "boolean", "default": true },
                    "use_local_ai": { "type": "boolean", "default": false },
                    "skip_unchanged": { "type": "boolean", "default": true },
                    "wait": { "type": "boolean", "default": true }
                },
                "required": ["paths"]
            }
        },
        {
            "name": "scan_folder",
            "description": "Recursively scan a folder and convert all supported documents (Word, Excel, PDF, Images, Notes) to Markdown, preserving directory structure or merging into a single knowledge base.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "folder_path": { "type": "string", "description": "Folder to scan" },
                    "recursive": { "type": "boolean", "default": true },
                    "output_mode": { "type": "string", "enum": ["mirrored", "side_by_side", "merged_knowledge_base"], "default": "mirrored" },
                    "output_dir": { "type": "string" },
                    "merged_filename": { "type": "string", "default": "knowledge_base.md" },
                    "skip_unchanged": { "type": "boolean", "default": true },
                    "use_ocr": { "type": "boolean", "default": true },
                    "use_local_ai": { "type": "boolean", "default": false },
                    "wait": { "type": "boolean", "default": true }
                },
                "required": ["folder_path"]
            }
        },
        {
            "name": "get_job_status",
            "description": "Check progress and per-file status of an asynchronous batch or folder-scan conversion job.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" }
                },
                "required": ["job_id"]
            }
        },
        {
            "name": "list_supported_formats",
            "description": "List all document, spreadsheet, PDF, image, and note extensions supported by MarkForge.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "get_engine_status",
            "description": "Check MarkForge version, offline OCR availability, installed language packs, and detected local AI models (Ollama, LM Studio, llama.cpp).",
            "inputSchema": {
                "type": "object",
                "properties": {}
            }
        },
        {
            "name": "read_converted_markdown",
            "description": "Read a converted Markdown file in line-paginated chunks.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "offset_lines": { "type": "integer", "default": 0 },
                    "limit_lines": { "type": "integer", "default": 200 }
                },
                "required": ["path"]
            }
        },
        {
            "name": "search_converted_docs",
            "description": "Search converted Markdown files inside an allowed directory for a keyword or phrase.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "directory": { "type": "string" },
                    "query": { "type": "string" },
                    "max_results": { "type": "integer", "default": 20 }
                },
                "required": ["directory", "query"]
            }
        }
    ])
}
