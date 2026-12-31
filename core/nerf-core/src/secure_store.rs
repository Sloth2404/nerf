use std::path::{Path, PathBuf};
use std::sync::Arc;

use thiserror::Error;

use crate::storage::atomic_write_sync;

/// Errors from the operating system's protected secret storage.
#[derive(Debug, Error)]
pub enum SecretStoreError {
    #[error("secure secret storage is not implemented for this platform yet")]
    Unavailable,

    #[error("the secret name is invalid")]
    InvalidLabel,

    #[error("the protecting operating-system API failed ({0})")]
    ProtectionFailed(String),

    #[error(
        "the protected secret could not be unlocked; it may be damaged or belong to another user"
    )]
    UnlockFailed,

    #[error("the protected secret is stored in an unsupported format")]
    InvalidFormat,

    #[error("secure storage I/O failed: {0}")]
    Io(#[from] std::io::Error),
}

/// Abstraction over a platform's protected secret storage.
///
/// Desktop uses Windows DPAPI. A future Android adapter maps labels to
/// Android Keystore entries; the shared identity logic never needs to change.
pub trait SecretStore: Send + Sync {
    /// Encrypts and persists `secret` under `label`, replacing any prior value.
    fn store(&self, label: &str, secret: &[u8]) -> Result<(), SecretStoreError>;

    /// Loads and decrypts the secret stored under `label`, or `None` if absent.
    fn load(&self, label: &str) -> Result<Option<Vec<u8>>, SecretStoreError>;

    /// Removes the secret stored under `label`, if any.
    fn delete(&self, label: &str) -> Result<(), SecretStoreError>;
}

pub(crate) fn validate_label(label: &str) -> Result<(), SecretStoreError> {
    if label.is_empty()
        || label.len() > 64
        || !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(SecretStoreError::InvalidLabel);
    }
    Ok(())
}

/// Returns the protected store for the current platform.
///
/// On Windows this is DPAPI (current-user scope). Other targets must supply a
/// platform store (for example Android Keystore) through
/// `NerfCore::initialize_with_store` until their adapter is implemented.
pub fn platform_secret_store(directory: &Path) -> Result<Arc<dyn SecretStore>, SecretStoreError> {
    #[cfg(windows)]
    {
        Ok(Arc::new(WindowsDpapiStore::new(directory)?))
    }
    #[cfg(not(windows))]
    {
        let _ = directory;
        Err(SecretStoreError::Unavailable)
    }
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };

    const ENTROPY: &[u8] = b"nerf.secure-store.v1";

    struct BlobBuffer {
        data: Vec<u8>,
    }

    impl BlobBuffer {
        fn as_blob(&self) -> CRYPT_INTEGER_BLOB {
            CRYPT_INTEGER_BLOB {
                cbData: self.data.len() as u32,
                pbData: self.data.as_ptr() as *mut u8,
            }
        }
    }

    struct ProtectedOutput {
        blob: CRYPT_INTEGER_BLOB,
    }

    impl ProtectedOutput {
        fn empty() -> Self {
            Self {
                blob: CRYPT_INTEGER_BLOB {
                    cbData: 0,
                    pbData: ptr::null_mut(),
                },
            }
        }

        fn copy_bytes(&self) -> Vec<u8> {
            if self.blob.pbData.is_null() || self.blob.cbData == 0 {
                return Vec::new();
            }
            // SAFETY: Windows wrote `cbData` initialized bytes into `pbData`.
            unsafe { std::slice::from_raw_parts(self.blob.pbData, self.blob.cbData as usize) }
                .to_vec()
        }
    }

    impl Drop for ProtectedOutput {
        fn drop(&mut self) {
            if !self.blob.pbData.is_null() {
                // SAFETY: the buffer was allocated by CryptProtectData /
                // CryptUnprotectData and must be released with LocalFree.
                unsafe {
                    LocalFree(self.blob.pbData as *mut c_void);
                }
            }
        }
    }

    pub fn protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let input = BlobBuffer {
            data: plaintext.to_vec(),
        };
        let entropy = BlobBuffer {
            data: ENTROPY.to_vec(),
        };
        let input_blob = input.as_blob();
        let entropy_blob = entropy.as_blob();
        let mut output = ProtectedOutput::empty();

        // SAFETY: all pointers refer to live buffers for the duration of the call.
        let ok = unsafe {
            CryptProtectData(
                &input_blob,
                ptr::null(),
                &entropy_blob,
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output.blob,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(output.copy_bytes())
    }

    pub fn unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let input = BlobBuffer {
            data: ciphertext.to_vec(),
        };
        let entropy = BlobBuffer {
            data: ENTROPY.to_vec(),
        };
        let input_blob = input.as_blob();
        let entropy_blob = entropy.as_blob();
        let mut output = ProtectedOutput::empty();

        // SAFETY: all pointers refer to live buffers for the duration of the call.
        let ok = unsafe {
            CryptUnprotectData(
                &input_blob,
                ptr::null_mut(),
                &entropy_blob,
                ptr::null_mut(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output.blob,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(output.copy_bytes())
    }
}

/// Windows DPAPI-backed secret store using current-user scope.
#[cfg(windows)]
pub struct WindowsDpapiStore {
    directory: PathBuf,
}

#[cfg(windows)]
impl WindowsDpapiStore {
    pub fn new(directory: &Path) -> Result<Self, SecretStoreError> {
        std::fs::create_dir_all(directory)?;
        Ok(Self {
            directory: directory.to_path_buf(),
        })
    }

    fn path_for(&self, label: &str) -> Result<PathBuf, SecretStoreError> {
        validate_label(label)?;
        Ok(self.directory.join(format!("{label}.bin")))
    }
}

#[cfg(windows)]
impl SecretStore for WindowsDpapiStore {
    fn store(&self, label: &str, secret: &[u8]) -> Result<(), SecretStoreError> {
        let path = self.path_for(label)?;
        let protected = dpapi::protect(secret).map_err(SecretStoreError::ProtectionFailed)?;
        atomic_write_sync(&path, &protected)?;
        Ok(())
    }

    fn load(&self, label: &str) -> Result<Option<Vec<u8>>, SecretStoreError> {
        let path = self.path_for(label)?;
        let protected = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(SecretStoreError::Io(err)),
        };
        if protected.is_empty() {
            return Err(SecretStoreError::UnlockFailed);
        }
        let plaintext = dpapi::unprotect(&protected).map_err(|_| SecretStoreError::UnlockFailed)?;
        Ok(Some(plaintext))
    }

    fn delete(&self, label: &str) -> Result<(), SecretStoreError> {
        let path = self.path_for(label)?;
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(err) => Err(SecretStoreError::Io(err)),
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trips_and_rejects_tampering() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = WindowsDpapiStore::new(dir.path()).expect("store");

        assert!(
            store
                .load("device-identity")
                .expect("load missing")
                .is_none()
        );

        let secret = b"a very small secret for the DPAPI round-trip";
        store.store("device-identity", secret).expect("store");
        let loaded = store
            .load("device-identity")
            .expect("load")
            .expect("present");
        assert_eq!(loaded, secret);

        // Ciphertext on disk must not contain the plaintext.
        let on_disk = std::fs::read(dir.path().join("device-identity.bin")).expect("read blob");
        assert!(!on_disk.windows(secret.len()).any(|window| window == secret));

        // A flipped bit must fail closed rather than return garbage.
        let mut tampered = on_disk.clone();
        let middle = tampered.len() / 2;
        tampered[middle] ^= 0xff;
        std::fs::write(dir.path().join("device-identity.bin"), tampered).expect("tamper");
        assert!(matches!(
            store.load("device-identity"),
            Err(SecretStoreError::UnlockFailed)
        ));

        store.store("device-identity", secret).expect("re-store");
        store.delete("device-identity").expect("delete");
        assert!(
            store
                .load("device-identity")
                .expect("load deleted")
                .is_none()
        );
    }

    #[test]
    fn invalid_labels_are_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = WindowsDpapiStore::new(dir.path()).expect("store");
        assert!(matches!(
            store.store("../escaped", b"secret"),
            Err(SecretStoreError::InvalidLabel)
        ));
        assert!(matches!(
            store.store("UPPER", b"secret"),
            Err(SecretStoreError::InvalidLabel)
        ));
    }
}
