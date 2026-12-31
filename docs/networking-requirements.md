# Networking Requirements and Limitations

**Status:** Stage 5 (v0.5.0) ships the Stage 4 networking design unchanged over **protocol v2**: offline LAN discovery, transfer, pause/resume, verified-chunk resume, pairing and trusted devices, **plus direct internet P2P** over STUN + UDP hole punching with manually exchanged, signed, metadata-only connection codes. No relay or cloud content path exists. Stage 5 adds packaging and accessibility work only; network requirements are identical to 0.4.0. Use the same build (v0.5.0) on both PCs; protocol v2 does not interoperate with Stage 2 (v0.2.0).

## 1. Governing rules

- File contents travel only over a direct, mutually authenticated, encrypted connection between the two Nerf devices.
- Nerf never uploads files to cloud storage and never routes file bytes through TURN, a relay, or any intermediary.
- Offline LAN transfer works with no internet connection and no Nerf server reachable.
- A signalling service, when introduced in Stage 4, carries connection metadata only. It must not receive file bytes, file names, folder contents, or previews.
- If a direct connection cannot be established, Nerf says so clearly and does not switch to a server-based transfer.

## 2. Offline LAN transfer (implemented)

### 2.1 Discovery

- **Mechanism:** DNS-SD over multicast DNS (mDNS) via `mdns-sd 0.23.1`.
- **Multicast:** `224.0.0.251` / `ff02::fb`, **UDP port 5353**.
- **Service type:** `_nerf._udp.local.`
- **Instance/host:** `Nerf-<first 12 chars of device ID>` and `nerf-<short>.local.`
- **Advertised IPv4 addresses:** non-loopback, non-link-local addresses from local interfaces (`if-addrs`). IPv6 is not advertised in Stage 3.
- **TXT record:** `v=2`, `id=<device ID>`, `pk=<base64 Ed25519 public key>`, `name=<display name>`, `os=<platform>`, `m=quic,tcp`, `tcp=<port>`. No file names, folder names, or contents are advertised.
- **Validation:** receivers reject self IDs, mismatched key/device-ID pairs, unknown protocol versions, and records without IPv4 addresses.
- **Control:** turning off **Discover nearby devices** in Settings unregisters the service and stops browsing, and clears the nearby list. The local listener remains bound so an already-known peer can still send an approval request.
- Discovery is not trust: every connection still performs certificate pinning and the mutual signature handshake.

### 2.2 Direct transport

- **Preferred transport:** QUIC (`quinn 0.11.12` + `rustls 0.23.49`), TLS 1.3, ALPN `nerf/2`.
- **Fallback:** TLS 1.3 over TCP (`tokio-rustls 0.26.6`), same certificate/key and pinning. Used automatically when QUIC attempts fail, the peer advertises TCP, and **Allow TCP fallback** is enabled.
- **Ports:** default **47474** for both UDP (QUIC) and TCP. If binding fails, the next consecutive port is tried, up to **47537**. The chosen port is shown on Home and in Settings → Network and advertised over mDNS.
- **Identity:** the TLS certificate is self-signed with the device's long-lived Ed25519 key. Clients pin the exact public key from discovery; there is no WebPKI or “accept any certificate” path. Both peers additionally sign a nonce transcript.
- **Timeouts:** 4 s per connection attempt; 8 s handshake; 15 s for the request frame; 180 s approval window; 45 s completion result window (+15 s margin); 4 s acknowledgements; 12 s pairing response; 5-minute pairing code lifetime. QUIC keeps a 10 s keepalive and a **1-hour idle timeout** so a paused transfer can hold its connection open without traffic.
- **Large datagrams:** each 1 MiB chunk frame carries its own SHA-256 and offset (protocol v2); pairing verification and all resume decisions happen inside the encrypted channel. Nothing is sent to a third party.
- **No internet or port forwarding is required** for same-LAN use.

### 2.3 Windows Firewall and LAN caveats

| Situation | Observed/required behavior |
| --- | --- |
| First inbound connection after install | Windows may prompt or silently block. The user must allow Nerf on **Private** networks. Nerf shows firewall guidance in empty states and failure messages; it does not alter firewall rules. |
| Network profile is **Public** | Windows Firewall normally blocks inbound discovery/connections. Change trusted home/office networks to Private or add an allow rule. On the test PC, one Wi-Fi profile is Public, which is exactly the case where cross-PC testing needs firewall attention. |
| Both instances on one PC (development/tests) | Two cores discover each other over the real mDNS path and transfer via QUIC on loopback-routed LAN addresses. This validates the protocol and app integration, not a second network stack/firewall. |
| Guest Wi-Fi / AP client isolation | Multicast and direct connections fail; Nerf reports a connection error. Use a non-isolated network or a hotspot. |
| VPN / virtual adapters (e.g., Tailscale) | All non-loopback IPv4 addresses are advertised; connections try each candidate. Interface selection/reordering is a Stage 4 connection-manager concern. |
| Managed networks blocking multicast or UDP | Discovery or QUIC fails. If TCP is allowed and the peer is known, the TCP fallback can work; otherwise there is no relay fallback. |
| Sender killed while receiver is deciding | The request card can remain until the 180 s expiry because Nerf does not poll the idle connection while waiting for approval. Active transfers detect disconnects. |
| Network changes mid-transfer | The transfer fails with **Resume** available: verified chunks stay in `.nerf-*.part` files and the receiver journals offsets. **Retry transfer** reconnects with the same request ID and sends only remaining bytes from the last verified chunk. Automatic candidate re-selection and reconnect without a manual retry remain Stage 4. |
| Paused transfer | The QUIC connection is kept open with keepalive (1 h idle timeout). If the network drops while paused, the paused state is lost and the transfer fails resumably; use Retry. |
| IPv6-only networks | Not supported in Stage 3 (IPv4 listener/advertisement only). |

### 2.4 Wi-Fi Direct and hotspots (not implemented on Windows)

Wi-Fi Direct is link establishment, not a replacement for QUIC/mDNS. Windows exposes it through WinRT and support depends heavily on adapter/driver; many desktops have no Wi-Fi radio. Nerf does not attempt Wi-Fi Direct. Use a shared LAN or a hotspot; a hotspot is simply a LAN from the engine's perspective. A future adapter must fail with a clear explanation and suggest the hotspot/LAN fallback, never silently fall back to a relay.

### 2.5 Pairing and trusted devices (Stage 3)

- Pairing runs over the same direct, pinned TLS 1.3 connection (QUIC first, TCP fallback) as transfers; no server or internet is involved.
- The host shows an 8-character one-time code (40 bits, ambiguous characters removed) and a QR code encoding `nerf://pair?v=2&id=…&pk=…&code=…&host=<LAN IPv4>&port=<listenPort>`. The QR is rendered locally as SVG; the Windows app does not scan QR codes with a camera.
- The joiner sends `PairingRequest { code }`; the host compares in constant time, enforces a 5-minute expiry and a 5-attempt lockout, consumes the invite on success, and trusts the authenticated client's device ID + public key. The joiner trusts the host only after an accepted response over the pinned connection.
- Trusted devices are stored locally in `trusted_devices.json`; trusted senders are auto-accepted after handshake. Removing a device restores the approval prompt.
- A LAN attacker able to spoof mDNS cannot become trusted without the one-time code shown on the real host's screen. Exchange/compare the code out-of-band where practical.

### 2.6 Resume state (Stage 3)

- Sender: `sender_resumes.json` stores the request ID, destination peer, manifest, and source paths for failed sends that can resume.
- Receiver: `receive_sessions.json` stores request ID, sender device ID, manifest, chosen destination paths, temp file paths, and per-file verified offsets. Verified partial data stays in `.nerf-*.part` beside the destination until the transfer completes or you choose **Discard partial files**.
- A resume request is accepted only when request ID, sender device ID, and manifest entries/totals all match; otherwise it is rejected (conflict) or treated as a fresh request. Offsets returned to the sender are bounded by declared file sizes.
- Removing the app data folder's resume JSON or the `.nerf-*.part` files simply makes that transfer non-resumable; the sender's Retry falls back to a fresh approval and sends from zero.

### 2.7 Internet direct P2P (Stage 4, implemented)

- **No signalling server, no cloud:** connection metadata is exchanged as two signed, copy-and-paste codes (`NERF4-INVITE-1…` then `NERF4-RESPONSE-1…`) through a channel the user already trusts. Codes carry only protocol version, session ID, device ID, display name, platform, public key, candidate socket addresses, and timestamps. No file names, sizes, or contents. Codes expire after 10 minutes, are Ed25519-signed, and are never persisted or sent to a Nerf server.
- **Candidate gathering:** each invitation/join binds a dedicated ephemeral UDP socket (`0.0.0.0:0`), queries STUN servers for its reflexive address, and also lists local IPv4 interface addresses for the same port. Default STUN: `stun.l.google.com:19302`, `stun.cloudflare.com:3478`; override with `NERF_STUN_SERVERS=host:port,host:port` (self-hosted STUN or tests). STUN is contacted only when the user creates or accepts an internet invitation.
- **UDP hole punching:** both sides send small probe datagrams from the dedicated socket to every candidate every 120 ms; the inviting side then races direct QUIC/TLS 1.3 (`nerf/2`) connections to all candidates from the same socket (4 s connect/stream timeout each, 12 s overall). First direct connection wins. The response's public key pins the server certificate; the join listener only serves the exact inviting device.
- **Firewall/NAT behavior:** internet use requires outbound UDP (STUN + peer candidates) on both sides. The receiving PC binds an ephemeral UDP port only while an accepted invitation waits (10-minute window); no persistent internet listener exists. If both networks block inbound UDP after punching (symmetric NAT on both sides, CGNAT, UDP-blocking firewall) the direct connection fails with a clear message; there is no TURN/relay fallback.
- **Trust:** paired/trusted devices are auto-accepted over internet connections exactly as on LAN; unknown devices still require approval on Receive.
- **Interruption:** a failed internet transfer keeps verified partial files and its resume row. **Resume via invitation** exchanges fresh codes for the same request ID and manifest; verified chunks are reused if the receiver still holds them. No automatic reconnect.

## 3. Online direct P2P requirements and limits (implemented in Stage 4)

### 3.1 Allowed and actually used components

- **STUN (implemented in core, no external crate):** compact RFC 5389 Binding Request over the dedicated P2P UDP socket; `XOR-MAPPED-ADDRESS` preferred, `MAPPED-ADDRESS` fallback.
- **Metadata-only signalling (implemented manually):** ephemeral invitation session IDs, protocol version, device IDs/public keys, names/platforms, candidate addresses, timestamps; signed with the device identity key. No file bytes, no file names, no permanent storage, no Nerf server.
- **UDP hole punching and direct QUIC between the peers** using the dedicated socket.

### 3.2 Disallowed components

- TURN allocations or any relay of file bytes (self-hosted or third-party).
- Cloud storage, file hosting, server-side file caching, server-side previews, or upload fallback.
- Permanent server-side transfer content or history.

### 3.3 Connection selection

Priority: direct LAN → Wi-Fi Direct/hotspot link → direct internet P2P (manual invitation codes) → **explicit “Couldn't establish a direct internet connection”**. There is no content relay. After a network change or interruption, the user exchanges a fresh invite/response pair to resume from the last verified chunk; automatic candidate re-selection without re-exchanging codes is not implemented.

### 3.4 Known internet limitations

Direct connectivity is not guaranteed on every network pair, and Nerf cannot solve these without a relay it is forbidden to use: symmetric NAT on both sides, CGNAT without usable IPv6/port mapping, firewalls blocking UDP, and proxy-only enterprise networks. IPv6, when available, should be attempted. The UI must explain unavailable direct connections honestly.

## 4. Data flows and privacy

| Data | Where it goes | Notes |
| --- | --- | --- |
| File contents, folder structure, file names | Directly to the chosen peer over pinned TLS 1.3 (QUIC or TCP) | Never sent to mDNS, any server, or a relay. File contents are read only after the peer accepts. |
| Top-level names, counts, total size | Shown locally to the receiver inside the authenticated connection before approval | Receiver sees them to make an informed decision; nothing is written yet. |
| Display name, device ID, public key, platform, port, transports | mDNS on the local network while discovery is enabled; sent to the peer during connection | Public identifiers, not secret keys. |
| Private key | DPAPI-protected blob; in process memory only while signing | Never leaves protected storage in plaintext. |
| Transfer history | `%APPDATA%\com.nerf.transfer\history.json` | Local only; includes peer name, top-level items, paths needed for “Send again”, timestamps, status, and whether resume data exists. |
| Trusted devices | `%APPDATA%\com.nerf.transfer\trusted_devices.json` | Local only; device ID, public key, name, platform, paired time. Never sent anywhere. |
| Resume state | `%APPDATA%\com.nerf.transfer\sender_resumes.json`, `receive_sessions.json` | Local only; manifests, paths, verified offsets. Cleared on completion/cancel/discard. |
| Partial files | Hidden `.nerf-<uuid>.part` beside the destination | Removed on cancel, fatal failure, discard, or completion (renamed to final name only after every file verifies). Kept after a network interruption so Retry can resume. |
| Pairing code / QR | Shown on the host PC; sent directly to the joining PC inside TLS | One-time, 5-minute expiry, 5-attempt lockout, never sent to mDNS or a server. |
| Internet invitation / response codes | Copied by the user through a channel they choose; sent only inside the direct P2P TLS handshake and candidates list | Metadata only (identity, LAN/reflexive addresses, timestamps). Signed, 10-minute expiry, in memory only; never sent to a Nerf server. |
| STUN traffic | Configured STUN servers (default Google/Cloudflare; `NERF_STUN_SERVERS` override) | Binding request from the dedicated P2P socket; server sees the public IP:port and replies with it. No file names or bytes. |
| Settings/identity | `%APPDATA%\com.nerf.transfer` | No telemetry or analytics. |

## 5. Ports summary

| Purpose | Protocol | Port | Status |
| --- | --- | --- | --- |
| mDNS | UDP multicast | 5353 | Implemented |
| Nerf QUIC | UDP | 47474 (fallback range 47474–47537) | Implemented |
| Nerf TLS/TCP fallback | TCP | Same chosen port | Implemented |
| STUN | Outbound UDP to configured servers | 3478 or 19302-style (defaults: Google 19302, Cloudflare 3478); override with `NERF_STUN_SERVERS` | Implemented in core; only used when creating/accepting an internet invitation |
| Internet P2P direct QUIC | UDP between the two PCs (ephemeral port per invitation; reflexive + local candidates in the code) | Ephemeral | Implemented; punch + direct QUIC, no relay |
| Nerf signalling service | — | — | Not implemented by design; manual signed codes replace it. Any future service must be metadata-only. |

## 6. Real-device test prerequisites (pending)

Stage 3 automation covers two cores and the release app ↔ separate release peer on one PC: pairing, trusted auto-accept, pause/resume from both sides, interruption/resume with a cutting proxy, resume after restarting both cores, discard, lockout/expiry, and concurrent transfers. The project owner confirmed basic LAN transfer between two physical PCs on the same Wi-Fi with v0.2.0 (2026-12-31). Stage 3 physical-PC items are listed in [two-machine-testing.md](two-machine-testing.md); both PCs must run **v0.3.0**.

The following extended physical matrix is still worth capturing:

- two Windows 10/11 PCs on the same LAN, Private network profile, firewall rules applied on both;
- **Stage 4 internet checks:** two PCs on different networks (e.g., home Wi-Fi and a phone hotspot or second router), outbound UDP allowed on both, public STUN reachable; verify invite/response exchange, direct QUIC connection, trusted auto-accept, a network interruption followed by a fresh **Resume via invitation**, and the clear failure message on a UDP-blocking/symmetric-NAT network (no relay);
- Windows Firewall first-run prompt/allow behavior and explicit denial;
- one Public-profile device to confirm error guidance;
- file and folder transfer including a multi-gigabyte file and Unicode/long paths;
- pairing with a wrong code and lockout, trusted auto-accept, pause/resume, Wi-Fi interruption then Retry from verified chunks, and Discard;
- AP client isolation and VPN scenarios;
- cross-device timing/throughput measurement for direct transfer and resumed transfer.
