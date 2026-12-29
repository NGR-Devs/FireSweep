import React, { useState } from "react";
import {
  CheckCircle2,
  Cpu,
  Download,
  Power,
  RotateCcw,
  Shield,
  Stethoscope,
  Terminal,
  Volume2,
  Wrench,
  XCircle,
} from "lucide-react";
import { UI_TEXT } from "../../i18n/translations";
import type { DeviceStatus, Lang, ModuleId, ToolsStatus } from "../../types";
import { api } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";
import { SpotlightCard } from "../spotlight/SpotlightCard";

interface DashboardViewProps {
  status: DeviceStatus;
  tools: ToolsStatus | null;
  lang: Lang;
  onNavigate: (id: ModuleId) => void;
  onEnsureTools: (force?: boolean) => void;
  toolsBusy: boolean;
  onNotice: (msg: string, tone?: "info" | "success" | "error") => void;
}

const CAP_LABELS: Record<Lang, Record<string, string>> = {
  es: {
    adb_debloat: "Debloat ADB",
    ad_removal: "Quitar anuncios",
    launcher_swap: "Cambio launcher",
    ota_block: "Bloqueo OTA",
    sideload_store: "Tienda Sideload",
    driver_doctor: "Doctor de Drivers",
    wacown_temp_root: "Root wacown",
    bootloader_unlock: "Unlock bootloader",
    custom_recovery: "Recovery TWRP",
    custom_rom: "ROM LineageOS",
  },
  en: {
    adb_debloat: "ADB Debloat",
    ad_removal: "Ad removal",
    launcher_swap: "Launcher swap",
    ota_block: "OTA block",
    sideload_store: "Sideload Store",
    driver_doctor: "Driver Doctor",
    wacown_temp_root: "wacown Root",
    bootloader_unlock: "Bootloader unlock",
    custom_recovery: "TWRP Recovery",
    custom_rom: "LineageOS ROM",
  },
};

export const DashboardView: React.FC<DashboardViewProps> = ({
  status,
  tools,
  lang,
  onNavigate,
  onEnsureTools,
  toolsBusy,
  onNotice,
}) => {
  const t = UI_TEXT[lang].dashboard;
  const [rebootBusy, setRebootBusy] = useState(false);

  const canReboot =
    status.state === "adb" || status.state === "recovery" || status.state === "fastboot";
  const profile = status.matched_profile;

  const propRows = [
    { key: "ro.product.device", value: status.props.device },
    { key: "ro.product.model", value: status.props.model },
    { key: "ro.product.name", value: status.props.name },
    { key: "ro.build.version.name", value: status.props.fire_os_version },
    { key: "ro.build.display.id", value: status.props.display_id },
    { key: "ro.build.version.release", value: status.props.android_version },
    { key: "ro.build.version.incremental", value: status.props.incremental },
  ];

  const handleReboot = async (mode: "normal" | "recovery" | "bootloader" | "shutdown") => {
    if (mode === "shutdown" && !window.confirm(t.shutdownConfirm)) return;
    setRebootBusy(true);
    try {
      const res = await api.rebootDevice(mode);
      onNotice(res.message || `Command sent: ${mode}`, res.ok ? "success" : "error");
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setRebootBusy(false);
    }
  };

  const tierColors: Record<string, string> = {
    full: "bg-emerald-500/15 text-emerald-300 border-emerald-400/30",
    partial: "bg-sky-500/15 text-sky-300 border-sky-400/30",
    basic: "bg-amber-500/15 text-amber-200 border-amber-400/30",
    generic: "bg-zinc-500/15 text-zinc-300 border-white/15",
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold tracking-tight text-white">{t.title}</h2>
          <p className="text-xs text-zinc-400 mt-0.5">{t.subtitle}</p>
        </div>
        {status.state === "disconnected" && (
          <SpotlightButton variant="primary" size="sm" onClick={() => onNavigate("drivers")}>
            <Stethoscope className="w-3.5 h-3.5" />
            <span>{t.goDrivers}</span>
          </SpotlightButton>
        )}
      </div>

      {status.state === "disconnected" && (
        <SpotlightCard tone="amber" className="border-amber-400/20">
          <div className="flex items-center justify-between gap-3 flex-wrap">
            <div className="flex items-center gap-3">
              <Stethoscope className="w-5 h-5 text-amber-300 shrink-0" />
              <p className="text-xs text-zinc-200">{t.noDeviceHint}</p>
            </div>
            <SpotlightButton variant="neutral" size="sm" onClick={() => onNavigate("drivers")}>
              {t.goDrivers}
            </SpotlightButton>
          </div>
        </SpotlightCard>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
        <SpotlightCard tone="ember" className="lg:col-span-7">
          <div className="flex items-center justify-between gap-2 mb-3">
            <div className="flex items-center gap-2">
              <Shield className="w-4 h-4 text-orange-400" />
              <h3 className="text-sm font-medium text-white">{t.recommendationTitle}</h3>
            </div>
            {profile && (
              <span
                className={`text-[11px] font-mono px-2 py-0.5 rounded-full border ${
                  tierColors[profile.support_tier] ?? tierColors.generic
                }`}
              >
                {t.supportTier}: {profile.support_tier.toUpperCase()}
              </span>
            )}
          </div>

          {profile ? (
            <div className="space-y-3 text-xs">
              <div>
                <div className="text-base font-semibold text-zinc-100">{profile.name}</div>
                <div className="text-zinc-400 mt-0.5">
                  Codename: <span className="font-mono text-orange-300">{profile.codename}</span> ·
                  SoC: <span className="text-zinc-200">{profile.soc}</span> · Kernel:{" "}
                  <span className="font-mono text-zinc-200">{profile.kernel_series}</span>
                </div>
              </div>

              <div className="rounded-lg border border-white/[0.07] bg-black/25 p-3 space-y-1.5">
                {profile.exploit_info.temp_root_name && (
                  <div className="flex justify-between gap-2">
                    <span className="text-zinc-400">Temp Root</span>
                    <span className="font-mono text-zinc-100">
                      {profile.exploit_info.temp_root_name}
                    </span>
                  </div>
                )}
                {profile.exploit_info.unlock_name && (
                  <div className="flex justify-between gap-2">
                    <span className="text-zinc-400">Unlock Exploit</span>
                    <span className="font-mono text-zinc-100">
                      {profile.exploit_info.unlock_name}
                    </span>
                  </div>
                )}
                {profile.rom_recommendations.primary_rom && (
                  <div className="flex justify-between gap-2">
                    <span className="text-zinc-400">ROM</span>
                    <span className="font-mono text-emerald-300">
                      {profile.rom_recommendations.primary_rom}
                    </span>
                  </div>
                )}
                {profile.rom_recommendations.partitions.length > 0 && (
                  <div className="flex justify-between gap-2">
                    <span className="text-zinc-400">{lang === "es" ? "Particiones" : "Partitions"}</span>
                    <span className="font-mono text-zinc-200">
                      {profile.rom_recommendations.partitions.join(", ")}
                    </span>
                  </div>
                )}
                <p className="text-zinc-400 pt-1 border-t border-white/[0.06]">
                  {profile.exploit_info.notes}
                </p>
                <p className="text-zinc-500 text-[11px]">
                  {profile.rom_recommendations.download_hint}
                </p>
              </div>
            </div>
          ) : (
            <div className="text-xs text-zinc-400 py-6">
              {t.noDeviceHint}
            </div>
          )}
        </SpotlightCard>

        <SpotlightCard tone="sky" className="lg:col-span-5">
          <div className="flex items-center gap-2 mb-3">
            <RotateCcw className="w-4 h-4 text-sky-400" />
            <h3 className="text-sm font-medium text-white">{t.rebootTitle}</h3>
          </div>
          <div className="grid grid-cols-2 gap-2.5">
            <SpotlightButton
              disabled={!canReboot || rebootBusy || status.usb_busy}
              onClick={() => handleReboot("normal")}
              className="justify-start py-3"
            >
              <RotateCcw className="w-3.5 h-3.5 text-zinc-300" />
              <span>{t.rebootNormal}</span>
            </SpotlightButton>
            <SpotlightButton
              disabled={!canReboot || rebootBusy || status.usb_busy}
              onClick={() => handleReboot("recovery")}
              className="justify-start py-3"
            >
              <Wrench className="w-3.5 h-3.5 text-sky-300" />
              <span>{t.rebootRecovery}</span>
            </SpotlightButton>
            <SpotlightButton
              disabled={!canReboot || rebootBusy || status.usb_busy}
              onClick={() => handleReboot("bootloader")}
              className="justify-start py-3"
            >
              <Terminal className="w-3.5 h-3.5 text-orange-300" />
              <span>{t.rebootBootloader}</span>
            </SpotlightButton>
            <SpotlightButton
              variant="danger"
              disabled={status.state !== "adb" || rebootBusy || status.usb_busy}
              onClick={() => handleReboot("shutdown")}
              className="justify-start py-3"
            >
              <Power className="w-3.5 h-3.5" />
              <span>{t.shutdown}</span>
            </SpotlightButton>
          </div>
          <div className="mt-3 pt-3 border-t border-white/[0.07]">
            <SpotlightButton
              size="sm"
              className="w-full justify-between"
              onClick={() => onNavigate("audio")}
            >
              <span className="flex items-center gap-2">
                <Volume2 className="w-3.5 h-3.5 text-orange-400" />
                <span>
                  {lang === "es"
                    ? "Dolby Atmos / Guía Volumen Arriba + Encendido"
                    : "Dolby Atmos / Volume Up + Power guide"}
                </span>
              </span>
              <span className="text-[10px] font-mono text-zinc-400">raspite</span>
            </SpotlightButton>
          </div>
        </SpotlightCard>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
        <SpotlightCard className="lg:col-span-7">
          <div className="flex items-center gap-2 mb-3">
            <Cpu className="w-4 h-4 text-zinc-300" />
            <h3 className="text-sm font-medium text-white">{t.propsTitle}</h3>
          </div>
          <div className="divide-y divide-white/[0.05] text-xs">
            {propRows.map((row) => (
              <div key={row.key} className="py-2 flex items-center justify-between gap-4">
                <span className="font-mono text-zinc-400">{row.key}</span>
                <span className="font-mono text-zinc-100 text-right truncate">
                  {row.value || "--"}
                </span>
              </div>
            ))}
          </div>
        </SpotlightCard>

        <div className="lg:col-span-5 space-y-4">
          <SpotlightCard tone="emerald">
            <h3 className="text-sm font-medium text-white mb-3">{t.capabilitiesTitle}</h3>
            <div className="grid grid-cols-2 gap-2 text-[11px]">
              {Object.entries(profile?.capabilities ?? {}).map(([key, enabled]) => (
                <div
                  key={key}
                  className={`flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border ${
                    enabled
                      ? "border-emerald-400/20 bg-emerald-500/10 text-emerald-200"
                      : "border-white/[0.06] bg-white/[0.02] text-zinc-500"
                  }`}
                >
                  {enabled ? (
                    <CheckCircle2 className="w-3.5 h-3.5 shrink-0 text-emerald-400" />
                  ) : (
                    <XCircle className="w-3.5 h-3.5 shrink-0 text-zinc-600" />
                  )}
                  <span className="truncate">{CAP_LABELS[lang][key] ?? key}</span>
                </div>
              ))}
              {!profile && (
                <div className="col-span-2 text-zinc-500 text-xs">{t.noDeviceHint}</div>
              )}
            </div>
          </SpotlightCard>

          <SpotlightCard>
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0">
                <h3 className="text-xs font-semibold text-white">{t.toolsCardTitle}</h3>
                <p className="text-[11px] text-zinc-400 mt-1">{t.toolsCardDesc}</p>
                {tools && (
                  <div className="text-[11px] font-mono text-zinc-500 mt-2 space-y-0.5 break-all">
                    <div>{tools.bin_dir}</div>
                    {tools.adb_version && <div className="text-emerald-300/90">{tools.adb_version}</div>}
                    {tools.fastboot_version && (
                      <div className="text-sky-300/90">{tools.fastboot_version}</div>
                    )}
                  </div>
                )}
              </div>
              <SpotlightButton
                variant={tools?.ready ? "neutral" : "primary"}
                size="sm"
                disabled={toolsBusy}
                onClick={() => onEnsureTools(Boolean(tools?.ready))}
                className="shrink-0"
              >
                <Download className="w-3.5 h-3.5" />
                <span>{tools?.ready ? "OK" : "Get"}</span>
              </SpotlightButton>
            </div>
          </SpotlightCard>
        </div>
      </div>
    </div>
  );
};
