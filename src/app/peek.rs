//! A quick look at the selected photo over the grid: Space shows it large
//! without leaving the grid, the arrow keys move to the next one, and Space
//! or Esc puts it away. Enter opens it in the viewer.

use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Vec2};

use crate::i18n::tr;

use super::{theme, Mode, PicassoApp};

impl PicassoApp {
    /// Shows or hides the quick look at the selected photo.
    pub(super) fn toggle_peek(&mut self) {
        if self.peeking {
            self.peeking = false;
            return;
        }
        if self.primary_index().is_none() {
            let Some(first) = self.photos.first().map(|photo| photo.id) else {
                return;
            };
            self.selection.insert(first);
            self.anchor = Some(first);
        }
        self.peeking = true;
    }

    /// Draws the quick look over the window, while it is open.
    pub(super) fn peek_ui(&mut self, ctx: &egui::Context) {
        if !self.peeking {
            return;
        }
        let index = match self.primary_index() {
            Some(index) if self.mode == Mode::Browse => index,
            _ => {
                self.peeking = false;
                return;
            }
        };
        let Some(photo) = self.photos.get(index).cloned() else {
            self.peeking = false;
            return;
        };
        self.ensure_thumb(photo.id, &photo.path);
        if !photo.is_video() {
            self.request_display(index);
        }
        let texture = self
            .display_texture(photo.id)
            .or_else(|| self.thumb_texture(photo.id));
        let screen = ctx.content_rect();
        let mut close = false;
        let mut open = false;
        egui::Area::new(egui::Id::unique("quick-look"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let backdrop = ui.allocate_rect(screen, Sense::click());
                let painter = ui.painter().clone();
                painter.rect_filled(screen, 0, Color32::from_black_alpha(200));
                let caption_h = 44.0;
                let room = screen.shrink(48.0);
                let room =
                    Rect::from_min_max(room.min, Pos2::new(room.max.x, room.max.y - caption_h));
                let picture = texture.map(|(texture, w, h)| {
                    let (w, h) = if photo.rotation.rem_euclid(180) == 90 {
                        (h, w)
                    } else {
                        (w, h)
                    };
                    let scale =
                        (room.width() / w.max(1) as f32).min(room.height() / h.max(1) as f32);
                    let size = Vec2::new(w as f32, h as f32) * scale;
                    let rect = Rect::from_center_size(room.center(), size);
                    theme::paint_image_rounded(
                        &painter,
                        &texture,
                        rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        photo.rotation,
                        6.0,
                    );
                    rect
                });
                if picture.is_none() {
                    egui::Spinner::new()
                        .size(28.0)
                        .paint_at(ui, Rect::from_center_size(room.center(), Vec2::splat(28.0)));
                }
                if photo.is_video() {
                    super::viewer::paint_play_button(&painter, room.center(), 28.0);
                }
                painter.text(
                    Pos2::new(
                        screen.center().x,
                        screen.max.y - 48.0 - caption_h / 2.0 - 8.0,
                    ),
                    Align2::CENTER_CENTER,
                    &photo.filename,
                    theme::font(15.0),
                    Color32::WHITE,
                );
                painter.text(
                    Pos2::new(screen.center().x, screen.max.y - 48.0 - 8.0),
                    Align2::CENTER_CENTER,
                    tr("← → next photo · Enter opens it · Space or Esc closes"),
                    theme::font(12.0),
                    Color32::from_white_alpha(170),
                );
                if backdrop.double_clicked()
                    && picture.is_some_and(|rect| {
                        backdrop
                            .interact_pointer_pos()
                            .is_some_and(|pos| rect.contains(pos))
                    })
                {
                    open = true;
                } else if backdrop.clicked() {
                    close = true;
                }
            });
        if open {
            self.peeking = false;
            self.open_at(index);
        } else if close {
            self.peeking = false;
        }
    }
}
