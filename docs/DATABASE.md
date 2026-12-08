# The library database

Picasso keeps its library in one SQLite file, `picasso.db`, in the app data directory ([README → Storage locations](../README.md#storage-locations)). This page describes what is in it, how its layout is versioned, and how an older library is brought up to date. The code is `src/db.rs`.

The photos themselves are never in the database. It holds what Picasso learned from them and what you added: stars, captions, albums, edits, places, and the list of folders.

## Files

| File | Where | What | Safe to delete |
| --- | --- | --- | --- |
| `picasso.db` (with `-wal` and `-shm` while open) | data directory | The library | No: stars, captions, albums, edits, and folders are only here |
| `backups/picasso-YYYYMMDD-HHMMSS.db` | data directory | Weekly and manual backups of `picasso.db`, the five newest | Yes, but they are your way back |
| `picasso-damaged-YYYYMMDD-HHMMSS.db` | data directory | A library that couldn't be opened, kept aside by the recovery window | Once you no longer need it |
| `track-recovery.json` | data directory | Unsaved edits of the open GPS track, kept a few seconds after each change and removed once saved or discarded; offered back at the next start after a quit or a crash | Yes: the edits are lost |
| `settings.json` | settings folder | Choices in **Settings** (language, theme, map, export, updates) and the ten most recent searches | Yes: everything goes back to defaults |
| `thumbs.db` | cache directory | Thumbnails, and the thumbnails of edited photos | Yes: made again |
| `hashes.db` | cache directory | File hashes of the last duplicate search | Yes: computed again |
| `tiles/` | cache directory | Downloaded map and terrain tiles | Yes: downloaded again |
| `places/` | cache directory | Place names looked up online for Trip Places, one file per rounded position and language | Yes: looked up again when asked |
| `story-videos/` | cache directory | Video clips made for Story exports and publishing, up to 4 GB, least recently used removed first | Yes: made again |
| `story-preview/` | cache directory | The latest browser preview of each Story | Yes: made again on the next Preview |
| `.picasso-geotags.json` | each photo folder you geotagged | Places set by **Geotag from GPS track**, beside the photos | Then the places stay only in the library |
| `.picasso-renames.json` | each photo folder you renamed files in | The old and new names of the last 50 renamings by **Rename files…**, newest last, removed once all are undone | Yes: **Undo** can no longer put the names back |

Picasso also reads the `.picasa.ini` files Picasa left in photo folders, for stars, captions, and rotations, and never writes them.

## Tables

| Table | One row per | Notes |
| --- | --- | --- |
| `folders` | Folder you added | `scan_pending` is 1 until a scan of it reaches the end, so an interrupted scan resumes on the next start. |
| `photos` | Photo or video found in those folders | What the scan read from the file (`width`, `height`, `bytes`, `taken_at`, `modified_at`, `camera`, `lens`, `focal_mm`, `gps_lat`, `gps_lon`, `duration`) and what you set (`starred`, `caption`, `rotation`, `pin_lat`, `pin_lon`, and `taken_at` with `date_set` = 1). `file_taken_at` keeps the file's own date when you change it. `indexed_version` is the `INDEX_VERSION` that read the row; a lower one is read again on the next scan. |
| `albums`, `album_photos` | Album, and photo in an album | |
| `edits` | Edited photo | `steps` is the edit history as JSON, `applied` how many of them are in effect, so Undo and Redo survive a restart. |
| `photo_archive` | Photo that left the library in the last 90 days | Its stars, caption, rotation, place, date, albums, and edits as JSON, keyed by path, size, modification time, and date taken, so they come back if the file does. |
| `unreadable` | File or folder a scan couldn't read | With the reason. A file is tried again when it changes, after 7 days, or when `indexed_version` is below `DECODER_VERSION`, which goes up when the decoders learn a new kind of file. |
| `excluded` | Folder left out of scanning | |
| `tracks` | GPX or KML file | `points` is the track in the compact form of `Track::encode`. |
| `dir_stamps` | Subfolder of an added folder that its last complete scan walked | `modified_ns` is the subfolder's modification time in nanoseconds, or -1 when the next check has to list it again: it changed moments before that scan, couldn't be listed in full, or holds a file that couldn't be read. Kept only on file systems that update folder times (not FAT or exFAT). The check at each start passes over a subfolder whose time is unchanged, counting the photos and tracks known there as found, and goes on to the subfolders stored under it. |
| `settings` | Value kept with the library | `user_presets` (your edit presets), `side_panel`, `viewer_info`, and `seeded` (the Pictures folder was added on the first start). Settings of older versions that now live in `settings.json` are read from here once. |
| `id_floor` | | The highest photo id ever used, kept by a trigger, so an id is never given to another photo and nothing cached under it is shown for the wrong one. |
| `media_refs` | Photo a Trip or Story uses | Its catalog row in `photo_id` while it is in the library, emptied when the row goes, and the path, file name, size, modification time, and file date to find it again; `unlinked_at` is when the row went. Kept as long as anything uses it, past the 90 days of `photo_archive`. Triggers keep the hints current. `clock_kind`, `clock`, `clock_offset`, and `clock_utc` hold what the file says about when it was taken, read for `clock_read_for`, the file's modification time then. |
| `trips` | Trip | Title, description, destination, optional `first_day` and `last_day` (`YYYY-MM-DD`), `zone` (a named zone such as `Asia/Taipei`, or an offset such as `+08:00`), `trip_time` (cameras without a recorded offset were set to Trip time), `cover_ref`, and `archived`. |
| `trip_days` | Day of a Trip | `position` orders them; `day` is an optional date, and several Days may share one. A Day never moves to another Trip. |
| `trip_media` | Photo or video in a Trip | `position` is the order they joined; `day_id` is a Day of the same Trip, which triggers enforce, with `day_position` its order there and `day_source` who chose it (0 none, 1 suggested, 2 the user). `review` says why Suggest days couldn't place it (0 nothing to review), until the user does. `place_id` is a Place of the same Trip with `place_source` who chose it (0 none, 1 suggested, 2 the user). |
| `trip_places` | Place of a Trip | `position` orders them; `name`, `local_name` (the name in the local language) and `notes` are the user's; `lat` and `lon` are checked to lie on Earth. `kept` is 1 once the user named or moved one, and Suggest places then leaves it and its members. Deleting a Place leaves its members in the Trip at no Place. |
| `trip_resources` | Document, link, note, or track file kept with a Trip | `kind` is `document`, `link`, `note`, or `track`; `reference` is the file's path or the web address (empty for a note); `title` and `notes` are the user's. `publish` is 0 until the user allows that one resource to be published; nothing else sets it. Files are referred to, never copied. Deleted with their Trip. |
| `trip_tracks` | GPS track linked to a Trip | `track_id` while the track is in the library; the path and name stay when it goes. |
| `publish_sites` | WordPress site connected in Settings → Publishing | Its label, address, API root, the addresses WordPress gives itself and its pages (where its editor opens and what posts link to), user name, the account's display name, whether it may upload, edit posts, and publish, and when it was last checked. The Application Password is never here: `secret_ref` names where it is kept in the system's credential store. One row per site address and user name. |
| `publish_media` | Photo uploaded to a site | The site, the SHA-256 of the uploaded bytes, the upload size, and the media ID and URL WordPress gave it, so the same bytes are not sent twice. A row is removed when the site no longer has the upload. Also what the site made of each upload: its width, height and type, and the address of each smaller size it made. |
| `publications` | A Story saved to a site | The Story, the site, the post ID, the status last seen there, the upload size, the Story revision sent, and when; a digest of the title, excerpt, content and featured image as the site kept them after the save, and whether the post was since found edited there. One post per Story and site (key `main`), or, for a Story published by Day, its index (`index`) and a post per Day (`day:` and the Day heading block's id); kept when a site is disconnected. Kept when the Story is archived or deleted, as the post stays on the site; Story IDs are never reused, so no other Story takes it up. |
| `publication_terms` | The categories and tags chosen for a Story's post on a site | The Story, the site, the taxonomy (`category` or `post_tag`), the term ID, and its name as the site gave it. None of a kind leaves the post's own as they are. |
| `publication_media` | The site's media a Story's posts use | The Story, the site and each media ID its post, or its index and Day posts, used at the last confirmed save: photos, videos, cover and route maps. Replaced on each save. An upload Picasso made that no Story's post on the site uses any more is offered for deletion and deleted there only when the person asks; its `publish_media` rows go with it. |
| `publication_places` | What a Story's posts on a site show of where it went | The Story, the site, whether its Places go on the post's map, whether to about 1 km, the Places left out (their IDs, separated by commas), and whether its posts link to the Trip's Journey. Nothing is sent unless `places` or `journey` is 1. |
| `publish_journeys` | The Journey page made for a Trip on a site | The Trip, the site and the post ID WordPress gave it, so the next save updates it rather than making another. |
| `publish_log` | Each publishing job, from when it starts | The Story, the site, when it started and ended (or when its last upload landed), how it ended (such as `saved`, `published`, `cancelled`, or the kind of site failure; `running` until it ends, and still so when Picasso stopped first), the post, photos uploaded and reused, the size and the Story revision. Nothing secret. The newest 1,000 are kept. |
| `publish_pending` | A draft about to be made whose making the site hasn't confirmed | The Story, the site, and from when; a draft with the Story's title made since is looked for before another is made. Removed once the site confirms the draft. |
| `stories`, `story_blocks`, `story_media` | Story, its blocks, and the photos in them | `revision` goes up with each save, so a stale editor can't overwrite; `finished` is 0 while it is a draft. `introduction` and `conclusion` are optional text before and after the blocks, empty for none. `cover_crop` is the part of the cover shown, as `left,top,right,bottom` in ten-thousandths of the photo as edited, empty for the whole photo. `first_date` and `last_date` (`YYYY-MM-DD`, earlier first) are the dates the Story is about, both NULL for the whole Trip. Each block has a `uid` that stays through saves, a `kind`, and a JSON `payload` in the layout of its `version`; a block from a newer Picasso is kept unchanged. Each photo in a block has its own caption and alt text. |

Indexes cover the orders and lookups the window uses: by folder, by date taken and name (the default order), by name, by size (duplicates), by star, and album membership.

## Versions

`PRAGMA user_version` holds the layout version, `SCHEMA_VERSION` in `src/db.rs`.

| Version | Picasso | Change |
| --- | --- | --- |
| 0 | up to 0.9.4 | Libraries made before the version was kept. They are recognized by their tables and columns and upgraded in place. |
| 1 | 0.9.5 | The version is kept. |
| 2 | 0.9.6 | Trips and Stories: `media_refs`, `trips`, `trip_days`, `trip_media`, `trip_tracks`, `trip_places`, `trip_resources`, `stories`, `story_blocks`, `story_media` ([TRAVEL.md](TRAVEL.md)); subfolder times for the launch check: `dir_stamps`; WordPress: `publish_sites`, `publish_media`, `publications`, `publication_terms`, `publish_pending`, `publish_log`, `publication_media`, `publication_places`, `publish_journeys`. |

## How a library is upgraded

Opening a library runs `Database::migrate` before anything else:

1. It takes the write lock and starts one transaction.
2. It creates the tables and indexes that are missing, adds the columns that are missing (each with a default, so existing rows stay valid), and drops the tables of removed features (`faces`, `people`). Every step checks what is there first, so running it again changes nothing.
3. It sets `user_version` to `SCHEMA_VERSION`, unless the library is from a newer Picasso.
4. It commits.

A step that fails, or a crash or power loss before the commit, rolls everything back: the library is left exactly as it was and can be opened by the version that made it. If the library can't be opened at all, Picasso shows a recovery window instead of starting ([README → Backups and recovery](../README.md#backups-and-recovery)).

A library from a newer Picasso opens too, and keeps its number. Changes to the layout only ever add tables and columns, which an older build ignores, so a library can go back and forth between versions.

### Changing the layout

- Add tables with `CREATE TABLE IF NOT EXISTS` and columns with `ensure_column`, giving every new column a default. Never rename or remove a column, and never change what an existing one means: an older Picasso still reads it.
- Data that has to be converted goes in `upgrade()` as an `UPDATE` that does nothing when run twice.
- Raise `SCHEMA_VERSION`, add a row to the table above, and add a test beside `upgrades_an_older_library` that starts from the previous layout.
- When the scanner reads something new from files, raise `INDEX_VERSION` instead, so existing rows are read again on the next scan, and keep `DECODER_VERSION` at least as high.
- When the decoders learn to read files they refused, raise `DECODER_VERSION`, so only the files that failed are tried again.

The tests in `src/db.rs` and `src/db/trips.rs` cover an upgrade from version 1, an upgrade from an old layout, one that fails halfway (the library is unchanged and its version stays 0, or 1 for a failed upgrade to version 2), that every table and column of version 1 keeps its type and default so an older Picasso still reads it, opening a library twice, and opening one from a newer version.
