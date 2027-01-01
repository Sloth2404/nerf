<p align="center"><img src="docs/logo-256.png" width="128" height="128" alt="Nerf app icon" /></p>

# Nerf

**Files travel directly — no cloud in the middle.**

Nerf is a finished direct file-transfer app for Windows and Android built around one rule: files move straight from one device to another. It combines an AirDrop-simple interface with a shared Rust networking core for encrypted LAN transfers and direct internet peer-to-peer transfers. No cloud storage, no file relays, no telemetry.

> **Current release: Nerf 1.0.0 (Windows + Android).** Nerf transfers files and folders directly — on the local network over QUIC (with an authenticated TCP fallback) **or across the internet** using STUN + UDP hole punching and manually exchanged, signed connection codes. Every chunk and every file is verified with SHA-256; transfers can pause and resume on either device and resume interrupted transfers from the last verified chunk even after both apps restart; pairing codes and trusted devices skip the approval prompt. There is still **no server, account, relay, or cloud content path for user files**: internet connection codes carry only identity and network addresses, exchanged through any channel you already trust. Nerf 1.0.0 packages the complete feature set as a **Windows 64-bit NSIS + MSI installer** with **signed auto-updates** (configurable static feed, minisign-verified installers) and a **native Android app** (Kotlin + Jetpack Compose over a Rust JNI bridge sharing `nerf-core`, device identity sealed in Android Keystore, Devices / Internet / Pairing tabs, foreground-service keep-alive, release-signed APK). Wire protocol **v2** is unchanged — use the same 1.0.0 build on both sides. Remaining owner-dependent items are Authenticode signing, hosting the update feed with a production key, and physical-device/network validation (see [release notes](docs/release-1.0.0.md)).

![Nerf home with a trusted nearby device](docs/screenshots/light-home.png)

| Light | Dark |
| --- | --- |
| ![Send files to a trusted recipient](docs/screenshots/light-send-staged.png) | ![Send files, dark](docs/screenshots/dark-send.png) |
| ![Pairing code and QR in Settings](docs/screenshots/light-settings-pairing.png) | ![Trusted devices](docs/screenshots/light-settings-trusted.png) |
| ![Internet transfer with a signed invitation code](docs/screenshots/light-internet-invite.png) | ![Internet transfer, dark](docs/screenshots/dark-internet.png) |
| ![Transfer paused on request](docs/screenshots/light-transfers-paused.png) | ![Transfers](docs/screenshots/light-transfers.png) |
| ![Transfer history](docs/screenshots/light-history.png) | ![Settings, dark](docs/screenshots/dark-settings-top.png) |

All screenshots are real captures of the final Nerf 1.0.0 build running with a second Nerf peer; none are mockups.

### Android — the same design on a phone

| | |
| --- | --- |
| ![Android home](docs/screenshots/android-home.png) | ![Android home — this device and recent transfers](docs/screenshots/android-home-recent.png) |
| ![Android send — Quick share](docs/screenshots/android-send.png) | ![Android send with pasted text, photo, folder and app staged](docs/screenshots/android-send-staged.png) |
| ![Android internet transfer](docs/screenshots/android-internet.png) | ![Android receive](docs/screenshots/android-receive.png) |
| ![Android transfers with a completed internet transfer](docs/screenshots/android-transfers.png) | ![Android history](docs/screenshots/android-history.png) |
| ![Android settings](docs/screenshots/android-settings.png) | ![Pairing code in Settings](docs/screenshots/android-settings-pairing.png) |
| ![Android updates — 1.0.1 available from a local feed](docs/screenshots/android-updates.png) | ![Android dark theme](docs/screenshots/android-dark-home.png) |

The Android shell mirrors the Windows layout and design system: slide-out sidebar-style navigation, the same title bar mark and version pill, hero, cards, pills, buttons, code panels, type scale, light/dark themes and five accent colours. The Home hero and the Nearby devices / Receive empty states animate their orbital art — a rotating scanner ring and dashed orbit, orbiting particles, beacon ripples and a breathing logo halo — and stay still when **Reduce motion** is enabled in Settings. See [docs/android-ui.md](docs/android-ui.md).

---

## What Nerf delivers

### Signed auto-updates (Stage 6)

- **Feed:** Nerf checks a static `latest.json` hosted wherever you choose (HTTPS; loopback HTTP allowed for local testing). Configure it once under **Settings → Updates**. No Nerf update server exists or is contacted.
- **Verification & install:** the feed lists the release version, notes, installer URL, and the Tauri minisign signature. The Windows app downloads the NSIS installer, verifies it against the 1.0.0 updater public key embedded at build time, then runs the passive installer and restarts in the new version. Tampered or unsigned installers are refused; downgrades are refused. The 1.0.0 keypair is in `artifacts/updater/nerf-release-1.0.key(.pub)` (ignored by git; its password is kept beside it in `nerf-release-1.0.password.txt` for local builds) — treat it as the release-candidate key and move it to secure storage before publishing.
- **Honest defaults:** no feed URL is baked in. A fresh install must be pointed at your feed (or pre-seeded via `"updates": { "feedUrl": "https://…" }` in `config.json`). Checks are manual; there is no background polling. See [docs/update-feed.md](docs/update-feed.md).

### Android app + JNI bridge (Stage 6, finished in 1.0.0)

- **Shared core:** the Android app uses the same `nerf-core` (protocol v2, mDNS/QUIC/TCP, internet P2P, pairing/trust, resume) through the JNI crate (`android/nerf-android`). No networking logic is duplicated in Kotlin.
- **Keystore secret store:** the Ed25519 device identity is wrapped by an Android Keystore AES-256-GCM key and only stored encrypted; Rust receives `SecretStore` callbacks over JNI.
- **Windows-matched UI:** the Android shell now follows the Windows design — the sidebar becomes a slide-out navigation drawer (Home, Send, Internet, Receive, Transfers, History, Settings + device footer), with the same title bar mark/version pill, hero with its animated orbital illustration (which honours Reduce motion), cards, pills, capsule buttons, code panels and type scale. Light/dark themes and all five accent colours from Settings work live through the shared core settings. Send has a **Quick share** row — **Media** (system photo picker for photos/videos), **Text** (editor or paste clipboard, sent as a `.txt`), **App** (installed-app picker, copied as its base APK), **Folder** (system folder picker, copied recursively with empty folders preserved) and **Paste** (one-tap send of copied clipboard text) — plus generic **Add files** staging that preserves original file names. Internet handles outgoing/joining invitations and resume, Receive handles live requests and saved files, Transfers has All/Active/Finished filters with pause/resume/cancel/retry/discard/resume-via-invitation, History supports Send again, Settings covers Appearance, Network, Updates, Pairing, Trusted devices, Device and About, and the built-in Android updater checks the same static `latest.json` feed as Windows, verifies the APK's SHA-256/signature, and opens Android's installer. See [docs/android-ui.md](docs/android-ui.md).
- **Foreground service:** a persistent low-importance notification keeps the process and core listener alive while Nerf is open/switched away briefly.
- **Release APK:** `artifacts/nerf-android-1.0.0-release.apk` — signed with the project release keystore (`android/keystore/nerf-release.jks`, local credential; rotate for Play). x86_64 + arm64-v8a native libraries.
- **Verified:** launched on Android 15 API 35 emulator across all seven screens, drawer, light/dark themes, accent switching, pairing-code creation and foreground service; instrumented JNI/Keystore tests pass, and a 2 MiB file was sent from the Android core to the Windows release peer. The redesigned UI was also exercised end-to-end: a file picked through the Android document picker was sent over a real STUN/internet-P2P invitation/response exchange (accepted by the Windows host-bridge peer) and arrived as `hello-nerf.txt` with a matching SHA-256, then appeared in Transfers and History. Quick share was exercised on the emulator: a photo from the system photo picker, pasted clipboard text (and the text editor + copy/paste round-trip), an installed app extracted to a real APK (`Files-15.apk`, 6.45 MB), and a picked folder copied recursively with nested files (`NerfShareFolder/readme.txt`, `notes/plan.txt`), all staged together for sending. The orbital illustrations animate on the Home hero and Nearby devices / Receive empty states and become fully static with **Reduce motion** enabled (verified on the debug and release builds on the emulator). See [docs/android-ui.md](docs/android-ui.md).
- **In-app updater:** Android **Settings → Updates** accepts the same static `latest.json` feed URL as Windows (HTTPS; loopback HTTP allowed for tests), checks the `android` entry, downloads the APK with progress, verifies size + SHA-256 + package id + version name + signing certificate against the installed app, and hands it to Android's installer (asking once for “Install unknown apps” permission). No default feed is hosted and no background polling is performed. See [docs/update-feed.md](docs/update-feed.md).
- **Limits:** background receiving is best-effort via the foreground service (no boot receiver/WorkManager); received files are written to app-specific external storage (no SAF shared-Downloads writer); only the x86_64 emulator was executed (arm64 built but not run on hardware); physical-phone LAN mDNS and Play Store signing remain future work. See [docs/stage-6-validation.md](docs/stage-6-validation.md) and [docs/release-1.0.0.md](docs/release-1.0.0.md).

### Direct internet P2P (Stage 4)

- **No-server signalling with copy-and-paste codes:** the inviting PC stages files, creates a signed one-time `NERF4-INVITE-1` code, and the receiving PC returns a signed `NERF4-RESPONSE-1` code. Exchange them through any channel you trust. Codes contain only device identity, candidate addresses, and timestamps — never file names or contents — and expire after 10 minutes. Tampered, expired, wrong-kind, or wrong-session codes are rejected with a clear message.
- **STUN + UDP hole punching:** each side binds a dedicated ephemeral UDP socket, discovers its reflexive address through STUN (default public servers; override with `NERF_STUN_SERVERS=host:port,...` for self-hosted STUN or local tests), sends punch probes to every candidate (reflexive first, then local LAN addresses for the same port), and the inviting side races pinned TLS 1.3 / QUIC connections to those candidates. First direct path wins.
- **Direct QUIC transfer:** once connected, the normal Nerf protocol runs end to end — approval for unknown devices, automatic accept for paired/trusted devices, per-chunk SHA-256, pause/resume, verified-chunk resume, all-files-verify-before-rename, history. Transfers and History show an **Internet** route badge.
- **Network-change handling:** if the path breaks, the transfer fails with verified partial data kept. **Resume via invitation** creates a fresh invite/response exchange for the same request ID and manifest; only missing chunks are sent when the receiver still holds its session.
- **No relay fallback:** if direct UDP is blocked (strict/symmetric NAT, CGNAT, firewall), Nerf reports that a direct internet connection couldn't be established. It never falls back to a server, TURN, or cloud storage.
- **Honest limits:** signalling is manual copy/paste (there is no rendezvous server or internet listening port); a fresh invitation is needed to resume after an interruption; IPv4 UDP candidates only; public-STUN and cross-NAT physical-device validation is listed as pending in [Stage 4 validation](docs/stage-4-validation.md).

### Direct LAN transfer (from Stage 2, protocol v2)

- **mDNS discovery** (`mdns-sd`) advertises `_nerf._udp.local.` with a compact TXT record (protocol version, device ID, Ed25519 public key, display name, platform, supported transports, TCP port). No file names or contents are advertised.
- **QUIC primary transport** (`quinn` + `rustls`, ALPN `nerf/2`) on UDP port **47474**, with **direct TCP fallback** (`tokio-rustls`) on the same port if UDP/QUIC cannot connect. Ports 47474–47537 are tried at startup.
- **Pinned TLS 1.3 identity + mutual authentication:** each device's certificate is bound to its long-lived Ed25519 key; both peers sign a transcript containing both nonces and both device IDs. There is no "accept any certificate" mode.
- **Approval for unknown devices:** incoming requests from devices you have not paired appear on Receive with sender, items, counts, sizes, and destination. Nothing is saved until **Accept & save**. Requests expire after 180 seconds.
- **Streaming files and folders:** manifests include nested files, nested folders, and empty folders, with checks against traversal, absolute paths, Windows reserved names, case-insensitive duplicates, symlinks, and oversized manifests. Existing files are never overwritten; collisions become `Name (1)`, `Name (2)`, ….
- **Verified receive workspace:** data is written to hidden `.nerf-<uuid>.part` files. Every chunk is verified on arrival; every file is re-hashed and `fsync`ed; files are renamed to their final names only after **every** file in the transfer verifies, and only then is the transfer marked Completed.
- **Local history:** finished transfers are kept in `history.json` (last 200) with **Open folder** for received items and **Send again** for sent items.

### Pause and resume (Stage 3)

- **Pause from either device** while a transfer is moving data. The sender pauses between complete frames (never mid-frame); the receiver announces a local pause before waiting. The other side shows **Paused** and who paused it. Only the device that paused can resume; the other side is told when it resumes.
- **Paused transfers stay open** over QUIC (1-hour idle timeout with keepalives) instead of tearing down, and no bytes move while paused.
- **Cancel works while paused**, from either side, and cleans up partial files.

### Resume after interruption (Stage 3)

- Every chunk frame now carries `[entry index][offset][length][SHA-256][data]`, so each chunk is independently verified and recorded.
- The receiver journals per-file verified offsets and paths in `receive_sessions.json`; the sender persists its manifest and destination in `sender_resumes.json`.
- If the connection drops (Wi-Fi blip, sleep, app restart), **Retry** reconnects with the **same request ID**. The receiver auto-accepts only when the stored session belongs to the same sender device and the manifest matches exactly, and returns the verified offset of every file. The sender re-reads only the remaining bytes; `FileEnd` is confirmed with a whole-file hash for resumed files. The result is byte-identical to an uninterrupted transfer.
- Failed receives hold their partial `.nerf-*.part` files until the sender resumes or you choose **Discard partial files**. Failed sends keep a **Retry transfer** action in Transfers and History.

### Pairing and trusted devices (Stage 3)

- **One-time pairing code:** 8 characters from an unambiguous 32-symbol alphabet (`ABCDEFGHJKLMNPQRSTUVWXYZ23456789`), shown as `XXXX-XXXX`. Codes expire after **5 minutes** and lock out after **5 wrong attempts**.
- **Real QR code:** Settings → Pairing renders the `nerf://pair?v=2&…` invite locally as an SVG QR code. It carries the same one-time invite for a future Nerf app that can scan it; Nerf for Windows does not have a camera-scanner UI yet.
- **Manual code pairing** is the Windows-to-Windows path: one PC creates a code, the other chooses the nearby PC in **Settings → Pairing** and enters the code. Pairing happens over the authenticated, encrypted LAN channel. Both sides store the other's device ID, name, platform, public key, and pairing time in `trusted_devices.json`.
- **Trusted devices skip the prompt:** transfers from a paired device are accepted automatically into the download folder. The device is marked **Trusted** on Home and Send, and **Trusted devices** in Settings lists every paired PC with a **Remove** action; removing trust restores manual approval.
- Wrong, expired, or over-attempted codes are rejected with a clear message and never create trust.

### Concurrency

- Transfers run as independent tasks; multiple sends/receives can be in flight at once and each request is approved, declined, paused, or canceled on its own. The automated suite runs three concurrent transfers with mixed decisions.

### Still deliberately out of scope

- **Automated rendezvous/signalling server, link/QR internet invites, and ICE-style multi-transport NAT traversal** — not implemented; Stage 4 uses manual signed code exchange plus STUN/UDP hole punching over QUIC. No TURN or content relay will be added.
- **Camera QR scanning on Windows and Android** — the pairing QR payload and core are ready for a scanner, but neither app has a camera-scanner UI yet; codes are entered manually.
- **Authenticode code signing** — installers and the standalone exe are built and (for the updater) minisign-signed, but no Windows Authenticode certificate is available in this environment, so SmartScreen may warn on first install. Configure a certificate before public distribution.
- **Android remaining limits** — the in-app updater requires a user-configured feed URL and Android's standard confirmation + “Install unknown apps” permission (Google Play-distributed builds should use Play's update flow); no boot receiver for background receiving after a reboot; received files go to the app-specific `Downloads/Nerf` folder rather than shared Downloads through SAF; and the arm64 native library has been built but only the x86_64 emulator has been executed, so physical-phone testing is still pending. No iOS app.

---

## Strict no-cloud policy

- File contents travel **only** over a direct authenticated connection between the two devices.
- Cloud storage, server-side file caching, and uploads are not part of the product or architecture.
- TURN-style relays and third-party file relays are **not** used for file bytes.
- Stage 3 LAN use requires no server, account, or internet access. Pairing codes are never sent to a server; they are verified directly between the two PCs.
- Stage 4 internet invitations/responses are **manual metadata only** (identity, candidate addresses, timestamps) exchanged by the user; STUN servers only see UDP requests and reply with an observed address. Neither ever sees file names or contents.
- If a hosted signalling service is ever added, it may carry **only** connection metadata, public identities, and session negotiation data.
- If direct connectivity cannot be established, Nerf clearly says so. It never silently falls back to cloud storage or a relay.

See [ARCHITECTURE.md](ARCHITECTURE.md) and [docs/networking-requirements.md](docs/networking-requirements.md) for details.

---

## Technology

| Layer | Choice | Version |
| --- | --- | --- |
| Core language | Rust (MSVC toolchain) | 1.101 stable |
| Async runtime | Tokio | 1.55 |
| QUIC / TLS | Quinn, rustls (ring), tokio-rustls, rcgen, x509-parser | 0.11.12 / 0.23.49 / 0.26.6 / 0.14.12 / 0.18.1 |
| Discovery | mdns-sd, if-addrs | 0.23.1 / 0.16.0 |
| Identity / integrity | ed25519-dalek, SHA-256, DPAPI (`windows-sys`), uuid | 2.2 / 0.10 / 0.61 / 1.30 |
| Desktop shell | Tauri 2 (stable line, not 3 alpha) | 2.13.1 |
| Frontend | React + TypeScript, QR rendering (`uqr`) | 19.3 / 7.1 / 0.1 |
| Styling / motion | Tailwind CSS v4, Framer Motion | 4.3 / 15.0 |
| Build | Vite | 8.4 |

Native Windows typography is used (`Segoe UI Variable` / system fallback); no web fonts are bundled.

---

## Repository layout

```text
nerf/
├─ core/
│  └─ nerf-core/
│     ├─ src/
│     │  ├─ configuration.rs     # Settings (schema 2), network prefs, atomic persistence
│     │  ├─ device_identity.rs   # Ed25519 identity, fingerprint, signing
│     │  ├─ secure_store.rs      # SecretStore trait + Windows DPAPI
│     │  ├─ protocol.rs          # Protocol v2 frames, control messages, chunk/pairing helpers
│     │  ├─ tls.rs               # Identity-derived cert, pinned rustls verifier, QUIC/TCP configs
│     │  ├─ handshake.rs         # Mutual nonce-signature authentication (nerf-auth-v2)
│     │  ├─ wire.rs              # Typed frame I/O over QUIC streams / TLS-over-TCP
│     │  ├─ discovery.rs         # mDNS advertiser/browser, peer validation
│     │  ├─ transfer.rs          # Manifest build/validate, resumable receive workspace
│     │  ├─ network/             # Engine state, accept loops, sender, receiver, pairing, trusted, progress, history
│     │  │  └─ internet.rs       # Stage 4: STUN client, signed connection codes, UDP punching, P2P dial/listen
│     │  ├─ engine.rs            # NerfCore facade shared by desktop and future Android
│     │  └─ models.rs            # Capabilities, engine snapshot, transfer/history/pairing/internet views
│     ├─ examples/lan_peer.rs    # Dev-only headless peer for local multi-process/E2E tests
│     ├─ tests/lan_transfer.rs   # Real mDNS + QUIC integration test between two cores
│     └─ tests/internet_p2p.rs   # Stage 4 direct-P2P flow between two cores with a mock STUN responder
├─ desktop/
│  ├─ src/                       # React + TypeScript UI (no networking logic)
│  │  ├─ components/ · pages/ · hooks/ · services/ · animations/ · shared/ · styles/
│  └─ src-tauri/                 # Thin Tauri 2 adapter (IPC, events, native plugins, updater commands)
├─ android/
│  ├─ nerf-android/              # Rust JNI bridge crate (cdylib) over nerf-core
│  └─ app/                       # Kotlin + Jetpack Compose app, Keystore SecretStore, prebuilt jniLibs
├─ docs/
│  ├─ adr/0001-transport-and-discovery-direction.md
│  ├─ networking-requirements.md
│  ├─ stage-1-validation.md      # Historical foundation record
│  ├─ stage-2-validation.md
│  ├─ stage-3-validation.md
│  ├─ stage-4-validation.md
│  ├─ stage-5-validation.md
│  ├─ stage-6-validation.md
│  ├─ update-feed.md
│  ├─ android-jni-readiness.md
│  ├─ two-machine-testing.md
│  └─ screenshots/
├─ Cargo.toml · Cargo.lock
├─ rust-toolchain.toml
└─ README.md
```

---

## Getting started

### Prerequisites (Windows 10/11)

- Rust stable MSVC toolchain (`rustup default stable-x86_64-pc-windows-msvc`) with `%USERPROFILE%\.cargo\bin` on `PATH`
- Visual Studio 2022 Build Tools with **Desktop development with C++** and a Windows 10/11 SDK
- Node.js 20+ and npm
- Microsoft Edge WebView2 Runtime (preinstalled on current Windows 11)

### Run in development

```powershell
cd desktop
npm install
npm run tauri dev
```

### Build

```powershell
cd desktop
npm run typecheck              # TypeScript only
npm run build                  # typecheck + Vite production bundle
npx tauri build --no-bundle    # optimized desktop executable, no installer
npx tauri build                # optimized executable + Windows installers (NSIS + MSI)
```

### Android build

Requires Android SDK (platform 36, build-tools, NDK 27), JDK 17, and the Rust Android targets (`rustup target add x86_64-linux-android aarch64-linux-android`).

```powershell
# From the repository root (builds the JNI library into android/app/src/main/jniLibs)
cargo build --release -p nerf-android --target x86_64-linux-android
cargo build --release -p nerf-android --target aarch64-linux-android
# Then build/install the APK
cd android
.\gradlew.bat assembleDebug
adb install -r app\build\outputs\apk\debug\app-debug.apk
```

### App icon

The canonical mark — the **Translucent Glass Portal**, a clear glass rounded frame with an amber glass file tile sliding out over a cyan/blue/violet squircle — is generated by [`scripts/generate-icons.py`](scripts/generate-icons.py) (needs Python 3 + Pillow + NumPy): it writes the 1024px master to `desktop/src-tauri/icons/app-icon.png`, the SVG mirror, `docs/logo-256.png`, and Android mipmaps at every density. Regenerate platform bundles with:

```powershell
python scripts\generate-icons.py
cd desktop
npx tauri icon src-tauri\icons\app-icon.png -o src-tauri\icons
```

### Android release signing

Release builds read `android/keystore/keystore.properties` (`storeFile`, `storePassword`, `keyAlias`, `keyPassword`) or the `NERF_ANDROID_STORE_PASSWORD`, `NERF_ANDROID_KEY_ALIAS`, and `NERF_ANDROID_KEY_PASSWORD` environment variables. The keystore and properties file are git-ignored; create your own keystore for public distribution.

```powershell
cd android
.\gradlew.bat assembleRelease
```

### Test

```powershell
# From the repository root
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Android JNI/Keystore instrumentation tests (emulator or device):

```powershell
cd android
.\gradlew.bat connectedDebugAndroidTest
```

Current release: **Nerf 1.0.0** — see [docs/release-1.0.0.md](docs/release-1.0.0.md) for artifact paths, full SHA-256 hashes, and verification details. Download **`target/release/bundle/nsis/Nerf_1.0.0_x64-setup.exe`** (Windows, 6.90 MB, SHA-256 `DE7FE6EFCDE0A20A621CE06E731F4B83A953FA79D0988BDA953FBA94F144B115`; MSI also built at `target/release/bundle/msi/Nerf_1.0.0_x64_en-US.msi`) and **`artifacts/nerf-android-1.0.0-release.apk`** (Android, release-signed, 20.33 MB, SHA-256 `07AB41786B22DBBBF9412410BE40EDAF190628055AE23E3E3832D599F5DB16CA`). Test results behind the release: **55 Rust tests** (49 core unit, 3 integration, 3 Tauri adapter), **2 Android instrumentation tests** on an API 35 x86_64 emulator (JNI/Keystore/persistence and an Android→Windows direct internet-P2P transfer), an Android release build walkthrough of the Windows-matched UI plus UI-driven internet transfer, Quick share staging (media, text, installed apps, folders, clipboard paste), an Android in-app updater E2E (1.0.0 → 1.0.1 via a local loopback feed: download, SHA-256/signature verification, unknown-sources permission, system installer, relaunch, up-to-date check), orbital-art animation checks (animating normally, fully static with Reduce motion), pairing-code/foreground-service checks, and the Stage 6 Windows updater end-to-end run. The Windows installer is unsigned by Authenticode (SmartScreen may warn); the Android APK is release-signed with the project keystore. Stage 5 accessibility (0 axe violations across 14 screen/theme states) and performance data remain in [stage-5-validation.md](docs/stage-5-validation.md); Stage 6 details are in [stage-6-validation.md](docs/stage-6-validation.md).

---

## Using Nerf on two PCs

1. Connect both Windows PCs to the same Wi-Fi/Ethernet network for LAN transfer (or keep them on any internet-connected networks for an internet transfer). If Windows asks, allow Nerf through Windows Firewall on **Private** networks. **Both PCs must run v1.0.0** (protocol v2).
2. Open Nerf on both. Each device appears under **Nearby devices** on the other within a few seconds.
3. **Optional — pair the PCs:** On one PC open **Settings → Pairing → Create pairing code**. On the other PC open **Settings → Pairing**, choose the first PC under **Nearby PC to pair with**, and enter the 8-character code. Both PCs now list each other under **Trusted devices**, and the device cards show **Trusted**. Remove a device there at any time to require approval again.
4. **To send:** open **Send**, add files/folders, choose the recipient, and press **Send**. The recipient approves on **Receive** unless the device is trusted.
5. **While transferring:** **Pause** stops data between frames on both devices; **Resume** continues from the same point. **Cancel** works while active or paused.
6. **After an interruption:** the failed card offers **Retry transfer** (sender) or **Discard partial files** (receiver). Retry resumes from the last verified chunk; history offers the same actions.
7. **Transfers** shows live progress, speed, ETA, pause/resume/cancel, and verification; **History** keeps finished transfers locally, with **Open folder**, **Send again**, **Resume transfer** / **Resume via invitation**, and **Discard partial files**.

### Sending across the internet (Stage 4)

1. On the **sending PC**, open **Internet** in the sidebar, drag in files/folders, and click **Create invitation**. Nerf gathers a STUN reflexive address and writes a signed `NERF4-INVITE-1…` code. Copy it and send it to the other person through any channel you already trust (chat, email, etc.).
2. On the **receiving PC**, open **Internet**, paste the invitation under **Receive an invitation**, and click **Accept invitation**. Copy the resulting `NERF4-RESPONSE-1…` code and send it back to the sender.
3. On the **sending PC**, paste the response code under **Step 2** and click **Connect & send**. Both PCs punch UDP through their NATs; Nerf connects directly over QUIC. On the receiving PC, accept the request on **Receive** — or, if the two PCs are already paired in Settings, files save automatically.
4. No files, file names, or contents touch a server. If both networks block direct UDP, Nerf says so and nothing is sent. If the path breaks mid-transfer, open **Internet** and use **Resume via invitation** on the failed transfer to exchange a fresh code pair; verified chunks are reused when the receiver still holds them.
5. **STUN override:** set the environment variable `NERF_STUN_SERVERS=host:port,host:port` before starting Nerf to use self-hosted STUN servers or a local test responder. Defaults are `stun.l.google.com:19302` and `stun.cloudflare.com:3478`.

### Network requirements and limitations

- mDNS uses UDP 5353 multicast; Nerf uses UDP and TCP port 47474 (or the next free port up to 47537). Paused transfers hold the QUIC connection open (1-hour idle timeout, 10-second keepalive); if it still drops, Retry resumes from verified chunks.
- Windows network profile **Public** blocks inbound discovery/connections by default. Switch trusted home/office networks to Private or allow Nerf through Windows Firewall.
- Guest Wi-Fi with client isolation, VPNs, or managed networks that block multicast/UDP may prevent discovery or transfer. Nerf reports connection failures and suggests checking the network/firewall; it does not relay files through a server.
- QR pairing is shown/encoded by Nerf for Windows, but scanning a QR with a camera is not implemented in the Windows app; use the 8-character code between two PCs.
- **Internet transfer limits:** UDP must be allowed outbound on both networks and at least one side's NAT must permit direct inbound datagrams once punched. Symmetric NAT on both sides, CGNAT, or UDP-blocking firewalls will fail; Nerf reports this clearly and never relays. The receiving PC opens an ephemeral UDP port only while an accepted invitation is waiting (10-minute window); there is no persistent internet listener.
- STUN servers (and the other PC) see your public IP address when you create or accept an internet invitation, as with any direct P2P connection.

Full details: [docs/networking-requirements.md](docs/networking-requirements.md). Two-PC checklist: [docs/two-machine-testing.md](docs/two-machine-testing.md).

---

## Data locations

| Data | Location |
| --- | --- |
| Settings (`schemaVersion` 3) | `%APPDATA%\com.nerf.transfer\config.json` |
| Protected identity | `%APPDATA%\com.nerf.transfer\security\device-identity.bin` (DPAPI ciphertext) |
| Transfer history | `%APPDATA%\com.nerf.transfer\history.json` (local only, max 200 entries) |
| Trusted devices (paired PCs) | `%APPDATA%\com.nerf.transfer\trusted_devices.json` |
| Resumable send state | `%APPDATA%\com.nerf.transfer\sender_resumes.json` |
| Resumable receive state and verified-chunk journal | `%APPDATA%\com.nerf.transfer\receive_sessions.json` (partial data stays in `.nerf-*.part` files in the destination folder) |
| Internet invite/response codes | In memory only for their 10-minute lifetime; never written to disk or sent to a Nerf server |
| Default download folder | `%USERPROFILE%\Downloads\Nerf` (changeable; write-tested before saving) |
| WebView2 runtime data | `%LOCALAPPDATA%\com.nerf.transfer\EBWebView` |

Deleting the protected identity file creates a new device identity on next launch. Nerf never silently regenerates an unreadable identity, because other devices may already have trusted the old one. Removing `trusted_devices.json` clears all paired devices (they will need approval again).

---

## Roadmap

| Stage | Scope | Status |
| --- | --- | --- |
| **1. Foundation** | Workspace, core identity/settings, Tauri shell, IPC, navigation, design system | Done |
| **2. Offline transfer** | mDNS discovery, QUIC + TCP LAN transport, mutual authentication, approval, streaming files/folders, SHA-256, progress, cancel, history | Done; two-PC same-Wi-Fi verified by owner |
| **3. Advanced transfer** | Pause/resume, verified-chunk resume after interruption and restart, pairing code + QR, trusted devices, concurrency, UI, tests, docs | Done; release E2E + screenshots |
| **4. Online direct P2P** | Metadata-only manual signalling codes, STUN, UDP hole punching, direct QUIC, network-change handling via resume invitations | Done in 0.4.0; automated core/integration/release UI E2E with mock STUN; physical cross-network validation pending owner run (see Stage 4 validation) |
| **5. Polish** | Animation/perf refinement, installer, code signing, accessibility audit, real-device matrix, Android JNI readiness | Installer, WCAG AA audit/fixes, release perf measured (0.5.0). **Pending owner inputs:** Authenticode certificate, physical two-PC/cross-network matrix |
| **6. Updates & Android** | Signed static auto-update feed, updater UI, Android JNI bridge + Keystore SecretStore + native Compose app, emulator validation | Done in 0.6.0: 0.6.0→0.6.1 loopback update passed; Android APK built/installed; instrumentation tests passed including Android→Windows direct internet-P2P transfer. |
| **7. 1.0.0 Release** | Nerf rebrand + Translucent Glass Portal icon, Windows-matched Android UI with animated orbital art and Quick share (media, text, installed apps, folders, clipboard paste) + foreground service, release signing, NSIS + MSI installers with new updater key | Done: Windows 1.0.0 exe/NSIS/MSI built and installed; release APK signed and launched on the emulator; Rust/Android tests, UI walkthrough and UI-driven internet transfer pass. **Pending owner inputs:** Authenticode certificate, hosted HTTPS update feed, physical two-PC/cross-network and physical Android-phone validation |

---

## Documentation

- [Architecture](ARCHITECTURE.md) — 1.0.0 boundaries, protocol v2, resume/pairing/internet-P2P design, updater, Android/JNI bridge, security model.
- [ADR 0001: Transport and discovery direction](docs/adr/0001-transport-and-discovery-direction.md) — library evaluation and decisions.
- [Networking requirements and limitations](docs/networking-requirements.md) — ports, firewall, mDNS, pairing/resume traffic, direct-P2P constraints.
- [Stage 4 validation](docs/stage-4-validation.md) — internet P2P tests, release E2E (mock STUN), real-network pending items.
- [Nerf 1.0.0 release notes](docs/release-1.0.0.md) — final Windows/Android artifacts, hashes, verification, known limits.
- [Stage 6 validation](docs/stage-6-validation.md) — auto-update feed E2E, Android app/JNI implementation, emulator tests, Android→Windows transfer evidence.
- [Update feed guide](docs/update-feed.md) — `latest.json` format for Windows + Android, signing keys, publishing, loopback testing, limitations.
- [Stage 5 validation](docs/stage-5-validation.md) — installer build, accessibility audit (axe), performance measurements, signing status, pending matrix.
- [Android UI](docs/android-ui.md) — Windows-matched Android shell: drawer, screens, theme/accent parity, screenshots and UI-driven transfer verification.
- [Android / JNI readiness](docs/android-jni-readiness.md) — platform-neutral core boundaries and the JNI bridge design (implemented in `android/nerf-android`; see the 1.0.0 release notes).
- [Stage 3 validation](docs/stage-3-validation.md) — Stage 3 tests, live end-to-end run, remaining two-PC items.
- [Stage 2 validation](docs/stage-2-validation.md) — previous stage record.
- [Stage 1 validation](docs/stage-1-validation.md) — foundation record.
