use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tauri::{AppHandle, State};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::adb::{
    parse_adb_devices_output, parse_fastboot_devices_output, run_adb_raw, run_adb_streaming,
    run_fastboot_raw,
};
use crate::logger::{emit_log, emit_operation_progress};
use crate::state::{AppState, OperationProgress};
use crate::tools::{create_hidden_path_command, resolve_fastboot_path};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderImagesScan {
    pub dtbo: Option<String>,
    pub recovery: Option<String>,
    pub vendor_boot: Option<String>,
    pub rom_zip: Option<String>,
    pub other_zips: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartitionValidationItem {
    pub partition: String,
    pub path: String,
    pub exists: bool,
    pub name_matches: bool,
    pub size_bytes: u64,
    pub sha256_prefix: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlashResult {
    pub ok: bool,
    pub steps_completed: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SideloadResult {
    pub ok: bool,
    pub final_percent: Option<u8>,
    pub normal_47_xfer: bool,
    pub output: String,
    pub message: String,
}

pub fn parse_sideload_progress(line: &str) -> Option<u8> {
    // Matches ADB sideload output like: "serving: 'lineage.zip'  (~47%)"
    let start = line.find("(~")?;
    let rest = &line[start + 2..];
    let end = rest.find("%)")?;
    let num_str = rest[..end].trim();
    num_str.parse::<u8>().ok().map(|v| v.min(100))
}

#[tauri::command]
pub async fn wait_for_fastboot(
    timeout_secs: Option<u64>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let limit = timeout_secs.unwrap_or(60).clamp(5, 180);
    emit_log(
        &app,
        &state,
        "info",
        "flasher",
        format!("Waiting up to {}s for fastboot device...", limit),
        Some("fastboot devices".to_string()),
    )
    .await;

    let start = tokio::time::Instant::now();
    loop {
        if let Ok((_, stdout, _)) = run_fastboot_raw(&["devices"], 4).await {
            let found = parse_fastboot_devices_output(&stdout);
            if let Some(serial) = found.first() {
                emit_log(
                    &app,
                    &state,
                    "success",
                    "flasher",
                    format!("Fastboot device detected: {}", serial),
                    None,
                )
                .await;
                return Ok(Some(serial.clone()));
            }
        }
        let elapsed = start.elapsed().as_secs();
        if elapsed >= limit {
            emit_log(
                &app,
                &state,
                "warn",
                "flasher",
                "Fastboot wait timed out. Check Driver Doctor for missing Google USB Driver.",
                None,
            )
            .await;
            return Ok(None);
        }
        tokio::time::sleep(Duration::from_millis(1200)).await;
    }
}

#[tauri::command]
pub async fn scan_images_folder(folder_path: String) -> Result<FolderImagesScan, String> {
    let dir = Path::new(&folder_path);
    if !dir.is_dir() {
        return Err(format!("Selected path is not a folder: {}", folder_path));
    }

    let mut result = FolderImagesScan {
        dtbo: None,
        recovery: None,
        vendor_boot: None,
        rom_zip: None,
        other_zips: Vec::new(),
    };

    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("Failed reading folder: {}", e))?;

    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let full = p.to_string_lossy().to_string();

        if name == "dtbo.img" || (name.contains("dtbo") && name.ends_with(".img")) {
            result.dtbo = Some(full);
        } else if name == "recovery.img" || (name.contains("recovery") && name.ends_with(".img")) {
            result.recovery = Some(full);
        } else if name == "vendor_boot.img"
            || (name.contains("vendor_boot") && name.ends_with(".img"))
        {
            result.vendor_boot = Some(full);
        } else if name.ends_with(".zip") {
            if name.starts_with("lineage") || name.contains("raspite") {
                if result.rom_zip.is_none() {
                    result.rom_zip = Some(full);
                } else {
                    result.other_zips.push(full);
                }
            } else {
                result.other_zips.push(full);
            }
        }
    }

    Ok(result)
}

fn sha256_prefix(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let read = file.read(&mut buf).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    let hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();
    Some(hex[..16].to_string())
}

fn validate_single_image(partition: &str, path_str: &str) -> PartitionValidationItem {
    let path = Path::new(path_str);
    if !path.is_file() {
        return PartitionValidationItem {
            partition: partition.to_string(),
            path: path_str.to_string(),
            exists: false,
            name_matches: false,
            size_bytes: 0,
            sha256_prefix: None,
            message: "File not found.".to_string(),
        };
    }

    let size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_img = fname.ends_with(".img");
    let name_matches = is_img && fname.contains(partition);
    let sha = if size_bytes > 0 && size_bytes <= 256 * 1024 * 1024 {
        sha256_prefix(path)
    } else {
        None
    };

    let message = if !is_img {
        "File must have a .img extension.".to_string()
    } else if size_bytes == 0 {
        "Image file is empty (0 bytes).".to_string()
    } else if !name_matches {
        format!("Warning: filename does not contain '{}'. Double-check before flashing.", partition)
    } else {
        "Valid partition image.".to_string()
    };

    PartitionValidationItem {
        partition: partition.to_string(),
        path: path_str.to_string(),
        exists: true,
        name_matches,
        size_bytes,
        sha256_prefix: sha,
        message,
    }
}

#[tauri::command]
pub async fn validate_partition_images(
    dtbo_path: String,
    recovery_path: String,
    vendor_boot_path: String,
) -> Result<Vec<PartitionValidationItem>, String> {
    let items = tokio::task::spawn_blocking(move || {
        vec![
            validate_single_image("dtbo", &dtbo_path),
            validate_single_image("recovery", &recovery_path),
            validate_single_image("vendor_boot", &vendor_boot_path),
        ]
    })
    .await
    .map_err(|e| format!("Validation task panicked: {}", e))?;
    Ok(items)
}

async fn run_fastboot_step(
    app: &AppHandle,
    state: &AppState,
    args: &[&str],
) -> Result<String, String> {
    let fb = resolve_fastboot_path()
        .ok_or_else(|| "Google platform-tools (fastboot) not installed yet.".to_string())?;
    let cmd_str = format!("fastboot {}", args.join(" "));
    emit_log(app, state, "info", "flasher", "Executing flash step...", Some(cmd_str.clone())).await;

    let mut cmd = create_hidden_path_command(&fb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed spawning fastboot: {}", e))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(String, bool)>();
    let tx_err = tx.clone();

    if let Some(out) = stdout {
        tokio::spawn(async move {
            let mut reader = BufReader::new(out).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx.send((line, false));
            }
        });
    }
    if let Some(err) = stderr {
        tokio::spawn(async move {
            let mut reader = BufReader::new(err).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx_err.send((line, true));
            }
        });
    }

    let mut lines = Vec::new();
    while let Some((line, _is_err)) = rx.recv().await {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_string());
            emit_log(app, state, "info", "flasher", trimmed.to_string(), None).await;
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for fastboot: {}", e))?;
    let combined = lines.join("\n");
    if !status.success() {
        return Err(format!("{} failed (exit {:?}): {}", cmd_str, status.code(), combined));
    }
    Ok(combined)
}

#[tauri::command]
pub async fn flash_base_partitions(
    dtbo_path: String,
    recovery_path: String,
    vendor_boot_path: String,
    reboot_recovery: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FlashResult, String> {
    let _guard = state.try_acquire_usb()?;

    for (part, path) in [
        ("dtbo", dtbo_path.as_str()),
        ("recovery", recovery_path.as_str()),
        ("vendor_boot", vendor_boot_path.as_str()),
    ] {
        if !Path::new(path).is_file() {
            return Err(format!("Missing {} image file: {}", part, path));
        }
    }

    let (_, fb_out, _) = run_fastboot_raw(&["devices"], 5).await?;
    if parse_fastboot_devices_output(&fb_out).is_empty() {
        return Err("No device detected in fastboot mode. Confirm Reboot > Bootloader and Driver Doctor.".to_string());
    }

    let mut steps_completed = Vec::new();
    let targets = [
        ("dtbo", dtbo_path.as_str(), 25.0),
        ("recovery", recovery_path.as_str(), 55.0),
        ("vendor_boot", vendor_boot_path.as_str(), 80.0),
    ];

    for (partition, path, pct) in targets {
        emit_operation_progress(
            &app,
            OperationProgress {
                operation: "flash_partitions".to_string(),
                step: partition.to_string(),
                message: format!("Flashing {} partition...", partition),
                percent: Some(pct),
                done: false,
                success: None,
            },
        );

        run_fastboot_step(&app, &state, &["flash", partition, path]).await?;
        steps_completed.push(format!("fastboot flash {}", partition));
    }

    if reboot_recovery.unwrap_or(true) {
        emit_operation_progress(
            &app,
            OperationProgress {
                operation: "flash_partitions".to_string(),
                step: "reboot_recovery".to_string(),
                message: "Rebooting into newly flashed Recovery...".to_string(),
                percent: Some(95.0),
                done: false,
                success: None,
            },
        );
        run_fastboot_step(&app, &state, &["reboot", "recovery"]).await?;
        steps_completed.push("fastboot reboot recovery".to_string());
    }

    let msg = "Base partitions flashed cleanly. Proceed to ADB Sideload once Recovery loads.".to_string();
    emit_log(&app, &state, "success", "flasher", msg.clone(), None).await;
    emit_operation_progress(
        &app,
        OperationProgress {
            operation: "flash_partitions".to_string(),
            step: "done".to_string(),
            message: msg.clone(),
            percent: Some(100.0),
            done: true,
            success: Some(true),
        },
    );

    Ok(FlashResult {
        ok: true,
        steps_completed,
        message: msg,
    })
}

#[tauri::command]
pub async fn adb_sideload_zip(
    zip_path: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SideloadResult, String> {
    if !Path::new(&zip_path).is_file() {
        return Err(format!("ZIP package not found: {}", zip_path));
    }

    let _guard = state.try_acquire_usb()?;
    let (_, dev_out, _) = run_adb_raw(&["devices"], 5).await?;
    let devices = parse_adb_devices_output(&dev_out);
    let in_sideload = devices.iter().any(|(_, mode)| mode == "sideload");
    if !in_sideload {
        return Err("Device is not in ADB Sideload mode. On the tablet tap Apply update > Apply from ADB.".to_string());
    }

    emit_operation_progress(
        &app,
        OperationProgress {
            operation: "sideload".to_string(),
            step: "transfer".to_string(),
            message: "Starting ADB sideload transfer...".to_string(),
            percent: Some(0.0),
            done: false,
            success: None,
        },
    );

    let args = vec!["sideload".to_string(), zip_path.clone()];
    let mut last_pct: Option<u8> = None;

    let (code, output) = run_adb_streaming(&app, &state, &args, "sideload", |line| {
        if let Some(pct) = parse_sideload_progress(line) {
            last_pct = Some(pct);
            emit_operation_progress(
                &app,
                OperationProgress {
                    operation: "sideload".to_string(),
                    step: "transfer".to_string(),
                    message: format!("Sideloading package... {}%", pct),
                    percent: Some(pct as f64),
                    done: false,
                    success: None,
                },
            );
        }
    })
    .await?;

    let lower = output.to_ascii_lowercase();
    let normal_47_xfer = last_pct == Some(47)
        || lower.contains("total xfer: 1.00x")
        || lower.contains("total xfer: 2.00x")
        || lower.contains("status 0");
    let ok = code == Some(0) || normal_47_xfer;

    let message = if normal_47_xfer && last_pct == Some(47) {
        "ADB sideload completed normally at 47% (status 0 / Total xfer). Check the tablet screen to confirm.".to_string()
    } else if ok {
        "ADB sideload completed successfully. Check tablet screen for any Signature verification prompt.".to_string()
    } else {
        format!("ADB sideload returned exit code {:?}. Check console output.", code)
    };

    emit_log(
        &app,
        &state,
        if ok { "success" } else { "error" },
        "sideload",
        message.clone(),
        None,
    )
    .await;

    emit_operation_progress(
        &app,
        OperationProgress {
            operation: "sideload".to_string(),
            step: "done".to_string(),
            message: message.clone(),
            percent: Some(100.0),
            done: true,
            success: Some(ok),
        },
    );

    Ok(SideloadResult {
        ok,
        final_percent: last_pct,
        normal_47_xfer,
        output,
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sideload_percentage_lines() {
        assert_eq!(parse_sideload_progress("serving: 'lineage-24.0.zip'  (~47%)"), Some(47));
        assert_eq!(parse_sideload_progress("serving: 'gapps.zip'  (~100%)"), Some(100));
        assert_eq!(parse_sideload_progress("Total xfer: 1.00x"), None);
    }
}
