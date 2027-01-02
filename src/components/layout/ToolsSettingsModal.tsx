import React, { useCallback, useEffect, useState } from "react";
import {
  CheckCircle2,
  Download,
  FolderOpen,
  RefreshCw,
  Terminal,
  Wrench,
  X,
  XCircle,
} from "lucide-react";
import type { AdbDiagnosticResult, Lang, ToolsCandidate, ToolsStatus } from "../../types";
import { api, pickFolder } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";
import { SpotlightCard } from "../spotlight/SpotlightCard";

interface ToolsSettingsModalProps {
  open: boolean;
  onClose: () => void;
  tools: ToolsStatus | null;
  lang: Lang;
  toolsBusy: boolean;
  onToolsChanged: (next: ToolsStatus) => void;
  onEnsureTools: (force?: boolean) => Promise<void>;
  onNotice: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const ToolsSettingsModal: React.FC<ToolsSettingsModalProps> = ({
  open,
  onClose,
  tools,
  lang,
  toolsBusy,
  onToolsChanged,
  onEnsureTools,
  onNotice,
}) => {
  const [candidates, setCandidates] = useState<ToolsCandidate[]>([]);
  const [loadingCandidates, setLoadingCandidates] = useState(false);
  const [testing, setTesting] = useState(false);
  const [diag, setDiag] = useState<AdbDiagnosticResult | null>(null);

  const loadCandidates = useCallback(async () => {
    setLoadingCandidates(true);
    try {
      const list = await api.detectLocalToolsCandidates();
      setCandidates(list);
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setLoadingCandidates(false);
    }
  }, [onNotice]);

  useEffect(() => {
    if (open) {
      void loadCandidates();
    }
  }, [open, loadCandidates]);

  if (!open) return null;

  const isEs = lang === "es";

  const handleUseDir = async (dir: string | null) => {
    try {
      const updated = await api.setCustomToolsDir(dir);
      onToolsChanged(updated);
      onNotice(
        isEs ? "Ruta de ADB/Fastboot actualizada." : "ADB/Fastboot path updated.",
        "success",
      );
      await loadCandidates();
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const handleBrowse = async () => {
    const folder = await pickFolder();
    if (!folder) return;
    await handleUseDir(folder);
  };

  const handleTest = async () => {
    setTesting(true);
    try {
      const res = await api.testAdbConnection();
      setDiag(res);
      onNotice(
        res.error
          ? res.error
          : isEs
            ? `Prueba ADB completada: ${res.detected_count} dispositivo(s).`
            : `ADB test completed: ${res.detected_count} device(s).`,
        res.error ? "error" : res.detected_count > 0 ? "success" : "info",
      );
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setTesting(false);
    }
  };

  const handleRestartAdb = async () => {
    setTesting(true);
    try {
      const res = await api.restartAdbServer();
      onNotice(res.message, res.ok ? "success" : "error");
      await handleTest();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setTesting(false);
    }
  };

  const sourceLabel = (src: string) => {
    if (src === "custom") return isEs ? "Personalizada" : "Custom";
    if (src === "managed") return "FireSweep";
    if (src === "detected") return isEs ? "Detectada" : "Detected";
    return isEs ? "No instalada" : "Missing";
  };

  return (
    <div className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-5">
      <SpotlightCard
        tone="ember"
        className="w-full max-w-2xl bg-zinc-900/95 border-white/15 max-h-[90vh] overflow-y-auto space-y-5"
      >
        <div className="flex items-start justify-between gap-4">
          <div className="flex items-center gap-3">
            <div className="w-9 h-9 rounded-lg bg-orange-500/15 border border-orange-400/25 flex items-center justify-center shrink-0">
              <Wrench className="w-4 h-4 text-orange-400" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-white">
                {isEs ? "Configurar ADB y Fastboot" : "Configure ADB & Fastboot"}
              </h3>
              <p className="text-xs text-zinc-400 mt-0.5">
                {isEs
                  ? "Usa tu carpeta existente (ej. C:\\adb) o descarga Google platform-tools gestionado por FireSweep."
                  : "Use your existing folder (e.g. C:\\adb) or download FireSweep-managed Google platform-tools."}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="text-zinc-400 hover:text-white p-1 rounded-lg hover:bg-white/[0.06] cursor-pointer"
            aria-label="Close"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="rounded-lg border border-white/[0.08] bg-black/30 p-4 space-y-2 text-xs">
          <div className="flex items-center justify-between gap-2">
            <span className="text-zinc-400">{isEs ? "Origen activo" : "Active source"}</span>
            <span
              className={`font-mono px-2 py-0.5 rounded-full text-[11px] border ${
                tools?.ready
                  ? "border-emerald-400/30 bg-emerald-500/10 text-emerald-200"
                  : "border-amber-400/30 bg-amber-500/10 text-amber-200"
              }`}
            >
              {sourceLabel(tools?.source ?? "missing")}
            </span>
          </div>
          <div className="space-y-1 font-mono text-[11px] text-zinc-300 break-all">
            <div>adb: {tools?.adb_path ?? "--"}</div>
            <div>fastboot: {tools?.fastboot_path ?? "--"}</div>
            {tools?.adb_version && <div className="text-emerald-300/90">{tools.adb_version}</div>}
          </div>
        </div>

        <div className="flex flex-wrap gap-2.5">
          <SpotlightButton
            variant="primary"
            disabled={toolsBusy}
            onClick={() => void onEnsureTools(Boolean(tools?.ready))}
          >
            <Download className="w-3.5 h-3.5" />
            <span>
              {tools?.source === "managed"
                ? isEs
                  ? "Actualizar platform-tools"
                  : "Update platform-tools"
                : isEs
                  ? "Descargar platform-tools"
                  : "Download platform-tools"}
            </span>
          </SpotlightButton>
          <SpotlightButton variant="neutral" onClick={handleBrowse}>
            <FolderOpen className="w-3.5 h-3.5" />
            <span>{isEs ? "Elegir carpeta (ej. C:\\adb)" : "Browse folder (e.g. C:\\adb)"}</span>
          </SpotlightButton>
          <SpotlightButton variant="neutral" onClick={handleTest} disabled={testing}>
            <Terminal className="w-3.5 h-3.5" />
            <span>{isEs ? "Probar ADB ahora" : "Test ADB now"}</span>
          </SpotlightButton>
          <SpotlightButton variant="neutral" onClick={handleRestartAdb} disabled={testing}>
            <RefreshCw className={`w-3.5 h-3.5 ${testing ? "animate-spin" : ""}`} />
            <span>{isEs ? "Reiniciar ADB" : "Restart ADB"}</span>
          </SpotlightButton>
        </div>

        <div className="space-y-2.5">
          <div className="flex items-center justify-between">
            <span className="text-xs font-medium text-zinc-200">
              {isEs ? "Instalaciones detectadas en este equipo" : "Detected installations on this PC"}
            </span>
            <SpotlightButton size="sm" variant="ghost" onClick={loadCandidates} disabled={loadingCandidates}>
              <RefreshCw className={`w-3 h-3 ${loadingCandidates ? "animate-spin" : ""}`} />
              <span>{isEs ? "Reescanear" : "Rescan"}</span>
            </SpotlightButton>
          </div>
          {candidates.length === 0 ? (
            <div className="text-xs text-zinc-500 rounded-lg border border-white/[0.06] bg-white/[0.02] p-3">
              {isEs
                ? "No se detectaron carpetas adb existentes. Usa 'Descargar platform-tools' o elige una carpeta manualmente."
                : "No existing adb folders detected. Use 'Download platform-tools' or browse manually."}
            </div>
          ) : (
            <div className="space-y-2">
              {candidates.map((cand) => {
                const isActive =
                  tools?.adb_path?.toLowerCase() === cand.adb_path.toLowerCase();
                return (
                  <div
                    key={cand.dir}
                    className={`rounded-lg border p-3 flex flex-wrap items-center justify-between gap-3 ${
                      isActive
                        ? "border-emerald-400/35 bg-emerald-500/10"
                        : "border-white/[0.08] bg-white/[0.025]"
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="text-xs font-mono text-zinc-100 break-all">{cand.dir}</div>
                      <div className="text-[11px] text-zinc-400 mt-0.5">
                        {cand.source === "managed" ? "FireSweep managed" : "System / Local"} · fastboot:{" "}
                        {cand.fastboot_path ? "OK" : "missing"}
                      </div>
                    </div>
                    <SpotlightButton
                      size="sm"
                      variant={isActive ? "success" : "neutral"}
                      disabled={isActive}
                      onClick={() =>
                        void handleUseDir(cand.source === "managed" ? null : cand.dir)
                      }
                    >
                      {isActive ? (isEs ? "En uso" : "Active") : isEs ? "Usar esta" : "Use this"}
                    </SpotlightButton>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {diag && (
          <div className="rounded-lg border border-white/[0.08] bg-black/35 p-4 space-y-2 text-xs">
            <div className="flex items-center gap-2 font-medium">
              {diag.error ? (
                <XCircle className="w-4 h-4 text-rose-400" />
              ) : (
                <CheckCircle2 className="w-4 h-4 text-emerald-400" />
              )}
              <span className="text-zinc-100">
                {isEs ? "Resultado de prueba ADB (127.0.0.1:5037)" : "ADB diagnostic result (127.0.0.1:5037)"}
              </span>
            </div>
            <div className="font-mono text-[11px] text-zinc-300 space-y-1 whitespace-pre-wrap break-all">
              <div>
                server_listening: {String(diag.server_listening)} | detected: {diag.detected_count}
              </div>
              {diag.error && <div className="text-rose-300">error: {diag.error}</div>}
              <div>adb_devices: {diag.raw_adb_devices || "(empty)"}</div>
              <div>fastboot_devices: {diag.raw_fastboot_devices || "(empty)"}</div>
            </div>
          </div>
        )}
      </SpotlightCard>
    </div>
  );
};
