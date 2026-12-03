//! Copies of the library database in `backups` next to it. Stars,
//! captions, albums, and edits live only in the library, so Picasso copies it
//! once a week and keeps the last few. A restore is staged as `restore.db`
//! and swapped in the next time Picasso starts, before the library opens.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDateTime, TimeZone};
use rusqlite::{Connection, OpenFlags};

const LIBRARY: &str = "picasso.db";
const STAGED: &str = "restore.db";
const LIBRARY_LOCK: &str = "picasso.db.lock";
const BACKUP_LOCK: &str = ".backup.lock";
const RESTORE_LOCK: &str = ".restore.lock";
const WORKSPACE: &str = ".restore-";
/// Held by the restore that owns a workspace, so a sweep leaves it alone.
const WORKSPACE_LOCK: &str = ".lock";
const SNAPSHOT: &str = "snapshot.db";
/// How long opening the library waits while a restore replaces it.
const OPEN_WAIT: Duration = Duration::from_secs(8);
/// Why a restore couldn't take the library. Returned untranslated, as the
/// startup restore runs before the language is set; [`shown`] translates it.
pub const BUSY: &str = "Close other Picasso windows before restoring the library.";
/// Why the library couldn't be opened while a restore replaced it; also
/// untranslated, for [`shown`]. "locked" tells the recovery screen the
/// library is only busy.
pub const LOCKED: &str = "The library is locked while another Picasso restores it";
/// How long a restore keeps trying to move the library aside. On Windows a
/// window that just closed may hold the file a moment after its lock goes.
const MOVE_WAIT: Duration = Duration::from_secs(10);
/// A workspace this new may still be being set up, so a sweep spares it.
const WORKSPACE_GRACE: Duration = Duration::from_secs(60);
/// Where files can't be locked, a sweep can't tell a workspace in use, so
/// it waits until one is older than any restore could take.
const WORKSPACE_ABANDONED: Duration = Duration::from_secs(86_400);
const PREFIX: &str = "picasso-";
const STAMP: &str = "%Y%m%d-%H%M%S";
/// Backups kept; older ones are deleted after each new one.
pub const KEEP: usize = 5;
/// Age of the newest backup that makes a new one due at startup.
pub const EVERY: Duration = Duration::from_secs(7 * 86_400);

pub struct Backup {
    pub path: PathBuf,
    /// Unix seconds when it was made.
    pub made_at: i64,
    pub bytes: u64,
}

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

/// Whether the filesystem can't lock files at all, as some network shares
/// can't. Picasso then works without its locks, as it did before it had
/// them, rather than not at all.
fn no_locks(err: &std::io::Error) -> bool {
    if err.kind() == std::io::ErrorKind::Unsupported {
        return true;
    }
    #[cfg(unix)]
    let codes = [libc::ENOLCK, libc::ENOTSUP, libc::EOPNOTSUPP, libc::ENOSYS];
    // ERROR_INVALID_FUNCTION and ERROR_NOT_SUPPORTED.
    #[cfg(windows)]
    let codes = [1, 50];
    #[cfg(not(any(unix, windows)))]
    let codes: [i32; 0] = [];
    err.raw_os_error().is_some_and(|code| codes.contains(&code))
}

/// Waits for and takes the exclusive lock on `file`, or goes on without it
/// where the filesystem has no locks.
fn hold(file: File) -> Result<Option<File>, String> {
    match file.lock() {
        Ok(()) => Ok(Some(file)),
        Err(err) if no_locks(&err) => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

fn lock_file(path: &Path) -> Result<File, String> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|err| err.to_string())
}

/// A restore error as the user reads it, in the current language.
pub fn shown(err: String) -> String {
    match err.as_str() {
        BUSY => crate::i18n::tr(BUSY).to_string(),
        LOCKED => crate::i18n::tr(LOCKED).to_string(),
        _ => err,
    }
}

/// Keep this guard alive until the connection to the live library closes.
/// Waits a while for a restore that is replacing the library, as SQLite
/// waits for a busy one.
pub(crate) fn lock_library_reader(path: &Path) -> Result<Option<File>, String> {
    if !path.file_name().is_some_and(|name| name == LIBRARY) {
        return Ok(None);
    }
    let lock = lock_file(&path.with_file_name(LIBRARY_LOCK))?;
    let start = Instant::now();
    loop {
        match lock.try_lock_shared() {
            Ok(()) => return Ok(Some(lock)),
            Err(TryLockError::WouldBlock) if start.elapsed() < OPEN_WAIT => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return Err(LOCKED.to_owned()),
            Err(TryLockError::Error(err)) if no_locks(&err) => return Ok(None),
            Err(TryLockError::Error(err)) => return Err(err.to_string()),
        }
    }
}

/// Whether `path` is the library of `data_dir`, which Picasso may be using.
/// A copy elsewhere, even one named `picasso.db`, isn't locked, so it can be
/// read from a folder Picasso can't write to.
fn is_live_library(data_dir: &Path, path: &Path) -> bool {
    let live = data_dir.join(LIBRARY);
    match (live.canonicalize(), path.canonicalize()) {
        (Ok(live), Ok(path)) => live == path,
        _ => live == path,
    }
}

/// Backups in `data_dir`, newest first.
pub fn list(data_dir: &Path) -> Vec<Backup> {
    let Ok(entries) = std::fs::read_dir(dir(data_dir)) else {
        return Vec::new();
    };
    let mut backups: Vec<Backup> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let stamp = name.strip_prefix(PREFIX)?.strip_suffix(".db")?;
            let made = NaiveDateTime::parse_from_str(stamp, STAMP).ok()?;
            Some(Backup {
                path: entry.path(),
                made_at: Local.from_local_datetime(&made).earliest()?.timestamp(),
                bytes: entry.metadata().map_or(0, |meta| meta.len()),
            })
        })
        .collect();
    backups.sort_by_key(|backup| std::cmp::Reverse(backup.made_at));
    backups
}

/// True when the newest backup is older than [`EVERY`], or there is none.
pub fn due(data_dir: &Path) -> bool {
    let newest = list(data_dir).first().map(|backup| backup.made_at);
    newest.is_none_or(|made_at| crate::types::unix_now() - made_at >= EVERY.as_secs() as i64)
}

/// Copies the library into `backups` and deletes all but the newest
/// [`KEEP`]. Works next to a running Picasso: the copy is one consistent
/// read through its own read-only connection.
pub fn create(data_dir: &Path) -> Result<PathBuf, String> {
    let _library = lock_library_reader(&data_dir.join(LIBRARY))?;
    create_backup(data_dir)
}

/// The caller already holds a shared or exclusive live-library lock.
fn create_backup(data_dir: &Path) -> Result<PathBuf, String> {
    let folder = dir(data_dir);
    std::fs::create_dir_all(&folder).map_err(|err| err.to_string())?;
    let _lock = hold(lock_file(&data_dir.join(BACKUP_LOCK))?)?;
    let mut stamp = Local::now();
    let target = loop {
        let path = folder.join(format!("{PREFIX}{}.db", stamp.format(STAMP)));
        if !path.try_exists().map_err(|err| err.to_string())? {
            break path;
        }
        stamp += chrono::Duration::seconds(1);
    };
    let partial = target.with_extension("partial");
    let _ = std::fs::remove_file(&partial);
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(data_dir.join(LIBRARY), flags)
        .map_err(|err| err.to_string())?;
    conn.busy_timeout(Duration::from_secs(30))
        .map_err(|err| err.to_string())?;
    if let Err(err) = conn.execute("VACUUM INTO ?1", [partial.to_string_lossy()]) {
        let _ = std::fs::remove_file(&partial);
        return Err(err.to_string());
    }
    drop(conn);
    if let Err(err) = std::fs::rename(&partial, &target) {
        let _ = std::fs::remove_file(&partial);
        return Err(err.to_string());
    }
    for old in list(data_dir).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(old.path);
    }
    Ok(target)
}

/// Number of photos in a backup or library, or why it can't be used.
pub fn check(path: &Path) -> Result<i64, String> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(path, flags).map_err(|err| err.to_string())?;
    conn.busy_timeout(Duration::from_secs(8))
        .map_err(|err| err.to_string())?;
    let ok: String = conn
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|err| err.to_string())?;
    if ok != "ok" {
        return Err(ok);
    }
    conn.query_row("SELECT count(*) FROM photos", [], |row| row.get(0))
        .map_err(|_| crate::i18n::tr("This isn't a Picasso library").to_string())
}

/// Stages `backup` to replace the library the next time Picasso starts.
pub fn stage_restore(data_dir: &Path, backup: &Path) -> Result<(), String> {
    with_restore_snapshot(data_dir, backup, |snapshot| {
        let _lock = hold(lock_file(&data_dir.join(RESTORE_LOCK))?)?;
        std::fs::rename(snapshot, data_dir.join(STAGED)).map_err(|err| err.to_string())
    })
}

/// A folder of its own in `data_dir` for one restore, locked while in use.
struct Workspace {
    dir: PathBuf,
    lock: Option<File>,
}

impl Workspace {
    fn new(data_dir: &Path) -> Result<Self, String> {
        use ring::rand::{SecureRandom, SystemRandom};

        let mut random = [0; 16];
        SystemRandom::new()
            .fill(&mut random)
            .map_err(|_| "Could not generate a restore workspace name".to_owned())?;
        let dir = data_dir.join(format!("{WORKSPACE}{:032x}", u128::from_ne_bytes(random)));
        std::fs::create_dir(&dir).map_err(|err| err.to_string())?;
        match lock_file(&dir.join(WORKSPACE_LOCK)).and_then(hold) {
            Ok(lock) => Ok(Self { dir, lock }),
            Err(err) => {
                let _ = std::fs::remove_file(dir.join(WORKSPACE_LOCK));
                let _ = std::fs::remove_dir(&dir);
                Err(err)
            }
        }
    }
}

impl Drop for Workspace {
    /// Removes the folder, unless it still holds a library that couldn't
    /// be moved back, which is kept for the user.
    fn drop(&mut self) {
        drop(self.lock.take());
        let _ = std::fs::remove_file(self.dir.join(WORKSPACE_LOCK));
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// Removes what restores that were cut short left in `data_dir`: their
/// snapshots, which may be a whole library each. A workspace still in use
/// is locked and left alone, and one that holds a library moved aside is
/// kept.
fn sweep_workspaces(data_dir: &Path, grace: Duration) {
    let Ok(entries) = std::fs::read_dir(data_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let ours = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(WORKSPACE));
        if !ours || !dir.is_dir() {
            continue;
        }
        // Another window may have made it a moment ago and not locked it
        // yet; one left by a restore cut short is swept at a later start.
        let young = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .is_ok_and(|made| made.elapsed().is_ok_and(|age| age < grace));
        if young {
            continue;
        }
        // Without its lock file a workspace is either being set up or
        // empty, so it's left alone.
        let Ok(lock) = OpenOptions::new()
            .write(true)
            .open(dir.join(WORKSPACE_LOCK))
        else {
            continue;
        };
        // The snapshot changes while a restore writes it; the folder doesn't.
        let age = [dir.clone(), dir.join(SNAPSHOT)]
            .iter()
            .filter_map(|path| path.metadata().and_then(|meta| meta.modified()).ok())
            .filter_map(|modified| modified.elapsed().ok())
            .min();
        if !abandoned(lock.try_lock(), age) {
            continue;
        }
        for path in database_files(&dir.join(SNAPSHOT)) {
            let _ = std::fs::remove_file(path);
        }
        drop(lock);
        let _ = std::fs::remove_file(dir.join(WORKSPACE_LOCK));
        let _ = std::fs::remove_dir(&dir);
    }
}

/// Whether a workspace may be swept, from trying its lock and how long ago
/// anything in it last changed: no restore holds it, or, where files can't
/// be locked, it is too old for one to.
fn abandoned(lock: Result<(), TryLockError>, age: Option<Duration>) -> bool {
    match lock {
        Ok(()) => true,
        Err(TryLockError::Error(err)) if no_locks(&err) => {
            age.is_some_and(|age| age >= WORKSPACE_ABANDONED)
        }
        Err(_) => false,
    }
}

fn with_restore_snapshot<T>(
    data_dir: &Path,
    source: &Path,
    use_snapshot: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let workspace = Workspace::new(data_dir)?;
    let snapshot = workspace.dir.join(SNAPSHOT);
    let result = (|| {
        // SQLite reads the main file and its WAL as one consistent snapshot.
        let path = snapshot
            .to_str()
            .ok_or_else(|| snapshot.display().to_string())?;
        {
            let _source_lock = if is_live_library(data_dir, source) {
                lock_library_reader(source)?
            } else {
                None
            };
            let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let conn = Connection::open_with_flags(source, flags).map_err(|err| err.to_string())?;
            conn.busy_timeout(Duration::from_secs(30))
                .map_err(|err| err.to_string())?;
            conn.execute("VACUUM INTO ?1", [path])
                .map_err(|err| err.to_string())?;
        }
        check(&snapshot)?;
        use_snapshot(&snapshot)
    })();
    let _ = std::fs::remove_file(&snapshot);
    drop(workspace);
    result
}

/// The exclusive lock on the library, or `None` where the filesystem has
/// no locks.
fn lock_library_for_restore(data_dir: &Path, wait: Duration) -> Result<Option<File>, String> {
    let lock = lock_file(&data_dir.join(LIBRARY_LOCK))?;
    let start = Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(Some(lock)),
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return Err(BUSY.to_owned()),
            Err(TryLockError::Error(err)) if no_locks(&err) => return Ok(None),
            Err(TryLockError::Error(err)) => return Err(err.to_string()),
        }
    }
}

/// Swaps in a staged backup, after backing up the library it replaces.
/// Runs before the library opens. `None` when nothing was staged. Also
/// clears away what restores that were cut short left behind.
pub fn apply_staged(data_dir: &Path) -> Option<Result<(), String>> {
    sweep_workspaces(data_dir, WORKSPACE_GRACE);
    apply_staged_wait(data_dir, Duration::from_secs(10))
}

fn apply_staged_wait(data_dir: &Path, wait: Duration) -> Option<Result<(), String>> {
    let staged = data_dir.join(STAGED);
    if !staged.exists() {
        return None;
    }
    let result = (|| {
        let _library = lock_library_for_restore(data_dir, wait)?;
        let _lock = hold(lock_file(&data_dir.join(RESTORE_LOCK))?)?;
        Ok(staged.exists().then(|| swap_in(data_dir, &staged)))
    })();
    match result {
        Ok(result) => result,
        Err(err) => Some(Err(err)),
    }
}

fn swap_in(data_dir: &Path, staged: &Path) -> Result<(), String> {
    if let Err(err) = check(staged) {
        // The staged copy is spoiled; trying it at every start won't mend
        // it. The backup it was made from is still there to pick again.
        for path in database_files(staged) {
            let _ = std::fs::remove_file(path);
        }
        return Err(err);
    }
    let library = data_dir.join(LIBRARY);
    if library.exists() {
        create_backup(data_dir)?;
    }
    let workspace = Workspace::new(data_dir)?;
    let aside = workspace.dir.join(LIBRARY);
    let result = replace_library(&library, &aside, Some(staged));
    if result.is_ok() {
        for path in database_files(&aside) {
            let _ = std::fs::remove_file(path);
        }
    }
    // A workspace that still holds files that couldn't be moved back stays.
    drop(workspace);
    result
}

/// Moves a library that can't be opened aside as
/// `picasso-damaged-YYYYMMDD-HHMMSS.db`, with its `-wal` and `-shm` files, so
/// it is kept for repair tools, then puts `backup` in its place, or nothing,
/// in which case Picasso starts a new library. Returns the moved library.
pub fn replace_damaged(data_dir: &Path, backup: Option<&Path>) -> Result<PathBuf, String> {
    let replace = |snapshot: Option<&Path>| {
        let _library = lock_library_for_restore(data_dir, Duration::ZERO)?;
        let _lock = hold(lock_file(&data_dir.join(RESTORE_LOCK))?)?;
        replace_damaged_locked(data_dir, snapshot)
    };
    match backup {
        Some(source) => with_restore_snapshot(data_dir, source, |snapshot| replace(Some(snapshot))),
        None => replace(None),
    }
}

fn replace_damaged_locked(data_dir: &Path, snapshot: Option<&Path>) -> Result<PathBuf, String> {
    let library = data_dir.join(LIBRARY);
    if !library.is_file() {
        return Err(format!("{} doesn't exist", library.display()));
    }
    let aside = data_dir.join(format!("picasso-damaged-{}.db", Local::now().format(STAMP)));
    if database_files(&aside).iter().any(|path| path.exists()) {
        return Err(format!("{} already exists", aside.display()));
    }
    replace_library(&library, &aside, snapshot)?;
    Ok(aside)
}

fn replace_library(library: &Path, aside: &Path, snapshot: Option<&Path>) -> Result<(), String> {
    let wait = if cfg!(windows) {
        MOVE_WAIT
    } else {
        Duration::ZERO
    };
    let start = Instant::now();
    while let Err(err) = move_with_sidecars(library, aside) {
        // Windows refuses to move a file another process still has open.
        if start.elapsed() >= wait || !in_use(&err) {
            return Err(err.to_string());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    if let Some(snapshot) = snapshot {
        if let Err(err) = std::fs::rename(snapshot, library) {
            return match move_with_sidecars(aside, library) {
                Ok(()) => Err(err.to_string()),
                Err(rollback) => Err(format!("{err}; {}: {rollback}", aside.display())),
            };
        }
    }
    Ok(())
}

/// Whether Windows refused a move because the file is open elsewhere:
/// access denied, a sharing violation, or a lock violation.
fn in_use(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(5 | 32 | 33))
}

fn database_files(path: &Path) -> [PathBuf; 3] {
    let side = |suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    [path.to_owned(), side("-wal"), side("-shm")]
}

/// Renames a database together with its `-wal` and `-shm` files, which hold
/// changes not yet written into it. If one can't be moved, those already
/// moved go back, so a database is never parted from its `-wal`.
fn move_with_sidecars(from: &Path, to: &Path) -> std::io::Result<()> {
    let moves: Vec<(PathBuf, PathBuf)> = database_files(from)
        .into_iter()
        .zip(database_files(to))
        .filter(|(source, _)| source.exists())
        .collect();
    for (done, (source, target)) in moves.iter().enumerate() {
        if let Err(err) = std::fs::rename(source, target) {
            let mut failures = Vec::new();
            for (source, target) in moves[..done].iter().rev() {
                if let Err(rollback) = std::fs::rename(target, source) {
                    failures.push(format!("{}: {rollback}", target.display()));
                }
            }
            if !failures.is_empty() {
                return Err(std::io::Error::other(format!(
                    "{err}; {}",
                    failures.join(", ")
                )));
            }
            return Err(err);
        }
    }
    Ok(())
}

/// What AppRun says starts Picasso again (`PICASSO_RELAUNCH`): the AppImage,
/// or AppRun in an unpacked one. Either way the new Picasso gets AppRun's
/// library path, which the executable inside lacks once Picasso has put the
/// system's back, and the AppImage stays mounted after this process exits.
static RELAUNCH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

/// Takes `PICASSO_RELAUNCH` from the environment, so programs Picasso starts
/// don't inherit it. Called from `main` before any thread starts.
#[cfg(target_os = "linux")]
pub fn take_relaunch_command() {
    let command = std::env::var_os("PICASSO_RELAUNCH")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    std::env::remove_var("PICASSO_RELAUNCH");
    let _ = RELAUNCH.set(command);
}

/// Starts Picasso again and returns; the caller then closes this window.
pub fn relaunch() -> Result<(), String> {
    let exe = match RELAUNCH.get().cloned().flatten() {
        Some(command) => command,
        None => std::env::current_exe().map_err(|err| err.to_string())?,
    };
    std::process::Command::new(exe)
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("picasso-backup-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::db::Database::open(&dir.join(LIBRARY)).unwrap();
        db.create_album("Trip").unwrap();
        dir
    }

    fn albums(dir: &Path) -> i64 {
        let conn = Connection::open(dir.join(LIBRARY)).unwrap();
        conn.query_row("SELECT count(*) FROM albums", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn backups_are_listed_newest_first_and_only_the_last_few_kept() {
        let dir = library("keep");
        assert!(due(&dir));
        let folder = super::dir(&dir);
        std::fs::create_dir_all(&folder).unwrap();
        for day in 1..=7 {
            std::fs::write(
                folder.join(format!("{PREFIX}2020010{day}-120000.db")),
                b"old",
            )
            .unwrap();
        }
        std::fs::write(folder.join("notes.txt"), b"not a backup").unwrap();
        assert!(due(&dir), "a week-old backup makes a new one due");
        let made = create(&dir).unwrap();
        let backups = list(&dir);
        assert_eq!(backups.len(), KEEP);
        assert_eq!(backups[0].path, made);
        assert!(backups[1]
            .path
            .ends_with(format!("{PREFIX}20200107-120000.db")));
        assert!(!due(&dir));
        assert_eq!(check(&made).unwrap(), 0);
        assert!(check(&folder.join(format!("{PREFIX}20200107-120000.db"))).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_installation_puts_the_original_database_and_sidecars_back() {
        let dir = library("restore-rollback");
        let library = dir.join(LIBRARY);
        let aside = dir.join("original.db");
        let files = database_files(&library);
        std::fs::write(&files[1], b"original wal").unwrap();
        std::fs::write(&files[2], b"original shm").unwrap();
        let original = files.each_ref().map(|path| std::fs::read(path).unwrap());
        assert!(replace_library(&library, &aside, Some(&dir.join("missing.db"))).is_err());
        assert_eq!(
            files.each_ref().map(|path| std::fs::read(path).unwrap()),
            original
        );
        assert!(database_files(&aside).iter().all(|path| !path.exists()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_recovery_respects_the_live_library_lock() {
        let dir = library("damaged-locked");
        let reader = crate::db::Database::open_reader(&dir.join(LIBRARY)).unwrap();
        assert!(replace_damaged(&dir, None).is_err());
        assert!(damaged_copies(&dir).is_empty());
        assert_eq!(albums(&dir), 1);
        drop(reader);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn staged_snapshot_includes_committed_wal_data() {
        let source = library("snapshot-source");
        let dest = library("snapshot-dest");
        let path = source.join(LIBRARY);
        let writer = crate::db::Database::open(&path).unwrap();
        writer.create_album("In the WAL").unwrap();
        assert!(std::fs::metadata(&database_files(&path)[1]).unwrap().len() > 32);
        stage_restore(&dest, &path).unwrap();
        apply_staged_wait(&dest, Duration::ZERO).unwrap().unwrap();
        assert_eq!(albums(&dest), 2);
        drop(writer);
        std::fs::remove_dir_all(source).unwrap();
        std::fs::remove_dir_all(dest).unwrap();
    }

    #[test]
    fn concurrent_staging_publishes_one_complete_snapshot() {
        let first = library("stage-first");
        let second = library("stage-second");
        let dest = library("stage-destination");
        crate::db::Database::open(&second.join(LIBRARY))
            .unwrap()
            .create_album("Second")
            .unwrap();
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for source in [&first, &second] {
                let start = &start;
                let dest = &dest;
                scope.spawn(move || {
                    start.wait();
                    stage_restore(dest, &source.join(LIBRARY)).unwrap();
                });
            }
        });
        check(&dest.join(STAGED)).unwrap();
        apply_staged_wait(&dest, Duration::ZERO).unwrap().unwrap();
        assert!([1, 2].contains(&albums(&dest)));
        for dir in [first, second, dest] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn restore_waits_for_live_library_connections() {
        let dir = library("restore-locked");
        let path = dir.join(LIBRARY);
        let backup = create(&dir).unwrap();
        let writer = crate::db::Database::open(&path).unwrap();
        let reader = crate::db::Database::open_reader(&path).unwrap();
        writer.create_album("Later").unwrap();
        stage_restore(&dir, &backup).unwrap();
        // Untranslated, so the startup restore can show it in the language
        // set after it.
        assert_eq!(
            apply_staged_wait(&dir, Duration::ZERO),
            Some(Err(BUSY.to_owned()))
        );
        drop(writer);
        assert!(apply_staged_wait(&dir, Duration::ZERO).unwrap().is_err());
        assert_eq!(albums(&dir), 2);
        assert!(dir.join(STAGED).exists());
        drop(reader);
        apply_staged_wait(&dir, Duration::ZERO).unwrap().unwrap();
        assert_eq!(albums(&dir), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_filesystem_without_locks_is_told_apart_from_a_lock_that_failed() {
        assert!(no_locks(&std::io::Error::from(
            std::io::ErrorKind::Unsupported
        )));
        #[cfg(unix)]
        assert!(no_locks(&std::io::Error::from_raw_os_error(libc::ENOLCK)));
        assert!(!no_locks(&std::io::Error::from(
            std::io::ErrorKind::PermissionDenied
        )));
    }

    #[test]
    fn without_locks_only_long_abandoned_workspaces_are_swept() {
        let unsupported = || {
            Err(TryLockError::Error(std::io::Error::from(
                std::io::ErrorKind::Unsupported,
            )))
        };
        let hour = Duration::from_secs(3_600);
        assert!(abandoned(Ok(()), Some(hour)));
        assert!(!abandoned(Err(TryLockError::WouldBlock), Some(hour * 48)));
        assert!(!abandoned(unsupported(), Some(hour)));
        assert!(!abandoned(unsupported(), None));
        assert!(abandoned(unsupported(), Some(hour * 25)));
        let failed = Err(TryLockError::Error(std::io::Error::from(
            std::io::ErrorKind::PermissionDenied,
        )));
        assert!(!abandoned(failed, Some(hour * 48)));
    }

    #[test]
    fn a_spoiled_staged_restore_is_dropped_instead_of_retried() {
        let dir = library("restore-spoiled");
        std::fs::write(dir.join(STAGED), b"not a database").unwrap();
        assert!(apply_staged_wait(&dir, Duration::ZERO).unwrap().is_err());
        assert!(!dir.join(STAGED).exists());
        assert_eq!(apply_staged_wait(&dir, Duration::ZERO), None);
        assert_eq!(albums(&dir), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_library_from_elsewhere_is_restored_without_locking_its_folder() {
        let source = library("restore-foreign-source");
        let dest = library("restore-foreign-dest");
        let copy = source.join("copy");
        std::fs::create_dir(&copy).unwrap();
        std::fs::copy(create(&source).unwrap(), copy.join(LIBRARY)).unwrap();
        stage_restore(&dest, &copy.join(LIBRARY)).unwrap();
        assert!(!copy.join(LIBRARY_LOCK).exists());
        assert!(is_live_library(&dest, &dest.join(LIBRARY)));
        assert!(!is_live_library(&dest, &copy.join(LIBRARY)));
        std::fs::remove_dir_all(source).unwrap();
        std::fs::remove_dir_all(dest).unwrap();
    }

    #[test]
    fn startup_sweeps_restores_cut_short_but_keeps_what_matters() {
        let dir = library("restore-sweep");
        let workspace = |name: &str| {
            let path = dir.join(format!("{WORKSPACE}{name}"));
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join(WORKSPACE_LOCK), b"").unwrap();
            std::fs::write(path.join(SNAPSHOT), b"partial copy").unwrap();
            path
        };
        let crashed = workspace("crashed");
        let busy = workspace("busy");
        let held = lock_file(&busy.join(WORKSPACE_LOCK)).unwrap();
        held.lock().unwrap();
        let kept = workspace("kept");
        std::fs::write(kept.join(LIBRARY), b"library moved aside").unwrap();
        // Just made, so maybe still being set up by another window.
        assert_eq!(apply_staged(&dir), None);
        assert!(crashed.join(SNAPSHOT).exists());
        sweep_workspaces(&dir, Duration::ZERO);
        assert!(!crashed.exists());
        assert!(busy.join(SNAPSHOT).exists());
        assert!(kept.join(LIBRARY).exists());
        assert!(!kept.join(SNAPSHOT).exists());
        drop(held);
        // A restore that finishes leaves no workspace behind.
        let backup = create(&dir).unwrap();
        stage_restore(&dir, &backup).unwrap();
        apply_staged_wait(&dir, Duration::ZERO).unwrap().unwrap();
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(WORKSPACE))
            .map(|entry| entry.path())
            .collect();
        assert_eq!(left.len(), 2, "{left:?}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn concurrent_backups_publish_distinct_files() {
        let dir = library("concurrent");
        let start = std::sync::Barrier::new(3);
        let paths = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..3)
                .map(|_| {
                    scope.spawn(|| {
                        start.wait();
                        create(&dir).unwrap()
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| job.join().unwrap())
                .collect::<std::collections::HashSet<_>>()
        });
        assert_eq!(paths.len(), 3);
        for path in paths {
            assert_eq!(check(&path).unwrap(), 0);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_staged_backup_replaces_the_library_at_the_next_start() {
        let dir = library("restore");
        let backup = create(&dir).unwrap();
        crate::db::Database::open(&dir.join(LIBRARY))
            .unwrap()
            .create_album("Later")
            .unwrap();
        assert_eq!(albums(&dir), 2);
        assert!(apply_staged(&dir).is_none());
        stage_restore(&dir, &backup).unwrap();
        apply_staged(&dir).unwrap().unwrap();
        assert_eq!(albums(&dir), 1, "the backup's library is back");
        assert!(!dir.join(STAGED).exists());
        // The library it replaced was backed up first.
        let newest = &list(&dir)[0];
        let conn = Connection::open(&newest.path).unwrap();
        let count: i64 = conn
            .query_row("SELECT count(*) FROM albums", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_restored_backup_brings_back_everything_the_user_set() {
        use crate::db::{Database, ScanRecord};
        use crate::track::{Point, Track};
        use crate::types::{Nav, NewPhoto, Sort, Unreadable};

        let dir = library("everything");
        let photos = dir.join("photos");
        std::fs::create_dir_all(photos.join("skip")).unwrap();
        let db = Database::open(&dir.join(LIBRARY)).unwrap();
        let folder_id = db.add_folder(&photos).unwrap();
        let photos = photos.canonicalize().unwrap();
        let path = |name: &str| photos.join(name).to_string_lossy().into_owned();
        let record = |name: &str| ScanRecord {
            photo: NewPhoto {
                folder_id,
                path: path(name),
                filename: name.into(),
                width: 4000,
                height: 3000,
                bytes: 1234,
                taken_at: 1_700_000_000,
                modified_at: 1_700_000_100,
                camera: "Camera".into(),
                lens: "Lens".into(),
                focal_mm: 35.0,
                gps_lat: Some(25.03),
                gps_lon: Some(121.56),
                duration: 0.0,
            },
            existing: None,
            star: None,
            caption: None,
            rotation: None,
            pin: None,
            complete: true,
        };
        let ids = db
            .write_batch(&[record("a.jpg"), record("b.jpg"), record("gone.jpg")])
            .unwrap()
            .ids;
        let (a, b) = (ids[0], ids[1]);
        db.set_stars(&[a], true);
        db.set_caption(a, "Sunset");
        db.rotate(&[a], 90);
        db.set_pins(&[b], 1.5, 2.5);
        db.shift_taken(&[b], 3600);
        let album = db.albums()[0].id;
        db.add_to_album(album, &[a, b]);
        let steps = r#"[{"control":"exposure","value":0.5}]"#;
        db.save_edit_history(a, steps, 1, 1);
        db.set_setting("user_presets", r#"[{"name":"Mine"}]"#);
        let track = Track {
            name: "Walk".into(),
            segments: vec![vec![
                Point {
                    lat: 25.0,
                    lon: 121.0,
                    time: Some(1),
                },
                Point {
                    lat: 25.1,
                    lon: 121.1,
                    time: Some(60),
                },
            ]],
        };
        db.store_track(folder_id, &path("walk.gpx"), 10, 1, &track)
            .unwrap();
        db.exclude_dir(&photos.join("skip")).unwrap();
        let broken = Unreadable {
            path: path("broken.jpg"),
            reason: "damaged".into(),
            folder: false,
            bytes: 5,
            modified_at: 6,
        };
        db.store_unreadable(folder_id, &[broken], true, &Default::default());
        let trip = db
            .create_trip(&crate::trip::TripDraft::new("Capital", "Asia/Taipei"))
            .unwrap();
        let members = db.add_to_trip(trip, &[a, b]).unwrap();
        let day = db.add_trip_day(trip, None, "Arrival").unwrap();
        db.move_to_day(trip, Some(day), &members[..1], crate::trip::DaySource::User)
            .unwrap();
        db.link_trip_track(trip, db.tracks()[0].0, Some(day))
            .unwrap();
        let story = db.create_story(trip, "Rain").unwrap();
        let blocks = [crate::trip::StoryBlock::new(crate::trip::Block::Photo(
            crate::trip::MediaUse::new(members[1]),
        ))];
        db.save_story_blocks(story, 1, &blocks).unwrap();
        db.set_caption(ids[2], "kept for 90 days");
        db.remove_missing(folder_id, &[path("a.jpg"), path("b.jpg")]);
        drop(db);

        let backup = create(&dir).unwrap();
        let clean = library("everything-restored");
        std::fs::remove_file(clean.join(LIBRARY)).unwrap();
        stage_restore(&clean, &backup).unwrap();
        apply_staged(&clean).unwrap().unwrap();

        let db = Database::open(&clean.join(LIBRARY)).unwrap();
        let a = db.photo(a).unwrap();
        assert!(a.starred);
        assert_eq!(
            (
                a.caption.as_str(),
                a.rotation,
                a.camera.as_str(),
                a.lens.as_str()
            ),
            ("Sunset", 90, "Camera", "Lens")
        );
        assert_eq!((a.gps_lat, a.gps_lon), (Some(25.03), Some(121.56)));
        let b = db.photo(b).unwrap();
        assert_eq!(
            (b.pin_lat, b.pin_lon, b.taken_at),
            (Some(1.5), Some(2.5), 1_700_003_600)
        );
        assert_eq!(db.photos(&Nav::Album(album), "", Sort::Name).len(), 2);
        assert_eq!(db.albums()[0].name, "Trip");
        assert_eq!(db.edit_history(a.id), Some((steps.to_string(), 1)));
        assert_eq!(
            db.setting("user_presets").as_deref(),
            Some(r#"[{"name":"Mine"}]"#)
        );
        assert_eq!(db.tracks()[0].3, track);
        assert_eq!(db.excluded_dirs().len(), 1);
        assert_eq!(db.unreadable().len(), 1);
        assert_eq!(db.folders().len(), 1);
        let trips = db.trips(&crate::trip::TripQuery::default());
        assert_eq!(
            trips
                .iter()
                .map(|trip| trip.title.as_str())
                .collect::<Vec<_>>(),
            ["Capital"],
            "trips came along"
        );
        assert_eq!(db.trip_days(trip)[0].title, "Arrival");
        assert_eq!(
            db.count_trip_members(trip, &crate::trip::MemberQuery::default()),
            2
        );
        assert_eq!(db.trip_tracks(trip)[0].day_id, Some(day));
        assert_eq!(db.story(story).unwrap().title, "Rain");
        assert_eq!(
            db.story_blocks(story),
            blocks,
            "with the story's blocks and their ids"
        );
        let back = db.write_batch(&[record("gone.jpg")]).unwrap().ids[0];
        assert_eq!(
            db.adopt_archived(),
            vec![back],
            "the archive of removed photos came along"
        );
        assert_eq!(db.photo(back).unwrap().caption, "kept for 90 days");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&clean);
    }

    #[test]
    fn a_backup_that_cannot_be_written_reports_it_and_leaves_nothing_behind() {
        let dir = library("unwritable");
        std::fs::write(super::dir(&dir), b"a file where the backups folder goes").unwrap();
        assert!(create(&dir).is_err());

        let missing = library("no-library");
        std::fs::remove_file(missing.join(LIBRARY)).unwrap();
        assert!(create(&missing).is_err());
        let left: Vec<_> = std::fs::read_dir(super::dir(&missing))
            .unwrap()
            .flatten()
            .collect();
        assert!(left.is_empty(), "no partial copy is left");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&missing);
    }

    fn damage(dir: &Path) -> Vec<u8> {
        let garbage = b"not a database, just some bytes that SQLite cannot read".repeat(200);
        std::fs::write(dir.join(LIBRARY), &garbage).unwrap();
        assert!(crate::db::Database::open(&dir.join(LIBRARY)).is_err());
        std::fs::write(dir.join(format!("{LIBRARY}-wal")), b"wal").unwrap();
        garbage
    }

    fn damaged_copies(dir: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("picasso-damaged-")
            })
            .collect();
        found.sort();
        found
    }

    #[test]
    fn a_damaged_library_is_kept_aside_and_a_backup_takes_its_place() {
        let dir = library("damaged");
        let backup = create(&dir).unwrap();
        let garbage = damage(&dir);
        let aside = replace_damaged(&dir, Some(&backup)).unwrap();
        assert_eq!(
            std::fs::read(&aside).unwrap(),
            garbage,
            "the damaged library is kept as it was"
        );
        let wal = PathBuf::from(format!("{}-wal", aside.display()));
        assert_eq!(
            std::fs::read(&wal).unwrap(),
            b"wal",
            "unsaved changes go with it"
        );
        assert!(damaged_copies(&dir).contains(&aside));
        assert!(!dir.join(format!("{LIBRARY}-wal")).exists());
        let db = crate::db::Database::open(&dir.join(LIBRARY)).unwrap();
        assert_eq!(db.albums().len(), 1, "the backup's album is back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_library_can_make_way_for_a_new_one() {
        let dir = library("damaged-new");
        let garbage = damage(&dir);
        let aside = replace_damaged(&dir, None).unwrap();
        assert_eq!(std::fs::read(&aside).unwrap(), garbage);
        let db = crate::db::Database::open(&dir.join(LIBRARY)).unwrap();
        assert!(db.albums().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_library_another_program_is_writing_to_passes_the_check() {
        let dir = library("busy");
        let writer = Connection::open(dir.join(LIBRARY)).unwrap();
        writer
            .execute_batch(
                "BEGIN IMMEDIATE; INSERT INTO albums (name, created_at) VALUES ('Busy', 0);",
            )
            .unwrap();
        assert!(
            check(&dir.join(LIBRARY)).is_ok(),
            "a busy library is not damaged, so it is never replaced"
        );
        writer.execute_batch("ROLLBACK").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn there_is_nothing_to_replace_without_a_library() {
        let dir = library("no-library-to-replace");
        std::fs::remove_file(dir.join(LIBRARY)).unwrap();
        assert!(replace_damaged(&dir, None).is_err());
        assert!(damaged_copies(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_bad_backup_leaves_the_damaged_library_where_it_was() {
        let dir = library("damaged-bad-backup");
        let garbage = damage(&dir);
        let bad = dir.join("bad.db");
        std::fs::write(&bad, b"also not a database").unwrap();
        assert!(replace_damaged(&dir, Some(&bad)).is_err());
        assert_eq!(std::fs::read(dir.join(LIBRARY)).unwrap(), garbage);
        assert!(damaged_copies(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
