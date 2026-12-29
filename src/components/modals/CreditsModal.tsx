import React from "react";
import { Award, Code2, ExternalLink, Flame, Scale, Users, X } from "lucide-react";
import packageJson from "../../../package.json";
import { UI_TEXT } from "../../i18n/translations";
import type { Lang } from "../../types";
import { openExternalUrl } from "../../lib/tauri";
import { SpotlightButton } from "../spotlight/SpotlightButton";
import { SpotlightCard } from "../spotlight/SpotlightCard";

interface CreditsModalProps {
  lang: Lang;
  onClose: () => void;
}

const LINKS = {
  repo: "https://github.com/NGR-Devs/FireSweep",
  license: "https://github.com/NGR-Devs/FireSweep/blob/main/LICENSE",
  xdaRaspite:
    "https://xdaforums.com/t/rom-17-official-lineageos-24-0-for-amazon-fire-hd-8-hd-8-plus-12th-gen-2022-2024-raspite.4809791/",
  amazonOss: "https://github.com/amazon-oss",
  xdaHome: "https://xdaforums.com/",
  lineageRaspite: "https://download.lineageos.org/devices/raspite/builds",
};

export const CreditsModal: React.FC<CreditsModalProps> = ({ lang, onClose }) => {
  const t = UI_TEXT[lang].credits;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4"
      onClick={onClose}
    >
      <SpotlightCard
        tone="ember"
        className="w-full max-w-xl bg-zinc-900/95 border-white/15 space-y-4 max-h-[90vh] overflow-y-auto"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-3">
            <div className="w-10 h-10 rounded-xl bg-gradient-to-br from-orange-400 to-orange-600 flex items-center justify-center shadow-lg shadow-orange-500/20 shrink-0">
              <Flame className="w-5 h-5 text-zinc-950 stroke-[2.2]" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-white flex items-center gap-2">
                <span>{t.title}</span>
                <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-orange-500/15 border border-orange-400/30 text-orange-200">
                  v{packageJson.version}
                </span>
              </h3>
              <p className="text-[11px] text-zinc-400 mt-0.5">{t.subtitle}</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="text-zinc-400 hover:text-white cursor-pointer"
            aria-label={t.close}
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="rounded-xl border border-orange-400/25 bg-orange-500/[0.08] p-3.5 space-y-2">
          <div className="flex items-center gap-2 text-xs font-semibold text-orange-200">
            <Award className="w-4 h-4 text-orange-400" />
            <span>{t.authorSection}</span>
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <div className="text-sm font-semibold text-white">{t.authorName}</div>
              <p className="text-xs text-zinc-300 mt-0.5">{t.authorRole}</p>
            </div>
            <SpotlightButton
              size="sm"
              variant="primary"
              onClick={() => openExternalUrl(LINKS.repo)}
            >
              <ExternalLink className="w-3.5 h-3.5" />
              <span>{t.repoBtn}</span>
            </SpotlightButton>
          </div>
        </div>

        <div className="space-y-2.5">
          <div className="flex items-center gap-2 text-xs font-semibold text-sky-200">
            <Users className="w-4 h-4 text-sky-400" />
            <span>{t.xdaSection}</span>
          </div>

          <div className="rounded-lg border border-white/[0.08] bg-black/25 p-3 space-y-2 text-xs">
            <div>
              <div className="font-semibold text-zinc-100">{t.rortizTitle}</div>
              <p className="text-zinc-400 mt-0.5 leading-relaxed">{t.rortizDesc}</p>
            </div>
            <div className="flex flex-wrap gap-2">
              <SpotlightButton size="sm" onClick={() => openExternalUrl(LINKS.xdaRaspite)}>
                <ExternalLink className="w-3 h-3" />
                <span>{t.xdaThreadBtn}</span>
              </SpotlightButton>
            </div>
          </div>

          <div className="rounded-lg border border-white/[0.08] bg-black/25 p-3 space-y-2 text-xs">
            <div>
              <div className="font-semibold text-zinc-100">{t.communityTitle}</div>
              <p className="text-zinc-400 mt-0.5 leading-relaxed">{t.communityDesc}</p>
            </div>
            <div className="flex flex-wrap gap-2">
              <SpotlightButton size="sm" onClick={() => openExternalUrl(LINKS.amazonOss)}>
                <ExternalLink className="w-3 h-3" />
                <span>{t.amazonOssBtn}</span>
              </SpotlightButton>
              <SpotlightButton size="sm" onClick={() => openExternalUrl(LINKS.xdaHome)}>
                <ExternalLink className="w-3 h-3" />
                <span>{t.xdaHomeBtn}</span>
              </SpotlightButton>
            </div>
          </div>

          <div className="rounded-lg border border-white/[0.08] bg-black/25 p-3 space-y-2 text-xs">
            <div>
              <div className="font-semibold text-zinc-100">{t.lineageTitle}</div>
              <p className="text-zinc-400 mt-0.5 leading-relaxed">{t.lineageDesc}</p>
            </div>
            <div className="flex flex-wrap gap-2">
              <SpotlightButton size="sm" onClick={() => openExternalUrl(LINKS.lineageRaspite)}>
                <ExternalLink className="w-3 h-3" />
                <span>{t.lineageBtn}</span>
              </SpotlightButton>
            </div>
          </div>
        </div>

        <div className="rounded-lg border border-white/[0.08] bg-black/20 p-3 space-y-1.5 text-xs">
          <div className="flex items-center gap-2 font-semibold text-zinc-200">
            <Code2 className="w-3.5 h-3.5 text-emerald-400" />
            <span>{t.stackSection}</span>
          </div>
          <p className="text-[11px] text-zinc-400 leading-relaxed">{t.stackDesc}</p>
        </div>

        <div className="rounded-lg border border-white/[0.08] bg-black/20 p-3 space-y-2 text-xs">
          <div className="flex items-center gap-2 font-semibold text-zinc-200">
            <Scale className="w-3.5 h-3.5 text-amber-300" />
            <span>{t.licenseSection}</span>
          </div>
          <p className="text-[11px] text-zinc-400 leading-relaxed">{t.licenseDesc}</p>
          <div className="flex justify-between items-center gap-2 pt-1">
            <SpotlightButton size="sm" onClick={() => openExternalUrl(LINKS.license)}>
              <ExternalLink className="w-3 h-3" />
              <span>{t.viewLicenseBtn}</span>
            </SpotlightButton>
            <SpotlightButton size="sm" variant="primary" onClick={onClose}>
              {t.close}
            </SpotlightButton>
          </div>
        </div>
      </SpotlightCard>
    </div>
  );
};
