//! The theme editor: a window to change the colors of the light and dark
//! themes, seen at once on every page and in a small sample of the library,
//! and to export and import them as theme files (see [`super::theme_file`]).

use std::collections::HashMap;

use eframe::egui::{self, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::i18n::{tr, trf};

use super::theme::{self, Palette};
use super::theme_file::{self, CustomTheme, Entry, Imported, GROUPS, KEYS, PRESETS};

/// What became of the editor this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Open,
    /// Closed keeping the colors.
    Done,
    /// Closed putting back the colors it opened with.
    Cancel,
}

/// The editor's state while it is open.
pub(super) struct ThemeEditor {
    /// Whether the dark theme is edited, and shown, rather than the light one.
    pub(super) dark: bool,
    pub(super) light_theme: CustomTheme,
    pub(super) dark_theme: CustomTheme,
    /// The colors when the editor opened, put back by Cancel.
    original: (CustomTheme, CustomTheme),
    search: String,
    /// Hex fields being typed in, by key, until they lose the focus.
    typing: HashMap<&'static str, String>,
    /// The outcome of the last load, import or export, and whether it is an
    /// error.
    message: Option<(bool, String)>,
    /// The theme files of the themes folder, listed when the editor opens,
    /// when the list of themes is opened, and after an export.
    folder: Vec<Entry>,
}

impl ThemeEditor {
    /// Opens the editor on the colors in use, showing the dark theme when
    /// `dark`.
    pub(super) fn new(light: CustomTheme, dark_theme: CustomTheme, dark: bool) -> Self {
        ThemeEditor {
            dark,
            original: (light.clone(), dark_theme.clone()),
            light_theme: light,
            dark_theme,
            search: String::new(),
            typing: HashMap::new(),
            message: None,
            folder: folder_themes(),
        }
    }

    /// The colors it opened with, which Cancel puts back.
    pub(super) fn original(&self) -> &(CustomTheme, CustomTheme) {
        &self.original
    }

    fn edited(&mut self) -> &mut CustomTheme {
        if self.dark {
            &mut self.dark_theme
        } else {
            &mut self.light_theme
        }
    }

    /// Shows the editor; the colors it edits show on every page at once.
    pub(super) fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let mut open = true;
        let mut outcome = Outcome::Open;
        egui::Window::new(tr("Theme editor"))
            .id(egui::Id::unique("theme-editor"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(540.0)
            .default_height(640.0)
            .min_width(460.0)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .show(ctx, |ui| outcome = self.contents(ui));
        theme::set_custom(ctx, &self.light_theme, &self.dark_theme);
        if !open {
            // Closing the window keeps the colors, as Done does.
            return Outcome::Done;
        }
        outcome
    }

    fn contents(&mut self, ui: &mut egui::Ui) -> Outcome {
        let mut outcome = Outcome::Open;
        ui.horizontal(|ui| {
            ui.label(tr("Name"));
            let mut name = self.edited().name.clone();
            let changed = ui
                .add(
                    egui::TextEdit::singleline(&mut name)
                        .hint_text(tr("Untitled theme"))
                        .desired_width(200.0),
                )
                .changed();
            if changed {
                // A theme is both its light and dark colors under one name.
                self.light_theme.name.clone_from(&name);
                self.dark_theme.name = name;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (dark, label) in [(true, "Dark theme"), (false, "Light theme")] {
                    if ui.selectable_label(self.dark == dark, tr(label)).clicked() {
                        self.dark = dark;
                        self.typing.clear();
                    }
                }
            });
        });
        ui.add_space(4.0);
        preview(ui, &theme::palette_of(self.dark));
        ui.add_space(6.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text(tr("Filter colors"))
                .desired_width(f32::INFINITY),
        );
        self.color_list(ui);
        if let Some((error, text)) = &self.message {
            let color = if *error {
                theme::DANGER
            } else {
                theme::accent()
            };
            ui.add(egui::Label::new(RichText::new(text).size(12.5).color(color)).wrap());
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            self.theme_list(ui);
            if ui
                .button(tr("Themes folder"))
                .on_hover_text(tr(
                    "Open the themes folder, where themes are exported first. Theme files put there are listed under Themes.",
                ))
                .clicked()
            {
                self.open_folder();
            }
            if ui
                .button(tr("Import…"))
                .on_hover_text(tr("Import a Picasso or OxideMerge theme file"))
                .clicked()
            {
                self.import();
            }
            if ui
                .button(tr("Export…"))
                .on_hover_text(tr("Export the light and the dark colors to one theme file"))
                .clicked()
            {
                self.export();
            }
            let changed = !self.light_theme.is_default() || !self.dark_theme.is_default();
            if ui
                .add_enabled(changed, egui::Button::new(tr("Reset all")))
                .on_hover_text(tr("Put back the built-in colors of the light and the dark theme"))
                .clicked()
            {
                self.light_theme = CustomTheme::default();
                self.dark_theme = CustomTheme::default();
                self.typing.clear();
                self.message = None;
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add(theme::primary_button(tr("Done"))).clicked() {
                outcome = Outcome::Done;
            }
            if ui.button(tr("Cancel")).clicked() {
                outcome = Outcome::Cancel;
            }
        });
        outcome
    }

    /// The colors under their headings, each with its picker, its hex code
    /// and a button that puts back the built-in color.
    fn color_list(&mut self, ui: &mut egui::Ui) {
        let needle = self.search.trim().to_lowercase();
        let matches = |key: &str| {
            needle.is_empty()
                || key.contains(&needle)
                || tr(theme_file::label(key)).to_lowercase().contains(&needle)
        };
        if !KEYS.iter().any(|key| matches(key)) {
            ui.add_space(6.0);
            ui.label(RichText::new(tr("No colors match")).color(theme::muted()));
            ui.add_space(6.0);
            return;
        }
        let shown = theme_file::colors(theme::custom_palette(self.dark, self.edited()));
        // The list takes the room the window has left above its buttons, so a
        // taller window shows more colors.
        let room = (ui.available_height() - LIST_RESERVE).max(LIST_MIN);
        egui::ScrollArea::vertical()
            .id_salt("theme-colors")
            .max_height(room)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (heading, range) in GROUPS {
                    let keys: Vec<usize> = range.filter(|&i| matches(KEYS[i])).collect();
                    if keys.is_empty() {
                        continue;
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(tr(heading))
                            .size(12.0)
                            .strong()
                            .color(theme::muted()),
                    );
                    for (n, i) in keys.into_iter().enumerate() {
                        self.color_row(ui, KEYS[i], shown[i], n % 2 == 1);
                    }
                }
            });
    }

    /// A color across the editor: its swatch and picker, its name, marked
    /// when it is set, and at the right its hex code and reset button.
    fn color_row(&mut self, ui: &mut egui::Ui, key: &'static str, color: Color32, stripe: bool) {
        let fill = if stripe {
            ui.visuals().faint_bg_color
        } else {
            Color32::TRANSPARENT
        };
        let mono = FontId::monospace(12.5);
        egui::Frame::new()
            .fill(fill)
            .corner_radius(4)
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let changed = self.edited().colors.contains_key(key);
                    let mut rgb = [color.r(), color.g(), color.b()];
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        let [r, g, b] = rgb;
                        self.edited().set(key, Color32::from_rgb(r, g, b));
                    }
                    let name = RichText::new(tr(theme_file::label(key)));
                    let label = if changed {
                        ui.label(name.strong().color(theme::text()))
                    } else {
                        ui.label(name.color(theme::muted()))
                    };
                    label.on_hover_text(RichText::new(key).font(mono.clone()));
                    if changed {
                        // A dot says the color is set, not built in.
                        ui.label(RichText::new("●").size(9.0).color(theme::accent()))
                            .on_hover_text(tr("Set in this theme"));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let reset = ui.add_enabled(changed, egui::Button::new("↺"));
                        if theme::named(reset, tr("Put back the built-in color")).clicked() {
                            self.edited().colors.remove(key);
                            self.typing.remove(key);
                        }
                        self.hex_field(ui, key, color, &mono);
                    });
                });
            });
    }

    /// The hex code of the color of `key`, which can be typed over; a code
    /// that can't be read shows so while it is typed.
    fn hex_field(&mut self, ui: &mut egui::Ui, key: &'static str, color: Color32, mono: &FontId) {
        let mut text = self
            .typing
            .get(key)
            .cloned()
            .unwrap_or_else(|| theme_file::hex(color));
        let parsed = theme_file::parse_color(&text).filter(|_| text.trim().len() == 7);
        let mut edit = egui::TextEdit::singleline(&mut text)
            .font(mono.clone())
            .char_limit(7);
        if parsed.is_none() {
            edit = edit.text_color(theme::DANGER);
        }
        let response = ui.add_sized([84.0, 24.0], edit);
        theme::named(response.clone(), theme_file::label(key));
        if response.has_focus() {
            if response.changed() {
                let parsed = theme_file::parse_color(&text).filter(|_| text.trim().len() == 7);
                if let Some([r, g, b]) = parsed {
                    self.edited().set(key, Color32::from_rgb(r, g, b));
                }
            }
            self.typing.insert(key, text);
        } else {
            self.typing.remove(key);
        }
    }

    /// The list of ready-made themes, then the theme files of the themes
    /// folder, each loaded with a click.
    fn theme_list(&mut self, ui: &mut egui::Ui) {
        let mut chosen = None;
        let loaded = self.edited().name.clone();
        let dark = self.dark;
        let response = egui::ComboBox::from_id_salt("theme-presets")
            .selected_text(tr("Themes"))
            .height(460.0)
            .width(120.0)
            .show_ui(ui, |ui| {
                ui.label(RichText::new(tr("Ready-made themes")).color(theme::muted()));
                for (i, text) in PRESETS.iter().enumerate() {
                    if let Ok(preset) = theme_file::import(text) {
                        let name = preset.name().to_string();
                        if theme_entry(ui, &name, &preset, dark, loaded == name).clicked() {
                            chosen = Some(Choice::Preset(i));
                        }
                    }
                }
                ui.separator();
                ui.label(RichText::new(tr("Themes folder")).color(theme::muted()));
                if self.folder.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(tr(
                                "No theme files yet. Export a theme, or put theme files in the themes folder.",
                            ))
                            .size(12.0)
                            .color(theme::muted()),
                        )
                        .wrap(),
                    );
                }
                for (i, entry) in self.folder.iter().enumerate() {
                    let name = shown_name(entry);
                    let response = theme_entry(ui, name, &entry.theme, dark, loaded == name)
                        .on_hover_text(&entry.file);
                    if response.clicked() {
                        chosen = Some(Choice::File(i));
                    }
                }
            })
            .response
            .on_hover_text(tr(
                "Load a ready-made theme or a theme file of the themes folder, to use as it is or to edit",
            ));
        if response.clicked() {
            // Opened: files put in the folder since the editor opened.
            self.folder = folder_themes();
        }
        match chosen {
            Some(Choice::Preset(i)) => self.load_preset(i),
            Some(Choice::File(i)) => self.load_file(i),
            None => {}
        }
    }

    /// Loads the light and dark colors of the ready-made theme `i` of
    /// [`PRESETS`], to use or edit.
    pub(super) fn load_preset(&mut self, i: usize) {
        self.message = Some(match theme_file::import(PRESETS[i]) {
            Ok(imported) => {
                let name = imported.name().to_string();
                self.take(imported);
                (false, trf("Loaded the theme {}", &[&name]))
            }
            Err(error) => (true, error.to_string()),
        });
    }

    /// Loads the colors of the theme file `i` of the themes folder.
    fn load_file(&mut self, i: usize) {
        let Some(entry) = self.folder.get(i).cloned() else {
            return;
        };
        self.take(entry.theme);
        self.message = Some((false, trf("Loaded {}", &[&entry.file])));
    }

    fn import(&mut self) {
        let Some(path) = dialog_in_folder()
            .set_title(tr("Import theme"))
            .add_filter(tr("Theme file"), &[theme_file::EXT])
            .pick_file()
        else {
            return;
        };
        self.message = Some(match theme_file::read_file(&path) {
            Ok(imported) => {
                self.take(imported);
                (false, trf("Imported {}", &[&path.display()]))
            }
            Err(error) => (true, error.to_string()),
        });
    }

    /// Puts the colors of a theme in place, and shows the one it has when it
    /// has only one; the other keeps its colors.
    pub(super) fn take(&mut self, imported: Imported) {
        if imported.light.is_none() || imported.dark.is_none() {
            self.dark = imported.dark.is_some();
        }
        if let Some(light) = imported.light {
            self.light_theme = light;
        }
        if let Some(dark) = imported.dark {
            self.dark_theme = dark;
        }
        self.typing.clear();
    }

    /// Exports both themes to one theme file, named as the shown one is.
    fn export(&mut self) {
        let name = if self.edited().name.trim().is_empty() {
            let other = if self.dark {
                &self.light_theme
            } else {
                &self.dark_theme
            };
            other.name.trim().to_string()
        } else {
            self.edited().name.trim().to_string()
        };
        let Some(path) = dialog_in_folder()
            .set_title(tr("Export theme"))
            .add_filter(tr("Theme file"), &[theme_file::EXT])
            .set_file_name(theme_file::file_name(&name))
            .save_file()
        else {
            return;
        };
        let written = theme_file::write_file(&path, &name, &self.light_theme, &self.dark_theme);
        // Saved in the themes folder, it is listed at once.
        self.folder = folder_themes();
        self.message = Some(match written {
            Ok(()) => (false, trf("Saved {}", &[&path.display()])),
            Err(error) => (true, format!("{}: {error}", path.display())),
        });
    }

    /// Opens the themes folder in the file manager, made first when it
    /// isn't there.
    fn open_folder(&mut self) {
        let dir = theme_file::folder();
        let opened = std::fs::create_dir_all(&dir).and_then(|()| open::that(&dir));
        if let Err(error) = opened {
            self.message = Some((true, format!("{}: {error}", dir.display())));
        }
    }
}

/// The height the editor keeps below the color list, for the message, the
/// file buttons and Done and Cancel.
const LIST_RESERVE: f32 = 110.0;
/// The color list is never shorter than this, so a few colors show in a
/// small window.
const LIST_MIN: f32 = 160.0;

/// A theme chosen in the list of themes.
enum Choice {
    Preset(usize),
    File(usize),
}

/// The theme files of the themes folder.
fn folder_themes() -> Vec<Entry> {
    theme_file::list(&theme_file::folder())
}

/// The name a theme file is listed by: its theme's, or its file name when
/// it has none.
fn shown_name(entry: &Entry) -> &str {
    match entry.theme.name() {
        "" => &entry.file,
        name => name,
    }
}

/// A file dialog that starts in the themes folder.
fn dialog_in_folder() -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new();
    let dir = theme_file::folder();
    if std::fs::create_dir_all(&dir).is_ok() {
        dialog.set_directory(dir)
    } else {
        dialog
    }
}

/// A theme in the list of them: a strip of its colors for the theme edited
/// (page, side panels, text, accent, buttons), then its name, selected when
/// it is the one loaded.
fn theme_entry(
    ui: &mut egui::Ui,
    name: &str,
    imported: &Imported,
    dark: bool,
    loaded: bool,
) -> egui::Response {
    // A theme without this appearance shows the colors of the one it has.
    let (own, other) = if dark {
        (&imported.dark, &imported.light)
    } else {
        (&imported.light, &imported.dark)
    };
    let p = match (own, other) {
        (Some(theme), _) => theme::custom_palette(dark, theme),
        (None, Some(theme)) => theme::custom_palette(!dark, theme),
        (None, None) => theme::built_in(dark),
    };
    let swatches = [p.bg, p.sidebar, p.text, p.accent, p.button];
    let font = FontId::proportional(13.0);
    let (swatch, gap, pad) = (14.0, 2.0, 8.0);
    let strip = swatches.len() as f32 * (swatch + gap);
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_string(), font, theme::text());
    let width = (pad * 2.0 + strip + 8.0 + galley.size().x).max(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let painter = ui.painter();
    if loaded || response.hovered() {
        let fill = if loaded {
            theme::select()
        } else {
            theme::hover()
        };
        painter.rect_filled(rect, 4, fill);
    }
    let mut x = rect.left() + pad;
    for color in swatches {
        let square = Rect::from_center_size(
            Pos2::new(x + swatch / 2.0, rect.center().y),
            Vec2::splat(swatch),
        );
        painter.rect_filled(square, 3, color);
        painter.rect_stroke(
            square,
            3,
            Stroke::new(1.0, theme::overlay(60)),
            egui::StrokeKind::Inside,
        );
        x += swatch + gap;
    }
    painter.galley(
        Pos2::new(x + 8.0, rect.center().y - galley.size().y / 2.0),
        galley,
        theme::text(),
    );
    // Drawn by hand, so it says what it is for screen readers.
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, loaded, name));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A small sample of the library in the colors of `p`: the header with a
/// primary button, the side panel with a selected and a hovered folder,
/// photos on the page, one of them selected, a chart in its well, the photo
/// stage of the viewer, and the status bar.
fn preview(ui: &mut egui::Ui, p: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 150.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let small = FontId::proportional(11.0);
    let body = FontId::proportional(12.0);
    painter.rect_filled(rect, 6, p.bg);
    let header = Rect::from_min_size(rect.min, Vec2::new(width, 26.0));
    painter.rect_filled(
        header,
        egui::CornerRadius {
            nw: 6,
            ne: 6,
            sw: 0,
            se: 0,
        },
        p.toolbar,
    );
    painter.text(
        header.left_center() + Vec2::new(10.0, 0.0),
        egui::Align2::LEFT_CENTER,
        tr("Library"),
        body.clone(),
        p.text,
    );
    let button = Rect::from_min_size(
        Pos2::new(header.right() - 70.0, header.top() + 4.0),
        Vec2::new(62.0, 18.0),
    );
    painter.rect_filled(button, 4, p.button);
    painter.text(
        button.center(),
        egui::Align2::CENTER_CENTER,
        tr("Slideshow"),
        small.clone(),
        p.on_button,
    );
    let field = Rect::from_min_size(
        Pos2::new(header.left() + 80.0, header.top() + 4.0),
        Vec2::new((width * 0.3).min(160.0), 18.0),
    );
    painter.rect_filled(field, 4, p.field);
    painter.rect_stroke(
        field,
        4,
        Stroke::new(1.0, p.control_line),
        egui::StrokeKind::Inside,
    );
    painter.text(
        field.left_center() + Vec2::new(6.0, 0.0),
        egui::Align2::LEFT_CENTER,
        tr("Search photos"),
        small.clone(),
        p.muted,
    );
    painter.hline(
        header.x_range(),
        header.bottom(),
        Stroke::new(1.0, p.hairline),
    );

    let tray = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 20.0), rect.max);
    painter.rect_filled(
        tray,
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: 6,
            se: 6,
        },
        p.tray,
    );
    painter.hline(tray.x_range(), tray.top(), Stroke::new(1.0, p.hairline));
    painter.text(
        tray.left_center() + Vec2::new(10.0, 0.0),
        egui::Align2::LEFT_CENTER,
        trf("{} photos", &[&128]),
        small.clone(),
        p.muted,
    );

    let side = Rect::from_min_max(
        Pos2::new(rect.left(), header.bottom() + 1.0),
        Pos2::new(rect.left() + (width * 0.26).min(130.0), tray.top()),
    );
    painter.rect_filled(side, 0, p.sidebar);
    painter.vline(side.right(), side.y_range(), Stroke::new(1.0, p.hairline));
    for (row, (name, fill)) in [
        ("2024", Some(p.select)),
        ("Travel", Some(p.hover)),
        ("Family", None),
    ]
    .into_iter()
    .enumerate()
    {
        let item = Rect::from_min_size(
            Pos2::new(side.left() + 6.0, side.top() + 8.0 + row as f32 * 22.0),
            Vec2::new(side.width() - 12.0, 20.0),
        );
        if let Some(fill) = fill {
            painter.rect_filled(item, 4, fill);
        }
        painter.circle_filled(item.left_center() + Vec2::new(9.0, 0.0), 3.5, theme::FOLDER);
        painter.text(
            item.left_center() + Vec2::new(18.0, 0.0),
            egui::Align2::LEFT_CENTER,
            name,
            small.clone(),
            p.text,
        );
    }

    let stage = Rect::from_min_max(
        Pos2::new(
            rect.right() - (width * 0.24).min(120.0),
            header.bottom() + 1.0,
        ),
        Pos2::new(rect.right(), tray.top()),
    );
    painter.rect_filled(stage, 0, p.stage);
    let photo = Rect::from_center_size(
        stage.center(),
        Vec2::new(stage.width() * 0.7, stage.height() * 0.55),
    );
    painter.rect_filled(photo, 2, theme::GOLD.gamma_multiply(0.85));
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(photo.left(), photo.center().y + 4.0), photo.max),
        2,
        theme::ACCENT,
    );

    let page = Rect::from_min_max(
        Pos2::new(side.right() + 10.0, header.bottom() + 8.0),
        Pos2::new(stage.left() - 10.0, tray.top() - 6.0),
    );
    painter.text(
        page.left_top(),
        egui::Align2::LEFT_TOP,
        "2024",
        body,
        p.text,
    );
    painter.text(
        page.left_top() + Vec2::new(36.0, 1.0),
        egui::Align2::LEFT_TOP,
        tr("Edited only"),
        small,
        p.accent,
    );
    let tile = 30.0;
    let tiles = ((page.width() + 6.0) / (tile + 6.0)).floor().max(1.0) as usize;
    for i in 0..tiles.min(6) {
        let square = Rect::from_min_size(
            Pos2::new(page.left() + i as f32 * (tile + 6.0), page.top() + 20.0),
            Vec2::splat(tile),
        );
        painter.rect_filled(square, 4, p.placeholder);
        if i == 1 {
            painter.rect_stroke(
                square.expand(2.0),
                5,
                Stroke::new(2.0, p.accent),
                egui::StrokeKind::Middle,
            );
        }
    }
    let well = Rect::from_min_max(
        Pos2::new(page.left(), page.top() + 58.0),
        Pos2::new(page.right(), page.bottom()),
    );
    if well.height() > 8.0 {
        painter.rect_filled(well, 4, p.well);
        let bars = 10;
        let step = well.width() / bars as f32;
        for i in 0..bars {
            let h = (well.height() - 6.0) * (0.3 + 0.7 * ((i as f32 * 1.7).sin().abs()));
            let bar = Rect::from_min_max(
                Pos2::new(well.left() + i as f32 * step + 2.0, well.bottom() - 3.0 - h),
                Pos2::new(
                    well.left() + (i + 1) as f32 * step - 2.0,
                    well.bottom() - 3.0,
                ),
            );
            painter.rect_filled(bar, 1, p.accent.gamma_multiply(0.75));
        }
    }
    painter.rect_stroke(
        rect,
        6,
        Stroke::new(1.0, p.hairline),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ready_made_theme_loads_both_themes() {
        for i in 0..PRESETS.len() {
            let mut editor =
                ThemeEditor::new(CustomTheme::default(), CustomTheme::default(), false);
            editor.load_preset(i);
            let (error, message) = editor.message.clone().unwrap();
            assert!(!error, "{message}");
            assert!(!editor.light_theme.is_default() && !editor.dark_theme.is_default());
            assert_eq!(editor.light_theme.name, editor.dark_theme.name);
            assert!(!editor.dark);
        }
    }

    #[test]
    fn a_theme_with_one_appearance_shows_it_and_keeps_the_other() {
        let mut light = CustomTheme::default();
        light.colors.insert("bg".into(), "#EEEEEE".into());
        let mut editor = ThemeEditor::new(light.clone(), CustomTheme::default(), false);
        let dusk = theme_file::import(r##"{"name": "Dusk", "dark": {"bg": "#202020"}}"##).unwrap();
        editor.take(dusk);
        assert!(editor.dark);
        assert_eq!(editor.dark_theme.name, "Dusk");
        assert_eq!(editor.light_theme, light);
        assert_eq!(editor.original(), &(light, CustomTheme::default()));
    }

    #[test]
    fn the_editor_draws_and_shows_its_colors_on_every_page() {
        let ctx = egui::Context::default();
        let mut editor = ThemeEditor::new(CustomTheme::default(), CustomTheme::default(), true);
        editor.load_preset(0);
        let mut outcome = Outcome::Open;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            outcome = editor.show(ui.ctx());
        });
        output.textures_delta.clear();
        assert_eq!(outcome, Outcome::Open);
        let shown = theme::palette_of(true);
        assert_eq!(shown, theme::custom_palette(true, &editor.dark_theme));
        assert_ne!(shown, theme::DARK);
        // Put back, the built-in colors show again.
        theme::set_custom(&ctx, &CustomTheme::default(), &CustomTheme::default());
        assert_eq!(theme::palette_of(true), theme::DARK);
    }
}
