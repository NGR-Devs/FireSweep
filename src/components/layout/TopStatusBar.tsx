import React from "react";
import {
  ArrowUpCircle,
  Battery,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Smartphone,
  WifiOff,
  Wrench,
} from "lucide-react";
import { DEVICE_STATE_LABELS, UI_TEXT } from "../../i18n/translations";
import type {
  AppUpdateInfo,
  DeviceState,
  DeviceStatus,
  Lang,
  ModuleId,
  ToolsStatus,
} from "../../types";
import { SpotlightButton } from "../spotlight/SpotlightButton";

interface TopStatusBarProps {
  status: DeviceStatus;
  tools: ToolsStatus | null;
  lang: Lang;
  onToggleLang: () => void;
  onRefresh: () => void;
  onCheckUpdate: () => void;
  checkingUpdate: boolean;
  updateInfo: AppUpdateInfo | null;
  onOpenToolsModal: () => void;
  onNavigate: (id: ModuleId) => void;
  refreshing: boolean;
}

const STATE_DOT: Record<DeviceState, string> = {
  disconnected: "bg-zinc-500",
  offline: "bg-rose-400 animate-pulse",
  unauthorized: "bg-amber-400 animate-pulse",
  adb: "bg-emerald-400",
  recovery: "bg-sky-400",
  fastboot: "bg-orange-400",
  sideload: "bg-cyan-400",
};

const STATE_RING: Record<DeviceState, string> = {
  disconnected: "border-white/10 text-zinc-300 bg-white/[0.03]",
  offline: "border-rose-400/35 text-rose-200 bg-rose-500/10",
  unauthorized: "border-amber-400/35 text-amber-200 bg-amber-500/10",
  adb: "border-emerald-400/35 text-emerald-200 bg-emerald-500/10",
  recovery: "border-sky-400/35 text-sky-200 bg-sky-500/10",
  fastboot: "border-orange-400/35 text-orange-200 bg-orange-500/10",
  sideload: "border-cyan-400/35 text-cyan-200 bg-cyan-500/10",
};

export const TopStatusBar: React.FC<TopStatusBarProps> = ({
  status,
  tools,
  lang,
  onToggleLang,
  onRefresh,
  onCheckUpdate,
  checkingUpdate,
  updateInfo,
  onOpenToolsModal,
  onNavigate,
  refreshing,
}) => {
  const t = UI_TEXT[lang].statusBar;
  const stateLabel = DEVICE_STATE_LABELS[lang][status.state];
  const profile = status.matched_profile;
  const modelText =
    status.props.model || status.props.device
      ? `${profile ? profile.name : "Android / Fire"} - ${status.props.model ?? "?"} / ${status.props.device ?? "?"}`
      : t.noDevice;

  const osText = status.props.lineage_version
    ? `LineageOS ${status.props.lineage_version} · Android ${status.props.android_version ?? "?"}`
    : status.props.fire_os_version || status.props.android_version
      ? `Fire OS ${status.props.fire_os_version ?? "?"} · Android ${status.props.android_version ?? "?"}`
      : null;

  const rootBadgeLabel = (() => {
    if (!status.temp_root_active || status.root_method === "none") return t.noRoot;
    if (status.root_method === "magisk") {
      return status.magisk_version ? `Magisk ${status.magisk_version}` : "Magisk Root";
    }
    if (status.root_method === "adb_root") return "ADB Root";
    if (status.root_method === "wacown") return "Root wacown";
    return "Root (su)";
  })();

  return (
    <header className="h-14 shrink-0 border-b border-white/[0.08] bg-zinc-950/65 backdrop-blur-xl px-5 flex items-center justify-between gap-4">
      <div className="flex items-center gap-3 min-w-0">
        <div
          className={`inline-flex items-center gap-2 px-2.5 py-1 rounded-full border text-xs font-medium shrink-0 ${STATE_RING[status.state]}`}
        >
          <span className={`w-2 h-2 rounded-full ${STATE_DOT[status.state]}`} />
          <span>{stateLabel}</span>
        </div>

        <div className="flex items-center gap-2 min-w-0">
          {status.state === "disconnected" || status.state === "offline" ? (
            <WifiOff className="w-3.5 h-3.5 text-zinc-500 shrink-0" />
          ) : (
            <Smartphone className="w-3.5 h-3.5 text-orange-400 shrink-0" />
          )}
          <div className="min-w-0">
            <div className="text-xs font-medium text-zinc-100 truncate">{modelText}</div>
            <div className="flex items-center gap-2 text-[11px] text-zinc-400 truncate">
              {osText && <span>{osText}</span>}
              {status.serial && <span className="font-mono text-zinc-500">#{status.serial}</span>}
              {status.usb_busy && (
                <span className="text-orange-300 font-medium">{t.busy}</span>
              )}
            </div>
          </div>
        </div>
      </div>

      <div className="flex items-center gap-2.5 shrink-0">
        {status.battery_level !== null && (
          <div className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] text-xs text-zinc-200 font-mono">
            <Battery
              className={`w-3.5 h-3.5 ${
                status.battery_level > 50
                  ? "text-emerald-400"
                  : status.battery_level > 25
                    ? "text-amber-400"
                    : "text-rose-400"
              }`}
            />
            <span>{status.battery_level}%</span>
          </div>
        )}

        <button
          type="button"
          onClick={() => onNavigate("exploits")}
          className={`inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border text-xs cursor-pointer transition-colors ${
            status.temp_root_active
              ? "border-emerald-400/30 bg-emerald-500/10 text-emerald-200 hover:bg-emerald-500/15"
              : "border-white/[0.08] bg-white/[0.03] text-zinc-300 hover:bg-white/[0.07]"
          }`}
          title={lang === "es" ? "Abrir Root y Magisk" : "Open Root & Magisk"}
        >
          {status.temp_root_active ? (
            <ShieldCheck className="w-3.5 h-3.5 text-emerald-400" />
          ) : (
            <ShieldAlert className="w-3.5 h-3.5 text-zinc-400" />
          )}
          <span>{rootBadgeLabel}</span>
        </button>

        {!tools?.ready && (
          <SpotlightButton variant="primary" size="sm" onClick={onOpenToolsModal}>
            <Wrench className="w-3.5 h-3.5" />
            <span>{lang === "es" ? "Configurar ADB" : "Configure ADB"}</span>
          </SpotlightButton>
        )}

        <SpotlightButton
          variant="neutral"
          size="sm"
          onClick={onToggleLang}
          aria-label="Toggle language"
        >
          <span className="font-mono font-semibold">{lang.toUpperCase()}</span>
        </SpotlightButton>

        <SpotlightButton
          variant="neutral"
          size="sm"
          onClick={onRefresh}
          disabled={refreshing || status.usb_busy}
          title={t.refresh}
          aria-label={t.refresh}
        >
          <RefreshCw className={`w-3.5 h-3.5 ${refreshing ? "animate-spin" : ""}`} />
        </SpotlightButton>

        <SpotlightButton
          variant={updateInfo?.update_available ? "primary" : "neutral"}
          size="sm"
          onClick={onCheckUpdate}
          disabled={checkingUpdate}
          title={t.update}
        >
          {checkingUpdate ? (
            <RefreshCw className="w-3.5 h-3.5 animate-spin" />
          ) : (
            <ArrowUpCircle className="w-3.5 h-3.5" />
          )}
          <span className="hidden lg:inline">
            {checkingUpdate
              ? t.checkingUpdate
              : updateInfo?.update_available
                ? `${t.updateAvailableBtn} v${updateInfo.latest_version}`
                : t.update}
          </span>
        </SpotlightButton>
      </div>
    </header>
  );
};
