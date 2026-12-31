import { useState } from "react";
import { motion } from "framer-motion";
import {
  ExternalLink,
  File,
  Folder,
  FolderOpen,
  Inbox,
  LoaderCircle,
  Monitor,
  ShieldCheck,
  WifiOff,
} from "lucide-react";

import { staggerContainer } from "../animations/motion";
import { DeviceGlyph } from "../components/files/DeviceGlyph";
import { Rise } from "../components/motion/Rise";
import { PageHeader } from "../components/PageHeader";
import { itemsSummaryLine } from "../components/transfers/transferUi";
import { Button } from "../components/ui/Button";
import { useApp } from "../hooks/useApp";
import { useToast } from "../hooks/useToast";
import { backend } from "../services/backend";
import { pickDownloadFolder } from "../services/native";
import {
  errorMessage,
  formatBytes,
  platformLabel,
  pluralize,
  shortenFingerprint,
} from "../shared/format";
import type { IncomingRequest, Navigate } from "../shared/types";

interface ReceivePageProps {
  onNavigate: Navigate;
}

function RequestCard({
  request,
  saveDir,
  pendingAction,
  onDecision,
}: {
  request: IncomingRequest;
  saveDir: string;
  pendingAction: "accept" | "decline" | null;
  onDecision: (request: IncomingRequest, accept: boolean) => void;
}) {
  const visibleItems = request.items.slice(0, 3);
  const extraItems = request.items.length - visibleItems.length;
  const summary = itemsSummaryLine(
    request.items,
    request.totalFiles,
    request.folderCount,
    request.totalBytes,
    formatBytes,
    pluralize,
  );
  const busy = pendingAction !== null;

  return (
    <section
      aria-labelledby={`request-${request.id}`}
      className="rounded-[24px] border border-line bg-surface p-6 shadow-[var(--shadow-sm)]"
    >
      <div className="flex items-start gap-3.5">
        <DeviceGlyph platform={request.from.platform} size="lg" />
        <div className="min-w-0 flex-1">
          <p className="text-[10.5px] font-semibold uppercase tracking-[0.09em] text-accent-ink">
            Transfer request
          </p>
          <h2
            id={`request-${request.id}`}
            className="mt-0.5 truncate text-[19px] font-semibold tracking-[-0.025em] text-ink"
          >
            {request.from.name}
          </h2>
          <p className="mt-0.5 text-[12.5px] text-muted">
            {platformLabel(request.from.platform)} · {summary}
          </p>
        </div>
        <span
          className="mt-1 inline-flex shrink-0 items-center gap-1.5 rounded-full border border-line bg-surface-2 px-2.5 py-1 text-[10.5px] font-semibold text-muted"
          title="This device is sending directly over your local network"
        >
          <span
            aria-hidden="true"
            className="h-1.5 w-1.5 rounded-full"
            style={{ backgroundColor: "var(--accent)" }}
          />
          Local network
        </span>
      </div>

      <div className="mt-5 rounded-[16px] border border-line bg-surface-2/50 p-2">
        {visibleItems.map((item) => (
          <div key={item.name} className="flex items-center gap-3 rounded-[11px] px-2 py-2">
            <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[9px] border border-line bg-surface text-muted">
              {item.kind === "folder" ? (
                <Folder aria-hidden="true" size={15} strokeWidth={1.8} />
              ) : (
                <File aria-hidden="true" size={15} strokeWidth={1.8} />
              )}
            </span>
            <span className="min-w-0 flex-1 truncate text-[12.5px] font-medium text-ink">
              {item.name}
            </span>
            <span className="shrink-0 text-[11.5px] tabular-nums text-muted">
              {item.kind === "folder" ? "Folder" : formatBytes(item.sizeBytes ?? 0)}
            </span>
          </div>
        ))}
        {extraItems > 0 ? (
          <p className="px-2 pb-1 pt-1.5 text-[11.5px] text-faint">
            + {pluralize(extraItems, "more item")}
          </p>
        ) : null}
      </div>

      <p className="mt-4 flex items-start gap-2 text-[12px] leading-relaxed text-muted">
        <FolderOpen
          aria-hidden="true"
          size={14}
          strokeWidth={1.8}
          className="mt-[2px] shrink-0"
        />
        <span className="min-w-0 break-words">
          Will be saved to <span className="font-medium text-ink">{saveDir}</span>
        </span>
      </p>

      <div className="mt-5 flex flex-col-reverse gap-2.5 sm:flex-row sm:items-center">
        <Button
          variant="secondary"
          disabled={busy}
          onClick={() => onDecision(request, false)}
          className="sm:min-w-[104px]"
        >
          {pendingAction === "decline" ? (
            <LoaderCircle aria-hidden="true" size={14} className="animate-spin" />
          ) : null}
          Decline
        </Button>
        <Button
          disabled={busy}
          onClick={() => onDecision(request, true)}
          className="sm:min-w-[150px]"
        >
          {pendingAction === "accept" ? (
            <LoaderCircle aria-hidden="true" size={15} className="animate-spin" />
          ) : null}
          {pendingAction === "accept" ? "Accepting…" : "Accept & save"}
        </Button>
        <p className="flex items-center gap-1.5 text-[11.5px] text-faint sm:ml-2">
          <ShieldCheck
            aria-hidden="true"
            size={14}
            strokeWidth={1.8}
            className="shrink-0"
          />
          Nothing is saved until you accept.
        </p>
      </div>
    </section>
  );
}

function WaitingCard({
  discoveryEnabled,
  listenPort,
  nearbyCount,
  reduceMotion,
  onOpenSettings,
}: {
  discoveryEnabled: boolean;
  listenPort: number;
  nearbyCount: number;
  reduceMotion: boolean;
  onOpenSettings: () => void;
}) {
  if (!discoveryEnabled) {
    return (
      <div className="flex min-h-[452px] flex-col items-center justify-center rounded-[26px] border border-line bg-surface px-8 py-12 text-center shadow-[var(--shadow-sm)]">
        <span className="flex h-14 w-14 items-center justify-center rounded-[18px] border border-line bg-surface-2 text-muted">
          <WifiOff aria-hidden="true" size={24} strokeWidth={1.8} />
        </span>
        <h2 className="mt-5 text-[20px] font-semibold tracking-[-0.025em] text-ink">
          Nearby discovery is off
        </h2>
        <p className="mt-2 max-w-[410px] text-[13.5px] leading-[1.6] text-muted">
          Turn it on so devices on your Wi-Fi can find this PC and ask to send files. The
          connection listener is still ready on port {listenPort}.
        </p>
        <Button variant="secondary" className="mt-5" onClick={onOpenSettings}>
          Open network settings
        </Button>
        <p className="mt-6 flex max-w-[390px] items-start gap-2 text-left text-[11.5px] leading-relaxed text-faint">
          <ShieldCheck
            aria-hidden="true"
            size={14}
            strokeWidth={1.8}
            className="mt-[1px] shrink-0"
          />
          Unknown senders are never accepted automatically — you will always see the sender and
          files before anything is saved. Devices you paired in Settings are trusted and save
          straight to your download folder.
        </p>
      </div>
    );
  }

  return (
    <div className="relative flex min-h-[452px] flex-col items-center justify-center overflow-hidden rounded-[26px] border border-line bg-surface px-8 py-12 text-center shadow-[var(--shadow-sm)]">
      <div className="relative flex h-[172px] w-[172px] items-center justify-center">
        <svg
          aria-hidden="true"
          viewBox="0 0 172 172"
          fill="none"
          className="absolute inset-0 h-full w-full"
        >
          <circle cx="86" cy="86" r="82" stroke="var(--border)" strokeWidth="1" />
          <circle
            cx="86"
            cy="86"
            r="60"
            stroke="var(--border)"
            strokeWidth="1"
            strokeDasharray="2 7"
            strokeLinecap="round"
          />
          <circle cx="86" cy="86" r="38" stroke="var(--border-strong)" strokeWidth="1" />
          <circle cx="86" cy="4" r="3" fill="var(--accent)" />
        </svg>

        <span
          aria-hidden="true"
          className="absolute h-[88px] w-[88px] rounded-full border"
          style={{ borderColor: "var(--accent-soft-strong)" }}
        />
        {reduceMotion ? null : (
          <motion.span
            aria-hidden="true"
            className="absolute h-[88px] w-[88px] rounded-full border"
            style={{ borderColor: "var(--accent)" }}
            initial={{ scale: 0.94, opacity: 0.5 }}
            animate={{ scale: 1.36, opacity: 0 }}
            transition={{ duration: 2.0, ease: "easeOut" }}
          />
        )}

        <div className="relative flex h-[52px] w-[52px] items-center justify-center rounded-[17px] border border-line bg-surface text-accent-ink shadow-[var(--shadow-md)]">
          <Inbox aria-hidden="true" size={22} strokeWidth={1.8} />
        </div>
      </div>

      <h2 className="mt-5 text-[20px] font-semibold tracking-[-0.025em] text-ink">
        Ready when someone sends to you
      </h2>
      <p className="mt-2 max-w-[420px] text-[13.5px] leading-[1.6] text-muted">
        Keep Nerf open on this PC. When someone on your Wi-Fi sends files, their request will
        appear here with the sender and files — nothing is saved until you accept.
      </p>

      <div className="mt-6 inline-flex items-center gap-2 rounded-full border border-line bg-surface-2/60 px-3 py-1.5 text-[12px] font-medium text-muted">
        <span
          aria-hidden="true"
          className="h-1.5 w-1.5 rounded-full"
          style={{ backgroundColor: "var(--success)" }}
        />
        {nearbyCount > 0
          ? `${pluralize(nearbyCount, "nearby device")} · port ${listenPort}`
          : `Listening on your Wi-Fi · port ${listenPort}`}
      </div>

      <div className="mt-6 flex max-w-[400px] items-start gap-2 text-left text-[11.5px] leading-relaxed text-faint">
        <ShieldCheck
          aria-hidden="true"
          size={14}
          strokeWidth={1.8}
          className="mt-[1px] shrink-0"
        />
        <span>
          Unknown senders are never accepted automatically. Pair a device in Settings to accept
          its files without a prompt. If nothing appears, allow Nerf through Windows Firewall on
          Private networks.
        </span>
      </div>
    </div>
  );
}

export function ReceivePage({ onNavigate }: ReceivePageProps) {
  const { bootstrap, updateSettings, respondToRequest } = useApp();
  const { showToast } = useToast();
  const [changingFolder, setChangingFolder] = useState(false);
  const [openingFolder, setOpeningFolder] = useState(false);
  const [pending, setPending] = useState<{
    id: string;
    action: "accept" | "decline";
  } | null>(null);

  if (!bootstrap) return null;

  const { app, identity, settings, engine } = bootstrap;
  const platform = platformLabel(app.platform);
  const requests = engine.incomingRequests;

  const handleChangeFolder = async () => {
    if (changingFolder) return;
    setChangingFolder(true);
    try {
      const chosen = await pickDownloadFolder(settings.downloadDir);
      if (!chosen) return;
      await updateSettings({ downloadDir: chosen });
      showToast({ kind: "success", title: "Download folder updated" });
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't update the download folder",
        message: errorMessage(error),
      });
    } finally {
      setChangingFolder(false);
    }
  };

  const handleOpenFolder = async () => {
    if (openingFolder) return;
    setOpeningFolder(true);
    try {
      await backend.openDownloadFolder();
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't open the download folder",
        message: errorMessage(error),
      });
    } finally {
      setOpeningFolder(false);
    }
  };

  const handleDecision = async (request: IncomingRequest, accept: boolean) => {
    if (pending) return;
    setPending({ id: request.id, action: accept ? "accept" : "decline" });
    try {
      await respondToRequest(request.id, accept);
      if (accept) {
        showToast({
          kind: "info",
          title: `Receiving from ${request.from.name}`,
          message: "Accepted files are verified with SHA-256 before they appear.",
        });
        onNavigate("transfers");
      } else {
        showToast({ kind: "info", title: "Request declined" });
      }
    } catch (error) {
      showToast({
        kind: "error",
        title: accept ? "Couldn't accept the request" : "Couldn't decline the request",
        message: errorMessage(error),
      });
    } finally {
      setPending(null);
    }
  };

  return (
    <motion.div variants={staggerContainer}>
      <Rise>
        <PageHeader
          title="Receive files"
          subtitle="When someone sends to this PC, you'll see exactly who is sending and what they want to share before anything is saved."
        />
      </Rise>

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_336px]">
        <Rise>
          <section aria-label="Incoming requests">
            <div className="mb-3.5 flex items-end justify-between gap-4">
              <div>
                <h2 className="text-[17px] font-semibold tracking-[-0.025em] text-ink">
                  Incoming
                </h2>
                <p className="mt-0.5 text-[12px] text-faint">
                  {requests.length > 0
                    ? `${pluralize(requests.length, "request")} waiting for your approval`
                    : engine.discoveryEnabled
                      ? "Waiting for a nearby device"
                      : "Nearby discovery is off"}
                </p>
              </div>
              <span className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface px-2.5 py-1 text-[10.5px] font-semibold text-faint">
                <span
                  aria-hidden="true"
                  className="h-1.5 w-1.5 rounded-full"
                  style={{
                    backgroundColor: requests.length
                      ? "var(--accent)"
                      : engine.discoveryEnabled
                        ? "var(--success)"
                        : "var(--text-tertiary)",
                  }}
                />
                {requests.length > 0 ? "Needs approval" : "Private by default"}
              </span>
            </div>

            {requests.length > 0 ? (
              <div className="space-y-4">
                {requests.map((request) => (
                  <RequestCard
                    key={request.id}
                    request={request}
                    saveDir={settings.downloadDir}
                    pendingAction={pending?.id === request.id ? pending.action : null}
                    onDecision={(item, accept) => void handleDecision(item, accept)}
                  />
                ))}
              </div>
            ) : (
              <WaitingCard
                discoveryEnabled={engine.discoveryEnabled}
                listenPort={engine.listenPort}
                nearbyCount={engine.devices.length}
                reduceMotion={settings.appearance.reduceMotion}
                onOpenSettings={() => onNavigate("settings")}
              />
            )}
          </section>
        </Rise>

        <Rise>
          <div className="space-y-5">
            <section
              aria-labelledby="saving-to-heading"
              className="rounded-[24px] border border-line bg-surface p-5 shadow-[var(--shadow-sm)]"
            >
              <div className="flex items-start gap-3">
                <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[13px] border border-line bg-surface-2 text-muted">
                  <FolderOpen aria-hidden="true" size={18} strokeWidth={1.8} />
                </span>
                <div className="min-w-0">
                  <h2
                    id="saving-to-heading"
                    className="text-[15px] font-semibold tracking-[-0.015em] text-ink"
                  >
                    Saving to
                  </h2>
                  <p className="mt-0.5 text-[12px] text-muted">Accepted files land here.</p>
                </div>
              </div>

              <div className="mt-4 rounded-[14px] border border-line bg-surface-2/60 px-3.5 py-3">
                <p className="break-all text-[12.5px] font-medium leading-relaxed text-ink">
                  {settings.downloadDir}
                </p>
              </div>

              <div className="mt-3.5 flex flex-wrap items-center gap-1.5">
                <Button
                  variant="secondary"
                  size="sm"
                  disabled={changingFolder}
                  onClick={() => void handleChangeFolder()}
                >
                  {changingFolder ? (
                    <LoaderCircle aria-hidden="true" size={14} className="animate-spin" />
                  ) : (
                    <FolderOpen aria-hidden="true" size={14} strokeWidth={1.8} />
                  )}
                  Change folder
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={openingFolder}
                  onClick={() => void handleOpenFolder()}
                >
                  {openingFolder ? (
                    <LoaderCircle aria-hidden="true" size={14} className="animate-spin" />
                  ) : (
                    <ExternalLink aria-hidden="true" size={14} strokeWidth={1.9} />
                  )}
                  Open folder
                </Button>
              </div>

              <p className="mt-3 text-[11.5px] leading-relaxed text-faint">
                Existing files are never overwritten. New folders are checked for write access
                before Nerf saves the change.
              </p>
            </section>

            <section
              aria-labelledby="receive-device-heading"
              className="rounded-[24px] border border-line bg-surface p-5 shadow-[var(--shadow-sm)]"
            >
              <div className="flex items-center justify-between gap-3">
                <h2
                  id="receive-device-heading"
                  className="text-[15px] font-semibold tracking-[-0.015em] text-ink"
                >
                  Your device
                </h2>
                <span className="rounded-full border border-line bg-surface-2 px-2.5 py-1 text-[10.5px] font-semibold text-faint">
                  This PC
                </span>
              </div>

              <div className="mt-4 flex items-center gap-3">
                <span className="flex h-11 w-11 shrink-0 items-center justify-center rounded-[14px] border border-line bg-surface-2 text-muted">
                  <Monitor aria-hidden="true" size={19} strokeWidth={1.8} />
                </span>
                <div className="min-w-0">
                  <p className="truncate text-[14px] font-semibold tracking-[-0.01em] text-ink">
                    {settings.deviceName}
                  </p>
                  <p className="mt-0.5 text-[12px] text-muted">
                    {platform} PC · Nerf {app.version}
                  </p>
                </div>
              </div>

              <dl className="mt-4 space-y-3 border-t border-line pt-4">
                <div>
                  <dt className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-faint">
                    Device ID
                  </dt>
                  <dd className="mt-1 break-all font-mono text-[11.5px] leading-relaxed text-muted">
                    {identity.deviceId}
                  </dd>
                </div>
                <div>
                  <dt className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-faint">
                    Fingerprint
                  </dt>
                  <dd className="mt-1 break-words font-mono text-[11px] leading-relaxed text-muted">
                    {shortenFingerprint(identity.fingerprint, 3)}
                  </dd>
                </div>
              </dl>
            </section>
          </div>
        </Rise>
      </div>
    </motion.div>
  );
}
