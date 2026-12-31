# Auto-Update Feed (Windows + Android)

Nerf checks a **static update feed** that you host (any HTTPS static host, object store, GitHub Release asset, or intranet web server). No Nerf-operated server is required, and the feed only carries release metadata plus installer/APK URLs. User files never touch it: peer-to-peer transfers remain direct.

## Feed format

`latest.json` carries a Windows entry under `platforms` and an Android entry under `android`:

```json
{
  "version": "1.0.1",
  "notes": "Fixes and improvements.",
  "pub_date": "2027-01-01T00:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<contents of Nerf_1.0.1_x64-setup.exe.sig>",
      "url": "https://downloads.example.com/nerf/Nerf_1.0.1_x64-setup.exe"
    }
  },
  "android": {
    "version": "1.0.1",
    "url": "https://downloads.example.com/nerf/nerf-android-1.0.1-release.apk",
    "sha256": "<lowercase hex SHA-256 of the APK>",
    "size": 20329916
  }
}
```

- `version` must be greater than the installed version (downgrades are refused).
- **Windows (`platforms.windows-x86_64`):** `url` points to the NSIS installer built with `createUpdaterArtifacts`; `signature` is the minisign signature Tauri writes next to it (`.exe.sig`). Windows verifies the installer against the updater public key embedded at build time before running the passive installer.
- **Android (`android`):** `version` falls back to the top-level `version`; `notes` falls back to top-level `notes`; `pub_date` is optional and shown as the release date. `url` must be HTTPS (plain HTTP is accepted only for loopback testing on the feed URL itself). `sha256` is **required** (64 lowercase hex characters); `size` is optional but, when present, must match the downloaded byte count. The APK must have the same package id (`com.nerf.transfer`), the feed's `versionName`, and the **same signing certificate** as the installed app.
- Android checks its own entry independently: a feed may contain only Android, only Windows, or both. A combined release should keep both entries in sync.

## Where the URL is configured

1. Open **Settings → Updates** on each device, paste the `latest.json` URL, and click **Save feed**.
2. Click **Check for updates**; if a newer release exists the card shows its version, notes and release date.
3. **Windows:** click **Install update & restart** — Nerf downloads the installer with progress, verifies the minisign signature, launches the NSIS updater, exits, and restarts in the new version (passive installer mode).
4. **Android:** click **Download & install** — Nerf downloads the APK with live progress, verifies its size, SHA-256, package id, version name and signing certificate against the installed app, then hands it to Android's package installer. The first time, Android asks you to allow **Install unknown apps** for Nerf in system Settings; return to Nerf, tap **Install update**, and confirm **Update** in the system installer. Nerf restarts with the new version code.

Validation rules for the feed URL (enforced in `nerf-core`): the URL must be `https://…`; plain `http://` is accepted only for loopback (`127.0.0.1`, `localhost`, `[::1]`) so a local test feed can run without a certificate. `dangerousInsecureTransportProtocol` is enabled in the Windows updater plugin **only** to let that already-validated loopback URL through; any remote feed must still use HTTPS. Android's network security config likewise permits cleartext only to `127.0.0.1`/`localhost` (and the `10.0.2.2` emulator host alias used by the transfer test bridge). The decision to configure a feed is explicit and local; no telemetry is sent to a Nerf server. Update checks are manual; there is no background polling.

## Signing keys and trust

- **Windows updater minisign keypair:** generate with `npx tauri signer generate -w <path>\nerf-updater.key -p <password>`. Put the **public** key (`*.key.pub` contents) in `desktop/src-tauri/tauri.conf.json` under `plugins.updater.pubkey`. The private key and password stay out of source control; set `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` before `npx tauri build`. If the key is lost or changed, already-installed Windows clients reject updates signed with a different key.
- **Windows keypairs (local, git-ignored):** the 1.0.0 build embeds the public key from `artifacts/updater/nerf-release-1.0.key.pub`. The private key `nerf-release-1.0.key` is generated for local release builds; its password is kept in `artifacts/updater/nerf-release-1.0.password.txt` and passed to `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` at build time. The earlier 0.6.x keypair (`nerf-updater.key`) remains only for the Stage 6 updater test feed. Move these keys into secure storage before public distribution and never commit private keys.
- **Android APK signing:** Android updates must be signed with the same release keystore (`android/keystore/nerf-release.jks`, credentials in the git-ignored `android/keystore/keystore.properties`) as the installed app — Android itself enforces signature continuity, and Nerf's updater checks it before opening the installer. The feed's SHA-256 + HTTPS protect integrity; the installed app's signing certificate is the trust anchor, so a compromised feed still cannot install an APK signed by a different key.

## Publishing a release

### Windows

```powershell
cd desktop
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ..\artifacts\updater\nerf-release-1.0.key -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = Get-Content ..\artifacts\updater\nerf-release-1.0.password.txt -Raw
npx tauri build --bundles nsis
```

Outputs under `target/release/bundle/nsis/`:

- `Nerf_<version>_x64-setup.exe` — installer served by the feed;
- `Nerf_<version>_x64-setup.exe.sig` — paste its contents into `latest.json → platforms.windows-x86_64.signature`.

Upload both files plus `latest.json` to your HTTPS host. The signature is detached; keep the exact bytes of the installer.

### Android

1. Bump the version consistently: `Cargo.toml` (`[workspace.package] version`), `desktop/package.json` / `desktop/src-tauri/tauri.conf.json` if rebuilding Windows, and `android/app/build.gradle.kts` (`versionCode` and `versionName`). `versionName` must match `latest.json → android.version`; `versionCode` must increase.
2. Build the signed APK:

   ```powershell
   cd android
   .\gradlew.bat assembleRelease
   ```

   The output is `android/app/build/outputs/apk/release/app-release.apk` (copy it to `artifacts/nerf-android-<version>-release.apk`).
3. Compute the APK's SHA-256 and size and put them in `latest.json → android`:

   ```powershell
   $apk = "artifacts\nerf-android-1.0.1-release.apk"
   (Get-Item $apk).Length
   (Get-FileHash $apk -Algorithm SHA256).Hash.ToLower()
   ```

4. Upload the APK and `latest.json` to your HTTPS host. The Android app downloads it directly from `android.url` and opens Android's installer after verification.

## Local loopback test feed

For testing without a public host:

1. Serve the feed directory over HTTP on `127.0.0.1:8787` (for example a small Node static server serving `latest.json` and the signed test APK).
2. Windows: `latest.json` uses `http://127.0.0.1:8787/Nerf_<new>_x64-setup.exe`; set the feed URL `http://127.0.0.1:8787/latest.json` in **Settings → Updates**.
3. Android emulator: run `adb reverse tcp:8787 tcp:8787` so the emulator's `127.0.0.1:8787` reaches the host feed, then set the feed URL `http://127.0.0.1:8787/latest.json` on the emulator. The Android updater uses `http://127.0.0.1:8787/nerf-android-<new>-test.apk` in the feed's `android.url`.

See [stage-6-validation.md](stage-6-validation.md) for the Windows 0.6.0 → 0.6.1 loopback run and [release-1.0.0.md](release-1.0.0.md) / [android-ui.md](android-ui.md) for the Android 1.0.0 → 1.0.1 loopback run (download, SHA-256 + signing checks, unknown-sources permission, system installer, relaunch and "up to date" check).

## Limitations

- Full downloads only; no delta updates.
- Windows uses the NSIS passive installer; Android uses the system package installer with the standard confirmation prompt and the one-time "Install unknown apps" toggle.
- There is no default feed baked into a fresh install; the feed URL must be configured once (or pre-seeded in `config.json` by an administrator/image: `"updates": { "feedUrl": "https://…" }`).
- Update checks are manual; there is no background polling.
- No update feed is run by this project — hosting, certificate/key custody, and release signing are the distributor's responsibility.
- Android builds distributed through Google Play must not update themselves via `REQUEST_INSTALL_PACKAGES`; use Play's own update flow for Play-distributed builds.
