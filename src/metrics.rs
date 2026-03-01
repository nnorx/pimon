use serde::{Deserialize, Serialize};
use sysinfo::{Disks, System};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostMetrics {
    pub hostname: String,
    pub timestamp: u64,
    pub cpu_usage: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub disks: Vec<DiskMetrics>,
    pub cpu_temp: Option<f32>,
    pub load_avg: LoadAverage,
    pub uptime: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskMetrics {
    pub mount: String,
    pub used: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoadAverage {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
}

pub fn collect() -> HostMetrics {
    let mut sys = System::new();
    sys.refresh_cpu_usage();
    sys.refresh_memory();

    let hostname = gethostname::gethostname()
        .to_string_lossy()
        .into_owned();

    let cpu_usage = sys.global_cpu_usage();
    let memory_used = sys.used_memory();
    let memory_total = sys.total_memory();

    let disks_info = Disks::new_with_refreshed_list();
    let disks: Vec<DiskMetrics> = disks_info
        .iter()
        .map(|d| DiskMetrics {
            mount: d.mount_point().to_string_lossy().into_owned(),
            used: d.total_space() - d.available_space(),
            total: d.total_space(),
        })
        .collect();

    let components = sysinfo::Components::new_with_refreshed_list();
    let cpu_temp = components
        .iter()
        .find(|c| {
            let label = c.label().to_lowercase();
            label.contains("cpu") || label.contains("soc") || label.contains("thermal")
        })
        .and_then(|c| c.temperature())
        .filter(|&t| t > 0.0);

    let load = System::load_average();
    let load_avg = LoadAverage {
        one: load.one,
        five: load.five,
        fifteen: load.fifteen,
    };

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    HostMetrics {
        hostname,
        timestamp,
        cpu_usage,
        memory_used,
        memory_total,
        disks,
        cpu_temp,
        load_avg,
        uptime: System::uptime(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_returns_valid_metrics() {
        let m = collect();
        assert!(!m.hostname.is_empty());
        assert!(m.memory_total > 0);
        assert!(m.timestamp > 0);
    }

    #[test]
    fn metrics_serialize_roundtrip() {
        let m = collect();
        let json = serde_json::to_string(&m).unwrap();
        let deserialized: HostMetrics = serde_json::from_str(&json).unwrap();
        assert_eq!(m.hostname, deserialized.hostname);
        assert_eq!(m.memory_total, deserialized.memory_total);
    }
}
