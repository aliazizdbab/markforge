use anyhow::Result;
use clap::Parser;
use markforge_core::config::load_shared_mcp_config;
use markforge_core::mcp::http_server::start_http_server;
use markforge_core::mcp::protocol::handle_jsonrpc_message;
use markforge_core::mcp::tools::McpToolContext;
use markforge_core::pipeline::batch::JobManager;
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[derive(Parser, Debug)]
#[command(
    name = "markforge-mcp",
    version,
    about = "MarkForge standalone local MCP server (stdio & HTTP/SSE)"
)]
struct Cli {
    /// Run in Streamable HTTP/SSE server mode instead of stdio
    #[arg(long)]
    http: bool,

    /// Bind host when --http is enabled
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// Bind port when --http is enabled
    #[arg(long, default_value_t = 3847)]
    port: u16,

    /// Bearer token (required when --host is not localhost)
    #[arg(long)]
    token: Option<String>,

    /// Allowed directories whitelist (can be repeated)
    #[arg(long = "allow-dir")]
    allow_dirs: Vec<String>,

    /// Default output directory
    #[arg(long)]
    output_dir: Option<String>,

    /// Enable local AI enhancement (Ollama/LM Studio)
    #[arg(long)]
    local_ai: bool,

    /// Optional local AI endpoint (must be localhost / 127.0.0.1)
    #[arg(long)]
    local_ai_endpoint: Option<String>,

    /// Optional local AI vision model
    #[arg(long)]
    vision_model: Option<String>,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();
    let mut cfg = load_shared_mcp_config();

    if !cli.allow_dirs.is_empty() {
        for d in cli.allow_dirs {
            let resolved = PathBuf::from(&d);
            let s = resolved.to_string_lossy().to_string();
            if !cfg.allowed_directories.contains(&s) {
                cfg.allowed_directories.push(s);
            }
        }
    }

    if let Some(od) = cli.output_dir {
        cfg.default_output_dir = Some(od);
    }
    if cli.local_ai {
        cfg.local_ai.enabled = true;
    }
    if let Some(ep) = cli.local_ai_endpoint {
        cfg.local_ai.endpoint = ep;
    }
    if let Some(vm) = cli.vision_model {
        cfg.local_ai.vision_model = Some(vm);
    }

    let job_manager = JobManager::new();

    if cli.http {
        cfg.host = cli.host;
        cfg.port = cli.port;
        if let Some(tok) = cli.token {
            cfg.require_auth = true;
            cfg.bearer_token = tok;
        }
        let ctx = McpToolContext::new(cfg, job_manager);
        let srv = start_http_server(ctx).await?;
        let status = srv.status();
        eprintln!(
            "MarkForge MCP HTTP server listening on {} (SSE: {})",
            status.endpoint_mcp, status.endpoint_sse
        );
        tokio::signal::ctrl_c().await?;
        srv.stop();
        return Ok(());
    }

    // Stdio JSON-RPC loop
    let ctx = McpToolContext::new(cfg, job_manager);
    let stdin = tokio::io::stdin();
    let mut stdout = tokio::io::stdout();
    let mut lines = BufReader::new(stdin).lines();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim().trim_start_matches('\u{FEFF}');
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_jsonrpc_message(trimmed, &ctx, "stdio").await {
            let serialized = serde_json::to_string(&resp)?;
            stdout.write_all(serialized.as_bytes()).await?;
            stdout.write_all(b"\n").await?;
            stdout.flush().await?;
        }
    }

    Ok(())
}
