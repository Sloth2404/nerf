import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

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
  UpdateProgress,
} from "../shared/types";

/** Mirrors Rust's `IpcError` from desktop/src-tauri/src/ipc.rs. */
export class BackendError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "BackendError";
    this.code = code;
  }
}

function toBackendError(raw: unknown): BackendError {
  if (raw instanceof BackendError) return raw;

  if (typeof raw === "object" && raw !== null) {
    const candidate = raw as { code?: unknown; message?: unknown };
    if (typeof candidate.message === "string" && candidate.message.trim()) {
      return new BackendError(
        typeof candidate.code === "string" ? candidate.code : "unknown",
        candidate.message,
      );
    }
  }

  if (typeof raw === "string" && raw.trim()) {
    return new BackendError("unknown", raw);
  }

  return new BackendError("unknown", "Nerf couldn't complete that request. Please try again.");
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (raw) {
    throw toBackendError(raw);
  }
}

/**
 * The single frontend boundary to the Rust backend. Components never call
 * Tauri's `invoke` directly, which keeps the IPC contract easy to audit.
 */
export const backend = {
  bootstrap(): Promise<DesktopBootstrap> {
    return call<DesktopBootstrap>("bootstrap");
  },

  updateSettings(patch: SettingsPatch): Promise<AppSettings> {
    return call<AppSettings>("update_settings", { patch });
  },

  setLaunchAtStartup(enabled: boolean): Promise<boolean> {
    return call<boolean>("set_launch_at_startup", { enabled });
  },

  openDownloadFolder(): Promise<void> {
    return call<void>("open_download_folder");
  },

  openDataFolder(): Promise<void> {
    return call<void>("open_data_folder");
  },

  inspectPaths(paths: string[]): Promise<SelectedItem[]> {
    return call<SelectedItem[]>("inspect_paths", { paths });
  },

  onSettingsChanged(handler: (settings: AppSettings) => void): Promise<UnlistenFn> {
    return listen<AppSettings>("nerf:settings-changed", (event) => handler(event.payload));
  },

  onEngineChanged(handler: (snapshot: EngineSnapshot) => void): Promise<UnlistenFn> {
    return listen<EngineSnapshot>("nerf:engine-changed", (event) => handler(event.payload));
  },

  sendFiles(deviceId: string, paths: string[]): Promise<TransferView> {
    return call<TransferView>("send_files", { deviceId, paths });
  },

  respondToRequest(requestId: string, accept: boolean): Promise<void> {
    return call<void>("respond_to_request", { requestId, accept });
  },

  cancelTransfer(transferId: string): Promise<void> {
    return call<void>("cancel_transfer", { transferId });
  },

  pauseTransfer(transferId: string): Promise<void> {
    return call<void>("pause_transfer", { transferId });
  },

  resumeTransfer(transferId: string): Promise<void> {
    return call<void>("resume_transfer", { transferId });
  },

  retryTransfer(transferId: string): Promise<TransferView> {
    return call<TransferView>("retry_transfer", { transferId });
  },

  discardPartial(transferId: string): Promise<void> {
    return call<void>("discard_partial", { transferId });
  },

  createPairingInvite(): Promise<PairingInviteView> {
    return call<PairingInviteView>("create_pairing_invite");
  },

  cancelPairingInvite(): Promise<void> {
    return call<void>("cancel_pairing_invite");
  },

  pairWithDevice(deviceId: string, code: string): Promise<TrustedDevice> {
    return call<TrustedDevice>("pair_with_device", { deviceId, code });
  },

  removeTrustedDevice(deviceId: string): Promise<void> {
    return call<void>("remove_trusted_device", { deviceId });
  },

  createInternetInvite(paths: string[]): Promise<InternetInviteView> {
    return call<InternetInviteView>("create_internet_invite", { paths });
  },

  createInternetResumeInvite(transferId: string): Promise<InternetInviteView> {
    return call<InternetInviteView>("create_internet_resume_invite", { transferId });
  },

  acceptInternetInvite(code: string): Promise<InternetInviteView> {
    return call<InternetInviteView>("accept_internet_invite", { code });
  },

  completeInternetInvite(responseCode: string): Promise<TransferView> {
    return call<TransferView>("complete_internet_invite", { responseCode });
  },

  cancelInternetInvite(): Promise<void> {
    return call<void>("cancel_internet_invite");
  },

  openHistoryLocation(recordId: string): Promise<void> {
    return call<void>("open_history_location", { recordId });
  },

  checkForUpdate(): Promise<UpdateInfo | null> {
    return call<UpdateInfo | null>("check_for_update");
  },

  installUpdate(): Promise<void> {
    return call<void>("install_update");
  },

  onUpdateProgress(handler: (progress: UpdateProgress) => void): Promise<UnlistenFn> {
    return listen<UpdateProgress>("nerf:update-progress", (event) => handler(event.payload));
  },
};
