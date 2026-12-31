# ADR 0001 — Transport and discovery direction

- **Status:** Accepted and implemented for Stage 2 (LAN); Stage 4 parts remain planned
- **Date:** 2026-12-29 (updated 2026-12-30 after Stage 2 implementation)
- **Stage:** Evaluated during Stage 1; QUIC/TCP/mDNS/TLS decisions implemented and tested in Stage 2. STUN, hole punching, and signalling remain Stage 4.
- **Decision owners:** Nerf core

> **Implementation update (Stage 2, 2026-12-30):** `quinn` 0.11.12, `rustls` 0.23.49, `tokio-rustls` 0.26.6, `rcgen` 0.14.12, `x509-parser` 0.18.1, `mdns-sd` 0.23.1, `if-addrs` 0.16.0, and `uuid` 1.30.0 are now workspace dependencies. QUIC is the primary LAN transport with TLS 1.3 and a pinned Ed25519 device certificate; TLS-over-TCP on the same port is the tested fallback. Discovery is mDNS-only. STUN/TURN/signalling code was intentionally not added. `ring` is used as the rustls provider to avoid a CMake/assembly toolchain; rustls marks that provider deprecated for lacking post-quantum key exchange, which must be revisited before Stage 4. Actual results are in [Stage 2 validation](../stage-2-validation.md).

## Context

Nerf needs two transfer modes under one strict rule: **files travel only directly between devices**. Stage 2 must deliver offline LAN discovery and transfer. Stage 4 must connect devices on different networks when NAT traversal permits, without TURN relays or cloud storage. A future Android client must reuse the core.

Before writing networking code, the project brief asks for an evaluation of actively maintained Rust libraries and an explicit decision about where QUIC, WebRTC, TCP, and Wi-Fi Direct fit. This ADR records that evaluation. Versions and last-release dates were checked on crates.io on **2026-12-29**; they are inputs to Stage 2/4 planning and will be re-checked when dependencies are actually added.

## Constraints

1. No cloud storage, server-side file caching, or file upload.
2. Never route file contents through TURN or any relay.
3. Offline LAN transfers must not require internet or a running server.
4. End-to-end authentication and encryption from the first byte; no insecure "accept any certificate" mode.
5. No whole-file buffering; multiple streams/transfers with backpressure.
6. Windows first, Android later through the shared Rust core and JNI.
7. Avoid unnecessary dependencies and heavy protocol stacks that do not buy required functionality.

## Evaluation

| Need | Candidate(s) and latest stable at review | Maintenance signal | Assessment | Decision |
| --- | --- | --- | --- | --- |
| QUIC transport + TLS 1.3 | **`quinn` 0.11.12** + **`rustls` 0.23.49** + `rcgen` 0.14.12 (if certificates are used) | quinn updated 2026-09-14; rustls 2026-12-18; rcgen 2026-12-07 | Mature pure-Rust QUIC; multiplexed streams, TLS 1.3, connection migration, UDP socket control needed for hole punching, works on Windows and Android. rustls is the TLS engine used by quinn. | **Chosen** as the primary transport for LAN and direct internet P2P. |
| WebRTC data channels | **`str0m` 0.26.0** (sans-IO) or **`webrtc` 0.21.5** | str0m updated 2026-11-22; webrtc 2026-12-25 | Credible crates, but aimed at browser/ICE/SCTP interoperability we do not need for a native Rust-to-Rust core. Adds ICE/DTLS/SCTP machinery and still needs signalling; no browser client is planned. | **Not primary.** Reconsider only if a browser-based sender becomes a product requirement. |
| P2P QUIC framework with built-in discovery/relay | **`iroh` 1.7.0** | updated 2026-12-10, active | Attractive dial-by-public-key API, but its default connectivity story includes relay infrastructure. Using it only for direct QUIC would add a large stack and risk accidental relay use, which the strict policy forbids. | **Rejected** for the engine; may be studied for hole-punching ideas, not adopted as a dependency. |
| Local discovery | **`mdns-sd` 0.23.1** | updated 2026-12-18; no async runtime dependency | Actively maintained, pure Rust, supports advertising and browsing, TXT records for identity/capabilities. Integrating with Tokio through its event receiver/background thread is straightforward. Heavier libp2p mDNS is unnecessary. | **Chosen** for Stage 2 LAN discovery. The engine will not equate "discovered" with "trusted". |
| STUN (NAT discovery only) | **`stun` 0.17.5** vs `stun-rs` 0.1.11 | `stun` updated 2026-12-25; `stun-rs` last updated 2025-03-31 | `stun` is part of an actively maintained family (`stun`/`turn` from the same publisher) and covers binding requests/responses needed for reflexive candidates. `stun-rs` is less actively updated. | **Chosen** (Stage 4) for STUN binding discovery only. |
| TURN / relay | **`turn` 0.17.5** | active | Technically available, but any TURN data relay contradicts the Strict No-Cloud-Storage Policy. | **Not used for file content.** Do not add `turn` to the workspace. |
| TCP fallback / TLS | Tokio TCP + rustls | Tokio 1.55.1 updated 2026-12-27; rustls active | Necessary where UDP/QUIC is blocked on a LAN. Server and client share the same authenticated identity binding as QUIC. | **Chosen** for local-network fallback. Online fallback only if a direct, non-relayed TCP path is actually implemented and verified. |
| Extra encryption/tunnel layers | `snow` Noise, `boringtun` WireGuard, AEAD crates directly | Active projects | TLS 1.3 inside QUIC already gives authenticated encryption, forward secrecy, and integrity. Adding Noise or WireGuard on top duplicates key management and costs performance. | **Not adopted** unless a concrete gap appears. Application-level manifest signatures and file hashes remain in scope. |
| Wi-Fi Direct | Windows WinRT Wi-Fi Direct APIs; Android `WifiP2pManager` | OS APIs | Not interchangeable with QUIC or mDNS: Wi-Fi Direct creates a direct link, then normal IP transport runs over it. Windows support depends on Wi-Fi adapter/driver and has poor desktop coverage; Android support is native. | **Platform adapters only.** Never in shared transfer code. Always provide a clear LAN/hotspot fallback or "not supported on this adapter" message. |

## Decisions

### 1. QUIC via quinn + rustls is the primary transport

QUIC fits Nerf's requirements more directly than WebRTC: it is a native Rust client/server protocol with TLS 1.3 built in, independent streams for control and parallel file chunks, flow control that supports backpressure, and UDP sockets that can be used for NAT traversal. It serves both LAN (high throughput, low overhead) and Stage 4 direct internet connections with one protocol.

Authentication will use the Stage 1 Ed25519 device identity. The implementation must pin/verify the peer's public identity from discovery, pairing, or signed signalling; rustls certificate verification will be customized for raw public keys or identity-bound certificates, not disabled. A self-signed certificate is acceptable only if its key is verified against the expected device identity.

### 2. TCP + TLS is a compatibility fallback on LAN, not an online relay path

Some managed networks and Wi-Fi access points block UDP or multicast. Over TCP, Nerf can still make a direct, encrypted LAN connection using rustls. TCP is not planned as a fallback for internet P2P in early stages; if UDP hole punching fails, Nerf reports direct connection unavailable rather than routing content through a server.

### 3. mDNS via `mdns-sd` handles same-network discovery only

Advertisements carry the device ID, display name, protocol version, capability flags, and the transport endpoint(s). Discovery is a hint: every connection still authenticates the peer's identity before any transfer request is accepted. mDNS is not used across networks and does not require internet.

### 4. STUN and hole punching are Stage 4; TURN and relays are not

The online path will be:

1. A metadata-only signalling service exchanges session identifiers, signed connection offers/answers, public identities, and candidate addresses. It stores nothing permanently and never receives file bytes.
2. Each peer discovers its server-reflexive address with STUN.
3. Peers attempt authenticated UDP hole punching with quinn on the same local UDP socket, then establish TLS 1.3 inside QUIC directly.
4. If direct connectivity fails (for example symmetric NAT, carrier-grade NAT without hairpinning, or a firewall blocking inbound UDP), the attempt ends with a clear "direct connection unavailable" result. There is no TURN allocation and no file upload fallback.

The signalling service is not built in Stage 1. Its protocol must be reviewed against the "metadata only" rule before any code is written.

### 5. Wi-Fi Direct and hotspots are link-establishment adapters

Wi-Fi Direct/hotspot creates connectivity; it does not replace QUIC or mDNS. Windows desktop Wi-Fi Direct support is inconsistent across adapters and drivers, so:

- an adapter that cannot start Wi-Fi Direct fails with a specific, user-readable explanation;
- Nerf suggests a supported fallback: join the same LAN/hotspot and use local discovery, or connect via a direct internet P2P session when available;
- Android will later implement the same adapter trait with `WifiP2pManager`; the shared engine is unaffected.

### 6. WebRTC is not the primary transport

WebRTC's main advantage is browser interoperability. Nerf's clients are native Rust (desktop and future Android through JNI), so QUIC offers a simpler path with lower overhead and one security model. This decision can be revisited if browser-to-Nerf transfers become a requirement.

## Consequences

- Stage 2 adds `mdns-sd` (and later `quinn`, `rustls`, `rcgen` if needed) after re-checking versions and licenses.
- The core owns socket binding and transport abstraction so the connection manager can rank LAN, Wi-Fi Direct, and P2P candidates uniformly.
- Online transfer availability is honest: Nerf may be unable to connect some network pairs. Product copy and error states must explain this instead of implying a relay fallback.
- Integration tests in Stage 2 must run on real Windows machines over a LAN with no internet, and Stage 4 must include router/NAT scenarios plus explicit failure tests for blocked direct connectivity.

## Follow-ups and Stage 2 outcomes

1. **Version re-check:** completed at implementation time (versions above are current stable releases as checked on crates.io). Add automated advisory scanning before wider distribution.
2. **Pinned certificate prototype:** implemented (`tls.rs`, `handshake.rs`). A test with a wrong pinned key proves the connection fails and no request becomes visible. TLS 1.3 CertificateVerify plus mutual nonce signatures are both required.
3. **Throughput measurement:** loopback automation showed multi-megabyte files transferring over QUIC with 1 MiB chunks; a formal 1 Gbps two-PC LAN benchmark with concurrent streams remains pending until physical test hardware is available.
4. **mDNS on Windows:** works between two local Nerf cores and between the desktop app and a headless peer process. Cross-PC testing across Private/Public firewall profiles remains required (Windows defaults to blocking inbound traffic on Public networks).
5. **Stage 4 protocol:** still to be drafted. No `turn` or relay content path will be added. Additional Stage 2 follow-ups: stale pending-request detection, IPv6, and rate limiting (see architecture limitations).
