import type { ButtonHTMLAttributes } from "react";

import { cn } from "../../shared/cn";

interface IconButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** Accessible name; also used as the native tooltip. */
  label: string;
  tone?: "plain" | "danger";
  size?: "sm" | "md";
}

export function IconButton({
  label,
  tone = "plain",
  size = "md",
  type = "button",
  className,
  ...props
}: IconButtonProps) {
  return (
    <button
      type={type}
      aria-label={label}
      title={label}
      className={cn(
        "inline-flex shrink-0 items-center justify-center rounded-[9px] transition-colors duration-150 disabled:pointer-events-none disabled:opacity-40 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]",
        size === "sm" ? "h-7 w-7" : "h-8 w-8",
        tone === "danger"
          ? "text-muted hover:bg-hover hover:text-danger"
          : "text-muted hover:bg-hover hover:text-ink",
        className,
      )}
      {...props}
    />
  );
}
