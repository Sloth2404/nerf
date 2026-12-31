import type { ReactNode } from "react";

import { cn } from "../../shared/cn";
import type {
  TransferDirection,
  TransferItemSummary,
  TransferRoute,
  TransferStatus,
  TransportMethod,
} from "../../shared/types";

export function isActiveStatus(status: TransferStatus): boolean {
  return !["completed", "failed", "rejected", "canceled"].includes(status);
}

export function isTerminalStatus(status: TransferStatus): boolean {
  return !isActiveStatus(status);
}

export function statusLabel(status: TransferStatus, direction: TransferDirection): string {
  switch (status) {
    case "connecting":
      return "Connecting";
    case "waitingForApproval":
      return "Awaiting approval";
    case "transferring":
      return direction === "receive" ? "Receiving" : "Sending";
    case "paused":
      return "Paused";
    case "verifying":
      return "Verifying";
    case "completed":
      return "Completed";
    case "failed":
      return "Failed";
    case "rejected":
      return "Declined";
    case "canceled":
      return "Canceled";
  }
}

type StatusTone = "accent" | "success" | "danger" | "neutral";

function statusTone(status: TransferStatus): StatusTone {
  switch (status) {
    case "connecting":
    case "waitingForApproval":
    case "paused":
      return "neutral";
    case "transferring":
    case "verifying":
      return "accent";
    case "completed":
      return "success";
    case "failed":
    case "rejected":
      return "danger";
    case "canceled":
      return "neutral";
  }
}

const TONE_CLASSES: Record<StatusTone, string> = {
  accent: "border-transparent bg-accent-soft text-accent-ink",
  success: "border-transparent bg-surface-2 text-[var(--success)]",
  danger: "border-transparent bg-surface-2 text-[var(--danger)]",
  neutral: "border-line bg-surface-2 text-muted",
};

export function StatusPill({
  status,
  direction,
  className,
}: {
  status: TransferStatus;
  direction: TransferDirection;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center rounded-full border px-2.5 py-[3px] text-[10.5px] font-semibold tracking-[-0.005em]",
        TONE_CLASSES[statusTone(status)],
        className,
      )}
    >
      {statusLabel(status, direction)}
    </span>
  );
}

export function TrustedBadge({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center gap-1 rounded-full border border-transparent bg-surface-2 px-2 py-[3px] text-[10.5px] font-semibold text-[var(--success)]",
        className,
      )}
    >
      Trusted
    </span>
  );
}

export function RouteBadge({ route, className }: { route: TransferRoute; className?: string }) {
  if (route !== "internet") return null;
  return (
    <span
      className={cn(
        "inline-flex shrink-0 items-center rounded-full border border-line bg-surface-2 px-2 py-[3px] text-[10.5px] font-semibold text-muted",
        className,
      )}
    >
      Internet
    </span>
  );
}

export function MethodBadge({ method }: { method: TransportMethod }) {
  return (
    <span className="inline-flex shrink-0 items-center gap-1.5 rounded-full border border-line bg-surface-2 px-2 py-[3px] text-[10.5px] font-semibold text-muted">
      <span
        aria-hidden="true"
        className="h-1.5 w-1.5 rounded-full"
        style={{ backgroundColor: method === "quic" ? "var(--success)" : "var(--accent)" }}
      />
      {method === "quic" ? "QUIC" : "TCP fallback"}
    </span>
  );
}

export function MethodChips({ methods }: { methods: TransportMethod[] }) {
  if (methods.length === 0) return null;
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      {methods.map((method) => (
        <span
          key={method}
          className="inline-flex items-center rounded-md border border-line bg-surface-2 px-1.5 py-[2px] text-[10px] font-semibold tracking-[0.01em] text-muted"
        >
          {method === "quic" ? "QUIC" : "TCP"}
        </span>
      ))}
    </span>
  );
}

export function itemsTitle(items: TransferItemSummary[]): string {
  if (items.length === 0) return "Transfer";
  const first = items[0]!.name;
  if (items.length === 1) return first;
  return `${first} + ${items.length - 1} more`;
}

export function itemsSummaryLine(
  items: TransferItemSummary[],
  totalFiles: number,
  folderCount: number,
  totalBytes: number,
  formatBytes: (bytes: number) => string,
  pluralize: (count: number, singular: string) => string,
): string {
  const parts: string[] = [];
  if (totalFiles > 0) parts.push(pluralize(totalFiles, "file"));
  if (folderCount > 0) parts.push(pluralize(folderCount, "folder"));
  if (totalBytes > 0) parts.push(formatBytes(totalBytes));
  if (parts.length === 0) return itemsTitle(items);
  return parts.join(" · ");
}

export function ProgressBar({
  value,
  tone = "accent",
  className,
}: {
  value: number;
  tone?: "accent" | "success" | "danger" | "neutral";
  className?: string;
}) {
  const width = Math.max(0, Math.min(100, value));
  const color =
    tone === "success"
      ? "var(--success)"
      : tone === "danger"
        ? "var(--danger)"
        : tone === "neutral"
          ? "var(--text-tertiary)"
          : "var(--accent)";
  return (
    <div
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(width)}
      className={cn("h-1.5 w-full overflow-hidden rounded-full bg-surface-2", className)}
    >
      <div
        className="h-full rounded-full transition-[width] duration-150 ease-linear"
        style={{ width: `${width}%`, backgroundColor: color }}
      />
    </div>
  );
}

export function TransferStateIcon({
  children,
  tone = "accent",
  className,
}: {
  children: ReactNode;
  tone?: "accent" | "success" | "danger" | "neutral";
  className?: string;
}) {
  const toneClass =
    tone === "success"
      ? "border-line bg-surface-2 text-[var(--success)]"
      : tone === "danger"
        ? "border-line bg-surface-2 text-[var(--danger)]"
        : tone === "neutral"
          ? "border-line bg-surface-2 text-muted"
          : "border-line bg-accent-soft text-accent-ink";
  return (
    <span
      aria-hidden="true"
      className={cn(
        "flex h-11 w-11 shrink-0 items-center justify-center rounded-[14px] border",
        toneClass,
        className,
      )}
    >
      {children}
    </span>
  );
}

export function statusToneFor(status: TransferStatus): StatusTone {
  return statusTone(status);
}
