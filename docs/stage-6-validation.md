# Stage 6 Validation — Updates & Android (v0.6.0)

Stage 6 completes two items left open in Stage 5: a **signed auto-update feed** on Windows and an **actual Android app + JNI bridge** sharing `nerf-core`. Protocol v2 and the Stage 4 networking design are unchanged.

## 1. Auto-update feed

### Implemented

- **Config schema 3:** `AppSettings.updates.feedUrl: Option<String>` (default none). Validated by `normalize_update_feed_url`: HTTPS required, loopback `http://127.0.0.1|localhost|[::1]` allowed for local test feeds. No default Nerf-operated feed exists.
- **Tauri updater plugin:** `tauri-plugin-updater` 2.14.1; `bundle.createUpdaterArtifacts = true`; `plugins.updater.pubkey` embedded in `tauri.conf.json`; NSIS install mode `passive`.
- **Commands:** `check_for_update` returns `{currentVersion, version, notes, dateUnix, feedUrl} | null`; `install_update` re-checks, downloads with `nerf:update-progress` `{downloaded, total}` events, verifies the minisign signature with the embedded public key, launches the NSIS installer, exits, and restarts via the installer.
- **Settings → Updates UI:** feed URL field with Save/Clear, current version, Check for updates, update card with release notes and `Install update & restart`, download progress, inline errors, "up to date" state. Feed URL persists in `config.json`.
- **Docs:** [update-feed.md](update-feed.md) describes `latest.json`, signing keys, publishing, loopback testing, and limits.

### Build outputs

| Artifact | Size | Notes |
| --- | --- | --- |
| `target/release/nerf-desktop.exe` (0.6.0) | 19,388,416 bytes | SHA-256 `302717B54034F5A56383AA31A6A84880F3129636C96AB67D523D176068EA5710`; restored after the 0.6.1 test build |
| `target/release/bundle/nsis/Nerf_0.6.0_x64-setup.exe` | 6,850,401 bytes | SHA-256 `2E03F095C23DA2FA7C7DA2CDA32053D1DB54CA57A920484EC094C140CA381B33`; signed updater artifact; `.sig` 432 bytes (SHA-256 `4C90108B0E414ACFF793EE710AA676CF7B915139DBBFE51D9CD1862C14ED41A4`) |
| `target/release/bundle/nsis/Nerf_0.6.1_x64-setup.exe` | 6,852,005 bytes | SHA-256 `A32E86A494817CECD23B026506DF8952CB4315F6EB9440E343DCF0C92384FBEF`; test update build (version-only bump); `.sig` 432 bytes (SHA-256 `FDFFD7684644DF583C4902EBA3E45E4C6829C6955B1F9CCD251CFDB208626189`); feed copy under `artifacts/updater/feed/` |
| `artifacts/updater/feed/latest.json` | 910 bytes | serves `0.6.1` with installer URL `http://127.0.0.1:8787/Nerf_0.6.1_x64-setup.exe` and the `.sig` contents |

Build logs: `artifacts/stage6-updater-build-0.6.0.log`, `stage6-updater-build-0.6.1.log`, `stage6-release-build.log`. No MSI was rebuilt in Stage 6; the Stage 5 MSI remains at 0.5.0.

### End-to-end updater run (0.6.0 → 0.6.1)

Procedure: installed the real 0.6.0 NSIS installer silently; wrote a local `config.json` (`schemaVersion: 3`, `updates.feedUrl = http://127.0.0.1:8787/latest.json`); started a local static feed server (`artifacts/e2e/feed-server.js`) and drove the installed app over WebView2 CDP with `artifacts/e2e/stage6-update-e2e.js`. Log: `artifacts/stage6-update-e2e.log`.

Result (**STAGE 6 UPDATE E2E PASS**):

1. Settings → Updates showed the configured feed URL; **Check for updates** fetched `latest.json` twice (check + install re-check) and displayed “Nerf 0.6.1 is available” with notes.
2. Clicking **Install update & restart** downloaded `Nerf_0.6.1_x64-setup.exe` (feed log `GET /Nerf_0.6.1_x64-setup.exe -> 6852005 bytes`), verified its signature, launched the passive NSIS installer, exited, and restarted.
3. The restarted app reported `version: "0.6.1", stage: 6, feed: http://127.0.0.1:8787/latest.json`; title pill `Stage 6 · Updates & Android`; installed exe size 19,388,416 bytes.
4. A second check on 0.6.1 reported “Nerf 0.6.1 is up to date.” `config.json` retained `feedUrl`.

Screenshots: `artifacts/stage6-shots/stage6-update-available.png`, `stage6-update-installed.png`.

One issue found and fixed during the test: the generated `pub_date` initially used dots (`2026-12-31T06.10.50Z`) because a PowerShell date format string was mis-parsed; the updater rejected it cleanly (“invalid value for `pub_date`”), and the feed was corrected to RFC 3339 `2026-12-31T12:00:00Z`. This confirms malformed feed metadata fails safely with a visible error.

### Signing and security notes

- The updater signing key is a **development key** generated for this test and stored under `artifacts/updater/nerf-updater.key` (password used only in local test commands). Its public key is embedded in `tauri.conf.json`. Production must generate a fresh keypair, replace `plugins.updater.pubkey`, rebuild, and keep the private key secret; otherwise clients built with this dev key will trust updates signed by this dev key.
- The installer and exe remain **unsigned by Authenticode** (no certificate); SmartScreen may warn. The updater signature is a separate minisign signature verified by Nerf before running the installer.
- `dangerousInsecureTransportProtocol` is enabled in the plugin config so loopback HTTP feeds work for local testing; Nerf's core validation rejects non-loopback `http://` feed URLs before they reach the plugin. Remote feeds must be HTTPS.
- Installer updates are full-installer downloads; no delta updates, background polling, or update channels.

## 2. Android app + JNI bridge

### Implemented

| Piece | Details |
| --- | --- |
| Rust JNI crate | `android/nerf-android` (workspace member, `cdylib`), deps `nerf-core`, `jni 0.21.1`, Tokio, serde. Exports `NativeCore.bootstrap(appDataDir, downloadDir, deviceName, store)` and `NativeCore.invoke(method, argsJson)` returning JSON envelopes `{ok, value | error:{code,message}}`. Methods: bootstrap, snapshot, settings, identity, updateSettings, sendFiles, respondToRequest, cancel/pause/resume/retry/discard transfer, pairing/trusted, internet invite/response/resume, shutdown. |
| SecretStore | Rust `AndroidSecretStore` implements `nerf_core::SecretStore` via JNI callbacks to Kotlin `KeystoreSecretStore`: AES-256-GCM key in AndroidKeyStore (`nerf.identity.master`), random 12-byte IV per secret, only IV+ciphertext stored in private SharedPreferences (`nerf_secure`). The Ed25519 identity never touches plaintext storage. |
| Android app | `android/app`, Kotlin 2.0.20 + Jetpack Compose (Material3, BOM 2026.03.01), Gradle 9.1, AGP 8.9.1, compileSdk 36, minSdk 24, targetSdk 35. Compose UI: identity/device ID/fingerprint, discovery + port + version, nearby devices, incoming request Accept/Decline with expiry note, transfers with progress/pause/resume/cancel/retry/discard, saved files list, send via system document picker (copied to cache) and receive into app Downloads/Nerf. |
| Prebuilt core libs | `android/app/src/main/jniLibs/x86_64/libnerf_android.so` (6,388,576 bytes, SHA-256 `63EFEFFC9D00E2E98B0A4E8892C499884EBA89D65EA71BBAD1515EDDF6B7F6AF`) and `arm64-v8a/libnerf_android.so` (5,602,728 bytes, SHA-256 `A69D1F4CA43AE4C8A74C1AA3F17E934D1DCF40B787143D64C6F1EAADEF255636`), built with NDK 27.0.12077973 clang (API 21) from `cargo build --release -p nerf-android --target x86_64-linux-android|aarch64-linux-android`. |
| Manifest | INTERNET, ACCESS_NETWORK_STATE, ACCESS_WIFI_STATE, CHANGE_WIFI_MULTICAST_STATE; network-security-config allows cleartext only for `10.0.2.2`/localhost (test bridge); peer traffic is QUIC/TLS. |
| APK | `artifacts/nerf-android-0.6.0-debug.apk` (24,326,055 bytes, SHA-256 `0E7EB617F019CF89F1E34122D28E555864B752C9A5EC75D7322875B87F848F42`, debug-signed, both ABIs). Build log: `artifacts/android-gradle-build.log`. |

Android build environment: Android SDK platforms 35/36, build-tools 34/35, NDK 27.0.12077973, JDK 17.0.21, Gradle 9.1.0 cached, AVD `Nocturne_API35` (Android 15, x86_64, 720×1560). `./gradlew --no-daemon assembleDebug` succeeded (35 tasks).

### Emulator run

- Installed `app-debug.apk` on `emulator-5554` (Android 15 API 35, x86_64). Cold launch completed (`MainActivity` displayed; ~12 s on the software-emulated AVD); `libnerf_android.so` loaded from the APK; no fatal exceptions. Screenshot: `artifacts/android-app-home.png` (identity from Keystore, fingerprint, “Discovering nearby · port 47474 · v0.6.0 · Stage 6”).
- The emulator needed a cold boot with default GPU acceleration: an earlier boot with `-gpu swiftshader_indirect` froze (`adb offline`, qemu CPU stalled); after restarting with default GPU it ran normally, though it later went offline once during Gradle cleanup.

### Instrumented tests (on the running emulator)

1. **`NativeCoreTest.bootstrapPersistsIdentityViaKeystoreAndAppliesSettings` — PASS.** Verified JNI bootstrap, device ID/fingerprint, stage 6 metadata, discovery/port snapshot, settings update, structured validation errors (sendFiles to unknown device, invalid internet invitation), shutdown + re-bootstrap with the same Keystore store and data directory yielding the same identity and renamed device name. Result: 1 test, 0 failures, 0 errors, 0 skipped (1.014 s suite; 0.327 s test case).
2. **`NativeCoreTest.sendsFileToWindowsPeerOverInternetInvitation` — PASS.** A real Android (emulator) → Windows (release `lan_peer.exe`) transfer:
   - Host bridge `artifacts/e2e/android-host-bridge.js` spawned the release Windows peer (“Windows Host”), auto-accepted the incoming request, and served HTTP on `0.0.0.0:8788` for the emulator (`10.0.2.2`).
   - Android called `createInternetInvite` for a 2 MiB pattern file, sent the signed invitation code to the host bridge; the Windows peer called `acceptInternetInvite` and returned its signed response; Android called `completeInternetInvite` and connected over direct QUIC to the Windows peer (the emulator's outbound path reached the host's LAN candidates; no relay).
   - Windows log: `internetResponse` → `incoming` from `Android Test Device` → `transferring` → `verifying` → `completed`. Desktop test suite XML: 1 test, 0 failures, 0 errors, 0 skipped, 2.78 s (`artifacts/android-instrumented-result.xml`); host confirmation `artifacts/android-windows-transfer.json`: completed, file `nerf-android-out.bin`, 2,097,152 bytes, SHA-256 `4695b93998d2be3cae3354ad1d00a054abc3de0241a6fa2e632f7824108f45a2` (matches the Android test's expected hash assert).
   - Note: the Gradle task as a whole reported `BUILD FAILED` only during post-test cleanup (`device offline` in `onAfterAll`/uninstall step) after the test suite had already passed; test result XML and host JSON confirm the test outcome. Bridge log: `artifacts/android-bridge.log`.

### Not yet done / limits

- UI screens for pairing and internet invite/response are not built on Android; the JNI API exposes them and the internet flow was exercised end-to-end through the instrumentation test as initiator.
- No foreground service/background receiving: accepted transfers and pending invites need the app process alive; long background transfers are killed by Android lifecycle.
- File picking copies the chosen document into app cache; received files go to app-specific external storage. Writing into shared Downloads via MediaStore/SAF tree is not implemented.
- Only a debug-signed APK was built; no release signing, AAB, Play packaging, or Android auto-update.
- The Android arm64 library was built but only the x86_64 emulator was executed; no physical Android device test. LAN mDNS between the emulator and the Windows host was not observed in the emulator (internet-P2P direct QUIC was used to prove real transfer); physical-LAN Android testing remains a real-device checklist item.

## 3. Regression checks and final artifacts

- `cargo fmt --all -- --check`: pass. `cargo test -p nerf-core`: 49 unit + 1 internet_p2p + 2 lan_transfer = **52 passed**. `cargo test -p nerf-desktop --lib`: 3 passed. Total Rust tests **55 pass** (logs `artifacts/stage6-core-tests.log`, `stage6-desktop-tests.log`).
- `cargo clippy --workspace --all-targets -- -D warnings` (includes the `nerf-android` JNI crate): pass, clean; `cargo fmt --all -- --check`: pass (`artifacts/stage6-clippy.log`).
- Frontend `tsc --noEmit` + Vite production build passed inside the signed NSIS build.
- Android: Gradle debug build, emulator launch, and 2 instrumented tests as above.
- Cleanup: test install uninstalled, installed directory removed, feed/bridge processes and emulator stopped, app data reset to schema 3 defaults (`updates.feedUrl: null`), test downloads removed.

### Still open after Stage 6

| Item | Status |
| --- | --- |
| Authenticode code-signing certificate | Pending owner; all exes/installers unsigned by Authenticode |
| Production updater keypair | Pending owner; replace dev key + pubkey before distributing |
| Hosting a real HTTPS update feed | Pending owner; feed URL is configured locally per PC |
| Physical two-PC LAN + cross-network internet matrix | Pending owner (see `two-machine-testing.md` sections 8–9, `stage-4-validation.md`) |
| Physical Android device, LAN mDNS between phone and PC, foreground service, SAF folder writes, Play signing | Pending future work |
| MSI rebuild for 0.6.0 | Not built this stage (Stage 5 MSI at 0.5.0 still present) |

## Evidence files

- Updater: `artifacts/updater/nerf-updater.key(.pub)` (dev key), `artifacts/updater/feed/{latest.json,Nerf_0.6.1_x64-setup.exe,.sig}`, `artifacts/updater/nerf-desktop-0.6.0.exe`, `artifacts/stage6-update-e2e.log`, `artifacts/feed-server.log`, `artifacts/stage6-shots/`, `artifacts/stage6-updater-build-0.6.{0,1}.log`.
- Android: `artifacts/nerf-android-0.6.0-debug.apk`, `artifacts/android-gradle-build.log`, `artifacts/android-app-home.png`, `artifacts/android-instrumented-result.xml`, `artifacts/android-transfer-test.log`, `artifacts/android-bridge.log`, `artifacts/android-windows-transfer.json`, `artifacts/e2e/android-host-bridge.js`, `android/`.
- Rust: `artifacts/stage6-core-tests.log`, `artifacts/stage6-desktop-tests.log`, `artifacts/stage6-clippy.log`, `artifacts/android-rust-build-x86_64.log`.
