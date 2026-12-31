# Stage 1 Validation Record

- **Date:** 2026-12-29
- **Build under test:** Nerf 0.1.0, Stage 1 — Foundation
- **Host:** Windows 11 Pro build 26300, AMD Ryzen 5 5500GT, 13.9 GB RAM, 1920×1080 display
- **Toolchain:** Rust 1.101.0 (`stable-x86_64-pc-windows-msvc`), Node 26.13.0, npm 11.20.0, WebView2 149.0.4022.80
- **Scope:** Stage 1 only. No networking/transfer feature is claimed here.

## 1. Build and static checks

| Check | Command | Result |
| --- | --- | --- |
| Formatting | `cargo fmt --all -- --check` | Pass |
| Lints | `cargo clippy --workspace --all-targets -- -D warnings` | Pass, no warnings |
| Rust tests | `cargo test --workspace` | **18 passed, 0 failed** (15 core + 3 desktop selection) |
| TypeScript | `npm run typecheck` | Pass |
| Frontend production build | `npm run build` | Pass — 2,727 modules; JS 458.39 kB (143.11 kB gzip), CSS 33.57 kB (7.30 kB gzip) |
| Debug desktop build | `npx tauri build --debug --no-bundle` | Pass |
| Release desktop build | `npx tauri build --no-bundle` | Pass — `target/release/nerf-desktop.exe`, 10.5 MB |

The workspace uses the Tauri 2 stable line (2.13.1). Tauri 3 alpha was deliberately not used.

## 2. Automated Rust coverage (18 tests)

**Core (15)**

- Identity: first-run creation, stable reload, published key verifies signatures, damaged secret fails closed without overwriting, store failure returns an error.
- DPAPI on Windows: encrypt/decrypt round trip, ciphertext does not contain plaintext, tampered ciphertext is rejected, delete works, invalid labels (path traversal/uppercase) rejected.
- Settings: device-name trimming/whitespace collapse/control-character rejection/length limit; download directory must be absolute, a directory, and writable; first-run defaults; persistence; corrupt JSON backed up and replaced; newer schema refused without overwrite.
- Engine: bootstrap reports truthful Stage 1 capabilities; settings patch persists and reloads; invalid patch leaves old state untouched; identity stable across restarts with shared store.

**Tauri adapter (3)**

- `inspect_paths` returns file/folder metadata without reading content.
- Duplicate, missing, and empty inputs behave correctly; one missing sibling does not discard valid items.
- Batches over 512 items are rejected.

## 3. End-to-end verification of the running app

Performed against the actual built Tauri app through WebView2's remote debugging protocol with Playwright, using the real Rust backend. Test scripts and raw output live under the local (git-ignored) `artifacts/e2e/` and `artifacts/` directories.

### 3.1 Foundation and navigation

- App starts, creates `%APPDATA%\com.nerf.transfer\config.json` and `security\device-identity.bin`.
- Default device name resolves from the Windows computer name; download folder defaults to `%USERPROFILE%\Downloads\Nerf`.
- Home displays real identity: 32-hex device ID and 64-hex fingerprint, with a stable identity across debug and release runs and restarts.
- All six screens navigate via the sidebar and in-page actions; titles and headings update; no browser console errors or page errors occurred in the main flows.
- UI asserts Stage 1/Stage 2 status honestly; all core capability flags are `false`.

### 3.2 Send staging

- Backend `inspect_paths` returned 3 valid items from a batch containing a duplicate and a missing path, with correct sizes (2,450,000 bytes; 512,000 bytes) and folder kind.
- A Tauri drag-drop event envelope (`tauri://drag-drop`) carrying three real paths was delivered to the running UI. The Send page listed the files/folder, displayed `2 files · 2.34 MB · 1 folder`, and kept the Send button disabled with the Stage 2 explanation.
- A second identical drop did not duplicate rows (3 rows remained).
- Removing one item left 2 rows and updated the summary to `1 file · 2.34 MB · 1 folder`; Clear all returned to the empty state and `Send` disabled.
- **Not automated:** the physical OS mouse drag gesture and confirming a selection inside the native file dialog. The event-listener/UI/backend path is verified; the drag source is Tauri's native event, and the dialogs themselves were opened/cancelled separately (below).

### 3.3 Native OS integration

| Interaction | Observation |
| --- | --- |
| Send → **Browse files** | Native `#32770` dialog titled "Choose files to send" opened; closed cleanly via `WM_CLOSE`; no error state. |
| Send → **Choose folder** | Native dialog "Choose folders to send" opened and closed cleanly. |
| Receive → **Change folder** | Native dialog "Choose download folder" opened and closed cleanly. |
| Settings → **Change folder** | Same native dialog opened and closed cleanly; cancel left config unchanged. |
| Receive → **Open folder** | Opened Explorer window "Nerf - File Explorer" for the download folder; no error state. Window closed by test harness. |
| Settings → App data → **Open folder** | Opened Explorer window "com.nerf.transfer - File Explorer"; no error state. Window closed by test harness. |
| Settings → **Copy device ID** / Home **Copy** | Toast shown; clipboard read back matched the device ID exactly. |
| Title bar **Close** | Process exited and CDP endpoint closed. |

### 3.4 Settings, validation, and events

- **Theme:** switching to Dark changed `data-theme="dark"` and body background to `rgb(14, 14, 16)`.
- **Accent:** switching to Violet set `--accent` to `#8b7cff` in dark mode; switching back restored `#007aff` / blue tokens in light mode.
- **Reduce motion:** persisted; toggle knob's computed transform remained `matrix(1, 0, 0, 1, 18, 0)` when checked, proving state remains usable when reduced motion is active. Signal/radar illustrations stop animating when reduced motion is on.
- **Device name:** input `"  Nerf   Studio  "` saved as `"Nerf Studio"` and appeared in the sidebar and other screens. Config file was updated; device identity did not change. Whitespace-only input disabled Save and showed "Enter a name for this PC."; 60 characters disabled Save and showed the 48-character error; Escape restored the saved draft.
- **Download folder:** raw IPC call with relative path was rejected with `{ code: "validation", message: "Download folder must be a full folder path." }` and config stayed unchanged. A valid new folder was created, saved, broadcast via `nerf:settings-changed`, and displayed on Receive. Restored afterwards.
- **Launch at sign-in:** enabling added a real Nerf value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` and `bootstrap.runtime.launchAtStartup` became `true`; disabling removed it and returned `false`. Registry was confirmed clean after the test.
- **Single instance:** launching `nerf-desktop.exe` a second time exited with code 0; only the original process remained.
- **Window controls:** title-bar Restore/Maximize transitioned the native window between 1180×780 and 1920×1079 and back to 1180×780, with button labels updating. (An earlier harness resize via CDP briefly left Tauri's maximized flag out of sync; using the real title-bar controls resolved it and matched native state.)

### 3.5 Restart persistence

After changing name, theme, accent, reduced motion, and temporarily the download folder, the app was closed via the title bar and relaunched:

- Identity was unchanged (same device ID, public key, fingerprint).
- Settings restored exactly: device name `Nerf Studio`, theme `dark`, accent `violet`, reduce motion enabled, download folder restored to default, launch-at-sign-in off.
- Settings controls reflected the persisted state (selected radios, switch checked, name value).
- After verification, defaults were restored to `PANDORA`, `system`/blue/no reduced motion, default download folder. Config file ended at 200 bytes; identity file at 326 bytes. No startup registry value remained.

### 3.6 Release build smoke test and CSP

The optimized release executable was launched and driven through the same real backend:

- Home, Send, Receive, Transfers, History, Settings loaded with expected content.
- Theme/accent changes worked in the production CSP and were persisted; defaults restored.
- Document response headers included:
  `content-security-policy: connect-src ipc: http://ipc.localhost; default-src 'self'; object-src 'none'; img-src 'self' data: blob:; base-uri 'self'; font-src 'self'; script-src 'self' 'sha256-…'; frame-ancestors 'none'; form-action 'self'; style-src 'self' 'unsafe-inline'`
- No `unsafe-eval`, no dev WebSocket origin, no console errors.

## 4. Observed performance (release build)

Measured with PowerShell process counters on the release executable and its six WebView2 child processes.

| Metric | Observation |
| --- | --- |
| Launch to visible Home page (local harness) | ~0.94 s from process start to CDP page visible; warm local observation, not a formal cold-start benchmark |
| Idle on settled Home (8 s sample) | **0.00 s CPU delta across all 7 processes** (0.00% of one core) |
| Idle memory, all processes | Working set 442.1 MB; private bytes 276.4 MB. WebView2 runtime processes account for nearly all of it. |
| Main native process | Working set 26.7 MB; private bytes 5.3 MB |
| Release executable size | 10.5 MB |

**Performance finding fixed during Stage 1:** the first Home/Receive illustrations used continuous looping Framer Motion animations. Profiling the idle app showed roughly 0.3–0.47 s CPU per 5 s in multiple WebView2 processes because the renderer was animating every frame. Those loops were replaced with a single entrance ripple that finishes and leaves a static ring. The final 8 s idle sample showed zero CPU growth. This is why infinite decorative animation is avoided in the shell.

## 5. Not yet validated (by design)

- Real file transfers between separate Windows devices, LAN discovery, firewall behavior, throughput, and interruption/resume — the engine for these is not implemented until Stages 2–3.
- Internet P2P, NAT traversal, signalling, and blocked-direct-connectivity behavior — Stage 4.
- Installer bundling (NSIS/MSI), code signing, and auto-update — Stage 5. `npx tauri build --no-bundle` was validated; full bundling was not run.
- Screen-reader audit and full keyboard-only navigation audit. Semantic headings, labels, focus rings, and reduced-motion support are implemented, but a formal accessibility audit remains.
- Android build/UI — intentionally not started.
- Physical OS drag gesture and confirming a file selection inside the native picker (dialogs were opened and cancelled; staging/event path verified independently).
- Deleting/corrupting the real DPAPI identity file on the live app; the equivalent fail-closed behavior is covered by core unit tests with an injected store.

## 6. Reproduce the checks

```powershell
# Repository root
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# desktop/
cd desktop
npm ci
npm run typecheck
npm run build
npx tauri build --no-bundle
```

Run `npx tauri dev` from `desktop/` for live development. Screenshots from the clean final runs are stored in `docs/screenshots/`; the fuller local capture set and E2E helper scripts are in `artifacts/` (git-ignored).
