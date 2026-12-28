import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronUp,
  Copy,
  Download,
  Terminal,
  Trash2,
} from "lucide-react";
import { UI_TEXT } from "../../i18n/translations";
import type { DownloadProgress, Lang, LogEntry, OperationProgress } from "../../types";
import { formatBytes } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";

interface TerminalDrawerProps {
  logs: LogEntry[];
  open: boolean;
  onToggle: () => void;
  onClear: () => void;
  onExportReport: () => void;
  lang: Lang;
  activeDownload: DownloadProgress | null;
  activeOp: OperationProgress | null;
}

const LEVEL_COLOR: Record<string, string> = {
  info: "text-zinc-300",
  success: "text-emerald-300",
  warn: "text-amber-300",
  error: "text-rose-300",
};

export const TerminalDrawer: React.FC<TerminalDrawerProps> = ({
  logs,
  open,
  onToggle,
  onClear,
  onExportReport,
  lang,
  activeDownload,
  activeOp,
}) => {
  const t = UI_TEXT[lang].terminal;
  const [filter, setFilter] = useState<string>("all");
  const [copied, setCopied] = useState(false);
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const visibleLogs = useMemo(() => {
    if (filter === "all") return logs;
    return logs.filter((entry) => entry.level === filter);
  }, [logs, filter]);

  useEffect(() => {
    if (open && scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [visibleLogs.length, open]);

  const handleCopy = async () => {
    const text = visibleLogs
      .map((l) =>
        l.command
          ? `[${l.timestamp}] [${l.level.toUpperCase()}] [${l.source}] $ ${l.command} :: ${l.message}`
          : `[${l.timestamp}] [${l.level.toUpperCase()}] [${l.source}] ${l.message}`,
      )
      .join("\n");
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard may be restricted in headless contexts
    }
  };

  const showProgressBar =
    (activeDownload && activeDownload.status === "downloading") ||
    (activeOp && !activeOp.done);

  return (
    <div
      className={`shrink-0 border-t border-white/[0.08] bg-zinc-950/88 backdrop-blur-xl transition-all duration-200 flex flex-col ${
        open ? "h-60" : "h-9"
      }`}
    >
      <div className="h-9 shrink-0 px-3 flex items-center justify-between gap-2 border-b border-white/[0.05]">
        <button
          type="button"
          onClick={onToggle}
          className="flex items-center gap-2 text-xs text-zinc-300 hover:text-white cursor-pointer"
        >
          <Terminal className="w-3.5 h-3.5 text-orange-400" />
          <span className="font-medium">{t.title}</span>
          <span className="font-mono text-[11px] text-zinc-500">({logs.length})</span>
          {open ? (
            <ChevronDown className="w-3.5 h-3.5 text-zinc-500" />
          ) : (
            <ChevronUp className="w-3.5 h-3.5 text-zinc-500" />
          )}
        </button>

        {showProgressBar && (
          <div className="hidden md:flex items-center gap-2 text-[11px] text-orange-200 flex-1 max-w-md mx-4">
            <span className="truncate">
              {activeDownload && activeDownload.status === "downloading"
                ? `${activeDownload.label} (${formatBytes(activeDownload.downloaded_bytes)})`
                : activeOp?.message}
            </span>
            <div className="flex-1 h-1.5 rounded-full bg-white/10 overflow-hidden">
              <div
                className="h-full bg-orange-400 transition-all duration-150"
                style={{
                  width: `${Math.min(
                    100,
                    Math.max(
                      4,
                      activeDownload && activeDownload.status === "downloading"
                        ? (activeDownload.percent ?? 15)
                        : (activeOp?.percent ?? 15),
                    ),
                  )}%`,
                }}
              />
            </div>
          </div>
        )}

        <div className="flex items-center gap-1.5">
          {open && (
            <select
              value={filter}
              onChange={(e) => setFilter(e.target.value)}
              className="bg-white/[0.05] border border-white/[0.08] rounded px-2 py-0.5 text-[11px] text-zinc-300 outline-none"
            >
              <option value="all">{t.allLevels}</option>
              <option value="info">INFO</option>
              <option value="success">OK</option>
              <option value="warn">WARN</option>
              <option value="error">ERROR</option>
            </select>
          )}
          <SpotlightButton size="sm" variant="ghost" onClick={handleCopy} className="h-6 py-0 px-2">
            {copied ? (
              <Check className="w-3 h-3 text-emerald-400" />
            ) : (
              <Copy className="w-3 h-3" />
            )}
            <span className="text-[11px]">{copied ? t.copied : t.copy}</span>
          </SpotlightButton>
          <SpotlightButton
            size="sm"
            variant="ghost"
            onClick={onExportReport}
            className="h-6 py-0 px-2"
          >
            <Download className="w-3 h-3" />
            <span className="text-[11px]">{t.exportReport}</span>
          </SpotlightButton>
          {open && (
            <SpotlightButton size="sm" variant="ghost" onClick={onClear} className="h-6 py-0 px-2">
              <Trash2 className="w-3 h-3" />
              <span className="text-[11px]">{t.clear}</span>
            </SpotlightButton>
          )}
        </div>
      </div>

      {open && (
        <div
          ref={scrollRef}
          className="flex-1 overflow-y-auto px-3 py-2 font-mono text-[11px] leading-relaxed select-text"
        >
          {visibleLogs.length === 0 ? (
            <div className="text-zinc-500 italic">{t.empty}</div>
          ) : (
            visibleLogs.map((entry) => (
              <div key={entry.id} className="py-0.5 border-b border-white/[0.025] break-all">
                <span className="text-zinc-600 mr-2">
                  {entry.timestamp.slice(11, 19)}
                </span>
                <span className="text-orange-400/90 mr-2">[{entry.source}]</span>
                {entry.command && (
                  <span className="text-sky-300 mr-2">$ {entry.command}</span>
                )}
                <span className={LEVEL_COLOR[entry.level] ?? "text-zinc-300"}>
                  {entry.message}
                </span>
              </div>
            ))
          )}
        </div>
      )}
    </div>
  );
};
