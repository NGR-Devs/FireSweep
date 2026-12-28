use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::adb::{parse_adb_devices_output, parse_fastboot_devices_output, run_adb_raw, run_fastboot_raw};
use crate::logger::emit_log;
use crate::state::{AppState, DeviceState};
use crate::tools::{
    create_hidden_command, download_file_with_progress, drivers_dir, extract_zip_safe,
};

const GOOGLE_USB_DRIVER_URL: &str =
    "https://dl.google.com/android/repository/usb_driver_r13-windows.zip";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbDeviceEntry {
    pub name: String,
    pub instance_id: String,
    pub vendor_label: String,
    pub status: String,
    pub error_code: Option<u32>,
    pub service: Option<String>,
    pub has_driver_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbScanReport {
    pub platform: String,
    pub devices: Vec<UsbDeviceEntry>,
    pub verdict: String,
    pub adb_detected: bool,
    pub fastboot_detected: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriverInstallResult {
    pub ok: bool,
    pub inf_path: Option<String>,
    pub exit_code: Option<i32>,
    pub fastboot_detected_after: bool,
    pub adb_detected_after: bool,
    pub message: String,
}

#[cfg(target_os = "windows")]
fn classify_vendor(id_upper: &str, name_upper: &str) -> Option<&'static str> {
    if id_upper.contains("VID_1949") || name_upper.contains("KINDLE") || name_upper.contains("FIRE ") {
        Some("Amazon (VID_1949)")
    } else if id_upper.contains("VID_0E8D") || name_upper.contains("MEDIATEK") || name_upper.contains("MT65") || name_upper.contains("PRELOADER") {
        Some("MediaTek (VID_0E8D)")
    } else if id_upper.contains("VID_18D1") || name_upper.contains("FASTBOOT") || name_upper.contains("BOOTLOADER") || name_upper.contains("ANDROID") {
        Some("Google/Android (VID_18D1)")
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
async fn scan_usb_windows() -> Vec<UsbDeviceEntry> {
    let ps_script = r#"
$items = Get-CimInstance Win32_PnPEntity | Where-Object {
  $_.DeviceID -match 'VID_1949|VID_0E8D|VID_18D1' -or
  $_.Name -match 'Android|Kindle|Fire|Fastboot|Bootloader|MediaTek|MT65'
} | Select-Object Name, DeviceID, Status, ConfigManagerErrorCode, Service
if ($null -eq $items) { '[]' } else { @($items) | ConvertTo-Json -Compress }
"#;

    let mut cmd = create_hidden_command("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-Command", ps_script]);

    let output = match tokio::time::timeout(std::time::Duration::from_secs(12), cmd.output()).await {
        Ok(Ok(out)) => out,
        _ => return Vec::new(),
    };

    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() || raw == "[]" {
        return Vec::new();
    }

    let parsed: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Vec::new(),
    };

    let arr = match parsed {
        serde_json::Value::Array(items) => items,
        single => vec![single],
    };

    let mut results = Vec::new();
    for item in arr {
        let name = item
            .get("Name")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown USB Device")
            .to_string();
        let instance_id = item
            .get("DeviceID")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let status = item
            .get("Status")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown")
            .to_string();
        let error_code = item
            .get("ConfigManagerErrorCode")
            .and_then(|v| v.as_u64())
            .map(|c| c as u32);
        let service = item
            .get("Service")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let vendor_label = classify_vendor(
            &instance_id.to_ascii_uppercase(),
            &name.to_ascii_uppercase(),
        )
        .unwrap_or("USB Device")
        .to_string();

        let has_driver_error = matches!(error_code, Some(c) if c != 0)
            || status.eq_ignore_ascii_case("error")
            || status.eq_ignore_ascii_case("degraded");

        results.push(UsbDeviceEntry {
            name,
            instance_id,
            vendor_label,
            status,
            error_code,
            service,
            has_driver_error,
        });
    }

    results
}

#[cfg(not(target_os = "windows"))]
async fn scan_usb_non_windows() -> Vec<UsbDeviceEntry> {
    let mut cmd = create_hidden_command("lsusb");
    let output = match tokio::time::timeout(std::time::Duration::from_secs(5), cmd.output()).await {
        Ok(Ok(out)) => out,
        _ => return Vec::new(),
    };
    let text = String::from_utf8_lossy(&output.stdout);
    let mut results = Vec::new();
    for line in text.lines() {
        let upper = line.to_ascii_uppercase();
        if let Some(vendor) = if upper.contains("1949:") {
            Some("Amazon (VID_1949)")
        } else if upper.contains("0E8D:") {
            Some("MediaTek (VID_0E8D)")
        } else if upper.contains("18D1:") {
            Some("Google/Android (VID_18D1)")
        } else {
            None
        } {
            results.push(UsbDeviceEntry {
                name: line.trim().to_string(),
                instance_id: line.trim().to_string(),
                vendor_label: vendor.to_string(),
                status: "OK".to_string(),
                error_code: Some(0),
                service: Some("usb".to_string()),
                has_driver_error: false,
            });
        }
    }
    results
}

pub async fn scan_usb_internal(current_state: &DeviceState) -> UsbScanReport {
    #[cfg(target_os = "windows")]
    let devices = scan_usb_windows().await;
    #[cfg(not(target_os = "windows"))]
    let devices = scan_usb_non_windows().await;

    let adb_detected = matches!(
        current_state,
        DeviceState::Adb | DeviceState::Recovery | DeviceState::Sideload
    );
    let fastboot_detected = matches!(current_state, DeviceState::Fastboot);
    let has_driver_error = devices.iter().any(|d| d.has_driver_error);

    let (verdict, summary) = if adb_detected || fastboot_detected {
        (
            "ready",
            "Device is properly recognized by FireSweep.",
        )
    } else if has_driver_error {
        (
            "driver_error",
            "A USB device with a missing or broken driver (yellow warning triangle) was detected. Install the Google USB Driver to fix Hacked Fastboot / ADB.",
        )
    } else if devices.is_empty() {
        (
            "no_usb_detected",
            "No Amazon/MediaTek/Google USB device was detected by the OS. This usually indicates a charge-only USB cable or a faulty USB port.",
        )
    } else {
        (
            "mtp_or_auth_needed",
            "The tablet is visible over USB, but ADB is empty or unauthorized. Switch USB mode to File Transfer (MTP/PTP), accept the RSA prompt, or restart the ADB server.",
        )
    };

    UsbScanReport {
        platform: std::env::consts::OS.to_string(),
        devices,
        verdict: verdict.to_string(),
        adb_detected,
        fastboot_detected,
        summary: summary.to_string(),
    }
}

#[tauri::command]
pub async fn scan_usb_devices(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UsbScanReport, String> {
    let dev_state = state.last_status.lock().await.state.clone();
    let report = scan_usb_internal(&dev_state).await;
    emit_log(
        &app,
        &state,
        if report.verdict == "ready" { "success" } else { "warn" },
        "drivers",
        format!(
            "USB scan complete: verdict={}, devices_found={}",
            report.verdict,
            report.devices.len()
        ),
        None,
    )
    .await;
    Ok(report)
}

fn find_inf_recursive(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_inf_recursive(&p) {
                return Some(found);
            }
        } else if p
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case("android_winusb.inf"))
            .unwrap_or(false)
        {
            return Some(p);
        }
    }
    None
}

#[tauri::command]
pub async fn install_google_usb_driver(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DriverInstallResult, String> {
    let zip_path = drivers_dir().join("usb_driver_r13-windows.zip");
    let extract_dir = drivers_dir().join("usb_driver");

    emit_log(
        &app,
        &state,
        "info",
        "drivers",
        format!("Downloading official Google USB Driver from {}", GOOGLE_USB_DRIVER_URL),
        None,
    )
    .await;

    let (bytes, sha256) = download_file_with_progress(
        &app,
        &state.http_client,
        GOOGLE_USB_DRIVER_URL,
        &zip_path,
        "google_usb_driver",
        "Google USB Driver",
    )
    .await?;

    emit_log(
        &app,
        &state,
        "info",
        "drivers",
        format!("Driver downloaded ({} bytes, SHA-256: {}). Extracting...", bytes, &sha256[..16]),
        None,
    )
    .await;

    let z_clone = zip_path.clone();
    let e_clone = extract_dir.clone();
    tokio::task::spawn_blocking(move || extract_zip_safe(&z_clone, &e_clone, false))
        .await
        .map_err(|e| format!("Extraction task panicked: {}", e))??;

    let inf_path = find_inf_recursive(&extract_dir)
        .ok_or_else(|| "android_winusb.inf was not found inside the downloaded archive.".to_string())?;
    let inf_str = inf_path.to_string_lossy().to_string();

    #[cfg(target_os = "windows")]
    {
        let escaped_inf = inf_str.replace('\'', "''");
        let ps = format!(
            "$proc = Start-Process -FilePath 'pnputil.exe' -ArgumentList @('/add-driver', '\"{}\"', '/install') -Verb RunAs -Wait -PassThru; exit $proc.ExitCode",
            escaped_inf
        );
        emit_log(
            &app,
            &state,
            "info",
            "drivers",
            "Requesting UAC elevation for pnputil driver installation...",
            Some(format!("pnputil /add-driver \"{}\" /install", inf_str)),
        )
        .await;

        let mut cmd = create_hidden_command("powershell.exe");
        cmd.args(["-NoProfile", "-Command", &ps]);
        let output = cmd
            .output()
            .await
            .map_err(|e| format!("Failed launching elevated pnputil: {}", e))?;
        let exit_code = output.status.code();
        let ok = exit_code == Some(0) || exit_code == Some(259) || exit_code == Some(3010);

        let mut fb_after = false;
        let mut adb_after = false;
        for _ in 0..5 {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if let Ok((_, fb_out, _)) = run_fastboot_raw(&["devices"], 3).await {
                if !parse_fastboot_devices_output(&fb_out).is_empty() {
                    fb_after = true;
                    break;
                }
            }
            if let Ok((_, adb_out, _)) = run_adb_raw(&["devices"], 3).await {
                if !parse_adb_devices_output(&adb_out).is_empty() {
                    adb_after = true;
                    break;
                }
            }
        }

        let msg = if ok {
            format!(
                "Google USB Driver installed (exit={:?}). Fastboot detected: {}, ADB detected: {}",
                exit_code, fb_after, adb_after
            )
        } else {
            let err_txt = String::from_utf8_lossy(&output.stderr).trim().to_string();
            format!(
                "Driver installation exited with code {:?}. {}",
                exit_code, err_txt
            )
        };

        emit_log(
            &app,
            &state,
            if ok { "success" } else { "error" },
            "drivers",
            msg.clone(),
            None,
        )
        .await;

        return Ok(DriverInstallResult {
            ok,
            inf_path: Some(inf_str),
            exit_code,
            fastboot_detected_after: fb_after,
            adb_detected_after: adb_after,
            message: msg,
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (run_fastboot_raw, run_adb_raw, parse_fastboot_devices_output, parse_adb_devices_output);
        let msg = format!(
            "Google USB Driver extracted to {}. Automatic pnputil installation runs on Windows 11.",
            inf_str
        );
        emit_log(&app, &state, "info", "drivers", msg.clone(), None).await;
        Ok(DriverInstallResult {
            ok: true,
            inf_path: Some(inf_str),
            exit_code: Some(0),
            fastboot_detected_after: false,
            adb_detected_after: false,
            message: msg,
        })
    }
}

#[tauri::command]
pub async fn open_windows_optional_updates(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = create_hidden_command("explorer.exe");
        cmd.arg("ms-settings:windowsupdate-optionalupdates");
        cmd.spawn()
            .map_err(|e| format!("Failed opening Windows Optional Updates: {}", e))?;
        emit_log(&app, &state, "info", "drivers", "Opened Windows Optional Updates.", None).await;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        emit_log(
            &app,
            &state,
            "warn",
            "drivers",
            "Windows Optional Updates shortcut is only available on Windows 11.",
            None,
        )
        .await;
        Err("Only available on Windows 11.".to_string())
    }
}

#[tauri::command]
pub async fn open_device_manager(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = create_hidden_command("mmc.exe");
        cmd.arg("devmgmt.msc");
        cmd.spawn()
            .map_err(|e| format!("Failed opening Device Manager: {}", e))?;
        emit_log(&app, &state, "info", "drivers", "Opened Windows Device Manager.", None).await;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        emit_log(
            &app,
            &state,
            "warn",
            "drivers",
            "Device Manager shortcut is only available on Windows 11.",
            None,
        )
        .await;
        Err("Only available on Windows 11.".to_string())
    }
}
