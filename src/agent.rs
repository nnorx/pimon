use std::time::Duration;

use crate::metrics;

pub async fn run(collector_url: &str, interval: u64, api_key: Option<&str>) {
    let client = reqwest::Client::new();
    let url = format!("{collector_url}/api/metrics");

    eprintln!(
        "Agent started — pushing to {url} every {interval}s"
    );

    let mut ticker = tokio::time::interval(Duration::from_secs(interval));

    loop {
        ticker.tick().await;

        let m = metrics::collect();
        let mut req = client.post(&url).json(&m);
        if let Some(key) = api_key {
            req = req.header("x-api-key", key);
        }
        match req.send().await {
            Ok(resp) if resp.status().is_success() => {}
            Ok(resp) => {
                eprintln!("Collector responded with {}", resp.status());
            }
            Err(e) => {
                eprintln!("Failed to push metrics: {e}");
            }
        }
    }
}
