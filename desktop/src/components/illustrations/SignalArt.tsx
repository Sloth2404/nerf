import { motion } from "framer-motion";

import { EASE_OUT } from "../../animations/motion";
import { LogoMark } from "../brand/LogoMark";

interface SignalArtProps {
  /** When false (Reduce motion), skip even the one-time entrance ripple. */
  animated?: boolean;
}

/**
 * Home hero illustration: quiet concentric rings around the Nerf mark.
 * A single ripple plays when the page enters, then everything rests so the
 * idle shell consumes no continuous animation budget. Flat strokes only.
 */
export function SignalArt({ animated = true }: SignalArtProps) {
  return (
    <div
      aria-hidden="true"
      className="relative hidden h-[248px] w-[248px] shrink-0 items-center justify-center sm:flex lg:h-[272px] lg:w-[272px]"
    >
      <svg viewBox="0 0 272 272" fill="none" className="absolute inset-0 h-full w-full">
        <circle cx="136" cy="136" r="128" stroke="var(--border)" strokeWidth="1" />
        <circle
          cx="136"
          cy="136"
          r="96"
          stroke="var(--border)"
          strokeWidth="1"
          strokeDasharray="2 8"
          strokeLinecap="round"
        />
        <circle cx="136" cy="136" r="62" stroke="var(--border-strong)" strokeWidth="1" />
        <circle cx="136" cy="9" r="4" fill="var(--accent)" />
        <circle cx="237" cy="201" r="2.5" fill="var(--text-tertiary)" />
        <circle cx="41" cy="89" r="2.5" fill="var(--text-tertiary)" />
      </svg>

      <span
        className="absolute h-[104px] w-[104px] rounded-full border"
        style={{ borderColor: "var(--accent-soft-strong)" }}
      />
      {animated ? (
        <motion.span
          className="absolute h-[104px] w-[104px] rounded-full border"
          style={{ borderColor: "var(--accent)" }}
          initial={{ scale: 0.94, opacity: 0.5 }}
          animate={{ scale: 1.32, opacity: 0 }}
          transition={{ duration: 2.1, ease: EASE_OUT }}
        />
      ) : null}

      <div className="relative flex h-[88px] w-[88px] items-center justify-center rounded-[28px] border border-line bg-surface shadow-[var(--shadow-md)]">
        <LogoMark size={50} />
      </div>

      <span className="absolute bottom-[16px] rounded-full border border-line bg-surface px-3 py-1 text-[10.5px] font-semibold tracking-[0.015em] text-muted shadow-[var(--shadow-sm)]">
        Device to device
      </span>
    </div>
  );
}
