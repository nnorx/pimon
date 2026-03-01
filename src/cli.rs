use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "pimon", about = "Lightweight monitoring agent for Raspberry Pi fleets")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Run the monitoring agent, pushing metrics to a collector
    Agent {
        /// Collector URL to push metrics to
        #[arg(long, default_value = "http://localhost:8080")]
        collector_url: String,

        /// Collection interval in seconds
        #[arg(long, default_value_t = 10)]
        interval: u64,

        /// API key for authenticating with the collector
        #[arg(long, env = "PIMON_API_KEY")]
        api_key: Option<String>,
    },

    /// Run the metric collector server
    Collect {
        /// Port to listen on
        #[arg(long, default_value_t = 8080)]
        port: u16,

        /// Address to bind to (use 0.0.0.0 to listen on all interfaces)
        #[arg(long, default_value = "127.0.0.1")]
        bind: String,

        /// Maximum number of unique hosts to track
        #[arg(long, default_value_t = 16)]
        max_hosts: usize,

        /// API key required for clients to authenticate (if unset, no auth)
        #[arg(long, env = "PIMON_API_KEY")]
        api_key: Option<String>,
    },

    /// Query fleet status from the collector
    Status {
        /// Collector URL to query
        #[arg(long, default_value = "http://localhost:8080")]
        collector_url: String,

        /// Specific hostname to query (omit for all hosts)
        host: Option<String>,

        /// API key for authenticating with the collector
        #[arg(long, env = "PIMON_API_KEY")]
        api_key: Option<String>,
    },
}
