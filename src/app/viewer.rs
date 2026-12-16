//! Single-photo stage, filmstrip, and slideshow.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};

use crate::i18n::{tr, trf};
use crate::photo_info::Histogram;
use crate::types::{
    displayed_size, folder_label, format_bytes, format_duration, format_timestamp, Photo,
};
use crate::video::Player;

use super::theme::{self, WHITE};
use super::{PicassoApp, Zoom};

/// The video on screen in the viewer, with its latest decoded frame.
pub(super) struct VideoView {
    pub id: i64,
    pub player: Player,
    texture: Option<egui::TextureHandle>,
    /// Position under the pointer while the seek bar is dragged.
    scrub: Option<f64>,
}

impl PicassoApp {
    pub(super) fn viewer_ui(&mut self, ui: &mut egui::Ui) {
        if self.photos.is_empty() {
            self.close_viewer();
            return;
        }
        self.request_neighbors();
        let slideshow = self.slideshow.is_some();
        let photo = self.photos.get(self.viewer_index).cloned();
        let current = photo.clone().filter(|photo| photo.is_video() && !slideshow);
        self.sync_video(ui.ctx(), current.as_ref());
        let editable = photo
            .clone()
            .filter(|photo| !photo.is_video() && !slideshow);
        self.sync_edit(ui.ctx(), editable.as_ref());
        self.viewer_bar(ui, slideshow);
        let film_h = 96.0;
        let controls_h = if self.video.is_some() { 44.0 } else { 0.0 };
        let editing = self.editing && !slideshow;
        let side_w = if editing {
            300.0
        } else if self.show_info && !slideshow {
            280.0
        } else {
            0.0
        };
        let stage_h = (ui.available_height() - film_h - controls_h).max(120.0);
        ui.horizontal(|ui| {
            let gap = if side_w > 0.0 {
                ui.spacing().item_spacing.x
            } else {
                0.0
            };
            let stage_w = (ui.available_width() - side_w - gap).max(80.0);
            ui.vertical(|ui| {
                let (stage_rect, _) =
                    ui.allocate_exact_size(Vec2::new(stage_w, stage_h), Sense::hover());
                self.paint_stage(ui, stage_rect, slideshow);
                if self.video.is_some() {
                    ui.allocate_ui(Vec2::new(stage_w, controls_h), |ui| self.video_controls(ui));
                }
            });
            if editing {
                self.edit_panel(ui, stage_h + controls_h, photo.as_ref());
            } else if side_w > 0.0 {
                self.info_panel(ui, stage_h + controls_h);
            }
        });
        self.filmstrip(ui, film_h);
    }

    /// Keeps a player for the video on screen and uploads its newest frame.
    fn sync_video(&mut self, ctx: &egui::Context, photo: Option<&Photo>) {
        let Some(photo) = photo else {
            self.video = None;
            return;
        };
        if self.video.as_ref().map(|view| view.id) != Some(photo.id) {
            self.open_audio();
            self.video = Some(VideoView {
                id: photo.id,
                player: Player::open(std::path::Path::new(&photo.path)),
                texture: None,
                scrub: None,
            });
        }
        let mixer = self.audio_out.as_ref().map(|sink| sink.mixer());
        let Some(view) = self.video.as_mut() else {
            return;
        };
        if let Some(frame) = view.player.tick(mixer) {
            let image =
                egui::ColorImage::from_rgba_unmultiplied([frame.width, frame.height], &frame.rgba);
            match view.texture.as_mut() {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => {
                    view.texture = Some(ctx.load_texture(
                        format!("video-{}", photo.id),
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }
        if view.player.playing() || view.player.loading() {
            ctx.request_repaint();
        }
    }

    /// Opens the sound output the first time a video needs it.
    pub(super) fn open_audio(&mut self) {
        if !self.audio_tried {
            self.audio_tried = true;
            self.audio_out = rodio::DeviceSinkBuilder::open_default_sink()
                .ok()
                .map(|mut sink| {
                    sink.log_on_drop(false);
                    sink
                });
        }
    }

    fn video_controls(&mut self, ui: &mut egui::Ui) {
        let Some(view) = self.video.as_mut() else {
            return;
        };
        let bar = theme::toolbar_frame(theme::toolbar());
        bar.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let playing = view.player.playing();
                let icon = if playing {
                    Control::Pause
                } else {
                    Control::Play
                };
                if control_button(ui, icon)
                    .on_hover_text(tr("Play / Pause (Space)"))
                    .clicked()
                {
                    view.player.toggle();
                }
                let duration = view.player.duration();
                let shown = view.scrub.unwrap_or_else(|| view.player.position());
                let time = format!("{} / {}", format_duration(shown), format_duration(duration));
                ui.label(
                    egui::RichText::new(time)
                        .color(theme::text())
                        .size(theme::px(12.5)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if view.player.has_audio() {
                        ui.spacing_mut().slider_width = 80.0;
                        let mut volume = view.player.volume();
                        if ui
                            .add(egui::Slider::new(&mut volume, 0.0..=1.0).show_value(false))
                            .changed()
                        {
                            view.player.set_volume(volume);
                        }
                        let icon = if view.player.muted() {
                            Control::Muted
                        } else {
                            Control::Sound
                        };
                        if control_button(ui, icon)
                            .on_hover_text(tr("Mute (M)"))
                            .clicked()
                        {
                            view.player.toggle_mute();
                        }
                    }
                    let width = ui.available_width().max(60.0);
                    if let Some(to) = seek_bar(ui, width, shown, duration, &mut view.scrub) {
                        view.player.seek(to);
                    }
                });
            });
        });
    }

    fn viewer_bar(&mut self, ui: &mut egui::Ui, slideshow: bool) {
        let bar = theme::toolbar_frame(theme::toolbar());
        bar.show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(tr("‹  Library"))
                    .on_hover_text(tr("Return to organized thumbnails"))
                    .clicked()
                {
                    self.close_viewer();
                }
                ui.add_space(6.0);
                let heading = self.viewer_heading();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dark = theme::is_dark();
                    let tip = if self.scheme_showing() {
                        "Take the colors, and the light or dark appearance, from the KDE Plasma color scheme, and follow it when it changes"
                    } else if dark {
                        "Switch to the light theme"
                    } else {
                        "Switch to the dark theme"
                    };
                    let toggle = ui.button("     ");
                    theme::paint_theme_icon(
                        ui.painter(),
                        toggle.rect.center(),
                        !dark,
                        theme::text(),
                    );
                    if toggle.on_hover_text(tr(tip)).clicked() {
                        self.toggle_theme(ui.ctx());
                    }
                    let help = ui.button("     ");
                    theme::paint_help_icon(ui.painter(), help.rect.center(), theme::text());
                    if help.on_hover_text(tr("Help & Shortcuts (F1)")).clicked() {
                        self.modal = super::Modal::Help;
                    }
                    self.viewer_more_menu(ui);
                    if ui
                        .button(tr(if slideshow {
                            "Exit Slideshow"
                        } else {
                            "Slideshow"
                        }))
                        .clicked()
                    {
                        if slideshow {
                            self.slideshow = None;
                        } else {
                            self.start_slideshow();
                        }
                    }
                    if ui
                        .button(tr("Info"))
                        .on_hover_text(tr("Details, histogram, and EXIF (I)"))
                        .clicked()
                    {
                        self.toggle_info();
                    }
                    let video = self
                        .photos
                        .get(self.viewer_index)
                        .is_some_and(Photo::is_video);
                    if !slideshow && !video {
                        let edit = ui
                            .add(egui::Button::new(tr("Edit")).selected(self.editing))
                            .on_hover_text(tr(
                                "Adjust light and color without changing the original (E)",
                            ));
                        if edit.clicked() {
                            self.toggle_editing();
                        }
                    }
                    let rotate = theme::icon_button(ui, theme::Icon::RotateRight, true, false);
                    if rotate
                        .on_hover_text(tr("Rotate clockwise (Ctrl+])"))
                        .clicked()
                    {
                        self.rotate_current(90);
                    }
                    let rotate = theme::icon_button(ui, theme::Icon::RotateLeft, true, false);
                    if rotate
                        .on_hover_text(tr("Rotate counterclockwise (Ctrl+[)"))
                        .clicked()
                    {
                        self.rotate_current(-90);
                    }
                    if let Some(photo) = self.photos.get(self.viewer_index) {
                        let (w, h) = self.shown_size(photo);
                        let scale = self.scale_for(w, h, self.stage_rect.size());
                        let pct = scale * ui.ctx().pixels_per_point() * 100.0;
                        let fit = matches!(self.zoom, Zoom::Fit);
                        match zoom_control(ui, pct, fit) {
                            Some(ZoomPick::Out) => self.zoom_keys(1.0 / 1.25),
                            Some(ZoomPick::In) => self.zoom_keys(1.25),
                            Some(ZoomPick::Switch) => {
                                self.zoom = if fit {
                                    Zoom::Scale(1.0 / ui.ctx().pixels_per_point())
                                } else {
                                    Zoom::Fit
                                };
                                self.pan = Vec2::ZERO;
                            }
                            None => {}
                        }
                    }
                    let starred = self
                        .photos
                        .get(self.viewer_index)
                        .map(|p| p.starred)
                        .unwrap_or(false);
                    let star =
                        egui::RichText::new(if starred { "★" } else { "☆" }).color(if starred {
                            theme::star()
                        } else {
                            theme::text()
                        });
                    if ui
                        .button(star)
                        .on_hover_text(tr("Add/Remove Star"))
                        .clicked()
                    {
                        if let Some(id) = self.photos.get(self.viewer_index).map(|p| p.id) {
                            self.toggle_star(id);
                        }
                    }
                    if slideshow {
                        let playing = self.slideshow.as_ref().map(|s| s.playing).unwrap_or(false);
                        if ui
                            .button(tr(if playing { "Pause" } else { "Play" }))
                            .clicked()
                        {
                            if let Some(show) = self.slideshow.as_mut() {
                                show.playing = !show.playing;
                                show.last = std::time::Instant::now();
                            }
                        }
                        let mut interval = self.slideshow_interval;
                        let response = ui.add(
                            egui::Slider::new(&mut interval, 1.0..=15.0)
                                .suffix(" s")
                                .fixed_decimals(0),
                        );
                        self.set_slideshow_interval(interval, &response);
                        let shuffle = ui
                            .add(egui::Button::new(tr("Shuffle")).selected(self.slideshow_shuffle))
                            .on_hover_text(tr("Show the photos in a random order (Shift+S)"));
                        if shuffle.clicked() {
                            self.toggle_shuffle();
                        }
                    }
                    // The title takes what the buttons leave, shortened with "…".
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let title = egui::RichText::new(&heading).color(theme::text()).strong();
                        ui.add(egui::Label::new(title).truncate())
                            .on_hover_text(&heading);
                    });
                });
            });
        });
    }

    /// The ··· button: what is done to the photo now and then.
    fn viewer_more_menu(&mut self, ui: &mut egui::Ui) {
        let button = theme::icon_button(ui, theme::Icon::More, true, false);
        let Some(photo) = self.photos.get(self.viewer_index).cloned() else {
            return;
        };
        let popup = egui::Popup::menu(&button).show(|ui| {
            if ui.button(tr("Show in folder")).clicked() {
                crate::shell::reveal(&photo.path);
            }
            if ui.button(tr("Move to folder…")).clicked() {
                self.start_transfer(vec![photo.id], false);
            }
            if ui.button(tr("Copy to folder…")).clicked() {
                self.start_transfer(vec![photo.id], true);
            }
            if ui.button(tr("Show on map")).clicked() {
                self.show_on_map(photo.id);
            }
            if ui
                .button(tr("Open in OpenStreetMap"))
                .on_hover_text(tr("Open this photo in OpenStreetMap"))
                .clicked()
            {
                let (lat, lon, zoom) = photo.place().map(|(lat, lon)| (lat, lon, 14)).unwrap_or((
                    self.map_lat,
                    self.map_lon,
                    self.map_zoom.max(2),
                ));
                super::places::open_osm(lat, lon, zoom);
            }
            if ui.button(tr("Open with default app")).clicked() {
                self.open_externally(photo.id);
            }
            ui.separator();
            if !photo.is_video() && ui.button(tr("Copy picture")).clicked() {
                self.copy_picture(ui.ctx(), photo.id);
            }
            if ui.button(tr("Copy path")).clicked() {
                self.copy_paths(ui.ctx(), &[photo.id]);
            }
            let mut trip = None;
            ui.menu_button(tr("Add to Trip"), |ui| trip = self.trip_choices(ui));
            if let Some(pick) = trip {
                self.add_photos_to_trip(pick, vec![photo.id]);
            }
            if ui.button(tr("Export…")).clicked() {
                self.open_export(&[photo.id]);
            }
            if ui.button(tr("Adjust date…")).clicked() {
                self.open_adjust_date(vec![photo.id]);
            }
            if photo.is_video()
                && ui
                    .add_enabled(
                        crate::video::available(),
                        egui::Button::new(tr("Trim video…")),
                    )
                    .on_disabled_hover_text(tr("Install FFmpeg to read and play videos"))
                    .clicked()
            {
                self.open_trim(photo.id);
            }
            ui.separator();
            if ui.button(tr("Move to trash")).clicked() {
                self.modal = super::Modal::trash(vec![photo.id]);
            }
        });
        if popup.is_none() {
            button.on_hover_text(tr("More"));
        }
    }
}

enum ZoomPick {
    Out,
    In,
    /// Between fitting the window and 100%.
    Switch,
}

/// Zoom out, the zoom level, and zoom in, joined in one rounded control.
/// The level is a button too: it switches between fit and 100%.
fn zoom_control(ui: &mut egui::Ui, pct: f32, fit: bool) -> Option<ZoomPick> {
    const SIDE: f32 = 26.0;
    const LEVEL: f32 = 50.0;
    let height = ui.spacing().interact_size.y.max(22.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(SIDE * 2.0 + LEVEL, height), Sense::hover());
    let painter = ui.painter().clone();
    let widgets = ui.visuals().widgets.clone();
    painter.rect(
        rect,
        theme::RADIUS,
        widgets.inactive.weak_bg_fill,
        widgets.inactive.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let parts = [
        (
            Rect::from_min_size(rect.min, Vec2::new(SIDE, height)),
            ZoomPick::Out,
            "−".to_string(),
            "Zoom out",
        ),
        (
            Rect::from_min_size(rect.min + Vec2::new(SIDE, 0.0), Vec2::new(LEVEL, height)),
            ZoomPick::Switch,
            format!("{pct:.0}%"),
            if fit { "Actual size" } else { "Fit" },
        ),
        (
            Rect::from_min_size(
                rect.min + Vec2::new(SIDE + LEVEL, 0.0),
                Vec2::new(SIDE, height),
            ),
            ZoomPick::In,
            "+".to_string(),
            "Zoom in",
        ),
    ];
    let mut picked = None;
    for (index, (part, pick, label, hint)) in parts.into_iter().enumerate() {
        let response = ui.interact(
            part,
            egui::Id::unique(("zoom-control", index)),
            Sense::click(),
        );
        if response.hovered() {
            painter.rect_filled(
                part.shrink(2.0),
                theme::RADIUS - 2,
                widgets.hovered.weak_bg_fill,
            );
        }
        if index > 0 {
            let x = part.left();
            painter.line_segment(
                [
                    Pos2::new(x, part.top() + 5.0),
                    Pos2::new(x, part.bottom() - 5.0),
                ],
                Stroke::new(1.0, theme::hairline()),
            );
        }
        let size = if index == 1 { 12.5 } else { 15.0 };
        painter.text(
            part.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(size),
            theme::text(),
        );
        if response.on_hover_text(tr(hint)).clicked() {
            picked = Some(pick);
        }
    }
    picked
}

impl PicassoApp {
    fn paint_stage(&mut self, ui: &mut egui::Ui, stage: Rect, slideshow: bool) {
        self.stage_rect = stage;
        ui.painter().rect_filled(stage, 0, theme::stage());
        let Some(photo) = self.photos.get(self.viewer_index).cloned() else {
            return;
        };
        let (img_w, img_h) = self.shown_size(&photo);
        let scale = self.scale_for(img_w, img_h, stage.size());
        let size = Vec2::new(img_w * scale, img_h * scale);
        let image_rect = Rect::from_center_size(stage.center() + self.pan, size);
        let response = ui.interact(stage, egui::Id::unique("stage"), Sense::click_and_drag());
        let video = self.video.as_ref().filter(|view| view.id == photo.id);
        let video_frame = video.and_then(|view| view.texture.clone());
        let editing = self
            .edit
            .as_ref()
            .is_some_and(|session| session.id == photo.id);
        self.drop_sharp(Some(photo.id));
        if !editing && !slideshow {
            let (ppp, max_side) =
                ui.input(|input| (input.pixels_per_point, input.max_texture_side));
            self.request_sharp(self.viewer_index, size * ppp, max_side);
        }
        // A zoomed photo is larger than the stage; keep it off the toolbar,
        // filmstrip, and side panel.
        let mut clipped = ui.painter_at(stage);
        if let Some(t) = self.paint_fade(&clipped, stage, photo.id) {
            clipped.set_opacity(t);
            ui.ctx().request_repaint();
        }
        if let Some(texture) = video_frame {
            theme::paint_image(&clipped, &texture, image_rect, full_uv(), photo.rotation);
        } else if editing && self.paint_edit_stage(ui, stage, image_rect, &photo) {
            self.edit_overlay(ui, stage, image_rect, &photo);
        } else if let Some((texture, _, _)) = self.display_texture(photo.id) {
            theme::paint_image(&clipped, &texture, image_rect, full_uv(), photo.rotation);
        } else if let Some((texture, _w, _h)) = self.thumb_texture(photo.id) {
            theme::paint_image(&clipped, &texture, image_rect, full_uv(), photo.rotation);
        } else if !self.display_failed.contains_key(&photo.id) {
            self.ensure_thumb(photo.id, &photo.path);
            ui.painter().text(
                stage.center(),
                Align2::CENTER_CENTER,
                tr("Loading…"),
                theme::font(16.0),
                theme::muted(),
            );
        }
        // A photo that couldn't be shown says why: not found, its drive not
        // connected, or a file that can't be read.
        if !photo.is_video() {
            if let Some((reason, _)) = self.display_failed.get(&photo.id).cloned() {
                paint_notice(ui, stage, &reason);
            }
            // Tried again in a while, as its drive may be plugged back in.
            if let Some(retry) = self.display_retry(photo.id) {
                let wait = retry.saturating_duration_since(std::time::Instant::now());
                ui.ctx().request_repaint_after(wait);
            }
        }

        if response.hovered() {
            // Ctrl+wheel and trackpad pinches arrive as a zoom factor.
            let (scroll, pinch) =
                ui.input(|input| (input.smooth_scroll_delta.y, input.zoom_delta()));
            let mut factor = pinch;
            if scroll.abs() > 0.1 {
                factor *= (scroll * 0.002).exp();
            }
            if (factor - 1.0).abs() > 1e-4 {
                let pointer = response.hover_pos().unwrap_or(stage.center());
                self.zoom_at(factor, pointer, stage, img_w, img_h);
            }
        }
        if response.dragged() && !matches!(self.zoom, Zoom::Fit) {
            self.pan += response.drag_delta();
            self.clamp_pan(img_w, img_h, scale, stage);
        }
        if let Some(view) = self.video.as_mut().filter(|view| view.id == photo.id) {
            if let Some(error) = view.player.error() {
                let error = error.to_string();
                paint_notice(ui, stage, &error);
            } else if !view.player.playing() {
                paint_play_button(ui.painter(), stage.center(), 36.0);
            }
            if response.clicked() && !response.dragged() {
                view.player.toggle();
            }
        } else if response.double_clicked() {
            if matches!(self.zoom, Zoom::Fit) {
                self.zoom = Zoom::Scale(1.0 / ui.ctx().pixels_per_point());
            } else {
                self.zoom = Zoom::Fit;
                self.pan = Vec2::ZERO;
            }
        } else if response.clicked() && slideshow {
            if let Some(pos) = response.interact_pointer_pos() {
                self.slideshow_click(pos, stage);
            }
        }
        if !matches!(self.zoom, Zoom::Fit) {
            response.on_hover_cursor(egui::CursorIcon::Grab);
        }

        // The arrows take the hover from the stage once the pointer is on
        // them, so they key off the pointer position rather than `hovered`.
        let handles = self.edit.as_ref().is_some_and(|session| {
            session.id == photo.id
                && matches!(
                    session.tool,
                    super::editor::Tool::Crop
                        | super::editor::Tool::Transform
                        | super::editor::Tool::Mask
                )
        });
        if (ui.rect_contains_pointer(stage) && !handles) || slideshow {
            let mid_y = stage.center().y;
            let left =
                Rect::from_center_size(Pos2::new(stage.left() + 36.0, mid_y), Vec2::splat(44.0));
            let right =
                Rect::from_center_size(Pos2::new(stage.right() - 36.0, mid_y), Vec2::splat(44.0));
            if self.viewer_index > 0 && chevron(ui, left, "‹") {
                self.viewer_step(-1);
            }
            if self.viewer_index + 1 < self.photos.len() && chevron(ui, right, "›") {
                self.viewer_step(1);
            }
        }
    }

    /// While a slideshow fades from the photo before `current`, paints that
    /// photo fading out and returns how far in the new one should be.
    fn paint_fade(&mut self, painter: &egui::Painter, stage: Rect, current: i64) -> Option<f32> {
        let (from, at) = self.slideshow.as_ref()?.fade?;
        let t = at.elapsed().as_secs_f32() / super::SLIDE_FADE;
        if from == current || t >= 1.0 {
            return None;
        }
        let photo = self
            .index_of(from)
            .and_then(|index| self.photos.get(index))?
            .clone();
        let (texture, ..) = self
            .display_texture(from)
            .or_else(|| self.thumb_texture(from))?;
        let (w, h) = self.shown_size(&photo);
        let scale = self.scale_for(w, h, stage.size());
        let mut faded = painter.clone();
        faded.set_opacity(1.0 - t);
        theme::paint_image(
            &faded,
            &texture,
            Rect::from_center_size(stage.center(), Vec2::new(w * scale, h * scale)),
            full_uv(),
            photo.rotation,
        );
        Some(t)
    }

    fn slideshow_click(&mut self, pos: Pos2, stage: Rect) {
        let rel = (pos.x - stage.left()) / stage.width().max(1.0);
        if rel < 0.33 {
            self.viewer_step(-1);
        } else if rel > 0.67 {
            self.viewer_step(1);
        } else if let Some(show) = self.slideshow.as_mut() {
            show.playing = !show.playing;
            show.last = std::time::Instant::now();
        }
    }

    fn info_panel(&mut self, ui: &mut egui::Ui, height: f32) {
        let frame = egui::Frame::new()
            .fill(theme::sidebar())
            .inner_margin(theme::PANEL_MARGIN);
        frame.show(ui, |ui| {
            ui.set_min_size(Vec2::new(256.0, height - 24.0));
            ui.set_max_width(256.0);
            // The details scroll; the actions stay pinned at the bottom. The
            // bar always shown, so they keep one width from photo to photo.
            egui::ScrollArea::vertical()
                .id_salt("info-panel")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                .max_height((height - 24.0 - super::side::ACTION_BAR).max(80.0))
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        self.info_contents(ui)
                    });
                });
            if let Some(photo) = self.photos.get(self.viewer_index).cloned() {
                self.photo_actions(ui, &photo);
            }
        });
    }

    fn info_contents(&mut self, ui: &mut egui::Ui) {
        let Some(photo) = self.photos.get(self.viewer_index).cloned() else {
            return;
        };
        let info = self.panel_info(photo.id, ui.ctx());
        super::photo_meta::card(ui, tr("Histogram"), |ui| match &info {
            Some((histogram, _)) => paint_histogram(ui, histogram),
            None => paint_histogram_placeholder(ui, true),
        });

        let (w, h) = displayed_size(&photo);
        let mut rows = vec![
            ("File", photo.filename.clone()),
            ("Taken", format_timestamp(photo.taken_at)),
            (
                "Size",
                format!(
                    "{} × {}   {}",
                    w as u32,
                    h as u32,
                    format_bytes(photo.bytes)
                ),
            ),
        ];
        if photo.modified_at != photo.taken_at {
            rows.insert(2, ("Modified", format_timestamp(photo.modified_at)));
        }
        if photo.rotation != 0 {
            rows.push((
                "Rotated",
                trf("{}° clockwise in Picasso", &[&photo.rotation]),
            ));
        }
        if let Some(folder) = self
            .folders
            .iter()
            .find(|folder| folder.id == photo.folder_id)
        {
            rows.push(("Folder", folder_label(&folder.path)));
        }
        super::photo_meta::card(ui, tr("Details"), |ui| {
            super::photo_meta::grid(ui, ("details", photo.id, ""), &rows)
        });

        let exif = info.as_ref().map(|(_, rows)| rows.as_slice());
        super::side::exif_card(ui, &photo, exif);
        let altitude = super::side::altitude_of(exif);
        self.location_card(ui, &photo, altitude.as_deref());

        let mut changed = false;
        super::photo_meta::card(ui, tr("Caption"), |ui| {
            changed = ui
                .add(
                    egui::TextEdit::multiline(&mut self.caption_buf)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                )
                .changed();
        });
        if changed {
            self.db.set_caption(photo.id, &self.caption_buf);
            if let Some(slot) = self.photos.iter_mut().find(|item| item.id == photo.id) {
                slot.caption = self.caption_buf.clone();
            }
        }
        ui.add_space(8.0);
    }

    fn filmstrip(&mut self, ui: &mut egui::Ui, height: f32) {
        let bg = egui::Frame::new()
            .fill(theme::toolbar())
            .inner_margin(egui::Margin::same(8));
        bg.show(ui, |ui| {
            let cell = 72.0;
            let gap = 6.0;
            let count = self.photos.len();
            let current = self.viewer_index;
            let step = cell + gap;
            // A bar beside the strip would take height from the thumbnails.
            theme::floating_scroll_bar(ui);
            let mut area = egui::ScrollArea::horizontal()
                .id_salt("filmstrip")
                .auto_shrink([false, false]);
            // Scrolled only when another photo becomes current and is not
            // already in full view, so a click on a thumbnail leaves the
            // strip where it is.
            let current_id = self.photos.get(current).map(|photo| photo.id);
            if current_id != self.film_shown {
                self.film_shown = current_id;
                let (left, width) = (current as f32 * step, ui.available_width());
                if left < self.film_offset || left + cell > self.film_offset + width {
                    area =
                        area.horizontal_scroll_offset((left + cell / 2.0 - width / 2.0).max(0.0));
                }
            }
            let output = area.show_viewport(ui, |ui, viewport| {
                ui.set_width((cell + gap) * count as f32 + 8.0);
                ui.set_min_height(height - 16.0);
                let first = (viewport.min.x / step).floor().max(0.0) as usize;
                let last = ((viewport.max.x / step).ceil() as usize + 1).min(count);
                let origin = ui.min_rect().min;
                for index in first..last {
                    let rect = Rect::from_min_size(
                        origin + Vec2::new(index as f32 * step, 0.0),
                        Vec2::new(cell, cell * 0.75),
                    );
                    let id = self.photos[index].id;
                    let path = self.photos[index].path.clone();
                    let rotation = self.photos[index].rotation;
                    let is_video = self.photos[index].is_video();
                    self.ensure_thumb(id, &path);
                    let response =
                        ui.interact(rect, egui::Id::unique(("film", id)), Sense::click());
                    if let Some((texture, w, h)) = self.thumb_texture(id) {
                        theme::paint_image_rounded(
                            ui.painter(),
                            &texture,
                            rect,
                            theme::cover_uv(w, h),
                            rotation,
                            f32::from(theme::SMALL_THUMB_RADIUS),
                        );
                    } else {
                        ui.painter().rect_filled(
                            rect,
                            theme::SMALL_THUMB_RADIUS,
                            theme::placeholder(),
                        );
                    }
                    if is_video {
                        paint_play_button(ui.painter(), rect.center(), 11.0);
                    }
                    if index != current && !response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            theme::SMALL_THUMB_RADIUS,
                            Color32::from_black_alpha(110),
                        );
                    }
                    if self.edits.contains_key(&id) {
                        theme::paint_edit_mark(
                            ui.painter(),
                            rect.right_top() + Vec2::new(-10.0, 10.0),
                            7.5,
                        );
                    }
                    if index == current {
                        ui.painter().rect_stroke(
                            rect,
                            theme::SMALL_THUMB_RADIUS,
                            egui::Stroke::new(2.0, theme::accent()),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if response.clicked() {
                        self.set_index(index, true);
                    }
                }
            });
            self.film_offset = output.state.clamped_offset().x;
        });
    }

    pub(super) fn scale_for(&self, img_w: f32, img_h: f32, viewport: Vec2) -> f32 {
        let fit = if img_w <= 1.0 || img_h <= 1.0 || viewport.x <= 1.0 || viewport.y <= 1.0 {
            1.0
        } else {
            (viewport.x / img_w).min(viewport.y / img_h)
        };
        match self.zoom {
            Zoom::Fit => fit,
            Zoom::Scale(scale) => scale,
        }
    }

    pub(super) fn zoom_at(
        &mut self,
        factor: f32,
        pointer: Pos2,
        stage: Rect,
        img_w: f32,
        img_h: f32,
    ) {
        let old = self.scale_for(img_w, img_h, stage.size()).max(0.0001);
        let new = (old * factor).clamp(0.02, 12.0);
        let rel = (pointer - stage.center()) - self.pan;
        self.pan = (pointer - stage.center()) - rel * (new / old);
        self.zoom = Zoom::Scale(new);
        self.clamp_pan(img_w, img_h, new, stage);
    }

    pub(super) fn zoom_keys(&mut self, factor: f32) {
        let Some(photo) = self.photos.get(self.viewer_index).cloned() else {
            return;
        };
        let (w, h) = self.shown_size(&photo);
        let stage = if self.stage_rect.width() > 2.0 {
            self.stage_rect
        } else {
            Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))
        };
        self.zoom_at(factor, stage.center(), stage, w, h);
    }

    fn clamp_pan(&mut self, img_w: f32, img_h: f32, scale: f32, stage: Rect) {
        let size = Vec2::new(img_w * scale, img_h * scale);
        let limit_x = ((size.x - stage.width()).max(0.0) * 0.5) + stage.width() * 0.35;
        let limit_y = ((size.y - stage.height()).max(0.0) * 0.5) + stage.height() * 0.35;
        self.pan.x = self.pan.x.clamp(-limit_x, limit_x);
        self.pan.y = self.pan.y.clamp(-limit_y, limit_y);
    }

    fn viewer_heading(&self) -> String {
        let Some(photo) = self.photos.get(self.viewer_index) else {
            return String::new();
        };
        let name = if photo.caption.is_empty() {
            photo.filename.clone()
        } else {
            photo.caption.clone()
        };
        format!(
            "{name}    {}",
            trf("{} of {}", &[&(self.viewer_index + 1), &self.photos.len()])
        )
    }
}

fn chevron(ui: &mut egui::Ui, rect: Rect, glyph: &str) -> bool {
    let response = ui
        .interact(
            rect,
            egui::Id::unique(("chev", glyph, rect.left() as i32)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let alpha = if response.hovered() { 170 } else { 90 };
    ui.painter()
        .circle_filled(rect.center(), 20.0, Color32::from_black_alpha(alpha));
    ui.painter().text(
        rect.center() + Vec2::new(0.0, -2.0),
        Align2::CENTER_CENTER,
        glyph,
        theme::font(26.0),
        WHITE,
    );
    response.clicked()
}

#[derive(Clone, Copy)]
pub(super) enum Control {
    Play,
    Pause,
    Sound,
    Muted,
}

pub(super) fn control_button(ui: &mut egui::Ui, control: Control) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(32.0, 28.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS, theme::overlay(24));
    }
    let c = rect.center();
    let ink = theme::text();
    let stroke = egui::Stroke::new(1.8, ink);
    match control {
        Control::Play => paint_triangle(painter, c, 7.0, ink),
        Control::Pause => {
            for dx in [-3.5, 3.5] {
                painter.rect_filled(
                    Rect::from_center_size(c + Vec2::new(dx, 0.0), Vec2::new(3.5, 13.0)),
                    1,
                    ink,
                );
            }
        }
        Control::Sound | Control::Muted => {
            let speaker = c + Vec2::new(-4.0, 0.0);
            painter.rect_filled(
                Rect::from_center_size(speaker + Vec2::new(-3.0, 0.0), Vec2::new(4.0, 6.0)),
                1,
                ink,
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    speaker + Vec2::new(-1.0, -3.0),
                    speaker + Vec2::new(4.0, -7.0),
                    speaker + Vec2::new(4.0, 7.0),
                    speaker + Vec2::new(-1.0, 3.0),
                ],
                ink,
                egui::Stroke::NONE,
            ));
            if matches!(control, Control::Muted) {
                let x = c + Vec2::new(6.0, 0.0);
                painter.line_segment([x + Vec2::new(-3.0, -3.0), x + Vec2::new(3.0, 3.0)], stroke);
                painter.line_segment([x + Vec2::new(-3.0, 3.0), x + Vec2::new(3.0, -3.0)], stroke);
            } else {
                for radius in [4.0_f32, 8.0] {
                    let arc: Vec<Pos2> = (-3..=3)
                        .map(|step| {
                            let angle = step as f32 * 0.22;
                            speaker + Vec2::new(4.0 + radius * angle.cos(), radius * angle.sin())
                        })
                        .collect();
                    painter.add(egui::Shape::line(arc, egui::Stroke::new(1.5, ink)));
                }
            }
        }
    }
    response
}

/// Play triangle pointing right, centered on `center`.
fn paint_triangle(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    painter.add(egui::Shape::convex_polygon(
        vec![
            center + Vec2::new(-0.7 * size, -size),
            center + Vec2::new(1.1 * size, 0.0),
            center + Vec2::new(-0.7 * size, size),
        ],
        color,
        egui::Stroke::NONE,
    ));
}

pub(super) fn paint_play_button(painter: &egui::Painter, center: Pos2, radius: f32) {
    painter.circle_filled(center, radius, Color32::from_black_alpha(140));
    painter.circle_stroke(
        center,
        radius,
        egui::Stroke::new(2.0, Color32::from_white_alpha(200)),
    );
    paint_triangle(
        painter,
        center + Vec2::new(radius * 0.08, 0.0),
        radius * 0.38,
        WHITE,
    );
}

/// Time line of the video. Returns where to seek once the user clicks or
/// lets go of the knob.
fn seek_bar(
    ui: &mut egui::Ui,
    width: f32,
    position: f64,
    duration: f64,
    scrub: &mut Option<f64>,
) -> Option<f64> {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click_and_drag());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let track = Rect::from_center_size(
        rect.center(),
        Vec2::new((rect.width() - 14.0).max(10.0), 4.0),
    );
    let at = |x: f32| ((x - track.left()) / track.width()).clamp(0.0, 1.0) as f64 * duration;
    let pointer = response.interact_pointer_pos();
    if response.dragged() {
        if let Some(pos) = pointer {
            *scrub = Some(at(pos.x));
        }
    }
    let mut seek = None;
    if response.drag_stopped() {
        seek = scrub.take();
    } else if response.clicked() {
        seek = pointer.map(|pos| at(pos.x));
    }
    let shown = scrub.unwrap_or(position);
    let fraction = if duration > 0.0 {
        (shown / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let painter = ui.painter();
    painter.rect_filled(track, 2, theme::overlay(50));
    let played = Rect::from_min_max(
        track.min,
        Pos2::new(track.left() + track.width() * fraction, track.bottom()),
    );
    painter.rect_filled(played, 2, theme::accent());
    let knob = Pos2::new(played.right(), track.center().y);
    let grow = response.hovered() || scrub.is_some();
    painter.circle_filled(knob, if grow { 7.0 } else { 5.0 }, theme::text());
    if let Some(hover) = response.hover_pos() {
        response.on_hover_text_at_pointer(format_duration(at(hover.x)));
    }
    seek
}

const HISTOGRAM_H: f32 = 96.0;

/// Draws luminance as a filled gray area with the red, green, and blue
/// channels as lines on top, plus the share of clipped shadows and highlights.
pub(super) fn paint_histogram(ui: &mut egui::Ui, histogram: &Histogram) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), HISTOGRAM_H), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 2, theme::well());
    let plot = rect.shrink2(Vec2::new(3.0, 4.0));
    let peak = histogram.peak() as f32;
    let x_at = |bin: usize| plot.left() + plot.width() * bin as f32 / 255.0;
    let y_at = |count: u32| plot.bottom() - plot.height() * (count as f32 / peak).min(1.0);

    let mut mesh = egui::Mesh::default();
    let fill = if theme::is_dark() {
        Color32::from_gray(0x9A)
    } else {
        Color32::from_gray(0xB4)
    };
    for (bin, &count) in histogram.bins[Histogram::LUMA].iter().enumerate() {
        let index = mesh.vertices.len() as u32;
        mesh.colored_vertex(Pos2::new(x_at(bin), plot.bottom()), fill);
        mesh.colored_vertex(Pos2::new(x_at(bin), y_at(count)), fill);
        if bin > 0 {
            mesh.add_triangle(index - 2, index - 1, index);
            mesh.add_triangle(index - 1, index, index + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));

    let channels = [
        (
            Histogram::RED,
            Color32::from_rgba_unmultiplied(0xFF, 0x5A, 0x50, 0xE0),
        ),
        (
            Histogram::GREEN,
            Color32::from_rgba_unmultiplied(0x5C, 0xD6, 0x5C, 0xE0),
        ),
        (
            Histogram::BLUE,
            Color32::from_rgba_unmultiplied(0x5A, 0x9C, 0xFF, 0xE0),
        ),
    ];
    for (channel, color) in channels {
        let points: Vec<Pos2> = histogram.bins[channel]
            .iter()
            .enumerate()
            .map(|(bin, &count)| Pos2::new(x_at(bin), y_at(count)))
            .collect();
        painter.add(egui::Shape::line(points, egui::Stroke::new(1.0, color)));
    }
    for quarter in 1..4 {
        let x = plot.left() + plot.width() * quarter as f32 / 4.0;
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            egui::Stroke::new(1.0, theme::overlay(18)),
        );
    }

    let (shadows, highlights) = histogram.clipping();
    let summary = trf(
        "Shadows clipped {}%   Highlights clipped {}%",
        &[
            &format!("{:.1}", shadows * 100.0),
            &format!("{:.1}", highlights * 100.0),
        ],
    );
    ui.label(
        egui::RichText::new(summary)
            .color(theme::muted())
            .size(theme::px(11.0)),
    );
    if let Some(pos) = response.hover_pos() {
        let bin = (((pos.x - plot.left()) / plot.width()) * 255.0)
            .round()
            .clamp(0.0, 255.0) as usize;
        let total = histogram.total().max(1) as f32;
        let share = |channel: usize| histogram.bins[channel][bin] as f32 / total * 100.0;
        let pct = |channel: usize| format!("{:.2}", share(channel));
        response.on_hover_text(trf(
            "Level {}\nLuminance {}%\nRed {}%  Green {}%  Blue {}%",
            &[
                &bin,
                &pct(Histogram::LUMA),
                &pct(Histogram::RED),
                &pct(Histogram::GREEN),
                &pct(Histogram::BLUE),
            ],
        ));
    }
}

/// The space [`paint_histogram`] takes, empty, with "Loading…" in it when
/// `loading`.
pub(super) fn paint_histogram_placeholder(ui: &mut egui::Ui, loading: bool) {
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), HISTOGRAM_H), Sense::hover());
    ui.painter().rect_filled(rect, 2, theme::well());
    if loading {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            tr("Loading…"),
            theme::font(12.0),
            theme::muted(),
        );
    }
    // Where the clipping summary goes, so what follows stays put.
    ui.label(egui::RichText::new(" ").size(theme::px(11.0)));
}

/// `text` in a dark pill near the bottom of the viewer's `stage`, read
/// out by screen readers too.
fn paint_notice(ui: &egui::Ui, stage: Rect, text: &str) {
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(text.to_string(), theme::font(14.0), WHITE);
    let pill = Rect::from_center_size(
        Pos2::new(stage.center().x, stage.bottom() - 40.0),
        galley.size() + Vec2::new(28.0, 16.0),
    );
    painter.rect_filled(
        pill,
        theme::pill_radius(pill),
        Color32::from_black_alpha(180),
    );
    painter.galley(pill.center() - galley.size() / 2.0, galley, WHITE);
    let response = ui.interact(pill, egui::Id::unique("viewer-notice"), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}

fn full_uv() -> Rect {
    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
}
