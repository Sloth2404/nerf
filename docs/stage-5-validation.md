# Stage 5 Validation — Polish (v0.5.0)

## Scope

Stage 5 packages and audits Nerf **0.5.0** without changing the Stage 4 networking design or wire protocol (still v2 / `nerf/2`).

Completed in this stage:

- Version and stage metadata bump (`0.5.0`, stage 5 “Polish”) with the unchanged Stage 4 capability set exposed as `CoreCapabilities::stage_five()`.
- **Windows installers** produced from the Tauri 2 bundler: NSIS per-user setup and MSI (WiX 3.14.1), plus the standalone exe.
- **WCAG 2.1/2.2 A/AA accessibility audit** with axe-core over the release WebView, fixes for every reported violation, and keyboard focus/navigation verification.
- **Release performance measurements**: idle CPU/memory and a 256 MiB loopback QUIC transfer.
- **Android/JNI readiness assessment** in [android-jni-readiness.md](android-jni-readiness.md) (no Android code claimed).
- Refreshed clean screenshots from the 0.5.0 release build and a regression run of the Stage 4 internet-P2P UI E2E against 0.5.0.

Not completed (owner/external inputs required):

- **Code signing** — no certificate/credentials are available in this environment. All three artifacts are unsigned (`Get-AuthenticodeSignature` → `NotSigned`). Windows SmartScreen can warn on first run.
- **Physical two-PC and cross-network matrix** (Stages 3 and 4 checklists) — no hardware/networks for it here.
- **Auto-update feed** — not implemented.

## Build outputs

| Artifact | Size | SHA-256 | Signed |
| --- | --- | --- | --- |
| `target/release/nerf-desktop.exe` | 17,253,376 bytes | `23C089B572E7485126A4B964F5CD0F35473BF9C55545D25CD874A768DB9A86CC` | No (`NotSigned`) |
| `target/release/bundle/msi/Nerf_0.5.0_x64_en-US.msi` | 8,257,536 bytes | `E9591053AD9E034DB00CB286A983D086B2B04EEAAC116232A6A728E6505653EE` | No (`NotSigned`) |
| `target/release/bundle/nsis/Nerf_0.5.0_x64-setup.exe` | 6,260,966 bytes | `B0A5982BD5F2E9D9CD5C68260F91559B3A9547445F748B3A39E5C8F7CB93BA91` | No (`NotSigned`) |

Build logs: `artifacts/stage5-release-build.log`, `artifacts/stage5-msi-build.log`, `artifacts/stage5-nsis-build.log`, `artifacts/stage5-bundle-build.log`.

### Toolchain note (environment-specific)

`npx tauri build` first failed while downloading bundler toolchains from GitHub (`failed to bundle project: timeout: global` on both WiX and NSIS downloads). This was a network timeout, not a project configuration error. To complete the offline build, the exact tool versions the CLI verifies were staged in `%LOCALAPPDATA%\tauri`:

- WiX 3.14.1 binaries (from the `nwixtoolset` npm package's `wix314-binaries.zip`) → `WixTools-3.14.1`;
- NSIS 3.13 (`nsis-3.13.zip`, SHA-1 `DB14F8AF2EA346B786C6AE19343F61AAF5E09B8E`, fetched with `curl` and verified) → `NSIS-3.13`;
- `nsis_tauri_utils` 0.6.1 zip (SHA-256 `83AEDE92017AC290A7F2BD606B01950CAB2C0E88093D5F2DC9D2AE83BD94DB96`) → `NSIS-plugins\nsis_tauri_utils-0.6.1\Plugins`.

With those caches present, `npx tauri build --bundles msi` and `npx tauri build --bundles nsis` completed normally (exit 0). On a network where GitHub is reachable, Tauri downloads these automatically; no project setting was changed to bypass signing or validation.

## Installer verification

- **Silent NSIS install:** `Nerf_0.5.0_x64-setup.exe /S` exited 0.
  - Installed `%LOCALAPPDATA%\Nerf\nerf-desktop.exe` (17,253,376 bytes) and `uninstall.exe`.
  - Created `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Nerf` with `DisplayName = Nerf`, `DisplayVersion = 0.5.0`, `InstallLocation = "C:\Users\<user>\AppData\Local\Nerf"`, `UninstallString = "...\uninstall.exe"`.
  - Created the Start Menu shortcut `Nerf.lnk` under the user's Programs folder.
- **Installed app launch:** the installed exe was started with WebView2 remote debugging; it loaded the UI (`h1` "Share files, beautifully.") and reported the title-bar pill **“Stage 5 · Polish”**. The accessibility audit and performance measurements below were then run against this installed copy.
- **Silent uninstall:** `uninstall.exe /S` exited 0; the install directory, uninstall registry key, and Start Menu shortcut were removed.
- **MSI:** built by `tauri build --bundles msi` through Tauri's WiX pipeline. The MSI was not installed during this run (silent MSI installation typically requires elevation); it remains available for a separate MSI install test. Installer installation is not code-signed, as noted above.

## Accessibility audit

Tool: `axe-core` injected into the running release WebView through the CDP runtime (the production CSP correctly blocks inline script injection, so the audit loads axe via `Runtime.evaluate`). Rules: `wcag2a`, `wcag2aa`, `wcag21a`, `wcag21aa`, `wcag22aa`. Screens audited in **both light and dark themes**: Home, Send, Internet, Receive, Transfers, History, Settings (14 states). Script: `artifacts/e2e/a11y-audit.js`; raw results: `artifacts/a11y-before.json`, `artifacts/a11y-after.json`.

| Run | Violation rules | Violation nodes | Keyboard |
| --- | --- | --- | --- |
| Before fixes (`a11y-before.log`) | 1 rule (`color-contrast`, serious) | **79** | Focused element found, but the old test loop mis-handled focus already being on “Send”; improved test added |
| After fixes (`a11y-after.log`) | **0** | **0** | First Tab lands on a nav button with a visible focus ring (`box-shadow` present); Tab to **Send** + Enter navigates to Send files |

### Issues found and fixed

1. **Secondary/tertiary text contrast** failed WCAG AA in both themes (light tertiary ≈ 2.7–2.9:1; dark tertiary ≈ 3.0–4.1:1 on surfaces).
   - Light: `--text-secondary #6e6e73 → #57575e`; `--text-tertiary #96969d → #65656d`.
   - Dark: `--text-secondary #a3a3aa → #b4b4bc`; `--text-tertiary #73737b → #96969f` (final values in `desktop/src/styles/index.css`; intermediate values were audited during tuning).
   - Result: all text-faint/muted usages pass on canvas, surface, surface-2, hover, and page surfaces.
2. **Primary button text never actually rendered white.** An unlayered base rule `button, input { color: inherit }` in `index.css` overrode Tailwind's layered `.text-white` utility, so filled buttons inherited dark ink (`#1d1d1f`) and failed contrast on accent backgrounds. Removed the `color: inherit` override from that unlayered rule (Tailwind preflight still provides inheritance where no utility overrides it). Also added dedicated `--accent-solid` and `--accent-solid-hover` tokens (`color-mix` of the active accent with black) used by `Button` primary, so white text meets ≥ 4.5:1 for **every** accent color in both themes.
3. **Transient audit false positive:** axe occasionally sampled text during the entrance-fade animation, blending foreground with background. The audit now waits 850 ms after navigation so opacity is settled before measuring.

Scope limits: the audit covers the empty/idle state of each screen; active transfer cards, request cards, toasts, dialogs and the pairing invite panel reuse the same audited tokens/components but were not each run through axe. No screen-reader manual pass (e.g., NVDA) was performed; target sizes (32px small buttons) are below WCAG 2.2 AAA 44px guidance and were not changed.

## Performance (release build, installed copy)

Script: `artifacts/e2e/perf-measure.js`; raw result: `artifacts/stage5-perf.json`; log: `artifacts/stage5-perf.log`.

| Measurement | Result |
| --- | --- |
| Transfer: 256 MiB file, app → separate `lan_peer` process, loopback QUIC, SHA-256 verified | **2.753 s** start→complete (**93.0 MiB/s**); **2.588 s** accept→complete (**98.9 MiB/s**); method QUIC; hashes match. A previous identical run measured 2.0 s accept→complete (129.6 MiB/s), so expect roughly 100–130 MiB/s on this loopback path. |
| Idle after settle: Home, discovery on, 8 s sample, 7 processes (Nerf + six WebView2 helpers) | **0.000%** of one core; private bytes **279.1 MiB**; working set **101.4 MiB** (post-trim sample) |
| Main native process at idle | 7.5 MiB private / 10.7 MiB working set |

Interpretation: idle CPU remains at zero and private memory is in line with earlier stages (276.4 MiB in Stage 1, 256.7 MiB in Stage 2); the binary grew from 15.2 MB (Stage 2) to 17.25 MB (Stage 5) with the internet-pairing, QR, and installer-related UI code. Loopback throughput is a sanity reading, not a LAN/Wi-Fi benchmark. No performance regression requiring a code change was found; no animation loop was re-introduced.

## Regression checks on 0.5.0

- `cargo fmt --all -- --check`: pass
- `cargo clippy --workspace --all-targets -- -D warnings`: pass
- `cargo test -p nerf-core`: **49 unit + 1 internet_p2p + 2 lan_transfer = 52 passed**
- `cargo test -p nerf-desktop --lib`: **3 passed**
- Total **55 tests pass** (logs: `artifacts/stage5-core-tests.log`, `artifacts/stage5-desktop-tests.log`, `artifacts/stage5-clippy.log`).
- **Stage 4 internet-P2P UI E2E re-run on the 0.5.0 release build** (mock STUN responder, separate release peer): `STAGE 4 E2E PASS` — `artifacts/stage5-e2e-regression.log`.
- **Clean screenshot captures re-run on 0.5.0**: `STAGE 3 CLEAN CAPTURE PASS` and `STAGE 4 CAPTURE PASS` (`artifacts/stage5-capture.log`, `artifacts/stage5-capture-stage4.log`). All images in `docs/screenshots/` now show the 0.5.0 title bar (“Stage 5 · Polish”) and updated accessible colors; the new `light-internet.png`, `light-internet-invite.png`, and `dark-internet.png` are included.
- Stage 3 LAN UI E2E was not separately re-run in Stage 5; the Stage 3 clean capture exercised pairing, trusted auto-accept, pause/resume, and a 420 MB transfer with a real peer through the release app, and the automated core/integration suites cover the same paths.

## Owner-dependent items still open

| Item | Status / what is needed |
| --- | --- |
| Code signing | **Blocked** — obtain a Windows code-signing certificate, configure Tauri signing identity/thumbprint or certificate + password, then rebuild MSI/NSIS and verify `Get-AuthenticodeSignature` = `Valid`. |
| Physical two-PC LAN checks (Stage 3) | Pending — use `docs/two-machine-testing.md` sections 8.1–8.5 with the 0.5.0 build. |
| Physical cross-network internet checks (Stage 4) | Pending — use section 9 with two different networks, default public STUN reachable, then record NAT/interruption/blocked-network results in `docs/stage-4-validation.md`. |
| MSI silent install test | Pending — run `msiexec /i Nerf_0.5.0_x64_en-US.msi` in an elevated test VM and verify install/uninstall. |
| Auto-update | Not started; no update feed or signing key exists. |
| Android / JNI | Not started; readiness assessment only ([android-jni-readiness.md](android-jni-readiness.md)). |
| Real screen-reader pass | Recommended manual pass with Windows Narrator/NVDA over core flows. |

## Evidence files

- Build: `artifacts/stage5-release-build.log`, `stage5-msi-build.log`, `stage5-nsis-build.log`, `stage5-bundle-build.log`
- Tests/lints: `artifacts/stage5-core-tests.log`, `stage5-desktop-tests.log`, `stage5-clippy.log`
- Accessibility: `artifacts/a11y-before.json/.log`, `artifacts/a11y-after.json/.log`, `artifacts/e2e/a11y-audit.js`
- Performance: `artifacts/stage5-perf.json/.log`, `artifacts/e2e/perf-measure.js`, `perf-idle.ps1`
- Regression/captures: `artifacts/stage5-e2e-regression.log`, `artifacts/stage5-capture.log`, `artifacts/stage5-capture-stage4.log`
- Readiness: `docs/android-jni-readiness.md`
- Installers: `target/release/bundle/nsis/Nerf_0.5.0_x64-setup.exe`, `target/release/bundle/msi/Nerf_0.5.0_x64_en-US.msi`
