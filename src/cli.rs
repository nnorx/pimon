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
        #[arg(long)]
        collector_url: Option<String>,

        /// Collection interval in seconds
        #[arg(long)]
        interval: Option<u64>,

        /// API key for authenticating with the collector
        #[arg(long, env = "PIMON_API_KEY")]
        api_key: Option<String>,
    },

    /// Run the metric collector server
    Collect {
        /// Port to listen on
        #[arg(long)]
        port: Option<u16>,

        /// Address to bind to (use 0.0.0.0 to listen on all interfaces)
        #[arg(long)]
        bind: Option<String>,

        /// Maximum number of unique hosts to track
        #[arg(long)]
        max_hosts: Option<usize>,

        /// Seconds without an update before a host is evicted
        #[arg(long)]
        stale_secs: Option<u64>,

        /// API key required for clients to authenticate (if unset, no auth)
        #[arg(long, env = "PIMON_API_KEY")]
        api_key: Option<String>,
    },

    /// Query fleet status from the collector
    Status {
        /// Collector URL to query
        #[arg(long)]
        collector_url: Option<String>,

        /// Specific hostname to query (omit for all hosts)
        host: Option<String>,

        /// API key for authenticating with the collector
        #[arg(long, env = "PIMON_API_KEY")]
        api_key: Option<String>,
    },
}
