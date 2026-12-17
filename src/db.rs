//! SQLite catalog. The UI and the background indexer each open their own connection.

mod sites;
pub use sites::{PlaceChoice, PostTerms, Publication, PublishJob, Site, Upload};
mod trips;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

use crate::track::Track;
use crate::types::{
    unix_now, Album, Folder, Nav, NewPhoto, Photo, Sort, Unreadable, EARLIEST_PHOTO,
};

/// Bumped whenever the scanner starts reading new metadata from files, so
/// rows written by an older build are probed once more on the next scan.
pub const INDEX_VERSION: i64 = 3;

/// Kept with each file a scan couldn't read, and bumped whenever the
/// decoders learn to read files they refused, such as Apple's CgBI PNGs, so
/// those are tried again on the next scan without waiting for a week. It
/// never goes below [`INDEX_VERSION`], which reads every file again anyway.
pub const DECODER_VERSION: i64 = 4;

/// Layout of the library, kept in `PRAGMA user_version`. 0 is any library
/// from before the number was kept; `docs/DATABASE.md` lists each change.
pub const SCHEMA_VERSION: i64 = 2;

const PHOTO_COLS: &str = "\
p.id, p.folder_id, p.path, p.filename, p.width, p.height, p.bytes, \
p.taken_at, p.modified_at, p.starred, p.caption, p.camera, \
p.gps_lat, p.gps_lon, p.pin_lat, p.pin_lon, p.rotation, p.duration, \
p.lens, p.focal_mm";

/// Days a removed photo's stars, captions, albums and edits are kept, so
/// they come back if the file returns or turns up under another name.
const ARCHIVE_DAYS: i64 = 90;

/// Days before a file that couldn't be read is tried again although it
/// hasn't changed, in case it was only locked or the drive was failing.
const UNREADABLE_RETRY_DAYS: i64 = 7;

/// True for a photo row with anything the user set by hand.
const HAS_USER_DATA: &str = "\
(p.starred != 0 OR p.caption != '' OR p.rotation != 0 OR p.pin_lat IS NOT NULL OR p.date_set != 0 \
OR EXISTS (SELECT 1 FROM album_photos ap WHERE ap.photo_id = p.id) \
OR EXISTS (SELECT 1 FROM edits e WHERE e.photo_id = p.id))";

/// Copies the user data of the matching photos into `photo_archive`. The
/// filter appended to `WHERE` takes `?1`; `?2` is the removal time.
const ARCHIVE_SQL: &str = "\
INSERT OR REPLACE INTO photo_archive(path, bytes, modified_at, taken_at, data, removed_at)
SELECT p.path, p.bytes, p.modified_at, p.file_taken_at,
    json_object(
        'starred', p.starred, 'caption', p.caption, 'rotation', p.rotation,
        'pin_lat', p.pin_lat, 'pin_lon', p.pin_lon,
        'taken_set', CASE WHEN p.date_set != 0 THEN p.taken_at END,
        'albums', json((SELECT json_group_array(ap.album_id) FROM album_photos ap WHERE ap.photo_id = p.id)),
        'steps', (SELECT e.steps FROM edits e WHERE e.photo_id = p.id),
        'applied', (SELECT e.applied FROM edits e WHERE e.photo_id = p.id)
    ),
    ?2
FROM photos p WHERE ";

pub struct Database {
    conn: Connection,
    // Declared after the connection so it stays locked during SQLite cleanup.
    _library_lock: Option<std::fs::File>,
}

/// What the catalog already knows about a file, used to skip unchanged files
/// without opening them.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub id: i64,
    pub modified_at: i64,
    pub bytes: u64,
    pub version: i64,
}

impl Known {
    pub fn current(&self, modified_at: i64, bytes: u64) -> bool {
        self.modified_at == modified_at && self.bytes == bytes && self.version >= INDEX_VERSION
    }
}

/// One probed file ready to be written by [`Database::write_batch`].
#[derive(Clone, Debug)]
pub struct ScanRecord {
    pub photo: NewPhoto,
    /// Row id when the file was already in the catalog.
    pub existing: Option<i64>,
    /// Star and caption imported from `.picasa.ini` for a file seen the first time.
    pub star: Option<bool>,
    pub caption: Option<String>,
    /// Clockwise rotation imported from `.picasa.ini` for a new file.
    pub rotation: Option<i32>,
    /// Place imported from the folder's geotag file for a new file.
    pub pin: Option<(f64, f64)>,
    /// False when the file could only be read in part (a video while FFmpeg
    /// is missing), so the next scan probes it again.
    pub complete: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BatchResult {
    pub inserted: usize,
    pub updated: usize,
    /// Row id of each record, in the order the records were given; 0 for
    /// a record left out because its folder is excluded from scanning.
    pub ids: Vec<i64>,
}

/// The library setting listing the pinned folders' paths, as JSON.
pub const PINNED_DIRS: &str = "pinned_dirs";

/// Whether `path` is one of `dirs` or under one, by whole path components.
pub fn under_any(path: &Path, dirs: &[PathBuf]) -> bool {
    dirs.iter().any(|dir| path.starts_with(dir))
}

impl Database {
    pub fn open(path: &Path) -> Result<Self, String> {
        crate::raise_open_file_limit();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let _library_lock = crate::backup::lock_library_reader(path)?;
        let conn = Connection::open(path).map_err(|err| err.to_string())?;
        conn.busy_timeout(std::time::Duration::from_secs(8))
            .map_err(|err| err.to_string())?;
        conn.execute_batch(
            "\
            PRAGMA journal_mode=WAL;
            PRAGMA synchronous=NORMAL;
            PRAGMA foreign_keys=ON;
            ",
        )
        .map_err(|err| err.to_string())?;
        let db = Self {
            conn,
            _library_lock,
        };
        db.migrate()?;
        Ok(db)
    }

    /// A read-only connection for queries on another thread. The schema is
    /// left to the connection [`Database::open`] made.
    /// Changes whenever the library may have changed: a row written through
    /// this connection, or a commit by another, such as the scanner's.
    /// Reading it doesn't touch the disk.
    pub fn change_stamp(&self) -> (u64, i64) {
        let others = self
            .conn
            .prepare_cached("PRAGMA data_version")
            .and_then(|mut statement| statement.query_row([], |row| row.get(0)))
            .unwrap_or(-1);
        (self.conn.total_changes(), others)
    }

    pub fn open_reader(path: &Path) -> Result<Self, String> {
        let _library_lock = crate::backup::lock_library_reader(path)?;
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(path, flags).map_err(|err| err.to_string())?;
        conn.busy_timeout(std::time::Duration::from_secs(8))
            .map_err(|err| err.to_string())?;
        Ok(Self {
            conn,
            _library_lock,
        })
    }

    #[cfg(test)]
    pub fn conn_for_tests(&self) -> &Connection {
        &self.conn
    }

    /// Rows this connection has changed since it opened.
    pub fn changes(&self) -> u64 {
        self.conn.total_changes()
    }

    /// Brings the schema up to [`SCHEMA_VERSION`] in one transaction, so an
    /// upgrade that fails or is cut short leaves the library as it was.
    fn migrate(&self) -> Result<(), String> {
        let tx = rusqlite::Transaction::new_unchecked(
            &self.conn,
            rusqlite::TransactionBehavior::Immediate,
        )
        .map_err(|err| err.to_string())?;
        self.upgrade()?;
        let found: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(|err| err.to_string())?;
        // A library a newer Picasso upgraded keeps its number; its additions
        // are only ever new tables and columns, which this build ignores.
        if found < SCHEMA_VERSION {
            self.conn
                .execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))
                .map_err(|err| err.to_string())?;
        }
        tx.commit().map_err(|err| err.to_string())
    }

    fn upgrade(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "\
                CREATE TABLE IF NOT EXISTS folders (
                    id INTEGER PRIMARY KEY,
                    path TEXT NOT NULL UNIQUE,
                    added_at INTEGER NOT NULL,
                    scan_pending INTEGER NOT NULL DEFAULT 1
                );
                CREATE TABLE IF NOT EXISTS photos (
                    id INTEGER PRIMARY KEY,
                    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
                    path TEXT NOT NULL UNIQUE,
                    filename TEXT NOT NULL,
                    width INTEGER NOT NULL DEFAULT 0,
                    height INTEGER NOT NULL DEFAULT 0,
                    bytes INTEGER NOT NULL DEFAULT 0,
                    taken_at INTEGER NOT NULL DEFAULT 0,
                    modified_at INTEGER NOT NULL DEFAULT 0,
                    starred INTEGER NOT NULL DEFAULT 0,
                    caption TEXT NOT NULL DEFAULT '',
                    camera TEXT NOT NULL DEFAULT '',
                    gps_lat REAL,
                    gps_lon REAL,
                    pin_lat REAL,
                    pin_lon REAL,
                    rotation INTEGER NOT NULL DEFAULT 0,
                    indexed_version INTEGER NOT NULL DEFAULT 0
                );
                CREATE TABLE IF NOT EXISTS albums (
                    id INTEGER PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS album_photos (
                    album_id INTEGER NOT NULL REFERENCES albums(id) ON DELETE CASCADE,
                    photo_id INTEGER NOT NULL REFERENCES photos(id) ON DELETE CASCADE,
                    PRIMARY KEY (album_id, photo_id)
                );
                CREATE TABLE IF NOT EXISTS settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS edits (
                    photo_id INTEGER PRIMARY KEY REFERENCES photos(id) ON DELETE CASCADE,
                    steps TEXT NOT NULL,
                    applied INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS photo_archive (
                    path TEXT PRIMARY KEY,
                    bytes INTEGER NOT NULL,
                    modified_at INTEGER NOT NULL,
                    taken_at INTEGER NOT NULL,
                    data TEXT NOT NULL,
                    removed_at INTEGER NOT NULL
                );
                CREATE TABLE IF NOT EXISTS unreadable (
                    path TEXT PRIMARY KEY,
                    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
                    reason TEXT NOT NULL,
                    is_folder INTEGER NOT NULL DEFAULT 0,
                    bytes INTEGER NOT NULL DEFAULT 0,
                    modified_at INTEGER NOT NULL DEFAULT 0,
                    checked_at INTEGER NOT NULL,
                    indexed_version INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_unreadable_folder ON unreadable(folder_id);
                CREATE TABLE IF NOT EXISTS excluded (
                    path TEXT PRIMARY KEY,
                    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE
                );
                CREATE INDEX IF NOT EXISTS idx_photos_folder ON photos(folder_id);
                -- GPS tracks from GPX and KML files; `points` is Track::encode.
                CREATE TABLE IF NOT EXISTS tracks (
                    id INTEGER PRIMARY KEY,
                    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
                    path TEXT NOT NULL UNIQUE,
                    name TEXT NOT NULL,
                    bytes INTEGER NOT NULL,
                    modified_at INTEGER NOT NULL,
                    started_at INTEGER,
                    ended_at INTEGER,
                    points BLOB NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_tracks_folder ON tracks(folder_id);
                -- Each subfolder a complete scan walked, with its
                -- modification time in nanoseconds, or -1 when it has to be
                -- listed again. A launch scan skips a subfolder whose time
                -- is unchanged and walks the subfolders listed under it.
                CREATE TABLE IF NOT EXISTS dir_stamps (
                    folder_id INTEGER NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
                    path TEXT NOT NULL,
                    modified_ns INTEGER NOT NULL,
                    PRIMARY KEY (folder_id, path)
                );
                DROP TABLE IF EXISTS faces;
                DROP TABLE IF EXISTS people;
                ",
            )
            .map_err(|err| err.to_string())?;
        for (column, decl) in [
            ("gps_lat", "REAL"),
            ("gps_lon", "REAL"),
            ("pin_lat", "REAL"),
            ("pin_lon", "REAL"),
            ("indexed_version", "INTEGER NOT NULL DEFAULT 0"),
            ("rotation", "INTEGER NOT NULL DEFAULT 0"),
            ("duration", "REAL NOT NULL DEFAULT 0"),
            ("added_at", "INTEGER NOT NULL DEFAULT 0"),
            // Set when the user changed the date taken; scans keep it then.
            ("date_set", "INTEGER NOT NULL DEFAULT 0"),
            ("lens", "TEXT NOT NULL DEFAULT ''"),
            ("focal_mm", "REAL NOT NULL DEFAULT 0"),
        ] {
            self.ensure_column("photos", column, decl)?;
        }
        // The date taken read from the file, kept when the user changes it.
        if !self
            .columns("photos")
            .iter()
            .any(|name| name == "file_taken_at")
        {
            self.conn
                .execute_batch(
                    "ALTER TABLE photos ADD COLUMN file_taken_at INTEGER NOT NULL DEFAULT 0;
                     UPDATE photos SET file_taken_at = taken_at;",
                )
                .map_err(|err| err.to_string())?;
        }
        self.ensure_column("folders", "scan_pending", "INTEGER NOT NULL DEFAULT 1")?;
        self.conn
            .execute_batch(
                "\
                CREATE INDEX IF NOT EXISTS idx_photos_bytes ON photos(bytes);
                CREATE INDEX IF NOT EXISTS idx_photos_starred ON photos(starred);
                CREATE INDEX IF NOT EXISTS idx_photos_name ON photos(filename COLLATE NOCASE);
                CREATE INDEX IF NOT EXISTS idx_album_photos_photo ON album_photos(photo_id);
                -- Matches the default newest-first order, so the library
                -- needs no extra sort; it also serves lookups by date.
                CREATE INDEX IF NOT EXISTS idx_photos_taken_name ON photos(taken_at DESC, filename COLLATE NOCASE);
                DROP INDEX IF EXISTS idx_photos_taken;
                -- The highest photo id ever used. New photos are numbered
                -- above it, so an id never comes back after its photo
                -- leaves, and nothing cached under it is shown for another.
                CREATE TABLE IF NOT EXISTS id_floor (name TEXT PRIMARY KEY, value INTEGER NOT NULL);
                INSERT OR IGNORE INTO id_floor(name, value) SELECT 'photos', coalesce(max(id), 0) FROM photos;
                CREATE TRIGGER IF NOT EXISTS photos_id_floor AFTER DELETE ON photos BEGIN
                    UPDATE id_floor SET value = max(value, OLD.id) WHERE name = 'photos';
                END;
                ",
            )
            .map_err(|err| err.to_string())?;
        // Trips, their Days and members, and Stories (src/db/trips.rs).
        trips::upgrade(self)?;
        // WordPress sites to publish to (src/db/sites.rs).
        sites::upgrade(self)?;
        self.purge_archive(unix_now() - ARCHIVE_DAYS * 86_400);
        // Older builds stored placeholder dates such as year 1. Those files
        // are probed again on the next scan, which reads the real date.
        self.conn
            .execute(
                "UPDATE photos SET indexed_version=0 WHERE file_taken_at < ?1",
                [EARLIEST_PHOTO],
            )
            .map_err(|err| err.to_string())?;
        // Names stored before cameras were tidied, such as "NIKON CORPORATION
        // NIKON D850", become the name new scans give ("Nikon D850").
        for old in self.map_rows(
            "SELECT DISTINCT camera FROM photos WHERE camera <> ''",
            [],
            |row| row.get::<_, String>(0),
        ) {
            let tidy = crate::image_io::tidy_camera(&old);
            if tidy != old {
                self.conn
                    .execute("UPDATE photos SET camera=?1 WHERE camera=?2", [&tidy, &old])
                    .map_err(|err| err.to_string())?;
            }
        }
        // Zoom names stored with the focal length, as "XCD 35-100E@38".
        for old in self.map_rows(
            "SELECT DISTINCT lens FROM photos WHERE lens LIKE '%@%'",
            [],
            |row| row.get::<_, String>(0),
        ) {
            let name = crate::image_io::lens_name(&old);
            if name != old {
                self.conn
                    .execute("UPDATE photos SET lens=?1 WHERE lens=?2", [&name, &old])
                    .map_err(|err| err.to_string())?;
            }
        }
        // Version 2 missed the EXIF of HEIF files that attach it to an item
        // other than the primary picture; only those are read again.
        self.conn
            .execute(
                "UPDATE photos SET indexed_version = CASE WHEN camera = ''
                     AND (lower(filename) LIKE '%.heic' OR lower(filename) LIKE '%.heif' OR lower(filename) LIKE '%.hif')
                     THEN 0 ELSE ?1 END
                 WHERE indexed_version = 2",
                [INDEX_VERSION],
            )
            .map_err(|err| err.to_string())?;
        Ok(())
    }

    fn columns(&self, table: &str) -> Vec<String> {
        let pragma = format!("PRAGMA table_info({table})");
        self.map_rows(&pragma, [], |row| row.get::<_, String>(1))
    }

    fn ensure_column(&self, table: &str, column: &str, decl: &str) -> Result<(), String> {
        if self.columns(table).iter().any(|name| name == column) {
            return Ok(());
        }
        self.conn
            .execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))
            .map_err(|err| err.to_string())
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        self.conn
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |row| {
                row.get(0)
            })
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) {
        let _ = self.conn.execute(
            "INSERT INTO settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        );
    }

    /// Edit steps of a photo as JSON, and how many of them are applied.
    pub fn edit_history(&self, photo_id: i64) -> Option<(String, usize)> {
        self.conn
            .query_row(
                "SELECT steps, applied FROM edits WHERE photo_id=?1",
                [photo_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, i64>(1)?.max(0) as usize,
                    ))
                },
            )
            .optional()
            .ok()
            .flatten()
    }

    /// Every photo that has edit steps, with the steps and applied count.
    pub fn edit_histories(&self) -> Vec<(i64, String, usize)> {
        self.map_rows("SELECT photo_id, steps, applied FROM edits", [], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get::<_, i64>(2)?.max(0) as usize,
            ))
        })
    }

    /// Stores the edit steps of a photo; no steps removes its row.
    pub fn save_edit_history(&self, photo_id: i64, steps: &str, count: usize, applied: usize) {
        if count == 0 {
            let _ = self
                .conn
                .execute("DELETE FROM edits WHERE photo_id=?1", [photo_id]);
            return;
        }
        let _ = self.conn.execute(
            "INSERT INTO edits(photo_id, steps, applied, updated_at) VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(photo_id) DO UPDATE SET steps=excluded.steps, applied=excluded.applied,
             updated_at=excluded.updated_at",
            params![photo_id, steps, applied as i64, unix_now()],
        );
    }

    pub fn folders(&self) -> Vec<Folder> {
        let sql = "\
            SELECT f.id, f.path, COUNT(p.id)
            FROM folders f
            LEFT JOIN photos p ON p.folder_id = f.id
            GROUP BY f.id
            ORDER BY f.path COLLATE NOCASE";
        self.map_rows(sql, [], |row| {
            Ok(Folder {
                id: row.get(0)?,
                path: row.get(1)?,
                count: row.get(2)?,
            })
        })
    }

    /// Number of photos directly inside each directory that holds any, by
    /// directory. Counted here rather than with GROUP BY, which sorts every
    /// path and takes three times as long.
    pub fn photo_dirs(&self) -> Vec<(String, i64)> {
        let mut counts: HashMap<String, i64> = HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT path FROM photos") {
            if let Ok(mut rows) = stmt.query([]) {
                while let Ok(Some(row)) = rows.next() {
                    let Some(path) = row.get_ref(0).ok().and_then(|value| value.as_str().ok())
                    else {
                        continue;
                    };
                    let dir = path.rfind(['\\', '/']).map_or("", |at| &path[..at]);
                    match counts.get_mut(dir) {
                        Some(count) => *count += 1,
                        None => {
                            counts.insert(dir.to_string(), 1);
                        }
                    }
                }
            }
        }
        let mut dirs: Vec<(String, i64)> = counts.into_iter().collect();
        dirs.sort_unstable();
        dirs
    }

    pub fn add_folder(&self, path: &Path) -> Result<i64, String> {
        let path = path
            .canonicalize()
            .map_err(|err| crate::i18n::trf("Can't open folder: {}", &[&err]))?;
        if !path.is_dir() {
            return Err(crate::i18n::tr("That path is not a folder").into());
        }
        let text = path_text(&path);
        if let Some(id) = self.folder_id(&text) {
            return Ok(id);
        }
        self.conn
            .execute(
                "INSERT INTO folders(path, added_at, scan_pending) VALUES(?1, ?2, 1)",
                params![text, unix_now()],
            )
            .map_err(|err| err.to_string())?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Drops an added folder and its photos from the library; the files
    /// stay. Their stars, captions, albums, and edits are archived, so they
    /// come back if the folder is added again or turns up somewhere else.
    pub fn remove_folder(&self, id: i64) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|err| err.to_string())?;
        let archive = format!("{ARCHIVE_SQL}p.folder_id = ?1 AND {HAS_USER_DATA}");
        tx.execute(&archive, params![id, unix_now()])
            .map_err(|err| err.to_string())?;
        tx.execute("DELETE FROM folders WHERE id=?1", [id])
            .map_err(|err| err.to_string())?;
        tx.commit().map_err(|err| err.to_string())
    }

    /// The folders pinned above the others in the side bar, by path.
    pub fn pinned_dirs(&self) -> Vec<String> {
        self.setting(PINNED_DIRS)
            .and_then(|list| serde_json::from_str(&list).ok())
            .unwrap_or_default()
    }

    /// Gives an added folder that was renamed or moved its new path, and its
    /// photos, tracks, subfolder lists and pins theirs, keeping every row.
    pub fn move_folder(&self, id: i64, to: &Path) -> Result<(), String> {
        let from = self
            .folder_path(id)
            .ok_or_else(|| "no such folder".to_string())?;
        let to = path_text(to);
        let (start, end) = under_dir(&from);
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|err| err.to_string())?;
        tx.execute("UPDATE folders SET path=?2 WHERE id=?1", params![id, to])
            .map_err(|err| err.to_string())?;
        for table in ["photos", "tracks", "excluded", "unreadable"] {
            tx.execute(
                &format!(
                    "UPDATE {table} SET path = ?2 || substr(path, ?3)
                     WHERE folder_id=?1 AND (path = ?4 OR (path >= ?5 AND path < ?6))"
                ),
                params![id, to, from.chars().count() as i64 + 1, from, start, end],
            )
            .map_err(|err| err.to_string())?;
        }
        tx.execute(
            "UPDATE media_refs SET path = p.path FROM photos p WHERE media_refs.photo_id = p.id AND p.folder_id = ?1",
            [id],
        )
        .map_err(|err| err.to_string())?;
        let pins: Vec<String> = self
            .pinned_dirs()
            .into_iter()
            .map(|pin| match Path::new(&pin).strip_prefix(&from) {
                Ok(rest) if rest.as_os_str().is_empty() => to.clone(),
                Ok(rest) => path_text(&Path::new(&to).join(rest)),
                Err(_) => pin,
            })
            .collect();
        tx.execute(
            "INSERT INTO settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![
                PINNED_DIRS,
                serde_json::to_string(&pins).map_err(|err| err.to_string())?
            ],
        )
        .map_err(|err| err.to_string())?;
        tx.commit().map_err(|err| err.to_string())
    }

    /// Up to `limit` photos of an added folder, as (path, size).
    pub fn folder_sample(&self, id: i64, limit: usize) -> Vec<(String, u64)> {
        self.map_rows(
            "SELECT path, bytes FROM photos WHERE folder_id=?1 LIMIT ?2",
            params![id, limit as i64],
            |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)),
        )
    }

    /// Stops scanning `dir`, a folder below one of the added folders, and
    /// drops its photos from the library. Their stars, captions, and edits
    /// are archived, so they come back if the folder is included again.
    /// Returns the added folder it belongs to and the path as stored.
    pub fn exclude_dir(&self, dir: &Path) -> Result<(i64, String), String> {
        let dir = path_text(&dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf()));
        let dir = dir.trim_end_matches(std::path::MAIN_SEPARATOR).to_string();
        let folder_id = self
            .folders()
            .into_iter()
            .filter(|folder| {
                Path::new(&dir).starts_with(&folder.path)
                    && Path::new(&dir) != Path::new(&folder.path)
            })
            .max_by_key(|folder| folder.path.len())
            .map(|folder| folder.id)
            .ok_or_else(|| {
                crate::i18n::tr("Pick a folder inside one of your photo folders").to_string()
            })?;
        let (start, end) = under_dir(&dir);
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|err| err.to_string())?;
        tx.execute(
            "INSERT OR REPLACE INTO excluded(path, folder_id) VALUES(?1, ?2)",
            params![dir, folder_id],
        )
        .map_err(|err| err.to_string())?;
        let archive = format!(
            "{ARCHIVE_SQL}p.path >= ?1 AND p.path < ?3 AND p.folder_id = ?4 AND {HAS_USER_DATA}"
        );
        tx.execute(&archive, params![start, unix_now(), end, folder_id])
            .map_err(|err| err.to_string())?;
        tx.execute(
            "DELETE FROM photos WHERE path >= ?1 AND path < ?2 AND folder_id = ?3",
            params![start, end, folder_id],
        )
        .map_err(|err| err.to_string())?;
        tx.execute(
            "DELETE FROM unreadable WHERE folder_id = ?4 AND (path = ?1 OR (path >= ?2 AND path < ?3))",
            params![dir, start, end, folder_id],
        )
        .map_err(|err| err.to_string())?;
        tx.execute(
            "DELETE FROM tracks WHERE path >= ?1 AND path < ?2 AND folder_id = ?3",
            params![start, end, folder_id],
        )
        .map_err(|err| err.to_string())?;
        tx.commit().map_err(|err| err.to_string())?;
        Ok((folder_id, dir))
    }

    /// Scans `dir` again. Returns the added folder it belongs to, which
    /// needs a scan to bring its photos back.
    pub fn include_dir(&self, dir: &str) -> Option<i64> {
        let folder_id = self
            .conn
            .query_row(
                "SELECT folder_id FROM excluded WHERE path=?1",
                [dir],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten()?;
        let _ = self
            .conn
            .execute("DELETE FROM excluded WHERE path=?1", [dir]);
        Some(folder_id)
    }

    /// Excluded folders as (path, folder id), by path.
    pub fn excluded_dirs(&self) -> Vec<(String, i64)> {
        self.map_rows(
            "SELECT path, folder_id FROM excluded ORDER BY path COLLATE NOCASE",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    }

    fn folder_id(&self, path: &str) -> Option<i64> {
        self.conn
            .query_row("SELECT id FROM folders WHERE path=?1", [path], |row| {
                row.get(0)
            })
            .optional()
            .ok()
            .flatten()
    }

    pub fn folder_path(&self, id: i64) -> Option<String> {
        self.conn
            .query_row("SELECT path FROM folders WHERE id=?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .ok()
            .flatten()
    }

    /// Marks a folder as needing a scan. The flag clears only when a scan
    /// reaches the end of the folder, so a scan cut short by quitting is
    /// picked up again on the next launch.
    pub fn set_scan_pending(&self, folder_id: i64, pending: bool) {
        let _ = self.conn.execute(
            "UPDATE folders SET scan_pending=?1 WHERE id=?2",
            params![pending as i64, folder_id],
        );
    }

    pub fn pending_folders(&self) -> Vec<i64> {
        self.map_rows(
            "SELECT id FROM folders WHERE scan_pending != 0 ORDER BY id",
            [],
            |row| row.get(0),
        )
    }

    /// Every cataloged file under `folder_path`, keyed by path. Files owned by
    /// an overlapping folder are included so they are recognized as known.
    pub fn folder_snapshot(&self, folder_id: i64, folder_path: &str) -> HashMap<String, Known> {
        let (start, end) = under_dir(folder_path);
        let rows = self.map_rows(
            "SELECT path, id, modified_at, bytes, indexed_version FROM photos
             WHERE folder_id=?1 OR (path >= ?2 AND path < ?3)",
            params![folder_id, start, end],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    Known {
                        id: row.get(1)?,
                        modified_at: row.get(2)?,
                        bytes: row.get::<_, i64>(3)? as u64,
                        version: row.get(4)?,
                    },
                ))
            },
        );
        rows.into_iter().collect()
    }

    /// The subfolders the last complete scan of `folder_id` walked, with
    /// their modification times in nanoseconds (-1 for one to list again).
    pub fn dir_stamps(&self, folder_id: i64) -> HashMap<String, i64> {
        self.map_rows(
            "SELECT path, modified_ns FROM dir_stamps WHERE folder_id=?1",
            [folder_id],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )
        .into_iter()
        .collect()
    }

    /// Replaces the subfolders stored for `folder_id` with those a complete
    /// scan just walked.
    pub fn store_dir_stamps(&self, folder_id: i64, stamps: &[(String, i64)]) {
        let write = || -> rusqlite::Result<()> {
            let tx = self.conn.unchecked_transaction()?;
            tx.execute("DELETE FROM dir_stamps WHERE folder_id=?1", [folder_id])?;
            {
                let mut insert = tx.prepare(
                    "INSERT OR REPLACE INTO dir_stamps(path, folder_id, modified_ns) VALUES(?1, ?2, ?3)",
                )?;
                for (path, stamp) in stamps {
                    insert.execute(params![path, folder_id, stamp])?;
                }
            }
            tx.commit()
        };
        if let Err(err) = write() {
            eprintln!("picasso index: {err}");
        }
    }

    /// What the scans could not read, with the id of the folder each was in.
    pub fn unreadable(&self) -> Vec<(i64, Unreadable)> {
        self.map_rows(
            "SELECT folder_id, path, reason, is_folder, bytes, modified_at FROM unreadable ORDER BY path",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    Unreadable {
                        path: row.get(1)?,
                        reason: row.get(2)?,
                        folder: row.get::<_, i64>(3)? != 0,
                        bytes: row.get::<_, i64>(4)? as u64,
                        modified_at: row.get(5)?,
                    },
                ))
            },
        )
    }

    /// Files of a folder that failed lately with this build's decoders, by
    /// path. A scan skips them while their size and date stay the same.
    pub fn unreadable_snapshot(&self, folder_id: i64) -> HashMap<String, Unreadable> {
        let since = unix_now() - UNREADABLE_RETRY_DAYS * 86_400;
        let rows = self.map_rows(
            "SELECT path, reason, bytes, modified_at FROM unreadable
             WHERE folder_id=?1 AND is_folder=0 AND checked_at >= ?2 AND indexed_version=?3",
            params![folder_id, since, DECODER_VERSION],
            |row| {
                Ok(Unreadable {
                    path: row.get(0)?,
                    reason: row.get(1)?,
                    folder: false,
                    bytes: row.get::<_, i64>(2)? as u64,
                    modified_at: row.get(3)?,
                })
            },
        );
        rows.into_iter()
            .map(|item| (item.path.clone(), item))
            .collect()
    }

    /// Stores what a scan of `folder_id` could not read. A complete scan
    /// replaces the folder's list; a partial one only adds to it. Entries
    /// that came from [`Self::unreadable_snapshot`] keep their check time.
    pub fn store_unreadable(
        &self,
        folder_id: i64,
        items: &[Unreadable],
        complete: bool,
        remembered: &HashSet<String>,
    ) {
        let checked = self.checked_times(folder_id);
        let write = || -> rusqlite::Result<()> {
            let tx = self.conn.unchecked_transaction()?;
            if complete {
                tx.execute("DELETE FROM unreadable WHERE folder_id=?1", [folder_id])?;
            }
            {
                let mut insert = tx.prepare(
                    "INSERT INTO unreadable(path, folder_id, reason, is_folder, bytes, modified_at, checked_at, indexed_version)
                     VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(path) DO UPDATE SET folder_id=excluded.folder_id, reason=excluded.reason,
                        is_folder=excluded.is_folder, bytes=excluded.bytes, modified_at=excluded.modified_at,
                        checked_at=excluded.checked_at, indexed_version=excluded.indexed_version",
                )?;
                let now = unix_now();
                for item in items {
                    let at = if remembered.contains(&item.path) {
                        checked.get(&item.path).copied().unwrap_or(now)
                    } else {
                        now
                    };
                    insert.execute(params![
                        item.path,
                        folder_id,
                        item.reason,
                        item.folder,
                        item.bytes as i64,
                        item.modified_at,
                        at,
                        DECODER_VERSION
                    ])?;
                }
            }
            tx.commit()
        };
        if let Err(err) = write() {
            eprintln!("picasso unreadable: {err}");
        }
    }

    fn checked_times(&self, folder_id: i64) -> HashMap<String, i64> {
        self.map_rows(
            "SELECT path, checked_at FROM unreadable WHERE folder_id=?1",
            [folder_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .into_iter()
        .collect()
    }

    /// Drops files from the unreadable list, after they went to the trash.
    pub fn forget_unreadable(&self, paths: &[String]) {
        for path in paths {
            let _ = self
                .conn
                .execute("DELETE FROM unreadable WHERE path=?1", [path]);
        }
    }

    /// The id and path of every photo of exactly `bytes` bytes.
    pub fn photos_with_bytes(&self, bytes: u64) -> Vec<(i64, String)> {
        self.conn
            .prepare("SELECT id, path FROM photos WHERE bytes = ?1")
            .and_then(|mut stmt| {
                stmt.query_map([bytes as i64], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Photos sharing their byte count, pixel size, and the date in the file
    /// with another, in groups that may hold copies of the same file. Some
    /// cameras pad every file to a block size, so the byte count alone
    /// matches many shots.
    pub fn duplicate_candidates(&self) -> Vec<Vec<Photo>> {
        let sql = format!(
            "SELECT {PHOTO_COLS}, p.file_taken_at FROM photos p \
             JOIN (SELECT bytes, width, height, file_taken_at FROM photos WHERE bytes > 0 \
                   GROUP BY bytes, width, height, file_taken_at HAVING COUNT(*) > 1) d \
               ON p.bytes = d.bytes AND p.width = d.width AND p.height = d.height AND p.file_taken_at = d.file_taken_at \
             ORDER BY p.bytes, p.width, p.height, p.file_taken_at, p.path"
        );
        let photos: Vec<(Photo, i64)> = self
            .conn
            .prepare(&sql)
            .and_then(|mut stmt| {
                stmt.query_map([], |row| Ok((read_photo(row)?, row.get(18)?)))?
                    .collect()
            })
            .unwrap_or_default();
        let mut groups: Vec<(i64, Vec<Photo>)> = Vec::new();
        for (photo, file_taken_at) in photos {
            match groups.last_mut() {
                Some((taken, group))
                    if *taken == file_taken_at
                        && (group[0].bytes, group[0].width, group[0].height)
                            == (photo.bytes, photo.width, photo.height) =>
                {
                    group.push(photo)
                }
                _ => groups.push((file_taken_at, vec![photo])),
            }
        }
        groups.into_iter().map(|(_, group)| group).collect()
    }

    /// Moves the date taken of `ids` by `seconds`. Scans keep the new date.
    pub fn shift_taken(&self, ids: &[i64], seconds: i64) {
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return;
        };
        for id in ids {
            let _ = tx.execute(
                "UPDATE photos SET taken_at = taken_at + ?2, date_set = 1 WHERE id = ?1",
                params![id, seconds],
            );
        }
        let _ = tx.commit();
    }

    /// Gives `ids` the date taken in their files back.
    pub fn reset_taken(&self, ids: &[i64]) {
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return;
        };
        for id in ids {
            let _ = tx.execute(
                "UPDATE photos SET taken_at = file_taken_at, date_set = 0 WHERE id = ?1",
                [id],
            );
        }
        let _ = tx.commit();
    }

    /// Gives photos the new paths and file names of renamed files, keeping
    /// their rows, and with them everything else Picasso knows about them.
    /// Names can pass from one photo to another.
    pub fn rename_photos(&self, renames: &[(i64, String, String)]) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|err| err.to_string())?;
        for (id, ..) in renames {
            tx.execute(
                "UPDATE photos SET path = ?2 WHERE id = ?1",
                params![id, format!("\u{1}renaming {id}")],
            )
            .map_err(|err| err.to_string())?;
        }
        for (id, path, filename) in renames {
            tx.execute(
                "UPDATE photos SET path = ?2, filename = ?3 WHERE id = ?1",
                params![id, path, filename],
            )
            .map_err(|err| err.to_string())?;
        }
        tx.commit().map_err(|err| err.to_string())
    }

    /// The photo a moved or renamed file at `path` was known as: the one
    /// row with the same size and modification time, and the same file name
    /// or folder, whose file is gone and that is not in `claimed`. Moving or
    /// renaming a file or folder then keeps the photo's row, and with it its
    /// trips, stories, albums and edits.
    pub fn moved_photo(
        &self,
        path: &Path,
        bytes: u64,
        modified_at: i64,
        claimed: &HashSet<i64>,
    ) -> Option<i64> {
        let filename = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let rows: Vec<(i64, String, String)> = self.map_rows(
            "SELECT p.id, p.path, f.path FROM photos p JOIN folders f ON f.id = p.folder_id
             WHERE p.bytes=?1 AND p.modified_at=?2",
            params![bytes as i64, modified_at],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        );
        // A photo on an unplugged drive is not gone, only out of reach.
        let gone: Vec<i64> = rows
            .into_iter()
            .filter(|(id, old, root)| {
                let (old, root) = (Path::new(old), Path::new(root));
                let related = old.file_name() == Some(std::ffi::OsStr::new(&filename))
                    || old.parent() == path.parent();
                related
                    && !claimed.contains(id)
                    && !old.exists()
                    && (root.is_dir() || folder_gone(root))
            })
            .map(|(id, ..)| id)
            .collect();
        match gone[..] {
            [one] => Some(one),
            _ => None,
        }
    }

    /// Gives photos whose files moved their new paths, names and added
    /// folders, as (id, path, file name, folder id), keeping their rows.
    pub fn move_photos(&self, moves: &[(i64, String, String, i64)]) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|err| err.to_string())?;
        for (id, ..) in moves {
            tx.execute(
                "UPDATE photos SET path = ?2 WHERE id = ?1",
                params![id, format!("\u{1}moving {id}")],
            )
            .map_err(|err| err.to_string())?;
        }
        for (id, path, filename, folder_id) in moves {
            tx.execute(
                "UPDATE photos SET path = ?2, filename = ?3, folder_id = ?4 WHERE id = ?1",
                params![id, path, filename, folder_id],
            )
            .map_err(|err| err.to_string())?;
        }
        tx.commit().map_err(|err| err.to_string())
    }

    /// The photo whose file is at `path`.
    pub fn photo_id_at(&self, path: &str) -> Option<i64> {
        self.conn
            .query_row("SELECT id FROM photos WHERE path=?1", [path], |row| {
                row.get(0)
            })
            .optional()
            .ok()
            .flatten()
    }

    /// The photos of folder `folder_id` whose file is at `path`, its
    /// letters' case aside, as a file system that doesn't tell them apart
    /// sees it.
    #[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
    pub fn photo_ids_at_any_case(&self, folder_id: i64, path: &str) -> Vec<i64> {
        self.map_rows(
            "SELECT id FROM photos WHERE folder_id = ?1 AND path = ?2 COLLATE NOCASE",
            params![folder_id, path],
            |row| row.get(0),
        )
    }

    pub fn photo(&self, id: i64) -> Option<Photo> {
        let sql = format!("SELECT {PHOTO_COLS} FROM photos p WHERE p.id=?1");
        self.conn
            .query_row(&sql, [id], read_photo)
            .optional()
            .ok()
            .flatten()
    }

    /// Writes probed files in one transaction. Existing rows get fresh file
    /// metadata while stars, captions, albums, and pins stay untouched. A
    /// file under a folder excluded from scanning is left out, even when the
    /// folder was excluded while the scan that found it was running.
    pub fn write_batch(&self, records: &[ScanRecord]) -> Result<BatchResult, String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|err| err.to_string())?;
        let excluded: Vec<PathBuf> = {
            let mut stmt = tx
                .prepare_cached("SELECT path FROM excluded")
                .map_err(|err| err.to_string())?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|err| err.to_string())?;
            rows.filter_map(Result::ok).map(PathBuf::from).collect()
        };
        let mut result = BatchResult::default();
        {
            let mut update = tx
                .prepare_cached(
                    "UPDATE photos SET folder_id=?1, path=?16, filename=?2, width=?3, height=?4, bytes=?5,
                     taken_at=CASE WHEN date_set != 0 THEN taken_at ELSE ?6 END, file_taken_at=?6,
                     modified_at=?7, camera=?8, gps_lat=?9, gps_lon=?10,
                     indexed_version=?11, duration=?13, lens=?14, focal_mm=?15
                     WHERE id=?12",
                )
                .map_err(|err| err.to_string())?;
            let mut insert = tx
                .prepare_cached(
                    "INSERT INTO photos(
                        id, folder_id, path, filename, width, height, bytes, taken_at, modified_at,
                        camera, gps_lat, gps_lon, indexed_version, starred, caption, rotation, duration,
                        added_at, file_taken_at, lens, focal_mm, pin_lat, pin_lon
                     ) VALUES (
                        max(coalesce((SELECT max(id) FROM photos), 0),
                            coalesce((SELECT value FROM id_floor WHERE name = 'photos'), 0)) + 1,
                        ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?7,?18,?19,?20,?21)
                     ON CONFLICT(path) DO UPDATE SET
                        width=excluded.width, height=excluded.height, bytes=excluded.bytes,
                        taken_at=CASE WHEN date_set != 0 THEN taken_at ELSE excluded.taken_at END,
                        file_taken_at=excluded.file_taken_at, modified_at=excluded.modified_at,
                        camera=excluded.camera, gps_lat=excluded.gps_lat, gps_lon=excluded.gps_lon,
                        indexed_version=excluded.indexed_version, duration=excluded.duration,
                        lens=excluded.lens, focal_mm=excluded.focal_mm
                     RETURNING id",
                )
                .map_err(|err| err.to_string())?;
            let now = unix_now();
            for record in records {
                let photo = &record.photo;
                if under_any(Path::new(&photo.path), &excluded) {
                    result.ids.push(0);
                    continue;
                }
                let version = if record.complete { INDEX_VERSION } else { 0 };
                match record.existing {
                    Some(id) => {
                        update
                            .execute(params![
                                photo.folder_id,
                                photo.filename,
                                photo.width,
                                photo.height,
                                photo.bytes as i64,
                                photo.taken_at,
                                photo.modified_at,
                                photo.camera,
                                photo.gps_lat,
                                photo.gps_lon,
                                version,
                                id,
                                photo.duration,
                                photo.lens,
                                f64::from(photo.focal_mm),
                                photo.path,
                            ])
                            .map_err(|err| err.to_string())?;
                        result.updated += 1;
                        result.ids.push(id);
                    }
                    None => {
                        let id: i64 = insert
                            .query_row(
                                params![
                                    photo.folder_id,
                                    photo.path,
                                    photo.filename,
                                    photo.width,
                                    photo.height,
                                    photo.bytes as i64,
                                    photo.taken_at,
                                    photo.modified_at,
                                    photo.camera,
                                    photo.gps_lat,
                                    photo.gps_lon,
                                    version,
                                    record.star.unwrap_or(false) as i64,
                                    record.caption.clone().unwrap_or_default(),
                                    crate::types::turn(record.rotation.unwrap_or(0), 0),
                                    photo.duration,
                                    now,
                                    photo.lens,
                                    f64::from(photo.focal_mm),
                                    record.pin.map(|(lat, _)| lat),
                                    record.pin.map(|(_, lon)| lon),
                                ],
                                |row| row.get(0),
                            )
                            .map_err(|err| err.to_string())?;
                        result.inserted += 1;
                        result.ids.push(id);
                    }
                }
            }
        }
        tx.commit().map_err(|err| err.to_string())?;
        Ok(result)
    }

    /// Runs `sql` once per id in one transaction; `?1` is the id.
    fn for_each_id(&self, sql: &str, ids: &[i64], extra: &[&dyn rusqlite::ToSql]) {
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return;
        };
        if let Ok(mut stmt) = tx.prepare(sql) {
            for id in ids {
                let mut values: Vec<&dyn rusqlite::ToSql> = vec![id];
                values.extend_from_slice(extra);
                let _ = stmt.execute(values.as_slice());
            }
        }
        let _ = tx.commit();
    }

    pub fn set_pins(&self, ids: &[i64], lat: f64, lon: f64) {
        self.for_each_id(
            "UPDATE photos SET pin_lat=?2, pin_lon=?3 WHERE id=?1",
            ids,
            &[&lat, &lon],
        );
    }

    /// Pins each photo in `pins` to its own place and unpins `cleared`, all
    /// in one transaction.
    pub fn set_pin_each(&self, pins: &[(i64, f64, f64)], cleared: &[i64]) -> Result<(), String> {
        let tx = self
            .conn
            .unchecked_transaction()
            .map_err(|err| err.to_string())?;
        {
            let mut pin = tx
                .prepare("UPDATE photos SET pin_lat=?2, pin_lon=?3 WHERE id=?1")
                .map_err(|err| err.to_string())?;
            for (id, lat, lon) in pins {
                pin.execute(params![id, lat, lon])
                    .map_err(|err| err.to_string())?;
            }
            let mut unpin = tx
                .prepare("UPDATE photos SET pin_lat=NULL, pin_lon=NULL WHERE id=?1")
                .map_err(|err| err.to_string())?;
            for id in cleared {
                unpin.execute([id]).map_err(|err| err.to_string())?;
            }
        }
        tx.commit().map_err(|err| err.to_string())
    }

    pub fn clear_pins(&self, ids: &[i64]) {
        self.for_each_id(
            "UPDATE photos SET pin_lat=NULL, pin_lon=NULL WHERE id=?1",
            ids,
            &[],
        );
    }

    pub fn set_stars(&self, ids: &[i64], starred: bool) {
        self.for_each_id(
            "UPDATE photos SET starred=?2 WHERE id=?1",
            ids,
            &[&(starred as i64)],
        );
    }

    /// Deletes rows of `folder_id` whose file was not seen by a complete scan.
    /// Their stars, captions, albums and edits go to the archive first.
    pub fn remove_missing(&self, folder_id: i64, seen: &[String]) -> usize {
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return 0;
        };
        let _ = tx.execute(
            "CREATE TEMP TABLE IF NOT EXISTS seen_paths(path TEXT PRIMARY KEY)",
            [],
        );
        let _ = tx.execute("DELETE FROM seen_paths", []);
        if let Ok(mut stmt) = tx.prepare("INSERT OR IGNORE INTO seen_paths(path) VALUES(?1)") {
            for path in seen {
                let _ = stmt.execute([path]);
            }
        }
        let archive = format!(
            "{ARCHIVE_SQL}p.folder_id=?1 AND p.path NOT IN (SELECT path FROM seen_paths) AND {HAS_USER_DATA}"
        );
        if let Err(err) = tx.execute(&archive, params![folder_id, unix_now()]) {
            eprintln!("picasso archive: {err}");
            return 0;
        }
        let removed = tx
            .execute(
                "DELETE FROM photos WHERE folder_id=?1 AND path NOT IN (SELECT path FROM seen_paths)",
                [folder_id],
            )
            .unwrap_or(0);
        let _ = tx.execute("DELETE FROM seen_paths", []);
        let _ = tx.commit();
        removed
    }

    /// Size and modification time of every stored track under
    /// `folder_path`, by path, to skip unchanged files.
    pub fn track_snapshot(&self, folder_id: i64, folder_path: &str) -> HashMap<String, (u64, i64)> {
        let (start, end) = under_dir(folder_path);
        let rows = self.map_rows(
            "SELECT path, bytes, modified_at FROM tracks WHERE folder_id=?1 OR (path >= ?2 AND path < ?3)",
            params![folder_id, start, end],
            |row| Ok((row.get::<_, String>(0)?, (row.get::<_, i64>(1)? as u64, row.get::<_, i64>(2)?))),
        );
        rows.into_iter().collect()
    }

    pub fn store_track(
        &self,
        folder_id: i64,
        path: &str,
        bytes: u64,
        modified_at: i64,
        track: &Track,
    ) -> Result<(), String> {
        let span = track.time_span();
        self.conn
            .execute(
                "INSERT INTO tracks(folder_id, path, name, bytes, modified_at, started_at, ended_at, points)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(path) DO UPDATE SET folder_id=excluded.folder_id, name=excluded.name,
                    bytes=excluded.bytes, modified_at=excluded.modified_at, started_at=excluded.started_at,
                    ended_at=excluded.ended_at, points=excluded.points",
                params![
                    folder_id,
                    path,
                    track.name,
                    bytes as i64,
                    modified_at,
                    span.map(|(start, _)| start),
                    span.map(|(_, end)| end),
                    track.encode()
                ],
            )
            .map(|_| ())
            .map_err(|err| err.to_string())
    }

    /// Drops a stored track whose file can no longer be read. True if there was one.
    pub fn forget_track(&self, path: &str) -> bool {
        self.conn
            .execute("DELETE FROM tracks WHERE path=?1", [path])
            .unwrap_or(0)
            > 0
    }

    /// Deletes tracks of `folder_id` whose file a complete scan did not see.
    pub fn remove_missing_tracks(&self, folder_id: i64, seen: &[String]) -> usize {
        let seen: HashSet<&str> = seen.iter().map(String::as_str).collect();
        let stored: Vec<(i64, String)> = self.map_rows(
            "SELECT id, path FROM tracks WHERE folder_id=?1",
            [folder_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        );
        stored
            .into_iter()
            .filter(|(_, path)| !seen.contains(path.as_str()))
            .filter(|(id, _)| {
                self.conn
                    .execute("DELETE FROM tracks WHERE id=?1", [id])
                    .unwrap_or(0)
                    > 0
            })
            .count()
    }

    /// The paths of every stored track.
    pub fn track_paths(&self) -> Vec<String> {
        self.map_rows("SELECT path FROM tracks", [], |row| row.get(0))
    }

    /// The stored track `id` with its points.
    pub fn track(&self, id: i64) -> Option<Track> {
        self.conn
            .query_row(
                "SELECT name, points FROM tracks WHERE id = ?1",
                [id],
                |row| {
                    let points: Vec<u8> = row.get(1)?;
                    Ok(Track::decode(row.get(0)?, &points))
                },
            )
            .ok()
    }

    /// Every stored track as (id, folder id, path, track), oldest first.
    pub fn tracks(&self) -> Vec<(i64, i64, String, Track)> {
        self.map_rows(
            "SELECT id, folder_id, path, name, points FROM tracks ORDER BY started_at, path",
            [],
            |row| {
                let points: Vec<u8> = row.get(4)?;
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    Track::decode(row.get(3)?, &points),
                ))
            },
        )
    }

    pub fn photos(&self, nav: &Nav, search: &str, sort: Sort) -> Vec<Photo> {
        let search = search.trim();
        if !search.is_empty() {
            return self.search(search, sort, matches!(nav, Nav::Places | Nav::TravelMap));
        }
        let order = order_sql(sort);
        match nav {
            Nav::Trips => Vec::new(),
            Nav::Library | Nav::Statistics => {
                let sql = format!("SELECT {PHOTO_COLS} FROM photos p ORDER BY {order}");
                self.map_rows(&sql, [], read_photo)
            }
            Nav::Starred => {
                let sql =
                    format!("SELECT {PHOTO_COLS} FROM photos p WHERE p.starred=1 ORDER BY {order}");
                self.map_rows(&sql, [], read_photo)
            }
            Nav::Folder(id) => {
                let sql = format!(
                    "SELECT {PHOTO_COLS} FROM photos p WHERE p.folder_id=?1 ORDER BY {order}"
                );
                self.map_rows(&sql, [*id], read_photo)
            }
            Nav::Dir(dir) => {
                let (start, end) = under_dir(dir);
                let sql = format!("SELECT {PHOTO_COLS} FROM photos p WHERE p.path >= ?1 AND p.path < ?2 ORDER BY {order}");
                self.map_rows(&sql, params![start, end], read_photo)
            }
            Nav::Album(id) => {
                let sql = format!(
                    "SELECT {PHOTO_COLS} FROM photos p
                     JOIN album_photos ap ON ap.photo_id = p.id
                     WHERE ap.album_id=?1 ORDER BY {order}"
                );
                self.map_rows(&sql, [*id], read_photo)
            }
            Nav::Trip(id) => self.trip_photos(*id, &crate::trip::MemberQuery::default(), sort),
            Nav::Places | Nav::TravelMap => {
                let sql = format!(
                    "SELECT {PHOTO_COLS} FROM photos p
                     WHERE (p.pin_lat IS NOT NULL AND p.pin_lon IS NOT NULL)
                        OR (p.gps_lat IS NOT NULL AND p.gps_lon IS NOT NULL)
                     ORDER BY {order}"
                );
                self.map_rows(&sql, [], read_photo)
            }
        }
    }

    /// Photos with GPS from the camera taken from `first` to `last`, as
    /// [`Photo::taken_at`] counts time, oldest first.
    pub fn gps_photos_between(&self, first: i64, last: i64) -> Vec<Photo> {
        let sql = format!(
            "SELECT {PHOTO_COLS} FROM photos p
             WHERE p.taken_at BETWEEN ?1 AND ?2 AND p.gps_lat IS NOT NULL AND p.gps_lon IS NOT NULL
             ORDER BY p.taken_at"
        );
        self.map_rows(&sql, params![first, last], read_photo)
    }

    /// Id and path of every photo, newest first.
    pub fn photo_paths(&self) -> Vec<(i64, String)> {
        self.map_rows(
            "SELECT id, path FROM photos ORDER BY taken_at DESC",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    }

    /// Photos matching every word of `query`, only those with a place on
    /// the map when `located`. See [`search_terms`].
    fn search(&self, query: &str, sort: Sort, located: bool) -> Vec<Photo> {
        let mut values: Vec<rusqlite::types::Value> = Vec::new();
        let mut clauses: Vec<String> = search_terms(query)
            .into_iter()
            .map(|term| term_sql(term, &mut values))
            .collect();
        if clauses.is_empty() {
            return Vec::new();
        }
        if located {
            clauses.push(
                "((p.pin_lat IS NOT NULL AND p.pin_lon IS NOT NULL) OR (p.gps_lat IS NOT NULL AND p.gps_lon IS NOT NULL))".into(),
            );
        }
        let sql = format!(
            "SELECT {PHOTO_COLS}
             FROM photos p JOIN folders f ON f.id = p.folder_id
             WHERE {}
             ORDER BY {}",
            clauses.join(" AND "),
            order_sql(sort)
        );
        self.map_rows(&sql, rusqlite::params_from_iter(values), read_photo)
    }

    pub fn set_star(&self, id: i64, starred: bool) {
        let _ = self.conn.execute(
            "UPDATE photos SET starred=?1 WHERE id=?2",
            params![if starred { 1 } else { 0 }, id],
        );
    }

    pub fn set_caption(&self, id: i64, caption: &str) {
        let _ = self.conn.execute(
            "UPDATE photos SET caption=?1 WHERE id=?2",
            params![caption, id],
        );
    }

    /// Turns photos by `delta` degrees (a multiple of 90, positive is
    /// clockwise). Only the catalog changes; the image files stay untouched.
    pub fn rotate(&self, ids: &[i64], delta: i32) {
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return;
        };
        if let Ok(mut stmt) = tx.prepare(
            "UPDATE photos SET rotation = (((rotation + ?1) % 360 + 360) % 360 / 90) * 90 WHERE id=?2",
        ) {
            for id in ids {
                let _ = stmt.execute(params![delta, id]);
            }
        }
        let _ = tx.commit();
    }

    /// Deletes photo rows, keeping their user data in the archive.
    pub fn delete_photos(&self, ids: &[i64]) {
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return;
        };
        let archive = format!("{ARCHIVE_SQL}p.id=?1 AND {HAS_USER_DATA}");
        let now = unix_now();
        if let (Ok(mut archive), Ok(mut delete)) = (
            tx.prepare(&archive),
            tx.prepare("DELETE FROM photos WHERE id=?1"),
        ) {
            for id in ids {
                if archive.execute(params![id, now]).is_ok() {
                    let _ = delete.execute([id]);
                }
            }
        }
        let _ = tx.commit();
    }

    /// Gives the stars, captions, albums and edits of removed photos back to
    /// the photos that took their place: a photo at the same path, or else
    /// the one new photo with the same size, modification time and date.
    /// Returns the ids of the photos that got data back.
    pub fn adopt_archived(&self) -> Vec<i64> {
        let entries: Vec<(String, i64, i64, i64, String, i64)> = self.map_rows(
            "SELECT path, bytes, modified_at, taken_at, data, removed_at FROM photo_archive",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            },
        );
        if entries.is_empty() {
            return Vec::new();
        }
        let Ok(tx) = self.conn.unchecked_transaction() else {
            return Vec::new();
        };
        let mut adopted = Vec::new();
        {
            let by_path = tx.prepare("SELECT id FROM photos WHERE path=?1");
            let moved = tx.prepare(&format!(
                "SELECT p.id FROM photos p WHERE p.bytes=?1 AND p.modified_at=?2 AND p.file_taken_at=?3
                 AND p.added_at >= ?4 AND NOT {HAS_USER_DATA} LIMIT 2"
            ));
            let forget = tx.prepare("DELETE FROM photo_archive WHERE path=?1");
            let (Ok(mut by_path), Ok(mut moved), Ok(mut forget)) = (by_path, moved, forget) else {
                return Vec::new();
            };
            for (path, bytes, modified_at, taken_at, data, removed_at) in entries {
                let mut id: Option<i64> = by_path
                    .query_row([&path], |row| row.get(0))
                    .optional()
                    .ok()
                    .flatten();
                if id.is_none() {
                    let found: Vec<i64> = moved
                        .query_map(
                            params![bytes, modified_at, taken_at, removed_at - 86_400],
                            |row| row.get(0),
                        )
                        .map(|rows| rows.filter_map(Result::ok).collect())
                        .unwrap_or_default();
                    if let [one] = found[..] {
                        id = Some(one);
                    }
                }
                let Some(id) = id else {
                    continue;
                };
                restore_user_data(&tx, id, &data);
                let _ = forget.execute([&path]);
                adopted.push(id);
            }
        }
        if tx.commit().is_err() {
            return Vec::new();
        }
        adopted
    }

    /// Drops archive entries of photos removed before `cutoff`.
    pub fn purge_archive(&self, cutoff: i64) -> usize {
        self.conn
            .execute("DELETE FROM photo_archive WHERE removed_at < ?1", [cutoff])
            .unwrap_or(0)
    }

    pub fn albums(&self) -> Vec<Album> {
        self.map_rows(
            "SELECT a.id, a.name, COUNT(ap.photo_id)
             FROM albums a
             LEFT JOIN album_photos ap ON ap.album_id = a.id
             GROUP BY a.id
             ORDER BY a.name COLLATE NOCASE",
            [],
            |row| {
                Ok(Album {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    count: row.get(2)?,
                })
            },
        )
    }

    pub fn create_album(&self, name: &str) -> Result<i64, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(crate::i18n::tr("Album name is empty").into());
        }
        self.conn
            .execute(
                "INSERT INTO albums(name, created_at) VALUES(?1, ?2)",
                params![name, unix_now()],
            )
            .map_err(|err| err.to_string())?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn delete_album(&self, id: i64) {
        let _ = self.conn.execute("DELETE FROM albums WHERE id=?1", [id]);
    }

    pub fn add_to_album(&self, album_id: i64, photo_ids: &[i64]) {
        self.for_each_id(
            "INSERT OR IGNORE INTO album_photos(album_id, photo_id) VALUES(?2, ?1)",
            photo_ids,
            &[&album_id],
        );
    }

    pub fn remove_from_album(&self, album_id: i64, photo_ids: &[i64]) {
        self.for_each_id(
            "DELETE FROM album_photos WHERE album_id=?2 AND photo_id=?1",
            photo_ids,
            &[&album_id],
        );
    }

    fn map_rows<T, P, F>(&self, sql: &str, params: P, mut map: F) -> Vec<T>
    where
        P: rusqlite::Params,
        F: FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    {
        let mut stmt = match self.conn.prepare(sql) {
            Ok(stmt) => stmt,
            Err(err) => {
                eprintln!("picasso sql: {err}\n{sql}");
                return Vec::new();
            }
        };
        let collected = match stmt.query_map(params, |row| map(row)) {
            Ok(rows) => rows.filter_map(|row| row.ok()).collect(),
            Err(err) => {
                eprintln!("picasso sql: {err}\n{sql}");
                Vec::new()
            }
        };
        collected
    }
}

/// Puts archived user data on photo `id`. Anything the photo already has,
/// such as a star read from `.picasa.ini`, is kept.
fn restore_user_data(conn: &Connection, id: i64, data: &str) {
    let Ok(data) = serde_json::from_str::<serde_json::Value>(data) else {
        return;
    };
    let _ = conn.execute(
        "UPDATE photos SET
            starred = MAX(starred, ?2),
            caption = CASE WHEN caption = '' THEN ?3 ELSE caption END,
            rotation = CASE WHEN rotation = 0 THEN ?4 ELSE rotation END,
            pin_lat = CASE WHEN pin_lat IS NULL THEN ?5 ELSE pin_lat END,
            pin_lon = CASE WHEN pin_lat IS NULL THEN ?6 ELSE pin_lon END
         WHERE id=?1",
        params![
            id,
            data["starred"].as_i64().unwrap_or(0),
            data["caption"].as_str().unwrap_or(""),
            data["rotation"].as_i64().unwrap_or(0),
            data["pin_lat"].as_f64(),
            data["pin_lon"].as_f64(),
        ],
    );
    if let Some(taken_at) = data["taken_set"].as_i64() {
        let _ = conn.execute(
            "UPDATE photos SET taken_at=?2, date_set=1 WHERE id=?1 AND date_set=0",
            params![id, taken_at],
        );
    }
    for album in data["albums"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|album| album.as_i64())
    {
        let _ = conn.execute(
            "INSERT OR IGNORE INTO album_photos(album_id, photo_id)
             SELECT id, ?2 FROM albums WHERE id=?1",
            params![album, id],
        );
    }
    if let Some(steps) = data["steps"].as_str() {
        let _ = conn.execute(
            "INSERT OR IGNORE INTO edits(photo_id, steps, applied, updated_at) VALUES(?1, ?2, ?3, ?4)",
            params![id, steps, data["applied"].as_i64().unwrap_or(0), unix_now()],
        );
    }
}

fn read_photo(row: &rusqlite::Row<'_>) -> rusqlite::Result<Photo> {
    Ok(Photo {
        id: row.get(0)?,
        folder_id: row.get(1)?,
        path: row.get(2)?,
        filename: row.get(3)?,
        width: row.get::<_, i64>(4)? as u32,
        height: row.get::<_, i64>(5)? as u32,
        bytes: row.get::<_, i64>(6)? as u64,
        taken_at: row.get(7)?,
        modified_at: row.get(8)?,
        starred: row.get::<_, i64>(9)? != 0,
        caption: row.get(10)?,
        camera: row.get(11)?,
        gps_lat: row.get(12)?,
        gps_lon: row.get(13)?,
        pin_lat: row.get(14)?,
        pin_lon: row.get(15)?,
        rotation: row.get::<_, i64>(16)? as i32,
        duration: row.get(17)?,
        lens: row.get(18)?,
        focal_mm: row.get::<_, f64>(19)? as f32,
    })
}

fn order_sql(sort: Sort) -> &'static str {
    match sort {
        Sort::DateNewest => "p.taken_at DESC, p.filename COLLATE NOCASE ASC",
        Sort::DateOldest => "p.taken_at ASC, p.filename COLLATE NOCASE ASC",
        Sort::Name => "p.filename COLLATE NOCASE ASC",
        Sort::SizeLargest => "p.bytes DESC, p.filename COLLATE NOCASE ASC",
        Sort::SizeSmallest => "p.bytes ASC, p.filename COLLATE NOCASE ASC",
        Sort::ModifiedNewest => "p.modified_at DESC, p.filename COLLATE NOCASE ASC",
        Sort::ModifiedOldest => "p.modified_at ASC, p.filename COLLATE NOCASE ASC",
        // The text after the last dot, as `types::file_extension` finds it:
        // trimming every other character off the end leaves the name up to
        // the dot, which is then taken off the front. A name with no dot
        // after its first character has no extension and comes first.
        Sort::Type => {
            "CASE WHEN instr(substr(p.filename, 2), '.') = 0 THEN '' \
             ELSE lower(substr(p.filename, length(rtrim(p.filename, replace(p.filename, '.', ''))) + 1)) END, \
             p.filename COLLATE NOCASE ASC"
        }
    }
}

#[derive(Debug, PartialEq)]
enum Term {
    /// Photos taken from the first time up to, not including, the second.
    Dates(i64, i64),
    Text(String),
    /// Files with one of these extensions, or with none of them when `false`.
    Types(Vec<&'static str>, bool),
    /// Photos with a place on the map, or without one when `false`.
    Located(bool),
    Edited(bool),
    Starred(bool),
    /// Photos in any Trip, or in none when `false`.
    InTrip(bool),
    /// Photos in a Trip whose title or destination has the text.
    Trip(String),
    /// Photos in a Trip Day whose title has the text.
    Day(String),
    /// Photos at a Trip Place whose name or local name has the text.
    Place(String),
    /// Photos used by a Story whose title has the text.
    Story(String),
    /// Photos whose time in a Trip needs review.
    Review,
    Camera(String),
    Lens(String),
    /// Focal lengths from the first to the second, in millimeters.
    Focal(f32, f32),
    /// Pixel sizes from the first to the second, in megapixels.
    Pixels(f32, f32),
    /// File sizes from the first to the second, in bytes.
    Bytes(u64, u64),
    /// The photos the term doesn't match.
    Not(Box<Term>),
}

/// The words of a search. A year, month, or day such as `2019`, `2019-05`,
/// or `2019/5/17` stands for the photos taken then, in local time.
/// `type:`, `gps:`, `is:` (`is:notrip` for photos in no Trip), `trip:`,
/// `day:`, `place:`, `story:`, `camera:`, `lens:`, `focal:`, `mp:`, `date:`
/// (such as `date:last-week`), and `size:` narrow by
/// what they name (see [`search_word`]); any other word is looked for in the
/// file and subfolder names, the caption, the camera, the lens, and the names
/// of the photo's albums. A word starting with `-`, such as `-beach` or
/// `-type:video`, leaves out the photos it would find.
fn search_terms(query: &str) -> Vec<Term> {
    query
        .split_whitespace()
        .map(
            |word| match word.strip_prefix('-').filter(|rest| !rest.is_empty()) {
                Some(rest) => negated(search_term(rest)),
                None => search_term(word),
            },
        )
        .collect()
}

fn search_term(word: &str) -> Term {
    match date_range(word) {
        Some((start, end)) => Term::Dates(start, end),
        None => search_word(word).unwrap_or_else(|| Term::Text(word.to_string())),
    }
}

/// `term` the other way round. Terms that already have an opposite use it,
/// so `-is:edited` is `is:unedited` and [`edited_filter`] sees it.
fn negated(term: Term) -> Term {
    match term {
        Term::Types(extensions, matching) => Term::Types(extensions, !matching),
        Term::Located(located) => Term::Located(!located),
        Term::Edited(edited) => Term::Edited(!edited),
        Term::Starred(starred) => Term::Starred(!starred),
        Term::InTrip(in_trip) => Term::InTrip(!in_trip),
        term => Term::Not(Box::new(term)),
    }
}

/// The start of a condition on a photo's Trip memberships, `tm`, to which
/// a term adds its own test and the closing parenthesis.
const IN_TRIP: &str = "EXISTS (SELECT 1 FROM media_refs mr JOIN trip_media tm ON tm.media_id = mr.id WHERE mr.photo_id = p.id";

/// The SQL condition for `term`, adding its parameters to `values`.
fn term_sql(term: Term, values: &mut Vec<rusqlite::types::Value>) -> String {
    let at = values.len() + 1;
    match term {
        Term::Dates(start, end) => {
            values.extend([start.into(), end.into()]);
            format!("(p.taken_at >= ?{at} AND p.taken_at < ?{})", at + 1)
        }
        Term::Text(word) => {
            values.push(like_pattern(&word).into());
            format!(
                "(substr(p.path, length(f.path) + 1) LIKE ?{at} ESCAPE '\\'
                  OR p.caption LIKE ?{at} ESCAPE '\\'
                  OR p.camera LIKE ?{at} ESCAPE '\\'
                  OR p.lens LIKE ?{at} ESCAPE '\\'
                  OR EXISTS (SELECT 1 FROM album_photos ap JOIN albums a ON a.id = ap.album_id
                             WHERE ap.photo_id = p.id AND a.name LIKE ?{at} ESCAPE '\\'))"
            )
        }
        Term::Types(extensions, matching) => {
            let any: Vec<String> = (0..extensions.len())
                .map(|n| format!("p.filename LIKE ?{}", at + n))
                .collect();
            let any = any.join(" OR ");
            values.extend(extensions.iter().map(|ext| format!("%.{ext}").into()));
            if matching {
                format!("({any})")
            } else {
                format!("NOT ({any})")
            }
        }
        Term::Located(located) => {
            let place = "((p.pin_lat IS NOT NULL AND p.pin_lon IS NOT NULL) OR (p.gps_lat IS NOT NULL AND p.gps_lon IS NOT NULL))";
            if located {
                place.into()
            } else {
                format!("NOT {place}")
            }
        }
        // Steps can add up to no change, so these are only a first cut; the
        // window keeps the photos [`edited_filter`] asks for.
        Term::Edited(true) => {
            "EXISTS (SELECT 1 FROM edits e WHERE e.photo_id = p.id AND e.applied > 0)".into()
        }
        Term::Edited(false) => "1".into(),
        Term::Starred(starred) => format!("p.starred = {}", i32::from(starred)),
        Term::Trip(text) => {
            values.push(like_pattern(&text).into());
            format!("{IN_TRIP} AND EXISTS (SELECT 1 FROM trips t WHERE t.id = tm.trip_id AND (t.title LIKE ?{at} ESCAPE '\\' OR t.destination LIKE ?{at} ESCAPE '\\')))")
        }
        Term::Day(text) => {
            values.push(like_pattern(&text).into());
            format!("{IN_TRIP} AND EXISTS (SELECT 1 FROM trip_days d WHERE d.id = tm.day_id AND d.title LIKE ?{at} ESCAPE '\\'))")
        }
        Term::Place(text) => {
            values.push(like_pattern(&text).into());
            format!(
                "{IN_TRIP} AND EXISTS (SELECT 1 FROM trip_places pl WHERE pl.id = tm.place_id
                  AND (pl.name LIKE ?{at} ESCAPE '\\' OR pl.local_name LIKE ?{at} ESCAPE '\\')))"
            )
        }
        Term::Story(text) => {
            values.push(like_pattern(&text).into());
            format!(
                "EXISTS (SELECT 1 FROM media_refs mr JOIN story_media sm ON sm.media_id = mr.id
                  JOIN story_blocks sb ON sb.id = sm.block_id JOIN stories s ON s.id = sb.story_id
                  WHERE mr.photo_id = p.id AND s.title LIKE ?{at} ESCAPE '\\')"
            )
        }
        Term::Review => format!("{IN_TRIP} AND tm.review != 0)"),
        Term::InTrip(in_trip) => {
            if in_trip {
                format!("{IN_TRIP})")
            } else {
                format!("NOT {IN_TRIP})")
            }
        }
        Term::Camera(text) => {
            values.push(like_pattern(&text).into());
            format!("p.camera LIKE ?{at} ESCAPE '\\'")
        }
        Term::Lens(text) => {
            values.push(like_pattern(&text).into());
            format!("p.lens LIKE ?{at} ESCAPE '\\'")
        }
        Term::Focal(low, high) => {
            values.extend([f64::from(low).into(), f64::from(high).into()]);
            format!(
                "(p.focal_mm > 0 AND p.focal_mm >= ?{at} AND p.focal_mm <= ?{})",
                at + 1
            )
        }
        Term::Pixels(low, high) => {
            values.extend([
                (f64::from(low) * 1e6).into(),
                (f64::from(high) * 1e6).into(),
            ]);
            format!(
                "(p.width > 0 AND p.height > 0 AND p.width * p.height >= ?{at} AND p.width * p.height <= ?{})",
                at + 1
            )
        }
        Term::Bytes(low, high) => {
            let clamp = |bytes: u64| i64::try_from(bytes).unwrap_or(i64::MAX);
            values.extend([clamp(low).into(), clamp(high).into()]);
            format!("(p.bytes >= ?{at} AND p.bytes <= ?{})", at + 1)
        }
        // A column that is NULL would otherwise leave the photo out both ways.
        Term::Not(term) => format!("NOT IFNULL({}, 0)", term_sql(*term, values)),
    }
}

/// Whether `query` asks for edited photos (`is:edited`) or unedited ones
/// (`is:unedited`). The search only narrows them roughly, since whether an
/// edit changes anything is known from its settings, not from the library.
pub fn edited_filter(query: &str) -> Option<bool> {
    search_terms(query)
        .into_iter()
        .rev()
        .find_map(|term| match term {
            Term::Edited(edited) => Some(edited),
            _ => None,
        })
}

/// A word such as `type:video`, `type:raw`, `type:jpg`, `gps:no`,
/// `is:edited`, `is:starred`, `camera:sony`, `lens:50mm`, `focal:35`,
/// `focal:24-70`, or `mp:20-`. None for a plain word, or one whose value
/// means nothing.
fn search_word(word: &str) -> Option<Term> {
    use crate::types::{FileType, VIDEO_EXTS};

    let (key, value) = word.split_once(':')?;
    let value = value.to_lowercase();
    let yes_no = |value: &str| match value {
        "yes" | "y" | "true" | "1" => Some(true),
        "no" | "n" | "false" | "0" => Some(false),
        _ => None,
    };
    match key.to_lowercase().as_str() {
        "type" => match value.as_str() {
            "photo" | "photos" | "image" | "images" => {
                Some(Term::Types(VIDEO_EXTS.to_vec(), false))
            }
            "video" | "videos" | "movie" | "movies" => Some(Term::Types(VIDEO_EXTS.to_vec(), true)),
            _ => {
                if let Some(kind) = FileType::from_code(&value) {
                    return Some(Term::Types(kind.extensions().to_vec(), true));
                }
                let kind = FileType::ALL
                    .into_iter()
                    .find(|kind| kind.extensions().contains(&value.as_str()))?;
                // One RAW or video format, such as nef or mp4; jpg and jpeg are one.
                let extensions = match kind {
                    FileType::Raw | FileType::Video => kind
                        .extensions()
                        .iter()
                        .filter(|ext| **ext == value)
                        .copied()
                        .collect(),
                    _ => kind.extensions().to_vec(),
                };
                Some(Term::Types(extensions, true))
            }
        },
        "gps" => yes_no(&value).map(Term::Located),
        "is" => match value.as_str() {
            "edited" => Some(Term::Edited(true)),
            "unedited" => Some(Term::Edited(false)),
            "starred" => Some(Term::Starred(true)),
            "unstarred" => Some(Term::Starred(false)),
            "intrip" => Some(Term::InTrip(true)),
            "notrip" => Some(Term::InTrip(false)),
            "review" => Some(Term::Review),
            "geotagged" | "located" => Some(Term::Located(true)),
            _ => None,
        },
        "trip" if !value.is_empty() => Some(Term::Trip(value)),
        "day" if !value.is_empty() => Some(Term::Day(value)),
        "place" if !value.is_empty() => Some(Term::Place(value)),
        "story" if !value.is_empty() => Some(Term::Story(value)),
        "camera" if !value.is_empty() => Some(Term::Camera(value)),
        "lens" if !value.is_empty() => Some(Term::Lens(value)),
        "focal" => number_range(&value, "mm").map(|(low, high)| Term::Focal(low, high)),
        "mp" => number_range(&value, "mp").map(|(low, high)| Term::Pixels(low, high)),
        "date" => relative_dates(&value, chrono::Local::now().date_naive())
            .or_else(|| date_range(&value))
            .map(|(start, end)| Term::Dates(start, end)),
        "size" => byte_range(&value).map(|(low, high)| Term::Bytes(low, high)),
        _ => None,
    }
}

/// The days a name such as `today`, `yesterday`, `this-week`, `last-week`,
/// `this-month`, `last-month`, `this-year`, or `last-year` stands for, seen
/// from `today`, in local time. Weeks start on Monday.
fn relative_dates(value: &str, today: chrono::NaiveDate) -> Option<(i64, i64)> {
    use chrono::{Datelike, Days, Months, NaiveDate};

    let value = value.replace(['-', '_'], "");
    let week = today - Days::new(u64::from(today.weekday().num_days_from_monday()));
    let month = today.with_day(1)?;
    let year = NaiveDate::from_ymd_opt(today.year(), 1, 1)?;
    let (start, end) = match value.as_str() {
        "today" => (today, today.succ_opt()?),
        "yesterday" => (today.pred_opt()?, today),
        "thisweek" => (week, week + Days::new(7)),
        "lastweek" => (week - Days::new(7), week),
        "thismonth" => (month, month.checked_add_months(Months::new(1))?),
        "lastmonth" => (month.checked_sub_months(Months::new(1))?, month),
        "thisyear" => (year, year.checked_add_months(Months::new(12))?),
        "lastyear" => (year.checked_sub_months(Months::new(12))?, year),
        _ => return None,
    };
    Some((local_midnight(start)?, local_midnight(end)?))
}

/// The start of `date` in local time, as a Unix time.
fn local_midnight(date: chrono::NaiveDate) -> Option<i64> {
    use chrono::TimeZone;
    chrono::Local
        .from_local_datetime(&date.and_hms_opt(0, 0, 0)?)
        .earliest()
        .map(|at| at.timestamp())
}

/// A file size such as `20mb`, within half a unit either way, or a range
/// such as `5-10mb`, `20mb-`, `-500kb`, `>20mb`, or `<1gb`. A number without
/// a unit is in megabytes; `kb`, `mb`, and `gb` count in 1024s.
fn byte_range(value: &str) -> Option<(u64, u64)> {
    let unit_of = |text: &str| -> Option<(f64, f64)> {
        let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let unit = match &text[digits.len()..] {
            "" | "m" | "mb" => 1024.0 * 1024.0,
            "k" | "kb" => 1024.0,
            "g" | "gb" => 1024.0 * 1024.0 * 1024.0,
            "b" => 1.0,
            _ => return None,
        };
        let number = digits
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite() && *n >= 0.0)?;
        Some((number, unit))
    };
    let bytes = |number: f64, unit: f64| (number * unit).round() as u64;
    // `>` and `<` leave the size named out, `>=` and `<=` keep it.
    if let Some(rest) = value.strip_prefix('>') {
        let (or_equal, rest) = rest
            .strip_prefix('=')
            .map_or((false, rest), |rest| (true, rest));
        let (number, unit) = unit_of(rest)?;
        let low = bytes(number, unit);
        return Some((if or_equal { low } else { low.saturating_add(1) }, u64::MAX));
    }
    if let Some(rest) = value.strip_prefix('<') {
        let (or_equal, rest) = rest
            .strip_prefix('=')
            .map_or((false, rest), |rest| (true, rest));
        let (number, unit) = unit_of(rest)?;
        let high = bytes(number, unit);
        return Some((
            0,
            if or_equal {
                high
            } else {
                high.saturating_sub(1)
            },
        ));
    }
    match value.split_once('-') {
        Some((low, high)) if !(low.is_empty() && high.is_empty()) => {
            // `5-10mb` gives the low end the high end's unit.
            let high_unit = (!high.is_empty()).then(|| unit_of(high)).flatten();
            let low = if low.is_empty() {
                0
            } else {
                let (number, unit) = unit_of(low)?;
                let unit = if low.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                    high_unit.map_or(unit, |(_, unit)| unit)
                } else {
                    unit
                };
                bytes(number, unit)
            };
            let high = if high.is_empty() {
                u64::MAX
            } else {
                let (number, unit) = high_unit?;
                bytes(number, unit)
            };
            Some((low.min(high), low.max(high)))
        }
        Some(_) => None,
        None => {
            let (number, unit) = unit_of(value)?;
            Some((
                bytes((number - 0.5).max(0.0), unit),
                bytes(number + 0.5, unit),
            ))
        }
    }
}

/// A number such as `35`, within half a unit either way, or a range such as
/// `24-70`, `100-`, or `-8`. Each number may end with `unit`.
fn number_range(value: &str, unit: &str) -> Option<(f32, f32)> {
    let number = |text: &str| {
        text.trim_end_matches(unit)
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite() && *n >= 0.0)
    };
    match value.trim_end_matches(unit).split_once('-') {
        Some((low, high)) if !(low.is_empty() && high.is_empty()) => {
            let low = if low.is_empty() { 0.0 } else { number(low)? };
            let high = if high.is_empty() {
                f32::MAX
            } else {
                number(high)?
            };
            Some((low.min(high), low.max(high)))
        }
        Some(_) => None,
        None => number(value).map(|n| ((n - 0.5).max(0.0), n + 0.5)),
    }
}

fn date_range(word: &str) -> Option<(i64, i64)> {
    use chrono::{Months, NaiveDate};

    let parts: Vec<&str> = word.split(['-', '/', '.']).collect();
    if parts.len() > 3
        || parts[0].len() != 4
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let numbers: Vec<u32> = parts
        .iter()
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let year = i32::try_from(numbers[0])
        .ok()
        .filter(|year| (1800..=2200).contains(year))?;
    let month = numbers.get(1).copied().unwrap_or(1);
    let day = numbers.get(2).copied().unwrap_or(1);
    let start = NaiveDate::from_ymd_opt(year, month, day)?;
    let end = match parts.len() {
        1 => start.checked_add_months(Months::new(12))?,
        2 => start.checked_add_months(Months::new(1))?,
        _ => start.succ_opt()?,
    };
    Some((local_midnight(start)?, local_midnight(end)?))
}

fn like_pattern(query: &str) -> String {
    let escaped = query
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

/// Bounds of the paths under `dir`: every path that starts with `dir` and a
/// separator sorts at or after the first and before the second, so the
/// query walks the path index instead of reading every row.
fn under_dir(dir: &str) -> (String, String) {
    const SEP: char = std::path::MAIN_SEPARATOR;
    let mut start = dir.trim_end_matches(SEP).to_string();
    start.push(SEP);
    let mut end = start.clone();
    end.pop();
    end.push(char::from(SEP as u8 + 1));
    (start, end)
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// True if the missing library folder `root` was deleted, renamed or moved
/// rather than left on a drive that is not plugged in: its parent is still
/// there, and is not where drives are mounted.
pub fn folder_gone(root: &Path) -> bool {
    if root.is_dir() {
        return false;
    }
    let Some(parent) = root.parent().filter(|parent| parent.is_dir()) else {
        return false;
    };
    // The parent directory is there, so its drive is connected. A missing
    // folder on it was deleted or moved, including one directly on `/` or
    // `C:\`. Only a folder whose parent is where drives are mounted, such as
    // `/Volumes/Card`, is still out of reach rather than gone.
    let mounts = ["/Volumes", "/media", "/mnt", "/run/media"].map(Path::new);
    let mount_point = mounts
        .iter()
        .any(|dir| parent == *dir || (parent.parent() == Some(*dir) && !dir.ends_with("Volumes")));
    !mount_point
}

pub fn app_dirs() -> (PathBuf, PathBuf) {
    if let Some(home) = picasso_home() {
        return (home.join("data"), home.join("cache"));
    }
    if let Some(dirs) = directories::ProjectDirs::from("app", "Picasso", "picasso") {
        (
            dirs.data_dir().to_path_buf(),
            dirs.cache_dir().to_path_buf(),
        )
    } else {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        (
            PathBuf::from(&home).join(".local/share/picasso"),
            PathBuf::from(&home).join(".cache/picasso"),
        )
    }
}

/// `PICASSO_HOME`, when set: one folder holding the library in `data`, the
/// thumbnails and map tiles in `cache`, and the settings in `config`, in
/// place of the system's folders. `make update-snapshots` runs Picasso on a
/// copy of a library this way, leaving the real one alone, and `make demo`
/// on the sample photos. Such a library starts without the Pictures folder.
pub fn picasso_home() -> Option<PathBuf> {
    std::env::var_os("PICASSO_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

/// Folder for `settings.json`, the system's place for Picasso's settings.
pub fn config_dir() -> PathBuf {
    if let Some(home) = picasso_home() {
        return home.join("config");
    }
    match directories::ProjectDirs::from("app", "Picasso", "picasso") {
        Some(dirs) => dirs.config_dir().to_path_buf(),
        None => PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
            .join(".config/picasso"),
    }
}

pub fn pictures_dir() -> Option<PathBuf> {
    directories::UserDirs::new()
        .and_then(|dirs| dirs.picture_dir().map(|path| path.to_path_buf()))
        .filter(|path| path.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("picasso-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    #[test]
    fn opening_a_database_raises_the_open_file_limit() {
        // Run again in a process of its own started with the 256 that macOS
        // gives apps started from Finder, the Dock or some shells, so the
        // test means the same wherever it runs, and no other test has
        // raised the limit first.
        const CHILD: &str = "PICASSO_FILE_LIMIT_TEST";
        const NAME: &str = "db::tests::opening_a_database_raises_the_open_file_limit";
        fn open_files() -> libc::rlimit {
            let mut limit = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            // SAFETY: getrlimit only writes `limit`, which lives for the call.
            assert_eq!(
                unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) },
                0
            );
            limit
        }
        if std::env::var_os(CHILD).is_none() {
            use std::os::unix::process::CommandExt;
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args(["--exact", NAME, "--test-threads=1"])
                .env(CHILD, "1");
            // SAFETY: runs in the new process between fork and exec, where
            // only code that neither allocates nor takes a lock is safe.
            // POSIX doesn't promise that of getrlimit and setrlimit, but on
            // macOS and Linux each is a single system call that does
            // neither, as is reading errno for an error. Call nothing else
            // here.
            unsafe {
                command.pre_exec(|| {
                    let mut limit = libc::rlimit {
                        rlim_cur: 0,
                        rlim_max: 0,
                    };
                    if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    limit.rlim_cur = limit.rlim_max.min(256);
                    if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let output = command.output().unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed"),
                "under a limit of 256:\n{stdout}\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        let before = open_files();
        assert_eq!(before.rlim_cur, before.rlim_max.min(256));
        let dir = temp_dir("file-limit");
        let _db = Database::open(&dir.join("picasso.db")).unwrap();
        let limit = open_files();
        // At least 1,024, or the hard limit if lower.
        assert!(
            limit.rlim_cur >= limit.rlim_max.min(1_024),
            "the soft limit is {} of {}",
            limit.rlim_cur,
            limit.rlim_max
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    pub(super) fn record(
        folder_id: i64,
        folder: &Path,
        name: &str,
        modified_at: i64,
    ) -> ScanRecord {
        ScanRecord {
            photo: NewPhoto {
                folder_id,
                path: folder.join(name).to_string_lossy().into_owned(),
                filename: name.into(),
                width: 100,
                height: 80,
                bytes: 10,
                taken_at: 1_700_000_000,
                modified_at,
                camera: "TestCam".into(),
                lens: String::new(),
                focal_mm: 0.0,
                gps_lat: Some(37.5),
                gps_lon: Some(-122.4),
                duration: 0.0,
            },
            existing: None,
            star: None,
            caption: None,
            rotation: None,
            pin: None,
            complete: true,
        }
    }

    #[test]
    fn subfolders_count_and_list_recursively() {
        let dir = temp_dir("dirs");
        let db = Database::open(&dir.join("t.db")).unwrap();
        let folder = dir.join("pics");
        std::fs::create_dir_all(&folder).unwrap();
        let id = db.add_folder(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let trip = folder.join("trip");
        let day = trip.join("day1");
        db.write_batch(&[
            record(id, &folder, "a.jpg", 1),
            record(id, &trip, "b.jpg", 1),
            record(id, &day, "c.jpg", 1),
            record(id, &day, "d.jpg", 1),
        ])
        .unwrap();
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let mut dirs = db.photo_dirs();
        dirs.sort();
        let mut expected = vec![(text(&folder), 1), (text(&trip), 1), (text(&day), 2)];
        expected.sort();
        assert_eq!(dirs, expected);
        assert_eq!(db.photos(&Nav::Dir(text(&trip)), "", Sort::Name).len(), 3);
        assert_eq!(db.photos(&Nav::Dir(text(&day)), "", Sort::Name).len(), 2);
        assert_eq!(
            db.photos(&Nav::Dir(format!("{}x", text(&trip))), "", Sort::Name)
                .len(),
            0
        );
    }

    #[test]
    fn folder_ranges_match_a_prefix_search() {
        let (db, id, folder) = library("ranges");
        let names = [
            "trip",
            "trip x",
            "trip]",
            "trip^",
            "tripa",
            "旅行",
            "trip\\deep",
            "trip/deep",
            "z",
        ];
        let records: Vec<ScanRecord> = names
            .iter()
            .flat_map(|name| {
                [
                    record(id, &folder.join(name), "a.jpg", 1),
                    record(id, &folder.join(name), "照片.heic", 1),
                ]
            })
            .collect();
        db.write_batch(&records).unwrap();
        db.write_batch(&[record(id, &folder, "trip.jpg", 1)])
            .unwrap();
        for name in names.iter().chain(&["", "tri", "nothing"]) {
            let dir = folder.join(name).to_string_lossy().into_owned();
            let mut prefix = dir.trim_end_matches(std::path::MAIN_SEPARATOR).to_string();
            prefix.push(std::path::MAIN_SEPARATOR);
            let mut expected: Vec<String> = db.map_rows(
                "SELECT path FROM photos WHERE substr(path, 1, ?2) = ?1",
                params![prefix, prefix.chars().count() as i64],
                |row| row.get(0),
            );
            expected.sort();
            let mut found: Vec<String> = db
                .photos(&Nav::Dir(dir.clone()), "", Sort::Name)
                .into_iter()
                .map(|photo| photo.path)
                .collect();
            found.sort();
            assert_eq!(found, expected, "{dir}");
            let mut snapshot: Vec<String> = db.folder_snapshot(-1, &dir).into_keys().collect();
            snapshot.sort();
            assert_eq!(snapshot, expected, "{dir}");
        }
    }

    #[test]
    fn a_reader_sees_whole_writes_and_is_never_held_up_by_one() {
        let dir = temp_dir("reader-writer");
        let path = dir.join("t.db");
        let db = Database::open(&path).unwrap();
        let folder = dir.join("pics");
        std::fs::create_dir_all(&folder).unwrap();
        let id = db.add_folder(&folder).unwrap();
        let folder = folder.canonicalize().unwrap();
        let batch = |start: usize| -> Vec<ScanRecord> {
            (start..start + 50)
                .map(|n| record(id, &folder, &format!("{n:04}.jpg"), 10))
                .collect()
        };
        db.write_batch(&batch(0)).unwrap();
        let reader = Database::open_reader(&path).unwrap();
        let count = || reader.photos(&Nav::Library, "", Sort::Name).len();

        // A write still open: the reader answers at once, with what was there before.
        db.conn.execute_batch("BEGIN IMMEDIATE").unwrap();
        db.conn
            .execute("UPDATE photos SET caption = 'half done'", [])
            .unwrap();
        let started = std::time::Instant::now();
        assert_eq!(count(), 50);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "not held up by the open write"
        );
        assert!(reader
            .photos(&Nav::Library, "half done", Sort::Name)
            .is_empty());
        db.conn.execute_batch("ROLLBACK").unwrap();

        // Batches written while it reads on another thread: each read sees whole batches.
        std::thread::scope(|scope| {
            let writing = scope.spawn(move || {
                for start in (50..1000).step_by(50) {
                    db.write_batch(&batch(start)).unwrap();
                }
            });
            let mut seen = Vec::new();
            while !writing.is_finished() {
                seen.push(count());
            }
            writing.join().unwrap();
            assert!(seen.iter().all(|n| n % 50 == 0), "{seen:?}");
            assert!(
                seen.windows(2).all(|pair| pair[0] <= pair[1]),
                "never fewer than before"
            );
        });
        assert_eq!(count(), 1000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_change_stamp_moves_with_every_write_and_only_then() {
        let dir = temp_dir("change-stamp");
        let path = dir.join("t.db");
        let db = Database::open(&path).unwrap();
        let folder = dir.join("pics");
        std::fs::create_dir_all(&folder).unwrap();
        let stamp = db.change_stamp();
        db.photos(&Nav::Library, "", Sort::Name);
        assert_eq!(db.change_stamp(), stamp, "a read changes nothing");
        let id = db.add_folder(&folder).unwrap();
        let mine = db.change_stamp();
        assert_ne!(mine, stamp, "a write of its own");
        // Another connection, as the scanner has, writes and commits.
        let other = Database::open(&path).unwrap();
        other
            .write_batch(&[record(id, &folder.canonicalize().unwrap(), "a.jpg", 10)])
            .unwrap();
        assert_ne!(db.change_stamp(), mine, "a commit by another connection");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalog_roundtrip() {
        let dir = temp_dir("db");
        let db = Database::open(&dir.join("t.db")).unwrap();
        let folder = dir.join("pics");
        std::fs::create_dir_all(&folder).unwrap();
        let id = db.add_folder(&folder).unwrap();
        assert_eq!(db.add_folder(&folder).unwrap(), id);
        let folder = folder.canonicalize().unwrap();
        let mut first = record(id, &folder, "a.jpg", 10);
        first.star = Some(true);
        first.rotation = Some(270);
        first.caption = Some("from ini".into());
        let result = db
            .write_batch(&[first, record(id, &folder, "b.jpg", 10)])
            .unwrap();
        assert_eq!(
            (result.inserted, result.updated, result.ids.len()),
            (2, 0, 2)
        );
        let snapshot = db.folder_snapshot(id, &folder.to_string_lossy());
        let known = snapshot[&folder.join("a.jpg").to_string_lossy().into_owned()];
        assert!(known.current(10, 10));
        assert!(!known.current(11, 10));
        let photo_id = known.id;
        assert_eq!(result.ids[0], photo_id);
        assert_eq!(db.photo(photo_id).unwrap().caption, "from ini");
        assert_eq!(db.photo(photo_id).unwrap().rotation, 270);
        db.save_edit_history(photo_id, r#"[{"control":"exposure","value":0.5}]"#, 1, 1);
        assert_eq!(
            db.edit_history(photo_id).map(|(_, applied)| applied),
            Some(1)
        );
        assert_eq!(db.edit_histories().len(), 1);
        db.save_edit_history(photo_id, "[]", 0, 0);
        assert!(db.edit_history(photo_id).is_none());
        db.rotate(&[photo_id], 90);
        assert_eq!(db.photo(photo_id).unwrap().rotation, 0);
        db.rotate(&[photo_id], -90);
        db.rotate(&[photo_id], -90);
        assert_eq!(db.photo(photo_id).unwrap().rotation, 180);

        db.set_caption(photo_id, "hello");
        let album = db.create_album("Trip").unwrap();
        db.add_to_album(album, &[photo_id]);
        db.set_pins(&[photo_id], 1.0, 2.0);

        let mut changed = record(id, &folder, "a.jpg", 20);
        changed.existing = Some(photo_id);
        changed.photo.width = 300;
        let result = db.write_batch(&[changed]).unwrap();
        assert_eq!(
            result,
            BatchResult {
                inserted: 0,
                updated: 1,
                ids: vec![photo_id]
            }
        );
        let photo = db.photo(photo_id).unwrap();
        assert_eq!(photo.width, 300);
        assert!(photo.starred);
        assert_eq!(photo.caption, "hello");
        assert!(photo.pinned());
        assert_eq!(photo.rotation, 180, "a rescan keeps the stored rotation");

        assert_eq!(db.photos(&Nav::Starred, "", Sort::Name).len(), 1);
        assert_eq!(db.photos(&Nav::Album(album), "", Sort::Name).len(), 1);
        assert_eq!(db.photos(&Nav::Library, "hello", Sort::Name).len(), 1);
        assert_eq!(db.photos(&Nav::Places, "", Sort::Name).len(), 2);
        db.clear_pins(&[photo_id]);
        let cleared = db.photo(photo_id).unwrap();
        assert!(!cleared.pinned());
        assert!((cleared.place().unwrap().0 - 37.5).abs() < 1e-6);

        let keep = vec![folder.join("a.jpg").to_string_lossy().into_owned()];
        assert_eq!(db.remove_missing(id, &keep), 1);
        assert_eq!(db.photos(&Nav::Library, "", Sort::Name).len(), 1);
    }

    fn archive_count(db: &Database) -> i64 {
        db.conn
            .query_row("SELECT COUNT(*) FROM photo_archive", [], |row| row.get(0))
            .unwrap()
    }

    pub(super) fn library(tag: &str) -> (Database, i64, PathBuf) {
        let dir = temp_dir(tag);
        let db = Database::open(&dir.join("t.db")).unwrap();
        let folder = dir.join("pics");
        std::fs::create_dir_all(&folder).unwrap();
        let id = db.add_folder(&folder).unwrap();
        (db, id, folder.canonicalize().unwrap())
    }

    #[test]
    fn a_moved_folder_keeps_its_pins_and_those_inside_it() {
        let (db, folder_id, folder) = library("pins-move");
        let text = |path: &Path| path.to_string_lossy().into_owned();
        let pins = [
            text(&folder),
            text(&folder.join("2024")),
            "/elsewhere".to_string(),
        ];
        db.set_setting(PINNED_DIRS, &serde_json::to_string(&pins).unwrap());
        let moved = folder.with_file_name("photos");
        db.move_folder(folder_id, &moved).unwrap();
        assert_eq!(
            db.pinned_dirs(),
            [
                text(&moved),
                text(&moved.join("2024")),
                "/elsewhere".to_string()
            ]
        );
    }

    #[test]
    fn sorts_by_size_time_changed_and_file_type() {
        let (db, folder_id, folder) = library("sorts");
        // Name, size, time changed. Two share a size and two a time, so the
        // name decides between them.
        let files = [
            ("b.PNG", 300, 20),
            ("a.jpg", 100, 40),
            ("README", 500, 10),
            ("c.tar.gz", 100, 30),
            ("d.heic", 200, 40),
            (".jpg", 50, 50),
        ];
        let records: Vec<_> = files
            .iter()
            .map(|(name, bytes, modified)| {
                let mut found = record(folder_id, &folder, name, *modified);
                found.photo.bytes = *bytes;
                found
            })
            .collect();
        db.write_batch(&records).unwrap();
        let names = |photos: Vec<crate::types::Photo>| -> Vec<String> {
            photos.into_iter().map(|photo| photo.filename).collect()
        };
        let order = |sort: Sort| names(db.photos(&Nav::Library, "", sort));
        assert_eq!(
            order(Sort::SizeLargest),
            ["README", "b.PNG", "d.heic", "a.jpg", "c.tar.gz", ".jpg"]
        );
        assert_eq!(
            order(Sort::SizeSmallest),
            [".jpg", "a.jpg", "c.tar.gz", "d.heic", "b.PNG", "README"]
        );
        assert_eq!(
            order(Sort::ModifiedNewest),
            [".jpg", "a.jpg", "d.heic", "c.tar.gz", "b.PNG", "README"]
        );
        assert_eq!(
            order(Sort::ModifiedOldest),
            ["README", "b.PNG", "c.tar.gz", "a.jpg", "d.heic", ".jpg"]
        );
        // No extension first, a name that only starts with a dot among them,
        // then by the text after the last dot, whatever its case: the same
        // extension the app finds.
        let by_type = order(Sort::Type);
        assert_eq!(
            by_type,
            [".jpg", "README", "c.tar.gz", "d.heic", "a.jpg", "b.PNG"]
        );
        let extensions: Vec<String> = by_type
            .iter()
            .map(|name| {
                crate::types::file_extension(name)
                    .unwrap_or("")
                    .to_lowercase()
            })
            .collect();
        assert!(extensions.is_sorted(), "{extensions:?}");
        // The same orders in a search and in a folder.
        assert_eq!(
            names(db.photos(&Nav::Folder(folder_id), "", Sort::Type)),
            order(Sort::Type)
        );
        assert_eq!(
            names(db.photos(&Nav::Library, "TestCam", Sort::SizeLargest)),
            order(Sort::SizeLargest)
        );
    }

    #[test]
    fn photos_found_in_a_folder_excluded_since_are_not_written() {
        let (db, folder_id, folder) = library("excluded-write");
        std::fs::create_dir_all(folder.join("skip")).unwrap();
        db.exclude_dir(&folder.join("skip")).unwrap();
        // Read by a scan that started before the folder was excluded.
        let written = db
            .write_batch(&[
                record(folder_id, &folder, "skip/a.jpg", 1),
                record(folder_id, &folder, "skipped.jpg", 1),
            ])
            .unwrap();
        assert_eq!(written.ids[0], 0, "left out");
        assert!(written.ids[1] > 0);
        assert_eq!(written.inserted, 1);
        let names: Vec<String> = db
            .photos(&Nav::Library, "", Sort::Name)
            .into_iter()
            .map(|photo| photo.filename)
            .collect();
        // A folder whose name only starts the same is not excluded.
        assert_eq!(names, ["skipped.jpg"]);
        assert!(under_any(
            &folder.join("skip/x/y.jpg"),
            &[folder.join("skip")]
        ));
        assert!(!under_any(
            &folder.join("skipped.jpg"),
            &[folder.join("skip")]
        ));
    }

    #[test]
    fn renamed_photos_keep_their_rows_and_can_swap_names() {
        let (db, folder_id, folder) = library("rename");
        let ids = db
            .write_batch(&[
                record(folder_id, &folder, "a.jpg", 1),
                record(folder_id, &folder, "b.jpg", 1),
            ])
            .unwrap()
            .ids;
        db.set_star(ids[0], true);
        let path = |name: &str| folder_path(&folder, name);
        db.rename_photos(&[
            (ids[0], path("b.jpg"), "b.jpg".into()),
            (ids[1], path("a.jpg"), "a.jpg".into()),
        ])
        .unwrap();
        let a = db.photo(ids[0]).unwrap();
        assert_eq!(
            (a.path.as_str(), a.filename.as_str(), a.starred),
            (path("b.jpg").as_str(), "b.jpg", true)
        );
        assert_eq!(db.photo(ids[1]).unwrap().filename, "a.jpg");

        // A rescan finds the files where the library says they are.
        let mut known = record(folder_id, &folder, "b.jpg", 1);
        known.existing = Some(ids[0]);
        db.write_batch(&[known]).unwrap();
        assert!(db.photo(ids[0]).unwrap().starred);
        assert!(
            db.rename_photos(&[(ids[0], path("a.jpg"), "a.jpg".into())])
                .is_err(),
            "two photos can't share a path"
        );
        assert_eq!(
            db.photo(ids[0]).unwrap().filename,
            "b.jpg",
            "a failed rename changes nothing"
        );
    }

    #[test]
    fn a_changed_date_taken_outlasts_rescans_and_removal() {
        let (db, folder_id, folder) = library("date-set");
        let id = db
            .write_batch(&[record(folder_id, &folder, "a.jpg", 10)])
            .unwrap()
            .ids[0];
        db.shift_taken(&[id], 3600);
        assert_eq!(db.photo(id).unwrap().taken_at, 1_700_003_600);

        // Rescanned as a known file and as a new one, the date stays.
        let mut known = record(folder_id, &folder, "a.jpg", 11);
        known.existing = Some(id);
        db.write_batch(&[known]).unwrap();
        db.write_batch(&[record(folder_id, &folder, "a.jpg", 12)])
            .unwrap();
        assert_eq!(db.photo(id).unwrap().taken_at, 1_700_003_600);

        // It comes back with the photo after the file returns.
        assert_eq!(db.remove_missing(folder_id, &[]), 1);
        let back = db
            .write_batch(&[record(folder_id, &folder, "a.jpg", 12)])
            .unwrap()
            .ids[0];
        assert_eq!(db.adopt_archived(), vec![back]);
        assert_eq!(db.photo(back).unwrap().taken_at, 1_700_003_600);

        db.reset_taken(&[back]);
        assert_eq!(db.photo(back).unwrap().taken_at, 1_700_000_000);
        db.write_batch(&[record(folder_id, &folder, "a.jpg", 13)])
            .unwrap();
        assert_eq!(db.photo(back).unwrap().taken_at, 1_700_000_000);
    }

    #[test]
    fn excluding_a_subfolder_drops_its_photos_until_included_again() {
        let (db, folder_id, folder) = library("exclude");
        let skip = folder.join("skip");
        std::fs::create_dir_all(skip.join("deep")).unwrap();
        let ids = db
            .write_batch(&[
                record(folder_id, &folder, "a.jpg", 10),
                record(folder_id, &skip, "b.jpg", 10),
                record(folder_id, &skip.join("deep"), "c.jpg", 10),
                record(folder_id, &folder, "skipped.jpg", 10),
            ])
            .unwrap()
            .ids;
        db.set_stars(&[ids[1]], true);

        assert!(
            db.exclude_dir(&folder).is_err(),
            "an added folder itself can't be excluded"
        );
        assert!(
            db.exclude_dir(&std::env::temp_dir()).is_err(),
            "a folder outside the library can't be excluded"
        );
        let (owner, stored) = db.exclude_dir(&skip).unwrap();
        assert_eq!(owner, folder_id);
        assert_eq!(db.excluded_dirs(), vec![(stored.clone(), folder_id)]);
        let mut left: Vec<i64> = db
            .photos(&Nav::Folder(folder_id), "", Sort::Name)
            .iter()
            .map(|photo| photo.id)
            .collect();
        left.sort();
        assert_eq!(left, [ids[0], ids[3]]);
        assert_eq!(archive_count(&db), 1);

        assert_eq!(db.include_dir(&stored), Some(folder_id));
        assert!(db.excluded_dirs().is_empty());
        let back = db
            .write_batch(&[record(folder_id, &skip, "b.jpg", 10)])
            .unwrap()
            .ids[0];
        assert_eq!(db.adopt_archived(), vec![back]);
        assert!(db.photo(back).unwrap().starred);

        db.exclude_dir(&skip).unwrap();
        db.remove_folder(folder_id).unwrap();
        assert!(db.excluded_dirs().is_empty());
    }

    #[test]
    fn tracks_are_stored_replaced_and_removed_with_their_folder() {
        use crate::track::Point;
        let (db, folder_id, folder) = library("tracks");
        let track = |name: &str, lat: f64| Track {
            name: name.into(),
            segments: vec![vec![
                Point {
                    lat,
                    lon: 121.0,
                    time: Some(100),
                },
                Point {
                    lat: lat + 0.01,
                    lon: 121.0,
                    time: Some(160),
                },
            ]],
        };
        let ride = folder_path(&folder, "ride.gpx");
        let walk = folder_path(&folder.join("skip"), "walk.kml");
        db.store_track(folder_id, &ride, 10, 1, &track("Ride", 25.0))
            .unwrap();
        db.store_track(folder_id, &walk, 20, 2, &track("Walk", 24.0))
            .unwrap();
        db.store_track(folder_id, &ride, 11, 3, &track("Ride again", 25.5))
            .unwrap();
        let stored = db.tracks();
        assert_eq!(stored.len(), 2);
        let (_, owner, path, again) = stored.iter().find(|(_, _, path, _)| *path == ride).unwrap();
        assert_eq!((*owner, path.as_str()), (folder_id, ride.as_str()));
        assert_eq!(again.name, "Ride again");
        assert_eq!(
            again.segments[0][0],
            Point {
                lat: 25.5,
                lon: 121.0,
                time: Some(100)
            }
        );
        assert_eq!(
            db.track_snapshot(folder_id, &folder.to_string_lossy())
                .get(&ride),
            Some(&(11, 3))
        );

        assert_eq!(
            db.remove_missing_tracks(folder_id, std::slice::from_ref(&ride)),
            1
        );
        assert_eq!(db.tracks().len(), 1);
        db.store_track(folder_id, &walk, 20, 2, &track("Walk", 24.0))
            .unwrap();
        std::fs::create_dir_all(folder.join("skip")).unwrap();
        db.exclude_dir(&folder.join("skip")).unwrap();
        assert_eq!(db.tracks().len(), 1);
        assert!(db.forget_track(&ride));
        assert!(!db.forget_track(&ride));
        db.store_track(folder_id, &ride, 10, 1, &track("Ride", 25.0))
            .unwrap();
        db.remove_folder(folder_id).unwrap();
        assert!(db.tracks().is_empty());
    }

    #[test]
    fn photo_ids_are_never_used_again() {
        let (db, folder_id, folder) = library("id-floor");
        let ids = db
            .write_batch(&[
                record(folder_id, &folder, "a.jpg", 10),
                record(folder_id, &folder, "b.jpg", 10),
            ])
            .unwrap()
            .ids;
        db.delete_photos(&[ids[1]]);
        let c = db
            .write_batch(&[record(folder_id, &folder, "c.jpg", 10)])
            .unwrap()
            .ids[0];
        assert!(c > ids[1], "a trashed photo's id came back");

        let other = folder.join("other");
        std::fs::create_dir_all(&other).unwrap();
        let other_id = db.add_folder(&other).unwrap();
        let d = db
            .write_batch(&[record(other_id, &other, "d.jpg", 10)])
            .unwrap()
            .ids[0];
        db.remove_folder(other_id).unwrap();
        let e = db
            .write_batch(&[record(folder_id, &folder, "e.jpg", 10)])
            .unwrap()
            .ids[0];
        assert!(e > d, "an id from a removed folder came back");
        assert_eq!(db.remove_missing(folder_id, &[]), 3);
        let f = db
            .write_batch(&[record(folder_id, &folder, "f.jpg", 10)])
            .unwrap()
            .ids[0];
        assert!(f > e, "an id from a rescan came back");
    }

    #[test]
    fn removed_photos_get_their_data_back_at_the_same_path() {
        let (db, folder_id, folder) = library("archive-path");
        let ids = db
            .write_batch(&[
                record(folder_id, &folder, "a.jpg", 10),
                record(folder_id, &folder, "plain.jpg", 10),
            ])
            .unwrap()
            .ids;
        let album = db.create_album("Trip").unwrap();
        db.set_stars(&[ids[0]], true);
        db.set_caption(ids[0], "beach");
        db.rotate(&[ids[0]], 90);
        db.set_pins(&[ids[0]], 1.0, 2.0);
        db.add_to_album(album, &[ids[0]]);
        db.save_edit_history(ids[0], r#"[{"control":"exposure","value":0.5}]"#, 1, 1);

        assert_eq!(db.remove_missing(folder_id, &[]), 2);
        assert_eq!(
            archive_count(&db),
            1,
            "only photos with user data are archived"
        );
        assert!(db.adopt_archived().is_empty());

        let back = db
            .write_batch(&[record(folder_id, &folder, "a.jpg", 10)])
            .unwrap()
            .ids[0];
        assert_eq!(db.adopt_archived(), vec![back]);
        let photo = db.photo(back).unwrap();
        assert!(photo.starred);
        assert_eq!((photo.caption.as_str(), photo.rotation), ("beach", 90));
        assert_eq!((photo.pin_lat, photo.pin_lon), (Some(1.0), Some(2.0)));
        assert_eq!(db.photos(&Nav::Album(album), "", Sort::Name).len(), 1);
        assert_eq!(db.edit_history(back).map(|(_, applied)| applied), Some(1));
        assert_eq!(archive_count(&db), 0);
    }

    #[test]
    fn a_removed_folder_gives_its_data_back_when_added_again_or_moved() {
        let (db, folder_id, folder) = library("archive-folder");
        let ids = db
            .write_batch(&[
                record(folder_id, &folder, "a.jpg", 10),
                record(folder_id, &folder, "plain.jpg", 11),
            ])
            .unwrap()
            .ids;
        let album = db.create_album("Trip").unwrap();
        db.set_stars(&[ids[0]], true);
        db.add_to_album(album, &[ids[0]]);
        db.save_edit_history(
            ids[0],
            r#"[{"control":"light.exposure","value":0.5}]"#,
            1,
            1,
        );

        db.remove_folder(folder_id).unwrap();
        assert!(db.folders().is_empty());
        assert!(db.photos(&Nav::Library, "", Sort::Name).is_empty());
        assert_eq!(
            archive_count(&db),
            1,
            "only photos with user data are archived"
        );

        // The folder was moved, and its new place is added.
        let moved = folder.with_file_name("archive-folder-moved");
        std::fs::create_dir_all(&moved).unwrap();
        let moved_id = db.add_folder(&moved).unwrap();
        let back = db
            .write_batch(&[
                record(moved_id, &moved, "a.jpg", 10),
                record(moved_id, &moved, "plain.jpg", 11),
            ])
            .unwrap()
            .ids[0];
        assert_eq!(db.adopt_archived(), vec![back]);
        assert!(db.photo(back).unwrap().starred);
        assert_eq!(db.photos(&Nav::Album(album), "", Sort::Name).len(), 1);
        assert_eq!(db.edit_history(back).map(|(_, applied)| applied), Some(1));
    }

    #[test]
    fn a_moved_photo_is_found_by_size_time_and_date() {
        let (db, folder_id, folder) = library("archive-moved");
        let id = db
            .write_batch(&[record(folder_id, &folder, "a.jpg", 10)])
            .unwrap()
            .ids[0];
        db.set_caption(id, "kept");
        db.delete_photos(&[id]);
        assert_eq!(archive_count(&db), 1);

        let moved = db
            .write_batch(&[record(folder_id, &folder.join("sub"), "renamed.jpg", 10)])
            .unwrap()
            .ids[0];
        db.write_batch(&[record(folder_id, &folder, "other.jpg", 11)])
            .unwrap();
        assert_eq!(db.adopt_archived(), vec![moved]);
        assert_eq!(db.photo(moved).unwrap().caption, "kept");
    }

    #[test]
    fn two_matching_photos_adopt_nothing() {
        let (db, folder_id, folder) = library("archive-twins");
        let id = db
            .write_batch(&[record(folder_id, &folder, "a.jpg", 10)])
            .unwrap()
            .ids[0];
        db.set_stars(&[id], true);
        db.delete_photos(&[id]);
        db.write_batch(&[
            record(folder_id, &folder, "b.jpg", 10),
            record(folder_id, &folder, "c.jpg", 10),
        ])
        .unwrap();
        assert!(db.adopt_archived().is_empty());
        assert_eq!(archive_count(&db), 1);
        assert_eq!(db.photos(&Nav::Starred, "", Sort::Name).len(), 0);
    }

    #[test]
    fn old_archive_entries_are_purged() {
        let (db, folder_id, folder) = library("archive-purge");
        let id = db
            .write_batch(&[record(folder_id, &folder, "a.jpg", 10)])
            .unwrap()
            .ids[0];
        db.set_stars(&[id], true);
        db.delete_photos(&[id]);
        assert_eq!(db.purge_archive(unix_now() - ARCHIVE_DAYS * 86_400), 0);
        assert_eq!(archive_count(&db), 1);
        assert_eq!(db.purge_archive(unix_now() + 1), 1);
        assert_eq!(archive_count(&db), 0);
    }

    #[test]
    fn placeholder_dates_are_probed_again() {
        let dir = temp_dir("placeholder");
        let folder = dir.join("pics");
        std::fs::create_dir_all(&folder).unwrap();
        let path = |name: &str| {
            folder
                .canonicalize()
                .unwrap()
                .join(name)
                .to_string_lossy()
                .into_owned()
        };
        {
            let db = Database::open(&dir.join("t.db")).unwrap();
            let id = db.add_folder(&folder).unwrap();
            let folder = folder.canonicalize().unwrap();
            let mut year_one = record(id, &folder, "year1.jpg", 10);
            year_one.photo.taken_at = -62_135_625_600;
            db.write_batch(&[year_one, record(id, &folder, "fine.jpg", 10)])
                .unwrap();
            let snapshot = db.folder_snapshot(id, &folder.to_string_lossy());
            assert!(snapshot[&path("year1.jpg")].current(10, 10));
        }
        let db = Database::open(&dir.join("t.db")).unwrap();
        let id = db.folders()[0].id;
        let snapshot = db.folder_snapshot(id, &folder.canonicalize().unwrap().to_string_lossy());
        assert!(!snapshot[&path("year1.jpg")].current(10, 10));
        assert!(snapshot[&path("fine.jpg")].current(10, 10));
    }

    #[test]
    fn scan_pending_survives_reopen() {
        let dir = temp_dir("pending");
        let folder = dir.join("pics");
        std::fs::create_dir_all(&folder).unwrap();
        let id = {
            let db = Database::open(&dir.join("t.db")).unwrap();
            let id = db.add_folder(&folder).unwrap();
            assert_eq!(db.pending_folders(), vec![id]);
            id
        };
        let db = Database::open(&dir.join("t.db")).unwrap();
        assert_eq!(db.pending_folders(), vec![id]);
        db.set_scan_pending(id, false);
        assert!(db.pending_folders().is_empty());
    }

    #[test]
    fn upgrades_an_older_library() {
        let dir = temp_dir("migrate");
        let path = dir.join("old.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE folders (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, added_at INTEGER NOT NULL);
                 INSERT INTO folders VALUES (1, '/pics', 0);
                 CREATE TABLE photos (
                    id INTEGER PRIMARY KEY,
                    folder_id INTEGER NOT NULL,
                    path TEXT NOT NULL UNIQUE,
                    filename TEXT NOT NULL,
                    width INTEGER NOT NULL DEFAULT 0,
                    height INTEGER NOT NULL DEFAULT 0,
                    bytes INTEGER NOT NULL DEFAULT 0,
                    taken_at INTEGER NOT NULL DEFAULT 0,
                    modified_at INTEGER NOT NULL DEFAULT 0,
                    starred INTEGER NOT NULL DEFAULT 0,
                    caption TEXT NOT NULL DEFAULT '',
                    rotation INTEGER NOT NULL DEFAULT 0,
                    camera TEXT NOT NULL DEFAULT '',
                    faces_scanned INTEGER NOT NULL DEFAULT 0
                 );
                 INSERT INTO photos(id, folder_id, path, filename, rotation) VALUES (7, 1, '/pics/a.jpg', 'a.jpg', 90);
                 CREATE TABLE people (id INTEGER PRIMARY KEY, name TEXT);
                 CREATE TABLE faces (id INTEGER PRIMARY KEY, photo_id INTEGER, person_id INTEGER);",
            )
            .unwrap();
        }
        let db = Database::open(&path).unwrap();
        for column in [
            "gps_lat",
            "gps_lon",
            "pin_lat",
            "pin_lon",
            "indexed_version",
        ] {
            assert!(
                db.columns("photos").iter().any(|name| name == column),
                "{column}"
            );
        }
        let tables: Vec<String> = db.map_rows(
            "SELECT name FROM sqlite_master WHERE type='table'",
            [],
            |row| row.get(0),
        );
        assert!(!tables
            .iter()
            .any(|name| name == "faces" || name == "people"));
        assert_eq!(db.pending_folders(), vec![1]);
        assert_eq!(
            db.photo(7).unwrap().rotation,
            90,
            "rotation from an older build is kept"
        );
        let known = db.folder_snapshot(1, "/pics")["/pics/a.jpg"];
        assert!(
            !known.current(0, 0),
            "rows from an older build are probed again"
        );
        assert_eq!(schema_version(&db.conn), SCHEMA_VERSION);
    }

    fn schema_version(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap()
    }

    fn schema(path: &Path) -> Vec<String> {
        let conn = Connection::open(path).unwrap();
        let mut statement = conn
            .prepare("SELECT coalesce(sql, name) FROM sqlite_master ORDER BY name")
            .unwrap();
        let rows = statement.query_map([], |row| row.get(0)).unwrap();
        rows.map(Result::unwrap).collect()
    }

    #[test]
    fn a_failed_upgrade_leaves_the_library_as_it_was() {
        let dir = temp_dir("migrate-fail");
        let path = dir.join("old.db");
        {
            let conn = Connection::open(&path).unwrap();
            // A `tracks` table without `folder_id` makes the upgrade fail
            // after it has created other tables.
            conn.execute_batch(
                "CREATE TABLE folders (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE, added_at INTEGER NOT NULL);
                 CREATE TABLE photos (id INTEGER PRIMARY KEY, folder_id INTEGER NOT NULL, path TEXT NOT NULL UNIQUE,
                     filename TEXT NOT NULL, starred INTEGER NOT NULL DEFAULT 0);
                 INSERT INTO folders VALUES (1, '/pics', 0);
                 INSERT INTO photos VALUES (7, 1, '/pics/a.jpg', 'a.jpg', 1);
                 CREATE TABLE tracks (id INTEGER PRIMARY KEY, path TEXT);",
            )
            .unwrap();
        }
        let before = schema(&path);
        assert!(Database::open(&path).is_err());
        assert_eq!(schema(&path), before, "nothing of the upgrade is kept");
        let conn = Connection::open(&path).unwrap();
        assert_eq!(schema_version(&conn), 0);
        let starred: i64 = conn
            .query_row("SELECT starred FROM photos WHERE id = 7", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(starred, 1);
    }

    /// A library in the layout of version 1, with one starred photo.
    fn version_1_library(path: &Path) {
        let db = Database::open(path).unwrap();
        let pics = path.parent().unwrap().join("pics");
        std::fs::create_dir_all(&pics).unwrap();
        let folder_id = db.add_folder(&pics).unwrap();
        db.conn
            .execute(
                "INSERT INTO photos(folder_id, path, filename, starred) VALUES (?1, ?2, 'a.jpg', 1)",
                params![folder_id, pics.join("a.jpg").to_string_lossy()],
            )
            .unwrap();
        for table in [
            "story_media",
            "story_blocks",
            "stories",
            "trip_tracks",
            "trip_media",
            "trip_days",
            "trips",
            "media_refs",
        ] {
            db.conn
                .execute_batch(&format!("DROP TABLE {table}"))
                .unwrap();
        }
        db.conn.execute_batch("DROP TRIGGER photos_media_hints; DROP TRIGGER photos_media_unlinked; PRAGMA user_version = 1").unwrap();
    }

    #[test]
    fn a_failed_upgrade_to_version_2_leaves_version_1_as_it_was() {
        let dir = temp_dir("migrate-fail-2");
        let path = dir.join("v1.db");
        version_1_library(&path);
        {
            // Something in the way: a `trip_media` without the columns its
            // indexes need makes the upgrade fail after it created other tables.
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE trip_media (x INTEGER)")
                .unwrap();
        }
        let before = schema(&path);
        assert!(Database::open(&path).is_err());
        assert_eq!(schema(&path), before, "nothing of the upgrade is kept");
        let conn = Connection::open(&path).unwrap();
        assert_eq!(schema_version(&conn), 1);
        let starred: i64 = conn
            .query_row("SELECT starred FROM photos", [], |row| row.get(0))
            .unwrap();
        assert_eq!(starred, 1);
    }

    #[test]
    fn version_2_keeps_what_version_1_reads() {
        // An older Picasso reads only its own tables and columns; the upgrade
        // must leave each of them, with its type and default, as it was.
        let dir = temp_dir("migrate-older");
        let path = dir.join("v1.db");
        version_1_library(&path);
        let columns = |conn: &Connection| -> Vec<(String, String, String, Option<String>)> {
            let tables: Vec<String> = conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            let mut all = Vec::new();
            for table in tables {
                let mut info = conn
                    .prepare(&format!("PRAGMA table_info({table})"))
                    .unwrap();
                let rows = info
                    .query_map([], |row| {
                        Ok((table.clone(), row.get(1)?, row.get(2)?, row.get(4)?))
                    })
                    .unwrap();
                all.extend(rows.map(Result::unwrap));
            }
            all
        };
        let before = columns(&Connection::open(&path).unwrap());
        drop(Database::open(&path).unwrap());
        let conn = Connection::open(&path).unwrap();
        assert_eq!(schema_version(&conn), SCHEMA_VERSION);
        let after = columns(&conn);
        for column in &before {
            assert!(after.contains(column), "{column:?} changed or went");
        }
        let starred: i64 = conn
            .query_row("SELECT starred FROM photos", [], |row| row.get(0))
            .unwrap();
        assert_eq!(starred, 1);
    }

    #[test]
    fn a_library_from_a_newer_version_still_opens() {
        let dir = temp_dir("migrate-newer");
        let path = dir.join("t.db");
        {
            let db = Database::open(&path).unwrap();
            db.create_album("Trip").unwrap();
            db.conn
                .execute_batch(&format!(
                    "PRAGMA user_version = {}; CREATE TABLE later_feature (id INTEGER PRIMARY KEY);
                     ALTER TABLE photos ADD COLUMN later_column TEXT;",
                    SCHEMA_VERSION + 5
                ))
                .unwrap();
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(
            schema_version(&db.conn),
            SCHEMA_VERSION + 5,
            "the newer number is kept"
        );
        assert_eq!(db.albums().len(), 1);
        assert!(db
            .columns("photos")
            .iter()
            .any(|name| name == "later_column"));
    }

    #[test]
    fn opening_again_changes_nothing() {
        let dir = temp_dir("migrate-again");
        let path = dir.join("t.db");
        drop(Database::open(&path).unwrap());
        let first = schema(&path);
        drop(Database::open(&path).unwrap());
        assert_eq!(schema(&path), first);
    }

    #[test]
    fn heif_files_without_a_camera_are_read_again_once() {
        let (db, folder_id, folder) = library("heif-exif");
        for (name, camera) in [
            ("a.heic", ""),
            ("b.HIF", ""),
            ("c.heic", "Apple iPhone 15"),
            ("d.jpg", ""),
        ] {
            db.conn
                .execute(
                    "INSERT INTO photos(folder_id, path, filename, camera, indexed_version) VALUES (?1, ?2, ?3, ?4, 2)",
                    params![folder_id, folder_path(&folder, name), name, camera],
                )
                .unwrap();
        }
        db.migrate().unwrap();
        let versions: Vec<(String, i64)> = db.map_rows(
            "SELECT filename, indexed_version FROM photos ORDER BY filename",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        );
        assert_eq!(
            versions,
            vec![
                ("a.heic".into(), 0),
                ("b.HIF".into(), 0),
                ("c.heic".into(), INDEX_VERSION),
                ("d.jpg".into(), INDEX_VERSION)
            ]
        );
    }

    #[test]
    fn unreadable_files_are_remembered_until_a_complete_scan_drops_them() {
        let (db, folder_id, folder) = library("unreadable");
        let item = |name: &str, is_folder: bool| Unreadable {
            path: folder_path(&folder, name),
            reason: "broken".into(),
            folder: is_folder,
            bytes: 5,
            modified_at: 9,
        };
        let (bad, dir) = (item("bad.jpg", false), item("locked", true));
        db.store_unreadable(
            folder_id,
            &[bad.clone(), dir.clone()],
            true,
            &HashSet::new(),
        );
        assert_eq!(
            db.unreadable(),
            vec![(folder_id, bad.clone()), (folder_id, dir.clone())]
        );
        let snapshot = db.unreadable_snapshot(folder_id);
        assert_eq!(snapshot.len(), 1, "folders are listed again on every scan");
        assert_eq!(snapshot[&bad.path], bad);

        let old = unix_now() - (UNREADABLE_RETRY_DAYS + 1) * 86_400;
        db.conn
            .execute("UPDATE unreadable SET checked_at=?1", [old])
            .unwrap();
        let remembered: HashSet<String> = [bad.path.clone()].into();
        db.store_unreadable(folder_id, std::slice::from_ref(&bad), false, &remembered);
        assert!(
            db.unreadable_snapshot(folder_id).is_empty(),
            "a skipped file keeps its check time, so it is tried again"
        );
        assert_eq!(db.unreadable().len(), 2, "a partial scan only adds");

        db.store_unreadable(folder_id, std::slice::from_ref(&bad), true, &HashSet::new());
        assert_eq!(db.unreadable(), vec![(folder_id, bad.clone())]);
        db.forget_unreadable(&[bad.path]);
        assert!(db.unreadable().is_empty());
    }

    #[test]
    fn search_matches_every_word_against_names_albums_and_dates() {
        let (db, folder_id, folder) = library("search");
        let mut garden = record(folder_id, &folder.join("Garden trip"), "IMG_1.jpg", 1);
        let mut later = record(folder_id, &folder.join("Garden trip"), "IMG_2.jpg", 1);
        let home = record(folder_id, &folder, "home.jpg", 1);
        let (start, _) = date_range("2019-05-17").unwrap();
        garden.photo.taken_at = start + 3600;
        later.photo.taken_at = date_range("2020").unwrap().0 + 3600;
        let ids = db.write_batch(&[garden, later, home]).unwrap().ids;
        let album = db.create_album("Temples").unwrap();
        db.add_to_album(album, &[ids[2]]);
        db.set_caption(ids[1], "Snow day");

        let found = |query: &str| -> Vec<i64> {
            let mut ids: Vec<i64> = db
                .search(query, Sort::Name, false)
                .iter()
                .map(|photo| photo.id)
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(found("garden"), [ids[0], ids[1]]);
        assert_eq!(found("garden 2019"), [ids[0]]);
        assert_eq!(found("2019-05"), [ids[0]]);
        assert_eq!(found("2019/5/17"), [ids[0]]);
        assert!(found("2019-05-18").is_empty());
        assert_eq!(found("temples"), [ids[2]]);
        assert_eq!(found("snow"), [ids[1]]);
        assert!(
            found("search").is_empty(),
            "the library folder's own name doesn't match every photo"
        );
        assert_eq!(found("testcam").len(), 3);
    }

    #[test]
    fn search_words_narrow_by_type_place_edit_star_lens_and_focal_length() {
        let (db, folder_id, folder) = library("search-words");
        let mut wide = record(folder_id, &folder, "wide.JPEG", 1);
        wide.photo.lens = "FE 16-35mm F4".into();
        wide.photo.focal_mm = 16.0;
        let mut tele = record(folder_id, &folder, "tele.nef", 1);
        tele.photo.lens = "70-200mm".into();
        tele.photo.focal_mm = 200.0;
        tele.photo.gps_lat = None;
        tele.photo.gps_lon = None;
        let mut clip = record(folder_id, &folder, "clip.mp4", 1);
        clip.photo.camera = "Phone".into();
        let ids = db.write_batch(&[wide, tele, clip]).unwrap().ids;
        db.set_star(ids[1], true);
        db.save_edit_history(ids[0], "[]", 1, 1);

        let found = |query: &str, located: bool| -> Vec<i64> {
            let mut ids: Vec<i64> = db
                .search(query, Sort::Name, located)
                .iter()
                .map(|photo| photo.id)
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(found("type:video", false), [ids[2]]);
        assert_eq!(found("type:photo", false), [ids[0], ids[1]]);
        assert_eq!(found("type:jpg", false), [ids[0]], "jpg also finds .jpeg");
        assert_eq!(found("type:raw", false), [ids[1]]);
        assert!(
            found("type:cr2", false).is_empty(),
            "one RAW format is only that format"
        );
        assert_eq!(found("gps:no", false), [ids[1]]);
        assert_eq!(found("gps:yes", false), [ids[0], ids[2]]);
        assert_eq!(found("is:edited", false), [ids[0]]);
        assert_eq!(
            found("is:unedited", false).len(),
            3,
            "the window narrows unedited photos with edited_filter"
        );
        assert_eq!(edited_filter("beach is:unedited"), Some(false));
        assert_eq!(edited_filter("beach"), None);
        assert_eq!(found("is:starred", false), [ids[1]]);
        assert_eq!(found("camera:phone", false), [ids[2]]);
        assert_eq!(found("lens:16-35", false), [ids[0]]);
        assert_eq!(found("focal:16mm", false), [ids[0]]);
        assert_eq!(found("focal:100-", false), [ids[1]]);
        assert_eq!(found("focal:10-50", false), [ids[0]]);
        assert_eq!(
            found("type:photo", true),
            [ids[0]],
            "the map leaves out photos without a place"
        );
        assert_eq!(
            search_terms("type:nothing"),
            [Term::Text("type:nothing".into())]
        );
    }

    #[test]
    fn search_words_leave_out_words_and_narrow_by_pixel_size() {
        let (db, folder_id, folder) = library("search-not");
        let mut big = record(folder_id, &folder, "beach.jpg", 1);
        (big.photo.width, big.photo.height) = (6000, 4000);
        let mut small = record(folder_id, &folder, "beach.mp4", 1);
        (small.photo.width, small.photo.height) = (1920, 1080);
        let mut city = record(folder_id, &folder, "city.jpg", 1);
        (city.photo.width, city.photo.height) = (4032, 3024);
        let mut unknown = record(folder_id, &folder, "unknown.jpg", 1);
        (unknown.photo.width, unknown.photo.height) = (0, 0);
        let ids = db.write_batch(&[big, small, city, unknown]).unwrap().ids;
        db.save_edit_history(ids[0], "[]", 1, 1);

        let found = |query: &str| -> Vec<i64> {
            let mut ids: Vec<i64> = db
                .search(query, Sort::Name, false)
                .iter()
                .map(|photo| photo.id)
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(found("-beach"), [ids[2], ids[3]]);
        assert_eq!(found("beach -type:video"), [ids[0]]);
        assert_eq!(found("beach -mp4"), [ids[0]]);
        assert_eq!(found("mp:24"), [ids[0]]);
        assert_eq!(found("mp:12"), [ids[2]]);
        assert_eq!(found("mp:10-"), [ids[0], ids[2]]);
        assert_eq!(found("mp:-3mp"), [ids[1]]);
        assert!(
            !found("mp:0-").contains(&ids[3]),
            "an unknown size matches no size"
        );
        assert_eq!(found("-mp:10-"), [ids[1], ids[3]]);
        assert_eq!(
            found("-is:edited").len(),
            4,
            "the window narrows unedited photos with edited_filter"
        );
        assert_eq!(edited_filter("-is:edited"), Some(false));
        assert_eq!(search_terms("-"), [Term::Text("-".into())]);
        assert_eq!(search_terms("-is:starred"), [Term::Starred(false)]);
        assert_eq!(search_terms("mp:big"), [Term::Text("mp:big".into())]);
    }

    #[test]
    fn dates_in_searches_cover_a_year_month_or_day() {
        let span = |word: &str| date_range(word).map(|(start, end)| (end - start) / 3600);
        assert_eq!(span("2020"), Some(366 * 24));
        assert!(matches!(span("2019-02"), Some(671..=673)));
        assert!(matches!(span("2019.5.17"), Some(23..=25)));
        assert_eq!(span("2019-13"), None);
        assert_eq!(span("19-05"), None);
        assert_eq!(span("IMG_2019"), None);
        assert_eq!(
            search_terms("temple  2019"),
            [
                Term::Text("temple".into()),
                Term::Dates(date_range("2019").unwrap().0, date_range("2019").unwrap().1)
            ]
        );
    }

    #[test]
    fn relative_dates_count_from_today_with_weeks_from_monday() {
        // A Wednesday.
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
        let days = |word: &str| {
            relative_dates(word, today).map(|(start, end)| {
                let day = |at: i64| {
                    chrono::DateTime::from_timestamp(at, 0)
                        .unwrap()
                        .with_timezone(&chrono::Local)
                        .date_naive()
                        .to_string()
                };
                (day(start), day(end))
            })
        };
        let pair = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(days("today"), pair("2026-12-16", "2026-12-17"));
        assert_eq!(days("yesterday"), pair("2026-12-15", "2026-12-16"));
        assert_eq!(days("this-week"), pair("2026-12-14", "2026-12-21"));
        assert_eq!(days("last_week"), pair("2026-12-07", "2026-12-14"));
        assert_eq!(days("thismonth"), pair("2026-12-01", "2027-01-01"));
        assert_eq!(days("last-month"), pair("2026-11-01", "2026-12-01"));
        assert_eq!(days("this-year"), pair("2026-01-01", "2027-01-01"));
        assert_eq!(days("last-year"), pair("2025-01-01", "2026-01-01"));
        assert_eq!(days("someday"), None);
        assert!(matches!(
            search_terms("date:2019-05")[..],
            [Term::Dates(..)]
        ));
        assert_eq!(search_terms("date:soon"), [Term::Text("date:soon".into())]);
    }

    #[test]
    fn sizes_in_searches_take_units_ranges_and_comparisons() {
        const MB: u64 = 1024 * 1024;
        assert_eq!(byte_range("20mb"), Some((MB * 39 / 2, MB * 41 / 2)));
        assert_eq!(byte_range("20"), byte_range("20mb"));
        assert_eq!(byte_range("5-10mb"), Some((5 * MB, 10 * MB)));
        assert_eq!(byte_range("500kb-2mb"), Some((500 * 1024, 2 * MB)));
        assert_eq!(byte_range("1gb-"), Some((1024 * MB, u64::MAX)));
        assert_eq!(byte_range("-500kb"), Some((0, 500 * 1024)));
        assert_eq!(byte_range(">20mb"), Some((20 * MB + 1, u64::MAX)));
        assert_eq!(byte_range(">=20mb"), Some((20 * MB, u64::MAX)));
        assert_eq!(byte_range("<20mb"), Some((0, 20 * MB - 1)));
        assert_eq!(byte_range("<=1g"), Some((0, 1024 * MB)));
        assert_eq!(byte_range("big"), None);
        assert_eq!(byte_range("-"), None);
        assert_eq!(byte_range("5tb"), None);

        let (db, folder_id, folder) = library("search-size");
        let mut large = record(folder_id, &folder, "large.jpg", 1);
        large.photo.bytes = 30 * MB;
        let mut small = record(folder_id, &folder, "small.jpg", 1);
        small.photo.bytes = 200 * 1024;
        let ids = db.write_batch(&[large, small]).unwrap().ids;
        let found = |query: &str| -> Vec<i64> {
            db.search(query, Sort::Name, false)
                .iter()
                .map(|photo| photo.id)
                .collect()
        };
        assert_eq!(found("size:>20mb"), [ids[0]]);
        assert_eq!(found("size:-1mb"), [ids[1]]);
        assert_eq!(found("-size:>20mb"), [ids[1]]);
    }

    pub(super) fn folder_path(folder: &Path, name: &str) -> String {
        folder.join(name).to_string_lossy().into_owned()
    }
}
