import { useId } from "react";
import { motion } from "framer-motion";

import { springSoft } from "../../animations/motion";
import { cn } from "../../shared/cn";

export interface SegmentOption<T extends string> {
  value: T;
  label: string;
}

interface SegmentedControlProps<T extends string> {
  value: T;
  options: ReadonlyArray<SegmentOption<T>>;
  onChange: (value: T) => void;
  ariaLabel: string;
  disabled?: boolean;
  className?: string;
}

/** macOS-style segmented picker with a sliding selection pill. */
export function SegmentedControl<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
  disabled = false,
  className,
}: SegmentedControlProps<T>) {
  const instanceId = useId();

  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className={cn(
        "inline-flex shrink-0 items-center rounded-[10px] border border-line bg-surface-2 p-[3px]",
        className,
      )}
    >
      {options.map((option) => {
        const selected = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={selected}
            disabled={disabled}
            onClick={() => {
              if (!selected) onChange(option.value);
            }}
            className={cn(
              "relative h-7 rounded-[7px] px-3 text-[12.5px] font-medium tracking-[-0.005em] transition-colors duration-150 disabled:pointer-events-none disabled:opacity-50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]",
              selected ? "text-ink" : "text-muted hover:text-ink",
            )}
          >
            {selected ? (
              <motion.span
                aria-hidden="true"
                layoutId={`segment-${instanceId}`}
                transition={springSoft}
                className="absolute inset-0 rounded-[7px] border border-line bg-surface shadow-[var(--shadow-sm)]"
              />
            ) : null}
            <span className="relative z-10">{option.label}</span>
          </button>
        );
      })}
    </div>
  );
}
