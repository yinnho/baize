//! Zero-dependency pure-Rust hardware telemetry backend for the `sysmon` baize.app.v1 hybrid app.
//! Reads Linux `/proc/{meminfo,uptime,loadavg}` and `/sys/class/{power_supply,thermal}` directly
//! and prints a single JSON snapshot to stdout.

use std::fs;
use std::path::Path;

fn read_trim(path: &str) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

fn parse_meminfo(raw: &str) -> (u64, u64, u64) {
    let mut total_kb = 0u64;
    let mut avail_kb = 0u64;
    for line in raw.lines() {
        let mut parts = line.split_whitespace();
        let Some(k) = parts.next() else { continue };
        let val = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        match k {
            "MemTotal:" => total_kb = val,
            "MemAvailable:" => avail_kb = val,
            _ => {}
        }
    }
    let used_kb = total_kb.saturating_sub(avail_kb);
    (total_kb / 1024, used_kb / 1024, avail_kb / 1024)
}

fn read_battery() -> (i64, String, f64, f64) {
    let base = "/sys/class/power_supply/battery";
    if !Path::new(base).exists() {
        return (-1, "unknown".into(), 0.0, 0.0);
    }
    let cap = read_trim(&format!("{base}/capacity"))
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(-1);
    let status = read_trim(&format!("{base}/status")).unwrap_or_else(|| "unknown".into());
    let temp_c = read_trim(&format!("{base}/temp"))
        .and_then(|s| s.parse::<f64>().ok())
        .map(|t| t / 10.0)
        .unwrap_or(0.0);
    let volt_uv = read_trim(&format!("{base}/voltage_now"))
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let curr_ua = read_trim(&format!("{base}/current_now"))
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    // Power in watts (handle both uA and mA kernel conventions cleanly)
    let power_w = if volt_uv > 100_000.0 {
        (volt_uv / 1_000_000.0) * (curr_ua.abs() / 1_000_000.0)
    } else {
        0.0
    };
    (cap, status, temp_c, power_w)
}

fn read_soc_temp() -> f64 {
    let mut best = 0.0f64;
    if let Ok(rd) = fs::read_dir("/sys/class/thermal") {
        for ent in rd.flatten() {
            let p = ent.path();
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.starts_with("thermal_zone") {
                continue;
            }
            let kind = fs::read_to_string(p.join("type")).unwrap_or_default();
            if kind.contains("cpu") || kind.contains("soc") || kind.contains("tsens") {
                if let Ok(raw) = fs::read_to_string(p.join("temp")) {
                    if let Ok(v) = raw.trim().parse::<f64>() {
                        let c = if v > 1000.0 { v / 1000.0 } else { v };
                        if c > best && c < 120.0 {
                            best = c;
                        }
                    }
                }
            }
        }
    }
    best
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn main() {
    let mem_raw = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let (mem_total_mb, mem_used_mb, mem_avail_mb) = parse_meminfo(&mem_raw);
    let uptime_secs: u64 = read_trim("/proc/uptime")
        .and_then(|s| s.split_whitespace().next().and_then(|x| x.parse::<f64>().ok()))
        .map(|f| f as u64)
        .unwrap_or(0);
    let load_raw = read_trim("/proc/loadavg").unwrap_or_default();
    let loads: Vec<&str> = load_raw.split_whitespace().take(3).collect();
    let load1 = loads.first().copied().unwrap_or("0.00");
    let load5 = loads.get(1).copied().unwrap_or("0.00");
    let load15 = loads.get(2).copied().unwrap_or("0.00");
    let (bat_pct, bat_status, bat_temp_c, power_w) = read_battery();
    let soc_temp_c = read_soc_temp();

    println!(
        "{{\"ok\":true,\"mem_total_mb\":{mem_total_mb},\"mem_used_mb\":{mem_used_mb},\"mem_avail_mb\":{mem_avail_mb},\"uptime_secs\":{uptime_secs},\"load1\":\"{}\",\"load5\":\"{}\",\"load15\":\"{}\",\"bat_pct\":{bat_pct},\"bat_status\":\"{}\",\"bat_temp_c\":{bat_temp_c:.1},\"power_w\":{power_w:.2},\"soc_temp_c\":{soc_temp_c:.1}}}",
        esc(load1),
        esc(load5),
        esc(load15),
        esc(&bat_status)
    );
}
