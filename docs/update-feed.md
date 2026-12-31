# Auto-Update Feed (Stage 6)

Nerf on Windows checks a **static update feed** that you host (any HTTPS static host, object store, or intranet web server). No Nerf-operated server is required, and the feed only carries release metadata plus an installer URL. User files never touch it: peer-to-peer transfers remain direct.

## Feed format

`latest.json`:

```json
{
  "version": "0.6.1",
  "notes": "Fixes and improvements.",
  "pub_date": "2026-12-31T12:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<contents of Nerf_0.6.1_x64-setup.exe.sig>",
      "url": "https://downloads.example.com/nerf/Nerf_0.6.1_x64-setup.exe"
    }
  }
}
```

- `version` must be greater than the installed version (downgrades are refused).
- `url` points to the NSIS installer built with `createUpdaterArtifacts` (or any matching signed artifact).
- `signature` is the minisign signature Tauri writes next to the installer (`.exe.sig`). Nerf embeds the updater public key (`plugins.updater.pubkey` in `desktop/src-tauri/tauri.conf.json`) and verifies the downloaded bytes before running the installer. A tampered installer or feed entry is rejected.

## Where the URL is configured

1. Open **Settings → Updates** on each PC, paste the `latest.json` URL, and click **Save feed**.
2. Click **Check for updates**; if a newer release exists the card shows its version and notes.
3. Click **Install update & restart**. Nerf downloads the installer with progress, verifies its signature, launches the NSIS updater, exits, and restarts in the new version (Windows passive installer mode).

Validation rules (enforced in `nerf-core`): the URL must be `https://…`; plain `http://` is accepted only for loopback (`127.0.0.1`, `localhost`, `[::1]`) so a local test feed can run without a certificate. `dangerousInsecureTransportProtocol` is enabled in the updater plugin **only** to let that already-validated loopback URL through; any remote feed must still be HTTPS. The decision to configure a feed is explicit and local; no telemetry is sent to a Nerf server.

## Signing keys

Updater signing uses Tauri's minisign keypair:

```powershell
npx tauri signer generate -w <path>\nerf-updater.key -p <password>
```

- Put the **public** key (`*.key.pub` contents) in `desktop/src-tauri/tauri.conf.json` under `plugins.updater.pubkey`.
- Keep the **private** key and password out of source control. For release builds set `TAURI_SIGNING_PRIVATE_KEY` (path or literal key) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` before `npx tauri build`.
- If the key is lost or changed, already-installed clients will reject updates signed with a different key; keep it safe.

**Keypairs (local, git-ignored):** the 1.0.0 build embeds the public key from `artifacts/updater/nerf-release-1.0.key.pub`. The private key `nerf-release-1.0.key` is generated for local release builds; its password is kept in `artifacts/updater/nerf-release-1.0.password.txt` and passed to `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` at build time. The earlier 0.6.x keypair (`nerf-updater.key`) remains only for the Stage 6 updater test feed. Move these keys into secure key storage before public distribution, generate a fresh production pair if needed, update `plugins.updater.pubkey`, and never commit private keys. Clients only accept updates signed by the key embedded in the build they are running.

## Publishing a release

```powershell
cd desktop
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content ..\artifacts\updater\nerf-release-1.0.key -Raw   # or a production key path
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = Get-Content ..\artifacts\updater\nerf-release-1.0.password.txt -Raw
npx tauri build --bundles nsis
```

Outputs under `target/release/bundle/nsis/`:

- `Nerf_<version>_x64-setup.exe` — installer served by the feed;
- `Nerf_<version>_x64-setup.exe.sig` — paste its contents into `latest.json → platforms.windows-x86_64.signature`.

Upload both files plus `latest.json` to your HTTPS host. The signature is detached; keep the exact bytes of the installer.

## Local loopback test feed

For testing without a public host:

1. Serve the feed directory over HTTP on `127.0.0.1:8787` (for example a small Node static server).
2. `latest.json` uses `http://127.0.0.1:8787/Nerf_<new>_x64-setup.exe` as the URL.
3. Set the same URL in **Settings → Updates**. Nerf accepts it because it is loopback.

See [stage-6-validation.md](stage-6-validation.md) for the actual 0.6.0 → 0.6.1 loopback run.

## Limitations

- Windows only (NSIS passive installer). No delta updates; the full installer is downloaded.
- There is no default feed baked into a fresh install; the feed URL must be configured once (or pre-seeded in `config.json` by an administrator/image: `"updates": { "feedUrl": "https://…" }`).
- Update checks are manual; there is no background polling.
- No update feed is run by this project — hosting, certificate/key custody, and release signing are the distributor's responsibility.
