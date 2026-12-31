import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowUpRight,
  Check,
  FolderOpen,
  LoaderCircle,
  Plus,
  Radar,
  ShieldCheck,
  Upload,
  WifiOff,
  X,
} from "lucide-react";

import { EASE_OUT, staggerContainer } from "../animations/motion";
import { DeviceGlyph } from "../components/files/DeviceGlyph";
import { FileGlyph } from "../components/files/FileGlyph";
import { Rise } from "../components/motion/Rise";
import { PageHeader } from "../components/PageHeader";
import { MethodChips, TrustedBadge } from "../components/transfers/transferUi";
import { Button } from "../components/ui/Button";
import { IconButton } from "../components/ui/IconButton";
import { useApp } from "../hooks/useApp";
import { useNativeFileDrop } from "../hooks/useNativeFileDrop";
import { useToast } from "../hooks/useToast";
import { pickFiles, pickFolders } from "../services/native";
import { cn } from "../shared/cn";
import {
  errorMessage,
  formatBytes,
  joinSummary,
  platformLabel,
  pluralize,
} from "../shared/format";
import type { Navigate, SelectedItem } from "../shared/types";

const MAX_STAGED_ITEMS = 512;

interface SendPageProps {
  onNavigate: Navigate;
  initialDeviceId?: string;
  initialPaths?: string[];
}

export function SendPage({ onNavigate, initialDeviceId, initialPaths }: SendPageProps) {
  const { bootstrap, inspectPaths, sendFiles } = useApp();
  const { showToast } = useToast();

  const [items, setItems] = useState<SelectedItem[]>([]);
  const itemsRef = useRef<SelectedItem[]>([]);
  const [dragging, setDragging] = useState(false);
  const [inspecting, setInspecting] = useState(false);
  const [picker, setPicker] = useState<"files" | "folders" | null>(null);
  const [selectedDeviceId, setSelectedDeviceId] = useState<string | null>(null);
  const [sending, setSending] = useState(false);
  const appliedInitialDevice = useRef(false);
  const seededPaths = useRef(false);

  const devices = bootstrap?.engine.devices ?? [];
  const discoveryEnabled = bootstrap?.engine.discoveryEnabled ?? false;
  const selectedDevice = devices.find((device) => device.deviceId === selectedDeviceId) ?? null;

  const commitItems = useCallback((next: SelectedItem[]) => {
    itemsRef.current = next;
    setItems(next);
  }, []);

  const addPaths = useCallback(
    async (paths: string[]) => {
      if (paths.length === 0) return;

      setInspecting(true);
      try {
        const found = await inspectPaths(paths);
        const current = itemsRef.current;
        const seen = new Set(current.map((item) => item.path.toLowerCase()));
        const next = [...current];
        let limitReached = false;

        for (const item of found) {
          const key = item.path.toLowerCase();
          if (seen.has(key)) continue;
          if (next.length >= MAX_STAGED_ITEMS) {
            limitReached = true;
            break;
          }
          seen.add(key);
          next.push(item);
        }

        if (next.length !== current.length) commitItems(next);

        if (limitReached) {
          showToast({
            kind: "info",
            title: "Selection limit reached",
            message: `Nerf can stage up to ${MAX_STAGED_ITEMS} items at a time.`,
          });
        }
      } catch (error) {
        showToast({
          kind: "error",
          title: "Couldn't add those items",
          message: errorMessage(error),
        });
      } finally {
        setInspecting(false);
      }
    },
    [commitItems, inspectPaths, showToast],
  );

  useNativeFileDrop(addPaths, setDragging);

  // Apply a "send to this device" intent from Home once; later snapshots must
  // not override a recipient the user picks manually.
  useEffect(() => {
    if (appliedInitialDevice.current) return;
    if (!initialDeviceId) {
      appliedInitialDevice.current = true;
      return;
    }
    if (devices.some((device) => device.deviceId === initialDeviceId)) {
      setSelectedDeviceId(initialDeviceId);
      appliedInitialDevice.current = true;
    }
  }, [devices, initialDeviceId]);

  // Drop a selection if that device leaves the network.
  useEffect(() => {
    if (
      selectedDeviceId &&
      !devices.some((device) => device.deviceId === selectedDeviceId)
    ) {
      setSelectedDeviceId(null);
    }
  }, [devices, selectedDeviceId]);

  // Seed items when arriving from History's "Send again" action.
  useEffect(() => {
    if (seededPaths.current) return;
    seededPaths.current = true;
    if (initialPaths && initialPaths.length > 0) {
      void addPaths(initialPaths);
    }
  }, [addPaths, initialPaths]);

  const removeItem = (path: string) => {
    commitItems(itemsRef.current.filter((item) => item.path !== path));
  };

  const clearItems = () => {
    commitItems([]);
  };

  const handlePickFiles = async () => {
    if (picker !== null) return;
    setPicker("files");
    try {
      const selected = await pickFiles();
      await addPaths(selected);
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't open the file picker",
        message: errorMessage(error),
      });
    } finally {
      setPicker(null);
    }
  };

  const handlePickFolders = async () => {
    if (picker !== null) return;
    setPicker("folders");
    try {
      const selected = await pickFolders();
      await addPaths(selected);
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't open the folder picker",
        message: errorMessage(error),
      });
    } finally {
      setPicker(null);
    }
  };

  const handleSend = async () => {
    if (!selectedDevice || items.length === 0 || sending) return;
    setSending(true);
    try {
      await sendFiles(
        selectedDevice.deviceId,
        itemsRef.current.map((item) => item.path),
      );
      commitItems([]);
      showToast({
        kind: "info",
        title: selectedDevice.trusted
          ? `Sending to ${selectedDevice.name}`
          : `Request sent to ${selectedDevice.name}`,
        message: selectedDevice.trusted
          ? "Trusted device — the transfer starts without a prompt."
          : "Approve the request on the other device to start the transfer.",
      });
      onNavigate("transfers");
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't start the transfer",
        message: errorMessage(error),
      });
    } finally {
      setSending(false);
    }
  };

  const capabilities = bootstrap?.capabilities;
  const fileItems = items.filter((item) => item.kind === "file");
  const folderCount = items.length - fileItems.length;
  const totalFileBytes = fileItems.reduce((sum, item) => sum + (item.sizeBytes ?? 0), 0);
  const selectionSummary = joinSummary([
    fileItems.length > 0
      ? `${pluralize(fileItems.length, "file")} · ${formatBytes(totalFileBytes)}`
      : "",
    folderCount > 0 ? pluralize(folderCount, "folder") : "",
  ]);
  const pickerBusy = picker !== null;

  const canSend = Boolean(
    items.length > 0 &&
      selectedDevice &&
      capabilities?.lanTransfer &&
      !sending &&
      !inspecting,
  );
  const sendTitle = sending
    ? "Preparing files…"
    : items.length === 0
      ? "Add files or folders to send."
      : !selectedDevice
        ? "Choose a recipient."
        : !capabilities?.lanTransfer
          ? "LAN transfer isn't available."
          : undefined;

  return (
    <motion.div variants={staggerContainer}>
      <Rise>
        <PageHeader
          title="Send files"
          subtitle="Choose what to share, then pick a nearby device. Files travel directly over your local network — Nerf never uploads them to a cloud."
        />
      </Rise>

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_336px]">
        <Rise>
          <div>
            <div
              role="group"
              aria-label="File drop area"
              className={cn(
                "relative flex flex-col items-center justify-center rounded-[26px] border px-6 py-10 text-center shadow-[var(--shadow-sm)] transition-[border-color,background-color,box-shadow] duration-200",
                dragging
                  ? "border-accent bg-accent-soft shadow-[0_0_0_4px_var(--accent-soft)]"
                  : "border-line bg-surface",
              )}
            >
              <div
                className={cn(
                  "flex h-14 w-14 items-center justify-center rounded-[18px] border transition-all duration-200",
                  dragging
                    ? "scale-105 border-transparent bg-surface text-accent-ink shadow-[var(--shadow-sm)]"
                    : "border-line bg-surface-2 text-muted",
                )}
              >
                <Upload aria-hidden="true" size={24} strokeWidth={1.7} />
              </div>

              <p className="mt-4 text-[17px] font-semibold tracking-[-0.02em] text-ink">
                {dragging ? "Release to add" : "Drop files or folders here"}
              </p>
              <p className="mt-1.5 text-[13px] text-muted">or pick them from your PC</p>

              <div className="mt-5 flex flex-wrap items-center justify-center gap-2.5">
                <Button
                  variant="secondary"
                  onClick={() => void handlePickFiles()}
                  disabled={pickerBusy || inspecting || sending}
                >
                  {picker === "files" ? (
                    <LoaderCircle aria-hidden="true" size={15} className="animate-spin" />
                  ) : (
                    <Plus aria-hidden="true" size={15} strokeWidth={2} />
                  )}
                  Browse files
                </Button>
                <Button
                  variant="secondary"
                  onClick={() => void handlePickFolders()}
                  disabled={pickerBusy || inspecting || sending}
                >
                  {picker === "folders" ? (
                    <LoaderCircle aria-hidden="true" size={15} className="animate-spin" />
                  ) : (
                    <FolderOpen aria-hidden="true" size={15} strokeWidth={1.9} />
                  )}
                  Choose folder
                </Button>
              </div>

              {inspecting ? (
                <p className="mt-3 flex items-center gap-1.5 text-[12px] text-muted">
                  <LoaderCircle aria-hidden="true" size={12} className="animate-spin" />
                  Reading file details…
                </p>
              ) : null}
            </div>

            <AnimatePresence initial={false}>
              {items.length > 0 ? (
                <motion.section
                  key="staged-items"
                  aria-label="Staged items"
                  initial={{ opacity: 0, y: 8 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -4 }}
                  transition={{ duration: 0.24, ease: EASE_OUT }}
                  className="mt-5 overflow-hidden rounded-[22px] border border-line bg-surface shadow-[var(--shadow-sm)]"
                >
                  <div className="flex items-center justify-between gap-3 border-b border-line px-5 py-3.5">
                    <div className="min-w-0">
                      <p className="text-[13.5px] font-semibold tracking-[-0.005em] text-ink">
                        Ready to send
                      </p>
                      <p className="mt-0.5 text-[12px] text-muted">{selectionSummary}</p>
                    </div>
                    <button
                      type="button"
                      onClick={clearItems}
                      disabled={sending}
                      className="shrink-0 rounded-lg px-2.5 py-1.5 text-[12.5px] font-medium text-muted transition-colors hover:bg-hover hover:text-ink disabled:pointer-events-none disabled:opacity-45 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                    >
                      Clear all
                    </button>
                  </div>

                  <ul className="scroll-area max-h-[310px] overflow-y-auto p-1.5">
                    <AnimatePresence initial={false}>
                      {items.map((item) => (
                        <motion.li
                          key={item.path}
                          layout
                          initial={{ opacity: 0, height: 0 }}
                          animate={{ opacity: 1, height: "auto" }}
                          exit={{ opacity: 0, height: 0 }}
                          transition={{ duration: 0.2, ease: EASE_OUT }}
                          className="overflow-hidden"
                        >
                          <div className="flex items-center gap-3 rounded-[14px] px-2.5 py-2 transition-colors hover:bg-hover">
                            <FileGlyph item={item} />
                            <div className="min-w-0 flex-1">
                              <p className="truncate text-[13px] font-medium text-ink">
                                {item.name}
                              </p>
                              <p className="truncate text-[11.5px] text-faint">{item.path}</p>
                            </div>
                            <span className="hidden shrink-0 text-[12px] tabular-nums text-muted sm:block">
                              {item.kind === "folder"
                                ? "Folder"
                                : formatBytes(item.sizeBytes ?? 0)}
                            </span>
                            <IconButton
                              label={`Remove ${item.name}`}
                              size="sm"
                              disabled={sending}
                              onClick={() => removeItem(item.path)}
                            >
                              <X aria-hidden="true" size={14} strokeWidth={2} />
                            </IconButton>
                          </div>
                        </motion.li>
                      ))}
                    </AnimatePresence>
                  </ul>
                </motion.section>
              ) : null}
            </AnimatePresence>

            <p className="mt-4 flex items-start gap-2 px-1 text-[11.5px] leading-relaxed text-faint">
              <ShieldCheck
                aria-hidden="true"
                size={14}
                strokeWidth={1.8}
                className="mt-[1px] shrink-0"
              />
              Staging only reads names, types, and sizes. File contents stay untouched until you
              send.
            </p>
          </div>
        </Rise>

        <Rise>
          <div className="lg:sticky lg:top-0">
            <section
              aria-labelledby="send-recipient-heading"
              className="rounded-[24px] border border-line bg-surface p-5 shadow-[var(--shadow-sm)]"
            >
              <div className="flex items-center justify-between gap-3">
                <h2
                  id="send-recipient-heading"
                  className="text-[16px] font-semibold tracking-[-0.02em] text-ink"
                >
                  Recipient
                </h2>
                <span className="inline-flex items-center gap-1.5 rounded-full border border-line bg-surface-2 px-2.5 py-1 text-[10.5px] font-semibold text-faint">
                  <span
                    aria-hidden="true"
                    className="h-1.5 w-1.5 rounded-full"
                    style={{
                      backgroundColor: discoveryEnabled
                        ? "var(--success)"
                        : "var(--text-tertiary)",
                    }}
                  />
                  {devices.length > 0
                    ? `${devices.length} nearby`
                    : discoveryEnabled
                      ? "Searching"
                      : "Off"}
                </span>
              </div>

              {devices.length > 0 ? (
                <div
                  role="radiogroup"
                  aria-label="Recipient"
                  className="scroll-area -mr-1 mt-4 max-h-[330px] space-y-1.5 overflow-y-auto pr-1"
                >
                  {devices.map((device) => {
                    const selected = device.deviceId === selectedDeviceId;
                    return (
                      <button
                        key={device.deviceId}
                        type="button"
                        role="radio"
                        aria-checked={selected}
                        disabled={sending}
                        onClick={() => setSelectedDeviceId(device.deviceId)}
                        className={cn(
                          "flex w-full items-center gap-3 rounded-[15px] border px-3 py-2.5 text-left transition-colors duration-150 disabled:pointer-events-none disabled:opacity-60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]",
                          selected
                            ? "border-accent bg-accent-soft"
                            : "border-line bg-surface-2/40 hover:bg-hover",
                        )}
                      >
                        <DeviceGlyph
                          platform={device.platform}
                          size="sm"
                          className={selected ? "border-transparent bg-surface" : undefined}
                        />
                        <span className="min-w-0 flex-1">
                          <span className="flex min-w-0 items-center gap-1.5">
                            <span className="truncate text-[13px] font-semibold tracking-[-0.005em] text-ink">
                              {device.name}
                            </span>
                            {device.trusted ? <TrustedBadge /> : null}
                          </span>
                          <span className="mt-1 flex flex-wrap items-center gap-1.5 text-[11.5px] text-muted">
                            <span>{platformLabel(device.platform)}</span>
                            <MethodChips methods={device.methods} />
                          </span>
                        </span>
                        <span
                          aria-hidden="true"
                          className={cn(
                            "flex h-5 w-5 shrink-0 items-center justify-center rounded-full border transition-colors",
                            selected
                              ? "border-accent bg-accent text-white"
                              : "border-line-strong bg-surface text-transparent",
                          )}
                        >
                          <Check size={11} strokeWidth={3} />
                        </span>
                      </button>
                    );
                  })}
                </div>
              ) : discoveryEnabled ? (
                <div className="mt-4 flex flex-col items-center rounded-[18px] border border-line bg-surface-2/50 px-4 py-6 text-center">
                  <span className="flex h-11 w-11 items-center justify-center rounded-[14px] border border-line bg-surface text-muted">
                    <Radar aria-hidden="true" size={18} strokeWidth={1.8} />
                  </span>
                  <p className="mt-3 text-[13.5px] font-semibold text-ink">
                    No nearby devices yet
                  </p>
                  <p className="mt-1 max-w-[255px] text-[12px] leading-[1.55] text-muted">
                    Keep Nerf open on your other device and connect both to the same Wi-Fi. If it
                    still doesn&apos;t appear, allow Nerf through Windows Firewall on Private
                    networks.
                  </p>
                  <Button
                    variant="ghost"
                    size="sm"
                    className="mt-3"
                    onClick={() => onNavigate("settings")}
                  >
                    Open network settings
                  </Button>
                </div>
              ) : (
                <div className="mt-4 flex flex-col items-center rounded-[18px] border border-line bg-surface-2/50 px-4 py-6 text-center">
                  <span className="flex h-11 w-11 items-center justify-center rounded-[14px] border border-line bg-surface text-muted">
                    <WifiOff aria-hidden="true" size={18} strokeWidth={1.8} />
                  </span>
                  <p className="mt-3 text-[13.5px] font-semibold text-ink">
                    Nearby discovery is off
                  </p>
                  <p className="mt-1 max-w-[255px] text-[12px] leading-[1.55] text-muted">
                    Turn it on to find devices on your Wi-Fi.
                  </p>
                  <Button
                    variant="secondary"
                    size="sm"
                    className="mt-3"
                    onClick={() => onNavigate("settings")}
                  >
                    Open network settings
                  </Button>
                </div>
              )}

              <Button
                size="lg"
                className="mt-4 w-full"
                disabled={!canSend}
                title={sendTitle}
                onClick={() => void handleSend()}
              >
                {sending ? (
                  <LoaderCircle aria-hidden="true" size={16} className="animate-spin" />
                ) : (
                  <ArrowUpRight aria-hidden="true" size={16} strokeWidth={2} />
                )}
                {sending
                  ? "Preparing…"
                  : items.length > 0
                    ? `Send ${pluralize(items.length, "item")}`
                    : "Send"}
              </Button>

              <p className="mt-3 flex items-start justify-center gap-1.5 text-center text-[11.5px] leading-relaxed text-faint">
                <ShieldCheck
                  aria-hidden="true"
                  size={14}
                  strokeWidth={1.8}
                  className="mt-[1px] shrink-0"
                />
                <span>
                  Files travel directly over your local Wi-Fi. The recipient must approve before
                  anything is saved.
                </span>
              </p>
            </section>
          </div>
        </Rise>
      </div>
    </motion.div>
  );
}
