import React, { useCallback, useEffect, useState } from "react";
import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import { SpotlightProvider } from "./components/spotlight/SpotlightProvider";
import { TopStatusBar } from "./components/layout/TopStatusBar";
import { Sidebar } from "./components/layout/Sidebar";
import { TerminalDrawer } from "./components/layout/TerminalDrawer";
import { DashboardView } from "./components/modules/DashboardView";
import { DriverDoctorView } from "./components/modules/DriverDoctorView";
import { DebloaterView } from "./components/modules/DebloaterView";
import { ExploitsView } from "./components/modules/ExploitsView";
import { FlasherView } from "./components/modules/FlasherView";
import { SideloadStoreView } from "./components/modules/SideloadStoreView";
import {
  api,
  isTauriRuntime,
  onDownloadProgress,
  onLogEvent,
  onOperationProgress,
  pickSavePath,
} from "./lib/tauri";
import type {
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
  },
  battery_level: null,
  temp_root_active: false,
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
  const [toolsBusy, setToolsBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [syncingProfiles, setSyncingProfiles] = useState(false);
  const [activeDownload, setActiveDownload] = useState<DownloadProgress | null>(null);
  const [activeOp, setActiveOp] = useState<OperationProgress | null>(null);
  const [notice, setNotice] = useState<NoticeState | null>(null);

  const showNotice = useCallback((message: string, tone: "info" | "success" | "error" = "info") => {
    setNotice({ message, tone });
  }, []);

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 5000);
    return () => window.clearTimeout(timer);
  }, [notice]);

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

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const interval = window.setInterval(() => {
      if (status.usb_busy) return;
      void api
        .pollDeviceStatus()
        .then((next) => setStatus(next))
        .catch(() => {});
    }, 2500);
    return () => window.clearInterval(interval);
  }, [status.usb_busy]);

  const handleRefresh = useCallback(async () => {
    setRefreshing(true);
    try {
      const next = await api.refreshDeviceInfo();
      setStatus(next);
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
          toolsBusy={toolsBusy}
          onEnsureTools={handleEnsureTools}
        />

        <div className="flex-1 min-w-0 flex flex-col h-full">
          <TopStatusBar
            status={status}
            tools={tools}
            lang={lang}
            onToggleLang={() => setLang((prev) => (prev === "es" ? "en" : "es"))}
            onRefresh={handleRefresh}
            onEnsureTools={() => handleEnsureTools(false)}
            toolsBusy={toolsBusy}
            refreshing={refreshing}
          />

          <main className="flex-1 overflow-y-auto px-5 py-4 relative">
            {notice && (
              <div
                className={`mb-4 flex items-center justify-between gap-3 rounded-lg border px-3 py-2 text-xs ${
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
                tools={tools}
                lang={lang}
                onNavigate={setActiveModule}
                onEnsureTools={handleEnsureTools}
                toolsBusy={toolsBusy}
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
      </div>
    </SpotlightProvider>
  );
};

export default App;
