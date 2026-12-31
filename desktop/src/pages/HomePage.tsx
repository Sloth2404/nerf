import { useState } from "react";
import { motion } from "framer-motion";
import {
  ArrowDownRight,
  ArrowUpRight,
  Check,
  ChevronRight,
  Clock,
  Copy,
  Monitor,
  Radar,
  ShieldCheck,
  Sparkles,
  WifiOff,
} from "lucide-react";

import { staggerContainer } from "../animations/motion";
import { DeviceGlyph } from "../components/files/DeviceGlyph";
import { SignalArt } from "../components/illustrations/SignalArt";
import { Rise } from "../components/motion/Rise";
import {
  itemsTitle,
  MethodChips,
  StatusPill,
  statusToneFor,
  TransferStateIcon,
  TrustedBadge,
} from "../components/transfers/transferUi";
import { Button } from "../components/ui/Button";
import { useApp } from "../hooks/useApp";
import { useToast } from "../hooks/useToast";
import { cn } from "../shared/cn";
import {
  formatBytes,
  formatDateTime,
  platformLabel,
  shortenFingerprint,
} from "../shared/format";
import type { Navigate } from "../shared/types";

interface HomePageProps {
  onNavigate: Navigate;
}

export function HomePage({ onNavigate }: HomePageProps) {
  const { bootstrap } = useApp();
  const { showToast } = useToast();
  const [copied, setCopied] = useState(false);

  if (!bootstrap) return null;

  const { app, identity, settings, engine } = bootstrap;
  const platform = platformLabel(app.platform);
  const { devices, discoveryEnabled, listenPort, history } = engine;
  const recent = history.slice(0, 3);

  const handleCopyId = async () => {
    try {
      await navigator.clipboard.writeText(identity.deviceId);
      setCopied(true);
      showToast({ kind: "success", title: "Device ID copied" });
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      showToast({
        kind: "error",
        title: "Couldn't copy the device ID",
        message: "Clipboard access was blocked. You can select the ID in Settings instead.",
      });
    }
  };

  return (
    <motion.div variants={staggerContainer}>
      {/* Hero */}
      <Rise>
        <section className="relative overflow-hidden rounded-[30px] border border-line bg-surface shadow-[var(--shadow-sm)]">
          <div className="flex items-center justify-between gap-8 px-8 py-9 lg:px-11 lg:py-10">
            <div className="min-w-0 max-w-[540px]">
              <div className="mb-4 inline-flex items-center gap-2 rounded-full border border-line bg-surface-2/70 py-1 pl-1.5 pr-3 text-[11.5px] font-semibold tracking-[-0.005em] text-muted">
                <span className="flex h-5 w-5 items-center justify-center rounded-full bg-accent-soft text-accent-ink">
                  <Sparkles aria-hidden="true" size={11} strokeWidth={2} />
                </span>
                Private by design · Direct LAN transfer
              </div>
              <h1 className="text-[40px] font-bold leading-[1.08] tracking-[-0.038em] text-ink lg:text-[44px]">
                Share files,
                <br />
                beautifully.
              </h1>
              <p className="mt-4 max-w-[450px] text-[15px] leading-[1.6] text-muted">
                Nerf moves your files straight from one device to another over your local
                network — fast, encrypted, and without a cloud in the middle.
              </p>
              <div className="mt-7 flex flex-wrap items-center gap-3">
                <Button size="lg" onClick={() => onNavigate("send")}>
                  <ArrowUpRight aria-hidden="true" size={17} strokeWidth={2} />
                  Send files
                </Button>
                <Button size="lg" variant="secondary" onClick={() => onNavigate("receive")}>
                  <ArrowDownRight aria-hidden="true" size={17} strokeWidth={2} />
                  Receive files
                </Button>
              </div>
            </div>
            <SignalArt animated={!settings.appearance.reduceMotion} />
          </div>
        </section>
      </Rise>

      {/* Nearby devices + this device */}
      <div className="mt-7 grid gap-6 lg:grid-cols-[minmax(0,1.22fr)_minmax(0,0.92fr)]">
        <Rise as="section" className="flex flex-col">
          <div className="mb-3.5 flex items-end justify-between gap-4">
            <div>
              <h2 className="text-[17px] font-semibold tracking-[-0.025em] text-ink">
                Nearby devices
              </h2>
              <p className="mt-0.5 text-[12px] text-faint">
                {discoveryEnabled
                  ? devices.length > 0
                    ? `${devices.length} ${devices.length === 1 ? "device" : "devices"} on your network`
                    : "Scanning your Wi-Fi network"
                  : "Nearby discovery is turned off"}
              </p>
            </div>
            <span className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface px-2.5 py-1 text-[10.5px] font-semibold text-faint">
              <span
                aria-hidden="true"
                className="h-1.5 w-1.5 rounded-full"
                style={{
                  backgroundColor: discoveryEnabled
                    ? "var(--success)"
                    : "var(--text-tertiary)",
                }}
              />
              {discoveryEnabled ? "Discovery on" : "Discovery off"}
            </span>
          </div>

          {devices.length > 0 ? (
            <div className="overflow-hidden rounded-[24px] border border-line bg-surface shadow-[var(--shadow-sm)]">
              {devices.map((device, index) => (
                <div
                  key={device.deviceId}
                  className={cn(
                    "flex flex-col gap-3.5 p-4 sm:flex-row sm:items-center sm:gap-4 sm:px-5",
                    index > 0 && "border-t border-line",
                  )}
                >
                  <div className="flex min-w-0 flex-1 items-center gap-3.5">
                    <DeviceGlyph platform={device.platform} size="md" />
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <p className="truncate text-[14px] font-semibold tracking-[-0.015em] text-ink">
                          {device.name}
                        </p>
                        <span className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-2 px-2 py-[2px] text-[10px] font-semibold text-muted">
                          <span
                            aria-hidden="true"
                            className="h-1.5 w-1.5 rounded-full"
                            style={{ backgroundColor: "var(--success)" }}
                          />
                          Available
                        </span>
                        {device.trusted ? <TrustedBadge /> : null}
                      </div>
                      <div className="mt-1.5 flex flex-wrap items-center gap-2 text-[12px] text-muted">
                        <span>{platformLabel(device.platform)}</span>
                        <span className="text-faint">·</span>
                        <span>On your Wi-Fi</span>
                        <MethodChips methods={device.methods} />
                      </div>
                    </div>
                  </div>
                  <Button
                    variant="secondary"
                    size="sm"
                    className="self-start sm:self-auto"
                    onClick={() => onNavigate("send", { deviceId: device.deviceId })}
                  >
                    <ArrowUpRight aria-hidden="true" size={14} strokeWidth={2} />
                    Send files
                  </Button>
                </div>
              ))}
            </div>
          ) : discoveryEnabled ? (
            <div className="flex flex-1 flex-col items-center justify-center rounded-[24px] border border-line bg-surface px-7 py-9 text-center shadow-[var(--shadow-sm)]">
              <div className="relative flex h-[68px] w-[68px] items-center justify-center">
                <span className="absolute inset-0 rounded-full border border-line" />
                <span className="absolute inset-[9px] rounded-full border border-line" />
                <span className="absolute inset-[19px] rounded-full border border-dashed border-line-strong" />
                <span className="relative flex h-8 w-8 items-center justify-center rounded-full bg-surface-2 text-muted">
                  <Radar aria-hidden="true" size={16} strokeWidth={1.8} />
                </span>
              </div>
              <p className="mt-4 text-[14.5px] font-semibold tracking-[-0.01em] text-ink">
                Looking for nearby devices
              </p>
              <p className="mt-1.5 max-w-[385px] text-[13px] leading-[1.6] text-muted">
                Keep Nerf open on another device connected to the same Wi-Fi. If it doesn&apos;t
                appear, allow Nerf through Windows Firewall on Private networks.
              </p>
            </div>
          ) : (
            <div className="flex flex-1 flex-col items-center justify-center rounded-[24px] border border-line bg-surface px-7 py-9 text-center shadow-[var(--shadow-sm)]">
              <span className="flex h-12 w-12 items-center justify-center rounded-[15px] border border-line bg-surface-2 text-muted">
                <WifiOff aria-hidden="true" size={20} strokeWidth={1.8} />
              </span>
              <p className="mt-4 text-[14.5px] font-semibold tracking-[-0.01em] text-ink">
                Nearby discovery is off
              </p>
              <p className="mt-1.5 max-w-[360px] text-[13px] leading-[1.6] text-muted">
                Turn it on to let Nerf find other devices on your Wi-Fi and let them find this PC.
              </p>
              <Button
                variant="secondary"
                size="sm"
                className="mt-4"
                onClick={() => onNavigate("settings")}
              >
                Open network settings
              </Button>
            </div>
          )}
        </Rise>

        <Rise as="section" className="flex flex-col">
          <div className="mb-3.5 flex items-end justify-between gap-4">
            <div>
              <h2 className="text-[17px] font-semibold tracking-[-0.025em] text-ink">
                This device
              </h2>
              <p className="mt-0.5 text-[12px] text-faint">Identity &amp; connection</p>
            </div>
            <span className="rounded-full border border-line bg-surface px-2.5 py-1 text-[10.5px] font-semibold text-faint">
              {platform}
            </span>
          </div>

          <div className="flex flex-1 flex-col rounded-[24px] border border-line bg-surface p-5 shadow-[var(--shadow-sm)]">
            <div className="flex items-center gap-3.5">
              <span className="flex h-12 w-12 shrink-0 items-center justify-center rounded-[15px] border border-line bg-surface-2 text-muted">
                <Monitor aria-hidden="true" size={20} strokeWidth={1.8} />
              </span>
              <div className="min-w-0">
                <p className="truncate text-[15.5px] font-semibold tracking-[-0.015em] text-ink">
                  {settings.deviceName}
                </p>
                <p className="mt-0.5 text-[12px] text-muted">
                  {platform} PC · Nerf {app.version}
                </p>
              </div>
            </div>

            <div className="mt-4 flex items-center justify-between gap-3 rounded-[14px] border border-line bg-surface-2/60 px-3.5 py-2.5">
              <span className="flex items-center gap-2 text-[12px] font-medium text-muted">
                <span
                  aria-hidden="true"
                  className="h-1.5 w-1.5 rounded-full"
                  style={{
                    backgroundColor: discoveryEnabled
                      ? "var(--success)"
                      : "var(--text-tertiary)",
                  }}
                />
                {discoveryEnabled ? "Direct LAN ready" : "Discovery is off"}
              </span>
              <span className="font-mono text-[10.5px] text-faint">port {listenPort}</span>
            </div>

            <div className="mt-4 rounded-[15px] border border-line bg-surface-2/60 px-3.5 py-3">
              <div className="flex items-center justify-between gap-3">
                <span className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-faint">
                  Device ID
                </span>
                <button
                  type="button"
                  onClick={() => void handleCopyId()}
                  className="-my-1 inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-[11.5px] font-medium text-muted transition-colors hover:bg-hover hover:text-ink focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                >
                  {copied ? (
                    <Check aria-hidden="true" size={12} className="text-[var(--success)]" />
                  ) : (
                    <Copy aria-hidden="true" size={12} />
                  )}
                  {copied ? "Copied" : "Copy"}
                </button>
              </div>
              <p className="mt-1 break-all font-mono text-[11.5px] leading-relaxed text-muted">
                {identity.deviceId}
              </p>
              <div className="mt-2.5 border-t border-line pt-2.5">
                <p className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-faint">
                  Fingerprint
                </p>
                <p className="mt-1 break-words font-mono text-[11px] leading-relaxed text-muted">
                  {shortenFingerprint(identity.fingerprint, 3)}
                </p>
              </div>
            </div>

            <div className="mt-auto pt-4">
              <div className="flex items-start gap-2.5 text-[12px] leading-[1.55] text-muted">
                <ShieldCheck
                  aria-hidden="true"
                  size={15}
                  strokeWidth={1.9}
                  className="mt-0.5 shrink-0 text-[var(--success)]"
                />
                <span>
                  Your private key stays sealed with Windows Data Protection. Transfers are
                  end-to-end encrypted between devices.
                </span>
              </div>
              <button
                type="button"
                onClick={() => onNavigate("settings")}
                className="-ml-2 mt-3 inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[12.5px] font-medium text-accent-ink transition-colors hover:bg-accent-soft focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
              >
                Device settings
                <ChevronRight aria-hidden="true" size={13} strokeWidth={2} />
              </button>
            </div>
          </div>
        </Rise>
      </div>

      {/* Recent transfers */}
      <Rise as="section" className="mt-8">
        <div className="mb-3.5 flex items-center justify-between gap-4">
          <h2 className="text-[17px] font-semibold tracking-[-0.025em] text-ink">
            Recent transfers
          </h2>
          <button
            type="button"
            onClick={() => onNavigate("history")}
            className="-mr-2 inline-flex items-center gap-0.5 rounded-lg px-2 py-1 text-[12.5px] font-medium text-accent-ink transition-colors hover:bg-accent-soft focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
          >
            View history
            <ChevronRight aria-hidden="true" size={14} strokeWidth={2} />
          </button>
        </div>

        {recent.length > 0 ? (
          <div className="overflow-hidden rounded-[24px] border border-line bg-surface shadow-[var(--shadow-sm)]">
            {recent.map((record, index) => (
              <button
                key={record.id}
                type="button"
                onClick={() => onNavigate("history")}
                className={cn(
                  "group flex w-full items-center gap-3.5 px-5 py-3.5 text-left transition-colors hover:bg-hover focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--focus-ring)]",
                  index > 0 && "border-t border-line",
                )}
              >
                <TransferStateIcon
                  tone={statusToneFor(record.status)}
                  className="h-10 w-10 rounded-[13px]"
                >
                  {record.direction === "send" ? (
                    <ArrowUpRight size={17} strokeWidth={2} />
                  ) : (
                    <ArrowDownRight size={17} strokeWidth={2} />
                  )}
                </TransferStateIcon>
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-[13px] font-semibold tracking-[-0.005em] text-ink">
                    {itemsTitle(record.items)}
                  </span>
                  <span className="mt-0.5 block truncate text-[11.5px] text-muted">
                    {record.direction === "send" ? "To" : "From"} {record.peer.name} ·{" "}
                    {formatDateTime(record.finishedAtUnixMs)} · {formatBytes(record.totalBytes)}
                  </span>
                </span>
                <StatusPill status={record.status} direction={record.direction} />
                <ChevronRight
                  aria-hidden="true"
                  size={14}
                  className="hidden shrink-0 text-faint transition-transform group-hover:translate-x-0.5 sm:block"
                />
              </button>
            ))}
          </div>
        ) : (
          <div className="flex flex-col items-center gap-4 rounded-[24px] border border-line bg-surface px-6 py-6 text-center shadow-[var(--shadow-sm)] sm:flex-row sm:text-left">
            <span className="flex h-11 w-11 shrink-0 items-center justify-center rounded-[14px] border border-line bg-surface-2 text-muted">
              <Clock aria-hidden="true" size={18} strokeWidth={1.8} />
            </span>
            <div className="min-w-0 flex-1">
              <p className="text-[13.5px] font-semibold tracking-[-0.005em] text-ink">
                Nothing transferred yet
              </p>
              <p className="mt-0.5 text-[12.5px] leading-[1.55] text-muted">
                Files you send or receive on your local network will appear here, stored only on
                this PC.
              </p>
            </div>
            <Button variant="secondary" size="sm" onClick={() => onNavigate("send")}>
              Send something
            </Button>
          </div>
        )}
      </Rise>
    </motion.div>
  );
}
