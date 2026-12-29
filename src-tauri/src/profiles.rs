use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

use crate::logger::emit_log;
use crate::state::{AppState, DeviceProps};
use crate::tools::user_profiles_dir;

const EMBEDDED_DEVICES: &str = include_str!("../../profiles/devices.json");
const EMBEDDED_BLOATWARE: &str = include_str!("../../profiles/bloatware.json");
const EMBEDDED_APPS: &str = include_str!("../../profiles/apps.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceCapabilities {
    pub adb_debloat: bool,
    pub ad_removal: bool,
    pub launcher_swap: bool,
    pub ota_block: bool,
    pub sideload_store: bool,
    pub driver_doctor: bool,
    pub wacown_temp_root: bool,
    pub bootloader_unlock: bool,
    pub custom_recovery: bool,
    pub custom_rom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExploitInfo {
    pub temp_root_name: Option<String>,
    pub temp_root_url: Option<String>,
    pub unlock_name: Option<String>,
    pub unlock_url: Option<String>,
    pub min_battery_percent: u8,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RomRecommendations {
    pub primary_rom: Option<String>,
    pub recovery_name: Option<String>,
    pub partitions: Vec<String>,
    pub requires_gapps_choice: bool,
    pub download_hint: String,
    #[serde(default)]
    pub xda_thread_url: Option<String>,
    #[serde(default)]
    pub dolby_addon_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceProfileEntry {
    pub codename: String,
    pub models: Vec<String>,
    pub name: String,
    pub generation: String,
    pub fire_os: String,
    pub android_version: String,
    pub soc: String,
    pub kernel_series: String,
    pub support_tier: String,
    pub capabilities: DeviceCapabilities,
    pub exploit_info: ExploitInfo,
    pub rom_recommendations: RomRecommendations,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevicesProfile {
    pub schema_version: u32,
    pub updated_at: String,
    pub remote_base_url: String,
    pub devices: Vec<DeviceProfileEntry>,
    pub generic_fallback: DeviceProfileEntry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BloatwareCategory {
    pub id: String,
    pub label_es: String,
    pub label_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BloatwarePreset {
    pub id: String,
    pub label_es: String,
    pub label_en: String,
    pub description_es: String,
    pub description_en: String,
    pub packages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BloatwareItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub risk: String,
    pub description_es: String,
    pub description_en: String,
    pub requires_alternative_launcher: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BloatwareProfile {
    pub schema_version: u32,
    pub updated_at: String,
    pub categories: Vec<BloatwareCategory>,
    pub presets: Vec<BloatwarePreset>,
    pub packages: Vec<BloatwareItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppCatalogItem {
    pub id: String,
    pub name: String,
    pub package_id: String,
    pub category: String,
    pub source_type: String,
    pub direct_url: Option<String>,
    pub repo: Option<String>,
    pub fdroid_package: Option<String>,
    pub asset_include: Vec<String>,
    pub asset_exclude: Vec<String>,
    pub is_launcher: bool,
    pub description_es: String,
    pub description_en: String,
    pub official_url: String,
    pub guide_es: Option<String>,
    pub guide_en: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppsProfile {
    pub schema_version: u32,
    pub updated_at: String,
    pub apps: Vec<AppCatalogItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfilesBundle {
    pub devices: DevicesProfile,
    pub bloatware: BloatwareProfile,
    pub apps: AppsProfile,
    pub source: String,
}

fn load_json_with_fallback<T: for<'de> Deserialize<'de>>(
    filename: &str,
    resource_dir: Option<&PathBuf>,
    embedded: &str,
) -> (T, &'static str) {
    let user_path = user_profiles_dir().join(filename);
    if let Ok(raw) = std::fs::read_to_string(&user_path) {
        if let Ok(parsed) = serde_json::from_str::<T>(&raw) {
            return (parsed, "user_override");
        }
    }

    if let Some(res_dir) = resource_dir {
        let bundled = res_dir.join("profiles").join(filename);
        if let Ok(raw) = std::fs::read_to_string(&bundled) {
            if let Ok(parsed) = serde_json::from_str::<T>(&raw) {
                return (parsed, "bundled");
            }
        }
    }

    let workspace_path = PathBuf::from("profiles").join(filename);
    if let Ok(raw) = std::fs::read_to_string(&workspace_path) {
        if let Ok(parsed) = serde_json::from_str::<T>(&raw) {
            return (parsed, "workspace");
        }
    }

    let parent_workspace_path = PathBuf::from("../profiles").join(filename);
    if let Ok(raw) = std::fs::read_to_string(&parent_workspace_path) {
        if let Ok(parsed) = serde_json::from_str::<T>(&raw) {
            return (parsed, "workspace");
        }
    }

    let parsed = serde_json::from_str::<T>(embedded)
        .unwrap_or_else(|e| panic!("Embedded profile {} failed to parse: {}", filename, e));
    (parsed, "embedded")
}

pub fn load_profiles_bundle(resource_dir: Option<&PathBuf>) -> ProfilesBundle {
    let (devices, src_d) =
        load_json_with_fallback::<DevicesProfile>("devices.json", resource_dir, EMBEDDED_DEVICES);
    let (bloatware, src_b) = load_json_with_fallback::<BloatwareProfile>(
        "bloatware.json",
        resource_dir,
        EMBEDDED_BLOATWARE,
    );
    let (apps, src_a) =
        load_json_with_fallback::<AppsProfile>("apps.json", resource_dir, EMBEDDED_APPS);

    let source = if src_d == "user_override" || src_b == "user_override" || src_a == "user_override"
    {
        "user_override"
    } else {
        src_d
    };

    ProfilesBundle {
        devices,
        bloatware,
        apps,
        source: source.to_string(),
    }
}

pub fn match_device_profile(profile_set: &DevicesProfile, props: &DeviceProps) -> DeviceProfileEntry {
    let dev = props.device.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    let model = props.model.as_deref().unwrap_or("").trim().to_ascii_lowercase();
    let name = props.name.as_deref().unwrap_or("").trim().to_ascii_lowercase();

    for entry in &profile_set.devices {
        let code = entry.codename.to_ascii_lowercase();
        if !dev.is_empty() && dev == code {
            return entry.clone();
        }
        if !name.is_empty() && name == code {
            return entry.clone();
        }
        if !model.is_empty()
            && entry
                .models
                .iter()
                .any(|m| m.trim().to_ascii_lowercase() == model)
        {
            return entry.clone();
        }
    }

    profile_set.generic_fallback.clone()
}

#[tauri::command]
pub async fn get_profiles(state: State<'_, AppState>) -> Result<ProfilesBundle, String> {
    let bundle = state.profiles.lock().await.clone();
    Ok(bundle)
}

#[tauri::command]
pub async fn sync_profiles_from_github(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ProfilesBundle, String> {
    let base_url = {
        let current = state.profiles.lock().await;
        current.devices.remote_base_url.trim_end_matches('/').to_string()
    };

    emit_log(
        &app,
        &state,
        "info",
        "profiles",
        format!("Syncing JSON profiles from {}", base_url),
        None,
    )
    .await;

    let devices_raw = state
        .http_client
        .get(format!("{}/devices.json", base_url))
        .send()
        .await
        .map_err(|e| format!("Failed downloading devices.json: {}", e))?
        .error_for_status()
        .map_err(|e| format!("Remote devices.json error: {}", e))?
        .text()
        .await
        .map_err(|e| format!("Failed reading devices.json body: {}", e))?;
    let devices: DevicesProfile = serde_json::from_str(&devices_raw)
        .map_err(|e| format!("Invalid devices.json schema: {}", e))?;

    let bloatware_raw = state
        .http_client
        .get(format!("{}/bloatware.json", base_url))
        .send()
        .await
        .map_err(|e| format!("Failed downloading bloatware.json: {}", e))?
        .error_for_status()
        .map_err(|e| format!("Remote bloatware.json error: {}", e))?
        .text()
        .await
        .map_err(|e| format!("Failed reading bloatware.json body: {}", e))?;
    let bloatware: BloatwareProfile = serde_json::from_str(&bloatware_raw)
        .map_err(|e| format!("Invalid bloatware.json schema: {}", e))?;

    let apps_raw = state
        .http_client
        .get(format!("{}/apps.json", base_url))
        .send()
        .await
        .map_err(|e| format!("Failed downloading apps.json: {}", e))?
        .error_for_status()
        .map_err(|e| format!("Remote apps.json error: {}", e))?
        .text()
        .await
        .map_err(|e| format!("Failed reading apps.json body: {}", e))?;
    let apps: AppsProfile = serde_json::from_str(&apps_raw)
        .map_err(|e| format!("Invalid apps.json schema: {}", e))?;

    let dir = user_profiles_dir();
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Failed creating profiles override dir: {}", e))?;
    tokio::fs::write(dir.join("devices.json"), &devices_raw)
        .await
        .map_err(|e| format!("Failed saving devices.json: {}", e))?;
    tokio::fs::write(dir.join("bloatware.json"), &bloatware_raw)
        .await
        .map_err(|e| format!("Failed saving bloatware.json: {}", e))?;
    tokio::fs::write(dir.join("apps.json"), &apps_raw)
        .await
        .map_err(|e| format!("Failed saving apps.json: {}", e))?;

    let updated = ProfilesBundle {
        devices,
        bloatware,
        apps,
        source: "user_override".to_string(),
    };

    {
        let mut guard = state.profiles.lock().await;
        *guard = updated.clone();
    }

    let _ = app.path().app_local_data_dir();
    emit_log(
        &app,
        &state,
        "success",
        "profiles",
        format!(
            "Profiles synced cleanly ({} devices, {} packages, {} apps).",
            updated.devices.devices.len(),
            updated.bloatware.packages.len(),
            updated.apps.apps.len()
        ),
        None,
    )
    .await;

    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_profiles_parse_cleanly() {
        let bundle = load_profiles_bundle(None);
        assert!(bundle.devices.devices.len() >= 9);
        assert!(bundle.bloatware.packages.len() >= 20);
        assert!(bundle.apps.apps.len() >= 9);
    }

    #[test]
    fn matches_raspite_by_codename_and_model() {
        let bundle = load_profiles_bundle(None);
        let by_code = match_device_profile(
            &bundle.devices,
            &DeviceProps {
                device: Some("raspite".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(by_code.codename, "raspite");
        assert_eq!(by_code.support_tier, "full");

        let by_model = match_device_profile(
            &bundle.devices,
            &DeviceProps {
                model: Some("KFRAPWI".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(by_model.codename, "raspite");
        assert!(by_model.capabilities.bootloader_unlock);
    }

    #[test]
    fn falls_back_to_generic_for_unknown_device() {
        let bundle = load_profiles_bundle(None);
        let fallback = match_device_profile(
            &bundle.devices,
            &DeviceProps {
                device: Some("futurefire".to_string()),
                model: Some("KFZZZZ".to_string()),
                ..Default::default()
            },
        );
        assert_eq!(fallback.codename, "generic");
        assert_eq!(fallback.support_tier, "generic");
        assert!(fallback.capabilities.adb_debloat);
    }
}
