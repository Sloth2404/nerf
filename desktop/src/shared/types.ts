/**
 * Types mirroring the Rust IPC contract in:
 * - core/nerf-core/src/configuration.rs and models.rs
 * - desktop/src-tauri/src/ipc.rs and selection.rs
 *
 * Keep these in sync with the serialized Rust structs; the backend rejects
 * unknown settings-patch fields rather than silently dropping them.
 */

export type Theme = "system" | "light" | "dark";
export type Accent = "blue" | "violet" | "rose" | "orange" | "graphite";

export interface AppearanceSettings {
  theme: Theme;
  accent: Accent;
  reduceMotion: boolean;
}

export interface NetworkSettings {
  discoveryEnabled: boolean;
  tcpFallback: boolean;
}

export interface UpdateSettings {
  feedUrl: string | null;
}

export interface AppSettings {
  schemaVersion: number;
  deviceName: string;
  downloadDir: string;
  appearance: AppearanceSettings;
  network: NetworkSettings;
  updates: UpdateSettings;
}

export interface UpdateInfo {
  currentVersion: string;
  version: string;
  notes: string | null;
  dateUnix: number | null;
  feedUrl: string;
}

export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

export interface IdentitySummary {
  deviceId: string;
  publicKey: string;
  fingerprint: string;
  createdAtUnixMs: number;
}

export interface AppInfo {
  name: string;
  version: string;
  stage: number;
  stageName: string;
  platform: string;
  arch: string;
}

/** Feature switches owned by the core; true only once a stage ships them. */
export interface CoreCapabilities {
  nearbyDiscovery: boolean;
  lanTransfer: boolean;
  internetP2p: boolean;
  qrPairing: boolean;
  transferResume: boolean;
}

// ---------------------------------------------------------------------------
// Engine view models
// ---------------------------------------------------------------------------

export type TransportMethod = "quic" | "tcp";
export type TransferDirection = "send" | "receive";
export type TransferItemKind = "file" | "folder";
export type TransferStatus =
  | "connecting"
  | "waitingForApproval"
  | "transferring"
  | "paused"
  | "verifying"
  | "completed"
  | "failed"
  | "rejected"
  | "canceled";

export type PauseOrigin = "local" | "remote";
export type TransferRoute = "lan" | "internet";
export type InternetInviteRole = "invite" | "response";

export interface InternetInviteView {
  id: string;
  role: InternetInviteRole;
  code: string;
  expiresAtUnixMs: number;
  candidates: string[];
  publicAddress: string | null;
}

export interface InternetSessionView {
  outgoing: InternetInviteView | null;
  joining: InternetInviteView | null;
}

export interface PeerRef {
  deviceId: string;
  name: string;
  platform: string;
}

export interface TransferItemSummary {
  name: string;
  kind: TransferItemKind;
  sizeBytes: number | null;
}

export interface NearbyDevice {
  deviceId: string;
  name: string;
  platform: string;
  methods: TransportMethod[];
  trusted: boolean;
}

export interface TrustedDevice {
  deviceId: string;
  name: string;
  platform: string;
  publicKey: string;
  trustedAtUnixMs: number;
}

export interface PairingInviteView {
  code: string;
  uri: string;
  expiresAtUnixMs: number;
}

export interface IncomingRequest {
  id: string;
  from: PeerRef;
  items: TransferItemSummary[];
  totalBytes: number;
  totalFiles: number;
  folderCount: number;
  createdAtUnixMs: number;
}

export interface TransferView {
  id: string;
  direction: TransferDirection;
  peer: PeerRef;
  status: TransferStatus;
  message: string | null;
  connectionMethod: TransportMethod | null;
  items: TransferItemSummary[];
  totalBytes: number;
  transferredBytes: number;
  totalFiles: number;
  completedFiles: number;
  speedBytesPerSec: number;
  createdAtUnixMs: number;
  finishedAtUnixMs: number | null;
  saveDir: string | null;
  pausedBy: PauseOrigin | null;
  canResume: boolean;
  route: TransferRoute;
}

export interface HistoryRecord {
  id: string;
  direction: TransferDirection;
  peer: PeerRef;
  items: TransferItemSummary[];
  totalBytes: number;
  totalFiles: number;
  status: TransferStatus;
  message: string | null;
  connectionMethod: TransportMethod | null;
  startedAtUnixMs: number;
  finishedAtUnixMs: number;
  saveDir: string | null;
  sourcePaths: string[];
  canResume: boolean;
  route: TransferRoute;
}

/** Complete live view of the engine. */
export interface EngineSnapshot {
  discoveryEnabled: boolean;
  listenPort: number;
  devices: NearbyDevice[];
  incomingRequests: IncomingRequest[];
  transfers: TransferView[];
  history: HistoryRecord[];
  trustedDevices: TrustedDevice[];
  pairingInvite: PairingInviteView | null;
  internet: InternetSessionView;
}

export interface DesktopRuntime {
  launchAtStartup: boolean;
  dataDir: string;
}

export interface DesktopBootstrap {
  app: AppInfo;
  identity: IdentitySummary;
  settings: AppSettings;
  capabilities: CoreCapabilities;
  engine: EngineSnapshot;
  runtime: DesktopRuntime;
}

export interface AppearancePatch {
  theme?: Theme;
  accent?: Accent;
  reduceMotion?: boolean;
}

export interface NetworkPatch {
  discoveryEnabled?: boolean;
  tcpFallback?: boolean;
}

export interface UpdatePatch {
  feedUrl?: string;
}

export interface SettingsPatch {
  deviceName?: string;
  downloadDir?: string;
  appearance?: AppearancePatch;
  network?: NetworkPatch;
  updates?: UpdatePatch;
}

export type SelectedItemKind = "file" | "folder";

export interface SelectedItem {
  path: string;
  name: string;
  kind: SelectedItemKind;
  sizeBytes: number | null;
  extension: string | null;
}

export type ScreenId =
  | "home"
  | "send"
  | "internet"
  | "receive"
  | "transfers"
  | "history"
  | "settings";

/** Optional intent carried when navigating, e.g. "Send to this device". */
export interface NavigationOptions {
  deviceId?: string;
  paths?: string[];
  transferId?: string;
}

export type Navigate = (screen: ScreenId, options?: NavigationOptions) => void;
