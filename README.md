# pimon

Lightweight monitoring agent for a Raspberry Pi fleet. A single binary with three modes:

- **agent** — collects system metrics and pushes them to a collector
- **collect** — HTTP server that receives and stores metrics from agents
- **status** — CLI tool to query the collector and display fleet health

## Architecture

```
┌───────────┐     POST /api/metrics     ┌───────────┐     GET /api/status   ┌─────────┐
│ Agent     │ ────────────────────────► │ Collector │ ◄──────────────────── │  Status │
│ (each Pi) │                           │ (one Pi)  │                       │  (CLI)  │
└───────────┘                           └───────────┘                       └─────────┘
```

Agents push metrics on an interval. The collector stores the latest snapshot per host in memory. Stale entries are evicted automatically.

## Metrics

- CPU usage (%)
- Memory (used / total)
- Disk usage (per mount)
- CPU temperature
- Load averages (1, 5, 15 min)
- System uptime

## Usage

```
# Start collector on one Pi
pimon collect --port 8080 --bind 0.0.0.0

# Start agent on each Pi
pimon agent --collector-url http://192.168.86.49:8080 --interval 10

# Query fleet status
pimon status --collector-url http://192.168.86.49:8080

# Query a specific host
pimon status --collector-url http://192.168.86.49:8080 pi4
```

## Configuration

All flags can also be set in `~/.config/pimon/config.toml`:

```toml
collector_url = "http://192.168.86.49:8080"
port = 8080
bind = "0.0.0.0"
interval = 10
max_hosts = 16
stale_secs = 120
```

API key auth is available via `--api-key` or `PIMON_API_KEY` env var.

## Building

```
cargo build --release
```

Cross-compile for ARM:

```
cargo build --release --target aarch64-unknown-linux-gnu
```

## Testing

```
cargo test
```
