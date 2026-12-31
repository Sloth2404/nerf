import { useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import {
  Check,
  ClipboardPaste,
  Copy,
  File,
  Folder,
  Globe,
  KeyRound,
  LoaderCircle,
  Radio,
  RotateCcw,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";

import { staggerContainer } from "../animations/motion";
import { Rise } from "../components/motion/Rise";
import { PageHeader } from "../components/PageHeader";
import { itemsTitle } from "../components/transfers/transferUi";
import { Button } from "../components/ui/Button";
import { useApp } from "../hooks/useApp";
import { useNativeFileDrop } from "../hooks/useNativeFileDrop";
import { useToast } from "../hooks/useToast";
import { errorMessage, formatBytes } from "../shared/format";
import { cn } from "../shared/cn";
import type { HistoryRecord, Navigate, SelectedItem, TransferView } from "../shared/types";
import { pickFiles, pickFolders } from "../services/native";

interface InternetPageProps {
  onNavigate: Navigate;
  initialTransferId?: string;
}

function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, [active]);
  return now;
}

function CodeBox({
  label,
  value,
  copied,
  onCopy,
}: {
  label: string;
  value: string;
  copied: boolean;
  onCopy: () => void;
}) {
  return (
    <div>
      <div className="mb-1.5 flex items-center justify-between gap-2">
        <span className="text-[11px] font-semibold uppercase tracking-[0.08em] text-faint">
          {label}
        </span>
        <Button variant="ghost" size="sm" onClick={onCopy}>
          {copied ? (
            <Check aria-hidden="true" size={13} className="text-[var(--success)]" />
          ) : (
            <Copy aria-hidden="true" size={13} strokeWidth={1.9} />
          )}
          {copied ? "Copied" : "Copy code"}
        </Button>
      </div>
      <textarea
        readOnly
        aria-label={label}
        value={value}
        rows={4}
        onFocus={(event) => event.currentTarget.select()}
        className="scroll-area w-full resize-none rounded-[14px] border border-line bg-surface-2/60 px-3.5 py-3 font-mono text-[10.5px] leading-[1.6] break-all text-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
      />
    </div>
  );
}

function ExpiryLine({ expiresAt }: { expiresAt: number }) {
  const now = useNow(true);
  const remaining = Math.max(0, expiresAt - now);
  return (
    <p
      className="text-[11.5px] font-medium tabular-nums"
      style={{ color: remaining <= 0 ? "var(--danger)" : "var(--text-secondary)" }}
    >
      {remaining <= 0
        ? "This code has expired. Create a new one."
        : `Valid for ${Math.floor(remaining / 60000)}:${String(Math.ceil((remaining % 60000) / 1000)).padStart(2, "0")}`}
    </p>
  );
}

function AddressNote({ publicAddress, count }: { publicAddress: string | null; count: number }) {
  return (
    <p className="mt-2 flex items-start gap-2 text-[11.5px] leading-[1.5] text-faint">
      <Radio aria-hidden="true" size={13} strokeWidth={1.8} className="mt-[2px] shrink-0" />
      <span>
        {publicAddress
          ? `Public address found via STUN: ${publicAddress}. `
          : "No public address was found via STUN; this may only work on the same network. "}
        {count} {count === 1 ? "candidate" : "candidates"} shared. Only addresses and device identity
        are in the code — never file names or contents.
      </span>
    </p>
  );
}

function ResumableRow({
  id,
  title,
  peer,
  detail,
  busy,
  disabled,
  onCreate,
}: {
  id: string;
  title: string;
  peer: string;
  detail: string;
  busy: boolean;
  disabled: boolean;
  onCreate: (id: string) => void;
}) {
  return (
    <div className="flex flex-col gap-3 px-5 py-3.5 sm:flex-row sm:items-center sm:justify-between sm:gap-5">
      <div className="min-w-0">
        <p className="truncate text-[13px] font-semibold tracking-[-0.005em] text-ink">{title}</p>
        <p className="mt-0.5 truncate text-[11.5px] text-muted">
          To {peer} · {detail} · interrupted
        </p>
      </div>
      <Button
        variant="secondary"
        size="sm"
        disabled={busy || disabled}
        onClick={() => onCreate(id)}
      >
        {busy ? (
          <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
        ) : (
          <RotateCcw aria-hidden="true" size={13} strokeWidth={2} />
        )}
        {busy ? "Preparing…" : "Create resume invitation"}
      </Button>
    </div>
  );
}

export function InternetPage({ onNavigate, initialTransferId }: InternetPageProps) {
  const {
    bootstrap,
    inspectPaths,
    createInternetInvite,
    createInternetResumeInvite,
    acceptInternetInvite,
    completeInternetInvite,
    cancelInternetInvite,
  } = useApp();
  const { showToast } = useToast();
  const [items, setItems] = useState<SelectedItem[]>([]);
  const [dragging, setDragging] = useState(false);
  const [busy, setBusy] = useState<string | null>(null);
  const [inviteError, setInviteError] = useState<string | null>(null);
  const [responseInput, setResponseInput] = useState("");
  const [responseError, setResponseError] = useState<string | null>(null);
  const [joinInput, setJoinInput] = useState("");
  const [joinError, setJoinError] = useState<string | null>(null);
  const [copied, setCopied] = useState<"invite" | "response" | null>(null);
  const autoResumeHandled = useRef(false);

  const addPaths = async (paths: string[]) => {
    if (paths.length === 0) return;
    try {
      const inspected = await inspectPaths(paths);
      setItems((previous) => {
        const seen = new Set(previous.map((item) => item.path));
        const next = [...previous];
        for (const item of inspected) {
          if (!seen.has(item.path)) {
            seen.add(item.path);
            next.push(item);
          }
        }
        return next.slice(0, 512);
      });
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't add those items",
        message: errorMessage(error),
      });
    }
  };

  useNativeFileDrop(
    (paths) => {
      void addPaths(paths);
    },
    setDragging,
  );

  if (!bootstrap) return null;
  const { engine } = bootstrap;
  const outgoing = engine.internet.outgoing;
  const joining = engine.internet.joining;

  const failedRows: Array<{
    id: string;
    title: string;
    peer: string;
    detail: string;
  }> = [];
  const seenFailed = new Set<string>();
  const addFromTransfer = (transfer: TransferView) => {
    if (
      transfer.direction !== "send" ||
      transfer.route !== "internet" ||
      transfer.status !== "failed" ||
      !transfer.canResume ||
      seenFailed.has(transfer.id)
    ) {
      return;
    }
    seenFailed.add(transfer.id);
    failedRows.push({
      id: transfer.id,
      title: itemsTitle(transfer.items),
      peer: transfer.peer.name,
      detail: formatBytes(transfer.totalBytes),
    });
  };
  for (const transfer of engine.transfers) addFromTransfer(transfer);
  for (const record of engine.history as HistoryRecord[]) {
    if (
      record.direction !== "send" ||
      record.route !== "internet" ||
      record.status !== "failed" ||
      !record.canResume ||
      seenFailed.has(record.id)
    ) {
      continue;
    }
    seenFailed.add(record.id);
    failedRows.push({
      id: record.id,
      title: itemsTitle(record.items),
      peer: record.peer.name,
      detail: formatBytes(record.totalBytes),
    });
  }

  const handleCopy = async (value: string, which: "invite" | "response") => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(which);
      window.setTimeout(() => {
        setCopied((current) => (current === which ? null : current));
      }, 1600);
      showToast({
        kind: "success",
        title: which === "invite" ? "Invitation code copied" : "Response code copied",
      });
    } catch {
      showToast({
        kind: "error",
        title: "Couldn't copy the code",
        message: "Clipboard access was blocked. Select the text and copy it manually.",
      });
    }
  };

  const handlePick = async (kind: "files" | "folders") => {
    try {
      const paths = kind === "files" ? await pickFiles() : await pickFolders();
      await addPaths(paths);
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't open the picker",
        message: errorMessage(error),
      });
    }
  };

  const handleCreateInvite = async () => {
    if (items.length === 0 || busy) return;
    setBusy("create");
    setInviteError(null);
    try {
      await createInternetInvite(items.map((item) => item.path));
      setItems([]);
      showToast({
        kind: "success",
        title: "Invitation ready",
        message: "Send the invitation code to the other PC and paste its response here.",
      });
    } catch (error) {
      setInviteError(errorMessage(error));
    } finally {
      setBusy(null);
    }
  };

  const handleComplete = async () => {
    if (!responseInput.trim() || busy) return;
    setBusy("complete");
    setResponseError(null);
    try {
      await completeInternetInvite(responseInput.trim());
      setResponseInput("");
      showToast({
        kind: "success",
        title: "Connecting directly",
        message: "Nerf is punching a direct path to the other PC.",
      });
      onNavigate("transfers");
    } catch (error) {
      setResponseError(errorMessage(error));
    } finally {
      setBusy(null);
    }
  };

  const handleAccept = async () => {
    if (!joinInput.trim() || busy) return;
    setBusy("accept");
    setJoinError(null);
    try {
      await acceptInternetInvite(joinInput.trim());
      setJoinInput("");
      showToast({
        kind: "success",
        title: "Response code ready",
        message: "Send it back to the inviting PC through the same channel.",
      });
    } catch (error) {
      setJoinError(errorMessage(error));
    } finally {
      setBusy(null);
    }
  };

  const handleCancel = async () => {
    if (busy) return;
    setBusy("cancel");
    try {
      await cancelInternetInvite();
      setResponseError(null);
      setJoinError(null);
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't cancel",
        message: errorMessage(error),
      });
    } finally {
      setBusy(null);
    }
  };

  const handleResume = async (transferId: string) => {
    if (busy || outgoing) return;
    setBusy("resume");
    try {
      await createInternetResumeInvite(transferId);
      showToast({
        kind: "success",
        title: "Resume invitation ready",
        message: "Send it to the same PC; verified chunks are kept on its side.",
      });
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't prepare the resume invitation",
        message: errorMessage(error),
      });
    } finally {
      setBusy(null);
    }
  };

  useEffect(() => {
    if (!initialTransferId || autoResumeHandled.current) return;
    const row = failedRows.find((entry) => entry.id === initialTransferId);
    if (!row || outgoing) return;
    autoResumeHandled.current = true;
    void handleResume(initialTransferId);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialTransferId, outgoing, engine.history, engine.transfers]);

  const canCreate = items.length > 0 && !busy;
  const fileCount = items.filter((item) => item.kind === "file").length;
  const folderCount = items.length - fileCount;

  return (
    <motion.div variants={staggerContainer} className="mx-auto max-w-[1040px]">
      <Rise>
        <PageHeader
          title="Internet transfer"
          subtitle="Send directly to another PC across the internet — no account, no server, no relay. Nerf swaps signed connection codes through any channel you already trust."
        />
      </Rise>

      <Rise className="mb-5">
        <div className="flex items-start gap-2.5 rounded-[18px] border border-line bg-surface-2/50 px-4 py-3">
          <ShieldCheck
            aria-hidden="true"
            size={16}
            strokeWidth={1.9}
            className="mt-0.5 shrink-0 text-[var(--success)]"
          />
          <p className="text-[12px] leading-[1.55] text-muted">
            <span className="font-semibold text-ink">Direct only.</span> Connection codes carry only
            device identity and network addresses — never file names or contents. Nerf uses STUN to
            discover your public address and UDP hole punching to open a direct QUIC path. If both
            networks block direct UDP, the transfer fails clearly; there is no relay fallback.
          </p>
        </div>
      </Rise>

      <div className="grid gap-5 lg:grid-cols-2">
        {/* ---------- Host: send ---------- */}
        <Rise>
          <section
            aria-label="Send across the internet"
            className="flex h-full flex-col rounded-[24px] border border-line bg-surface p-5 shadow-[var(--shadow-sm)]"
          >
            <div className="flex items-start gap-3">
              <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[13px] border border-line bg-accent-soft text-accent-ink">
                <Globe aria-hidden="true" size={18} strokeWidth={1.9} />
              </span>
              <div className="min-w-0">
                <h2 className="text-[16px] font-semibold tracking-[-0.02em] text-ink">
                  Send across the internet
                </h2>
                <p className="mt-0.5 text-[12px] leading-[1.5] text-muted">
                  Stage files, create an invitation code, then paste the response from the receiving
                  PC.
                </p>
              </div>
            </div>

            {outgoing ? (
              <div className="mt-5 space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-2 px-2.5 py-1 text-[11px] font-semibold text-muted">
                    Step 1 · Send this invitation
                  </span>
                  <ExpiryLine expiresAt={outgoing.expiresAtUnixMs} />
                </div>
                <CodeBox
                  label="Invitation code"
                  value={outgoing.code}
                  copied={copied === "invite"}
                  onCopy={() => void handleCopy(outgoing.code, "invite")}
                />
                <AddressNote
                  publicAddress={outgoing.publicAddress}
                  count={outgoing.candidates.length}
                />

                <div className="border-t border-line pt-4">
                  <p className="mb-2 text-[12px] leading-[1.5] text-muted">
                    <span className="font-semibold text-ink">Step 2 ·</span> On the receiving PC,
                    open Internet transfer, paste this invitation under “Receive an invitation”, and
                    send its response code back to you.
                  </p>
                  <label
                    htmlFor="internet-response-code"
                    className="mb-1.5 block text-[11px] font-semibold uppercase tracking-[0.08em] text-faint"
                  >
                    Response code from the other PC
                  </label>
                  <textarea
                    id="internet-response-code"
                    value={responseInput}
                    onChange={(event) => {
                      setResponseInput(event.target.value);
                      setResponseError(null);
                    }}
                    rows={4}
                    spellCheck={false}
                    placeholder="NERF4-RESPONSE-1…"
                    aria-invalid={responseError ? true : undefined}
                    className="scroll-area w-full resize-none rounded-[14px] border border-line bg-surface px-3.5 py-3 font-mono text-[10.5px] leading-[1.6] break-all text-ink placeholder:text-faint focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                  />
                  {responseError ? (
                    <p role="alert" className="mt-1.5 text-[11.5px] leading-[1.5] text-danger">
                      {responseError}
                    </p>
                  ) : null}
                  <div className="mt-3 flex flex-wrap items-center justify-between gap-2">
                    <Button
                      type="button"
                      size="sm"
                      disabled={busy !== null || responseInput.trim().length === 0}
                      onClick={() => void handleComplete()}
                    >
                      {busy === "complete" ? (
                        <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
                      ) : (
                        <ClipboardPaste aria-hidden="true" size={13} strokeWidth={1.9} />
                      )}
                      {busy === "complete" ? "Connecting…" : "Connect & send"}
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      disabled={busy !== null}
                      onClick={() => void handleCancel()}
                    >
                      {busy === "cancel" ? "Canceling…" : "Cancel invitation"}
                    </Button>
                  </div>
                </div>
              </div>
            ) : (
              <div className="mt-5 flex flex-1 flex-col">
                <div
                  onDragOver={(event) => event.preventDefault()}
                  className={cn(
                    "rounded-[18px] border border-dashed px-4 py-5 text-center transition-colors",
                    dragging ? "border-accent bg-accent-soft" : "border-line-strong bg-surface-2/40",
                  )}
                >
                  <p className="text-[12.5px] text-muted">
                    Drag files or folders here, or choose them below.
                  </p>
                  <div className="mt-3 flex flex-wrap items-center justify-center gap-2">
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      disabled={busy !== null}
                      onClick={() => void handlePick("files")}
                    >
                      <File aria-hidden="true" size={13} strokeWidth={1.9} />
                      Add files
                    </Button>
                    <Button
                      type="button"
                      variant="secondary"
                      size="sm"
                      disabled={busy !== null}
                      onClick={() => void handlePick("folders")}
                    >
                      <Folder aria-hidden="true" size={13} strokeWidth={1.9} />
                      Add folder
                    </Button>
                  </div>
                </div>

                {items.length > 0 ? (
                  <div className="mt-3">
                    <div className="mb-1.5 flex items-center justify-between gap-2">
                      <p className="text-[11.5px] font-medium text-muted">
                        {fileCount > 0 ? `${fileCount} ${fileCount === 1 ? "file" : "files"}` : ""}
                        {fileCount > 0 && folderCount > 0 ? " · " : ""}
                        {folderCount > 0
                          ? `${folderCount} ${folderCount === 1 ? "folder" : "folders"}`
                          : ""}
                        {" · "}
                        {formatBytes(
                          items.reduce((sum, item) => sum + (item.sizeBytes ?? 0), 0),
                        )}
                      </p>
                      <button
                        type="button"
                        onClick={() => setItems([])}
                        className="text-[11.5px] font-medium text-muted underline-offset-2 hover:text-ink hover:underline"
                      >
                        Clear all
                      </button>
                    </div>
                    <ul className="scroll-area max-h-[172px] space-y-1 overflow-y-auto pr-1">
                      {items.map((item) => (
                        <li
                          key={item.path}
                          className="flex items-center gap-2.5 rounded-[12px] border border-line bg-surface-2/40 px-2.5 py-2"
                        >
                          <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[9px] border border-line bg-surface text-muted">
                            {item.kind === "folder" ? (
                              <Folder aria-hidden="true" size={13} strokeWidth={1.8} />
                            ) : (
                              <File aria-hidden="true" size={13} strokeWidth={1.8} />
                            )}
                          </span>
                          <span className="min-w-0 flex-1">
                            <span className="block truncate text-[12.5px] font-medium text-ink">
                              {item.name}
                            </span>
                            <span className="block truncate text-[10.5px] text-faint">
                              {item.kind === "folder"
                                ? "Folder"
                                : formatBytes(item.sizeBytes ?? 0)}
                            </span>
                          </span>
                          <button
                            type="button"
                            aria-label={`Remove ${item.name}`}
                            onClick={() =>
                              setItems((previous) =>
                                previous.filter((entry) => entry.path !== item.path),
                              )
                            }
                            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-faint transition-colors hover:bg-hover hover:text-ink"
                          >
                            <X aria-hidden="true" size={13} strokeWidth={2} />
                          </button>
                        </li>
                      ))}
                    </ul>
                  </div>
                ) : null}

                {inviteError ? (
                  <p role="alert" className="mt-3 text-[11.5px] leading-[1.5] text-danger">
                    {inviteError}
                  </p>
                ) : null}

                <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-line pt-4">
                  <p className="max-w-[230px] text-[11px] leading-[1.45] text-faint">
                    {busy === "create"
                      ? "Contacting STUN to discover your public address…"
                      : "Nothing leaves this PC until the other side returns a response code."}
                  </p>
                  <Button
                    type="button"
                    size="sm"
                    disabled={!canCreate}
                    onClick={() => void handleCreateInvite()}
                  >
                    {busy === "create" ? (
                      <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
                    ) : (
                      <KeyRound aria-hidden="true" size={13} strokeWidth={1.9} />
                    )}
                    {busy === "create" ? "Creating…" : "Create invitation"}
                  </Button>
                </div>
              </div>
            )}
          </section>
        </Rise>

        {/* ---------- Joiner: receive ---------- */}
        <Rise>
          <section
            aria-label="Receive an invitation"
            className="flex h-full flex-col rounded-[24px] border border-line bg-surface p-5 shadow-[var(--shadow-sm)]"
          >
            <div className="flex items-start gap-3">
              <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[13px] border border-line bg-accent-soft text-accent-ink">
                <ClipboardPaste aria-hidden="true" size={18} strokeWidth={1.9} />
              </span>
              <div className="min-w-0">
                <h2 className="text-[16px] font-semibold tracking-[-0.02em] text-ink">
                  Receive an invitation
                </h2>
                <p className="mt-0.5 text-[12px] leading-[1.5] text-muted">
                  Paste the inviting PC&apos;s code, send back the response, and keep Nerf open.
                </p>
              </div>
            </div>

            {joining ? (
              <div className="mt-5 space-y-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-2 px-2.5 py-1 text-[11px] font-semibold text-muted">
                    Step 2 · Send this response back
                  </span>
                  <ExpiryLine expiresAt={joining.expiresAtUnixMs} />
                </div>
                <CodeBox
                  label="Response code"
                  value={joining.code}
                  copied={copied === "response"}
                  onCopy={() => void handleCopy(joining.code, "response")}
                />
                <AddressNote
                  publicAddress={joining.publicAddress}
                  count={joining.candidates.length}
                />
                <div className="flex items-start gap-2.5 rounded-[14px] border border-line bg-surface-2/50 px-3.5 py-3">
                  <LoaderCircle
                    aria-hidden="true"
                    size={15}
                    className="mt-0.5 shrink-0 animate-spin text-accent-ink"
                  />
                  <p className="text-[12px] leading-[1.55] text-muted">
                    Waiting for the other PC to connect directly. Keep Nerf open. If that PC is
                    paired with this PC, files are saved automatically; otherwise approve the request
                    on <span className="font-medium text-ink">Receive</span>.
                  </p>
                </div>
                <div className="flex justify-end">
                  <Button
                    type="button"
                    variant="secondary"
                    size="sm"
                    disabled={busy !== null}
                    onClick={() => void handleCancel()}
                  >
                    <X aria-hidden="true" size={13} strokeWidth={2} />
                    {busy === "cancel" ? "Canceling…" : "Cancel waiting"}
                  </Button>
                </div>
              </div>
            ) : (
              <div className="mt-5 flex flex-1 flex-col">
                <label
                  htmlFor="internet-invite-code"
                  className="mb-1.5 block text-[11px] font-semibold uppercase tracking-[0.08em] text-faint"
                >
                  Invitation code from the other PC
                </label>
                <textarea
                  id="internet-invite-code"
                  value={joinInput}
                  onChange={(event) => {
                    setJoinInput(event.target.value);
                    setJoinError(null);
                  }}
                  rows={5}
                  spellCheck={false}
                  placeholder="NERF4-INVITE-1…"
                  aria-invalid={joinError ? true : undefined}
                  className="scroll-area w-full resize-none rounded-[14px] border border-line bg-surface-2/60 px-3.5 py-3 font-mono text-[10.5px] leading-[1.6] break-all text-ink placeholder:text-faint focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                />
                {joinError ? (
                  <p role="alert" className="mt-1.5 text-[11.5px] leading-[1.5] text-danger">
                    {joinError}
                  </p>
                ) : null}
                <div className="mt-3">
                  <Button
                    type="button"
                    size="sm"
                    disabled={busy !== null || joinInput.trim().length === 0}
                    onClick={() => void handleAccept()}
                  >
                    {busy === "accept" ? (
                      <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
                    ) : (
                      <ClipboardPaste aria-hidden="true" size={13} strokeWidth={1.9} />
                    )}
                    {busy === "accept" ? "Preparing response…" : "Accept invitation"}
                  </Button>
                </div>
                <div className="mt-4 border-t border-line pt-4">
                  <p className="text-[11.5px] leading-[1.55] text-faint">
                    Accepting does not move any files yet. Nerf discovers this PC&apos;s public
                    address via STUN, gives you a response code to send back, and waits for the
                    inviting PC to open the direct connection. Accepted files go to your download
                    folder and are verified chunk by chunk like any other transfer.
                  </p>
                </div>
              </div>
            )}
          </section>
        </Rise>
      </div>

      {failedRows.length > 0 ? (
        <Rise className="mt-6">
          <section aria-label="Resume an interrupted internet transfer">
            <h2 className="mb-2 px-1 text-[11px] font-semibold uppercase tracking-[0.09em] text-faint">
              Resume an interrupted internet transfer
            </h2>
            <div className="overflow-hidden rounded-[20px] border border-line bg-surface shadow-[var(--shadow-sm)]">
              <div className="divide-y divide-line">
                {failedRows.map((row) => (
                  <ResumableRow
                    key={row.id}
                    id={row.id}
                    title={row.title}
                    peer={row.peer}
                    detail={row.detail}
                    busy={busy === "resume"}
                    disabled={busy !== null || Boolean(outgoing)}
                    onCreate={(id) => void handleResume(id)}
                  />
                ))}
              </div>
              <div className="border-t border-line bg-surface-2/50 px-5 py-3.5">
                <p className="text-[12px] leading-[1.55] text-muted">
                  A resume invitation reconnects with the same request ID. If the receiving PC still
                  holds its verified partial files, only the missing chunks are sent; otherwise the
                  transfer starts from zero after approval.
                  {outgoing ? " Cancel the current invitation first." : ""}
                </p>
              </div>
            </div>
          </section>
        </Rise>
      ) : null}

      <Rise>
        <p className="mt-6 flex items-center justify-center gap-1.5 text-center text-[11.5px] leading-relaxed text-faint">
          <Trash2 aria-hidden="true" size={12} strokeWidth={1.8} />
          Connection codes expire after 10 minutes and are never sent to a Nerf server.
        </p>
      </Rise>
    </motion.div>
  );
}
