import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

import { backend } from "../services/backend";
import { errorMessage } from "../shared/format";
import type {
  AppSettings,
  DesktopBootstrap,
  EngineSnapshot,
  InternetInviteView,
  PairingInviteView,
  SelectedItem,
  SettingsPatch,
  TransferView,
  TrustedDevice,
  UpdateInfo,
} from "../shared/types";

export type AppStatus = "loading" | "ready" | "error";

interface AppContextValue {
  status: AppStatus;
  bootstrap: DesktopBootstrap | null;
  error: string | null;
  reload: () => Promise<void>;
  updateSettings: (patch: SettingsPatch) => Promise<AppSettings>;
  setLaunchAtStartup: (enabled: boolean) => Promise<boolean>;
  inspectPaths: (paths: string[]) => Promise<SelectedItem[]>;
  sendFiles: (deviceId: string, paths: string[]) => Promise<TransferView>;
  respondToRequest: (requestId: string, accept: boolean) => Promise<void>;
  cancelTransfer: (transferId: string) => Promise<void>;
  pauseTransfer: (transferId: string) => Promise<void>;
  resumeTransfer: (transferId: string) => Promise<void>;
  retryTransfer: (transferId: string) => Promise<TransferView>;
  discardPartial: (transferId: string) => Promise<void>;
  createPairingInvite: () => Promise<PairingInviteView>;
  cancelPairingInvite: () => Promise<void>;
  pairWithDevice: (deviceId: string, code: string) => Promise<TrustedDevice>;
  removeTrustedDevice: (deviceId: string) => Promise<void>;
  createInternetInvite: (paths: string[]) => Promise<InternetInviteView>;
  createInternetResumeInvite: (transferId: string) => Promise<InternetInviteView>;
  acceptInternetInvite: (code: string) => Promise<InternetInviteView>;
  completeInternetInvite: (responseCode: string) => Promise<TransferView>;
  cancelInternetInvite: () => Promise<void>;
  checkForUpdate: () => Promise<UpdateInfo | null>;
  installUpdate: () => Promise<void>;
}

const AppContext = createContext<AppContextValue | null>(null);

function withEngine(
  previous: DesktopBootstrap,
  update: (engine: EngineSnapshot) => EngineSnapshot,
): DesktopBootstrap {
  return { ...previous, engine: update(previous.engine) };
}

export function AppProvider({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<AppStatus>("loading");
  const [bootstrap, setBootstrap] = useState<DesktopBootstrap | null>(null);
  const [error, setError] = useState<string | null>(null);

  const reload = useCallback(async () => {
    setStatus("loading");
    setError(null);
    try {
      const payload = await backend.bootstrap();
      setBootstrap(payload);
      setStatus("ready");
    } catch (cause) {
      setBootstrap(null);
      setError(errorMessage(cause));
      setStatus("error");
    }
  }, []);

  useEffect(() => {
    void reload();
  }, [reload]);

  // Settings can change from any shell surface; keep the tree synchronized.
  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | undefined;

    backend
      .onSettingsChanged((next) => {
        setBootstrap((previous) =>
          previous ? { ...previous, settings: next } : previous,
        );
      })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch((cause: unknown) => {
        console.warn("Could not subscribe to settings updates.", cause);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // Coalesced engine snapshots: discovery, incoming requests, transfers,
  // progress, and history all arrive through this single stream.
  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | undefined;

    backend
      .onEngineChanged((snapshot) => {
        setBootstrap((previous) =>
          previous ? { ...previous, engine: snapshot } : previous,
        );
      })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch((cause: unknown) => {
        console.warn("Could not subscribe to engine updates.", cause);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const updateSettings = useCallback(async (patch: SettingsPatch): Promise<AppSettings> => {
    const saved = await backend.updateSettings(patch);
    setBootstrap((previous) =>
      previous ? { ...previous, settings: saved } : previous,
    );
    return saved;
  }, []);

  const setLaunchAtStartup = useCallback(async (enabled: boolean): Promise<boolean> => {
    const actual = await backend.setLaunchAtStartup(enabled);
    setBootstrap((previous) =>
      previous
        ? { ...previous, runtime: { ...previous.runtime, launchAtStartup: actual } }
        : previous,
    );
    return actual;
  }, []);

  const inspectPaths = useCallback(async (paths: string[]): Promise<SelectedItem[]> => {
    if (paths.length === 0) return [];
    return backend.inspectPaths(paths);
  }, []);

  const sendFiles = useCallback(
    async (deviceId: string, paths: string[]): Promise<TransferView> => {
      const transfer = await backend.sendFiles(deviceId, paths);
      setBootstrap((previous) =>
        previous
          ? withEngine(previous, (engine) => {
              // The snapshot event may already contain a newer state for this
              // transfer; never overwrite it with the initial command result.
              const exists = engine.transfers.some((item) => item.id === transfer.id);
              return exists
                ? engine
                : { ...engine, transfers: [transfer, ...engine.transfers] };
            })
          : previous,
      );
      return transfer;
    },
    [],
  );

  const respondToRequest = useCallback(
    async (requestId: string, accept: boolean): Promise<void> => {
      await backend.respondToRequest(requestId, accept);
    },
    [],
  );

  const cancelTransfer = useCallback(async (transferId: string): Promise<void> => {
    await backend.cancelTransfer(transferId);
  }, []);

  const pauseTransfer = useCallback(async (transferId: string): Promise<void> => {
    await backend.pauseTransfer(transferId);
  }, []);

  const resumeTransfer = useCallback(async (transferId: string): Promise<void> => {
    await backend.resumeTransfer(transferId);
  }, []);

  const retryTransfer = useCallback(async (transferId: string): Promise<TransferView> => {
    const transfer = await backend.retryTransfer(transferId);
    setBootstrap((previous) =>
      previous
        ? withEngine(previous, (engine) => {
            const exists = engine.transfers.some((item) => item.id === transfer.id);
            return exists
              ? engine
              : { ...engine, transfers: [transfer, ...engine.transfers] };
          })
        : previous,
    );
    return transfer;
  }, []);

  const discardPartial = useCallback(async (transferId: string): Promise<void> => {
    await backend.discardPartial(transferId);
  }, []);

  const createPairingInvite = useCallback(async (): Promise<PairingInviteView> => {
    const invite = await backend.createPairingInvite();
    setBootstrap((previous) =>
      previous
        ? withEngine(previous, (engine) => ({ ...engine, pairingInvite: invite }))
        : previous,
    );
    return invite;
  }, []);

  const cancelPairingInvite = useCallback(async (): Promise<void> => {
    await backend.cancelPairingInvite();
    setBootstrap((previous) =>
      previous
        ? withEngine(previous, (engine) => ({ ...engine, pairingInvite: null }))
        : previous,
    );
  }, []);

  const pairWithDevice = useCallback(
    async (deviceId: string, code: string): Promise<TrustedDevice> =>
      backend.pairWithDevice(deviceId, code),
    [],
  );

  const removeTrustedDevice = useCallback(async (deviceId: string): Promise<void> => {
    await backend.removeTrustedDevice(deviceId);
  }, []);

  const createInternetInvite = useCallback(
    async (paths: string[]): Promise<InternetInviteView> => {
      const invite = await backend.createInternetInvite(paths);
      setBootstrap((previous) =>
        previous
          ? withEngine(previous, (engine) => ({
              ...engine,
              internet: { ...engine.internet, outgoing: invite },
            }))
          : previous,
      );
      return invite;
    },
    [],
  );

  const createInternetResumeInvite = useCallback(
    async (transferId: string): Promise<InternetInviteView> => {
      const invite = await backend.createInternetResumeInvite(transferId);
      setBootstrap((previous) =>
        previous
          ? withEngine(previous, (engine) => ({
              ...engine,
              internet: { ...engine.internet, outgoing: invite },
            }))
          : previous,
      );
      return invite;
    },
    [],
  );

  const acceptInternetInvite = useCallback(
    async (code: string): Promise<InternetInviteView> => {
      const response = await backend.acceptInternetInvite(code);
      setBootstrap((previous) =>
        previous
          ? withEngine(previous, (engine) => ({
              ...engine,
              internet: { ...engine.internet, joining: response },
            }))
          : previous,
      );
      return response;
    },
    [],
  );

  const completeInternetInvite = useCallback(
    async (responseCode: string): Promise<TransferView> => {
      const transfer = await backend.completeInternetInvite(responseCode);
      setBootstrap((previous) =>
        previous
          ? withEngine(previous, (engine) => {
              const nextInternet = { ...engine.internet, outgoing: null };
              const exists = engine.transfers.some((item) => item.id === transfer.id);
              return {
                ...engine,
                internet: nextInternet,
                transfers: exists
                  ? engine.transfers.map((item) =>
                      item.id === transfer.id && item.status === "failed" ? transfer : item,
                    )
                  : [transfer, ...engine.transfers],
              };
            })
          : previous,
      );
      return transfer;
    },
    [],
  );

  const cancelInternetInvite = useCallback(async (): Promise<void> => {
    await backend.cancelInternetInvite();
    setBootstrap((previous) =>
      previous
        ? withEngine(previous, (engine) => ({
            ...engine,
            internet: { outgoing: null, joining: null },
          }))
        : previous,
    );
  }, []);

  const checkForUpdate = useCallback(async (): Promise<UpdateInfo | null> => {
    return backend.checkForUpdate();
  }, []);

  const installUpdate = useCallback(async (): Promise<void> => {
    await backend.installUpdate();
  }, []);

  const value = useMemo<AppContextValue>(
    () => ({
      status,
      bootstrap,
      error,
      reload,
      updateSettings,
      setLaunchAtStartup,
      inspectPaths,
      sendFiles,
      respondToRequest,
      cancelTransfer,
      pauseTransfer,
      resumeTransfer,
      retryTransfer,
      discardPartial,
      createPairingInvite,
      cancelPairingInvite,
      pairWithDevice,
      removeTrustedDevice,
      createInternetInvite,
      createInternetResumeInvite,
      acceptInternetInvite,
      completeInternetInvite,
      cancelInternetInvite,
      checkForUpdate,
      installUpdate,
    }),
    [
      status,
      bootstrap,
      error,
      reload,
      updateSettings,
      setLaunchAtStartup,
      inspectPaths,
      sendFiles,
      respondToRequest,
      cancelTransfer,
      pauseTransfer,
      resumeTransfer,
      retryTransfer,
      discardPartial,
      createPairingInvite,
      cancelPairingInvite,
      pairWithDevice,
      removeTrustedDevice,
      createInternetInvite,
      createInternetResumeInvite,
      acceptInternetInvite,
      completeInternetInvite,
      cancelInternetInvite,
      checkForUpdate,
      installUpdate,
    ],
  );

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const context = useContext(AppContext);
  if (!context) {
    throw new Error("useApp must be used inside <AppProvider>.");
  }
  return context;
}
