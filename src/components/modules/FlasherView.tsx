import React, { useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  FolderSearch,
  HardDriveDownload,
  Play,
  Stethoscope,
  Upload,
} from "lucide-react";
import { UI_TEXT } from "../../i18n/translations";
import type {
  DeviceStatus,
  Lang,
  ModuleId,
  OperationProgress,
  PartitionValidationItem,
} from "../../types";
import { api, formatBytes, pickFile, pickFolder } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";
import { SpotlightCard } from "../spotlight/SpotlightCard";

interface FlasherViewProps {
  status: DeviceStatus;
  lang: Lang;
  activeOp: OperationProgress | null;
  onNavigate: (id: ModuleId) => void;
  onRefreshDevice: () => void;
  onNotice: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const FlasherView: React.FC<FlasherViewProps> = ({
  status,
  lang,
  activeOp,
  onNavigate,
  onRefreshDevice,
  onNotice,
}) => {
  const t = UI_TEXT[lang].flasher;
  const [waitingFb, setWaitingFb] = useState(false);

  const [dtboPath, setDtboPath] = useState("");
  const [recoveryPath, setRecoveryPath] = useState("");
  const [vendorBootPath, setVendorBootPath] = useState("");
  const [rebootRecoveryAfter, setRebootRecoveryAfter] = useState(true);
  const [validations, setValidations] = useState<PartitionValidationItem[]>([]);
  const [flashing, setFlashing] = useState(false);

  const [checkFormatDone, setCheckFormatDone] = useState(false);
  const [checkApplyDone, setCheckApplyDone] = useState(false);
  const [romZipPath, setRomZipPath] = useState("");
  const [sideloading, setSideloading] = useState(false);
  const [addonChoice, setAddonChoice] = useState<"none" | "microg" | "gapps">("none");
  const [addonZipPath, setAddonZipPath] = useState("");

  const handleWaitFastboot = async () => {
    setWaitingFb(true);
    try {
      const serial = await api.waitForFastboot(60);
      if (serial) {
        onNotice(`Fastboot detected: ${serial}`, "success");
      } else {
        onNotice("Timed out waiting for fastboot. Check Driver Doctor.", "error");
      }
      onRefreshDevice();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setWaitingFb(false);
    }
  };

  const handleSelectFolder = async () => {
    const folder = await pickFolder();
    if (!folder) return;
    try {
      const scan = await api.scanImagesFolder(folder);
      if (scan.dtbo) setDtboPath(scan.dtbo);
      if (scan.recovery) setRecoveryPath(scan.recovery);
      if (scan.vendor_boot) setVendorBootPath(scan.vendor_boot);
      if (scan.rom_zip) setRomZipPath(scan.rom_zip);
      onNotice("Folder scanned for dtbo/recovery/vendor_boot and ROM ZIP.", "success");
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const handleValidate = async () => {
    if (!dtboPath || !recoveryPath || !vendorBootPath) {
      onNotice("Select dtbo.img, recovery.img, and vendor_boot.img first.", "error");
      return;
    }
    try {
      const items = await api.validatePartitionImages(dtboPath, recoveryPath, vendorBootPath);
      setValidations(items);
      const allOk = items.every((i) => i.exists && i.size_bytes > 0);
      onNotice(allOk ? "All 3 partition images validated." : "Some images need attention.", allOk ? "success" : "error");
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const handleFlash = async () => {
    setFlashing(true);
    try {
      const res = await api.flashBasePartitions(
        dtboPath,
        recoveryPath,
        vendorBootPath,
        rebootRecoveryAfter,
      );
      onNotice(res.message, res.ok ? "success" : "error");
      onRefreshDevice();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setFlashing(false);
    }
  };

  const handleSideload = async (zipPath: string) => {
    if (!zipPath) return;
    setSideloading(true);
    try {
      const res = await api.adbSideloadZip(zipPath);
      onNotice(res.message, res.ok ? "success" : "error");
      onRefreshDevice();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setSideloading(false);
    }
  };

  const sideloadPercent =
    activeOp && activeOp.operation === "sideload" ? (activeOp.percent ?? 0) : null;

  return (
    <div className="space-y-5">
      <div>
        <h2 className="text-lg font-semibold tracking-tight text-white">{t.title}</h2>
        <p className="text-xs text-zinc-400 mt-1">{t.subtitle}</p>
      </div>

      <SpotlightCard tone={status.state === "fastboot" ? "emerald" : "amber"} className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h3 className="text-sm font-semibold text-white">{t.stage1Title}</h3>
          <span
            className={`px-2.5 py-0.5 rounded-full text-[11px] font-mono border ${
              status.state === "fastboot"
                ? "border-emerald-400/35 bg-emerald-500/15 text-emerald-200"
                : "border-white/15 bg-white/[0.04] text-zinc-300"
            }`}
          >
            {status.state === "fastboot" ? "FASTBOOT READY" : `STATE: ${status.state.toUpperCase()}`}
          </span>
        </div>
        <div className="flex items-start gap-2.5 rounded-lg border border-amber-400/25 bg-amber-500/10 p-3.5 text-xs text-amber-100">
          <AlertTriangle className="w-4 h-4 text-amber-300 shrink-0 mt-0.5" />
          <p>{t.stage1Warning}</p>
        </div>
        <div className="flex flex-wrap items-center gap-3">
          <SpotlightButton variant="primary" onClick={handleWaitFastboot} disabled={waitingFb}>
            <Play className="w-3.5 h-3.5" />
            <span>{waitingFb ? t.waiting : t.waitFastboot}</span>
          </SpotlightButton>
          {status.state !== "fastboot" && (
            <SpotlightButton variant="neutral" onClick={() => onNavigate("drivers")}>
              <Stethoscope className="w-3.5 h-3.5" />
              <span>{lang === "es" ? "Doctor de Drivers Fastboot" : "Fastboot Driver Doctor"}</span>
            </SpotlightButton>
          )}
        </div>
      </SpotlightCard>

      <SpotlightCard tone="ember" className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h3 className="text-sm font-semibold text-white flex items-center gap-2">
            <HardDriveDownload className="w-4 h-4 text-orange-400" />
            {t.stage2Title}
          </h3>
          <div className="flex items-center gap-2.5">
            <SpotlightButton size="sm" onClick={handleSelectFolder}>
              <FolderSearch className="w-3.5 h-3.5" />
              <span>{t.selectFolder}</span>
            </SpotlightButton>
            <SpotlightButton
              size="sm"
              onClick={handleValidate}
              disabled={!dtboPath || !recoveryPath || !vendorBootPath}
            >
              {t.validateImages}
            </SpotlightButton>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5 text-xs">
          {[
            { label: "dtbo.img", val: dtboPath, set: setDtboPath },
            { label: "recovery.img", val: recoveryPath, set: setRecoveryPath },
            { label: "vendor_boot.img", val: vendorBootPath, set: setVendorBootPath },
          ].map((slot) => (
            <div
              key={slot.label}
              className="rounded-lg border border-white/[0.08] bg-black/25 p-2.5 space-y-2"
            >
              <div className="flex items-center justify-between">
                <span className="font-mono font-semibold text-zinc-200">{slot.label}</span>
                <SpotlightButton
                  size="sm"
                  onClick={async () => {
                    const p = await pickFile([{ name: "IMG", extensions: ["img"] }]);
                    if (p) slot.set(p);
                  }}
                  className="py-1 px-2 text-[11px]"
                >
                  {lang === "es" ? "Elegir" : "Browse"}
                </SpotlightButton>
              </div>
              <div className="font-mono text-[11px] text-zinc-400 truncate" title={slot.val}>
                {slot.val || "--"}
              </div>
            </div>
          ))}
        </div>

        {validations.length > 0 && (
          <div className="grid grid-cols-1 md:grid-cols-3 gap-2 text-[11px] font-mono">
            {validations.map((item) => (
              <div
                key={item.partition}
                className={`rounded-lg border px-2.5 py-2 ${
                  item.exists && item.name_matches
                    ? "border-emerald-400/25 bg-emerald-500/10 text-emerald-200"
                    : "border-amber-400/25 bg-amber-500/10 text-amber-200"
                }`}
              >
                <div className="font-semibold">
                  {item.partition}: {formatBytes(item.size_bytes)}
                </div>
                <div className="opacity-80">{item.sha256_prefix ? `sha256:${item.sha256_prefix}` : item.message}</div>
              </div>
            ))}
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
          <label className="inline-flex items-center gap-2 text-xs text-zinc-300 cursor-pointer">
            <input
              type="checkbox"
              checked={rebootRecoveryAfter}
              onChange={(e) => setRebootRecoveryAfter(e.target.checked)}
              className="accent-orange-500"
            />
            <span>{t.rebootRecoveryAfter}</span>
          </label>
          <SpotlightButton
            variant="primary"
            disabled={
              flashing ||
              status.state !== "fastboot" ||
              !dtboPath ||
              !recoveryPath ||
              !vendorBootPath
            }
            onClick={handleFlash}
          >
            <HardDriveDownload className="w-3.5 h-3.5" />
            <span>{flashing ? t.flashing : t.flashAll}</span>
          </SpotlightButton>
        </div>
      </SpotlightCard>

      <SpotlightCard tone="sky" className="space-y-3">
        <h3 className="text-sm font-semibold text-white">{t.stage3Title}</h3>

        <div className="space-y-2 text-xs">
          <label className="flex items-center gap-2 text-zinc-200 cursor-pointer">
            <input
              type="checkbox"
              checked={checkFormatDone}
              onChange={(e) => setCheckFormatDone(e.target.checked)}
              className="accent-sky-400"
            />
            <span>{t.checkFormat}</span>
          </label>
          <label className="flex items-center gap-2 text-zinc-200 cursor-pointer">
            <input
              type="checkbox"
              checked={checkApplyDone}
              onChange={(e) => setCheckApplyDone(e.target.checked)}
              className="accent-sky-400"
            />
            <span>{t.checkApply}</span>
          </label>
        </div>

        <div className="rounded-lg border border-sky-400/20 bg-sky-500/10 px-3 py-2 text-[11px] text-sky-100">
          {t.note47}
        </div>

        <div className="rounded-lg border border-white/[0.08] bg-black/25 p-3 flex flex-wrap items-center justify-between gap-2">
          <span className="font-mono text-xs text-zinc-300 truncate max-w-md">
            {romZipPath || "lineage-*.zip"}
          </span>
          <div className="flex items-center gap-2">
            <SpotlightButton
              size="sm"
              onClick={async () => {
                const p = await pickFile([{ name: "ZIP", extensions: ["zip"] }]);
                if (p) setRomZipPath(p);
              }}
            >
              {t.selectRomZip}
            </SpotlightButton>
            <SpotlightButton
              size="sm"
              variant="primary"
              disabled={
                !romZipPath ||
                sideloading ||
                !checkFormatDone ||
                !checkApplyDone ||
                status.state !== "sideload"
              }
              onClick={() => handleSideload(romZipPath)}
            >
              <Upload className="w-3.5 h-3.5" />
              <span>{t.sideloadRom}</span>
            </SpotlightButton>
          </div>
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

        <div className="pt-2 border-t border-white/[0.07] space-y-2.5">
          <div className="text-xs font-medium text-zinc-200">{t.addonTitle}</div>
          <div className="flex flex-wrap gap-2 text-xs">
            {(
              [
                { id: "none", label: t.addonNone },
                { id: "microg", label: t.addonMicrog },
                { id: "gapps", label: t.addonGapps },
              ] as const
            ).map((opt) => (
              <button
                key={opt.id}
                type="button"
                onClick={() => setAddonChoice(opt.id)}
                className={`px-3 py-1.5 rounded-lg border cursor-pointer ${
                  addonChoice === opt.id
                    ? "border-orange-400/45 bg-orange-500/15 text-orange-200"
                    : "border-white/[0.08] bg-white/[0.03] text-zinc-400 hover:text-zinc-200"
                }`}
              >
                {addonChoice === opt.id && (
                  <CheckCircle2 className="w-3 h-3 inline mr-1.5 text-orange-300" />
                )}
                {opt.label}
              </button>
            ))}
          </div>

          {addonChoice !== "none" && (
            <div className="space-y-2">
              <div className="text-[11px] text-amber-200 bg-amber-500/10 border border-amber-400/20 rounded-lg px-3 py-2">
                {t.sigNotice}
              </div>
              <div className="rounded-lg border border-white/[0.08] bg-black/25 p-2.5 flex flex-wrap items-center justify-between gap-2">
                <span className="font-mono text-xs text-zinc-300 truncate max-w-md">
                  {addonZipPath || `${addonChoice}.zip`}
                </span>
                <div className="flex items-center gap-2">
                  <SpotlightButton
                    size="sm"
                    onClick={async () => {
                      const p = await pickFile([{ name: "ZIP", extensions: ["zip"] }]);
                      if (p) setAddonZipPath(p);
                    }}
                  >
                    {t.selectAddonZip}
                  </SpotlightButton>
                  <SpotlightButton
                    size="sm"
                    variant="primary"
                    disabled={!addonZipPath || sideloading || status.state !== "sideload"}
                    onClick={() => handleSideload(addonZipPath)}
                  >
                    <Upload className="w-3.5 h-3.5" />
                    <span>{t.sideloadAddon}</span>
                  </SpotlightButton>
                </div>
              </div>
            </div>
          )}
        </div>
      </SpotlightCard>
    </div>
  );
};
