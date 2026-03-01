use std::collections::HashMap;
use std::sync::Arc;

use axum::http::StatusCode;
use http::Request;
use http_body_util::BodyExt;
use tokio::sync::Mutex;
use tower::ServiceExt;

use super::*;
use crate::metrics::{DiskMetrics, HostMetrics, LoadAverage};

fn test_state(api_key: Option<&str>) -> AppState {
    AppState {
        store: Arc::new(Mutex::new(HashMap::new())),
        api_key: api_key.map(String::from),
        max_hosts: 16,
        stale_secs: 3600,
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn sample_metrics(hostname: &str) -> HostMetrics {
    HostMetrics {
        hostname: hostname.to_string(),
        timestamp: now_secs(),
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
        stale_secs: 3600,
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

#[tokio::test]
async fn stale_host_evicted_from_status() {
    let state = AppState {
        store: Arc::new(Mutex::new(HashMap::new())),
        api_key: None,
        max_hosts: 16,
        stale_secs: 60,
    };

    // Insert one fresh and one stale host directly into the store
    {
        let mut store = state.store.lock().await;
        let mut fresh = sample_metrics("pi5");
        fresh.timestamp = now_secs();
        store.insert("pi5".to_string(), fresh);

        let mut stale = sample_metrics("pi3b");
        stale.timestamp = now_secs() - 120; // 2 minutes old
        store.insert("pi3b".to_string(), stale);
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
    assert_eq!(resp.status(), StatusCode::OK);

    let body = resp.into_body().collect().await.unwrap().to_bytes();
    let hosts: Vec<HostMetrics> = serde_json::from_slice(&body).unwrap();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].hostname, "pi5");
}

#[tokio::test]
async fn stale_single_host_returns_404() {
    let state = AppState {
        store: Arc::new(Mutex::new(HashMap::new())),
        api_key: None,
        max_hosts: 16,
        stale_secs: 60,
    };

    {
        let mut store = state.store.lock().await;
        let mut stale = sample_metrics("pi4");
        stale.timestamp = now_secs() - 120;
        store.insert("pi4".to_string(), stale);
    }

    let app = build_router(state);
    let resp = app
        .oneshot(
            Request::get("/api/status/pi4")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}
