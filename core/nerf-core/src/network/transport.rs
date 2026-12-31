//! Socket binding and outbound connection attempts (QUIC first, TCP fallback).

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::ServerName;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::client::TlsStream as ClientTlsStream;

use crate::discovery::DiscoveredPeer;
use crate::error::{CoreError, CoreResult};
use crate::models::TransportMethod;
use crate::protocol::{CONNECT_TIMEOUT_SECS, DEFAULT_LISTEN_PORT};
use crate::tls::{self, TlsIdentity};
use crate::wire::{Wire, WireError};

// Large enough that parallel test processes and a busy machine can each find
// a nearby free port; the shipping app uses the first free one (47474).
const PORT_ATTEMPTS: u16 = 64;

pub(super) struct BoundNetwork {
    pub port: u16,
    pub endpoint: quinn::Endpoint,
    pub tcp_listener: TcpListener,
    pub tls_acceptor: TlsAcceptor,
}

/// Binds QUIC (UDP) and the TCP fallback on the same port, trying a few
/// consecutive ports if the preferred one is occupied.
pub(super) async fn bind_network(tls_identity: &TlsIdentity) -> CoreResult<BoundNetwork> {
    let quic_server_config = tls::quic_server_config(tls_identity)?;
    let tcp_server_config = tls::tcp_server_config(tls_identity)?;
    let tls_acceptor = TlsAcceptor::from(tcp_server_config);

    let mut last_error = String::new();
    for offset in 0..PORT_ATTEMPTS {
        let Some(port) = DEFAULT_LISTEN_PORT.checked_add(offset) else {
            break;
        };
        let udp_socket = match std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Ok(socket) => socket,
            Err(err) => {
                last_error = format!("UDP port {port}: {err}");
                continue;
            }
        };
        let tcp_listener = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).await {
            Ok(listener) => listener,
            Err(err) => {
                last_error = format!("TCP port {port}: {err}");
                continue;
            }
        };
        let endpoint = match quinn::Endpoint::new(
            quinn::EndpointConfig::default(),
            Some(quic_server_config.clone()),
            udp_socket,
            Arc::new(quinn::TokioRuntime),
        ) {
            Ok(endpoint) => endpoint,
            Err(err) => {
                last_error = format!("QUIC endpoint on port {port}: {err}");
                continue;
            }
        };

        return Ok(BoundNetwork {
            port,
            endpoint,
            tcp_listener,
            tls_acceptor,
        });
    }

    Err(CoreError::Network(format!(
        "no free port was found near {DEFAULT_LISTEN_PORT} ({last_error})"
    )))
}

async fn connect_quic(
    endpoint: &quinn::Endpoint,
    addr: SocketAddr,
    server_key: [u8; 32],
) -> Result<Wire, String> {
    let client_config =
        tls::quic_client_config(server_key).map_err(|err| format!("TLS setup failed: {err}"))?;
    let connecting = endpoint
        .connect_with(client_config, addr, "nerf.local")
        .map_err(|err| format!("{addr}: {err}"))?;
    let connection = timeout(Duration::from_secs(CONNECT_TIMEOUT_SECS), connecting)
        .await
        .map_err(|_| format!("{addr}: timed out"))?
        .map_err(|err| format!("{addr}: {err}"))?;
    let (send, recv) = timeout(
        Duration::from_secs(CONNECT_TIMEOUT_SECS),
        connection.open_bi(),
    )
    .await
    .map_err(|_| format!("{addr}: stream timed out"))?
    .map_err(|err| format!("{addr}: {err}"))?;
    Ok(Wire::from_quic(connection, send, recv))
}

async fn connect_tcp(addr: SocketAddr, server_key: [u8; 32]) -> Result<Wire, String> {
    let config =
        tls::tcp_client_config(server_key).map_err(|err| format!("TLS setup failed: {err}"))?;
    let connector = tokio_rustls::TlsConnector::from(config);
    let server_name = ServerName::try_from("nerf.local".to_string())
        .map_err(|err| format!("invalid server name: {err}"))?;

    let tcp = timeout(
        Duration::from_secs(CONNECT_TIMEOUT_SECS),
        TcpStream::connect(addr),
    )
    .await
    .map_err(|_| format!("{addr}: timed out"))?
    .map_err(|err| format!("{addr}: {err}"))?;
    let _ = tcp.set_nodelay(true);
    let stream: ClientTlsStream<TcpStream> = timeout(
        Duration::from_secs(CONNECT_TIMEOUT_SECS),
        connector.connect(server_name, tcp),
    )
    .await
    .map_err(|_| format!("{addr}: TLS timed out"))?
    .map_err(|err| format!("{addr}: {err}"))?;
    Ok(Wire::from_tcp(stream))
}

/// Connects to a discovered peer. QUIC is attempted first, then the direct
/// TLS-over-TCP fallback when the peer advertises it and the user allows it.
pub(super) async fn connect_peer(
    endpoint: &quinn::Endpoint,
    peer: &DiscoveredPeer,
    allow_tcp_fallback: bool,
) -> Result<Wire, WireError> {
    let mut failures: Vec<String> = Vec::new();
    let quic_failed = Arc::new(std::sync::atomic::AtomicBool::new(false));

    if peer.public.methods.contains(&TransportMethod::Quic) {
        for addr in &peer.quic_addresses {
            match connect_quic(endpoint, *addr, peer.public_key).await {
                Ok(wire) => return Ok(wire),
                Err(reason) => {
                    tracing::debug!(peer = %peer.public.name, %reason, "QUIC connect attempt failed");
                    failures.push(reason);
                }
            }
        }
        quic_failed.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    let tcp_advertised = peer.public.methods.contains(&TransportMethod::Tcp);
    if allow_tcp_fallback && tcp_advertised {
        for addr in &peer.tcp_addresses {
            match connect_tcp(*addr, peer.public_key).await {
                Ok(wire) => return Ok(wire),
                Err(reason) => {
                    tracing::debug!(peer = %peer.public.name, %reason, "TCP fallback connect attempt failed");
                    failures.push(reason);
                }
            }
        }
    }

    let detail = if quic_failed.load(std::sync::atomic::Ordering::Relaxed)
        && tcp_advertised
        && !allow_tcp_fallback
    {
        " QUIC wasn't reachable and TCP fallback is turned off in Settings."
    } else {
        ""
    };
    tracing::debug!(peer = %peer.public.name, failures = %failures.join("; "), "All direct LAN attempts failed");
    Err(WireError::Message(format!(
        "Couldn't reach \"{}\" on your network. Make sure both devices are on the same Wi-Fi, Nerf is open on both, and Windows Firewall allows Nerf on private networks.{}",
        peer.public.name, detail
    )))
}
