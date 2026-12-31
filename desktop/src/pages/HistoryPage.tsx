import { useState } from "react";
import { motion } from "framer-motion";
import {
  ArrowDownRight,
  ArrowUpRight,
  Clock,
  FolderOpen,
  LoaderCircle,
  RotateCcw,
  Trash2,
} from "lucide-react";

import { staggerContainer } from "../animations/motion";
import { Rise } from "../components/motion/Rise";
import { PageHeader } from "../components/PageHeader";
import {
  isTerminalStatus,
  itemsTitle,
  MethodBadge,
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
  formatDateTime,
  platformLabel,
  pluralize,
} from "../shared/format";
import type { HistoryRecord, Navigate } from "../shared/types";

type HistoryFilter = "all" | "sent" | "received";

interface HistoryPageProps {
  onNavigate: Navigate;
}

export function HistoryPage({ onNavigate }: HistoryPageProps) {
  const { bootstrap, retryTransfer, discardPartial } = useApp();
  const { showToast } = useToast();
  const [filter, setFilter] = useState<HistoryFilter>("all");
  const [openingId, setOpeningId] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  if (!bootstrap) return null;

  const history = bootstrap.engine.history;
  const sentCount = history.filter((record) => record.direction === "send").length;
  const receivedCount = history.length - sentCount;

  const handleOpenFolder = async (record: HistoryRecord) => {
    if (openingId) return;
    setOpeningId(record.id);
    try {
      await backend.openHistoryLocation(record.id);
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't open the folder",
        message: errorMessage(error),
      });
    } finally {
      setOpeningId(null);
    }
  };

  const handleRetry = async (record: HistoryRecord) => {
    if (busyId) return;
    setBusyId(record.id);
    try {
      await retryTransfer(record.id);
      showToast({
        kind: "success",
        title: "Retrying from the last verified chunk",
        message: `Nerf is reconnecting to ${record.peer.name}.`,
      });
      onNavigate("transfers");
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't resume the transfer",
        message: errorMessage(error),
      });
    } finally {
      setBusyId(null);
    }
  };

  const handleDiscard = async (record: HistoryRecord) => {
    if (busyId) return;
    setBusyId(record.id);
    try {
      await discardPartial(record.id);
      showToast({
        kind: "success",
        title: "Partial files discarded",
        message: "The incomplete download was removed from your PC.",
      });
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't discard the partial files",
        message: errorMessage(error),
      });
    } finally {
      setBusyId(null);
    }
  };

  const filterOptions: ReadonlyArray<SegmentOption<HistoryFilter>> = [
    { value: "all", label: `All ${history.length}` },
    { value: "sent", label: `Sent ${sentCount}` },
    { value: "received", label: `Received ${receivedCount}` },
  ];

  const filtered = history.filter((record) => {
    if (filter === "sent") return record.direction === "send";
    if (filter === "received") return record.direction === "receive";
    return true;
  });

  return (
    <motion.div variants={staggerContainer}>
      <Rise>
        <PageHeader
          title="History"
          subtitle="A private record of files you've sent and received, kept only on this PC."
        />
      </Rise>

      {history.length === 0 ? (
        <Rise>
          <section
            aria-labelledby="history-empty-heading"
            className="flex min-h-[452px] flex-col items-center justify-center rounded-[26px] border border-line bg-surface px-8 py-12 text-center shadow-[var(--shadow-sm)]"
          >
            <div className="relative flex h-[68px] w-[68px] items-center justify-center">
              <span className="absolute inset-0 rounded-full border border-line" />
              <span className="absolute inset-[9px] rounded-full border border-dashed border-line-strong" />
              <span className="relative flex h-9 w-9 items-center justify-center rounded-[12px] bg-surface-2 text-muted">
                <Clock aria-hidden="true" size={18} strokeWidth={1.8} />
              </span>
            </div>

            <h2
              id="history-empty-heading"
              className="mt-5 text-[20px] font-semibold tracking-[-0.025em] text-ink"
            >
              No transfer history yet
            </h2>
            <p className="mt-2 max-w-[460px] text-[13.5px] leading-[1.6] text-muted">
              Files you send and receive on your local network will be listed here with the
              device, date, size, and verification status. Nothing is uploaded to a server to
              build this list.
            </p>

            <div className="mt-6 flex flex-wrap items-center justify-center gap-2.5">
              <Button onClick={() => onNavigate("send")}>
                <ArrowUpRight aria-hidden="true" size={15} strokeWidth={2} />
                Send files
              </Button>
              <Button variant="secondary" onClick={() => onNavigate("receive")}>
                <ArrowDownRight aria-hidden="true" size={15} strokeWidth={2} />
                Receive files
              </Button>
            </div>

            <p className="mt-6 text-[11.5px] leading-relaxed text-faint">
              Up to 200 finished transfers are kept locally.
            </p>
          </section>
        </Rise>
      ) : (
        <>
          <Rise className="mb-5 flex flex-wrap items-center justify-between gap-3">
            <SegmentedControl<HistoryFilter>
              ariaLabel="Filter history"
              value={filter}
              options={filterOptions}
              onChange={setFilter}
            />
            <p className="text-[11.5px] text-faint">
              Stored only on this PC · {pluralize(history.length, "transfer")}
            </p>
          </Rise>

          {filtered.length === 0 ? (
            <Rise>
              <div className="flex min-h-[200px] flex-col items-center justify-center rounded-[24px] border border-line bg-surface px-6 py-10 text-center shadow-[var(--shadow-sm)]">
                <p className="text-[14px] font-semibold text-ink">
                  {filter === "sent" ? "Nothing sent yet" : "Nothing received yet"}
                </p>
                <p className="mt-1 max-w-[360px] text-[12.5px] leading-relaxed text-muted">
                  {filter === "sent"
                    ? "Files you send will be listed here, with a shortcut to send them again."
                    : "Accepted incoming transfers will be listed here with a shortcut to their folder."}
                </p>
              </div>
            </Rise>
          ) : (
            <div className="space-y-3">
              {filtered.map((record) => {
                const canRepeat = record.direction === "send" && record.sourcePaths.length > 0;
                const canOpenFolder =
                  record.direction === "receive" && Boolean(record.saveDir);
                const canResumeSendLan =
                  record.direction === "send" &&
                  record.status === "failed" &&
                  record.canResume &&
                  record.route === "lan";
                const canResumeSendInternet =
                  record.direction === "send" &&
                  record.status === "failed" &&
                  record.canResume &&
                  record.route === "internet";
                const canDiscardReceive =
                  record.direction === "receive" &&
                  record.status === "failed" &&
                  record.canResume;
                const showMessage =
                  record.message && !["completed", "transferring"].includes(record.status);
                return (
                  <Rise key={record.id}>
                    <article className="rounded-[22px] border border-line bg-surface p-4 shadow-[var(--shadow-sm)]">
                      <div className="flex items-start gap-3.5">
                        <TransferStateIcon tone={statusToneFor(record.status)}>
                          {record.direction === "send" ? (
                            <ArrowUpRight size={18} strokeWidth={2} />
                          ) : (
                            <ArrowDownRight size={18} strokeWidth={2} />
                          )}
                        </TransferStateIcon>

                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
                            <div className="min-w-0">
                              <h3 className="truncate text-[14px] font-semibold tracking-[-0.01em] text-ink">
                                {itemsTitle(record.items)}
                              </h3>
                              <p className="mt-0.5 text-[12px] text-muted">
                                {record.direction === "send" ? "To" : "From"} {record.peer.name}{" "}
                                · {platformLabel(record.peer.platform)}
                              </p>
                            </div>
                            <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                              <StatusPill
                                status={record.status}
                                direction={record.direction}
                              />
                              <RouteBadge route={record.route} />
                              {record.connectionMethod ? (
                                <MethodBadge method={record.connectionMethod} />
                              ) : null}
                            </div>
                          </div>

                          <div className="mt-2 flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[12px] text-muted">
                            <span>{formatDateTime(record.finishedAtUnixMs)}</span>
                            <span className="text-faint">·</span>
                            <span>{formatBytes(record.totalBytes)}</span>
                            {record.totalFiles > 0 ? (
                              <>
                                <span className="text-faint">·</span>
                                <span>{pluralize(record.totalFiles, "file")}</span>
                              </>
                            ) : null}
                          </div>

                          {showMessage && isTerminalStatus(record.status) ? (
                            <p
                              className={
                                record.status === "failed" || record.status === "rejected"
                                  ? "mt-2 break-words text-[12px] leading-[1.55] text-[var(--danger)]"
                                  : "mt-2 break-words text-[12px] leading-[1.55] text-muted"
                              }
                            >
                              {record.message}
                            </p>
                          ) : null}

                          {canRepeat ||
                          canOpenFolder ||
                          canResumeSendLan ||
                          canResumeSendInternet ||
                          canDiscardReceive ? (
                            <div className="mt-3 flex flex-wrap items-center gap-1.5">
                              {canResumeSendInternet ? (
                                <Button
                                  variant="primary"
                                  size="sm"
                                  onClick={() =>
                                    onNavigate("internet", { transferId: record.id })
                                  }
                                >
                                  <RotateCcw aria-hidden="true" size={13} strokeWidth={2} />
                                  Resume via invitation
                                </Button>
                              ) : null}
                              {canResumeSendLan ? (
                                <Button
                                  variant="primary"
                                  size="sm"
                                  disabled={busyId === record.id}
                                  onClick={() => void handleRetry(record)}
                                >
                                  {busyId === record.id ? (
                                    <LoaderCircle
                                      aria-hidden="true"
                                      size={13}
                                      className="animate-spin"
                                    />
                                  ) : (
                                    <RotateCcw
                                      aria-hidden="true"
                                      size={13}
                                      strokeWidth={2}
                                    />
                                  )}
                                  Resume transfer
                                </Button>
                              ) : null}
                              {canDiscardReceive ? (
                                <Button
                                  variant="secondary"
                                  size="sm"
                                  disabled={busyId === record.id}
                                  onClick={() => void handleDiscard(record)}
                                >
                                  {busyId === record.id ? (
                                    <LoaderCircle
                                      aria-hidden="true"
                                      size={13}
                                      className="animate-spin"
                                    />
                                  ) : (
                                    <Trash2
                                      aria-hidden="true"
                                      size={13}
                                      strokeWidth={1.9}
                                    />
                                  )}
                                  Discard partial files
                                </Button>
                              ) : null}
                              {canRepeat ? (
                                <Button
                                  variant="secondary"
                                  size="sm"
                                  onClick={() =>
                                    onNavigate("send", { paths: record.sourcePaths })
                                  }
                                >
                                  <RotateCcw aria-hidden="true" size={13} strokeWidth={2} />
                                  Send again
                                </Button>
                              ) : null}
                              {canOpenFolder ? (
                                <Button
                                  variant="secondary"
                                  size="sm"
                                  disabled={openingId === record.id}
                                  onClick={() => void handleOpenFolder(record)}
                                >
                                  {openingId === record.id ? (
                                    <LoaderCircle
                                      aria-hidden="true"
                                      size={13}
                                      className="animate-spin"
                                    />
                                  ) : (
                                    <FolderOpen
                                      aria-hidden="true"
                                      size={13}
                                      strokeWidth={1.8}
                                    />
                                  )}
                                  Open folder
                                </Button>
                              ) : null}
                            </div>
                          ) : null}
                        </div>
                      </div>
                    </article>
                  </Rise>
                );
              })}
            </div>
          )}

          <Rise>
            <p className="mt-6 text-center text-[11.5px] leading-relaxed text-faint">
              History is stored locally and never uploaded. “Send again” stages the original
              files if they are still on this PC.
            </p>
          </Rise>
        </>
      )}
    </motion.div>
  );
}
