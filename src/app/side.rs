//! Right-hand panel of the library, opened from the side panel button in
//! the photo tray: properties and EXIF of the selected photo, or a map of
//! where it was taken.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

use crate::geo;
use crate::i18n::{tr, trf};
use crate::types::{
    displayed_size, folder_label, format_bytes, format_date_time_lines, Nav, Photo,
};

use super::places::{MapView, MAX_ZOOM, MIN_ZOOM};
use super::theme::{self, WHITE};
use super::PicassoApp;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum SidePanel {
    None,
    Info,
    Map,
}

impl SidePanel {
    pub(super) fn from_setting(value: Option<&str>) -> Self {
        match value {
            Some("info") => Self::Info,
            Some("map") => Self::Map,
            _ => Self::None,
        }
    }

    fn setting(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Info => "info",
            Self::Map => "map",
        }
    }
}

impl PicassoApp {
    /// Opens `panel`, or closes it when it is already showing.
    pub(super) fn toggle_side(&mut self, panel: SidePanel) {
        self.side = if self.side == panel {
            SidePanel::None
        } else {
            panel
        };
        if self.side != SidePanel::None {
            self.side_last = self.side;
        }
        self.db.set_setting("side_panel", self.side.setting());
    }

    /// Opens the panel on the tab it last showed, or closes it.
    pub(super) fn toggle_side_panel(&mut self) {
        let panel = if self.side == SidePanel::None {
            self.side_last
        } else {
            self.side
        };
        self.toggle_side(panel);
    }

    /// The photo the panel describes: the focused one of the selection.
    pub(super) fn side_photo(&self) -> Option<Photo> {
        self.primary_index()
            .and_then(|index| self.photos.get(index).cloned())
            .or_else(|| {
                let id = self.anchor.filter(|id| self.selection.contains(id))?;
                self.db.photo(id)
            })
    }

    pub(super) fn side_ui(&mut self, ui: &mut egui::Ui) {
        if self.nav == Nav::Places {
            self.places_side_ui(ui);
            return;
        }
        ui.horizontal(|ui| {
            for (panel, label) in [(SidePanel::Info, "Info"), (SidePanel::Map, "Map")] {
                let on = self.side == panel;
                let text = egui::RichText::new(tr(label)).color(if on {
                    theme::accent()
                } else {
                    theme::text()
                });
                let button = egui::Button::new(text)
                    .fill(if on {
                        theme::select()
                    } else {
                        Color32::TRANSPARENT
                    })
                    .stroke(Stroke::NONE);
                if ui.add(button).clicked() && !on {
                    self.toggle_side(panel);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let close = egui::Button::new(
                    egui::RichText::new("×")
                        .size(theme::px(18.0))
                        .color(theme::muted()),
                )
                .frame(false);
                if ui.add(close).on_hover_text(tr("Close panel")).clicked() {
                    self.toggle_side(self.side);
                }
            });
        });
        ui.add_space(8.0);

        let Some(photo) = self.side_photo() else {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(tr("Select a photo to see its details."))
                        .color(theme::muted()),
                );
            });
            return;
        };
        if self.selection.len() > 1 {
            let text = trf("{} photos selected · showing one", &[&self.selection.len()]);
            ui.label(
                egui::RichText::new(text)
                    .size(theme::px(12.0))
                    .color(theme::muted()),
            );
            ui.add_space(4.0);
        }
        // The details scroll; the actions stay pinned at the bottom.
        // The bar always shown, so the details keep one width from photo to
        // photo, whether or not they scroll.
        egui::ScrollArea::vertical()
            .id_salt("side-panel")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .max_height((ui.available_height() - action_bar(ui)).max(80.0))
            .show(ui, |ui| match self.side {
                SidePanel::Map => self.side_map(ui, &photo),
                _ => self.side_info(ui, &photo),
            });
        self.photo_actions(ui, &photo);
    }

    fn side_preview(&mut self, ui: &mut egui::Ui, photo: &Photo) {
        self.ensure_thumb(photo.id, &photo.path);
        let width = ui.available_width();
        let (frame, _) =
            ui.allocate_exact_size(Vec2::new(width, (width * 0.7).min(240.0)), Sense::hover());
        ui.painter()
            .rect_filled(frame, theme::THUMB_RADIUS, theme::placeholder());
        if let Some((texture, _, _)) = self.thumb_texture(photo.id) {
            let (w, h) = self.shown_size(photo);
            let scale = (frame.width() / w).min(frame.height() / h);
            let rect = Rect::from_center_size(frame.center(), Vec2::new(w * scale, h * scale));
            let full = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            theme::paint_image_rounded(ui.painter(), &texture, rect, full, photo.rotation, 6.0);
        }
    }

    pub(super) fn side_info(&mut self, ui: &mut egui::Ui, photo: &Photo) {
        self.side_preview(ui, photo);
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(&photo.filename)
                    .size(theme::px(15.0))
                    .strong()
                    .color(theme::text()),
            )
            .wrap(),
        );
        if let Some(parent) = std::path::Path::new(&photo.path).parent() {
            let folder = parent.to_string_lossy();
            ui.add(
                egui::Label::new(
                    egui::RichText::new(folder.trim_start_matches(r"\\?\"))
                        .size(theme::px(11.5))
                        .color(theme::muted()),
                )
                .wrap(),
            );
        }
        if !photo.caption.is_empty() {
            ui.add_space(4.0);
            ui.add(egui::Label::new(egui::RichText::new(&photo.caption).italics()).wrap());
        }

        let (w, h) = displayed_size(photo);
        let mut rows = vec![
            ("Taken", format_date_time_lines(photo.taken_at)),
            ("Dimensions", format!("{} × {}", w as u32, h as u32)),
            ("File size", format_bytes(photo.bytes)),
        ];
        if photo.modified_at != photo.taken_at {
            rows.insert(1, ("Modified", format_date_time_lines(photo.modified_at)));
        }
        if photo.is_video() && photo.duration > 0.0 {
            rows.insert(
                1,
                ("Duration", crate::types::format_duration(photo.duration)),
            );
        }
        if photo.rotation != 0 {
            rows.push(("Rotated", trf("{}° clockwise", &[&photo.rotation])));
        }
        if let Some(folder) = self
            .folders
            .iter()
            .find(|folder| folder.id == photo.folder_id)
        {
            rows.push(("Library folder", folder_label(&folder.path)));
        }
        super::photo_meta::card(ui, tr("Properties"), |ui| {
            property_grid(ui, ("props", photo.id), &rows)
        });

        let exif = self.exif_for(photo);
        exif_card(ui, photo, exif.as_deref());
        let altitude = altitude_of(exif.as_deref());
        self.location_card(ui, photo, altitude.as_deref());
        ui.add_space(8.0);
    }

    /// EXIF rows of `photo`, read in the background on first request.
    fn exif_for(&mut self, photo: &Photo) -> Option<Vec<(&'static str, String)>> {
        if let Some(rows) = self.exif.get(&photo.id) {
            return Some(rows.clone());
        }
        if let Some((_, rows)) = self.display_info(photo.id) {
            return Some(rows);
        }
        if self.exif_waiting.insert(photo.id) {
            let _ = self.urgent_tx.send(crate::worker::ThumbJob::Exif {
                id: photo.id,
                path: photo.path.clone(),
            });
        }
        None
    }

    fn side_map(&mut self, ui: &mut egui::Ui, photo: &Photo) {
        let Some((lat, lon)) = photo.place() else {
            self.side_preview(ui, photo);
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(tr("No GPS location"))
                        .size(theme::px(15.0))
                        .strong()
                        .color(theme::text()),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(tr("This photo's EXIF has no GPS coordinates."))
                        .size(theme::px(12.0))
                        .color(theme::muted()),
                );
                ui.add_space(10.0);
                if ui.button(tr("Geotag it in Places")).clicked() {
                    self.show_on_map(photo.id);
                }
            });
            return;
        };
        if self.side_map_photo != Some(photo.id) {
            self.side_map_photo = Some(photo.id);
            self.side_pan = Vec2::ZERO;
        }
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(width, (width * 1.1).clamp(220.0, 420.0)),
            Sense::click_and_drag(),
        );
        if response.dragged() {
            self.side_pan += response.drag_delta();
        }
        if response.double_clicked() {
            self.side_pan = Vec2::ZERO;
        }
        let mut zoom_by = 0i32;
        if response.hovered() {
            let (scroll, pinch) =
                ui.input(|input| (input.smooth_scroll_delta.y, input.zoom_delta()));
            zoom_by = super::places::wheel_steps(&mut self.side_wheel, scroll)
                + super::places::pinch_steps(&mut self.side_pinch, pinch);
        }

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0, super::places::map_backdrop());
        let view = MapView {
            lat,
            lon,
            zoom: self.side_zoom,
            pan: self.side_pan,
        };
        self.paint_tiles(&painter, rect, view);
        if self.show_tracks {
            self.paint_tracks(&painter, rect, view, None);
        }

        let (px, py) = geo::latlon_to_world(lat, lon, self.side_zoom);
        let to_screen = |other_lat: f64, other_lon: f64| {
            let (x, y) = geo::latlon_to_world(other_lat, other_lon, self.side_zoom);
            rect.center() + Vec2::new((x - px) as f32, (y - py) as f32) + self.side_pan
        };
        let mut covered = super::places::PinCells::default();
        for other in &self.photos {
            if other.id == photo.id {
                continue;
            }
            if let Some((other_lat, other_lon)) = other.place() {
                let pos = to_screen(other_lat, other_lon);
                if rect.contains(pos) && covered.first(pos) {
                    painter.circle_filled(pos, 4.0, theme::button());
                    painter.circle_stroke(pos, 5.0, Stroke::new(1.5, WHITE));
                }
            }
        }
        paint_pin(&painter, rect.center() + self.side_pan);
        painter.rect_stroke(
            rect,
            theme::THUMB_RADIUS,
            Stroke::new(1.0, theme::hairline()),
            egui::StrokeKind::Inside,
        );
        self.paint_map_notes(&painter, rect, view);

        // Clear of the provider's credit, which may wrap onto two lines.
        let step = super::places::zoom_step(rect.height() - 52.0);
        if let Some(next) = super::places::zoom_control(
            ui,
            rect.right_top() + Vec2::new(-36.0, 8.0),
            self.side_zoom,
            step,
            "side-zoom",
        ) {
            zoom_by = i32::from(next) - i32::from(self.side_zoom);
        }
        if zoom_by != 0 {
            let next =
                (self.side_zoom as i32 + zoom_by).clamp(MIN_ZOOM as i32, MAX_ZOOM as i32) as u8;
            if next != self.side_zoom {
                self.side_pan *= 2f32.powi(i32::from(next) - i32::from(self.side_zoom));
                self.side_zoom = next;
            }
        }

        // The same location details as the photo's info, under its map.
        ui.add_space(8.0);
        let altitude = altitude_of(self.exif_for(photo).as_deref());
        let action = super::photo_meta::location(
            ui,
            photo.id,
            photo.place(),
            photo.pinned(),
            altitude.as_deref(),
            self.nav == Nav::Places,
        );
        self.location_action(photo, action);
    }

    /// The Location card: a small map of where `photo` was taken, which
    /// opens Places when clicked, then the location's details and actions.
    pub(super) fn location_card(
        &mut self,
        ui: &mut egui::Ui,
        photo: &Photo,
        altitude: Option<&str>,
    ) {
        let in_places = self.nav == Nav::Places;
        let mut action = None;
        super::photo_meta::card(ui, tr("Location"), |ui| {
            if let Some((lat, lon)) = photo.place() {
                if self.mini_map(ui, lat, lon, !in_places) {
                    action = Some(super::photo_meta::LocationAction::Places);
                }
                ui.add_space(8.0);
            }
            action = super::photo_meta::location(
                ui,
                photo.id,
                photo.place(),
                photo.pinned(),
                altitude,
                in_places,
            )
            .or(action);
        });
        self.location_action(photo, action);
    }

    fn location_action(
        &mut self,
        photo: &Photo,
        action: Option<super::photo_meta::LocationAction>,
    ) {
        match action {
            Some(super::photo_meta::LocationAction::Places) => self.show_on_map(photo.id),
            Some(super::photo_meta::LocationAction::OpenStreetMap) => {
                if let Some((lat, lon)) = photo.place() {
                    super::places::open_osm(lat, lon, self.side_zoom.max(12));
                }
            }
            None => {}
        }
    }

    /// A small map around `lat`, `lon` with a pin on it, from the same tiles
    /// as Places. True when clicked and `opens` says a click goes to Places.
    fn mini_map(&mut self, ui: &mut egui::Ui, lat: f64, lon: f64, opens: bool) -> bool {
        let width = ui.available_width();
        let sense = if opens {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, (width * 0.5).clamp(110.0, 160.0)), sense);
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 8, super::places::map_backdrop());
        self.paint_tiles(
            &painter,
            rect,
            MapView {
                lat,
                lon,
                zoom: MINI_MAP_ZOOM,
                pan: Vec2::ZERO,
            },
        );
        paint_pin(&painter, rect.center() + Vec2::new(0.0, 8.0));
        // The tiles are square at their corners; a frame the card's colour rounds them.
        painter.rect_stroke(
            rect.expand(3.0),
            11,
            Stroke::new(6.0, theme::bg()),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            rect,
            8,
            Stroke::new(1.0, theme::hairline()),
            egui::StrokeKind::Inside,
        );
        if opens {
            let response = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tr("Show in Places"));
            return response.clicked();
        }
        false
    }

    /// The bar pinned under a photo's details: what can be done with the
    /// file, with deleting apart at the end, in red.
    pub(super) fn photo_actions(&mut self, ui: &mut egui::Ui, photo: &Photo) {
        let (line, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(line, 0, theme::hairline());
        ui.add_space(6.0);
        let trash =
            || egui::Button::new(egui::RichText::new(tr("Move to trash")).color(theme::danger()));
        if actions_fit(ui) {
            ui.horizontal(|ui| {
                if ui.button(tr("Show in folder")).clicked() {
                    crate::shell::reveal(&photo.path);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(trash()).clicked() {
                        self.modal = super::Modal::trash(vec![photo.id]);
                    }
                });
            });
        } else {
            // Too long side by side, as in German: one above the other.
            if ui.button(tr("Show in folder")).clicked() {
                crate::shell::reveal(&photo.path);
            }
            if ui.add(trash()).clicked() {
                self.modal = super::Modal::trash(vec![photo.id]);
            }
        }
    }
}

/// Whether the two actions under a photo's details fit side by side.
fn actions_fit(ui: &egui::Ui) -> bool {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let width = |text: &str| {
        ui.fonts_mut(|fonts| {
            fonts.layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::PLACEHOLDER)
        })
        .size()
        .x + 2.0 * ui.spacing().button_padding.x
    };
    width(tr("Show in folder")) + ui.spacing().item_spacing.x * 3.0 + width(tr("Move to trash"))
        <= ui.available_width()
}

/// Height kept for the bar of actions under a photo's details: one row of
/// buttons, or two where they don't fit side by side.
pub(super) fn action_bar(ui: &egui::Ui) -> f32 {
    let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    if actions_fit(ui) {
        ACTION_BAR + theme::grow()
    } else {
        ACTION_BAR + theme::grow() + row
    }
}

/// Height of one row of actions under a photo's details.
const ACTION_BAR: f32 = 44.0;

/// How far the small map in the Location card is zoomed in: a town and its streets.
const MINI_MAP_ZOOM: u8 = 13;

/// The Altitude row of `exif`, which the Location card shows.
pub(super) fn altitude_of(exif: Option<&[(&'static str, String)]>) -> Option<String> {
    exif?
        .iter()
        .find(|(label, _)| *label == "Altitude")
        .map(|(_, value)| value.clone())
}

/// The Camera card, or the Video card for a video, from `exif` as read,
/// with the library's name for the camera when the file's own is missing.
pub(super) fn exif_card(ui: &mut egui::Ui, photo: &Photo, exif: Option<&[(&'static str, String)]>) {
    super::photo_meta::card(
        ui,
        tr(if photo.is_video() { "Video" } else { "Camera" }),
        |ui| match exif {
            None => {
                ui.horizontal(|ui| {
                    theme::spinner(ui, 12.0);
                    ui.label(
                        egui::RichText::new(tr("Reading EXIF…"))
                            .size(theme::px(12.0))
                            .color(theme::muted()),
                    );
                });
            }
            Some(exif) => {
                let mut rows = exif.to_vec();
                if !photo.camera.is_empty() && !rows.iter().any(|(label, _)| *label == "Camera") {
                    rows.insert(0, ("Camera", photo.camera.clone()));
                }
                if rows
                    .iter()
                    .all(|(label, _)| *label == "Taken" || *label == "Altitude")
                {
                    ui.label(
                        egui::RichText::new(tr("No EXIF data in this file"))
                            .size(theme::px(12.0))
                            .color(theme::muted()),
                    );
                } else {
                    super::photo_meta::exif(ui, ("exif", photo.id), &rows, photo.is_video());
                }
            }
        },
    );
}

/// Two-column grid of `rows`, whose labels are English keys for `tr`; a
/// right-click on a value copies it.
fn property_grid(ui: &mut egui::Ui, id: (&str, i64), rows: &[(&'static str, String)]) {
    super::photo_meta::grid(ui, (id.0, id.1, ""), rows);
}

fn paint_pin(painter: &egui::Painter, tip: Pos2) {
    let head = tip + Vec2::new(0.0, -18.0);
    painter.add(egui::Shape::convex_polygon(
        vec![head + Vec2::new(-6.5, 3.0), head + Vec2::new(6.5, 3.0), tip],
        theme::pin(),
        Stroke::NONE,
    ));
    painter.circle_filled(head, 8.0, theme::pin());
    painter.circle_stroke(head, 8.0, Stroke::new(1.5, WHITE));
    painter.circle_filled(head, 3.0, WHITE);
}

/// The side panel toggle in the photo tray: a window with its right-hand
/// pane filled in.
pub(super) fn panel_icon(ui: &mut egui::Ui, on: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(32.0, 28.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    let background = if on {
        theme::select()
    } else if response.hovered() {
        theme::hover()
    } else {
        theme::tray()
    };
    painter.rect_filled(rect, theme::RADIUS, background);
    let color = if on { theme::accent() } else { theme::text() };
    let window = Rect::from_center_size(rect.center(), Vec2::new(18.0, 14.0));
    let pane = Rect::from_min_max(egui::pos2(window.max.x - 6.5, window.min.y), window.max);
    painter.rect_filled(
        pane,
        egui::CornerRadius {
            ne: 2,
            se: 2,
            ..Default::default()
        },
        color,
    );
    painter.rect_stroke(
        window,
        2.0,
        Stroke::new(1.5, color),
        egui::StrokeKind::Inside,
    );
    response
}
