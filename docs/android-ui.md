# Android app — the Windows design, adapted for a phone

The Android shell is a native Kotlin + Jetpack Compose app over the shared Rust core (`android/nerf-android`). In 1.0.0 its interface was rebuilt to match the Windows app rather than keeping the earlier three-tab layout.

## What carries over from Windows

| Windows | Android |
| --- | --- |
| Left sidebar: Home, Send, Internet, Receive, Transfers, History, Settings + device footer | Slide-out navigation drawer with the same seven destinations, the same order and icons, the same footer device card, and badges for incoming requests / active transfers |
| Frameless title bar with the Nerf mark, wordmark and `Nerf 1.0.0 · Direct transfer` pill | Top bar with menu button, the Translucent Glass Portal mark, wordmark and the same version pill, edge-to-edge under the status bar |
| Home hero (“Share files, beautifully.”), nearby devices, this device, recent transfers | Same hero + orbital illustration, nearby devices (Available / Trusted badges, method chips, Send button), this-device identity card, recent transfers |
| Send: recipient picker with accent selection state, staged file list, primary send button | Recipient cards with the same selected state, multi-file document picker feeding a staged list (original file names preserved), remove / clear, send button with hints |
| Internet: outgoing invitation (Step 1 code, STUN address, Step 2 response paste), joining response state, resume list | Same cards, code panel with copy + countdown, multi-line monospace inputs, resume interrupted internet sends |
| Receive: request cards with sender, summary, item list, save path, Decline / Accept & save; waiting state | Same request cards over live incoming-request snapshots, waiting state with listening port, saved-files list |
| Transfers: All / Active / Finished segments, progress cards, state glyph, status + route/method pills, pause/resume/cancel/retry/discard/resume-via-invitation | Same segmented filters and cards wired to the same JNI actions; “Resume via invitation” jumps to Internet |
| History: All / Sent / Received segments, transfer cards with date/size/files, Send again | Same filters and cards; “Send again” re-stages original files that still exist on the phone and opens Send |
| Settings: Appearance (theme, accent, reduce motion), Network, Pairing, Trusted devices, Device, About | Same groups and copy, all functional: theme (System / Light / Dark), five accent colours (Blue, Violet, Rose, Orange, Graphite), network toggles, pairing code + nearby pairing dialog, trusted devices, device name, download folder, identity, About |
| Design tokens: `#F5F5F7` canvas, white cards with hairline borders and soft shadows, `#007AFF` blue accent, SF-like type scale, pills, capsule buttons, monospace code panels | Same palette, radii, borders, shadows, typography hierarchy, button and pill styles via a Compose `NerfTheme` mirroring `desktop/src/styles/index.css`; dark theme and accent colours switch live and persist through the shared core settings |

The Windows “Updates” section is desktop-only; Android has no self-updater and says so under **Settings → About**. Windows QR pairing render is also desktop-only; Android shows the 8-character code and accepts manual pairing with a nearby PC.

## Screenshots (Android 15 / API 35 emulator, release-equivalent debug build)

| | |
| --- | --- |
| ![Home](screenshots/android-home.png) | ![Home — this device and recent transfers](screenshots/android-home-recent.png) |
| ![Send with a staged file](screenshots/android-send-staged.png) | ![Internet transfer](screenshots/android-internet.png) |
| ![Receive](screenshots/android-receive.png) | ![Transfers with a completed internet transfer](screenshots/android-transfers.png) |
| ![History](screenshots/android-history.png) | ![Settings](screenshots/android-settings.png) |
| ![Pairing code in Settings](screenshots/android-settings-pairing.png) | ![Dark theme](screenshots/android-dark-home.png) |

The Transfers/History screenshots are from a real Android→Windows internet-P2P transfer (`hello-nerf.txt`, 34 bytes, SHA-256 verified by the Windows peer) driven through the Android UI itself.

## Verification

- Built `assembleRelease`, signed with the project release keystore (`CN=Nerf`), installed cleanly on the API 35 x86_64 emulator, launched and checked across all seven destinations, the navigation drawer, light/dark themes, accent switching, pairing-code creation, and the foreground service.
- **UI-driven internet transfer:** picked `hello-nerf.txt` from the Android document picker, created a real `NERF4-INVITE-1` invitation through STUN, accepted it with the Windows host-bridge peer, pasted the `NERF4-RESPONSE-1` code into the Compose field, pressed **Connect & send**, and the Windows peer received `hello-nerf.txt` with SHA-256 `656575b384c457ccfd0857e979ff33cc7c9eb9529bcbc9f3a08dd5534a691339`. The completed transfer then appeared on the Windows-matched Transfers and History screens.
- The JNI crate and Rust core were not modified in this redesign; the earlier 55 Rust tests and 2 Android instrumentation tests (`NativeCoreTest`) remain the core/JNI verification record. The Android UI is Kotlin/Compose-only.

## Source layout

| File | Purpose |
| --- | --- |
| `android/app/src/main/java/com/nerf/transfer/MainActivity.kt` | Activity, app state, drawer shell, document pickers, staging and actions |
| `NerfTheme.kt` | Colours, light/dark palettes, five accents, type scale |
| `NerfIcons.kt` | Local line-icon set drawn in Compose Canvas (no extra dependencies) |
| `NerfComponents.kt` | Cards, pills, buttons, text fields, segmented control, settings groups, code panel, orbit art |
| `NerfShell.kt` | Top bar and navigation drawer |
| `NerfHomeSend.kt`, `NerfInternetReceive.kt`, `NerfTransfersHistory.kt`, `NerfSettings.kt` | The seven Windows-matching screens |
| `NerfModels.kt` | Snapshot parsing models and formatting helpers |
