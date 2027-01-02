import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";

import type {
  AdbDiagnosticResult,
  AmonetPreflightReport,
  AmonetResult,
  ApplyUpdateResult,
  AppUpdateInfo,
  AudioFxStatus,
  CommandResult,
  DebloatBackup,
  DeviceStatus,
  DolbyZipInspection,
  DownloadProgress,
  DriverInstallResult,
  FlashResult,
  FolderImagesScan,
  InstalledPackageState,
  InstallResult,
  LogEntry,
  MagiskModuleInfo,
  MagiskModuleInstallResult,
  MagiskReleaseAsset,
  OperationProgress,
  PartitionValidationItem,
  ProfilesBundle,
  ResolvedRelease,
  SideloadResult,
  ToolsCandidate,
  ToolsStatus,
  UsbScanReport,
  WacownResult,
} from "../types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function safeInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new Error("FireSweep backend requires the Tauri v2 desktop runtime.");
  }
  return invoke<T>(cmd, args);
}

export async function pickFile(filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await open({ multiple: false, directory: false, filters });
  return typeof selected === "string" ? selected : null;
}

export async function pickFolder(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await open({ multiple: false, directory: true });
  return typeof selected === "string" ? selected : null;
}

export async function pickSavePath(
  defaultPath: string,
  filters?: { name: string; extensions: string[] }[],
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return save({ defaultPath, filters });
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauriRuntime()) {
    await openUrl(url);
  } else {
    window.open(url, "_blank", "noopener,noreferrer");
  }
}

export const api = {
  getLogs: () => safeInvoke<LogEntry[]>("get_logs"),
  clearLogs: () => safeInvoke<void>("clear_logs"),
  exportDiagnosticReport: (path: string) =>
    safeInvoke<string>("export_diagnostic_report", { path }),

  getToolsStatus: () => safeInvoke<ToolsStatus>("get_tools_status"),
  detectLocalToolsCandidates: () => safeInvoke<ToolsCandidate[]>("detect_local_tools_candidates"),
  setCustomToolsDir: (dir: string | null) =>
    safeInvoke<ToolsStatus>("set_custom_tools_dir", { dir }),
  ensurePlatformTools: (force = false) =>
    safeInvoke<ToolsStatus>("ensure_platform_tools", { force }),

  getProfiles: () => safeInvoke<ProfilesBundle>("get_profiles"),
  syncProfilesFromGithub: () => safeInvoke<ProfilesBundle>("sync_profiles_from_github"),

  checkForAppUpdate: () => safeInvoke<AppUpdateInfo>("check_for_app_update"),
  downloadAndInstallAppUpdate: (
    downloadUrl: string,
    assetName: string,
    checksumsUrl: string | null,
    installKind: string,
  ) =>
    safeInvoke<ApplyUpdateResult>("download_and_install_app_update", {
      downloadUrl,
      assetName,
      checksumsUrl,
      installKind,
    }),

  inspectDolbyZip: (zipPath: string, expectedCodename: string | null) =>
    safeInvoke<DolbyZipInspection>("inspect_dolby_zip", { zipPath, expectedCodename }),
  scanDownloadsForDolbyZips: (expectedCodename: string | null) =>
    safeInvoke<DolbyZipInspection[]>("scan_downloads_for_dolby_zips", { expectedCodename }),
  waitForRecoveryOrSideload: (targetMode: "any" | "recovery" | "sideload" = "any", timeoutSecs = 90) =>
    safeInvoke<string | null>("wait_for_recovery_or_sideload", { targetMode, timeoutSecs }),
  getAudioFxStatus: () => safeInvoke<AudioFxStatus>("get_audiofx_status"),
  setAudioFxEnabled: (enable: boolean) =>
    safeInvoke<CommandResult>("set_audiofx_enabled", { enable }),
  openSoundSettings: () => safeInvoke<CommandResult>("open_sound_settings"),

  pollDeviceStatus: () => safeInvoke<DeviceStatus>("poll_device_status"),
  refreshDeviceInfo: () => safeInvoke<DeviceStatus>("refresh_device_info"),
  testAdbConnection: () => safeInvoke<AdbDiagnosticResult>("test_adb_connection"),
  rebootDevice: (mode: "normal" | "recovery" | "bootloader" | "shutdown") =>
    safeInvoke<CommandResult>("reboot_device", { mode }),
  restartAdbServer: () => safeInvoke<CommandResult>("restart_adb_server"),

  listInstalledPackages: () => safeInvoke<InstalledPackageState[]>("list_installed_packages"),
  detectAlternativeLaunchers: () => safeInvoke<string[]>("detect_alternative_launchers"),
  togglePackage: (packageId: string, enable: boolean, useRootFallback = true) =>
    safeInvoke<CommandResult>("toggle_package", {
      packageId,
      enable,
      useRootFallback,
    }),
  batchTogglePackages: (packages: string[], enable: boolean, useRootFallback = true) =>
    safeInvoke<CommandResult[]>("batch_toggle_packages", {
      packages,
      enable,
      useRootFallback,
    }),
  exportDebloatBackup: (path: string, disabledPackages: string[], deviceModel: string | null) =>
    safeInvoke<string>("export_debloat_backup", {
      path,
      disabledPackages,
      deviceModel,
    }),
  importDebloatBackup: (path: string) =>
    safeInvoke<DebloatBackup>("import_debloat_backup", { path }),

  scanUsbDevices: () => safeInvoke<UsbScanReport>("scan_usb_devices"),
  installGoogleUsbDriver: () => safeInvoke<DriverInstallResult>("install_google_usb_driver"),
  openWindowsOptionalUpdates: () => safeInvoke<void>("open_windows_optional_updates"),
  openDeviceManager: () => safeInvoke<void>("open_device_manager"),

  checkTempRootStatus: () => safeInvoke<boolean>("check_temp_root_status"),
  runWacownTempRoot: (binaryPath: string) =>
    safeInvoke<WacownResult>("run_wacown_temp_root", { binaryPath }),
  checkAmonetPreflight: () => safeInvoke<AmonetPreflightReport>("check_amonet_preflight"),
  runAmonetUnlock: (zipPath: string) => safeInvoke<AmonetResult>("run_amonet_unlock", { zipPath }),

  downloadMagiskAssets: () => safeInvoke<MagiskReleaseAsset>("download_magisk_assets"),
  installMagiskApk: () => safeInvoke<string>("install_magisk_apk"),
  sideloadMagiskZip: () => safeInvoke<string>("sideload_magisk_zip"),
  pushBootForMagiskPatch: (bootImgPath: string) =>
    safeInvoke<string>("push_boot_for_magisk_patch", { bootImgPath }),
  pullPatchedBootImage: (destDir: string) =>
    safeInvoke<string>("pull_patched_boot_image", { destDir }),
  flashBootPartition: (partition: string, imgPath: string) =>
    safeInvoke<string>("flash_boot_partition", { partition, imgPath }),
  listMagiskModules: () => safeInvoke<MagiskModuleInfo[]>("list_magisk_modules"),
  installMagiskModuleZip: (zipPath: string) =>
    safeInvoke<MagiskModuleInstallResult>("install_magisk_module_zip", { zipPath }),

  waitForFastboot: (timeoutSecs = 60) =>
    safeInvoke<string | null>("wait_for_fastboot", { timeoutSecs }),
  scanImagesFolder: (folderPath: string) =>
    safeInvoke<FolderImagesScan>("scan_images_folder", { folderPath }),
  validatePartitionImages: (dtboPath: string, recoveryPath: string, vendorBootPath: string) =>
    safeInvoke<PartitionValidationItem[]>("validate_partition_images", {
      dtboPath,
      recoveryPath,
      vendorBootPath,
    }),
  flashBasePartitions: (
    dtboPath: string,
    recoveryPath: string,
    vendorBootPath: string,
    rebootRecovery = true,
  ) =>
    safeInvoke<FlashResult>("flash_base_partitions", {
      dtboPath,
      recoveryPath,
      vendorBootPath,
      rebootRecovery,
    }),
  adbSideloadZip: (zipPath: string) => safeInvoke<SideloadResult>("adb_sideload_zip", { zipPath }),

  resolveAppRelease: (appId: string) => safeInvoke<ResolvedRelease>("resolve_app_release", { appId }),
  downloadAndInstallApk: (appId: string, downloadUrl: string, fileName: string) =>
    safeInvoke<InstallResult>("download_and_install_apk", {
      appId,
      downloadUrl,
      fileName,
    }),
  installLocalFile: (filePath: string) =>
    safeInvoke<InstallResult>("install_local_file", { filePath }),
};

export async function onLogEvent(cb: (entry: LogEntry) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<LogEntry>("firesweep://log", (ev) => cb(ev.payload));
}

export async function onDownloadProgress(
  cb: (progress: DownloadProgress) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<DownloadProgress>("firesweep://download-progress", (ev) => cb(ev.payload));
}

export async function onOperationProgress(
  cb: (progress: OperationProgress) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<OperationProgress>("firesweep://operation-progress", (ev) => cb(ev.payload));
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes === null || bytes === undefined || Number.isNaN(bytes)) return "--";
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(2)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}
