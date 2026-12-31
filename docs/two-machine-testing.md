# Two-PC Testing Guide (Stages 3–4)

Use this guide to validate Nerf 0.5.0 on two physical Windows PCs. The automated suite already covers two independent Nerf cores and the app ↔ headless-peer path on one PC, including pairing, pause/resume, interruption resume, restart, and direct internet P2P through a mock STUN responder; this checklist covers the things only real machines and real networks can prove: cross-host discovery, Windows Firewall, real Wi-Fi/Ethernet behavior, sustained transfer performance, physical pairing/resume, and **real internet NAT traversal**. Sections 1–6 cover the core LAN transfer path; **section 8 lists the Stage 3 checks**; **section 9 lists the Stage 4 internet checks** (two different networks required).

> **Version requirement:** v0.5.0 uses protocol v2 (unchanged from v0.4.0). Both PCs must run the same build — a 0.2.0 build will not interoperate, and 0.3.0 does not include the Internet page/internet commands. The `nerf-desktop.exe` inside the 0.5.0 NSIS/MSI installer is identical to the standalone exe.

## 0. What you need

- Two 64-bit Windows 10/11 PCs with the **same Nerf build** (`nerf-desktop.exe`, version 0.5.0) and WebView2 Runtime (preinstalled on Windows 11 — or installed by the bundled bootstrapper).
- Both PCs on the **same LAN**: same router/switch, or the same hotspot. Avoid guest Wi-Fi/AP isolation networks.
- For the cleanest run, temporarily disconnect VPNs on both PCs and use a **Private** network profile for the LAN adapter.
- Administrator access on both PCs (for firewall rules and network profile).
- No internet connection is required for any test. For the offline test you will deliberately remove internet access while keeping the LAN alive.

> Use a wired Ethernet connection for the throughput test if possible. Repeat one transfer over Wi-Fi so both paths are covered.

## 1. Put the same build on both PCs

On the development PC (already built):

```powershell
cd <repository root>   # the folder containing Cargo.toml, desktop, android, core
Get-Item .\target\release\nerf-desktop.exe | Select-Object FullName,Length,LastWriteTime
Get-FileHash .\target\release\nerf-desktop.exe -Algorithm SHA256
```

Copy **only** `target\release\nerf-desktop.exe` (for example to `C:\Tools\Nerf\nerf-desktop.exe` on both PCs). It is a self-contained executable with the frontend embedded; do not copy `target\`, `node_modules`, or source folders.

On both PCs:

```powershell
New-Item -ItemType Directory -Force C:\Tools\Nerf | Out-Null
# Copy nerf-desktop.exe into C:\Tools\Nerf here (USB, share, etc.)
Get-FileHash C:\Tools\Nerf\nerf-desktop.exe -Algorithm SHA256
Test-Path C:\Tools\Nerf\nerf-desktop.exe
```

- The SHA-256 hashes must match on both PCs and match the development build.
- If the file came from the internet, Windows may mark it as blocked: `Unblock-File C:\Tools\Nerf\nerf-desktop.exe`.
- This preview is unsigned. If SmartScreen appears, choose **More info → Run anyway**.

If you prefer to build on each PC instead of copying the exe, copy the whole repository and follow the README build commands (Rust, Node, VS Build Tools required).

## 2. Prepare the network and firewall on BOTH PCs

Run these in an **elevated PowerShell** on each PC. Replace `Wi-Fi` with the actual LAN adapter alias (`Ethernet`, `Wi-Fi`, etc.); find it with the first command.

```powershell
Get-NetConnectionProfile | Format-Table Name,InterfaceAlias,NetworkCategory
Get-NetIPAddress -AddressFamily IPv4 |
  Where-Object { $_.IPAddress -notlike '127.*' -and $_.IPAddress -notlike '169.254.*' } |
  Select-Object InterfaceAlias,IPAddress,PrefixLength
```

Both PCs must have addresses in the same subnet (for example `192.168.1.20/24` and `192.168.1.21/24`).

### Set the LAN profile to Private

```powershell
# Replace with the real adapter alias shown above
Set-NetConnectionProfile -InterfaceAlias "Wi-Fi" -NetworkCategory Private
Get-NetConnectionProfile | Format-Table Name,InterfaceAlias,NetworkCategory
```

Or use **Settings → Network & internet → Wi-Fi/Ethernet → network properties → Network profile type → Private**.

### Allow Nerf through Windows Firewall (Private profile only)

```powershell
$nerf = "C:\Tools\Nerf\nerf-desktop.exe"   # exact path where you run the exe

Remove-NetFirewallRule -DisplayName "Nerf LAN UDP","Nerf LAN TCP","Nerf mDNS" -ErrorAction SilentlyContinue

New-NetFirewallRule -DisplayName "Nerf LAN UDP" `
  -Direction Inbound -Action Allow -Profile Private -RemoteAddress LocalSubnet `
  -Program $nerf -Protocol UDP -LocalPort 47474-47537

New-NetFirewallRule -DisplayName "Nerf LAN TCP" `
  -Direction Inbound -Action Allow -Profile Private -RemoteAddress LocalSubnet `
  -Program $nerf -Protocol TCP -LocalPort 47474-47537

New-NetFirewallRule -DisplayName "Nerf mDNS" `
  -Direction Inbound -Action Allow -Profile Private -RemoteAddress LocalSubnet `
  -Program $nerf -Protocol UDP -LocalPort 5353

Get-NetFirewallRule -DisplayName "Nerf*" | Select-Object DisplayName,Enabled,Direction,Action,Profile
```

Ports explained:

| Purpose | Protocol | Port |
| --- | --- | --- |
| Nerf QUIC (primary) | UDP | 47474 (next free up to 47537) |
| Nerf TCP fallback | TCP | same chosen port |
| mDNS discovery | UDP multicast + unicast replies | 5353 |

Nerf picks the first free port in `47474–47537` for **both** UDP and TCP and advertises the chosen port through mDNS, so the firewall rule covers the whole range. The **port** shown on Home / Settings → Network tells you which one this instance uses.

If you prefer not to run firewall commands, simply start a transfer and choose **Allow** when Windows Firewall prompts on Private networks. The explicit rules above make the test deterministic and avoid missed prompts.

### Basic connectivity checks

```powershell
# Replace 192.168.1.21 with the other PC's IPv4 address
Test-Connection 192.168.1.21 -Count 2
Test-NetConnection 192.168.1.21 -Port 47474    # only succeeds while Nerf is running on the other PC
```

If ping fails, the PCs are not on the same reachable network or a firewall/AP-isolation rule blocks them. Resolve that before testing Nerf.

## 3. Start Nerf on both PCs

1. Launch `C:\Tools\Nerf\nerf-desktop.exe` on both PCs.
2. In **Settings → Device**, give each PC a distinct, recognizable name (for example `Office-PC` and `Studio-Laptop`) and click **Save**.
3. In **Settings → Network**, confirm both **Discover nearby devices** and **Allow TCP fallback** are on. Note the port shown in the footer.
4. On **Home**, both should show **Direct LAN ready · port 47474** (or the next free port).
5. Within about 5–10 seconds each Home screen should list the other PC under **Nearby devices**, with OS, **Available**, and **QUIC / TCP** chips.

If they do not see each other, use the troubleshooting section below before continuing.

### Optional: capture logs while testing

The release exe is a GUI app. For diagnostics, start it from PowerShell with redirected logging and a debug-level filter:

```powershell
$nerf = "C:\Tools\Nerf\nerf-desktop.exe"
$env:RUST_LOG = "nerf_core=debug,nerf_desktop_lib=debug"
Start-Process -FilePath $nerf -RedirectStandardError "$env:USERPROFILE\Desktop\nerf-stderr.log" -RedirectStandardOutput "$env:USERPROFILE\Desktop\nerf-stdout.log"
```

If the logs are empty on your Windows build, use the console-subsystem debug executable (`target\debug\nerf-desktop.exe`) from a terminal:

```powershell
$env:RUST_LOG = "nerf_core=debug,nerf_desktop_lib=debug"
.\target\debug\nerf-desktop.exe
```

Logs contain device IDs and connection diagnostics, never private keys or file contents. Do not send the `%APPDATA%\com.nerf.transfer\security` folder.

## 4. Test matrix

Record each result, the transport shown on the transfer card, and anything unexpected. Run each direction (A→B and B→A) at least once.

| # | Test | Steps | Expected |
| --- | --- | --- | --- |
| 1 | Discovery | Start Nerf on both PCs, Private network, firewall rules applied | Each Home lists the other within ~10 s |
| 2 | Basic send/receive | A: Send → add a few files → pick B → Send. B: Receive → inspect request → **Accept & save** | Request shows A's device name, item names, counts and total. Before acceptance nothing exists in B's download folder. After acceptance the card reaches Completed, QUIC, 100%; hashes match. |
| 3 | Decline | A sends a file; B clicks **Decline** | A shows **Declined** with the recipient-declined message; no file is written on B. |
| 4 | Folder + edge names | Send a folder with nested files, an **empty folder**, spaces, dashes, and non-ASCII names (e.g. `café`) | Structure matches; empty folder exists; SHA-256 values match; empty folder/file counts match. |
| 5 | Duplicate names | Send the same file/folder name twice and accept both | Existing files remain untouched; second copy is saved with ` (1)` suffix (e.g. `Report (1).pdf`). |
| 6 | Large file | Send a real large file (1 GB+, or generate one; see below); watch Transfers | Speed and ETA update; UI stays responsive; memory does not grow with file size; Completed only after verification; hashes match. |
| 7 | Cancel | Start a large transfer; click **Cancel transfer** after it is Sending/Receiving | Both sides end **Canceled**; no file and no `.nerf-*.part` temp files remain in the receiver's download folder. Test canceling from both sender and receiver. |
| 8 | TCP fallback | On the **receiver** PC add the temporary UDP block rule below, then send a file | QUIC attempts fail; transfer completes using **TCP fallback** (extra few seconds for QUIC timeout). Remove the block rule after. |
| 9 | Discovery toggle | Turn **Discover nearby devices** off on B | B disappears from A's Home; B's own Home shows discovery off. Turn it on; both see each other again. |
| 10 | TCP fallback toggle | Turn **Allow TCP fallback** off on A and send while QUIC is blocked | Fails cleanly with a connection message (it must not silently relay). Turn it back on. |
| 11 | Offline | Disconnect internet while keeping both PCs on the same LAN (unplug router WAN/uplink, or use an isolated router/hotspot with no data). Confirm a browser has no internet. Repeat test 2. | Discovery and transfer still work with no internet. |
| 12 | Network interruption | Start a large transfer (hundreds of MB), then disable Wi-Fi/unplug the cable on one PC mid-transfer | Transfer ends **Failed**; the sender card shows **Retry transfer**, the receiver card shows **Discard partial files**, and no final file is visible yet (only hidden `.nerf-*.part`). Restore the network; click **Retry transfer** on the sender. It reconnects and completes; bytes at the receiver match the source, and the file appears only after completion. |
| 13 | History | After tests 2, 3, 8: open **History** on both PCs | Sent/received records show peer, date, size, status, method. **Open folder** opens the received location; **Send again** on a completed send re-stages the original paths. |
| 14 | Second run / persistence | Close and reopen Nerf; rename device; change appearance/network toggles | Identity and settings persist; history persists; in-session Transfers list is empty on restart. |
| 15 | Traffic visibility (optional) | Capture on the LAN adapter with Wireshark while sending | mDNS UDP 5353 discovery; QUIC (UDP 47474/47505 etc.) file transfer; with UDP blocked, TCP TLS handshake/data on the same port. No traffic to any cloud endpoint. |

### Generate a large test file (optional)

```powershell
# 1 GB file of zeros; reading it still exercises the full data path
$path = "$env:USERPROFILE\Desktop\nerf-1gb-test.bin"
$fs = [System.IO.File]::Create($path)
$fs.SetLength(1GB)
$fs.Close()
Get-FileHash $path -Algorithm SHA256
```

Free disk space on the receiver before testing large files.

### Compare sender and receiver hashes

```powershell
Get-FileHash "C:\path\to\source\file.bin" -Algorithm SHA256
Get-FileHash "$env:USERPROFILE\Downloads\Nerf\file.bin" -Algorithm SHA256
```

For folders, compare every matching file and confirm empty directories exist.

### Force the TCP fallback test

Run on the **receiving** PC in elevated PowerShell:

```powershell
New-NetFirewallRule -DisplayName "Nerf TEST Block QUIC" `
  -Direction Inbound -Action Block -Profile Private -Protocol UDP -LocalPort 47474-47537

# Now send from the other PC. The transfer card should show "TCP fallback".
# Remove the temporary block rule afterwards:
Remove-NetFirewallRule -DisplayName "Nerf TEST Block QUIC"
```

Block rules take precedence over allow rules. This blocks only Nerf's UDP data ports, not TCP or mDNS, so discovery still works and the TCP fallback path is exercised. Remove the rule immediately after the test.

### Verify listeners and the chosen port

```powershell
Get-NetUDPEndpoint -ErrorAction SilentlyContinue |
  Where-Object { $_.LocalPort -ge 47474 -and $_.LocalPort -le 47537 } |
  Select-Object LocalAddress,LocalPort,OwningProcess

Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue |
  Where-Object { $_.LocalPort -ge 47474 -and $_.LocalPort -le 47537 } |
  Select-Object LocalAddress,LocalPort,OwningProcess
```

The same port should appear for UDP and TCP, matching the Home/Settings display.

## 5. Troubleshooting

| Symptom | Check |
| --- | --- |
| PCs do not appear on Home | Both on the same subnet and Private profile; firewall rules applied for the **exact exe path** (if you moved/renamed the exe, re-create rules); VPN disconnected; guest Wi-Fi/AP isolation disabled; multicast/mDNS not blocked by router; both PCs show "Direct LAN ready"; both running v0.5.0 (protocol v2). |
| Device appears but send fails immediately | Confirm `Test-NetConnection <other-ip> -Port <port>` succeeds (TCP) while Nerf runs; verify UDP rules; check firewall profile; try the TCP fallback test. The UI error message states the reason. |
| Direct LAN ready shows port 47475/47476 | Normal: another process used 47474 (or a previous test instance was still bound). The firewall rule covers 47474–47537; mDNS advertises the chosen port. |
| Device disappears after a while | Make sure the PC did not sleep or switch networks/VPN; Wi-Fi roaming can change addresses. Restart Nerf or toggle discovery. Stage 2 does not auto-refresh interface changes. |
| QUIC fails, TCP works | Network blocks UDP or Windows Firewall rule is missing. This is the expected use case for TCP fallback. |
| Both QUIC and TCP fail | Firewall rules, AP client isolation, or different subnets. Nerf never falls back to a relay by design. |
| Sender was killed while receiver was deciding | The request card can stay until its 180 s expiry (documented Stage 2 limitation). Decline it or wait. |
| Canceled/failed transfer left files | Check `Get-ChildItem -Force "$env:USERPROFILE\Downloads\Nerf"` for `.nerf-*.part`. Normal cancel and fatal failures remove them; a network interruption keeps them so Retry can resume, and **Discard partial files** removes them. A hard crash/power loss can leave temp files. |

Useful diagnostics:

```powershell
Get-NetFirewallRule -DisplayName "Nerf*" | Select-Object DisplayName,Enabled,Direction,Action,Profile
Get-NetFirewallRule -DisplayName "Nerf*" | Get-NetFirewallPortFilter | Select-Object Protocol,LocalPort
Get-Content "$env:APPDATA\com.nerf.transfer\config.json"
```

If you need to reset Nerf's state on a test PC, close Nerf and remove `%APPDATA%\com.nerf.transfer\config.json` and `history.json`; do not delete `security\device-identity.bin` unless you intend to create a new device identity.

## 6. Cleanup after testing

```powershell
# Elevated PowerShell on each PC, if you added temporary test rules
Remove-NetFirewallRule -DisplayName "Nerf TEST Block QUIC" -ErrorAction SilentlyContinue
# Optional: remove the Nerf allow rules too
Remove-NetFirewallRule -DisplayName "Nerf LAN UDP","Nerf LAN TCP","Nerf mDNS" -ErrorAction SilentlyContinue
```

You do not need to remove the allow rules if you want to keep testing; remove them if this was a temporary test machine.

## 7. What to record and send back

For each test, record:

- PC names, Windows versions, network type (Ethernet / Wi-Fi / hotspot), and link speed if known;
- transport shown on the card (`QUIC` or `TCP fallback`), file size, elapsed time, and speed for large files;
- screenshots of any failed or declined states;
- `nerf-stderr.log` if logging was enabled;
- whether the failure is discovery, connection, approval, or verification.

Do **not** send `%APPDATA%\com.nerf.transfer\security\device-identity.bin`. `config.json`, `history.json`, `trusted_devices.json`, `sender_resumes.json`, and `receive_sessions.json` are local and safe to share if needed.

## 8. Stage 3 checks (pairing, trust, pause/resume, interruption)

Run these after both PCs see each other on Home. Record pass/fail and screenshots in the Stage 3 validation table (`docs/stage-3-validation.md`).

### 8.1 Pair the two PCs

1. On **PC A**: **Settings → Pairing → Create pairing code**. A code like `ABCD-EFGH`, a QR code, and a 5:00 countdown appear.
2. On **PC B**: **Settings → Pairing**, choose **PC A** under "Nearby PC to pair with". First enter a **wrong** code → expect an inline "didn't match" error and no trusted device on either PC.
3. Enter the real code from PC A → expect "Paired with <PC A>" toast on PC B, the invite disappears on PC A, and **both** PCs list each other under **Trusted devices**.
4. Confirm **Trusted** badges appear on Home and in the Send recipient list on both PCs.
5. Lockout check (optional): create a new code on PC A and enter wrong codes 5 times from PC B. The invite on PC A must disappear and the correct code must no longer work; create a fresh code and re-pair.

### 8.2 Trusted transfers skip approval

1. From PC A, send a small file + a large folder to PC B. Because PC B trusts PC A, no request card should appear on PC B; the transfer should go straight to Receiving/Sending and finish.
2. Verify PC B's file/folder contents and sizes.
3. Repeat from PC B → PC A. Confirm no approval card appears on PC A.

### 8.3 Pause and resume from each side

Use a large file (≥ 500 MB) sent from PC A to PC B.

| Step | Action | Expected |
| --- | --- | --- |
| 1 | While Sending, click **Pause** on PC A | Both cards show **Paused**; PC A says "Paused. No data is moving until you resume."; PC B says "Paused by <PC A>"; PC A shows **Resume**, PC B does not. Bytes stop changing on both. |
| 2 | Wait 10–20 s, click **Resume** on PC A | Both return to Sending/Receiving; transfer continues and completes; bytes match. |
| 3 | Start another large transfer; on PC B (receiver) click **Pause** | Both show Paused; PC A says "Paused by <PC B>" and has **Resume**, **Cancel**; PC B has **Resume**, **Cancel**. |
| 4 | On PC A try to resume (should not be possible; only PC B shows Resume) | PC B clicks **Resume** → both return to transferring and complete. |
| 5 | Start a third transfer, pause it on either side, then click **Cancel transfer** while paused | Both sides end **Canceled**; no `.nerf-*.part` or final file remains on PC B; `.nerf-*.part` left from earlier tests are absent. |

### 8.4 Interruption and Retry from verified chunks

1. Start sending a large file (≥ 500 MB) from PC A to PC B.
2. After it has transferred at least ~10% (watch bytes), break the network on one PC (turn Wi-Fi off, unplug Ethernet, or disable the adapter). Do **not** close Nerf.
3. Expect both cards to become **Failed** within roughly 15–30 s (connection interruption). PC A shows **Retry transfer**; PC B shows **Discard partial files**. On PC B's download folder, the final file must **not** exist; hidden `.nerf-*.part` file(s) may exist.
4. Restore the network and wait for both PCs to see each other again (Home / Send).
5. Click **Retry transfer** on PC A (Transfers or History). Expect it to reconnect and complete without re-asking for approval (if PC B still holds the partial session) and without transferring the whole file again; verify the received file's size and SHA-256 match the source (`Get-FileHash`).
6. Repeat an interruption, but this time click **Discard partial files** on PC B instead of Retry. Expect the `.nerf-*.part` file(s) to disappear and Retry to no longer be offered on PC B; the sender's Retry would then start a fresh transfer from zero.

### 8.5 History and removal

1. **History** on both PCs should show the completed sends/receives and the failed-then-completed interruption (no duplicate failed row after a successful retry).
2. On PC B: **Settings → Trusted devices → Remove** PC A. Send again from PC A; PC B must now show the approval prompt on Receive. Decline it and confirm PC A shows **Declined**.
3. Pair the PCs again if you want to keep them trusted.

## 9. Stage 4 checks — direct internet P2P (different networks)

These checks require the two PCs to be on **different internet connections** (for example PC A on home Wi-Fi/Ethernet and PC B on a phone hotspot or a second router). Both need outbound internet access and outbound UDP. No port forwarding is required for the normal case; no VPN should be active. Default STUN servers are `stun.l.google.com:19302` and `stun.cloudflare.com:3478`; to use your own, set `NERF_STUN_SERVERS=host:port,host:port` for Nerf on both PCs before launching.

| # | Step | Expected |
| --- | --- | --- |
| 1 | On PC A open **Internet**, add one small file and one larger file (≥ 100 MB), click **Create invitation**. | Code appears with an "Invitation code" box and a "Public address found via STUN: <your public ip:port>" note. Copy the code and send it to PC B by email/chat/etc. |
| 2 | On PC B open **Internet**, paste the invitation under **Receive an invitation**, click **Accept invitation**. | A response code appears with "Waiting for the other PC to connect…". Copy the response code back to PC A. |
| 3 | On PC A paste the response under **Step 2 · Response code from the other PC**, click **Connect & send**. | PC A navigates to Transfers and shows Connecting → Sending with **Internet** and **QUIC** badges (or a clear "Couldn't establish a direct internet connection…" failure — see step 8). PC B receives the request on **Receive** unless paired/trusted. |
| 4 | On PC B accept the request (or observe auto-accept if paired). | Transfer completes on both PCs; files appear in the download folder; compare SHA-256 (`Get-FileHash`) of every file with the source. PC B's joining panel disappears after the transfer ends. |
| 5 | Reverse direction: PC B creates an invitation with files, PC A accepts and returns the response, PC B completes. | Same result in the other direction; Transfers/History show the **Internet** badge on both PCs. |
| 6 | Pair the PCs first over LAN (section 8.1), then repeat steps 1–4 across the two networks. | The receiving PC saves the files **without any approval request**; the sender sees completion. |
| 7 | Interruption / network change: start a large internet transfer (≥ 200 MB), then mid-transfer switch one PC to another network (e.g., Wi-Fi → hotspot) or briefly disable its network adapter. | Both sides end **Failed**; PC A offers **Resume via invitation**; PC B offers **Discard partial files**; PC B's final file is not visible (only hidden `.nerf-*.part`). On PC A open **Internet → Resume an interrupted internet transfer → Create resume invitation**, exchange the new invitation/response with PC B (PC B pastes the new invitation and returns a new response), click **Connect & send**. It completes; verify hashes. If PC B discarded partial files first, the resumed transfer re-sends from zero after approval. |
| 8 | Blocked network (optional): try from a network that blocks outbound UDP or is behind strict/symmetric NAT on both sides. | Transfer ends Failed with the message "Couldn't establish a direct internet connection… Nerf doesn't relay through a server." No files are sent; no relay or cloud fallback exists. |
| 9 | Negative UI: paste garbage or a response code where an invitation is expected, or wait past 10 minutes for a code to expire. | Inline validation error (wrong kind / damaged / expired / different invitation); no connection is attempted and no trust/transfer state is created. |

Record pass/fail, network types/carriers, public STUN used, transfer timings, and any error text for the pending table in `docs/stage-4-validation.md`.

## Related documents

- [Stage 4 validation record](stage-4-validation.md)
- [Stage 3 validation record](stage-3-validation.md)
- [Stage 2 validation record](stage-2-validation.md)
- [Networking requirements and limitations](networking-requirements.md)
- [Architecture](../ARCHITECTURE.md)
