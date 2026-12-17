//! Help & Shortcuts dialog, opened with F1, `?`, or the help button in the
//! header and the viewer toolbar.

use std::path::Path;

use eframe::egui::{self, Key, Margin, Modifiers, RichText, Stroke, Vec2};

use crate::i18n::{tr, trf};

use super::{about, theme};

/// Inputs that do the same thing, and what they do.
type Shortcut = (&'static [&'static str], &'static str);
/// Heading and rows of one part of the app.
type Section = (&'static str, &'static [Shortcut]);

const KEYBOARD: &[Section] = &[
    (
        "General",
        &[
            (&["F1", "?"], "Open or close help"),
            (&["Ctrl+,"], "Open settings"),
            (&["Esc"], "Close a dialog or go back"),
            (&["Alt+←", "Alt+→"], "Go back / forward"),
            (
                &["Tab", "Shift+Tab"],
                "Move to the next or previous control",
            ),
            (&["Enter", "Space"], "Use the control the keyboard is on"),
            (&["F5"], "Rescan folders"),
            (&["F11"], "Fullscreen"),
            (&["Ctrl+F"], "Search photos"),
            (&["↑ ↓, Enter"], "Pick a recent search in the search box"),
            (&["Ctrl+C"], "Copy picture"),
            (&["Ctrl+Shift+C"], "Copy edit settings"),
            (&["Ctrl+Shift+V"], "Paste settings"),
        ],
    ),
    (
        "Library",
        &[
            (&["← → ↑ ↓"], "Move the selection"),
            (&["Ctrl+A"], "Select all photos"),
            (&["Enter"], "Open the selected photo"),
            (&["Space"], "Quick look at the selected photo"),
            (&["E"], "Edit the selected photo"),
            (&["S"], "Add/Remove Star"),
            (&["R", "Ctrl+]"], "Rotate Clockwise"),
            (&["Shift+R", "Ctrl+["], "Rotate Counterclockwise"),
            (&["I"], "Info and map panel"),
            (&["Delete"], "Move to trash"),
        ],
    ),
    (
        "Trip",
        &[
            (&["Alt+1 … Alt+9"], "Put the selected photos in that day"),
            (&["Alt+0"], "Take the selected photos out of their day"),
            (
                &["Alt+↑", "Alt+↓"],
                "Move the selected photos earlier / later in the day",
            ),
            (
                &["Alt+Home", "Alt+End"],
                "Move the selected photos to the start / end of the day",
            ),
            (&["Ctrl+Z"], "Undo the last move to a day"),
        ],
    ),
    (
        "Viewer",
        &[
            (&["←", "→"], "Previous / next photo"),
            (&["Home", "End"], "First / last photo"),
            (&["+", "−"], "Zoom in / out"),
            (&["0"], "Fit"),
            (&["1"], "Actual size"),
            (&["Space"], "Start or pause the slideshow"),
            (&["Shift+S"], "Shuffle the slideshow"),
            (&["I"], "Details, histogram, and EXIF"),
            (&["Esc"], "Back to the library"),
        ],
    ),
    (
        "Video",
        &[(&["Space"], "Play or pause"), (&["M"], "Mute or unmute")],
    ),
    (
        "Editor",
        &[
            (&["E"], "Open or close the editor"),
            (&["Ctrl+Z"], "Undo"),
            (&["Ctrl+Y", "Ctrl+Shift+Z"], "Redo"),
            (&["\\"], "Show the original"),
            (&["Y"], "Before and after side by side"),
            (&["Shift+Y"], "Before and after split view"),
            (&["J"], "Show clipped highlights and shadows"),
            (&["Shift+A"], "Auto adjust"),
            (&["C"], "Crop & straighten"),
            (&["T"], "Transform with four corners"),
            (&["Enter"], "Finish cropping"),
            (&["Esc"], "Leave the tool or close the editor"),
        ],
    ),
    (
        "GPS track editor",
        &[
            (&["V"], "Move and add points"),
            (&["R"], "Select points with a box"),
            (&["Delete"], "Remove the selected points"),
            (&["←", "→"], "Previous / next point"),
            (
                &["1", "2", "3", "4"],
                "Whole track, start, end, highest point",
            ),
            (&["Ctrl+Z"], "Undo"),
            (&["Ctrl+Y", "Ctrl+Shift+Z"], "Redo"),
            (&["Ctrl+S"], "Save a copy"),
            (&["Esc"], "Leave the tool or close the editor"),
        ],
    ),
];

/// Mouse inputs are translated; a `Ctrl+` or `Shift+` prefix is kept as is.
const MOUSE: &[Section] = &[
    (
        "Library",
        &[
            (&["Click"], "Select a photo"),
            (&["Ctrl+Click"], "Add or remove from the selection"),
            (&["Shift+Click"], "Select a range"),
            (&["Double-click"], "Open the photo"),
            (&["Right-click"], "Photo, folder, and album menu"),
            (&["Drag & drop"], "Add a folder to the library"),
            (&["Drag"], "Drag photos to another app (macOS and Windows)"),
            (&["Ctrl+Wheel", "Pinch"], "Thumbnail size"),
            (&["Back button", "Forward button"], "Go back / forward"),
        ],
    ),
    (
        "Viewer",
        &[
            (&["Wheel", "Pinch"], "Zoom at the pointer"),
            (&["Drag"], "Pan a zoomed photo"),
            (&["Double-click"], "Switch between fit and actual size"),
            (&["Click"], "Play or pause a video"),
        ],
    ),
    (
        "Map",
        &[
            (&["Drag"], "Move the map"),
            (&["Wheel"], "Zoom the map"),
            (&["Click"], "Select the photo on a pin"),
            (&["Double-click"], "Open the photo on a pin"),
        ],
    ),
    (
        "Editor",
        &[
            (&["Double-click"], "Reset a slider"),
            (&["Drag"], "Move or resize the crop"),
            (&["Double-click"], "Finish cropping"),
            (&["Click", "Drag"], "Add or move a curve point"),
            (&["Double-click"], "Remove a curve point"),
            (&["Drag"], "Move or reshape a mask"),
        ],
    ),
    (
        "GPS track editor",
        &[
            (&["Drag"], "Move a point, or the map"),
            (&["Click"], "Add a point on the line"),
            (
                &["Ctrl+Click", "Shift+Click"],
                "Add or remove from the selection",
            ),
            (&["Right-click"], "Remove a point"),
            (&["Wheel", "Pinch"], "Zoom at the pointer"),
        ],
    ),
];

const KEYS_WIDTH: f32 = 170.0;
const ACTION_WIDTH: f32 = 250.0;
const GAP: f32 = 12.0;
const PANEL_MARGIN: i8 = theme::CARD_MARGIN.left;
/// Outer width of one panel, including its margin and outline.
/// Width of the keys column, grown with bigger text.
fn keys_width() -> f32 {
    theme::scaled(KEYS_WIDTH)
}

/// Width of the actions column, grown with bigger text.
fn action_width() -> f32 {
    theme::scaled(ACTION_WIDTH)
}

/// Width of one panel of shortcuts.
fn panel_width() -> f32 {
    keys_width() + GAP + action_width() + 2.0 * PANEL_MARGIN as f32 + 2.0
}

/// Draws the dialog with `library`, the folder holding the database, at the
/// bottom. Returns true once it should close.
pub(super) fn show(ctx: &egui::Context, library: &Path, logo: &egui::TextureHandle) -> bool {
    let mut close = ctx.input_mut(|input| {
        input.consume_key(Modifiers::NONE, Key::F1)
            || input.consume_key(Modifiers::NONE, Key::Questionmark)
    });
    let screen = ctx.content_rect();
    let side_by_side = screen.width() >= 2.0 * panel_width() + GAP + 120.0;
    let content = if side_by_side {
        2.0 * panel_width() + GAP
    } else {
        panel_width()
    };
    let max_height = (screen.height() - 140.0).max(200.0);
    let response = egui::Modal::new(egui::Id::unique("help"))
        .frame(about::dialog_frame())
        .show(ctx, |ui| {
            // The panels, the margins around them, and the scroll bar, so
            // the title bar spans the whole dialog.
            ui.set_width(content + 42.0 + ui.spacing().scroll.allocated_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            about::title_bar(ui, logo, tr("Help & Shortcuts"), &mut close);
            egui::Frame::new()
                .inner_margin(Margin {
                    left: 16,
                    right: 10,
                    top: 14,
                    bottom: 16,
                })
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(max_height)
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::splat(GAP);
                                if side_by_side {
                                    panel(ui, tr("Keyboard"), KEYBOARD, false);
                                    panel(ui, tr("Mouse / trackpad"), MOUSE, true);
                                } else {
                                    ui.vertical(|ui| {
                                        panel(ui, tr("Keyboard"), KEYBOARD, false);
                                        panel(ui, tr("Mouse / trackpad"), MOUSE, true);
                                    });
                                }
                                // Room for the scroll bar.
                                ui.add_space(4.0);
                            });
                        });
                    ui.add_space(12.0);
                    let path = library.display().to_string();
                    let path = path.trim_start_matches(r"\\?\");
                    ui.label(
                        RichText::new(trf("Library: {}", &[&path]))
                            .size(theme::px(11.5))
                            .color(theme::muted()),
                    );
                });
        });
    close || response.should_close()
}

/// Size of a dialog's close button, in its title bar.
pub(super) const CLOSE_SIZE: f32 = 28.0;

/// Outlined box with an upper-case `title` and one block per section.
fn panel(ui: &mut egui::Ui, title: &str, sections: &[Section], mouse: bool) {
    egui::Frame::new()
        .fill(theme::tray())
        .stroke(Stroke::new(1.0, theme::hairline()))
        .corner_radius(theme::CARD_RADIUS)
        .inner_margin(theme::CARD_MARGIN)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(keys_width() + GAP + action_width());
                ui.spacing_mut().item_spacing = Vec2::new(GAP, 6.0);
                ui.spacing_mut().interact_size.y = 18.0;
                ui.label(
                    RichText::new(title.to_uppercase())
                        .size(theme::px(12.0))
                        .strong()
                        .color(theme::muted()),
                );
                for (heading, rows) in sections {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(tr(heading))
                            .size(theme::px(12.5))
                            .strong()
                            .color(theme::text()),
                    );
                    for (inputs, action) in *rows {
                        row(ui, &input_text(inputs, mouse), tr(action));
                    }
                }
            });
        });
}

fn row(ui: &mut egui::Ui, inputs: &str, action: &str) {
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(keys_width(), 0.0),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                ui.set_width(keys_width());
                keycap(ui, inputs);
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new(action_width(), 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(action_width());
                ui.add_space(1.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(action)
                            .size(theme::px(13.0))
                            .color(theme::text()),
                    )
                    .wrap(),
                );
            },
        );
    });
}

/// Inputs joined with " / ". Ctrl reads as ⌘ and Alt as ⌥ on macOS, where
/// the same shortcuts use the Command and Option keys.
fn input_text(inputs: &[&'static str], mouse: bool) -> String {
    let text = inputs
        .iter()
        .map(|&input| match input.rfind('+') {
            Some(at) if mouse => {
                let (modifiers, gesture) = input.split_at(at + 1);
                format!("{modifiers}{}", tr(gesture))
            }
            _ if mouse => tr(input).to_string(),
            _ => input.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" / ");
    if cfg!(target_os = "macos") {
        text.replace("Ctrl+", "⌘").replace("Alt+", "⌥")
    } else {
        text
    }
}

/// Key cap in the link color. Latin text uses the monospace font, which has
/// no CJK glyphs, so translated gestures in those scripts stay proportional.
fn keycap(ui: &mut egui::Ui, text: &str) {
    let latin = text.chars().all(|c| (c as u32) < 0x2E80);
    let font = if latin {
        theme::mono(11.5)
    } else {
        theme::font(12.0)
    };
    let color = ui.visuals().hyperlink_color;
    // Alternatives too long for the column, as "Back button / Forward
    // button", go one above the other.
    let wide = ui
        .fonts_mut(|fonts| fonts.layout_no_wrap(text.to_owned(), font.clone(), color))
        .size()
        .x;
    let text = if wide + 12.0 > ui.available_width() {
        text.replace(" / ", " /\n")
    } else {
        text.to_owned()
    };
    egui::Frame::new()
        .fill(theme::well())
        .corner_radius(theme::CHIP_RADIUS)
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(font).color(color))
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_heading_and_action_is_translated() {
        // Shown through a variable, so the scan of `tr` calls in the source can't see them.
        // Japanese, where no word stays as it is in English.
        crate::i18n::set_for_thread(Some(crate::i18n::Lang::Japanese));
        let mut missing = Vec::new();
        for (heading, rows) in KEYBOARD.iter().chain(MOUSE) {
            let texts = std::iter::once(*heading).chain(rows.iter().map(|(_, action)| *action));
            missing.extend(texts.filter(|text| tr(text) == *text));
        }
        crate::i18n::set_for_thread(None);
        assert!(missing.is_empty(), "{missing:?}");
    }
}
