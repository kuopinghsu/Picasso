//! Library grid and the browse toolbar.

use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Vec2};

use crate::i18n::{tr, trf};
use crate::types::{
    day_key, file_extension, folder_label, format_bytes, format_day, format_month, FileType,
    MediaKind, Nav, Photo, Sort,
};

use super::theme::{self, THUMB_RADIUS, WHITE};
use super::PicassoApp;

/// Space between tiles when file names are written under them, sorted by
/// name, and when they are not.
const GAP: f32 = 14.0;
const TIGHT_GAP: f32 = 6.0;
const LABEL_H: f32 = 22.0;
const HEADER_H: f32 = 40.0;
const PAD: f32 = 2.0;
/// How long the thumbnail size rests after Ctrl and the wheel before it is saved.
const THUMB_SAVE_DELAY: std::time::Duration = std::time::Duration::from_millis(500);
/// Seconds the scroll bar bubble takes to fade after the drag ends.
const SCROLL_HINT_FADE: f32 = 0.8;
/// Width of the year and month strip beside the grid.
const STRIP_W: f32 = 56.0;
/// Space above and below the strip's timeline.
const STRIP_PAD: f32 = 16.0;
/// Closest two year labels on the strip may be, center to center.
const YEAR_GAP: f32 = 16.0;
/// Seconds the strip keeps naming the month in view after scrolling stops,
/// before it fades like the scroll bar bubble.
const STRIP_HINT_HOLD: f32 = 0.7;
/// Seconds a click on the date strip takes to glide the grid there.
const STRIP_GLIDE: f32 = 0.35;
/// Seconds the date strip takes to brighten when pointed at or scrolled,
/// and to dim again.
const STRIP_WAKE: f32 = 0.18;
/// Shortest the date strip's handle gets, so it stays easy to take hold of.
const HANDLE_MIN: f32 = 18.0;

pub(super) struct CachedLayout {
    pub epoch: u64,
    pub width: i32,
    pub sort: Sort,
    pub thumb: i32,
    pub tracks: usize,
    pub layout: Rc<GridLayout>,
}

pub(super) struct GridLayout {
    rows: Vec<GridRow>,
    pub height: f32,
    pub cols: usize,
    /// Width of a tile's image, which fills the row.
    tile: f32,
    gap: f32,
    /// Whether file names are written under the tiles rather than shown
    /// over them on hover.
    labels: bool,
    /// First day heading of each month, in grid order. Empty unless sorted by
    /// date.
    months: Vec<MonthMark>,
    /// Top of the "Unknown date" heading and how many photos are under it.
    undated: Option<(f32, usize)>,
}

struct MonthMark {
    year: i32,
    month: u32,
    /// Top of the month's first day heading.
    y: f32,
    /// Photos taken that month.
    count: usize,
}

enum GridRow {
    /// `first` is the index of the first photo under the heading.
    Header { title: String, y: f32, first: usize },
    Photos {
        indices: Range<usize>,
        y: f32,
        h: f32,
    },
    /// GPS tracks of the folder, above its photos. `indices` are positions
    /// in the list of the folder's tracks.
    Tracks {
        indices: Range<usize>,
        y: f32,
        h: f32,
    },
}

impl GridLayout {
    fn row_height(row: &GridRow) -> f32 {
        match row {
            GridRow::Header { .. } => HEADER_H,
            GridRow::Photos { h, .. } | GridRow::Tracks { h, .. } => *h,
        }
    }

    fn row_y(row: &GridRow) -> f32 {
        match row {
            GridRow::Header { y, .. } | GridRow::Photos { y, .. } | GridRow::Tracks { y, .. } => *y,
        }
    }

    /// Where the view is when its top edge is at `top`: the date heading
    /// above the first visible row, or in any order but by date what that
    /// order goes by for the first photo in that row.
    fn position_label(&self, photos: &[Photo], sort: Sort, top: f32) -> Option<String> {
        let first = self
            .rows
            .partition_point(|row| Self::row_y(row) + Self::row_height(row) <= top + 1.0);
        if !sort.by_date() {
            self.rows.get(first..)?.iter().find_map(|row| match row {
                GridRow::Photos { indices, .. } => photos
                    .get(indices.start)
                    .map(|photo| sorted_by(photo, sort)),
                GridRow::Header { .. } | GridRow::Tracks { .. } => None,
            })
        } else {
            let first = first.min(self.rows.len().checked_sub(1)?);
            self.rows[..=first].iter().rev().find_map(|row| match row {
                GridRow::Header { title, .. } => Some(title.clone()),
                GridRow::Photos { .. } | GridRow::Tracks { .. } => None,
            })
        }
    }

    /// Index of the first photo in the first row of photos that is mostly
    /// in view when the view's top edge is at `top`. Scrolling to that photo
    /// finds the same row again.
    fn first_visible(&self, top: f32) -> Option<usize> {
        let first = self
            .rows
            .partition_point(|row| Self::row_y(row) + Self::row_height(row) / 2.0 <= top);
        self.rows.get(first..)?.iter().find_map(|row| match row {
            GridRow::Photos { indices, .. } => Some(indices.start),
            GridRow::Header { .. } | GridRow::Tracks { .. } => None,
        })
    }

    /// Month of the part of the grid at `y`, or "Unknown date" there, with
    /// how many photos it has.
    fn section_at(&self, y: f32) -> Option<(String, usize)> {
        let at = self.months.partition_point(|mark| mark.y <= y);
        let month = self.months.get(at.saturating_sub(1))?;
        let undated = self
            .undated
            .filter(|(top, _)| *top <= y && (at == 0 || month.y < *top));
        Some(match undated {
            Some((_, count)) => (tr("Unknown date").to_string(), count),
            None => (format_month(month.year, month.month), month.count),
        })
    }

    /// Title of the day heading the row at the top of a view at `top` sits
    /// under, and where to draw it pinned there: at `top`, or higher while
    /// the next heading pushes it out. `None` while that heading is itself
    /// in full view, or when sorted by name.
    fn pinned_heading(&self, top: f32) -> Option<(&str, f32)> {
        let at = self.rows.partition_point(|row| Self::row_y(row) <= top);
        let (index, title, y) =
            self.rows[..at]
                .iter()
                .enumerate()
                .rev()
                .find_map(|(index, row)| match row {
                    GridRow::Header { title, y, .. } => Some((index, title.as_str(), *y)),
                    GridRow::Photos { .. } | GridRow::Tracks { .. } => None,
                })?;
        if y >= top {
            return None;
        }
        let next = self.rows[index + 1..].iter().find_map(|row| match row {
            GridRow::Header { y, .. } => Some(*y),
            GridRow::Photos { .. } | GridRow::Tracks { .. } => None,
        });
        let push = next.map_or(0.0, |next| (next - (top + HEADER_H)).min(0.0));
        Some((title, top + push))
    }

    fn photo_y(&self, index: usize) -> Option<f32> {
        let at = self.rows.partition_point(|row| match row {
            GridRow::Header { first, .. } => *first <= index,
            GridRow::Photos { indices, .. } => indices.end <= index,
            GridRow::Tracks { .. } => true,
        });
        match self.rows.get(at)? {
            GridRow::Photos { indices, y, .. } if indices.contains(&index) => Some(*y),
            _ => None,
        }
    }
}

impl PicassoApp {
    pub(super) fn library_ui(&mut self, ui: &mut egui::Ui) {
        if self.story_shown() {
            self.story_ui(ui);
            return;
        }
        self.apply_stack_toggle();
        self.library_toolbar(ui);
        ui.add_space(4.0);
        if self.nav == Nav::Places {
            self.places_ui(ui);
            return;
        }
        if self.nav == Nav::TravelMap {
            self.travel_ui(ui);
            return;
        }
        if self.nav == Nav::Trips {
            self.trips_page(ui);
            return;
        }
        if let Nav::Trip(trip_id) = self.nav {
            if self.trip_stories.contains(&trip_id) {
                self.stories_page(ui, trip_id);
                return;
            }
        }
        let tracks = self.view_tracks();
        if self.photos.is_empty() && tracks.is_empty() {
            if self.loading {
                ui.vertical_centered(|ui| {
                    ui.add_space(120.0);
                    theme::spinner(ui, 28.0);
                });
            } else {
                self.empty_library(ui);
            }
            return;
        }
        if self.nav == Nav::Statistics {
            self.stats_ui(ui);
            return;
        }
        let full = ui.available_rect_before_wrap();
        let strip_w = if !self.sort.by_date() { 0.0 } else { STRIP_W };
        let grid_rect = Rect::from_min_max(full.min, Pos2::new(full.max.x - strip_w, full.max.y));
        // The date strip, which scrolls the grid itself, needs a photo with a
        // date to mark. Without it the grid shows its own bar, floating at its
        // right edge: the rows end short of it, so it takes no clicks meant
        // for the photos in the last column. Decided before the layout, which
        // is made to the width this leaves.
        let scrubber = strip_w > 0.0
            && self
                .photos
                .iter()
                .any(|photo| day_key(photo.taken_at).is_some());
        let bar_room = if scrubber {
            0.0
        } else {
            let bar = egui::style::ScrollStyle::floating();
            bar.bar_width + bar.bar_outer_margin
        };
        self.zoom_thumbs(ui, grid_rect);
        self.ensure_layout(grid_rect.width() - bar_room, tracks.len());
        let layout = Rc::clone(&self.layout.as_ref().unwrap().layout);
        self.grid_cols = layout.cols;
        let pending = self
            .scroll_to
            .and_then(|id| self.index_of(id))
            .and_then(|index| layout.photo_y(index))
            .map(|y| y - HEADER_H)
            .or(self.jump_to);
        self.scroll_to = None;
        self.jump_to = None;
        // Named, so the viewer's filmstrip in the same panel keeps its own
        // scroll position and the grid is where it was after the viewer.
        let mut area = egui::ScrollArea::vertical()
            .id_salt("library-grid")
            .auto_shrink([false, false]);
        // A scroll bar beside the date strip would only repeat it.
        if scrubber {
            area = area.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        }
        if let Some(y) = pending {
            area = area.vertical_scroll_offset(y.max(0.0));
        }
        let mut grid = ui.new_child(egui::UiBuilder::new().max_rect(grid_rect));
        // The thin floating bar, not the solid one: `bar_room` above and the
        // date bubble in `scroll_hint` are both measured from it.
        theme::floating_scroll_bar(&mut grid);
        let output = area.show_viewport(&mut grid, |ui, viewport| {
            ui.set_height(layout.height);
            let first = layout.rows.partition_point(|row| {
                GridLayout::row_y(row) + GridLayout::row_height(row) < viewport.min.y
            });
            let last = layout
                .rows
                .partition_point(|row| GridLayout::row_y(row) < viewport.max.y + 40.0)
                .min(layout.rows.len());
            let origin = ui.min_rect().min;
            for row in &layout.rows[first..last] {
                match row {
                    GridRow::Header { title, y, .. } => {
                        ui.painter().text(
                            origin + Vec2::new(PAD, *y + HEADER_H - 12.0),
                            Align2::LEFT_BOTTOM,
                            title,
                            theme::font(15.0),
                            theme::text(),
                        );
                    }
                    GridRow::Photos { indices, y, h: _ } => {
                        let thumb = layout.tile;
                        let label_h = if layout.labels { LABEL_H } else { 0.0 };
                        for (col, index) in indices.clone().enumerate() {
                            let rect = Rect::from_min_size(
                                origin + Vec2::new(PAD + col as f32 * (thumb + layout.gap), *y),
                                Vec2::new(thumb, thumb + label_h),
                            );
                            self.photo_cell(ui, index, rect, layout.labels);
                        }
                    }
                    GridRow::Tracks { indices, y, h: _ } => {
                        let thumb = layout.tile;
                        let label_h = if layout.labels { LABEL_H } else { 0.0 };
                        for (col, index) in indices.clone().enumerate() {
                            let rect = Rect::from_min_size(
                                origin + Vec2::new(PAD + col as f32 * (thumb + layout.gap), *y),
                                Vec2::new(thumb, thumb + label_h),
                            );
                            self.track_cell(ui, tracks[index], rect, layout.labels);
                        }
                    }
                }
            }
            // Asked for after the visible cells, so those are decoded first.
            let ahead = viewport.height();
            let above = layout.rows.partition_point(|row| {
                GridLayout::row_y(row) + GridLayout::row_height(row) < viewport.min.y - ahead / 2.0
            });
            let below = layout
                .rows
                .partition_point(|row| GridLayout::row_y(row) < viewport.max.y + ahead)
                .max(last);
            for row in layout.rows[last..below]
                .iter()
                .chain(&layout.rows[above.min(first)..first])
            {
                if let GridRow::Photos { indices, .. } = row {
                    for index in indices.clone() {
                        if let Some(photo) = self.photos.get(index) {
                            let (id, path) = (photo.id, photo.path.clone());
                            self.ensure_thumb(id, &path);
                        }
                    }
                }
            }
        });
        // Drawn over the scroll area rather than in it, so the fade egui
        // paints along its top edge doesn't wash the heading out.
        let view = output.inner_rect;
        if let Some((title, y)) = layout.pinned_heading(output.state.clamped_offset().y) {
            let top = view.top() + y - output.state.clamped_offset().y;
            // Short of the bar, which it would otherwise paint over.
            let band = Rect::from_min_max(
                Pos2::new(view.left(), top),
                Pos2::new(view.right() - bar_room, top + HEADER_H),
            );
            grid.interact(band, egui::Id::unique("pinned-heading"), Sense::click());
            let painter = grid.painter().with_clip_rect(view);
            painter.rect_filled(band, 0, theme::bg());
            painter.line_segment(
                [band.left_bottom(), band.right_bottom()],
                egui::Stroke::new(1.0, theme::hairline()),
            );
            painter.text(
                Pos2::new(view.left() + PAD, band.bottom() - 12.0),
                Align2::LEFT_BOTTOM,
                title,
                theme::font(15.0),
                theme::text(),
            );
        }
        ui.advance_cursor_after_rect(full);
        // The Library as a new window opens it, so the next start can come
        // back to the same photos.
        if self.nav == Nav::Library
            && self.search.is_empty()
            && self.sort == Sort::DateNewest
            && !self.loading
        {
            let top = layout.first_visible(output.state.clamped_offset().y);
            self.library_top = top
                .and_then(|index| self.photos.get(index))
                .map(|photo| photo.id);
        }
        self.scroll_hint(&grid, &layout, &output);
        if scrubber {
            let strip = Rect::from_min_max(Pos2::new(grid_rect.max.x, full.min.y), full.max);
            self.date_strip(
                ui,
                strip,
                &layout,
                output.state.clamped_offset().y,
                output.inner_rect.height(),
            );
        }
    }

    /// Ctrl or Command with the mouse wheel, or a trackpad pinch, over the
    /// grid makes the thumbnails larger or smaller, as the slider does. The
    /// size is saved once the gesture rests.
    fn zoom_thumbs(&mut self, ui: &egui::Ui, grid_rect: Rect) {
        let zoom = ui.input(|input| {
            let over = input
                .pointer
                .hover_pos()
                .is_some_and(|pos| grid_rect.contains(pos));
            if over {
                input.zoom_delta()
            } else {
                1.0
            }
        });
        if (zoom - 1.0).abs() > f32::EPSILON {
            self.thumb_size = (self.thumb_size * zoom).clamp(super::MIN_THUMB, super::MAX_THUMB);
            self.thumb_size_due = Some(std::time::Instant::now() + THUMB_SAVE_DELAY);
        }
        if let Some(due) = self.thumb_size_due {
            let left = due.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                self.thumb_size_due = None;
                self.config.set("thumb_size", self.thumb_size.round());
            } else {
                ui.ctx().request_repaint_after(left);
            }
        }
    }

    /// Timeline of the library beside the grid, top to bottom as the grid
    /// is. Years sit where their photos are, months are ticks, and a bar
    /// marks the part in view. Pointing at it names the month there; a click
    /// goes to that month and dragging scrubs through the library. For a
    /// moment after scrolling it names the month in view.
    fn date_strip(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        layout: &GridLayout,
        offset: f32,
        view_h: f32,
    ) {
        let marks = &layout.months;
        let track = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + STRIP_PAD),
            Pos2::new(rect.right(), rect.bottom() - STRIP_PAD),
        );
        if marks.is_empty() || track.height() < 4.0 * YEAR_GAP {
            return;
        }
        let total = layout.height.max(1.0);
        let to_strip = |y: f32| track.top() + (y / total).clamp(0.0, 1.0) * track.height();
        let to_grid = |y: f32| ((y - track.top()) / track.height()).clamp(0.0, 1.0) * total;
        let line_x = track.right() - 12.0;

        let current = marks
            .partition_point(|mark| mark.y <= offset + HEADER_H)
            .saturating_sub(1);
        let year_now = marks[current].year;
        let mut years: Vec<(i32, f32)> = Vec::new();
        for mark in marks {
            if years.last().is_none_or(|(year, _)| *year != mark.year) {
                years.push((mark.year, mark.y));
            }
        }
        // The year in view is always labelled; others only where they don't
        // crowd a label already placed.
        let mut labels: Vec<(i32, f32, f32)> = Vec::new();
        let by_priority = years
            .iter()
            .filter(|(year, _)| *year == year_now)
            .chain(years.iter().filter(|(year, _)| *year != year_now));
        for &(year, top) in by_priority {
            let at = to_strip(top);
            if labels
                .iter()
                .all(|(_, other, _)| (other - at).abs() >= YEAR_GAP)
            {
                labels.push((year, at, top));
            }
        }

        let ctx = ui.ctx().clone();
        let scrollable = total > view_h;
        let max_offset = (total - view_h).max(0.0);
        let (handle_top, handle_bottom) = (to_strip(offset), to_strip(offset + view_h));
        let grow = ((HANDLE_MIN - (handle_bottom - handle_top)) / 2.0).max(0.0);
        let handle_span = (handle_top - grow)..=(handle_bottom + grow);

        let response = ui.interact(
            rect,
            egui::Id::unique("date-strip"),
            Sense::click_and_drag(),
        );
        response.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::Role::Slider, true, tr("Timeline"));
            info.current_text_value =
                Some(crate::types::format_month(year_now, marks[current].month));
            info
        });
        if response.drag_started() {
            let origin = ui
                .input(|input| input.pointer.press_origin())
                .map(|pos| pos.y);
            self.strip_glide = None;
            self.strip_grab = origin
                .filter(|y| scrollable && handle_span.contains(y))
                .map(|y| y - handle_top);
        }
        if !response.dragged() {
            self.strip_grab = None;
        }
        let active = response.dragged() || response.is_pointer_button_down_on();
        let pointer_y = if active {
            ui.input(|input| input.pointer.latest_pos())
                .map(|pos| pos.y.clamp(track.top(), track.bottom()))
        } else {
            response.hover_pos().map(|pos| pos.y)
        };
        let over_handle = scrollable && pointer_y.is_some_and(|y| handle_span.contains(&y));
        let cursor = if self.strip_grab.is_some() {
            egui::CursorIcon::Grabbing
        } else if over_handle {
            egui::CursorIcon::Grab
        } else {
            egui::CursorIcon::PointingHand
        };
        let response = response.on_hover_cursor(cursor);

        // Where the pointer leads: dragging the handle keeps the spot it was
        // taken by under the pointer; elsewhere a year label leads to the
        // start of its year rather than to whatever month the exact pixel
        // under it falls in.
        let target = pointer_y.map(|y| match self.strip_grab {
            Some(grab) => to_grid(y - grab) + HEADER_H,
            None => labels
                .iter()
                .find(|(_, at, _)| (at - y).abs() < YEAR_GAP / 2.0)
                .map_or_else(|| to_grid(y), |(_, _, top)| *top),
        });
        if let Some(target) = target {
            if response.dragged() {
                self.jump_to = Some((target - HEADER_H).clamp(0.0, max_offset));
            } else if response.clicked() {
                let at = marks
                    .partition_point(|mark| mark.y <= target)
                    .saturating_sub(1);
                let to = (marks[at].y - 8.0).clamp(0.0, max_offset);
                self.strip_glide = Some((offset, to, Instant::now()));
            }
        }
        if let Some((from, to, start)) = self.strip_glide {
            let wheel = ui.input(|input| input.smooth_scroll_delta.y != 0.0);
            let t = (start.elapsed().as_secs_f32() / STRIP_GLIDE).min(1.0);
            if wheel {
                self.strip_glide = None;
            } else {
                let eased = 1.0 - (1.0 - t).powi(3);
                self.jump_to = Some(from + (to - from) * eased);
                if t >= 1.0 {
                    self.strip_glide = None;
                }
                ctx.request_repaint();
            }
        }

        if (offset - self.strip_offset).abs() > 0.5 {
            self.strip_offset = offset;
            self.strip_moved_at = Some(Instant::now());
        }
        let hot = ctx.animate_bool_with_time(
            egui::Id::unique("date-strip-hot"),
            response.hovered() || active,
            STRIP_WAKE,
        );
        let awake = ctx.animate_bool_with_time(
            egui::Id::unique("date-strip-awake"),
            response.hovered() || active || self.strip_moved_at.is_some(),
            STRIP_WAKE,
        );

        let painter = ui.painter_at(rect);
        if hot > 0.0 {
            painter.rect_filled(
                rect.shrink2(Vec2::new(4.0, 2.0)),
                10,
                theme::overlay((10.0 * hot) as u8),
            );
        }
        painter.line_segment(
            [
                Pos2::new(line_x, track.top()),
                Pos2::new(line_x, track.bottom()),
            ],
            egui::Stroke::new(1.0, theme::hairline().gamma_multiply(0.8 + 0.2 * awake)),
        );
        let (month_tick, year_tick) = (
            theme::muted().gamma_multiply(0.35 + 0.25 * awake),
            theme::muted().gamma_multiply(0.7 + 0.3 * awake),
        );
        for (index, mark) in marks.iter().enumerate() {
            let new_year = index == 0 || marks[index - 1].year != mark.year;
            let (half, color) = if new_year {
                (4.0 + hot, year_tick)
            } else {
                (2.0 + hot, month_tick)
            };
            let y = to_strip(mark.y);
            painter.line_segment(
                [Pos2::new(line_x - half, y), Pos2::new(line_x + half, y)],
                egui::Stroke::new(1.0, color),
            );
        }
        for &(year, at, _) in &labels {
            let (size, color) = if year == year_now {
                (12.5, theme::accent())
            } else {
                (11.5, theme::muted().gamma_multiply(0.8 + 0.2 * awake))
            };
            painter.text(
                Pos2::new(line_x - 10.0, at),
                Align2::RIGHT_CENTER,
                year.to_string(),
                FontId::proportional(size),
                color,
            );
        }
        if let (Some(y), false) = (pointer_y, self.strip_grab.is_some() || over_handle) {
            painter.line_segment(
                [Pos2::new(rect.left() + 8.0, y), Pos2::new(line_x + 6.0, y)],
                egui::Stroke::new(1.0, theme::text().gamma_multiply(0.3 * hot)),
            );
        }
        if scrollable {
            let half_w = 2.0 + 1.5 * hot;
            let handle = Rect::from_min_max(
                Pos2::new(line_x - half_w, (handle_top - grow).max(track.top())),
                Pos2::new(line_x + half_w, (handle_bottom + grow).min(track.bottom())),
            );
            if self.strip_grab.is_some() {
                painter.rect_filled(
                    handle.expand(3.0),
                    theme::RADIUS,
                    theme::accent().gamma_multiply(0.2),
                );
            }
            painter.rect_filled(
                handle,
                half_w,
                theme::accent().gamma_multiply(0.75 + 0.25 * awake),
            );
        }

        let tip_x = rect.left() + 2.0;
        if let (Some(y), Some(target)) = (pointer_y, target) {
            if let Some((title, count)) = layout.section_at(target) {
                paint_date_bubble(
                    &ctx,
                    title,
                    Some(super::photo_count(count)),
                    Pos2::new(tip_x, y),
                    rect,
                    1.0,
                );
            }
        } else if let Some(at) = self.strip_moved_at {
            let alpha = 1.0
                - ((at.elapsed().as_secs_f32() - STRIP_HINT_HOLD) / SCROLL_HINT_FADE)
                    .clamp(0.0, 1.0);
            if alpha <= 0.0 {
                self.strip_moved_at = None;
            } else if let Some((title, count)) = layout.section_at(offset + HEADER_H) {
                ctx.request_repaint();
                let y = (handle_top + handle_bottom) / 2.0;
                paint_date_bubble(
                    &ctx,
                    title,
                    Some(super::photo_count(count)),
                    Pos2::new(tip_x, y),
                    rect,
                    alpha,
                );
            }
        }
    }

    /// Bubble beside the scroll bar handle while it is dragged, naming the
    /// part of the library in view. It fades out after the drag ends.
    fn scroll_hint(
        &mut self,
        ui: &egui::Ui,
        layout: &GridLayout,
        output: &egui::scroll_area::ScrollAreaOutput<()>,
    ) {
        let ctx = ui.ctx();
        if ctx.is_being_dragged(output.id.with(1)) {
            self.scroll_hint_at = Some(Instant::now());
        }
        let Some(at) = self.scroll_hint_at else {
            return;
        };
        let alpha = 1.0 - (at.elapsed().as_secs_f32() / SCROLL_HINT_FADE).clamp(0.0, 1.0);
        if alpha <= 0.0 {
            self.scroll_hint_at = None;
            return;
        }
        ctx.request_repaint();
        let view = output.inner_rect;
        let content = output.content_size.y;
        if content <= view.height() {
            return;
        }
        let offset = output.state.clamped_offset().y;
        let Some(text) = layout.position_label(&self.photos, self.label_order(), offset) else {
            return;
        };

        // The handle as egui places it, so the bubble follows the pointer.
        let style = &ui.spacing().scroll;
        let handle = (view.height() * view.height() / content).max(style.handle_min_length);
        let progress = offset / (content - view.height());
        let handle_y =
            view.top() + handle / 2.0 + progress.clamp(0.0, 1.0) * (view.height() - handle);
        let bar_left = view.right() - style.bar_outer_margin - style.bar_width;
        paint_date_bubble(
            ctx,
            text,
            None,
            Pos2::new(bar_left - 4.0, handle_y),
            view,
            alpha,
        );
    }

    /// The order the scroll bar labels the photos by. A Trip's Day, or its
    /// photos on some dates, keep their own order whatever the sort list
    /// says, so there only the file name means anything.
    fn label_order(&self) -> Sort {
        label_order(&self.nav, &self.trip_filter, self.sort)
    }

    fn ensure_layout(&mut self, width: f32, tracks: usize) {
        let width_key = width.round() as i32;
        let thumb_key = self.thumb_size.round() as i32;
        let stale = self.layout.as_ref().is_none_or(|cache| {
            cache.epoch != self.view_epoch
                || cache.width != width_key
                || cache.sort != self.sort
                || cache.thumb != thumb_key
                || cache.tracks != tracks
        });
        if stale {
            self.layout = Some(CachedLayout {
                epoch: self.view_epoch,
                width: width_key,
                sort: self.sort,
                thumb: thumb_key,
                tracks,
                layout: Rc::new(build_layout(
                    &self.photos,
                    tracks,
                    self.sort,
                    width,
                    self.thumb_size,
                )),
            });
        }
    }

    /// The GPS tracks of the folder in view, as positions in `self.tracks`,
    /// in the order of the sort. Other views show none, and neither does
    /// the edited-only filter.
    pub(super) fn view_tracks(&self) -> Vec<usize> {
        if self.edited_only || self.media_kind == crate::types::MediaKind::Videos {
            return Vec::new();
        }
        let words: Vec<String> = self
            .search
            .split_whitespace()
            .map(str::to_lowercase)
            .collect();
        let mut found: Vec<usize> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, track)| match &self.nav {
                Nav::Folder(id) => track.folder_id == *id,
                Nav::Dir(dir) => std::path::Path::new(&track.path).starts_with(dir),
                _ => false,
            })
            .filter(|(_, track)| {
                let text = format!("{} {}", track.name, folder_label(&track.path)).to_lowercase();
                words.iter().all(|word| {
                    match word.strip_prefix('-').filter(|rest| !rest.is_empty()) {
                        Some(rest) => !text.contains(rest),
                        None => text.contains(word.as_str()),
                    }
                })
            })
            .map(|(index, _)| index)
            .collect();
        let start = |index: &usize| self.tracks[*index].time_span.map(|(start, _)| start);
        match self.sort {
            Sort::DateNewest => found.sort_by_key(|index| std::cmp::Reverse(start(index))),
            Sort::DateOldest => found.sort_by_key(start),
            // Tracks have no size or file time of their own in the catalog,
            // so the other orders list them by name.
            Sort::Name
            | Sort::SizeLargest
            | Sort::SizeSmallest
            | Sort::ModifiedNewest
            | Sort::ModifiedOldest
            | Sort::Type => {
                found.sort_by_key(|index| folder_label(&self.tracks[*index].path).to_lowercase())
            }
        }
        found
    }

    fn track_cell(&mut self, ui: &mut egui::Ui, index: usize, rect: Rect, labeled: bool) {
        let Some(track) = self.tracks.get(index) else {
            return;
        };
        let bounds = track.bounds;
        let thumb = rect.width();
        let image_rect = Rect::from_min_size(rect.min, Vec2::splat(thumb));
        let response = ui
            .interact(rect, egui::Id::unique(("track", track.id)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let painter = ui.painter();
        if response.hovered() {
            painter.add(theme::card_shadow().as_shape(image_rect, THUMB_RADIUS));
        }
        painter.rect_filled(image_rect, THUMB_RADIUS, super::places::map_backdrop());
        let map_painter = painter.with_clip_rect(image_rect.intersect(painter.clip_rect()));
        let mut badge_bottom = image_rect.bottom();
        if !bounds.is_empty() {
            let [width, height] = bounds.size();
            let room = f64::from(thumb) * 0.72;
            let fit = room / width.max(height).max(1e-12);
            let zoom = fit.log2().floor().clamp(0.0, 16.0) as u8;
            let scale = f64::from(1u32 << zoom);
            let tile_scale = (fit / scale).min(1.0);
            let [x, y] = bounds.center();
            let (lat, lon) = crate::geo::world_to_latlon(x, y, 0);
            let view = super::places::MapView {
                lat,
                lon,
                zoom,
                pan: Vec2::ZERO,
            };
            self.paint_preview_tiles(&map_painter, image_rect, view, tile_scale);
            super::track_editor::paint_track_shape(
                &map_painter,
                image_rect.center(),
                &self.tracks[index].segments,
                [x, y],
                scale * tile_scale,
            );
            badge_bottom = self.paint_map_credit(&map_painter, image_rect, 9.0).top();
        }
        painter.rect_stroke(
            image_rect,
            THUMB_RADIUS,
            egui::Stroke::new(1.0, Color32::from_black_alpha(18)),
            egui::StrokeKind::Inside,
        );
        let track = &self.tracks[index];
        let pill = |text: String, left_top: Pos2| {
            let galley = painter.layout_no_wrap(text, theme::font(10.5), WHITE);
            let back = Rect::from_min_size(left_top, galley.size() + Vec2::new(10.0, 4.0));
            painter.rect_filled(
                back,
                theme::pill_radius(back),
                Color32::from_black_alpha(150),
            );
            painter.galley(back.min + Vec2::new(5.0, 2.0), galley, WHITE);
        };
        pill(
            super::track_editor::format_badge(&track.path),
            image_rect.left_top() + Vec2::new(6.0, 6.0),
        );
        pill(
            crate::track::format_distance(track.meters),
            Pos2::new(image_rect.left() + 6.0, badge_bottom - 22.0),
        );
        let file = folder_label(&track.path);
        if labeled {
            painter.text(
                Pos2::new(image_rect.center().x, image_rect.bottom() + 5.0),
                Align2::CENTER_TOP,
                elide(&file, ((thumb / 7.0) as usize).max(8)),
                theme::font(11.5),
                theme::muted(),
            );
        }
        let path = track.path.clone();
        let response =
            response.on_hover_ui(|ui| super::places::track_tooltip(ui, &self.tracks[index]));
        if response.clicked() {
            self.open_track(&path, ui.ctx());
        }
        response.context_menu(|ui| {
            if ui.button(tr("Edit track")).clicked() {
                self.open_track(&path, ui.ctx());
                ui.close();
            }
            if ui.button(tr("Show on map")).clicked() {
                self.show_track_on_map(bounds, ui.ctx());
                ui.close();
            }
            if ui.button(tr("Show in folder")).clicked() {
                crate::shell::reveal(&path);
                ui.close();
            }
        });
    }

    /// Opens Places with the tracks shown, framed on `bounds`.
    pub(super) fn show_track_on_map(&mut self, bounds: crate::track::Bounds, ctx: &egui::Context) {
        self.show_tracks = true;
        self.config.set("map_tracks", true);
        self.open_places_to_show();
        self.frame_after_load = false;
        if self.map_size.x < 1.0 {
            self.map_size = ctx.content_rect().size() * 0.6;
        }
        self.frame_bounds(bounds);
    }

    fn library_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            // The title and the smaller count as one line of text, so the
            // count sits on the title's baseline.
            let mut title = egui::text::LayoutJob::default();
            title.append(&self.view_title(), 0.0, egui::TextFormat::simple(theme::font(22.0), theme::text()));
            let mut count = self.view_count_label();
            let tracks = self.view_tracks().len();
            if tracks > 0 {
                count = format!("{count} · {}", trf(if tracks == 1 { "{} track" } else { "{} tracks" }, &[&tracks]));
            }
            // The Trips page lists trips, not photos; its cards have the counts.
            if !matches!(self.nav, Nav::Trips) {
                let small = egui::TextFormat { valign: egui::Align::BOTTOM, ..egui::TextFormat::simple(theme::font(13.0), theme::muted()) };
                title.append(&count, 8.0, small);
            }
            ui.label(title);
            if self.loading {
                theme::spinner(ui, 13.0);
            }
            if matches!(self.nav, Nav::Statistics | Nav::TravelMap | Nav::Trips) {
                return;
            }
            theme::end_actions(ui, "library-toolbar", |ui| {
                if !self.selection.is_empty() {
                    self.trip_menu(ui);
                    if matches!(self.nav, Nav::Trip(_)) {
                        self.add_to_story_menu(ui);
                        self.arrange_menu(ui);
                        self.day_menu(ui);
                    }
                    let count = self.selection.len();
                    if matches!(self.nav, Nav::Trip(_)) {
                        let remove = ui.button(tr("Remove from Trip"));
                        let scope = trf("Take the {} selected photos out of the trip, with their days. They stay in your library and in any story that uses them.", &[&count]);
                        if remove.on_hover_text(scope).clicked() {
                            self.remove_selection_from_trip();
                        }
                    }
                    self.album_menu(ui);
                    if matches!(self.nav, Nav::Album(_)) {
                        let remove = theme::icon_button(ui, theme::Icon::RemoveFromAlbum, true, false);
                        if remove.on_hover_text(trf("Take the {} selected photos out of the album. They stay in your library.", &[&count])).clicked() {
                            self.remove_selection_from_album();
                        }
                    }
                    let rotate = theme::icon_button(ui, theme::Icon::RotateLeft, true, false);
                    if rotate.on_hover_text(tr("Rotate counterclockwise (Ctrl+[)")).clicked() {
                        self.rotate_current(-90);
                    }
                    let rotate = theme::icon_button(ui, theme::Icon::RotateRight, true, false);
                    if rotate.on_hover_text(tr("Rotate clockwise (Ctrl+])")).clicked() {
                        self.rotate_current(90);
                    }
                    let starred = self.primary_starred();
                    let star = theme::symbol(if starred { "★" } else { "☆" }).color(if starred { theme::star() } else { theme::text() });
                    if theme::named(ui.button(star), tr(if starred { "Unstar" } else { "Star" })).clicked() {
                        self.toggle_star_selection();
                    }
                    ui.add(egui::Separator::default().vertical().spacing(10.0));
                }
                if theme::named(ui.button(egui::RichText::new("★").color(theme::star())), tr("Select starred photos")).clicked() {
                    self.select_starred();
                }
                let mut sort = self.sort;
                let shown = sort_name(sort);
                // The orders used most are in the list itself, the rest in a
                // submenu below them.
                let picker = egui::ComboBox::from_id_salt("sort").selected_text(shown).show_ui(ui, |ui| {
                    for choice in COMMON_SORTS {
                        ui.selectable_value(&mut sort, choice, sort_name(choice));
                    }
                    ui.separator();
                    let more = !COMMON_SORTS.contains(&sort);
                    let submenu = ui.menu_button(tr("More sorts"), |ui| {
                        for choice in MORE_SORTS {
                            ui.selectable_value(&mut sort, choice, sort_name(choice));
                        }
                    });
                    // Lit like a chosen item while one of its orders is.
                    if more {
                        submenu.response.highlight();
                    }
                });
                theme::name_picker(&picker.response, shown, shown.to_owned());
                if sort != self.sort {
                    self.sort = sort;
                    self.reload_view();
                }
            });
        });
        self.trip_header(ui);
        if let Some(id) = self.temporary_folder_in_view() {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(tr(
                        "This folder was opened from outside your library and leaves it when Picasso quits.",
                    ))
                    .size(theme::px(13.0))
                    .color(theme::muted()),
                );
                if ui.button(tr("Keep in library")).clicked() {
                    self.keep_temporary_folder(id);
                }
            });
        }
        let stories_tab = matches!(self.nav, Nav::Trip(id) if self.trip_stories.contains(&id));
        if !matches!(self.nav, Nav::Statistics | Nav::TravelMap | Nav::Trips) && !stories_tab {
            ui.horizontal_wrapped(|ui| {
                if theme::checkbox(ui, &mut self.edited_only, tr("Edited only")).changed() {
                    self.reload_view();
                }
                ui.add_space(12.0);
                ui.label(
                    egui::RichText::new(tr("Show"))
                        .size(theme::px(13.0))
                        .color(theme::muted()),
                );
                let mut kind = self.media_kind;
                for choice in crate::types::MediaKind::ALL {
                    let available = media_kind_shown(choice, &self.shown_file_types);
                    let chosen = kind == choice;
                    // Added straight into the wrapping row: a child Ui here
                    // wraps on its own and leaves a tall gap.
                    let response = ui.add_enabled(
                        available,
                        egui::Button::selectable(chosen, tr(choice.label())),
                    );
                    if !available {
                        let tip = match choice {
                            crate::types::MediaKind::Photos => {
                                tr("Photos are hidden in Settings → File types.")
                            }
                            crate::types::MediaKind::Videos => {
                                tr("Videos are hidden in Settings → File types.")
                            }
                            crate::types::MediaKind::All => tr("Show"),
                        };
                        response.clone().on_disabled_hover_text(tip);
                    }
                    if response.clicked() {
                        kind = choice;
                    }
                }
                if kind != self.media_kind {
                    self.media_kind = kind;
                    self.reload_view();
                }
                if super::stacks::shown_for(&self.nav) {
                    ui.add_space(12.0);
                    self.stack_controls(ui);
                }
            });
        }
        ui.add_space(6.0);
    }

    fn album_menu(&mut self, ui: &mut egui::Ui) {
        let albums: Vec<(i64, String)> =
            self.albums.iter().map(|a| (a.id, a.name.clone())).collect();
        let mut create = false;
        let mut add: Option<i64> = None;
        let button = theme::icon_button(ui, theme::Icon::AddToAlbum, true, false);
        let popup = egui::Popup::menu(&button).show(|ui| {
            for (id, name) in &albums {
                if ui.selectable_label(false, name).clicked() {
                    add = Some(*id);
                }
            }
            if !albums.is_empty() {
                ui.separator();
            }
            if ui.button(tr("New album…")).clicked() {
                create = true;
            }
        });
        if popup.is_none() {
            button.on_hover_text(tr("Add to Album"));
        }
        if let Some(id) = add {
            let photos: Vec<i64> = self.selection.iter().copied().collect();
            self.db.add_to_album(id, &photos);
            self.albums = self.db.albums();
            self.activity = trf("Added {} to album", &[&photos.len()]);
        }
        if create {
            self.modal = super::Modal::NewAlbum {
                name: String::new(),
                error: String::new(),
            };
        }
    }

    fn photo_cell(&mut self, ui: &mut egui::Ui, index: usize, rect: Rect, labeled: bool) {
        let Some(photo) = self.photos.get(index).cloned() else {
            return;
        };
        self.ensure_thumb(photo.id, &photo.path);
        let selected = self.selection.contains(&photo.id);
        let thumb = rect.width();
        let image_rect = Rect::from_min_size(rect.min, Vec2::splat(thumb));
        // Where the system can take it, a photo dragged out of the grid goes
        // to another app as its file.
        let sense = if super::drag_out::SUPPORTED {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let response = ui
            .interact(rect, egui::Id::unique(("photo", photo.id)), sense)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.drag_started_by(egui::PointerButton::Primary) {
            let ids = if self.selection.contains(&photo.id) {
                self.selection_in_order()
            } else {
                vec![photo.id]
            };
            self.drag_out(ids);
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, &photo.filename)
        });
        if self.focus_photo == Some(photo.id) {
            self.focus_photo = None;
            response.request_focus();
        }
        if response.has_focus() {
            self.photo_focus = Some((response.id, photo.id));
            let arrows = egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, arrows));
        }
        let painter = ui.painter();
        if response.hovered() {
            painter.add(theme::card_shadow().as_shape(image_rect, THUMB_RADIUS));
        }
        painter.rect_filled(image_rect, THUMB_RADIUS, theme::placeholder());
        if let Some((texture, w, h)) = self.thumb_texture(photo.id) {
            theme::paint_image_rounded(
                ui.painter(),
                &texture,
                image_rect,
                theme::cover_uv(w, h),
                photo.rotation,
                THUMB_RADIUS as f32,
            );
            let held = ui.input(|input| input.pointer.any_down());
            self.sharpen_thumb(
                photo.id,
                &photo.path,
                thumb * ui.ctx().pixels_per_point(),
                held,
            );
        }
        let painter = ui.painter();
        if !labeled && response.hovered() {
            theme::paint_bottom_fade(painter, image_rect, THUMB_RADIUS as f32, 44.0, 150);
        }
        let stroke = if selected {
            egui::Stroke::new(3.0, theme::button())
        } else {
            egui::Stroke::new(1.0, Color32::from_black_alpha(18))
        };
        painter.rect_stroke(image_rect, THUMB_RADIUS, stroke, egui::StrokeKind::Inside);
        let check_rect =
            Rect::from_center_size(image_rect.left_top() + Vec2::splat(15.0), Vec2::splat(24.0));
        let over_check = |pos: Option<Pos2>| pos.is_some_and(|pos| check_rect.contains(pos));
        if !selected && (response.hovered() || self.selection.len() > 1) {
            let center = check_rect.center();
            let ring = if over_check(response.hover_pos()) {
                WHITE
            } else {
                WHITE.gamma_multiply(0.85)
            };
            painter.circle_filled(
                center,
                9.0,
                Color32::from_black_alpha(if over_check(response.hover_pos()) {
                    90
                } else {
                    50
                }),
            );
            painter.circle_stroke(center, 9.0, egui::Stroke::new(1.6, ring));
        }
        if selected {
            let center = check_rect.center();
            painter.circle_filled(center, 9.0, theme::button());
            painter.circle_stroke(center, 9.0, egui::Stroke::new(2.0, WHITE));
            painter.add(egui::Shape::line(
                vec![
                    center + Vec2::new(-4.0, 0.0),
                    center + Vec2::new(-1.0, 3.0),
                    center + Vec2::new(4.0, -3.0),
                ],
                egui::Stroke::new(2.0, WHITE),
            ));
        }
        if photo.starred {
            let center = image_rect.right_bottom() + Vec2::new(-14.0, -14.0);
            painter.circle_filled(center, 11.0, Color32::from_black_alpha(110));
            painter.text(
                center,
                Align2::CENTER_CENTER,
                "★",
                theme::font(14.0),
                theme::star(),
            );
        }
        if photo.is_video() {
            super::viewer::paint_play_button(
                painter,
                image_rect.center(),
                (thumb * 0.14).clamp(14.0, 24.0),
            );
            if photo.duration > 0.0 {
                let galley = painter.layout_no_wrap(
                    crate::types::format_duration(photo.duration),
                    theme::font(11.0),
                    WHITE,
                );
                let pill = Rect::from_min_size(
                    image_rect.right_top() + Vec2::new(-galley.size().x - 14.0, 6.0),
                    galley.size() + Vec2::new(10.0, 4.0),
                );
                painter.rect_filled(
                    pill,
                    theme::pill_radius(pill),
                    Color32::from_black_alpha(150),
                );
                painter.galley(pill.min + Vec2::new(5.0, 2.0), galley, WHITE);
            }
        }
        let place_rect = Rect::from_center_size(
            image_rect.left_bottom() + Vec2::new(14.0, -14.0),
            Vec2::splat(22.0),
        );
        if photo.place().is_some() {
            painter.circle_filled(place_rect.center(), 11.0, Color32::from_black_alpha(110));
            theme::paint_pin(
                painter,
                place_rect.center(),
                4.6,
                WHITE,
                Color32::from_black_alpha(110),
            );
        }
        let edit_rect = Rect::from_center_size(
            image_rect.right_top() + Vec2::new(-14.0, 14.0),
            Vec2::splat(22.0),
        );
        let edited = self.edits.contains_key(&photo.id);
        if edited {
            theme::paint_edit_mark(painter, edit_rect.center(), 11.0);
        }
        if labeled {
            painter.text(
                Pos2::new(image_rect.center().x, image_rect.bottom() + 5.0),
                Align2::CENTER_TOP,
                elide(&photo.filename, ((thumb / 7.0) as usize).max(8)),
                theme::font(11.5),
                theme::muted(),
            );
        } else if response.hovered() {
            // Clear of the place and star badges in the bottom corners.
            let badges = photo.place().is_some() || photo.starred;
            let mut job = egui::text::LayoutJob::simple_singleline(
                photo.filename.clone(),
                theme::font(11.5),
                WHITE,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(
                thumb - if badges { 64.0 } else { 16.0 },
            );
            let galley = painter.layout_job(job);
            let at = Pos2::new(
                image_rect.center().x - galley.size().x / 2.0,
                image_rect.bottom() - 8.0 - galley.size().y,
            );
            painter.galley(at, galley, WHITE);
        }
        let star_rect = Rect::from_min_size(
            image_rect.right_bottom() + Vec2::new(-22.0, -22.0),
            Vec2::splat(22.0),
        );
        let on_star = response
            .interact_pointer_pos()
            .map(|pos| star_rect.contains(pos) && photo.starred)
            .unwrap_or(false);
        let over_place = |pos: Option<Pos2>| {
            photo.place().is_some() && pos.is_some_and(|pos| place_rect.contains(pos))
        };
        let over_edit =
            |pos: Option<Pos2>| edited && pos.is_some_and(|pos| edit_rect.contains(pos));
        let response = if over_place(response.hover_pos()) {
            let text = if photo.pinned() {
                "Geotagged in Picasso — show on map"
            } else {
                "Has GPS location — show on map"
            };
            response.on_hover_text(tr(text))
        } else if over_edit(response.hover_pos()) {
            response.on_hover_text(tr("Edited — open in the editor"))
        } else if over_check(response.hover_pos()) {
            response.on_hover_text(tr("Select"))
        } else {
            response
        };
        if response.clicked() {
            let modifiers = ui.input(|input| input.modifiers);
            if over_check(response.interact_pointer_pos()) {
                // Adds to the selection or takes the photo out, as a
                // Command-click does.
                self.select_click(index, egui::Modifiers::COMMAND);
            } else if on_star {
                self.toggle_star(photo.id);
            } else if over_edit(response.interact_pointer_pos()) {
                self.open_at(index);
                self.editing = true;
            } else if over_place(response.interact_pointer_pos()) {
                self.select_click(index, egui::Modifiers::NONE);
                if self.side != super::SidePanel::Map {
                    self.toggle_side(super::SidePanel::Map);
                }
            } else if response.double_clicked() {
                self.open_at(index);
            } else {
                self.select_click(index, modifiers);
            }
        }
        self.stack_badge(ui, photo.id, image_rect);
        let path = photo.path.clone();
        let id = photo.id;
        response.context_menu(|ui| {
            if ui.button(tr("Open")).clicked() {
                self.open_at(index);
                ui.close();
            }
            self.stack_menu_item(ui, id);
            if !photo.is_video() && ui.button(tr("Edit")).clicked() {
                self.open_at(index);
                self.editing = true;
                ui.close();
            }
            let star_label = if self.selection.contains(&id) && self.selection.len() > 1 {
                trf(
                    if photo.starred {
                        "Unstar {} photos"
                    } else {
                        "Star {} photos"
                    },
                    &[&self.selection.len()],
                )
            } else {
                tr(if photo.starred { "Unstar" } else { "Star" }).to_string()
            };
            if ui.button(star_label).clicked() {
                self.star_from_menu(id);
                ui.close();
            }
            if ui.button(tr("Rotate Clockwise")).clicked() {
                self.rotate_from_menu(id, 90);
                ui.close();
            }
            if ui.button(tr("Rotate Counterclockwise")).clicked() {
                self.rotate_from_menu(id, -90);
                ui.close();
            }
            if self.edits.contains_key(&id) && ui.button(tr("Copy edit settings")).clicked() {
                self.copy_settings(Some(id));
                ui.close();
            }
            if self.edit_clipboard.is_some() && ui.button(tr("Paste settings")).clicked() {
                let ids: Vec<i64> = if self.selection.contains(&id) {
                    self.selection.iter().copied().collect()
                } else {
                    vec![id]
                };
                self.paste_settings(&ids);
                ui.close();
            }
            if ui.button(tr("Export…")).clicked() {
                let ids = if self.selection.contains(&id) {
                    self.selection_in_order()
                } else {
                    vec![id]
                };
                self.open_export(&ids);
                ui.close();
            }
            if !photo.is_video() && ui.button(tr("Copy picture")).clicked() {
                self.copy_picture(ui.ctx(), id);
                ui.close();
            }
            if ui.button(tr("Copy path")).clicked() {
                let ids = if self.selection.contains(&id) {
                    self.selection_in_order()
                } else {
                    vec![id]
                };
                self.copy_paths(ui.ctx(), &ids);
                ui.close();
            }
            if ui.button(tr("Adjust date…")).clicked() {
                let ids = if self.selection.contains(&id) {
                    self.selection_in_order()
                } else {
                    vec![id]
                };
                self.open_adjust_date(ids);
                ui.close();
            }
            if photo.is_video()
                && crate::video::available()
                && ui.button(tr("Trim video…")).clicked()
            {
                self.open_trim(id);
                ui.close();
            }
            if ui.button(tr("Open with default app")).clicked() {
                self.open_externally(id);
                ui.close();
            }
            if ui.button(tr("Show in folder")).clicked() {
                crate::shell::reveal(&path);
                ui.close();
            }
            for (copy, label) in [(false, "Move to folder…"), (true, "Copy to folder…")] {
                if ui.button(tr(label)).clicked() {
                    let ids = if self.selection.contains(&id) {
                        self.selection_in_order()
                    } else {
                        vec![id]
                    };
                    ui.close();
                    self.start_transfer(ids, copy);
                }
            }
            if ui.button(tr("Show on map")).clicked() {
                self.show_on_map(id);
                ui.close();
            }
            if ui.button(tr("Move to trash")).clicked() {
                self.modal = super::Modal::trash(vec![id]);
                ui.close();
            }
        });
    }

    fn empty_library(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(96.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            theme::paint_logo(ui.painter(), &self.logo, rect);
            ui.add_space(16.0);
            let filtered_out = self.loaded_count > 0 && self.photos.is_empty();
            let state = empty_state(
                &self.nav,
                &self.search,
                self.edited_only,
                self.media_kind,
                filtered_out,
                &self.shown_file_types,
            );
            ui.label(
                egui::RichText::new(tr(state.title))
                    .size(theme::px(20.0))
                    .strong()
                    .color(theme::text()),
            );
            ui.add_space(6.0);
            ui.label(egui::RichText::new(tr(state.hint)).color(theme::muted()));
            ui.add_space(16.0);
            if ui.add(theme::primary_button(tr(state.button))).clicked() {
                match state.action {
                    EmptyAction::ClearSearch => {
                        self.search.clear();
                        self.search_due = None;
                        self.reload_view();
                    }
                    EmptyAction::ClearEdited => {
                        self.edited_only = false;
                        self.reload_view();
                    }
                    EmptyAction::ClearMedia => {
                        self.media_kind = crate::types::MediaKind::All;
                        self.reload_view();
                    }
                    EmptyAction::FileTypes => {
                        self.open_settings(ui.ctx());
                        self.settings.page = super::settings::Page::FileTypes;
                    }
                    EmptyAction::Library => self.set_nav(Nav::Library),
                    EmptyAction::Rescan => self.rescan(),
                    EmptyAction::Import => {
                        self.modal = super::Modal::AddFolder {
                            path: String::new(),
                            error: String::new(),
                        };
                    }
                }
            }
        });
    }
}

#[derive(Debug, PartialEq)]
enum EmptyAction {
    ClearSearch,
    ClearEdited,
    ClearMedia,
    FileTypes,
    Library,
    Rescan,
    Import,
}

struct EmptyState {
    title: &'static str,
    hint: &'static str,
    button: &'static str,
    action: EmptyAction,
}

pub(super) fn media_kind_shown(kind: MediaKind, shown: &[FileType]) -> bool {
    match kind {
        crate::types::MediaKind::All => true,
        MediaKind::Photos => shown.iter().any(|file| *file != FileType::Video),
        MediaKind::Videos => shown.contains(&FileType::Video),
    }
}

fn empty_state(
    nav: &Nav,
    search: &str,
    edited_only: bool,
    media_kind: crate::types::MediaKind,
    filtered_out: bool,
    shown: &[FileType],
) -> EmptyState {
    if !search.trim().is_empty() {
        return EmptyState {
            title: "No results found",
            hint: "Try another search or clear the search.",
            button: "Clear search",
            action: EmptyAction::ClearSearch,
        };
    }
    if edited_only {
        return EmptyState {
            title: "No edited photos",
            hint: "Remove the edited filter to see all photos in this view.",
            button: "Show all photos",
            action: EmptyAction::ClearEdited,
        };
    }
    if media_kind != crate::types::MediaKind::All {
        if !media_kind_shown(media_kind, shown) {
            let (title, hint) = match media_kind {
                crate::types::MediaKind::Photos => {
                    ("No photos", "Photos are hidden in Settings → File types.")
                }
                crate::types::MediaKind::Videos => {
                    ("No videos", "Videos are hidden in Settings → File types.")
                }
                crate::types::MediaKind::All => unreachable!(),
            };
            return EmptyState {
                title,
                hint,
                button: "File types",
                action: EmptyAction::FileTypes,
            };
        }
        let (title, hint) = match media_kind {
            crate::types::MediaKind::Photos => (
                "No photos",
                "Show all to include videos in this view, or pick Videos.",
            ),
            crate::types::MediaKind::Videos => (
                "No videos",
                "Show all to include photos in this view, or pick Photos.",
            ),
            crate::types::MediaKind::All => unreachable!(),
        };
        return EmptyState {
            title,
            hint,
            button: "Show all",
            action: EmptyAction::ClearMedia,
        };
    }
    if filtered_out {
        return EmptyState {
            title: "No photos found",
            hint: "Some file types are hidden in Settings → File types.",
            button: "File types",
            action: EmptyAction::FileTypes,
        };
    }
    match nav {
        Nav::Album(_) => EmptyState {
            title: "No photos in this album",
            hint: "Select photos in the library and use Add to Album.",
            button: "Library",
            action: EmptyAction::Library,
        },
        Nav::Trip(_) => EmptyState {
            title: "No photos in this trip",
            hint: "Select photos in the library and use Add to Trip.",
            button: "Library",
            action: EmptyAction::Library,
        },
        Nav::Starred => EmptyState {
            title: "No starred photos",
            hint: "Add stars to photos in the library to see them here.",
            button: "Library",
            action: EmptyAction::Library,
        },
        Nav::Folder(_) | Nav::Dir(_) => EmptyState {
            title: "No photos found",
            hint: "Check the folder and which file types are shown in Settings.",
            button: "Refresh",
            action: EmptyAction::Rescan,
        },
        _ => EmptyState {
            title: "No photos found",
            hint: "Import a folder and Picasso scans it for pictures.",
            button: "+  Import folder",
            action: EmptyAction::Import,
        },
    }
}

/// How many tiles a row of `width` holds and how wide each is: the count
/// that keeps them nearest `thumb`, then widened or narrowed a little so the
/// row ends at the right edge instead of leaving a gap there.
fn grid_columns(width: f32, thumb: f32, gap: f32) -> (usize, f32) {
    let room = (width - PAD * 2.0).max(thumb);
    let cols = ((room + gap) / (thumb + gap)).round().max(1.0) as usize;
    let tile = (room - gap * (cols - 1) as f32) / cols as f32;
    // A single column can be far wider than asked; past this it stays
    // short of the edge rather than blow the thumbnail up.
    (cols, tile.min(thumb * 1.3))
}

/// The sort orders in the sort list itself, most used first.
const COMMON_SORTS: [Sort; 4] = [
    Sort::DateNewest,
    Sort::DateOldest,
    Sort::Name,
    Sort::SizeLargest,
];

/// The sort orders in the list's More sorts submenu.
const MORE_SORTS: [Sort; 4] = [
    Sort::SizeSmallest,
    Sort::ModifiedNewest,
    Sort::ModifiedOldest,
    Sort::Type,
];

/// The name the sort list shows for `sort`, translated.
fn sort_name(sort: Sort) -> &'static str {
    tr(match sort {
        Sort::DateNewest => "Sort by Date",
        Sort::DateOldest => "Sort by Date, oldest",
        Sort::Name => "Sort by Name",
        Sort::SizeLargest => "Sort by Size",
        Sort::SizeSmallest => "Sort by Size, smallest",
        Sort::ModifiedNewest => "Sort by Date modified",
        Sort::ModifiedOldest => "Sort by Date modified, oldest",
        Sort::Type => "Sort by File type",
    })
}

/// See [`PicassoApp::label_order`]. The sorts by date label by day heading,
/// which the grid only has in date order, so they are kept as they are.
fn label_order(nav: &Nav, filter: &crate::trip::MemberQuery, sort: Sort) -> Sort {
    if matches!(nav, Nav::Trip(_)) && filter.keeps_own_order() && !sort.by_date() {
        Sort::Name
    } else {
        sort
    }
}

/// What `sort` orders `photo` by, as the scroll bar shows it while dragged
/// in an order with no day headings: its size, the day its file was changed,
/// its extension, or else its name.
fn sorted_by(photo: &Photo, sort: Sort) -> String {
    match sort {
        Sort::SizeLargest | Sort::SizeSmallest => format_bytes(photo.bytes),
        Sort::ModifiedNewest | Sort::ModifiedOldest => format_day(photo.modified_at),
        Sort::Type => match file_extension(&photo.filename) {
            Some(extension) if !extension.is_empty() => extension.to_uppercase(),
            _ => photo.filename.clone(),
        },
        Sort::DateNewest | Sort::DateOldest | Sort::Name => photo.filename.clone(),
    }
}

/// Rows of `tracks` GPS tracks under their own heading, then rows of the
/// photos: under a heading per day, or in any order but by date under one
/// heading, which is left out when there are no tracks.
fn build_layout(photos: &[Photo], tracks: usize, sort: Sort, width: f32, thumb: f32) -> GridLayout {
    let labels = !sort.by_date();
    let gap = if labels { GAP } else { TIGHT_GAP };
    let (cols, tile) = grid_columns(width, thumb, gap);
    let row_h = tile + if labels { LABEL_H } else { 0.0 } + gap;
    let mut rows = Vec::new();
    let mut months: Vec<MonthMark> = Vec::new();
    let mut undated = None;
    let mut y = 8.0;
    if tracks > 0 {
        rows.push(GridRow::Header {
            title: tr("GPS tracks").to_string(),
            y,
            first: 0,
        });
        y += HEADER_H;
        for start in (0..tracks).step_by(cols) {
            rows.push(GridRow::Tracks {
                indices: start..(start + cols).min(tracks),
                y,
                h: row_h,
            });
            y += row_h;
        }
        if !sort.by_date() && !photos.is_empty() {
            rows.push(GridRow::Header {
                title: tr("Photos").to_string(),
                y,
                first: 0,
            });
            y += HEADER_H;
        }
    }
    if !sort.by_date() {
        let mut offset = 0;
        for chunk in photos.chunks(cols) {
            let indices = offset..offset + chunk.len();
            offset += chunk.len();
            rows.push(GridRow::Photos {
                indices,
                y,
                h: row_h,
            });
            y += row_h;
        }
    } else {
        let mut index = 0;
        while index < photos.len() {
            let day = day_key(photos[index].taken_at);
            let start = index;
            index += 1;
            while index < photos.len() && day_key(photos[index].taken_at) == day {
                index += 1;
            }
            if let Some(date) = day.and_then(chrono::NaiveDate::from_num_days_from_ce_opt) {
                use chrono::Datelike;
                let (year, month) = (date.year(), date.month());
                match months.last_mut() {
                    Some(last) if (last.year, last.month) == (year, month) => {
                        last.count += index - start
                    }
                    _ => months.push(MonthMark {
                        year,
                        month,
                        y,
                        count: index - start,
                    }),
                }
            } else {
                undated.get_or_insert((y, 0)).1 += index - start;
            }
            rows.push(GridRow::Header {
                title: format_day(photos[start].taken_at),
                y,
                first: start,
            });
            y += HEADER_H;
            let mut cursor = start;
            while cursor < index {
                let end = (cursor + cols).min(index);
                rows.push(GridRow::Photos {
                    indices: cursor..end,
                    y,
                    h: row_h,
                });
                y += row_h;
                cursor = end;
            }
        }
    }
    GridLayout {
        rows,
        height: y + 24.0,
        cols,
        tile,
        gap,
        labels,
        months,
        undated,
    }
}

/// Rounded label over the grid naming a part of the library, with an
/// optional smaller second line. Its pointer's tip is at `tip`, the bubble
/// to its left, kept within `bounds` vertically while the pointer follows.
fn paint_date_bubble(
    ctx: &egui::Context,
    title: String,
    detail: Option<String>,
    tip: Pos2,
    bounds: Rect,
    alpha: f32,
) {
    const NOTCH: f32 = 6.0;
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::unique("date-bubble"),
    ));
    let color = theme::text().gamma_multiply(alpha);
    let title = painter.layout_no_wrap(title, theme::font(14.0), color);
    let detail = detail.map(|text| {
        painter.layout_no_wrap(
            text,
            theme::font(11.5),
            theme::muted().gamma_multiply(alpha),
        )
    });
    let text_w = detail
        .as_ref()
        .map_or(title.size().x, |detail| title.size().x.max(detail.size().x));
    let text_h = title.size().y + detail.as_ref().map_or(0.0, |detail| detail.size().y + 1.0);
    let size = Vec2::new(text_w + 28.0, text_h + 16.0);
    let top = (tip.y - size.y / 2.0).clamp(
        bounds.top() + 4.0,
        (bounds.bottom() - size.y - 4.0).max(bounds.top() + 4.0),
    );
    let bubble = Rect::from_min_size(Pos2::new(tip.x - NOTCH - size.x, top), size);
    let mut shadow = theme::card_shadow();
    shadow.color = shadow.color.gamma_multiply(alpha);
    painter.add(shadow.as_shape(bubble, 10));
    let fill = theme::bg().gamma_multiply(alpha);
    let line = egui::Stroke::new(1.0, theme::hairline().gamma_multiply(alpha));
    painter.rect(bubble, 10, fill, line, egui::StrokeKind::Inside);
    let notch_y = tip.y.clamp(bubble.top() + 14.0, bubble.bottom() - 14.0);
    let (upper, lower) = (
        Pos2::new(bubble.right() - 1.0, notch_y - NOTCH),
        Pos2::new(bubble.right() - 1.0, notch_y + NOTCH),
    );
    let point = Pos2::new(bubble.right() + NOTCH - 1.0, notch_y);
    painter.add(egui::Shape::convex_polygon(
        vec![upper, point, lower],
        fill,
        egui::Stroke::NONE,
    ));
    painter.line_segment([upper, point], line);
    painter.line_segment([point, lower], line);
    let title_x = bubble.left() + 14.0;
    let title_y = bubble.top() + 8.0;
    let title_h = title.size().y;
    painter.galley(Pos2::new(title_x, title_y), title, color);
    if let Some(detail) = detail {
        painter.galley(Pos2::new(title_x, title_y + title_h + 1.0), detail, color);
    }
}

fn elide(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else {
        let trimmed: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{trimmed}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_actions_target_the_selection_and_use_the_reference_state() {
        let mut first = photo("first.jpg", 1);
        first.id = 1;
        first.starred = true;
        let mut second = photo("second.jpg", 2);
        second.id = 2;
        let mut outside = photo("outside.jpg", 3);
        outside.id = 3;
        let photos = [first, second, outside];
        let selected = [1, 2].into_iter().collect();
        // Menu labels and toolbar actions must agree for mixed selections.
        assert_eq!(
            super::super::star_change(&photos, &selected, 1),
            Some((vec![1, 2], false))
        );
        assert_eq!(
            super::super::star_change(&photos, &selected, 2),
            Some((vec![1, 2], true))
        );
        // The unrelated selection must not change when another photo is clicked.
        assert_eq!(
            super::super::star_change(&photos, &selected, 3),
            Some((vec![3], true))
        );
        assert_eq!(super::super::star_change(&photos, &selected, 99), None);
    }

    #[test]
    fn empty_search_offers_clear_search_instead_of_import() {
        for nav in [Nav::Library, Nav::Album(1), Nav::Starred, Nav::Folder(1)] {
            let state = empty_state(
                &nav,
                "not-found",
                false,
                MediaKind::All,
                false,
                &FileType::ALL,
            );
            assert_eq!(state.action, EmptyAction::ClearSearch);
            assert_eq!(state.title, "No results found");
            // Clearing search is useful even if a second filter is also active.
            assert_eq!(
                empty_state(
                    &nav,
                    "not-found",
                    true,
                    MediaKind::All,
                    false,
                    &FileType::ALL
                )
                .action,
                EmptyAction::ClearSearch
            );
        }
    }

    #[test]
    fn every_empty_state_is_translated() {
        // Shown through a variable, so the scan of `tr` calls in the source can't see them.
        let navs = [
            Nav::Library,
            Nav::Album(1),
            Nav::Trip(1),
            Nav::Starred,
            Nav::Folder(1),
            Nav::Dir("photos".into()),
        ];
        crate::i18n::set_for_thread(Some(crate::i18n::Lang::German));
        let mut missing = Vec::new();
        for nav in &navs {
            for (search, edited, media, filtered) in [
                ("", false, MediaKind::All, false),
                ("", true, MediaKind::All, false),
                ("x", false, MediaKind::All, false),
                ("", false, MediaKind::Photos, false),
                ("", false, MediaKind::Videos, false),
                ("", false, MediaKind::All, true),
            ] {
                let state = empty_state(nav, search, edited, media, filtered, &FileType::ALL);
                missing.extend(
                    [state.title, state.hint, state.button]
                        .into_iter()
                        .filter(|text| tr(text) == *text),
                );
            }
        }
        // Settings-hidden media kinds need their hints translated too.
        for media in [MediaKind::Photos, MediaKind::Videos] {
            let shown = match media {
                MediaKind::Photos => FileType::Video,
                _ => FileType::Jpeg,
            };
            let state = empty_state(&Nav::Library, "", false, media, true, &[shown]);
            missing.extend(
                [state.title, state.hint, state.button]
                    .into_iter()
                    .filter(|text| tr(text) == *text),
            );
        }
        crate::i18n::set_for_thread(None);
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn empty_views_offer_actions_for_the_current_collection() {
        assert_eq!(
            empty_state(
                &Nav::Library,
                "",
                false,
                MediaKind::All,
                false,
                &FileType::ALL,
            )
            .action,
            EmptyAction::Import
        );
        assert_eq!(
            empty_state(
                &Nav::Album(1),
                "",
                false,
                MediaKind::All,
                false,
                &FileType::ALL,
            )
            .action,
            EmptyAction::Library
        );
        assert_eq!(
            empty_state(
                &Nav::Starred,
                "",
                false,
                MediaKind::All,
                false,
                &FileType::ALL,
            )
            .action,
            EmptyAction::Library
        );
        assert_eq!(
            empty_state(
                &Nav::Folder(1),
                "",
                false,
                MediaKind::All,
                false,
                &FileType::ALL,
            )
            .action,
            EmptyAction::Rescan
        );
        assert_eq!(
            empty_state(
                &Nav::Dir("photos".into()),
                "",
                false,
                MediaKind::All,
                false,
                &FileType::ALL,
            )
            .action,
            EmptyAction::Rescan
        );
        assert_eq!(
            empty_state(
                &Nav::Album(1),
                "  ",
                true,
                MediaKind::All,
                false,
                &FileType::ALL,
            )
            .action,
            EmptyAction::ClearEdited
        );
        assert_eq!(
            empty_state(
                &Nav::Library,
                "",
                false,
                MediaKind::Photos,
                false,
                &FileType::ALL,
            )
            .action,
            EmptyAction::ClearMedia
        );
        assert_eq!(
            empty_state(
                &Nav::Library,
                "",
                false,
                MediaKind::Videos,
                false,
                &FileType::ALL,
            )
            .action,
            EmptyAction::ClearMedia
        );
        assert_eq!(
            empty_state(
                &Nav::Library,
                "",
                false,
                MediaKind::All,
                true,
                &FileType::ALL
            )
            .action,
            EmptyAction::FileTypes
        );
        assert_eq!(
            empty_state(
                &Nav::Library,
                "",
                false,
                MediaKind::Videos,
                true,
                &[FileType::Jpeg],
            )
            .action,
            EmptyAction::FileTypes
        );
    }

    fn photo(name: &str, taken_at: i64) -> Photo {
        Photo {
            id: 0,
            folder_id: 0,
            path: String::new(),
            filename: name.into(),
            width: 0,
            height: 0,
            bytes: 0,
            taken_at,
            modified_at: 0,
            starred: false,
            caption: String::new(),
            camera: String::new(),
            lens: String::new(),
            focal_mm: 0.0,
            gps_lat: None,
            gps_lon: None,
            pin_lat: None,
            pin_lon: None,
            rotation: 0,
            duration: 0.0,
        }
    }

    #[test]
    fn labels_the_top_of_the_view() {
        // Noon UTC, two days apart, so both stay separate days in any zone.
        let (day_a, day_b) = (
            1_780_000_000 / 86_400 * 86_400 + 43_200,
            1_780_000_000 / 86_400 * 86_400 - 129_600,
        );
        let photos: Vec<Photo> = ["a", "b", "c", "d", "e"]
            .iter()
            .enumerate()
            .map(|(index, name)| photo(name, if index < 3 { day_a } else { day_b }))
            .collect();
        // Two columns of 100 px thumbnails. By date, rows are 106 px with no
        // names under them and headers 40 px; by name, rows are 136 px.
        let dated = build_layout(&photos, 0, Sort::DateNewest, 210.0, 100.0);
        assert_eq!((dated.cols, dated.tile, dated.labels), (2, 100.0, false));
        let (title_a, title_b) = (format_day(day_a), format_day(day_b));
        assert_eq!(
            dated.position_label(&photos, Sort::DateNewest, 0.0),
            Some(title_a.clone())
        );
        assert_eq!(
            dated.position_label(&photos, Sort::DateNewest, 200.0),
            Some(title_a)
        );
        assert_eq!(
            dated.position_label(&photos, Sort::DateNewest, 330.0),
            Some(title_b.clone())
        );
        assert_eq!(
            dated.position_label(&photos, Sort::DateNewest, 10_000.0),
            Some(title_b)
        );

        let named = build_layout(&photos, 0, Sort::Name, 218.0, 100.0);
        assert_eq!((named.cols, named.tile, named.labels), (2, 100.0, true));
        assert_eq!(
            named.position_label(&photos, Sort::Name, 0.0).as_deref(),
            Some("a")
        );
        assert_eq!(
            named.position_label(&photos, Sort::Name, 150.0).as_deref(),
            Some("c")
        );
        assert_eq!(named.position_label(&photos, Sort::Name, 10_000.0), None);

        // Every order but by date is one list with names under the photos,
        // labelled by what the order goes by for the first photo in view.
        let third = &photos[2];
        for (sort, label) in [
            (Sort::SizeLargest, format_bytes(third.bytes)),
            (Sort::SizeSmallest, format_bytes(third.bytes)),
            (Sort::ModifiedNewest, format_day(third.modified_at)),
            (Sort::ModifiedOldest, format_day(third.modified_at)),
            // Named without an extension, so only the name is left.
            (Sort::Type, "c".to_string()),
        ] {
            let flat = build_layout(&photos, 0, sort, 218.0, 100.0);
            assert_eq!((flat.cols, flat.labels), (2, true), "{sort:?}");
            assert!(flat.months.is_empty(), "{sort:?}");
            assert_eq!(flat.height, named.height, "{sort:?}");
            assert_eq!(flat.position_label(&photos, sort, 150.0), Some(label));
        }
    }

    #[test]
    fn the_scroll_label_names_what_the_order_goes_by() {
        let mut shot = photo("IMG_1.heic", 0);
        (shot.bytes, shot.modified_at) = (2_500_000, 1_780_000_000);
        assert_eq!(sorted_by(&shot, Sort::Name), "IMG_1.heic");
        assert_eq!(sorted_by(&shot, Sort::SizeLargest), format_bytes(2_500_000));
        assert_eq!(
            sorted_by(&shot, Sort::ModifiedOldest),
            format_day(1_780_000_000)
        );
        assert_eq!(sorted_by(&shot, Sort::Type), "HEIC");
        // Without an extension there is only the name to show.
        for name in ["README", ".jpg"] {
            assert_eq!(sorted_by(&photo(name, 0), Sort::Type), name);
        }
    }

    #[test]
    fn the_sort_list_has_every_order_once() {
        let all: Vec<Sort> = COMMON_SORTS.into_iter().chain(MORE_SORTS).collect();
        assert_eq!(COMMON_SORTS[0], Sort::DateNewest, "the default comes first");
        // Every order, by a match with no catch-all, so a new one fails to
        // build here until it is added to this list and to one of the two.
        let every = |sort: Sort| match sort {
            Sort::DateNewest
            | Sort::DateOldest
            | Sort::Name
            | Sort::SizeLargest
            | Sort::SizeSmallest
            | Sort::ModifiedNewest
            | Sort::ModifiedOldest
            | Sort::Type => sort,
        };
        let orders = [
            Sort::DateNewest,
            Sort::DateOldest,
            Sort::Name,
            Sort::SizeLargest,
            Sort::SizeSmallest,
            Sort::ModifiedNewest,
            Sort::ModifiedOldest,
            Sort::Type,
        ]
        .map(every);
        for sort in orders {
            let listed = all.iter().filter(|listed| **listed == sort).count();
            assert_eq!(listed, 1, "{sort:?} is in the sort list {listed} times");
        }
        assert_eq!(all.len(), orders.len());
        // Each with a name of its own.
        let names: std::collections::HashSet<&str> =
            all.iter().map(|sort| sort_name(*sort)).collect();
        assert_eq!(names.len(), all.len());
    }

    #[test]
    fn a_trip_day_keeps_its_order_so_the_scroll_bar_names_files() {
        use crate::trip::{DayFilter, MemberQuery};
        let day = MemberQuery {
            day: DayFilter::Day(1),
            ..MemberQuery::default()
        };
        let dates = MemberQuery {
            day: DayFilter::Dates(
                chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                chrono::NaiveDate::from_ymd_opt(2026, 1, 3).unwrap(),
            ),
            ..MemberQuery::default()
        };
        let any = MemberQuery::default();
        for sort in [
            Sort::SizeLargest,
            Sort::ModifiedOldest,
            Sort::Type,
            Sort::Name,
        ] {
            assert_eq!(label_order(&Nav::Trip(1), &day, sort), Sort::Name);
            assert_eq!(label_order(&Nav::Trip(1), &dates, sort), Sort::Name);
            // The whole Trip, and the Library, go by the sort chosen.
            assert_eq!(label_order(&Nav::Trip(1), &any, sort), sort);
            assert_eq!(label_order(&Nav::Library, &day, sort), sort);
        }
        // The day headings still name the place in a Day sorted by date.
        assert_eq!(
            label_order(&Nav::Trip(1), &day, Sort::DateOldest),
            Sort::DateOldest
        );
    }

    #[test]
    fn tiles_fill_the_row() {
        assert_eq!(grid_columns(218.0, 100.0, GAP), (2, 100.0), "an exact fit");
        let (cols, tile) = grid_columns(544.0, 176.0, GAP);
        assert_eq!(cols, 3, "a third column that nearly fits is added");
        assert!((tile * 3.0 + GAP * 2.0 - 540.0).abs() < 0.01);
        assert_eq!(
            grid_columns(404.0, 176.0, GAP),
            (2, 193.0),
            "two columns widen rather than leave a gap"
        );
        assert_eq!(
            grid_columns(204.0, 150.0, GAP),
            (1, 195.0),
            "a lone column grows by at most 30%"
        );
    }

    #[test]
    fn names_the_month_at_each_part_of_the_grid() {
        // Mid-month noons in UTC stay in the same month in any zone.
        let march = chrono::NaiveDate::from_ymd_opt(2026, 3, 15)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        let january = chrono::NaiveDate::from_ymd_opt(2026, 1, 15)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp();
        let photos: Vec<Photo> = [march, march, january, i64::MAX]
            .iter()
            .map(|&at| photo("p", at))
            .collect();
        let layout = build_layout(&photos, 0, Sort::DateNewest, 210.0, 100.0);
        assert_eq!(layout.months.len(), 2);
        let (first, second, (undated, _)) = (
            layout.months[0].y,
            layout.months[1].y,
            layout.undated.unwrap(),
        );
        assert!(first < second && second < undated);
        assert_eq!(layout.section_at(0.0), Some((format_month(2026, 3), 2)));
        assert_eq!(
            layout.section_at(second - 1.0),
            Some((format_month(2026, 3), 2))
        );
        assert_eq!(
            layout.section_at(second + 1.0),
            Some((format_month(2026, 1), 1))
        );
        assert_eq!(
            layout.section_at(undated + 1.0),
            Some((tr("Unknown date").to_string(), 1))
        );
        assert!(build_layout(&photos, 0, Sort::Name, 218.0, 100.0)
            .months
            .is_empty());
    }

    #[test]
    fn pins_the_heading_of_the_rows_in_view() {
        let noon = 1_780_000_000 / 86_400 * 86_400 + 43_200;
        let photos: Vec<Photo> = [noon, noon, noon, noon - 2 * 86_400]
            .iter()
            .map(|&at| photo("p", at))
            .collect();
        // Two columns: heading at 8, rows at 48 and 154, next heading at 260.
        let layout = build_layout(&photos, 0, Sort::DateNewest, 210.0, 100.0);
        let (first, second) = (format_day(noon), format_day(noon - 2 * 86_400));
        assert_eq!(
            layout.pinned_heading(0.0),
            None,
            "the heading is in full view"
        );
        assert_eq!(layout.pinned_heading(100.0), Some((first.as_str(), 100.0)));
        assert_eq!(
            layout.pinned_heading(240.0),
            Some((first.as_str(), 220.0)),
            "pushed up by the next heading"
        );
        assert_eq!(layout.pinned_heading(270.0), Some((second.as_str(), 270.0)));
        assert_eq!(
            build_layout(&photos, 0, Sort::Name, 218.0, 100.0).pinned_heading(100.0),
            None
        );
    }

    #[test]
    fn headings_follow_the_named_days() {
        let noon = 1_780_000_000 / 86_400 * 86_400 + 43_200;
        let times = [
            noon + 3_600,
            noon,
            noon - 60,
            noon - 86_400,
            noon - 86_400 - 7_200,
            noon - 5 * 86_400,
            i64::MAX,
            i64::MAX,
        ];
        let photos: Vec<Photo> = times.iter().map(|&at| photo("p", at)).collect();
        let layout = build_layout(&photos, 0, Sort::DateNewest, 210.0, 100.0);

        let mut expected: Vec<(String, usize)> = Vec::new();
        for (index, photo) in photos.iter().enumerate() {
            let title = format_day(photo.taken_at);
            if expected.last().is_none_or(|(last, _)| *last != title) {
                expected.push((title, index));
            }
        }
        let headings: Vec<(String, usize)> = layout
            .rows
            .iter()
            .filter_map(|row| match row {
                GridRow::Header { title, first, .. } => Some((title.clone(), *first)),
                GridRow::Photos { .. } | GridRow::Tracks { .. } => None,
            })
            .collect();
        assert_eq!(headings, expected);

        for index in 0..photos.len() {
            let row = layout.rows.iter().find(
                |row| matches!(row, GridRow::Photos { indices, .. } if indices.contains(&index)),
            );
            assert_eq!(
                layout.photo_y(index),
                row.map(GridLayout::row_y),
                "photo {index}"
            );
        }
        assert_eq!(layout.photo_y(photos.len()), None);
    }

    #[test]
    fn tracks_come_first_under_their_own_heading() {
        let noon = 1_780_000_000 / 86_400 * 86_400 + 43_200;
        let photos: Vec<Photo> = [noon, noon, noon]
            .iter()
            .map(|&at| photo("p", at))
            .collect();
        // Two columns: tracks heading at 8, three tracks in rows at 48 and
        // 154, the day heading at 260 and its photos from 300.
        let layout = build_layout(&photos, 3, Sort::DateNewest, 210.0, 100.0);
        let tracks: Vec<Range<usize>> = layout
            .rows
            .iter()
            .filter_map(|row| match row {
                GridRow::Tracks { indices, .. } => Some(indices.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(tracks, [0..2, 2..3]);
        assert_eq!(layout.photo_y(0), Some(300.0));
        assert_eq!(layout.photo_y(2), Some(406.0));
        assert_eq!(layout.first_visible(0.0), Some(0));
        assert_eq!(
            layout.pinned_heading(100.0),
            Some((tr("GPS tracks"), 100.0))
        );
        assert_eq!(layout.months[0].y, 260.0);
        // Sorted by name, the photos get a heading of their own so the
        // tracks heading doesn't stay pinned over them.
        let named = build_layout(&photos, 1, Sort::Name, 218.0, 100.0);
        assert_eq!(
            named.pinned_heading(400.0).map(|(title, _)| title),
            Some(tr("Photos"))
        );
        assert_eq!(
            named.position_label(&photos, Sort::Name, 0.0).as_deref(),
            Some("p")
        );
        // Without tracks, nothing changes.
        assert_eq!(
            build_layout(&photos, 0, Sort::Name, 218.0, 100.0).pinned_heading(100.0),
            None
        );
    }
}
