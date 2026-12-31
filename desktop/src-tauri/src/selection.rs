use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;
use thiserror::Error;

pub const MAX_SELECTION_ITEMS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    File,
    Folder,
}

/// One top-level item staged in the Send screen.
///
/// Only metadata is read here. File contents are never opened or copied, and
/// folders are not recursively walked in the foundation stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedItem {
    pub path: String,
    pub name: String,
    pub kind: ItemKind,
    pub size_bytes: Option<u64>,
    pub extension: Option<String>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SelectionError {
    #[error("Add up to {MAX_SELECTION_ITEMS} items at a time.")]
    TooMany,
    #[error(
        "None of those items could be read. They may have been moved, or you may not have permission to open them."
    )]
    NoneReadable,
}

fn dedupe_key(raw: &str) -> String {
    if cfg!(windows) {
        raw.to_lowercase()
    } else {
        raw.to_string()
    }
}

/// Reads lightweight metadata for user-selected paths, skipping missing,
/// special, and duplicate entries. Returns an error only when nothing usable
/// remains or the caller exceeds the per-batch limit.
pub fn inspect_paths_blocking(paths: &[String]) -> Result<Vec<SelectedItem>, SelectionError> {
    if paths.len() > MAX_SELECTION_ITEMS {
        return Err(SelectionError::TooMany);
    }

    let mut seen = HashSet::new();
    let mut items = Vec::new();

    for raw in paths {
        if raw.is_empty() {
            continue;
        }

        let path = Path::new(raw);
        let Ok(metadata) = std::fs::metadata(path) else {
            continue;
        };

        let kind = if metadata.is_dir() {
            ItemKind::Folder
        } else if metadata.is_file() {
            ItemKind::File
        } else {
            // Sockets, devices, and other special files are never transferable.
            continue;
        };

        if !seen.insert(dedupe_key(raw)) {
            continue;
        }

        let name = path
            .file_name()
            .map(|part| part.to_string_lossy().into_owned())
            .filter(|part| !part.is_empty())
            .unwrap_or_else(|| raw.clone());

        let (size_bytes, extension) = match kind {
            ItemKind::File => (
                Some(metadata.len()),
                path.extension()
                    .map(|ext| ext.to_string_lossy().to_lowercase())
                    .filter(|ext| !ext.is_empty()),
            ),
            ItemKind::Folder => (None, None),
        };

        items.push(SelectedItem {
            path: raw.clone(),
            name,
            kind,
            size_bytes,
            extension,
        });
    }

    if items.is_empty() {
        Err(SelectionError::NoneReadable)
    } else {
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_file_and_folder_metadata_without_touching_contents() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("Holiday.Photo.JPG");
        std::fs::write(&file, vec![7u8; 4096]).unwrap();
        let folder = dir.path().join("Album");
        std::fs::create_dir(&folder).unwrap();

        let paths = vec![
            file.to_string_lossy().into_owned(),
            folder.to_string_lossy().into_owned(),
        ];
        let items = inspect_paths_blocking(&paths).unwrap();
        assert_eq!(items.len(), 2);

        assert_eq!(items[0].name, "Holiday.Photo.JPG");
        assert_eq!(items[0].kind, ItemKind::File);
        assert_eq!(items[0].size_bytes, Some(4096));
        assert_eq!(items[0].extension.as_deref(), Some("jpg"));

        assert_eq!(items[1].name, "Album");
        assert_eq!(items[1].kind, ItemKind::Folder);
        assert_eq!(items[1].size_bytes, None);
        assert_eq!(items[1].extension, None);
    }

    #[test]
    fn duplicates_missing_paths_and_empty_input_are_handled_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.txt");
        std::fs::write(&file, b"hello").unwrap();

        let file_string = file.to_string_lossy().into_owned();
        let with_duplicate = vec![file_string.clone(), file_string.clone()];
        assert_eq!(inspect_paths_blocking(&with_duplicate).unwrap().len(), 1);

        let missing = dir.path().join("gone.txt").to_string_lossy().into_owned();
        assert_eq!(
            inspect_paths_blocking(&[file_string, missing])
                .unwrap()
                .len(),
            1,
            "one readable item survives a missing sibling"
        );
        assert_eq!(
            inspect_paths_blocking(&[]),
            Err(SelectionError::NoneReadable)
        );
        assert_eq!(
            inspect_paths_blocking(&[dir.path().join("missing").to_string_lossy().into_owned()]),
            Err(SelectionError::NoneReadable)
        );
    }

    #[test]
    fn oversized_batches_are_rejected() {
        let paths = vec!["x".to_string(); MAX_SELECTION_ITEMS + 1];
        assert_eq!(inspect_paths_blocking(&paths), Err(SelectionError::TooMany));
    }
}
