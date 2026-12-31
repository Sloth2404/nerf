import { useEffect, useState } from "react";
import { Download, LoaderCircle, RefreshCw, ShieldCheck } from "lucide-react";

import { ProgressBar } from "../transfers/transferUi";
import { Button } from "../ui/Button";
import { SettingRow, SettingsGroup } from "../ui/SettingsGroup";
import { useApp } from "../../hooks/useApp";
import { useToast } from "../../hooks/useToast";
import { backend } from "../../services/backend";
import { errorMessage, formatBytes, formatDateTime } from "../../shared/format";
import type { UpdateInfo, UpdateProgress } from "../../shared/types";

export function UpdatesSection() {
  const { bootstrap, updateSettings, checkForUpdate, installUpdate } = useApp();
  const { showToast } = useToast();
  const savedFeed = bootstrap?.settings.updates.feedUrl ?? "";
  const [feedDraft, setFeedDraft] = useState(savedFeed);
  const [savingFeed, setSavingFeed] = useState(false);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);

  useEffect(() => {
    setFeedDraft(savedFeed);
  }, [savedFeed]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    backend
      .onUpdateProgress((next) => {
        if (!disposed) setProgress(next);
      })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch(() => {
        // Progress events are optional; the install still works without them.
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  if (!bootstrap) return null;
  const { app, settings } = bootstrap;
  const normalizedDraft = feedDraft.trim();
  const dirty = normalizedDraft !== (settings.updates.feedUrl ?? "");
  const canCheck = Boolean(settings.updates.feedUrl) && !savingFeed && !checking && !installing;

  const handleSaveFeed = async () => {
    if (savingFeed || installing) return;
    setSavingFeed(true);
    setError(null);
    setStatus(null);
    setUpdate(null);
    try {
      await updateSettings({ updates: { feedUrl: normalizedDraft } });
      showToast({
        kind: "success",
        title: normalizedDraft ? "Update feed saved" : "Update feed cleared",
      });
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setSavingFeed(false);
    }
  };

  const handleCheck = async () => {
    if (!canCheck) return;
    setChecking(true);
    setError(null);
    setStatus(null);
    setUpdate(null);
    try {
      const result = await checkForUpdate();
      if (result) {
        setUpdate(result);
      } else {
        setStatus(`Nerf ${app.version} is up to date.`);
      }
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setChecking(false);
    }
  };

  const handleInstall = async () => {
    if (installing || !update) return;
    setInstalling(true);
    setError(null);
    setProgress({ downloaded: 0, total: null });
    try {
      await installUpdate();
      // On Windows the updater normally exits the app and lets the installer
      // relaunch it. If the command returns, the installer is running.
      setStatus("The installer is running. Nerf will restart in the new version.");
    } catch (cause) {
      setError(errorMessage(cause));
      setInstalling(false);
      setProgress(null);
    }
  };

  const percent = progress?.total
    ? Math.min(100, (progress.downloaded / progress.total) * 100)
    : installing
      ? 35
      : 0;

  return (
    <SettingsGroup
      title="Updates"
      footer={
        <div className="flex items-start gap-2.5">
          <ShieldCheck
            aria-hidden="true"
            size={16}
            strokeWidth={1.9}
            className="mt-0.5 shrink-0 text-[var(--success)]"
          />
          <p className="text-[12px] leading-[1.55] text-muted">
            <span className="font-semibold text-ink">Signed releases only.</span> The update feed
            is a static <code className="font-mono text-[11px]">latest.json</code> that carries
            release notes and the installer URL. Nerf verifies the installer against its built-in
            updater public key before running it. The feed never receives your files; peer-to-peer
            transfers stay direct.
          </p>
        </div>
      }
    >
      <SettingRow
        title="Update feed URL"
        description="HTTPS address of your published latest.json. Plain HTTP is accepted only on loopback for local testing."
        align="start"
      >
        <form
          onSubmit={(event) => {
            event.preventDefault();
            void handleSaveFeed();
          }}
          className="flex flex-col items-start gap-2 sm:items-end"
        >
          <input
            type="url"
            value={feedDraft}
            onChange={(event) => setFeedDraft(event.target.value)}
            disabled={savingFeed || installing}
            aria-label="Update feed URL"
            spellCheck={false}
            autoComplete="off"
            placeholder="https://updates.example.com/nerf/latest.json"
            className="field w-[330px] max-w-full"
          />
          <div className="flex items-center gap-1.5">
            {savedFeed ? (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={savingFeed || installing || normalizedDraft === ""}
                onClick={() => setFeedDraft("")}
              >
                Clear
              </Button>
            ) : null}
            <Button
              type="submit"
              variant="secondary"
              size="sm"
              disabled={!dirty || savingFeed || installing}
            >
              {savingFeed ? (
                <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
              ) : null}
              Save feed
            </Button>
          </div>
        </form>
      </SettingRow>

      <SettingRow
        title="Current version"
        description="Check your feed for a newer signed release."
      >
        <div className="flex flex-col items-start gap-2 sm:items-end">
          <p className="text-[12.5px] font-medium text-muted">Nerf {app.version}</p>
          <div className="flex flex-wrap items-center justify-end gap-1.5">
            {dirty ? (
              <span className="text-[11.5px] text-muted">Save the feed URL first</span>
            ) : null}
            <Button
              type="button"
              variant="secondary"
              size="sm"
              disabled={!canCheck || dirty}
              onClick={() => void handleCheck()}
            >
              {checking ? (
                <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
              ) : (
                <RefreshCw aria-hidden="true" size={13} strokeWidth={1.9} />
              )}
              {checking ? "Checking…" : "Check for updates"}
            </Button>
          </div>
        </div>
      </SettingRow>

      {error || status || update || installing ? (
        <div className="px-5 py-4">
          {error ? (
            <p role="alert" className="text-[12px] leading-[1.55] text-danger">
              {error}
            </p>
          ) : null}

          {status && !error ? (
            <p role="status" className="text-[12px] leading-[1.55] text-muted">
              {status}
            </p>
          ) : null}

          {update ? (
            <div className="rounded-[16px] border border-line bg-surface-2/50 p-4">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="min-w-0">
                  <p className="text-[13.5px] font-semibold tracking-[-0.01em] text-ink">
                    Nerf {update.version} is available
                  </p>
                  <p className="mt-0.5 text-[11.5px] text-muted">
                    You have {update.currentVersion}
                    {update.dateUnix ? ` · Released ${formatDateTime(update.dateUnix * 1000)}` : ""}
                  </p>
                </div>
                <Button
                  type="button"
                  size="sm"
                  disabled={installing}
                  onClick={() => void handleInstall()}
                >
                  {installing ? (
                    <LoaderCircle aria-hidden="true" size={13} className="animate-spin" />
                  ) : (
                    <Download aria-hidden="true" size={13} strokeWidth={2} />
                  )}
                  {installing ? "Installing…" : "Install update & restart"}
                </Button>
              </div>

              {update.notes ? (
                <p className="mt-3 whitespace-pre-line break-words text-[12px] leading-[1.6] text-muted">
                  {update.notes}
                </p>
              ) : null}

              {installing ? (
                <div className="mt-3">
                  <ProgressBar value={percent} tone="accent" />
                  <p className="mt-1.5 text-[11.5px] text-muted">
                    {progress?.total
                      ? `Downloading and verifying ${formatBytes(progress.downloaded)} of ${formatBytes(progress.total)}…`
                      : "Downloading and verifying the signed installer…"}
                    {" "}Nerf will close and restart when installation begins.
                  </p>
                </div>
              ) : (
                <p className="mt-3 text-[11.5px] leading-[1.5] text-muted">
                  Nerf downloads the installer from the feed, verifies its signature, then closes
                  and restarts in the new version. No settings are made on your behalf.
                </p>
              )}
            </div>
          ) : null}
        </div>
      ) : null}
    </SettingsGroup>
  );
}
