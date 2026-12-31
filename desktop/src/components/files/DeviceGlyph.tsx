import { Laptop, Monitor, Smartphone, type LucideIcon } from "lucide-react";

import { cn } from "../../shared/cn";

function iconForPlatform(platform: string): LucideIcon {
  switch (platform.toLowerCase()) {
    case "android":
    case "ios":
      return Smartphone;
    case "macos":
    case "linux":
      return Laptop;
    default:
      return Monitor;
  }
}

interface DeviceGlyphProps {
  platform: string;
  size?: "sm" | "md" | "lg";
  className?: string;
}

/** Platform-aware device tile used on recipient cards, requests, and Home. */
export function DeviceGlyph({ platform, size = "md", className }: DeviceGlyphProps) {
  const Icon = iconForPlatform(platform);
  const dimensions =
    size === "lg"
      ? "h-12 w-12 rounded-[15px]"
      : size === "sm"
        ? "h-9 w-9 rounded-[11px]"
        : "h-10 w-10 rounded-[13px]";
  const iconSize = size === "lg" ? 20 : size === "sm" ? 16 : 18;
  return (
    <span
      aria-hidden="true"
      className={cn(
        "flex shrink-0 items-center justify-center border border-line bg-surface-2 text-muted",
        dimensions,
        className,
      )}
    >
      <Icon size={iconSize} strokeWidth={1.8} />
    </span>
  );
}
