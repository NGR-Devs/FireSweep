use chrono::Utc;
use std::path::Path;
use tauri::{AppHandle, Emitter, State};

use crate::drivers::scan_usb_internal;
use crate::state::{
    AppState, DownloadProgress, LogEntry, OperationProgress, MAX_LOG_ENTRIES,
};
use crate::tools::get_tools_status_internal;

pub async fn emit_log(
    app: &AppHandle,
    state: &AppState,
    level: &str,
    source: &str,
    message: impl Into<String>,
    command: Option<String>,
) {
    let entry = LogEntry {
        id: state.next_log_id(),
        timestamp: Utc::now().to_rfc3339(),
        level: level.to_string(),
        source: source.to_string(),
        message: message.into(),
        command,
    };

    {
        let mut logs = state.logs.lock().await;
        if logs.len() >= MAX_LOG_ENTRIES {
            logs.pop_front();
        }
        logs.push_back(entry.clone());
    }

    let _ = app.emit("firesweep://log", &entry);
}

pub fn emit_download_progress(app: &AppHandle, progress: DownloadProgress) {
    let _ = app.emit("firesweep://download-progress", &progress);
}

pub fn emit_operation_progress(app: &AppHandle, progress: OperationProgress) {
    let _ = app.emit("firesweep://operation-progress", &progress);
}

#[tauri::command]
pub async fn get_logs(state: State<'_, AppState>) -> Result<Vec<LogEntry>, String> {
    let logs = state.logs.lock().await;
    Ok(logs.iter().cloned().collect())
}

#[tauri::command]
pub async fn clear_logs(state: State<'_, AppState>) -> Result<(), String> {
    let mut logs = state.logs.lock().await;
    logs.clear();
    Ok(())
}

#[tauri::command]
pub async fn export_diagnostic_report(
    path: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let tools = get_tools_status_internal().await;
    let status = state.last_status.lock().await.clone();
    let usb_report = scan_usb_internal(&status.state).await;
    let logs: Vec<LogEntry> = {
        let guard = state.logs.lock().await;
        guard.iter().cloned().collect()
    };

    let mut out = String::new();
    out.push_str("=== FireSweep Diagnostic Report ===\n");
    out.push_str(&format!("Generated at (UTC): {}\n", Utc::now().to_rfc3339()));
    out.push_str(&format!("OS: {} ({})\n", std::env::consts::OS, std::env::consts::ARCH));
    out.push_str("License: GNU GPL-3.0\n\n");

    out.push_str("--- Platform Tools ---\n");
    out.push_str(&format!("Ready: {}\n", tools.ready));
    out.push_str(&format!("Bin dir: {}\n", tools.bin_dir));
    out.push_str(&format!("ADB path: {}\n", tools.adb_path.unwrap_or_else(|| "missing".to_string())));
    out.push_str(&format!("ADB version: {}\n", tools.adb_version.unwrap_or_else(|| "unknown".to_string())));
    out.push_str(&format!("Fastboot path: {}\n", tools.fastboot_path.unwrap_or_else(|| "missing".to_string())));
    out.push_str(&format!("Fastboot version: {}\n\n", tools.fastboot_version.unwrap_or_else(|| "unknown".to_string())));

    out.push_str("--- Device Status ---\n");
    out.push_str(&format!("State: {:?}\n", status.state));
    out.push_str(&format!("Serial: {}\n", status.serial.unwrap_or_else(|| "none".to_string())));
    out.push_str(&format!("Battery: {}\n", status.battery_level.map(|v| format!("{}%", v)).unwrap_or_else(|| "unknown".to_string())));
    out.push_str(&format!("Temp root active: {}\n", status.temp_root_active));
    if let Some(profile) = status.matched_profile {
        out.push_str(&format!("Matched profile: {} ({}, tier={})\n", profile.name, profile.codename, profile.support_tier));
    }
    out.push_str("\n--- Device Properties (getprop) ---\n");
    out.push_str(&format!("ro.product.device: {}\n", status.props.device.unwrap_or_default()));
    out.push_str(&format!("ro.product.model: {}\n", status.props.model.unwrap_or_default()));
    out.push_str(&format!("ro.product.name: {}\n", status.props.name.unwrap_or_default()));
    out.push_str(&format!("ro.build.version.name: {}\n", status.props.fire_os_version.unwrap_or_default()));
    out.push_str(&format!("ro.build.display.id: {}\n", status.props.display_id.unwrap_or_default()));
    out.push_str(&format!("ro.build.version.release: {}\n", status.props.android_version.unwrap_or_default()));
    out.push_str(&format!("ro.build.version.incremental: {}\n\n", status.props.incremental.unwrap_or_default()));

    out.push_str("--- USB PnP Scan ---\n");
    out.push_str(&format!("Platform: {}\n", usb_report.platform));
    out.push_str(&format!("Verdict: {}\n", usb_report.verdict));
    out.push_str(&format!("Summary: {}\n", usb_report.summary));
    for dev in &usb_report.devices {
        out.push_str(&format!(
            "  - [{}] {} | Status={} | ErrorCode={} | ID={}\n",
            dev.vendor_label,
            dev.name,
            dev.status,
            dev.error_code.map(|c| c.to_string()).unwrap_or_else(|| "none".to_string()),
            dev.instance_id
        ));
    }

    out.push_str("\n--- Command and Event Log ---\n");
    for entry in &logs {
        if let Some(cmd) = &entry.command {
            out.push_str(&format!("[{}] [{}] [{}] $ {} :: {}\n", entry.timestamp, entry.level.to_uppercase(), entry.source, cmd, entry.message));
        } else {
            out.push_str(&format!("[{}] [{}] [{}] {}\n", entry.timestamp, entry.level.to_uppercase(), entry.source, entry.message));
        }
    }

    let target = Path::new(&path);
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Failed to create directory for report: {}", e))?;
    }
    tokio::fs::write(target, out)
        .await
        .map_err(|e| format!("Failed to write diagnostic report: {}", e))?;

    emit_log(
        &app,
        &state,
        "success",
        "logger",
        format!("Diagnostic report exported to {}", path),
        None,
    )
    .await;

    Ok(path)
}
