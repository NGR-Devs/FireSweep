use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tauri::{AppHandle, State};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::logger::{emit_log, emit_operation_progress};
use crate::profiles::match_device_profile;
use crate::state::{
    AppState, CommandResult, DeviceProps, DeviceState, DeviceStatus, OperationProgress,
};
use crate::tools::{create_hidden_path_command, resolve_adb_path, resolve_fastboot_path};

const ADB_SERVER_ADDR: &str = "127.0.0.1:5037";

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdbDiagnosticResult {
    pub adb_path: Option<String>,
    pub fastboot_path: Option<String>,
    pub server_listening: bool,
    pub adb_version: Option<String>,
    pub raw_adb_devices: String,
    pub raw_fastboot_devices: String,
    pub detected_count: usize,
    pub error: Option<String>,
}

pub fn parse_adb_devices_output(output: &str) -> Vec<(String, String)> {
    let mut results = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if trimmed.is_empty()
            || lower.starts_with("list of devices")
            || trimmed.starts_with('*')
            || lower.starts_with("adb server")
            || lower.starts_with("daemon ")
            || lower.starts_with("killing...")
            || lower.contains("doesn't match this client")
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        if let (Some(serial), Some(state)) = (parts.next(), parts.next()) {
            let state_lower = state.to_ascii_lowercase();
            let valid_state = matches!(
                state_lower.as_str(),
                "device" | "recovery" | "sideload" | "unauthorized" | "offline" | "bootloader"
            );
            if !serial.is_empty() && valid_state {
                results.push((serial.to_string(), state_lower));
            }
        }
    }
    results
}

pub fn select_best_adb_device(devices: &[(String, String)]) -> Option<(String, DeviceState)> {
    let rank = |mode: &str| -> (u8, DeviceState) {
        match mode {
            "device" => (5, DeviceState::Adb),
            "sideload" => (4, DeviceState::Sideload),
            "recovery" => (3, DeviceState::Recovery),
            "unauthorized" => (2, DeviceState::Unauthorized),
            "offline" => (1, DeviceState::Offline),
            _ => (0, DeviceState::Disconnected),
        }
    };

    devices
        .iter()
        .map(|(serial, mode)| {
            let (score, state) = rank(mode.as_str());
            (score, serial, state)
        })
        .filter(|(score, _, _)| *score > 0)
        .max_by_key(|(score, _, _)| *score)
        .map(|(_, serial, state)| (serial.clone(), state))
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

pub fn parse_getprop_dump(output: &str) -> DeviceProps {
    let mut props = DeviceProps::default();
    let mut fallback_lineage: Option<String> = None;
    let mut modversion: Option<String> = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        if let Some((raw_key, raw_rest)) = trimmed[1..].split_once("]: [") {
            let key = raw_key.trim();
            let val = raw_rest.trim_end_matches(']').trim();
            if val.is_empty() {
                continue;
            }
            match key {
                "ro.product.device" => props.device = Some(val.to_string()),
                "ro.product.model" => props.model = Some(val.to_string()),
                "ro.product.name" => props.name = Some(val.to_string()),
                "ro.build.version.name" => props.fire_os_version = Some(val.to_string()),
                "ro.build.display.id" => props.display_id = Some(val.to_string()),
                "ro.build.version.release" => props.android_version = Some(val.to_string()),
                "ro.build.version.incremental" => props.incremental = Some(val.to_string()),
                "ro.lineage.display.version" => props.lineage_version = Some(val.to_string()),
                "ro.lineage.version" => fallback_lineage = Some(val.to_string()),
                "ro.modversion" => modversion = Some(val.to_string()),
                _ => {}
            }
        }
    }

    if props.lineage_version.is_none() {
        props.lineage_version = fallback_lineage.or(modversion);
    }

    props
}

pub async fn is_adb_server_listening() -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_millis(250),
            TcpStream::connect(ADB_SERVER_ADDR)
        )
        .await,
        Ok(Ok(_))
    )
}

pub async fn kill_adb_server_detached(adb: &Path) {
    let mut cmd = create_hidden_path_command(adb);
    cmd.arg("kill-server")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Ok(mut child) = cmd.spawn() {
        let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    }
    tokio::time::sleep(Duration::from_millis(400)).await;
}

pub async fn start_adb_server_detached(adb: &Path) -> Result<(), String> {
    // Use Stdio::null on all streams so the forked ADB daemon on Windows never
    // inherits open pipe handles that would deadlock cmd.output().
    let mut cmd = create_hidden_path_command(adb);
    cmd.arg("start-server")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed spawning adb start-server: {}", e))?;

    let _ = tokio::time::timeout(Duration::from_secs(12), child.wait()).await;

    for _ in 0..10 {
        if is_adb_server_listening().await {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    Err("ADB server did not start listening on 127.0.0.1:5037.".to_string())
}

pub async fn query_adb_devices_tcp() -> Result<String, String> {
    let mut stream = tokio::time::timeout(
        Duration::from_secs(2),
        TcpStream::connect(ADB_SERVER_ADDR),
    )
    .await
    .map_err(|_| "Timed out connecting to ADB daemon on 127.0.0.1:5037.".to_string())?
    .map_err(|e| format!("Could not connect to ADB daemon: {}", e))?;

    tokio::time::timeout(Duration::from_secs(2), stream.write_all(b"000ehost:devices-l"))
        .await
        .map_err(|_| "Timed out sending host:devices-l to ADB daemon.".to_string())?
        .map_err(|e| format!("Failed writing to ADB daemon: {}", e))?;

    let mut status = [0u8; 4];
    tokio::time::timeout(Duration::from_secs(2), stream.read_exact(&mut status))
        .await
        .map_err(|_| "Timed out reading ADB daemon status.".to_string())?
        .map_err(|e| format!("Failed reading ADB daemon status: {}", e))?;

    let mut len_buf = [0u8; 4];
    tokio::time::timeout(Duration::from_secs(2), stream.read_exact(&mut len_buf))
        .await
        .map_err(|_| "Timed out reading ADB payload length.".to_string())?
        .map_err(|e| format!("Failed reading ADB payload length: {}", e))?;

    let len_str = std::str::from_utf8(&len_buf)
        .map_err(|_| "Invalid UTF-8 length prefix from ADB daemon.".to_string())?;
    let payload_len = usize::from_str_radix(len_str, 16)
        .map_err(|_| format!("Invalid hex payload length from ADB daemon: {}", len_str))?;

    if payload_len > 256 * 1024 {
        return Err("ADB daemon returned unexpectedly large device list.".to_string());
    }

    let mut payload = vec![0u8; payload_len];
    if payload_len > 0 {
        tokio::time::timeout(Duration::from_secs(2), stream.read_exact(&mut payload))
            .await
            .map_err(|_| "Timed out reading ADB device list payload.".to_string())?
            .map_err(|e| format!("Failed reading ADB device list payload: {}", e))?;
    }

    let text = String::from_utf8_lossy(&payload).to_string();
    if &status == b"OKAY" {
        Ok(text)
    } else {
        Err(format!("ADB daemon returned error: {}", text))
    }
}

async fn run_adb_raw_once(
    adb: &Path,
    args: &[&str],
    timeout_secs: u64,
) -> Result<(Option<i32>, String, String), String> {
    let mut cmd = create_hidden_path_command(adb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let output = tokio::time::timeout(Duration::from_secs(timeout_secs), cmd.output())
        .await
        .map_err(|_| {
            format!(
                "ADB command timed out after {}s: adb {}",
                timeout_secs,
                args.join(" ")
            )
        })?
        .map_err(|e| format!("Failed executing adb: {}", e))?;

    Ok((
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).trim().to_string(),
        String::from_utf8_lossy(&output.stderr).trim().to_string(),
    ))
}

pub async fn run_adb_raw(
    args: &[&str],
    timeout_secs: u64,
) -> Result<(Option<i32>, String, String), String> {
    let adb = resolve_adb_path()
        .ok_or_else(|| "Google platform-tools (adb) not installed yet.".to_string())?;

    let is_server_ctrl = matches!(args.first().copied(), Some("kill-server") | Some("start-server"));
    if !is_server_ctrl && !is_adb_server_listening().await {
        start_adb_server_detached(&adb).await?;
    }

    let effective_timeout = timeout_secs.max(if args.first() == Some(&"devices") { 12 } else { timeout_secs });
    let first_attempt = run_adb_raw_once(&adb, args, effective_timeout).await;

    match first_attempt {
        Ok((code, stdout, stderr)) => {
            let combined_lower = format!("{}\n{}", stdout, stderr).to_ascii_lowercase();
            if !is_server_ctrl && combined_lower.contains("doesn't match this client") {
                kill_adb_server_detached(&adb).await;
                start_adb_server_detached(&adb).await?;
                return run_adb_raw_once(&adb, args, effective_timeout).await;
            }
            Ok((code, stdout, stderr))
        }
        Err(err) => {
            if !is_server_ctrl && args.first() == Some(&"devices") && err.contains("timed out") {
                kill_adb_server_detached(&adb).await;
                start_adb_server_detached(&adb).await?;
                return run_adb_raw_once(&adb, args, effective_timeout).await;
            }
            Err(err)
        }
    }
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
    if !is_adb_server_listening().await {
        start_adb_server_detached(&adb).await?;
    }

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
    let (_, stdout, _) = run_adb_raw(&["shell", "getprop", key], 5).await.ok()?;
    let val = stdout.trim();
    if val.is_empty() {
        None
    } else {
        Some(val.to_string())
    }
}

pub async fn query_device_props() -> DeviceProps {
    // Run plain `getprop` without shell quoting so Windows/toybox never breaks parsing
    if let Ok((Some(0), stdout, _)) = run_adb_raw(&["shell", "getprop"], 8).await {
        let parsed = parse_getprop_dump(&stdout);
        if parsed.device.is_some()
            || parsed.model.is_some()
            || parsed.android_version.is_some()
            || parsed.lineage_version.is_some()
        {
            return parsed;
        }
    }

    DeviceProps {
        device: read_prop("ro.product.device").await,
        model: read_prop("ro.product.model").await,
        name: read_prop("ro.product.name").await,
        fire_os_version: read_prop("ro.build.version.name").await,
        display_id: read_prop("ro.build.display.id").await,
        android_version: read_prop("ro.build.version.release").await,
        incremental: read_prop("ro.build.version.incremental").await,
        lineage_version: read_prop("ro.lineage.display.version").await,
    }
}

async fn query_battery_level() -> Option<u8> {
    let (_, stdout, _) = run_adb_raw(&["shell", "dumpsys", "battery"], 6).await.ok()?;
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

pub async fn detect_root_status() -> (String, Option<String>) {
    // 1. Standard su (Magisk / KernelSU / SuperSU / LineageOS userdebug su)
    if let Ok((Some(0), stdout, stderr)) = run_adb_raw(&["shell", "su", "-c", "id"], 4).await {
        let text = format!("{}\n{}", stdout, stderr);
        if text.contains("uid=0") {
            let mut magisk_ver: Option<String> = None;
            if let Ok((Some(0), mv_out, _)) =
                run_adb_raw(&["shell", "su", "-c", "magisk -v"], 4).await
            {
                let ver = mv_out.lines().next().unwrap_or("").trim();
                if !ver.is_empty() && !ver.to_ascii_lowercase().contains("not found") {
                    magisk_ver = Some(ver.to_string());
                }
            }
            if magisk_ver.is_none() {
                if let Ok((Some(0), mv_out, _)) = run_adb_raw(&["shell", "magisk", "-v"], 4).await {
                    let ver = mv_out.lines().next().unwrap_or("").trim();
                    if !ver.is_empty() && !ver.to_ascii_lowercase().contains("not found") {
                        magisk_ver = Some(ver.to_string());
                    }
                }
            }
            if magisk_ver.is_some() {
                return ("magisk".to_string(), magisk_ver);
            }
            return ("su".to_string(), None);
        }
    }

    // 2. adb root shell
    if let Ok((Some(0), stdout, stderr)) = run_adb_raw(&["shell", "id"], 4).await {
        let text = format!("{}\n{}", stdout, stderr);
        if text.contains("uid=0") {
            return ("adb_root".to_string(), None);
        }
    }

    // 3. wacown temporary root daemon
    if let Ok((Some(0), stdout, stderr)) =
        run_adb_raw(&["shell", "/data/local/tmp/su", "-c", "id"], 4).await
    {
        let text = format!("{}\n{}", stdout, stderr);
        if text.contains("uid=0") {
            return ("wacown".to_string(), None);
        }
    }

    ("none".to_string(), None)
}

pub async fn check_su_daemon_active() -> bool {
    let (method, _) = detect_root_status().await;
    method != "none"
}

pub async fn poll_device_status_internal(
    app: &AppHandle,
    state: &AppState,
    force_log: bool,
) -> DeviceStatus {
    let adb_path = resolve_adb_path();
    let fb_path = resolve_fastboot_path();
    let tools_ready = adb_path.is_some() && fb_path.is_some();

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

    // Prefer direct TCP protocol against 127.0.0.1:5037 to avoid Windows pipe deadlocks
    // and client/server version clashes with external C:\adb\adb.exe daemons.
    let adb_list_result = if let Some(ref adb) = adb_path {
        if !is_adb_server_listening().await {
            if let Err(err) = start_adb_server_detached(adb).await {
                Err(err)
            } else {
                match query_adb_devices_tcp().await {
                    Ok(out) => Ok(out),
                    Err(_) => run_adb_raw(&["devices", "-l"], 12).await.map(|(_, o, _)| o),
                }
            }
        } else {
            match query_adb_devices_tcp().await {
                Ok(out) => Ok(out),
                Err(_) => run_adb_raw(&["devices", "-l"], 12).await.map(|(_, o, _)| o),
            }
        }
    } else {
        Err("ADB binary not found.".to_string())
    };

    match adb_list_result {
        Ok(stdout) => {
            let devices = parse_adb_devices_output(&stdout);
            if let Some((serial, dev_state)) = select_best_adb_device(&devices) {
                new_status.serial = Some(serial);
                new_status.state = dev_state;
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
        let (root_method, magisk_version) = detect_root_status().await;
        new_status.temp_root_active = root_method != "none";
        new_status.root_method = root_method;
        new_status.magisk_version = magisk_version;

        if new_status.state == DeviceState::Adb {
            new_status.battery_level = query_battery_level().await;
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

    let (state_changed, serial_changed, error_changed) = {
        let mut last = state.last_status.lock().await;
        let changed = (
            last.state != new_status.state,
            last.serial != new_status.serial,
            last.error != new_status.error,
        );
        *last = new_status.clone();
        changed
    };

    if error_changed {
        if let Some(ref err_msg) = new_status.error {
            emit_log(
                app,
                state,
                "error",
                "adb",
                format!("ADB poll error: {}", err_msg),
                None,
            )
            .await;
        }
    }

    if force_log || state_changed || serial_changed {
        let msg = match new_status.state {
            DeviceState::Disconnected => "Device disconnected.".to_string(),
            DeviceState::Offline => "Device detected in offline state. Reconnect USB cable or restart ADB server.".to_string(),
            DeviceState::Unauthorized => {
                "Device detected but unauthorized. Check tablet screen to allow USB debugging.".to_string()
            }
            DeviceState::Adb => format!(
                "ADB connected: {} ({}) [root={}]",
                new_status.props.model.clone().unwrap_or_else(|| "unknown".to_string()),
                new_status.props.device.clone().unwrap_or_else(|| "unknown".to_string()),
                new_status.root_method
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
pub async fn test_adb_connection(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AdbDiagnosticResult, String> {
    let adb = resolve_adb_path();
    let fb = resolve_fastboot_path();
    let adb_path_str = adb.as_ref().map(|p| p.to_string_lossy().to_string());
    let fb_path_str = fb.as_ref().map(|p| p.to_string_lossy().to_string());

    let mut error: Option<String> = None;
    let mut adb_version: Option<String> = None;
    let mut raw_adb_devices = String::new();
    let mut raw_fb_devices = String::new();

    if let Some(ref adb_bin) = adb {
        if let Ok((_, out, _)) = run_adb_raw_once(adb_bin, &["version"], 5).await {
            adb_version = out.lines().next().map(|s| s.trim().to_string());
        }
        if !is_adb_server_listening().await {
            if let Err(e) = start_adb_server_detached(adb_bin).await {
                error = Some(e);
            }
        }
        match query_adb_devices_tcp().await {
            Ok(tcp_out) => {
                raw_adb_devices = tcp_out;
            }
            Err(tcp_err) => match run_adb_raw(&["devices", "-l"], 12).await {
                Ok((_, cli_out, cli_err)) => {
                    raw_adb_devices = if cli_out.is_empty() { cli_err } else { cli_out };
                }
                Err(cli_err) => {
                    error = Some(format!("TCP: {} | CLI: {}", tcp_err, cli_err));
                }
            },
        }
    } else {
        error = Some("No adb executable found on system.".to_string());
    }

    if fb.is_some() {
        if let Ok((_, out, err)) = run_fastboot_raw(&["devices"], 4).await {
            raw_fb_devices = if out.is_empty() { err } else { out };
        }
    }

    let server_listening = is_adb_server_listening().await;
    let detected_count = parse_adb_devices_output(&raw_adb_devices).len()
        + parse_fastboot_devices_output(&raw_fb_devices).len();

    emit_log(
        &app,
        &state,
        if error.is_some() { "error" } else if detected_count > 0 { "success" } else { "warn" },
        "adb-test",
        format!(
            "ADB test: server_listening={}, detected={}, adb_raw='{}', fb_raw='{}'",
            server_listening,
            detected_count,
            raw_adb_devices.replace('\n', " | "),
            raw_fb_devices.replace('\n', " | ")
        ),
        Some("host:devices-l".to_string()),
    )
    .await;

    Ok(AdbDiagnosticResult {
        adb_path: adb_path_str,
        fastboot_path: fb_path_str,
        server_listening,
        adb_version,
        raw_adb_devices,
        raw_fastboot_devices: raw_fb_devices,
        detected_count,
        error,
    })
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
    let adb = resolve_adb_path()
        .ok_or_else(|| "Google platform-tools (adb) not installed yet.".to_string())?;

    emit_log(
        &app,
        &state,
        "info",
        "adb",
        "Restarting ADB daemon cleanly in detached mode...",
        Some("adb kill-server && adb start-server".to_string()),
    )
    .await;

    kill_adb_server_detached(&adb).await;
    match start_adb_server_detached(&adb).await {
        Ok(()) => {
            emit_log(
                &app,
                &state,
                "success",
                "adb",
                "ADB daemon restarted and listening on 127.0.0.1:5037.",
                None,
            )
            .await;
            Ok(CommandResult {
                ok: true,
                exit_code: Some(0),
                stdout: "ADB daemon listening on 127.0.0.1:5037".to_string(),
                stderr: String::new(),
                command: "adb kill-server && adb start-server".to_string(),
                needs_root: false,
                message: "ADB server restarted cleanly.".to_string(),
            })
        }
        Err(err) => {
            emit_log(&app, &state, "error", "adb", err.clone(), None).await;
            Ok(CommandResult {
                ok: false,
                exit_code: Some(1),
                stdout: String::new(),
                stderr: err.clone(),
                command: "adb kill-server && adb start-server".to_string(),
                needs_root: false,
                message: err,
            })
        }
    }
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
        let (method, _) = detect_root_status().await;
        if method != "none" {
            let root_cmd = if enable {
                format!("pm enable {}", package_id)
            } else {
                format!("pm disable-user --user 0 {}", package_id)
            };
            let args: Vec<&str> = match method.as_str() {
                "magisk" | "su" => vec!["shell", "su", "-c", &root_cmd],
                "wacown" => vec!["shell", "/data/local/tmp/su", "-c", &root_cmd],
                _ => vec!["shell", &root_cmd],
            };
            emit_log(
                app,
                state,
                "info",
                "debloater",
                format!("Retrying {} with root ({})...", package_id, method),
                Some(format!("adb {}", args.join(" "))),
            )
            .await;
            res = run_adb_logged(app, state, &args, 15, false).await?;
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
    fn parses_adb_devices_states_and_ignores_noise() {
        let sample = "\
List of devices attached
* daemon started successfully
adb server version (41) doesn't match this client (40); killing...
G0W123456789\tdevice product:lineage_raspite model:KFRAPWI device:raspite transport_id:1
G0W987654321\tunauthorized usb:1-2
G0W111222333\tsideload
G0W444555666\trecovery
G0W777888999\toffline
";
        let parsed = parse_adb_devices_output(sample);
        assert_eq!(parsed.len(), 5);
        assert_eq!(parsed[0], ("G0W123456789".to_string(), "device".to_string()));
        assert_eq!(parsed[4], ("G0W777888999".to_string(), "offline".to_string()));
    }

    #[test]
    fn selects_active_device_over_offline() {
        let devices = vec![
            ("OLD111".to_string(), "offline".to_string()),
            ("NEW222".to_string(), "device".to_string()),
            ("AUTH333".to_string(), "unauthorized".to_string()),
        ];
        assert_eq!(
            select_best_adb_device(&devices),
            Some(("NEW222".to_string(), DeviceState::Adb))
        );
    }

    #[test]
    fn parses_getprop_dump_with_lineage_version() {
        let dump = "\
[ro.product.device]: [raspite]
[ro.product.model]: [KFRAPWI]
[ro.build.version.release]: [14]
[ro.lineage.display.version]: [21.0-20261220-UNOFFICIAL-raspite]
[ro.build.display.id]: [AP2A.240905.003]
";
        let props = parse_getprop_dump(dump);
        assert_eq!(props.device.as_deref(), Some("raspite"));
        assert_eq!(props.model.as_deref(), Some("KFRAPWI"));
        assert_eq!(props.android_version.as_deref(), Some("14"));
        assert_eq!(
            props.lineage_version.as_deref(),
            Some("21.0-20261220-UNOFFICIAL-raspite")
        );
    }

    #[test]
    fn parses_fastboot_devices() {
        let sample = "G0W123456789\tfastboot\n";
        let parsed = parse_fastboot_devices_output(sample);
        assert_eq!(parsed, vec!["G0W123456789".to_string()]);
    }
}
