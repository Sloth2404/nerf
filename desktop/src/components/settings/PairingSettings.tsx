import { useEffect, useMemo, useState, type FormEvent } from "react";
import { renderSVG } from "uqr";
import { Check, Copy, KeyRound, LoaderCircle, QrCode, ShieldCheck, Trash2 } from "lucide-react";

import { DeviceGlyph } from "../files/DeviceGlyph";
import { Button } from "../ui/Button";
import { SettingRow, SettingsGroup } from "../ui/SettingsGroup";
import { useApp } from "../../hooks/useApp";
import { useToast } from "../../hooks/useToast";
import { errorMessage, formatDateTime, platformLabel } from "../../shared/format";
import type { PairingInviteView } from "../../shared/types";

function formatCode(code: string): string {
  return code.length === 8 ? `${code.slice(0, 4)}-${code.slice(4)}` : code;
}

function useCountdown(expiresAtUnixMs: number | null): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (expiresAtUnixMs === null) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, [expiresAtUnixMs]);
  return expiresAtUnixMs === null ? 0 : Math.max(0, expiresAtUnixMs - now);
}

function InviteCard({
  invite,
  canceling,
  onCancel,
}: {
  invite: PairingInviteView;
  canceling: boolean;
  onCancel: () => void;
}) {
  const { showToast } = useToast();
  const [copied, setCopied] = useState(false);
  const qrSvg = useMemo(() => {
    try {
      return renderSVG(invite.uri, {
        ecc: "M",
        border: 2,
        pixelSize: 8,
        whiteColor: "#ffffff",
        blackColor: "#111111",
      });
    } catch {
      return null;
    }
  }, [invite.uri]);
  const remainingMs = useCountdown(invite.expiresAtUnixMs);
  const expired = remainingMs <= 0;
  const totalSeconds = Math.ceil(remainingMs / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = String(totalSeconds % 60).padStart(2, "0");

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(formatCode(invite.code));
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
      showToast({ kind: "success", title: "Pairing code copied" });
    } catch {
      showToast({
        kind: "error",
        title: "Couldn't copy the pairing code",
        message: "Clipboard access was blocked by the system.",
      });
    }
  };

  return (
    <div className="flex flex-col gap-4 px-5 py-4 sm:flex-row sm:items-start sm:justify-between sm:gap-6">
      <div className="min-w-0 max-w-[360px]">
        <p className="text-[13.5px] font-semibold tracking-[-0.005em] text-ink">
          Pairing code for this PC
        </p>
        <p className="mt-0.5 text-[12px] leading-[1.5] text-muted">
          On the other PC, open Settings → Pairing, choose this PC under “Nearby PC to pair
          with”, and enter this code. The code works once and expires after five minutes. The QR
          code carries the same one-time invite for a Nerf app that can scan it.
        </p>
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <code
            aria-label="Pairing code"
            className="select-all rounded-[10px] border border-line bg-surface-2 px-3 py-1.5 font-mono text-[19px] font-semibold tracking-[0.14em] text-ink"
          >
            {formatCode(invite.code)}
          </code>
          <Button variant="ghost" size="sm" onClick={() => void handleCopy()}>
            {copied ? (
              <Check aria-hidden="true" size={13} className="text-[var(--success)]" />
            ) : (
              <Copy aria-hidden="true" size={13} strokeWidth={1.9} />
            )}
            Copy
          </Button>
        </div>
        <p
          className="mt-2 text-[11.5px] font-medium tabular-nums"
          style={{ color: expired ? "var(--danger)" : "var(--text-secondary)" }}
        >
          {expired ? "This code has expired. Create a new one." : `Expires in ${minutes}:${seconds}`}
        </p>
      </div>

      <div className="flex shrink-0 flex-col items-center gap-2 self-center sm:self-start">
        <div className="flex h-[164px] w-[164px] items-center justify-center overflow-hidden rounded-[16px] border border-line bg-white p-1.5 shadow-[var(--shadow-sm)]">
          {qrSvg ? (
            <div
              aria-label="Pairing QR code"
              role="img"
              className="h-full w-full opacity-100 [&_svg]:h-full [&_svg]:w-full"
              style={{ opacity: expired ? 0.25 : 1 }}
              // The SVG is generated locally from our own nerf:// URI.
              dangerouslySetInnerHTML={{ __html: qrSvg }}
            />
          ) : (
            <QrCode aria-hidden="true" size={42} strokeWidth={1.4} className="text-muted" />
          )}
        </div>
        <button
          type="button"
          disabled={canceling}
          onClick={onCancel}
          className="text-[11.5px] font-medium text-muted underline-offset-2 transition-colors hover:text-ink hover:underline disabled:opacity-50"
        >
          {canceling ? "Canceling…" : "Cancel code"}
        </button>
      </div>
    </div>
  );
}

export function PairingSection() {
  const { bootstrap, createPairingInvite, cancelPairingInvite, pairWithDevice } = useApp();
  const { showToast } = useToast();
  const [creating, setCreating] = useState(false);
  const [canceling, setCanceling] = useState(false);
  const [selectedDeviceId, setSelectedDeviceId] = useState<string>("");
  const [code, setCode] = useState("");
  const [pairing, setPairing] = useState(false);
  const [pairError, setPairError] = useState<string | null>(null);

  if (!bootstrap) return null;
  const { engine } = bootstrap;
  const invite = engine.pairingInvite;
  const devices = engine.devices;
  const selected =
    devices.find((device) => device.deviceId === selectedDeviceId) ??
    devices.find((device) => !device.trusted) ??
    devices[0];

  const handleCreate = async () => {
    if (creating) return;
    setCreating(true);
    try {
      await createPairingInvite();
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't create a pairing code",
        message: errorMessage(error),
      });
    } finally {
      setCreating(false);
    }
  };

  const handleCancel = async () => {
    if (canceling) return;
    setCanceling(true);
    try {
      await cancelPairingInvite();
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't cancel the pairing code",
        message: errorMessage(error),
      });
    } finally {
      setCanceling(false);
    }
  };

  const handlePair = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (pairing) return;
    if (!selected) {
      setPairError("No nearby PC is available to pair with yet.");
      return;
    }
    const cleaned = code.replace(/[\s-]/g, "");
    if (cleaned.length !== 8) {
      setPairError("Enter the 8-character code shown on the other PC, like ABCD-EFGH.");
      return;
    }
    setPairing(true);
    setPairError(null);
    try {
      const device = await pairWithDevice(selected.deviceId, code);
      setCode("");
      showToast({
        kind: "success",
        title: `Paired with ${device.name}`,
        message: "Its transfers are now saved without an approval prompt.",
      });
    } catch (error) {
      setPairError(errorMessage(error));
    } finally {
      setPairing(false);
    }
  };

  return (
    <SettingsGroup
      title="Pairing"
      footer={
        <div className="flex items-start gap-2.5">
          <ShieldCheck
            aria-hidden="true"
            size={16}
            strokeWidth={1.9}
            className="mt-0.5 shrink-0 text-[var(--success)]"
          />
          <p className="text-[12px] leading-[1.55] text-muted">
            <span className="font-semibold text-ink">Pair once, skip the prompt.</span> Pairing
            exchanges device identity keys over an encrypted direct connection while both PCs
            show the same one-time code. Trusted devices are accepted automatically into your
            download folder; everyone else still needs your approval.
          </p>
        </div>
      }
    >
      {invite ? (
        <InviteCard invite={invite} canceling={canceling} onCancel={() => void handleCancel()} />
      ) : (
        <SettingRow
          title="Show a pairing code"
          description="Create a one-time code and QR code for another PC to pair with this one."
        >
          <Button variant="secondary" size="sm" disabled={creating} onClick={() => void handleCreate()}>
            {creating ? (
              <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
            ) : (
              <KeyRound aria-hidden="true" size={13} strokeWidth={1.9} />
            )}
            {creating ? "Creating…" : "Create pairing code"}
          </Button>
        </SettingRow>
      )}

      <div className="px-5 py-4">
        <p className="text-[13.5px] font-semibold tracking-[-0.005em] text-ink">
          Pair with another PC
        </p>
        <p className="mt-0.5 max-w-[420px] text-[12px] leading-[1.5] text-muted">
          Choose a nearby PC that is showing a pairing code, then enter its code.
        </p>

        {devices.length === 0 ? (
          <p className="mt-3 rounded-[12px] border border-line bg-surface-2/50 px-3.5 py-3 text-[12px] leading-[1.55] text-muted">
            No nearby PCs right now. Keep Nerf open on the PC showing the code and connect both
            PCs to the same Wi-Fi.
          </p>
        ) : (
          <form onSubmit={(event) => void handlePair(event)} className="mt-3 flex flex-col gap-2">
            <div className="flex flex-wrap items-center gap-2">
              <select
                aria-label="Nearby PC to pair with"
                value={selected?.deviceId ?? ""}
                disabled={pairing}
                onChange={(event) => {
                  setSelectedDeviceId(event.target.value);
                  setPairError(null);
                }}
                className="field h-9 w-[218px]"
              >
                {devices.map((device) => (
                  <option key={device.deviceId} value={device.deviceId}>
                    {device.name}
                    {device.trusted ? " (paired)" : ""}
                  </option>
                ))}
              </select>
              <input
                type="text"
                value={code}
                disabled={pairing}
                onChange={(event) => {
                  setCode(event.target.value.toUpperCase());
                  setPairError(null);
                }}
                placeholder="ABCD-EFGH"
                aria-label="Pairing code"
                aria-invalid={pairError ? true : undefined}
                autoComplete="off"
                autoCapitalize="characters"
                spellCheck={false}
                maxLength={12}
                className="field h-9 w-[150px] font-mono tracking-[0.08em] uppercase"
              />
              <Button type="submit" size="sm" disabled={pairing || code.trim().length === 0}>
                {pairing ? (
                  <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
                ) : null}
                {pairing ? "Pairing…" : "Pair"}
              </Button>
            </div>
            {pairError ? (
              <p role="alert" className="text-[11.5px] leading-[1.5] text-danger">
                {pairError}
              </p>
            ) : null}
          </form>
        )}
      </div>
    </SettingsGroup>
  );
}

export function TrustedDevicesSection() {
  const { bootstrap, removeTrustedDevice } = useApp();
  const { showToast } = useToast();
  const [removingId, setRemovingId] = useState<string | null>(null);

  if (!bootstrap) return null;
  const trusted = bootstrap.engine.trustedDevices;

  const handleRemove = async (deviceId: string, name: string) => {
    if (removingId) return;
    setRemovingId(deviceId);
    try {
      await removeTrustedDevice(deviceId);
      showToast({
        kind: "success",
        title: `Removed ${name}`,
        message: "Its transfers will need approval again.",
      });
    } catch (error) {
      showToast({
        kind: "error",
        title: "Couldn't remove the trusted device",
        message: errorMessage(error),
      });
    } finally {
      setRemovingId(null);
    }
  };

  return (
    <SettingsGroup
      title="Trusted devices"
      footer={
        <p className="text-[12px] leading-[1.55] text-muted">
          Trusted devices stay paired on this PC until you remove them. Removing a device keeps
          its past transfers in History.
        </p>
      }
    >
      {trusted.length === 0 ? (
        <div className="px-5 py-4">
          <p className="text-[13px] font-medium text-ink">No trusted devices yet</p>
          <p className="mt-0.5 text-[12px] leading-[1.5] text-muted">
            Pair another PC above to have its transfers accepted without a prompt.
          </p>
        </div>
      ) : (
        trusted.map((device) => (
          <div
            key={device.deviceId}
            className="flex flex-col gap-3 px-5 py-3.5 sm:flex-row sm:items-center sm:justify-between sm:gap-6"
          >
            <div className="flex min-w-0 items-center gap-3">
              <DeviceGlyph platform={device.platform} size="sm" />
              <div className="min-w-0">
                <p className="truncate text-[13.5px] font-semibold tracking-[-0.005em] text-ink">
                  {device.name}
                </p>
                <p className="mt-0.5 truncate text-[11.5px] text-muted">
                  {platformLabel(device.platform)} · Paired {formatDateTime(device.trustedAtUnixMs)}
                </p>
              </div>
            </div>
            <Button
              variant="secondary"
              size="sm"
              disabled={removingId === device.deviceId}
              onClick={() => void handleRemove(device.deviceId, device.name)}
            >
              {removingId === device.deviceId ? (
                <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
              ) : (
                <Trash2 aria-hidden="true" size={13} strokeWidth={1.9} />
              )}
              {removingId === device.deviceId ? "Removing…" : "Remove"}
            </Button>
          </div>
        ))
      )}
    </SettingsGroup>
  );
}
