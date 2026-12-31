//! Manifest building/validation and the receiver's resumable file workspace.
//!
//! Files are streamed in verified chunks into hidden temporary files. A
//! transfer's files are only renamed into their final paths after every file
//! has passed its whole-file SHA-256 check. Failed connections keep the
//! workspace so a later retry can continue from the persisted verified offset;
//! explicit cancellation or discard removes everything the workspace created.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom};
use uuid::Uuid;

use crate::models::{TransferItemKind, TransferItemSummary};
use crate::protocol::{
    MAX_MANIFEST_ENTRIES, MAX_MANIFEST_FILES, MAX_MANIFEST_TOP_LEVEL, MAX_PATH_BYTES,
    MAX_PATH_DEPTH, ManifestEntry, ManifestKind, ResumeFileState,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestPlan {
    pub entries: Vec<ManifestEntry>,
    pub top_level: Vec<TransferItemSummary>,
    pub total_bytes: u64,
    pub total_files: u32,
    pub folder_count: u32,
    pub source_paths: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedManifest {
    pub entries: Vec<ManifestEntry>,
    pub top_level: Vec<TransferItemSummary>,
    pub total_bytes: u64,
    pub total_files: u32,
    pub folder_count: u32,
}

pub fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn is_link_like(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Rejects path segments that could escape a destination or create ambiguous
/// files on Windows (and conservatively on every platform).
fn validate_segment(segment: &str) -> Result<(), ()> {
    if segment.is_empty()
        || segment == "."
        || segment == ".."
        || segment.len() > 255
        || segment.ends_with('.')
        || segment.ends_with(' ')
    {
        return Err(());
    }
    for ch in segment.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*' | '/' | '\\') {
            return Err(());
        }
    }
    let stem = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if reserved {
        return Err(());
    }
    Ok(())
}

struct BuildContext {
    entries: Vec<ManifestEntry>,
    total_bytes: u64,
    total_files: u32,
}

fn push_entry(
    ctx: &mut BuildContext,
    path: String,
    kind: ManifestKind,
    size: u64,
) -> Result<(), String> {
    if path.len() > MAX_PATH_BYTES {
        return Err("A file path in this selection is too long to send.".into());
    }
    if path.split('/').count() > MAX_PATH_DEPTH {
        return Err("A folder is nested too deeply to send. The limit is 32 levels.".into());
    }
    if ctx.entries.len() >= MAX_MANIFEST_ENTRIES {
        return Err(format!(
            "This selection has more than {MAX_MANIFEST_ENTRIES} items. Choose a smaller folder."
        ));
    }
    if kind == ManifestKind::File {
        if ctx.total_files as usize >= MAX_MANIFEST_FILES {
            return Err(format!(
                "This selection has more than {MAX_MANIFEST_FILES} files. Choose a smaller folder."
            ));
        }
        ctx.total_files = ctx
            .total_files
            .checked_add(1)
            .ok_or_else(|| "This selection is too large to send.".to_string())?;
        ctx.total_bytes = ctx
            .total_bytes
            .checked_add(size)
            .ok_or_else(|| "This selection's total size is too large to send.".to_string())?;
    }
    ctx.entries.push(ManifestEntry { path, kind, size });
    Ok(())
}

fn walk_directory(
    dir: &Path,
    relative_prefix: &str,
    depth: usize,
    ctx: &mut BuildContext,
) -> Result<u64, String> {
    let mut children = fs::read_dir(dir)
        .map_err(|err| {
            format!(
                "Nerf couldn't read the folder \"{}\": {err}",
                relative_prefix
            )
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("Nerf couldn't read the folder \"{relative_prefix}\": {err}"))?;
    children.sort_by_key(|entry| entry.file_name());

    let mut directory_bytes = 0u64;
    for child in children {
        let file_name = child.file_name();
        let name = file_name.to_str().ok_or_else(|| {
            "A file or folder name isn't valid Unicode and can't be sent.".to_string()
        })?;
        validate_segment(name).map_err(|_| {
            format!(
                "A file or folder named \"{name}\" can't be sent safely. Rename it and try again."
            )
        })?;
        if depth + 1 > MAX_PATH_DEPTH {
            return Err("A folder is nested too deeply to send. The limit is 32 levels.".into());
        }

        let relative = format!("{relative_prefix}/{name}");
        let metadata = fs::symlink_metadata(child.path())
            .map_err(|err| format!("Nerf couldn't inspect \"{relative}\": {err}"))?;
        if is_link_like(&metadata) {
            return Err(format!(
                "Symbolic links and junctions aren't supported in transfers yet: \"{relative}\". Remove the link or choose a different folder."
            ));
        }

        if metadata.is_dir() {
            push_entry(ctx, relative.clone(), ManifestKind::Directory, 0)?;
            let bytes = walk_directory(&child.path(), &relative, depth + 1, ctx)?;
            directory_bytes = directory_bytes
                .checked_add(bytes)
                .ok_or_else(|| "This selection's total size is too large to send.".to_string())?;
        } else if metadata.is_file() {
            push_entry(ctx, relative, ManifestKind::File, metadata.len())?;
            directory_bytes = directory_bytes
                .checked_add(metadata.len())
                .ok_or_else(|| "This selection's total size is too large to send.".to_string())?;
        } else {
            return Err(format!(
                "\"{relative}\" isn't a regular file or folder, so it can't be sent."
            ));
        }
    }
    Ok(directory_bytes)
}

/// Builds a transfer manifest from selected files/folders. Reads metadata and
/// directory entries only, never file contents. Blocking; run off the runtime.
pub fn build_manifest(paths: &[String]) -> Result<ManifestPlan, String> {
    if paths.is_empty() {
        return Err("Choose at least one file or folder to send.".into());
    }
    if paths.len() > MAX_MANIFEST_TOP_LEVEL {
        return Err(format!(
            "Choose up to {MAX_MANIFEST_TOP_LEVEL} items per transfer."
        ));
    }

    let mut ctx = BuildContext {
        entries: Vec::new(),
        total_bytes: 0,
        total_files: 0,
    };
    let mut top_level = Vec::new();
    let mut folder_count = 0u32;
    let mut top_names = HashSet::new();

    for raw in paths {
        let path = Path::new(raw);
        let metadata = fs::symlink_metadata(path).map_err(|_| {
            "One of the selected items is no longer available. Add it again.".to_string()
        })?;
        if is_link_like(&metadata) {
            return Err("Symbolic links and junctions aren't supported in transfers yet.".into());
        }
        let name = path
            .file_name()
            .and_then(|part| part.to_str())
            .ok_or_else(|| "A selected item has a name that can't be sent.".to_string())?;
        validate_segment(name).map_err(|_| {
            format!("The item \"{name}\" can't be sent safely. Rename it and try again.")
        })?;
        if !top_names.insert(name.to_lowercase()) {
            return Err(format!(
                "Two selected items are both named \"{name}\". Choose them separately or rename one."
            ));
        }

        if metadata.is_file() {
            push_entry(
                &mut ctx,
                name.to_string(),
                ManifestKind::File,
                metadata.len(),
            )?;
            top_level.push(TransferItemSummary {
                name: name.to_string(),
                kind: TransferItemKind::File,
                size_bytes: Some(metadata.len()),
            });
        } else if metadata.is_dir() {
            push_entry(&mut ctx, name.to_string(), ManifestKind::Directory, 0)?;
            folder_count = folder_count
                .checked_add(1)
                .ok_or_else(|| "This selection is too large to send.".to_string())?;
            let folder_bytes = walk_directory(path, name, 1, &mut ctx)?;
            top_level.push(TransferItemSummary {
                name: name.to_string(),
                kind: TransferItemKind::Folder,
                size_bytes: Some(folder_bytes),
            });
        } else {
            return Err("Only regular files and folders can be sent.".into());
        }
    }

    Ok(ManifestPlan {
        entries: ctx.entries,
        top_level,
        total_bytes: ctx.total_bytes,
        total_files: ctx.total_files,
        folder_count,
        source_paths: paths.to_vec(),
    })
}

/// Validates an untrusted manifest received from a peer before the user is
/// asked to approve it. Enforces limits, safe path components, consistent
/// directory structure, case-insensitive uniqueness, and size totals.
pub fn validate_transfer_request(
    request_id: &str,
    entries: &[ManifestEntry],
    claimed_total_bytes: u64,
) -> Result<ValidatedManifest, String> {
    if request_id.is_empty()
        || request_id.len() > 64
        || !request_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("The transfer request ID is invalid.".into());
    }
    if entries.is_empty() {
        return Err("The transfer request is empty.".into());
    }
    if entries.len() > MAX_MANIFEST_ENTRIES {
        return Err("The transfer request contains too many items.".into());
    }

    let mut kinds: HashMap<String, ManifestKind> = HashMap::new();
    let mut total_files = 0u32;
    let mut total_bytes = 0u64;

    for entry in entries {
        let path = &entry.path;
        if path.is_empty()
            || path.len() > MAX_PATH_BYTES
            || path.starts_with('/')
            || path.ends_with('/')
            || path.contains("//")
        {
            return Err("The transfer request contains an unsafe path.".into());
        }
        let segments: Vec<&str> = path.split('/').collect();
        if segments.len() > MAX_PATH_DEPTH {
            return Err("The transfer request contains a folder nested too deeply.".into());
        }
        for segment in &segments {
            validate_segment(segment)
                .map_err(|_| "The transfer request contains an unsafe file name.".to_string())?;
        }
        let key = path.to_lowercase();
        if kinds.insert(key, entry.kind).is_some() {
            return Err("The transfer request lists the same path twice.".into());
        }

        match entry.kind {
            ManifestKind::File => {
                total_files = total_files
                    .checked_add(1)
                    .ok_or_else(|| "The transfer request is too large.".to_string())?;
                if total_files as usize > MAX_MANIFEST_FILES {
                    return Err("The transfer request contains too many files.".into());
                }
                total_bytes = total_bytes
                    .checked_add(entry.size)
                    .ok_or_else(|| "The transfer request is too large.".to_string())?;
            }
            ManifestKind::Directory => {
                if entry.size != 0 {
                    return Err("The transfer request describes a folder with a file size.".into());
                }
            }
        }
    }

    if total_bytes != claimed_total_bytes {
        return Err("The transfer request's total size doesn't match its files.".into());
    }

    // Every non-root entry must live inside a declared directory.
    for entry in entries {
        let Some((parent, _)) = entry.path.rsplit_once('/') else {
            continue;
        };
        match kinds.get(&parent.to_lowercase()) {
            Some(ManifestKind::Directory) => {}
            _ => return Err("The transfer request has an invalid folder structure.".into()),
        }
    }

    let mut roots = Vec::new();
    let mut folder_sizes: HashMap<String, u64> = HashMap::new();
    let mut folder_count = 0u32;

    for entry in entries {
        if !entry.path.contains('/') {
            if roots.len() >= MAX_MANIFEST_TOP_LEVEL {
                return Err("The transfer request contains too many top-level items.".into());
            }
            if entry.kind == ManifestKind::Directory {
                folder_count += 1;
            }
            roots.push((entry.path.clone(), entry.kind, entry.size));
        }
    }
    if roots.is_empty() {
        return Err("The transfer request has no top-level items.".into());
    }
    for entry in entries {
        if entry.kind == ManifestKind::File {
            if let Some((root_name, _)) = entry.path.split_once('/') {
                let total = folder_sizes.entry(root_name.to_lowercase()).or_insert(0);
                *total = total.saturating_add(entry.size);
            }
        }
    }

    let top_level = roots
        .into_iter()
        .map(|(name, kind, size)| {
            let kind = match kind {
                ManifestKind::File => TransferItemKind::File,
                ManifestKind::Directory => TransferItemKind::Folder,
            };
            let size_bytes = match kind {
                TransferItemKind::File => Some(size),
                TransferItemKind::Folder => {
                    Some(*folder_sizes.get(&name.to_lowercase()).unwrap_or(&0))
                }
            };
            TransferItemSummary {
                name,
                kind,
                size_bytes,
            }
        })
        .collect();

    Ok(ValidatedManifest {
        entries: entries.to_vec(),
        top_level,
        total_bytes,
        total_files,
        folder_count,
    })
}

// ---------------------------------------------------------------------------
// Resumable receiver workspace
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiveFileTarget {
    pub ordinal: usize,
    pub entry_index: usize,
    pub name: String,
    pub final_path: PathBuf,
    pub temp_path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileProgress {
    /// Contiguous bytes verified by per-chunk SHA-256.
    pub verified_bytes: u64,
    /// Whole-file SHA-256 and size verified through a FileEnd message.
    pub verified: bool,
}

struct PendingFile {
    file: File,
    ordinal: usize,
}

/// Owns all destination paths for one incoming transfer, tracks per-file
/// verified progress, and guarantees failed/uncommitted transfers can clean up
/// exactly what they created. Serializable for crash/restart resume.
#[derive(Serialize, Deserialize)]
pub struct ReceiveWorkspace {
    pub save_dir: PathBuf,
    pub files: Vec<ReceiveFileTarget>,
    pub progress: Vec<FileProgress>,
    dir_paths: Vec<PathBuf>,
    created_dirs: Vec<PathBuf>,
    finalized_files: Vec<PathBuf>,
    #[serde(skip)]
    pending: Option<PendingFile>,
    committed: bool,
}

impl Clone for ReceiveWorkspace {
    /// Clones the durable state for checkpoints/persistence. The transient open
    /// write handle is intentionally not cloned.
    fn clone(&self) -> Self {
        Self {
            save_dir: self.save_dir.clone(),
            files: self.files.clone(),
            progress: self.progress.clone(),
            dir_paths: self.dir_paths.clone(),
            created_dirs: self.created_dirs.clone(),
            finalized_files: self.finalized_files.clone(),
            pending: None,
            committed: self.committed,
        }
    }
}

fn remap_entry_path(
    relative: &str,
    chosen_roots: &HashMap<String, String>,
) -> Result<PathBuf, String> {
    let mut segments = relative.split('/');
    let first = segments
        .next()
        .ok_or_else(|| "The transfer contained an empty path.".to_string())?;
    let root = chosen_roots
        .get(&first.to_lowercase())
        .ok_or_else(|| "The transfer contained an unknown top-level folder.".to_string())?;
    let mut path = PathBuf::from(root);
    for segment in segments {
        path.push(segment);
    }
    Ok(path)
}

fn suffixed_name(base: &str, kind: ManifestKind, index: u32) -> String {
    match kind {
        ManifestKind::Directory => format!("{base} ({index})"),
        ManifestKind::File => {
            let path = Path::new(base);
            let stem = path
                .file_stem()
                .and_then(|part| part.to_str())
                .unwrap_or(base);
            match path.extension().and_then(|part| part.to_str()) {
                Some(ext) if !ext.is_empty() => format!("{stem} ({index}).{ext}"),
                _ => format!("{stem} ({index})"),
            }
        }
    }
}

impl ReceiveWorkspace {
    /// Resolves destination paths without touching existing files: each
    /// top-level item gets a fresh, non-conflicting name in `download_dir`.
    /// Blocking filesystem inspection; call from a blocking task.
    pub fn prepare(download_dir: &Path, manifest: &ValidatedManifest) -> Result<Self, String> {
        fs::create_dir_all(download_dir).map_err(|err| {
            format!(
                "Nerf couldn't open the download folder {}: {err}",
                download_dir.display()
            )
        })?;

        let mut chosen_roots: HashMap<String, String> = HashMap::new();
        let mut reserved: HashSet<String> = HashSet::new();

        for entry in manifest
            .entries
            .iter()
            .filter(|entry| !entry.path.contains('/'))
        {
            let base = entry.path.as_str();
            let mut index = 0u32;
            let chosen = loop {
                let candidate = if index == 0 {
                    base.to_string()
                } else {
                    suffixed_name(base, entry.kind, index)
                };
                let key = candidate.to_lowercase();
                let on_disk = match fs::symlink_metadata(download_dir.join(&candidate)) {
                    Ok(_) => true,
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => false,
                    Err(err) => {
                        return Err(format!("Nerf couldn't inspect the download folder: {err}"));
                    }
                };
                if !on_disk && !reserved.contains(&key) {
                    reserved.insert(key);
                    break candidate;
                }
                index += 1;
                if index > 10_000 {
                    return Err("Too many duplicate names in the download folder.".into());
                }
            };
            chosen_roots.insert(base.to_lowercase(), chosen);
        }

        let mut dir_paths = Vec::new();
        let mut seen_dirs = HashSet::new();
        let mut files = Vec::new();

        for (entry_index, entry) in manifest.entries.iter().enumerate() {
            let relative = remap_entry_path(&entry.path, &chosen_roots)?;
            let final_path = download_dir.join(&relative);
            match entry.kind {
                ManifestKind::Directory => {
                    if seen_dirs.insert(final_path.to_string_lossy().to_lowercase()) {
                        dir_paths.push(final_path);
                    }
                }
                ManifestKind::File => {
                    let ordinal = files.len();
                    let name = final_path
                        .file_name()
                        .and_then(|part| part.to_str())
                        .unwrap_or("file")
                        .to_string();
                    let parent = final_path
                        .parent()
                        .ok_or_else(|| "The transfer contained an unsafe path.".to_string())?;
                    let temp_path = parent.join(format!(".nerf-{}.part", Uuid::new_v4().simple()));
                    files.push(ReceiveFileTarget {
                        ordinal,
                        entry_index,
                        name,
                        final_path,
                        temp_path,
                        size: entry.size,
                    });
                }
            }
        }
        dir_paths.sort_by_key(|path| path.components().count());
        let progress = vec![FileProgress::default(); files.len()];

        Ok(Self {
            save_dir: download_dir.to_path_buf(),
            files,
            progress,
            dir_paths,
            created_dirs: Vec::new(),
            finalized_files: Vec::new(),
            pending: None,
            committed: false,
        })
    }

    /// Validates a workspace loaded from disk. Missing/truncated temp files are
    /// reconciled against the persisted verified offsets so a sender can safely
    /// resume from the returned state. Returns false if the state is unsafe.
    pub fn restore_validate(&mut self) -> bool {
        if !self.save_dir.is_dir() || self.files.len() != self.progress.len() {
            return false;
        }
        let save_dir = self.save_dir.clone();
        for (target, progress) in self.files.iter_mut().zip(self.progress.iter_mut()) {
            if !target.final_path.starts_with(&save_dir) || !target.temp_path.starts_with(&save_dir)
            {
                return false;
            }
            let Some(temp_name) = target.temp_path.file_name().and_then(|name| name.to_str())
            else {
                return false;
            };
            if !temp_name.starts_with(".nerf-") || !temp_name.ends_with(".part") {
                return false;
            }
            if progress.verified_bytes > target.size {
                progress.verified_bytes = 0;
                progress.verified = false;
            }

            let temp_meta = fs::metadata(&target.temp_path).ok().filter(|m| m.is_file());
            match temp_meta {
                Some(meta) => {
                    let len = meta.len();
                    if progress.verified {
                        if len == target.size {
                            progress.verified_bytes = target.size;
                        } else {
                            progress.verified = false;
                            progress.verified_bytes = 0;
                            let _ = fs::OpenOptions::new()
                                .write(true)
                                .open(&target.temp_path)
                                .and_then(|file| file.set_len(0));
                        }
                    } else if len < progress.verified_bytes {
                        // Fewer durable bytes than the journal claimed.
                        progress.verified_bytes = len;
                    } else if len > progress.verified_bytes {
                        // Drop an unverified tail left by a crash.
                        let _ = fs::OpenOptions::new()
                            .write(true)
                            .open(&target.temp_path)
                            .and_then(|file| file.set_len(progress.verified_bytes));
                    }
                }
                None => {
                    progress.verified = false;
                    progress.verified_bytes = 0;
                }
            }
        }

        self.created_dirs
            .retain(|dir| dir.starts_with(&save_dir) && dir.is_dir());
        self.finalized_files.clear();
        self.dir_paths.retain(|dir| dir.starts_with(&save_dir));
        self.pending = None;
        self.committed = false;
        true
    }

    pub fn resume_states(&self) -> Vec<ResumeFileState> {
        self.progress
            .iter()
            .map(|progress| ResumeFileState {
                verified_bytes: progress.verified_bytes,
                verified: progress.verified,
            })
            .collect()
    }

    pub fn verified_totals(&self) -> (u64, u32) {
        let mut bytes = 0u64;
        let mut files = 0u32;
        for progress in &self.progress {
            bytes = bytes.saturating_add(progress.verified_bytes);
            if progress.verified {
                files = files.saturating_add(1);
            }
        }
        (bytes, files)
    }

    /// Creates declared directories (including empty ones) before accepting.
    pub async fn create_directories(&mut self) -> Result<(), String> {
        for dir in &self.dir_paths {
            match tokio::fs::create_dir(dir).await {
                Ok(()) => self.created_dirs.push(dir.clone()),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                    let is_dir = tokio::fs::metadata(dir)
                        .await
                        .map(|meta| meta.is_dir())
                        .unwrap_or(false);
                    if !is_dir {
                        return Err(format!(
                            "Nerf couldn't create the folder \"{}\": a file with that name already exists.",
                            dir.file_name().and_then(|n| n.to_str()).unwrap_or("folder")
                        ));
                    }
                }
                Err(err) => {
                    return Err(format!(
                        "Nerf couldn't create the folder \"{}\": {err}",
                        dir.file_name().and_then(|n| n.to_str()).unwrap_or("folder")
                    ));
                }
            }
        }
        Ok(())
    }

    /// Opens (or creates) the temp file for a file and positions it at the
    /// persisted verified offset. Any unverified tail is truncated first.
    pub async fn open_file(&mut self, ordinal: usize) -> Result<(), String> {
        let target = self
            .files
            .get(ordinal)
            .cloned()
            .ok_or_else(|| "The transfer referenced an unknown file.".to_string())?;
        let progress = self
            .progress
            .get(ordinal)
            .copied()
            .ok_or_else(|| "The transfer lost a file's progress.".to_string())?;
        if progress.verified {
            return Err("The transfer tried to reopen an already verified file.".into());
        }
        self.pending = None;
        let mut file = tokio::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&target.temp_path)
            .await
            .map_err(|err| format!("Nerf couldn't open a temporary file: {err}"))?;
        file.set_len(progress.verified_bytes).await.map_err(|err| {
            format!(
                "Nerf couldn't prepare \"{}\" for resume: {err}",
                target.name
            )
        })?;
        file.seek(SeekFrom::Start(progress.verified_bytes))
            .await
            .map_err(|err| format!("Nerf couldn't seek in \"{}\": {err}", target.name))?;
        self.pending = Some(PendingFile { file, ordinal });
        Ok(())
    }

    /// Appends one verified chunk at the next expected offset.
    pub async fn write_chunk(
        &mut self,
        ordinal: usize,
        offset: u64,
        bytes: &[u8],
    ) -> Result<(), String> {
        let target = self
            .files
            .get(ordinal)
            .ok_or_else(|| "The transfer referenced an unknown file.".to_string())?;
        let progress = &mut self.progress[ordinal];
        if offset != progress.verified_bytes {
            return Err("The sender sent data at an unexpected file offset.".into());
        }
        let end = offset
            .checked_add(bytes.len() as u64)
            .ok_or_else(|| "The file is larger than expected.".to_string())?;
        if end > target.size {
            return Err("The sender tried to send more data than the file's declared size.".into());
        }
        let pending = self
            .pending
            .as_mut()
            .ok_or_else(|| "The transfer sent file data out of order.".to_string())?;
        if pending.ordinal != ordinal {
            return Err("The transfer mixed data from two files.".into());
        }
        pending
            .file
            .write_all(bytes)
            .await
            .map_err(|err| format!("Nerf couldn't save file data: {err}"))?;
        progress.verified_bytes = end;
        Ok(())
    }

    /// Whole-file verification: closes the write handle, hashes the complete
    /// temp file from disk, and marks the file verified when size + SHA-256
    /// match the sender's FileEnd message.
    pub async fn verify_file_end(
        &mut self,
        ordinal: usize,
        expected_sha256_hex: &str,
        expected_size: u64,
    ) -> Result<(), String> {
        self.pending = None;
        let target = self
            .files
            .get(ordinal)
            .cloned()
            .ok_or_else(|| "The transfer referenced an unknown file.".to_string())?;
        let progress = self.progress[ordinal];
        if progress.verified {
            return Ok(());
        }
        if expected_size != target.size || progress.verified_bytes != target.size {
            return Err(format!(
                "The received file \"{}\" didn't match its declared size.",
                target.name
            ));
        }

        // Ensure a zero-byte file has a temp file to rename at finalize.
        if !target.temp_path.exists() {
            let _ = tokio::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&target.temp_path)
                .await;
        }

        let mut file = tokio::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&target.temp_path)
            .await
            .map_err(|err| format!("Nerf couldn't verify \"{}\": {err}", target.name))?;
        file.sync_all()
            .await
            .map_err(|err| format!("Nerf couldn't flush \"{}\" to disk: {err}", target.name))?;
        file.seek(SeekFrom::Start(0))
            .await
            .map_err(|err| format!("Nerf couldn't read \"{}\": {err}", target.name))?;

        let mut hasher = Sha256::new();
        let mut buffer = vec![0u8; 1024 * 1024];
        let mut total = 0u64;
        loop {
            let read = file
                .read(&mut buffer)
                .await
                .map_err(|err| format!("Nerf couldn't read \"{}\": {err}", target.name))?;
            if read == 0 {
                break;
            }
            total += read as u64;
            hasher.update(&buffer[..read]);
        }
        if total != target.size {
            return Err(format!(
                "The received file \"{}\" didn't match its declared size.",
                target.name
            ));
        }
        let actual = hex_lower(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected_sha256_hex) {
            return Err(format!(
                "The SHA-256 check failed for \"{}\". The file wasn't saved.",
                target.name
            ));
        }
        self.progress[ordinal].verified = true;
        Ok(())
    }

    /// Renames every verified temp file into its final path. Called only after
    /// all files have verified. On error the caller runs `cleanup`, which also
    /// removes files already renamed by this method.
    pub async fn finalize(&mut self) -> Result<(), String> {
        self.pending = None;
        if self.files.len() != self.progress.len()
            || self.progress.iter().any(|progress| !progress.verified)
        {
            return Err("The transfer isn't fully verified yet.".into());
        }
        for target in &self.files {
            let exists = tokio::fs::symlink_metadata(&target.final_path)
                .await
                .is_ok();
            if exists {
                return Err(format!(
                    "A file named \"{}\" appeared in the download folder during the transfer. It wasn't overwritten.",
                    target.name
                ));
            }
            if tokio::fs::symlink_metadata(&target.temp_path)
                .await
                .is_err()
            {
                return Err(format!(
                    "The temporary file for \"{}\" disappeared before it could be saved.",
                    target.name
                ));
            }
            tokio::fs::rename(&target.temp_path, &target.final_path)
                .await
                .map_err(|err| format!("Nerf couldn't finish saving \"{}\": {err}", target.name))?;
            self.finalized_files.push(target.final_path.clone());
        }
        Ok(())
    }

    /// Marks the transfer complete so cleanup becomes a no-op.
    pub fn commit(&mut self) {
        self.committed = true;
        self.pending = None;
        self.finalized_files.clear();
        self.created_dirs.clear();
        self.dir_paths.clear();
    }

    /// Removes temporary files, finalized files from an incomplete finalize
    /// step, and created directories (reverse order, only if empty). Best
    /// effort; after a successful commit this is a no-op.
    pub async fn cleanup(&mut self) {
        if self.committed {
            return;
        }
        self.pending = None;
        for target in &self.files {
            let _ = tokio::fs::remove_file(&target.temp_path).await;
        }
        for path in self.finalized_files.drain(..) {
            let _ = tokio::fs::remove_file(&path).await;
        }
        for dir in self.created_dirs.drain(..).rev() {
            let _ = tokio::fs::remove_dir(&dir).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    fn sample_manifest(dir: &Path) -> ManifestPlan {
        let folder = dir.join("Album");
        fs::create_dir_all(folder.join("sub")).unwrap();
        fs::write(folder.join("one.txt"), b"hello").unwrap();
        fs::write(folder.join("sub").join("two.bin"), [1u8, 2, 3]).unwrap();
        let file = dir.join("notes.txt");
        fs::write(&file, b"notes").unwrap();
        build_manifest(&[
            file.to_string_lossy().into_owned(),
            folder.to_string_lossy().into_owned(),
        ])
        .unwrap()
    }

    #[test]
    fn manifest_expands_folders_and_totals_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let plan = sample_manifest(dir.path());
        assert_eq!(plan.total_files, 3);
        assert_eq!(plan.folder_count, 1);
        assert_eq!(plan.total_bytes, 5 + 3 + 5);
        assert_eq!(plan.top_level.len(), 2);
        assert_eq!(plan.top_level[1].name, "Album");
        assert_eq!(plan.top_level[1].size_bytes, Some(8));
        let paths: Vec<&str> = plan.entries.iter().map(|e| e.path.as_str()).collect();
        assert!(paths.contains(&"Album/sub/two.bin"));
        let validated =
            validate_transfer_request("req-1", &plan.entries, plan.total_bytes).unwrap();
        assert_eq!(validated.total_files, 3);
        assert_eq!(validated.folder_count, 1);
    }

    #[test]
    fn validation_rejects_traversal_duplicates_and_mismatched_totals() {
        let entry = |path: &str, kind: ManifestKind, size: u64| ManifestEntry {
            path: path.into(),
            kind,
            size,
        };
        assert!(
            validate_transfer_request("r", &[entry("../escape.txt", ManifestKind::File, 1)], 1)
                .is_err()
        );
        assert!(
            validate_transfer_request("r", &[entry("CON.txt", ManifestKind::File, 1)], 1).is_err()
        );
        assert!(
            validate_transfer_request(
                "r",
                &[
                    entry("a.txt", ManifestKind::File, 1),
                    entry("A.TXT", ManifestKind::File, 1)
                ],
                2
            )
            .is_err()
        );
        assert!(
            validate_transfer_request("r", &[entry("a.txt", ManifestKind::File, 1)], 2).is_err()
        );
        assert!(
            validate_transfer_request(
                "r",
                &[
                    entry("a", ManifestKind::File, 1),
                    entry("a/b.txt", ManifestKind::File, 1)
                ],
                2
            )
            .is_err()
        );
        assert!(
            validate_transfer_request("bad/id", &[entry("a.txt", ManifestKind::File, 1)], 1)
                .is_err()
        );
    }

    async fn write_and_verify(workspace: &mut ReceiveWorkspace, ordinal: usize, bytes: &[u8]) {
        workspace.open_file(ordinal).await.unwrap();
        let offset = workspace.progress[ordinal].verified_bytes;
        workspace.write_chunk(ordinal, offset, bytes).await.unwrap();
        let digest = hex_lower(&Sha256::digest(bytes));
        workspace
            .verify_file_end(ordinal, &digest, bytes.len() as u64)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn workspace_streams_verifies_and_cleans_up_on_tamper() {
        let source = tempfile::tempdir().unwrap();
        let plan = sample_manifest(source.path());
        let manifest = validate_transfer_request("req-1", &plan.entries, plan.total_bytes).unwrap();
        let download = tempfile::tempdir().unwrap();

        let mut workspace = ReceiveWorkspace::prepare(download.path(), &manifest).unwrap();
        assert_eq!(workspace.files.len(), 3);
        workspace.create_directories().await.unwrap();

        // Nothing is finalized until every file verifies.
        write_and_verify(&mut workspace, 0, b"notes").await;
        assert!(!download.path().join("notes.txt").exists());
        assert!(workspace.files[0].temp_path.exists());
        assert!(workspace.finalize().await.is_err());
        for (name, bytes) in [("one.txt", &b"hello"[..]), ("two.bin", &[1u8, 2, 3][..])] {
            let ordinal = workspace
                .files
                .iter()
                .find(|target| target.name == name)
                .unwrap()
                .ordinal;
            write_and_verify(&mut workspace, ordinal, bytes).await;
        }
        workspace.finalize().await.unwrap();
        workspace.commit();
        assert_eq!(
            fs::read(download.path().join("notes.txt")).unwrap(),
            b"notes"
        );
        assert_eq!(
            fs::read(download.path().join("Album").join("one.txt")).unwrap(),
            b"hello"
        );
        assert_eq!(
            fs::read(download.path().join("Album").join("sub").join("two.bin")).unwrap(),
            [1u8, 2, 3]
        );

        // Second transfer with the same names must not overwrite; a bad whole
        // hash must leave existing files untouched and clean up temp files.
        let mut failing = ReceiveWorkspace::prepare(download.path(), &manifest).unwrap();
        failing.create_directories().await.unwrap();
        failing.open_file(0).await.unwrap();
        failing.write_chunk(0, 0, b"notes").await.unwrap();
        assert!(
            failing
                .verify_file_end(0, &hex_lower(&Sha256::digest(b"different")), 5)
                .await
                .is_err()
        );
        failing.cleanup().await;
        assert_eq!(
            fs::read(download.path().join("notes.txt")).unwrap(),
            b"notes"
        );
        assert!(!download.path().join("notes (1).txt").exists());
        assert!(!download.path().join("Album (1)").exists());
        assert!(download.path().join("Album").exists());
    }

    #[tokio::test]
    async fn workspace_can_resume_a_partially_written_file_after_restore() {
        let source = tempfile::tempdir().unwrap();
        let plan = sample_manifest(source.path());
        let manifest = validate_transfer_request("req-1", &plan.entries, plan.total_bytes).unwrap();
        let download = tempfile::tempdir().unwrap();
        let mut workspace = ReceiveWorkspace::prepare(download.path(), &manifest).unwrap();
        workspace.create_directories().await.unwrap();
        workspace.open_file(0).await.unwrap();
        workspace.write_chunk(0, 0, b"no").await.unwrap();
        drop(workspace.pending.take());

        let mut json = serde_json::to_vec(&workspace).unwrap();
        // A crash may have left unverified bytes past the journal offset.
        let temp_path = workspace.files[0].temp_path.clone();
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(&temp_path)
            .unwrap();
        file.write_all(b"GARBAGE").unwrap();
        drop(file);

        let mut restored: ReceiveWorkspace = serde_json::from_slice(&json).unwrap();
        assert!(restored.restore_validate());
        assert_eq!(restored.progress[0].verified_bytes, 2);
        assert_eq!(fs::metadata(&temp_path).unwrap().len(), 2);
        restored.open_file(0).await.unwrap();
        restored.write_chunk(0, 2, b"tes").await.unwrap();
        let digest = hex_lower(&Sha256::digest(b"notes"));
        restored.verify_file_end(0, &digest, 5).await.unwrap();
        assert!(restored.resume_states()[0].verified);
        json.clear();
        restored.cleanup().await;
    }

    #[tokio::test]
    async fn workspace_renames_duplicate_roots_without_overwriting() {
        let source = tempfile::tempdir().unwrap();
        let plan = sample_manifest(source.path());
        let manifest = validate_transfer_request("req-1", &plan.entries, plan.total_bytes).unwrap();
        let download = tempfile::tempdir().unwrap();
        fs::write(download.path().join("notes.txt"), b"old").unwrap();
        fs::create_dir(download.path().join("Album")).unwrap();

        let mut workspace = ReceiveWorkspace::prepare(download.path(), &manifest).unwrap();
        workspace.create_directories().await.unwrap();
        assert!(workspace.files[0].final_path.ends_with("notes (1).txt"));
        assert!(
            workspace
                .files
                .iter()
                .any(|f| f.final_path.to_string_lossy().contains("Album (1)"))
        );
        workspace.cleanup().await;
        assert_eq!(fs::read(download.path().join("notes.txt")).unwrap(), b"old");
        assert!(download.path().join("Album").exists());
    }
}
