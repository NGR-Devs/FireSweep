use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::logger::{emit_download_progress, emit_log};
use crate::state::{AppState, DownloadProgress};

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolsStatus {
    pub ready: bool,
    pub bin_dir: String,
    pub adb_path: Option<String>,
    pub fastboot_path: Option<String>,
    pub adb_version: Option<String>,
    pub fastboot_version: Option<String>,
    pub platform_os: String,
}

#[allow(unused_mut)]
pub fn create_hidden_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

#[allow(unused_mut)]
pub fn create_hidden_path_command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn app_data_root() -> PathBuf {
    if let Some(local) = dirs::data_local_dir() {
        return local.join("FireSweep");
    }
    if let Some(home) = dirs::home_dir() {
        return home.join(".firesweep");
    }
    PathBuf::from(".firesweep")
}

pub fn bin_dir() -> PathBuf {
    app_data_root().join("bin")
}

pub fn cache_dir() -> PathBuf {
    app_data_root().join("cache")
}

pub fn apks_cache_dir() -> PathBuf {
    cache_dir().join("apks")
}

pub fn updates_cache_dir() -> PathBuf {
    cache_dir().join("updates")
}

pub fn drivers_dir() -> PathBuf {
    app_data_root().join("drivers")
}

pub fn tmp_dir() -> PathBuf {
    app_data_root().join("tmp")
}

pub fn user_profiles_dir() -> PathBuf {
    app_data_root().join("profiles")
}

pub fn adb_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "adb.exe"
    } else {
        "adb"
    }
}

pub fn fastboot_binary_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "fastboot.exe"
    } else {
        "fastboot"
    }
}

pub fn resolve_adb_path() -> Option<PathBuf> {
    let candidate = bin_dir().join(adb_binary_name());
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

pub fn resolve_fastboot_path() -> Option<PathBuf> {
    let candidate = bin_dir().join(fastboot_binary_name());
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

pub fn platform_tools_url() -> &'static str {
    if cfg!(target_os = "windows") {
        "https://dl.google.com/android/repository/platform-tools-latest-windows.zip"
    } else if cfg!(target_os = "macos") {
        "https://dl.google.com/android/repository/platform-tools-latest-darwin.zip"
    } else {
        "https://dl.google.com/android/repository/platform-tools-latest-linux.zip"
    }
}

async fn query_version_first_line(path: &Path, arg: &str) -> Option<String> {
    let mut cmd = create_hidden_path_command(path);
    cmd.arg(arg);
    let output = tokio::time::timeout(std::time::Duration::from_secs(5), cmd.output())
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|s| s.to_string())
}

pub async fn get_tools_status_internal() -> ToolsStatus {
    let adb = resolve_adb_path();
    let fastboot = resolve_fastboot_path();
    let adb_version = match &adb {
        Some(p) => query_version_first_line(p, "version").await,
        None => None,
    };
    let fastboot_version = match &fastboot {
        Some(p) => query_version_first_line(p, "--version").await,
        None => None,
    };

    ToolsStatus {
        ready: adb.is_some() && fastboot.is_some(),
        bin_dir: bin_dir().to_string_lossy().to_string(),
        adb_path: adb.map(|p| p.to_string_lossy().to_string()),
        fastboot_path: fastboot.map(|p| p.to_string_lossy().to_string()),
        adb_version,
        fastboot_version,
        platform_os: std::env::consts::OS.to_string(),
    }
}

pub async fn download_file_with_progress(
    app: &AppHandle,
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    task_id: &str,
    label: &str,
) -> Result<(u64, String), String> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("Failed to create destination folder: {}", e))?;
    }

    emit_download_progress(
        app,
        DownloadProgress {
            task_id: task_id.to_string(),
            label: label.to_string(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: Some(0.0),
            status: "downloading".to_string(),
        },
    );

    let response = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Network request failed for {}: {}", url, e))?;

    if !response.status().is_success() {
        let code = response.status();
        emit_download_progress(
            app,
            DownloadProgress {
                task_id: task_id.to_string(),
                label: label.to_string(),
                downloaded_bytes: 0,
                total_bytes: None,
                percent: None,
                status: "error".to_string(),
            },
        );
        return Err(format!("Download failed with HTTP {} for {}", code, url));
    }

    let total = response.content_length();
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| format!("Failed to create output file: {}", e))?;

    let mut stream = response.bytes_stream();
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_emit_step: u64 = 0;

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| format!("Download stream interrupted: {}", e))?;
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Failed writing downloaded data: {}", e))?;
        downloaded += chunk.len() as u64;

        let should_emit = match total {
            Some(t) if t > 0 => {
                let pct = (downloaded * 100) / t;
                if pct >= last_emit_step + 2 || downloaded == t {
                    last_emit_step = pct;
                    true
                } else {
                    false
                }
            }
            _ => downloaded >= last_emit_step + 262_144,
        };

        if should_emit {
            let pct = total.and_then(|t| {
                if t > 0 {
                    Some(((downloaded as f64 / t as f64) * 100.0).min(100.0))
                } else {
                    None
                }
            });
            emit_download_progress(
                app,
                DownloadProgress {
                    task_id: task_id.to_string(),
                    label: label.to_string(),
                    downloaded_bytes: downloaded,
                    total_bytes: total,
                    percent: pct,
                    status: "downloading".to_string(),
                },
            );
            if total.is_none() {
                last_emit_step = downloaded;
            }
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("Failed flushing downloaded file: {}", e))?;

    let digest = hasher.finalize();
    let hex_sha = digest.iter().map(|b| format!("{:02x}", b)).collect::<String>();

    emit_download_progress(
        app,
        DownloadProgress {
            task_id: task_id.to_string(),
            label: label.to_string(),
            downloaded_bytes: downloaded,
            total_bytes: Some(downloaded),
            percent: Some(100.0),
            status: "completed".to_string(),
        },
    );

    Ok((downloaded, hex_sha))
}

pub fn extract_zip_safe(zip_path: &Path, dest_dir: &Path, strip_top_dir: bool) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to create extraction directory: {}", e))?;

    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("Failed to open zip archive {}: {}", zip_path.display(), e))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("Invalid zip archive {}: {}", zip_path.display(), e))?;

    let mut extracted = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Failed reading zip entry {}: {}", i, e))?;

        let enclosed = match entry.enclosed_name() {
            Some(path) => path.to_path_buf(),
            None => continue,
        };

        let rel_path = if strip_top_dir {
            let mut comps = enclosed.components();
            let _ = comps.next();
            let rest: PathBuf = comps.collect();
            if rest.as_os_str().is_empty() {
                continue;
            }
            rest
        } else {
            enclosed
        };

        let out_path = dest_dir.join(&rel_path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("Failed creating directory {}: {}", out_path.display(), e))?;
        } else {
            if let Some(parent) = out_path.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating parent directory: {}", e))?;
            }
            let mut out_file = std::fs::File::create(&out_path)
                .map_err(|e| format!("Failed creating file {}: {}", out_path.display(), e))?;
            io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("Failed extracting file {}: {}", out_path.display(), e))?;

            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Some(mode) = entry.unix_mode() {
                    let _ = std::fs::set_permissions(&out_path, std::fs::Permissions::from_mode(mode));
                }
            }
            extracted.push(out_path);
        }
    }

    Ok(extracted)
}

#[tauri::command]
pub async fn get_tools_status() -> Result<ToolsStatus, String> {
    Ok(get_tools_status_internal().await)
}

#[tauri::command]
pub async fn ensure_platform_tools(
    force: Option<bool>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ToolsStatus, String> {
    let force_download = force.unwrap_or(false);
    if !force_download {
        let current = get_tools_status_internal().await;
        if current.ready {
            return Ok(current);
        }
    }

    let url = platform_tools_url();
    let zip_dest = cache_dir().join("platform-tools-latest.zip");
    let target_bin = bin_dir();

    emit_log(
        &app,
        &state,
        "info",
        "tools",
        format!("Downloading Google platform-tools from {}", url),
        None,
    )
    .await;

    let (bytes, sha256) = download_file_with_progress(
        &app,
        &state.http_client,
        url,
        &zip_dest,
        "platform_tools",
        "Google platform-tools",
    )
    .await?;

    emit_log(
        &app,
        &state,
        "info",
        "tools",
        format!("Downloaded {} bytes (SHA-256: {})", bytes, &sha256[..16]),
        None,
    )
    .await;

    let zip_clone = zip_dest.clone();
    let bin_clone = target_bin.clone();
    let extracted = tokio::task::spawn_blocking(move || {
        extract_zip_safe(&zip_clone, &bin_clone, true)
    })
    .await
    .map_err(|e| format!("Extraction task panicked: {}", e))??;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for name in ["adb", "fastboot", "mke2fs", "e2fsdroid"] {
            let p = target_bin.join(name);
            if p.is_file() {
                let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
            }
        }
    }

    let updated = get_tools_status_internal().await;
    if !updated.ready {
        return Err("Platform tools extracted but adb or fastboot binary was not found.".to_string());
    }

    emit_log(
        &app,
        &state,
        "success",
        "tools",
        format!(
            "Extracted {} files to {}. ADB: {}",
            extracted.len(),
            updated.bin_dir,
            updated.adb_version.clone().unwrap_or_else(|| "ok".to_string())
        ),
        None,
    )
    .await;

    Ok(updated)
}
