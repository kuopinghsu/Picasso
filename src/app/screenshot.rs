//! Pictures of the window for the README and the user guide, taken by
//! `scripts/doc-screenshots.sh` (`make update-snapshots`).
//!
//! `PICASSO_SCREENSHOT` names the PNG to write and `PICASSO_SCREENSHOT_VIEW`
//! what it shows, one of [`VIEWS`]. Picasso waits for the first scan, opens that view, waits
//! until thumbnails, photos and map tiles have loaded, saves the window
//! `PICASSO_SCREENSHOT_WIDTH` pixels wide (1600 by default) and quits. The
//! pointer is kept off the window so nothing shows as hovered.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui;

use super::PicassoApp;
use crate::types::Nav;

/// The views a picture can show, by the name the script passes.
pub(crate) const VIEWS: &[&str] = &[
    "library",
    "editor",
    "autoadjust",
    "places",
    "trackedit",
    "travelmap",
    "statistics",
    "viewer",
    "quicklook",
    "search",
    "crop",
    "export",
    "rename",
    "settings",
    "help",
    "suggesttrips",
    "trip",
    "adjustdate",
    "geotag",
    "story",
    // Dialogs not in the user guide, for reviewing how they look.
    "about",
    "addfolder",
    "newalbum",
    "trash",
    "duplicates",
    "themeeditor",
    "newtrip",
    "edittrip",
    "deletetrip",
    "tripday",
    "tripplace",
    "tripresource",
    "similar",
    "newstory",
    "exportstory",
    "publish",
    "deletestory",
];
/// The views opened on a Trip of the gallery rather than on the grid.
const TRIP_VIEWS: &[&str] = &[
    "trip",
    "story",
    "edittrip",
    "deletetrip",
    "tripday",
    "tripplace",
    "tripresource",
    "similar",
    "newstory",
    "exportstory",
    "publish",
    "deletestory",
];
/// What the search picture searches for: the photos with a place.
const SEARCH: &str = "gps:yes";
/// How long the window must have nothing loading before it is taken.
const QUIET: Duration = Duration::from_millis(1500);
/// The shortest wait for the library to be listed, and then for the view to
/// ask for what it shows.
const SETTLE: Duration = Duration::from_secs(2);
/// The longest wait for the first scan, and then for the view to load.
const LIMIT: Duration = Duration::from_secs(90);

pub(super) struct Shot {
    path: PathBuf,
    view: String,
    width: u32,
    stage: Stage,
}

enum Stage {
    /// Waiting for the first scan, since the given time.
    Scanning(Instant),
    /// The view is open; loading since the first time, quiet since the second.
    Loading(Instant, Option<Instant>),
    /// The picture was asked for; it comes here.
    Asked(Receiver<Arc<egui::ColorImage>>),
}

/// Whether Picasso was started to take a picture of its window.
pub(super) fn wanted() -> bool {
    std::env::var_os("PICASSO_SCREENSHOT").is_some()
}

impl Shot {
    /// The picture the environment asks for, if any. An unknown view ends
    /// Picasso with a message, as the script would otherwise wait for it.
    pub(super) fn from_env() -> Option<Shot> {
        let path = PathBuf::from(std::env::var_os("PICASSO_SCREENSHOT")?);
        let view = std::env::var("PICASSO_SCREENSHOT_VIEW").unwrap_or_else(|_| "library".into());
        if !VIEWS.contains(&view.as_str()) {
            eprintln!(
                "Picasso: PICASSO_SCREENSHOT_VIEW={view} is none of {}",
                VIEWS.join(", ")
            );
            std::process::exit(2);
        }
        let width = std::env::var("PICASSO_SCREENSHOT_WIDTH")
            .ok()
            .and_then(|width| width.parse().ok())
            .filter(|width| *width > 0)
            .unwrap_or(1600);
        Some(Shot {
            path,
            view,
            width,
            stage: Stage::Scanning(Instant::now()),
        })
    }
}

impl PicassoApp {
    /// Takes the pointer away while a picture is being made, so no control
    /// shows as hovered.
    pub(super) fn screenshot_input(&self, raw: &mut egui::RawInput) {
        if self.shot.is_none() {
            return;
        }
        raw.events.retain(|event| {
            !matches!(
                event,
                egui::Event::PointerMoved(_)
                    | egui::Event::PointerButton { .. }
                    | egui::Event::MouseWheel { .. }
                    | egui::Event::Zoom(_)
            )
        });
        raw.events.push(egui::Event::PointerGone);
    }

    /// Moves the picture along: opens the view once the library is listed,
    /// asks for the picture once it has loaded, and saves it.
    pub(super) fn pump_screenshot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &self.shot else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(100));
        match &shot.stage {
            Stage::Scanning(since) => {
                let listed = self.scans == 0 && !self.photos.is_empty();
                if (!listed || since.elapsed() < SETTLE) && since.elapsed() < LIMIT {
                    return;
                }
                let view = shot.view.clone();
                // Views that start from the grid of every photo.
                let grid = !matches!(
                    view.as_str(),
                    "places" | "travelmap" | "statistics" | "trackedit"
                ) && !TRIP_VIEWS.contains(&view.as_str());
                if grid && !matches!(self.nav, Nav::Library) {
                    self.set_nav(Nav::Library);
                    // No way back shows: the picture is of a first view.
                    self.nav_back.clear();
                    if let Some(shot) = &mut self.shot {
                        shot.stage = Stage::Scanning(Instant::now());
                    }
                    return;
                }
                self.open_screenshot_view(&view, ctx);
                // No way back shows: the picture is of a first view.
                self.nav_back.clear();
                if let Some(shot) = &mut self.shot {
                    shot.stage = Stage::Loading(Instant::now(), None);
                }
            }
            &Stage::Loading(since, quiet) => {
                let crop = shot.view == "crop";
                // The editor after one-click Auto adjust, once the photo
                // has loaded to measure.
                let auto = shot.view == "autoadjust";
                let measured = self
                    .edit
                    .as_ref()
                    .map(|session| (session.base.is_some(), session.history.steps().is_empty()));
                if auto && measured == Some((true, true)) {
                    self.auto_enhance();
                }
                let unadjusted = auto && !matches!(measured, Some((true, _)));
                if crop {
                    let tool = self.edit.as_ref().map(|session| session.tool);
                    if tool.is_some_and(|tool| tool != super::editor::Tool::Crop) {
                        self.set_tool(super::editor::Tool::Crop);
                    }
                }
                let loading = self.scans > 0
                    || self.loading
                    || (crop && self.edit.is_none())
                    || unadjusted
                    || !self.thumb_waiting.is_empty()
                    || !self.display_inflight.is_empty()
                    || !self.tile_wait.is_empty()
                    || self.stacking.comparing()
                    || since.elapsed() < SETTLE;
                let quiet = if loading {
                    None
                } else {
                    Some(quiet.unwrap_or_else(Instant::now))
                };
                let ready = quiet.is_some_and(|quiet| quiet.elapsed() >= QUIET);
                let stage = if ready || since.elapsed() >= LIMIT {
                    if !ready {
                        eprintln!(
                            "Picasso: still loading after {LIMIT:?}; taking the picture anyway"
                        );
                    }
                    let (send, taken) = channel();
                    let wake = ctx.clone();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                        egui::ScreenshotCallback::new(move |image| {
                            let _ = send.send(image);
                            wake.request_repaint();
                        }),
                    ));
                    Stage::Asked(taken)
                } else {
                    Stage::Loading(since, quiet)
                };
                if let Some(shot) = &mut self.shot {
                    shot.stage = stage;
                }
            }
            Stage::Asked(taken) => {
                if let Ok(image) = taken.try_recv() {
                    let result = save(&image, &shot.path, shot.width);
                    if let Err(err) = result {
                        eprintln!("Picasso: couldn't save {}: {err}", shot.path.display());
                        std::process::exit(1);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    pub(super) fn open_screenshot_view(&mut self, view: &str, ctx: &egui::Context) {
        match view {
            "places" => self.set_nav(Nav::Places),
            "travelmap" => self.set_nav(Nav::TravelMap),
            "statistics" => self.set_nav(Nav::Statistics),
            "trackedit" => match self.db.track_paths().into_iter().next() {
                Some(path) => self.open_track(&path, ctx),
                None => eprintln!("Picasso: the library has no GPS track to show"),
            },
            "editor" | "crop" | "autoadjust" => {
                self.select_click(0, egui::Modifiers::NONE);
                self.open_at(0);
                self.editing = true;
            }
            "viewer" => {
                self.select_click(0, egui::Modifiers::NONE);
                self.show_info = true;
                self.open_at(0);
            }
            "quicklook" => {
                self.select_click(0, egui::Modifiers::NONE);
                self.toggle_peek();
            }
            "search" => {
                self.search = SEARCH.to_string();
                self.search_due = Some(Instant::now());
            }
            "export" => {
                let ids: Vec<i64> = self.photos.iter().take(4).map(|photo| photo.id).collect();
                for index in 0..ids.len() {
                    let modifiers = if index == 0 {
                        egui::Modifiers::NONE
                    } else {
                        egui::Modifiers::COMMAND
                    };
                    self.select_click(index, modifiers);
                }
                self.open_export(&ids);
            }
            "rename" => match self.db.folders().into_iter().next() {
                Some(folder) => self.open_renamer(&folder.path),
                None => eprintln!("Picasso: the library has no folder to rename files in"),
            },
            "settings" => self.open_settings(ctx),
            "help" => self.modal = super::Modal::Help,
            "suggesttrips" => {
                self.open_suggest_trips();
                // A small gallery, such as the eight photos in samples, is one
                // trip with days between its photos.
                if self.photos.len() < 10 {
                    self.regroup_suggested_trips(4, 3);
                }
            }
            view if TRIP_VIEWS.contains(&view) => match self.screenshot_trip() {
                Ok(id) => {
                    self.set_nav(Nav::Trip(id));
                    // The side bar lists the new Trip too.
                    self.reload();
                    self.open_trip_view(view, id, ctx);
                }
                Err(err) => eprintln!("Picasso: couldn't make a Trip to show: {err}"),
            },
            "about" => self.modal = super::Modal::About,
            "addfolder" => {
                self.modal = super::Modal::AddFolder {
                    path: String::new(),
                    error: String::new(),
                }
            }
            "newalbum" => {
                self.modal = super::Modal::NewAlbum {
                    name: String::new(),
                    error: String::new(),
                }
            }
            "trash" => {
                let ids: Vec<i64> = self.photos.iter().take(3).map(|photo| photo.id).collect();
                for index in 0..ids.len() {
                    let modifiers = if index == 0 {
                        egui::Modifiers::NONE
                    } else {
                        egui::Modifiers::COMMAND
                    };
                    self.select_click(index, modifiers);
                }
                self.modal = super::Modal::trash(ids);
            }
            "duplicates" => self.show_duplicates(ctx),
            "themeeditor" => self.open_theme_editor(),
            "newtrip" => self.open_new_trip(Vec::new()),
            "adjustdate" => {
                self.select_click(0, egui::Modifiers::NONE);
                let ids: Vec<i64> = self.photos.iter().take(1).map(|photo| photo.id).collect();
                self.open_adjust_date(ids);
            }
            "geotag" => match self.db.folders().into_iter().next() {
                Some(folder) => self.open_geotag(&folder.path),
                None => eprintln!("Picasso: the library has no folder to geotag"),
            },
            _ => {
                self.select_click(0, egui::Modifiers::NONE);
                if self.side == super::side::SidePanel::None {
                    self.toggle_side_panel();
                }
            }
        }
    }
}

impl PicassoApp {
    /// The Trip the trip picture shows: every photo of the library, in Days
    /// as Picasso suggests them, made the first time it is asked for.
    fn screenshot_trip(&mut self) -> Result<i64, String> {
        if let Some(trip) = self
            .db
            .trips(&crate::trip::TripQuery::default())
            .into_iter()
            .next()
        {
            return Ok(trip.id);
        }
        let ids: Vec<i64> = self.photos.iter().map(|photo| photo.id).collect();
        let mut draft = crate::trip::TripDraft::new(&self.screenshot_trip_title(), "Europe/Madrid");
        draft.destination = self.screenshot_trip_title();
        // The camera's clock was on local time, which it doesn't record.
        draft.trip_time = true;
        let trip = self.db.create_trip(&draft)?;
        self.db.add_to_trip(trip, &ids)?;
        // Read here, as Suggest days does on a thread of its own.
        self.db.read_captures(trip, &Default::default(), || {});
        self.db.suggest_days(trip)?;
        Ok(trip)
    }

    /// Opens on the Trip `id` what a Trip view shows besides the Trip itself.
    fn open_trip_view(&mut self, view: &str, id: i64, ctx: &egui::Context) {
        match view {
            "trip" => {}
            "story" | "exportstory" | "publish" | "deletestory" => {
                self.screenshot_story(id);
                match view {
                    "exportstory" => self.ask_export_story(),
                    "publish" => self.ask_publish_story(),
                    "deletestory" => {
                        if let Some(editor) = &self.story {
                            self.modal = super::Modal::DeleteStory(
                                editor.story.id,
                                super::story::story_name(&editor.story),
                            );
                        }
                    }
                    _ => {}
                }
            }
            "similar" => self.show_similar(ctx, id),
            "newstory" => self.ask_new_story(id),
            _ => {
                if !self.screenshot_trip_dialog(view, id) {
                    eprintln!("Picasso: the Trip has nothing to show in {view}");
                }
            }
        }
    }

    /// Opens the Trip's Story, begun from its Days the first time.
    fn screenshot_story(&mut self, trip: i64) {
        let story = match self.db.stories(trip).into_iter().next() {
            Some(story) => Ok(story.id),
            None => self.story_from_days(trip, None),
        };
        match story {
            Ok(id) => self.open_story(id),
            Err(err) => eprintln!("Picasso: couldn't make a Story to show: {err}"),
        }
    }

    /// The gallery's folder name, such as `Spain` for samples/Spain, as the title.
    fn screenshot_trip_title(&self) -> String {
        self.db
            .folders()
            .into_iter()
            .next()
            .and_then(|folder| {
                std::path::Path::new(&folder.path)
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "Trip".into())
    }
}

/// Writes the window's picture as a PNG `width` pixels wide.
fn save(image: &egui::ColorImage, path: &std::path::Path, width: u32) -> Result<(), String> {
    let [w, h] = image.size;
    let rgba: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let picture =
        image::RgbaImage::from_raw(w as u32, h as u32, rgba).ok_or("the picture has no pixels")?;
    let height = (h as f64 * width as f64 / w as f64).round().max(1.0) as u32;
    let picture = if width == w as u32 {
        picture
    } else {
        image::imageops::resize(
            &picture,
            width,
            height,
            image::imageops::FilterType::Lanczos3,
        )
    };
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    }
    picture
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_saved_at_the_width_asked_for() {
        let dir = std::env::temp_dir().join(format!("picasso-shot-{}", std::process::id()));
        let path = dir.join("shot.png");
        let image = egui::ColorImage::new([200, 100], vec![egui::Color32::RED; 200 * 100]);
        save(&image, &path, 80).unwrap();
        let saved = image::open(&path).unwrap();
        assert_eq!((saved.width(), saved.height()), (80, 40));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
