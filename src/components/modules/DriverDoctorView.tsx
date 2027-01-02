import React, { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  ExternalLink,
  RefreshCw,
  ShieldAlert,
  Stethoscope,
  Usb,
  Wrench,
} from "lucide-react";
import { UI_TEXT } from "../../i18n/translations";
import type { DeviceStatus, Lang, UsbScanReport } from "../../types";
import { api } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";
import { SpotlightCard } from "../spotlight/SpotlightCard";

interface DriverDoctorViewProps {
  status: DeviceStatus;
  lang: Lang;
  onRefreshDevice: () => void;
  onNotice: (msg: string, tone?: "info" | "success" | "error") => void;
}

export const DriverDoctorView: React.FC<DriverDoctorViewProps> = ({
  status,
  lang,
  onRefreshDevice,
  onNotice,
}) => {
  const t = UI_TEXT[lang].drivers;
  const [report, setReport] = useState<UsbScanReport | null>(null);
  const [scanning, setScanning] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [restartingAdb, setRestartingAdb] = useState(false);

  const runScan = useCallback(async () => {
    setScanning(true);
    try {
      const res = await api.scanUsbDevices();
      setReport(res);
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setScanning(false);
    }
  }, [onNotice]);

  useEffect(() => {
    void runScan();
  }, [runScan]);

  const handleRestartAdb = async () => {
    setRestartingAdb(true);
    try {
      const res = await api.restartAdbServer();
      onNotice(res.message || "ADB server restarted.", res.ok ? "success" : "error");
      onRefreshDevice();
      await runScan();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setRestartingAdb(false);
    }
  };

  const handleInstallDriver = async () => {
    setInstalling(true);
    try {
      const res = await api.installGoogleUsbDriver();
      onNotice(res.message, res.ok ? "success" : "error");
      onRefreshDevice();
      await runScan();
    } catch (err) {
      onNotice(String(err), "error");
    } finally {
      setInstalling(false);
    }
  };

  const handleOpenUpdates = async () => {
    try {
      await api.openWindowsOptionalUpdates();
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const handleOpenDevMgr = async () => {
    try {
      await api.openDeviceManager();
    } catch (err) {
      onNotice(String(err), "error");
    }
  };

  const verdict = report?.verdict ?? (status.state === "adb" || status.state === "fastboot" ? "ready" : "no_usb_detected");

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <h2 className="text-lg font-semibold tracking-tight text-white">{t.title}</h2>
          <p className="text-xs text-zinc-400 mt-1">{t.subtitle}</p>
        </div>
        <div className="flex items-center gap-2.5">
          <SpotlightButton variant="neutral" size="sm" onClick={runScan} disabled={scanning}>
            <RefreshCw className={`w-3.5 h-3.5 ${scanning ? "animate-spin" : ""}`} />
            <span>{scanning ? t.scanning : t.scanNow}</span>
          </SpotlightButton>
          <SpotlightButton
            variant="neutral"
            size="sm"
            onClick={handleRestartAdb}
            disabled={restartingAdb}
          >
            <Stethoscope className="w-3.5 h-3.5" />
            <span>{t.restartAdb}</span>
          </SpotlightButton>
        </div>
      </div>

      {verdict === "no_usb_detected" && (
        <SpotlightCard tone="rose">
          <div className="flex items-start gap-3">
            <AlertTriangle className="w-5 h-5 text-rose-400 shrink-0 mt-0.5" />
            <div>
              <h3 className="text-sm font-semibold text-rose-200">{t.noUsbTitle}</h3>
              <p className="text-xs text-zinc-300 mt-1">{t.noUsbDesc}</p>
            </div>
          </div>
        </SpotlightCard>
      )}

      {verdict === "driver_error" && (
        <SpotlightCard tone="amber">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-start gap-3 max-w-2xl">
              <ShieldAlert className="w-5 h-5 text-amber-300 shrink-0 mt-0.5" />
              <div>
                <h3 className="text-sm font-semibold text-amber-200">{t.driverErrorTitle}</h3>
                <p className="text-xs text-zinc-300 mt-1">{t.driverErrorDesc}</p>
              </div>
            </div>
            <SpotlightButton
              variant="primary"
              onClick={handleInstallDriver}
              disabled={installing}
            >
              <Wrench className="w-3.5 h-3.5" />
              <span>{installing ? t.installingDriver : t.installDriver}</span>
            </SpotlightButton>
          </div>
        </SpotlightCard>
      )}

      {verdict === "ready" && (
        <SpotlightCard tone="emerald">
          <div className="flex items-center gap-3">
            <CheckCircle2 className="w-5 h-5 text-emerald-400 shrink-0" />
            <div>
              <h3 className="text-sm font-semibold text-emerald-200">{t.readyTitle}</h3>
              <p className="text-xs text-zinc-300 mt-0.5">{report?.summary}</p>
            </div>
          </div>
        </SpotlightCard>
      )}

      <div className="grid grid-cols-1 lg:grid-cols-12 gap-5">
        <SpotlightCard className="lg:col-span-7 space-y-3">
          <div className="flex items-center gap-2">
            <Usb className="w-4 h-4 text-orange-400" />
            <h3 className="text-sm font-medium text-white">{t.mtpTitle}</h3>
          </div>
          <ol className="space-y-2.5 text-xs text-zinc-300 list-decimal list-inside">
            <li>{t.mtpStep1}</li>
            <li>{t.mtpStep2}</li>
            <li>{t.mtpStep3}</li>
            <li>{t.mtpStep4}</li>
          </ol>
        </SpotlightCard>

        <SpotlightCard tone="sky" className="lg:col-span-5 flex flex-col justify-between gap-4">
          <div>
            <h3 className="text-sm font-medium text-white">Google USB Driver & Windows 11</h3>
            <p className="text-xs text-zinc-400 mt-1.5">
              {report?.summary ?? t.driverErrorDesc}
            </p>
          </div>
          <div className="space-y-2.5">
            <SpotlightButton
              variant="primary"
              className="w-full justify-center"
              onClick={handleInstallDriver}
              disabled={installing}
            >
              <Wrench className="w-3.5 h-3.5" />
              <span>{installing ? t.installingDriver : t.installDriver}</span>
            </SpotlightButton>
            <div className="grid grid-cols-2 gap-2.5">
              <SpotlightButton size="sm" onClick={handleOpenUpdates}>
                <ExternalLink className="w-3 h-3" />
                <span className="truncate">{t.openUpdates}</span>
              </SpotlightButton>
              <SpotlightButton size="sm" onClick={handleOpenDevMgr}>
                <ExternalLink className="w-3 h-3" />
                <span className="truncate">{t.openDevMgr}</span>
              </SpotlightButton>
            </div>
          </div>
        </SpotlightCard>
      </div>

      <SpotlightCard>
        <h3 className="text-sm font-medium text-white mb-3">{t.tableTitle}</h3>
        {!report || report.devices.length === 0 ? (
          <div className="text-xs text-zinc-500 py-5 text-center">{t.emptyTable}</div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full text-left text-xs">
              <thead className="text-zinc-400 border-b border-white/[0.07]">
                <tr>
                  <th className="py-2 pr-3 font-medium">{lang === "es" ? "Dispositivo" : "Device"}</th>
                  <th className="py-2 pr-3 font-medium">Vendor</th>
                  <th className="py-2 pr-3 font-medium">{lang === "es" ? "Estado" : "Status"}</th>
                  <th className="py-2 font-medium">Instance ID</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-white/[0.05]">
                {report.devices.map((dev) => (
                  <tr key={dev.instance_id}>
                    <td className="py-2.5 pr-3 text-zinc-100">{dev.name}</td>
                    <td className="py-2.5 pr-3 text-zinc-300 font-mono text-[11px]">
                      {dev.vendor_label}
                    </td>
                    <td className="py-2.5 pr-3">
                      <span
                        className={`inline-flex items-center px-2 py-0.5 rounded-full text-[11px] font-mono border ${
                          dev.has_driver_error
                            ? "bg-amber-500/15 border-amber-400/35 text-amber-200"
                            : "bg-emerald-500/15 border-emerald-400/30 text-emerald-200"
                        }`}
                      >
                        {dev.has_driver_error
                          ? `Error ${dev.error_code ?? "?"}`
                          : dev.status}
                      </span>
                    </td>
                    <td className="py-2.5 font-mono text-[11px] text-zinc-500 break-all">
                      {dev.instance_id}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </SpotlightCard>
    </div>
  );
};
