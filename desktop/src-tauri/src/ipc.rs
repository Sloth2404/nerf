use nerf_core::{BootstrapPayload, CoreError};
use serde::Serialize;

/// Serializable error shape returned by every Tauri command.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    pub code: &'static str,
    pub message: String,
}

impl IpcError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<CoreError> for IpcError {
    fn from(err: CoreError) -> Self {
        let code = match &err {
            CoreError::Validation(_) => "validation",
            CoreError::Settings(_) => "settings",
            CoreError::Identity(_) | CoreError::SecureStorage(_) => "identity",
            CoreError::Io { .. } => "io",
            CoreError::Network(_) => "network",
            CoreError::Task(_) => "internal",
        };
        let message = match &err {
            CoreError::Task(detail) => {
                tracing::error!(%detail, "Core background task failed");
                "Nerf hit an internal error. Please try again.".to_string()
            }
            _ => err.to_string(),
        };
        Self { code, message }
    }
}

/// Desktop-only facts layered on top of the shared core bootstrap payload.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopRuntime {
    pub launch_at_startup: bool,
    pub data_dir: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopBootstrap {
    #[serde(flatten)]
    pub core: BootstrapPayload,
    pub runtime: DesktopRuntime,
}
