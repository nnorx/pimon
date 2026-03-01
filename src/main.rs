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
async fn main() {
    let cli = Cli::parse();
    let cfg = Config::load();

    match cli.command {
        Command::Agent {
            collector_url,
            interval,
            api_key,
        } => {
            let url = if collector_url == "http://localhost:8080" {
                cfg.collector_url.unwrap_or(collector_url)
            } else {
                collector_url
            };
            let interval = if interval == 10 {
                cfg.interval.unwrap_or(interval)
            } else {
                interval
            };
            if interval == 0 {
                eprintln!("Error: interval must be at least 1 second");
                std::process::exit(1);
            }
            let api_key = api_key.or(cfg.api_key);
            agent::run(&url, interval, api_key.as_deref()).await;
        }
        Command::Collect { port, bind, max_hosts, api_key } => {
            let port = if port == 8080 {
                cfg.port.unwrap_or(port)
            } else {
                port
            };
            let bind = if bind == "127.0.0.1" {
                cfg.bind.unwrap_or(bind)
            } else {
                bind
            };
            let max_hosts = if max_hosts == 16 {
                cfg.max_hosts.unwrap_or(max_hosts)
            } else {
                max_hosts
            };
            let api_key = api_key.or(cfg.api_key);
            collector::run(port, &bind, max_hosts, api_key).await;
        }
        Command::Status {
            collector_url,
            host,
            api_key,
        } => {
            let url = if collector_url == "http://localhost:8080" {
                cfg.collector_url.unwrap_or(collector_url)
            } else {
                collector_url
            };
            let api_key = api_key.or(cfg.api_key);
            display::show_status(&url, host.as_deref(), api_key.as_deref()).await;
        }
    }
}
