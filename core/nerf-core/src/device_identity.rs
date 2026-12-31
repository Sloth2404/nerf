use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer, SigningKey};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{CoreError, CoreResult};
use crate::secure_store::SecretStore;

const IDENTITY_LABEL: &str = "device-identity";
const IDENTITY_PAYLOAD_VERSION: u32 = 1;
const SECRET_KEY_LEN: usize = 32;

/// Public, safe-to-share description of this device's cryptographic identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentitySummary {
    /// First 128 bits of SHA-256(public key), lowercase hex.
    pub device_id: String,
    /// Ed25519 public key, standard base64.
    pub public_key: String,
    /// Full SHA-256(public key), uppercase hex in groups of four.
    pub fingerprint: String,
    pub created_at_unix_ms: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdentityPayload {
    version: u32,
    secret_key: String,
    created_at_unix_ms: u64,
}

/// This device's long-lived Ed25519 identity.
///
/// The private key only ever exists here and inside the platform secret store.
/// `Debug` deliberately prints no key material.
pub struct DeviceIdentity {
    signing_key: SigningKey,
    verifying_key: [u8; 32],
    summary: IdentitySummary,
}

impl fmt::Debug for DeviceIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceIdentity")
            .field("device_id", &self.summary.device_id)
            .finish_non_exhaustive()
    }
}

impl DeviceIdentity {
    /// Loads the protected identity from `store`, or generates and stores a
    /// fresh one on first run.
    ///
    /// A present-but-unreadable secret is an error: Nerf never silently
    /// replaces an identity that may already be trusted by other devices.
    pub fn load_or_create(store: &dyn SecretStore, now_unix_ms: u64) -> CoreResult<Self> {
        let stored = store
            .load(IDENTITY_LABEL)
            .map_err(|err| CoreError::Identity(err.to_string()))?;

        if let Some(bytes) = stored {
            return Self::from_protected_payload(Zeroizing::new(bytes));
        }

        let signing_key = SigningKey::generate(&mut OsRng);
        Self::persist(&signing_key, now_unix_ms, store)?;
        Ok(Self::from_signing_key(signing_key, now_unix_ms))
    }

    fn from_protected_payload(plaintext: Zeroizing<Vec<u8>>) -> CoreResult<Self> {
        let mut payload: IdentityPayload = serde_json::from_slice(&plaintext).map_err(|_| {
            CoreError::Identity("the stored identity is damaged and was left untouched.".into())
        })?;

        if payload.version != IDENTITY_PAYLOAD_VERSION {
            payload.secret_key.zeroize();
            return Err(CoreError::Identity(format!(
                "the stored identity uses unsupported format version {}",
                payload.version
            )));
        }

        let mut decoded = STANDARD
            .decode(payload.secret_key.as_bytes())
            .map_err(|_| {
                payload.secret_key.zeroize();
                CoreError::Identity("the stored identity key is not valid base64".into())
            })?;
        payload.secret_key.zeroize();

        if decoded.len() != SECRET_KEY_LEN {
            decoded.zeroize();
            return Err(CoreError::Identity(
                "the stored identity key has an unexpected length".into(),
            ));
        }

        let mut key_bytes = [0u8; SECRET_KEY_LEN];
        key_bytes.copy_from_slice(&decoded);
        decoded.zeroize();
        let signing_key = SigningKey::from_bytes(&key_bytes);
        key_bytes.zeroize();

        Ok(Self::from_signing_key(
            signing_key,
            payload.created_at_unix_ms,
        ))
    }

    fn persist(
        signing_key: &SigningKey,
        created_at_unix_ms: u64,
        store: &dyn SecretStore,
    ) -> CoreResult<()> {
        let mut key_bytes = signing_key.to_bytes();
        let encoded = STANDARD.encode(key_bytes);
        key_bytes.zeroize();

        let mut payload = IdentityPayload {
            version: IDENTITY_PAYLOAD_VERSION,
            secret_key: encoded,
            created_at_unix_ms,
        };
        let serialized = serde_json::to_vec(&payload).map_err(|err| {
            CoreError::Identity(format!("could not encode the new identity: {err}"))
        })?;
        payload.secret_key.zeroize();
        let serialized = Zeroizing::new(serialized);

        store
            .store(IDENTITY_LABEL, &serialized)
            .map_err(|err| CoreError::Identity(format!("could not save the new identity: {err}")))
    }

    fn from_signing_key(signing_key: SigningKey, created_at_unix_ms: u64) -> Self {
        let verifying_key = signing_key.verifying_key().to_bytes();
        let digest = Sha256::digest(verifying_key);
        let mut device_id = String::with_capacity(32);
        for byte in &digest[..16] {
            use std::fmt::Write as _;
            let _ = write!(device_id, "{byte:02x}");
        }

        let summary = IdentitySummary {
            device_id,
            public_key: STANDARD.encode(verifying_key),
            fingerprint: format_fingerprint(&digest),
            created_at_unix_ms,
        };

        Self {
            signing_key,
            verifying_key,
            summary,
        }
    }

    pub fn summary(&self) -> &IdentitySummary {
        &self.summary
    }

    /// Signs `message` with this device's Ed25519 key. Used by pairing and
    /// authenticated handshakes in later stages.
    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.signing_key.sign(message).to_bytes()
    }

    /// Raw 32-byte Ed25519 public key.
    pub fn verifying_key_bytes(&self) -> [u8; 32] {
        self.verifying_key
    }

    /// Copies the Ed25519 seed into a zeroizing buffer for in-crate TLS
    /// certificate construction. Never exposed outside the core or serialized.
    pub(crate) fn signing_seed(&self) -> Zeroizing<[u8; SECRET_KEY_LEN]> {
        Zeroizing::new(self.signing_key.to_bytes())
    }
}

fn format_fingerprint(digest: &[u8]) -> String {
    digest
        .chunks_exact(2)
        .map(|pair| format!("{:02X}{:02X}", pair[0], pair[1]))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use ed25519_dalek::{Signature, Verifier, VerifyingKey};

    use super::*;
    use crate::secure_store::SecretStoreError;

    #[derive(Default)]
    struct MemorySecretStore {
        entries: Mutex<HashMap<String, Vec<u8>>>,
    }

    impl SecretStore for MemorySecretStore {
        fn store(&self, label: &str, secret: &[u8]) -> Result<(), SecretStoreError> {
            self.entries
                .lock()
                .unwrap()
                .insert(label.to_string(), secret.to_vec());
            Ok(())
        }

        fn load(&self, label: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
            Ok(self.entries.lock().unwrap().get(label).cloned())
        }

        fn delete(&self, label: &str) -> Result<(), SecretStoreError> {
            self.entries.lock().unwrap().remove(label);
            Ok(())
        }
    }

    #[test]
    fn identity_is_created_once_and_survives_reload() {
        let store = MemorySecretStore::default();

        let first = DeviceIdentity::load_or_create(&store, 1_700_000_000_000).unwrap();
        let second = DeviceIdentity::load_or_create(&store, 1_800_000_000_000).unwrap();

        assert_eq!(first.summary(), second.summary());
        assert_eq!(first.summary().created_at_unix_ms, 1_700_000_000_000);
        assert_eq!(first.summary().device_id.len(), 32);
        assert!(
            first
                .summary()
                .device_id
                .chars()
                .all(|c| c.is_ascii_hexdigit())
        );
        assert_eq!(first.summary().fingerprint.split(' ').count(), 16);
        assert_eq!(first.summary().fingerprint.replace(' ', "").len(), 64);
        assert_eq!(first.verifying_key_bytes(), second.verifying_key_bytes());
    }

    #[test]
    fn signatures_verify_with_the_published_public_key() {
        let store = MemorySecretStore::default();
        let identity = DeviceIdentity::load_or_create(&store, 42).unwrap();
        let message = b"nerf pairing transcript";
        let signature = Signature::from_bytes(&identity.sign(message));

        let key_bytes = STANDARD.decode(&identity.summary().public_key).unwrap();
        let verifying_key =
            VerifyingKey::from_bytes(key_bytes.as_slice().try_into().unwrap()).unwrap();
        verifying_key.verify(message, &signature).unwrap();
        assert!(
            verifying_key
                .verify(b"different message", &signature)
                .is_err()
        );
    }

    #[test]
    fn damaged_identity_fails_closed_without_overwriting() {
        let store = MemorySecretStore::default();
        store.store(IDENTITY_LABEL, b"not-json").unwrap();

        let err = DeviceIdentity::load_or_create(&store, 42).unwrap_err();
        assert!(matches!(err, CoreError::Identity(_)));
        assert_eq!(
            store.load(IDENTITY_LABEL).unwrap().unwrap(),
            b"not-json",
            "the unreadable secret must be preserved for recovery"
        );
    }

    #[test]
    fn store_failure_is_reported_not_ignored() {
        struct FailingStore;
        impl SecretStore for FailingStore {
            fn store(&self, _: &str, _: &[u8]) -> Result<(), SecretStoreError> {
                Err(SecretStoreError::ProtectionFailed("test".into()))
            }
            fn load(&self, _: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
                Ok(None)
            }
            fn delete(&self, _: &str) -> Result<(), SecretStoreError> {
                Ok(())
            }
        }

        let err = DeviceIdentity::load_or_create(&FailingStore, 42).unwrap_err();
        assert!(matches!(err, CoreError::Identity(_)));
    }
}
