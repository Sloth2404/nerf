//! Local-only transfer history persistence (last 200 records).

use std::path::Path;

use tokio::sync::Mutex;

use crate::models::HistoryRecord;
use crate::storage::{atomic_write, unix_time_ms};

pub const MAX_HISTORY_RECORDS: usize = 200;

pub(super) fn load_history(path: &Path) -> Vec<HistoryRecord> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(err) => {
            tracing::warn!(error = %err, "Could not read transfer history; starting with an empty list");
            return Vec::new();
        }
    };
    match serde_json::from_slice::<Vec<HistoryRecord>>(&bytes) {
        Ok(mut records) => {
            records.truncate(MAX_HISTORY_RECORDS);
            records
        }
        Err(err) => {
            let backup = path.with_file_name(format!("history.corrupt-{}.json", unix_time_ms()));
            let _ = std::fs::rename(path, &backup);
            tracing::warn!(error = %err, backup = %backup.display(), "Transfer history was unreadable; backed it up and started fresh");
            Vec::new()
        }
    }
}

pub(super) async fn save_history(path: &Path, lock: &Mutex<()>, records: &[HistoryRecord]) {
    let _guard = lock.lock().await;
    let mut bytes = match serde_json::to_vec_pretty(records) {
        Ok(bytes) => bytes,
        Err(err) => {
            tracing::warn!(error = %err, "Could not encode transfer history");
            return;
        }
    };
    bytes.push(b'\n');
    if let Err(err) = atomic_write(path, &bytes).await {
        tracing::warn!(error = %err, "Could not save transfer history");
    }
}
