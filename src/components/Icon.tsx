/** Inline Fluent-style SVG icons (MIT-inspired geometry, no icon-font dependency). */
import type { ReactNode } from "react";

export type IconName =
  | "library"
  | "headphones"
  | "chart"
  | "settings"
  | "search"
  | "dismiss"
  | "checkmark"
  | "speaker"
  | "stop"
  | "add"
  | "edit"
  | "delete"
  | "upload"
  | "download"
  | "folder"
  | "arrow-right"
  | "replay"
  | "chevron-right"
  | "chevron-down"
  | "minimize"
  | "maximize"
  | "restore"
  | "info"
  | "warning"
  | "success"
  | "error"
  | "target";

const STROKE = {
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.4,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
};

const ICONS: Record<IconName, ReactNode> = {
  library: (
    <>
      <rect x="3.2" y="4.2" width="4" height="12" rx="1.2" {...STROKE} />
      <rect x="8.8" y="4.2" width="4" height="12" rx="1.2" {...STROKE} />
      <path d="M14.9 5.2l2.3.6-2 7.4-2.3-.6z" {...STROKE} />
    </>
  ),
  headphones: (
    <>
      <path d="M4 12v-2a6 6 0 0 1 12 0v2" {...STROKE} />
      <rect x="2.6" y="10.6" width="3.6" height="6.2" rx="1.6" {...STROKE} />
      <rect x="13.8" y="10.6" width="3.6" height="6.2" rx="1.6" {...STROKE} />
    </>
  ),
  chart: (
    <>
      <path d="M3.5 16.5h13" {...STROKE} />
      <rect x="4.6" y="9.5" width="2.8" height="5.4" rx="0.9" {...STROKE} />
      <rect x="8.8" y="5.5" width="2.8" height="9.4" rx="0.9" {...STROKE} />
      <rect x="13" y="11.5" width="2.8" height="3.4" rx="0.9" {...STROKE} />
    </>
  ),
  settings: (
    <>
      <path d="M3.2 6.4h13.6M3.2 13.6h13.6" {...STROKE} />
      <circle cx="7.2" cy="6.4" r="1.9" {...STROKE} fill="var(--surface-panel-solid)" />
      <circle cx="13" cy="13.6" r="1.9" {...STROKE} fill="var(--surface-panel-solid)" />
    </>
  ),
  search: (
    <>
      <circle cx="8.8" cy="8.8" r="4.6" {...STROKE} />
      <path d="M12.3 12.3l4 4" {...STROKE} />
    </>
  ),
  dismiss: <path d="M5.2 5.2l9.6 9.6M14.8 5.2l-9.6 9.6" {...STROKE} />,
  checkmark: <path d="M4.4 10.6l3.4 3.4 7.8-8.4" {...STROKE} />,
  speaker: (
    <>
      <path d="M3.6 8.2v3.6h2.6l3.5 3V4.4l-3.5 3z" {...STROKE} />
      <path d="M12.2 7.4a3.6 3.6 0 0 1 0 5.2M14.6 5.4a6.4 6.4 0 0 1 0 9.2" {...STROKE} />
    </>
  ),
  stop: <rect x="6" y="6" width="8" height="8" rx="1.6" fill="currentColor" />,
  add: <path d="M10 4.6v10.8M4.6 10h10.8" {...STROKE} />,
  edit: (
    <>
      <path d="M4.2 15.8l.8-3.4 8.2-8.2a1.7 1.7 0 0 1 2.4 0l.4.4a1.7 1.7 0 0 1 0 2.4L7.8 15l-3.6.8z" {...STROKE} />
    </>
  ),
  delete: (
    <>
      <path d="M4.4 6.2h11.2M8 6.2V4.8h4v1.4M5.8 6.2l.7 9.2h7l.7-9.2" {...STROKE} />
      <path d="M8.6 9v3.4M11.4 9v3.4" {...STROKE} />
    </>
  ),
  upload: (
    <>
      <path d="M10 3.8v8.2M6.8 6.8L10 3.8l3.2 3" {...STROKE} />
      <path d="M4.2 12.2v2.8a1.2 1.2 0 0 0 1.2 1.2h9.2a1.2 1.2 0 0 0 1.2-1.2v-2.8" {...STROKE} />
    </>
  ),
  download: (
    <>
      <path d="M10 12.6V4.4M6.8 9.6l3.2 3 3.2-3" {...STROKE} />
      <path d="M4.2 12.2v2.8a1.2 1.2 0 0 0 1.2 1.2h9.2a1.2 1.2 0 0 0 1.2-1.2v-2.8" {...STROKE} />
    </>
  ),
  folder: <path d="M3.4 6.2a1.4 1.4 0 0 1 1.4-1.4h3l1.6 2h6.8a1.4 1.4 0 0 1 1.4 1.4v7.2a1.4 1.4 0 0 1-1.4 1.4H4.8a1.4 1.4 0 0 1-1.4-1.4z" {...STROKE} />,
  "arrow-right": <path d="M4.4 10h11.2M11.6 6l4 4-4 4" {...STROKE} />,
  replay: (
    <>
      <path d="M5.2 8.6a5 5 0 1 1-.6 2.6" {...STROKE} />
      <path d="M4.6 4.4v4.4h4.4" {...STROKE} />
    </>
  ),
  "chevron-right": <path d="M8 4.8l5 5.2-5 5.2" {...STROKE} />,
  "chevron-down": <path d="M4.8 7.6l5.2 5 5.2-5" {...STROKE} />,
  minimize: <path d="M4.4 10h11.2" {...STROKE} strokeWidth={1.6} />,
  maximize: <rect x="4.8" y="4.8" width="10.4" height="10.4" rx="1.1" {...STROKE} strokeWidth={1.6} />,
  restore: (
    <>
      <rect x="3.8" y="6.6" width="9.6" height="9.6" rx="1.1" {...STROKE} strokeWidth={1.6} />
      <path d="M6.8 6.6V4.6h9.6v9.6h-2" {...STROKE} strokeWidth={1.6} />
    </>
  ),
  info: (
    <>
      <circle cx="10" cy="10" r="6.6" {...STROKE} />
      <path d="M10 9v4.6M10 6.6v.2" {...STROKE} />
    </>
  ),
  warning: (
    <>
      <path d="M10 3.6l7 12.2H3z" {...STROKE} />
      <path d="M10 8.4v3.4M10 14v.2" {...STROKE} />
    </>
  ),
  success: (
    <>
      <circle cx="10" cy="10" r="6.6" {...STROKE} />
      <path d="M6.8 10.2l2.2 2.2 4.4-4.6" {...STROKE} />
    </>
  ),
  error: (
    <>
      <circle cx="10" cy="10" r="6.6" {...STROKE} />
      <path d="M7.4 7.4l5.2 5.2M12.6 7.4l-5.2 5.2" {...STROKE} />
    </>
  ),
  target: (
    <>
      <circle cx="10" cy="10" r="6.4" {...STROKE} />
      <circle cx="10" cy="10" r="2.4" {...STROKE} />
      <path d="M10 3.4v2M10 14.6v2M3.4 10h2M14.6 10h2" {...STROKE} />
    </>
  ),
};

export interface IconProps {
  name: IconName;
  size?: number;
  className?: string;
  /** Filled variants are used for selected nav items only. */
  ariaHidden?: boolean;
}

export function Icon({ name, size = 16, className, ariaHidden = true }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 20 20"
      className={className}
      aria-hidden={ariaHidden ? "true" : undefined}
      focusable="false"
    >
      {ICONS[name]}
    </svg>
  );
}
