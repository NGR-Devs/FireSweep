use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::{AppHandle, State};

use crate::adb::{parse_adb_devices_output, run_adb_raw, run_adb_streaming};
use crate::fastboot::adb_sideload_zip;
use crate::logger::{emit_log, emit_operation_progress};
use crate::state::{AppState, OperationProgress};
use crate::tools::{apks_cache_dir, download_file_with_progress, extract_zip_safe, tmp_dir};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedRelease {
    pub app_id: String,
    pub name: String,
    pub version: String,
    pub file_name: String,
    pub size_bytes: Option<u64>,
    pub download_url: String,
    pub source_label: String,
    pub guide_es: Option<String>,
    pub guide_en: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallResult {
    pub ok: bool,
    pub mode: String,
    pub file_path: String,
    pub output: String,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub size: Option<u64>,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Deserialize)]
struct FdroidPackageResp {
    #[serde(rename = "suggestedVersionCode")]
    suggested_version_code: Option<u64>,
    packages: Vec<FdroidVersionEntry>,
}

#[derive(Debug, Clone, Deserialize)]
struct FdroidVersionEntry {
    #[serde(rename = "versionName")]
    version_name: String,
    #[serde(rename = "versionCode")]
    version_code: u64,
}

pub fn select_github_apk_asset<'a>(
    assets: &'a [GhAsset],
    include_patterns: &[String],
    exclude_patterns: &[String],
) -> Option<&'a GhAsset> {
    let apks: Vec<&GhAsset> = assets
        .iter()
        .filter(|a| a.name.to_ascii_lowercase().ends_with(".apk"))
        .filter(|a| {
            let lower = a.name.to_ascii_lowercase();
            !exclude_patterns
                .iter()
                .any(|ex| !ex.is_empty() && lower.contains(&ex.to_ascii_lowercase()))
        })
        .collect();

    if apks.is_empty() {
        return None;
    }

    if include_patterns.is_empty() {
        return Some(apks[0]);
    }

    // Prefer patterns in declared order so Universal/arm64 assets win
    for pat in include_patterns {
        let lower_pat = pat.to_ascii_lowercase();
        if let Some(found) = apks
            .iter()
            .find(|a| a.name.to_ascii_lowercase().contains(&lower_pat))
        {
            return Some(*found);
        }
    }

    None
}

#[tauri::command]
pub async fn resolve_app_release(
    app_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ResolvedRelease, String> {
    let item = {
        let bundle = state.profiles.lock().await;
        bundle
            .apps
            .apps
            .iter()
            .find(|a| a.id == app_id)
            .cloned()
            .ok_or_else(|| format!("Unknown app id in catalog: {}", app_id))?
    };

    emit_log(
        &app,
        &state,
        "info",
        "sideload",
        format!("Checking latest release for {}...", item.name),
        None,
    )
    .await;

    match item.source_type.as_str() {
        "direct_url" => {
            let url = item
                .direct_url
                .ok_or_else(|| format!("Missing direct_url for {}", item.name))?;
            let size_bytes = match state.http_client.head(&url).send().await {
                Ok(resp) => resp.content_length(),
                Err(_) => None,
            };
            let file_name = url
                .rsplit('/')
                .next()
                .filter(|s| s.to_ascii_lowercase().ends_with(".apk"))
                .unwrap_or("app.apk")
                .to_string();

            Ok(ResolvedRelease {
                app_id: item.id,
                name: item.name,
                version: "Latest official".to_string(),
                file_name,
                size_bytes,
                download_url: url,
                source_label: "Official direct URL".to_string(),
                guide_es: item.guide_es,
                guide_en: item.guide_en,
            })
        }
        "fdroid_api" => {
            let pkg = item
                .fdroid_package
                .ok_or_else(|| format!("Missing fdroid_package for {}", item.name))?;
            let api_url = format!("https://f-droid.org/api/v1/packages/{}", pkg);
            let resp: FdroidPackageResp = state
                .http_client
                .get(&api_url)
                .send()
                .await
                .map_err(|e| format!("Failed contacting F-Droid API: {}", e))?
                .error_for_status()
                .map_err(|e| format!("F-Droid API error for {}: {}", pkg, e))?
                .json()
                .await
                .map_err(|e| format!("Failed parsing F-Droid API response: {}", e))?;

            let chosen = resp
                .suggested_version_code
                .and_then(|vc| resp.packages.iter().find(|p| p.version_code == vc))
                .or_else(|| resp.packages.first())
                .ok_or_else(|| format!("No package versions found on F-Droid for {}", pkg))?;

            let file_name = format!("{}_{}.apk", pkg, chosen.version_code);
            let download_url = format!("https://f-droid.org/repo/{}", file_name);
            let size_bytes = match state.http_client.head(&download_url).send().await {
                Ok(r) => r.content_length(),
                Err(_) => None,
            };

            Ok(ResolvedRelease {
                app_id: item.id,
                name: item.name,
                version: chosen.version_name.clone(),
                file_name,
                size_bytes,
                download_url,
                source_label: "F-Droid official API".to_string(),
                guide_es: item.guide_es,
                guide_en: item.guide_en,
            })
        }
        "github_release" => {
            let repo = item
                .repo
                .ok_or_else(|| format!("Missing GitHub repo for {}", item.name))?;
            let api_url = format!("https://api.github.com/repos/{}/releases/latest", repo);
            let release: GhRelease = state
                .http_client
                .get(&api_url)
                .header("Accept", "application/vnd.github+json")
                .send()
                .await
                .map_err(|e| format!("Failed contacting GitHub API for {}: {}", repo, e))?
                .error_for_status()
                .map_err(|e| format!("GitHub API error for {}: {}", repo, e))?
                .json()
                .await
                .map_err(|e| format!("Failed parsing GitHub release JSON: {}", e))?;

            let asset = select_github_apk_asset(
                &release.assets,
                &item.asset_include,
                &item.asset_exclude,
            )
            .ok_or_else(|| {
                format!(
                    "No matching APK asset found in {} release {}.",
                    repo, release.tag_name
                )
            })?;

            Ok(ResolvedRelease {
                app_id: item.id,
                name: item.name,
                version: release.tag_name,
                file_name: asset.name.clone(),
                size_bytes: asset.size,
                download_url: asset.browser_download_url.clone(),
                source_label: format!("GitHub Releases ({})", repo),
                guide_es: item.guide_es,
                guide_en: item.guide_en,
            })
        }
        other => Err(format!("Unsupported app source_type: {}", other)),
    }
}

fn sanitize_filename(name: &str) -> String {
    let base = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    if base.is_empty() {
        "package.apk".to_string()
    } else {
        base
    }
}

async fn install_apk_streaming(
    app: &AppHandle,
    state: &AppState,
    apk_path: &Path,
) -> Result<InstallResult, String> {
    if !apk_path.is_file() {
        return Err(format!("APK file not found: {}", apk_path.display()));
    }

    let path_str = apk_path.to_string_lossy().to_string();
    emit_operation_progress(
        app,
        OperationProgress {
            operation: "sideload_apk".to_string(),
            step: "install".to_string(),
            message: format!("Installing {} via adb install -r...", path_str),
            percent: Some(65.0),
            done: false,
            success: None,
        },
    );

    let args = vec!["install".to_string(), "-r".to_string(), path_str.clone()];
    let (code, output) = run_adb_streaming(app, state, &args, "sideload", |_| {}).await?;
    let ok = code == Some(0) && output.to_ascii_lowercase().contains("success");
    let message = if ok {
        "APK installed cleanly via adb install -r.".to_string()
    } else {
        format!("APK install finished with exit code {:?}: {}", code, output)
    };

    emit_log(
        app,
        state,
        if ok { "success" } else { "error" },
        "sideload",
        message.clone(),
        None,
    )
    .await;

    emit_operation_progress(
        app,
        OperationProgress {
            operation: "sideload_apk".to_string(),
            step: "done".to_string(),
            message: message.clone(),
            percent: Some(100.0),
            done: true,
            success: Some(ok),
        },
    );

    Ok(InstallResult {
        ok,
        mode: "adb_install".to_string(),
        file_path: path_str,
        output,
        message,
    })
}

#[tauri::command]
pub async fn download_and_install_apk(
    app_id: String,
    download_url: String,
    file_name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<InstallResult, String> {
    let safe_name = sanitize_filename(&file_name);
    let dest = apks_cache_dir().join(&safe_name);

    emit_log(
        &app,
        &state,
        "info",
        "sideload",
        format!("Downloading {} from {}", safe_name, download_url),
        None,
    )
    .await;

    let (bytes, sha256) = download_file_with_progress(
        &app,
        &state.http_client,
        &download_url,
        &dest,
        &format!("apk_{}", app_id),
        &safe_name,
    )
    .await?;

    emit_log(
        &app,
        &state,
        "info",
        "sideload",
        format!("Downloaded {} bytes (SHA-256: {}).", bytes, &sha256[..16]),
        None,
    )
    .await;

    let _guard = state.try_acquire_usb()?;
    install_apk_streaming(&app, &state, &dest).await
}

#[tauri::command]
pub async fn install_local_file(
    file_path: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<InstallResult, String> {
    let path = Path::new(&file_path);
    if !path.is_file() {
        return Err(format!("Selected file does not exist: {}", file_path));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "apk" {
        let _guard = state.try_acquire_usb()?;
        return install_apk_streaming(&app, &state, path).await;
    }

    if ext == "zip" {
        let (_, dev_out, _) = run_adb_raw(&["devices"], 5).await?;
        let devices = parse_adb_devices_output(&dev_out);
        if devices.iter().any(|(_, m)| m == "sideload") {
            let res = adb_sideload_zip(file_path.clone(), app, state).await?;
            return Ok(InstallResult {
                ok: res.ok,
                mode: "adb_sideload".to_string(),
                file_path,
                output: res.output,
                message: res.message,
            });
        }

        // Check if ZIP contains split APKs for install-multiple
        let extract_dir = tmp_dir().join(format!("split_{}", chrono::Utc::now().timestamp()));
        let z_clone = path.to_path_buf();
        let e_clone = extract_dir.clone();
        let extracted = tokio::task::spawn_blocking(move || extract_zip_safe(&z_clone, &e_clone, false))
            .await
            .map_err(|e| format!("Extraction task panicked: {}", e))??;

        let apks: Vec<String> = extracted
            .into_iter()
            .filter(|p| {
                p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("apk"))
                    .unwrap_or(false)
            })
            .map(|p| p.to_string_lossy().to_string())
            .collect();

        if !apks.is_empty() {
            let _guard = state.try_acquire_usb()?;
            let mut args = vec!["install-multiple".to_string(), "-r".to_string()];
            args.extend(apks);
            let (code, output) = run_adb_streaming(&app, &state, &args, "sideload", |_| {}).await?;
            let ok = code == Some(0) && output.to_ascii_lowercase().contains("success");
            return Ok(InstallResult {
                ok,
                mode: "adb_install_multiple".to_string(),
                file_path,
                output,
                message: if ok {
                    "Split APKs installed via adb install-multiple -r.".to_string()
                } else {
                    format!("Split APK installation exited with {:?}", code)
                },
            });
        }

        return Err(
            "This ZIP does not contain APKs. To flash a ROM or GApps ZIP, reboot into Recovery > Apply update > Apply from ADB and use the Flasher module."
                .to_string(),
        );
    }

    Err(format!("Unsupported file extension '.{}'. Provide an .apk or .zip file.", ext))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_standard_microg_and_excludes_hw() {
        let assets = vec![
            GhAsset {
                name: "com.google.android.gms-252432038-hw.apk".to_string(),
                size: Some(100),
                browser_download_url: "https://example.com/hw.apk".to_string(),
            },
            GhAsset {
                name: "com.google.android.gms-252432038.apk".to_string(),
                size: Some(200),
                browser_download_url: "https://example.com/std.apk".to_string(),
            },
        ];
        let picked = select_github_apk_asset(
            &assets,
            &["com.google.android.gms-".to_string()],
            &["-hw.apk".to_string()],
        );
        assert_eq!(picked.map(|a| a.name.as_str()), Some("com.google.android.gms-252432038.apk"));
    }

    #[test]
    fn selects_brave_arm64_universal_and_excludes_x86() {
        let assets = vec![
            GhAsset {
                name: "BraveMonox86.apk".to_string(),
                size: Some(1),
                browser_download_url: "https://example.com/x86.apk".to_string(),
            },
            GhAsset {
                name: "BraveMonox64.apk".to_string(),
                size: Some(2),
                browser_download_url: "https://example.com/x64.apk".to_string(),
            },
            GhAsset {
                name: "Bravearm64Universal.apk".to_string(),
                size: Some(3),
                browser_download_url: "https://example.com/arm64.apk".to_string(),
            },
        ];
        let picked = select_github_apk_asset(
            &assets,
            &["Bravearm64Universal.apk".to_string(), "BraveMonoarm64.apk".to_string()],
            &["x86".to_string(), "x64".to_string()],
        );
        assert_eq!(picked.map(|a| a.name.as_str()), Some("Bravearm64Universal.apk"));
    }
}
