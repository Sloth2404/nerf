import { useId } from "react";

interface LogoMarkProps {
  size?: number;
  className?: string;
}

/**
 * Nerf's mark: a continuous white "N" ribbon on a blue-to-indigo squircle,
 * matching the app icon (scripts/generate-icons.py is the icon source of truth).
 */
export function LogoMark({ size = 24, className }: LogoMarkProps) {
  const rawId = useId();
  const uid = rawId.replace(/[^a-zA-Z0-9_-]/g, "");
  const bgId = `nerf-bg-${uid}`;
  const inkId = `nerf-ink-${uid}`;

  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 48 48"
      fill="none"
      className={className}
    >
      <defs>
        <linearGradient id={bgId} x1="5" y1="2.4" x2="43" y2="45.6" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#59CDFF" />
          <stop offset="0.4" stopColor="#0A84FF" />
          <stop offset="1" stopColor="#4F46E5" />
        </linearGradient>
        <linearGradient id={inkId} x1="17" y1="15" x2="31" y2="33" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#FFFFFF" />
          <stop offset="1" stopColor="#E8F1FF" />
        </linearGradient>
      </defs>
      <rect x="1.6" y="1.6" width="44.8" height="44.8" rx="12.6" fill={`url(#${bgId})`} />
      <rect
        x="1.6"
        y="1.6"
        width="44.8"
        height="44.8"
        rx="12.6"
        stroke="white"
        strokeOpacity="0.22"
        strokeWidth="0.55"
      />
      <path
        d="M15.75 32.35V15.75L32.25 32.25V15.65"
        stroke={`url(#${inkId})`}
        strokeWidth="6.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
