//! mDNS discovery for same-network Nerf devices.
//!
//! Advertisements contain only public routing/identity hints: protocol
//! version, device ID, public key, display name, platform, transport methods,
//! and the TCP fallback port. They never contain file names or transfer data.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use mdns_sd::{ResolvedService, ScopedIp, ServiceDaemon, ServiceEvent, ServiceInfo};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::models::{NearbyDevice, TransportMethod};
use crate::protocol::{SERVICE_TYPE, decode_public_key, device_id_matches_key, encode_base64};
use crate::sync::CancelFlag;

pub const PROTOCOL_TXT_VERSION: &str = "1";

/// Internal peer record. Socket addresses never cross into UI snapshots.
#[derive(Clone, Debug)]
pub struct DiscoveredPeer {
    pub public: NearbyDevice,
    pub public_key: [u8; 32],
    pub quic_addresses: Vec<SocketAddr>,
    pub tcp_addresses: Vec<SocketAddr>,
}

#[derive(Debug)]
pub enum DiscoveryUpdate {
    Resolved {
        generation: u64,
        fullname: String,
        peer: DiscoveredPeer,
    },
    Removed {
        generation: u64,
        fullname: String,
    },
}

#[derive(Clone, Debug)]
pub struct DiscoveryConfig {
    pub device_id: String,
    pub public_key: [u8; 32],
    pub name: String,
    pub platform: String,
    pub quic_port: u16,
    pub tcp_port: Option<u16>,
}

/// Returns non-loopback IPv4 addresses Nerf can advertise on the LAN.
pub fn local_ipv4_addresses() -> Vec<Ipv4Addr> {
    let mut addrs = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if interface.is_loopback() {
                continue;
            }
            if let IpAddr::V4(v4) = interface.addr.ip() {
                if !v4.is_unspecified() && !v4.is_link_local() {
                    addrs.push(v4);
                }
            }
        }
    }
    addrs.sort();
    addrs.dedup();
    addrs
}

fn build_service_info(config: &DiscoveryConfig) -> Option<ServiceInfo> {
    let ipv4 = local_ipv4_addresses();
    if ipv4.is_empty() {
        return None;
    }
    let ip_csv = ipv4
        .iter()
        .map(|ip| ip.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let short = &config.device_id[..config.device_id.len().min(12)];
    let instance = format!("Nerf-{short}");
    let host = format!("nerf-{short}.local.");

    let mut methods = String::from("quic");
    if config.tcp_port.is_some() {
        methods.push_str(",tcp");
    }

    let properties: Vec<(&str, String)> = vec![
        ("v", PROTOCOL_TXT_VERSION.to_string()),
        ("id", config.device_id.clone()),
        ("pk", encode_base64(&config.public_key)),
        ("name", config.name.clone()),
        ("os", config.platform.clone()),
        ("m", methods),
        ("tcp", config.tcp_port.unwrap_or(0).to_string()),
    ];

    ServiceInfo::new(
        SERVICE_TYPE,
        &instance,
        &host,
        ip_csv,
        config.quic_port,
        &properties[..],
    )
    .ok()
}

fn sanitize_text(raw: &str, max_chars: usize, fallback: &str) -> String {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let joined = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed: String = joined.chars().take(max_chars).collect();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed
    }
}

fn parse_methods(raw: &str) -> Vec<TransportMethod> {
    let mut methods = Vec::new();
    for part in raw.split(',') {
        match part.trim() {
            "quic" if !methods.contains(&TransportMethod::Quic) => {
                methods.push(TransportMethod::Quic)
            }
            "tcp" if !methods.contains(&TransportMethod::Tcp) => methods.push(TransportMethod::Tcp),
            _ => {}
        }
    }
    if methods.is_empty() {
        methods.push(TransportMethod::Quic);
    }
    methods
}

/// Validates and converts a resolved mDNS service into an internal peer.
pub fn parse_resolved(resolved: &ResolvedService, self_device_id: &str) -> Option<DiscoveredPeer> {
    if !resolved.is_valid() {
        return None;
    }
    let version = resolved.get_property_val_str("v")?;
    if version != PROTOCOL_TXT_VERSION {
        return None;
    }

    let device_id = resolved.get_property_val_str("id")?;
    if device_id == self_device_id || device_id.len() != 32 {
        return None;
    }
    let public_key = decode_public_key(resolved.get_property_val_str("pk")?)?;
    if !device_id_matches_key(device_id, &public_key) {
        return None;
    }

    let name = sanitize_text(
        resolved
            .get_property_val_str("name")
            .unwrap_or("Nerf Device"),
        48,
        "Nerf Device",
    );
    let platform = {
        let raw = resolved
            .get_property_val_str("os")
            .unwrap_or("unknown")
            .trim()
            .to_ascii_lowercase();
        if raw.is_empty() || raw.len() > 16 {
            "unknown".to_string()
        } else {
            raw
        }
    };
    let methods = parse_methods(resolved.get_property_val_str("m").unwrap_or("quic"));
    let tcp_port: u16 = resolved
        .get_property_val_str("tcp")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);

    let quic_port = resolved.get_port();
    let mut quic_addresses = Vec::new();
    let mut tcp_addresses = Vec::new();
    let mut seen_ips = HashSet::new();
    for scoped in resolved.get_addresses() {
        if let ScopedIp::V4(v4) = scoped {
            let ip = *v4.addr();
            if ip.is_loopback() || ip.is_unspecified() || !seen_ips.insert(ip) {
                continue;
            }
            quic_addresses.push(SocketAddr::new(IpAddr::V4(ip), quic_port));
            if tcp_port > 0 && methods.contains(&TransportMethod::Tcp) {
                tcp_addresses.push(SocketAddr::new(IpAddr::V4(ip), tcp_port));
            }
        }
    }
    if quic_addresses.is_empty() {
        return None;
    }

    Some(DiscoveredPeer {
        public: NearbyDevice {
            device_id: device_id.to_string(),
            name,
            platform,
            methods,
            trusted: false,
        },
        public_key,
        quic_addresses,
        tcp_addresses,
    })
}

/// Spawns a background task that advertises this device and browses for peers.
/// The task exits when `cancel` fires, unregistering the service first.
pub fn spawn_discovery(
    generation: u64,
    config: DiscoveryConfig,
    cancel: CancelFlag,
    updates: mpsc::UnboundedSender<DiscoveryUpdate>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let daemon = match ServiceDaemon::new() {
            Ok(daemon) => daemon,
            Err(err) => {
                tracing::warn!(error = %err, "mDNS daemon could not start; nearby discovery is unavailable");
                return;
            }
        };

        let Some(service_info) = build_service_info(&config) else {
            tracing::warn!(
                "No non-loopback IPv4 LAN interface found; nearby discovery is inactive"
            );
            cancel.cancelled().await;
            let _ = daemon.shutdown();
            return;
        };
        let fullname = service_info.get_fullname().to_string();

        if let Err(err) = daemon.register(service_info) {
            tracing::warn!(error = %err, "Could not advertise Nerf on the local network");
            let _ = daemon.shutdown();
            return;
        }

        let receiver = match daemon.browse(SERVICE_TYPE) {
            Ok(receiver) => receiver,
            Err(err) => {
                tracing::warn!(error = %err, "Could not browse for nearby Nerf devices");
                let _ = daemon.unregister(&fullname);
                let _ = daemon.shutdown();
                return;
            }
        };

        tracing::info!(port = config.quic_port, "Nearby discovery active over mDNS");

        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                event = receiver.recv_async() => {
                    match event {
                        Ok(ServiceEvent::ServiceResolved(resolved)) => {
                            if let Some(peer) = parse_resolved(&resolved, &config.device_id) {
                                let _ = updates.send(DiscoveryUpdate::Resolved {
                                    generation,
                                    fullname: resolved.fullname.clone(),
                                    peer,
                                });
                            }
                        }
                        Ok(ServiceEvent::ServiceRemoved(_ty, removed_fullname)) => {
                            if removed_fullname == fullname {
                                continue;
                            }
                            let _ = updates.send(DiscoveryUpdate::Removed {
                                generation,
                                fullname: removed_fullname,
                            });
                        }
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
            }
        }

        let _ = daemon.stop_browse(SERVICE_TYPE);
        let _ = daemon.unregister(&fullname);
        let _ = daemon.shutdown();
    })
}

/// Waits briefly for daemon resources to be released on shutdown.
pub async fn settle_shutdown() {
    tokio::time::sleep(Duration::from_millis(80)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn methods_are_parsed_and_bounded() {
        assert_eq!(
            parse_methods("quic,tcp"),
            vec![TransportMethod::Quic, TransportMethod::Tcp]
        );
        assert_eq!(parse_methods("tcp"), vec![TransportMethod::Tcp]);
        assert_eq!(parse_methods(""), vec![TransportMethod::Quic]);
        assert_eq!(
            parse_methods("quic,unknown,quic"),
            vec![TransportMethod::Quic]
        );
    }
}
