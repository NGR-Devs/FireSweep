import React, { useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  DownloadCloud,
  ExternalLink,
  FolderOpen,
  Info,
  Package,
  UploadCloud,
} from "lucide-react";
import { UI_TEXT } from "../../i18n/translations";
import type {
  AppCatalogItem,
  DeviceStatus,
  DownloadProgress,
  Lang,
  ProfilesBundle,
  ResolvedRelease,
} from "../../types";
import { api, formatBytes, isTauriRuntime, openExternalUrl, pickFile } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";
import { SpotlightCard } from "../spotlight/SpotlightCard";

interface SideloadStoreViewProps {
  status: DeviceStatus;
  profiles: ProfilesBundle | null;
  lang: Lang;
  activeDownload: DownloadProgress | null;
  onNotice: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const SideloadStoreView: React.FC<SideloadStoreViewProps> = ({
  status,
  profiles,
  lang,
  activeDownload,
  onNotice,
}) => {
  const t = UI_TEXT[lang].sideload;
  const [dragging, setDragging] = useState(false);
  const [resolvingId, setResolvingId] = useState<string | null>(null);
  const [installingId, setInstallingId] = useState<string | null>(null);
  const [confirmRelease, setConfirmRelease] = useState<ResolvedRelease | null>(null);
  const [localBusy, setLocalBusy] = useState(false);

  const canInstallApk = status.state === "adb" || status.state === "sideload";

  const handleInstallPath = async (filePath: string) => {
    setLocalBusy(true);
    try {
      const res = await api.installLocalFile(filePath);
      onNotice(res.message, res.ok ? "success" : "error");
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setLocalBusy(false);
    }
  };

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (event.payload.type === "over") {
          setDragging(true);
        } else if (event.payload.type === "leave") {
          setDragging(false);
        } else if (event.payload.type === "drop") {
          setDragging(false);
          const first = event.payload.paths?.[0];
          if (first) {
            void handleInstallPath(first);
          }
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const handleBrowseLocal = async () => {
    const file = await pickFile([{ name: "Android Package", extensions: ["apk", "zip"] }]);
    if (file) {
      await handleInstallPath(file);
    }
  };

  const handleResolveApp = async (item: AppCatalogItem) => {
    setResolvingId(item.id);
    try {
      const release = await api.resolveAppRelease(item.id);
      setConfirmRelease(release);
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setResolvingId(null);
    }
  };

  const handleConfirmInstall = async () => {
    if (!confirmRelease) return;
    const rel = confirmRelease;
    setConfirmRelease(null);
    setInstallingId(rel.app_id);
    try {
      const res = await api.downloadAndInstallApk(rel.app_id, rel.download_url, rel.file_name);
      onNotice(res.message, res.ok ? "success" : "error");
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setInstallingId(null);
    }
  };

  const apps = profiles?.apps.apps ?? [];

  return (
    <div className="space-y-5">
      <div>
        <h2 className="text-lg font-semibold tracking-tight text-white">{t.title}</h2>
        <p className="text-xs text-zinc-400 mt-1">{t.subtitle}</p>
      </div>

      <SpotlightCard
        tone={dragging ? "ember" : "sky"}
        className={`border-dashed ${dragging ? "border-orange-400/70 bg-orange-500/10" : "border-white/20"}`}
      >
        <div className="flex flex-wrap items-center justify-between gap-4 py-1">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-xl bg-white/[0.06] border border-white/[0.08] flex items-center justify-center shrink-0">
              <UploadCloud className={`w-5 h-5 ${dragging ? "text-orange-400" : "text-sky-300"}`} />
            </div>
            <div>
              <h3 className="text-sm font-medium text-white">{t.dropTitle}</h3>
              <p className="text-xs text-zinc-400 mt-1">{t.dropDesc}</p>
            </div>
          </div>
          <SpotlightButton
            variant="primary"
            onClick={handleBrowseLocal}
            disabled={localBusy || !canInstallApk}
          >
            <FolderOpen className="w-3.5 h-3.5" />
            <span>{localBusy ? t.installing : t.browseLocal}</span>
          </SpotlightButton>
        </div>
      </SpotlightCard>

      <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-5">
        {apps.map((item) => {
          const isResolving = resolvingId === item.id;
          const isInstalling = installingId === item.id;
          const dl =
            activeDownload && activeDownload.task_id === `apk_${item.id}`
              ? activeDownload
              : null;
          const guide = lang === "es" ? item.guide_es : item.guide_en;

          return (
            <SpotlightCard key={item.id} tone={item.is_launcher ? "emerald" : "default"} className="flex flex-col h-full">
              <div className="flex flex-col h-full justify-between gap-3">
                <div className="space-y-2">
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2 min-w-0">
                      <Package className="w-4 h-4 text-orange-400 shrink-0" />
                      <h3 className="text-sm font-semibold text-zinc-100 truncate">{item.name}</h3>
                    </div>
                    <span className="text-[10px] font-mono px-2 py-0.5 rounded bg-white/[0.06] text-zinc-400 shrink-0">
                      {item.is_launcher ? "LAUNCHER" : item.category.toUpperCase()}
                    </span>
                  </div>
                  <div className="text-[11px] font-mono text-zinc-500 truncate">{item.package_id}</div>
                  <p className="text-xs text-zinc-300 leading-relaxed">
                    {lang === "es" ? item.description_es : item.description_en}
                  </p>
                  {guide && (
                    <div className="flex items-start gap-1.5 rounded-lg border border-sky-400/20 bg-sky-500/10 p-2 text-[11px] text-sky-100">
                      <Info className="w-3.5 h-3.5 text-sky-300 shrink-0 mt-0.5" />
                      <span>{guide}</span>
                    </div>
                  )}
                </div>

                <div className="space-y-2 pt-2 border-t border-white/[0.06]">
                  {dl && dl.status === "downloading" && (
                    <div className="space-y-1">
                      <div className="flex justify-between text-[10px] font-mono text-orange-200">
                        <span>{formatBytes(dl.downloaded_bytes)}</span>
                        <span>{dl.percent !== null ? `${Math.round(dl.percent)}%` : "..."}</span>
                      </div>
                      <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                        <div
                          className="h-full bg-orange-400 transition-all duration-150"
                          style={{ width: `${dl.percent ?? 20}%` }}
                        />
                      </div>
                    </div>
                  )}

                  <div className="flex items-center gap-2">
                    <SpotlightButton
                      size="sm"
                      variant="primary"
                      className="flex-1"
                      disabled={isResolving || isInstalling || status.state !== "adb"}
                      onClick={() => handleResolveApp(item)}
                    >
                      <DownloadCloud className="w-3.5 h-3.5" />
                      <span>
                        {isResolving
                          ? t.resolving
                          : isInstalling
                            ? t.installing
                            : t.autoInstall}
                      </span>
                    </SpotlightButton>
                    <SpotlightButton
                      size="sm"
                      variant="neutral"
                      title={t.officialLink}
                      onClick={() => openExternalUrl(item.official_url)}
                    >
                      <ExternalLink className="w-3.5 h-3.5" />
                    </SpotlightButton>
                  </div>
                </div>
              </div>
            </SpotlightCard>
          );
        })}
      </div>

      {confirmRelease && (
        <div className="fixed inset-0 z-50 bg-black/65 backdrop-blur-sm flex items-center justify-center p-4">
          <SpotlightCard tone="ember" className="w-full max-w-md bg-zinc-900/95 border-white/15">
            <h3 className="text-sm font-semibold text-white mb-3">{t.confirmTitle}</h3>
            <div className="space-y-2 text-xs mb-4">
              <div className="flex justify-between gap-2">
                <span className="text-zinc-400">App</span>
                <span className="font-semibold text-zinc-100">{confirmRelease.name}</span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-zinc-400">{t.confirmSource}</span>
                <span className="font-mono text-zinc-300">{confirmRelease.source_label}</span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-zinc-400">{t.confirmVersion}</span>
                <span className="font-mono text-emerald-300">{confirmRelease.version}</span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-zinc-400">{t.confirmFile}</span>
                <span className="font-mono text-zinc-300 truncate max-w-[230px]">
                  {confirmRelease.file_name}
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-zinc-400">{t.confirmSize}</span>
                <span className="font-mono text-zinc-200">
                  {confirmRelease.size_bytes
                    ? formatBytes(confirmRelease.size_bytes)
                    : t.confirmUnknownSize}
                </span>
              </div>
            </div>
            <div className="flex justify-end gap-2">
              <SpotlightButton size="sm" onClick={() => setConfirmRelease(null)}>
                {t.cancel}
              </SpotlightButton>
              <SpotlightButton size="sm" variant="primary" onClick={handleConfirmInstall}>
                {t.proceed}
              </SpotlightButton>
            </div>
          </SpotlightCard>
        </div>
      )}
    </div>
  );
};
