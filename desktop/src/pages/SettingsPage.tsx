import { useEffect, useState, type FormEvent } from "react";
import { motion } from "framer-motion";
import {
  Check,
  Copy,
  ExternalLink,
  FolderOpen,
  LoaderCircle,
  ShieldCheck,
} from "lucide-react";

import { staggerContainer } from "../animations/motion";
import { Rise } from "../components/motion/Rise";
import { PageHeader } from "../components/PageHeader";
import { PairingSection, TrustedDevicesSection } from "../components/settings/PairingSettings";
import { UpdatesSection } from "../components/settings/UpdatesSection";
import { Button } from "../components/ui/Button";
import { IconButton } from "../components/ui/IconButton";
import { SegmentedControl, type SegmentOption } from "../components/ui/SegmentedControl";
import { SettingRow, SettingsGroup } from "../components/ui/SettingsGroup";
import { Toggle } from "../components/ui/Toggle";
import { useApp } from "../hooks/useApp";
import { useToast } from "../hooks/useToast";
import { backend } from "../services/backend";
import { pickDownloadFolder } from "../services/native";
import { errorMessage, platformLabel } from "../shared/format";
import type { Accent, AppearancePatch, Theme } from "../shared/types";

const MAX_DEVICE_NAME_CHARS = 48;

const THEME_OPTIONS: ReadonlyArray<SegmentOption<Theme>> = [
  { value: "system", label: "System" },
  { value: "light", label: "Light" },
  { value: "dark", label: "Dark" },
];

const ACCENTS: ReadonlyArray<{ value: Accent; label: string; color: string }> = [
  { value: "blue", label: "Blue", color: "#0A84FF" },
  { value: "violet", label: "Violet", color: "#7C6BFF" },
  { value: "rose", label: "Rose", color: "#F0508A" },
  { value: "orange", label: "Orange", color: "#FF9500" },
  { value: "graphite", label: "Graphite", color: "#8E8E93" },
];

type CopiedField = "id" | "fingerprint" | null;
type OpenedFolder = "download" | "data" | null;

export function SettingsPage() {
  const { bootstrap, updateSettings, setLaunchAtStartup } = useApp();
  const { showToast } = useToast();

  const [nameDraft, setNameDraft] = useState(bootstrap?.settings.deviceName ?? "");
  const [savingName, setSavingName] = useState(false);
  const [savingLaunch, setSavingLaunch] = useState(false);
  const [changingFolder, setChangingFolder] = useState(false);
  const [savingNetwork, setSavingNetwork] = useState(false);
  const [openingFolder, setOpeningFolder] = useState<OpenedFolder>(null);
  const [copiedField, setCopiedField] = useState<CopiedField>(null);

  const savedDeviceName = bootstrap?.settings.deviceName ?? "";

  useEffect(() => {
    setNameDraft(savedDeviceName);
  }, [savedDeviceName]);

  if (!bootstrap) return null;

  const { app, identity, settings, runtime, engine } = bootstrap;
  const { appearance, network } = settings;

  const normalizedName = nameDraft.trim().replace(/\s+/g, " ");
  const nameLength = Array.from(normalizedName).length;
  const nameError =
    nameLength === 0
      ? "Enter a name for this PC."
      : nameLength > MAX_DEVICE_NAME_CHARS
        ? `Use ${MAX_DEVICE_NAME_CHARS} characters or fewer.`
        : null;
  const nameDirty = normalizedName !== savedDeviceName;

  const showError = (title: string, error: unknown) => {
    showToast({ kind: "error", title, message: errorMessage(error) });
  };

  const handleSaveName = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!nameDirty || nameError || savingName) return;

    setSavingName(true);
    try {
      const saved = await updateSettings({ deviceName: normalizedName });
      setNameDraft(saved.deviceName);
      showToast({ kind: "success", title: "Device name updated" });
    } catch (error) {
      showError("Couldn't update the device name", error);
    } finally {
      setSavingName(false);
    }
  };

  const changeAppearance = async (patch: AppearancePatch) => {
    try {
      await updateSettings({ appearance: patch });
    } catch (error) {
      showError("Couldn't update appearance", error);
    }
  };

  const changeNetwork = async (patch: {
    discoveryEnabled?: boolean;
    tcpFallback?: boolean;
  }) => {
    if (savingNetwork) return;
    setSavingNetwork(true);
    try {
      await updateSettings({ network: patch });
      const enabling = patch.discoveryEnabled === true;
      if (enabling) {
        showToast({
          kind: "success",
          title: "Nearby discovery is on",
          message: "Nerf is now visible to devices on your Wi-Fi.",
        });
      }
    } catch (error) {
      showError("Couldn't update network settings", error);
    } finally {
      setSavingNetwork(false);
    }
  };

  const handleChangeFolder = async () => {
    if (changingFolder) return;
    setChangingFolder(true);
    try {
      const chosen = await pickDownloadFolder(settings.downloadDir);
      if (!chosen) return;
      await updateSettings({ downloadDir: chosen });
      showToast({ kind: "success", title: "Download folder updated" });
    } catch (error) {
      showError("Couldn't update the download folder", error);
    } finally {
      setChangingFolder(false);
    }
  };

  const handleOpenFolder = async (which: Exclude<OpenedFolder, null>) => {
    if (openingFolder !== null) return;
    setOpeningFolder(which);
    try {
      if (which === "download") await backend.openDownloadFolder();
      else await backend.openDataFolder();
    } catch (error) {
      showError(
        which === "download"
          ? "Couldn't open the download folder"
          : "Couldn't open the app data folder",
        error,
      );
    } finally {
      setOpeningFolder(null);
    }
  };

  const handleLaunchChange = async (enabled: boolean) => {
    if (savingLaunch) return;
    setSavingLaunch(true);
    try {
      const actual = await setLaunchAtStartup(enabled);
      showToast({
        kind: "success",
        title: actual ? "Nerf will open when you sign in" : "Launch at sign-in turned off",
      });
    } catch (error) {
      showError("Couldn't change the startup setting", error);
    } finally {
      setSavingLaunch(false);
    }
  };

  const handleCopy = async (value: string, field: Exclude<CopiedField, null>, label: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedField(field);
      window.setTimeout(() => {
        setCopiedField((current) => (current === field ? null : current));
      }, 1800);
      showToast({ kind: "success", title: `${label} copied` });
    } catch {
      showToast({
        kind: "error",
        title: `Couldn't copy the ${label.toLowerCase()}`,
        message: "Clipboard access was blocked by the system.",
      });
    }
  };

  return (
    <motion.div variants={staggerContainer} className="mx-auto max-w-[860px]">
      <Rise>
        <PageHeader
          title="Settings"
          subtitle="Make Nerf feel at home on this PC. Changes are saved as you make them."
        />
      </Rise>

      <div className="space-y-7">
        <Rise>
          <SettingsGroup title="Appearance">
            <SettingRow title="Theme" description="Choose how Nerf looks on this PC.">
              <SegmentedControl<Theme>
                ariaLabel="Theme"
                value={appearance.theme}
                options={THEME_OPTIONS}
                onChange={(theme) => void changeAppearance({ theme })}
              />
            </SettingRow>

            <SettingRow
              title="Accent color"
              description="Used for primary actions, selections, and highlights."
            >
              <div role="radiogroup" aria-label="Accent color" className="flex items-center gap-0.5">
                {ACCENTS.map((accent) => {
                  const selected = appearance.accent === accent.value;
                  return (
                    <button
                      key={accent.value}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      aria-label={accent.label}
                      title={accent.label}
                      onClick={() => {
                        if (!selected) void changeAppearance({ accent: accent.value });
                      }}
                      className="flex h-8 w-8 items-center justify-center rounded-full border-2 transition-[border-color,transform] duration-150 hover:scale-105 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
                      style={{ borderColor: selected ? "var(--text)" : "transparent" }}
                    >
                      <span
                        className="flex h-[22px] w-[22px] items-center justify-center rounded-full"
                        style={{ backgroundColor: accent.color }}
                      >
                        {selected ? (
                          <Check
                            aria-hidden="true"
                            size={12}
                            strokeWidth={3}
                            className="text-white drop-shadow-[0_1px_1px_rgba(0,0,0,0.3)]"
                          />
                        ) : null}
                      </span>
                    </button>
                  );
                })}
              </div>
            </SettingRow>

            <SettingRow
              title="Reduce motion"
              description="Minimize transitions and animated effects across Nerf."
            >
              <Toggle
                label="Reduce motion"
                checked={appearance.reduceMotion}
                onChange={(checked) => void changeAppearance({ reduceMotion: checked })}
              />
            </SettingRow>
          </SettingsGroup>
        </Rise>

        <Rise>
          <SettingsGroup
            title="Network"
            footer={
              <div className="flex items-start gap-2.5">
                <ShieldCheck
                  aria-hidden="true"
                  size={16}
                  strokeWidth={1.9}
                  className="mt-0.5 shrink-0 text-[var(--success)]"
                />
                <p className="text-[12px] leading-[1.55] text-muted">
                  <span className="font-semibold text-ink">Direct LAN only.</span> Nerf listens on
                  UDP and TCP port {engine.listenPort} for nearby devices. Files travel only
                  between the two devices — never through a relay or cloud service. Windows
                  Firewall may ask for permission the first time.
                </p>
              </div>
            }
          >
            <SettingRow
              title="Discover nearby devices"
              description="Show this PC to Nerf devices on your Wi-Fi and find them for sending. Turning it off stops discovery; this PC stays ready for requests from devices that already know it."
            >
              <div className="flex items-center gap-3">
                {savingNetwork ? (
                  <span className="text-[11.5px] text-faint">Updating…</span>
                ) : null}
                <Toggle
                  label="Discover nearby devices"
                  checked={network.discoveryEnabled}
                  disabled={savingNetwork}
                  onChange={(checked) => void changeNetwork({ discoveryEnabled: checked })}
                />
              </div>
            </SettingRow>

            <SettingRow
              title="Allow TCP fallback"
              description="If QUIC over UDP is blocked on your network, connect directly over TLS/TCP instead. Both options are encrypted device-to-device connections."
            >
              <Toggle
                label="Allow TCP fallback"
                checked={network.tcpFallback}
                disabled={savingNetwork}
                onChange={(checked) => void changeNetwork({ tcpFallback: checked })}
              />
            </SettingRow>
          </SettingsGroup>
        </Rise>

        <Rise>
          <UpdatesSection />
        </Rise>

        <Rise>
          <PairingSection />
        </Rise>

        <Rise>
          <TrustedDevicesSection />
        </Rise>

        <Rise>
          <SettingsGroup
            title="Device"
            footer={
              <div className="flex items-start gap-2.5">
                <ShieldCheck
                  aria-hidden="true"
                  size={16}
                  strokeWidth={1.9}
                  className="mt-0.5 shrink-0 text-[var(--success)]"
                />
                <p className="text-[12px] leading-[1.55] text-muted">
                  <span className="font-semibold text-ink">Private key sealed on this PC.</span>{" "}
                  Nerf protects your Ed25519 identity with Windows Data Protection (DPAPI) for
                  the current Windows user. It is never written in plaintext or sent anywhere.
                </p>
              </div>
            }
          >
            <SettingRow
              title="Device name"
              description="The name other people see when you send files."
            >
              <form onSubmit={(event) => void handleSaveName(event)} className="flex flex-col items-end gap-1.5">
                <div className="flex items-center gap-2">
                  <input
                    type="text"
                    value={nameDraft}
                    onChange={(event) => setNameDraft(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === "Escape") setNameDraft(savedDeviceName);
                    }}
                    aria-label="Device name"
                    aria-invalid={nameError ? true : undefined}
                    spellCheck={false}
                    autoComplete="off"
                    maxLength={96}
                    className="field w-[218px]"
                    placeholder="Name this PC"
                  />
                  <Button
                    type="submit"
                    variant="secondary"
                    size="sm"
                    disabled={!nameDirty || Boolean(nameError) || savingName}
                  >
                    {savingName ? (
                      <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
                    ) : null}
                    Save
                  </Button>
                </div>
                {nameError ? (
                  <p role="alert" className="text-[11.5px] text-danger">
                    {nameError}
                  </p>
                ) : null}
              </form>
            </SettingRow>

            <SettingRow
              title="Device ID"
              description="Stable identifier derived from your public key."
            >
              <div className="flex items-center gap-1.5">
                <code
                  title={identity.deviceId}
                  className="max-w-[292px] truncate font-mono text-[11.5px] text-muted"
                >
                  {identity.deviceId}
                </code>
                <IconButton
                  label="Copy device ID"
                  size="sm"
                  onClick={() => void handleCopy(identity.deviceId, "id", "Device ID")}
                >
                  {copiedField === "id" ? (
                    <Check aria-hidden="true" size={13} className="text-[var(--success)]" />
                  ) : (
                    <Copy aria-hidden="true" size={13} strokeWidth={1.9} />
                  )}
                </IconButton>
              </div>
            </SettingRow>

            <SettingRow
              title="Identity fingerprint"
              description="Compare this code in person to verify your device before pairing."
            >
              <code className="max-w-[340px] break-words font-mono text-[11px] leading-[1.75] text-muted sm:text-right">
                {identity.fingerprint}
              </code>
            </SettingRow>
          </SettingsGroup>
        </Rise>

        <Rise>
          <SettingsGroup title="Storage">
            <SettingRow
              title="Default download folder"
              description="Accepted files are saved here. Nerf checks that the folder exists and is writable before changing it."
              align="start"
            >
              <div className="flex flex-col items-start gap-2 sm:items-end">
                <p className="max-w-[330px] break-all text-[12px] leading-relaxed text-muted">
                  {settings.downloadDir}
                </p>
                <div className="flex flex-wrap items-center gap-1.5">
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
                    disabled={openingFolder !== null}
                    onClick={() => void handleOpenFolder("download")}
                  >
                    {openingFolder === "download" ? (
                      <LoaderCircle aria-hidden="true" size={14} className="animate-spin" />
                    ) : (
                      <ExternalLink aria-hidden="true" size={14} strokeWidth={1.9} />
                    )}
                    Open folder
                  </Button>
                </div>
              </div>
            </SettingRow>
          </SettingsGroup>
        </Rise>

        <Rise>
          <SettingsGroup title="Startup">
            <SettingRow
              title="Launch at sign-in"
              description="Open Nerf automatically when you sign in to Windows."
            >
              <div className="flex items-center gap-3">
                {savingLaunch ? <span className="text-[11.5px] text-faint">Updating…</span> : null}
                <Toggle
                  label="Launch at sign-in"
                  checked={runtime.launchAtStartup}
                  disabled={savingLaunch}
                  onChange={(enabled) => void handleLaunchChange(enabled)}
                />
              </div>
            </SettingRow>
          </SettingsGroup>
        </Rise>

        <Rise>
          <SettingsGroup
            title="About"
            footer={
              <div className="flex items-start gap-2.5">
                <ShieldCheck
                  aria-hidden="true"
                  size={16}
                  strokeWidth={1.9}
                  className="mt-0.5 shrink-0 text-[var(--success)]"
                />
                <p className="text-[12px] leading-[1.55] text-muted">
                  <span className="font-semibold text-ink">No cloud storage. No file relays.</span>{" "}
                  Nerf's online architecture allows servers to carry only connection metadata;
                  file bytes are designed to travel directly between devices.
                </p>
              </div>
            }
          >
            <SettingRow
              title="Version"
              description="Direct LAN and internet file transfer for Windows."
            >
              <p className="text-[12.5px] font-medium text-muted">Nerf {app.version}</p>
            </SettingRow>

            <SettingRow title="Platform">
              <p className="text-[12.5px] font-medium text-muted">
                {platformLabel(app.platform)} · {app.arch}
              </p>
            </SettingRow>

            <SettingRow
              title="App data folder"
              description="Settings and your protected device identity live here."
              align="start"
            >
              <div className="flex flex-col items-start gap-2 sm:items-end">
                <p className="max-w-[340px] break-all text-[12px] leading-relaxed text-muted sm:text-right">
                  {runtime.dataDir}
                </p>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={openingFolder !== null}
                  onClick={() => void handleOpenFolder("data")}
                >
                  {openingFolder === "data" ? (
                    <LoaderCircle aria-hidden="true" size={14} className="animate-spin" />
                  ) : (
                    <ExternalLink aria-hidden="true" size={14} strokeWidth={1.9} />
                  )}
                  Open folder
                </Button>
              </div>
            </SettingRow>
          </SettingsGroup>
        </Rise>
      </div>

      <Rise>
        <p className="mt-8 text-center text-[11.5px] text-faint">
          Nerf {app.version} · Rust core, Tauri 2, React
        </p>
      </Rise>
    </motion.div>
  );
}
