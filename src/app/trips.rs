//! Trips in the window: their section of the side bar, adding the selected
//! photos to one, the dialogs that create, change, and delete a Trip, and
//! the line about a Trip above its photos. `docs/TRAVEL.md` describes the
//! model; the library operations are in `src/db/trips.rs`.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use chrono::{Local, NaiveDate, TimeZone};
use eframe::egui::{self, Align, Key, Layout, Modifiers, RichText, Vec2};

use crate::i18n::{tr, trf};
use crate::trip::{
    shift_cameras, suggest_trips, AddPreview, DayFilter, DaySource, DaySuggestion, Member,
    MemberQuery, PlaceSuggestion, ResourceKind, Review, Shot, Story, StoryFilter, Trip,
    TripCandidate, TripDay, TripDraft, TripImpact, TripPlace, TripQuery, TripResource, TripTrack,
    TripZone,
};
use crate::types::{format_day, Nav, Photo};

use super::story::{story_name, Group};
use super::{about, theme, tree_section, Glyph, Modal, PicassoApp, UiEvent};

/// What the Trips pages read from the library, kept until the library
/// changes, so drawing a frame doesn't query it again.
#[derive(Default)]
pub(super) struct TripReads {
    stamp: Option<(u64, i64)>,
    trips: HashMap<TripQuery, Vec<Trip>>,
    days: HashMap<i64, Vec<TripDay>>,
    stories: HashMap<i64, Vec<Story>>,
    counts: HashMap<(i64, MemberQuery), i64>,
    review: HashMap<i64, Vec<(Review, usize)>>,
    places: HashMap<i64, Vec<TripPlace>>,
    tracks: HashMap<i64, Vec<TripTrack>>,
    track_choices: Option<Vec<(i64, String, Option<i64>)>>,
    resources: HashMap<i64, Vec<TripResource>>,
    covers: HashMap<i64, Option<Photo>>,
    unavailable: HashMap<i64, Vec<Member>>,
}

impl PicassoApp {
    /// [`TripReads`], emptied first if the library changed since they were read.
    fn reads(&mut self) -> (&crate::db::Database, &mut TripReads) {
        let stamp = Some(self.db.change_stamp());
        if self.trip_reads.stamp != stamp {
            self.trip_reads = TripReads {
                stamp,
                ..TripReads::default()
            };
        }
        (&self.db, &mut self.trip_reads)
    }

    fn trips_listed(&mut self, query: &TripQuery) -> Vec<Trip> {
        let (db, reads) = self.reads();
        reads
            .trips
            .entry(query.clone())
            .or_insert_with(|| db.trips(query))
            .clone()
    }

    pub(super) fn days_of(&mut self, trip_id: i64) -> Vec<TripDay> {
        let (db, reads) = self.reads();
        reads
            .days
            .entry(trip_id)
            .or_insert_with(|| db.trip_days(trip_id))
            .clone()
    }

    fn stories_of(&mut self, trip_id: i64) -> Vec<Story> {
        let (db, reads) = self.reads();
        reads
            .stories
            .entry(trip_id)
            .or_insert_with(|| db.stories(trip_id))
            .clone()
    }

    fn members_counted(&mut self, trip_id: i64, query: MemberQuery) -> i64 {
        let (db, reads) = self.reads();
        *reads
            .counts
            .entry((trip_id, query))
            .or_insert_with(|| db.count_trip_members(trip_id, &query))
    }

    fn review_of(&mut self, trip_id: i64) -> Vec<(Review, usize)> {
        let (db, reads) = self.reads();
        reads
            .review
            .entry(trip_id)
            .or_insert_with(|| db.review_counts(trip_id))
            .clone()
    }

    fn places_of(&mut self, trip_id: i64) -> Vec<TripPlace> {
        let (db, reads) = self.reads();
        reads
            .places
            .entry(trip_id)
            .or_insert_with(|| db.trip_places(trip_id))
            .clone()
    }

    pub(super) fn tracks_of(&mut self, trip_id: i64) -> Vec<TripTrack> {
        let (db, reads) = self.reads();
        reads
            .tracks
            .entry(trip_id)
            .or_insert_with(|| db.trip_tracks(trip_id))
            .clone()
    }

    fn track_choices(&mut self) -> Vec<(i64, String, Option<i64>)> {
        let (db, reads) = self.reads();
        reads
            .track_choices
            .get_or_insert_with(|| db.track_choices())
            .clone()
    }

    pub(super) fn resources_of(&mut self, trip_id: i64) -> Vec<TripResource> {
        let (db, reads) = self.reads();
        reads
            .resources
            .entry(trip_id)
            .or_insert_with(|| db.trip_resources(trip_id))
            .clone()
    }

    /// The first of the Trip's members no longer in the library.
    fn unavailable_of(&mut self, trip_id: i64) -> Vec<Member> {
        let query = MemberQuery {
            unavailable: true,
            ..MemberQuery::default()
        };
        let (db, reads) = self.reads();
        reads
            .unavailable
            .entry(trip_id)
            .or_insert_with(|| db.trip_members(trip_id, &query, 0, UNAVAILABLE_SHOWN))
            .clone()
    }

    fn cover_of(&mut self, trip_id: i64) -> Option<Photo> {
        let (db, reads) = self.reads();
        reads
            .covers
            .entry(trip_id)
            .or_insert_with(|| db.trip_cover_photo(trip_id).and_then(|id| db.photo(id)))
            .clone()
    }
}

/// Creating a Trip, from the selected photos or empty, or changing one.
pub(super) struct TripDialog {
    /// The Trip being changed; `None` for a new one.
    editing: Option<i64>,
    title: String,
    zone: String,
    trip_time: bool,
    destination: String,
    description: String,
    first_day: String,
    last_day: String,
    /// Photos a new Trip starts with, in the order shown.
    photos: Vec<i64>,
    preview: AddPreview,
    error: String,
}

#[cfg(test)]
impl TripDialog {
    /// The time zone, first and last day the dialog starts with.
    pub(super) fn zone_and_days(&self) -> (&str, &str, &str) {
        (&self.zone, &self.first_day, &self.last_day)
    }
}

/// Library photos grouped by when they were taken, each group offered as a
/// new Trip through the usual New trip dialog.
pub(super) struct SuggestDialog {
    shots: Vec<Shot>,
    /// Days with no photo that start a new Trip.
    gap_days: u32,
    min_photos: usize,
    skip_in_trip: bool,
    /// With `ranged`, only photos taken on these days or between them; an
    /// empty one sets no limit on its side.
    ranged: bool,
    from: String,
    to: String,
    /// Each camera with its photo count and the hours its clock is moved
    /// for grouping; the photos themselves are never changed.
    cameras: Vec<(String, usize, i32)>,
    found: Vec<TripCandidate>,
}

impl SuggestDialog {
    fn regroup(&mut self) {
        let from = parse_day(&self.from).flatten().filter(|_| self.ranged);
        let to = parse_day(&self.to).flatten().filter(|_| self.ranged);
        let day = |at: i64| {
            Local
                .timestamp_opt(at, 0)
                .single()
                .map(|at| at.date_naive())
        };
        let within = |shot: &&Shot| match day(shot.taken_at) {
            Some(taken) => from.is_none_or(|from| taken >= from) && to.is_none_or(|to| taken <= to),
            None => from.is_none() && to.is_none(),
        };
        let shifts: std::collections::HashMap<String, i64> = self
            .cameras
            .iter()
            .filter(|(_, _, hours)| *hours != 0)
            .map(|(name, _, hours)| (name.clone(), i64::from(*hours) * 3600))
            .collect();
        let shifted = if shifts.is_empty() {
            self.shots.clone()
        } else {
            shift_cameras(&self.shots, &shifts)
        };
        let shots: Vec<Shot> = if from.is_none() && to.is_none() {
            shifted
        } else {
            shifted.iter().filter(within).cloned().collect()
        };
        self.found = suggest_trips(
            &shots,
            i64::from(self.gap_days) * 86_400,
            self.min_photos,
            self.skip_in_trip,
        );
    }
}

/// Adding the selected photos to a Trip, after showing what that does.
pub(super) struct AddDialog {
    trip_id: i64,
    name: String,
    photos: Vec<i64>,
    preview: AddPreview,
}

/// Changing a Day's title, date, and notes.
pub(super) struct DayDialog {
    day_id: i64,
    title: String,
    date: String,
    notes: String,
    error: String,
}

/// Starting a Story about some dates of the Trip, blank or with their photos.
pub(super) struct StoryDialog {
    trip_id: i64,
    /// The first and last date; `None` for the whole Trip.
    dates: Option<(NaiveDate, NaiveDate)>,
    photos: bool,
    error: String,
}

/// Naming a Place, with its name in the local language and notes.
pub(super) struct PlaceDialog {
    place_id: i64,
    name: String,
    local_name: String,
    notes: String,
    /// Where it is, shown but not changed here.
    position: (f64, f64),
    /// Waiting for names looked up online.
    looking_up: bool,
    error: String,
}

/// Adding or changing a Trip resource.
pub(super) struct ResourceDialog {
    trip_id: i64,
    resource: TripResource,
    error: String,
}

/// Most unavailable photos the repair list shows at once.
const UNAVAILABLE_SHOWN: usize = 200;

/// The photos of a Trip that are no longer in the library, to link again.
pub(super) struct UnavailableDialog {
    trip_id: i64,
    error: String,
}

/// Deleting a Trip, after showing what goes with it.
pub(super) struct DeleteDialog {
    trip_id: i64,
    name: String,
    impact: TripImpact,
}

impl PicassoApp {
    pub(super) fn trips_sidebar(&mut self, ui: &mut egui::Ui) {
        tree_section(ui, tr("Trips"));
        let all = self.tree_row(
            ui,
            tr("All trips"),
            Glyph::Trip,
            self.nav == Nav::Trips,
            Some(self.trips.len() as i64),
        );
        if all
            .on_hover_text(tr("Find, open, and compare your trips"))
            .clicked()
        {
            self.set_nav(Nav::Trips);
        }
        let active: Vec<(i64, String, i64)> = self
            .trips
            .iter()
            .filter(|trip| !trip.archived)
            .map(|trip| (trip.id, trip.title.clone(), trip.available))
            .collect();
        for (id, title, count) in active {
            let response = self.tree_row(
                ui,
                &title,
                Glyph::Trip,
                self.nav == Nav::Trip(id),
                Some(count),
            );
            if response.clicked() {
                self.set_nav(Nav::Trip(id));
            }
            response.context_menu(|ui| {
                if ui.button(tr("Edit trip…")).clicked() {
                    self.open_edit_trip(id);
                    ui.close();
                }
                if ui.button(tr("Export trip package…")).clicked() {
                    self.export_trip_package(ui.ctx(), id);
                    ui.close();
                }
                if ui.button(tr("Archive trip")).clicked() {
                    self.db.set_trip_archived(id, true);
                    self.reload();
                    ui.close();
                }
                if ui.button(tr("Delete trip…")).clicked() {
                    self.open_delete_trip(id);
                    ui.close();
                }
            });
        }
        if ui
            .add(
                egui::Button::new(RichText::new(tr("+  New trip")).color(theme::muted()))
                    .frame(false),
            )
            .clicked()
        {
            self.open_new_trip(Vec::new());
        }
        let archived: Vec<(i64, String, i64)> = self
            .trips
            .iter()
            .filter(|trip| trip.archived)
            .map(|trip| (trip.id, trip.title.clone(), trip.available))
            .collect();
        if archived.is_empty() {
            return;
        }
        let arrow = if self.show_archived_trips {
            "▾"
        } else {
            "▸"
        };
        let label = format!(
            "{arrow}  {}",
            trf("Archived trips ({})", &[&archived.len()])
        );
        if ui
            .add(egui::Button::new(RichText::new(label).color(theme::muted())).frame(false))
            .clicked()
        {
            self.show_archived_trips = !self.show_archived_trips;
        }
        if !self.show_archived_trips {
            return;
        }
        for (id, title, count) in archived {
            let response = self.tree_row(
                ui,
                &title,
                Glyph::Trip,
                self.nav == Nav::Trip(id),
                Some(count),
            );
            if response.clicked() {
                self.set_nav(Nav::Trip(id));
            }
            response.context_menu(|ui| {
                if ui.button(tr("Unarchive trip")).clicked() {
                    self.db.set_trip_archived(id, false);
                    self.reload();
                    ui.close();
                }
                if ui.button(tr("Delete trip…")).clicked() {
                    self.open_delete_trip(id);
                    ui.close();
                }
            });
        }
    }

    /// Every Trip as a card with its cover, dates, and what is in it. The
    /// header's search finds Trips by title, destination, or description.
    pub(super) fn trips_page(&mut self, ui: &mut egui::Ui) {
        const CARD: Vec2 = Vec2::new(260.0, 250.0);
        let query = TripQuery {
            archived: self.show_archived_trips,
            search: self.search.trim().to_string(),
        };
        let trips = self.trips_listed(&query);
        let mut open: Option<i64> = None;
        let mut archive: Option<(i64, bool)> = None;
        let mut edit: Option<i64> = None;
        let mut package: Option<i64> = None;
        let mut delete: Option<i64> = None;
        ui.horizontal(|ui| {
            if ui.add(theme::primary_button(tr("New trip"))).clicked() {
                self.open_new_trip(Vec::new());
            }
            let suggest = ui.button(tr("Suggest trips…"));
            if suggest.on_hover_text(tr("Group the library's photos by when they were taken, and make a trip of a group")).clicked() {
                self.open_suggest_trips();
            }
            let import = ui.button(tr("Import trip…"));
            if import.on_hover_text(tr("Add a trip package made in Picasso on another computer, with its days, photos, and stories")).clicked() {
                self.import_trip_package(ui.ctx());
            }
            ui.add_space(8.0);
            theme::checkbox(ui, &mut self.show_archived_trips, tr("Archived trips"));
            if !query.search.is_empty() {
                ui.label(RichText::new(trf("{} found", &[&trips.len()])).size(theme::px(13.0)).color(theme::muted()));
            }
        });
        ui.add_space(8.0);
        if trips.is_empty() {
            ui.add_space(60.0);
            ui.vertical_centered(|ui| {
                let text = if !query.search.is_empty() {
                    tr("No trip matches that search.")
                } else if query.archived {
                    tr("No archived trips.")
                } else {
                    tr("No trips yet. Select photos and choose Add to Trip, or start a new trip.")
                };
                ui.label(RichText::new(text).color(theme::muted()));
            });
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(CARD_GAP);
                    for trip in &trips {
                        let (rect, response) = ui.allocate_exact_size(CARD, egui::Sense::click());
                        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let painter = ui.painter_at(rect);
                        // Tab reaches each card, Enter or Space opens it.
                        let name = trip.title.clone();
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, true, &name)
                        });
                        let hovered = response.hovered() || response.has_focus();
                        painter.rect_filled(rect, theme::CARD_RADIUS, theme::sidebar());
                        if hovered {
                            painter.rect_stroke(
                                rect,
                                theme::CARD_RADIUS,
                                egui::Stroke::new(2.0, theme::button()),
                                egui::StrokeKind::Inside,
                            );
                        }
                        let cover =
                            egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 150.0))
                                .shrink(COVER_INSET);
                        painter.rect_filled(cover, theme::RADIUS, theme::placeholder());
                        if let Some(photo) = self.cover_of(trip.id) {
                            self.ensure_thumb(photo.id, &photo.path);
                            if let Some((texture, w, h)) = self.thumb_texture(photo.id) {
                                theme::paint_image_rounded(
                                    &painter,
                                    &texture,
                                    cover,
                                    theme::cover_uv(w, h),
                                    photo.rotation,
                                    f32::from(theme::RADIUS),
                                );
                            }
                        }
                        let mut y = cover.bottom() + 8.0;
                        let left = rect.left() + CARD_TEXT_MARGIN;
                        let width = rect.width() - 2.0 * CARD_TEXT_MARGIN;
                        // One line each, ending in "…" at the card's edge.
                        let mut line = |text: String, size: f32, color: egui::Color32| {
                            let mut job = egui::text::LayoutJob::simple_singleline(
                                text,
                                egui::FontId::proportional(size),
                                color,
                            );
                            job.wrap = egui::text::TextWrapping {
                                max_width: width,
                                max_rows: 1,
                                break_anywhere: true,
                                overflow_character: Some('…'),
                            };
                            let galley = painter.layout_job(job);
                            let height = galley.size().y;
                            let clip = egui::Rect::from_min_size(
                                egui::pos2(left, y),
                                Vec2::new(width, height),
                            );
                            painter.with_clip_rect(clip).galley(clip.min, galley, color);
                            y += height + 4.0;
                        };
                        line(trip.title.clone(), 15.0, theme::text());
                        let mut place = trip_dates(trip).into_iter().collect::<Vec<_>>();
                        if !trip.destination.is_empty() {
                            place.push(trip.destination.clone());
                        }
                        if !place.is_empty() {
                            line(place.join(" · "), 12.5, theme::muted());
                        }
                        let tracks = self.tracks_of(trip.id).len();
                        let count = |n: usize, one: &'static str, many: &'static str| {
                            trf(if n == 1 { one } else { many }, &[&n])
                        };
                        let counts = [
                            super::photo_count(trip.members as usize),
                            count(trip.days as usize, "{} day", "{} days"),
                            count(trip.stories as usize, "{} story", "{} stories"),
                            count(tracks, "{} track", "{} tracks"),
                        ]
                        .join(" · ");
                        line(counts, 12.0, theme::muted());
                        if trip.members > trip.available {
                            line(
                                trf("{} unavailable", &[&(trip.members - trip.available)]),
                                12.0,
                                theme::danger(),
                            );
                        }
                        if response.clicked() {
                            open = Some(trip.id);
                        }
                        response.context_menu(|ui| {
                            if ui.button(tr("Edit trip…")).clicked() {
                                edit = Some(trip.id);
                                ui.close();
                            }
                            if ui.button(tr("Export trip package…")).clicked() {
                                package = Some(trip.id);
                                ui.close();
                            }
                            let label = if trip.archived {
                                tr("Unarchive trip")
                            } else {
                                tr("Archive trip")
                            };
                            if ui.button(label).clicked() {
                                archive = Some((trip.id, !trip.archived));
                                ui.close();
                            }
                            if ui.button(tr("Delete trip…")).clicked() {
                                delete = Some(trip.id);
                                ui.close();
                            }
                        });
                    }
                });
            });
        if let Some(id) = package {
            self.export_trip_package(ui.ctx(), id);
        }
        if let Some(id) = edit {
            self.open_edit_trip(id);
        }
        if let Some((id, archived)) = archive {
            self.db.set_trip_archived(id, archived);
            self.reload();
        }
        if let Some(id) = delete {
            self.open_delete_trip(id);
        }
        if let Some(id) = open {
            self.set_nav(Nav::Trip(id));
        }
    }

    /// The toolbar menu that adds the selected photos to a Trip, or starts
    /// a new one with them.
    pub(super) fn trip_menu(&mut self, ui: &mut egui::Ui) {
        let mut pick = None;
        let button = ui.button(tr("Add to Trip"));
        let popup = egui::Popup::menu(&button).show(|ui| pick = self.trip_choices(ui));
        if popup.is_none() {
            button.on_hover_text(tr("Add the selected photos to a trip"));
        }
        if let Some(pick) = pick {
            let photos = self.selection_in_order();
            self.add_photos_to_trip(pick, photos);
        }
    }

    /// The Trips to add photos to, and New trip, as menu items. Returns
    /// the Trip picked, or `None` inside for a new one.
    pub(super) fn trip_choices(&self, ui: &mut egui::Ui) -> Option<Option<(i64, String)>> {
        let mut pick = None;
        let trips = self.trips.iter().filter(|trip| !trip.archived);
        let mut any = false;
        for trip in trips {
            any = true;
            if ui.selectable_label(false, &trip.title).clicked() {
                pick = Some(Some((trip.id, trip.title.clone())));
            }
        }
        if any {
            ui.separator();
        }
        if ui.button(tr("New trip…")).clicked() {
            pick = Some(None);
        }
        pick
    }

    /// Adds `photos` to the Trip picked from [`Self::trip_choices`], after a
    /// preview, or starts a new Trip with them.
    pub(super) fn add_photos_to_trip(&mut self, pick: Option<(i64, String)>, photos: Vec<i64>) {
        let add = pick.clone();
        let create = pick.is_none();
        if let Some((trip_id, name)) = add {
            let preview = self.db.preview_add_to_trip(trip_id, &photos);
            if preview.photos + preview.videos == 0 {
                self.activity = trf("All {} are already in this trip", &[&photos.len()]);
            } else {
                self.modal = Modal::AddToTrip(AddDialog {
                    trip_id,
                    name,
                    photos: photos.clone(),
                    preview,
                });
            }
        }
        if create {
            self.open_new_trip(photos);
        }
    }

    pub(super) fn remove_selection_from_trip(&mut self) {
        let Nav::Trip(trip_id) = self.nav else { return };
        let ids = self.selection_in_order();
        match self.db.remove_photos_from_trip(trip_id, &ids) {
            Ok(removed) => self.activity = trf("Removed {} from trip", &[&removed]),
            Err(err) => self.activity = err,
        }
        self.selection.clear();
        self.drop_from_view(&ids);
        self.reload();
    }

    /// Dates, destination, Days, Stories, and unavailable photos of the Trip
    /// on view, under its title.
    pub(super) fn trip_header(&mut self, ui: &mut egui::Ui) {
        let Nav::Trip(trip_id) = self.nav else { return };
        let Some(trip) = self.trips.iter().find(|trip| trip.id == trip_id) else {
            return;
        };
        let mut parts: Vec<String> = trip_dates(trip).into_iter().collect();
        if !trip.destination.is_empty() {
            parts.push(trip.destination.clone());
        }
        parts.push(trip.zone.clone());
        if trip.days > 0 {
            parts.push(trf(
                if trip.days == 1 { "{} day" } else { "{} days" },
                &[&trip.days],
            ));
        }
        if trip.stories > 0 {
            parts.push(trf(
                if trip.stories == 1 {
                    "{} story"
                } else {
                    "{} stories"
                },
                &[&trip.stories],
            ));
        }
        let missing = trip.members - trip.available;
        let trip_members = trip.members;
        let archived = trip.archived;
        let story_count = trip.stories;
        // The trip's photos or its Stories, each with the whole page.
        let mut stories_tab = self.trip_stories.contains(&trip_id);
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(!stories_tab, trf("Photos ({})", &[&trip_members])).clicked() {
                stories_tab = false;
            }
            if ui.selectable_label(stories_tab, trf("Stories ({})", &[&story_count])).clicked() {
                stories_tab = true;
            }
            // The trip's own actions, at the end of the row like the toolbar's.
            theme::end_actions(ui, "trip-tabs", |ui| {
                if ui.button(tr("Edit trip…")).clicked() {
                    self.open_edit_trip(trip_id);
                }
                let more = theme::named(ui.button("⋯"), tr("More"));
                let mut export = false;
                egui::Popup::menu(&more).show(|ui| {
                    let item = ui.button(tr("Export trip package…"));
                    if item.on_hover_text(tr("One file with this trip, its days, photos, and stories, to go on editing it in Picasso on another computer")).clicked() {
                        export = true;
                    }
                });
                if export {
                    self.export_trip_package(ui.ctx(), trip_id);
                }
            });
        });
        if stories_tab != self.trip_stories.contains(&trip_id) {
            if stories_tab {
                self.trip_stories.insert(trip_id);
            } else {
                self.trip_stories.remove(&trip_id);
            }
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(parts.join("  ·  ")).size(theme::px(13.0)).color(theme::muted()));
            if missing > 0 {
                let unavailable = ui.link(RichText::new(format!("⚠ {}", trf("{} unavailable", &[&missing]))).size(theme::px(13.0)).color(theme::danger()));
                let unavailable = unavailable.on_hover_text(tr(
                    "Photos of this trip that are no longer in the library. They stay in the trip and come back when their files do.",
                ));
                if unavailable.clicked() {
                    self.modal = Modal::Unavailable(UnavailableDialog { trip_id, error: String::new() });
                }
            }
            if archived {
                ui.label(RichText::new(tr("Archived")).size(theme::px(13.0)).color(theme::muted()));
            }
        });
        if stories_tab {
            return;
        }
        // Narrow the grid; the counts and the list come from the same query.
        let mut filter = self.trip_filter;
        let mut similar = false;
        labelled_row(ui, tr("Show"), |ui| {
            let everything = MemberQuery {
                day: filter.day,
                ..MemberQuery::default()
            };
            if ui
                .selectable_label(filter == everything, tr("All"))
                .clicked()
            {
                filter = everything;
            }
            if ui
                .selectable_label(filter.starred, format!("★ {}", tr("Starred")))
                .clicked()
            {
                filter.starred = !filter.starred;
            }
            let no_location = ui.selectable_label(filter.no_location, tr("No location"));
            if no_location
                .on_hover_text(tr(
                    "Photos without GPS from the camera or a place set by hand",
                ))
                .clicked()
            {
                filter.no_location = !filter.no_location;
            }
            let no_caption = ui.selectable_label(filter.no_caption, tr("No caption"));
            if no_caption
                .on_hover_text(tr("Photos without a caption, to add one where you want it"))
                .clicked()
            {
                filter.no_caption = !filter.no_caption;
            }
            let unavailable = ui.selectable_label(filter.unavailable, tr("Unavailable"));
            if unavailable
                .on_hover_text(tr(
                    "Photos that are no longer in the library. They stay in the trip.",
                ))
                .clicked()
            {
                filter.unavailable = !filter.unavailable;
            }
            let stories: Vec<Story> = self.stories_of(trip_id);
            if let StoryFilter::Story(id) = filter.story {
                if !stories.iter().any(|story| story.id == id) {
                    filter.story = StoryFilter::Any;
                }
            }
            if !stories.is_empty() {
                let current = match filter.story {
                    StoryFilter::Any => tr("In a story").to_string(),
                    StoryFilter::AnyStory => tr("In any story").to_string(),
                    StoryFilter::Story(id) => {
                        let name = stories
                            .iter()
                            .find(|story| story.id == id)
                            .map(story_name)
                            .unwrap_or_default();
                        trf("In “{}”", &[&name])
                    }
                };
                let chip = ui.selectable_label(filter.story != StoryFilter::Any, current);
                egui::Popup::menu(&chip).show(|ui| {
                    if ui
                        .selectable_label(filter.story == StoryFilter::Any, tr("Any photo"))
                        .clicked()
                    {
                        filter.story = StoryFilter::Any;
                    }
                    if ui
                        .selectable_label(filter.story == StoryFilter::AnyStory, tr("In any story"))
                        .clicked()
                    {
                        filter.story = StoryFilter::AnyStory;
                    }
                    ui.separator();
                    for story in &stories {
                        if ui
                            .selectable_label(
                                filter.story == StoryFilter::Story(story.id),
                                story_name(story),
                            )
                            .clicked()
                        {
                            filter.story = StoryFilter::Story(story.id);
                        }
                    }
                });
            }
            if filter != MemberQuery::default() {
                let shown = self.members_counted(trip_id, filter);
                ui.label(
                    RichText::new(trf("{} of {}", &[&shown, &trip_members]))
                        .size(theme::px(13.0))
                        .color(theme::muted()),
                );
            }
            if ui.button(tr("Similar photos…")).on_hover_text(tr("Find photos taken close together that look alike, such as bursts, to choose from")).clicked() {
                similar = true;
            }
        });
        if similar {
            self.show_similar(ui.ctx(), trip_id);
        }
        let days = self.days_of(trip_id);
        if let DayFilter::Day(id) = filter.day {
            if !days.iter().any(|day| day.id == id) {
                filter.day = DayFilter::Any;
            }
        }
        let unassigned = self.members_counted(
            trip_id,
            MemberQuery {
                day: DayFilter::Unassigned,
                ..MemberQuery::default()
            },
        );
        let mut edit_day: Option<TripDay> = None;
        let mut delete_day: Option<i64> = None;
        let mut move_day: Option<(usize, usize)> = None;
        let mut suggest = false;
        labelled_row(ui, tr("Days"), |ui| {
            if ui
                .selectable_label(filter.day == DayFilter::Any, tr("All"))
                .clicked()
            {
                filter.day = DayFilter::Any;
            }
            // A few Days fit as chips; more take one line as a selector
            // with previous and next, so the grid keeps its room.
            let mut day_actions = |ui: &mut egui::Ui, index: usize| {
                let day = &days[index];
                if ui.button(tr("Edit day…")).clicked() {
                    edit_day = Some(day.clone());
                    ui.close();
                }
                if ui
                    .add_enabled(index > 0, egui::Button::new(tr("Move earlier")))
                    .clicked()
                {
                    move_day = Some((index, index - 1));
                    ui.close();
                }
                if ui
                    .add_enabled(index + 1 < days.len(), egui::Button::new(tr("Move later")))
                    .clicked()
                {
                    move_day = Some((index, index + 1));
                    ui.close();
                }
                if ui
                    .button(tr("Delete day"))
                    .on_hover_text(tr("Its photos stay in the trip, without a day"))
                    .clicked()
                {
                    delete_day = Some(day.id);
                    ui.close();
                }
            };
            let label = |day: &TripDay| format!("{} ({})", day_name(day), day.members);
            if days.len() <= DAY_CHIPS {
                for (index, day) in days.iter().enumerate() {
                    let chip =
                        ui.selectable_label(filter.day == DayFilter::Day(day.id), label(day));
                    if chip.clicked() {
                        filter.day = DayFilter::Day(day.id);
                    }
                    chip.context_menu(|ui| day_actions(ui, index));
                }
            } else if !days.is_empty() {
                let current = days
                    .iter()
                    .position(|day| filter.day == DayFilter::Day(day.id));
                let previous = theme::icon_button(
                    ui,
                    theme::Icon::Previous,
                    current.is_some_and(|index| index > 0),
                    false,
                );
                if theme::named(previous, tr("Previous day")).clicked() {
                    if let Some(index) = current {
                        filter.day = DayFilter::Day(days[index - 1].id);
                    }
                }
                let shown = current.map_or_else(
                    || trf("{} days", &[&days.len()]),
                    |index| label(&days[index]),
                );
                let picker = egui::ComboBox::from_id_salt(("trip-day", trip_id))
                    .selected_text(shown.clone())
                    .height(360.0)
                    .show_ui(ui, |ui| {
                        for (index, day) in days.iter().enumerate() {
                            let text = format!("{}  {}", index + 1, label(day));
                            if ui.selectable_label(current == Some(index), text).clicked() {
                                filter.day = DayFilter::Day(day.id);
                            }
                        }
                    });
                theme::name_picker(&picker.response, tr("Days"), shown);
                let next = theme::icon_button(
                    ui,
                    theme::Icon::Next,
                    current.is_none_or(|index| index + 1 < days.len()),
                    false,
                );
                if theme::named(next, tr("Next day")).clicked() {
                    filter.day = DayFilter::Day(days[current.map_or(0, |index| index + 1)].id);
                }
                if let Some(index) = current {
                    let more = theme::named(ui.button("⋯"), tr("Edit, move, or delete this day"));
                    egui::Popup::menu(&more).show(|ui| day_actions(ui, index));
                }
            }
            let review = self.review_of(trip_id);
            let to_review: usize = review.iter().map(|(_, count)| count).sum();
            if to_review > 0 || filter.day == DayFilter::Review {
                let chip = ui.selectable_label(
                    filter.day == DayFilter::Review,
                    trf("Needs review ({})", &[&to_review]),
                );
                let mut why = tr("Suggest days couldn't tell which day these were taken. Put them in a day to settle them.").to_string();
                for &(reason, count) in &review {
                    why.push('\n');
                    why.push_str(&review_text(reason, count));
                }
                if chip.on_hover_text(why).clicked() {
                    filter.day = DayFilter::Review;
                }
            }
            if unassigned > 0 || filter.day == DayFilter::Unassigned {
                let label = trf("Not in a day ({})", &[&unassigned]);
                if ui
                    .selectable_label(filter.day == DayFilter::Unassigned, label)
                    .clicked()
                {
                    filter.day = DayFilter::Unassigned;
                }
            }
            let busy = self.suggesting.is_some();
            let button = ui.add_enabled(!busy, egui::Button::new(tr("Suggest days")));
            if button
                .on_hover_text(tr("Put photos in days by when they were taken, in the trip's time zone. Days you chose stay as they are."))
                .clicked()
            {
                suggest = true;
            }
            if busy {
                self.suggesting_status(ui);
            }
            if let Some((undo_trip, _)) = &self.day_undo {
                if *undo_trip == trip_id
                    && ui
                        .link(RichText::new(tr("Undo")).size(theme::px(13.0)))
                        .clicked()
                {
                    self.undo_day_move();
                }
            }
        });
        if let Some(day) = edit_day {
            self.modal = Modal::DayDetails(DayDialog {
                day_id: day.id,
                date: day.day.map(|day| day.to_string()).unwrap_or_default(),
                title: day.title,
                notes: day.notes,
                error: String::new(),
            });
        }
        if let Some(day_id) = delete_day {
            if let Err(err) = self.db.delete_trip_day(day_id) {
                self.activity = err;
            }
            if filter.day == DayFilter::Day(day_id) {
                filter.day = DayFilter::Any;
            }
            self.reload();
        }
        if let Some((from, to)) = move_day {
            let mut order: Vec<i64> = days.iter().map(|day| day.id).collect();
            order.swap(from, to);
            if let Err(err) = self.db.reorder_trip_days(trip_id, &order) {
                self.activity = err;
            }
        }
        if suggest {
            self.suggest_days(ui.ctx(), trip_id);
        }
        self.places_row(ui, trip_id, &mut filter);
        self.tracks_row(ui, trip_id, &days);
        self.resources_row(ui, trip_id);
        self.stories_line(ui, trip_id, &days);
        if filter != self.trip_filter {
            self.trip_filter = filter;
            self.selection.clear();
            self.reload_view();
        }
    }

    /// The Stories tab of a Trip: a card for each Story, to open, archive,
    /// or delete it, and a last card that starts a new one.
    pub(super) fn stories_page(&mut self, ui: &mut egui::Ui, trip_id: i64) {
        let days = self.db.trip_days(trip_id);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.story_cards(ui, trip_id, &days);
            });
    }

    /// The Stories in one line above the photos, however many there are:
    /// the one last worked on, a new one, and the way to all of them.
    fn stories_line(&mut self, ui: &mut egui::Ui, trip_id: i64, days: &[TripDay]) {
        let stories = self.stories_of(trip_id);
        let latest = stories
            .iter()
            .filter(|story| !story.archived)
            .max_by_key(|story| story.updated_at);
        let mut open: Option<i64> = None;
        let mut all = false;
        let mut new_story: Option<egui::Response> = None;
        labelled_row(ui, tr("Stories"), |ui| {
            if let Some(story) = latest {
                let chip = ui.selectable_label(false, trf("Continue “{}”", &[&story_name(story)]));
                if chip
                    .on_hover_text(tr("The story you worked on last"))
                    .clicked()
                {
                    open = Some(story.id);
                }
            }
            new_story = Some(ui.button(format!("+ {}", tr("New story"))));
            if !stories.is_empty() {
                // On one line, moved down whole when it doesn't fit: a link broken in two is
                // two places to click, and screen readers get a name for only the first.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                if ui
                    .link(
                        RichText::new(trf("All {} stories ›", &[&stories.len()]))
                            .size(theme::px(13.0)),
                    )
                    .clicked()
                {
                    all = true;
                }
            }
        });
        if let Some(button) = new_story {
            self.new_story_menu(&button, trip_id, days);
        }
        if all {
            self.trip_stories.insert(trip_id);
        }
        if let Some(id) = open {
            self.open_story(id);
        }
    }

    /// The menu of ways to start a Story, under `button`; the new Story opens.
    fn new_story_menu(&mut self, button: &egui::Response, trip_id: i64, days: &[TripDay]) {
        // The Stories tab hides the grid, so a selection there is out of sight.
        let selected = !self.selection.is_empty() && !self.trip_stories.contains(&trip_id);
        let (mut blank, mut from_days, mut some_dates, mut from_selection) =
            (false, false, false, false);
        let popup = egui::Popup::menu(button).show(|ui| {
            if ui.button(tr("Blank story")).clicked() {
                blank = true;
            }
            let filled = days.iter().any(|day| day.members > 0);
            let by_day = ui.add_enabled(filled, egui::Button::new(tr("From the trip's days")));
            if by_day
                .on_hover_text(tr("A heading for each day and its photos in order, to write around. Videos are left out."))
                .on_disabled_hover_text(tr("Put photos in days first"))
                .clicked()
            {
                from_days = true;
            }
            let some = ui.button(tr("For some dates…"));
            if some.on_hover_text(tr("Choose the dates the story is about, to start it blank or with their photos")).clicked() {
                some_dates = true;
            }
            let picked = ui.add_enabled(selected, egui::Button::new(tr("From the selected photos")));
            if picked.on_disabled_hover_text(tr("Select photos first")).clicked() {
                from_selection = true;
            }
        });
        if popup.is_none() {
            button.clone().on_hover_text(tr("Write about this trip"));
        }
        let mut open = None;
        if blank {
            match self.db.create_story(trip_id, "") {
                Ok(id) => open = Some(id),
                Err(err) => self.activity = err,
            }
        }
        if from_selection {
            match self.db.create_story(trip_id, &self.trip_title(trip_id)) {
                Ok(id) => {
                    self.add_selection_to_story(id, Group::Separate);
                    open = Some(id);
                }
                Err(err) => self.activity = err,
            }
        }
        if from_days {
            match self.story_from_days(trip_id, None) {
                Ok(id) => open = Some(id),
                Err(err) => self.activity = err,
            }
        }
        if some_dates {
            self.ask_new_story(trip_id);
        }
        if let Some(id) = open {
            self.open_story(id);
        }
    }

    /// Asks which dates a new Story is about, the Trip's to begin with.
    pub(super) fn ask_new_story(&mut self, trip_id: i64) {
        let days = self.days_of(trip_id);
        let trip = self.trips.iter().find(|trip| trip.id == trip_id);
        let photos = trip.is_some_and(|trip| trip.members > 0);
        let dates = trip_span(trip, &days);
        self.modal = Modal::NewStory(StoryDialog {
            trip_id,
            dates,
            photos,
            error: String::new(),
        });
    }

    /// A Story about the dates `dates`, or the whole Trip, begun with a
    /// heading for each Day or date and its photos.
    pub(super) fn story_from_days(
        &mut self,
        trip_id: i64,
        dates: Option<(NaiveDate, NaiveDate)>,
    ) -> Result<i64, String> {
        let title = self.trip_title(trip_id);
        let (id, videos) = self
            .db
            .create_story_from_days(trip_id, &title, dates, day_label)?;
        if videos > 0 {
            self.activity = trf("{} videos were left out of the story", &[&videos]);
        }
        Ok(id)
    }

    pub(super) fn new_story_modal(&mut self, ctx: &egui::Context) {
        let Modal::NewStory(dialog) = &self.modal else {
            return;
        };
        let trip_id = dialog.trip_id;
        let days = self.days_of(trip_id);
        let span = trip_span(self.trips.iter().find(|trip| trip.id == trip_id), &days);
        let Modal::NewStory(dialog) = &mut self.modal else {
            return;
        };
        let mut close = false;
        let mut create = false;
        let response = egui::Modal::new(egui::Id::unique("new-story")).frame(about::dialog_frame()).show(ctx, |ui| {
            ui.set_width(SHORT_DIALOG);
            about::title_bar(ui, &self.logo, tr("New story"), &mut close);
            egui::Frame::new().inner_margin(theme::DIALOG_MARGIN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(tr("Dates"));
                let readable = date_range(ui, "new-story-dates", &mut dialog.dates, span.map(|span| span.0)).is_some();
                ui.add_space(4.0);
                theme::checkbox(ui, &mut dialog.photos, tr("Start with their photos"));
                let hint = if dialog.photos {
                    tr("A heading for each day and its photos in order, to write around. Videos are left out.")
                } else {
                    tr("A blank story. Add photos… shows the photos of these dates first.")
                };
                ui.label(RichText::new(hint).size(theme::px(12.0)).color(theme::muted()));
                if !dialog.error.is_empty() {
                    ui.label(RichText::new(&dialog.error).color(theme::danger()));
                }
                theme::dialog_actions(ui, "new-trip-actions", |ui| {
                    if ui.button(tr("Cancel")).clicked() {
                        close = true;
                    }
                    if ui.add_enabled(readable, theme::primary_button(tr("Create"))).clicked() {
                        create = true;
                    }
                });
            });
        });
        if create {
            let (trip_id, mut range, photos) = (dialog.trip_id, dialog.dates, dialog.photos);
            // A blank Story on the Trip's own dates is about the whole Trip,
            // so it follows them when they change. One begun with photos
            // keeps them, as the whole Trip's photos are only those in Days.
            if range == span && !photos {
                range = None;
            }
            let made = if photos {
                self.story_from_days(trip_id, range)
            } else {
                self.db.create_story_about(trip_id, "", range)
            };
            match made {
                Ok(id) => {
                    self.modal = Modal::None;
                    self.open_story(id);
                }
                Err(err) => {
                    if let Modal::NewStory(dialog) = &mut self.modal {
                        dialog.error = err;
                    }
                }
            }
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    /// The Trip's Stories as cards: open one, archive or delete it, or start a new one.
    fn story_cards(&mut self, ui: &mut egui::Ui, trip_id: i64, days: &[TripDay]) {
        let stories = self.db.stories(trip_id);
        let mut open: Option<i64> = None;
        let mut archive: Option<(i64, bool)> = None;
        let mut delete: Option<(i64, String)> = None;
        // Each Story as a card with its cover and how far along it is, and
        // a last card that starts a new one.
        let mut new_story: Option<egui::Response> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(CARD_GAP);
            for story in &stories {
                let name = story_name(story);
                let (rect, card) = ui.allocate_exact_size(STORY_CARD, egui::Sense::click());
                let card = card
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(tr("Click to edit. Right-click for more."));
                card.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, theme::CARD_RADIUS, theme::sidebar());
                if card.hovered() || card.has_focus() {
                    painter.rect_stroke(
                        rect,
                        theme::CARD_RADIUS,
                        egui::Stroke::new(2.0, theme::button()),
                        egui::StrokeKind::Inside,
                    );
                }
                let cover = egui::Rect::from_min_size(rect.min, Vec2::new(rect.width(), 76.0))
                    .shrink(COVER_INSET);
                painter.rect_filled(cover, theme::RADIUS, theme::placeholder());
                if let Some(photo) = self.story_cover(story).and_then(|id| self.db.photo(id)) {
                    self.ensure_thumb(photo.id, &photo.path);
                    if let Some((texture, w, h)) = self.thumb_texture(photo.id) {
                        theme::paint_image_rounded(
                            &painter,
                            &texture,
                            cover,
                            theme::cover_uv(w, h),
                            photo.rotation,
                            f32::from(theme::RADIUS),
                        );
                    }
                }
                let (status, color) = if story.archived {
                    (tr("Archived"), theme::muted())
                } else if story.finished {
                    (tr("Finished"), theme::button())
                } else {
                    (tr("Draft"), theme::muted())
                };
                // The title, cut short of the status badge at the right.
                let line = cover.bottom() + 15.0;
                let badge = painter.layout_no_wrap(status.to_string(), theme::font(11.0), color);
                let badge_rect = egui::Rect::from_min_size(
                    egui::pos2(
                        rect.right() - CARD_TEXT_MARGIN - badge.size().x - 12.0,
                        line - badge.size().y / 2.0 - 2.0,
                    ),
                    badge.size() + Vec2::new(12.0, 4.0),
                );
                painter.rect_filled(
                    badge_rect,
                    theme::pill_radius(badge_rect),
                    color.gamma_multiply(0.15),
                );
                painter.galley(badge_rect.min + Vec2::new(6.0, 2.0), badge, color);
                let title = painter.layout_no_wrap(name.clone(), theme::font(13.5), theme::text());
                let left = rect.left() + CARD_TEXT_MARGIN;
                let clip = egui::Rect::from_min_max(
                    egui::pos2(left, line - title.size().y / 2.0),
                    egui::pos2(badge_rect.left() - 6.0, line + title.size().y / 2.0),
                );
                painter
                    .with_clip_rect(clip)
                    .galley(clip.min, title, theme::text());
                if card.clicked() {
                    open = Some(story.id);
                }
                card.context_menu(|ui| {
                    if ui.button(tr("Edit")).clicked() {
                        open = Some(story.id);
                        ui.close();
                    }
                    let label = if story.archived {
                        tr("Restore story")
                    } else {
                        tr("Archive story")
                    };
                    if ui.button(label).clicked() {
                        archive = Some((story.id, !story.archived));
                        ui.close();
                    }
                    if ui.button(tr("Delete story…")).clicked() {
                        delete = Some((story.id, name.clone()));
                        ui.close();
                    }
                });
            }
            let (rect, button) = ui.allocate_exact_size(STORY_CARD, egui::Sense::click());
            let button = button.on_hover_cursor(egui::CursorIcon::PointingHand);
            button.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, tr("New story"))
            });
            let color = if button.hovered() {
                theme::button()
            } else {
                theme::muted()
            };
            let painter = ui.painter_at(rect);
            // Set in by its outline's width, so rounded a little less to stay
            // even with the cards beside it.
            painter.rect_stroke(
                rect.shrink(1.0),
                theme::CARD_RADIUS - 1,
                egui::Stroke::new(1.0, color.gamma_multiply(0.45)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center() - Vec2::new(0.0, 10.0),
                egui::Align2::CENTER_CENTER,
                "+",
                theme::font(22.0),
                color,
            );
            painter.text(
                rect.center() + Vec2::new(0.0, 14.0),
                egui::Align2::CENTER_CENTER,
                tr("New story"),
                theme::font(13.0),
                color,
            );
            new_story = Some(button);
        });
        if let Some(button) = new_story {
            self.new_story_menu(&button, trip_id, days);
        }
        if let Some((id, archived)) = archive {
            self.db.set_story_archived(id, archived);
        }
        if let Some((id, name)) = delete {
            self.modal = Modal::DeleteStory(id, name);
        }
        if let Some(id) = open {
            self.open_story(id);
        }
    }

    /// The photo on a Story's card: its cover, or else its first photo.
    fn story_cover(&self, story: &Story) -> Option<i64> {
        let media = story.cover.or_else(|| {
            self.db
                .story_blocks(story.id)
                .iter()
                .find_map(|block| block.block.media().first().map(|media| media.media_id))
        })?;
        self.db.media_photo(media)
    }

    /// The toolbar menu that adds the selected photos to one of the Trip's Stories.
    pub(super) fn add_to_story_menu(&mut self, ui: &mut egui::Ui) {
        let Nav::Trip(trip_id) = self.nav else { return };
        let stories: Vec<_> = self
            .db
            .stories(trip_id)
            .into_iter()
            .filter(|story| !story.archived)
            .collect();
        if stories.is_empty() {
            return;
        }
        let mut pick: Option<(i64, Group)> = None;
        let button = ui.button(tr("Add to Story"));
        let popup = egui::Popup::menu(&button).show(|ui| {
            for story in &stories {
                ui.menu_button(story_name(story), |ui| {
                    if ui.button(tr("As separate photos")).clicked() {
                        pick = Some((story.id, Group::Separate));
                    }
                    if ui.button(tr("As one gallery")).clicked() {
                        pick = Some((story.id, Group::Gallery));
                    }
                    if ui
                        .button(tr("As a photo grid"))
                        .on_hover_text(tr("Side by side in rows, with one description"))
                        .clicked()
                    {
                        pick = Some((story.id, Group::Grid));
                    }
                });
            }
        });
        if popup.is_none() {
            button.on_hover_text(tr("Add the selected photos to the end of a story"));
        }
        if let Some((story_id, group)) = pick {
            self.add_selection_to_story(story_id, group);
        }
    }

    /// The library's GPS tracks linked to the Trip, each to the whole Trip
    /// or to one of its Days. Shown once the library has a track.
    fn tracks_row(&mut self, ui: &mut egui::Ui, trip_id: i64, days: &[TripDay]) {
        let linked = self.tracks_of(trip_id);
        let choices = self.track_choices();
        if linked.is_empty() && choices.is_empty() {
            return;
        }
        let mut link: Option<(i64, Option<i64>)> = None;
        let mut unlink: Option<i64> = None;
        let mut geotag = false;
        labelled_row(ui, tr("Tracks"), |ui| {
            for track in &linked {
                let day = track
                    .day_id
                    .and_then(|id| days.iter().find(|day| day.id == id));
                let mut label = match day {
                    Some(day) => format!("{} · {}", track.name, day_name(day)),
                    None => track.name.clone(),
                };
                if track.track_id.is_none() {
                    label = trf("{} (unavailable)", &[&label]);
                }
                let chip = ui.selectable_label(false, label);
                let chip = if track.track_id.is_none() {
                    chip.on_hover_text(tr("Its file is no longer in the library. The link comes back when the library finds it again."))
                } else {
                    chip.on_hover_text(tr("Right-click to choose its day or remove it"))
                };
                chip.context_menu(|ui| {
                    if let Some(track_id) = track.track_id {
                        if ui
                            .selectable_label(track.day_id.is_none(), tr("Whole trip"))
                            .clicked()
                        {
                            link = Some((track_id, None));
                            ui.close();
                        }
                        for day in days {
                            if ui
                                .selectable_label(track.day_id == Some(day.id), day_name(day))
                                .clicked()
                            {
                                link = Some((track_id, Some(day.id)));
                                ui.close();
                            }
                        }
                        ui.separator();
                    }
                    if ui.button(tr("Remove from Trip")).clicked() {
                        unlink = Some(track.id);
                        ui.close();
                    }
                });
            }
            let unlinked: Vec<_> = choices
                .iter()
                .filter(|(id, _, _)| !linked.iter().any(|track| track.track_id == Some(*id)))
                .collect();
            if !unlinked.is_empty() {
                let button = ui.button(tr("Add track"));
                let popup = egui::Popup::menu(&button).show(|ui| {
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for (id, name, started) in &unlinked {
                                let label = match started {
                                    Some(at) => format!("{name} · {}", format_day(*at)),
                                    None => name.clone(),
                                };
                                if ui.selectable_label(false, label).clicked() {
                                    link = Some((*id, None));
                                }
                            }
                        });
                });
                if popup.is_none() {
                    button.on_hover_text(tr("Link a GPS track from the library to this trip. The track itself stays where it is."));
                }
            }
            if linked.iter().any(|track| track.track_id.is_some())
                && ui
                    .button(tr("Geotag photos…"))
                    .on_hover_text(tr(
                        "Give the trip's photos the places its tracks were at when they were taken",
                    ))
                    .clicked()
            {
                geotag = true;
            }
        });
        if geotag {
            self.open_trip_geotag(trip_id);
        }
        if let Some((track_id, day_id)) = link {
            if let Err(err) = self.db.link_trip_track(trip_id, track_id, day_id) {
                self.activity = err;
            }
        }
        if let Some(link_id) = unlink {
            self.db.unlink_trip_track(link_id);
        }
    }

    pub(super) fn unavailable_modal(&mut self, ctx: &egui::Context) {
        let Modal::Unavailable(dialog) = &self.modal else {
            return;
        };
        let trip_id = dialog.trip_id;
        let error = dialog.error.clone();
        let query = MemberQuery {
            unavailable: true,
            ..MemberQuery::default()
        };
        let members = self.unavailable_of(trip_id);
        let total = self.members_counted(trip_id, query);
        let mut close = false;
        let mut locate: Option<i64> = None;
        let response = egui::Modal::new(egui::Id::unique("trip-unavailable")).frame(about::dialog_frame()).show(ctx, |ui| {
            ui.set_width(WIDE_DIALOG);
            about::title_bar(ui, &self.logo, tr("Unavailable photos"), &mut close);
            egui::Frame::new().inner_margin(theme::DIALOG_MARGIN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(RichText::new(tr(
                    "These photos are no longer in the library, perhaps because their drive is disconnected or their folder was removed. They come back by themselves when the library finds their files again. To link one by hand, locate its file.",
                ))
                .color(theme::muted()));
                if members.is_empty() {
                    ui.label(tr("Every photo of this trip is in the library."));
                }
                egui::ScrollArea::vertical().max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
                    for member in &members {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(theme::scaled(430.0));
                                ui.label(&member.filename);
                                ui.label(RichText::new(&member.path).size(theme::px(12.0)).color(theme::muted()));
                            });
                            if ui.button(tr("Locate…")).clicked() {
                                locate = Some(member.media_id);
                            }
                        });
                        ui.separator();
                    }
                });
                if total > members.len() as i64 {
                    ui.label(RichText::new(trf("{} of {}", &[&members.len(), &total])).color(theme::muted()));
                }
                if !error.is_empty() {
                    ui.label(RichText::new(&error).color(theme::danger()));
                }
                theme::dialog_actions(ui, "trip-members-actions", |ui| {
                    if ui.add(theme::primary_button(tr("Done"))).clicked() {
                        close = true;
                    }
                });
            });
        });
        if let Some(media_id) = locate {
            let error = self.locate_member(media_id);
            if let Modal::Unavailable(dialog) = &mut self.modal {
                dialog.error = error;
            }
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    /// Reads the capture times the Trip's photos lack, then suggests their
    /// Days, on a thread of its own.
    fn suggest_days(&mut self, ctx: &egui::Context, trip_id: i64) {
        self.day_undo = None;
        let progress = self.start_suggesting(trip_id);
        let db_path = self.data_dir.join("picasso.db");
        let events = self.events_tx.clone();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("picasso-days".into())
            .spawn(move || {
                let outcome = crate::db::Database::open(&db_path).and_then(|db| {
                    read_captures(&db, trip_id, &progress, &ctx)?;
                    db.suggest_days(trip_id)
                });
                let _ = events.send(UiEvent::DaysSuggested { trip_id, outcome });
                ctx.request_repaint();
            });
    }

    /// Reads the capture times the Trip's photos lack, as Suggest days
    /// does, then suggests their Places, on a thread of its own.
    fn suggest_places(&mut self, ctx: &egui::Context, trip_id: i64, distance: f64, gap: i64) {
        let progress = self.start_suggesting(trip_id);
        let db_path = self.data_dir.join("picasso.db");
        let events = self.events_tx.clone();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("picasso-places".into())
            .spawn(move || {
                let outcome = crate::db::Database::open(&db_path).and_then(|db| {
                    read_captures(&db, trip_id, &progress, &ctx)?;
                    db.suggest_places(trip_id, distance, gap)
                });
                let _ = events.send(UiEvent::PlacesSuggested { trip_id, outcome });
                ctx.request_repaint();
            });
    }

    fn start_suggesting(&mut self, trip_id: i64) -> Arc<crate::story_html::Progress> {
        let progress = Arc::new(crate::story_html::Progress::default());
        self.suggesting = Some(trip_id);
        self.suggest_progress = Some(progress.clone());
        progress
    }

    fn end_suggesting(&mut self, trip_id: i64) {
        if self.suggesting == Some(trip_id) {
            self.suggesting = None;
            self.suggest_progress = None;
        }
    }

    /// While a suggestion runs: a spinner, how many photos' times it has
    /// read, and Cancel.
    fn suggesting_status(&self, ui: &mut egui::Ui) {
        let Some(progress) = &self.suggest_progress else {
            return;
        };
        theme::spinner(ui, 13.0);
        let (done, total) = (
            progress.done.load(Ordering::Relaxed),
            progress.total.load(Ordering::Relaxed),
        );
        if total > 0 && done < total {
            ui.label(
                RichText::new(trf("Reading times: {} of {}", &[&done, &total]))
                    .size(theme::px(12.0))
                    .color(theme::muted()),
            );
        }
        if ui
            .link(RichText::new(tr("Cancel")).size(theme::px(13.0)))
            .on_hover_text(tr("Stop; the times read so far are kept for next time"))
            .clicked()
        {
            progress.cancel.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn on_places_suggested(
        &mut self,
        trip_id: i64,
        outcome: Result<PlaceSuggestion, String>,
    ) {
        self.end_suggesting(trip_id);
        self.activity = match outcome {
            Ok(done) if done.from_tracks > 0 => format!(
                "{}  ·  {}",
                trf("{} places", &[&done.places]),
                trf("{} placed by a track", &[&done.from_tracks])
            ),
            Ok(done) => trf("{} places", &[&done.places]),
            Err(err) => err,
        };
        self.reload();
    }

    /// Fills the open Place dialog with the names looked up, leaving the
    /// saving to the person editing it.
    pub(super) fn on_place_named(
        &mut self,
        place_id: i64,
        outcome: Result<crate::geocode::PlaceNames, String>,
    ) {
        let Modal::PlaceDetails(dialog) = &mut self.modal else {
            return;
        };
        if dialog.place_id != place_id {
            return;
        }
        dialog.looking_up = false;
        match outcome {
            Ok(names) if names.name.is_empty() => {
                dialog.error = tr("No name was found for this position").into()
            }
            Ok(names) => {
                dialog.name = names.name;
                dialog.local_name = names.local_name;
            }
            Err(err) => dialog.error = err,
        }
    }

    pub(super) fn on_days_suggested(
        &mut self,
        trip_id: i64,
        outcome: Result<DaySuggestion, String>,
    ) {
        self.end_suggesting(trip_id);
        self.activity = match outcome {
            Ok(outcome) => {
                let mut text = trf("Suggested days for {} photos", &[&outcome.assigned]);
                for &(reason, count) in &outcome.review {
                    text.push_str(" · ");
                    text.push_str(&review_text(reason, count));
                }
                text
            }
            Err(err) => err,
        };
        self.reload();
    }

    /// The toolbar menu that puts the selected photos in a Day of the Trip.
    pub(super) fn day_menu(&mut self, ui: &mut egui::Ui) {
        let Nav::Trip(trip_id) = self.nav else { return };
        let days = self.db.trip_days(trip_id);
        let mut target: Option<Option<i64>> = None;
        let mut create = false;
        let button = ui.button(tr("Move to Day"));
        let popup = egui::Popup::menu(&button).show(|ui| {
            for day in &days {
                if ui.selectable_label(false, day_name(day)).clicked() {
                    target = Some(Some(day.id));
                }
            }
            if !days.is_empty() {
                ui.separator();
            }
            if ui.button(tr("New day")).clicked() {
                create = true;
            }
            if ui.button(tr("No day")).clicked() {
                target = Some(None);
            }
        });
        if popup.is_none() {
            button.on_hover_text(tr(
                "Put the selected photos in a day of this trip (Alt+1 … Alt+9, Alt+0 for no day)",
            ));
        }
        if create {
            match self.db.add_trip_day(trip_id, None, "") {
                Ok(day_id) => target = Some(Some(day_id)),
                Err(err) => self.activity = err,
            }
        }
        if let Some(day_id) = target {
            self.move_selection_to_day(trip_id, day_id);
        }
    }

    /// Puts the selected photos in Day `day_id` of the Trip, or in none,
    /// in one step that Undo takes back. The menu and the shortcuts use it.
    fn move_selection_to_day(&mut self, trip_id: i64, day_id: Option<i64>) {
        if self.selection.is_empty() {
            return;
        }
        let photos = self.selection_in_order();
        let media = self.db.add_to_trip(trip_id, &photos).unwrap_or_default();
        match self
            .db
            .move_to_day(trip_id, day_id, &media, DaySource::User)
        {
            Ok(before) => {
                self.activity = trf("Moved {} photos", &[&before.len()]);
                self.day_undo = Some((trip_id, before));
            }
            Err(err) => self.activity = err,
        }
        self.reload();
    }

    /// Moves the selected photos within the Day being shown.
    pub(super) fn arrange_menu(&mut self, ui: &mut egui::Ui) {
        let (Nav::Trip(trip_id), DayFilter::Day(day_id)) = (&self.nav, self.trip_filter.day) else {
            return;
        };
        let trip_id = *trip_id;
        let mut step = None;
        let button = ui.button(tr("Arrange"));
        let popup = egui::Popup::menu(&button).show(|ui| {
            for (label, choice) in [
                ("Move to start", Arrange::Start),
                ("Move earlier", Arrange::Earlier),
                ("Move later", Arrange::Later),
                ("Move to end", Arrange::End),
            ] {
                if ui.button(tr(label)).clicked() {
                    step = Some(choice);
                }
            }
        });
        if popup.is_none() {
            button.on_hover_text(tr("Change where the selected photos are in this day (Alt+↑, Alt+↓, Alt+Home, Alt+End)"));
        }
        if let Some(step) = step {
            self.arrange_selection(trip_id, day_id, step);
        }
    }

    /// Moves the selected photos within Day `day_id`. The menu and the
    /// shortcuts use it.
    fn arrange_selection(&mut self, trip_id: i64, day_id: i64, step: Arrange) {
        if self.selection.is_empty() {
            return;
        }
        let query = MemberQuery {
            day: DayFilter::Day(day_id),
            ..MemberQuery::default()
        };
        let members = self.db.trip_members(trip_id, &query, 0, usize::MAX);
        let order: Vec<i64> = members.iter().map(|member| member.media_id).collect();
        let selected: Vec<bool> = members
            .iter()
            .map(|member| {
                member
                    .photo_id
                    .is_some_and(|id| self.selection.contains(&id))
            })
            .collect();
        if let Err(err) = self.db.order_day(day_id, &arrange(&order, &selected, step)) {
            self.activity = err;
        }
        self.reload();
    }

    /// Shortcuts of a Trip's grid, while no text field has the keys:
    /// Alt+1…9 puts the selection in that Day and Alt+0 in none; Alt+Up,
    /// Down, Home, and End move it within the Day shown; Ctrl+Z takes back
    /// the last Day move.
    pub(super) fn trip_keys(&mut self, ctx: &egui::Context) {
        let Nav::Trip(trip_id) = self.nav else { return };
        let alt = |key| ctx.input_mut(|input| input.consume_key(Modifiers::ALT, key));
        const DIGITS: [Key; 10] = [
            Key::Num0,
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
            Key::Num9,
        ];
        if let Some(n) = DIGITS.iter().position(|key| alt(*key)) {
            if n == 0 {
                self.move_selection_to_day(trip_id, None);
            } else if let Some(day) = self.db.trip_days(trip_id).get(n - 1) {
                self.move_selection_to_day(trip_id, Some(day.id));
            }
        }
        if let DayFilter::Day(day_id) = self.trip_filter.day {
            let steps = [
                (Key::Home, Arrange::Start),
                (Key::ArrowUp, Arrange::Earlier),
                (Key::ArrowDown, Arrange::Later),
                (Key::End, Arrange::End),
            ];
            if let Some((_, step)) = steps.into_iter().find(|(key, _)| alt(*key)) {
                self.arrange_selection(trip_id, day_id, step);
            }
        }
        let undo = self
            .day_undo
            .as_ref()
            .is_some_and(|(undo_trip, _)| *undo_trip == trip_id);
        if undo && ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Z)) {
            self.undo_day_move();
        }
    }

    fn undo_day_move(&mut self) {
        let Some((trip_id, before)) = self.day_undo.take() else {
            return;
        };
        if let Err(err) = self.db.restore_day_assignments(trip_id, &before) {
            self.activity = err;
        }
        self.reload();
    }

    /// The Trip's Places as chips that show their photos, and Suggest
    /// places with how far apart and how long between photos a Place spans.
    fn places_row(&mut self, ui: &mut egui::Ui, trip_id: i64, filter: &mut MemberQuery) {
        let places = self.places_of(trip_id);
        if filter
            .place
            .is_some_and(|id| !places.iter().any(|place| place.id == id))
        {
            filter.place = None;
        }
        let settings_id = egui::Id::unique("suggest-places-settings");
        let (mut distance, mut hours) = ui
            .data(|data| data.get_temp::<(u32, u32)>(settings_id))
            .unwrap_or((300, 2));
        let mut edit: Option<TripPlace> = None;
        let mut delete: Option<i64> = None;
        let mut moved: Option<(usize, usize)> = None;
        let mut suggest = false;
        labelled_row(ui, tr("Places"), |ui| {
            if !places.is_empty()
                && ui
                    .selectable_label(filter.place.is_none(), tr("All"))
                    .clicked()
            {
                filter.place = None;
            }
            let mut actions = |ui: &mut egui::Ui, index: usize| {
                if ui.button(tr("Edit place…")).clicked() {
                    edit = Some(places[index].clone());
                    ui.close();
                }
                if ui
                    .add_enabled(index > 0, egui::Button::new(tr("Move earlier")))
                    .clicked()
                {
                    moved = Some((index, index - 1));
                    ui.close();
                }
                if ui
                    .add_enabled(
                        index + 1 < places.len(),
                        egui::Button::new(tr("Move later")),
                    )
                    .clicked()
                {
                    moved = Some((index, index + 1));
                    ui.close();
                }
                if ui
                    .button(tr("Delete place"))
                    .on_hover_text(tr("Its photos stay in the trip, at no place"))
                    .clicked()
                {
                    delete = Some(places[index].id);
                    ui.close();
                }
            };
            let label = |index: usize| {
                format!(
                    "{} ({})",
                    place_name(&places[index], index),
                    places[index].members
                )
            };
            if places.len() <= DAY_CHIPS {
                for (index, place) in places.iter().enumerate() {
                    let chip = ui
                        .selectable_label(filter.place == Some(place.id), label(index))
                        .on_hover_text(place_details(place));
                    if chip.clicked() {
                        filter.place = Some(place.id);
                    }
                    chip.context_menu(|ui| actions(ui, index));
                }
            } else {
                let current = places
                    .iter()
                    .position(|place| filter.place == Some(place.id));
                let shown = current.map_or_else(|| trf("{} places", &[&places.len()]), label);
                let picker = egui::ComboBox::from_id_salt(("trip-place", trip_id))
                    .selected_text(shown.clone())
                    .height(360.0)
                    .show_ui(ui, |ui| {
                        for (index, place) in places.iter().enumerate() {
                            if ui
                                .selectable_label(
                                    current == Some(index),
                                    format!("{}  {}", index + 1, label(index)),
                                )
                                .clicked()
                            {
                                filter.place = Some(place.id);
                            }
                        }
                    });
                theme::name_picker(&picker.response, tr("Places"), shown);
                if let Some(index) = current {
                    let more = theme::named(ui.button("⋯"), tr("Edit, move, or delete this place"));
                    egui::Popup::menu(&more).show(|ui| actions(ui, index));
                }
            }
            let busy = self.suggesting.is_some();
            let button = ui.add_enabled(!busy, egui::Button::new(tr("Suggest places")));
            if button
                .on_hover_text(tr("Group photos with a location into places: photos within the distance, with no longer gap between them. Places you named or moved stay as they are."))
                .clicked()
            {
                suggest = true;
            }
            ui.add(
                egui::DragValue::new(&mut distance)
                    .range(25..=5000)
                    .speed(5)
                    .suffix(" m"),
            )
            .on_hover_text(tr("How far apart photos at one place can be"));
            ui.add(egui::DragValue::new(&mut hours).range(1..=48).suffix(" h"))
                .on_hover_text(tr("The longest gap between photos of one visit"));
            if busy {
                self.suggesting_status(ui);
            }
        });
        ui.data_mut(|data| data.insert_temp(settings_id, (distance, hours)));
        if let Some(place) = edit {
            self.modal = Modal::PlaceDetails(PlaceDialog {
                place_id: place.id,
                name: place.name,
                local_name: place.local_name,
                notes: place.notes,
                position: (place.lat, place.lon),
                looking_up: false,
                error: String::new(),
            });
        }
        if let Some(id) = delete {
            if let Err(err) = self.db.delete_trip_place(id) {
                self.activity = err;
            }
            self.reload();
        }
        if let Some((from, to)) = moved {
            let mut order: Vec<i64> = places.iter().map(|place| place.id).collect();
            order.swap(from, to);
            if let Err(err) = self.db.reorder_trip_places(trip_id, &order) {
                self.activity = err;
            }
        }
        if suggest {
            self.suggest_places(
                ui.ctx(),
                trip_id,
                f64::from(distance),
                i64::from(hours) * 3600,
            );
        }
    }

    /// The Trip's documents, links, notes, and track files: each opens on a
    /// click, and its menu edits, locates, or deletes it.
    fn resources_row(&mut self, ui: &mut egui::Ui, trip_id: i64) {
        let resources = self.resources_of(trip_id);
        let mut edit: Option<TripResource> = None;
        let mut locate: Option<i64> = None;
        let mut delete: Option<i64> = None;
        labelled_row(ui, tr("Resources"), |ui| {
            for resource in &resources {
                let missing = resource.missing();
                let mut label = resource.shown_name();
                if missing {
                    label = trf("{} (missing)", &[&label]);
                }
                let chip = ui
                    .selectable_label(false, label)
                    .on_hover_text(resource_details(resource, missing));
                if chip.clicked() {
                    match resource.kind {
                        ResourceKind::Note => edit = Some(resource.clone()),
                        _ if missing => locate = Some(resource.id),
                        _ => {
                            let _ = open::that(&resource.reference);
                        }
                    }
                }
                chip.context_menu(|ui| {
                    let open = (resource.kind != ResourceKind::Note)
                        .then(|| ui.add_enabled(!missing, egui::Button::new(tr("Open"))));
                    if open.is_some_and(|open| {
                        open.on_disabled_hover_text(tr(
                            "The file isn't where it was. Click the resource to find it.",
                        ))
                        .clicked()
                    }) {
                        let _ = open::that(&resource.reference);
                        ui.close();
                    }
                    if ui.button(tr("Edit resource…")).clicked() {
                        edit = Some(resource.clone());
                        ui.close();
                    }
                    if resource.kind.is_file()
                        && ui
                            .button(tr("Locate…"))
                            .on_hover_text(tr("Choose where its file is now"))
                            .clicked()
                    {
                        locate = Some(resource.id);
                        ui.close();
                    }
                    if ui
                        .button(tr("Delete resource"))
                        .on_hover_text(tr("Its file, if any, stays where it is"))
                        .clicked()
                    {
                        delete = Some(resource.id);
                        ui.close();
                    }
                });
            }
            if ui.button(tr("Add resource…")).on_hover_text(tr("Keep a document, link, note, or track file with the trip. It stays private unless you allow it to be published.")).clicked() {
                edit = Some(TripResource::default());
            }
        });
        if let Some(resource) = edit {
            self.modal = Modal::Resource(ResourceDialog {
                trip_id,
                resource,
                error: String::new(),
            });
        }
        if let Some(id) = locate {
            if let Some(path) = rfd::FileDialog::new()
                .set_title(tr("Locate the file"))
                .pick_file()
            {
                if let Err(err) = self.db.locate_trip_resource(id, &path) {
                    self.activity = err;
                }
            }
        }
        if let Some(id) = delete {
            if let Err(err) = self.db.delete_trip_resource(id) {
                self.activity = err;
            }
        }
    }

    pub(super) fn resource_modal(&mut self, ctx: &egui::Context) {
        let Modal::Resource(dialog) = &mut self.modal else {
            return;
        };
        let mut close = false;
        let mut save = false;
        let title = if dialog.resource.id == 0 {
            tr("Add resource")
        } else {
            tr("Edit resource")
        };
        let response = egui::Modal::new(egui::Id::unique("trip-resource")).frame(about::dialog_frame()).show(ctx, |ui| {
            ui.set_width(SHORT_DIALOG);
            about::title_bar(ui, &self.logo, title, &mut close);
            egui::Frame::new().inner_margin(theme::DIALOG_MARGIN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let resource = &mut dialog.resource;
                ui.horizontal(|ui| {
                    for kind in ResourceKind::ALL {
                        if ui.selectable_label(resource.kind == kind, tr(kind.label())).clicked() && resource.kind != kind {
                            if resource.kind.is_file() != kind.is_file() || kind == ResourceKind::Note {
                                resource.reference.clear();
                            }
                            resource.kind = kind;
                        }
                    }
                });
                ui.label(tr("Title"));
                ui.add(egui::TextEdit::singleline(&mut resource.title).hint_text(tr("Optional")).desired_width(f32::INFINITY));
                match resource.kind {
                    ResourceKind::Link => {
                        ui.label(tr("Web address"));
                        ui.add(egui::TextEdit::singleline(&mut resource.reference).hint_text("https://").desired_width(f32::INFINITY));
                    }
                    ResourceKind::Note => {}
                    _ => {
                        ui.label(tr("File"));
                        ui.horizontal(|ui| {
                            if ui.button(tr("Choose…")).clicked() {
                                let mut picker = rfd::FileDialog::new();
                                if resource.kind == ResourceKind::Track {
                                    picker = picker.add_filter(tr("Tracks"), &["gpx", "kml", "kmz", "json", "geojson"]);
                                }
                                if let Some(path) = picker.pick_file() {
                                    resource.reference = path.to_string_lossy().into_owned();
                                }
                            }
                            let shown = if resource.reference.is_empty() { tr("No file chosen").to_string() } else { resource.reference.clone() };
                            ui.add(egui::Label::new(RichText::new(shown).color(theme::muted())).truncate());
                        });
                        ui.label(RichText::new(tr("Picasso keeps where the file is, not a copy.")).size(theme::px(12.5)).color(theme::muted()));
                    }
                }
                ui.label(tr("Notes"));
                ui.add(egui::TextEdit::multiline(&mut resource.notes).desired_rows(3).desired_width(f32::INFINITY));
                ui.add_space(4.0);
                theme::checkbox(ui, &mut resource.publish, tr("May be published"));
                let privacy = if resource.publish {
                    tr("Allowed: a Story or post you publish may show its title, notes, and link. Files are never uploaded.")
                } else {
                    tr("Private: it never goes into anything you publish or export.")
                };
                ui.label(RichText::new(privacy).size(theme::px(12.5)).color(theme::muted()));
                if !dialog.error.is_empty() {
                    ui.label(RichText::new(&dialog.error).color(theme::danger()));
                }
                theme::dialog_actions(ui, "trip-edit-actions", |ui| {
                    if ui.button(tr("Cancel")).clicked() {
                        close = true;
                    }
                    if ui.add(theme::primary_button(tr("Save"))).clicked() {
                        save = true;
                    }
                });
            });
        });
        if save {
            match self.db.save_trip_resource(dialog.trip_id, &dialog.resource) {
                Ok(_) => self.modal = Modal::None,
                Err(err) => dialog.error = err,
            }
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    pub(super) fn place_modal(&mut self, ctx: &egui::Context) {
        let Modal::PlaceDetails(dialog) = &mut self.modal else {
            return;
        };
        let mut close = false;
        let mut save = false;
        let mut look_up = false;
        let allowed = self.config.flag("place_lookup").unwrap_or(false);
        let response = egui::Modal::new(egui::Id::unique("trip-place")).frame(about::dialog_frame()).show(ctx, |ui| {
            ui.set_width(SHORT_DIALOG);
            about::title_bar(ui, &self.logo, tr("Edit place"), &mut close);
            egui::Frame::new().inner_margin(theme::DIALOG_MARGIN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut dialog.name).hint_text(tr("Optional")).desired_width(f32::INFINITY));
                ui.label(tr("Local name"));
                ui.add(egui::TextEdit::singleline(&mut dialog.local_name).hint_text(tr("In the local language, if different")).desired_width(f32::INFINITY));
                ui.label(tr("Notes"));
                ui.add(egui::TextEdit::multiline(&mut dialog.notes).desired_rows(3).desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{:.5}, {:.5}", dialog.position.0, dialog.position.1)).color(theme::muted()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if dialog.looking_up {
                            theme::spinner(ui, 28.0);
                        }
                        let hint = if allowed {
                            tr("Sends this position, rounded to about 100 m, to OpenStreetMap Nominatim and fills in the names. Answers are kept on this computer.")
                        } else {
                            tr("Turn on looking up place names in Settings › Map first")
                        };
                        let button = ui.add_enabled(allowed && !dialog.looking_up, egui::Button::new(tr("Look up name")));
                        if button.on_hover_text(hint).on_disabled_hover_text(hint).clicked() {
                            look_up = true;
                        }
                    });
                });
                if !dialog.error.is_empty() {
                    ui.label(RichText::new(&dialog.error).color(theme::danger()));
                }
                theme::dialog_actions(ui, "place-edit-actions", |ui| {
                    if ui.button(tr("Cancel")).clicked() {
                        close = true;
                    }
                    if ui.add(theme::primary_button(tr("Save"))).clicked() {
                        save = true;
                    }
                });
            });
        });
        if look_up {
            dialog.looking_up = true;
            dialog.error.clear();
            let (place_id, (lat, lon)) = (dialog.place_id, dialog.position);
            let dir = self.cache_dir.join("places");
            let lang = crate::i18n::current().code();
            let events = self.events_tx.clone();
            let ctx = ctx.clone();
            let _ = std::thread::Builder::new()
                .name("picasso-place-name".into())
                .spawn(move || {
                    let outcome = crate::geocode::reverse(&dir, lat, lon, lang);
                    let _ = events.send(UiEvent::PlaceNamed { place_id, outcome });
                    ctx.request_repaint();
                });
        }
        if save {
            match self.db.update_trip_place(
                dialog.place_id,
                &dialog.name,
                &dialog.local_name,
                &dialog.notes,
            ) {
                Ok(()) => {
                    self.modal = Modal::None;
                    self.reload();
                }
                Err(err) => dialog.error = err,
            }
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    pub(super) fn day_modal(&mut self, ctx: &egui::Context) {
        let Modal::DayDetails(dialog) = &mut self.modal else {
            return;
        };
        let mut close = false;
        let mut save = false;
        let response = egui::Modal::new(egui::Id::unique("trip-day"))
            .frame(about::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(SHORT_DIALOG);
                about::title_bar(ui, &self.logo, tr("Edit day"), &mut close);
                egui::Frame::new()
                    .inner_margin(theme::DIALOG_MARGIN)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.label(tr("Title"));
                        ui.add(
                            egui::TextEdit::singleline(&mut dialog.title)
                                .hint_text(tr("Optional"))
                                .desired_width(f32::INFINITY),
                        );
                        ui.label(tr("Date"));
                        date_field(ui, "day-date", &mut dialog.date, "2026-03-01");
                        ui.label(tr("Notes"));
                        ui.add(
                            egui::TextEdit::multiline(&mut dialog.notes)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                        if !dialog.error.is_empty() {
                            ui.label(RichText::new(&dialog.error).color(theme::danger()));
                        }
                        theme::dialog_actions(ui, "trip-day-actions", |ui| {
                            if ui.button(tr("Cancel")).clicked() {
                                close = true;
                            }
                            if ui.add(theme::primary_button(tr("Save"))).clicked() {
                                save = true;
                            }
                        });
                    });
            });
        if save {
            let Some(date) = parse_day(&dialog.date) else {
                dialog.error = tr("Type dates such as 2026-03-01").into();
                return;
            };
            match self
                .db
                .update_trip_day(dialog.day_id, date, &dialog.title, &dialog.notes)
            {
                Ok(()) => {
                    self.modal = Modal::None;
                    self.reload();
                }
                Err(err) => dialog.error = err,
            }
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    /// Asks for the file of an unavailable member and links it, if the
    /// library has that file. Returns why it couldn't, or nothing.
    fn locate_member(&mut self, media_id: i64) -> String {
        let Some(file) = rfd::FileDialog::new()
            .set_title(tr("Locate the photo"))
            .pick_file()
        else {
            return String::new();
        };
        let Some(photo_id) = self.db.photo_at_path(&file) else {
            return tr("That file isn't in the library. Add its folder to the library first, then locate it again.").into();
        };
        match self.db.relink_media_to(media_id, photo_id) {
            Ok(()) => {
                self.activity = tr("Photo linked again").into();
                self.reload();
                String::new()
            }
            Err(_) => tr("That file is already linked to another photo of a trip or story.").into(),
        }
    }

    pub(super) fn open_new_trip(&mut self, photos: Vec<i64>) {
        let preview = if photos.is_empty() {
            AddPreview::default()
        } else {
            self.db.preview_add_to_trip(0, &photos)
        };
        self.modal = Modal::Trip(TripDialog {
            editing: None,
            title: String::new(),
            zone: String::new(),
            trip_time: false,
            destination: String::new(),
            description: String::new(),
            first_day: String::new(),
            last_day: String::new(),
            photos,
            preview,
            error: String::new(),
        });
    }

    /// The new-trip dialog for a group Suggest trips found, started with its
    /// dates, main folder and, from where its photos were taken, time zone.
    pub(super) fn create_suggested_trip(&mut self, candidate: &TripCandidate) {
        self.open_new_trip(candidate.photos.clone());
        // Where its photos were taken gives the time zone.
        let zone = TripZone::of_positions(&self.db.photo_positions(&candidate.photos));
        // The group's dates and main folder start the dialog, to change there.
        // A photo's time is its camera clock read as this computer's time,
        // so reading it back the same way gives the clock's own date.
        if let Modal::Trip(trip) = &mut self.modal {
            let day = |at: i64| {
                Local
                    .timestamp_opt(at, 0)
                    .single()
                    .map(|at| at.date_naive().to_string())
                    .unwrap_or_default()
            };
            if let Some(zone) = &zone {
                trip.zone = zone.code();
            }
            trip.first_day = day(candidate.first);
            trip.last_day = day(candidate.last);
            trip.title = candidate.folders.first().cloned().unwrap_or_default();
        }
    }

    pub(super) fn open_suggest_trips(&mut self) {
        let shots = self.db.trip_shots();
        let mut cameras: Vec<(String, usize, i32)> = Vec::new();
        for shot in shots.iter().filter(|shot| !shot.camera.is_empty()) {
            match cameras.iter_mut().find(|(name, ..)| *name == shot.camera) {
                Some((_, count, _)) => *count += 1,
                None => cameras.push((shot.camera.clone(), 1, 0)),
            }
        }
        cameras.sort_by_key(|(_, count, _)| std::cmp::Reverse(*count));
        let mut dialog = SuggestDialog {
            shots,
            cameras,
            gap_days: 2,
            min_photos: 10,
            skip_in_trip: true,
            ranged: false,
            from: String::new(),
            to: String::new(),
            found: Vec::new(),
        };
        dialog.regroup();
        self.modal = Modal::SuggestTrips(dialog);
    }

    /// Groups the open Suggest Trips dialog's photos again after `gap_days`
    /// without photos, into groups of at least `min_photos`, as if typed in.
    pub(super) fn regroup_suggested_trips(&mut self, gap_days: u32, min_photos: usize) {
        if let Modal::SuggestTrips(dialog) = &mut self.modal {
            dialog.gap_days = gap_days;
            dialog.min_photos = min_photos;
            dialog.regroup();
        }
    }

    pub(super) fn suggest_trips_modal(&mut self, ctx: &egui::Context) {
        let Modal::SuggestTrips(dialog) = &mut self.modal else {
            return;
        };
        let mut close = false;
        let mut create: Option<TripCandidate> = None;
        let response = egui::Modal::new(egui::Id::unique("suggest-trips")).frame(about::dialog_frame()).show(ctx, |ui| {
            ui.set_width(WIDE_DIALOG);
            ui.set_max_width(theme::scaled(560.0));
            about::title_bar(ui, &self.logo, tr("Suggest trips"), &mut close);
            egui::Frame::new().inner_margin(theme::DIALOG_MARGIN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(tr("New trip after"));
                    changed |= ui.add(egui::DragValue::new(&mut dialog.gap_days).range(1..=30)).changed();
                    ui.label(tr("days without photos"));
                    ui.add_space(12.0);
                    ui.label(tr("At least"));
                    changed |= ui.add(egui::DragValue::new(&mut dialog.min_photos).range(1..=1000)).changed();
                    ui.label(tr("photos"));
                });
                changed |= theme::radio_value(ui, &mut dialog.ranged, false, tr("All dates")).changed();
                ui.horizontal(|ui| {
                    changed |= theme::radio_value(ui, &mut dialog.ranged, true, tr("Taken from")).changed();
                    let before = (dialog.from.clone(), dialog.to.clone());
                    date_field(ui, "suggest-from", &mut dialog.from, "2025-07-01");
                    ui.label(tr("to"));
                    let start = parse_day(&dialog.from).flatten();
                    date_field_from(ui, "suggest-to", &mut dialog.to, "2025-07-31", start);
                    if (dialog.from.clone(), dialog.to.clone()) != before {
                        // Typing a day chooses the range.
                        dialog.ranged = true;
                        changed = true;
                    }
                });
                changed |= theme::checkbox(ui, &mut dialog.skip_in_trip, tr("Leave out photos already in a trip")).changed();
                egui::CollapsingHeader::new(tr("Camera clocks")).id_salt("suggest-clocks").show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(tr("Move a camera whose clock was off. This changes only how photos are grouped here, never the photos.")).color(theme::muted())).wrap());
                    egui::ScrollArea::vertical().id_salt("suggest-clock-list").max_height(140.0).auto_shrink([false, true]).show(ui, |ui| {
                        for (name, count, hours) in &mut dialog.cameras {
                            ui.horizontal(|ui| {
                                changed |= ui.add(egui::DragValue::new(hours).range(-72..=72).suffix(" h")).changed();
                                ui.label(format!("{name}  ({count})"));
                            });
                        }
                    });
                });
                if changed {
                    dialog.regroup();
                }
                let untimed = dialog.shots.iter().filter(|shot| shot.taken_at == 0).count();
                let mut note = tr("Times are as each camera recorded them, so a camera whose clock was off can split or join trips.").to_string();
                if untimed > 0 {
                    note = format!("{note} {}", trf("{} photos have no date and are in no group.", &[&untimed]));
                }
                ui.add(egui::Label::new(RichText::new(note).color(theme::muted())).wrap());
                ui.separator();
                if dialog.found.is_empty() {
                    ui.label(RichText::new(tr("No groups. Try fewer days or photos.")).color(theme::muted()));
                }
                egui::ScrollArea::vertical().max_height(380.0).min_scrolled_height(260.0).auto_shrink([false, true]).show(ui, |ui| {
                    for candidate in &dialog.found {
                        ui.horizontal(|ui| {
                            let width = ui.available_width() - 110.0;
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                let (first, last) = (format_day(candidate.first), format_day(candidate.last));
                                let when = if first == last { first } else { format!("{first} – {last}") };
                                ui.label(RichText::new(format!("{when}  ·  {}", trf("{} photos", &[&candidate.photos.len()]))).strong());
                                let mut lines = vec![trf("Folders: {}", &[&few(&candidate.folders)])];
                                if !candidate.cameras.is_empty() {
                                    lines.push(trf("Cameras: {}", &[&few(&candidate.cameras)]));
                                }
                                lines.push(trf("{} with a location", &[&candidate.located]));
                                let moved: Vec<String> = candidate
                                    .cameras
                                    .iter()
                                    .filter_map(|camera| dialog.cameras.iter().find(|(name, _, hours)| name == camera && *hours != 0))
                                    .map(|(name, _, hours)| format!("{name} {hours:+} h"))
                                    .collect();
                                if !moved.is_empty() {
                                    lines.push(trf("Clocks moved: {}", &[&moved.join(", ")]));
                                }
                                if candidate.in_trip > 0 {
                                    lines.push(trf("{} already in a trip", &[&candidate.in_trip]));
                                }
                                ui.add(egui::Label::new(RichText::new(lines.join("  ·  ")).color(theme::muted())).wrap());
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button(tr("Create trip…")).clicked() {
                                    create = Some(candidate.clone());
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            });
        });
        if let Some(candidate) = create {
            self.create_suggested_trip(&candidate);
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    fn open_edit_trip(&mut self, trip_id: i64) {
        let Some(trip) = self.db.trip(trip_id) else {
            return;
        };
        self.modal = Modal::Trip(TripDialog {
            editing: Some(trip.id),
            first_day: trip
                .first_day
                .map(|day| day.to_string())
                .unwrap_or_default(),
            last_day: trip.last_day.map(|day| day.to_string()).unwrap_or_default(),
            title: trip.title,
            zone: trip.zone,
            trip_time: trip.trip_time,
            destination: trip.destination,
            description: trip.description,
            photos: Vec::new(),
            preview: AddPreview::default(),
            error: String::new(),
        });
    }

    /// Opens one of the Trip's dialogs for a picture of it
    /// ([`super::screenshot`]): `edittrip`, `deletetrip`, `tripday`,
    /// `tripplace` or `tripresource`. False if the Trip has nothing to show in it.
    pub(super) fn screenshot_trip_dialog(&mut self, view: &str, trip_id: i64) -> bool {
        match view {
            "edittrip" => self.open_edit_trip(trip_id),
            "deletetrip" => self.open_delete_trip(trip_id),
            "tripday" => {
                let Some(day) = self.db.trip_days(trip_id).into_iter().next() else {
                    return false;
                };
                self.modal = Modal::DayDetails(DayDialog {
                    day_id: day.id,
                    date: day.day.map(|day| day.to_string()).unwrap_or_default(),
                    title: day.title,
                    notes: day.notes,
                    error: String::new(),
                });
            }
            "tripplace" => {
                let Some(place) = self.db.trip_places(trip_id).into_iter().next() else {
                    return false;
                };
                self.modal = Modal::PlaceDetails(PlaceDialog {
                    place_id: place.id,
                    name: place.name,
                    local_name: place.local_name,
                    notes: place.notes,
                    position: (place.lat, place.lon),
                    looking_up: false,
                    error: String::new(),
                });
            }
            "tripresource" => {
                self.modal = Modal::Resource(ResourceDialog {
                    trip_id,
                    resource: TripResource::default(),
                    error: String::new(),
                });
            }
            _ => return false,
        }
        !matches!(self.modal, Modal::None)
    }

    fn open_delete_trip(&mut self, trip_id: i64) {
        let Some(trip) = self.db.trip(trip_id) else {
            return;
        };
        self.modal = Modal::DeleteTrip(DeleteDialog {
            trip_id,
            name: trip.title,
            impact: self.db.trip_impact(trip_id),
        });
    }

    pub(super) fn trip_modal(&mut self, ctx: &egui::Context) {
        let Modal::Trip(dialog) = &mut self.modal else {
            return;
        };
        let mut close = false;
        let mut submit = false;
        let title = if dialog.editing.is_some() {
            tr("Edit trip")
        } else {
            tr("New trip")
        };
        let response = egui::Modal::new(egui::Id::unique("trip-details")).frame(about::dialog_frame()).show(ctx, |ui| {
            ui.set_width(FORM_DIALOG);
            about::title_bar(ui, &self.logo, title, &mut close);
            egui::Frame::new().inner_margin(theme::DIALOG_MARGIN).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(tr("Trip name"));
                let name = ui.add(egui::TextEdit::singleline(&mut dialog.title).desired_width(f32::INFINITY));
                if dialog.editing.is_none() && dialog.title.is_empty() && !name.has_focus() && ui.memory(|memory| memory.focused().is_none()) {
                    name.request_focus();
                }
                ui.add_space(4.0);
                ui.label(tr("Time zone"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut dialog.zone).hint_text("+08:00").desired_width(theme::scaled(160.0)));
                    let here = crate::geotag::local_offset();
                    if ui.button(trf("Use this computer's ({})", &[&here])).clicked() {
                        dialog.zone = here;
                    }
                });
                ui.label(
                    RichText::new(tr("Days are counted in this time zone: a name such as Asia/Taipei, or an offset such as +08:00."))
                        .size(theme::px(12.0))
                        .color(theme::muted()),
                );
                theme::checkbox(ui, &mut dialog.trip_time, tr("Cameras that record no time zone were set to this one"))
                    .on_hover_text(tr("Many cameras keep local time without saying which. Turn this on if you set their clocks to the trip's time; otherwise their photos wait for review."));
                ui.add_space(4.0);
                ui.label(tr("Destination"));
                ui.add(egui::TextEdit::singleline(&mut dialog.destination).hint_text(tr("Optional")).desired_width(f32::INFINITY));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(tr("First day"));
                        date_field(ui, "trip-first-day", &mut dialog.first_day, "2026-03-01");
                    });
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(tr("Last day"));
                        // An empty last day opens the calendar at the first.
                        let start = parse_day(&dialog.first_day).flatten();
                        date_field_from(ui, "trip-last-day", &mut dialog.last_day, "2026-03-07", start);
                    });
                });
                ui.add_space(4.0);
                ui.label(tr("Description"));
                ui.add(egui::TextEdit::multiline(&mut dialog.description).hint_text(tr("Optional")).desired_rows(3).desired_width(f32::INFINITY));
                if !dialog.photos.is_empty() {
                    ui.add_space(4.0);
                    preview_lines(ui, &dialog.preview);
                }
                if !dialog.error.is_empty() {
                    ui.label(RichText::new(&dialog.error).color(theme::danger()));
                }
                theme::dialog_actions(ui, "trip-form-actions", |ui| {
                    let label = if dialog.editing.is_some() { tr("Save") } else { tr("Create") };
                    if ui.button(tr("Cancel")).clicked() {
                        close = true;
                    }
                    if ui.add(theme::primary_button(label)).clicked() {
                        submit = true;
                    }
                });
            });
        });
        if submit {
            self.save_trip_dialog();
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    fn save_trip_dialog(&mut self) {
        let Modal::Trip(dialog) = &mut self.modal else {
            return;
        };
        let (Some(first_day), Some(last_day)) =
            (parse_day(&dialog.first_day), parse_day(&dialog.last_day))
        else {
            dialog.error = tr("Type dates such as 2026-03-01").into();
            return;
        };
        let draft = TripDraft {
            title: dialog.title.clone(),
            description: dialog.description.clone(),
            destination: dialog.destination.clone(),
            first_day,
            last_day,
            zone: dialog.zone.clone(),
            trip_time: dialog.trip_time,
        };
        let saved = match dialog.editing {
            Some(id) => self.db.update_trip(id, &draft).map(|_| id),
            None => self.db.create_trip(&draft).and_then(|id| {
                if !dialog.photos.is_empty() {
                    self.db.add_to_trip(id, &dialog.photos)?;
                }
                Ok(id)
            }),
        };
        match saved {
            Ok(id) => {
                let added = dialog.preview.photos + dialog.preview.videos;
                if dialog.editing.is_none() && added > 0 {
                    self.activity = trf("Added {} to trip", &[&added]);
                }
                self.modal = Modal::None;
                if self.nav != Nav::Trip(id) {
                    self.set_nav(Nav::Trip(id));
                }
                self.reload();
            }
            Err(err) => dialog.error = err,
        }
    }

    pub(super) fn add_to_trip_modal(&mut self, ctx: &egui::Context) {
        let Modal::AddToTrip(dialog) = &self.modal else {
            return;
        };
        let mut close = false;
        let mut add = false;
        let response = egui::Modal::new(egui::Id::unique("add-to-trip"))
            .frame(about::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(SHORT_DIALOG);
                about::title_bar(
                    ui,
                    &self.logo,
                    &trf("Add to “{}”", &[&dialog.name]),
                    &mut close,
                );
                egui::Frame::new()
                    .inner_margin(theme::DIALOG_MARGIN)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        preview_lines(ui, &dialog.preview);
                        theme::dialog_actions(ui, "add-to-trip-actions", |ui| {
                            if ui.button(tr("Cancel")).clicked() {
                                close = true;
                            }
                            if ui.add(theme::primary_button(tr("Add"))).clicked() {
                                add = true;
                            }
                        });
                    });
            });
        if add {
            let Modal::AddToTrip(dialog) = std::mem::replace(&mut self.modal, Modal::None) else {
                return;
            };
            match self.db.add_to_trip(dialog.trip_id, &dialog.photos) {
                Ok(_) => {
                    self.activity = trf(
                        "Added {} to trip",
                        &[&(dialog.preview.photos + dialog.preview.videos)],
                    )
                }
                Err(err) => self.activity = err,
            }
            self.reload();
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    pub(super) fn delete_trip_modal(&mut self, ctx: &egui::Context) {
        let Modal::DeleteTrip(dialog) = &self.modal else {
            return;
        };
        let mut close = false;
        let mut delete = false;
        let response = egui::Modal::new(egui::Id::unique("delete-trip")).frame(about::dialog_frame()).show(ctx, |ui| {
            ui.set_width(SHORT_DIALOG);
            about::title_bar(ui, &self.logo, &trf("Delete “{}”?", &[&dialog.name]), &mut close);
            egui::Frame::new().inner_margin(theme::DIALOG_MARGIN).show(ui, |ui| {
                let impact = &dialog.impact;
                ui.label(trf(
                    "Its {} days, {} stories, and {} linked tracks are deleted with it. Its {} photos stay in your library, and no file is changed.",
                    &[&impact.days, &impact.stories, &impact.tracks, &impact.members],
                ));
                ui.label(RichText::new(tr("To keep everything but hide the trip, archive it instead.")).color(theme::muted()));
                theme::dialog_actions(ui, "delete-trip-actions", |ui| {
                    if ui.button(tr("Cancel")).clicked() {
                        close = true;
                    }
                    if ui.add(theme::danger_button(tr("Delete trip"))).clicked() {
                        delete = true;
                    }
                });
            });
        });
        if delete {
            let Modal::DeleteTrip(dialog) = std::mem::replace(&mut self.modal, Modal::None) else {
                return;
            };
            match self.db.delete_trip(dialog.trip_id) {
                Ok(()) => {
                    if self.nav == Nav::Trip(dialog.trip_id) {
                        self.set_nav(Nav::Library);
                    }
                }
                Err(err) => self.activity = err,
            }
            self.reload();
            return;
        }
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    /// The name of the Trip on view, for the title.
    pub(super) fn trip_title(&self, trip_id: i64) -> String {
        self.trips
            .iter()
            .find(|trip| trip.id == trip_id)
            .map(|trip: &Trip| trip.title.clone())
            .unwrap_or_else(|| tr("Trip").into())
    }
}

/// Up to this many Days show as chips; more as a selector.
const DAY_CHIPS: usize = 5;
/// The width of the names before the trip's rows, so their chips line up.
const ROW_LABEL: f32 = 64.0;
/// A Story's card on the trip page.
const STORY_CARD: Vec2 = Vec2::new(168.0, 108.0);
/// Widths of the Trip dialogs: short forms and questions, the trip's own
/// details, and the dialogs that list photos or suggestions.
const SHORT_DIALOG: f32 = 420.0;
const FORM_DIALOG: f32 = 460.0;
const WIDE_DIALOG: f32 = 560.0;
/// Trip and Story cards alike: the gap between cards, how far a card's
/// cover is set in from its edges, and the margin of the text under it.
const CARD_GAP: f32 = 12.0;
const COVER_INSET: f32 = 6.0;
const CARD_TEXT_MARGIN: f32 = 12.0;

/// One of the trip's rows: its name in a column of its own, and its chips
/// after it, wrapping under the first chip rather than under the name.
fn labelled_row<R>(ui: &mut egui::Ui, text: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.horizontal_top(|ui| {
        row_label(ui, text);
        ui.horizontal_wrapped(add).inner
    })
    .inner
}

/// The name of one of the trip's rows, in a column of its own.
fn row_label(ui: &mut egui::Ui, text: &str) {
    ui.allocate_ui_with_layout(
        Vec2::new(ROW_LABEL, ui.spacing().interact_size.y),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(ROW_LABEL);
            ui.label(
                RichText::new(text)
                    .size(theme::px(13.0))
                    .color(theme::muted()),
            );
        },
    );
}

/// What adding photos to a Trip will do.
/// A Place's name, else its local name, else its number in the Trip.
pub(super) fn place_name(place: &TripPlace, index: usize) -> String {
    if !place.name.is_empty() {
        return place.name.clone();
    }
    if !place.local_name.is_empty() {
        return place.local_name.clone();
    }
    trf("Place {}", &[&(index + 1)])
}

/// What a resource is, where, its notes, and whether it may be published.
fn resource_details(resource: &TripResource, missing: bool) -> String {
    let mut lines = vec![tr(resource.kind.label()).to_string()];
    if !resource.reference.is_empty() {
        lines.push(resource.reference.clone());
    }
    if missing {
        lines.push(tr("Its file is no longer there. Click to locate it.").into());
    }
    if !resource.notes.is_empty() && resource.kind != ResourceKind::Note {
        lines.push(resource.notes.clone());
    }
    lines.push(
        if resource.publish {
            tr("May be published")
        } else {
            tr("Private")
        }
        .into(),
    );
    lines.join("\n")
}

/// The local name, position, and notes, for a Place's tooltip.
fn place_details(place: &TripPlace) -> String {
    let mut lines = Vec::new();
    if !place.local_name.is_empty() && !place.name.is_empty() {
        lines.push(place.local_name.clone());
    }
    lines.push(format!("{:.5}, {:.5}", place.lat, place.lon));
    if !place.notes.is_empty() {
        lines.push(place.notes.clone());
    }
    lines.join("\n")
}

/// The first two names, and how many more.
fn few(names: &[String]) -> String {
    let shown = names.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
    match names.len() {
        0..=2 => shown,
        more => format!("{shown} {}", trf("and {} more", &[&(more - 2)])),
    }
}

fn preview_lines(ui: &mut egui::Ui, preview: &AddPreview) {
    ui.label(trf(
        "{} photos and {} videos to add",
        &[&preview.photos, &preview.videos],
    ));
    if let Some((first, last)) = preview.taken {
        let (first, last) = (format_day(first), format_day(last));
        let when = if first == last {
            first
        } else {
            format!("{first} – {last}")
        };
        ui.label(RichText::new(trf("Taken {}", &[&when])).color(theme::muted()));
    }
    if preview.already > 0 {
        ui.label(
            RichText::new(trf("Already in this trip: {}", &[&preview.already]))
                .color(theme::muted()),
        );
    }
    let mut notes = Vec::new();
    if preview.photos + preview.videos > 0 {
        notes.push(trf("{} with a location", &[&preview.located]));
    }
    if preview.in_other_trip > 0 {
        notes.push(trf("{} also in another trip", &[&preview.in_other_trip]));
    }
    if preview.no_time > 0 {
        notes.push(trf(
            "{} with no date, to place by hand",
            &[&preview.no_time],
        ));
    }
    if preview.duplicates > 0 {
        notes.push(trf(
            "{} may be copies of another (same size and date)",
            &[&preview.duplicates],
        ));
    }
    if !notes.is_empty() {
        ui.add(egui::Label::new(RichText::new(notes.join("  ·  ")).color(theme::muted())).wrap());
    }
}

/// A typed day: `Some(None)` when empty, `None` when it can't be read.
fn parse_day(text: &str) -> Option<Option<NaiveDate>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    NaiveDate::parse_from_str(&text.replace(['/', '.'], "-"), "%Y-%m-%d")
        .ok()
        .map(Some)
}

/// A Day's title, else its date, else its number in the Trip.
pub(super) fn day_name(day: &TripDay) -> String {
    if !day.title.is_empty() {
        return day.title.clone();
    }
    match day.day {
        Some(date) => day_label(date),
        None => trf("Day {}", &[&(day.position + 1)]),
    }
}

/// The Trip's dates: its first and last day, or else those of its dated Days.
pub(super) fn trip_span(trip: Option<&Trip>, days: &[TripDay]) -> Option<(NaiveDate, NaiveDate)> {
    let dated = || days.iter().filter_map(|day| day.day);
    let first = trip
        .and_then(|trip| trip.first_day)
        .or_else(|| dated().min());
    let last = trip
        .and_then(|trip| trip.last_day)
        .or_else(|| dated().max());
    match (first, last) {
        (Some(first), Some(last)) => Some((first.min(last), first.max(last))),
        (Some(day), None) | (None, Some(day)) => Some((day, day)),
        (None, None) => None,
    }
}

/// The dates typed as the first and last of a range, earlier first: one
/// date when only one is typed, `Some(None)` when neither is, and `None`
/// when either can't be read.
fn typed_range(first: &str, last: &str) -> Option<Option<(NaiveDate, NaiveDate)>> {
    Some(match (parse_day(first)?, parse_day(last)?) {
        (None, None) => None,
        (Some(day), None) | (None, Some(day)) => Some((day, day)),
        (Some(first), Some(last)) => Some((first.min(last), first.max(last))),
    })
}

/// Chooses the dates a Story is about with a field and calendar for each
/// end, both empty for the whole Trip; the calendars open at `start` while
/// nothing is typed. What is typed counts once the field is left, so a date
/// half typed is never taken for another; a date picked counts at once.
/// Choosing a first date after the last moves the last with it, and the
/// other way round. Returns `None` while what is typed can't be read, else
/// whether the dates changed.
pub(super) fn date_range(
    ui: &mut egui::Ui,
    salt: &str,
    dates: &mut Option<(NaiveDate, NaiveDate)>,
    start: Option<NaiveDate>,
) -> Option<bool> {
    type Typed = (Option<(NaiveDate, NaiveDate)>, String, String);
    let id = ui.make_persistent_id(("date-range", salt));
    let text = |day: Option<NaiveDate>| day.map(|day| day.to_string()).unwrap_or_default();
    // What is typed is kept while it is typed or can't be read, until the
    // dates change elsewhere, as by Undo.
    let (_, mut first, mut last) = ui
        .data(|data| data.get_temp::<Typed>(id))
        .filter(|(seen, ..)| seen == dates)
        .unwrap_or_else(|| {
            (
                *dates,
                text(dates.map(|dates| dates.0)),
                text(dates.map(|dates| dates.1)),
            )
        });
    // The hints name the fields, for screen readers too.
    let typing = ui
        .horizontal(|ui| {
            let typing = date_field_from(
                ui,
                &format!("{salt}-first"),
                &mut first,
                tr("First day"),
                start,
            );
            ui.label(tr("to"));
            typing
                | date_field_from(
                    ui,
                    &format!("{salt}-last"),
                    &mut last,
                    tr("Last day"),
                    parse_day(&first).flatten().or(start),
                )
        })
        .inner;
    let typed = typed_range(&first, &last);
    let mut changed = false;
    if !typing {
        if let (Some(Some(from)), Some(Some(to))) = (parse_day(&first), parse_day(&last)) {
            if from > to && Some(from) != dates.map(|dates| dates.0) {
                last = first.clone();
            } else if from > to {
                first = last.clone();
            }
        }
        match typed_range(&first, &last) {
            Some(typed) => {
                changed = typed != *dates;
                *dates = typed;
                // Written the one way, as 2026/3/1 becomes 2026-03-01.
                first = text(parse_day(&first).flatten());
                last = text(parse_day(&last).flatten());
            }
            None => {
                ui.label(
                    RichText::new(tr("Type dates such as 2026-03-01"))
                        .size(theme::px(12.0))
                        .color(theme::danger()),
                );
            }
        }
    }
    ui.data_mut(|data| data.insert_temp::<Typed>(id, (*dates, first, last)));
    typed.map(|_| changed)
}

/// How many members are to review for `reason`.
fn review_text(reason: Review, count: usize) -> String {
    let text = match reason {
        Review::NoOffset => "{} without a time zone",
        Review::NoTime => "{} without a capture time",
        Review::Ambiguous => "{} at a time that is unclear around a clock change",
        Review::Unread => "{} not read yet",
    };
    trf(text, &[&count])
}

#[derive(Clone, Copy)]
enum Arrange {
    Start,
    Earlier,
    Later,
    End,
}

/// `order` with its `selected` items moved by `step`, keeping the order
/// among the selected and among the others.
fn arrange(order: &[i64], selected: &[bool], step: Arrange) -> Vec<i64> {
    let pick = |want: bool| {
        order
            .iter()
            .zip(selected)
            .filter(move |(_, &chosen)| chosen == want)
            .map(|(&id, _)| id)
    };
    let mut items: Vec<(i64, bool)> = order
        .iter()
        .copied()
        .zip(selected.iter().copied())
        .collect();
    match step {
        Arrange::Start => return pick(true).chain(pick(false)).collect(),
        Arrange::End => return pick(false).chain(pick(true)).collect(),
        Arrange::Earlier => {
            for i in 1..items.len() {
                if items[i].1 && !items[i - 1].1 {
                    items.swap(i, i - 1);
                }
            }
        }
        Arrange::Later => {
            for i in (1..items.len()).rev() {
                if items[i - 1].1 && !items[i].1 {
                    items.swap(i, i - 1);
                }
            }
        }
    }
    items.into_iter().map(|(id, _)| id).collect()
}

/// The Trip's dates as shown, if it has any.
pub(super) fn trip_dates(trip: &Trip) -> Option<String> {
    date_span(trip.first_day, trip.last_day)
}

/// The dates of a Story about `dates` as shown, or of the whole `trip`.
pub(super) fn story_dates(
    trip: Option<&Trip>,
    dates: Option<(NaiveDate, NaiveDate)>,
) -> Option<String> {
    match dates {
        Some((first, last)) => date_span(Some(first), Some(last)),
        None => trip.and_then(trip_dates),
    }
}

fn date_span(first: Option<NaiveDate>, last: Option<NaiveDate>) -> Option<String> {
    match (first, last) {
        (Some(first), Some(last)) if first != last => {
            Some(format!("{} – {}", day_label(first), day_label(last)))
        }
        (Some(day), _) | (None, Some(day)) => Some(day_label(day)),
        (None, None) => None,
    }
}

/// A date typed as text, with a calendar button beside it to pick one.
fn date_field(ui: &mut egui::Ui, id: &str, text: &mut String, hint: &str) {
    date_field_from(ui, id, text, hint, None);
}

/// [`date_field`], opening at `start` while no date is typed. Returns
/// whether the text is being typed in.
fn date_field_from(
    ui: &mut egui::Ui,
    id: &str,
    text: &mut String,
    hint: &str,
    start: Option<NaiveDate>,
) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        // Wide enough for a date, or for the hint naming the field where
        // that is longer, as "Ultimo giorno".
        let font = egui::TextStyle::Body.resolve(ui.style());
        let hint_width =
            ui.fonts_mut(|fonts| {
                fonts.layout_no_wrap(hint.to_owned(), font, egui::Color32::PLACEHOLDER)
            })
            .size()
            .x + 2.0 * ui.spacing().button_padding.x
                + 2.0;
        let typing = ui
            .add(
                egui::TextEdit::singleline(text)
                    .hint_text(hint)
                    .desired_width(theme::scaled(96.0).max(hint_width)),
            )
            .has_focus();
        let button = theme::named(ui.add(egui::Button::new("    ")), tr("Choose a date"));
        paint_calendar_icon(ui, button.rect);
        // Made outside the popup, whose own ids are not the field's.
        let view_id = ui.make_persistent_id(("calendar-view", id));
        let popup = egui::Popup::menu(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let typed = parse_day(text).flatten();
                let today = Local::now().date_naive();
                let view = ui
                    .data(|data| data.get_temp::<CalendarView>(view_id))
                    .unwrap_or(CalendarView {
                        shown: typed.or(start).unwrap_or(today),
                        zoom: Zoom::Days,
                    });
                if let Some(picked) = calendar(ui, view_id, view, typed, today) {
                    *text = picked.map(|day| day.to_string()).unwrap_or_default();
                    ui.data_mut(|data| data.remove::<CalendarView>(view_id));
                    ui.close();
                }
            });
        if popup.is_none() {
            // Opening again starts from the date in the field, at its month.
            ui.data_mut(|data| data.remove::<CalendarView>(view_id));
        }
        typing
    })
    .inner
}

/// How far out the calendar is: a month of days, a year of months, or a
/// decade of years. Its title steps out; picking a year or month steps in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zoom {
    Days,
    Months,
    Years,
}

/// What the calendar shows: any day of the month, year, or decade on view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CalendarView {
    shown: NaiveDate,
    zoom: Zoom,
}

impl CalendarView {
    /// The first year of the decade on view.
    fn decade(self) -> i32 {
        use chrono::Datelike;
        self.shown.year() - self.shown.year().rem_euclid(10)
    }

    /// The page before (`-1`) or after (`1`) this one, at the same zoom.
    fn turned(self, by: i32) -> CalendarView {
        use chrono::Months;
        let months = match self.zoom {
            Zoom::Days => 1,
            Zoom::Months => 12,
            Zoom::Years => 120,
        };
        let shown = if by < 0 {
            self.shown.checked_sub_months(Months::new(months))
        } else {
            self.shown.checked_add_months(Months::new(months))
        };
        CalendarView {
            shown: shown.unwrap_or(self.shown),
            ..self
        }
    }

    /// The month or year picked at this zoom, one step in.
    fn zoomed_in(self, year: i32, month: u32) -> Option<CalendarView> {
        let zoom = if self.zoom == Zoom::Years {
            Zoom::Months
        } else {
            Zoom::Days
        };
        Some(CalendarView {
            shown: NaiveDate::from_ymd_opt(year, month, 1)?,
            zoom,
        })
    }
}

/// A calendar to click a day in, from Monday, that zooms out: the title of a
/// month shows the year's months, and that of a year its decade; picking one
/// zooms back in. Returns `Some(day)` for a picked day,
/// `Some(None)` for Clear.
fn calendar(
    ui: &mut egui::Ui,
    view_id: egui::Id,
    view: CalendarView,
    selected: Option<NaiveDate>,
    today: NaiveDate,
) -> Option<Option<NaiveDate>> {
    use chrono::{Datelike, Duration};
    let (shown, year) = (view.shown, view.shown.year());
    let mut picked = None;
    let mut next = view;
    // Seven day cells and the gaps between them; nothing in the popup may be
    // wider, or the menu stretches past the grid.
    const CELL: f32 = 28.0;
    const GAP: f32 = 2.0;
    let width = 7.0 * CELL + 6.0 * GAP;
    ui.set_width(width);
    let (title, back, forward, out) = match view.zoom {
        Zoom::Days => (
            crate::types::format_month(year, shown.month()),
            tr("Previous month"),
            tr("Next month"),
            Some((Zoom::Months, tr("Choose a month"))),
        ),
        Zoom::Months => (
            year.to_string(),
            tr("Previous year"),
            tr("Next year"),
            Some((Zoom::Years, tr("Choose a year"))),
        ),
        Zoom::Years => (
            format!("{} – {}", view.decade(), view.decade() + 9),
            tr("Earlier years"),
            tr("Later years"),
            None,
        ),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let arrow = Vec2::new(CELL, 22.0);
        if theme::named(ui.add_sized(arrow, egui::Button::new("‹")), back).clicked() {
            next = view.turned(-1);
        }
        let size = Vec2::new(width - 2.0 * CELL, 22.0);
        match out {
            Some((zoom, hint)) => {
                let label = RichText::new(format!("{title}  ▾"))
                    .strong()
                    .color(theme::accent());
                if ui
                    .add_sized(size, egui::Button::new(label).frame(false))
                    .on_hover_text(hint)
                    .clicked()
                {
                    next = CalendarView { zoom, ..view };
                }
            }
            None => {
                ui.add_sized(size, egui::Label::new(RichText::new(title).strong()));
            }
        }
        if theme::named(ui.add_sized(arrow, egui::Button::new("›")), forward).clicked() {
            next = view.turned(1);
        }
    });
    // How tall the month of days last was, so zooming out keeps the page's size.
    let days_height = view_id.with("days-height");
    match view.zoom {
        Zoom::Days => {
            let first = shown.with_day(1).unwrap_or(shown);
            // Without these a column is as wide as a button, wider than a day.
            let grid = egui::Grid::new(("calendar", view_id))
                .spacing([GAP, GAP])
                .min_col_width(CELL)
                .max_col_width(CELL)
                .show(ui, |ui| {
                    for weekday in 0..7 {
                        let name = RichText::new(crate::types::short_weekday(weekday))
                            .size(theme::px(11.0))
                            .color(theme::muted());
                        ui.add_sized([CELL, 16.0], egui::Label::new(name));
                    }
                    ui.end_row();
                    let lead = first.weekday().num_days_from_monday() as i64;
                    let mut day = first - Duration::days(lead);
                    for _ in 0..6 {
                        for _ in 0..7 {
                            let in_month = day.month() == first.month();
                            let mut label =
                                RichText::new(day.day().to_string()).size(theme::px(12.5));
                            if !in_month {
                                label = label.color(theme::muted().gamma_multiply(0.6));
                            }
                            if day == today {
                                label = label.strong().underline();
                            }
                            let cell = ui.add_sized(
                                [CELL, 24.0],
                                egui::Button::selectable(selected == Some(day), label),
                            );
                            if cell.clicked() {
                                picked = Some(Some(day));
                            }
                            day += Duration::days(1);
                        }
                        ui.end_row();
                        if day.month() != first.month() {
                            break;
                        }
                    }
                });
            let height = grid.response.rect.height();
            ui.data_mut(|d| d.insert_temp(days_height, height));
        }
        // Twelve months or years in four rows of three, as tall as the month of days.
        Zoom::Months | Zoom::Years => {
            let height = ui.data(|d| d.get_temp::<f32>(days_height)).unwrap_or(0.0);
            let cell = Vec2::new(
                (width - 2.0 * GAP) / 3.0,
                ((height - 3.0 * GAP) / 4.0).max(40.0),
            );
            // The one picked, or else the one zoomed out of, so it is plain where you were.
            let marked = selected.unwrap_or(shown);
            egui::Grid::new(("calendar-zoom", view_id, view.zoom == Zoom::Years))
                .spacing([GAP, GAP])
                .min_col_width(cell.x)
                .max_col_width(cell.x)
                .show(ui, |ui| {
                    for n in 0..12 {
                        let (text, chosen, now, inside, zoomed) = if view.zoom == Zoom::Months {
                            let month = n + 1;
                            let at = |day: NaiveDate| day.year() == year && day.month() == month;
                            (
                                crate::types::short_month(month),
                                at(marked),
                                at(today),
                                true,
                                view.zoomed_in(year, month),
                            )
                        } else {
                            let year = view.decade() - 1 + n as i32;
                            let inside = (0..10).contains(&(n as i32 - 1));
                            (
                                year.to_string(),
                                marked.year() == year,
                                today.year() == year,
                                inside,
                                view.zoomed_in(year, shown.month()),
                            )
                        };
                        let mut label = RichText::new(text).size(theme::px(13.0));
                        if !inside {
                            label = label.color(theme::muted().gamma_multiply(0.6));
                        }
                        if now {
                            label = label.strong().underline();
                        }
                        let button = ui.add_enabled(
                            zoomed.is_some(),
                            egui::Button::selectable(chosen, label).min_size(cell),
                        );
                        if button.clicked() {
                            next = zoomed.unwrap_or(view);
                        }
                        if n % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
        }
    }
    ui.horizontal(|ui| {
        ui.set_width(width);
        if ui.link(tr("Today")).clicked() {
            picked = Some(Some(today));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.link(tr("Clear")).clicked() {
                picked = Some(None);
            }
        });
    });
    if next != view {
        ui.data_mut(|data| data.insert_temp(view_id, next));
    }
    picked
}

/// A small calendar page drawn in `rect`: a frame, a top band, and dots for days.
fn paint_calendar_icon(ui: &egui::Ui, rect: egui::Rect) {
    let painter = ui.painter();
    let color = theme::text();
    let page = egui::Rect::from_center_size(rect.center(), egui::vec2(12.0, 11.0));
    painter.rect_stroke(
        page,
        1.5,
        egui::Stroke::new(1.2, color),
        egui::StrokeKind::Inside,
    );
    painter.rect_filled(
        egui::Rect::from_min_max(page.min, egui::pos2(page.max.x, page.min.y + 3.0)),
        1.0,
        color,
    );
    for row in 0..2 {
        for col in 0..3 {
            let at = egui::pos2(
                page.min.x + 3.0 + col as f32 * 3.0,
                page.min.y + 5.5 + row as f32 * 2.8,
            );
            painter.circle_filled(at, 0.7, color);
        }
    }
}

fn day_label(day: NaiveDate) -> String {
    // Noon is on the same day in every time zone the computer may be in.
    let noon = day
        .and_hms_opt(12, 0, 0)
        .and_then(|time| Local.from_local_datetime(&time).earliest());
    noon.map_or_else(|| day.to_string(), |time| format_day(time.timestamp()))
}

/// Reads the capture times the Trip's photos lack, repainting as the count
/// goes up; a cancel stops it with what was read kept.
fn read_captures(
    db: &crate::db::Database,
    trip_id: i64,
    progress: &crate::story_html::Progress,
    ctx: &egui::Context,
) -> Result<(), String> {
    if db.read_captures(trip_id, progress, || ctx.request_repaint()) {
        Ok(())
    } else {
        Err(tr("Cancelled. The times read so far are kept.").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_turns_a_page_at_each_zoom_and_steps_in_from_years_to_days() {
        let date = |text| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
        let view = |shown, zoom| CalendarView {
            shown: date(shown),
            zoom,
        };
        assert_eq!(
            view("2026-03-31", Zoom::Days).turned(-1),
            view("2026-02-28", Zoom::Days),
            "a short month takes its last day"
        );
        assert_eq!(
            view("2026-03-15", Zoom::Months).turned(1),
            view("2027-03-15", Zoom::Months)
        );
        assert_eq!(
            view("2026-03-15", Zoom::Years).turned(-1),
            view("2016-03-15", Zoom::Years)
        );
        assert_eq!(view("2026-03-15", Zoom::Years).decade(), 2020);
        assert_eq!(
            view("2026-03-15", Zoom::Years).zoomed_in(2019, 3),
            Some(view("2019-03-01", Zoom::Months)),
            "a year shows its months"
        );
        assert_eq!(
            view("2019-03-01", Zoom::Months).zoomed_in(2019, 7),
            Some(view("2019-07-01", Zoom::Days)),
            "a month shows its days"
        );
    }

    #[test]
    fn a_storys_dates_are_typed_in_either_order_or_are_the_trips() {
        let date = |text| NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();
        let (may1, may3) = (date("2026-05-01"), date("2026-05-03"));
        assert_eq!(
            typed_range("2026-05-03", "2026/5/1"),
            Some(Some((may1, may3))),
            "earlier first"
        );
        assert_eq!(
            typed_range("", "2026-05-03"),
            Some(Some((may3, may3))),
            "one date is a day"
        );
        assert_eq!(typed_range("", " "), Some(None), "none is the whole trip");
        assert_eq!(typed_range("2026-05-01", "May 3"), None);

        let day = |id, at: Option<&'static str>| TripDay {
            id,
            trip_id: 1,
            position: id - 1,
            day: at.map(date),
            title: String::new(),
            notes: String::new(),
            members: 0,
        };
        let days = [
            day(1, Some("2026-05-03")),
            day(2, None),
            day(3, Some("2026-05-01")),
        ];
        assert_eq!(
            trip_span(None, &days),
            Some((may1, may3)),
            "without the trip's own dates, its Days'"
        );
        assert_eq!(trip_span(None, &days[1..2]), None);

        let label = |text| day_label(date(text));
        assert_eq!(
            story_dates(None, Some((may1, may3))),
            Some(format!("{} – {}", label("2026-05-01"), label("2026-05-03")))
        );
        assert_eq!(
            story_dates(None, Some((may3, may3))),
            Some(label("2026-05-03"))
        );
        assert_eq!(
            story_dates(None, None),
            None,
            "a Story about the whole Trip has the Trip's dates"
        );
    }

    #[test]
    fn typed_days_are_read_with_dashes_slashes_or_dots() {
        let day = NaiveDate::from_ymd_opt(2026, 3, 1);
        assert_eq!(parse_day("2026-03-01"), Some(day));
        assert_eq!(parse_day(" 2026/3/1 "), Some(day));
        assert_eq!(parse_day("2026.03.01"), Some(day));
        assert_eq!(parse_day(""), Some(None), "a day is optional");
        assert_eq!(parse_day("March 1"), None);
        assert_eq!(parse_day("2026-02-30"), None);
    }

    #[test]
    fn selected_photos_move_together_and_keep_their_order() {
        let order = [1, 2, 3, 4, 5];
        let selected = [false, true, false, true, false];
        assert_eq!(arrange(&order, &selected, Arrange::Start), [2, 4, 1, 3, 5]);
        assert_eq!(arrange(&order, &selected, Arrange::End), [1, 3, 5, 2, 4]);
        assert_eq!(
            arrange(&order, &selected, Arrange::Earlier),
            [2, 1, 4, 3, 5]
        );
        assert_eq!(arrange(&order, &selected, Arrange::Later), [1, 3, 2, 5, 4]);
        let first = [true, false, false, false, false];
        assert_eq!(
            arrange(&order, &first, Arrange::Earlier),
            order,
            "the first stays first"
        );
    }
}
