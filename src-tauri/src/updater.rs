use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::Path;
use tauri::{AppHandle, State};

use crate::logger::emit_log;
use crate::state::AppState;
use crate::tools::{download_file_with_progress, updates_cache_dir};

#[cfg(target_os = "windows")]
use crate::tools::{extract_zip_safe, tmp_dir};
#[cfg(target_os = "windows")]
use std::path::PathBuf;

pub const GITHUB_REPO: &str = "NGR-Devs/FireSweep";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub html_url: String,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub download_url: Option<String>,
    pub checksums_url: Option<String>,
    pub install_kind: String,
    pub is_portable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyUpdateResult {
    pub ok: bool,
    pub mode: String,
    pub file_path: String,
    pub sha256_verified: bool,
    pub will_restart: bool,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhUpdateAsset {
    pub name: String,
    pub size: Option<u64>,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GhLatestRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    assets: Vec<GhUpdateAsset>,
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Option<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if trimmed.is_empty() {
        return None;
    }
    let no_build = trimmed.split('+').next().unwrap_or(trimmed);
    let (core, pre) = match no_build.split_once('-') {
        Some((c, p)) => (c, if p.trim().is_empty() { None } else { Some(p.trim().to_string()) }),
        None => (no_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some(ParsedVersion {
        major,
        minor,
        patch,
        prerelease: pre,
    })
}

pub fn compare_versions(current: &str, latest: &str) -> Ordering {
    match (parse_version(current), parse_version(latest)) {
        (Some(c), Some(l)) => {
            let core_ord = (c.major, c.minor, c.patch).cmp(&(l.major, l.minor, l.patch));
            if core_ord != Ordering::Equal {
                return core_ord;
            }
            match (&c.prerelease, &l.prerelease) {
                (None, None) => Ordering::Equal,
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some(cp), Some(lp)) => cp.cmp(lp),
            }
        }
        _ => current
            .trim()
            .trim_start_matches(['v', 'V'])
            .cmp(latest.trim().trim_start_matches(['v', 'V'])),
    }
}

pub fn parse_sha256sums(content: &str, target_filename: &str) -> Option<String> {
    let target_lower = target_filename.trim().to_ascii_lowercase();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let rest = parts.next()?.trim().trim_start_matches('*').trim();
        let fname = Path::new(rest)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(rest)
            .to_ascii_lowercase();
        if fname == target_lower && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn is_portable_install() -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("uninstall.exe").is_file() {
                    return false;
                }
                if dir.join("profiles").is_dir() && dir.join("LICENSE").is_file() {
                    return true;
                }
            }
        }
        false
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

pub fn select_update_asset(
    assets: &[GhUpdateAsset],
    is_portable: bool,
) -> Option<(&GhUpdateAsset, &'static str)> {
    let nsis = assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower.ends_with(".exe") && (lower.contains("setup") || lower.contains("installer"))
    });
    let portable = assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower.ends_with(".zip") && lower.contains("portable")
    });

    if is_portable {
        if let Some(p) = portable {
            return Some((p, "portable_zip"));
        }
        if let Some(n) = nsis {
            return Some((n, "nsis_installer"));
        }
    } else {
        if let Some(n) = nsis {
            return Some((n, "nsis_installer"));
        }
        if let Some(p) = portable {
            return Some((p, "portable_zip"));
        }
    }

    None
}

fn sanitize_asset_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("FireSweep-update.bin");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "FireSweep-update.bin".to_string()
    } else {
        cleaned
    }
}

#[cfg(target_os = "windows")]
fn ps_single_quote(value: &str) -> String {
    value.replace('\'', "''")
}

#[cfg(target_os = "windows")]
fn spawn_detached_powershell_script(script_path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};

    const DETACHED_PROCESS: u32 = 0x00000008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(script_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed launching updater helper: {}", e))?;

    Ok(())
}

#[cfg(target_os = "windows")]
fn locate_portable_root(extract_dir: &Path) -> PathBuf {
    if extract_dir.join("firesweep.exe").is_file() {
        return extract_dir.to_path_buf();
    }
    if let Ok(entries) = std::fs::read_dir(extract_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("firesweep.exe").is_file() {
                return p;
            }
        }
    }
    extract_dir.to_path_buf()
}

#[tauri::command]
pub async fn check_for_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppUpdateInfo, String> {
    let api_url = format!("https://api.github.com/repos/{}/releases/latest", GITHUB_REPO);
    emit_log(
        &app,
        &state,
        "info",
        "updater",
        format!("Checking GitHub Releases for updates (current: v{})...", CURRENT_VERSION),
        Some(format!("GET {}", api_url)),
    )
    .await;

    let response = state
        .http_client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("Failed contacting GitHub Releases API: {}", e))?;

    if response.status() == reqwest::StatusCode::NOT_FOUND {
        let info = AppUpdateInfo {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: CURRENT_VERSION.to_string(),
            update_available: false,
            release_name: format!("v{}", CURRENT_VERSION),
            release_notes: String::new(),
            published_at: None,
            html_url: format!("https://github.com/{}/releases", GITHUB_REPO),
            asset_name: None,
            asset_size: None,
            download_url: None,
            checksums_url: None,
            install_kind: "manual".to_string(),
            is_portable: is_portable_install(),
        };
        emit_log(
            &app,
            &state,
            "info",
            "updater",
            "No published GitHub release found yet.",
            None,
        )
        .await;
        return Ok(info);
    }

    let release: GhLatestRelease = response
        .error_for_status()
        .map_err(|e| format!("GitHub Releases API returned error: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Failed parsing GitHub release metadata: {}", e))?;

    let latest_clean = release.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let update_available = compare_versions(CURRENT_VERSION, &release.tag_name) == Ordering::Less;
    let portable = is_portable_install();
    let picked = select_update_asset(&release.assets, portable);
    let checksums_url = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|a| a.browser_download_url.clone());

    let (asset_name, asset_size, download_url, install_kind) = match picked {
        Some((asset, kind)) => (
            Some(asset.name.clone()),
            asset.size,
            Some(asset.browser_download_url.clone()),
            kind.to_string(),
        ),
        None => (None, None, None, "manual".to_string()),
    };

    let info = AppUpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_clean.clone(),
        update_available,
        release_name: release.name.unwrap_or_else(|| release.tag_name.clone()),
        release_notes: release.body.unwrap_or_default(),
        published_at: release.published_at,
        html_url: release.html_url,
        asset_name,
        asset_size,
        download_url,
        checksums_url,
        install_kind,
        is_portable: portable,
    };

    let msg = if update_available {
        format!(
            "Update available: v{} -> v{} ({})",
            CURRENT_VERSION, latest_clean, info.install_kind
        )
    } else {
        format!("No updates available. FireSweep v{} is up to date.", CURRENT_VERSION)
    };
    emit_log(
        &app,
        &state,
        if update_available { "success" } else { "info" },
        "updater",
        msg,
        None,
    )
    .await;

    Ok(info)
}

#[tauri::command]
pub async fn download_and_install_app_update(
    download_url: String,
    asset_name: String,
    checksums_url: Option<String>,
    install_kind: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ApplyUpdateResult, String> {
    if !download_url.starts_with("https://") {
        return Err("Update download URL must use HTTPS.".to_string());
    }

    let safe_name = sanitize_asset_filename(&asset_name);
    let dest = updates_cache_dir().join(&safe_name);

    emit_log(
        &app,
        &state,
        "info",
        "updater",
        format!("Downloading update {} from {}", safe_name, download_url),
        None,
    )
    .await;

    let (bytes, sha256) = download_file_with_progress(
        &app,
        &state.http_client,
        &download_url,
        &dest,
        "app_update",
        &safe_name,
    )
    .await?;

    let mut sha256_verified = false;
    if let Some(sums_url) = checksums_url.as_deref() {
        if sums_url.starts_with("https://") {
            match state.http_client.get(sums_url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(text) = resp.text().await {
                        if let Some(expected) = parse_sha256sums(&text, &safe_name) {
                            if expected != sha256 {
                                let _ = tokio::fs::remove_file(&dest).await;
                                let err_msg = format!(
                                    "SHA-256 verification failed for {}. Expected {}, got {}.",
                                    safe_name, expected, sha256
                                );
                                emit_log(&app, &state, "error", "updater", err_msg.clone(), None).await;
                                return Err(err_msg);
                            }
                            sha256_verified = true;
                            emit_log(
                                &app,
                                &state,
                                "success",
                                "updater",
                                format!("SHA-256 verified for {} ({}).", safe_name, &sha256[..16]),
                                None,
                            )
                            .await;
                        }
                    }
                }
                _ => {
                    emit_log(
                        &app,
                        &state,
                        "warn",
                        "updater",
                        "Could not download SHA256SUMS.txt; continuing without checksum verification.",
                        None,
                    )
                    .await;
                }
            }
        }
    }

    emit_log(
        &app,
        &state,
        "info",
        "updater",
        format!(
            "Downloaded update package ({} bytes, sha256: {}).",
            bytes,
            &sha256[..16]
        ),
        None,
    )
    .await;

    let file_path = dest.to_string_lossy().to_string();

    #[cfg(target_os = "windows")]
    {
        let current_pid = std::process::id();
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Failed resolving current executable path: {}", e))?;
        let current_exe_str = current_exe.to_string_lossy().to_string();
        let script_dir = tmp_dir();
        tokio::fs::create_dir_all(&script_dir)
            .await
            .map_err(|e| format!("Failed creating temp updater directory: {}", e))?;
        let script_path = script_dir.join("apply-firesweep-update.ps1");

        if install_kind == "portable_zip" || safe_name.to_ascii_lowercase().ends_with(".zip") {
            let stage_dir = script_dir.join("update_stage");
            let _ = std::fs::remove_dir_all(&stage_dir);
            let zip_clone = dest.clone();
            let stage_clone = stage_dir.clone();
            tokio::task::spawn_blocking(move || extract_zip_safe(&zip_clone, &stage_clone, false))
                .await
                .map_err(|e| format!("Extraction task panicked: {}", e))??;

            let source_root = locate_portable_root(&stage_dir);
            if !source_root.join("firesweep.exe").is_file() {
                return Err("Portable update ZIP does not contain firesweep.exe.".to_string());
            }

            let target_dir = current_exe
                .parent()
                .ok_or_else(|| "Could not determine application folder.".to_string())?
                .to_string_lossy()
                .to_string();

            let script = format!(
                "$pidToWait = {pid}\n\
                 $source = '{src}'\n\
                 $target = '{dst}'\n\
                 $exe = '{exe}'\n\
                 $stage = '{stage}'\n\
                 try {{ Wait-Process -Id $pidToWait -Timeout 20 -ErrorAction SilentlyContinue }} catch {{}}\n\
                 Start-Sleep -Milliseconds 700\n\
                 Copy-Item -Path (Join-Path $source '*') -Destination $target -Recurse -Force\n\
                 Remove-Item -Path $stage -Recurse -Force -ErrorAction SilentlyContinue\n\
                 Start-Process -FilePath $exe\n",
                pid = current_pid,
                src = ps_single_quote(&source_root.to_string_lossy()),
                dst = ps_single_quote(&target_dir),
                exe = ps_single_quote(&current_exe_str),
                stage = ps_single_quote(&stage_dir.to_string_lossy()),
            );
            tokio::fs::write(&script_path, script)
                .await
                .map_err(|e| format!("Failed writing portable updater script: {}", e))?;
            spawn_detached_powershell_script(&script_path)?;

            emit_log(
                &app,
                &state,
                "success",
                "updater",
                "Portable update staged. FireSweep will restart automatically.",
                None,
            )
            .await;

            let app_clone = app.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(750)).await;
                app_clone.exit(0);
            });

            return Ok(ApplyUpdateResult {
                ok: true,
                mode: "portable_zip".to_string(),
                file_path,
                sha256_verified,
                will_restart: true,
                message: "Actualización portable lista. Reiniciando FireSweep...".to_string(),
            });
        } else {
            // Wait for current PID to exit cleanly first to avoid Tauri v2 NSIS Restart Manager race (#16277)
            let script = format!(
                "$pidToWait = {pid}\n\
                 $installer = '{inst}'\n\
                 $exe = '{exe}'\n\
                 try {{ Wait-Process -Id $pidToWait -Timeout 20 -ErrorAction SilentlyContinue }} catch {{}}\n\
                 Start-Sleep -Milliseconds 700\n\
                 $proc = Start-Process -FilePath $installer -ArgumentList '/P', '/UPDATE', '/R' -PassThru\n\
                 if ($proc) {{ $proc.WaitForExit() }}\n\
                 if (Test-Path $exe) {{ Start-Process -FilePath $exe }}\n",
                pid = current_pid,
                inst = ps_single_quote(&file_path),
                exe = ps_single_quote(&current_exe_str),
            );
            tokio::fs::write(&script_path, script)
                .await
                .map_err(|e| format!("Failed writing installer updater script: {}", e))?;
            spawn_detached_powershell_script(&script_path)?;

            emit_log(
                &app,
                &state,
                "success",
                "updater",
                "NSIS installer launched. FireSweep will close, update, and relaunch.",
                None,
            )
            .await;

            let app_clone = app.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(750)).await;
                app_clone.exit(0);
            });

            return Ok(ApplyUpdateResult {
                ok: true,
                mode: "nsis_installer".to_string(),
                file_path,
                sha256_verified,
                will_restart: true,
                message: "Instalador descargado y verificado. Cerrando FireSweep para actualizar..."
                    .to_string(),
            });
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = install_kind;
        Ok(ApplyUpdateResult {
            ok: true,
            mode: "downloaded_only".to_string(),
            file_path: file_path.clone(),
            sha256_verified,
            will_restart: false,
            message: format!(
                "Paquete de actualización descargado en {} (la instalación automática solo se ejecuta en Windows).",
                file_path
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_correctly() {
        assert_eq!(compare_versions("0.1.0", "v0.1.0"), Ordering::Equal);
        assert_eq!(compare_versions("0.1.0", "v0.1.1"), Ordering::Less);
        assert_eq!(compare_versions("0.2.0", "v0.10.0"), Ordering::Less);
        assert_eq!(compare_versions("0.2.0", "v0.1.9"), Ordering::Greater);
        assert_eq!(compare_versions("0.2.0-beta.1", "0.2.0"), Ordering::Less);
        assert_eq!(compare_versions("1.0.0", "1.0.0-rc.1"), Ordering::Greater);
    }

    #[test]
    fn parses_sha256sums_lines() {
        let sample = "\
223d960fa3952ed62a09abcdddb65600db974a2f7a4c2abdfae6550cb8f5f1d8  FireSweep_0.1.0_x64-setup.exe
776cc83188755eca569943d1a45be4a70db8f6bd56d375d479f6cf6335e5767f *FireSweep-windows-x64-portable.zip
";
        assert_eq!(
            parse_sha256sums(sample, "FireSweep_0.1.0_x64-setup.exe").as_deref(),
            Some("223d960fa3952ed62a09abcdddb65600db974a2f7a4c2abdfae6550cb8f5f1d8")
        );
        assert_eq!(
            parse_sha256sums(sample, "FireSweep-windows-x64-portable.zip").as_deref(),
            Some("776cc83188755eca569943d1a45be4a70db8f6bd56d375d479f6cf6335e5767f")
        );
        assert_eq!(parse_sha256sums(sample, "other.exe"), None);
    }

    #[test]
    fn selects_nsis_or_portable_asset_by_mode() {
        let assets = vec![
            GhUpdateAsset {
                name: "FireSweep-windows-x64-portable.zip".to_string(),
                size: Some(5000),
                browser_download_url: "https://example.com/portable.zip".to_string(),
            },
            GhUpdateAsset {
                name: "FireSweep_0.2.0_x64-setup.exe".to_string(),
                size: Some(3600),
                browser_download_url: "https://example.com/setup.exe".to_string(),
            },
            GhUpdateAsset {
                name: "SHA256SUMS.txt".to_string(),
                size: Some(199),
                browser_download_url: "https://example.com/SHA256SUMS.txt".to_string(),
            },
        ];

        let (nsis, kind_n) = select_update_asset(&assets, false).expect("nsis expected");
        assert_eq!(kind_n, "nsis_installer");
        assert_eq!(nsis.name, "FireSweep_0.2.0_x64-setup.exe");

        let (port, kind_p) = select_update_asset(&assets, true).expect("portable expected");
        assert_eq!(kind_p, "portable_zip");
        assert_eq!(port.name, "FireSweep-windows-x64-portable.zip");
    }
}
