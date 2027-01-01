# Android app — the Windows design, adapted for a phone

The Android shell is a native Kotlin + Jetpack Compose app over the shared Rust core (`android/nerf-android`). In 1.0.0 its interface was rebuilt to match the Windows app rather than keeping the earlier three-tab layout.

## What carries over from Windows

| Windows | Android |
| --- | --- |
| Left sidebar: Home, Send, Internet, Receive, Transfers, History, Settings + device footer | Slide-out navigation drawer with the same seven destinations, the same order and icons, the same footer device card, and badges for incoming requests / active transfers |
| Frameless title bar with the Nerf mark, wordmark and `Nerf 1.0.0 · Direct transfer` pill | Top bar with menu button, the Translucent Glass Portal mark, wordmark and the same version pill, edge-to-edge under the status bar |
| Home hero (“Share files, beautifully.”), nearby devices, this device, recent transfers | Same hero + animated orbital illustration, nearby devices (Available / Trusted badges, method chips, Send button), this-device identity card, recent transfers |
| Send: recipient picker with accent selection state, staged file list, primary send button | Recipient cards with the same selected state, a **Quick share** row (Media, Text, App, Folder, Paste) plus generic file picker feeding a staged list (original file names preserved), remove / clear, send button with hints |
| Internet: outgoing invitation (Step 1 code, STUN address, Step 2 response paste), joining response state, resume list | Same cards, code panel with copy + countdown, multi-line monospace inputs, resume interrupted internet sends |
| Receive: request cards with sender, summary, item list, save path, Decline / Accept & save; waiting state | Same request cards over live incoming-request snapshots, waiting state with listening port, saved-files list |
| Transfers: All / Active / Finished segments, progress cards, state glyph, status + route/method pills, pause/resume/cancel/retry/discard/resume-via-invitation | Same segmented filters and cards wired to the same JNI actions; “Resume via invitation” jumps to Internet |
| History: All / Sent / Received segments, transfer cards with date/size/files, Send again | Same filters and cards; “Send again” re-stages original files that still exist on the phone and opens Send |
| Settings: Appearance (theme, accent, reduce motion), Network, Pairing, Trusted devices, Device, About | Same groups and copy, all functional: theme (System / Light / Dark), five accent colours (Blue, Violet, Rose, Orange, Graphite), network toggles, pairing code + nearby pairing dialog, trusted devices, device name, download folder, identity, About |
| Design tokens: `#F5F5F7` canvas, white cards with hairline borders and soft shadows, `#007AFF` blue accent, SF-like type scale, pills, capsule buttons, monospace code panels | Same palette, radii, borders, shadows, typography hierarchy, button and pill styles via a Compose `NerfTheme` mirroring `desktop/src/styles/index.css`; dark theme and accent colours switch live and persist through the shared core settings |

The Windows **Updates** section is mirrored on Android: both platforms read the same `settings.updates.feedUrl` and the same static `latest.json` feed (with an `android` entry alongside `platforms.windows-x86_64`). Android verifies the APK's SHA-256, size, package id, version name and signing certificate, then hands it to Android's system installer. See [Updater](#updater) below. Windows QR pairing render remains desktop-only; Android shows the 8-character code and accepts manual pairing with a nearby PC.

## Orbital motion

The orbital illustration (`OrbitArt` in `NerfComponents.kt`) appears in three places: the Home hero with the Translucent Glass Portal mark in the middle, and the **Nearby devices** and **Receive files** waiting empty states with a beacon in the middle. It is animated with Compose `rememberInfiniteTransition`:

- a 17 s orbiting scanner arc on the outer ring (a bright 46° head with a softer 22° tail) and a matching orbiting particle;
- a 28 s counter-rotating dashed ring with its own drifting particle, plus a particle on the inner ring;
- a 2.2 s breathing pulse on the centre beacon (or on the logo halo and subtle logo scale in the Home hero);
- two expanding sonar-style ripples every 3.4 s from the centre beacon, or soft ripples behind the hero logo.

All timings are drawn from the palette (`LocalNerfColors`), so light/dark themes and the five accents apply automatically. **Settings → Appearance → Reduce motion** is provided through `LocalNerfReduceMotion`; when it is on, the transitions are not created at all and the illustration renders in a calm static state (rings, scanner arc at rest, particles, beacon and halo without pulsing or ripples).

## Quick share (Send)

The Send screen starts with five one-tap content sources, all feeding the same staged list:

- **Media** — the Android system photo picker (`PickMultipleVisualMedia`, photos and videos, up to 20 at a time). Chosen items are copied into private staging with a sensible `Photo …`/`Video …` name and extension when the picker doesn't provide one; they show a photo/video icon and label.
- **Text** — a small editor with **Paste clipboard** and **Stage text**. Text is written as a UTF-8 `.txt` file (`Text YYYY-MM-DD HH-mm.txt`, or `Pasted text …txt`), so the receiving PC or phone can open it in any text viewer.
- **App** — lists launchable installed apps with their real icon, name, package and version. Choosing one copies its base APK into staging (`<App>-<version>.apk`, e.g. `Files-15.apk`); split-APK caveat is shown in the dialog.
- **Folder** — the Android folder picker (`OpenDocumentTree`). The chosen tree is copied recursively into staging (nested files, subfolders and empty folders preserved) and summarised by total size.
- **Paste** — highlighted direct action that reads plain/rich text from the system clipboard, trims trailing whitespace, and immediately stages it as `Pasted text YYYY-MM-DD HH-mm.txt`. If the clipboard has no text, a snackbar says so. (Android 13+ also shows the system "pasted from your clipboard" confirmation.)

Staged items keep their type glyph and label (Text / Photo / Video / Folder / App · APK / staged) and can be mixed freely before sending. Staged copies live under the app's private `files/outbox/stage-*` directories, so the Rust core can read them throughout the transfer; abandoned copies older than a week are pruned at launch, and removing an item before sending deletes it immediately. Media/apps/folders/text are transferred by the same core `sendFiles` path (folders are walked recursively by `nerf-core`; the recipient's verified workspace and resume logic apply unchanged).

## Updater

**Settings → Updates** gives Android a built-in updater that shares the Windows feed setting and static-feed model (feed format and publishing steps are in [update-feed.md](update-feed.md)):

- **Update feed URL** — saves a `latest.json` URL through the shared `settings.updates.feedUrl` (validated by `nerf-core`: HTTPS, or loopback HTTP for local tests). Clearing the field removes the feed.
- **Current version** — shows the installed Android `versionName`; **Check for updates** downloads the feed (15 s timeout, 256 KB cap), reads the `android` entry (`version`, `url`, required `sha256`, optional `size`, notes/pub_date with top-level fallbacks), and compares dotted versions. Equal/older versions show “Nerf <version> is up to date.”
- **Update card** — when a newer release exists, shows version, current version, release date and notes, plus **Download & install**. Download runs on the IO pool with live progress (byte counter and progress bar, 300 MB cap, 60 s read timeout) into `cacheDir/updates`.
- **Verification before install** — the downloaded file must match the feed's optional `size` and required SHA-256; `PackageManager.getPackageArchiveInfo` must report the same package (`com.nerf.transfer`), the feed's `versionName`, and the **same signing certificate as the installed app** (API 28+ signing info, legacy signatures below). Any failure deletes the partial file and shows the reason; nothing is handed to the installer.
- **Installer handoff** — verified APKs live in `cacheDir/updates` and are shared through a non-exported `FileProvider` (`com.nerf.transfer.updates`, `res/xml/update_paths.xml`). If “Install unknown apps” is not yet allowed, the first tap opens Android's `ACTION_MANAGE_UNKNOWN_APP_SOURCES` screen; after allowing it, the state keeps the verified APK and a second tap **Install update** opens the system package installer (`ACTION_VIEW` + `application/vnd.android.package-archive`). The user confirms **Update** in Android's dialog, and the app relaunches at the new version.
- Permissions/manifest: `REQUEST_INSTALL_PACKAGES` plus the `FileProvider` above. No delta updates, no silent install, and no background polling.

## Screenshots (Android 15 / API 35 emulator, debug and release builds)

| | |
| --- | --- |
| ![Home](screenshots/android-home.png) | ![Home — this device and recent transfers](screenshots/android-home-recent.png) |
| ![Send — Quick share](screenshots/android-send.png) | ![Send with pasted text, photo, folder and app staged](screenshots/android-send-staged.png) |
| ![Internet transfer](screenshots/android-internet.png) | ![Receive](screenshots/android-receive.png) |
| ![Transfers with a completed internet transfer](screenshots/android-transfers.png) | ![History](screenshots/android-history.png) |
| ![Settings](screenshots/android-settings.png) | ![Pairing code in Settings](screenshots/android-settings-pairing.png) |
| ![Updates — 1.0.1 available from a local loopback feed](screenshots/android-updates.png) | ![Dark theme](screenshots/android-dark-home.png) |

The Transfers/History screenshots are from a real Android→Windows internet-P2P transfer (`hello-nerf.txt`, 34 bytes, SHA-256 verified by the Windows peer) driven through the Android UI itself.

## Verification

- Built `assembleRelease`, signed with the project release keystore (`CN=Nerf`), installed cleanly on the API 35 x86_64 emulator, launched and checked across all seven destinations, the navigation drawer, light/dark themes, accent switching, pairing-code creation, and the foreground service.
- **Orbital animation checks (API 35 emulator):** two screencaps taken 2–3 s apart were diffed in the illustration region. Home hero changed by 2,480–3,404 pixels and Nearby devices by 2,516–2,566 (debug build), and Receive by 2,474; on the final release APK the Home hero changed by 3,404 and Nearby devices by 2,516. With **Settings → Appearance → Reduce motion** switched on, the Receive illustration changed by 0 pixels and a settled Home screen changed by 0 pixels in both illustration regions (debug and release builds). The animated build's Home, Receive and Dark Home captures replace the earlier static-art screenshots (`docs/screenshots/android-home.png`, `android-receive.png`, `android-dark-home.png`).
- **UI-driven internet transfer:** picked `hello-nerf.txt` from the Android document picker, created a real `NERF4-INVITE-1` invitation through STUN, accepted it with the Windows host-bridge peer, pasted the `NERF4-RESPONSE-1` code into the Compose field, pressed **Connect & send**, and the Windows peer received `hello-nerf.txt` with SHA-256 `656575b384c457ccfd0857e979ff33cc7c9eb9529bcbc9f3a08dd5534a691339`. The completed transfer then appeared on the Windows-matched Transfers and History screens.
- **Quick share checks (API 35 emulator):** copied text in the Text editor, closed it, and pressed **Paste** — `Pasted text 2027-01-01 00-46.txt` (25 B) appeared in staging; picked `NerfPhoto.png` from the system photo picker (staged as a Photo, 4.03 KB); picked `NerfShareFolder` with the folder picker and confirmed `NerfShareFolder/readme.txt` + `NerfShareFolder/notes/plan.txt` were copied under `files/outbox/stage-*` (72 B); picked **Files** in the app picker and staged a real `Files-15.apk` (6.45 MB). All four types appeared together in **Ready to send** (4 items · 6.45 MB) with distinct icons and labels. Staged files are kept on disk for the core transfer and pruned after a week.
- **In-app updater E2E (1.0.0 → 1.0.1):** installed the signed 1.0.0 release APK (versionCode 10) on the API 35 emulator, set up a local loopback feed via `adb reverse tcp:8787 tcp:8787` with a real 1.0.1 test APK (versionCode 11, signed with the same release keystore, SHA-256 `17fcc5f2…`), saved `http://127.0.0.1:8787/latest.json` in **Settings → Updates**, and tapped **Check for updates** → the card showed **Nerf 1.0.1 is available** with notes. **Download & install** fetched the 20,329,916-byte APK (feed server logged `200 latest.json` and `200 nerf-android-1.0.1-test.apk`), verified size/SHA-256/package/version/signing certificate, and opened Android's *Install unknown apps* screen for Nerf. After enabling it and returning, **Install update** opened the system installer (“Do you want to update this app?”); confirming **Update** installed the package (`adb dumpsys package com.nerf.transfer`: `versionCode=11`, `versionName=1.0.1`). Relaunching and checking the same feed reported **Nerf 1.0.1 is up to date.** The test release bump touched only `android/app/build.gradle.kts` (versionCode 11 / versionName 1.0.1); official releases bump the Rust workspace version alongside Android so About/pill match.
- The JNI crate and Rust core were not modified in this redesign; the earlier 55 Rust tests and 2 Android instrumentation tests (`NativeCoreTest`) remain the core/JNI verification record. The Android UI is Kotlin/Compose-only.

## Source layout

| File | Purpose |
| --- | --- |
| `android/app/src/main/java/com/nerf/transfer/MainActivity.kt` | Activity, app state, drawer shell, document pickers, staging and actions |
| `NerfTheme.kt` | Colours, light/dark palettes, five accents, type scale, `LocalNerfColors`, `LocalNerfReduceMotion` |
| `NerfIcons.kt` | Local line-icon set drawn in Compose Canvas (no extra dependencies) |
| `NerfComponents.kt` | Cards, pills, buttons, text fields, segmented control, settings groups, code panel, orbit art |
| `NerfShell.kt` | Top bar and navigation drawer |
| `NerfHomeSend.kt`, `NerfInternetReceive.kt`, `NerfTransfersHistory.kt`, `NerfSettings.kt` | The seven Windows-matching screens |
| `NerfModels.kt` | Snapshot parsing models and formatting helpers |
| `NerfUpdater.kt` | Android in-app updater: feed fetch/parse, version compare, download with progress, SHA-256 + signing-certificate verification, installer handoff |
