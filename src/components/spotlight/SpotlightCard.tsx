import React from "react";
import type { SpotlightTone } from "../../types";
import { useSpotlightRef } from "./SpotlightProvider";

const TONE_RGB: Record<SpotlightTone, string> = {
  default: "255, 255, 255",
  ember: "249, 115, 22",
  emerald: "16, 185, 129",
  amber: "245, 158, 11",
  rose: "244, 63, 94",
  sky: "56, 189, 248",
};

interface SpotlightCardProps extends React.HTMLAttributes<HTMLDivElement> {
  tone?: SpotlightTone;
  radius?: number;
  padded?: boolean;
}

export const SpotlightCard: React.FC<SpotlightCardProps> = ({
  tone = "default",
  radius = 360,
  padded = true,
  className = "",
  style,
  children,
  ...rest
}) => {
  const ref = useSpotlightRef();

  const cssVars: React.CSSProperties = {
    ...(style || {}),
    ["--spotlight-rgb" as string]: TONE_RGB[tone],
    ["--spotlight-radius" as string]: `${radius}px`,
    ["--spotlight-fill-alpha" as string]: tone === "default" ? "0.055" : "0.095",
    ["--spotlight-border-alpha" as string]: tone === "default" ? "0.34" : "0.52",
  };

  return (
    <div
      ref={ref}
      style={cssVars}
      className={`spotlight-surface rounded-xl ${padded ? "p-4" : ""} ${className}`}
      {...rest}
    >
      <div className="spotlight-content">{children}</div>
    </div>
  );
};
