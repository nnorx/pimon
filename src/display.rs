use crate::metrics::HostMetrics;

pub async fn show_status(collector_url: &str, host: Option<&str>, api_key: Option<&str>) -> anyhow::Result<()> {
    let url = match host {
        Some(h) => format!("{collector_url}/api/status/{h}"),
        None => format!("{collector_url}/api/status"),
    };

    let client = reqwest::Client::new();
    let mut req = client.get(&url);
    if let Some(key) = api_key {
        req = req.header("x-api-key", key);
    }
    let resp = req.send().await?;

    if !resp.status().is_success() {
        if resp.status().as_u16() == 404 {
            if let Some(h) = host {
                anyhow::bail!("Host '{h}' not found");
            } else {
                anyhow::bail!("No hosts reporting");
            }
        } else {
            anyhow::bail!("Collector responded with {}", resp.status());
        }
    }

    match host {
        Some(_) => {
            let m: HostMetrics = resp.json().await?;
            print_detailed(&m);
        }
        None => {
            let hosts: Vec<HostMetrics> = resp.json().await?;
            if hosts.is_empty() {
                println!("No hosts reporting yet.");
                return Ok(());
            }
            print_table(&hosts);
        }
    }
    Ok(())
}

fn print_table(hosts: &[HostMetrics]) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    println!(
        "{:<12} {:>5} {:>12} {:>12} {:>6} {:>14} {:>10} {:>6}",
        "HOST", "CPU", "MEM", "DISK", "TEMP", "LOAD", "UPTIME", "SEEN"
    );

    for m in hosts {
        let disk = primary_disk(m);
        let age = now.saturating_sub(m.timestamp);
        let mem = format!("{}/{}", format_bytes(m.memory_used), format_bytes(m.memory_total));
        let dsk = disk
            .map(|d| format!("{}/{}", format_bytes(d.0), format_bytes(d.1)))
            .unwrap_or_else(|| "-".into());
        println!(
            "{:<12} {:>4.0}% {:>11} {:>12} {:>5} {:>14} {:>10} {:>6}",
            m.hostname,
            m.cpu_usage,
            mem,
            dsk,
            m.cpu_temp
                .map(|t| format!("{t:.0}\u{00B0}C"))
                .unwrap_or_else(|| "-".into()),
            format!(
                "{:.1}/{:.1}/{:.1}",
                m.load_avg.one, m.load_avg.five, m.load_avg.fifteen
            ),
            format_uptime(m.uptime),
            format_age(age),
        );
    }
}

fn print_detailed(m: &HostMetrics) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let age = now.saturating_sub(m.timestamp);

    println!("Host:        {}", m.hostname);
    println!("Last seen:   {} ago", format_age(age));
    println!("CPU:         {:.1}%", m.cpu_usage);
    println!(
        "Memory:      {} / {}  ({:.1}%)",
        format_bytes(m.memory_used),
        format_bytes(m.memory_total),
        (m.memory_used as f64 / m.memory_total as f64) * 100.0
    );
    println!(
        "Temperature: {}",
        m.cpu_temp
            .map(|t| format!("{t:.1}\u{00B0}C"))
            .unwrap_or_else(|| "N/A".into())
    );
    println!(
        "Load:        {:.2} / {:.2} / {:.2}",
        m.load_avg.one, m.load_avg.five, m.load_avg.fifteen
    );
    println!("Uptime:      {}", format_uptime(m.uptime));

    if !m.disks.is_empty() {
        println!("\nDisks:");
        for d in &m.disks {
            let pct = if d.total > 0 {
                (d.used as f64 / d.total as f64) * 100.0
            } else {
                0.0
            };
            println!(
                "  {:<20} {} / {}  ({:.1}%)",
                d.mount,
                format_bytes(d.used),
                format_bytes(d.total),
                pct
            );
        }
    }
}

fn primary_disk(m: &HostMetrics) -> Option<(u64, u64)> {
    m.disks
        .iter()
        .find(|d| d.mount == "/")
        .or(m.disks.first())
        .map(|d| (d.used, d.total))
}

fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;

    if bytes >= TB {
        format!("{:.1}T", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.1}G", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.0}M", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.0}K", bytes as f64 / KB as f64)
    } else {
        format!("{bytes}B")
    }
}

fn format_age(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else {
        format!("{}h", secs / 3600)
    }
}

fn format_uptime(secs: u64) -> String {
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;

    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_bytes() {
        assert_eq!(format_bytes(500), "500B");
        assert_eq!(format_bytes(1024), "1K");
        assert_eq!(format_bytes(1_500_000), "1M");
        assert_eq!(format_bytes(2_500_000_000), "2.3G");
        assert_eq!(format_bytes(1_500_000_000_000), "1.4T");
    }

    #[test]
    fn test_format_uptime() {
        assert_eq!(format_uptime(120), "2m");
        assert_eq!(format_uptime(3700), "1h 1m");
        assert_eq!(format_uptime(90000), "1d 1h");
    }
}
