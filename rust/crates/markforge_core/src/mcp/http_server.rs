use crate::mcp::protocol::handle_jsonrpc_message;
use crate::mcp::tools::McpToolContext;
use crate::types::McpStatus;
use anyhow::{anyhow, Context, Result};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::stream::Stream;
use serde_json::json;
use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, oneshot};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

#[derive(Clone)]
struct ServerState {
    ctx: McpToolContext,
    sse_tx: broadcast::Sender<String>,
    active_requests: Arc<AtomicUsize>,
    total_requests: Arc<AtomicU64>,
}

pub struct RunningHttpServer {
    pub host: String,
    pub port: u16,
    pub auth_enabled: bool,
    active_requests: Arc<AtomicUsize>,
    total_requests: Arc<AtomicU64>,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl RunningHttpServer {
    pub fn status(&self) -> McpStatus {
        let display_host = if self.host == "0.0.0.0" {
            "127.0.0.1"
        } else {
            &self.host
        };
        McpStatus {
            running: true,
            host: self.host.clone(),
            port: self.port,
            endpoint_mcp: format!("http://{}:{}/mcp", display_host, self.port),
            endpoint_sse: format!("http://{}:{}/sse", display_host, self.port),
            auth_enabled: self.auth_enabled,
            active_requests: self.active_requests.load(Ordering::Relaxed),
            total_requests: self.total_requests.load(Ordering::Relaxed),
        }
    }

    pub fn stop(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

pub async fn start_http_server(ctx: McpToolContext) -> Result<RunningHttpServer> {
    let cfg = ctx.get_config();
    let is_lan = cfg.host != "127.0.0.1" && cfg.host != "localhost" && cfg.host != "::1";
    let auth_enabled = cfg.require_auth || is_lan;

    if auth_enabled && cfg.bearer_token.trim().is_empty() {
        return Err(anyhow!(
            "Security guard: Bearer token is required when MCP server is exposed beyond localhost."
        ));
    }

    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port)
        .parse()
        .with_context(|| format!("Invalid bind address {}:{}", cfg.host, cfg.port))?;

    let (sse_tx, _) = broadcast::channel::<String>(64);
    let active_requests = Arc::new(AtomicUsize::new(0));
    let total_requests = Arc::new(AtomicU64::new(0));

    let state = ServerState {
        ctx,
        sse_tx,
        active_requests: active_requests.clone(),
        total_requests: total_requests.clone(),
    };

    let app = Router::new()
        .route("/health", get(health_handler))
        .route("/mcp", post(mcp_streamable_handler))
        .route("/sse", get(sse_handler))
        .route("/messages", post(sse_message_handler))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .with_context(|| format!("Failed to bind MCP HTTP server to {}", addr))?;
    let bound_port = listener.local_addr()?.port();

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    Ok(RunningHttpServer {
        host: cfg.host,
        port: bound_port,
        auth_enabled,
        active_requests,
        total_requests,
        shutdown_tx: Some(shutdown_tx),
    })
}

fn check_auth(headers: &HeaderMap, state: &ServerState) -> bool {
    let cfg = state.ctx.get_config();
    let is_lan = cfg.host != "127.0.0.1" && cfg.host != "localhost" && cfg.host != "::1";
    if !(cfg.require_auth || is_lan) {
        return true;
    }
    let expected = format!("Bearer {}", cfg.bearer_token.trim());
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(|val| val.trim() == expected)
        .unwrap_or(false)
}

async fn health_handler(State(state): State<ServerState>) -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "server": "MarkForge MCP",
        "version": crate::VERSION,
        "total_requests": state.total_requests.load(Ordering::Relaxed)
    }))
}

async fn mcp_streamable_handler(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: String,
) -> Response {
    if !check_auth(&headers, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Unauthorized: invalid or missing Bearer token"})),
        )
            .into_response();
    }

    state.active_requests.fetch_add(1, Ordering::Relaxed);
    state.total_requests.fetch_add(1, Ordering::Relaxed);

    let resp = handle_jsonrpc_message(&body, &state.ctx, "http").await;
    state.active_requests.fetch_sub(1, Ordering::Relaxed);

    match resp {
        Some(r) => (StatusCode::OK, Json(r)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

async fn sse_handler(
    State(state): State<ServerState>,
    headers: HeaderMap,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, StatusCode> {
    if !check_auth(&headers, &state) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let rx = state.sse_tx.subscribe();
    let endpoint_event = tokio_stream::once(Ok(Event::default()
        .event("endpoint")
        .data("/messages")));

    let stream = BroadcastStream::new(rx).filter_map(|res| match res {
        Ok(msg) => Some(Ok(Event::default().event("message").data(msg))),
        Err(_) => None,
    });

    Ok(Sse::new(endpoint_event.chain(stream)).keep_alive(KeepAlive::default()))
}

async fn sse_message_handler(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: String,
) -> Response {
    if !check_auth(&headers, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({"error": "Unauthorized"})),
        )
            .into_response();
    }

    state.active_requests.fetch_add(1, Ordering::Relaxed);
    state.total_requests.fetch_add(1, Ordering::Relaxed);

    let resp = handle_jsonrpc_message(&body, &state.ctx, "sse").await;
    state.active_requests.fetch_sub(1, Ordering::Relaxed);

    if let Some(r) = resp {
        if let Ok(serialized) = serde_json::to_string(&r) {
            let _ = state.sse_tx.send(serialized);
        }
        (StatusCode::ACCEPTED, Json(r)).into_response()
    } else {
        StatusCode::ACCEPTED.into_response()
    }
}
