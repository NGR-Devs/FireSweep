import React from "react";
import {
  DownloadCloud,
  Flame,
  HardDriveDownload,
  Info,
  LayoutDashboard,
  RefreshCw,
  Settings2,
  Shield,
  Sparkles,
  Stethoscope,
  Volume2,
  Wrench,
} from "lucide-react";
import packageJson from "../../../package.json";
import { UI_TEXT } from "../../i18n/translations";
import type { DeviceStatus, Lang, ModuleId, ProfilesBundle, ToolsStatus } from "../../types";
import { SpotlightButton } from "../spotlight/SpotlightButton";

interface SidebarProps {
  activeModule: ModuleId;
  onSelect: (id: ModuleId) => void;
  lang: Lang;
  status: DeviceStatus;
  tools: ToolsStatus | null;
  profiles: ProfilesBundle | null;
  syncingProfiles: boolean;
  onSyncProfiles: () => void;
  onOpenToolsModal: () => void;
  onOpenCredits: () => void;
}

const NAV_ITEMS: { id: ModuleId; icon: React.ComponentType<{ className?: string }> }[] = [
  { id: "dashboard", icon: LayoutDashboard },
  { id: "drivers", icon: Stethoscope },
  { id: "debloater", icon: Sparkles },
  { id: "exploits", icon: Shield },
  { id: "flasher", icon: HardDriveDownload },
  { id: "audio", icon: Volume2 },
  { id: "sideload", icon: DownloadCloud },
];

export const Sidebar: React.FC<SidebarProps> = ({
  activeModule,
  onSelect,
  lang,
  status,
  tools,
  profiles,
  syncingProfiles,
  onSyncProfiles,
  onOpenToolsModal,
  onOpenCredits,
}) => {
  const t = UI_TEXT[lang];
  const isEs = lang === "es";

  const toolsSourceLabel =
    tools?.source === "managed"
      ? "FireSweep"
      : tools?.source === "custom"
        ? "Custom"
        : tools?.source === "detected"
          ? isEs
            ? "Sistema / C:\\adb"
            : "System"
          : isEs
            ? "Pendiente"
            : "Missing";

  return (
    <aside className="w-62 shrink-0 h-full border-r border-white/[0.08] bg-zinc-950/55 backdrop-blur-xl flex flex-col">
      <div className="px-4 py-4 border-b border-white/[0.07] flex items-center gap-3">
        <div className="w-9 h-9 rounded-xl bg-gradient-to-br from-orange-400 to-orange-600 flex items-center justify-center shadow-lg shadow-orange-500/20 shrink-0">
          <Flame className="w-5 h-5 text-zinc-950 stroke-[2.2]" />
        </div>
        <div className="min-w-0">
          <h1 className="text-sm font-semibold tracking-tight text-zinc-100 leading-tight">
            FireSweep
          </h1>
          <p className="text-[11px] text-zinc-400 truncate">{t.appSubtitle}</p>
        </div>
      </div>

      <nav className="flex-1 overflow-y-auto px-3 py-3.5 space-y-1.5">
        {NAV_ITEMS.map(({ id, icon: Icon }) => {
          const active = activeModule === id;
          let badge: string | null = null;
          let badgeTone = "bg-white/10 text-zinc-300";

          if (id === "exploits" && status.temp_root_active) {
            badge = status.root_method === "magisk" ? "MAGISK" : "ROOT";
            badgeTone = "bg-emerald-500/20 text-emerald-300 border border-emerald-400/25";
          } else if (id === "drivers" && (status.state === "unauthorized" || status.state === "offline")) {
            badge = status.state === "offline" ? "OFF" : "RSA";
            badgeTone = "bg-amber-500/20 text-amber-200 border border-amber-400/25";
          } else if (id === "flasher" && (status.state === "fastboot" || status.state === "sideload")) {
            badge = status.state === "fastboot" ? "FB" : "SL";
            badgeTone = "bg-orange-500/20 text-orange-200 border border-orange-400/25";
          }

          return (
            <button
              key={id}
              type="button"
              onClick={() => onSelect(id)}
              className={`w-full group relative flex items-center justify-between gap-2 px-3 py-2.5 rounded-lg text-xs transition-colors cursor-pointer ${
                active
                  ? "bg-white/[0.09] text-white font-medium border border-white/[0.10]"
                  : "text-zinc-400 hover:text-zinc-100 hover:bg-white/[0.05] border border-transparent"
              }`}
            >
              {active && (
                <span className="absolute left-0 top-2 bottom-2 w-0.5 rounded-full bg-orange-400" />
              )}
              <span className="flex items-center gap-2.5 min-w-0">
                <Icon
                  className={`w-4 h-4 shrink-0 ${
                    active ? "text-orange-400" : "text-zinc-500 group-hover:text-zinc-300"
                  }`}
                />
                <span className="truncate">{t.nav[id]}</span>
              </span>
              {badge && (
                <span className={`text-[10px] font-mono px-1.5 py-0.5 rounded shrink-0 ${badgeTone}`}>
                  {badge}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      <div className="p-3.5 border-t border-white/[0.07] space-y-3">
        <div className="rounded-lg border border-white/[0.08] bg-white/[0.03] p-3 space-y-2.5">
          <div className="flex items-center justify-between gap-2 text-[11px]">
            <span className="flex items-center gap-1.5 text-zinc-200 font-medium">
              <Wrench className="w-3.5 h-3.5 text-orange-400" />
              ADB / Fastboot
            </span>
            <span className="inline-flex items-center gap-1.5 text-[10px] font-mono text-zinc-300">
              <span
                className={`w-2 h-2 rounded-full ${tools?.ready ? "bg-emerald-400" : "bg-amber-400"}`}
              />
              {toolsSourceLabel}
            </span>
          </div>
          <SpotlightButton
            size="sm"
            variant={tools?.ready ? "neutral" : "primary"}
            className="w-full"
            onClick={onOpenToolsModal}
          >
            <Settings2 className="w-3.5 h-3.5" />
            <span>{isEs ? "Configurar ADB" : "Configure ADB"}</span>
          </SpotlightButton>
        </div>

        <div className="flex items-center justify-between text-[11px] text-zinc-400 px-1">
          <span>{t.sidebar.profileSource}</span>
          <span className="font-mono text-zinc-300">{profiles?.source ?? "embedded"}</span>
        </div>

        <SpotlightButton
          size="sm"
          variant="neutral"
          className="w-full"
          disabled={syncingProfiles}
          onClick={onSyncProfiles}
        >
          <RefreshCw className={`w-3 h-3 ${syncingProfiles ? "animate-spin" : ""}`} />
          <span>{syncingProfiles ? t.sidebar.syncing : t.sidebar.syncProfiles}</span>
        </SpotlightButton>

        <button
          type="button"
          onClick={onOpenCredits}
          className="w-full pt-1.5 flex items-center justify-center gap-1.5 text-[10px] text-zinc-400 hover:text-orange-300 transition-colors font-mono cursor-pointer"
        >
          <Info className="w-3 h-3 shrink-0" />
          <span>{t.sidebar.creditsBtn} · v{packageJson.version}</span>
        </button>
        <div className="text-center text-[9px] text-zinc-500 font-mono">
          {t.sidebar.licenseBadge} · NGR-Devs
        </div>
      </div>
    </aside>
  );
};
