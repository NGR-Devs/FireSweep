export type DeviceState =
  | "disconnected"
  | "offline"
  | "unauthorized"
  | "adb"
  | "recovery"
  | "fastboot"
  | "sideload";

export type ModuleId =
  | "dashboard"
  | "drivers"
  | "debloater"
  | "exploits"
  | "flasher"
  | "audio"
  | "sideload";

export type Lang = "es" | "en";

export type SpotlightTone = "default" | "ember" | "emerald" | "amber" | "rose" | "sky";

export interface DeviceProps {
  device: string | null;
  model: string | null;
  name: string | null;
  fire_os_version: string | null;
  display_id: string | null;
  android_version: string | null;
  incremental: string | null;
  lineage_version: string | null;
}

export interface DeviceCapabilities {
  adb_debloat: boolean;
  ad_removal: boolean;
  launcher_swap: boolean;
  ota_block: boolean;
  sideload_store: boolean;
  driver_doctor: boolean;
  wacown_temp_root: boolean;
  bootloader_unlock: boolean;
  custom_recovery: boolean;
  custom_rom: boolean;
}

export interface ExploitInfo {
  temp_root_name: string | null;
  temp_root_url: string | null;
  unlock_name: string | null;
  unlock_url: string | null;
  min_battery_percent: number;
  notes: string;
}

export interface RomRecommendations {
  primary_rom: string | null;
  recovery_name: string | null;
  partitions: string[];
  requires_gapps_choice: boolean;
  download_hint: string;
  xda_thread_url?: string | null;
  dolby_addon_note?: string | null;
}

export interface DeviceProfileEntry {
  codename: string;
  models: string[];
  name: string;
  generation: string;
  fire_os: string;
  android_version: string;
  soc: string;
  kernel_series: string;
  support_tier: string;
  capabilities: DeviceCapabilities;
  exploit_info: ExploitInfo;
  rom_recommendations: RomRecommendations;
}

export interface DevicesProfile {
  schema_version: number;
  updated_at: string;
  remote_base_url: string;
  devices: DeviceProfileEntry[];
  generic_fallback: DeviceProfileEntry;
}

export interface BloatwareCategory {
  id: string;
  label_es: string;
  label_en: string;
}

export interface BloatwarePreset {
  id: string;
  label_es: string;
  label_en: string;
  description_es: string;
  description_en: string;
  packages: string[];
}

export interface BloatwareItem {
  id: string;
  name: string;
  category: string;
  risk: "safe" | "caution" | "root_required" | string;
  description_es: string;
  description_en: string;
  requires_alternative_launcher: boolean;
}

export interface BloatwareProfile {
  schema_version: number;
  updated_at: string;
  categories: BloatwareCategory[];
  presets: BloatwarePreset[];
  packages: BloatwareItem[];
}

export interface AppCatalogItem {
  id: string;
  name: string;
  package_id: string;
  category: string;
  source_type: string;
  direct_url: string | null;
  repo: string | null;
  fdroid_package: string | null;
  asset_include: string[];
  asset_exclude: string[];
  is_launcher: boolean;
  description_es: string;
  description_en: string;
  official_url: string;
  guide_es: string | null;
  guide_en: string | null;
}

export interface AppsProfile {
  schema_version: number;
  updated_at: string;
  apps: AppCatalogItem[];
}

export interface ProfilesBundle {
  devices: DevicesProfile;
  bloatware: BloatwareProfile;
  apps: AppsProfile;
  source: string;
}

export interface DeviceStatus {
  state: DeviceState;
  serial: string | null;
  props: DeviceProps;
  battery_level: number | null;
  temp_root_active: boolean;
  root_method: string;
  magisk_version: string | null;
  matched_profile: DeviceProfileEntry | null;
  platform_tools_ready: boolean;
  usb_busy: boolean;
  last_updated: string;
  error: string | null;
}

export interface ToolsCandidate {
  dir: string;
  source: string;
  adb_path: string;
  fastboot_path: string | null;
}

export interface ToolsStatus {
  ready: boolean;
  source: string;
  custom_dir: string | null;
  bin_dir: string;
  adb_path: string | null;
  fastboot_path: string | null;
  adb_version: string | null;
  fastboot_version: string | null;
  platform_os: string;
}

export interface AdbDiagnosticResult {
  adb_path: string | null;
  fastboot_path: string | null;
  server_listening: boolean;
  adb_version: string | null;
  raw_adb_devices: string;
  raw_fastboot_devices: string;
  detected_count: number;
  error: string | null;
}

export interface MagiskReleaseAsset {
  version: string;
  apk_path: string;
  zip_path: string;
  size_bytes: number;
}

export interface MagiskModuleInfo {
  id: string;
  name: string;
  version: string;
  author: string;
  enabled: boolean;
}

export interface MagiskModuleInstallResult {
  ok: boolean;
  mode: string;
  output: string;
  message: string;
}

export interface LogEntry {
  id: number;
  timestamp: string;
  level: string;
  source: string;
  message: string;
  command: string | null;
}

export interface DownloadProgress {
  task_id: string;
  label: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  percent: number | null;
  status: string;
}

export interface OperationProgress {
  operation: string;
  step: string;
  message: string;
  percent: number | null;
  done: boolean;
  success: boolean | null;
}

export interface CommandResult {
  ok: boolean;
  exit_code: number | null;
  stdout: string;
  stderr: string;
  command: string;
  needs_root: boolean;
  message: string;
}

export interface InstalledPackageState {
  id: string;
  installed: boolean;
  enabled: boolean;
}

export interface DebloatBackup {
  schema_version: number;
  exported_at: string;
  device_model: string | null;
  disabled_packages: string[];
}

export interface UsbDeviceEntry {
  name: string;
  instance_id: string;
  vendor_label: string;
  status: string;
  error_code: number | null;
  service: string | null;
  has_driver_error: boolean;
}

export interface UsbScanReport {
  platform: string;
  devices: UsbDeviceEntry[];
  verdict: "ready" | "driver_error" | "no_usb_detected" | "mtp_or_auth_needed" | string;
  adb_detected: boolean;
  fastboot_detected: boolean;
  summary: string;
}

export interface DriverInstallResult {
  ok: boolean;
  inf_path: string | null;
  exit_code: number | null;
  fastboot_detected_after: boolean;
  adb_detected_after: boolean;
  message: string;
}

export interface WacownResult {
  ok: boolean;
  uid_zero_seen: boolean;
  ota_disabled_seen: boolean;
  daemon_ready_seen: boolean;
  verified_su: boolean;
  output: string;
  message: string;
}

export interface PreflightCheckItem {
  id: string;
  label: string;
  passed: boolean;
  detail: string;
}

export interface AmonetPreflightReport {
  all_passed: boolean;
  checks: PreflightCheckItem[];
}

export interface AmonetResult {
  ok: boolean;
  unlock_ok_seen: boolean;
  rebooting_twrp_seen: boolean;
  output: string;
  message: string;
}

export interface FolderImagesScan {
  dtbo: string | null;
  recovery: string | null;
  vendor_boot: string | null;
  rom_zip: string | null;
  other_zips: string[];
}

export interface PartitionValidationItem {
  partition: string;
  path: string;
  exists: boolean;
  name_matches: boolean;
  size_bytes: number;
  sha256_prefix: string | null;
  message: string;
}

export interface FlashResult {
  ok: boolean;
  steps_completed: string[];
  message: string;
}

export interface SideloadResult {
  ok: boolean;
  final_percent: number | null;
  normal_47_xfer: boolean;
  output: string;
  message: string;
}

export interface ResolvedRelease {
  app_id: string;
  name: string;
  version: string;
  file_name: string;
  size_bytes: number | null;
  download_url: string;
  source_label: string;
  guide_es: string | null;
  guide_en: string | null;
}

export interface InstallResult {
  ok: boolean;
  mode: string;
  file_path: string;
  output: string;
  message: string;
}

export interface AppUpdateInfo {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  release_name: string;
  release_notes: string;
  published_at: string | null;
  html_url: string;
  asset_name: string | null;
  asset_size: number | null;
  download_url: string | null;
  checksums_url: string | null;
  install_kind: "nsis_installer" | "portable_zip" | "manual" | string;
  is_portable: boolean;
}

export interface ApplyUpdateResult {
  ok: boolean;
  mode: string;
  file_path: string;
  sha256_verified: boolean;
  will_restart: boolean;
  message: string;
}

export interface AudioFxStatus {
  package_id: string;
  installed: boolean;
  enabled: boolean;
}

export interface DolbyZipInspection {
  path: string;
  file_name: string;
  size_bytes: number;
  sha256_prefix: string | null;
  is_uninstaller: boolean;
  detected_codename: string | null;
  matches_device: boolean | null;
  warning: string | null;
  ok: boolean;
}
