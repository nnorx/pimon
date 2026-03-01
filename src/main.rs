mod agent;
mod cli;
mod collector;
mod config;
mod display;
mod metrics;

use clap::Parser;
use cli::{Cli, Command};
use config::Config;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let cfg = Config::load();

    match cli.command {
        Command::Agent {
            collector_url,
            interval,
            api_key,
        } => {
            let url = collector_url
                .or(cfg.collector_url)
                .unwrap_or_else(|| "http://localhost:8080".to_string());
            let interval = interval.or(cfg.interval).unwrap_or(10);
            anyhow::ensure!(interval > 0, "interval must be at least 1 second");
            let api_key = api_key.or(cfg.api_key);
            agent::run(&url, interval, api_key.as_deref()).await;
        }
        Command::Collect { port, bind, max_hosts, stale_secs, api_key } => {
            let port = port.or(cfg.port).unwrap_or(8080);
            let bind = bind
                .or(cfg.bind)
                .unwrap_or_else(|| "127.0.0.1".to_string());
            let max_hosts = max_hosts.or(cfg.max_hosts).unwrap_or(16);
            let stale_secs = stale_secs.or(cfg.stale_secs).unwrap_or(120);
            let api_key = api_key.or(cfg.api_key);
            collector::run(port, &bind, max_hosts, stale_secs, api_key).await?;
        }
        Command::Status {
            collector_url,
            host,
            api_key,
        } => {
            let url = collector_url
                .or(cfg.collector_url)
                .unwrap_or_else(|| "http://localhost:8080".to_string());
            let api_key = api_key.or(cfg.api_key);
            display::show_status(&url, host.as_deref(), api_key.as_deref()).await?;
        }
    }
    Ok(())
}
