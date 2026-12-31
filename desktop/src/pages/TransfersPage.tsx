import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import {
  ArrowDownRight,
  ArrowLeftRight,
  ArrowUpRight,
  FolderOpen,
  Inbox,
  Pause,
  Play,
  RotateCcw,
  Send,
  Trash2,
  X,
} from "lucide-react";

import { staggerContainer } from "../animations/motion";
import { Rise } from "../components/motion/Rise";
import { PageHeader } from "../components/PageHeader";
import {
  isActiveStatus,
  isTerminalStatus,
  itemsTitle,
  MethodBadge,
  ProgressBar,
  RouteBadge,
  StatusPill,
  statusToneFor,
  TransferStateIcon,
} from "../components/transfers/transferUi";
import { Button } from "../components/ui/Button";
import { SegmentedControl, type SegmentOption } from "../components/ui/SegmentedControl";
import { useApp } from "../hooks/useApp";
import { useToast } from "../hooks/useToast";
import { backend } from "../services/backend";
import {
  errorMessage,
  formatBytes,
  formatDuration,
  formatSpeed,
  platformLabel,
} from "../shared/format";
import type { Navigate, TransferView } from "../shared/types";

type TransferFilter = "all" | "active" | "finished";
type TransferAction = "pause" | "resume" | "cancel" | "retry" | "discard" | "invite";

interface TransfersPageProps {
  onNavigate: Navigate;
}

function completionText(transfer: TransferView): string | null {
  switch (transfer.status) {
    case "connecting":
      return "Connecting directly over your local network…";
    case "waitingForApproval":
      return `Waiting for ${transfer.peer.name} to approve. Nothing is saved on their device until they accept.`;
    case "paused":
      return transfer.pausedBy === "local"
        ? "Paused. No data is moving until you resume."
        : `Paused by ${transfer.peer.name}. They can resume it from their device.`;
    case "verifying":
      return "Checking SHA-256 hashes before finishing…";
    case "completed":
      if (transfer.direction === "receive" && transfer.saveDir) {
        return `Saved to ${transfer.saveDir}`;
      }
      return "Delivered and verified by the recipient.";
    case "failed":
      if (transfer.canResume) {
        if (transfer.direction === "send") {
          return transfer.route === "internet"
            ? `${transfer.message ?? "The transfer was interrupted."} Open Internet transfer to resume with a new invitation code.`
            : `${transfer.message ?? "The transfer was interrupted."} Retry to resume from the last verified chunk.`;
        }
        return `${transfer.message ?? "The transfer was interrupted."} Partial files are kept so the sender can resume.`;
      }
      return transfer.message ?? "The transfer couldn't be completed.";
    case "rejected":
      return transfer.message ?? "The recipient declined this request.";
    case "canceled":
      return transfer.message ?? "This transfer was canceled.";
    case "transferring":
      return null;
  }
}

function TransferCard({
  transfer,
  busyAction,
  onAction,
  onOpenFolder,
}: {
  transfer: TransferView;
  busyAction: string | null;
  onAction: (action: TransferAction) => void;
  onOpenFolder: () => void;
}) {
  const percent =
    transfer.totalBytes > 0
      ? Math.min(100, (transfer.transferredBytes / transfer.totalBytes) * 100)
      : transfer.status === "completed"
        ? 100
        : 0;
  const shownPercent =
    transfer.status === "verifying" || transfer.status === "completed" ? 100 : percent;
  const remaining = Math.max(0, transfer.totalBytes - transfer.transferredBytes);
  const etaSeconds =
    transfer.speedBytesPerSec > 0 ? remaining / transfer.speedBytesPerSec : 0;
  const message = completionText(transfer);
  const showProgress = !["connecting", "waitingForApproval"].includes(transfer.status);
  const busy = busyAction !== null;
  const canPause = transfer.status === "transferring";
  const canResume =
    transfer.status === "paused" && transfer.pausedBy === "local";
  const canCancel =
    transfer.status === "connecting" ||
    transfer.status === "transferring" ||
    transfer.status === "paused";
  const canRetry =
    transfer.status === "failed" &&
    transfer.canResume &&
    transfer.direction === "send" &&
    transfer.route === "lan";
  const canResumeInternet =
    transfer.status === "failed" &&
    transfer.canResume &&
    transfer.direction === "send" &&
    transfer.route === "internet";
  const canDiscard =
    transfer.status === "failed" &&
    transfer.canResume &&
    transfer.direction === "receive";
  const canOpenFolder =
    transfer.direction === "receive" &&
    transfer.status === "completed" &&
    Boolean(transfer.saveDir);
  const hasActions =
    canPause ||
    canResume ||
    canCancel ||
    canRetry ||
    canResumeInternet ||
    canDiscard ||
    canOpenFolder;

  return (
    <article className="rounded-[24px] border border-line bg-surface p-5 shadow-[var(--shadow-sm)]">
      <div className="flex items-start gap-4">
        <TransferStateIcon tone={statusToneFor(transfer.status)}>
          {transfer.direction === "send" ? (
            <ArrowUpRight size={19} strokeWidth={2} />
          ) : (
            <ArrowDownRight size={19} strokeWidth={2} />
          )}
        </TransferStateIcon>

        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
            <div className="min-w-0">
              <h3 className="truncate text-[15px] font-semibold tracking-[-0.015em] text-ink">
                {itemsTitle(transfer.items)}
              </h3>
              <p className="mt-0.5 text-[12px] text-muted">
                {transfer.direction === "send" ? "To" : "From"} {transfer.peer.name} ·{" "}
                {platformLabel(transfer.peer.platform)}
              </p>
            </div>
            <div className="flex shrink-0 flex-wrap items-center gap-1.5">
              <StatusPill status={transfer.status} direction={transfer.direction} />
              <RouteBadge route={transfer.route} />
              {transfer.connectionMethod ? (
                <MethodBadge method={transfer.connectionMethod} />
              ) : null}
            </div>
          </div>

          {showProgress ? (
            <div className="mt-4">
              <ProgressBar
                value={shownPercent}
                tone={transfer.status === "paused" ? "neutral" : statusToneFor(transfer.status)}
              />
              <div className="mt-2.5 flex flex-wrap items-center justify-between gap-x-4 gap-y-1 text-[12px]">
                <span className="font-medium tabular-nums text-ink">
                  {formatBytes(transfer.transferredBytes)}{" "}
                  <span className="font-normal text-muted">
                    of {formatBytes(transfer.totalBytes)}
                  </span>
                </span>
                <span className="flex flex-wrap items-center gap-x-3 gap-y-1 tabular-nums text-muted">
                  {transfer.status === "transferring" ? (
                    <span>{formatSpeed(transfer.speedBytesPerSec)}</span>
                  ) : null}
                  {transfer.status === "transferring" &&
                  transfer.speedBytesPerSec > 0 &&
                  remaining > 0 ? (
                    <span>{formatDuration(etaSeconds)} left</span>
                  ) : null}
                  {transfer.totalFiles > 0 ? (
                    <span className="tabular-nums">
                      {transfer.completedFiles} of {transfer.totalFiles}{" "}
                      {transfer.totalFiles === 1 ? "file" : "files"}
                    </span>
                  ) : null}
                  <span className="tabular-nums">{Math.round(shownPercent)}%</span>
                </span>
              </div>
            </div>
          ) : null}

          {message ? (
            <p
              className={
                transfer.status === "failed" || transfer.status === "rejected"
                  ? "mt-3.5 flex items-start gap-2 break-words text-[12px] leading-[1.55] text-[var(--danger)]"
                  : "mt-3.5 break-words text-[12px] leading-[1.55] text-muted"
              }
            >
              {message}
            </p>
          ) : null}

          {hasActions ? (
            <div className="mt-4 flex flex-wrap items-center justify-end gap-2 border-t border-line pt-3.5">
              {canPause ? (
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={busy}
                  onClick={() => onAction("pause")}
                >
                  <Pause aria-hidden="true" size={13} strokeWidth={2} />
                  {busyAction === "pause" ? "Pausing…" : "Pause"}
                </Button>
              ) : null}
              {canResume ? (
                <Button
                  variant="primary"
                  size="sm"
                  disabled={busy}
                  onClick={() => onAction("resume")}
                >
                  <Play aria-hidden="true" size={13} strokeWidth={2} />
                  {busyAction === "resume" ? "Resuming…" : "Resume"}
                </Button>
              ) : null}
              {canRetry ? (
                <Button
                  variant="primary"
                  size="sm"
                  disabled={busy}
                  onClick={() => onAction("retry")}
                >
                  <RotateCcw aria-hidden="true" size={13} strokeWidth={2} />
                  {busyAction === "retry" ? "Retrying…" : "Retry transfer"}
                </Button>
              ) : null}
              {canResumeInternet ? (
                <Button
                  variant="primary"
                  size="sm"
                  disabled={busy}
                  onClick={() => onAction("invite")}
                >
                  <RotateCcw aria-hidden="true" size={13} strokeWidth={2} />
                  Resume via invitation
                </Button>
              ) : null}
              {canDiscard ? (
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={busy}
                  onClick={() => onAction("discard")}
                >
                  <Trash2 aria-hidden="true" size={13} strokeWidth={1.9} />
                  {busyAction === "discard" ? "Discarding…" : "Discard partial files"}
                </Button>
              ) : null}
              {canCancel ? (
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={busy}
                  onClick={() => onAction("cancel")}
                >
                  <X aria-hidden="true" size={13} strokeWidth={2} />
                  {busyAction === "cancel" ? "Canceling…" : "Cancel transfer"}
                </Button>
              ) : null}
              {canOpenFolder ? (
                <Button variant="secondary" size="sm" onClick={onOpenFolder}>
                  <FolderOpen aria-hidden="true" size={14} strokeWidth={1.8} />
                  Open folder
                </Button>
              ) : null}
            </div>
          ) : null}
        </div>
      </div>
    </article>
  );
}

export function TransfersPage({ onNavigate }: TransfersPageProps) {
  const {
    bootstrap,
    cancelTransfer,
    pauseTransfer,
    resumeTransfer,
    retryTransfer,
    discardPartial,
  } = useApp();
  const { showToast } = useToast();
  const [filter, setFilter] = useState<TransferFilter>("all");
  const [pending, setPending] = useState<Record<string, TransferAction>>({});

  const transfers = bootstrap?.engine.transfers ?? [];
  const activeCount = transfers.filter((transfer) => isActiveStatus(transfer.status)).length;
  const finishedCount = transfers.length - activeCount;

  // Drop pending markers once the engine reports the requested state.
  useEffect(() => {
    setPending((previous) => {
      const ids = Object.keys(previous);
      if (ids.length === 0) return previous;
      const next: Record<string, TransferAction> = {};
      for (const id of ids) {
        const action = previous[id]!;
        const transfer = transfers.find((item) => item.id === id);
        if (!transfer) continue;
        const stillRelevant =
          (action === "pause" && transfer.status === "transferring") ||
          (action === "resume" && transfer.status === "paused") ||
          (action === "cancel" && isActiveStatus(transfer.status)) ||
          (action === "retry" && transfer.status === "failed") ||
          (action === "discard" && transfer.status === "failed" && transfer.canResume);
        if (stillRelevant) next[id] = action;
      }
      return next;
    });
  }, [transfers]);

  const handleAction = async (transfer: TransferView, action: TransferAction) => {
    if (action === "invite") {
      onNavigate("internet", { transferId: transfer.id });
      return;
    }
    if (pending[transfer.id]) return;
    setPending((previous) => ({ ...previous, [transfer.id]: action }));
    try {
      if (action === "cancel") await cancelTransfer(transfer.id);
      else if (action === "pause") await pauseTransfer(transfer.id);
      else if (action === "resume") await resumeTransfer(transfer.id);
      else if (action === "retry") await retryTransfer(transfer.id);
      else await discardPartial(transfer.id);
    } catch (error) {
      setPending((previous) => {
        const next = { ...previous };
        delete next[transfer.id];
        return next;
      });
      const titles: Record<TransferAction, string> = {
        cancel: "Couldn't cancel the transfer",
        pause: "Couldn't pause the transfer",
        resume: "Couldn't resume the transfer",
        retry: "Couldn't retry the transfer",
        discard: "Couldn't discard the partial files",
        invite: "Couldn't resume the transfer",
      };
      showToast({
        kind: "error",
        title: titles[action],
        message: errorMessage(error),
      });
    }
  };

  const handleOpenFolder = async (transfer: TransferView) => {
    try {
      await backend.openHistoryLocation(transfer.id);
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't open the folder",
        message: errorMessage(error),
      });
    }
  };

  if (!bootstrap) return null;

  const filtered = transfers.filter((transfer) => {
    if (filter === "active") return isActiveStatus(transfer.status);
    if (filter === "finished") return isTerminalStatus(transfer.status);
    return true;
  });

  const filterOptions: ReadonlyArray<SegmentOption<TransferFilter>> = [
    { value: "all", label: `All ${transfers.length}` },
    { value: "active", label: `Active ${activeCount}` },
    { value: "finished", label: `Finished ${finishedCount}` },
  ];

  return (
    <motion.div variants={staggerContainer}>
      <Rise>
        <PageHeader
          title="Transfers"
          subtitle="Follow every file in motion — pause, resume, and verify in one quiet place."
          actions={
            transfers.length > 0 ? (
              <Button variant="secondary" size="sm" onClick={() => onNavigate("send")}>
                <Send aria-hidden="true" size={14} strokeWidth={1.9} />
                Send files
              </Button>
            ) : undefined
          }
        />
      </Rise>

      {transfers.length === 0 ? (
        <Rise>
          <section
            aria-labelledby="transfers-empty-heading"
            className="flex min-h-[452px] flex-col items-center justify-center rounded-[26px] border border-line bg-surface px-8 py-12 text-center shadow-[var(--shadow-sm)]"
          >
            <div
              aria-hidden="true"
              className="relative flex h-[116px] w-[116px] items-center justify-center"
            >
              <span className="absolute inset-0 -rotate-6 rounded-[32px] border border-line bg-surface-2/60" />
              <span className="absolute inset-[10px] rotate-3 rounded-[26px] border border-line bg-surface shadow-[var(--shadow-sm)]" />
              <span className="relative flex h-[52px] w-[52px] items-center justify-center rounded-[17px] border border-line bg-accent-soft text-accent-ink">
                <ArrowLeftRight size={22} strokeWidth={1.8} />
              </span>
            </div>

            <h2
              id="transfers-empty-heading"
              className="mt-5 text-[20px] font-semibold tracking-[-0.025em] text-ink"
            >
              Nothing in motion
            </h2>
            <p className="mt-2 max-w-[470px] text-[13.5px] leading-[1.6] text-muted">
              When you send or receive files on your local network, live progress, speed, and
              verification appear here. A transfer starts only after the recipient approves it,
              unless the device is trusted.
            </p>

            <div className="mt-6 flex flex-wrap items-center justify-center gap-2.5">
              <Button onClick={() => onNavigate("send")}>
                <ArrowUpRight aria-hidden="true" size={15} strokeWidth={2} />
                Send files
              </Button>
              <Button variant="secondary" onClick={() => onNavigate("receive")}>
                <Inbox aria-hidden="true" size={15} strokeWidth={1.9} />
                Receive files
              </Button>
            </div>

            <p className="mt-6 text-[11.5px] leading-relaxed text-faint">
              Files travel directly between devices — never through a cloud relay.
            </p>
          </section>
        </Rise>
      ) : (
        <>
          <Rise className="mb-5 flex flex-wrap items-center justify-between gap-3">
            <SegmentedControl<TransferFilter>
              ariaLabel="Filter transfers"
              value={filter}
              options={filterOptions}
              onChange={setFilter}
            />
            <p className="text-[11.5px] text-faint">
              This session only. Finished transfers are kept in History on this PC.
            </p>
          </Rise>

          {filtered.length === 0 ? (
            <Rise>
              <div className="flex min-h-[220px] flex-col items-center justify-center rounded-[24px] border border-line bg-surface px-6 py-10 text-center shadow-[var(--shadow-sm)]">
                <p className="text-[14px] font-semibold text-ink">
                  {filter === "active" ? "No active transfers" : "Nothing finished yet"}
                </p>
                <p className="mt-1 max-w-[360px] text-[12.5px] leading-relaxed text-muted">
                  {filter === "active"
                    ? "Everything from this session has finished. Start another send to see it here."
                    : "Completed, declined, canceled, and failed transfers will collect here."}
                </p>
              </div>
            </Rise>
          ) : (
            <div className="space-y-4">
              {filtered.map((transfer, index) => (
                <Rise key={transfer.id}>
                  <div style={{ animationDelay: `${index * 30}ms` }}>
                    <TransferCard
                      transfer={transfer}
                      busyAction={pending[transfer.id] ?? null}
                      onAction={(action) => void handleAction(transfer, action)}
                      onOpenFolder={() => void handleOpenFolder(transfer)}
                    />
                  </div>
                </Rise>
              ))}
            </div>
          )}
        </>
      )}
    </motion.div>
  );
}
