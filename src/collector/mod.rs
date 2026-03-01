use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use tokio::sync::Mutex;

use crate::metrics::HostMetrics;

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<Mutex<HashMap<String, HostMetrics>>>,
    pub api_key: Option<String>,
    pub max_hosts: usize,
    pub stale_secs: u64,
}

const MAX_BODY_SIZE: usize = 16 * 1024; // 16KB

fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/api/metrics", post(ingest_metrics))
        .route("/api/status", get(get_all_status))
        .route("/api/status/{host}", get(get_host_status))
        .layer(DefaultBodyLimit::max(MAX_BODY_SIZE))
        .layer(middleware::from_fn_with_state(state.clone(), auth_middleware))
        .with_state(state)
}

pub async fn run(port: u16, bind: &str, max_hosts: usize, stale_secs: u64, api_key: Option<String>) -> anyhow::Result<()> {
    let state = AppState {
        store: Arc::new(Mutex::new(HashMap::new())),
        api_key,
        max_hosts,
        stale_secs,
    };

    if state.api_key.is_some() {
        eprintln!("API key authentication enabled");
    }

    let app = build_router(state);

    let addr = format!("{bind}:{port}");
    eprintln!("Collector listening on {addr}");

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

async fn auth_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    if let Some(expected) = &state.api_key {
        let provided = req
            .headers()
            .get("x-api-key")
            .and_then(|v| v.to_str().ok());

        match provided {
            Some(key) if key == expected => {}
            _ => return Err(StatusCode::UNAUTHORIZED),
        }
    }

    Ok(next.run(req).await)
}

const MAX_HOSTNAME_LEN: usize = 64;

fn is_valid_hostname(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_HOSTNAME_LEN
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

async fn ingest_metrics(
    State(state): State<AppState>,
    Json(metrics): Json<HostMetrics>,
) -> StatusCode {
    if !is_valid_hostname(&metrics.hostname) {
        return StatusCode::BAD_REQUEST;
    }

    let hostname = metrics.hostname.clone();
    let mut store = state.store.lock().await;

    if !store.contains_key(&hostname) && store.len() >= state.max_hosts {
        return StatusCode::SERVICE_UNAVAILABLE;
    }

    store.insert(hostname, metrics);
    StatusCode::OK
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn evict_stale(store: &mut HashMap<String, HostMetrics>, stale_secs: u64) {
    let cutoff = now_secs().saturating_sub(stale_secs);
    store.retain(|_, m| m.timestamp >= cutoff);
}

async fn get_all_status(
    State(state): State<AppState>,
) -> Json<Vec<HostMetrics>> {
    let mut map = state.store.lock().await;
    evict_stale(&mut map, state.stale_secs);
    let mut hosts: Vec<HostMetrics> = map.values().cloned().collect();
    hosts.sort_by(|a, b| a.hostname.cmp(&b.hostname));
    Json(hosts)
}

async fn get_host_status(
    State(state): State<AppState>,
    Path(host): Path<String>,
) -> Result<Json<HostMetrics>, StatusCode> {
    let mut map = state.store.lock().await;
    evict_stale(&mut map, state.stale_secs);
    map.get(&host)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[cfg(test)]
mod tests;
