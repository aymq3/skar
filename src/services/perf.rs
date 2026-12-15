use crate::config::WidgetKind;
use crate::platform;
use crate::state::{AppStateHandle, DiskUsage};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};
use sysinfo::{Components, CpuRefreshKind, Disks, MemoryRefreshKind, Networks, RefreshKind, System};

fn shorten_cpu_brand(raw: &str) -> String {
    let cleaned = raw
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("CPU ", "")
        .replace("Processor", "");
    let trimmed = cleaned.split('@').next().unwrap_or(&cleaned).trim();
    let collapsed: Vec<&str> = trimmed.split_whitespace().collect();
    let s = collapsed.join(" ");
    if s.is_empty() {
        "System CPU".into()
    } else {
        s.chars().take(28).collect()
    }
}

fn read_cpu_temp_c(components: &mut Components) -> Option<f32> {
    components.refresh(true);

    // 1. Direct Linux hwmon priority scan (coretemp, k10temp, zenpower, cpu_thermal, acpitz)
    #[cfg(target_os = "linux")]
    {
        if let Ok(entries) = std::fs::read_dir("/sys/class/hwmon") {
            let mut best_priority = 99usize;
            let mut best_temp: Option<f32> = None;
            let drivers = ["coretemp", "k10temp", "zenpower", "cpu_thermal", "acpitz"];
            for entry in entries.flatten() {
                let p = entry.path();
                let name = std::fs::read_to_string(p.join("name"))
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase();
                if let Some(prio) = drivers.iter().position(|&d| name == d) {
                    if prio < best_priority {
                        if let Ok(raw) = std::fs::read_to_string(p.join("temp1_input")) {
                            if let Ok(mc) = raw.trim().parse::<f32>() {
                                let c = mc / 1000.0;
                                if (5.0..125.0).contains(&c) {
                                    best_priority = prio;
                                    best_temp = Some(c);
                                }
                            }
                        }
                    }
                }
            }
            if best_temp.is_some() {
                return best_temp;
            }
        }
    }

    // 2. Cross-platform sysinfo::Components fallback (Linux & Windows)
    #[cfg(not(windows))]
    let mut fallback = None;
    for comp in components.list() {
        let lbl = comp.label().to_lowercase();
        let Some(t) = comp.temperature() else {
            continue;
        };
        if !(5.0..125.0).contains(&t) {
            continue;
        }
        if lbl.contains("package") || lbl.contains("tctl") || lbl.contains("cpu") || lbl.contains("core 0") {
            return Some(t);
        }
        #[cfg(not(windows))]
        if fallback.is_none() {
            fallback = Some(t);
        }
    }
    #[cfg(windows)]
    return platform::telemetry_windows::cpu_temperature();
    #[cfg(not(windows))]
    fallback
}

pub fn spawn_perf_service(state: AppStateHandle) {
    thread::Builder::new()
        .name("perf-telemetry".into())
        .spawn(move || {
            let mut sys = System::new_with_specifics(
                RefreshKind::nothing()
                    .with_cpu(CpuRefreshKind::everything())
                    .with_memory(MemoryRefreshKind::everything()),
            );
            let mut components = Components::new_with_refreshed_list();
            let mut networks = Networks::new_with_refreshed_list();
            let mut sys_disks = Disks::new();
            let mut last_disk_refresh: Option<Instant> = None;
            let mut last_network_sample = Instant::now();
            let cpu_name = sys
                .cpus()
                .first()
                .map(|c| shorten_cpu_brand(c.brand()))
                .unwrap_or_else(|| "System CPU".into());

            if let Ok(mut st) = state.lock() {
                st.perf.cpu_name = cpu_name;
            }

            let mut last_fired: HashMap<String, Instant> = HashMap::new();
            let mut tick: u64 = 0;

            loop {
                sys.refresh_cpu_usage();
                sys.refresh_memory();

                let cpu_pct = sys.global_cpu_usage();
                let ram_used_gb = sys.used_memory() as f32 / (1024.0 * 1024.0 * 1024.0);
                let ram_total_gb = (sys.total_memory() as f32 / (1024.0 * 1024.0 * 1024.0)).max(0.1);

                let (gpu_opt, cpu_temp_opt) = if tick.is_multiple_of(2) {
                    (
                        Some(platform::query_gpu_telemetry()),
                        Some(read_cpu_temp_c(&mut components)),
                    )
                } else {
                    (None, None)
                };
                tick = tick.wrapping_add(1);

                let now = Instant::now();
                networks.refresh(true);
                let elapsed = now.duration_since(last_network_sample).as_secs_f64().max(0.001);
                last_network_sample = now;
                let (rx_bps, tx_bps) = networks
                    .iter()
                    .filter(|(name, _)| name.as_str() != "lo")
                    .fold((0.0, 0.0), |(rx, tx), (_, data)| {
                        (rx + data.received() as f64, tx + data.transmitted() as f64)
                    });

                if let Ok(mut st) = state.lock() {
                    st.perf.cpu_pct = cpu_pct;
                    st.perf.ram_used_gb = ram_used_gb;
                    st.perf.ram_total_gb = ram_total_gb;
                    st.perf.network_rx_bps = rx_bps * 8.0 / elapsed;
                    st.perf.network_tx_bps = tx_bps * 8.0 / elapsed;
                    if let Some(gpu) = gpu_opt {
                        st.perf.gpu = gpu;
                    }
                    if let Some(t) = cpu_temp_opt {
                        st.perf.cpu_temp_c = t;
                    }

                    if st.perf.cpu_history.len() >= 48 {
                        st.perf.cpu_history.pop_front();
                    }
                    st.perf.cpu_history.push_back(cpu_pct);

                    if st.perf.gpu_history.len() >= 48 {
                        st.perf.gpu_history.pop_front();
                    }
                    let gpu_u = st.perf.gpu.usage_pct.unwrap_or(0.0);
                    st.perf.gpu_history.push_back(gpu_u);

                    if st.perf.ram_history.len() >= 48 {
                        st.perf.ram_history.pop_front();
                    }
                    st.perf.ram_history.push_back(ram_used_gb / ram_total_gb * 100.0);

                    let rx_rate = st.perf.network_rx_bps as f32;
                    if st.perf.network_rx_history.len() >= 48 {
                        st.perf.network_rx_history.pop_front();
                    }
                    st.perf.network_rx_history.push_back(rx_rate);

                    let tx_rate = st.perf.network_tx_bps as f32;
                    if st.perf.network_tx_history.len() >= 48 {
                        st.perf.network_tx_history.pop_front();
                    }
                    st.perf.network_tx_history.push_back(tx_rate);

                    // Fire any due snoozed reminders
                    let mut due_snoozed = Vec::new();
                    st.snoozed_reminders.retain(|(at, title)| {
                        if now >= *at {
                            due_snoozed.push(title.clone());
                            false
                        } else {
                            true
                        }
                    });
                    for title in due_snoozed {
                        st.push_notification(
                            "Snoozed Reminder",
                            title,
                            "5 min snooze elapsed",
                            false,
                            true,
                        );
                    }

                    // Evaluate in-game reminders
                    let reminders = st.config.reminders.clone();
                    for rem in reminders {
                        if !rem.enabled || rem.interval_minutes == 0 {
                            last_fired.remove(&rem.id);
                            continue;
                        }
                        let entry = last_fired.entry(rem.id.clone()).or_insert(now);
                        if now.duration_since(*entry)
                            >= Duration::from_secs(rem.interval_minutes as u64 * 60)
                        {
                            *entry = now;
                            st.push_notification(
                                "In-Game Reminder",
                                rem.title.clone(),
                                format!("Every {} min", rem.interval_minutes),
                                false,
                                true,
                            );
                        }
                    }
                }

                let (perf_visible, disks_active) = state
                    .lock()
                    .map(|s| {
                        let widgets_on = s.config.enabled_tabs.widgets;
                        let perf = s.config.show_perf_strip_in_compact
                            || (widgets_on
                                && (s.config.widgets.layout.contains(&WidgetKind::Performance)
                                    || s.config.widgets.layout.contains(&WidgetKind::Network)));
                        let disks = widgets_on && s.config.widgets.layout.contains(&WidgetKind::Disks);
                        (perf, disks)
                    })
                    .unwrap_or((false, false));

                if !disks_active {
                    if last_disk_refresh.is_some() {
                        last_disk_refresh = None;
                        if let Ok(mut st) = state.lock() {
                            st.perf.disks.clear();
                        }
                    }
                } else if last_disk_refresh.is_none_or(|t| t.elapsed() >= Duration::from_secs(30))
                {
                    // Refresh outside the state lock because network mounts can hang.
                    sys_disks.refresh(true);
                    let collected = collect_disks(&sys_disks);
                    last_disk_refresh = Some(Instant::now());
                    if let Ok(mut st) = state.lock() {
                        if st.config.enabled_tabs.widgets
                            && st.config.widgets.layout.contains(&WidgetKind::Disks)
                        {
                            st.perf.disks = collected;
                        } else {
                            st.perf.disks.clear();
                            last_disk_refresh = None;
                        }
                    }
                }

                thread::sleep(if perf_visible {
                    Duration::from_secs(2)
                } else {
                    Duration::from_secs(5)
                });
            }
        })
        .ok();
}

struct DiskEntry<'a> {
    device: &'a str,
    fs: &'a str,
    mount: &'a str,
    total_bytes: u64,
    available_bytes: u64,
}

fn collect_disks(disks: &Disks) -> Vec<DiskUsage> {
    let entries: Vec<DiskEntry<'_>> = disks
        .list()
        .iter()
        .map(|d| DiskEntry {
            device: d.name().to_str().unwrap_or(""),
            fs: d.file_system().to_str().unwrap_or(""),
            mount: d.mount_point().to_str().unwrap_or(""),
            total_bytes: d.total_space(),
            available_bytes: d.available_space(),
        })
        .collect();
    filter_and_sort_disks(&entries)
}

fn filter_and_sort_disks(entries: &[DiskEntry<'_>]) -> Vec<DiskUsage> {
    const MIN_BYTES: u64 = 1_000_000_000;
    const IGNORED_FS: [&str; 5] = ["squashfs", "tmpfs", "devtmpfs", "overlay", "efivarfs"];
    let mut seen_devices = HashSet::new();
    let mut out = Vec::new();

    for entry in entries {
        if entry.total_bytes < MIN_BYTES {
            continue;
        }
        if IGNORED_FS
            .iter()
            .any(|ignored| entry.fs.eq_ignore_ascii_case(ignored))
        {
            continue;
        }
        let mount_path = Path::new(entry.mount);
        if mount_path.starts_with("/boot")
            || mount_path.starts_with("/snap")
            || mount_path.starts_with("/var/lib/docker")
        {
            continue;
        }
        if !entry.device.is_empty() && !seen_devices.insert(entry.device.to_owned()) {
            continue;
        }
        let name = disk_display_name(entry.mount);
        out.push(DiskUsage {
            name,
            used_bytes: entry.total_bytes.saturating_sub(entry.available_bytes),
            total_bytes: entry.total_bytes,
        });
    }

    out.sort_by(|a, b| {
        (b.name == "System")
            .cmp(&(a.name == "System"))
            .then_with(|| b.total_bytes.cmp(&a.total_bytes))
    });
    out
}

fn disk_display_name(mount: &str) -> String {
    if mount == "/" || mount.eq_ignore_ascii_case("C:\\") || mount.eq_ignore_ascii_case("C:/") {
        return "System".into();
    }
    let trimmed = mount.trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    if last.is_empty() {
        mount.to_owned()
    } else {
        last.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_cpu_brand_cleanly() {
        assert_eq!(
            shorten_cpu_brand("Intel(R) Core(TM) i5-7200U CPU @ 2.50GHz"),
            "Intel Core i5-7200U"
        );
        assert_eq!(
            shorten_cpu_brand("AMD Ryzen 7 7800X3D 8-Core Processor"),
            "AMD Ryzen 7 7800X3D 8-Core"
        );
    }

    #[test]
    fn filters_names_and_sorts_disks() {
        let gib = 1_000_000_000_u64;
        let entries = [
            DiskEntry {
                device: "/dev/loop0",
                fs: "squashfs",
                mount: "/snap/core/1",
                total_bytes: 5 * gib,
                available_bytes: 0,
            },
            DiskEntry {
                device: "/dev/nvme0n1p1",
                fs: "vfat",
                mount: "/boot/efi",
                total_bytes: 2 * gib,
                available_bytes: gib,
            },
            DiskEntry {
                device: "/dev/sda1",
                fs: "ext4",
                mount: "/mnt/small",
                total_bytes: 500_000_000,
                available_bytes: 100_000_000,
            },
            DiskEntry {
                device: "/dev/nvme1n1",
                fs: "ext4",
                mount: "/mnt/games",
                total_bytes: 1000 * gib,
                available_bytes: 400 * gib,
            },
            DiskEntry {
                device: "/dev/nvme0n1p2",
                fs: "ext4",
                mount: "/",
                total_bytes: 250 * gib,
                available_bytes: 100 * gib,
            },
            DiskEntry {
                device: "/dev/nvme0n1p2",
                fs: "ext4",
                mount: "/home",
                total_bytes: 250 * gib,
                available_bytes: 100 * gib,
            },
        ];
        let disks = filter_and_sort_disks(&entries);
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].name, "System");
        assert_eq!(disks[0].used_bytes, 150 * gib);
        assert_eq!(disks[1].name, "games");
        assert_eq!(disks[1].total_bytes, 1000 * gib);
    }
}
