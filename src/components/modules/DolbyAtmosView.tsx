import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  FolderOpen,
  Power,
  RefreshCw,
  Search,
  Settings,
  Smartphone,
  Upload,
  Volume2,
  VolumeX,
  Wrench,
} from "lucide-react";
import { UI_TEXT } from "../../i18n/translations";
import type {
  AudioFxStatus,
  DeviceStatus,
  DolbyZipInspection,
  Lang,
  OperationProgress,
  ProfilesBundle,
} from "../../types";
import { api, formatBytes, openExternalUrl, pickFile } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";
import { SpotlightCard } from "../spotlight/SpotlightCard";

const DEFAULT_RASPITE_XDA_URL =
  "https://xdaforums.com/t/rom-17-official-lineageos-24-0-for-amazon-fire-hd-8-hd-8-plus-12th-gen-2022-2024-raspite.4809791/";

interface DolbyAtmosViewProps {
  status: DeviceStatus;
  profiles: ProfilesBundle | null;
  lang: Lang;
  activeOp: OperationProgress | null;
  onRefreshDevice: () => void;
  onNotice: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const DolbyAtmosView: React.FC<DolbyAtmosViewProps> = ({
  status,
  profiles,
  lang,
  activeOp,
  onRefreshDevice,
  onNotice,
}) => {
  const t = UI_TEXT[lang].audio;

  const raspiteProfile = profiles?.devices.devices.find((d) => d.codename === "raspite");
  const matchedCodename =
    status.matched_profile && status.matched_profile.codename !== "generic"
      ? status.matched_profile.codename
      : "raspite";
  const xdaUrl =
    status.matched_profile?.rom_recommendations.xda_thread_url ||
    raspiteProfile?.rom_recommendations.xda_thread_url ||
    DEFAULT_RASPITE_XDA_URL;

  const [zipMode, setZipMode] = useState<"install" | "uninstall">("install");
  const [selectedZip, setSelectedZip] = useState<DolbyZipInspection | null>(null);
  const [downloadsList, setDownloadsList] = useState<DolbyZipInspection[] | null>(null);
  const [scanningDownloads, setScanningDownloads] = useState(false);

  const [rebootBusy, setRebootBusy] = useState(false);
  const [waitingRecovery, setWaitingRecovery] = useState(false);
  const [waitingSideload, setWaitingSideload] = useState(false);
  const [sideloading, setSideloading] = useState(false);

  const [audioFx, setAudioFx] = useState<AudioFxStatus | null>(null);
  const [audioFxBusy, setAudioFxBusy] = useState(false);
  const [showNoRoot, setShowNoRoot] = useState(false);

  const canRebootToRecovery =
    status.state === "adb" || status.state === "fastboot" || status.state === "recovery";
  const canRebootNormal =
    status.state === "adb" || status.state === "recovery" || status.state === "fastboot";
  const isSideload = status.state === "sideload";
  const isRecoveryOrSideload = status.state === "recovery" || status.state === "sideload";

  const inspectAndSelect = async (path: string) => {
    try {
      const info = await api.inspectDolbyZip(path, matchedCodename);
      setSelectedZip(info);
      setZipMode(info.is_uninstaller ? "uninstall" : "install");
      if (!info.ok && info.warning) {
        onNotice(info.warning, "error");
      } else {
        onNotice(`${info.file_name} (${formatBytes(info.size_bytes)})`, "success");
      }
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const handleBrowseZip = async () => {
    const file = await pickFile([{ name: "Dolby Atmos ZIP", extensions: ["zip"] }]);
    if (file) {
      await inspectAndSelect(file);
    }
  };

  const handleScanDownloads = async () => {
    setScanningDownloads(true);
    try {
      const found = await api.scanDownloadsForDolbyZips(matchedCodename);
      setDownloadsList(found);
      if (found.length === 0) {
        onNotice(t.downloadsEmpty, "info");
      } else {
        const preferred = found.find((item) =>
          zipMode === "uninstall" ? item.is_uninstaller : !item.is_uninstaller,
        );
        if (preferred && !selectedZip) {
          setSelectedZip(preferred);
        }
        onNotice(`${t.downloadsFoundTitle}: ${found.length}`, "success");
      }
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setScanningDownloads(false);
    }
  };

  const handleReboot = async (mode: "normal" | "recovery" | "shutdown") => {
    if (mode === "shutdown" && !window.confirm(t.powerOffConfirm)) return;
    setRebootBusy(true);
    try {
      const res = await api.rebootDevice(mode);
      onNotice(res.message || `Command sent: ${mode}`, res.ok ? "success" : "error");
      window.setTimeout(() => onRefreshDevice(), 1500);
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setRebootBusy(false);
    }
  };

  const handleWaitMode = async (target: "any" | "sideload") => {
    if (target === "sideload") {
      setWaitingSideload(true);
    } else {
      setWaitingRecovery(true);
    }
    try {
      const detected = await api.waitForRecoveryOrSideload(target, 90);
      if (detected) {
        onNotice(`Device detected in ${detected.toUpperCase()} mode.`, "success");
      } else {
        onNotice(
          lang === "es"
            ? "Tiempo agotado esperando el modo Recovery / Sideload."
            : "Timed out waiting for Recovery / Sideload mode.",
          "error",
        );
      }
      onRefreshDevice();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setWaitingRecovery(false);
      setWaitingSideload(false);
    }
  };

  const handleSideloadDolby = async () => {
    if (!selectedZip) return;
    if (selectedZip.matches_device === false) {
      onNotice(t.wrongDeviceBlocked, "error");
      return;
    }
    setSideloading(true);
    try {
      const res = await api.adbSideloadZip(selectedZip.path);
      onNotice(res.message, res.ok ? "success" : "error");
      onRefreshDevice();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setSideloading(false);
    }
  };

  const checkAudioFx = async () => {
    setAudioFxBusy(true);
    try {
      const info = await api.getAudioFxStatus();
      setAudioFx(info);
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setAudioFxBusy(false);
    }
  };

  useEffect(() => {
    if (status.state === "adb" && audioFx === null) {
      void api
        .getAudioFxStatus()
        .then(setAudioFx)
        .catch(() => {});
    }
  }, [status.state, audioFx]);

  const handleToggleAudioFx = async (enable: boolean) => {
    setAudioFxBusy(true);
    try {
      const res = await api.setAudioFxEnabled(enable);
      onNotice(res.message || (enable ? "AudioFX enabled." : "AudioFX disabled."), res.ok ? "success" : "error");
      await checkAudioFx();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setAudioFxBusy(false);
    }
  };

  const handleOpenSoundSettings = async () => {
    try {
      const res = await api.openSoundSettings();
      onNotice(
        res.ok
          ? lang === "es"
            ? "Ajustes de sonido abiertos en la tablet."
            : "Sound settings opened on tablet."
          : res.message,
        res.ok ? "success" : "error",
      );
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const sideloadPercent =
    activeOp && activeOp.operation === "sideload" ? (activeOp.percent ?? 0) : null;

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold tracking-tight text-white flex items-center gap-2">
            <Volume2 className="w-5 h-5 text-orange-400" />
            {t.title}
          </h2>
          <p className="text-xs text-zinc-400 mt-0.5">{t.subtitle}</p>
        </div>
        <span
          className={`px-2.5 py-1 rounded-full text-[11px] font-mono border ${
            isSideload
              ? "border-cyan-400/35 bg-cyan-500/15 text-cyan-200"
              : status.state === "recovery"
                ? "border-sky-400/35 bg-sky-500/15 text-sky-200"
                : status.state === "adb"
                  ? "border-emerald-400/35 bg-emerald-500/15 text-emerald-200"
                  : "border-white/15 bg-white/[0.04] text-zinc-300"
          }`}
        >
          {status.state.toUpperCase()} · {matchedCodename}
        </span>
      </div>

      <SpotlightCard tone="sky" className="space-y-2.5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="space-y-1 max-w-3xl">
            <h3 className="text-sm font-semibold text-white">{t.bannerTitle}</h3>
            <p className="text-xs text-zinc-300 leading-relaxed">{t.bannerDesc}</p>
          </div>
          <SpotlightButton
            variant="primary"
            size="sm"
            onClick={() => openExternalUrl(xdaUrl)}
            className="shrink-0"
          >
            <ExternalLink className="w-3.5 h-3.5" />
            <span>{t.openXda}</span>
          </SpotlightButton>
        </div>
        <p className="text-[11px] text-sky-200/90 border-t border-white/[0.08] pt-2">
          {t.nightlyHint}
        </p>
      </SpotlightCard>

      <SpotlightCard tone="ember" className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-sm font-semibold text-white">{t.step1Title}</h3>
          <div className="flex items-center gap-1.5 text-xs">
            <button
              type="button"
              onClick={() => setZipMode("install")}
              className={`px-2.5 py-1 rounded-lg border cursor-pointer ${
                zipMode === "install"
                  ? "border-orange-400/45 bg-orange-500/15 text-orange-200"
                  : "border-white/[0.08] bg-white/[0.03] text-zinc-400 hover:text-zinc-200"
              }`}
            >
              {t.modeInstall}
            </button>
            <button
              type="button"
              onClick={() => setZipMode("uninstall")}
              className={`px-2.5 py-1 rounded-lg border cursor-pointer ${
                zipMode === "uninstall"
                  ? "border-rose-400/45 bg-rose-500/15 text-rose-200"
                  : "border-white/[0.08] bg-white/[0.03] text-zinc-400 hover:text-zinc-200"
              }`}
            >
              {t.modeUninstall}
            </button>
          </div>
        </div>

        <p className="text-xs text-zinc-400">{t.step1Desc}</p>

        <div className="flex flex-wrap items-center gap-2.5">
          <SpotlightButton size="sm" variant="primary" onClick={() => openExternalUrl(xdaUrl)}>
            <ExternalLink className="w-3.5 h-3.5" />
            <span>{t.openXda}</span>
          </SpotlightButton>
          <SpotlightButton size="sm" onClick={handleScanDownloads} disabled={scanningDownloads}>
            <Search className="w-3.5 h-3.5" />
            <span>{scanningDownloads ? t.scanningDownloads : t.scanDownloads}</span>
          </SpotlightButton>
          <SpotlightButton size="sm" onClick={handleBrowseZip}>
            <FolderOpen className="w-3.5 h-3.5" />
            <span>{t.browseZip}</span>
          </SpotlightButton>
        </div>

        {downloadsList && downloadsList.length > 0 && (
          <div className="space-y-1.5 pt-1">
            <div className="text-[11px] font-medium text-zinc-300">{t.downloadsFoundTitle}</div>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
              {downloadsList.map((item) => {
                const isSelected = selectedZip?.path === item.path;
                return (
                  <button
                    key={item.path}
                    type="button"
                    onClick={() => {
                      setSelectedZip(item);
                      setZipMode(item.is_uninstaller ? "uninstall" : "install");
                    }}
                    className={`text-left rounded-lg border px-3 py-2 text-xs transition-colors cursor-pointer ${
                      isSelected
                        ? "border-orange-400/60 bg-orange-500/12 text-zinc-100"
                        : item.matches_device === false
                          ? "border-rose-400/30 bg-rose-500/8 text-rose-100 hover:bg-rose-500/14"
                          : "border-white/[0.08] bg-black/25 text-zinc-300 hover:bg-white/[0.05]"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="font-mono font-medium truncate">{item.file_name}</span>
                      <span
                        className={`text-[10px] font-mono px-1.5 py-0.5 rounded shrink-0 ${
                          item.is_uninstaller
                            ? "bg-rose-500/20 text-rose-200"
                            : "bg-emerald-500/20 text-emerald-200"
                        }`}
                      >
                        {item.is_uninstaller ? t.uninstallerTag : t.installerTag}
                      </span>
                    </div>
                    <div className="text-[10px] font-mono text-zinc-400 mt-1 flex items-center gap-2">
                      <span>{formatBytes(item.size_bytes)}</span>
                      {item.sha256_prefix && <span>sha256:{item.sha256_prefix}</span>}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {selectedZip && (
          <div
            className={`rounded-lg border p-3 text-xs space-y-1 ${
              selectedZip.ok
                ? "border-emerald-400/30 bg-emerald-500/10 text-emerald-100"
                : "border-rose-400/35 bg-rose-500/10 text-rose-100"
            }`}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-mono font-semibold truncate">{selectedZip.file_name}</span>
              <span className="font-mono text-[11px] opacity-90">
                {formatBytes(selectedZip.size_bytes)}
                {selectedZip.sha256_prefix ? ` · sha256:${selectedZip.sha256_prefix}` : ""}
              </span>
            </div>
            <div className="font-mono text-[11px] opacity-75 truncate" title={selectedZip.path}>
              {selectedZip.path}
            </div>
            {selectedZip.warning && (
              <div className="flex items-start gap-2 pt-1 text-amber-100">
                <AlertTriangle className="w-3.5 h-3.5 shrink-0 mt-0.5 text-amber-300" />
                <span>{selectedZip.warning}</span>
              </div>
            )}
          </div>
        )}
      </SpotlightCard>

      <SpotlightCard className="space-y-4">
        <div>
          <h3 className="text-sm font-semibold text-white">{t.step2Title}</h3>
          <p className="text-xs text-zinc-400 mt-0.5">{t.step2Desc}</p>
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
          <div className="rounded-xl border border-sky-400/20 bg-sky-500/[0.06] p-3.5 space-y-3">
            <div className="flex items-center gap-2 text-xs font-semibold text-sky-100">
              <Wrench className="w-4 h-4 text-sky-300" />
              <span>{t.methodAdbTitle}</span>
            </div>
            <p className="text-xs text-zinc-300 leading-relaxed">{t.methodAdbDesc}</p>
            <div className="flex flex-wrap gap-2">
              <SpotlightButton
                size="sm"
                variant="primary"
                disabled={!canRebootToRecovery || rebootBusy || status.usb_busy}
                onClick={() => handleReboot("recovery")}
              >
                <Wrench className="w-3.5 h-3.5" />
                <span>{t.rebootRecoveryBtn}</span>
              </SpotlightButton>
              <SpotlightButton
                size="sm"
                disabled={waitingRecovery || isRecoveryOrSideload}
                onClick={() => handleWaitMode("any")}
              >
                <RefreshCw className={`w-3.5 h-3.5 ${waitingRecovery ? "animate-spin" : ""}`} />
                <span>{waitingRecovery ? t.waitingRecovery : t.waitRecoveryBtn}</span>
              </SpotlightButton>
            </div>
          </div>

          <div className="rounded-xl border border-amber-400/20 bg-amber-500/[0.06] p-3.5 space-y-3">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-semibold text-amber-100">
                <Smartphone className="w-4 h-4 text-amber-300" />
                <span>{t.methodButtonsTitle}</span>
              </div>
              <SpotlightButton
                size="sm"
                variant="danger"
                disabled={status.state !== "adb" || rebootBusy || status.usb_busy}
                onClick={() => handleReboot("shutdown")}
              >
                <Power className="w-3.5 h-3.5" />
                <span>{t.powerOffBtn}</span>
              </SpotlightButton>
            </div>
            <p className="text-xs text-zinc-300 leading-relaxed">{t.methodButtonsDesc}</p>
            <ol className="space-y-1.5 text-xs text-zinc-200 list-decimal list-inside">
              <li>{t.btnStep1}</li>
              <li>{t.btnStep2}</li>
              <li>{t.btnStep3}</li>
              <li>{t.btnStep4}</li>
            </ol>
          </div>
        </div>
      </SpotlightCard>

      <SpotlightCard tone={isSideload ? "emerald" : "sky"} className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-sm font-semibold text-white">{t.step3Title}</h3>
          <span
            className={`px-2.5 py-0.5 rounded-full text-[11px] font-mono border ${
              isSideload
                ? "border-emerald-400/35 bg-emerald-500/15 text-emerald-200"
                : "border-white/15 bg-white/[0.04] text-zinc-300"
            }`}
          >
            {isSideload ? t.sideloadReady : t.sideloadWaiting}
          </span>
        </div>

        <div className="text-xs text-zinc-200 font-medium">{t.step3Step1}</div>

        <div className="flex items-start gap-2 rounded-lg border border-amber-400/20 bg-amber-500/10 px-3 py-2 text-[11px] text-amber-100">
          <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5 text-amber-300" />
          <span>{t.step3SigWarning}</span>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          <SpotlightButton
            size="sm"
            disabled={waitingSideload || isSideload}
            onClick={() => handleWaitMode("sideload")}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${waitingSideload ? "animate-spin" : ""}`} />
            <span>{waitingSideload ? t.waitingSideload : t.waitSideloadBtn}</span>
          </SpotlightButton>

          <SpotlightButton
            size="sm"
            variant="primary"
            disabled={
              !selectedZip ||
              !selectedZip.ok ||
              !isSideload ||
              sideloading ||
              status.usb_busy
            }
            onClick={handleSideloadDolby}
          >
            <Upload className="w-3.5 h-3.5" />
            <span>{sideloading ? t.sideloading : t.sideloadBtn}</span>
          </SpotlightButton>
        </div>

        {sideloadPercent !== null && (
          <div className="space-y-1">
            <div className="flex justify-between text-[11px] font-mono text-sky-200">
              <span>{activeOp?.message}</span>
              <span>{Math.round(sideloadPercent)}%</span>
            </div>
            <div className="h-2 rounded-full bg-white/10 overflow-hidden">
              <div
                className="h-full bg-sky-400 transition-all duration-150"
                style={{ width: `${Math.min(100, sideloadPercent)}%` }}
              />
            </div>
          </div>
        )}
      </SpotlightCard>

      <SpotlightCard tone="emerald" className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-semibold text-white">{t.step4Title}</h3>
            <p className="text-xs text-zinc-400 mt-0.5">{t.step4Desc}</p>
          </div>
          <SpotlightButton
            size="sm"
            disabled={!canRebootNormal || rebootBusy || status.usb_busy}
            onClick={() => handleReboot("normal")}
          >
            <RefreshCw className="w-3.5 h-3.5" />
            <span>{t.rebootSystemBtn}</span>
          </SpotlightButton>
        </div>

        <div className="rounded-lg border border-white/[0.08] bg-black/25 p-3 flex flex-wrap items-center justify-between gap-3">
          <div className="space-y-1">
            <div className="text-xs font-semibold text-zinc-100 flex items-center gap-2">
              {audioFx?.installed && !audioFx.enabled ? (
                <CheckCircle2 className="w-4 h-4 text-emerald-400" />
              ) : (
                <VolumeX className="w-4 h-4 text-amber-300" />
              )}
              <span>{t.audioFxTitle}</span>
            </div>
            <div className="text-[11px] text-zinc-400">
              {audioFx === null
                ? status.state === "adb"
                  ? "..."
                  : lang === "es"
                    ? "Conecta la tablet encendida (ADB) para gestionar AudioFX."
                    : "Connect tablet booted into Android (ADB) to manage AudioFX."
                : !audioFx.installed
                  ? t.audioFxMissing
                  : audioFx.enabled
                    ? t.audioFxActive
                    : t.audioFxDisabled}
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2.5">
            <SpotlightButton
              size="sm"
              disabled={status.state !== "adb" || audioFxBusy}
              onClick={checkAudioFx}
            >
              <RefreshCw className={`w-3.5 h-3.5 ${audioFxBusy ? "animate-spin" : ""}`} />
              <span>{t.checkAudioFx}</span>
            </SpotlightButton>
            <SpotlightButton
              size="sm"
              variant="danger"
              disabled={status.state !== "adb" || audioFxBusy || audioFx?.installed === false}
              onClick={() => handleToggleAudioFx(false)}
            >
              <VolumeX className="w-3.5 h-3.5" />
              <span>{t.disableAudioFx}</span>
            </SpotlightButton>
            <SpotlightButton
              size="sm"
              disabled={status.state !== "adb" || audioFxBusy || audioFx?.installed === false}
              onClick={() => handleToggleAudioFx(true)}
            >
              <Volume2 className="w-3.5 h-3.5" />
              <span>{t.enableAudioFx}</span>
            </SpotlightButton>
            <SpotlightButton
              size="sm"
              variant="primary"
              disabled={status.state !== "adb"}
              onClick={handleOpenSoundSettings}
            >
              <Settings className="w-3.5 h-3.5" />
              <span>{t.openSoundSettings}</span>
            </SpotlightButton>
          </div>
        </div>

        <p className="text-[11px] text-emerald-200/90">{t.step4Tip}</p>
      </SpotlightCard>

      <SpotlightCard>
        <button
          type="button"
          onClick={() => setShowNoRoot((v) => !v)}
          className="w-full flex items-center justify-between text-left cursor-pointer"
        >
          <span className="text-sm font-semibold text-white">{t.noRootTitle}</span>
          {showNoRoot ? (
            <ChevronUp className="w-4 h-4 text-zinc-400" />
          ) : (
            <ChevronDown className="w-4 h-4 text-zinc-400" />
          )}
        </button>
        {showNoRoot && (
          <div className="mt-3 space-y-2.5 text-xs text-zinc-300">
            <div className="flex items-start gap-2 rounded-lg border border-rose-400/25 bg-rose-500/10 p-2.5 text-[11px] text-rose-100">
              <AlertTriangle className="w-4 h-4 shrink-0 mt-0.5 text-rose-300" />
              <span>{t.noRootCaution}</span>
            </div>
            <ul className="list-disc list-inside space-y-1.5 text-zinc-300">
              <li>{t.noRootItem1}</li>
              <li>{t.noRootItem2}</li>
              <li>{t.noRootItem3}</li>
              <li>{t.noRootItem4}</li>
            </ul>
          </div>
        )}
      </SpotlightCard>
    </div>
  );
};
