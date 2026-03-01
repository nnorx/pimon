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

pub async fn run(port: u16, bind: &str, max_hosts: usize, api_key: Option<String>) -> anyhow::Result<()> {
    let state = AppState {
        store: Arc::new(Mutex::new(HashMap::new())),
        api_key,
        max_hosts,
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

async fn get_all_status(
    State(state): State<AppState>,
) -> Json<Vec<HostMetrics>> {
    let map = state.store.lock().await;
    let mut hosts: Vec<HostMetrics> = map.values().cloned().collect();
    hosts.sort_by(|a, b| a.hostname.cmp(&b.hostname));
    Json(hosts)
}

async fn get_host_status(
    State(state): State<AppState>,
    Path(host): Path<String>,
) -> Result<Json<HostMetrics>, StatusCode> {
    let map = state.store.lock().await;
    map.get(&host)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::{DiskMetrics, LoadAverage};
    use http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_state(api_key: Option<&str>) -> AppState {
        AppState {
            store: Arc::new(Mutex::new(HashMap::new())),
            api_key: api_key.map(String::from),
            max_hosts: 16,
        }
    }

    fn sample_metrics(hostname: &str) -> HostMetrics {
        HostMetrics {
            hostname: hostname.to_string(),
            timestamp: 1000,
            cpu_usage: 25.0,
            memory_used: 1_000_000,
            memory_total: 4_000_000,
            disks: vec![DiskMetrics {
                mount: "/".to_string(),
                used: 10_000_000,
                total: 50_000_000,
            }],
            cpu_temp: Some(45.0),
            load_avg: LoadAverage {
                one: 0.5,
                five: 0.3,
                fifteen: 0.2,
            },
            uptime: 86400,
        }
    }

    #[tokio::test]
    async fn no_auth_allows_all_requests() {
        let app = build_router(test_state(None));

        let resp = app
            .oneshot(
                Request::get("/api/status")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn auth_rejects_missing_key() {
        let app = build_router(test_state(Some("secret")));

        let resp = app
            .oneshot(
                Request::get("/api/status")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn auth_rejects_wrong_key() {
        let app = build_router(test_state(Some("secret")));

        let resp = app
            .oneshot(
                Request::get("/api/status")
                    .header("x-api-key", "wrong")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn auth_accepts_correct_key() {
        let app = build_router(test_state(Some("secret")));

        let resp = app
            .oneshot(
                Request::get("/api/status")
                    .header("x-api-key", "secret")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn ingest_and_retrieve_metrics() {
        let state = test_state(None);
        let metrics = sample_metrics("pi5");

        let app = build_router(state.clone());
        let resp = app
            .oneshot(
                Request::post("/api/metrics")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&metrics).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let app = build_router(state);
        let resp = app
            .oneshot(
                Request::get("/api/status")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let body = resp.into_body().collect().await.unwrap().to_bytes();
        let hosts: Vec<HostMetrics> = serde_json::from_slice(&body).unwrap();
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].hostname, "pi5");
        assert_eq!(hosts[0].cpu_usage, 25.0);
    }

    #[tokio::test]
    async fn get_single_host() {
        let state = test_state(None);
        let metrics = sample_metrics("pi4");

        let app = build_router(state.clone());
        app.oneshot(
            Request::post("/api/metrics")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    serde_json::to_string(&metrics).unwrap(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

        let app = build_router(state.clone());
        let resp = app
            .oneshot(
                Request::get("/api/status/pi4")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let body = resp.into_body().collect().await.unwrap().to_bytes();
        let host: HostMetrics = serde_json::from_slice(&body).unwrap();
        assert_eq!(host.hostname, "pi4");
    }

    #[tokio::test]
    async fn get_unknown_host_returns_404() {
        let app = build_router(test_state(None));

        let resp = app
            .oneshot(
                Request::get("/api/status/nonexistent")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn rejects_oversized_body() {
        let app = build_router(test_state(None));
        let huge_body = "x".repeat(MAX_BODY_SIZE + 1);
        let resp = app
            .oneshot(
                Request::post("/api/metrics")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(huge_body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn rejects_empty_hostname() {
        let app = build_router(test_state(None));
        let resp = app
            .oneshot(
                Request::post("/api/metrics")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&sample_metrics("")).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn rejects_overlong_hostname() {
        let long_name = "a".repeat(MAX_HOSTNAME_LEN + 1);
        let app = build_router(test_state(None));
        let resp = app
            .oneshot(
                Request::post("/api/metrics")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&sample_metrics(&long_name)).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn rejects_hostname_with_invalid_chars() {
        let app = build_router(test_state(None));
        let resp = app
            .oneshot(
                Request::post("/api/metrics")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&sample_metrics("pi5; rm -rf /")).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn rejects_new_host_when_store_full() {
        let state = AppState {
            store: Arc::new(Mutex::new(HashMap::new())),
            api_key: None,
            max_hosts: 2,
        };

        // Fill to capacity
        for name in ["pi3b", "pi4"] {
            let app = build_router(state.clone());
            let resp = app
                .oneshot(
                    Request::post("/api/metrics")
                        .header("content-type", "application/json")
                        .body(axum::body::Body::from(
                            serde_json::to_string(&sample_metrics(name)).unwrap(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK);
        }

        // New host rejected
        let app = build_router(state.clone());
        let resp = app
            .oneshot(
                Request::post("/api/metrics")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&sample_metrics("pi5")).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);

        // Existing host still accepted (update, not insert)
        let app = build_router(state);
        let resp = app
            .oneshot(
                Request::post("/api/metrics")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&sample_metrics("pi3b")).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn status_returns_hosts_sorted() {
        let state = test_state(None);

        for name in ["pi5", "pi3b", "pi4"] {
            let app = build_router(state.clone());
            app.oneshot(
                Request::post("/api/metrics")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::to_string(&sample_metrics(name)).unwrap(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        }

        let app = build_router(state);
        let resp = app
            .oneshot(
                Request::get("/api/status")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        let body = resp.into_body().collect().await.unwrap().to_bytes();
        let hosts: Vec<HostMetrics> = serde_json::from_slice(&body).unwrap();
        let names: Vec<&str> = hosts.iter().map(|h| h.hostname.as_str()).collect();
        assert_eq!(names, vec!["pi3b", "pi4", "pi5"]);
    }
}
