import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  Download,
  Lock,
  RefreshCw,
  Search,
  ShieldCheck,
  Sparkles,
  Upload,
} from "lucide-react";
import { UI_TEXT } from "../../i18n/translations";
import type {
  DeviceStatus,
  InstalledPackageState,
  Lang,
  ModuleId,
  ProfilesBundle,
} from "../../types";
import { api, pickFile, pickSavePath } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";
import { SpotlightCard } from "../spotlight/SpotlightCard";

interface DebloaterViewProps {
  status: DeviceStatus;
  profiles: ProfilesBundle | null;
  lang: Lang;
  onNavigate: (id: ModuleId) => void;
  onNotice: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const DebloaterView: React.FC<DebloaterViewProps> = ({
  status,
  profiles,
  lang,
  onNavigate,
  onNotice,
}) => {
  const t = UI_TEXT[lang].debloater;
  const [packagesMap, setPackagesMap] = useState<Map<string, InstalledPackageState>>(new Map());
  const [altLaunchers, setAltLaunchers] = useState<string[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyPkg, setBusyPkg] = useState<string | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [category, setCategory] = useState<string>("all");
  const [search, setSearch] = useState<string>("");
  const [showAllInstalled, setShowAllInstalled] = useState(false);
  const [useRootFallback, setUseRootFallback] = useState(true);

  const adbReady = status.state === "adb";

  const loadDevicePackages = useCallback(async () => {
    if (!adbReady) return;
    setLoading(true);
    try {
      const [pkgs, launchers] = await Promise.all([
        api.listInstalledPackages(),
        api.detectAlternativeLaunchers(),
      ]);
      const nextMap = new Map<string, InstalledPackageState>();
      pkgs.forEach((p) => nextMap.set(p.id, p));
      setPackagesMap(nextMap);
      setAltLaunchers(launchers);
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setLoading(false);
    }
  }, [adbReady, onNotice]);

  useEffect(() => {
    if (adbReady) {
      void loadDevicePackages();
    }
  }, [adbReady, loadDevicePackages]);

  const catalogItems = profiles?.bloatware.packages ?? [];
  const categories = profiles?.bloatware.categories ?? [];
  const presets = profiles?.bloatware.presets ?? [];

  const filteredCatalog = useMemo(() => {
    const q = search.trim().toLowerCase();
    return catalogItems.filter((item) => {
      if (category !== "all" && item.category !== category) return false;
      if (q) {
        const desc = lang === "es" ? item.description_es : item.description_en;
        return (
          item.id.toLowerCase().includes(q) ||
          item.name.toLowerCase().includes(q) ||
          desc.toLowerCase().includes(q)
        );
      }
      return true;
    });
  }, [catalogItems, category, search, lang]);

  const allInstalledList = useMemo(() => {
    const q = search.trim().toLowerCase();
    return Array.from(packagesMap.values())
      .filter((p) => (!q ? true : p.id.toLowerCase().includes(q)))
      .slice(0, 200);
  }, [packagesMap, search]);

  const ksoState = packagesMap.get("com.amazon.kindle.kso");
  const launcherState = packagesMap.get("com.amazon.firelauncher");
  const hasAltLauncher = altLaunchers.length > 0;

  const handleToggleOne = async (pkgId: string, enable: boolean) => {
    setBusyPkg(pkgId);
    try {
      const res = await api.togglePackage(pkgId, enable, useRootFallback);
      onNotice(res.message || `${pkgId} updated`, res.ok ? "success" : "error");
      await loadDevicePackages();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setBusyPkg(null);
    }
  };

  const handleBatch = async (pkgs: string[], enable: boolean) => {
    if (pkgs.length === 0) return;
    setLoading(true);
    try {
      const res = await api.batchTogglePackages(pkgs, enable, useRootFallback);
      const okCount = res.filter((r) => r.ok).length;
      onNotice(`${okCount}/${res.length} packages updated.`, okCount === res.length ? "success" : "error");
      await loadDevicePackages();
      setSelected(new Set());
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setLoading(false);
    }
  };

  const handleExportBackup = async () => {
    const path = await pickSavePath("firesweep-debloat-backup.json", [
      { name: "JSON", extensions: ["json"] },
    ]);
    if (!path) return;
    const disabled = Array.from(packagesMap.values())
      .filter((p) => p.installed && !p.enabled)
      .map((p) => p.id);
    try {
      await api.exportDebloatBackup(path, disabled, status.props.model);
      onNotice(`Backup saved (${disabled.length} disabled packages).`, "success");
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const handleImportBackup = async () => {
    const path = await pickFile([{ name: "JSON", extensions: ["json"] }]);
    if (!path) return;
    try {
      const backup = await api.importDebloatBackup(path);
      if (backup.disabled_packages.length > 0) {
        await handleBatch(backup.disabled_packages, false);
      } else {
        onNotice("Backup contained 0 packages.", "info");
      }
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const toggleSelect = (id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const riskBadge = (risk: string) => {
    if (risk === "safe") {
      return (
        <span className="px-2 py-0.5 rounded-full text-[10px] border border-emerald-400/25 bg-emerald-500/10 text-emerald-300">
          {t.riskSafe}
        </span>
      );
    }
    if (risk === "root_required") {
      return (
        <span className="px-2 py-0.5 rounded-full text-[10px] border border-rose-400/25 bg-rose-500/10 text-rose-300">
          {t.riskRoot}
        </span>
      );
    }
    return (
      <span className="px-2 py-0.5 rounded-full text-[10px] border border-amber-400/25 bg-amber-500/10 text-amber-200">
        {t.riskCaution}
      </span>
    );
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold tracking-tight text-white">{t.title}</h2>
          <p className="text-xs text-zinc-400 mt-1">{t.subtitle}</p>
        </div>
        <div className="flex flex-wrap items-center gap-2.5">
          <SpotlightButton size="sm" onClick={handleExportBackup} disabled={!adbReady}>
            <Download className="w-3.5 h-3.5" />
            <span>{t.exportBackup}</span>
          </SpotlightButton>
          <SpotlightButton size="sm" onClick={handleImportBackup} disabled={!adbReady}>
            <Upload className="w-3.5 h-3.5" />
            <span>{t.importBackup}</span>
          </SpotlightButton>
          <SpotlightButton
            size="sm"
            variant="primary"
            onClick={loadDevicePackages}
            disabled={!adbReady || loading}
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
            <span>{t.loadPackages}</span>
          </SpotlightButton>
        </div>
      </div>

      <div className="grid grid-cols-1 lg:grid-cols-2 gap-5">
        <SpotlightCard tone="ember">
          <div className="flex items-start justify-between gap-3">
            <div>
              <h3 className="text-sm font-medium text-white flex items-center gap-2">
                <Sparkles className="w-4 h-4 text-orange-400" />
                {t.adsCardTitle}
              </h3>
              <p className="text-xs text-zinc-400 mt-1">{t.adsCardDesc}</p>
            </div>
            <div className="flex items-center gap-2 shrink-0">
              {ksoState && !ksoState.enabled ? (
                <SpotlightButton
                  size="sm"
                  variant="success"
                  disabled={!adbReady || busyPkg === "com.amazon.kindle.kso"}
                  onClick={() => handleToggleOne("com.amazon.kindle.kso", true)}
                >
                  {t.adsRestore}
                </SpotlightButton>
              ) : (
                <SpotlightButton
                  size="sm"
                  variant="primary"
                  disabled={!adbReady || busyPkg === "com.amazon.kindle.kso"}
                  onClick={() => handleToggleOne("com.amazon.kindle.kso", false)}
                >
                  {t.adsDisable}
                </SpotlightButton>
              )}
            </div>
          </div>
        </SpotlightCard>

        <SpotlightCard tone={hasAltLauncher ? "emerald" : "amber"}>
          <div className="flex items-start justify-between gap-3">
            <div>
              <h3 className="text-sm font-medium text-white flex items-center gap-2">
                {hasAltLauncher ? (
                  <ShieldCheck className="w-4 h-4 text-emerald-400" />
                ) : (
                  <Lock className="w-4 h-4 text-amber-300" />
                )}
                {t.launcherCardTitle}
              </h3>
              <p className="text-xs text-zinc-300 mt-1">
                {hasAltLauncher ? `${t.launcherSafe} (${altLaunchers.join(", ")})` : t.launcherBlocked}
              </p>
            </div>
            <div className="shrink-0 flex flex-col gap-1.5">
              {!hasAltLauncher ? (
                <SpotlightButton size="sm" variant="primary" onClick={() => onNavigate("sideload")}>
                  {t.goSideload}
                </SpotlightButton>
              ) : launcherState && !launcherState.enabled ? (
                <SpotlightButton
                  size="sm"
                  variant="success"
                  disabled={!adbReady || busyPkg === "com.amazon.firelauncher"}
                  onClick={() => handleToggleOne("com.amazon.firelauncher", true)}
                >
                  {t.restoreFireLauncher}
                </SpotlightButton>
              ) : (
                <SpotlightButton
                  size="sm"
                  variant="danger"
                  disabled={!adbReady || !hasAltLauncher || busyPkg === "com.amazon.firelauncher"}
                  onClick={() => handleToggleOne("com.amazon.firelauncher", false)}
                >
                  {t.disableFireLauncher}
                </SpotlightButton>
              )}
            </div>
          </div>
        </SpotlightCard>
      </div>

      <SpotlightCard>
        <div className="flex items-center justify-between flex-wrap gap-2 mb-3">
          <h3 className="text-sm font-medium text-white">{t.presetsTitle}</h3>
          <label className="inline-flex items-center gap-2 text-xs text-zinc-300 cursor-pointer">
            <input
              type="checkbox"
              checked={useRootFallback}
              onChange={(e) => setUseRootFallback(e.target.checked)}
              className="accent-orange-500"
            />
            <span>{t.rootFallback}</span>
          </label>
        </div>
        <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
          {presets.map((preset) => (
            <div
              key={preset.id}
              className="rounded-lg border border-white/[0.07] bg-white/[0.025] p-3 flex flex-col justify-between gap-2.5"
            >
              <div>
                <div className="text-xs font-semibold text-zinc-100">
                  {lang === "es" ? preset.label_es : preset.label_en}
                </div>
                <p className="text-[11px] text-zinc-400 mt-1">
                  {lang === "es" ? preset.description_es : preset.description_en}
                </p>
              </div>
              <SpotlightButton
                size="sm"
                variant="neutral"
                disabled={!adbReady || loading}
                onClick={() => handleBatch(preset.packages, false)}
              >
                {t.applyPreset} ({preset.packages.length})
              </SpotlightButton>
            </div>
          ))}
        </div>
      </SpotlightCard>

      <SpotlightCard>
        <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
          <div className="flex flex-wrap items-center gap-2">
            <div className="relative">
              <Search className="w-3.5 h-3.5 text-zinc-500 absolute left-2.5 top-2" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder={t.searchPlaceholder}
                className="bg-black/30 border border-white/[0.09] rounded-lg pl-8 pr-3 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 outline-none focus:border-orange-400/50 w-64"
              />
            </div>

            {!showAllInstalled && (
              <div className="flex flex-wrap items-center gap-1">
                <button
                  type="button"
                  onClick={() => setCategory("all")}
                  className={`px-2.5 py-1 rounded-md text-[11px] cursor-pointer ${
                    category === "all"
                      ? "bg-orange-500/20 text-orange-200 border border-orange-400/35"
                      : "bg-white/[0.04] text-zinc-400 border border-transparent hover:text-zinc-200"
                  }`}
                >
                  {t.allCategories}
                </button>
                {categories.map((cat) => (
                  <button
                    key={cat.id}
                    type="button"
                    onClick={() => setCategory(cat.id)}
                    className={`px-2.5 py-1 rounded-md text-[11px] cursor-pointer ${
                      category === cat.id
                        ? "bg-orange-500/20 text-orange-200 border border-orange-400/35"
                        : "bg-white/[0.04] text-zinc-400 border border-transparent hover:text-zinc-200"
                    }`}
                  >
                    {lang === "es" ? cat.label_es : cat.label_en}
                  </button>
                ))}
              </div>
            )}
          </div>

          <div className="flex items-center gap-2">
            <label className="inline-flex items-center gap-1.5 text-[11px] text-zinc-400 cursor-pointer">
              <input
                type="checkbox"
                checked={showAllInstalled}
                onChange={(e) => setShowAllInstalled(e.target.checked)}
                className="accent-orange-500"
              />
              <span>{t.showAllPackages}</span>
            </label>
            {selected.size > 0 && (
              <>
                <SpotlightButton
                  size="sm"
                  variant="danger"
                  disabled={!adbReady || loading}
                  onClick={() => handleBatch(Array.from(selected), false)}
                >
                  {t.disableSelected} ({selected.size})
                </SpotlightButton>
                <SpotlightButton
                  size="sm"
                  variant="success"
                  disabled={!adbReady || loading}
                  onClick={() => handleBatch(Array.from(selected), true)}
                >
                  {t.enableSelected}
                </SpotlightButton>
              </>
            )}
          </div>
        </div>

        <div className="divide-y divide-white/[0.05] max-h-96 overflow-y-auto">
          {!showAllInstalled
            ? filteredCatalog.map((item) => {
                const st = packagesMap.get(item.id);
                const locked = item.requires_alternative_launcher && !hasAltLauncher;
                return (
                  <div key={item.id} className="py-2.5 flex items-center justify-between gap-3">
                    <div className="flex items-start gap-2.5 min-w-0">
                      <input
                        type="checkbox"
                        checked={selected.has(item.id)}
                        disabled={locked}
                        onChange={() => toggleSelect(item.id)}
                        className="mt-1 accent-orange-500"
                      />
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="text-xs font-medium text-zinc-100">{item.name}</span>
                          {riskBadge(item.risk)}
                          {st && (
                            <span
                              className={`text-[10px] font-mono ${
                                st.enabled ? "text-emerald-300" : "text-zinc-500"
                              }`}
                            >
                              {st.installed ? (st.enabled ? t.enabled : t.disabled) : t.notInstalled}
                            </span>
                          )}
                        </div>
                        <div className="text-[11px] font-mono text-zinc-500 truncate">{item.id}</div>
                        <div className="text-[11px] text-zinc-400">
                          {lang === "es" ? item.description_es : item.description_en}
                        </div>
                      </div>
                    </div>
                    <SpotlightButton
                      size="sm"
                      variant={st && !st.enabled ? "success" : "neutral"}
                      disabled={!adbReady || locked || busyPkg === item.id}
                      onClick={() => handleToggleOne(item.id, Boolean(st && !st.enabled))}
                    >
                      {st && !st.enabled ? "Enable" : "Disable"}
                    </SpotlightButton>
                  </div>
                );
              })
            : allInstalledList.map((pkg) => (
                <div key={pkg.id} className="py-2 flex items-center justify-between gap-3">
                  <div className="flex items-center gap-2.5 min-w-0">
                    <input
                      type="checkbox"
                      checked={selected.has(pkg.id)}
                      onChange={() => toggleSelect(pkg.id)}
                      className="accent-orange-500"
                    />
                    <span className="text-xs font-mono text-zinc-200 truncate">{pkg.id}</span>
                    <span
                      className={`text-[10px] font-mono ${
                        pkg.enabled ? "text-emerald-300" : "text-zinc-500"
                      }`}
                    >
                      {pkg.enabled ? t.enabled : t.disabled}
                    </span>
                  </div>
                  <SpotlightButton
                    size="sm"
                    variant={pkg.enabled ? "neutral" : "success"}
                    disabled={!adbReady || busyPkg === pkg.id}
                    onClick={() => handleToggleOne(pkg.id, !pkg.enabled)}
                  >
                    {pkg.enabled ? "Disable" : "Enable"}
                  </SpotlightButton>
                </div>
              ))}
        </div>
      </SpotlightCard>
    </div>
  );
};
