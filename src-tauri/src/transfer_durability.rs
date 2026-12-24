//! Makes a committed cross-volume copy durable before its source is deleted.
//!
//! A finished copy may still live only in the Windows write cache. NTFS journals the file names
//! and sizes but not the data, so a power loss at that point leaves files of the right size that
//! read as zeros. The source must therefore outlive the write-back.
//!
//! Flushing is slow, so it never runs while the user waits. Folders already wait in a journaled
//! quarantine for their background cleanup. A single file is renamed into a hidden folder next to
//! its old location instead of being deleted, without a journal because synced journal files would
//! cost more than the copy itself. After a crash the next start puts such a file back.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Condvar, Mutex, OnceLock,
    },
    time::SystemTime,
};

#[cfg(windows)]
use std::{
    io::Read, os::windows::fs::OpenOptionsExt, os::windows::io::AsRawHandle, time::Duration,
};

use super::{
    append_desktop_diagnostic, copy_file_contents, delete_locked_source_tree, diagnostic_value,
    hide_transfer_staging_path, is_source_transfer_staging_path, now_id, path_from_utf16,
    paths_overlap_for_transfer_recovery, read_full_buffer, rename_path_no_replace, to_message,
    transfer_quarantine_journal_root, unique_destination, verify_copied_path_shape,
    LockedSourceTree, TransferQuarantineJournal, CONTENT_COMPARE_BUFFER_BYTES,
};

const FLUSH_WORKERS: usize = 8;

/// What this process knows about one transfer journal.
#[derive(Default)]
struct TransferState {
    /// Copied by this process, so the cached destination content is what was copied. For any other
    /// journal the machine may have crashed since, and the content has to be compared.
    copied_here: bool,
    durable: bool,
}

type TransferStates = Mutex<BTreeMap<PathBuf, Arc<Mutex<TransferState>>>>;

fn transfer_state(journal_path: &Path) -> Arc<Mutex<TransferState>> {
    static STATES: OnceLock<TransferStates> = OnceLock::new();
    STATES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entry(journal_path.to_path_buf())
        .or_default()
        .clone()
}

/// Records that this process just copied and committed the journal's destination.
pub(super) fn mark_copied_by_this_process(journal_path: &Path) {
    transfer_state(journal_path)
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .copied_here = true;
}

/// Checks the committed destination and writes it to disk. Only after this succeeds may the
/// quarantined source be deleted. Concurrent callers for one journal wait for a single flush, and
/// later callers return at once. The structure check runs before the flush, so an edit the user
/// makes while the flush is running is not mistaken for a damaged destination.
pub(super) fn ensure_destination_durable(
    journal_path: &Path,
    payload: &Path,
    destination: &Path,
) -> Result<(), String> {
    let state = transfer_state(journal_path);
    let mut state = state.lock().unwrap_or_else(|error| error.into_inner());
    if state.durable {
        return Ok(());
    }
    verify_copied_path_shape(payload, destination)?;
    if !state.copied_here {
        repair_lost_writes(payload, destination)?;
    }
    flush_copied_path(payload, destination)?;
    state.durable = true;
    Ok(())
}

/// Writes every file below `destination` to disk. `source` is the still existing original, used to
/// confirm files that another program keeps open.
pub(super) fn flush_copied_path(source: &Path, destination: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect_files(destination, &mut files).map_err(to_message)?;
    let pairs = files
        .into_iter()
        .map(|file| (counterpart(&file, destination, source), file))
        .collect::<Vec<_>>();
    flush_files(&pairs).into_iter().collect::<Result<(), _>>()?;
    // One final sync persists the rename that committed the destination and empties the drive's
    // own cache for everything written above.
    sync_path(destination)
        .map_err(|error| format!("写入磁盘失败 {}：{error}", destination.display()))
}

/// Writes the copies of everything below the folder `source` to disk. Unlike `flush_copied_path`
/// it ignores items that exist only in `target`, which may be a folder already in use, and the
/// `kept` items of `source`, which are not copied.
pub(super) fn flush_copied_contents(
    source: &Path,
    target: &Path,
    kept: &[PathBuf],
) -> Result<(), String> {
    if super::same_path_for_move(source, target) {
        return Ok(());
    }
    let mut files = Vec::new();
    match collect_files(source, &mut files) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result.map_err(to_message)?,
    }
    let pairs = files
        .into_iter()
        .filter(|file| !kept.iter().any(|kept| file.starts_with(kept)))
        .map(|file| {
            let copy = counterpart(&file, source, target);
            (file, copy)
        })
        .collect::<Vec<_>>();
    flush_files(&pairs).into_iter().collect::<Result<(), _>>()?;
    sync_path(target).map_err(|error| format!("写入磁盘失败 {}：{error}", target.display()))
}

/// Flushes the second path of every `(source, copy)` pair in parallel; results keep the order.
/// The caller still has to call `sync_path` once.
fn flush_files(pairs: &[(PathBuf, PathBuf)]) -> Vec<Result<(), String>> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(vec![Ok(()); pairs.len()]);
    let work = || loop {
        let index = next.fetch_add(1, Ordering::Relaxed);
        let Some((source, copy)) = pairs.get(index) else {
            break;
        };
        if let Err(error) = flush_file(source, copy) {
            results.lock().unwrap_or_else(|error| error.into_inner())[index] =
                Err(format!("写入磁盘失败 {}：{error}", copy.display()));
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..FLUSH_WORKERS.min(pairs.len()) {
            scope.spawn(work);
        }
        work();
    });
    results
        .into_inner()
        .unwrap_or_else(|error| error.into_inner())
}

/// A copied file's source, hidden until the copy is on disk.
struct DeferredSource {
    original: PathBuf,
    destination: PathBuf,
    container: PathBuf,
    hidden: PathBuf,
    locked: LockedSourceTree,
}

#[derive(Default)]
struct DeferredSources {
    waiting: Vec<DeferredSource>,
    /// Original and destination paths of the batch being flushed.
    in_flight: Vec<(PathBuf, PathBuf)>,
    worker_running: bool,
}

static DEFERRED_SOURCES: Mutex<DeferredSources> = Mutex::new(DeferredSources {
    waiting: Vec::new(),
    in_flight: Vec::new(),
    worker_running: false,
});
static DEFERRED_SOURCES_CHANGED: Condvar = Condvar::new();

fn deferred_sources() -> std::sync::MutexGuard<'static, DeferredSources> {
    DEFERRED_SOURCES
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

/// Removes a moved file from its old location at once, and deletes it for good after the copy has
/// been written to disk in the background.
pub(super) fn delete_source_when_durable(
    locked: LockedSourceTree,
    source: &Path,
    destination: &Path,
) -> Result<(), String> {
    #[cfg(windows)]
    match hide_source(&locked, source) {
        Ok((container, hidden)) => {
            enqueue_deferred_source(DeferredSource {
                original: source.to_path_buf(),
                destination: destination.to_path_buf(),
                container,
                hidden,
                locked,
            });
            // Tests inspect the folders right after a move.
            #[cfg(test)]
            wait_for_deferred_sources(None);
            return Ok(());
        }
        Err(error) => eprintln!(
            "failed to hide transferred source {}, flushing now: {error}",
            source.display()
        ),
    }
    flush_copied_path(source, destination)
        .map_err(|error| format!("副本未能写入磁盘，已保留源项目：{error}"))?;
    delete_locked_source_tree(locked)
}

/// Renames the locked file into a new hidden folder next to it.
#[cfg(windows)]
fn hide_source(locked: &LockedSourceTree, source: &Path) -> Result<(PathBuf, PathBuf), String> {
    let parent = source
        .parent()
        .ok_or_else(|| "无法识别源文件位置".to_owned())?;
    let file_name = source
        .file_name()
        .ok_or_else(|| "无法识别源文件名称".to_owned())?;
    let root = locked
        .entries
        .first()
        .ok_or_else(|| "源文件未锁定".to_owned())?;
    let container = parent.join(format!(".dustdesk-source-transfer-{}-0.tmp", now_id()));
    fs::create_dir(&container).map_err(to_message)?;
    hide_transfer_staging_path(&container);
    let hidden = container.join(file_name);
    if let Err(error) = super::rename_handle_no_replace(&root.file, &hidden) {
        let _ = fs::remove_dir(&container);
        return Err(to_message(error));
    }
    Ok((container, hidden))
}

fn enqueue_deferred_source(source: DeferredSource) {
    let mut state = deferred_sources();
    state.waiting.push(source);
    if state.worker_running {
        return;
    }
    state.worker_running = true;
    drop(state);
    if let Err(error) = std::thread::Builder::new()
        .name("dustdesk-transfer-flush".to_owned())
        .spawn(run_deferred_sources)
    {
        eprintln!("failed to start transfer flush, flushing now: {error}");
        run_deferred_sources();
    }
}

/// Handles everything that queued up during the previous batch together, so moving many files
/// needs only a few drive syncs.
fn run_deferred_sources() {
    loop {
        let batch = {
            let mut state = deferred_sources();
            let batch = std::mem::take(&mut state.waiting);
            state.in_flight = batch
                .iter()
                .map(|item| (item.original.clone(), item.destination.clone()))
                .collect();
            state.worker_running = !batch.is_empty();
            DEFERRED_SOURCES_CHANGED.notify_all();
            batch
        };
        if batch.is_empty() {
            return;
        }
        finish_deferred_sources(batch);
    }
}

fn finish_deferred_sources(batch: Vec<DeferredSource>) {
    let pairs = batch
        .iter()
        .map(|item| (item.hidden.clone(), item.destination.clone()))
        .collect::<Vec<_>>();
    let flushed = flush_files(&pairs);
    // Syncing a folder also persists the renames that committed the files in it.
    let mut synced = BTreeMap::<PathBuf, Result<(), String>>::new();
    for (item, flushed) in batch.into_iter().zip(flushed) {
        let folder = item.destination.parent().unwrap_or(&item.destination);
        let synced = synced
            .entry(folder.to_path_buf())
            .or_insert_with(|| sync_path(folder).map_err(to_message));
        let result = flushed
            .and_then(|()| synced.clone())
            .and_then(|()| delete_locked_source_tree(item.locked))
            .and_then(|()| fs::remove_dir(&item.container).map_err(to_message));
        if let Err(error) = result {
            // The hidden source stays; the next start puts it back where it was.
            append_desktop_diagnostic(
                "transfer_source_kept",
                &format!(
                    "source=\"{}\" kept=\"{}\" destination=\"{}\" error=\"{}\"",
                    diagnostic_value(&item.original.display().to_string()),
                    diagnostic_value(&item.hidden.display().to_string()),
                    diagnostic_value(&item.destination.display().to_string()),
                    diagnostic_value(&error)
                ),
            );
        }
    }
}

/// Waits until deferred files that overlap `related_paths` (all files for `None`) are handled.
pub(super) fn wait_for_deferred_sources(related_paths: Option<&[PathBuf]>) {
    let is_related = |original: &Path, destination: &Path| {
        related_paths.is_none_or(|paths| {
            paths.iter().any(|path| {
                paths_overlap_for_transfer_recovery(path, original)
                    || paths_overlap_for_transfer_recovery(path, destination)
            })
        })
    };
    let mut state = deferred_sources();
    while state
        .waiting
        .iter()
        .map(|item| (&item.original, &item.destination))
        .chain(state.in_flight.iter().map(|(from, to)| (from, to)))
        .any(|(original, destination)| is_related(original, destination))
    {
        state = DEFERRED_SOURCES_CHANGED
            .wait(state)
            .unwrap_or_else(|error| error.into_inner());
    }
}

static APP_START: OnceLock<SystemTime> = OnceLock::new();

/// Must run before any transfer: hidden sources older than this were left by an earlier run.
pub(super) fn record_app_start() {
    let _ = APP_START.set(SystemTime::now());
}

/// Puts files back that an earlier run hid in `folder` but could not finish, for example because
/// of a power loss before their copy was on disk.
pub(super) fn restore_orphaned_sources(folder: &Path) {
    let Some(app_start) = APP_START.get() else {
        return;
    };
    if let Err(error) = restore_orphaned_sources_before(folder, *app_start) {
        eprintln!(
            "failed to restore hidden transfer sources in {}: {error}",
            folder.display()
        );
    }
}

fn restore_orphaned_sources_before(folder: &Path, app_start: SystemTime) -> Result<(), String> {
    let mut containers = Vec::new();
    for entry in fs::read_dir(folder).map_err(to_message)?.flatten() {
        let created = entry.metadata().and_then(|metadata| metadata.created());
        if is_source_transfer_staging_path(&entry.path())
            && created.is_ok_and(|created| created < app_start)
        {
            containers.push(entry.path());
        }
    }
    if containers.is_empty() {
        return Ok(());
    }
    let journaled = journaled_containers()?;
    for container in containers {
        if journaled.contains(&container) {
            continue;
        }
        if let Err(error) = restore_orphaned_container(folder, &container) {
            eprintln!("failed to restore {}: {error}", container.display());
        }
    }
    Ok(())
}

/// Folders that belong to a transfer journal; their recovery is not decided here. An unreadable
/// journal is an error, because its folder would otherwise look orphaned.
fn journaled_containers() -> Result<BTreeSet<PathBuf>, String> {
    let entries = match fs::read_dir(transfer_quarantine_journal_root()?) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(to_message(error)),
    };
    let mut containers = BTreeSet::new();
    for entry in entries {
        let path = entry.map_err(to_message)?.path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            // Finished by the regular cleanup in the meantime.
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(to_message(error)),
        };
        let journal =
            serde_json::from_slice::<TransferQuarantineJournal>(&bytes).map_err(to_message)?;
        containers.insert(path_from_utf16(&journal.container_path_utf16)?);
    }
    Ok(containers)
}

fn restore_orphaned_container(folder: &Path, container: &Path) -> Result<(), String> {
    for entry in fs::read_dir(container).map_err(to_message)? {
        let hidden = entry.map_err(to_message)?.path();
        let original = folder.join(hidden.file_name().unwrap_or_default());
        let mut target = original.clone();
        if original.exists() {
            let content = if hidden.is_file() && original.is_file() {
                compare_copy(&hidden, &original).map_err(to_message)?
            } else {
                CopyContent::Different
            };
            match content {
                CopyContent::Same => {
                    flush_copied_path(&hidden, &original)?;
                    super::remove_existing_path(&hidden)?;
                    continue;
                }
                CopyContent::LostWrites => {
                    replace_with_source(&hidden, &original, &original)?;
                    super::remove_existing_path(&hidden)?;
                    continue;
                }
                CopyContent::Different => target = unique_destination(folder, &hidden),
            }
        }
        rename_path_no_replace(&hidden, &target)?;
        append_desktop_diagnostic(
            "transfer_source_restored",
            &format!(
                "path=\"{}\"",
                diagnostic_value(&target.display().to_string())
            ),
        );
    }
    fs::remove_dir(container).map_err(to_message)?;
    super::notify_shell_directory_updated(folder);
    Ok(())
}

fn collect_files(path: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        files.push(path.to_path_buf());
        return Ok(());
    }
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            collect_files(&entry.path(), files)?;
        } else {
            files.push(entry.path());
        }
    }
    Ok(())
}

/// Maps `path` below `root` to the same item below `other_root`.
fn counterpart(path: &Path, root: &Path, other_root: &Path) -> PathBuf {
    match path.strip_prefix(root) {
        Ok(relative) if !relative.as_os_str().is_empty() => other_root.join(relative),
        _ => other_root.to_path_buf(),
    }
}

#[cfg(windows)]
fn open_for_flush(path: &Path) -> io::Result<File> {
    use windows_sys::Win32::{
        Foundation::GENERIC_WRITE,
        Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        },
    };

    // Flushing needs write access; nothing is written, so the modified time stays unchanged.
    fs::OpenOptions::new()
        .access_mode(GENERIC_WRITE)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

/// Runs `action` with the read-only attribute cleared, then restores it.
#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)]
fn with_writable<T>(path: &Path, action: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let original = fs::symlink_metadata(path)?.permissions();
    if !original.readonly() {
        return action();
    }
    let mut writable = original.clone();
    writable.set_readonly(false);
    fs::set_permissions(path, writable)?;
    let result = action();
    fs::set_permissions(path, original)?;
    result
}

#[cfg(windows)]
fn flush_file(source: &Path, path: &Path) -> Result<(), String> {
    const ATTEMPTS: usize = 3;

    let mut last_error = None;
    for attempt in 0..ATTEMPTS {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(100));
        }
        let result = with_writable(path, || {
            write_cached_data(&open_for_flush(path)?)?;
            for stream in super::windows_named_streams(path).map_err(io::Error::other)? {
                let stream_path = super::path_with_windows_stream(path, &stream.name);
                write_cached_data(&open_for_flush(&stream_path)?)?;
            }
            Ok(())
        });
        match result {
            Ok(()) => return Ok(()),
            // Deleted or renamed by the user after the commit; there is nothing left to flush.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => last_error = Some(error),
        }
    }

    // Typically a document that was opened right after it was organized. Its program denies write
    // access but allows reading.
    match disk_content_matches(source, path) {
        Ok(true) => Ok(()),
        Ok(false) => Err("磁盘内容与源文件不一致".to_owned()),
        Err(read_error) => Err(format!(
            "{}；{read_error}",
            last_error.map(to_message).unwrap_or_default()
        )),
    }
}

#[cfg(not(windows))]
fn flush_file(_source: &Path, path: &Path) -> Result<(), String> {
    match File::open(path).and_then(|file| file.sync_all()) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(to_message(error)),
        _ => Ok(()),
    }
}

/// Writes the file's cached data and metadata to the drive without waiting for the drive's own
/// cache; `sync_path` does that once for all files.
#[cfg(windows)]
fn write_cached_data(file: &File) -> io::Result<()> {
    #[repr(C)]
    struct IoStatusBlock {
        status: usize,
        information: usize,
    }
    #[link(name = "ntdll")]
    extern "system" {
        fn NtFlushBuffersFileEx(
            file: *mut core::ffi::c_void,
            flags: u32,
            parameters: *const core::ffi::c_void,
            parameters_size: u32,
            status: *mut IoStatusBlock,
        ) -> i32;
    }
    const FLUSH_FLAGS_NO_SYNC: u32 = 0x2;

    let mut status = IoStatusBlock {
        status: 0,
        information: 0,
    };
    let code = unsafe {
        NtFlushBuffersFileEx(
            file.as_raw_handle().cast(),
            FLUSH_FLAGS_NO_SYNC,
            std::ptr::null(),
            0,
            &mut status,
        )
    };
    if code >= 0 {
        return Ok(());
    }
    // File systems other than NTFS may not support the flag.
    file.sync_all()
}

#[cfg(windows)]
fn sync_path(path: &Path) -> io::Result<()> {
    let result = if fs::symlink_metadata(path)?.is_dir() {
        open_for_flush(path)?.sync_all()
    } else {
        with_writable(path, || open_for_flush(path)?.sync_all())
    };
    match result {
        // `flush_file` already confirmed the on-disk content of a file held open elsewhere.
        Err(error) if is_sharing_violation(&error) => Ok(()),
        result => result,
    }
}

#[cfg(not(windows))]
fn sync_path(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(windows)]
fn is_sharing_violation(error: &io::Error) -> bool {
    error.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION as i32)
}

/// Compares `source` with what is really on disk for `path`. Unbuffered reads bypass the cache;
/// NTFS writes the file's dirty cached pages out before serving them.
#[cfg(windows)]
fn disk_content_matches(source: &Path, path: &Path) -> io::Result<bool> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_NO_BUFFERING, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    // Unbuffered reads need a sector aligned buffer; 4096 covers all common drives.
    const ALIGNMENT: usize = 4096;

    let mut source = File::open(source)?;
    let mut disk = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_NO_BUFFERING)
        .open(path)?;
    let mut source_buffer = vec![0u8; CONTENT_COMPARE_BUFFER_BYTES];
    let mut storage = vec![0u8; CONTENT_COMPARE_BUFFER_BYTES + ALIGNMENT];
    let offset = storage.as_ptr().align_offset(ALIGNMENT);
    let disk_buffer = &mut storage[offset..offset + CONTENT_COMPARE_BUFFER_BYTES];
    loop {
        // A disk file read returns less than the buffer only at the end of the file.
        let disk_read = disk.read(disk_buffer)?;
        let source_read = read_full_buffer(&mut source, &mut source_buffer)?;
        if disk_read != source_read || disk_buffer[..disk_read] != source_buffer[..source_read] {
            return Ok(false);
        }
        if disk_read < CONTENT_COMPARE_BUFFER_BYTES {
            return Ok(true);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum CopyContent {
    Same,
    /// Differs only where the copy reads as zero: data that never reached the disk.
    LostWrites,
    Different,
}

fn compare_copy(source: &Path, copy: &Path) -> io::Result<CopyContent> {
    let mut source = File::open(source)?;
    let mut copy = File::open(copy)?;
    let mut source_buffer = vec![0u8; CONTENT_COMPARE_BUFFER_BYTES];
    let mut copy_buffer = vec![0u8; CONTENT_COMPARE_BUFFER_BYTES];
    let mut content = CopyContent::Same;
    loop {
        let source_read = read_full_buffer(&mut source, &mut source_buffer)?;
        let copy_read = read_full_buffer(&mut copy, &mut copy_buffer)?;
        if source_read != copy_read {
            return Ok(CopyContent::Different);
        }
        if source_read == 0 {
            return Ok(content);
        }
        if source_buffer[..source_read] != copy_buffer[..copy_read] {
            let only_zeros = source_buffer[..source_read]
                .iter()
                .zip(&copy_buffer[..copy_read])
                .all(|(source, copy)| source == copy || *copy == 0);
            if !only_zeros {
                return Ok(CopyContent::Different);
            }
            content = CopyContent::LostWrites;
        }
    }
}

/// Compares a destination committed by an earlier run with its quarantined source and rewrites
/// files whose data was lost in a crash. Any other difference is an error that keeps the source.
fn repair_lost_writes(payload: &Path, destination: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    collect_files(destination, &mut files).map_err(to_message)?;
    for file in files {
        let source = counterpart(&file, destination, payload);
        match compare_copy(&source, &file).map_err(to_message)? {
            CopyContent::Same => {}
            CopyContent::LostWrites => {
                replace_with_source(&source, &file, destination).map_err(|error| {
                    format!("修复写入不完整的文件失败 {}：{error}", file.display())
                })?;
                eprintln!("repaired incomplete transfer copy {}", file.display());
            }
            CopyContent::Different => {
                return Err(format!("文件内容与源文件不一致：{}", file.display()));
            }
        }
    }
    Ok(())
}

/// Replaces `file` through a durable temporary copy, so an interruption never makes it worse. The
/// temporary file sits next to the transfer destination, where stale staging items are cleaned up.
fn replace_with_source(source: &Path, file: &Path, destination: &Path) -> Result<(), String> {
    let parent = destination
        .parent()
        .ok_or_else(|| "无法识别目标目录".to_owned())?;
    let staging = parent.join(format!(".dustdesk-transfer-{}-0.tmp", now_id()));
    let result = copy_file_contents(source, &staging)
        .and_then(|()| flush_copied_path(source, &staging))
        .and_then(|()| replace_file(&staging, file).map_err(to_message));
    if result.is_err() {
        let _ = fs::remove_file(&staging);
    }
    result
}

#[allow(clippy::permissions_set_readonly_false)]
fn replace_file(staging: &Path, file: &Path) -> io::Result<()> {
    let mut permissions = fs::symlink_metadata(file)?.permissions();
    if permissions.readonly() {
        permissions.set_readonly(false);
        fs::set_permissions(file, permissions)?;
    }
    fs::rename(staging, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("dustdesk-durability-{name}-{}", now_id()));
        fs::create_dir_all(&root).expect("create test root");
        root
    }

    fn copied_tree(root: &Path) -> (PathBuf, PathBuf) {
        let payload = root.join("payload");
        let destination = root.join("destination");
        for (name, content) in [("a.txt", &b"alpha"[..]), ("子目录/文档.docx", b"document")] {
            for base in [&payload, &destination] {
                fs::create_dir_all(base.join(name).parent().unwrap()).expect("create folder");
            }
            fs::write(payload.join(name), content).expect("write source");
            copy_file_contents(&payload.join(name), &destination.join(name)).expect("copy file");
        }
        (payload, destination)
    }

    /// Overwrites the content without changing size or modified time, like a lost write.
    fn overwrite_keeping_shape(path: &Path, content: &[u8]) {
        let modified = fs::metadata(path).unwrap().modified().unwrap();
        fs::write(path, content).expect("overwrite copy");
        File::options()
            .write(true)
            .open(path)
            .and_then(|file| file.set_modified(modified))
            .expect("restore modified time");
    }

    #[test]
    fn zeroed_copy_from_an_earlier_run_is_repaired_from_the_source() {
        let root = test_root("repair");
        let (payload, destination) = copied_tree(&root);
        let damaged = destination.join("子目录/文档.docx");
        overwrite_keeping_shape(&damaged, b"doc\0\0\0\0\0");
        verify_copied_path_shape(&payload, &destination).expect("shape check cannot see the loss");

        ensure_destination_durable(&root.join("journal"), &payload, &destination)
            .expect("repair destination");

        assert_eq!(fs::read(&damaged).unwrap(), b"document");
        verify_copied_path_shape(&payload, &destination).expect("repaired copy keeps its shape");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2, "no staging left");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn other_content_from_an_earlier_run_is_never_overwritten() {
        let root = test_root("different");
        let (payload, destination) = copied_tree(&root);
        let changed = destination.join("a.txt");
        overwrite_keeping_shape(&changed, b"ALPHA");

        ensure_destination_durable(&root.join("journal"), &payload, &destination)
            .expect_err("different content must be reported");

        assert_eq!(fs::read(&changed).unwrap(), b"ALPHA");
        assert_eq!(fs::read(payload.join("a.txt")).unwrap(), b"alpha");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn durable_destination_may_change_before_the_source_is_deleted() {
        let root = test_root("edited");
        let (payload, destination) = copied_tree(&root);
        let journal = root.join("journal");
        mark_copied_by_this_process(&journal);
        ensure_destination_durable(&journal, &payload, &destination).expect("flush");

        fs::write(destination.join("a.txt"), b"edited by the user").unwrap();

        ensure_destination_durable(&journal, &payload, &destination).expect("already durable");
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn flush_keeps_read_only_attribute_and_modified_time() {
        let root = test_root("read-only");
        let source = root.join("source.txt");
        let copy = root.join("copy.txt");
        fs::write(&source, b"content").unwrap();
        copy_file_contents(&source, &copy).unwrap();
        let mut permissions = fs::metadata(&copy).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&copy, permissions).unwrap();
        let modified = fs::metadata(&copy).unwrap().modified().unwrap();

        flush_copied_path(&source, &copy).expect("flush read-only file");

        let metadata = fs::metadata(&copy).unwrap();
        assert!(metadata.permissions().readonly());
        assert_eq!(metadata.modified().unwrap(), modified);
        with_writable(&copy, || fs::remove_file(&copy)).unwrap_or_default();
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn file_held_open_without_write_sharing_is_confirmed_from_disk() {
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

        let root = test_root("held-open");
        let source = root.join("source.bin");
        let copy = root.join("copy.bin");
        // Not a multiple of the sector or buffer size.
        fs::write(&source, vec![7u8; CONTENT_COMPARE_BUFFER_BYTES + 123]).unwrap();
        copy_file_contents(&source, &copy).unwrap();
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&copy)
            .unwrap();
        assert!(is_sharing_violation(&open_for_flush(&copy).unwrap_err()));

        flush_copied_path(&source, &copy).expect("confirm content of the held file");

        fs::write(&source, vec![8u8; CONTENT_COMPARE_BUFFER_BYTES + 123]).unwrap();
        flush_copied_path(&source, &copy).expect_err("other content must be reported");
        drop(_held);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn moved_file_leaves_its_folder_at_once_and_is_deleted_after_the_flush() {
        let root = test_root("deferred");
        let source = root.join("source.txt");
        let copy = root.join("copy.txt");
        fs::write(&source, b"content").unwrap();
        copy_file_contents(&source, &copy).unwrap();
        let locked = super::super::lock_transfer_source_tree(&source).unwrap();

        let (container, hidden) = hide_source(&locked, &source).expect("hide source");
        assert!(!source.exists());
        assert_eq!(fs::read(&hidden).unwrap(), b"content");

        finish_deferred_sources(vec![DeferredSource {
            original: source,
            destination: copy.clone(),
            container,
            hidden,
            locked,
        }]);
        assert_eq!(fs::read(&copy).unwrap(), b"content");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn hidden_file_is_kept_when_the_copy_cannot_be_confirmed() {
        let root = test_root("deferred-failure");
        let source = root.join("source.txt");
        let copy = root.join("copy.txt");
        fs::write(&source, b"content").unwrap();
        copy_file_contents(&source, &copy).unwrap();
        // Denies every other access, so the copy can neither be flushed nor read.
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&copy)
            .unwrap();
        let locked = super::super::lock_transfer_source_tree(&source).unwrap();
        let (container, hidden) = hide_source(&locked, &source).unwrap();

        finish_deferred_sources(vec![DeferredSource {
            original: source,
            destination: copy,
            container,
            hidden: hidden.clone(),
            locked,
        }]);

        assert_eq!(fs::read(&hidden).unwrap(), b"content");
        drop(_held);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn orphaned_files_are_restored_without_losing_an_existing_file() {
        let root = test_root("orphans");
        let hide = |index: usize, name: &str, content: &[u8]| {
            let container = root.join(format!(
                ".dustdesk-source-transfer-{}-{index}.tmp",
                now_id()
            ));
            fs::create_dir(&container).unwrap();
            fs::write(container.join(name), content).unwrap();
        };
        hide(0, "free.txt", b"only copy");
        hide(1, "taken.txt", b"hidden");
        fs::write(root.join("taken.txt"), b"newer content").unwrap();
        hide(2, "zeroed.txt", b"good");
        fs::write(root.join("zeroed.txt"), b"\0\0\0\0").unwrap();

        restore_orphaned_sources_before(&root, SystemTime::UNIX_EPOCH).unwrap();
        assert!(
            !root.join("free.txt").exists(),
            "items of this run are skipped"
        );

        let later = SystemTime::now() + std::time::Duration::from_secs(60);
        restore_orphaned_sources_before(&root, later).unwrap();

        assert_eq!(fs::read(root.join("free.txt")).unwrap(), b"only copy");
        assert_eq!(fs::read(root.join("taken.txt")).unwrap(), b"newer content");
        assert_eq!(fs::read(root.join("taken 2.txt")).unwrap(), b"hidden");
        assert_eq!(fs::read(root.join("zeroed.txt")).unwrap(), b"good");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 4);
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn migrated_contents_must_be_on_disk_but_other_target_files_are_ignored() {
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

        let root = test_root("contents");
        let (source, target) = copied_tree(&root);
        let hold = |path: &Path, share: u32| {
            fs::OpenOptions::new()
                .read(true)
                .share_mode(share)
                .open(path)
                .unwrap()
        };
        fs::write(target.join("only-in-target.txt"), b"other").unwrap();
        let _unrelated = hold(&target.join("only-in-target.txt"), 0);
        flush_copied_contents(&source, &target, &[]).expect("flush copied files only");

        // Same size and time, but the data was lost and the file cannot be flushed.
        let damaged = target.join("子目录/文档.docx");
        overwrite_keeping_shape(&damaged, &[0u8; 8]);
        let _held = hold(&damaged, FILE_SHARE_READ);
        flush_copied_contents(&source, &target, &[])
            .expect_err("unconfirmed copy must be reported");
        assert_eq!(
            fs::read(source.join("子目录/文档.docx")).unwrap(),
            b"document"
        );

        flush_copied_contents(&root.join("missing"), &target, &[]).expect("nothing to migrate");
        drop((_unrelated, _held));
        let _ = fs::remove_dir_all(root);
    }
}
