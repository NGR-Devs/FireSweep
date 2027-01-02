mod adb;
mod audio;
mod drivers;
mod exploits;
mod fastboot;
mod logger;
mod profiles;
mod sideload;
mod state;
mod tools;
mod updater;

use tauri::Manager;

use crate::profiles::load_profiles_bundle;
use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let res_dir = app.path().resource_dir().ok();
            let bundle = load_profiles_bundle(res_dir.as_ref());
            app.manage(AppState::new(bundle));

            #[cfg(target_os = "windows")]
            {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window_vibrancy::apply_mica(&window, Some(true)).or_else(|_| {
                        window_vibrancy::apply_acrylic(&window, Some((18, 19, 24, 200)))
                    });
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            logger::get_logs,
            logger::clear_logs,
            logger::export_diagnostic_report,
            tools::get_tools_status,
            tools::detect_local_tools_candidates,
            tools::set_custom_tools_dir,
            tools::ensure_platform_tools,
            profiles::get_profiles,
            profiles::sync_profiles_from_github,
            updater::check_for_app_update,
            updater::download_and_install_app_update,
            adb::poll_device_status,
            adb::refresh_device_info,
            adb::test_adb_connection,
            adb::reboot_device,
            adb::restart_adb_server,
            adb::list_installed_packages,
            adb::detect_alternative_launchers,
            adb::toggle_package,
            adb::batch_toggle_packages,
            adb::export_debloat_backup,
            adb::import_debloat_backup,
            audio::inspect_dolby_zip,
            audio::scan_downloads_for_dolby_zips,
            audio::wait_for_recovery_or_sideload,
            audio::get_audiofx_status,
            audio::set_audiofx_enabled,
            audio::open_sound_settings,
            drivers::scan_usb_devices,
            drivers::install_google_usb_driver,
            drivers::open_windows_optional_updates,
            drivers::open_device_manager,
            exploits::check_temp_root_status,
            exploits::run_wacown_temp_root,
            exploits::check_amonet_preflight,
            exploits::run_amonet_unlock,
            exploits::download_magisk_assets,
            exploits::install_magisk_apk,
            exploits::sideload_magisk_zip,
            exploits::push_boot_for_magisk_patch,
            exploits::pull_patched_boot_image,
            exploits::flash_boot_partition,
            exploits::list_magisk_modules,
            exploits::install_magisk_module_zip,
            fastboot::wait_for_fastboot,
            fastboot::scan_images_folder,
            fastboot::validate_partition_images,
            fastboot::flash_base_partitions,
            fastboot::adb_sideload_zip,
            sideload::resolve_app_release,
            sideload::download_and_install_apk,
            sideload::install_local_file,
        ])
        .run(tauri::generate_context!())
        .expect("error while running FireSweep application");
}
