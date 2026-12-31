//! TLS material and certificate pinning for Nerf's direct LAN transports.
//!
//! The self-signed TLS certificate is built from the device's long-lived
//! Ed25519 identity key. Clients do not rely on WebPKI; they verify that the
//! certificate's SubjectPublicKeyInfo is exactly the expected peer public key
//! from discovery. TLS 1.3 CertificateVerify then proves possession of the
//! matching private key. Application-level nonce signatures provide mutual
//! authentication on top of this.

use std::fmt;
use std::sync::Arc;

use quinn::crypto::rustls::{QuicClientConfig, QuicServerConfig};
use rcgen::{CertificateParams, DnType, KeyPair, PKCS_ED25519};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, Error as RustlsError, SignatureScheme};
use zeroize::Zeroizing;

use crate::device_identity::DeviceIdentity;
use crate::error::{CoreError, CoreResult};
use crate::protocol::ALPN;

/// PKCS#8 v1 prefix for an Ed25519 private key (RFC 8410).
const ED25519_PKCS8_PREFIX: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

pub(crate) fn crypto_provider() -> Arc<CryptoProvider> {
    // ring keeps the Windows/Android build free of a CMake/assembly toolchain
    // dependency. Post-quantum key exchange is not a Stage 2 requirement; the
    // provider choice can be revisited before Stage 4 without changing callers.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    Arc::new(provider)
}

/// Certificate chain and private key derived from the device identity.
pub struct TlsIdentity {
    cert_chain: Vec<CertificateDer<'static>>,
    key_der: PrivateKeyDer<'static>,
}

impl TlsIdentity {
    pub fn from_identity(identity: &DeviceIdentity) -> CoreResult<Self> {
        let seed = identity.signing_seed();
        let mut pkcs8 = Zeroizing::new(Vec::with_capacity(ED25519_PKCS8_PREFIX.len() + seed.len()));
        pkcs8.extend_from_slice(&ED25519_PKCS8_PREFIX);
        pkcs8.extend_from_slice(seed.as_ref());

        let key_der_input = PrivatePkcs8KeyDer::from(pkcs8.as_slice());
        let key_pair = KeyPair::from_pkcs8_der_and_sign_algo(&key_der_input, &PKCS_ED25519)
            .map_err(|err| CoreError::Identity(format!("could not prepare TLS identity: {err}")))?;

        let mut params = CertificateParams::new(vec!["nerf.local".to_string()]).map_err(|err| {
            CoreError::Identity(format!("could not prepare TLS certificate: {err}"))
        })?;
        params
            .distinguished_name
            .push(DnType::CommonName, "Nerf Device");

        let certificate = params
            .self_signed(&key_pair)
            .map_err(|err| CoreError::Identity(format!("could not sign TLS certificate: {err}")))?;
        let key_bytes = key_pair.serialize_der();

        Ok(Self {
            cert_chain: vec![certificate.der().clone()],
            key_der: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_bytes)),
        })
    }

    fn server_config(&self) -> CoreResult<Arc<rustls::ServerConfig>> {
        let mut config = rustls::ServerConfig::builder_with_provider(crypto_provider())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|err| CoreError::Identity(format!("TLS setup failed: {err}")))?
            .with_no_client_auth()
            .with_single_cert(self.cert_chain.clone(), self.key_der.clone_key())
            .map_err(|err| CoreError::Identity(format!("TLS certificate setup failed: {err}")))?;
        config.alpn_protocols = vec![ALPN.to_vec()];
        Ok(Arc::new(config))
    }
}

/// QUIC transport settings that keep a paused transfer alive.
///
/// Stage 3 allows pausing for minutes or hours; a 1 hour idle timeout plus a
/// lightweight keep-alive avoids dropping a paused connection. File chunk
/// backpressure still controls throughput.
fn quic_transport_config() -> Arc<quinn::TransportConfig> {
    let mut transport = quinn::TransportConfig::default();
    if let Ok(timeout) = quinn::IdleTimeout::try_from(std::time::Duration::from_secs(3600)) {
        transport.max_idle_timeout(Some(timeout));
    }
    transport.keep_alive_interval(Some(std::time::Duration::from_secs(10)));
    Arc::new(transport)
}

pub(crate) fn quic_server_config(identity: &TlsIdentity) -> CoreResult<quinn::ServerConfig> {
    let rustls_config = identity.server_config()?;
    let crypto = QuicServerConfig::try_from(rustls_config)
        .map_err(|err| CoreError::Identity(format!("QUIC TLS setup failed: {err}")))?;
    let mut config = quinn::ServerConfig::with_crypto(Arc::new(crypto));
    config.transport_config(quic_transport_config());
    Ok(config)
}

pub(crate) fn tcp_server_config(identity: &TlsIdentity) -> CoreResult<Arc<rustls::ServerConfig>> {
    identity.server_config()
}

pub(crate) fn quic_client_config(expected_public_key: [u8; 32]) -> CoreResult<quinn::ClientConfig> {
    let rustls_config = pinned_client_config(expected_public_key)?;
    let crypto = QuicClientConfig::try_from(rustls_config)
        .map_err(|err| CoreError::Identity(format!("QUIC TLS setup failed: {err}")))?;
    let mut config = quinn::ClientConfig::new(Arc::new(crypto));
    config.transport_config(quic_transport_config());
    Ok(config)
}

pub(crate) fn tcp_client_config(
    expected_public_key: [u8; 32],
) -> CoreResult<Arc<rustls::ClientConfig>> {
    pinned_client_config(expected_public_key)
}

fn pinned_client_config(expected_public_key: [u8; 32]) -> CoreResult<Arc<rustls::ClientConfig>> {
    let provider = crypto_provider();
    let verifier = Arc::new(PinnedServerVerifier {
        expected_public_key,
        provider: provider.clone(),
    });
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|err| CoreError::Identity(format!("TLS setup failed: {err}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    config.alpn_protocols = vec![ALPN.to_vec()];
    Ok(Arc::new(config))
}

/// Certificate verifier pinned to a single Ed25519 device public key.
///
/// Validity dates and hostnames are intentionally irrelevant: trust comes from
/// the key being exactly the peer identity expected for this transfer.
struct PinnedServerVerifier {
    expected_public_key: [u8; 32],
    provider: Arc<CryptoProvider>,
}

impl fmt::Debug for PinnedServerVerifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PinnedServerVerifier")
            .field(
                "expected_device_id",
                &crate::protocol::device_id_from_public_key(&self.expected_public_key),
            )
            .finish()
    }
}

impl ServerCertVerifier for PinnedServerVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        let (_, cert) = x509_parser::parse_x509_certificate(end_entity.as_ref())
            .map_err(|_| RustlsError::General("peer certificate is not valid X.509".into()))?;
        let key_bytes = cert
            .tbs_certificate
            .subject_pki
            .subject_public_key
            .data
            .as_ref();
        if key_bytes == self.expected_public_key {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(RustlsError::General(
                "peer certificate does not match the expected device identity".into(),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// Extracts the raw Ed25519 public key bytes from a certificate's SPKI.
/// Used by tests that validate generated certificates.
#[cfg(test)]
pub(crate) fn certificate_public_key(der: &[u8]) -> Option<[u8; 32]> {
    let (_, cert) = x509_parser::parse_x509_certificate(der).ok()?;
    let data = cert
        .tbs_certificate
        .subject_pki
        .subject_public_key
        .data
        .as_ref();
    data.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secure_store::{SecretStore, SecretStoreError};

    struct NullStore;
    impl SecretStore for NullStore {
        fn store(&self, _: &str, _: &[u8]) -> Result<(), SecretStoreError> {
            Ok(())
        }
        fn load(&self, _: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
            Ok(None)
        }
        fn delete(&self, _: &str) -> Result<(), SecretStoreError> {
            Ok(())
        }
    }

    #[test]
    fn certificate_contains_the_identity_public_key() {
        let identity = DeviceIdentity::load_or_create(&NullStore, 1).unwrap();
        let tls = TlsIdentity::from_identity(&identity).unwrap();
        let cert_key = certificate_public_key(tls.cert_chain[0].as_ref()).unwrap();
        assert_eq!(cert_key, identity.verifying_key_bytes());
    }

    #[test]
    fn client_and_server_configs_build_for_tls_13() {
        let identity = DeviceIdentity::load_or_create(&NullStore, 1).unwrap();
        let tls = TlsIdentity::from_identity(&identity).unwrap();
        let server = quic_server_config(&tls).unwrap();
        let client = quic_client_config(identity.verifying_key_bytes()).unwrap();
        drop((server, client));
        assert!(tcp_server_config(&tls).is_ok());
    }
}
