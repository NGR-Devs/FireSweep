use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::profiles::ProfilesBundle;

pub const MAX_LOG_ENTRIES: usize = 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    Disconnected,
    Offline,
    Unauthorized,
    Adb,
    Recovery,
    Fastboot,
    Sideload,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeviceProps {
    pub device: Option<String>,
    pub model: Option<String>,
    pub name: Option<String>,
    pub fire_os_version: Option<String>,
    pub display_id: Option<String>,
    pub android_version: Option<String>,
    pub incremental: Option<String>,
    pub lineage_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub state: DeviceState,
    pub serial: Option<String>,
    pub props: DeviceProps,
    pub battery_level: Option<u8>,
    pub temp_root_active: bool,
    pub root_method: String,
    pub magisk_version: Option<String>,
    pub matched_profile: Option<crate::profiles::DeviceProfileEntry>,
    pub platform_tools_ready: bool,
    pub usb_busy: bool,
    pub last_updated: String,
    pub error: Option<String>,
}

impl Default for DeviceStatus {
    fn default() -> Self {
        Self {
            state: DeviceState::Disconnected,
            serial: None,
            props: DeviceProps::default(),
            battery_level: None,
            temp_root_active: false,
            root_method: "none".to_string(),
            magisk_version: None,
            matched_profile: None,
            platform_tools_ready: false,
            usb_busy: false,
            last_updated: Utc::now().to_rfc3339(),
            error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: u64,
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
    pub command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub task_id: String,
    pub label: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f64>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OperationProgress {
    pub operation: String,
    pub step: String,
    pub message: String,
    pub percent: Option<f64>,
    pub done: bool,
    pub success: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResult {
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub command: String,
    pub needs_root: bool,
    pub message: String,
}

pub struct AppState {
    pub usb_busy: Arc<AtomicBool>,
    pub logs: Arc<Mutex<VecDeque<LogEntry>>>,
    pub log_seq: Arc<AtomicU64>,
    pub last_status: Arc<Mutex<DeviceStatus>>,
    pub profiles: Arc<Mutex<ProfilesBundle>>,
    pub http_client: reqwest::Client,
}

impl AppState {
    pub fn new(profiles: ProfilesBundle) -> Self {
        let http_client = reqwest::Client::builder()
            .user_agent(concat!(
                "FireSweep/",
                env!("CARGO_PKG_VERSION"),
                " (https://github.com/NGR-Devs/FireSweep)"
            ))
            .timeout(std::time::Duration::from_secs(300))
            .connect_timeout(std::time::Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        Self {
            usb_busy: Arc::new(AtomicBool::new(false)),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES))),
            log_seq: Arc::new(AtomicU64::new(1)),
            last_status: Arc::new(Mutex::new(DeviceStatus::default())),
            profiles: Arc::new(Mutex::new(profiles)),
            http_client,
        }
    }

    pub fn try_acquire_usb(&self) -> Result<UsbBusyGuard, String> {
        let prev = self.usb_busy.swap(true, Ordering::SeqCst);
        if prev {
            return Err("Another USB operation is currently running. Please wait until it finishes.".to_string());
        }
        Ok(UsbBusyGuard {
            flag: Arc::clone(&self.usb_busy),
        })
    }

    pub fn is_usb_busy(&self) -> bool {
        self.usb_busy.load(Ordering::SeqCst)
    }

    pub fn next_log_id(&self) -> u64 {
        self.log_seq.fetch_add(1, Ordering::Relaxed)
    }
}

pub struct UsbBusyGuard {
    flag: Arc<AtomicBool>,
}

impl Drop for UsbBusyGuard {
    fn drop(&mut self) {
        self.flag.store(false, Ordering::SeqCst);
    }
}
