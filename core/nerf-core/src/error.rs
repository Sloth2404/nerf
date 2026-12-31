use std::path::PathBuf;

use thiserror::Error;

use crate::secure_store::SecretStoreError;

/// Errors returned by the shared Nerf core.
///
/// Messages are written to be safe to show to a person: they explain what
/// failed without echoing key material or other secrets.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Could not access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Nerf could not read its saved settings: {0}")]
    Settings(String),

    #[error("Nerf could not load this device's identity: {0}")]
    Identity(String),

    #[error("Secure storage is unavailable: {0}")]
    SecureStorage(#[from] SecretStoreError),

    #[error("Nerf couldn't start its local network service: {0}")]
    Network(String),

    #[error("{0}")]
    Validation(String),

    #[error("A background task failed: {0}")]
    Task(String),
}

pub type CoreResult<T> = Result<T, CoreError>;

impl CoreError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}
