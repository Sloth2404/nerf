/** Presentation helpers only; no transport or persistence behavior lives here. */

const BYTE_UNITS = ["B", "KB", "MB", "GB", "TB", "PB"] as const;

/** Human-readable binary size (1 KB = 1024 B), e.g. "2.4 MB". */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${Math.round(bytes)} B`;

  let value = bytes;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < BYTE_UNITS.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }

  const digits = value >= 100 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${BYTE_UNITS[unitIndex]}`;
}

/** Joins a list of item summaries with a middle dot, omitting empty parts. */
export function joinSummary(parts: string[]): string {
  return parts.filter((part) => part.length > 0).join(" · ");
}

export function pluralize(count: number, singular: string, plural = `${singular}s`): string {
  return `${count} ${count === 1 ? singular : plural}`;
}

/** Shortens a 16-group fingerprint for compact cards while keeping both ends. */
export function shortenFingerprint(fingerprint: string, edgeGroups = 3): string {
  const groups = fingerprint.trim().split(/\s+/).filter(Boolean);
  if (groups.length <= edgeGroups * 2 + 1) return fingerprint;
  return [
    ...groups.slice(0, edgeGroups),
    "···",
    ...groups.slice(-edgeGroups),
  ].join(" ");
}

export function platformLabel(platform: string): string {
  switch (platform.toLowerCase()) {
    case "windows":
      return "Windows";
    case "macos":
      return "macOS";
    case "linux":
      return "Linux";
    case "android":
      return "Android";
    case "ios":
      return "iOS";
    default:
      return platform;
  }
}

/** Transfer speed, e.g. "84.2 MB/s". Zero/unknown speeds render as an em dash. */
export function formatSpeed(bytesPerSecond: number): string {
  if (!Number.isFinite(bytesPerSecond) || bytesPerSecond <= 0) return "—";
  return `${formatBytes(bytesPerSecond)}/s`;
}

/** Compact remaining-time label, e.g. "42s", "3m 12s", "1h 4m". */
export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "—";
  const rounded = Math.ceil(seconds);
  if (rounded < 60) return `${rounded}s`;
  const minutes = Math.floor(rounded / 60);
  const secs = rounded % 60;
  if (minutes < 60) return `${minutes}m ${secs}s`;
  const hours = Math.floor(minutes / 60);
  return `${hours}h ${minutes % 60}m`;
}

/** Local date + time for history rows. */
export function formatDateTime(unixMs: number): string {
  if (!Number.isFinite(unixMs) || unixMs <= 0) return "—";
  return new Intl.DateTimeFormat(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(new Date(unixMs));
}

/** Shortens a 32-char device ID for narrow rows while keeping both ends. */
export function shortenId(value: string, head = 8, tail = 6): string {
  if (value.length <= head + tail + 1) return value;
  return `${value.slice(0, head)}…${value.slice(-tail)}`;
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error && error.message.trim()) return error.message;
  if (typeof error === "string" && error.trim()) return error;
  if (typeof error === "object" && error !== null && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string" && message.trim()) return message;
  }
  return "Something went wrong. Please try again.";
}
