//! Settings dialog, opened from the gear in the header or with Ctrl+,.

use std::path::{Path, PathBuf};

use crossbeam_channel::Receiver;
use eframe::egui::{self, AtomExt, Margin, RichText, Sense, Vec2};

use crate::backup;
use crate::config::Config;
use crate::geo::MapSource;
use crate::i18n::{self, tr, trf, Lang};
use crate::secret;
use crate::thumbs::ThumbStore;
use crate::types::{format_bytes, FileType};
use crate::worker::Command;

use super::theme::{self, ThemeMode};
use super::{about, Modal, PicassoApp};

const NAV_WIDTH: f32 = 150.0;
const MAX_PAGE_WIDTH: f32 = 550.0;
const MAX_PAGE_HEIGHT: f32 = 460.0;
/// Margins around the body: on the left, so the sidebar's labels line up
/// with the title above them; on the right, so the pages end where the close
/// button does.
const BODY_MARGIN: Margin = Margin {
    left: 6,
    right: 12,
    top: 16,
    bottom: 16,
};
/// Gap between the sidebar and the page.
const NAV_GAP: f32 = 16.0;
const BODY_CHROME_WIDTH: f32 = BODY_MARGIN.left as f32 + NAV_GAP + BODY_MARGIN.right as f32;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum Page {
    #[default]
    General,
    Folders,
    FileTypes,
    Map,
    Tracks,
    Publishing,
    Storage,
}

impl Page {
    pub(super) const ALL: [Page; 7] = [
        Page::General,
        Page::Folders,
        Page::FileTypes,
        Page::Map,
        Page::Tracks,
        Page::Publishing,
        Page::Storage,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Page::General => "General",
            Page::Folders => "Folders",
            Page::FileTypes => "File types",
            Page::Map => "Map",
            Page::Tracks => "GPS tracks",
            Page::Publishing => "Publishing",
            Page::Storage => "Storage",
        }
    }
}

const CARTO_KEY_URL: &str = "https://carto.com/basemaps/apikey/";
/// Shown in the key field in place of a saved key.
const KEY_MASK: &str = "********";

/// The CARTO key saved in `config`, or an empty one when there is none or it
/// was sealed on another machine. A key an older build saved in the clear is
/// sealed now.
pub(super) fn load_carto_key(config: &mut Config) -> String {
    let stored = config.text("carto_key").unwrap_or_default().to_string();
    if secret::is_sealed(&stored) {
        return secret::open(&stored).unwrap_or_default();
    }
    if let Some(sealed) = secret::seal(&stored).filter(|_| !stored.is_empty()) {
        config.set("carto_key", sealed);
    }
    stored
}

/// What the key field starts with: the mask when a key is saved.
fn masked(key: &str) -> String {
    if key.is_empty() {
        String::new()
    } else {
        KEY_MASK.to_string()
    }
}

fn source_note(source: MapSource) -> &'static str {
    match source {
        MapSource::OpenFreeMap => "Free, with no key. Picasso draws it from OpenStreetMap data.",
        MapSource::OpenStreetMap => "The standard OpenStreetMap map.",
        MapSource::CartoVoyager | MapSource::CartoPositron | MapSource::CartoDarkMatter => {
            "Clean maps in three styles. Needs a free CARTO API key."
        }
        MapSource::EsriImagery => "Satellite and aerial photos.",
    }
}

fn style_note(style: MapSource) -> &'static str {
    match style {
        MapSource::CartoVoyager => "Colorful and detailed.",
        MapSource::CartoDarkMatter => "Dark, suited to the dark theme.",
        _ => "Light and quiet.",
    }
}

/// Bytes on disk, measured on a background thread.
#[derive(Clone, Copy)]
struct Usage {
    library: u64,
    thumbs: u64,
    tiles: u64,
}

/// What the dialog keeps between frames.
#[derive(Default)]
pub(super) struct SettingsState {
    pub(super) page: Page,
    usage: Option<Usage>,
    /// Sizes being measured, or the cache being cleared and then measured.
    pending: Option<Receiver<Usage>>,
    clearing: bool,
    error: String,
    /// File types ticked while the dialog is open; each change hides or
    /// shows them in the library without rescanning.
    file_types: Option<Vec<FileType>>,
    /// CARTO key being typed, saved when the field or the dialog closes.
    /// It holds [`KEY_MASK`] rather than a saved key, and is `None` while
    /// the dialog is closed, so the saved key is left alone.
    carto_key: Option<String>,
    /// A backup being made on a thread.
    backing_up: Option<Receiver<Result<PathBuf, String>>>,
    /// A backup being staged for Restore on a thread; Picasso restarts once
    /// it is.
    restoring: Option<Receiver<Result<(), String>>>,
    /// The backup is staged; Picasso restarts once nothing else is open.
    restore_ready: bool,
    /// The outcome of the latest Back up now or Restore.
    backup_note: String,
    /// A backup picked for Restore, waiting for the user to confirm.
    restore: Option<RestoreAsk>,
    /// Track cleanup settings on the GPS tracks page, read again each time
    /// the dialog opens.
    tracks: Option<crate::track_edit::Settings>,
    /// The Publishing page's sites being connected or checked.
    pub(super) publishing: super::publishing::PublishingState,
}

/// What a backup or restore thread sent, once it has; a thread that ended
/// without sending anything failed.
fn finished<T>(
    done: &Receiver<Result<T, String>>,
    stopped: &'static str,
) -> Option<Result<T, String>> {
    match done.try_recv() {
        Ok(result) => Some(result),
        Err(crossbeam_channel::TryRecvError::Empty) => None,
        Err(crossbeam_channel::TryRecvError::Disconnected) => Some(Err(tr(stopped).to_string())),
    }
}

struct RestoreAsk {
    path: PathBuf,
    photos: i64,
}

impl PicassoApp {
    pub(super) fn open_settings(&mut self, ctx: &egui::Context) {
        egui_extras::install_image_loaders(ctx);
        self.return_to_settings = false;
        self.settings.error.clear();
        self.settings.file_types = Some(self.config.file_types());
        self.settings.carto_key = Some(masked(&self.carto_key));
        self.measure_storage(ctx, false);
        self.modal = Modal::Settings;
    }

    pub(super) fn settings_closed(&mut self) {
        self.save_carto_key();
        self.settings.carto_key = None;
        if let Some(tracks) = self.settings.tracks.take() {
            tracks.save(&mut self.config);
        }
        self.settings.file_types = None;
    }

    fn apply_file_types(&mut self, picked: Vec<FileType>) {
        self.config.set_file_types(&picked);
        self.shown_file_types = picked;
        if !super::library::media_kind_shown(self.media_kind, &self.shown_file_types) {
            self.media_kind = crate::types::MediaKind::All;
        }
        self.reload_view();
    }

    /// Measures the library and cache on a thread, first clearing the cache
    /// when `clear` is set.
    fn measure_storage(&mut self, ctx: &egui::Context, clear: bool) {
        let (sender, receiver) = crossbeam_channel::bounded(1);
        let (data, cache, ctx) = (self.data_dir.clone(), self.cache_dir.clone(), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("picasso-storage".into())
            .spawn(move || {
                if clear {
                    ThumbStore::open(&cache).clear();
                    for suffix in ["", "-wal", "-shm"] {
                        let _ = std::fs::remove_file(
                            cache.join(format!("{}{suffix}", super::dupes::HASHES_FILE)),
                        );
                    }
                    let tiles = cache.join("tiles");
                    let _ = std::fs::remove_dir_all(&tiles);
                    let _ = std::fs::create_dir_all(&tiles);
                }
                let usage = Usage {
                    library: dir_size(&data),
                    thumbs: ["thumbs.db", "thumbs.db-wal", "thumbs.db-shm"]
                        .iter()
                        .map(|name| file_size(&cache.join(name)))
                        .sum::<u64>()
                        + dir_size(&cache.join("thumbs")),
                    tiles: dir_size(&cache.join("tiles")),
                };
                let _ = sender.send(usage);
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.settings.pending = Some(receiver);
            self.settings.clearing = clear;
        }
    }

    fn clear_cache(&mut self, ctx: &egui::Context) {
        self.reset_tiles();
        self.measure_storage(ctx, true);
    }

    fn set_map_source(&mut self, source: MapSource) {
        if source != self.map_source {
            self.map_source = source;
            self.config.set("map_source", source.code());
            if source.needs_key() {
                self.config.set("carto_style", source.code());
            }
            self.reset_tiles();
        }
    }

    /// The CARTO style picked last, for when CARTO is chosen again.
    fn carto_style(&self) -> MapSource {
        self.config
            .text("carto_style")
            .and_then(MapSource::from_code)
            .filter(|style| style.needs_key())
            .unwrap_or(MapSource::CartoPositron)
    }

    /// Saves a newly typed key. An empty field keeps the saved key, which
    /// only the Remove button clears.
    fn save_carto_key(&mut self) {
        let Some(typed) = &self.settings.carto_key else {
            return;
        };
        let key = typed.trim().to_string();
        if key.is_empty() || key == KEY_MASK {
            return;
        }
        self.settings.carto_key = Some(KEY_MASK.to_string());
        self.store_carto_key(key);
    }

    fn store_carto_key(&mut self, key: String) {
        if key == self.carto_key {
            return;
        }
        let sealed = if key.is_empty() {
            Some(String::new())
        } else {
            secret::seal(&key)
        };
        if let Some(sealed) = sealed {
            self.config.set("carto_key", sealed);
        }
        self.carto_key = key;
        if self.map_source.needs_key() {
            self.reset_tiles();
        }
    }

    pub(super) fn settings_modal(&mut self, ctx: &egui::Context) {
        if let Some(usage) = self
            .settings
            .pending
            .as_ref()
            .and_then(|pending| pending.try_recv().ok())
        {
            if self.settings.clearing {
                self.activity = tr("Cache cleared").to_string();
            }
            self.settings.usage = Some(usage);
            self.settings.pending = None;
            self.settings.clearing = false;
        }
        let available = ctx.content_rect().size();
        let nav_width = ctx
            .fonts_mut(|fonts| {
                Page::ALL
                    .iter()
                    .map(|page| {
                        fonts
                            .layout_no_wrap(
                                tr(page.label()).to_string(),
                                theme::font(13.5),
                                egui::Color32::WHITE,
                            )
                            .size()
                            .x
                            + 24.0
                    })
                    .fold(NAV_WIDTH, f32::max)
            })
            .min((available.x - BODY_CHROME_WIDTH - 220.0 - 48.0).max(NAV_WIDTH));
        let page_width = (available.x - nav_width - BODY_CHROME_WIDTH - 48.0)
            .clamp(220.0, theme::scaled(MAX_PAGE_WIDTH));
        let page_height = (available.y - 120.0).clamp(240.0, MAX_PAGE_HEIGHT);
        let mut close = false;
        let response = egui::Modal::new(egui::Id::unique("settings"))
            .frame(about::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(nav_width + page_width + BODY_CHROME_WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                about::title_bar(ui, &self.logo, tr("Settings"), &mut close);
                egui::Frame::new().inner_margin(BODY_MARGIN).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(NAV_GAP, 8.0);
                        ui.vertical(|ui| {
                            ui.set_width(nav_width);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            egui::ScrollArea::vertical()
                                .id_salt("settings-nav")
                                .max_height(page_height)
                                .show(ui, |ui| {
                                    for page in Page::ALL {
                                        if nav_item(
                                            ui,
                                            nav_width,
                                            tr(page.label()),
                                            self.settings.page == page,
                                        )
                                        .clicked()
                                        {
                                            self.settings.page = page;
                                        }
                                    }
                                });
                        });
                        ui.vertical(|ui| {
                            ui.set_width(page_width);
                            ui.set_height(page_height);
                            ui.spacing_mut().item_spacing.y = 8.0;
                            // Scrolling on both axes keeps wide translated controls
                            // and long pages from expanding the modal.
                            egui::ScrollArea::both()
                                .id_salt(("settings-page", self.settings.page.label()))
                                .max_width(page_width)
                                .max_height(page_height)
                                .auto_shrink([false, false])
                                .show(ui, |ui| match self.settings.page {
                                    Page::General => self.general_page(ui),
                                    Page::Folders => self.folders_page(ui),
                                    Page::FileTypes => self.file_types_page(ui),
                                    Page::Map => self.map_page(ui),
                                    Page::Tracks => self.tracks_page(ui),
                                    Page::Publishing => self.publishing_page(ui),
                                    Page::Storage => self.storage_page(ui),
                                });
                        });
                    });
                });
            });
        if close || response.should_close() {
            self.modal = Modal::None;
        }
    }

    fn general_page(&mut self, ui: &mut egui::Ui) {
        heading(ui, tr("Appearance"));
        ui.vertical(|ui| {
                ui.label(tr("Language"));
                let system = trf("System language ({})", &[&i18n::system().native_name()]);
                let current = self
                    .language
                    .map_or(system.clone(), |lang| lang.native_name().to_string());
                let mut picked = None;
                egui::ComboBox::from_id_salt("settings-language")
                    .selected_text(current)
                    .width(theme::scaled(220.0))
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.language.is_none(), system)
                            .clicked()
                        {
                            picked = Some(None);
                        }
                        for lang in Lang::ALL {
                            if ui
                                .selectable_label(self.language == Some(lang), lang.native_name())
                                .clicked()
                            {
                                picked = Some(Some(lang));
                            }
                        }
                    });
                if let Some(language) = picked {
                    self.set_language(ui.ctx(), language);
                }

                ui.label(tr("Color theme"));
                let scheme = self.scheme_showing().then(|| self.kde_scheme.clone()).flatten();
                ui.horizontal_wrapped(|ui| {
                    for mode in ThemeMode::ALL {
                        // While a scheme is on screen, the highlighted choice is its
                        // appearance. The saved mode is left as it is.
                        let selected = match scheme.as_ref() {
                            Some(scheme) => match mode {
                                ThemeMode::Dark => scheme.dark,
                                ThemeMode::Light => !scheme.dark,
                                ThemeMode::System => false,
                            },
                            None => self.theme_mode == mode,
                        };
                        let mut response = ui.selectable_label(selected, tr(mode.label()));
                        if scheme.is_some() {
                            response = response.on_hover_text(tr(
                                "Take the colors, and the light or dark appearance, from the KDE Plasma color scheme, and follow it when it changes",
                            ));
                        }
                        if response.clicked() {
                            self.set_theme_mode(ui.ctx(), mode);
                        }
                    }
                });

                ui.label(tr("Theme colors"));
                ui.horizontal_wrapped(|ui| {
                    let (light, dark) = &self.custom_theme;
                    let scheme_name = self.kde_scheme.as_ref().and_then(|scheme| {
                        (!scheme.theme.name.is_empty()).then(|| scheme.theme.name.clone())
                    });
                    let name = if let Some(name) = scheme_name.as_deref() {
                        name
                    } else if !light.name.is_empty() {
                        light.name.as_str()
                    } else if !dark.name.is_empty() {
                        dark.name.as_str()
                    } else if light.is_default() && dark.is_default() {
                        tr("Built-in")
                    } else {
                        tr("Custom")
                    };
                    let edit_theme = ui
                        .button(tr("Edit theme colors…"))
                        .on_hover_text(tr(
                            "Change the colors of the light and dark themes, see them at once, and export or import them as theme files",
                        ))
                        .clicked();
                    ui.add(egui::Label::new(RichText::new(name).color(theme::muted())).truncate())
                        .on_hover_text(name);
                    if edit_theme {
                        self.open_theme_editor();
                    }
                });
                if super::kde_scheme::offer() {
                    let mut follow = self.kde_colors;
                    let response = theme::checkbox(
                        ui, &mut follow, tr("Use the KDE Plasma color scheme"))
                        .on_hover_text(tr(
                            "Take the colors, and the light or dark appearance, from the KDE Plasma color scheme, and follow it when it changes",
                        ));
                    if response.changed() {
                        self.set_kde_colors(ui.ctx(), follow);
                    }
                }
            });

        heading(ui, tr("Fonts"));
        let mut fonts = self.fonts.clone();
        let system = super::system_fonts::ui();
        let system_name = if system.label.is_empty() {
            tr("Built-in").to_string()
        } else {
            system.label.clone()
        };
        // Reserve the same space for both values, including fractional defaults.
        let size_width = (0..=9)
            .map(|digit| format!("{digit}{digit}.{digit} pt"))
            .chain(
                [fonts.ui_pt(), fonts.story_pt(), system.size]
                    .map(|size| format!("{} pt", pt(size))),
            )
            .map(|value| format!("{value} · {}", tr("Auto")))
            .map(|value| {
                ui.painter()
                    .layout_no_wrap(value, theme::font(13.5), theme::text())
                    .size()
                    .x
            })
            .fold(0.0, f32::max)
            .ceil()
            + ui.spacing().icon_width
            + ui.spacing().item_spacing.x
            + 2.0 * ui.spacing().button_padding.x;
        ui.vertical(|ui| {
            font_card(ui, tr("Interface"), theme::font(13.5), |ui| {
                font_row(
                    ui,
                    ("settings-ui-font", tr("Interface")),
                    &mut fonts.ui,
                    &trf("System default ({})", &[&system_name]),
                    (system.size, &trf("System ({} pt)", &[&pt(system.size)])),
                    super::fonts::UI_SIZES,
                    size_width,
                );
            });
            let interface_pt = {
                let mut auto = fonts.clone();
                auto.story.size = 0.0;
                auto.story_pt()
            };
            font_card(
                ui,
                tr("Story editor"),
                theme::story_font(theme::STORY_CLASSIC_PX, false),
                |ui| {
                    font_row(
                        ui,
                        ("settings-story-font", tr("Story editor")),
                        &mut fonts.story,
                        tr("Same as the interface"),
                        (
                            interface_pt,
                            &trf("Follow the interface ({} pt)", &[&pt(interface_pt)]),
                        ),
                        super::fonts::STORY_SIZES,
                        size_width,
                    );
                },
            );
        });
        self.set_fonts(ui.ctx(), fonts);

        heading(ui, tr("Browsing"));
        egui::Grid::new("settings-browsing")
            .num_columns(2)
            .spacing([24.0, 10.0])
            .show(ui, |ui| {
                ui.label(tr("Thumbnail size"));
                let mut size = self.thumb_size;
                let response = ui.add(
                    theme::slider(&mut size, super::MIN_THUMB..=super::MAX_THUMB)
                        .suffix(" px")
                        .fixed_decimals(0),
                );
                self.set_thumb_size(size, &response);
                ui.end_row();

                ui.label(tr("Slideshow interval"));
                let mut interval = self.slideshow_interval;
                let response = ui.add(
                    theme::slider(&mut interval, 1.0..=15.0)
                        .suffix(" s")
                        .fixed_decimals(0),
                );
                self.set_slideshow_interval(interval, &response);
                ui.end_row();
            });
        ui.add_space(4.0);
        let mut confirm = self.confirm_trash;
        if theme::checkbox(
            ui,
            &mut confirm,
            tr("Ask before moving photos to the trash"),
        )
        .changed()
        {
            self.confirm_trash = confirm;
            self.config.set("confirm_trash", confirm);
        }

        heading(ui, tr("Updates"));
        self.update_settings(ui);
    }

    fn file_types_page(&mut self, ui: &mut egui::Ui) {
        let picked = self
            .settings
            .file_types
            .get_or_insert_with(|| FileType::ALL.to_vec());
        heading(ui, tr("File types"));
        note(
            ui,
            tr("Shown in the library. Scans still index every type."),
        );
        note(ui, tr("Turning a type off hides those files. Stars, captions, and edits stay; tick the type again to show them."));
        note(
            ui,
            tr("If a type was removed from the library before, Refresh the folder once to bring those files back."),
        );
        ui.add_space(2.0);

        let mut all = picked.len() == FileType::ALL.len();
        let some = !picked.is_empty() && !all;
        let mut changed = false;
        if ui
            .add(
                theme::Checkbox::new(&mut all, RichText::new(tr("Select all")).strong())
                    .indeterminate(some),
            )
            .changed()
        {
            *picked = if all {
                FileType::ALL.to_vec()
            } else {
                Vec::new()
            };
            changed = true;
        }
        egui::Grid::new("settings-file-types")
            .num_columns(2)
            .spacing([24.0, 8.0])
            .show(ui, |ui| {
                for kind in FileType::ALL {
                    let mut on = picked.contains(&kind);
                    ui.horizontal(|ui| {
                        ui.add_space(label_indent(ui));
                        if theme::checkbox(ui, &mut on, tr(kind.label())).changed() {
                            picked.retain(|other| *other != kind);
                            if on {
                                picked.push(kind);
                            }
                            changed = true;
                        }
                    });
                    ui.label(
                        RichText::new(extension_list(kind))
                            .size(theme::px(12.0))
                            .color(theme::muted()),
                    );
                    ui.end_row();
                }
            });

        ui.add_space(4.0);
        if picked.is_empty() {
            ui.label(RichText::new(tr("Select at least one file type.")).color(theme::danger()));
        }
        let ordered: Vec<_> = FileType::ALL
            .into_iter()
            .filter(|kind| picked.contains(kind))
            .collect();
        if changed && !ordered.is_empty() && ordered != self.config.file_types() {
            self.apply_file_types(ordered);
        }
        #[cfg(windows)]
        {
            ui.add_space(12.0);
            heading(ui, tr("Open with"));
            note(
                ui,
                tr("Lists Picasso in Open with for these photos and videos, for your account only. Do it again after moving Picasso."),
            );
            if ui.button(tr("Add Picasso to Open with")).clicked() {
                self.activity = match crate::file_assoc::register() {
                    Ok(()) => tr("Picasso is in Open with for photos and videos").to_string(),
                    Err(err) => trf("Couldn't add Picasso to Open with: {}", &[&err]),
                };
            }
        }
    }

    fn map_page(&mut self, ui: &mut egui::Ui) {
        heading(ui, tr("Map source"));
        note(ui, tr("Places and the Map panel show this map."));
        ui.add_space(2.0);
        let carto = MapSource::CARTO_STYLES[0];
        for source in MapSource::ALL
            .into_iter()
            .filter(|source| !source.needs_key() || *source == carto)
        {
            let chosen = if source.needs_key() {
                self.map_source.needs_key()
            } else {
                self.map_source == source
            };
            let name = if source.needs_key() {
                "CARTO"
            } else {
                source.name()
            };
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if theme::radio(ui, chosen, RichText::new(name).strong()).clicked() && !chosen {
                    let picked = if source.needs_key() {
                        self.carto_style()
                    } else {
                        source
                    };
                    self.set_map_source(picked);
                }
                ui.horizontal(|ui| {
                    ui.add_space(label_indent(ui));
                    note(ui, tr(source_note(source)));
                });
            });
            if source.needs_key() && chosen {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(label_indent(ui));
                    ui.label(tr("Style"));
                    for style in MapSource::CARTO_STYLES {
                        let button =
                            ui.selectable_label(self.map_source == style, style.style_name());
                        if button.on_hover_text(tr(style_note(style))).clicked() {
                            self.set_map_source(style);
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(label_indent(ui));
                    let label = ui.label(tr("CARTO API key"));
                    let typed = self
                        .settings
                        .carto_key
                        .get_or_insert_with(|| masked(&self.carto_key));
                    let field = ui
                        .add(
                            egui::TextEdit::singleline(typed)
                                .hint_text(tr("Paste your key here"))
                                .desired_width(theme::scaled(200.0)),
                        )
                        .labelled_by(label.id);
                    if field.gained_focus() && typed == KEY_MASK {
                        typed.clear();
                    }
                    if field.lost_focus() {
                        self.save_carto_key();
                        if self
                            .settings
                            .carto_key
                            .as_deref()
                            .is_some_and(|typed| typed.trim().is_empty())
                        {
                            self.settings.carto_key = Some(masked(&self.carto_key));
                        }
                    }
                    if !self.carto_key.is_empty() && ui.button(tr("Remove")).clicked() {
                        self.store_carto_key(String::new());
                        self.settings.carto_key = Some(String::new());
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(label_indent(ui));
                    if self.carto_key.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(tr("The map stays blank until you add a key."))
                                    .size(theme::px(12.5))
                                    .color(theme::danger()),
                            )
                            .wrap(),
                        );
                    } else {
                        note(
                            ui,
                            tr("The key is saved encrypted and works only on this computer."),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(label_indent(ui));
                    ui.hyperlink_to(tr("Get a free key"), CARTO_KEY_URL);
                });
            }
            ui.add_space(4.0);
        }
        note(ui, self.map_source.attribution());

        heading(ui, tr("Place names"));
        note(ui, tr("Edit place can look up a name for a Place's position. Picasso sends only that position, rounded to about 100 m, to OpenStreetMap Nominatim, and only when you press Look up name. Answers are kept on this computer."));
        let mut allowed = self.config.flag("place_lookup").unwrap_or(false);
        if theme::checkbox(ui, &mut allowed, tr("Look up place names online")).changed() {
            self.config.set("place_lookup", allowed);
        }
    }

    fn tracks_page(&mut self, ui: &mut egui::Ui) {
        heading(ui, tr("Track cleanup"));
        note(ui, tr("The track editor cleans each GPX, KML, and Polarsteps track up with these settings when it opens one. Tracks saved by Picasso or GPXViewer open as saved."));
        ui.add_space(2.0);
        let settings = self
            .settings
            .tracks
            .get_or_insert_with(|| crate::track_edit::Settings::load(&self.config));
        super::track_editor::settings_form(ui, "settings-tracks", settings);
        ui.add_space(4.0);
        if ui.button(tr("Defaults")).clicked() {
            *settings = crate::track_edit::Settings::default();
        }
        // Saved once a drag on a number ends rather than on every step.
        if !ui.input(|input| input.pointer.any_down())
            && *settings != crate::track_edit::Settings::load(&self.config)
        {
            settings.save(&mut self.config);
        }
    }

    fn folders_page(&mut self, ui: &mut egui::Ui) {
        heading(ui, tr("Photo folders"));
        note(
            ui,
            tr("Picasso watches this folder and adds new photos as they appear."),
        );
        let folders: Vec<(i64, String, i64)> = self
            .folders
            .iter()
            .map(|folder| (folder.id, folder.path.clone(), folder.count))
            .collect();
        egui::Frame::new()
            .fill(theme::tray())
            .stroke(egui::Stroke::new(1.0, theme::hairline()))
            .corner_radius(theme::CARD_RADIUS)
            .inner_margin(theme::CARD_MARGIN)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        if folders.is_empty() {
                            ui.label(RichText::new(tr("No folders yet")).color(theme::muted()));
                        }
                        for (id, path, count) in folders {
                            self.folder_row(ui, id, &path, count);
                        }
                    });
            });
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(theme::primary_button(tr("+  Import")))
                .on_hover_text(tr("Add Folder to Picasso…"))
                .clicked()
            {
                if let Some(picked) = rfd::FileDialog::new()
                    .set_title(tr("Add a photo folder"))
                    .pick_folder()
                {
                    match self.add_folder(&picked) {
                        Ok(()) => self.settings.error.clear(),
                        Err(err) => self.settings.error = err,
                    }
                }
            }
            if ui.button(tr("Rescan all folders")).clicked() {
                for folder in &self.folders {
                    let _ = self.cmd_tx.send(Command::Scan(folder.id));
                }
            }
        });

        heading(ui, tr("Excluded folders"));
        note(ui, tr("Picasso skips these folders and everything inside them. Their photos leave the library; the files stay on disk."));
        let excluded = self.excluded.clone();
        if !excluded.is_empty() {
            egui::Frame::new()
                .fill(theme::tray())
                .stroke(egui::Stroke::new(1.0, theme::hairline()))
                .corner_radius(theme::CARD_RADIUS)
                .inner_margin(theme::CARD_MARGIN)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .id_salt("settings-excluded")
                        .max_height(110.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            for (dir, _) in excluded {
                                ui.horizontal(|ui| {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button(tr("Include again")).clicked() {
                                                self.include_dir(&dir);
                                            }
                                            ui.with_layout(
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    ui.add(
                                                        egui::Label::new(display_path(Path::new(
                                                            &dir,
                                                        )))
                                                        .truncate(),
                                                    );
                                                },
                                            );
                                        },
                                    );
                                });
                            }
                        });
                });
        }
        let start = self
            .folders
            .first()
            .map(|folder| PathBuf::from(display_path(Path::new(&folder.path))));
        if ui
            .add_enabled(start.is_some(), egui::Button::new(tr("Exclude a folder…")))
            .clicked()
        {
            let mut dialog =
                rfd::FileDialog::new().set_title(tr("Pick a folder for Picasso to skip"));
            if let Some(start) = start {
                dialog = dialog.set_directory(start);
            }
            if let Some(picked) = dialog.pick_folder() {
                match self.exclude_dir(&picked) {
                    Ok(()) => self.settings.error.clear(),
                    Err(err) => self.settings.error = err,
                }
            }
        }
        if !self.settings.error.is_empty() {
            ui.label(RichText::new(&self.settings.error).color(theme::danger()));
        }
    }

    fn folder_row(&mut self, ui: &mut egui::Ui, id: i64, path: &str, count: i64) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(tr("Remove…"))
                    .on_hover_text(tr("Remove from Picasso…"))
                    .clicked()
                {
                    self.remove_asked = Some(id);
                }
                if ui
                    .button(tr("Refresh"))
                    .on_hover_text(tr("Rescan this folder"))
                    .clicked()
                {
                    let _ = self.cmd_tx.send(Command::Scan(id));
                }
                if ui.button(tr("Open folder")).clicked() {
                    let _ = open::that(path);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(display_path(Path::new(path))).color(theme::text()),
                        )
                        .truncate(),
                    )
                    .on_hover_text(format!("{path}\n{}", super::photo_count(count as usize)));
                });
            });
        });
    }

    fn storage_page(&mut self, ui: &mut egui::Ui) {
        let usage = self.settings.usage;
        let busy = self.settings.pending.is_some();
        let size = |pick: fn(&Usage) -> u64| {
            usage.as_ref().map_or_else(
                || tr("Measuring…").to_string(),
                |usage| format_bytes(pick(usage)),
            )
        };

        heading(ui, tr("Library database"));
        note(
            ui,
            tr("Albums, stars, captions, and edits. Your photo files stay where they are."),
        );
        location(ui, &self.data_dir, &size(|usage| usage.library));

        self.backups_section(ui);

        heading(ui, tr("Cache"));
        note(
            ui,
            tr("Thumbnails and map tiles. Safe to clear; Picasso makes them again when needed."),
        );
        location(
            ui,
            &self.cache_dir,
            &size(|usage| usage.thumbs + usage.tiles),
        );
        egui::Grid::new("settings-cache")
            .num_columns(2)
            .spacing([24.0, 4.0])
            .show(ui, |ui| {
                ui.label(RichText::new(tr("Thumbnails")).color(theme::muted()));
                ui.label(size(|usage| usage.thumbs));
                ui.end_row();
                ui.label(RichText::new(tr("Map tiles")).color(theme::muted()));
                ui.label(size(|usage| usage.tiles));
                ui.end_row();
            });
        ui.horizontal(|ui| {
            let clear = ui.add_enabled(!busy, theme::danger_button(tr("Clear cache")));
            if clear.clicked() {
                self.clear_cache(ui.ctx());
            }
            if self.settings.clearing {
                theme::spinner(ui, 14.0);
                ui.label(RichText::new(tr("Clearing…")).color(theme::muted()));
            }
        });

        heading(ui, tr("Settings"));
        note(ui, tr("The choices in this dialog, kept apart from the library so they apply to whichever library you open."));
        settings_file(ui, self.config.path());
    }

    fn backups_section(&mut self, ui: &mut egui::Ui) {
        if let Some(result) = self
            .settings
            .backing_up
            .as_ref()
            .and_then(|done| finished(done, "The backup stopped unexpectedly"))
        {
            self.settings.backing_up = None;
            self.settings.backup_note = match result {
                Ok(_) => tr("Backup saved").to_string(),
                Err(err) => trf("Couldn't back up the library: {}", &[&err]),
            };
        }

        heading(ui, tr("Backups"));
        note(
            ui,
            &trf(
                "Picasso copies the library once a week and keeps the last {}. Restoring one brings back the albums, stars, captions, and edits it holds.",
                &[&backup::KEEP],
            ),
        );
        let backups = backup::list(&self.data_dir);
        if let Some(ask) = &self.settings.restore {
            let name = ask
                .path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let question = trf(
                "Restore the library from {}? It holds {} photos. Picasso restarts, and backs up the current library first.",
                &[&name, &ask.photos],
            );
            ui.add(egui::Label::new(RichText::new(question).color(theme::text())).wrap());
            let mut confirmed = false;
            let mut cancel = false;
            ui.horizontal_wrapped(|ui| {
                cancel = ui.button(tr("Cancel")).clicked();
                confirmed = ui
                    .add(theme::danger_button(tr("Restore and restart")))
                    .clicked();
            });
            if cancel {
                self.settings.restore = None;
            } else if confirmed {
                let path = ask.path.clone();
                self.settings.restore = None;
                self.restore_backup(ui.ctx(), &path);
            }
            return;
        }
        let restoring = self.settings.restoring.is_some() || self.settings.restore_ready;
        let busy = self.settings.backing_up.is_some() || restoring;
        let last = backups.first().map_or_else(
            || tr("No backup yet").to_string(),
            |newest| {
                trf(
                    "Last backup: {} · {}",
                    &[&local_time(newest.made_at), &format_bytes(newest.bytes)],
                )
            },
        );
        ui.add(egui::Label::new(RichText::new(last).color(theme::muted())).wrap());
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!busy, egui::Button::new(tr("Back up now")))
                .clicked()
            {
                self.back_up_now(ui.ctx());
            }
            if ui
                .add_enabled(!busy, egui::Button::new(tr("Restore…")))
                .on_hover_text(tr("Choose a backup to bring back"))
                .clicked()
            {
                self.pick_backup();
            }
            if ui.button(tr("Open folder")).clicked() {
                let folder = backup::dir(&self.data_dir);
                let _ = std::fs::create_dir_all(&folder);
                let _ = open::that(folder);
            }
            if busy {
                theme::spinner(ui, 14.0);
                ui.label(if restoring {
                    tr("Restoring the library…")
                } else {
                    tr("Backing up…")
                });
            }
        });
        if !busy && !self.settings.backup_note.is_empty() {
            ui.add(
                egui::Label::new(RichText::new(&self.settings.backup_note).color(theme::muted()))
                    .wrap(),
            );
        }
    }

    fn back_up_now(&mut self, ctx: &egui::Context) {
        let (sender, receiver) = crossbeam_channel::bounded(1);
        let (data_dir, ctx) = (self.data_dir.clone(), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("picasso-backup".into())
            .spawn(move || {
                let _ = sender.send(backup::create(&data_dir));
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.settings.backup_note.clear();
            self.settings.backing_up = Some(receiver);
        }
    }

    fn pick_backup(&mut self) {
        let folder = backup::dir(&self.data_dir);
        let Some(path) = rfd::FileDialog::new()
            .set_title(tr("Choose a backup to bring back"))
            .set_directory(&folder)
            .add_filter(tr("Picasso library"), &["db"])
            .pick_file()
        else {
            return;
        };
        match backup::check(&path) {
            Ok(photos) => self.settings.restore = Some(RestoreAsk { path, photos }),
            Err(err) => self.settings.backup_note = trf("Couldn't use this backup: {}", &[&err]),
        }
    }

    /// Stages `path` on a thread, as copying a large library takes a while,
    /// then restarts Picasso, which swaps it in at startup.
    fn restore_backup(&mut self, ctx: &egui::Context, path: &Path) {
        let (sender, receiver) = crossbeam_channel::bounded(1);
        let (data_dir, path, repaint) = (self.data_dir.clone(), path.to_owned(), ctx.clone());
        let spawned = std::thread::Builder::new()
            .name("picasso-restore".into())
            .spawn(move || {
                let _ = sender.send(backup::stage_restore(&data_dir, &path));
                repaint.request_repaint();
            });
        match spawned {
            Ok(_) => {
                self.settings.backup_note.clear();
                self.settings.restoring = Some(receiver);
            }
            Err(err) => {
                self.settings.backup_note = trf("Couldn't use this backup: {}", &[&err]);
            }
        }
    }

    /// Restarts Picasso once the backup Restore picked is staged. Called
    /// every frame, so it happens even after Settings closes. The copy can
    /// take a while, so if something was opened meanwhile, such as an editor
    /// or another dialog, the restart waits until it is closed rather than
    /// close it with what it holds.
    pub(super) fn poll_restore(&mut self, ctx: &egui::Context) {
        if let Some(staged) = self
            .settings
            .restoring
            .as_ref()
            .and_then(|done| finished(done, "The restore stopped unexpectedly"))
        {
            self.settings.restoring = None;
            if let Err(err) = staged {
                self.settings.backup_note =
                    trf("Couldn't use this backup: {}", &[&backup::shown(err)]);
                self.activity = self.settings.backup_note.clone();
                return;
            }
            self.settings.restore_ready = true;
        }
        if !self.settings.restore_ready {
            return;
        }
        let busy = self.theme_editor.is_some()
            || self.track_editor.is_some()
            || self.story.is_some()
            || self.edit.is_some()
            || !matches!(self.modal, Modal::None | Modal::Settings);
        if busy {
            let waiting = tr("Picasso restarts to restore the backup once you close what is open");
            if self.activity != waiting {
                self.activity = waiting.to_string();
            }
            return;
        }
        self.settings.restore_ready = false;
        match backup::relaunch() {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(_) => {
                self.settings.backup_note =
                    tr("Restart Picasso to finish restoring the backup").to_string()
            }
        }
    }

    pub(super) fn set_thumb_size(&mut self, size: f32, response: &egui::Response) {
        if (size - self.thumb_size).abs() > 0.1 {
            self.thumb_size = size;
        }
        if released(response) {
            self.config.set("thumb_size", self.thumb_size.round());
        }
    }

    pub(super) fn set_slideshow_interval(&mut self, interval: f32, response: &egui::Response) {
        self.slideshow_interval = interval;
        if let Some(show) = self.slideshow.as_mut() {
            show.interval = interval;
        }
        if released(response) {
            self.config.set("slideshow_interval", interval.round());
        }
    }
}

/// True once a slider has its final value: the drag ended, or it was set by
/// a click or the keyboard.
fn released(response: &egui::Response) -> bool {
    response.drag_stopped() || (response.changed() && !response.dragged())
}

fn nav_item(ui: &mut egui::Ui, width: f32, label: &str, selected: bool) -> egui::Response {
    let font = theme::font(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, theme::text());
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width, 32.0_f32.max(galley.size().y + 12.0)),
        Sense::click(),
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let response = if galley.size().x + 24.0 > width {
        response.on_hover_text(label)
    } else {
        response
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, response.enabled(), selected, label)
    });
    if selected {
        ui.painter()
            .rect_filled(rect, theme::RADIUS, theme::select());
    } else if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, theme::RADIUS, theme::hover());
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            theme::RADIUS,
            egui::Stroke::new(1.0, theme::accent()),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().with_clip_rect(rect).text(
        rect.left_center() + Vec2::new(12.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        theme::font(13.5),
        if selected {
            theme::accent()
        } else {
            theme::text()
        },
    );
    response
}

/// How far a checkbox's or radio button's label starts from its left edge,
/// so what belongs to it can be indented to line up under the label.
fn label_indent(ui: &egui::Ui) -> f32 {
    ui.spacing().icon_width + ui.spacing().icon_spacing
}

/// A size in points as Settings shows it: whole, or to a half point.
fn pt(size: f32) -> String {
    let half = (size * 2.0).round() / 2.0;
    if half.fract() == 0.0 {
        format!("{half:.0}")
    } else {
        format!("{half:.1}")
    }
}

fn font_card(
    ui: &mut egui::Ui,
    title: &str,
    font: egui::FontId,
    controls: impl FnOnce(&mut egui::Ui),
) {
    egui::Frame::new()
        .fill(theme::tray())
        .stroke(egui::Stroke::new(1.0, theme::hairline()))
        .corner_radius(theme::CARD_RADIUS)
        .inner_margin(theme::CARD_MARGIN)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong());
            controls(ui);
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(tr("The quick brown fox jumps over the lazy dog"))
                        .font(font)
                        .color(theme::text()),
                )
                .wrap(),
            );
        });
}

fn paint_font_picker_arrow(ui: &egui::Ui, center: egui::Pos2, color: egui::Color32) {
    let icon_width = ui.spacing().icon_width;
    let rect = egui::Rect::from_center_size(center, Vec2::new(icon_width * 0.7, icon_width * 0.45));
    ui.painter()
        .add(egui::Shape::rotated_triangle(rect, 0.0, color));
}

/// A font of Settings: a family to pick, the default first, a size, and a
/// button putting both back to the defaults, wrapping onto a second line
/// where a large interface size leaves no room for them on one.
fn font_row(
    ui: &mut egui::Ui,
    (id, label): (&str, &str),
    choice: &mut super::fonts::FontChoice,
    default_family: &str,
    (default_pt, default_size): (f32, &str),
    sizes: std::ops::RangeInclusive<f32>,
    size_width: f32,
) {
    // Wide enough for the default's name, long in some languages, and
    // never wider than the page.
    let font = egui::TextStyle::Button.resolve(ui.style());
    let default_width =
        ui.fonts_mut(|fonts| {
            fonts.layout_no_wrap(default_family.to_owned(), font, egui::Color32::PLACEHOLDER)
        })
        .size()
        .x + ui.spacing().icon_width
            + 3.0 * ui.spacing().button_padding.x;
    let family_width = default_width
        .max(theme::scaled(240.0))
        .min(ui.available_width());
    let control_height = ui.spacing().interact_size.y;
    ui.horizontal_wrapped(|ui| {
        let family = if choice.family.is_empty() {
            default_family.to_string()
        } else {
            choice.family.clone()
        };
        let arrow = egui::Atom::paint(Vec2::splat(ui.spacing().icon_width), |ui, args| {
            paint_font_picker_arrow(ui, args.rect.center(), args.fallback_text_color);
        })
        .atom_grow(true)
        .atom_align(egui::Align2::RIGHT_CENTER);
        let button = ui
            .add_sized(
                [family_width, control_height],
                egui::Button::new((family.as_str(), arrow)).truncate(),
            )
            .on_hover_text(&family);
        button.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                button.enabled(),
                format!("{} — {}: {}", label, tr("Fonts"), family),
            )
        });
        let popup_id = ui.make_persistent_id((id, "font-popup"));
        let search_id = ui.make_persistent_id((id, "font-search"));
        let mut search = ui.data_mut(|data| data.get_temp::<String>(search_id).unwrap_or_default());
        egui::Popup::menu(&button)
            .id(popup_id)
            .width(button.rect.width())
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let field = ui.add(
                    egui::TextEdit::singleline(&mut search)
                        .hint_text(tr("Search fonts"))
                        .return_key(None),
                );
                if button.clicked() {
                    field.request_focus();
                }
                let query = search.trim().to_lowercase();
                let submit = !button.clicked()
                    && field.has_focus()
                    && ui.input_mut(|input| {
                        input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                    });
                let mut results = egui::ScrollArea::vertical()
                    .id_salt("font-results")
                    .max_height(280.0)
                    .auto_shrink([false, true]);
                if button.clicked() || field.changed() {
                    results = results.vertical_scroll_offset(0.0);
                }
                results.show(ui, |ui| {
                    if ui
                        .selectable_label(choice.family.is_empty(), default_family)
                        .clicked()
                    {
                        choice.family.clear();
                        search.clear();
                        ui.close();
                    }
                    match super::system_fonts::families_if_ready() {
                        Some(families) => {
                            let mut matches = families
                                .iter()
                                .filter(|family| {
                                    query.is_empty() || family.name.to_lowercase().contains(&query)
                                })
                                .peekable();
                            if submit && !query.is_empty() {
                                let mut candidates = matches.clone();
                                if let Some(family) = candidates.next() {
                                    if candidates.next().is_none() {
                                        choice.family = family.name.clone();
                                        button.request_focus();
                                        ui.close();
                                        return;
                                    }
                                }
                            }
                            if !query.is_empty() && matches.peek().is_none() {
                                ui.label(
                                    RichText::new(tr("No matching fonts")).color(theme::muted()),
                                );
                            }
                            for family in matches {
                                if ui
                                    .selectable_label(choice.family == family.name, &family.name)
                                    .clicked()
                                {
                                    choice.family = family.name.clone();
                                    search.clear();
                                    ui.close();
                                }
                            }
                        }
                        None => {
                            ui.label(
                                RichText::new(tr("Reading the installed fonts…"))
                                    .color(theme::muted()),
                            );
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(200));
                        }
                    }
                });
            });
        if !egui::Popup::is_id_open(ui.ctx(), popup_id) {
            search.clear();
        }
        ui.data_mut(|data| data.insert_temp(search_id, search));
        let uses_default_size = choice.size <= 0.0;
        let reset_width = 16.0 + 2.0 * ui.spacing().button_padding.x;
        let group_width = size_width + ui.spacing().item_spacing.x + reset_width;
        ui.allocate_ui_with_layout(
            Vec2::new(group_width, control_height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                size_field(
                    ui,
                    id,
                    &format!("{label} — {} — {}", tr("Fonts"), tr("Size")),
                    choice,
                    default_pt,
                    &sizes,
                );
                let details = if uses_default_size {
                    default_size.to_string()
                } else {
                    format!("{} pt", pt_tenth(choice.size))
                };
                if uses_default_size {
                    ui.label(RichText::new(format!("· {}", tr("Auto"))).color(theme::muted()))
                        .on_hover_text(details);
                }
                let reset_icon = egui::Image::new(egui::include_image!("icons/reset.svg"))
                    .fit_to_exact_size(Vec2::splat(16.0));
                let reset = theme::named(
                    ui.add_enabled(
                        !choice.is_default(),
                        egui::Button::image(reset_icon).image_tint_follows_text_color(true),
                    ),
                    &format!("{label} — {}", tr("Use the default font and size")),
                );
                if reset.clicked() {
                    *choice = super::fonts::FontChoice::default();
                }
            },
        );
    });
    // The same size as a scale of the default one, a stop at a time.
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Scale")).color(theme::muted()));
        let labels: Vec<String> = super::fonts::FontChoice::scale_stops(default_pt, &sizes)
            .into_iter()
            .map(|i| format!("{}\u{d7}", super::fonts::SCALES[i]))
            .collect();
        let width = ui.available_width().min(family_width + size_width);
        if let Some(stop) = stop_slider(
            ui,
            &format!("{label} — {}", tr("Scale")),
            &labels,
            choice.scale_at(default_pt, &sizes),
            choice.scale_stop(default_pt, &sizes),
            width,
        ) {
            choice.set_scale(default_pt, stop, &sizes);
        }
    });
}

/// A size in points to a tenth, without a trailing ".0".
fn pt_tenth(size: f32) -> String {
    let tenth = (size * 10.0).round() / 10.0;
    if tenth.fract() == 0.0 {
        format!("{tenth:.0}")
    } else {
        format!("{tenth:.1}")
    }
}

/// The size of a font typed in points: what is typed lasts while the field
/// has focus, and is read when it loses it, unless Escape left it.
fn size_field(
    ui: &mut egui::Ui,
    id: &str,
    name: &str,
    choice: &mut super::fonts::FontChoice,
    default_pt: f32,
    sizes: &std::ops::RangeInclusive<f32>,
) {
    let edit_id = ui.make_persistent_id((id, "size"));
    let text_id = edit_id.with("text");
    let size = choice.size_in(default_pt, sizes);
    let shown = pt_tenth(size);
    let mut text = if ui.memory(|m| m.has_focus(edit_id)) {
        ui.data(|d| d.get_temp::<String>(text_id))
            .unwrap_or_else(|| shown.clone())
    } else {
        shown.clone()
    };
    let width = ui
        .painter()
        .layout_no_wrap("88.8".into(), theme::font(13.5), theme::text())
        .size()
        .x
        + 2.0 * ui.spacing().button_padding.x
        + 4.0;
    let response = ui
        .add(
            egui::TextEdit::singleline(&mut text)
                .id(edit_id)
                .desired_width(width)
                .align(egui::Align2::CENTER_CENTER),
        )
        .on_hover_text(trf(
            "Type a size from {} to {} pt",
            &[&pt_tenth(*sizes.start()), &pt_tenth(*sizes.end())],
        ));
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::TextInput, true, name);
        info.current_text_value = Some(format!("{shown} pt"));
        info
    });
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(text_id, text.clone()));
    }
    if response.lost_focus() {
        let kept = ui.input(|i| i.key_pressed(egui::Key::Escape));
        match super::fonts::FontChoice::typed_size(&text, sizes) {
            Some(typed) if !kept && (typed - size).abs() >= 0.05 => choice.size = typed,
            _ => {}
        }
        ui.data_mut(|d| d.remove::<String>(text_id));
    }
    ui.label("pt");
}

/// A slider that stops only at `labels`, drawn under it; `at` is where the
/// value falls between them and `selected` the stop it is on, if any.
/// Returns the stop picked by pointer or arrow keys.
fn stop_slider(
    ui: &mut egui::Ui,
    name: &str,
    labels: &[String],
    at: f32,
    selected: Option<usize>,
    width: f32,
) -> Option<usize> {
    let last = labels.len().saturating_sub(1);
    let galleys: Vec<_> = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap(l.clone(), theme::font(11.5), egui::Color32::PLACEHOLDER)
        })
        .collect();
    const HIT: f32 = 11.0;
    let label_h = galleys.first().map_or(0.0, |g| g.size().y);
    let track_h = 2.0 * HIT + 4.0;
    let inset = galleys.iter().map(|g| g.size().x / 2.0).fold(HIT, f32::max);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width.max(inset * 2.0 + 40.0), track_h + label_h + 2.0),
        egui::Sense::click_and_drag(),
    );
    let left = rect.left() + inset;
    let span = (rect.width() - 2.0 * inset).max(1.0);
    let x_of = |stop: f32| left + span * stop / last.max(1) as f32;
    let mut picked = None;
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if let Some(pos) = response.interact_pointer_pos() {
        if response.clicked() || response.dragged() {
            let stop = ((pos.x - left) / span * last as f32)
                .round()
                .clamp(0.0, last as f32);
            picked = Some(stop as usize);
        }
    }
    if response.has_focus() {
        // The arrow keys move the slider, not the focus.
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
        let (back, on) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp),
            )
        });
        // From between two stops, the next one that way.
        let at = selected.map_or(at, |s| s as f32);
        let lower = (at - 0.001).floor();
        let upper = (at + 0.001).ceil();
        if back && lower >= 0.0 {
            picked = Some((lower as usize).min(last));
        } else if on && upper <= last as f32 {
            picked = Some(upper as usize);
        }
    }
    let picked = picked.filter(|&s| Some(s) != selected);
    let value = picked
        .or(selected)
        .and_then(|s| labels.get(s))
        .cloned()
        .unwrap_or_default();
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Slider, true, name);
        info.current_text_value = Some(value.clone());
        info
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let y = rect.top() + track_h / 2.0;
        let at = picked.map_or(at, |s| s as f32).clamp(0.0, last as f32);
        let hx = x_of(at);
        let half = theme::RAIL_HEIGHT / 2.0;
        let track = |a: f32, b: f32, color: egui::Color32| {
            painter.rect_filled(
                egui::Rect::from_min_max(egui::pos2(a, y - half), egui::pos2(b, y + half)),
                half,
                color,
            );
        };
        track(x_of(0.0), x_of(last as f32), theme::rail_fill());
        track(x_of(0.0), hx, theme::accent());
        for (i, galley) in galleys.into_iter().enumerate() {
            let x = x_of(i as f32);
            let reached = i as f32 <= at + 0.001;
            painter.circle_filled(
                egui::pos2(x, y),
                3.0 * 0.8,
                if reached {
                    theme::accent()
                } else {
                    theme::muted()
                },
            );
            let on = picked.or(selected) == Some(i);
            painter.galley(
                egui::pos2(x - galley.size().x / 2.0, rect.top() + track_h + 2.0),
                galley,
                if on { theme::accent() } else { theme::muted() },
            );
        }
        let hovered = response.hovered() || response.dragged();
        // No ring of its own on a click: as on every other slider, the
        // keyboard focus ring marks it only while Tab moves the focus.
        theme::paint_knob(painter, egui::pos2(hx, y), hovered);
    }
    if picked.is_some() {
        ui.ctx().request_repaint();
    }
    picked
}

pub(super) fn heading(ui: &mut egui::Ui, title: &str) {
    let first = ui.min_rect().height() < 1.0;
    ui.add_space(if first { 0.0 } else { 12.0 });
    ui.label(
        RichText::new(title)
            .size(theme::px(14.5))
            .strong()
            .color(theme::text()),
    );
}

pub(super) fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .size(theme::px(12.5))
                .color(theme::muted()),
        )
        .wrap(),
    );
}

/// Folder path with its size and a button that opens it.
fn location(ui: &mut egui::Ui, path: &Path, size: &str) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("Open folder")).clicked() {
                let _ = std::fs::create_dir_all(path);
                let _ = open::that(path);
            }
            ui.label(RichText::new(size).strong().color(theme::text()));
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let text = display_path(path);
                ui.add(
                    egui::Label::new(
                        RichText::new(&text)
                            .monospace()
                            .size(theme::px(11.5))
                            .color(theme::muted()),
                    )
                    .truncate(),
                )
                .on_hover_text(text);
            });
        });
    });
}

/// The settings file's path with its size and a button that shows it in
/// the file manager.
fn settings_file(ui: &mut egui::Ui, path: &Path) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button(tr("Show in folder")).clicked() {
                crate::shell::reveal(&path.display().to_string());
            }
            ui.label(
                RichText::new(format_bytes(file_size(path)))
                    .strong()
                    .color(theme::text()),
            );
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let text = display_path(path);
                ui.add(
                    egui::Label::new(
                        RichText::new(&text)
                            .monospace()
                            .size(theme::px(11.5))
                            .color(theme::muted()),
                    )
                    .truncate(),
                )
                .on_hover_text(text);
            });
        });
    });
}

/// `.jpg  .jpeg`, shortened for the long RAW and video lists.
fn extension_list(kind: FileType) -> String {
    const SHOWN: usize = 6;
    let extensions = kind.extensions();
    let mut text = extensions
        .iter()
        .take(SHOWN)
        .map(|ext| format!(".{ext}"))
        .collect::<Vec<_>>()
        .join("  ");
    if extensions.len() > SHOWN {
        text.push_str(&format!("  +{}", extensions.len() - SHOWN));
    }
    text
}

/// Unix seconds as local date and time, e.g. `2026-10-23 09:58`.
pub(super) fn local_time(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

pub(super) fn display_path(path: &Path) -> String {
    path.display()
        .to_string()
        .trim_start_matches(r"\\?\")
        .to_string()
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |meta| meta.len())
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack: Vec<PathBuf> = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => stack.push(entry.path()),
                Ok(meta) => total += meta.len(),
                Err(_) => {}
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_controls_stay_vertically_aligned() {
        for (width, row_height) in [(520.0, 28.0), (520.0, 48.0), (320.0, 48.0)] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            egui_extras::install_image_loaders(&ctx);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width + 32.0, 240.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.set_width(width);
                    ui.spacing_mut().interact_size.y = row_height;
                    font_row(
                        ui,
                        ("test-font-row", "Example"),
                        &mut super::super::fonts::FontChoice::default(),
                        "Example font",
                        (13.0, "System (13 pt)"),
                        super::super::fonts::UI_SIZES,
                        100.0,
                    );
                });
            });
            output.textures_delta.clear();
            let tree = output.platform_output.accesskit_update.unwrap();
            let center_y = |label: String| {
                let bounds = tree
                    .nodes
                    .iter()
                    .find_map(|(_, node)| {
                        (node.label() == Some(label.as_str()))
                            .then(|| node.bounds())
                            .flatten()
                    })
                    .unwrap_or_else(|| panic!("missing {label}"));
                (bounds.y0 + bounds.y1) / 2.0
            };
            let family = center_y(format!("Example — {}: Example font", tr("Fonts")));
            let size = center_y(format!("Example — {} — {}", tr("Fonts"), tr("Size")));
            let reset = center_y(format!("Example — {}", tr("Use the default font and size")));
            assert!((size - reset).abs() <= 0.5, "size {size}, reset {reset}");
            if width >= 520.0 {
                assert!((family - size).abs() <= 0.5, "family {family}, size {size}");
            } else {
                assert!(family < size, "family {family}, size {size}");
            }
        }
    }

    #[test]
    fn a_thread_that_ends_without_an_answer_counts_as_failed() {
        let (sender, receiver) = crossbeam_channel::bounded::<Result<(), String>>(1);
        assert!(finished(&receiver, "The restore stopped unexpectedly").is_none());
        drop(sender);
        assert_eq!(
            finished(&receiver, "The restore stopped unexpectedly"),
            Some(Err("The restore stopped unexpectedly".to_owned()))
        );
    }

    #[test]
    fn measures_folders_recursively() {
        let dir = std::env::temp_dir().join(format!("picasso-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/b")).unwrap();
        std::fs::write(dir.join("one"), [0; 10]).unwrap();
        std::fs::write(dir.join("a/b/two"), [0; 32]).unwrap();
        assert_eq!(dir_size(&dir), 42);
        assert_eq!(dir_size(&dir.join("missing")), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
