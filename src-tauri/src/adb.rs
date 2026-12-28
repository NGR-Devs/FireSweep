use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::process::Stdio;
use std::time::Duration;
use tauri::{AppHandle, State};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::logger::{emit_log, emit_operation_progress};
use crate::profiles::match_device_profile;
use crate::state::{
    AppState, CommandResult, DeviceProps, DeviceState, DeviceStatus, OperationProgress,
};
use crate::tools::{create_hidden_path_command, resolve_adb_path, resolve_fastboot_path};

const KNOWN_LAUNCHER_PACKAGES: &[&str] = &[
    "app.lawnchair",
    "ch.deletescape.lawnchair",
    "ch.deletescape.lawnchair.plah",
    "org.fossify.launcher",
    "com.teslacoilsw.launcher",
    "com.microsoft.launcher",
    "org.lineageos.trebuchet",
    "com.android.launcher3",
    "com.google.android.apps.nexuslauncher",
    "bitpit.launcher",
    "com.actionlauncher.playstore",
    "ginlemon.flowerfree",
    "com.anddoes.launcher",
    "com.gau.go.launcherex",
    "com.simplemobiletools.launcher",
    "app.olauncher",
    "xyz.paphonb.quickstep",
    "com.farmerbb.taskbar",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPackageState {
    pub id: String,
    pub installed: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebloatBackup {
    pub schema_version: u32,
    pub exported_at: String,
    pub device_model: Option<String>,
    pub disabled_packages: Vec<String>,
}

pub fn parse_adb_devices_output(output: &str) -> Vec<(String, String)> {
    let mut results = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("List of devices")
            || trimmed.starts_with('*')
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        if let (Some(serial), Some(state)) = (parts.next(), parts.next()) {
            if !serial.is_empty() && !state.is_empty() {
                results.push((serial.to_string(), state.to_string()));
            }
        }
    }
    results
}

pub fn parse_fastboot_devices_output(output: &str) -> Vec<String> {
    let mut results = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        if let (Some(serial), Some(mode)) = (parts.next(), parts.next()) {
            if mode.to_ascii_lowercase().contains("fastboot") {
                results.push(serial.to_string());
            }
        }
    }
    results
}

pub async fn run_adb_raw(
    args: &[&str],
    timeout_secs: u64,
) -> Result<(Option<i32>, String, String), String> {
    let adb = resolve_adb_path()
        .ok_or_else(|| "Google platform-tools (adb) not installed yet.".to_string())?;
    let mut cmd = create_hidden_path_command(&adb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let output = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| format!("ADB command timed out after {}s: adb {}", timeout_secs, args.join(" ")))?
        .map_err(|e| format!("Failed executing adb: {}", e))?;

    Ok((
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
    ))
}

pub async fn run_fastboot_raw(
    args: &[&str],
    timeout_secs: u64,
) -> Result<(Option<i32>, String, String), String> {
    let fb = resolve_fastboot_path()
        .ok_or_else(|| "Google platform-tools (fastboot) not installed yet.".to_string())?;
    let mut cmd = create_hidden_path_command(&fb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let output = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| {
            format!(
                "Fastboot command timed out after {}s: fastboot {}",
                timeout_secs,
                args.join(" ")
            )
        })?
        .map_err(|e| format!("Failed executing fastboot: {}", e))?;

    Ok((
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
    ))
}

pub async fn run_adb_logged(
    app: &AppHandle,
    state: &AppState,
    args: &[&str],
    timeout_secs: u64,
    silent: bool,
) -> Result<CommandResult, String> {
    let cmd_str = format!("adb {}", args.join(" "));
    let (code, stdout, stderr) = run_adb_raw(args, timeout_secs).await?;
    let ok = code == Some(0);
    let combined = if stdout.is_empty() {
        stderr.clone()
    } else if stderr.is_empty() {
        stdout.clone()
    } else {
        format!("{}\n{}", stdout, stderr)
    };

    if !silent {
        let level = if ok { "info" } else { "error" };
        emit_log(
            app,
            state,
            level,
            "adb",
            if combined.is_empty() {
                format!("Exit code {:?}", code)
            } else {
                combined.clone()
            },
            Some(cmd_str.clone()),
        )
        .await;
    }

    let lower = combined.to_ascii_lowercase();
    let needs_root = !ok
        && (lower.contains("securityexception")
            || lower.contains("protected package")
            || lower.contains("cannot disable")
            || lower.contains("permission denial"));

    Ok(CommandResult {
        ok,
        exit_code: code,
        stdout,
        stderr,
        command: cmd_str,
        needs_root,
        message: combined,
    })
}

pub async fn run_adb_streaming(
    app: &AppHandle,
    state: &AppState,
    args: &[String],
    source: &str,
    mut on_line: impl FnMut(&str),
) -> Result<(Option<i32>, String), String> {
    let adb = resolve_adb_path()
        .ok_or_else(|| "Google platform-tools (adb) not installed yet.".to_string())?;
    let cmd_str = format!("adb {}", args.join(" "));
    emit_log(app, state, "info", source, "Starting command...", Some(cmd_str.clone())).await;

    let mut cmd = create_hidden_path_command(&adb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed spawning adb: {}", e))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let mut all_lines = Vec::new();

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

    while let Some((line, is_err)) = rx.recv().await {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            on_line(trimmed);
            all_lines.push(trimmed.to_string());
            emit_log(
                app,
                state,
                if is_err { "warn" } else { "info" },
                source,
                trimmed.to_string(),
                None,
            )
            .await;
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Failed waiting for adb process: {}", e))?;

    Ok((status.code(), all_lines.join("\n")))
}

async fn read_prop(key: &str) -> Option<String> {
    let (_, stdout, _) = run_adb_raw(&["shell", "getprop", key], 4).await.ok()?;
    let val = stdout.trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

pub async fn query_device_props() -> DeviceProps {
    let script = "echo \"device=$(getprop ro.product.device)\"; \
                  echo \"model=$(getprop ro.product.model)\"; \
                  echo \"name=$(getprop ro.product.name)\"; \
                  echo \"fire_os=$(getprop ro.build.version.name)\"; \
                  echo \"display_id=$(getprop ro.build.display.id)\"; \
                  echo \"android=$(getprop ro.build.version.release)\"; \
                  echo \"incremental=$(getprop ro.build.version.incremental)\"";

    if let Ok((Some(0), stdout, _)) = run_adb_raw(&["shell", script], 6).await {
        let mut props = DeviceProps::default();
        for line in stdout.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let val = v.trim();
                let opt = if val.is_empty() {
                    None
                } else {
                    Some(val.to_string())
                };
                match k.trim() {
                    "device" => props.device = opt,
                    "model" => props.model = opt,
                    "name" => props.name = opt,
                    "fire_os" => props.fire_os_version = opt,
                    "display_id" => props.display_id = opt,
                    "android" => props.android_version = opt,
                    "incremental" => props.incremental = opt,
                    _ => {}
                }
            }
        }
        return props;
    }

    DeviceProps {
        device: read_prop("ro.product.device").await,
        model: read_prop("ro.product.model").await,
        name: read_prop("ro.product.name").await,
        fire_os_version: read_prop("ro.build.version.name").await,
        display_id: read_prop("ro.build.display.id").await,
        android_version: read_prop("ro.build.version.release").await,
        incremental: read_prop("ro.build.version.incremental").await,
    }
}

async fn query_battery_level() -> Option<u8> {
    let (_, stdout, _) = run_adb_raw(&["shell", "dumpsys", "battery"], 5).await.ok()?;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("level:") {
            if let Ok(val) = rest.trim().parse::<u8>() {
                return Some(val.min(100));
            }
        }
    }
    None
}

pub async fn check_su_daemon_active() -> bool {
    if let Ok((Some(0), stdout, stderr)) =
        run_adb_raw(&["shell", "/data/local/tmp/su", "-c", "id"], 4).await
    {
        let text = format!("{}\n{}", stdout, stderr);
        return text.contains("uid=0");
    }
    false
}

pub async fn poll_device_status_internal(
    app: &AppHandle,
    state: &AppState,
    force_log: bool,
) -> DeviceStatus {
    let tools_ready = resolve_adb_path().is_some() && resolve_fastboot_path().is_some();
    if state.is_usb_busy() {
        let mut last = state.last_status.lock().await.clone();
        last.usb_busy = true;
        last.platform_tools_ready = tools_ready;
        last.last_updated = Utc::now().to_rfc3339();
        return last;
    }

    if !tools_ready {
        let status = DeviceStatus {
            platform_tools_ready: false,
            usb_busy: false,
            last_updated: Utc::now().to_rfc3339(),
            ..Default::default()
        };
        let mut guard = state.last_status.lock().await;
        *guard = status.clone();
        return status;
    }

    let mut new_status = DeviceStatus {
        platform_tools_ready: true,
        usb_busy: false,
        last_updated: Utc::now().to_rfc3339(),
        ..Default::default()
    };

    match run_adb_raw(&["devices"], 5).await {
        Ok((_, stdout, _)) => {
            let devices = parse_adb_devices_output(&stdout);
            if let Some((serial, mode)) = devices.first() {
                new_status.serial = Some(serial.clone());
                new_status.state = match mode.as_str() {
                    "device" => DeviceState::Adb,
                    "recovery" => DeviceState::Recovery,
                    "sideload" => DeviceState::Sideload,
                    "unauthorized" => DeviceState::Unauthorized,
                    _ => DeviceState::Disconnected,
                };
            }
        }
        Err(err) => {
            new_status.error = Some(err);
        }
    }

    if new_status.state == DeviceState::Disconnected {
        if let Ok((_, fb_out, _)) = run_fastboot_raw(&["devices"], 4).await {
            let fb_devices = parse_fastboot_devices_output(&fb_out);
            if let Some(serial) = fb_devices.first() {
                new_status.state = DeviceState::Fastboot;
                new_status.serial = Some(serial.clone());
            }
        }
    }

    if new_status.state == DeviceState::Adb || new_status.state == DeviceState::Recovery {
        let props = query_device_props().await;
        let profile = {
            let bundle = state.profiles.lock().await;
            match_device_profile(&bundle.devices, &props)
        };
        new_status.props = props;
        new_status.matched_profile = Some(profile);
        if new_status.state == DeviceState::Adb {
            new_status.battery_level = query_battery_level().await;
            new_status.temp_root_active = check_su_daemon_active().await;
        }
    } else if new_status.state == DeviceState::Fastboot {
        if let Ok((_, fb_var_out, fb_var_err)) =
            run_fastboot_raw(&["getvar", "product"], 4).await
        {
            let combined = format!("{}\n{}", fb_var_out, fb_var_err);
            for line in combined.lines() {
                if let Some(rest) = line.trim().strip_prefix("product:") {
                    let product = rest.trim();
                    if !product.is_empty() {
                        let props = DeviceProps {
                            device: Some(product.to_string()),
                            ..Default::default()
                        };
                        let profile = {
                            let bundle = state.profiles.lock().await;
                            match_device_profile(&bundle.devices, &props)
                        };
                        new_status.props = props;
                        new_status.matched_profile = Some(profile);
                        break;
                    }
                }
            }
        }
    }

    let (state_changed, serial_changed) = {
        let mut last = state.last_status.lock().await;
        let changed = (last.state != new_status.state, last.serial != new_status.serial);
        *last = new_status.clone();
        changed
    };

    if force_log || state_changed || serial_changed {
        let msg = match new_status.state {
            DeviceState::Disconnected => "Device disconnected.".to_string(),
            DeviceState::Unauthorized => {
                "Device detected but unauthorized. Check tablet screen to allow USB debugging.".to_string()
            }
            DeviceState::Adb => format!(
                "ADB connected: {} ({})",
                new_status.props.model.clone().unwrap_or_else(|| "unknown".to_string()),
                new_status.props.device.clone().unwrap_or_else(|| "unknown".to_string())
            ),
            DeviceState::Recovery => "Device detected in Recovery mode.".to_string(),
            DeviceState::Fastboot => "Device detected in Fastboot / Bootloader mode.".to_string(),
            DeviceState::Sideload => "Device detected in ADB Sideload mode.".to_string(),
        };
        emit_log(app, state, "info", "device", msg, None).await;
    }

    new_status
}

#[tauri::command]
pub async fn poll_device_status(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DeviceStatus, String> {
    Ok(poll_device_status_internal(&app, &state, false).await)
}

#[tauri::command]
pub async fn refresh_device_info(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DeviceStatus, String> {
    emit_log(&app, &state, "info", "device", "Refreshing device status and properties...", None).await;
    Ok(poll_device_status_internal(&app, &state, true).await)
}

#[tauri::command]
pub async fn reboot_device(
    mode: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    let status = state.last_status.lock().await.clone();
    if status.state == DeviceState::Fastboot {
        let fb_args: Vec<&str> = match mode.as_str() {
            "normal" => vec!["reboot"],
            "recovery" => vec!["reboot", "recovery"],
            "bootloader" => vec!["reboot-bootloader"],
            "shutdown" => return Err("Power off is not supported directly from standard fastboot. Use hardware buttons or reboot.".to_string()),
            _ => return Err(format!("Unsupported reboot mode: {}", mode)),
        };
        let cmd_str = format!("fastboot {}", fb_args.join(" "));
        let (code, stdout, stderr) = run_fastboot_raw(&fb_args, 20).await?;
        let ok = code == Some(0);
        let msg = if stderr.is_empty() { stdout.clone() } else { stderr.clone() };
        emit_log(
            &app,
            &state,
            if ok { "success" } else { "error" },
            "fastboot",
            if msg.is_empty() { "Reboot command sent." } else { &msg },
            Some(cmd_str.clone()),
        )
        .await;
        return Ok(CommandResult {
            ok,
            exit_code: code,
            stdout,
            stderr,
            command: cmd_str,
            needs_root: false,
            message: msg,
        });
    }

    let args: Vec<&str> = match mode.as_str() {
        "normal" => vec!["reboot"],
        "recovery" => vec!["reboot", "recovery"],
        "bootloader" => vec!["reboot", "bootloader"],
        "shutdown" => vec!["shell", "reboot", "-p"],
        _ => return Err(format!("Unsupported reboot mode: {}", mode)),
    };
    run_adb_logged(&app, &state, &args, 15, false).await
}

#[tauri::command]
pub async fn restart_adb_server(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    let _ = run_adb_logged(&app, &state, &["kill-server"], 10, false).await?;
    tokio::time::sleep(Duration::from_millis(600)).await;
    run_adb_logged(&app, &state, &["start-server"], 15, false).await
}

pub async fn get_package_sets() -> Result<(HashSet<String>, HashSet<String>), String> {
    let (_, all_out, _) = run_adb_raw(&["shell", "pm", "list", "packages", "-u"], 15).await?;
    let (_, dis_out, _) = run_adb_raw(&["shell", "pm", "list", "packages", "-d"], 15).await?;

    let parse_pkgs = |raw: &str| -> HashSet<String> {
        raw.lines()
            .filter_map(|line| line.trim().strip_prefix("package:"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };

    Ok((parse_pkgs(&all_out), parse_pkgs(&dis_out)))
}

#[tauri::command]
pub async fn list_installed_packages(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<InstalledPackageState>, String> {
    let (all_pkgs, disabled_pkgs) = get_package_sets().await?;
    let (_, current_out, _) = run_adb_raw(&["shell", "pm", "list", "packages"], 15).await?;
    let installed_now: HashSet<String> = current_out
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(|s| s.trim().to_string())
        .collect();

    let mut list: Vec<InstalledPackageState> = all_pkgs
        .into_iter()
        .map(|id| {
            let installed = installed_now.contains(&id);
            let enabled = installed && !disabled_pkgs.contains(&id);
            InstalledPackageState {
                id,
                installed,
                enabled,
            }
        })
        .collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));

    emit_log(
        &app,
        &state,
        "info",
        "debloater",
        format!("Loaded {} packages from device.", list.len()),
        Some("adb shell pm list packages -u/-d".to_string()),
    )
    .await;

    Ok(list)
}

pub async fn detect_alternative_launchers_internal() -> Result<Vec<String>, String> {
    let (_, enabled_out, _) = run_adb_raw(&["shell", "pm", "list", "packages", "-e"], 12).await?;
    let enabled: HashSet<String> = enabled_out
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(|s| s.trim().to_string())
        .collect();

    let mut found = HashSet::new();
    for pkg in KNOWN_LAUNCHER_PACKAGES {
        if enabled.contains(*pkg) && !pkg.starts_with("com.amazon.") {
            found.insert((*pkg).to_string());
        }
    }

    if let Ok((Some(0), home_out, _)) = run_adb_raw(
        &[
            "shell",
            "cmd",
            "package",
            "query-activities",
            "-a",
            "android.intent.action.MAIN",
            "-c",
            "android.intent.category.HOME",
        ],
        8,
    )
    .await
    {
        for line in home_out.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("packageName=") {
                let pkg = rest.trim();
                if !pkg.is_empty()
                    && !pkg.starts_with("com.amazon.")
                    && pkg != "com.android.settings"
                    && enabled.contains(pkg)
                {
                    found.insert(pkg.to_string());
                }
            }
        }
    }

    let mut vec: Vec<String> = found.into_iter().collect();
    vec.sort();
    Ok(vec)
}

#[tauri::command]
pub async fn detect_alternative_launchers() -> Result<Vec<String>, String> {
    detect_alternative_launchers_internal().await
}

fn is_valid_package_id(pkg: &str) -> bool {
    !pkg.is_empty()
        && pkg.len() <= 160
        && pkg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
}

async fn toggle_package_internal(
    app: &AppHandle,
    state: &AppState,
    package_id: &str,
    enable: bool,
    use_root_fallback: bool,
) -> Result<CommandResult, String> {
    if !is_valid_package_id(package_id) {
        return Err(format!("Invalid package identifier: {}", package_id));
    }

    if !enable && package_id == "com.amazon.firelauncher" {
        let alts = detect_alternative_launchers_internal().await?;
        if alts.is_empty() {
            let msg = "Blocked for safety: no alternative launcher detected. Install Lawnchair, Fossify Launcher, or Nova first.".to_string();
            emit_log(app, state, "warn", "debloater", msg.clone(), None).await;
            return Ok(CommandResult {
                ok: false,
                exit_code: Some(1),
                stdout: String::new(),
                stderr: msg.clone(),
                command: format!("safety-check {}", package_id),
                needs_root: false,
                message: msg,
            });
        }
    }

    let action = if enable {
        vec!["shell", "pm", "enable", package_id]
    } else {
        vec!["shell", "pm", "disable-user", "--user", "0", package_id]
    };

    let mut res = run_adb_logged(app, state, &action, 12, false).await?;

    if !res.ok && res.needs_root && use_root_fallback {
        let root_ok = check_su_daemon_active().await;
        if root_ok {
            let root_cmd = if enable {
                format!("pm enable {}", package_id)
            } else {
                format!("pm disable-user --user 0 {}", package_id)
            };
            emit_log(
                app,
                state,
                "info",
                "debloater",
                format!("Retrying {} with temporary root daemon...", package_id),
                Some(format!("adb shell /data/local/tmp/su -c \"{}\"", root_cmd)),
            )
            .await;
            res = run_adb_logged(
                app,
                state,
                &["shell", "/data/local/tmp/su", "-c", &root_cmd],
                15,
                false,
            )
            .await?;
        }
    }

    Ok(res)
}

#[tauri::command]
pub async fn toggle_package(
    package_id: String,
    enable: bool,
    use_root_fallback: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    toggle_package_internal(
        &app,
        &state,
        &package_id,
        enable,
        use_root_fallback.unwrap_or(true),
    )
    .await
}

#[tauri::command]
pub async fn batch_toggle_packages(
    packages: Vec<String>,
    enable: bool,
    use_root_fallback: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<CommandResult>, String> {
    let total = packages.len();
    let mut results = Vec::with_capacity(total);
    let fallback = use_root_fallback.unwrap_or(true);

    for (idx, pkg) in packages.iter().enumerate() {
        let pct = ((idx as f64) / (total.max(1) as f64)) * 100.0;
        emit_operation_progress(
            &app,
            OperationProgress {
                operation: "batch_debloat".to_string(),
                step: pkg.clone(),
                message: format!(
                    "{} {} ({}/{})",
                    if enable { "Enabling" } else { "Disabling" },
                    pkg,
                    idx + 1,
                    total
                ),
                percent: Some(pct),
                done: false,
                success: None,
            },
        );

        let res = toggle_package_internal(&app, &state, pkg, enable, fallback).await?;
        results.push(res);
    }

    let ok_count = results.iter().filter(|r| r.ok).count();
    emit_operation_progress(
        &app,
        OperationProgress {
            operation: "batch_debloat".to_string(),
            step: "done".to_string(),
            message: format!("Completed {}/{} package updates.", ok_count, total),
            percent: Some(100.0),
            done: true,
            success: Some(ok_count == total),
        },
    );

    Ok(results)
}

#[tauri::command]
pub async fn export_debloat_backup(
    path: String,
    disabled_packages: Vec<String>,
    device_model: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let backup = DebloatBackup {
        schema_version: 1,
        exported_at: Utc::now().to_rfc3339(),
        device_model,
        disabled_packages,
    };
    let json = serde_json::to_string_pretty(&backup)
        .map_err(|e| format!("Failed serializing backup: {}", e))?;
    tokio::fs::write(&path, json)
        .await
        .map_err(|e| format!("Failed writing backup file: {}", e))?;

    emit_log(
        &app,
        &state,
        "success",
        "debloater",
        format!("Exported debloat backup to {}", path),
        None,
    )
    .await;
    Ok(path)
}

#[tauri::command]
pub async fn import_debloat_backup(path: String) -> Result<DebloatBackup, String> {
    let raw = tokio::fs::read_to_string(&path)
        .await
        .map_err(|e| format!("Failed reading backup file: {}", e))?;
    let backup: DebloatBackup = serde_json::from_str(&raw)
        .map_err(|e| format!("Invalid backup JSON format: {}", e))?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_devices_states() {
        let sample = "\
List of devices attached
* daemon started successfully
G0W123456789\tdevice
G0W987654321\tunauthorized
G0W111222333\tsideload
G0W444555666\trecovery
";
        let parsed = parse_adb_devices_output(sample);
        assert_eq!(parsed.len(), 4);
        assert_eq!(parsed[0], ("G0W123456789".to_string(), "device".to_string()));
        assert_eq!(parsed[1], ("G0W987654321".to_string(), "unauthorized".to_string()));
        assert_eq!(parsed[2], ("G0W111222333".to_string(), "sideload".to_string()));
        assert_eq!(parsed[3], ("G0W444555666".to_string(), "recovery".to_string()));
    }

    #[test]
    fn parses_fastboot_devices() {
        let sample = "G0W123456789\tfastboot\n";
        let parsed = parse_fastboot_devices_output(sample);
        assert_eq!(parsed, vec!["G0W123456789".to_string()]);
    }
}
