import React, { useCallback, useEffect, useRef, useState } from "react";
import { AlertCircle, ArrowUpCircle, CheckCircle2, ExternalLink, Info, RefreshCw, X } from "lucide-react";
import { SpotlightProvider } from "./components/spotlight/SpotlightProvider";
import { SpotlightButton } from "./components/spotlight/SpotlightButton";
import { SpotlightCard } from "./components/spotlight/SpotlightCard";
import { TopStatusBar } from "./components/layout/TopStatusBar";
import { Sidebar } from "./components/layout/Sidebar";
import { TerminalDrawer } from "./components/layout/TerminalDrawer";
import { ToolsSettingsModal } from "./components/layout/ToolsSettingsModal";
import { DashboardView } from "./components/modules/DashboardView";
import { DriverDoctorView } from "./components/modules/DriverDoctorView";
import { DebloaterView } from "./components/modules/DebloaterView";
import { ExploitsView } from "./components/modules/ExploitsView";
import { FlasherView } from "./components/modules/FlasherView";
import { DolbyAtmosView } from "./components/modules/DolbyAtmosView";
import { SideloadStoreView } from "./components/modules/SideloadStoreView";
import { CreditsModal } from "./components/modals/CreditsModal";
import { UI_TEXT } from "./i18n/translations";
import {
  api,
  formatBytes,
  isTauriRuntime,
  onDownloadProgress,
  onLogEvent,
  onOperationProgress,
  openExternalUrl,
  pickSavePath,
} from "./lib/tauri";
import type {
  AppUpdateInfo,
  DeviceStatus,
  DownloadProgress,
  Lang,
  LogEntry,
  ModuleId,
  OperationProgress,
  ProfilesBundle,
  ToolsStatus,
} from "./types";

const INITIAL_STATUS: DeviceStatus = {
  state: "disconnected",
  serial: null,
  props: {
    device: null,
    model: null,
    name: null,
    fire_os_version: null,
    display_id: null,
    android_version: null,
    incremental: null,
    lineage_version: null,
  },
  battery_level: null,
  temp_root_active: false,
  root_method: "none",
  magisk_version: null,
  matched_profile: null,
  platform_tools_ready: false,
  usb_busy: false,
  last_updated: new Date().toISOString(),
  error: null,
};

interface NoticeState {
  message: string;
  tone: "info" | "success" | "error";
}

export const App: React.FC = () => {
  const [lang, setLang] = useState<Lang>("es");
  const [activeModule, setActiveModule] = useState<ModuleId>("dashboard");
  const [status, setStatus] = useState<DeviceStatus>(INITIAL_STATUS);
  const [tools, setTools] = useState<ToolsStatus | null>(null);
  const [profiles, setProfiles] = useState<ProfilesBundle | null>(null);
  const [logs, setLogs] = useState<LogEntry[]>([]);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [toolsModalOpen, setToolsModalOpen] = useState(false);
  const [toolsBusy, setToolsBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [syncingProfiles, setSyncingProfiles] = useState(false);
  const [activeDownload, setActiveDownload] = useState<DownloadProgress | null>(null);
  const [activeOp, setActiveOp] = useState<OperationProgress | null>(null);
  const [notice, setNotice] = useState<NoticeState | null>(null);
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [creditsOpen, setCreditsOpen] = useState(false);

  const usbBusyRef = useRef(false);
  usbBusyRef.current = status.usb_busy;

  const showNotice = useCallback((message: string, tone: "info" | "success" | "error" = "info") => {
    setNotice({ message, tone });
  }, []);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 6500);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const langRef = React.useRef<Lang>(lang);
  useEffect(() => {
    langRef.current = lang;
  }, [lang]);

  useEffect(() => {
    if (!isTauriRuntime()) return;

    let unlistenLog: (() => void) | null = null;
    let unlistenDl: (() => void) | null = null;
    let unlistenOp: (() => void) | null = null;

    const init = async () => {
      try {
        const [initialTools, initialProfiles, initialLogs, initialStatus] = await Promise.all([
          api.getToolsStatus(),
          api.getProfiles(),
          api.getLogs(),
          api.pollDeviceStatus(),
        ]);
        setTools(initialTools);
        setProfiles(initialProfiles);
        setLogs(initialLogs);
        setStatus(initialStatus);
      } catch (err) {
        showNotice(String(err), "error");
      }

      // Silent check on startup so available updates highlight the "Actualizar" button
      void api
        .checkForAppUpdate()
        .then((info) => {
          setUpdateInfo(info);
          if (info.update_available) {
            const tu = UI_TEXT[langRef.current].updater;
            showNotice(
              `${tu.updateFound}: v${info.latest_version} (${tu.currentVersion}: v${info.current_version})`,
              "info",
            );
          }
        })
        .catch(() => {});
    };

    void init();

    void onLogEvent((entry) => {
      setLogs((prev) => {
        const next = prev.length >= 1000 ? prev.slice(prev.length - 999) : prev;
        return [...next, entry];
      });
    }).then((fn) => {
      unlistenLog = fn;
    });

    void onDownloadProgress((progress) => {
      setActiveDownload(progress);
      if (progress.status === "completed" || progress.status === "error") {
        window.setTimeout(() => {
          setActiveDownload((cur) => (cur?.task_id === progress.task_id ? null : cur));
        }, 2500);
      }
    }).then((fn) => {
      unlistenDl = fn;
    });

    void onOperationProgress((progress) => {
      setActiveOp(progress);
      if (progress.done) {
        window.setTimeout(() => {
          setActiveOp((cur) => (cur?.operation === progress.operation ? null : cur));
        }, 4000);
      }
    }).then((fn) => {
      unlistenOp = fn;
    });

    return () => {
      if (unlistenLog) unlistenLog();
      if (unlistenDl) unlistenDl();
      if (unlistenOp) unlistenOp();
    };
  }, [showNotice]);

  // Serialized async polling loop so slow ADB calls never stack overlapping requests
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    let timer: number | null = null;

    const loop = async () => {
      if (cancelled) return;
      if (!usbBusyRef.current) {
        try {
          const next = await api.pollDeviceStatus();
          if (!cancelled) {
            setStatus(next);
          }
        } catch (err) {
          if (!cancelled) {
            setStatus((prev) => ({ ...prev, error: String(err) }));
          }
        }
      }
      if (!cancelled) {
        timer = window.setTimeout(loop, 3000);
      }
    };

    timer = window.setTimeout(loop, 3000);
    return () => {
      cancelled = true;
      if (timer !== null) window.clearTimeout(timer);
    };
  }, []);

  const handleRefresh = useCallback(async () => {
    setRefreshing(true);
    try {
      const [nextStatus, nextTools] = await Promise.all([
        api.refreshDeviceInfo(),
        api.getToolsStatus(),
      ]);
      setStatus(nextStatus);
      setTools(nextTools);
    } catch (err) {
      showNotice(String(err), "error");
    } finally {
      setRefreshing(false);
    }
  }, [showNotice]);

  const handleEnsureTools = useCallback(
    async (force = false) => {
      setToolsBusy(true);
      try {
        const updated = await api.ensurePlatformTools(force);
        setTools(updated);
        showNotice(`platform-tools ready at ${updated.bin_dir}`, "success");
        await handleRefresh();
      } catch (err) {
        showNotice(String(err), "error");
      } finally {
        setToolsBusy(false);
      }
    },
    [handleRefresh, showNotice],
  );

  const handleToolsChanged = useCallback(
    (next: ToolsStatus) => {
      setTools(next);
      void handleRefresh();
    },
    [handleRefresh],
  );

  const handleSyncProfiles = useCallback(async () => {
    setSyncingProfiles(true);
    try {
      const updated = await api.syncProfilesFromGithub();
      setProfiles(updated);
      showNotice("Profiles synced from GitHub.", "success");
    } catch (err) {
      showNotice(String(err), "error");
    } finally {
      setSyncingProfiles(false);
    }
  }, [showNotice]);

  const handleCheckUpdate = useCallback(async () => {
    const tu = UI_TEXT[lang].updater;
    setCheckingUpdate(true);
    try {
      const info = await api.checkForAppUpdate();
      setUpdateInfo(info);
      if (info.update_available) {
        showNotice(
          `${tu.updateFound}: v${info.latest_version} (${tu.currentVersion}: v${info.current_version})`,
          "info",
        );
        setUpdateModalOpen(true);
      } else {
        showNotice(`${tu.noUpdates} (v${info.current_version}).`, "success");
      }
    } catch (err) {
      showNotice(String(err), "error");
    } finally {
      setCheckingUpdate(false);
    }
  }, [lang, showNotice]);

  const handleInstallUpdate = useCallback(async () => {
    if (!updateInfo || !updateInfo.download_url || !updateInfo.asset_name) {
      if (updateInfo?.html_url) {
        await openExternalUrl(updateInfo.html_url);
      }
      return;
    }
    setInstallingUpdate(true);
    try {
      const res = await api.downloadAndInstallAppUpdate(
        updateInfo.download_url,
        updateInfo.asset_name,
        updateInfo.checksums_url,
        updateInfo.install_kind,
      );
      showNotice(res.message, res.ok ? "success" : "error");
      if (res.will_restart) {
        setUpdateModalOpen(false);
      }
    } catch (err) {
      showNotice(String(err), "error");
    } finally {
      setInstallingUpdate(false);
    }
  }, [showNotice, updateInfo]);

  const handleClearLogs = useCallback(async () => {
    await api.clearLogs();
    setLogs([]);
  }, []);

  const handleExportReport = useCallback(async () => {
    const path = await pickSavePath("firesweep-diagnostic-report.txt", [
      { name: "Text", extensions: ["txt"] },
    ]);
    if (!path) return;
    try {
      await api.exportDiagnosticReport(path);
      showNotice(`Diagnostic report saved to ${path}`, "success");
    } catch (err) {
      showNotice(String(err), "error");
    }
  }, [showNotice]);

  const updateDownloadProgress =
    activeDownload && activeDownload.task_id === "app_update" ? activeDownload : null;
  const tu = UI_TEXT[lang].updater;

  return (
    <SpotlightProvider>
      <div className="h-screen w-screen flex overflow-hidden text-zinc-100">
        <Sidebar
          activeModule={activeModule}
          onSelect={setActiveModule}
          lang={lang}
          status={status}
          tools={tools}
          profiles={profiles}
          syncingProfiles={syncingProfiles}
          onSyncProfiles={handleSyncProfiles}
          onOpenToolsModal={() => setToolsModalOpen(true)}
          onOpenCredits={() => setCreditsOpen(true)}
        />

        <div className="flex-1 min-w-0 flex flex-col h-full">
          <TopStatusBar
            status={status}
            tools={tools}
            lang={lang}
            onToggleLang={() => setLang((prev) => (prev === "es" ? "en" : "es"))}
            onRefresh={handleRefresh}
            onCheckUpdate={handleCheckUpdate}
            checkingUpdate={checkingUpdate}
            updateInfo={updateInfo}
            onOpenToolsModal={() => setToolsModalOpen(true)}
            onNavigate={setActiveModule}
            refreshing={refreshing}
          />

          <main className="flex-1 overflow-y-auto px-6 py-5 relative">
            {notice && (
              <div
                className={`mb-5 flex items-center justify-between gap-3 rounded-lg border px-4 py-2.5 text-xs ${
                  notice.tone === "success"
                    ? "border-emerald-400/30 bg-emerald-500/12 text-emerald-100"
                    : notice.tone === "error"
                      ? "border-rose-400/30 bg-rose-500/12 text-rose-100"
                      : "border-sky-400/30 bg-sky-500/12 text-sky-100"
                }`}
              >
                <div className="flex items-center gap-2 min-w-0">
                  {notice.tone === "success" ? (
                    <CheckCircle2 className="w-4 h-4 shrink-0 text-emerald-400" />
                  ) : notice.tone === "error" ? (
                    <AlertCircle className="w-4 h-4 shrink-0 text-rose-400" />
                  ) : (
                    <Info className="w-4 h-4 shrink-0 text-sky-400" />
                  )}
                  <span className="truncate">{notice.message}</span>
                </div>
                <button
                  type="button"
                  onClick={() => setNotice(null)}
                  className="text-zinc-400 hover:text-white cursor-pointer"
                >
                  <X className="w-3.5 h-3.5" />
                </button>
              </div>
            )}

            {activeModule === "dashboard" && (
              <DashboardView
                status={status}
                lang={lang}
                onNavigate={setActiveModule}
                onOpenToolsModal={() => setToolsModalOpen(true)}
                onNotice={showNotice}
              />
            )}
            {activeModule === "drivers" && (
              <DriverDoctorView
                status={status}
                lang={lang}
                onRefreshDevice={handleRefresh}
                onNotice={showNotice}
              />
            )}
            {activeModule === "debloater" && (
              <DebloaterView
                status={status}
                profiles={profiles}
                lang={lang}
                onNavigate={setActiveModule}
                onNotice={showNotice}
              />
            )}
            {activeModule === "exploits" && (
              <ExploitsView
                status={status}
                lang={lang}
                onRefreshDevice={handleRefresh}
                onNotice={showNotice}
              />
            )}
            {activeModule === "flasher" && (
              <FlasherView
                status={status}
                lang={lang}
                activeOp={activeOp}
                onNavigate={setActiveModule}
                onRefreshDevice={handleRefresh}
                onNotice={showNotice}
              />
            )}
            {activeModule === "audio" && (
              <DolbyAtmosView
                status={status}
                profiles={profiles}
                lang={lang}
                activeOp={activeOp}
                onRefreshDevice={handleRefresh}
                onNotice={showNotice}
              />
            )}
            {activeModule === "sideload" && (
              <SideloadStoreView
                status={status}
                profiles={profiles}
                lang={lang}
                activeDownload={activeDownload}
                onNotice={showNotice}
              />
            )}
          </main>

          <TerminalDrawer
            logs={logs}
            open={drawerOpen}
            onToggle={() => setDrawerOpen((prev) => !prev)}
            onClear={handleClearLogs}
            onExportReport={handleExportReport}
            lang={lang}
            activeDownload={activeDownload}
            activeOp={activeOp}
          />
        </div>

        <ToolsSettingsModal
          open={toolsModalOpen}
          onClose={() => setToolsModalOpen(false)}
          tools={tools}
          lang={lang}
          toolsBusy={toolsBusy}
          onToolsChanged={handleToolsChanged}
          onEnsureTools={handleEnsureTools}
          onNotice={showNotice}
        />
      </div>

      {updateModalOpen && updateInfo && (
        <div className="fixed inset-0 z-50 bg-black/65 backdrop-blur-sm flex items-center justify-center p-4">
          <SpotlightCard tone="ember" className="w-full max-w-lg bg-zinc-900/95 border-white/15 space-y-4">
            <div className="flex items-start justify-between gap-3">
              <div className="flex items-center gap-2.5">
                <ArrowUpCircle className="w-5 h-5 text-orange-400 shrink-0" />
                <div>
                  <h3 className="text-sm font-semibold text-white">{tu.modalTitle}</h3>
                  <p className="text-[11px] text-zinc-400 mt-0.5">{updateInfo.release_name}</p>
                </div>
              </div>
              <button
                type="button"
                disabled={installingUpdate}
                onClick={() => setUpdateModalOpen(false)}
                className="text-zinc-400 hover:text-white cursor-pointer disabled:opacity-40"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="space-y-2 text-xs rounded-lg border border-white/[0.08] bg-black/25 p-3">
              <div className="flex justify-between gap-2">
                <span className="text-zinc-400">{tu.currentVersion}</span>
                <span className="font-mono text-zinc-200">v{updateInfo.current_version}</span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-zinc-400">{tu.newVersion}</span>
                <span className="font-mono text-emerald-300 font-semibold">
                  v{updateInfo.latest_version}
                </span>
              </div>
              {updateInfo.asset_name && (
                <div className="flex justify-between gap-2">
                  <span className="text-zinc-400">{tu.packageLabel}</span>
                  <span className="font-mono text-zinc-300 truncate max-w-[260px]">
                    {updateInfo.asset_name}
                  </span>
                </div>
              )}
              {updateInfo.asset_size !== null && (
                <div className="flex justify-between gap-2">
                  <span className="text-zinc-400">{tu.sizeLabel}</span>
                  <span className="font-mono text-zinc-200">
                    {formatBytes(updateInfo.asset_size)}
                  </span>
                </div>
              )}
              <div className="flex justify-between gap-2">
                <span className="text-zinc-400">{tu.installModeLabel}</span>
                <span className="font-mono text-sky-200">
                  {updateInfo.install_kind === "nsis_installer"
                    ? tu.modeNsis
                    : updateInfo.install_kind === "portable_zip"
                      ? tu.modePortable
                      : tu.modeManual}
                </span>
              </div>
            </div>

            <div className="space-y-1.5">
              <div className="text-[11px] font-medium text-zinc-300">{tu.releaseNotes}</div>
              <div className="max-h-36 overflow-y-auto rounded-lg border border-white/[0.08] bg-black/20 p-2.5 text-[11px] text-zinc-300 whitespace-pre-wrap leading-relaxed">
                {updateInfo.release_notes.trim() || tu.noReleaseNotes}
              </div>
              <p className="text-[10px] text-zinc-500">{tu.checksumHint}</p>
            </div>

            {updateDownloadProgress && (
              <div className="space-y-1">
                <div className="flex justify-between text-[11px] font-mono text-orange-200">
                  <span>{tu.downloading}</span>
                  <span>
                    {formatBytes(updateDownloadProgress.downloaded_bytes)}
                    {updateDownloadProgress.percent !== null
                      ? ` (${Math.round(updateDownloadProgress.percent)}%)`
                      : ""}
                  </span>
                </div>
                <div className="h-2 rounded-full bg-white/10 overflow-hidden">
                  <div
                    className="h-full bg-orange-400 transition-all duration-150"
                    style={{ width: `${updateDownloadProgress.percent ?? 20}%` }}
                  />
                </div>
              </div>
            )}

            <div className="flex flex-wrap items-center justify-end gap-2">
              <SpotlightButton
                size="sm"
                variant="neutral"
                disabled={installingUpdate}
                onClick={() => openExternalUrl(updateInfo.html_url)}
              >
                <ExternalLink className="w-3.5 h-3.5" />
                <span>{tu.openRelease}</span>
              </SpotlightButton>
              <SpotlightButton
                size="sm"
                variant="neutral"
                disabled={installingUpdate}
                onClick={() => setUpdateModalOpen(false)}
              >
                {tu.later}
              </SpotlightButton>
              <SpotlightButton
                size="sm"
                variant="primary"
                disabled={installingUpdate}
                onClick={handleInstallUpdate}
              >
                {installingUpdate ? (
                  <RefreshCw className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <ArrowUpCircle className="w-3.5 h-3.5" />
                )}
                <span>
                  {installingUpdate
                    ? updateDownloadProgress?.status === "completed"
                      ? tu.applying
                      : tu.downloading
                    : updateInfo.download_url
                      ? tu.downloadInstall
                      : tu.openRelease}
                </span>
              </SpotlightButton>
            </div>
          </SpotlightCard>
        </div>
      )}
      {creditsOpen && <CreditsModal lang={lang} onClose={() => setCreditsOpen(false)} />}
    </SpotlightProvider>
  );
};

export default App;
