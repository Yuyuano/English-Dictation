/** App mark: graphite tile + accent waveform + caret (mirrors the .ico artwork). */
export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 28 28"
      aria-hidden="true"
      focusable="false"
      style={{ flex: "none" }}
    >
      <defs>
        <linearGradient id="logo-tile" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#23252c" />
          <stop offset="1" stopColor="#111217" />
        </linearGradient>
        <linearGradient id="logo-bars" x1="0" y1="0" x2="1" y2="0">
          <stop offset="0" stopColor="#7fb4ff" />
          <stop offset="1" stopColor="#479ef5" />
        </linearGradient>
      </defs>
      <rect x="0.5" y="0.5" width="27" height="27" rx="6.4" fill="url(#logo-tile)" stroke="rgba(255,255,255,0.16)" strokeWidth="1" />
      <g fill="url(#logo-bars)">
        <rect x="7" y="11.2" width="2.6" height="5.6" rx="1.3" />
        <rect x="10.9" y="8.6" width="2.6" height="10.8" rx="1.3" />
        <rect x="14.8" y="6.6" width="2.6" height="14.8" rx="1.3" fill="#a9cbff" />
        <rect x="18.7" y="9.6" width="2.6" height="8.8" rx="1.3" />
      </g>
      <rect x="22.4" y="12.4" width="1.6" height="3.2" rx="0.8" fill="rgba(255,255,255,0.86)" />
    </svg>
  );
}
