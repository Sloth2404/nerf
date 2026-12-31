# Android / JNI Readiness (Stage 5 assessment — implemented)

> **Update (1.0.0):** The bridge described here exists in `android/nerf-android` (JNI crate) and `android/app` (Kotlin + Compose app with a Keystore-backed `SecretStore`, Devices / Internet / Pairing tabs, and a foreground service). Earlier validation (0.6.0) built, installed, and tested it on an Android 15 x86_64 emulator, including a real Android→Windows internet-P2P transfer; see [stage-6-validation.md](stage-6-validation.md) and [release-1.0.0.md](release-1.0.0.md). This page is retained as the design/assessment record; remaining Android gaps are listed in the release notes.

Nerf's networking and state live in `core/nerf-core`. The Windows desktop shell talks to it only through `NerfCore` and two data streams: engine snapshots (`watch::Receiver<EngineSnapshot>`) and command results. This document records what is ready for an Android/JNI shell, what is missing, and the intended bridge shape.

## What is already platform-neutral

| Area | Status | Notes |
| --- | --- | --- |
| Protocol, framing, chunk verification | Ready | `protocol.rs`, `wire.rs`, `transfer.rs` have no OS-specific code. |
| Engine state and history | Ready | `network/` uses Tokio, serde, JSON files under a supplied `app_data_dir`; paths come from the shell via `CoreOptions`. |
| Identity cryptography | Ready | `device_identity.rs` is pure Rust (Ed25519 via `ed25519-dalek`); only persistence goes through `SecretStore`. |
| Secret storage | Injectable | `NerfCore::initialize_with_store(options, Arc<dyn SecretStore>)` accepts any store. Windows DPAPI is only compiled for `cfg(windows)` in `secure_store.rs`. |
| TLS / QUIC / TCP | Portable | `quinn`, `rustls` (ring), `tokio-rustls` are cross-platform. `tls.rs` derives certificates in memory from the identity. |
| mDNS discovery | Portable with caveats | `mdns-sd` is pure Rust/UDP multicast. Android needs a `WifiManager.MulticastLock` and may throttle multicast in Doze; see gaps. |
| STUN + internet P2P | Ready | `network/internet.rs` uses Tokio UDP sockets and the same identity/protocol; candidate local-IP enumeration uses `if-addrs` (`cfg`-free). |
| Concurrency / pause / resume | Ready | `CancelFlag`/`PauseFlag` use `tokio::sync::watch`; no UI dependency. |

## Windows-only or shell-specific code

| Item | Location | Android replacement |
| --- | --- | --- |
| DPAPI secret store | `secure_store.rs` (`#[cfg(windows)]`) | `SecretStore` backed by Android Keystore (AES-GCM wrapped key or StrongBox) storing the identity payload; `load/store/delete(label, bytes)` semantics are identical. |
| Platform secret store factory | `secure_store::platform_secret_store` | Android factory returning the Keystore store. The non-Windows stub currently returns an error, so `NerfCore::initialize` fails closed until a store is injected. |
| Tauri commands | `desktop/src-tauri/src/commands.rs` | JNI methods that call the same `NerfCore` methods; Tauri crates are only in the desktop package, not in `nerf-core`. |
| Native file dialog / opener | `selection.rs`, Tauri plugins | Android Storage Access Framework (ACTION_OPEN_DOCUMENT / OPEN_DOCUMENT_TREE) or MediaStore; pass real readable paths or content URIs resolved to file descriptors. |
| Path assumptions | `transfer.rs` builds paths from a download directory | Android app-specific external files dir (`getExternalFilesDir`) is directly usable; shared Downloads/MediaStore needs a SAF writer stage after verification because `fs::rename`/`fsync` on content URIs is not path-based. |
| Windows firewall/autostart integration | desktop only | Not applicable; Android uses foreground service + notification permission instead. |

## JNI bridge shape (implemented in `android/nerf-android`)

Keep the bridge thin; mirror the Tauri adapter:

1. **Process/threading:** one `NerfCore` per process, owned by a Rust static or a service object on the Kotlin side. Kotlin creates a Tokio multi-thread runtime (or a dedicated native thread) once; all JNI calls dispatch onto it.
2. **Secrets:** Kotlin constructs a `KeystoreSecretStore` (or passes encrypted blobs to Rust) implementing `SecretStore`. The device identity JSON never touches plain SharedPreferences.
3. **Bootstrap:** `nativeBootstrap() -> String` returns the serialized `BootstrapPayload` (same fields as `bootstrap` command) after `NerfCore::initialize_with_store` with `CoreOptions { app_data_dir, default_download_dir, default_device_name }`.
4. **Commands:** one JNI function per core action (or a single `nativeInvoke(method, argsJson)` dispatcher): `sendFiles`, `respondToRequest`, `cancelTransfer`, `pauseTransfer`, `resumeTransfer`, `retryTransfer`, `discardPartial`, `createPairingInvite`, `cancelPairingInvite`, `pairWithDevice`, `removeTrustedDevice`, `createInternetInvite`, `createInternetResumeInvite`, `acceptInternetInvite`, `completeInternetInvite`, `cancelInternetInvite`, `updateSettings`, plus folder selection handled in Kotlin. JSON-on-the-boundary keeps the JNI surface small and versionable; errors map to `{code, message}` like `IpcError`.
5. **Events:** Rust subscribes to `core.subscribe_engine()` and forwards latest snapshots to Kotlin via a JNI callback (or a bounded channel polled by Kotlin). Coalesce to the latest snapshot; update frequency is already throttled (~10 Hz progress; immediate state changes).
6. **Lifecycle:** Kotlin runs a foreground service while any transfer or pending invite exists; calls `core.shutdown()` on service teardown. Android may freeze background sockets — the foreground service and a persistent notification are required for active transfers and for any waiting approval/invitation.
7. **Permissions/manifest:** `INTERNET`, `ACCESS_NETWORK_STATE`, `ACCESS_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE`; multicast lock held while discovery is enabled; notification permission for the foreground service; cleartext not required (all traffic is QUIC/TLS). File access via SAF/MediaStore as above.

## Known gaps before an Android release

- No JNI crate, Gradle module, Kotlin UI, or `SecretStore` Android implementation exists yet; no Android target has been compiled or tested.
- mDNS on Android needs multicast-lock lifecycle handling and validation across Wi-Fi vendors/Doze modes; hotspot/AP isolation and mobile-carrier NAT behavior need real-device testing.
- File writes currently assume filesystem paths (temp file + `fsync` + rename). A SAF/MediaStore writer that preserves the all-files-verify-before-publish guarantee is required before saving into shared storage.
- QR pairing scanning is still not implemented in any shell. The pairing payload (`nerf://pair?...`) and QR rendering are already stable; a camera scanner can call `pair_with_device` or parse the invite.
- The internet invitation/response flow is copy/paste text; Android could share via the system share sheet, but no deep links or QR internet invites exist yet.
- Android background execution limits can kill long transfers; resumable sessions exist in the core, but service/WorkManager integration must be designed and tested.

## Verification on this machine

`nerf-core` is built and tested on Windows only (`cargo test -p nerf-core`: 49 unit + 3 integration tests). No Android NDK, emulator, or Android Rust target is installed here, so cross-compilation was not attempted. The `#[cfg(windows)]` boundaries above were checked by inspection of `secure_store.rs`, `network/`, and `Cargo.toml`.
