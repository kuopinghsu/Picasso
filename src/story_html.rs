//! A Story as a web page: one self-contained HTML file with its styles
//! inline and its photos beside it, used for the preview and for export.
//! Photos are rendered through the edit pipeline; originals are never copied.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ring::digest;

use crate::edit::Settings;
use crate::inline;
use crate::trip::{Block, MediaUse, Story, StoryBlock};

/// How the page's photos are made. Its layout is [`Profile::VERSION`] in
/// the manifest; a change to what it means raises that number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    /// Longest side, in pixels; smaller photos are not enlarged.
    pub edge: u32,
    pub quality: u8,
}

impl Profile {
    pub const VERSION: u32 = 1;
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            edge: 1600,
            quality: 85,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    /// `index.html`, readable in any browser.
    #[default]
    Html,
    /// `story.md`, for blogs and notes that take Markdown.
    Markdown,
}

/// A photo written beside the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebImage {
    /// Relative to the page, named after the rendered bytes.
    pub file: String,
    pub width: u32,
    pub height: u32,
}

/// A Video block's part written beside the page, with the frame it starts
/// on to show until it plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebVideo {
    /// Relative to the page, named after where it was made from.
    pub file: String,
    pub poster: WebImage,
}

/// The words the page needs in the reader's language.
pub struct Words {
    pub lang: &'static str,
    pub untitled: String,
    pub unavailable: String,
    pub video_unavailable: String,
    /// The heading of a Travel Guide's list of sections.
    pub contents: String,
    /// The link under a video to its page on YouTube.
    pub watch: String,
}

/// Where a Story photo comes from: its file, edit, and catalog rotation,
/// or `None` while it is unavailable.
pub type Source = Option<(PathBuf, Settings, i32)>;

/// The Story's videos: each one's file and length in seconds as the
/// library knows it (0 when it doesn't), or `None` while it is unavailable;
/// and the folder where their parts made for the web are kept, so the same
/// part is made once.
#[derive(Clone, Debug, Default)]
pub struct Videos {
    pub sources: HashMap<i64, Option<(PathBuf, f64)>>,
    pub cache: Option<PathBuf>,
}

/// Where route maps' tiles come from: the map source chosen in Settings,
/// its key, and the folder the tile cache is in.
#[derive(Clone, Debug)]
pub struct MapTiles {
    pub source: crate::geo::MapSource,
    pub key: String,
    pub cache: PathBuf,
}

/// Photos with a shorter long side than this, before any crop, may look
/// soft across a page.
pub const LOW_RES_EDGE: u32 = 1200;

/// Everything a page of a Story is made from.
pub struct Page<'a> {
    pub story: &'a Story,
    /// The Trip's dates as shown, if wanted.
    pub dates: Option<&'a str>,
    pub blocks: &'a [StoryBlock],
    pub sources: &'a HashMap<i64, Source>,
    pub words: &'a Words,
    /// Tiles for the route maps; without them a route is drawn on its own.
    pub map: Option<&'a MapTiles>,
    /// Each Route block's elevation, by its uid, drawn in its map's corner.
    pub profiles: &'a HashMap<String, crate::elevation::Profile>,
    pub videos: &'a Videos,
}

/// How far a page's photos and videos are, shared with the thread making
/// them, and a way to stop it.
#[derive(Debug, Default)]
pub struct Progress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    /// How far the video being made is, in percent plus one; 0 while none is.
    pub converting: AtomicUsize,
    /// A video is being sent to a site.
    pub sending: AtomicBool,
    /// A publishing job has rendered its photos and is sending them; `done`
    /// and `total` then count what is sent, not what is rendered.
    pub uploading: AtomicBool,
    pub cancel: AtomicBool,
}

/// What to look at before exporting a Story.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Preflight {
    /// Nothing to export.
    pub empty: bool,
    /// Photos not in the library now, or whose file is gone. They are shown
    /// as unavailable only if the user says so.
    pub missing: usize,
    /// Photos whose file is there but can't be read as a photo. Like
    /// missing ones, they are shown as unavailable only if the user says so.
    pub unreadable: usize,
    /// Photos without a description for people who can't see them.
    pub no_alt: usize,
    /// Blocks from a newer Picasso, which can't be exported.
    pub unknown: usize,
    /// Photos smaller than [`LOW_RES_EDGE`] on their long side, which may
    /// look soft at the page's width. Only a warning.
    pub low_res: usize,
    /// The Story has no cover. Only a warning: the page starts with its title.
    pub no_cover: bool,
    /// YouTube video blocks without a YouTube video's address, which show
    /// only their caption. Only a warning.
    pub not_youtube: usize,
    /// Videos there to export that can't be made for the web without
    /// FFmpeg. Like missing photos, they are shown as unavailable only if
    /// the user says so.
    pub no_ffmpeg: usize,
    /// The first block with each of those, to show it: missing, no
    /// description, newer, unreadable, low resolution, not YouTube's, no
    /// FFmpeg.
    pub first: [Option<usize>; 7],
    /// Photos that will be rendered, for the size of the export.
    pub photos: usize,
    /// Video blocks whose part will be made, each with a poster among `photos`.
    pub videos: usize,
    /// How long the parts of the videos that will be made are, in all, in
    /// milliseconds, for the size of the export.
    pub video_ms: u64,
}

impl Preflight {
    /// Whether export must wait for the user to decide.
    pub fn blocked(&self, skip_missing: bool) -> bool {
        self.empty || (self.missing + self.unreadable + self.no_ffmpeg > 0 && !skip_missing)
    }
}

/// Checks a Story before it is exported. Reads whether files exist and
/// the head of each, not the whole photo.
pub fn preflight(page: &Page) -> Preflight {
    let mut check = Preflight {
        empty: page.blocks.is_empty(),
        no_cover: page.story.cover.is_none(),
        ..Preflight::default()
    };
    // Some(true) readable, Some(false) there but unreadable, None missing;
    // with the long side of the readable ones.
    let mut long_side: HashMap<i64, u32> = HashMap::new();
    let state: HashMap<i64, Option<bool>> = page
        .sources
        .iter()
        .map(|(&media_id, source)| {
            let state = match source {
                Some((path, _, _)) if path.is_file() => match crate::image_io::probe(path, 0) {
                    Ok(probe) => {
                        long_side.insert(media_id, probe.width.max(probe.height));
                        Some(true)
                    }
                    Err(_) => Some(false),
                },
                _ => None,
            };
            (media_id, state)
        })
        .collect();
    check.photos = state.values().filter(|state| **state == Some(true)).count();
    let available = |media_id: i64| state.get(&media_id).copied().flatten();
    match page.story.cover.map(available) {
        Some(None) => check.missing += 1,
        Some(Some(false)) => check.unreadable += 1,
        _ => {}
    }
    for (index, block) in page.blocks.iter().enumerate() {
        if matches!(block.block, Block::Unknown { .. }) {
            check.unknown += 1;
            check.first[2].get_or_insert(index);
            continue;
        }
        if let Block::YouTube { url, .. } = &block.block {
            if crate::trip::youtube(url).is_none() {
                check.not_youtube += 1;
                check.first[5].get_or_insert(index);
            }
        }
        if let Block::Video { media, start, end } = &block.block {
            match page.videos.sources.get(&media.media_id) {
                Some(Some((path, duration))) if path.is_file() => {
                    if crate::video::makes_web_video() {
                        check.photos += 1;
                        check.videos += 1;
                        let (from, to) = crate::trip::clip_range(*start, *end, *duration);
                        check.video_ms += ((to - from) * 1000.0) as u64;
                    } else {
                        check.no_ffmpeg += 1;
                        check.first[6].get_or_insert(index);
                    }
                }
                _ => {
                    check.missing += 1;
                    check.first[0].get_or_insert(index);
                }
            }
            continue;
        }
        for media in block.block.media() {
            let readable = available(media.media_id);
            if readable.is_none() {
                check.missing += 1;
                check.first[0].get_or_insert(index);
            } else if readable == Some(false) {
                check.unreadable += 1;
                check.first[3].get_or_insert(index);
            } else {
                if media.alt.trim().is_empty() {
                    check.no_alt += 1;
                    check.first[1].get_or_insert(index);
                }
                if long_side
                    .get(&media.media_id)
                    .is_some_and(|&side| side > 0 && side < LOW_RES_EDGE)
                {
                    check.low_res += 1;
                    check.first[4].get_or_insert(index);
                }
            }
        }
    }
    check
}

/// What making a page found: how many photos couldn't be shown, and how
/// many blocks this build can't show.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub missing: usize,
    pub unknown: usize,
}

/// Writes the Story in `folder` as `format`, with its photos in
/// `folder/images`, counting them in `progress`. Returns the page's file,
/// or `Err` with the reason, also when `progress` was cancelled.
pub fn write_story(
    folder: &Path,
    format: Format,
    profile: Profile,
    input: &Page,
    progress: &Progress,
) -> Result<(PathBuf, Outcome), String> {
    let Page {
        story,
        dates,
        blocks,
        sources,
        words,
        map,
        profiles,
        videos,
    } = *input;
    let images_dir = folder.join("images");
    std::fs::create_dir_all(&images_dir).map_err(|err| err.to_string())?;
    let mut images = HashMap::new();
    let mut order: Vec<(i64, &Source)> = sources.iter().map(|(id, source)| (*id, source)).collect();
    // A cropped cover is a picture of its own, beside the photo uncropped.
    if let (Some(key), Some(media)) = (story.cover_key().filter(|key| *key < 0), story.cover) {
        order.push((key, sources.get(&media).unwrap_or(&None)));
    }
    order.sort_by_key(|(id, _)| *id);
    // Each part of a video once, however many blocks show it.
    let mut parts: Vec<(i64, u32, u32)> = Vec::new();
    for block in blocks {
        if let Block::Video { media, start, end } = &block.block {
            if !parts.contains(&(media.media_id, *start, *end)) {
                parts.push((media.media_id, *start, *end));
            }
        }
    }
    progress
        .total
        .store(order.len() + parts.len(), Ordering::Relaxed);
    // Every file as it is before any is read, whichever is rendered first.
    let before: HashMap<i64, Stamp> = order
        .iter()
        .filter_map(|(media_id, source)| Some((*media_id, stamp(&source.as_ref()?.0))))
        .collect();
    let made = crate::image_io::render_all(&order, |&(media_id, source)| {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.to_string());
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
        let Some((path, settings, rotation)) = source else {
            return Ok(None);
        };
        // A photo that can't be read is shown as unavailable, never left out.
        let Ok(rgba) = crate::edit::render_edited(path, settings, *rotation, Some(profile.edge))
        else {
            return Ok(None);
        };
        let rgba = if media_id < 0 {
            crop_cover(&rgba, story.cover_crop)
        } else {
            rgba
        };
        let bytes = crate::image_io::encode_jpeg(&rgba, profile.quality.clamp(1, 100))?;
        let file = format!("images/{}.jpg", key(&bytes));
        crate::image_io::write_whole(&folder.join(&file), &bytes)?;
        Ok(Some((
            media_id,
            path,
            WebImage {
                file,
                width: rgba.width(),
                height: rgba.height(),
            },
        )))
    })?;
    let mut read = Vec::new();
    for (media_id, path, image) in made.into_iter().flatten() {
        if media_id > 0 {
            read.push((media_id, path, before.get(&media_id).copied().flatten()));
        }
        images.insert(media_id, image);
    }
    // Each route on its map, as a picture like the photos.
    let mut maps = HashMap::new();
    for block in blocks {
        let Block::Route { route, .. } = &block.block else {
            continue;
        };
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        let Some(rgba) = map
            .and_then(|tiles| route_map(route, tiles, profiles.get(&block.uid).map(Vec::as_slice)))
        else {
            continue;
        };
        let bytes = crate::image_io::encode_jpeg(&rgba, profile.quality.clamp(1, 100))?;
        let file = format!("images/{}.jpg", key(&bytes));
        crate::image_io::write_whole(&folder.join(&file), &bytes)?;
        let credit = map.map_or("", |tiles| tiles.source.attribution());
        maps.insert(
            block.uid.clone(),
            RouteImage {
                image: WebImage {
                    file,
                    width: rgba.width(),
                    height: rgba.height(),
                },
                credit,
            },
        );
    }
    // Each video's part for the web, starting on its poster. One that
    // can't be made is shown as unavailable, like a photo.
    let mut made_parts = HashMap::new();
    let mut read_videos = Vec::new();
    for &(media_id, start, end) in &parts {
        if progress.cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        if let Some(Some((path, duration))) = videos.sources.get(&media_id) {
            let before = stamp(path);
            progress.converting.store(1, Ordering::Relaxed);
            let done = |part: f64| {
                progress
                    .converting
                    .store(1 + (part * 100.0) as usize, Ordering::Relaxed)
            };
            let made = web_video_file(
                folder,
                videos.cache.as_deref(),
                path,
                (start, end, *duration),
                profile,
                &progress.cancel,
                &done,
            );
            progress.converting.store(0, Ordering::Relaxed);
            if progress.cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            if let Ok(video) = made {
                read_videos.push(serde_json::json!({ "media": media_id, "start": start, "end": end, "file": video.file, "poster": video.poster.file, "source": stamp_json(before) }));
                read.push((media_id, path, before));
                made_parts.insert((media_id, start, end), video);
            }
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    let clips: HashMap<String, WebVideo> = blocks
        .iter()
        .filter_map(|block| match &block.block {
            Block::Video { media, start, end } => Some((
                block.uid.clone(),
                made_parts.get(&(media.media_id, *start, *end))?.clone(),
            )),
            _ => None,
        })
        .collect();
    // The page is what the files were when read: one replaced or changed
    // meanwhile stops it, rather than mixing two versions.
    if read.iter().any(|(_, path, before)| stamp(path) != *before) {
        return Err(SOURCE_CHANGED.into());
    }
    let (text, outcome, name) = match format {
        Format::Html => {
            let (html, outcome) = page(story, dates, blocks, &images, &maps, &clips, words);
            (html, outcome, "index.html")
        }
        Format::Markdown => {
            let (markdown, outcome) = markdown(story, dates, blocks, &images, &maps, &clips, words);
            (markdown, outcome, "story.md")
        }
    };
    let index = folder.join(name);
    crate::image_io::write_whole(&index, text.as_bytes())?;
    let manifest = manifest(story, format, profile, &read, &images, read_videos);
    crate::image_io::write_whole(&folder.join("manifest.json"), manifest.as_bytes())?;
    Ok((index, outcome))
}

/// The size and modification time of a source file, to notice a change.
type Stamp = Option<(u64, std::time::SystemTime)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// What a page is made from, as a key: the Story's words and settings, its
/// blocks, the dates shown, and each photo's file, edit and rotation with
/// the file's size and modification time. Saving the Story unchanged keeps
/// the key; any change that would show on the page changes it.
pub fn content_key(page: &Page) -> String {
    let story = Story {
        revision: 0,
        updated_at: 0,
        archived: false,
        finished: false,
        ..page.story.clone()
    };
    let mut sources: Vec<_> = page.sources.iter().collect();
    sources.sort_by_key(|(media_id, _)| **media_id);
    let photos: Vec<String> = sources
        .into_iter()
        .map(|(media_id, source)| match source {
            Some((path, settings, rotation)) => format!(
                "{media_id}\n{}\n{:?}\n{settings:?}\n{rotation}",
                path.display(),
                stamp(path)
            ),
            None => format!("{media_id}\nunavailable"),
        })
        .collect();
    let mut videos: Vec<_> = page.videos.sources.iter().collect();
    videos.sort_by_key(|(media_id, _)| **media_id);
    let videos: Vec<String> = videos
        .into_iter()
        .map(|(media_id, source)| match source {
            Some((path, duration)) => format!(
                "{media_id}\n{}\n{:?}\n{duration}",
                path.display(),
                stamp(path)
            ),
            None => format!("{media_id}\nunavailable"),
        })
        .collect();
    let words = page.words;
    let what = format!(
        "{story:?}\n{:?}\n{:?}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        page.dates,
        page.blocks,
        words.lang,
        words.untitled,
        words.unavailable,
        words.video_unavailable,
        words.contents,
        photos.join("\n"),
        videos.join("\n")
    );
    crate::upload::hash(what.as_bytes())
}

/// What the page was made from: the Story revision, the profile, and for
/// each photo its media reference, the file it became, and the size and
/// modification time of its source. No paths, names, or camera details.
fn manifest(
    story: &Story,
    format: Format,
    profile: Profile,
    read: &[(i64, &PathBuf, Stamp)],
    images: &HashMap<i64, WebImage>,
    videos: Vec<serde_json::Value>,
) -> String {
    let photos: Vec<_> = read
        .iter()
        .filter_map(|(media_id, _, stamp)| {
            let image = images.get(media_id)?;
            let (bytes, modified) = stamp
                .map(|(bytes, time)| {
                    (
                        bytes,
                        time.duration_since(std::time::UNIX_EPOCH)
                            .map_or(0, |d| d.as_secs()),
                    )
                })
                .unzip();
            Some(serde_json::json!({
                "media": media_id,
                "file": image.file,
                "width": image.width,
                "height": image.height,
                "source_bytes": bytes,
                "source_modified": modified,
            }))
        })
        .collect();
    let videos = (!videos.is_empty()).then_some(videos);
    let manifest = serde_json::json!({
        "manifest": 1,
        "story": story.id,
        "revision": story.revision,
        "format": match format { Format::Html => "html", Format::Markdown => "markdown" },
        "profile": { "version": Profile::VERSION, "edge": profile.edge, "quality": profile.quality, "metadata": "none" },
        "photos": photos,
    });
    let mut manifest = manifest;
    if let Some(videos) = videos {
        manifest["videos"] =
            serde_json::json!({ "version": crate::video::WEB_VIDEO_VERSION, "parts": videos });
    }
    serde_json::to_string_pretty(&manifest).unwrap_or_default()
}

/// A source file's size and modification time, as the manifest has them.
fn stamp_json(stamp: Stamp) -> serde_json::Value {
    let (bytes, modified) = stamp
        .map(|(bytes, time)| {
            (
                bytes,
                time.duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
            )
        })
        .unzip();
    serde_json::json!({ "bytes": bytes, "modified": modified })
}

/// Most the folder of video parts kept to use again takes; the parts used
/// longest ago go first.
const CLIP_CACHE_BYTES: u64 = 4 << 30;
/// A part being made untouched this long was left by a run that stopped.
const HALF_MADE_AGE: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// A name for the part from `start` to `end` milliseconds of the video at
/// `path`, the same while the file, the part, and how it is made are.
pub fn clip_name(path: &Path, start: u32, end: u32) -> String {
    key(format!(
        "{}\n{}\n{:?}\n{start}\n{end}",
        crate::video::WEB_VIDEO_VERSION,
        path.display(),
        stamp(path)
    )
    .as_bytes())
}

/// The part from `start` to `end` milliseconds of the video at `path`,
/// `duration` seconds long, made for the web (see
/// [`crate::video::web_video`]) in `cache`, or found there from before.
/// The cache is then kept within [`CLIP_CACHE_BYTES`].
pub fn clip_file(
    cache: &Path,
    path: &Path,
    (start, end, duration): (u32, u32, f64),
    cancel: &AtomicBool,
    done: &dyn Fn(f64),
) -> Result<PathBuf, String> {
    let file = cache.join(format!("{}.mp4", clip_name(path, start, end)));
    if file.is_file() {
        // Used now, so it is kept longest.
        let _ = std::fs::File::options()
            .write(true)
            .open(&file)
            .and_then(|opened| opened.set_modified(std::time::SystemTime::now()));
        return Ok(file);
    }
    std::fs::create_dir_all(cache).map_err(|err| err.to_string())?;
    let (from, to) = crate::trip::clip_range(start, end, duration);
    crate::video::web_video(
        path,
        &file,
        from,
        if end == 0 { 0.0 } else { to },
        cancel,
        done,
    )?;
    trim_clips(cache, &file);
    Ok(file)
}

/// Removes the parts in `cache` used longest ago, but not `keep`, until
/// they take at most [`CLIP_CACHE_BYTES`], and parts left half made.
fn trim_clips(cache: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    let mut clips: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let (path, Ok(meta)) = (entry.path(), entry.metadata()) else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let ext = path
            .extension()
            .map(|ext| ext.to_string_lossy().into_owned())
            .unwrap_or_default();
        if ext == "mp4" {
            clips.push((modified, meta.len(), path));
        } else if ext.starts_with("partial-")
            && modified.elapsed().is_ok_and(|age| age > HALF_MADE_AGE)
        {
            // One still being made is written to all the time.
            let _ = std::fs::remove_file(&path);
        }
    }
    let mut total: u64 = clips.iter().map(|(_, bytes, _)| bytes).sum();
    clips.sort();
    for (_, bytes, path) in clips {
        if total <= CLIP_CACHE_BYTES {
            break;
        }
        if path != keep && std::fs::remove_file(&path).is_ok() {
            total -= bytes;
        }
    }
}

/// Writes a Video block's part, `(start, end, duration)` as for
/// [`clip_file`], in `folder/videos`, through `cache` when there is one,
/// with the frame it starts on in `folder/images`.
fn web_video_file(
    folder: &Path,
    cache: Option<&Path>,
    path: &Path,
    part: (u32, u32, f64),
    profile: Profile,
    cancel: &AtomicBool,
    done: &dyn Fn(f64),
) -> Result<WebVideo, String> {
    let (start, end, duration) = part;
    let (from, to) = crate::trip::clip_range(start, end, duration);
    let rgba = crate::video::frame_at(path, from, profile.edge)?;
    let bytes = crate::image_io::encode_jpeg(&rgba, profile.quality.clamp(1, 100))?;
    let poster = WebImage {
        file: format!("images/{}.jpg", key(&bytes)),
        width: rgba.width(),
        height: rgba.height(),
    };
    crate::image_io::write_whole(&folder.join(&poster.file), &bytes)?;
    let file = format!("videos/{}.mp4", clip_name(path, start, end));
    std::fs::create_dir_all(folder.join("videos")).map_err(|err| err.to_string())?;
    match cache {
        Some(cache) => {
            let made = clip_file(cache, path, part, cancel, done)?;
            std::fs::copy(made, folder.join(&file)).map_err(|err| err.to_string())?;
        }
        None => crate::video::web_video(
            path,
            &folder.join(&file),
            from,
            if end == 0 { 0.0 } else { to },
            cancel,
            done,
        )?,
    }
    Ok(WebVideo { file, poster })
}

/// About how many bytes an export of `photos` photos and `video_ms`
/// milliseconds of video takes: JPEGs of the profile's size at 3:2, video
/// at 8 megabits a second, plus the page. Meant for a free-space check, so
/// it errs on the large side.
pub fn estimated_bytes(photos: usize, video_ms: u64, profile: Profile) -> u64 {
    let pixels = u64::from(profile.edge) * u64::from(profile.edge) * 2 / 3;
    // Bits per pixel grow with quality: about 1.2 at 60, 3.6 at 95.
    let bits = 12 + (u64::from(profile.quality.clamp(60, 95)) - 60) * 24 / 35;
    photos as u64 * pixels * bits / 80 + video_bytes(video_ms) + 256 * 1024
}

/// About how many bytes `video_ms` milliseconds of video made for the web
/// take, at 8 megabits a second, erring on the large side.
pub fn video_bytes(video_ms: u64) -> u64 {
    video_ms * 1000
}

/// Free bytes on the volume of `folder`, where the system says.
pub fn free_space(folder: &Path) -> Option<u64> {
    // On macOS `statvfs` gives 32-bit block counts, which large volumes
    // overflow; `statfs` gives 64-bit ones.
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        // SAFETY: an all-zero `statfs` is valid, `path` is a valid C string,
        // and `stat` lives for the call.
        let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(path.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)]
        Some(stat.f_bavail as u64 * stat.f_bsize as u64)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
        // SAFETY: an all-zero `statvfs` is valid, `path` is a valid C string,
        // and `stat` lives for the call.
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)]
        Some(stat.f_bavail as u64 * stat.f_frsize as u64)
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        None
    }
}

/// The reason [`write_story`] gives when it was cancelled.
pub const CANCELLED: &str = "cancelled";

/// The reason [`write_story`] gives when a photo's file changed while it ran.
pub const SOURCE_CHANGED: &str = "source changed";

/// Removes what exports of `name` into `parent` left when Picasso was
/// stopped while writing them, as by a crash or a power cut. An export still
/// being written by another Picasso is left alone.
fn remove_abandoned(parent: &Path, name: &str) {
    let prefix = format!(".{name}.partial-");
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(pid) = file_name
            .to_str()
            .and_then(|file| file.strip_prefix(&prefix))
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if pid != std::process::id() && abandoned(pid, &entry.path()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Whether what process `pid` was writing at `path` was left for good: the process is gone or, where that can't be asked, the folder
/// hasn't changed for a day.
pub(crate) fn abandoned(pid: u32, path: &Path) -> bool {
    #[cfg(unix)]
    {
        let _ = path;
        let Ok(pid) = libc::pid_t::try_from(pid) else {
            return false;
        };
        // SAFETY: signal 0 sends nothing; it only asks whether the process exists.
        let asked = unsafe { libc::kill(pid, 0) };
        asked != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        let age = std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok());
        age.is_some_and(|age| age > std::time::Duration::from_secs(24 * 3600))
    }
}

/// Exports the Story into a new folder named `name` in `parent` (or
/// `name 2`, `name 3`, … when that is taken), so nothing there is ever
/// replaced. It is written under a hidden name first and renamed once
/// complete; a failed export leaves no folder behind. Returns the folder.
pub fn export_story(
    parent: &Path,
    name: &str,
    format: Format,
    profile: Profile,
    page: &Page,
    progress: &Progress,
) -> Result<(PathBuf, Outcome), String> {
    let name = folder_name(name);
    let target = (1..)
        .map(|n| {
            if n == 1 {
                parent.join(&name)
            } else {
                parent.join(format!("{name} {n}"))
            }
        })
        .find(|path| !path.exists())
        .unwrap_or_else(|| parent.join(&name));
    let staging = parent.join(format!(".{name}.partial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    remove_abandoned(parent, &name);
    let written =
        write_story(&staging, format, profile, page, progress).and_then(|(_, outcome)| {
            std::fs::rename(&staging, &target)
                .map(|()| outcome)
                .map_err(|err| err.to_string())
        });
    match written {
        Ok(outcome) => Ok((target, outcome)),
        Err(err) => {
            let _ = std::fs::remove_dir_all(&staging);
            Err(err)
        }
    }
}

/// A folder name from a Story title: no path separators or characters
/// that some systems refuse, and never empty or hidden.
pub fn folder_name(title: &str) -> String {
    let cleaned: String = portable_name(title).chars().take(80).collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']);
    if cleaned.is_empty() {
        "Story".into()
    } else {
        cleaned.into()
    }
}

/// Windows' device names, which no file or folder may have there, whatever
/// its extension.
const DEVICE_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// `name` as a file or folder name every system takes as it is: characters
/// Windows or macOS keep out of names become spaces, a leading dot and a
/// trailing dot or space go, and a Windows device name, as in `CON` or
/// `aux.jpg`, gets `_` after it.
pub fn portable_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned
        .trim_start_matches('.')
        .trim_end_matches(['.', ' '])
        .trim();
    let stem = cleaned.split('.').next().unwrap_or_default();
    if DEVICE_NAMES
        .iter()
        .any(|device| device.eq_ignore_ascii_case(stem))
    {
        format!("{stem}_{}", &cleaned[stem.len()..])
    } else {
        cleaned.to_string()
    }
}

/// The Story as Markdown. Photos are images with their alt text, and the
/// caption below in italics; missing ones are named as unavailable. A
/// video is its poster, linked to the video.
pub fn markdown(
    story: &Story,
    dates: Option<&str>,
    blocks: &[StoryBlock],
    images: &HashMap<i64, WebImage>,
    maps: &HashMap<String, RouteImage>,
    clips: &HashMap<String, WebVideo>,
    words: &Words,
) -> (String, Outcome) {
    let mut outcome = Outcome::default();
    let title = if story.title.trim().is_empty() {
        words.untitled.as_str()
    } else {
        story.title.trim()
    };
    let mut out = format!("# {}\n\n", md(title));
    if !story.subtitle.trim().is_empty() {
        let _ = write!(out, "*{}*\n\n", md(story.subtitle.trim()));
    }
    let byline: Vec<&str> = [
        Some(story.author.trim()).filter(|a| !a.is_empty()),
        dates.filter(|_| story.show_date),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !byline.is_empty() {
        let _ = write!(out, "{}\n\n", md(&byline.join(" · ")));
    }
    if let Some(cover) = story.cover_key() {
        out.push_str(&md_image(
            &MediaUse::new(cover),
            images,
            words,
            &mut outcome,
        ));
    }
    let sections = headings(blocks);
    if crate::trip::template_code(&story.template) == "guide" && !sections.is_empty() {
        let _ = write!(out, "**{}**\n\n", md(&words.contents));
        for (n, text) in sections.iter().enumerate() {
            let _ = writeln!(out, "{}. {}", n + 1, inline::to_markdown(text));
        }
        out.push('\n');
    }
    md_paragraphs(&mut out, &story.introduction);
    for block in blocks {
        match &block.block {
            Block::Heading(text) => {
                let _ = write!(out, "## {}\n\n", inline::to_markdown(text.trim()));
            }
            Block::Subheading(text) => {
                let _ = write!(out, "### {}\n\n", inline::to_markdown(text.trim()));
            }
            Block::Paragraph(text) | Block::Credits(text) => md_paragraphs(&mut out, text),
            Block::Info { title, items } => {
                let items: Vec<&(String, String)> = items
                    .iter()
                    .filter(|(label, value)| !label.trim().is_empty() || !value.trim().is_empty())
                    .collect();
                if !title.trim().is_empty() {
                    let _ = write!(out, "**{}**\n\n", md(title.trim()));
                }
                for (label, value) in &items {
                    match (label.trim(), value.trim()) {
                        ("", value) => {
                            let _ = writeln!(out, "- {}", inline::to_markdown(value));
                        }
                        (label, value) => {
                            let _ = writeln!(
                                out,
                                "- **{}:** {}",
                                md(label),
                                inline::to_markdown(value)
                            );
                        }
                    }
                }
                if !items.is_empty() {
                    out.push('\n');
                }
            }
            Block::Link { url, title, note } => {
                let shown = if title.trim().is_empty() {
                    url.trim()
                } else {
                    title.trim()
                };
                let line = match crate::trip::web_address(url) {
                    Some(url) => format!("[{}](<{}>)", md(shown), url.replace('>', "%3E")),
                    None => md(shown),
                };
                match note.trim() {
                    "" if line.is_empty() => {}
                    "" => {
                        let _ = write!(out, "{line}\n\n");
                    }
                    note => {
                        let _ = write!(out, "{line} — {}\n\n", inline::to_markdown(note));
                    }
                }
            }
            Block::YouTube { url, caption } => {
                let line = match crate::trip::youtube(url) {
                    Some(video) if caption.trim().is_empty() => {
                        format!("▶ [{}](<{}>)", md(&words.watch), video.watch())
                    }
                    Some(video) => format!("▶ [{}](<{}>)", md(caption.trim()), video.watch()),
                    None => md(caption.trim()),
                };
                if !line.is_empty() {
                    let _ = write!(out, "{line}\n\n");
                }
            }
            Block::Video { media, .. } => {
                match clips.get(&block.uid) {
                    Some(clip) => {
                        let alt = media
                            .alt
                            .trim()
                            .replace('\\', "\\\\")
                            .replace('[', "\\[")
                            .replace(']', "\\]")
                            .replace('\n', " ");
                        let _ = writeln!(out, "[![{alt}]({})]({})", clip.poster.file, clip.file);
                    }
                    None => {
                        outcome.missing += 1;
                        let _ = writeln!(out, "*{}*", md(&words.video_unavailable));
                    }
                }
                if !media.caption.trim().is_empty() {
                    let _ = writeln!(out, "*{}*", md(media.caption.trim()));
                }
                out.push('\n');
            }
            Block::Table {
                header,
                rows,
                caption,
                ..
            } => md_table(&mut out, *header, rows, caption),
            Block::List { ordered, items } => {
                for (n, item) in items
                    .iter()
                    .map(|item| item.trim())
                    .filter(|item| !item.is_empty())
                    .enumerate()
                {
                    let bullet = if *ordered {
                        format!("{}.", n + 1)
                    } else {
                        "-".into()
                    };
                    let _ = writeln!(out, "{bullet} {}", inline::to_markdown(item));
                }
                out.push('\n');
            }
            Block::Quote { text, citation } => {
                let mut quoted = String::new();
                md_paragraphs(&mut quoted, text);
                if !citation.trim().is_empty() {
                    let _ = write!(quoted, "— {}\n\n", inline::to_markdown(citation.trim()));
                }
                for line in quoted.trim_end().lines() {
                    let _ = writeln!(out, "> {line}");
                }
                out.push('\n');
            }
            Block::Photo(media) => out.push_str(&md_image(media, images, words, &mut outcome)),
            Block::Gallery(items) => {
                for media in items {
                    out.push_str(&md_image(media, images, words, &mut outcome));
                }
            }
            // Markdown has no grid: the photos in order, then the description.
            Block::Grid { caption, media, .. } => {
                for item in media {
                    let bare = MediaUse {
                        caption: String::new(),
                        ..item.clone()
                    };
                    out.push_str(&md_image(&bare, images, words, &mut outcome));
                }
                if !caption.trim().is_empty() {
                    let _ = write!(out, "*{}*\n\n", md(caption.trim()));
                }
            }
            Block::Separator => out.push_str("---\n\n"),
            // The route's map, when there is one, then its words and length.
            Block::Route { caption, route, .. } => {
                if !route.is_empty() {
                    if let Some(RouteImage { image, credit }) = maps.get(&block.uid) {
                        let _ = write!(
                            out,
                            "![{}]({})\n{}\n\n",
                            md(caption.trim()),
                            image.file,
                            md(credit)
                        );
                    }
                    let length = crate::track::format_distance(crate::trip::route_meters(route));
                    let words = [caption.trim(), &length]
                        .into_iter()
                        .filter(|text| !text.is_empty())
                        .map(md)
                        .collect::<Vec<_>>()
                        .join(" · ");
                    let _ = write!(out, "*{words}*\n\n");
                }
            }
            Block::Unknown { .. } => outcome.unknown += 1,
        }
    }
    md_paragraphs(&mut out, &story.conclusion);
    (out, outcome)
}

/// Paragraphs split by blank lines, each line kept as its own.
fn md_paragraphs(out: &mut String, text: &str) {
    for part in text
        .split("\n\n")
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let lines: Vec<String> = part
            .lines()
            .map(|line| inline::to_markdown(line.trim_end()))
            .collect();
        let _ = write!(out, "{}\n\n", lines.join("  \n"));
    }
}

fn md_image(
    media: &MediaUse,
    images: &HashMap<i64, WebImage>,
    words: &Words,
    outcome: &mut Outcome,
) -> String {
    let mut out = match images.get(&media.media_id) {
        Some(image) => {
            let alt = media
                .alt
                .trim()
                .replace('\\', "\\\\")
                .replace('[', "\\[")
                .replace(']', "\\]")
                .replace('\n', " ");
            format!("![{alt}]({})\n", image.file)
        }
        None => {
            outcome.missing += 1;
            format!("*{}*\n", md(&words.unavailable))
        }
    };
    if !media.caption.trim().is_empty() {
        let _ = writeln!(out, "*{}*", md(media.caption.trim()));
    }
    out.push('\n');
    out
}

/// Text that Markdown shows as written: its marks are escaped, and HTML
/// in it stays text.
pub fn md(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '#' | '|' | '!' => {
                out.push('\\');
                out.push(c);
            }
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            _ => out.push(c),
        }
    }
    // A line that starts like a list or a numbered item stays a line of text.
    if let Some(first) = out.chars().next().filter(|c| matches!(c, '-' | '+')) {
        out.replace_range(..first.len_utf8(), &format!("\\{first}"));
    }
    if let Some(dot) = out
        .find(". ")
        .filter(|&at| at > 0 && out[..at].chars().all(|c| c.is_ascii_digit()))
    {
        out.replace_range(dot..dot + 1, "\\.");
    }
    out
}

/// A name for rendered bytes, the same whenever the bytes are.
fn key(bytes: &[u8]) -> String {
    digest::digest(&digest::SHA256, bytes).as_ref()[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The page's HTML. Photos missing from `images`, and videos missing from
/// `clips` (by block), are shown as unavailable.
pub fn page(
    story: &Story,
    dates: Option<&str>,
    blocks: &[StoryBlock],
    images: &HashMap<i64, WebImage>,
    maps: &HashMap<String, RouteImage>,
    clips: &HashMap<String, WebVideo>,
    words: &Words,
) -> (String, Outcome) {
    let mut outcome = Outcome::default();
    let title = if story.title.trim().is_empty() {
        words.untitled.as_str()
    } else {
        story.title.trim()
    };
    let template = crate::trip::template_code(&story.template);
    let mut html = String::new();
    let _ = write!(
        html,
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>{STYLE}{}{}</style>\n</head>\n<body class=\"{template}\">\n<article>\n<header>\n",
        esc(words.lang),
        esc(title),
        template_style(template),
        color_style()
    );
    if let Some(cover) = story.cover_key() {
        html.push_str(&figure(
            &MediaUse::new(cover),
            images,
            words,
            "cover",
            &mut outcome,
        ));
    }
    let _ = writeln!(html, "<h1>{}</h1>", esc(title));
    if !story.subtitle.trim().is_empty() {
        let _ = writeln!(
            html,
            "<p class=\"subtitle\">{}</p>",
            esc(story.subtitle.trim())
        );
    }
    let byline: Vec<&str> = [
        Some(story.author.trim()).filter(|a| !a.is_empty()),
        dates.filter(|_| story.show_date),
    ]
    .into_iter()
    .flatten()
    .collect();
    if !byline.is_empty() {
        let _ = writeln!(html, "<p class=\"byline\">{}</p>", esc(&byline.join(" · ")));
    }
    html.push_str("</header>\n");
    let sections = headings(blocks);
    if template == "guide" && !sections.is_empty() {
        let _ = write!(html, "<nav class=\"contents\" aria-labelledby=\"contents\">\n<h2 id=\"contents\">{}</h2>\n<ol>\n", esc(&words.contents));
        for (n, text) in sections.iter().enumerate() {
            let _ = writeln!(
                html,
                "<li><a href=\"#section-{}\">{}</a></li>",
                n + 1,
                inline::to_html(text)
            );
        }
        html.push_str("</ol>\n</nav>\n");
    }
    if !story.introduction.trim().is_empty() {
        let _ = write!(
            html,
            "<section class=\"introduction\">\n{}</section>\n",
            paragraphs(&story.introduction)
        );
    }
    let mut section = 0;
    for block in blocks {
        match &block.block {
            Block::Heading(text) if !text.trim().is_empty() => {
                section += 1;
                let _ = writeln!(
                    html,
                    "<h2 id=\"section-{section}\">{}</h2>",
                    inline::to_html(text.trim())
                );
            }
            Block::Heading(_) => {}
            Block::Subheading(text) => {
                let _ = writeln!(html, "<h3>{}</h3>", inline::to_html(text.trim()));
            }
            Block::Paragraph(text) => html.push_str(&paragraphs(text)),
            Block::List { ordered, items } => {
                let tag = if *ordered { "ol" } else { "ul" };
                let _ = writeln!(html, "<{tag}>");
                for item in items
                    .iter()
                    .map(|item| item.trim())
                    .filter(|item| !item.is_empty())
                {
                    let _ = writeln!(html, "<li>{}</li>", inline::to_html(item));
                }
                let _ = writeln!(html, "</{tag}>");
            }
            Block::Quote { text, citation } => {
                let _ = write!(html, "<blockquote>\n{}", paragraphs(text));
                if !citation.trim().is_empty() {
                    let _ = writeln!(html, "<cite>{}</cite>", inline::to_html(citation.trim()));
                }
                html.push_str("</blockquote>\n");
            }
            Block::Photo(media) => {
                html.push_str(&figure(media, images, words, "photo", &mut outcome))
            }
            Block::Gallery(items) => {
                html.push_str("<div class=\"gallery\">\n");
                for media in items {
                    html.push_str(&figure(media, images, words, "", &mut outcome));
                }
                html.push_str("</div>\n");
            }
            Block::Grid {
                columns,
                caption,
                media,
                ..
            } => {
                let ratio = if *columns == 1 { "3/2" } else { "4/3" };
                let _ = writeln!(html, "<figure class=\"grid\" style=\"--cols:{columns};--ratio:{ratio}\"><div class=\"cells\">");
                for item in media {
                    match images.get(&item.media_id) {
                        Some(image) => {
                            let _ = writeln!(
                                html,
                                "<img src=\"{}\" width=\"{}\" height=\"{}\" alt=\"{}\" loading=\"lazy\">",
                                esc(&image.file),
                                image.width,
                                image.height,
                                esc(item.alt.trim())
                            );
                        }
                        None => {
                            outcome.missing += 1;
                            let _ = writeln!(
                                html,
                                "<div class=\"missing\">{}</div>",
                                esc(&words.unavailable)
                            );
                        }
                    }
                }
                html.push_str("</div>");
                if !caption.trim().is_empty() {
                    let _ = write!(html, "<figcaption>{}</figcaption>", esc(caption.trim()));
                }
                html.push_str("</figure>\n");
            }
            Block::Separator => html.push_str("<hr>\n"),
            Block::Route { caption, route, .. } => match maps.get(&block.uid) {
                Some(RouteImage { image, credit }) => {
                    html.push_str(&route_picture(route, caption, image, credit))
                }
                None => html.push_str(&route_figure(route, caption)),
            },
            Block::Credits(text) => {
                let _ = write!(
                    html,
                    "<footer class=\"credits\">\n{}</footer>\n",
                    paragraphs(text)
                );
            }
            Block::Info { title, items } => html.push_str(&info_html(title, items)),
            Block::Link { url, title, note } => html.push_str(&link_html(url, title, note)),
            Block::YouTube { url, caption } => {
                html.push_str(&youtube_html(url, caption, &words.watch))
            }
            Block::Video { media, .. } => html.push_str(&video_figure(
                media,
                clips.get(&block.uid),
                words,
                &mut outcome,
            )),
            Block::Table {
                header,
                rows,
                widths,
                caption,
            } => html.push_str(&table_html(*header, rows, widths, caption)),
            Block::Unknown { .. } => outcome.unknown += 1,
        }
    }
    if !story.conclusion.trim().is_empty() {
        let _ = write!(
            html,
            "<section class=\"conclusion\">\n{}</section>\n",
            paragraphs(&story.conclusion)
        );
    }
    html.push_str("</article>\n</body>\n</html>\n");
    (html, outcome)
}

/// A route drawn on its map, written beside the page, and the credit its
/// map tiles ask for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteImage {
    pub image: WebImage,
    pub credit: &'static str,
}

/// Width and height of a route's drawing, before the page scales it.
const ROUTE_SIZE: (f32, f32) = (720.0, 400.0);

/// A Route block as a drawing of its line, from a dot where it starts to
/// a ring where it ends, with its words and length below. Nothing for a
/// route without points.
pub fn route_figure(route: &[Vec<[i32; 2]>], caption: &str) -> String {
    let (width, height) = ROUTE_SIZE;
    let Some((_, shape)) = crate::trip::route_shape(route, width, height, ROUTE_PAD) else {
        return String::new();
    };
    let (Some(start), Some(end)) = (
        shape.first().and_then(|segment| segment.first()),
        shape.last().and_then(|segment| segment.last()),
    ) else {
        return String::new();
    };
    let mut svg = format!(
        "<svg viewBox=\"0 0 {width} {height}\" role=\"img\" aria-label=\"{}\">",
        esc(caption.trim())
    );
    for segment in &shape {
        let points: Vec<String> = segment
            .iter()
            .map(|[x, y]| format!("{x:.1},{y:.1}"))
            .collect();
        let _ = write!(svg, "<polyline points=\"{}\"/>", points.join(" "));
    }
    let _ = write!(
        svg,
        "<circle class=\"start\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"6\"/>",
        start[0], start[1]
    );
    let _ = write!(
        svg,
        "<circle class=\"end\" cx=\"{:.1}\" cy=\"{:.1}\" r=\"6\"/></svg>",
        end[0], end[1]
    );
    format!(
        "<figure class=\"route\">{svg}<figcaption>{}</figcaption></figure>\n",
        route_words(route, caption, "")
    )
}

/// A Route block as its picture on the map, with its words, length, and
/// the map's credit below.
fn route_picture(route: &[Vec<[i32; 2]>], caption: &str, image: &WebImage, credit: &str) -> String {
    format!(
        "<figure class=\"route\"><img src=\"{}\" width=\"{}\" height=\"{}\" alt=\"{}\" loading=\"lazy\"><figcaption>{}</figcaption></figure>\n",
        esc(&image.file),
        image.width,
        image.height,
        esc(caption.trim()),
        route_words(route, caption, credit)
    )
}

/// A route's description and length, and the map's credit, as escaped text.
pub fn route_words(route: &[Vec<[i32; 2]>], caption: &str, credit: &str) -> String {
    let length = crate::track::format_distance(crate::trip::route_meters(route));
    let words = [esc(caption.trim()), esc(&length)]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if credit.is_empty() {
        words
    } else {
        format!("{words}<small class=\"credit\">{}</small>", esc(credit))
    }
}

/// Room around a route on its map, at [`ROUTE_SIZE`].
const ROUTE_PAD: f32 = 28.0;
/// How many pixels a route map has for each of [`ROUTE_SIZE`]'s, so it is
/// sharp on fine screens.
const ROUTE_SCALE: u32 = 2;
/// The route's colour on its map, the page's accent.
const ROUTE_INK: [u8; 3] = [0x1f, 0x7a, 0x7a];

/// A route drawn on the map tiles of `tiles`: the map one zoom closer than
/// the drawing so it is [`ROUTE_SCALE`] times as sharp, the line in white
/// and then the accent, a dot where it starts and a ring where it ends.
/// `None` when the source needs a key it doesn't have or no tile could be
/// had, so the page draws the route on its own. A `profile` is drawn in
/// its bottom-right corner.
pub fn route_map(
    route: &[Vec<[i32; 2]>],
    tiles: &MapTiles,
    profile: Option<&[[f32; 2]]>,
) -> Option<image::RgbaImage> {
    let (width, height) = ROUTE_SIZE;
    let (view, shape) = crate::trip::route_shape(route, width, height, ROUTE_PAD)?;
    let scale = ROUTE_SCALE as f32;
    let mut pixmap = map_picture(&view, tiles)?;
    let mut line = tiny_skia::PathBuilder::new();
    for segment in &shape {
        for (n, [x, y]) in segment.iter().enumerate() {
            if n == 0 {
                line.move_to(x * scale, y * scale);
            } else {
                line.line_to(x * scale, y * scale);
            }
        }
    }
    let line = line.finish()?;
    let (white, ink) = (paint([255, 255, 255]), paint(ROUTE_INK));
    let stroke = |width: f32| tiny_skia::Stroke {
        width: width * scale,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    pixmap.stroke_path(
        &line,
        &white,
        &stroke(7.0),
        tiny_skia::Transform::identity(),
        None,
    );
    pixmap.stroke_path(
        &line,
        &ink,
        &stroke(4.0),
        tiny_skia::Transform::identity(),
        None,
    );
    let ends = [
        shape.first().and_then(|segment| segment.first()),
        shape.last().and_then(|segment| segment.last()),
    ];
    for (n, [x, y]) in ends.into_iter().flatten().enumerate() {
        let Some(dot) = tiny_skia::PathBuilder::from_circle(x * scale, y * scale, 6.0 * scale)
        else {
            continue;
        };
        pixmap.fill_path(
            &dot,
            if n == 0 { &ink } else { &white },
            tiny_skia::FillRule::Winding,
            tiny_skia::Transform::identity(),
            None,
        );
        pixmap.stroke_path(
            &dot,
            if n == 0 { &white } else { &ink },
            &stroke(3.0),
            tiny_skia::Transform::identity(),
            None,
        );
    }
    if let Some(profile) = profile {
        crate::elevation::draw(&mut pixmap, profile, scale, ROUTE_INK);
    }
    let (w, h) = (pixmap.width(), pixmap.height());
    image::RgbaImage::from_raw(w, h, pixmap.take())
}

/// The closest a map of places comes in, so a single place shows its town.
const PLACES_MAX_ZOOM: u8 = 13;

/// Places, each `(lat, lon)`, as numbered pins on the map tiles of
/// `tiles`, in the order given, from 1. `None` as for [`route_map`].
pub fn places_map(places: &[(f64, f64)], tiles: &MapTiles) -> Option<image::RgbaImage> {
    let points: Vec<[i32; 2]> = places
        .iter()
        .map(|(lat, lon)| [(lat * 1e5).round() as i32, (lon * 1e5).round() as i32])
        .collect();
    let (width, height) = ROUTE_SIZE;
    let (mut view, mut shape) =
        crate::trip::route_shape(&[points], width, height, ROUTE_PAD * 2.0)?;
    if view.zoom > PLACES_MAX_ZOOM {
        let shrink = f64::from(1u32 << (view.zoom - PLACES_MAX_ZOOM));
        let (half_w, half_h) = (width / 2.0, height / 2.0);
        for [x, y] in shape.iter_mut().flatten() {
            *x = half_w + (*x - half_w) / shrink as f32;
            *y = half_h + (*y - half_h) / shrink as f32;
        }
        view = crate::trip::RouteView {
            zoom: PLACES_MAX_ZOOM,
            x: view.x / shrink,
            y: view.y / shrink,
        };
    }
    let scale = ROUTE_SCALE as f32;
    let mut pixmap = map_picture(&view, tiles)?;
    let (white, ink) = (paint([255, 255, 255]), paint(ROUTE_INK));
    let ring = tiny_skia::Stroke {
        width: 2.5 * scale,
        ..Default::default()
    };
    // The first place is drawn last, so it stays on top where pins overlap.
    let pins: Vec<[f32; 2]> = shape.into_iter().flatten().collect();
    for (n, [x, y]) in pins.into_iter().enumerate().rev() {
        let (x, y) = (x * scale, y * scale);
        let Some(pin) = tiny_skia::PathBuilder::from_circle(x, y, 12.0 * scale) else {
            continue;
        };
        pixmap.fill_path(
            &pin,
            &ink,
            tiny_skia::FillRule::Winding,
            tiny_skia::Transform::identity(),
            None,
        );
        pixmap.stroke_path(&pin, &white, &ring, tiny_skia::Transform::identity(), None);
        let (number, size) = ((n + 1).to_string(), 15.0 * scale);
        let left = x - crate::elevation::text_width(&number, size) / 2.0;
        // The interface's font is light; written twice, a hair apart, it reads at a glance.
        for nudge in [-0.4, 0.4] {
            crate::elevation::text(
                &mut pixmap,
                &number,
                left + nudge * scale,
                y + size * 0.35,
                size,
                [255, 255, 255],
            );
        }
    }
    let (w, h) = (pixmap.width(), pixmap.height());
    image::RgbaImage::from_raw(w, h, pixmap.take())
}

fn paint([r, g, b]: [u8; 3]) -> tiny_skia::Paint<'static> {
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(r, g, b, 255);
    paint.anti_alias = true;
    paint
}

/// The map tiles of `tiles` around `view`, [`ROUTE_SCALE`] times as sharp
/// as [`ROUTE_SIZE`], one zoom closer than `view`. `None` when the source
/// needs a key it doesn't have or no tile could be had.
fn map_picture(view: &crate::trip::RouteView, tiles: &MapTiles) -> Option<tiny_skia::Pixmap> {
    if tiles.source.needs_key() && tiles.key.trim().is_empty() {
        return None;
    }
    let (width, height) = ROUTE_SIZE;
    let (w, h) = (width as u32 * ROUTE_SCALE, height as u32 * ROUTE_SCALE);
    let zoom = view.zoom + 1;
    let (left, top) = (
        view.x * f64::from(ROUTE_SCALE) - f64::from(w) / 2.0,
        view.y * f64::from(ROUTE_SCALE) - f64::from(h) / 2.0,
    );
    let tile = crate::geo::TILE_PX;
    let last = (1u32 << zoom) - 1;
    let range = |from: f64, size: u32| {
        (from / tile).floor().max(0.0) as u32
            ..=(((from + f64::from(size)) / tile).floor().max(0.0) as u32).min(last)
    };
    let jobs: Vec<crate::geo::TileJob> = range(top, h)
        .flat_map(|y| range(left, w).map(move |x| (x, y)))
        .map(|(x, y)| crate::geo::TileJob {
            source: tiles.source,
            generation: 0,
            key: tiles.key.clone(),
            z: zoom,
            x,
            y,
        })
        .collect();
    let loaded = crate::geo::load_tiles(&jobs, &tiles.cache);
    let mut picture = image::RgbaImage::from_pixel(w, h, image::Rgba([0xe8, 0xe4, 0xdc, 0xff]));
    let mut any = false;
    for (job, loaded) in jobs.iter().zip(loaded) {
        let Some(loaded) = loaded else { continue };
        let Some(pixels) =
            image::RgbaImage::from_raw(loaded.w as u32, loaded.h as u32, loaded.rgba)
        else {
            continue;
        };
        let side = tile as u32;
        let pixels = if pixels.width() == side {
            pixels
        } else {
            image::imageops::resize(&pixels, side, side, image::imageops::FilterType::Triangle)
        };
        let (x, y) = (
            f64::from(job.x) * tile - left,
            f64::from(job.y) * tile - top,
        );
        image::imageops::overlay(&mut picture, &pixels, x.round() as i64, y.round() as i64);
        any = true;
    }
    if !any {
        return None;
    }
    tiny_skia::Pixmap::from_vec(picture.into_raw(), tiny_skia::IntSize::from_wh(w, h)?)
}

fn figure(
    media: &MediaUse,
    images: &HashMap<i64, WebImage>,
    words: &Words,
    class: &str,
    outcome: &mut Outcome,
) -> String {
    let class = if class.is_empty() {
        String::new()
    } else {
        format!(" class=\"{class}\"")
    };
    let caption = if media.caption.trim().is_empty() {
        String::new()
    } else {
        format!("<figcaption>{}</figcaption>", esc(media.caption.trim()))
    };
    match images.get(&media.media_id) {
        Some(image) => format!(
            "<figure{class}><img src=\"{}\" width=\"{}\" height=\"{}\" alt=\"{}\" loading=\"lazy\">{caption}</figure>\n",
            esc(&image.file),
            image.width,
            image.height,
            esc(media.alt.trim())
        ),
        None => {
            outcome.missing += 1;
            format!("<figure{class}><div class=\"missing\">{}</div>{caption}</figure>\n", esc(&words.unavailable))
        }
    }
}

/// A Video block: its part, played on the page with the browser's own
/// controls and its poster shown until then, or a note that it is
/// unavailable when it couldn't be made.
fn video_figure(
    media: &MediaUse,
    clip: Option<&WebVideo>,
    words: &Words,
    outcome: &mut Outcome,
) -> String {
    let caption = if media.caption.trim().is_empty() {
        String::new()
    } else {
        format!("<figcaption>{}</figcaption>", esc(media.caption.trim()))
    };
    let Some(clip) = clip else {
        outcome.missing += 1;
        return format!(
            "<figure class=\"video\"><div class=\"missing\">{}</div>{caption}</figure>\n",
            esc(&words.video_unavailable)
        );
    };
    let label = if media.alt.trim().is_empty() {
        String::new()
    } else {
        format!(" aria-label=\"{}\"", esc(media.alt.trim()))
    };
    format!(
        "<figure class=\"video\"><video controls playsinline preload=\"metadata\" src=\"{}\" poster=\"{}\" width=\"{}\" height=\"{}\"{label}></video>{caption}</figure>\n",
        esc(&clip.file),
        esc(&clip.poster.file),
        clip.poster.width,
        clip.poster.height
    )
}

/// The part of a rendered cover the Story shows.
pub fn crop_cover(rgba: &image::RgbaImage, crop: crate::trip::CoverCrop) -> image::RgbaImage {
    let [left, top, right, bottom] = crop.fractions();
    let (w, h) = (rgba.width() as f32, rgba.height() as f32);
    let x = ((left * w).round() as u32).min(rgba.width().saturating_sub(1));
    let y = ((top * h).round() as u32).min(rgba.height().saturating_sub(1));
    let cw = (((right - left) * w).round() as u32).clamp(1, rgba.width() - x);
    let ch = (((bottom - top) * h).round() as u32).clamp(1, rgba.height() - y);
    image::imageops::crop_imm(rgba, x, y, cw, ch).to_image()
}

/// Text as paragraphs: a blank line starts a new one, a line break stays.
fn paragraphs(text: &str) -> String {
    let mut html = String::new();
    for part in text
        .split("\n\n")
        .map(str::trim)
        .filter(|part| !part.is_empty())
    {
        let lines: Vec<String> = part.lines().map(inline::to_html).collect();
        let _ = writeln!(html, "<p>{}</p>", lines.join("<br>\n"));
    }
    html
}

/// Text safe in HTML content and in quoted attributes.
pub fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// A Practical info block: its title and a list of label and value lines.
/// Lines with neither are left out, and an empty block draws nothing.
pub fn info_html(title: &str, items: &[(String, String)]) -> String {
    let items: Vec<&(String, String)> = items
        .iter()
        .filter(|(label, value)| !label.trim().is_empty() || !value.trim().is_empty())
        .collect();
    if title.trim().is_empty() && items.is_empty() {
        return String::new();
    }
    let mut html = String::from("<aside class=\"info\">\n");
    if !title.trim().is_empty() {
        let _ = writeln!(html, "<h3>{}</h3>", esc(title.trim()));
    }
    if !items.is_empty() {
        html.push_str("<dl>\n");
        for (label, value) in items {
            let _ = writeln!(
                html,
                "<dt>{}</dt><dd>{}</dd>",
                esc(label.trim()),
                inline::to_html(value.trim())
            );
        }
        html.push_str("</dl>\n");
    }
    html.push_str("</aside>\n");
    html
}

/// A Link block: its title linked to its address, with the note below.
/// An address that isn't a web page is shown as text, not followed.
pub fn link_html(url: &str, title: &str, note: &str) -> String {
    let shown = if title.trim().is_empty() {
        url.trim()
    } else {
        title.trim()
    };
    if shown.is_empty() && note.trim().is_empty() {
        return String::new();
    }
    let link = match crate::trip::web_address(url) {
        Some(url) => format!(
            "<a href=\"{}\" rel=\"noopener\">{}</a>",
            esc(url),
            esc(shown)
        ),
        None => esc(shown),
    };
    let note = if note.trim().is_empty() {
        String::new()
    } else {
        format!(
            "<br><span class=\"note\">{}</span>",
            inline::to_html(note.trim())
        )
    };
    format!("<p class=\"link\">{link}{note}</p>\n")
}

/// A YouTube block: a card in the player's place that plays the video on
/// YouTube, and its caption. YouTube's own player is left out: it needs
/// the network, and won't play in a page opened from its folder. An
/// address that isn't a YouTube video's leaves only the caption.
pub fn youtube_html(url: &str, caption: &str, watch: &str) -> String {
    let caption = match caption.trim() {
        "" => String::new(),
        caption => format!("<figcaption>{}</figcaption>", esc(caption)),
    };
    let Some(video) = crate::trip::youtube(url) else {
        return if caption.is_empty() {
            String::new()
        } else {
            format!("<figure class=\"youtube\">{caption}</figure>\n")
        };
    };
    let start = match video.start_label().as_str() {
        "" => String::new(),
        start => format!(" · {start}"),
    };
    format!(
        "<figure class=\"youtube\"><a class=\"play\" href=\"{}\" rel=\"noopener\"><span class=\"button\" aria-hidden=\"true\"></span><span>{}{start}</span></a>{caption}</figure>\n",
        esc(&video.watch()),
        esc(watch)
    )
}

/// What of a Table block is shown: its header row and the rows below it,
/// leaving out rows and columns with nothing in them, and the widths of
/// the columns left, none when they fit their text.
struct TableParts<'a> {
    head: Option<Vec<&'a str>>,
    body: Vec<Vec<&'a str>>,
    widths: Vec<u8>,
}

/// The [`TableParts`] of a table; a blank header row is none.
fn table_parts<'a>(header: bool, rows: &'a [Vec<String>], widths: &[u8]) -> TableParts<'a> {
    let filled = |row: &&Vec<String>| row.iter().any(|cell| !cell.trim().is_empty());
    let (head, body) = match rows.split_first() {
        Some((first, rest)) if header => (Some(first).filter(filled), rest),
        _ => (None, rows),
    };
    let body: Vec<&Vec<String>> = body.iter().filter(filled).collect();
    let columns = rows.first().map_or(0, Vec::len);
    let blank = |row: &Vec<String>, c: usize| row.get(c).is_none_or(|cell| cell.trim().is_empty());
    let kept: Vec<usize> = (0..columns)
        .filter(|&c| !head.iter().chain(&body).all(|row| blank(row, c)))
        .collect();
    let pick = |row: &'a Vec<String>| -> Vec<&'a str> {
        kept.iter()
            .map(|&c| row.get(c).map_or("", String::as_str))
            .collect()
    };
    let widths = if widths.len() == columns && !kept.is_empty() {
        crate::trip::spread_widths(
            &kept
                .iter()
                .map(|&c| f32::from(widths[c]))
                .collect::<Vec<_>>(),
        )
    } else {
        Vec::new()
    };
    TableParts {
        head: head.map(pick),
        body: body.into_iter().map(pick).collect(),
        widths,
    }
}

/// A Table block's rows as `<thead>` and `<tbody>`, or nothing when no
/// row has anything in it, with the widths of the columns shown, as
/// [`TableParts`] has them. `scope` marks the header cells as the heads
/// of their columns. `line` writes a line of a cell's text, as the page or
/// the post styles it.
pub fn table_sections(
    header: bool,
    rows: &[Vec<String>],
    widths: &[u8],
    scope: bool,
    line: fn(&str) -> String,
) -> (String, Vec<u8>) {
    let TableParts { head, body, widths } = table_parts(header, rows, widths);
    let cell = |text: &str| {
        text.trim()
            .lines()
            .map(line)
            .collect::<Vec<_>>()
            .join("<br>")
    };
    let mut html = String::new();
    if let Some(head) = head {
        let th = if scope { "<th scope=\"col\">" } else { "<th>" };
        html.push_str("<thead><tr>");
        for text in head {
            let _ = write!(html, "{th}{}</th>", cell(text));
        }
        html.push_str("</tr></thead>");
    }
    if !body.is_empty() {
        html.push_str("<tbody>");
        for row in body {
            html.push_str("<tr>");
            for text in row {
                let _ = write!(html, "<td>{}</td>", cell(text));
            }
            html.push_str("</tr>");
        }
        html.push_str("</tbody>");
    }
    (html, widths)
}

/// Columns of the widths in percent, for a table's `<colgroup>`.
pub fn table_columns(widths: &[u8]) -> String {
    widths
        .iter()
        .map(|width| format!("<col style=\"width:{width}%\">"))
        .collect()
}

/// A Table block: its table, and its caption below. An empty table draws
/// nothing.
pub fn table_html(header: bool, rows: &[Vec<String>], widths: &[u8], caption: &str) -> String {
    let (sections, widths) = table_sections(header, rows, widths, true, inline::to_html);
    if sections.is_empty() {
        return String::new();
    }
    let columns = if widths.is_empty() {
        String::new()
    } else {
        format!("<colgroup>{}</colgroup>", table_columns(&widths))
    };
    let caption = if caption.trim().is_empty() {
        String::new()
    } else {
        format!("<figcaption>{}</figcaption>\n", esc(caption.trim()))
    };
    format!("<figure class=\"table\">\n<table>{columns}{sections}</table>\n{caption}</figure>\n")
}

/// A Table block in Markdown: its header row, blank without one as a
/// Markdown table must have one, then its rows and its caption.
fn md_table(out: &mut String, header: bool, rows: &[Vec<String>], caption: &str) {
    let TableParts { head, body, .. } = table_parts(header, rows, &[]);
    if head.is_none() && body.is_empty() {
        return;
    }
    let columns = head.as_ref().or(body.first()).map_or(0, Vec::len);
    // A "|" ends a cell even in code, so every one not escaped yet is.
    let cell = |text: &&str| {
        let mut out = String::new();
        let mut backslashes = 0;
        for c in text
            .trim()
            .lines()
            .map(inline::to_markdown)
            .collect::<Vec<_>>()
            .join("<br>")
            .chars()
        {
            if c == '|' && backslashes % 2 == 0 {
                out.push('\\');
            }
            backslashes = if c == '\\' { backslashes + 1 } else { 0 };
            out.push(c);
        }
        out
    };
    let line = |cells: &[&str]| {
        format!(
            "| {} |\n",
            cells.iter().map(cell).collect::<Vec<_>>().join(" | ")
        )
    };
    match &head {
        Some(head) => out.push_str(&line(head)),
        None => out.push_str(&line(&vec![""; columns])),
    }
    let _ = writeln!(out, "|{}", " --- |".repeat(columns));
    for row in &body {
        out.push_str(&line(row));
    }
    out.push('\n');
    if !caption.trim().is_empty() {
        let _ = write!(out, "*{}*\n\n", md(caption.trim()));
    }
}

/// The Story's section headings, in order, for a Travel Guide's contents.
fn headings(blocks: &[StoryBlock]) -> Vec<&str> {
    blocks
        .iter()
        .filter_map(|block| match &block.block {
            Block::Heading(text) => Some(text.trim()).filter(|text| !text.is_empty()),
            _ => None,
        })
        .collect()
}

/// The text colours, each in its shade for light pages and its lighter one
/// for dark pages, the Photo Essay's always.
fn color_style() -> String {
    let mut css = String::new();
    let mut dark = String::new();
    for color in crate::inline::Color::ALL {
        let name = color.name();
        let _ = writeln!(
            css,
            ".color-{name}{{color:{}}}\n.essay .color-{name}{{color:{}}}",
            color.hex(false),
            color.hex(true)
        );
        let _ = write!(dark, ".color-{name}{{color:{}}}", color.hex(true));
    }
    let _ = writeln!(css, "@media (prefers-color-scheme:dark){{{dark}}}");
    css
}

/// What a template adds to [`STYLE`], the Photography Journal.
fn template_style(template: &str) -> &'static str {
    match template {
        "diary" => DIARY,
        "guide" => GUIDE,
        "essay" => ESSAY,
        _ => "",
    }
}

/// Travel Diary: a notebook page. Warm paper, a narrower column, photos
/// as prints with a white border, a handwritten-looking byline.
const DIARY: &str = "
body.diary{--bg:#f6efe1;--text:#2b2620;--muted:#7a6d5c;--rule:#d9cbb2;--accent:#9a4a2b;font-size:19px}
@media (prefers-color-scheme:dark){body.diary{--bg:#221d17;--text:#efe6d6;--muted:#b3a58f;--rule:#4a3f31;--accent:#e08a62}}
.diary article{max-width:38rem}
.diary h1,.diary h2{font-family:Georgia,'Iowan Old Style','Noto Serif',serif;font-style:italic;font-weight:normal}
.diary h2{border-bottom:1px dashed var(--rule);padding-bottom:.3rem}
.diary .byline{font-family:'Bradley Hand','Segoe Print','Comic Neue',cursive;font-size:1.1rem}
.diary figure.photo,.diary figure.cover{margin-left:0;margin-right:0}
.diary figure.photo img,.diary .gallery img{background:#fff;padding:.6rem .6rem 1.8rem;border-radius:2px;box-shadow:0 2px 8px rgba(0,0,0,.18)}
.diary figure.photo:nth-of-type(odd){transform:rotate(-.8deg)}
.diary figure.photo:nth-of-type(even){transform:rotate(.8deg)}
.diary figcaption{font-family:'Bradley Hand','Segoe Print','Comic Neue',cursive;font-size:1rem;text-align:center}
.diary hr{border-top-style:dashed}
.diary .table table{font-family:inherit}
.diary .table th,.diary .table td{border-bottom-style:dashed}
.diary .table thead th{border-bottom:1px solid var(--text);font-style:italic;font-weight:normal}
@media (min-width:52rem){.diary figure.photo,.diary figure.cover,.diary figure.grid,.diary figure.route{margin-left:0;margin-right:0}}
@media (prefers-reduced-motion:reduce){.diary figure.photo{transform:none}}
";

/// Travel Guide: something to use on the way. Sans-serif, numbered
/// sections listed at the top, quotes as boxed tips, smaller photos.
const GUIDE: &str = "
body.guide{--bg:#ffffff;--text:#1c2430;--muted:#5d6878;--rule:#dfe4ea;--accent:#1d5fa8;font:17px/1.6 system-ui,-apple-system,'Segoe UI',sans-serif;counter-reset:section}
@media (prefers-color-scheme:dark){body.guide{--bg:#12161c;--text:#e6ebf1;--muted:#9aa5b4;--rule:#2b333d;--accent:#7fb2ee}}
.guide article{max-width:50rem}
.guide h1{font-size:2.2rem}
.guide article>h2{counter-increment:section;border-top:2px solid var(--accent);padding-top:.8rem}
.guide article>h2::before{content:counter(section) '. ';color:var(--muted)}
.guide .contents{background:var(--rule);border-radius:6px;padding:1rem 1.25rem;margin:0 0 2.5rem}
.guide .contents h2{margin:0 0 .5rem;font-size:1rem;color:var(--text);text-transform:uppercase;letter-spacing:.06em}
.guide .contents ol{margin:0;padding-left:1.4rem}
.guide .contents a{color:var(--accent)}
.guide blockquote{font-style:normal;border-left:0;background:color-mix(in srgb,var(--accent) 10%,var(--bg));border-radius:6px;padding:1rem 1.25rem}
.guide figure.photo,.guide figure.cover{margin-left:0;margin-right:0}
.guide .gallery{grid-template-columns:repeat(auto-fill,minmax(10rem,1fr))}
.guide .table table{border:1px solid var(--rule)}
.guide .table thead th{background:var(--accent);color:var(--bg);border-bottom:0}
.guide .table tbody tr:nth-child(even){background:color-mix(in srgb,var(--accent) 6%,var(--bg))}
@media (min-width:52rem){.guide figure.photo,.guide figure.grid,.guide figure.route{margin-left:0;margin-right:0}}
";

/// Photo Essay: the photos lead. Dark page, photos edge to edge, one per
/// row, short text in a narrow centered column.
const ESSAY: &str = "
body.essay{--bg:#0e0e0e;--text:#e9e9e9;--muted:#9a9a9a;--rule:#2a2a2a;--accent:#d8c49a;color-scheme:dark}
.essay article{max-width:none;padding:0 0 5rem}
.essay article>*{max-width:36rem;margin-left:auto;margin-right:auto;padding-left:1.25rem;padding-right:1.25rem}
.essay header{max-width:none;padding:0;text-align:center}
.essay header>*:not(figure){max-width:40rem;margin-left:auto;margin-right:auto;padding:0 1.25rem}
.essay h1{font:300 3rem/1.1 Georgia,'Iowan Old Style','Noto Serif',serif;letter-spacing:.02em;margin-top:2.5rem}
.essay h2{font:300 1.6rem/1.3 Georgia,'Iowan Old Style','Noto Serif',serif;color:var(--text);text-align:center}
.essay article>figure.photo,.essay article>figure.grid,.essay article>figure.route,.essay header figure.cover,.essay article>.gallery{max-width:none;margin:3.5rem 0;padding:0}
.essay img{border-radius:0}
.essay figcaption{text-align:center;font-style:italic}
.essay .gallery{display:block}
.essay .gallery figure{margin:0 0 3.5rem}
.essay hr{width:3rem;border-top-color:var(--accent)}
.essay .table thead th{border-bottom-width:1px;color:var(--accent);font-weight:normal;font-size:.8rem;text-transform:uppercase;letter-spacing:.08em}
@media (min-width:52rem){.essay figure.photo,.essay figure.cover,.essay figure.grid,.essay figure.route{margin-left:0;margin-right:0}}
";

/// Photography Journal: one wide column, large photos, quiet type. System
/// fonts only, so the page needs no network. The other templates add to it.
const STYLE: &str = "
:root{color-scheme:light dark;--bg:#fbfaf7;--text:#1f1f1f;--muted:#6b6b6b;--rule:#ddd8cf;--accent:#1f7a7a}
@media (prefers-color-scheme:dark){:root{--bg:#161616;--text:#ececec;--muted:#a0a0a0;--rule:#333;--accent:#5cc2c2}}
*{box-sizing:border-box}
body{margin:0;background:var(--bg);color:var(--text);font:18px/1.65 Georgia,'Iowan Old Style','Noto Serif',serif}
article{max-width:46rem;margin:0 auto;padding:3rem 1.25rem 4rem}
header{margin-bottom:2.5rem}
h1{font:600 2.4rem/1.15 system-ui,-apple-system,'Segoe UI',sans-serif;margin:1.5rem 0 .4rem;letter-spacing:-.01em}
h2{font:600 1.45rem/1.3 system-ui,-apple-system,'Segoe UI',sans-serif;margin:3rem 0 1rem;color:var(--accent)}
.subtitle{font-size:1.2rem;color:var(--muted);margin:0 0 .6rem}
.byline{font:.9rem system-ui,-apple-system,'Segoe UI',sans-serif;color:var(--muted);margin:0}
p{margin:0 0 1.2rem}
figure{margin:2rem 0}
figure.photo,figure.cover,figure.video{margin-left:-1.25rem;margin-right:-1.25rem}
img{display:block;width:100%;height:auto;border-radius:4px}
video{display:block;width:100%;height:auto;max-height:85vh;background:#000;border-radius:4px}
figcaption{font:.85rem/1.5 system-ui,-apple-system,'Segoe UI',sans-serif;color:var(--muted);margin-top:.5rem;padding:0 1.25rem}
.gallery{display:grid;grid-template-columns:repeat(auto-fill,minmax(14rem,1fr));gap:.75rem;margin:2rem 0}
.gallery figure{margin:0}
.gallery figcaption{padding:0}
figure.grid{margin-left:-1.25rem;margin-right:-1.25rem}
.grid .cells{display:grid;grid-template-columns:repeat(var(--cols),1fr);gap:.35rem}
.grid .cells img,.grid .cells .missing{width:100%;height:auto;aspect-ratio:var(--ratio);object-fit:cover}
.grid .cells img{display:block}
.missing{aspect-ratio:3/2;display:flex;align-items:center;justify-content:center;background:var(--rule);color:var(--muted);border-radius:4px;font:.9rem system-ui,sans-serif}
hr{border:0;border-top:1px solid var(--rule);margin:3rem auto;width:40%}
blockquote{margin:2rem 0;padding-left:1.25rem;border-left:3px solid var(--rule);font-style:italic}
blockquote cite{display:block;font-style:normal;font-size:.9rem;color:var(--muted)}
blockquote cite::before{content:'— '}
code{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:.9em}
figure.route svg{display:block;width:100%;height:auto;background:var(--rule);border-radius:4px}
.route polyline{fill:none;stroke:var(--accent);stroke-width:4;stroke-linecap:round;stroke-linejoin:round}
.route circle{stroke:var(--accent);stroke-width:3}
.route .start{fill:var(--accent)}
.route .end{fill:var(--bg)}
figure.route img{border-radius:4px}
.route .credit{display:block;font-size:.75rem}
.info{margin:2rem 0;padding:1rem 1.25rem;border:1px solid var(--rule);border-radius:6px;font:.95rem/1.5 system-ui,-apple-system,'Segoe UI',sans-serif}
.info h3{margin:0 0 .6rem;font-size:1rem}
.info dl{margin:0;display:grid;grid-template-columns:minmax(6rem,max-content) 1fr;gap:.35rem 1rem}
.info dt{font-weight:600}
.info dd{margin:0}
figure.table{overflow-x:auto}
.table table{width:100%;border-collapse:collapse;font:.95rem/1.5 system-ui,-apple-system,'Segoe UI',sans-serif;font-variant-numeric:tabular-nums}
.table th,.table td{padding:.5rem .75rem;border-bottom:1px solid var(--rule);text-align:left;vertical-align:top}
.table thead th{border-bottom:2px solid var(--accent);font-weight:600}
.table figcaption{padding:0}
.link{padding-left:1rem;border-left:3px solid var(--accent)}
.link a{color:var(--accent);font-weight:600}
.link .note{color:var(--muted);font-size:.95rem}
.youtube .play{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:.9rem;aspect-ratio:16/9;background:#181818;border-radius:4px;color:#e8e8e8;text-decoration:none;font:.95rem system-ui,-apple-system,'Segoe UI',sans-serif}
.youtube .button{width:68px;height:48px;border-radius:12px;background:#f03}
.youtube .button::after{content:'';display:block;margin:14px 0 0 27px;border-style:solid;border-width:10px 0 10px 18px;border-color:transparent transparent transparent #fff}
.youtube .play:hover .button,.youtube .play:focus-visible .button{background:#c00}
.youtube .play:focus-visible{outline:3px solid var(--accent);outline-offset:3px}
.credits{margin-top:3rem;padding-top:1.5rem;border-top:1px solid var(--rule);font-size:.9rem;color:var(--muted)}
@media (min-width:52rem){figure.photo,figure.cover,figure.grid,figure.route,figure.video{margin-left:-4rem;margin-right:-4rem}}
";

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn places_are_numbered_pins_on_their_map_seen_from_town_height() {
        let cache = std::env::temp_dir().join(format!("picasso-places-map-{}", std::process::id()));
        // A single place is seen from the closest zoom allowed, drawn one closer and twice as sharp.
        let (lat, lon) = (37.1773, -3.5986);
        let zoom = PLACES_MAX_ZOOM + 1;
        let (x, y) = crate::geo::latlon_to_world(lat, lon, zoom);
        let (tile_x, tile_y) = (
            (x / crate::geo::TILE_PX) as u32,
            (y / crate::geo::TILE_PX) as u32,
        );
        let side = crate::geo::TILE_PX as u32;
        let grey = image::RgbaImage::from_pixel(side, side, image::Rgba([200, 200, 200, 255]));
        for tx in tile_x - 4..=tile_x + 4 {
            for ty in tile_y - 3..=tile_y + 3 {
                let path = cache.join(format!("tiles/{zoom}/{tx}/{ty}.png"));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                grey.save(&path).unwrap();
            }
        }
        let tiles = MapTiles {
            source: crate::geo::MapSource::OpenStreetMap,
            key: String::new(),
            cache: cache.clone(),
        };
        let map = places_map(&[(lat, lon)], &tiles).unwrap();
        let (w, h) = (map.width(), map.height());
        assert_eq!(
            (w, h),
            (
                ROUTE_SIZE.0 as u32 * ROUTE_SCALE,
                ROUTE_SIZE.1 as u32 * ROUTE_SCALE
            )
        );
        assert_eq!(map.get_pixel(4, 4).0, [200, 200, 200, 255], "the tiles");
        let [r, g, b] = ROUTE_INK;
        assert_eq!(
            map.get_pixel(w / 2 - 18, h / 2).0,
            [r, g, b, 255],
            "the pin, in the middle"
        );
        let white = (w / 2 - 10..w / 2 + 10)
            .flat_map(|x| (h / 2 - 14..h / 2 + 14).map(move |y| (x, y)))
            .filter(|&(x, y)| map.get_pixel(x, y).0[..3].iter().all(|&c| c > 220))
            .count();
        assert!(white > 20, "its number, in white: {white} pixels");
        assert!(places_map(&[], &tiles).is_none());
        let _ = std::fs::remove_dir_all(cache);
    }

    #[test]
    fn names_from_titles_and_files_work_on_every_system() {
        assert_eq!(folder_name("Midtown: Day 1 / 2025?"), "Midtown Day 1 2025");
        assert_eq!(folder_name("Con"), "Con_");
        assert_eq!(folder_name("Trip."), "Trip");
        assert_eq!(folder_name("..."), "Story");
        assert_eq!(folder_name("古都の春"), "古都の春");
        assert_eq!(
            folder_name(&format!("{}.b", "a".repeat(79))),
            "a".repeat(79),
            "no dot left at the end once shortened"
        );
        assert_eq!(portable_name("aux.jpg"), "aux_.jpg");
        assert_eq!(portable_name("com1.tar.gz"), "com1_.tar.gz");
        assert_eq!(portable_name("LPT9"), "LPT9_");
        assert_eq!(portable_name("a:b.jpg"), "a b.jpg");
        assert_eq!(portable_name("photo. "), "photo");
        for kept in [
            "Console.jpg",
            "COM10.jpg",
            "nul-trip.jpg",
            "IMG_0001.JPG",
            "Día 1.heic",
        ] {
            assert_eq!(portable_name(kept), kept);
        }
    }

    fn story() -> Story {
        Story {
            id: 1,
            trip_id: 1,
            title: "Temple <in> spring".into(),
            subtitle: String::new(),
            introduction: String::new(),
            conclusion: String::new(),
            author: "Ana".into(),
            show_date: true,
            dates: None,
            cover: None,
            cover_crop: crate::trip::CoverCrop::default(),
            template: crate::trip::DEFAULT_TEMPLATE.into(),
            archived: false,
            finished: false,
            revision: 1,
            updated_at: 0,
        }
    }

    fn words() -> Words {
        Words {
            lang: "en",
            untitled: "Untitled story".into(),
            unavailable: "Photo unavailable".into(),
            video_unavailable: "Video unavailable".into(),
            contents: "Contents".into(),
            watch: "Watch on YouTube".into(),
        }
    }

    #[test]
    fn practical_info_and_links_are_escaped_and_only_web_addresses_followed() {
        let blocks = vec![
            StoryBlock::new(Block::Info {
                title: "Getting <there>".into(),
                items: vec![
                    ("Train".into(), "2 h, *book ahead*".into()),
                    (" ".into(), " ".into()),
                ],
            }),
            StoryBlock::new(Block::Info {
                title: " ".into(),
                items: vec![(String::new(), String::new())],
            }),
            StoryBlock::new(Block::Link {
                url: "https://example.com/?a=1&b=2".into(),
                title: "Ferry \"times\"".into(),
                note: "Summer only".into(),
            }),
            StoryBlock::new(Block::Link {
                url: "javascript:alert(1)".into(),
                title: "Trick".into(),
                note: String::new(),
            }),
        ];
        let (html, _) = page(
            &story(),
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(html.contains("<aside class=\"info\">\n<h3>Getting &lt;there&gt;</h3>\n<dl>\n<dt>Train</dt><dd>2 h, <em>book ahead</em></dd>\n</dl>\n</aside>"), "{html}");
        assert_eq!(
            html.matches("<aside").count(),
            1,
            "an empty block draws nothing"
        );
        assert!(html.contains("<p class=\"link\"><a href=\"https://example.com/?a=1&amp;b=2\" rel=\"noopener\">Ferry &quot;times&quot;</a><br><span class=\"note\">Summer only</span></p>"));
        assert!(html.contains("<p class=\"link\">Trick</p>") && !html.contains("javascript:"));
        let (md, _) = markdown(
            &story(),
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(
            md.contains("**Getting &lt;there&gt;**\n\n- **Train:** 2 h, *book ahead*\n\n"),
            "{md}"
        );
        assert!(
            md.contains("[Ferry \"times\"](<https://example.com/?a=1&b=2>) — Summer only")
                && md.contains("Trick\n\n")
                && !md.contains("javascript:"),
            "{md}"
        );
    }

    #[test]
    fn a_youtube_video_is_a_card_that_plays_it_on_youtube_and_fetches_nothing() {
        let blocks = vec![
            StoryBlock::new(Block::YouTube {
                url: "https://youtu.be/abc-DEF_123?t=90".into(),
                caption: "The \"ferry\" leaving".into(),
            }),
            StoryBlock::new(Block::YouTube {
                url: "https://www.youtube.com/shorts/xyz-UVW_789".into(),
                caption: " ".into(),
            }),
            StoryBlock::new(Block::YouTube {
                url: "javascript:alert('youtu.be/abc-DEF_123')".into(),
                caption: "Trick".into(),
            }),
            StoryBlock::new(Block::YouTube {
                url: String::new(),
                caption: String::new(),
            }),
        ];
        let (html, outcome) = page(
            &story(),
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert_eq!(outcome, Outcome::default());
        assert!(
            html.contains(
                "<figure class=\"youtube\"><a class=\"play\" href=\"https://www.youtube.com/watch?v=abc-DEF_123&amp;t=90s\" rel=\"noopener\"><span class=\"button\" aria-hidden=\"true\"></span><span>Watch on YouTube · 1:30</span></a><figcaption>The &quot;ferry&quot; leaving</figcaption></figure>"
            ),
            "{html}"
        );
        assert!(html.contains("href=\"https://www.youtube.com/watch?v=xyz-UVW_789\" rel=\"noopener\"><span class=\"button\" aria-hidden=\"true\"></span><span>Watch on YouTube</span></a></figure>"), "{html}");
        assert!(
            html.contains("<figure class=\"youtube\"><figcaption>Trick</figcaption></figure>")
                && !html.contains("javascript:"),
            "{html}"
        );
        assert_eq!(
            html.matches("<figure class=\"youtube\"").count(),
            3,
            "an empty block draws nothing"
        );
        assert!(
            !html.contains("<iframe") && !html.contains("src=\"http") && !html.contains("url(http"),
            "the page fetches nothing from YouTube"
        );
        let (story, words) = (story(), words());
        let check = preflight(&Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &HashMap::new(),
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        });
        assert_eq!(
            (check.not_youtube, check.first[5], check.blocked(false)),
            (2, Some(2), false),
            "the trick and the empty one, only a warning"
        );
        let (md, _) = markdown(
            &story,
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words,
        );
        assert!(md.contains("▶ [The \"ferry\" leaving](<https://www.youtube.com/watch?v=abc-DEF_123&t=90s>)\n\n"), "{md}");
        assert!(
            md.contains("▶ [Watch on YouTube](<https://www.youtube.com/watch?v=xyz-UVW_789>)\n\n")
                && md.contains("Trick\n\n")
                && !md.contains("javascript:"),
            "{md}"
        );
    }

    #[test]
    fn a_table_leaves_out_its_empty_rows_and_columns_keeps_its_widths_and_escapes_its_cells() {
        let rows = |cells: &[&[&str]]| {
            cells
                .iter()
                .map(|row| row.iter().map(|cell| cell.to_string()).collect())
                .collect::<Vec<Vec<String>>>()
        };
        let blocks = vec![
            StoryBlock::new(Block::Table {
                header: true,
                rows: rows(&[
                    &["", "Ferry", "Leaves"],
                    &[" ", "", ""],
                    &["", "<Seaport>", "9:00\n*9:30*"],
                ]),
                widths: vec![20, 20, 60],
                caption: "In \"summer\"".into(),
            }),
            StoryBlock::new(Block::Table {
                header: false,
                rows: rows(&[&["a|b", "`c|d`"]]),
                widths: Vec::new(),
                caption: String::new(),
            }),
            StoryBlock::new(Block::Table {
                header: true,
                rows: rows(&[&["", ""], &["", " "]]),
                widths: Vec::new(),
                caption: "Nothing".into(),
            }),
        ];
        let (html, _) = page(
            &story(),
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        let first = "<figure class=\"table\">\n<table><colgroup><col style=\"width:25%\"><col style=\"width:75%\"></colgroup><thead><tr><th scope=\"col\">Ferry</th><th scope=\"col\">Leaves</th></tr></thead>\
                     <tbody><tr><td>&lt;Seaport&gt;</td><td>9:00<br><em>9:30</em></td></tr></tbody></table>\n<figcaption>In &quot;summer&quot;</figcaption>\n</figure>";
        assert!(html.contains(first), "{html}");
        assert!(
            html.contains(
                "<table><tbody><tr><td>a|b</td><td><code>c|d</code></td></tr></tbody></table>"
            ),
            "no header row: {html}"
        );
        assert_eq!(
            html.matches("<figure class=\"table\">").count(),
            2,
            "an empty table draws nothing"
        );
        let (md, _) = markdown(
            &story(),
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(md.contains("| Ferry | Leaves |\n| --- | --- |\n| &lt;Seaport&gt; | 9:00<br>*9:30* |\n\n*In \"summer\"*\n\n"), "{md}");
        assert!(
            md.contains("|  |  |\n| --- | --- |\n| a\\|b | `c\\|d` |\n\n"),
            "{md}"
        );
        assert!(!md.contains("Nothing"));
    }

    #[test]
    fn small_photos_and_a_missing_cover_are_only_warnings() {
        let folder = std::env::temp_dir().join(format!("picasso-small-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let small = folder.join("small.jpg");
        image::RgbImage::from_pixel(800, 600, image::Rgb([90, 120, 150]))
            .save(&small)
            .unwrap();
        let large = Path::new(env!("CARGO_MANIFEST_DIR")).join("images/banner.jpg");
        let sources = HashMap::from([
            (1, Some((small, Settings::default(), 0))),
            (2, Some((large, Settings::default(), 0))),
        ]);
        let mut first = MediaUse::new(2);
        first.alt = "Harbor".into();
        let mut second = MediaUse::new(1);
        second.alt = "Boats".into();
        let blocks = [
            StoryBlock::new(Block::Photo(first)),
            StoryBlock::new(Block::Photo(second)),
        ];
        let mut story = story();
        let words = words();
        let check = preflight(&Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        });
        assert_eq!(
            (check.low_res, check.first[4], check.no_cover),
            (1, Some(1), true)
        );
        assert!(!check.blocked(false), "neither stops an export");
        story.cover = Some(2);
        let check = preflight(&Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        });
        assert!(!check.no_cover);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn each_template_changes_the_page_but_not_its_blocks() {
        let blocks = vec![
            StoryBlock::new(Block::Heading("Getting there".into())),
            StoryBlock::new(Block::Paragraph("Take the early train.".into())),
            StoryBlock::new(Block::Heading("Where to eat".into())),
        ];
        let render = |template: &str| {
            let story = Story {
                template: template.into(),
                ..story()
            };
            page(
                &story,
                None,
                &blocks,
                &HashMap::new(),
                &HashMap::new(),
                &HashMap::new(),
                &words(),
            )
            .0
        };
        let pages: Vec<String> = crate::trip::TEMPLATES
            .iter()
            .map(|code| render(code))
            .collect();
        for (n, html) in pages.iter().enumerate() {
            assert!(html.contains(&format!("<body class=\"{}\">", crate::trip::TEMPLATES[n])));
            assert!(
                html.contains("<h2 id=\"section-2\">Where to eat</h2>")
                    && html.contains("Take the early train.")
            );
            assert!(
                pages
                    .iter()
                    .enumerate()
                    .all(|(m, other)| m == n || other != html),
                "every template looks different"
            );
        }
        let guide = &pages[2];
        assert!(
            guide.contains("<nav class=\"contents\"")
                && guide.contains("<a href=\"#section-1\">Getting there</a>")
        );
        assert!(
            !pages[0].contains("<nav"),
            "only the guide lists its sections"
        );
        assert_eq!(
            render("unknown"),
            pages[0],
            "an unknown template reads as the journal"
        );

        let guide_story = Story {
            template: "guide".into(),
            ..story()
        };
        let (md, _) = markdown(
            &guide_story,
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(md.contains("**Contents**\n\n1. Getting there\n2. Where to eat\n"));
    }

    #[test]
    fn a_route_on_its_map_is_a_picture_with_the_map_credit() {
        let route = vec![vec![[3_500_000, 13_500_000], [3_510_000, 13_510_000]]];
        let blocks = vec![StoryBlock::new(Block::Route {
            caption: "Walk <1>".into(),
            source: String::new(),
            route,
        })];
        let image = WebImage {
            file: "images/r.jpg".into(),
            width: 1440,
            height: 800,
        };
        let maps = HashMap::from([(
            blocks[0].uid.clone(),
            RouteImage {
                image,
                credit: "© OpenStreetMap contributors",
            },
        )]);
        let (html, _) = page(
            &story(),
            None,
            &blocks,
            &HashMap::new(),
            &maps,
            &HashMap::new(),
            &words(),
        );
        assert!(html.contains(
            "<img src=\"images/r.jpg\" width=\"1440\" height=\"800\" alt=\"Walk &lt;1&gt;\""
        ));
        assert!(html.contains("<small class=\"credit\">© OpenStreetMap contributors</small>"));
        let (drawn, _) = page(
            &story(),
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(
            drawn.contains("<svg") && !drawn.contains("<img"),
            "without its map, the route is drawn on its own"
        );
        let (text, _) = markdown(
            &story(),
            None,
            &blocks,
            &HashMap::new(),
            &maps,
            &HashMap::new(),
            &words(),
        );
        assert!(text.contains("![Walk <1>](images/r.jpg)") || text.contains("](images/r.jpg)"));
    }

    #[test]
    fn text_is_escaped_and_paragraphs_kept() {
        let blocks = [
            StoryBlock::new(Block::Heading("Day 1 & 2".into())),
            StoryBlock::new(Block::Paragraph(
                "First \"line\"\nsecond\n\n<script>x</script>".into(),
            )),
        ];
        let (html, _) = page(
            &story(),
            Some("1 – 3 March"),
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(html.contains("<title>Temple &lt;in&gt; spring</title>"));
        assert!(html.contains("<h2 id=\"section-1\">Day 1 &amp; 2</h2>"));
        assert!(html.contains("<p>First &quot;line&quot;<br>\nsecond</p>"));
        assert!(html.contains("<p>&lt;script&gt;x&lt;/script&gt;</p>"));
        assert!(!html.contains("<script>"));
        assert!(html.contains("<p class=\"byline\">Ana · 1 – 3 March</p>"));
    }

    #[test]
    fn the_introduction_opens_and_the_conclusion_closes_the_story() {
        let mut story = story();
        story.introduction = "Why we went".into();
        story.conclusion = "We'll be back".into();
        let blocks = [StoryBlock::new(Block::Heading("Day 1".into()))];
        let (html, _) = page(
            &story,
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        let at = |text: &str| html.find(text).unwrap();
        assert!(
            at("</header>") < at("Why we went")
                && at("Why we went") < at("<h2 id=\"section-1\">Day 1</h2>")
                && at("<h2 id=\"section-1\">Day 1</h2>") < at("We&#39;ll be back")
        );
        let (text, _) = markdown(
            &story,
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(
            text.find("Why we went").unwrap() < text.find("## Day 1").unwrap()
                && text.find("## Day 1").unwrap() < text.find("We'll be back").unwrap()
        );
        let (plain, _) = page(
            &self::story(),
            None,
            &blocks,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(
            !plain.contains("<section"),
            "left empty, neither is written"
        );
    }

    #[test]
    fn missing_photos_are_shown_and_counted_never_left_out() {
        let mut shown = MediaUse::new(1);
        shown.alt = "A \"red\" gate".into();
        shown.caption = "Fushimi".into();
        let blocks = [
            StoryBlock::new(Block::Photo(shown)),
            StoryBlock::new(Block::Gallery(vec![MediaUse::new(2), MediaUse::new(1)])),
            StoryBlock::new(Block::Unknown {
                kind: "map".into(),
                version: 9,
                payload: "{}".into(),
                media: Vec::new(),
            }),
        ];
        let images = HashMap::from([(
            1,
            WebImage {
                file: "images/ab.jpg".into(),
                width: 1600,
                height: 1067,
            },
        )]);
        let (html, outcome) = page(
            &story(),
            None,
            &blocks,
            &images,
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert_eq!(
            outcome,
            Outcome {
                missing: 1,
                unknown: 1
            }
        );
        assert!(html.contains("<img src=\"images/ab.jpg\" width=\"1600\" height=\"1067\" alt=\"A &quot;red&quot; gate\""));
        assert!(html.contains("<figcaption>Fushimi</figcaption>"));
        assert!(html.contains("<div class=\"missing\">Photo unavailable</div>"));
        assert!(
            html.contains("<p class=\"byline\">Ana</p>"),
            "the author alone without dates"
        );
    }

    #[test]
    fn repeated_problems_are_counted_once_each_and_go_away_once_repaired() {
        let photo = Path::new(env!("CARGO_MANIFEST_DIR")).join("images/banner.jpg");
        let mut blocks = vec![
            StoryBlock::new(Block::Photo(MediaUse::new(1))),
            StoryBlock::new(Block::Gallery(vec![MediaUse::new(2), MediaUse::new(3)])),
            StoryBlock::new(Block::Photo(MediaUse::new(3))),
        ];
        let mut sources = HashMap::from([
            (1, Some((photo.clone(), Settings::default(), 0))),
            (2, None),
            (3, None),
        ]);
        let (mut story, words) = (story(), words());
        story.cover = Some(1);
        let check = preflight(&Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        });
        assert_eq!(
            (check.missing, check.first[0], check.no_alt, check.first[1]),
            (3, Some(1), 1, Some(0)),
            "one line for each kind, pointing at its first block"
        );
        assert!(check.blocked(false));

        // The files are found again and every photo described: checked again, nothing is left.
        for media_id in [2, 3] {
            sources.insert(media_id, Some((photo.clone(), Settings::default(), 0)));
        }
        for block in &mut blocks {
            match &mut block.block {
                Block::Photo(media) => media.alt = "Harbor".into(),
                Block::Gallery(media) => media
                    .iter_mut()
                    .for_each(|media| media.alt = "Boats".into()),
                _ => {}
            }
        }
        let check = preflight(&Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        });
        assert_eq!(
            (check.missing, check.no_alt, check.first[0], check.first[1]),
            (0, 0, None, None)
        );
        assert!(!check.blocked(false));
    }

    #[test]
    fn a_page_is_written_with_rendered_photos_beside_it() {
        let folder = std::env::temp_dir().join(format!("picasso-story-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let photo = Path::new(env!("CARGO_MANIFEST_DIR")).join("images/banner.jpg");
        let sources = HashMap::from([(1, Some((photo, Settings::default(), 0))), (2, None)]);
        let blocks = [
            StoryBlock::new(Block::Photo(MediaUse::new(1))),
            StoryBlock::new(Block::Photo(MediaUse::new(2))),
        ];
        let (story, words) = (story(), words());
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let check = preflight(&page);
        assert_eq!(
            check,
            Preflight {
                missing: 1,
                no_alt: 1,
                no_cover: true,
                first: [Some(1), Some(0), None, None, None, None, None],
                photos: 1,
                ..Preflight::default()
            }
        );
        assert!(
            check.blocked(false) && !check.blocked(true),
            "missing photos wait for the user"
        );
        let (index, outcome) = write_story(
            &folder,
            Format::Html,
            Profile::default(),
            &page,
            &Progress::default(),
        )
        .unwrap();
        assert_eq!(outcome.missing, 1);
        let html = std::fs::read_to_string(&index).unwrap();
        let file = html
            .split("src=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert!(
            file.starts_with("images/") && folder.join(file).is_file(),
            "{file}"
        );
        let jpeg = std::fs::read(folder.join(file)).unwrap();
        assert!(
            !jpeg.windows(4).any(|w| w == b"Exif"),
            "no camera metadata in the page's photos"
        );
        let text = std::fs::read_to_string(folder.join("manifest.json")).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            (manifest["story"].as_i64(), manifest["revision"].as_i64()),
            (Some(1), Some(1))
        );
        assert_eq!(
            manifest["profile"]["version"].as_u64(),
            Some(u64::from(Profile::VERSION))
        );
        assert_eq!(
            manifest["photos"].as_array().unwrap().len(),
            1,
            "only photos that were rendered"
        );
        assert_eq!(manifest["photos"][0]["file"].as_str(), Some(file));
        assert!(!text.contains("banner"), "no source paths or names");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_video_is_exported_as_the_part_chosen_starting_on_its_poster() {
        let work = std::env::temp_dir().join(format!("picasso-story-video-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).unwrap();
        let clip = work.join("clip.mp4");
        if !crate::video::makes_web_video() || !crate::video::test_clip(&clip, 3) {
            return;
        }
        let mut item = MediaUse::new(5);
        item.caption = "Waves".into();
        item.alt = "The sea".into();
        let blocks = [
            StoryBlock::new(Block::Video {
                media: item.clone(),
                start: 1_000,
                end: 2_000,
            }),
            StoryBlock::new(Block::Video {
                media: item,
                start: 1_000,
                end: 2_000,
            }),
            StoryBlock::new(Block::Video {
                media: MediaUse::new(6),
                start: 0,
                end: 0,
            }),
        ];
        let videos = Videos {
            sources: HashMap::from([(5, Some((clip.clone(), 3.0))), (6, None)]),
            cache: Some(work.join("cache")),
        };
        let (story, words, sources) = (story(), words(), HashMap::new());
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &videos,
        };
        let check = preflight(&page);
        assert_eq!(
            (
                check.missing,
                check.photos,
                check.videos,
                check.video_ms,
                check.first[0]
            ),
            (1, 2, 2, 2_000, Some(2)),
            "each block counts; the part is made once"
        );
        assert!(
            check.blocked(false) && !check.blocked(true),
            "a missing video waits for the user like a photo"
        );

        let folder = work.join("html");
        let (index, outcome) = write_story(
            &folder,
            Format::Html,
            Profile::default(),
            &page,
            &Progress::default(),
        )
        .unwrap();
        assert_eq!(outcome.missing, 1);
        let html = std::fs::read_to_string(&index).unwrap();
        let attr = |name: &str| {
            html.split("<video ")
                .nth(1)
                .unwrap()
                .split(&format!(" {name}=\""))
                .nth(1)
                .unwrap()
                .split('"')
                .next()
                .unwrap()
                .to_string()
        };
        let (file, poster) = (attr("src"), attr("poster"));
        assert!(
            file.starts_with("videos/")
                && poster.starts_with("images/")
                && folder.join(&poster).is_file(),
            "{file} {poster}"
        );
        let made = crate::video::info(&folder.join(&file)).unwrap();
        assert!(
            made.video_codec == "h264" && (made.duration - 1.0).abs() < 0.3,
            "{made:?}"
        );
        assert_eq!(html.matches("<video ").count(), 2);
        assert!(
            html.contains("aria-label=\"The sea\"")
                && html.contains("<figcaption>Waves</figcaption>")
                && html.contains("Video unavailable"),
            "{html}"
        );
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(folder.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(
            manifest["videos"]["parts"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(
            manifest["videos"]["parts"][0]["file"].as_str(),
            Some(file.as_str())
        );
        assert_eq!(
            manifest["photos"].as_array().map(Vec::len),
            Some(0),
            "a poster isn't a photo of the Story"
        );

        // Markdown links its poster to the part, made once and kept.
        let folder = work.join("markdown");
        let (index, _) = write_story(
            &folder,
            Format::Markdown,
            Profile::default(),
            &page,
            &Progress::default(),
        )
        .unwrap();
        let markdown = std::fs::read_to_string(&index).unwrap();
        assert!(
            markdown.contains(&format!("[![The sea]({poster})]({file})"))
                && markdown.contains("*Waves*")
                && markdown.contains("*Video unavailable*"),
            "{markdown}"
        );
        assert_eq!(std::fs::read_dir(work.join("cache")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&work);
    }

    #[test]
    fn a_cropped_cover_is_a_picture_of_its_own_and_the_photo_stays_whole() {
        let folder =
            std::env::temp_dir().join(format!("picasso-story-cover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let photo = Path::new(env!("CARGO_MANIFEST_DIR")).join("images/banner.jpg");
        let sources = HashMap::from([(1, Some((photo, Settings::default(), 0)))]);
        let blocks = [StoryBlock::new(Block::Photo(MediaUse::new(1)))];
        let mut story = story();
        story.cover = Some(1);
        story.cover_crop = crate::trip::CoverCrop([2_500, 0, 7_500, 5_000]);
        assert_eq!(story.cover_key(), Some(-1));
        let words = words();
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let (index, outcome) = write_story(
            &folder,
            Format::Html,
            Profile::default(),
            &page,
            &Progress::default(),
        )
        .unwrap();
        assert_eq!(outcome.missing, 0);
        let html = std::fs::read_to_string(&index).unwrap();
        let size = |class: &str| {
            let at = html.find(&format!("<figure class=\"{class}\">")).unwrap();
            let tag = &html[at..];
            let number = |name: &str| {
                tag.split(&format!("{name}=\""))
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<u32>()
                    .unwrap()
            };
            (number("width"), number("height"))
        };
        let (cover, whole) = (size("cover"), size("photo"));
        assert_eq!(cover.0, whole.0 / 2, "half the width");
        assert_eq!(cover.1, whole.1 / 2, "half the height");
        let text = std::fs::read_to_string(folder.join("manifest.json")).unwrap();
        let manifest: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            manifest["photos"].as_array().unwrap().len(),
            1,
            "the source is listed once"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn unreadable_photos_wait_for_the_user_like_missing_ones() {
        let folder = std::env::temp_dir().join(format!("picasso-story-bad-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let bad = folder.join("bad.jpg");
        std::fs::write(&bad, b"not a photo").unwrap();
        let mut described = MediaUse::new(1);
        described.alt = "Something".into();
        let sources = HashMap::from([(1, Some((bad, Settings::default(), 0)))]);
        let blocks = [
            StoryBlock::new(Block::Heading("Day 1".into())),
            StoryBlock::new(Block::Photo(described)),
        ];
        let (story, words) = (story(), words());
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let check = preflight(&page);
        assert_eq!(
            (
                check.unreadable,
                check.missing,
                check.photos,
                check.first[3]
            ),
            (1, 0, 0, Some(1))
        );
        assert!(check.blocked(false) && !check.blocked(true));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_size_estimate_grows_with_photos_size_and_quality() {
        let small = Profile {
            edge: 1200,
            quality: 60,
        };
        let large = Profile {
            edge: 2400,
            quality: 95,
        };
        assert!(estimated_bytes(0, 0, small) > 0, "the page itself");
        assert!(estimated_bytes(10, 0, small) < estimated_bytes(20, 0, small));
        assert!(estimated_bytes(10, 0, small) < estimated_bytes(10, 0, large));
        // A 1600 px JPEG at 85 is typically 300–500 KB; the estimate errs high.
        let one =
            estimated_bytes(1, 0, Profile::default()) - estimated_bytes(0, 0, Profile::default());
        assert!((400_000..1_000_000).contains(&one), "{one}");
        // 1080p H.264 is typically 4–6 megabits a second.
        let minute = estimated_bytes(0, 60_000, Profile::default())
            - estimated_bytes(0, 0, Profile::default());
        assert_eq!(minute, 60_000_000);
        #[cfg(unix)]
        assert!(free_space(&std::env::temp_dir()).is_some_and(|free| free > 0));
        assert_eq!(free_space(Path::new("/no/such/folder/anywhere")), None);
    }

    #[test]
    fn video_parts_left_half_made_are_cleared_from_the_cache() {
        let cache = std::env::temp_dir().join(format!("picasso-clip-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        std::fs::create_dir_all(&cache).unwrap();
        let (kept, stopped, making) = (
            cache.join("a.mp4"),
            cache.join("b.partial-1-0"),
            cache.join("c.partial-2-0"),
        );
        for file in [&kept, &stopped, &making] {
            std::fs::write(file, b"video").unwrap();
        }
        let long_ago = std::time::SystemTime::now() - HALF_MADE_AGE * 2;
        for file in [&kept, &stopped] {
            std::fs::File::options()
                .write(true)
                .open(file)
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
        }
        trim_clips(&cache, Path::new("none.mp4"));
        assert!(
            kept.is_file(),
            "a whole part is kept while the cache has room"
        );
        assert!(
            !stopped.exists(),
            "a part left half made long ago is removed"
        );
        assert!(making.is_file(), "a part still being made is left alone");
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn a_grid_keeps_its_columns_and_one_description() {
        let mut first = MediaUse::new(1);
        first.alt = "A boat".into();
        first.caption = "hidden in a grid".into();
        let grid = Block::Grid {
            columns: 2,
            rows: 2,
            caption: "Morning <market>".into(),
            media: vec![first, MediaUse::new(2), MediaUse::new(3)],
        };
        let blocks = [StoryBlock::new(grid)];
        let images = HashMap::from([
            (
                1,
                WebImage {
                    file: "images/a.jpg".into(),
                    width: 10,
                    height: 10,
                },
            ),
            (
                2,
                WebImage {
                    file: "images/b.jpg".into(),
                    width: 10,
                    height: 10,
                },
            ),
        ]);
        let (html, outcome) = page(
            &story(),
            None,
            &blocks,
            &images,
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert_eq!(
            outcome.missing, 1,
            "the third photo is shown as unavailable, not left out"
        );
        assert!(
            html.contains("<figure class=\"grid\" style=\"--cols:2;--ratio:4/3\">"),
            "{html}"
        );
        assert_eq!(html.matches("<img src=\"images/").count(), 2);
        assert!(html.contains("alt=\"A boat\""));
        assert!(html.contains("<figcaption>Morning &lt;market&gt;</figcaption>"));
        assert!(!html.contains("hidden in a grid"));
        let (text, _) = markdown(
            &story(),
            None,
            &blocks,
            &images,
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(
            text.contains("![A boat](images/a.jpg)\n\n![](images/b.jpg)"),
            "{text}"
        );
        assert!(
            text.contains("*Morning &lt;market&gt;*") && !text.contains("hidden"),
            "{text}"
        );
    }

    #[test]
    fn markdown_escapes_its_marks_and_keeps_photos_in_place() {
        let mut photo = MediaUse::new(1);
        photo.alt = "gate [red]".into();
        photo.caption = "*Fushimi*".into();
        let blocks = [
            StoryBlock::new(Block::Heading("# Day 1".into())),
            StoryBlock::new(Block::Paragraph("- not a list\n1. not a number <b>".into())),
            StoryBlock::new(Block::Photo(photo)),
            StoryBlock::new(Block::Photo(MediaUse::new(2))),
            StoryBlock::new(Block::Separator),
        ];
        let images = HashMap::from([(
            1,
            WebImage {
                file: "images/ab.jpg".into(),
                width: 10,
                height: 10,
            },
        )]);
        let (text, outcome) = markdown(
            &story(),
            None,
            &blocks,
            &images,
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert_eq!(outcome.missing, 1);
        assert!(
            text.starts_with("# Temple &lt;in&gt; spring\n\nAna\n\n"),
            "{text}"
        );
        assert!(text.contains("## \\# Day 1\n"));
        assert!(
            text.contains("\\- not a list  \n1\\. not a number &lt;b&gt;\n"),
            "{text}"
        );
        assert!(
            text.contains("![gate \\[red\\]](images/ab.jpg)\n*\\*Fushimi\\**\n"),
            "{text}"
        );
        assert!(text.contains("*Photo unavailable*\n"));
        assert!(text.contains("---\n"));
    }

    #[test]
    fn export_makes_a_new_folder_and_never_replaces_one() {
        let parent = std::env::temp_dir().join(format!("picasso-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(parent.join("Temple in spring")).unwrap();
        std::fs::write(parent.join("Temple in spring/mine.txt"), "keep").unwrap();
        let (story, words, sources) = (story(), words(), HashMap::new());
        let page = Page {
            story: &story,
            dates: None,
            blocks: &[],
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let export = |format| {
            export_story(
                &parent,
                "Temple: in/spring",
                format,
                Profile::default(),
                &page,
                &Progress::default(),
            )
        };
        let (first, _) = export(Format::Html).unwrap();
        assert_eq!(first, parent.join("Temple in spring 2"));
        assert!(first.join("index.html").is_file());
        let (second, _) = export(Format::Markdown).unwrap();
        assert_eq!(second, parent.join("Temple in spring 3"));
        assert!(second.join("story.md").is_file());
        assert_eq!(
            std::fs::read_to_string(parent.join("Temple in spring/mine.txt")).unwrap(),
            "keep"
        );
        let names: Vec<_> = std::fs::read_dir(&parent)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 3, "no staging folder is left: {names:?}");
        let stopped = Progress::default();
        stopped.cancel.store(true, Ordering::Relaxed);
        let photo = HashMap::from([(1, None)]);
        let page = Page {
            story: &story,
            dates: None,
            blocks: &[],
            sources: &photo,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        assert_eq!(
            export_story(
                &parent,
                "Stopped",
                Format::Html,
                Profile::default(),
                &page,
                &stopped
            ),
            Err(CANCELLED.into())
        );
        assert_eq!(
            std::fs::read_dir(&parent).unwrap().count(),
            3,
            "a cancelled export leaves nothing"
        );
        assert_eq!(folder_name(" ..hidden "), "hidden");
        assert_eq!(folder_name("/"), "Story");
        let _ = std::fs::remove_dir_all(&parent);
    }

    /// A photo of `w` × `h` whose colours differ with `n`, so each one's
    /// rendered bytes, and file, are its own.
    fn photo(n: u32, w: u32, h: u32) -> image::RgbImage {
        image::RgbImage::from_fn(w, h, |x, y| {
            image::Rgb([
                (n * 37 % 256) as u8,
                (x * 255 / w) as u8,
                (y * 255 / h) as u8,
            ])
        })
    }

    /// A TIFF-based raw file from a camera no decoder knows, as some
    /// cameras write them: its first directory points at a JPEG preview,
    /// and a second one at the sensor data.
    pub(crate) fn raw_with_preview(jpeg: &[u8], width: u32, height: u32) -> Vec<u8> {
        let entry = |tag: u16, kind: u16, value: u32| {
            let mut bytes = tag.to_le_bytes().to_vec();
            bytes.extend(kind.to_le_bytes());
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(value.to_le_bytes());
            bytes
        };
        let ifd = |entries: &[Vec<u8>]| {
            let mut bytes = (entries.len() as u16).to_le_bytes().to_vec();
            entries.iter().for_each(|entry| bytes.extend(entry));
            bytes.extend(0u32.to_le_bytes());
            bytes
        };
        let root_len = 2 + 7 * 12 + 4;
        let sub_at = 8 + root_len;
        let sub_len = 2 + 5 * 12 + 4;
        let preview_at = sub_at + sub_len;
        let mut out = b"II\x2a\x00".to_vec();
        out.extend(8u32.to_le_bytes());
        out.extend(ifd(&[
            entry(256, 4, width),
            entry(257, 4, height),
            entry(259, 3, 7),
            entry(262, 3, 6),
            entry(273, 4, preview_at),
            entry(279, 4, jpeg.len() as u32),
            entry(330, 4, sub_at),
        ]));
        out.extend(ifd(&[
            entry(256, 4, width * 2),
            entry(257, 4, height * 2),
            entry(259, 3, 1),
            entry(262, 3, 32803),
            entry(273, 4, preview_at),
        ]));
        out.extend(jpeg);
        out
    }

    #[test]
    fn twenty_photos_with_edits_and_a_raw_export_whole_and_offline() {
        let root =
            std::env::temp_dir().join(format!("picasso-export-twenty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (originals, out) = (root.join("photos"), root.join("out"));
        std::fs::create_dir_all(&originals).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        // 18 plain photos, landscape and portrait, one of them turned in
        // the library; one with an edit that crops it to its left half and
        // brightens it; and a camera raw file, darkened.
        let mut sources = HashMap::new();
        for n in 1..=18 {
            let (w, h) = if n % 2 == 0 { (800, 1200) } else { (1200, 800) };
            let path = originals.join(format!("{n:02}.jpg"));
            photo(n, w, h).save(&path).unwrap();
            sources.insert(
                i64::from(n),
                Some((path, Settings::default(), if n == 17 { 90 } else { 0 })),
            );
        }
        let exposure = crate::edit::Control::from_key("light.exposure").unwrap();
        let mut edit = Settings::default();
        edit.set(crate::edit::Control::CROP_RIGHT, 0.5);
        edit.set(exposure, 0.5);
        sources.insert(18, Some((originals.join("18.jpg"), edit, 0)));
        let mut raw_edit = Settings::default();
        raw_edit.set(exposure, -0.5);
        let mut preview = Vec::new();
        image::DynamicImage::ImageRgb8(photo(19, 1200, 800))
            .write_to(
                &mut std::io::Cursor::new(&mut preview),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        let raw = originals.join("19.3fr");
        std::fs::write(&raw, raw_with_preview(&preview, 1200, 800)).unwrap();
        sources.insert(19, Some((raw, raw_edit, 0)));
        let twentieth = originals.join("古都 #20 (copy).jpg");
        photo(20, 1200, 800).save(&twentieth).unwrap();
        sources.insert(20, Some((twentieth, Settings::default(), 0)));
        let digest = |sources: &HashMap<i64, Source>| -> Vec<String> {
            let mut all: Vec<_> = sources
                .values()
                .flatten()
                .map(|(path, _, _)| key(&std::fs::read(path).unwrap()))
                .collect();
            all.sort();
            all
        };
        let before = digest(&sources);

        let described = |n: i64| {
            let mut media = MediaUse::new(n);
            media.alt = format!("Photo {n}");
            media
        };
        let blocks = [
            StoryBlock::new(Block::Heading("Day 1".into())),
            StoryBlock::new(Block::Paragraph("Rain, then sun.".into())),
            StoryBlock::new(Block::Photo(described(1))),
            StoryBlock::new(Block::Gallery((2..=7).map(described).collect())),
            StoryBlock::new(Block::Grid {
                columns: 2,
                rows: 2,
                caption: "Market".into(),
                media: (8..=11).map(described).collect(),
            }),
            StoryBlock::new(Block::Heading("Day 2".into())),
            StoryBlock::new(Block::Gallery((12..=16).map(described).collect())),
            StoryBlock::new(Block::Photo(described(17))),
            StoryBlock::new(Block::Photo(described(18))),
            StoryBlock::new(Block::Photo(described(19))),
            StoryBlock::new(Block::Photo(described(20))),
        ];
        let story = Story {
            cover: Some(2),
            ..story()
        };
        let words = words();
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let check = preflight(&page);
        assert_eq!(
            (
                check.photos,
                check.missing,
                check.unreadable,
                check.no_alt,
                check.blocked(false)
            ),
            (20, 0, 0, 0, false),
            "{check:?}"
        );

        let profile = Profile {
            edge: 1000,
            quality: 85,
        };
        for format in [Format::Html, Format::Markdown] {
            let (folder, outcome) = export_story(
                &out,
                "Twenty photos",
                format,
                profile,
                &page,
                &Progress::default(),
            )
            .unwrap();
            assert_eq!(outcome, Outcome::default(), "every photo shown");
            let (text, links): (String, Vec<String>) = match format {
                Format::Html => {
                    let html = std::fs::read_to_string(folder.join("index.html")).unwrap();
                    let links = html
                        .split("src=\"")
                        .skip(1)
                        .map(|rest| rest.split('"').next().unwrap().to_string())
                        .collect();
                    (html, links)
                }
                Format::Markdown => {
                    let md = std::fs::read_to_string(folder.join("story.md")).unwrap();
                    let links = md
                        .split("](")
                        .skip(1)
                        .map(|rest| rest.split(')').next().unwrap().to_string())
                        .collect();
                    (md, links)
                }
            };
            assert!(
                !text.contains("http")
                    && !text.contains("file:")
                    && !text.contains(originals.to_str().unwrap()),
                "nothing outside the folder"
            );
            let distinct: std::collections::HashSet<_> = links.iter().collect();
            assert_eq!(
                distinct.len(),
                20,
                "{format:?}: one picture a photo, the cover reusing its photo's"
            );
            for link in &links {
                assert!(
                    link.starts_with("images/") && !link.contains(".."),
                    "{link}"
                );
                assert!(folder.join(link).is_file(), "{link}");
            }
            let manifest: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(folder.join("manifest.json")).unwrap(),
            )
            .unwrap();
            let photos = manifest["photos"].as_array().unwrap();
            assert_eq!(photos.len(), 20);
            let size = |media: i64| {
                let entry = photos
                    .iter()
                    .find(|entry| entry["media"].as_i64() == Some(media))
                    .unwrap();
                let file = folder.join(entry["file"].as_str().unwrap());
                let jpeg = std::fs::read(&file).unwrap();
                assert!(
                    !jpeg.windows(4).any(|w| w == b"Exif"),
                    "no camera details in {file:?}"
                );
                let (w, h) = image::image_dimensions(&file).unwrap();
                assert_eq!(
                    (entry["width"].as_u64(), entry["height"].as_u64()),
                    (Some(u64::from(w)), Some(u64::from(h)))
                );
                (w, h)
            };
            assert_eq!(size(1), (1000, 667), "landscape fits the edge");
            assert_eq!(size(2), (667, 1000), "portrait fits the edge");
            assert_eq!(size(17), (667, 1000), "turned in the library");
            assert_eq!(size(18), (333, 1000), "the left half of a portrait photo");
            assert_eq!(size(19), (1000, 667), "the raw file's picture");
            let brightness = |pixels: image::GrayImage| {
                pixels.pixels().map(|p| u64::from(p[0])).sum::<u64>()
                    / u64::from(pixels.width() * pixels.height())
            };
            let entry = photos
                .iter()
                .find(|entry| entry["media"].as_i64() == Some(19))
                .unwrap();
            let exported = image::open(folder.join(entry["file"].as_str().unwrap()))
                .unwrap()
                .to_luma8();
            let original = image::DynamicImage::ImageRgb8(photo(19, 1200, 800)).to_luma8();
            assert!(
                brightness(exported) + 10 < brightness(original),
                "the raw file's edit is applied"
            );
        }
        assert_eq!(digest(&sources), before, "the originals are untouched");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn an_export_cut_short_by_a_crash_is_cleared_by_the_next_and_earlier_ones_stay() {
        let parent =
            std::env::temp_dir().join(format!("picasso-export-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(parent.join("Temple")).unwrap();
        std::fs::write(parent.join("Temple/index.html"), "the earlier export").unwrap();
        // One left by a Picasso that has stopped, and one another Picasso is still writing.
        let mut ended = std::process::Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let crashed = parent.join(format!(".Temple.partial-{}", ended.id()));
        let running = parent.join(format!(
            ".Temple.partial-{}",
            std::os::unix::process::parent_id()
        ));
        for staging in [&crashed, &running] {
            std::fs::create_dir_all(staging.join("images")).unwrap();
            std::fs::write(staging.join("images/half.jpg"), "half written").unwrap();
        }
        let (story, words, sources) = (story(), words(), HashMap::new());
        let blocks = [StoryBlock::new(Block::Paragraph("Hello".into()))];
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let (folder, _) = export_story(
            &parent,
            "Temple",
            Format::Html,
            Profile::default(),
            &page,
            &Progress::default(),
        )
        .unwrap();
        assert_eq!(folder, parent.join("Temple 2"));
        assert!(!crashed.exists(), "what a stopped export left is cleared");
        assert!(
            running.join("images/half.jpg").is_file(),
            "an export still being written is left alone"
        );
        assert_eq!(
            std::fs::read_to_string(parent.join("Temple/index.html")).unwrap(),
            "the earlier export"
        );
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn a_photo_changed_while_exporting_stops_it_and_leaves_nothing() {
        use std::io::Write as _;
        let root =
            std::env::temp_dir().join(format!("picasso-export-changed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let out = root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let (first, large) = (root.join("first.jpg"), root.join("large.jpg"));
        photo(1, 600, 400).save(&first).unwrap();
        photo(2, 3000, 2000).save(&large).unwrap();
        // The first photo, then three slow ones while its file changes.
        let mut sources = HashMap::from([(1, Some((first.clone(), Settings::default(), 0)))]);
        for n in 2..=4 {
            sources.insert(n, Some((large.clone(), Settings::default(), 0)));
        }
        let blocks: Vec<_> = (1..=4)
            .map(|n| StoryBlock::new(Block::Photo(MediaUse::new(n))))
            .collect();
        let (story, words) = (story(), words());
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let progress = Progress::default();
        let finished = AtomicBool::new(false);
        let result = std::thread::scope(|scope| {
            scope.spawn(|| {
                // Once the first photo is rendered and the next begun, its file is saved again.
                while progress.done.load(Ordering::Relaxed) < 2 && !finished.load(Ordering::Relaxed)
                {
                    std::thread::yield_now();
                }
                std::fs::OpenOptions::new()
                    .append(true)
                    .open(&first)
                    .unwrap()
                    .write_all(b"saved again")
                    .unwrap();
            });
            let result = export_story(
                &out,
                "Changed",
                Format::Html,
                Profile::default(),
                &page,
                &progress,
            );
            finished.store(true, Ordering::Relaxed);
            result
        });
        assert_eq!(result, Err(SOURCE_CHANGED.into()));
        assert_eq!(
            std::fs::read_dir(&out).unwrap().count(),
            0,
            "no page made of two versions, and no staging left"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_export_keeps_what_it_started_with_and_the_next_one_shows_the_changes() {
        let root =
            std::env::temp_dir().join(format!("picasso-export-pinned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let out = root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let file = root.join("a.jpg");
        photo(1, 3000, 2000).save(&file).unwrap();
        let (story, words) = (story(), words());
        let page_of = |text: &str, settings: Settings| {
            let blocks = vec![
                StoryBlock::new(Block::Paragraph(text.into())),
                StoryBlock::new(Block::Photo(MediaUse::new(1))),
                StoryBlock::new(Block::Photo(MediaUse::new(2))),
            ];
            let sources = HashMap::from([
                (1, Some((file.clone(), settings.clone(), 0))),
                (2, Some((file.clone(), settings, 0))),
            ]);
            (blocks, sources)
        };
        let shown = |folder: &Path| {
            let html = std::fs::read_to_string(folder.join("index.html")).unwrap();
            let manifest: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(folder.join("manifest.json")).unwrap(),
            )
            .unwrap();
            let first = &manifest["photos"][0];
            (
                html.contains("Before"),
                html.contains("After"),
                (
                    first["width"].as_u64().unwrap(),
                    first["height"].as_u64().unwrap(),
                ),
            )
        };
        let (blocks, sources) = page_of("Before", Settings::default());
        let started = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let progress = Progress::default();
        let mut cropped = Settings::default();
        cropped.set(crate::edit::Control::CROP_RIGHT, 0.5);
        let (first, next) = std::thread::scope(|scope| {
            let running = scope.spawn(|| {
                export_story(
                    &out,
                    "Temple",
                    Format::Html,
                    Profile::default(),
                    &started,
                    &progress,
                )
                .unwrap()
                .0
            });
            // The text and the photo's crop change while it runs; the next export is made of those.
            while progress.done.load(Ordering::Relaxed) < 1 && !running.is_finished() {
                std::thread::yield_now();
            }
            let (blocks, sources) = page_of("After", cropped);
            let changed = Page {
                story: &story,
                dates: None,
                blocks: &blocks,
                sources: &sources,
                words: &words,
                map: None,
                profiles: &HashMap::new(),
                videos: &Videos::default(),
            };
            let first = running.join().unwrap();
            (
                first,
                export_story(
                    &out,
                    "Temple",
                    Format::Html,
                    Profile::default(),
                    &changed,
                    &Progress::default(),
                )
                .unwrap()
                .0,
            )
        });
        assert_ne!(first, next, "a new folder");
        assert_eq!(
            shown(&first),
            (true, false, (1600, 1067)),
            "the first export as it started"
        );
        assert_eq!(
            shown(&next),
            (false, true, (1200, 1600)),
            "the next one with the new text and crop"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_export_is_out_of_date_once_what_the_page_shows_changes_and_not_before() {
        let root = std::env::temp_dir().join(format!("picasso-export-key-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("a.jpg");
        photo(1, 300, 200).save(&file).unwrap();
        let (story, words) = (story(), words());
        let blocks = vec![
            StoryBlock::new(Block::Paragraph("Before".into())),
            StoryBlock::new(Block::Photo(MediaUse::new(1))),
        ];
        let sources = HashMap::from([(1, Some((file.clone(), Settings::default(), 0)))]);
        let key = |story: &Story, blocks: &[StoryBlock], sources: &HashMap<i64, Source>| {
            content_key(&Page {
                story,
                dates: None,
                blocks,
                sources,
                words: &words,
                map: None,
                profiles: &HashMap::new(),
                videos: &Videos::default(),
            })
        };
        let exported = key(&story, &blocks, &sources);

        let saved = Story {
            revision: story.revision + 1,
            updated_at: 99,
            finished: true,
            ..story.clone()
        };
        assert_eq!(
            key(&saved, &blocks, &sources),
            exported,
            "saved again, or marked finished, it shows the same"
        );

        let mut edited = blocks.clone();
        edited[0].block = Block::Paragraph("After".into());
        assert_ne!(key(&story, &edited, &sources), exported, "new text");
        assert_ne!(
            key(
                &Story {
                    title: "Elsewhere".into(),
                    ..story.clone()
                },
                &blocks,
                &sources
            ),
            exported,
            "a new title"
        );
        let framed = Story {
            cover: Some(1),
            cover_crop: crate::trip::CoverCrop([0, 0, 10_000, 5_000]),
            ..story.clone()
        };
        assert_ne!(
            key(&framed, &blocks, &sources),
            exported,
            "the cover framed"
        );
        let mut cropped = Settings::default();
        cropped.set(crate::edit::Control::CROP_RIGHT, 0.5);
        assert_ne!(
            key(
                &story,
                &blocks,
                &HashMap::from([(1, Some((file.clone(), cropped, 0)))])
            ),
            exported,
            "the photo's crop"
        );
        assert_ne!(
            key(
                &story,
                &blocks,
                &HashMap::from([(1, Some((file.clone(), Settings::default(), 90)))])
            ),
            exported,
            "the photo turned"
        );
        assert_ne!(
            key(&story, &blocks, &HashMap::from([(1, None)])),
            exported,
            "the photo unavailable"
        );
        assert_eq!(key(&story, &blocks, &sources), exported);
        photo(2, 300, 201).save(&file).unwrap();
        assert_ne!(
            key(&story, &blocks, &sources),
            exported,
            "the photo's file replaced"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_write_that_fails_is_an_error_not_a_shorter_page() {
        // As when the disk fills up: the photos are written, the page can't be.
        let folder =
            std::env::temp_dir().join(format!("picasso-export-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("index.html/taken")).unwrap();
        let photo = Path::new(env!("CARGO_MANIFEST_DIR")).join("images/banner.jpg");
        let sources = HashMap::from([(1, Some((photo, Settings::default(), 0)))]);
        let blocks = [StoryBlock::new(Block::Photo(MediaUse::new(1)))];
        let (story, words) = (story(), words());
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        assert!(write_story(
            &folder,
            Format::Html,
            Profile::default(),
            &page,
            &Progress::default()
        )
        .is_err());
        assert!(
            !folder.join("manifest.json").exists(),
            "nothing claims the export is whole"
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_refuses_writing_stops_the_export_and_keeps_what_is_there() {
        use std::os::unix::fs::PermissionsExt;
        let parent =
            std::env::temp_dir().join(format!("picasso-export-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(&parent).unwrap();
        std::fs::write(parent.join("mine.txt"), "keep").unwrap();
        std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o555)).unwrap();
        // An administrator may write anyway; then there is nothing to check.
        let refused = std::fs::write(parent.join("probe"), "").is_err();
        let photo = Path::new(env!("CARGO_MANIFEST_DIR")).join("images/banner.jpg");
        let sources = HashMap::from([(1, Some((photo, Settings::default(), 0)))]);
        let blocks = [StoryBlock::new(Block::Photo(MediaUse::new(1)))];
        let (story, words) = (story(), words());
        let page = Page {
            story: &story,
            dates: None,
            blocks: &blocks,
            sources: &sources,
            words: &words,
            map: None,
            profiles: &HashMap::new(),
            videos: &Videos::default(),
        };
        let result = export_story(
            &parent,
            "Refused",
            Format::Html,
            Profile::default(),
            &page,
            &Progress::default(),
        );
        std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o755)).unwrap();
        if refused {
            assert!(result.is_err(), "{result:?}");
            let names: Vec<_> = std::fs::read_dir(&parent)
                .unwrap()
                .map(|entry| entry.unwrap().file_name())
                .collect();
            assert_eq!(names, ["mine.txt"]);
            assert_eq!(
                std::fs::read_to_string(parent.join("mine.txt")).unwrap(),
                "keep"
            );
        }
        let _ = std::fs::remove_dir_all(&parent);
    }

    #[test]
    fn the_page_needs_nothing_from_the_network() {
        let (html, _) = page(
            &story(),
            None,
            &[],
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            &words(),
        );
        assert!(
            !html.contains("http"),
            "no remote fonts, styles, or scripts"
        );
        assert_eq!(key(b"same"), key(b"same"));
        assert_ne!(key(b"same"), key(b"other"));
    }
}
