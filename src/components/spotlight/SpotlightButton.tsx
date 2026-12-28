import React from "react";
import type { SpotlightTone } from "../../types";
import { useSpotlightRef } from "./SpotlightProvider";

type ButtonVariant = "neutral" | "primary" | "danger" | "success" | "ghost";

interface SpotlightButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  tone?: SpotlightTone;
  size?: "sm" | "md";
}

const VARIANT_CLASSES: Record<ButtonVariant, string> = {
  neutral: "bg-white/[0.06] hover:bg-white/[0.10] text-zinc-100",
  primary: "bg-orange-500/85 hover:bg-orange-500 text-zinc-950 font-medium border-orange-400/50",
  danger: "bg-rose-500/18 hover:bg-rose-500/28 text-rose-200 border-rose-400/30",
  success: "bg-emerald-500/18 hover:bg-emerald-500/28 text-emerald-200 border-emerald-400/30",
  ghost: "bg-transparent hover:bg-white/[0.06] text-zinc-300 border-transparent",
};

const TONE_RGB: Record<SpotlightTone, string> = {
  default: "255, 255, 255",
  ember: "251, 146, 60",
  emerald: "52, 211, 153",
  amber: "251, 191, 36",
  rose: "251, 113, 133",
  sky: "56, 189, 248",
};

export const SpotlightButton: React.FC<SpotlightButtonProps> = ({
  variant = "neutral",
  tone,
  size = "md",
  className = "",
  style,
  children,
  type = "button",
  ...rest
}) => {
  const ref = useSpotlightRef();
  const resolvedTone: SpotlightTone =
    tone ??
    (variant === "primary"
      ? "ember"
      : variant === "danger"
        ? "rose"
        : variant === "success"
          ? "emerald"
          : "default");

  const sizeClass = size === "sm" ? "px-2.5 py-1.5 text-xs gap-1.5" : "px-3.5 py-2 text-xs gap-2";

  const cssVars: React.CSSProperties = {
    ...(style || {}),
    ["--spotlight-rgb" as string]: TONE_RGB[resolvedTone],
  };

  return (
    <button
      ref={ref}
      type={type}
      style={cssVars}
      className={`spotlight-btn inline-flex items-center justify-center rounded-lg cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed ${sizeClass} ${VARIANT_CLASSES[variant]} ${className}`}
      {...rest}
    >
      <span className="spotlight-content inline-flex items-center gap-1.5">{children}</span>
    </button>
  );
};
