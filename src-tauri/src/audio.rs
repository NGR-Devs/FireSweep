use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::time::Duration;
use tauri::{AppHandle, State};

use crate::adb::{
    get_package_sets, parse_adb_devices_output, query_adb_devices_tcp, run_adb_logged, run_adb_raw,
};
use crate::logger::emit_log;
use crate::state::{AppState, CommandResult};

pub const AUDIOFX_PACKAGE: &str = "org.lineageos.audiofx";

const KNOWN_FIRE_CODENAMES: &[&str] = &[
    "raspite", "onix", "onyx", "tungsten", "sunstone", "quartz", "karnak", "maverick", "mustang",
    "trona",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioFxStatus {
    pub package_id: String,
    pub installed: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DolbyZipInspection {
    pub path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub sha256_prefix: Option<String>,
    pub is_uninstaller: bool,
    pub detected_codename: Option<String>,
    pub matches_device: Option<bool>,
    pub warning: Option<String>,
    pub ok: bool,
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

pub fn analyze_dolby_filename(
    file_name: &str,
    expected_codename: Option<&str>,
) -> (bool, Option<String>, Option<bool>, Option<String>) {
    let lower = file_name.to_ascii_lowercase();
    let is_uninstaller = lower.contains("uninstall")
        || lower.contains("remove")
        || lower.contains("desinstal");

    let detected_codename = KNOWN_FIRE_CODENAMES
        .iter()
        .find(|code| lower.contains(*code))
        .map(|s| (*s).to_string());

    let expected = expected_codename
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "generic");

    let (matches_device, warning) = match (&detected_codename, &expected) {
        (Some(found), Some(exp)) => {
            if found == exp {
                (Some(true), None)
            } else {
                (
                    Some(false),
                    Some(format!(
                        "Posible paquete incorrecto: el nombre indica '{}', pero tu tablet es '{}'. No flashees ZIPs de otro modelo.",
                        found, exp
                    )),
                )
            }
        }
        (None, Some(exp)) => (
            None,
            Some(format!(
                "El archivo no incluye '{}' en su nombre. Confirma que fue descargado del hilo oficial de {} en XDA.",
                exp, exp
            )),
        ),
        _ => (None, None),
    };

    (is_uninstaller, detected_codename, matches_device, warning)
}

fn inspect_dolby_zip_internal(path: &Path, expected_codename: Option<&str>) -> DolbyZipInspection {
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string();
    let full_path = path.to_string_lossy().to_string();

    if !path.is_file() {
        return DolbyZipInspection {
            path: full_path,
            file_name,
            size_bytes: 0,
            sha256_prefix: None,
            is_uninstaller: false,
            detected_codename: None,
            matches_device: None,
            warning: Some("Archivo no encontrado.".to_string()),
            ok: false,
        };
    }

    let is_zip = file_name.to_ascii_lowercase().ends_with(".zip");
    let size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let sha = if size_bytes > 0 && size_bytes <= 256 * 1024 * 1024 {
        sha256_prefix(path)
    } else {
        None
    };

    let (is_uninstaller, detected_codename, matches_device, mut warning) =
        analyze_dolby_filename(&file_name, expected_codename);

    let ok = is_zip && size_bytes > 0 && matches_device != Some(false);
    if !is_zip {
        warning = Some("El archivo debe tener extensión .zip.".to_string());
    } else if size_bytes == 0 {
        warning = Some("El archivo ZIP está vacío (0 bytes).".to_string());
    }

    DolbyZipInspection {
        path: full_path,
        file_name,
        size_bytes,
        sha256_prefix: sha,
        is_uninstaller,
        detected_codename,
        matches_device,
        warning,
        ok,
    }
}

#[tauri::command]
pub async fn inspect_dolby_zip(
    zip_path: String,
    expected_codename: Option<String>,
) -> Result<DolbyZipInspection, String> {
    let inspected = tokio::task::spawn_blocking(move || {
        inspect_dolby_zip_internal(Path::new(&zip_path), expected_codename.as_deref())
    })
    .await
    .map_err(|e| format!("ZIP inspection task panicked: {}", e))?;
    Ok(inspected)
}

#[tauri::command]
pub async fn scan_downloads_for_dolby_zips(
    expected_codename: Option<String>,
) -> Result<Vec<DolbyZipInspection>, String> {
    let items = tokio::task::spawn_blocking(move || {
        let mut results = Vec::new();
        let Some(dl_dir) = dirs::download_dir() else {
            return results;
        };
        let Ok(entries) = std::fs::read_dir(dl_dir) else {
            return results;
        };

        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let lower = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if lower.ends_with(".zip") && (lower.contains("dolby") || lower.contains("atmos")) {
                results.push(inspect_dolby_zip_internal(&p, expected_codename.as_deref()));
            }
        }

        results.sort_by(|a, b| {
            let a_rank = match a.matches_device {
                Some(true) => 0,
                None => 1,
                Some(false) => 2,
            };
            let b_rank = match b.matches_device {
                Some(true) => 0,
                None => 1,
                Some(false) => 2,
            };
            a_rank
                .cmp(&b_rank)
                .then_with(|| a.is_uninstaller.cmp(&b.is_uninstaller))
                .then_with(|| a.file_name.cmp(&b.file_name))
        });

        results
    })
    .await
    .map_err(|e| format!("Downloads scan task panicked: {}", e))?;

    Ok(items)
}

#[tauri::command]
pub async fn wait_for_recovery_or_sideload(
    target_mode: Option<String>,
    timeout_secs: Option<u64>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let target = target_mode.unwrap_or_else(|| "any".to_string());
    let limit = timeout_secs.unwrap_or(90).clamp(5, 180);

    emit_log(
        &app,
        &state,
        "info",
        "recovery",
        format!("Waiting up to {}s for device in {} mode...", limit, target),
        Some("adb devices".to_string()),
    )
    .await;

    let start = tokio::time::Instant::now();
    loop {
        let devices_out = match query_adb_devices_tcp().await {
            Ok(out) => Ok(out),
            Err(_) => run_adb_raw(&["devices"], 12).await.map(|(_, o, _)| o),
        };
        if let Ok(stdout) = devices_out {
            let devices = parse_adb_devices_output(&stdout);
            for (_serial, mode) in devices {
                let matched = match target.as_str() {
                    "recovery" => mode == "recovery",
                    "sideload" => mode == "sideload",
                    _ => mode == "recovery" || mode == "sideload",
                };
                if matched {
                    emit_log(
                        &app,
                        &state,
                        "success",
                        "recovery",
                        format!("Device detected in {} mode.", mode),
                        None,
                    )
                    .await;
                    return Ok(Some(mode));
                }
            }
        }

        if start.elapsed().as_secs() >= limit {
            emit_log(
                &app,
                &state,
                "warn",
                "recovery",
                "Timed out waiting for Recovery/Sideload mode.",
                None,
            )
            .await;
            return Ok(None);
        }

        tokio::time::sleep(Duration::from_millis(1200)).await;
    }
}

#[tauri::command]
pub async fn get_audiofx_status() -> Result<AudioFxStatus, String> {
    let (all_pkgs, disabled_pkgs) = get_package_sets().await?;
    let installed = all_pkgs.contains(AUDIOFX_PACKAGE);
    let enabled = installed && !disabled_pkgs.contains(AUDIOFX_PACKAGE);
    Ok(AudioFxStatus {
        package_id: AUDIOFX_PACKAGE.to_string(),
        installed,
        enabled,
    })
}

#[tauri::command]
pub async fn set_audiofx_enabled(
    enable: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    let args: Vec<&str> = if enable {
        vec!["shell", "pm", "enable", AUDIOFX_PACKAGE]
    } else {
        vec!["shell", "pm", "disable-user", "--user", "0", AUDIOFX_PACKAGE]
    };
    run_adb_logged(&app, &state, &args, 12, false).await
}

#[tauri::command]
pub async fn open_sound_settings(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CommandResult, String> {
    run_adb_logged(
        &app,
        &state,
        &["shell", "am", "start", "-a", "android.settings.SOUND_SETTINGS"],
        10,
        false,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_matching_raspite_dolby_zip() {
        let (uninst, code, matched, warn) =
            analyze_dolby_filename("DolbyAtmos-raspite-addon.zip", Some("raspite"));
        assert!(!uninst);
        assert_eq!(code.as_deref(), Some("raspite"));
        assert_eq!(matched, Some(true));
        assert!(warn.is_none());
    }

    #[test]
    fn warns_when_dolby_zip_is_for_wrong_device() {
        let (uninst, code, matched, warn) =
            analyze_dolby_filename("dolby-atmos-onix-uninstall.zip", Some("raspite"));
        assert!(uninst);
        assert_eq!(code.as_deref(), Some("onix"));
        assert_eq!(matched, Some(false));
        assert!(warn.is_some());
    }
}
