import { motion } from "framer-motion";

import { springSoft } from "../../animations/motion";
import { cn } from "../../shared/cn";

interface ToggleProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** Accessible name for the switch. */
  label: string;
  disabled?: boolean;
}

export function Toggle({ checked, onChange, label, disabled = false }: ToggleProps) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={cn(
        "relative inline-flex h-[26px] w-[44px] shrink-0 items-center rounded-full border border-transparent p-[3px] transition-colors duration-200 disabled:pointer-events-none disabled:opacity-45 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-[var(--focus-ring)]",
        checked ? "bg-accent" : "bg-[var(--switch-off)]",
      )}
    >
      <motion.span
        aria-hidden="true"
        animate={{ x: checked ? 18 : 0 }}
        transition={springSoft}
        className="block h-5 w-5 rounded-full bg-white shadow-[0_1px_3px_rgba(0,0,0,0.28)]"
      />
    </button>
  );
}
