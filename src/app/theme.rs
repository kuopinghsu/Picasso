//! Light and dark color themes shared by every page.
//!
//! Colors that depend on the theme are read through functions such as
//! [`text`] and [`accent`]; the constants below look the same in both.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
#[cfg(not(test))]
use std::sync::RwLock;

use super::theme_file::CustomTheme;

use crate::i18n::tr;

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Pos2, Rect, Shadow, Stroke, TextStyle, Vec2,
};

// The built-in colors that look the same in either theme; pages read them
// through the functions below, which follow the theme in use.
/// Lagoon teal, dark enough for white text on it: see [`button`].
const ACCENT: Color32 = Color32::from_rgb(0x09, 0x72, 0x7B);
const GOLD: Color32 = Color32::from_rgb(0xE9, 0xA3, 0x20);
const PIN: Color32 = Color32::from_rgb(0xE5, 0x53, 0x3D);
const GREEN: Color32 = Color32::from_rgb(0x10, 0xB9, 0x81);
const STAR: Color32 = Color32::from_rgb(0xF5, 0xB4, 0x00);
const FOLDER: Color32 = Color32::from_rgb(0xF2, 0xB5, 0x3B);
const ALBUM: Color32 = Color32::from_rgb(0x8B, 0x5C, 0xF6);
const DANGER: Color32 = Color32::from_rgb(0xD9, 0x3A, 0x3A);
/// Marks drawn over a photo or on a dark badge, in either theme.
pub const WHITE: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);

// Corner rounding, from the smallest shapes to the largest, so that things
// of a kind are rounded alike on every page.
/// Small labels on a panel: badges, key caps, a row's stripe.
pub const CHIP_RADIUS: u8 = 4;
/// Buttons, fields, and the other controls.
pub const RADIUS: u8 = 6;
/// Cards that group part of a page, menus and popups, and the highlight on
/// a list's rows taller than a control. A row as tall as a control is
/// highlighted like one, with [`RADIUS`].
pub const CARD_RADIUS: u8 = 8;
/// Thumbnails in the grid.
pub const THUMB_RADIUS: u8 = 8;
/// Thumbnails in a strip: the viewer's film strip and the tray.
pub const SMALL_THUMB_RADIUS: u8 = 5;
/// Windows and dialogs.
pub const DIALOG_RADIUS: u8 = 12;

/// Padding inside a card.
pub const CARD_MARGIN: egui::Margin = egui::Margin::symmetric(12, 10);
/// Padding around a dialog's body, under its title bar.
pub const DIALOG_MARGIN: egui::Margin = egui::Margin::symmetric(20, 14);
/// Padding inside a toolbar or a bar laid over the stage.
pub const TOOLBAR_MARGIN: egui::Margin = egui::Margin::symmetric(14, 9);
/// Padding inside a side panel.
pub const PANEL_MARGIN: egui::Margin = egui::Margin::same(12);
/// Space between a dialog's content and its row of buttons.
pub const ACTIONS_GAP: f32 = 12.0;

/// The theme the user picked. `System` follows the operating system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn code(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    pub fn from_code(code: &str) -> ThemeMode {
        match code {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            _ => ThemeMode::System,
        }
    }

    /// English label, translated with `tr` where shown.
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "System theme",
            ThemeMode::Light => "Light theme",
            ThemeMode::Dark => "Dark theme",
        }
    }

    /// True when this mode shows the dark palette on a system that is dark
    /// when `system_dark` is.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            ThemeMode::System => system_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }
}

/// Every color that changes with the theme. The built-in ones are
/// [`LIGHT`] and [`DARK`]; a theme from the theme editor changes some of
/// them (see [`super::theme_file`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Library page and dialogs.
    pub bg: Color32,
    /// Header and viewer toolbar.
    pub toolbar: Color32,
    /// Status bar at the bottom of the library.
    pub tray: Color32,
    /// Folder list, side panels, and the editor.
    pub sidebar: Color32,
    /// Behind the photo in the viewer.
    pub stage: Color32,
    /// Inset areas such as the histogram and the curve graph.
    pub well: Color32,
    pub select: Color32,
    pub hover: Color32,
    pub placeholder: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub hairline: Color32,
    /// Text, outlines, and charts in the accent color.
    pub accent: Color32,
    /// Filled buttons and the keyboard focus ring.
    pub button: Color32,
    /// Text on filled buttons.
    pub on_button: Color32,
    /// Windows over the page, such as menus and floating dialogs.
    pub window: Color32,
    /// Text fields and other sunken controls.
    pub field: Color32,
    /// Stripes of striped lists.
    pub faint: Color32,
    /// Selected text.
    pub selection: Color32,
    /// Buttons at rest: fill, the fill of checkboxes and slider rails, and
    /// outline.
    pub control: Color32,
    pub control_fill: Color32,
    pub control_line: Color32,
    /// Controls under the pointer: fill and outline.
    pub control_hover: Color32,
    pub control_hover_line: Color32,
    /// Controls being pressed: fill and outline.
    pub control_active: Color32,
    pub control_active_line: Color32,
    /// Errors, warnings, and buttons that delete; white text goes on it.
    pub danger: Color32,
    /// Map pins and everything about where photos were taken.
    pub pin: Color32,
    /// Golden-hour amber: places with photos on the travel map, and the
    /// marks that lead there.
    pub gold: Color32,
    /// Green of Statistics, from its sidebar icon to its charts.
    pub green: Color32,
    pub star: Color32,
    pub folder: Color32,
    pub album: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Paper and sand: near-neutral so photos keep their color, a touch warm.
pub const LIGHT: Palette = Palette {
    bg: rgb(0xFDFDFB),
    toolbar: rgb(0xFDFDFB),
    tray: rgb(0xF8F7F4),
    sidebar: rgb(0xF5F4F0),
    stage: rgb(0xE8E7E3),
    well: rgb(0xECEBE6),
    select: rgb(0xDCEFF0),
    hover: rgb(0xEDECE7),
    placeholder: rgb(0xEEEDE9),
    text: rgb(0x1C2124),
    muted: rgb(0x63686C),
    hairline: rgb(0xE3E1DB),
    accent: ACCENT,
    button: ACCENT,
    on_button: WHITE,
    window: WHITE,
    field: WHITE,
    faint: rgb(0xF5F4F0),
    selection: rgb(0xDCEFF0),
    control: rgb(0xF1F0EC),
    control_fill: rgb(0xE3E1DB),
    control_line: rgb(0xD8D6CF),
    control_hover: rgb(0xEBEAE5),
    control_hover_line: rgb(0xC8C6BE),
    control_active: rgb(0xDEDCD5),
    control_active_line: rgb(0xB8B5AC),
    danger: DANGER,
    pin: PIN,
    gold: GOLD,
    green: GREEN,
    star: STAR,
    folder: FOLDER,
    album: ALBUM,
};

/// Night sea: charcoal with a little blue-green, the same steps as light.
pub const DARK: Palette = Palette {
    bg: rgb(0x111517),
    toolbar: rgb(0x151A1C),
    tray: rgb(0x151A1C),
    sidebar: rgb(0x191F22),
    stage: rgb(0x0C0F10),
    well: rgb(0x22292C),
    select: rgb(0x10393D),
    hover: rgb(0x283033),
    placeholder: rgb(0x242B2E),
    text: rgb(0xE6EAEB),
    muted: rgb(0x98A3A7),
    hairline: rgb(0x2A3235),
    accent: rgb(0x3FB5BF),
    button: ACCENT,
    on_button: WHITE,
    window: rgb(0x191F22),
    field: rgb(0x20272A),
    faint: rgb(0x20272A),
    selection: rgb(0x17555B),
    control: rgb(0x242B2E),
    control_fill: rgb(0x2E3639),
    control_line: rgb(0x2E3639),
    control_hover: rgb(0x31393C),
    control_hover_line: rgb(0x414B4F),
    control_active: rgb(0x3A4447),
    control_active_line: rgb(0x4A5559),
    danger: DANGER,
    pin: PIN,
    gold: GOLD,
    green: GREEN,
    star: STAR,
    folder: FOLDER,
    album: ALBUM,
};

/// The built-in palette of the dark or light theme.
pub fn built_in(dark: bool) -> Palette {
    if dark {
        DARK
    } else {
        LIGHT
    }
}

/// The built-in palette of the dark or light theme with the colors `theme`
/// changes.
pub fn custom_palette(dark: bool, theme: &CustomTheme) -> Palette {
    let mut palette = built_in(dark);
    theme.apply(&mut palette);
    palette
}

// Which palette is on screen, and the palettes in use, light then dark.
// Tests keep their own on each thread, so one that changes the colors or
// switches light and dark never changes another's.
#[cfg(not(test))]
static DARK_ACTIVE: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static ACTIVE: RwLock<[Palette; 2]> = RwLock::new([LIGHT, DARK]);
#[cfg(test)]
thread_local! {
    static DARK_ACTIVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static ACTIVE: std::cell::Cell<[Palette; 2]> = const { std::cell::Cell::new([LIGHT, DARK]) };
}

fn palettes() -> [Palette; 2] {
    #[cfg(not(test))]
    return ACTIVE.read().map_or([LIGHT, DARK], |palettes| *palettes);
    #[cfg(test)]
    ACTIVE.get()
}

/// The palette of the dark or light theme as it is shown, with the colors
/// of the theme in use.
pub fn palette_of(dark: bool) -> Palette {
    palettes()[usize::from(dark)]
}

fn palette() -> Palette {
    palette_of(is_dark())
}

/// Shows every page in the built-in colors changed by `light` and `dark`.
pub fn set_custom(ctx: &egui::Context, light: &CustomTheme, dark: &CustomTheme) {
    let palettes = [custom_palette(false, light), custom_palette(true, dark)];
    if palettes == self::palettes() {
        return;
    }
    #[cfg(not(test))]
    if let Ok(mut active) = ACTIVE.write() {
        *active = palettes;
    }
    #[cfg(test)]
    ACTIVE.set(palettes);
    // Restyled in the theme it shows, leaving which theme that is as it is.
    let dark = ctx.global_style().visuals.dark_mode;
    ctx.all_styles_mut(|style| style.visuals = visuals(dark));
}

pub fn is_dark() -> bool {
    #[cfg(not(test))]
    {
        DARK_ACTIVE.load(Ordering::Relaxed)
    }
    #[cfg(test)]
    {
        DARK_ACTIVE.get()
    }
}

pub fn bg() -> Color32 {
    palette().bg
}
pub fn toolbar() -> Color32 {
    palette().toolbar
}
pub fn tray() -> Color32 {
    palette().tray
}
pub fn sidebar() -> Color32 {
    palette().sidebar
}
pub fn stage() -> Color32 {
    palette().stage
}
pub fn well() -> Color32 {
    palette().well
}
pub fn select() -> Color32 {
    palette().select
}
pub fn hover() -> Color32 {
    palette().hover
}
pub fn placeholder() -> Color32 {
    palette().placeholder
}
pub fn text() -> Color32 {
    palette().text
}
pub fn muted() -> Color32 {
    palette().muted
}
pub fn hairline() -> Color32 {
    palette().hairline
}
/// The accent for text, outlines, and charts on the page: lagoon teal on
/// light, a brighter teal on dark so small text and thin lines still read.
pub fn accent() -> Color32 {
    palette().accent
}
/// Lagoon teal unless a theme changes it, dark enough for white text on it
/// (or the theme's text on buttons): filled buttons, the keyboard focus ring,
/// selection rings, and marks over photos or map tiles. For text and thin
/// marks on the page itself, use [`accent`].
pub fn button() -> Color32 {
    palette().button
}
/// Errors, warnings, and buttons that delete, with white text on them.
pub fn danger() -> Color32 {
    palette().danger
}
/// Coral red of map pins and of everything about where photos were taken.
pub fn pin() -> Color32 {
    palette().pin
}
/// Golden-hour amber: places with photos on the travel map, and the marks
/// that lead there.
pub fn gold() -> Color32 {
    palette().gold
}
/// Green of Statistics, from its sidebar icon to its charts.
pub fn green() -> Color32 {
    palette().green
}
pub fn star() -> Color32 {
    palette().star
}
pub fn folder() -> Color32 {
    palette().folder
}
pub fn album() -> Color32 {
    palette().album
}

/// Translucent tint that stands out from the current background: white on
/// the dark theme, black on the light one.
pub fn overlay(alpha: u8) -> Color32 {
    if is_dark() {
        Color32::from_white_alpha(alpha)
    } else {
        Color32::from_black_alpha(alpha)
    }
}

/// Body text of the interface, in egui points, as bits; 0 until
/// [`set_ui_px`], for the size the type scale was made for.
static UI_PX: AtomicU32 = AtomicU32::new(0);
/// Body text of the Story editor, in egui points, as bits; 0 until
/// [`set_story_px`].
static STORY_PX: AtomicU32 = AtomicU32::new(0);
/// Whether the Story editor's font families are installed: before, its
/// text is set in the interface font.
static STORY_FAMILY: AtomicBool = AtomicBool::new(false);

/// The family of the Story editor's text.
pub const STORY: &str = "story";
/// Its bold face, or its regular one where it has none.
pub const STORY_BOLD: &str = "story-bold";
/// egui's own fonts alone, for symbols such as ☆ and ▶: drawn the same on
/// every system, where an interface font with its own, as a Chinese one on
/// Windows, would draw them thin or as emoji.
pub const SYMBOLS: &str = "symbols";

/// The family of [`SYMBOLS`], once installed.
fn symbol_family() -> egui::FontFamily {
    if STORY_FAMILY.load(Ordering::Relaxed) {
        egui::FontFamily::Name(SYMBOLS.into())
    } else {
        egui::FontFamily::Proportional
    }
}

/// `text`, a symbol, in the [`SYMBOLS`] family at the size of where it goes.
pub fn symbol(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).family(symbol_family())
}

/// The [`SYMBOLS`] family at `size` egui points.
pub fn symbol_font(size: f32) -> FontId {
    FontId::new(size, symbol_family())
}

/// Body text of the Story editor at the size its type scale was made for.
pub const STORY_CLASSIC_PX: f32 = 16.0;

/// Body text of the interface is `px` egui points from now on; [`apply`]
/// after it has the style follow.
pub fn set_ui_px(px: f32) {
    UI_PX.store(px.to_bits(), Ordering::Relaxed);
}

/// Body text of the Story editor is `px` egui points from now on.
pub fn set_story_px(px: f32) {
    STORY_PX.store(px.to_bits(), Ordering::Relaxed);
}

/// The Story editor's own families are installed from now on, or not.
pub fn set_story_family(installed: bool) {
    STORY_FAMILY.store(installed, Ordering::Relaxed);
}

/// The interface size against the size the type scale was made for.
pub fn ui_scale() -> f32 {
    let px = f32::from_bits(UI_PX.load(Ordering::Relaxed));
    if px > 0.0 {
        px / super::system_fonts::CLASSIC_PX
    } else {
        1.0
    }
}

/// Text of `classic` points at the interface size in use.
pub fn px(classic: f32) -> f32 {
    classic * ui_scale()
}

/// The interface font at `classic` points, scaled as [`px`].
pub fn font(classic: f32) -> FontId {
    FontId::proportional(px(classic))
}

/// A width laid out for the interface at its classic size, grown with
/// bigger text so that its labels still fit; it never shrinks below the
/// width it was made for.
pub fn scaled(width: f32) -> f32 {
    (width * ui_scale().max(1.0)).round()
}

/// The fixed-width font at `classic` points, scaled as [`px`].
pub fn mono(classic: f32) -> FontId {
    FontId::monospace(px(classic))
}

/// How much taller controls are than at the size the type scale was made
/// for, so that bigger text fits: a row of text is about 1.3 times its
/// size. Controls never shrink, as their icons keep their size.
pub fn grow() -> f32 {
    ((px(super::system_fonts::CLASSIC_PX) - super::system_fonts::CLASSIC_PX) * 1.3)
        .max(0.0)
        .round()
}

/// The Story editor's font at `classic` points, scaled to its size in use;
/// with `bold`, its bold face.
pub fn story_font(classic: f32, bold: bool) -> FontId {
    let px = f32::from_bits(STORY_PX.load(Ordering::Relaxed));
    let size = if px > 0.0 {
        classic * px / STORY_CLASSIC_PX
    } else {
        classic
    };
    let family = if !STORY_FAMILY.load(Ordering::Relaxed) {
        egui::FontFamily::Proportional
    } else if bold {
        egui::FontFamily::Name(STORY_BOLD.into())
    } else {
        egui::FontFamily::Name(STORY.into())
    };
    FontId::new(size, family)
}

/// Fonts and spacing, set at startup and when the interface size changes.
pub fn apply(ctx: &egui::Context, dark: bool) {
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Body, font(13.5));
        style.text_styles.insert(TextStyle::Button, font(13.5));
        style.text_styles.insert(TextStyle::Small, font(11.0));
        style.text_styles.insert(TextStyle::Heading, font(20.0));
        style.text_styles.insert(TextStyle::Monospace, mono(13.0));
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 5.0);
        style.spacing.interact_size.y = 28.0 + grow();
        style.spacing.menu_margin = egui::Margin::same(6);
        style.spacing.window_margin = egui::Margin::same(18);
        // Scroll bars in a strip of their own beside the content. egui's
        // default bar floats over the content, where it covers the right
        // end of full-width controls such as sliders and takes their clicks.
        style.spacing.scroll = egui::style::ScrollStyle::solid();
    });
    set_dark(ctx, dark);
}

/// Gives the scroll areas `ui` shows next a thin bar floating over the
/// content instead of one beside it, for content that leaves room for the
/// bar itself or has no controls where it floats.
pub fn floating_scroll_bar(ui: &mut egui::Ui) {
    ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
}

/// Switches every page to the light or dark palette.
pub fn set_dark(ctx: &egui::Context, dark: bool) {
    #[cfg(not(test))]
    DARK_ACTIVE.store(dark, Ordering::Relaxed);
    #[cfg(test)]
    DARK_ACTIVE.set(dark);
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.all_styles_mut(|style| style.visuals = visuals(dark));
}

fn visuals(dark: bool) -> egui::Visuals {
    let p = palette_of(dark);
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.window;
    visuals.window_stroke = Stroke::new(1.0, p.hairline);
    visuals.window_corner_radius = CornerRadius::same(DIALOG_RADIUS);
    visuals.window_shadow = Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 110 } else { 36 }),
    };
    visuals.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 90 } else { 28 }),
    };
    visuals.menu_corner_radius = CornerRadius::same(CARD_RADIUS);
    visuals.extreme_bg_color = p.field;
    visuals.faint_bg_color = p.faint;
    visuals.selection.bg_fill = p.selection;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.hyperlink_color = p.accent;
    visuals.slider_trailing_fill = true;

    // Fill and outline of buttons and fields: resting, hovered, pressed, and
    // a menu or drop-down that is open.
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.hairline);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    widgets.inactive.weak_bg_fill = p.control;
    widgets.inactive.bg_fill = p.control_fill;
    widgets.inactive.bg_stroke = Stroke::new(1.0, p.control_line);
    widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    widgets.hovered.weak_bg_fill = p.control_hover;
    widgets.hovered.bg_fill = p.control_hover;
    widgets.hovered.bg_stroke = Stroke::new(1.0, p.control_hover_line);
    widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    widgets.active.weak_bg_fill = p.control_active;
    widgets.active.bg_fill = p.control_active;
    widgets.active.bg_stroke = Stroke::new(1.0, p.control_active_line);
    widgets.active.fg_stroke = Stroke::new(1.0, p.text);
    // An open menu or drop-down uses the hovered colors. egui's own open
    // state would otherwise keep its gray text and outline on that button.
    widgets.open.weak_bg_fill = p.control_hover;
    widgets.open.bg_fill = p.control_hover;
    widgets.open.bg_stroke = Stroke::new(1.0, p.control_hover_line);
    widgets.open.fg_stroke = Stroke::new(1.0, p.text);
    round_widgets(&mut visuals);
    visuals
}

fn round_widgets(visuals: &mut egui::Visuals) {
    let widgets = &mut visuals.widgets;
    for state in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = CornerRadius::same(RADIUS);
        state.expansion = 0.0;
    }
}

// ---- Sliders, check boxes, and radio buttons
//
// egui draws a slider's rail and handle, a check box, and a radio button in
// the same fill as the buttons, so a checked box or a slider's handle hardly
// stands out. Every one in Picasso is drawn here instead, the same way: an
// accent rail with a round white knob, and a box or circle filled with the
// accent once on.

/// Thickness of a slider's rail.
pub const RAIL_HEIGHT: f32 = 5.0;
/// Radius of a slider's knob at rest; it grows by a point under the pointer.
pub const KNOB_RADIUS: f32 = 8.0;

/// The empty part of a slider's rail.
pub fn rail_fill() -> Color32 {
    if is_dark() {
        Color32::from_rgb(0x44, 0x4E, 0x52)
    } else {
        Color32::from_rgb(0xD5, 0xD3, 0xCC)
    }
}

/// A slider's knob.
pub fn knob_fill() -> Color32 {
    if is_dark() {
        Color32::from_gray(200)
    } else {
        WHITE
    }
}

/// Paints a slider along `x` at height `y`: the rail, the accent from `from`
/// to `knob`, and the knob at `knob`, a little bigger when `hot`.
pub fn paint_slider(
    painter: &egui::Painter,
    x: egui::Rangef,
    y: f32,
    from: f32,
    knob: f32,
    hot: bool,
) {
    let rail = Rect::from_x_y_ranges(x, y - RAIL_HEIGHT / 2.0..=y + RAIL_HEIGHT / 2.0);
    painter.rect_filled(rail, RAIL_HEIGHT / 2.0, rail_fill());
    if (knob - from).abs() > 0.5 {
        let fill = Rect::from_x_y_ranges(from.min(knob)..=from.max(knob), rail.y_range());
        painter.rect_filled(fill, RAIL_HEIGHT / 2.0, accent());
    }
    paint_knob(painter, Pos2::new(knob, y), hot);
}

/// Paints a slider's knob at `center`, a little bigger when `hot`.
pub fn paint_knob(painter: &egui::Painter, center: Pos2, hot: bool) {
    let radius = KNOB_RADIUS + if hot { 1.0 } else { 0.0 };
    painter.circle_filled(
        center + Vec2::new(0.0, 1.0),
        radius,
        Color32::from_black_alpha(50),
    );
    painter.circle(center, radius, knob_fill(), Stroke::new(1.0, hairline()));
}

/// egui's slider, drawn as [`paint_slider`]: from [`slider`].
pub struct Slider<'a> {
    inner: egui::Slider<'a>,
    /// Where the value is along the range, from 0 to 1, once drawn.
    at: std::rc::Rc<std::cell::Cell<f32>>,
}

/// A slider for `value` in `range`, as [`egui::Slider::new`] makes one.
pub fn slider<'a, N: egui::emath::Numeric>(
    value: &'a mut N,
    range: std::ops::RangeInclusive<N>,
) -> Slider<'a> {
    let (low, high) = (range.start().to_f64(), range.end().to_f64());
    let at = std::rc::Rc::new(std::cell::Cell::new(0.0));
    let seen = at.clone();
    let mut inner = egui::Slider::from_get_set(low..=high, move |set| {
        if let Some(set) = set {
            *value = N::from_f64(set);
        }
        let now = value.to_f64();
        let t = if high > low {
            (now - low) / (high - low)
        } else {
            0.0
        };
        seen.set(t.clamp(0.0, 1.0) as f32);
        now
    });
    if N::INTEGRAL {
        inner = inner.integer();
    }
    Slider { inner, at }
}

impl Slider<'_> {
    pub fn show_value(mut self, show: bool) -> Self {
        self.inner = self.inner.show_value(show);
        self
    }

    pub fn suffix(mut self, suffix: impl Into<egui::WidgetText>) -> Self {
        self.inner = self.inner.suffix(suffix);
        self
    }

    pub fn fixed_decimals(mut self, decimals: usize) -> Self {
        self.inner = self.inner.fixed_decimals(decimals);
        self
    }

    pub fn text(mut self, text: impl Into<egui::WidgetText>) -> Self {
        self.inner = self.inner.text(text);
        self
    }
}

impl egui::Widget for Slider<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let width = ui.spacing().slider_width;
        let thickness = ui
            .text_style_height(&TextStyle::Body)
            .max(ui.spacing().interact_size.y);
        // egui's own rail and handle, left invisible; the number beside it
        // keeps its look, as only its text color is read from these.
        let response = ui
            .scope(|ui| {
                let widgets = &mut ui.visuals_mut().widgets;
                for state in [
                    &mut widgets.inactive,
                    &mut widgets.hovered,
                    &mut widgets.active,
                ] {
                    state.bg_fill = Color32::TRANSPARENT;
                    state.fg_stroke.width = 0.0;
                }
                ui.add(
                    self.inner
                        .trailing_fill(false)
                        .handle_shape(egui::style::HandleShape::Circle),
                )
            })
            .inner;
        if ui.is_rect_visible(response.rect) {
            let left = response.rect.left();
            // egui keeps the handle's center this far from each end.
            let inset = thickness / 2.5;
            let knob = egui::lerp(left + inset..=left + width - inset, self.at.get());
            paint_slider(
                ui.painter(),
                egui::Rangef::new(left, left + width),
                response.rect.center().y,
                left,
                knob,
                response.hovered() || response.dragged(),
            );
        }
        response
    }
}

/// Paints the box of a check box or the circle of a radio button over the one
/// egui drew in `response`, filled with the accent when `on`.
fn paint_mark(ui: &egui::Ui, response: &egui::Response, on: bool, round: bool, some: bool) {
    if !ui.is_rect_visible(response.rect) {
        return;
    }
    let size = ui.spacing().icon_width;
    let rect = Rect::from_center_size(
        Pos2::new(response.rect.left() + size / 2.0, response.rect.center().y),
        Vec2::splat(size),
    );
    let hot = response.hovered() || response.has_focus();
    let (fill, line) = if on || some {
        (accent(), accent())
    } else {
        let p = palette();
        (
            p.field,
            if hot {
                p.control_hover_line
            } else {
                p.control_line
            },
        )
    };
    let painter = ui.painter();
    let mark = palette().on_button;
    if round {
        let radius = size / 2.0;
        painter.circle(rect.center(), radius, fill, Stroke::new(1.0, line));
        if on {
            painter.circle_filled(rect.center(), radius * 0.38, mark);
        }
    } else {
        painter.rect(
            rect,
            CHIP_RADIUS,
            fill,
            Stroke::new(1.0, line),
            egui::StrokeKind::Inside,
        );
        let inner = rect.shrink(size * 0.24);
        if some && !on {
            painter.hline(inner.x_range(), inner.center().y, Stroke::new(2.0, mark));
        } else if on {
            painter.add(egui::Shape::line(
                vec![
                    Pos2::new(inner.left(), inner.center().y),
                    Pos2::new(inner.left() + inner.width() * 0.4, inner.bottom()),
                    Pos2::new(inner.right(), inner.top()),
                ],
                Stroke::new(2.0, mark),
            ));
        }
    }
}

/// A check box: [`egui::Checkbox`], drawn as every check box in Picasso is.
pub struct Checkbox<'a> {
    checked: &'a mut bool,
    text: egui::WidgetText,
    indeterminate: bool,
}

impl<'a> Checkbox<'a> {
    pub fn new(checked: &'a mut bool, text: impl Into<egui::WidgetText>) -> Self {
        Checkbox {
            checked,
            text: text.into(),
            indeterminate: false,
        }
    }

    /// Shows a dash, for some but not all, while unchecked.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }
}

impl egui::Widget for Checkbox<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let response = ui.add(egui::Checkbox::new(&mut *self.checked, self.text));
        paint_mark(ui, &response, *self.checked, false, self.indeterminate);
        response
    }
}

/// [`egui::Ui::checkbox`] in Picasso's look.
pub fn checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    ui.add(Checkbox::new(checked, text))
}

/// A radio button: [`egui::RadioButton`], drawn as every one in Picasso is.
pub struct RadioButton {
    checked: bool,
    text: egui::WidgetText,
}

impl RadioButton {
    pub fn new(checked: bool, text: impl Into<egui::WidgetText>) -> Self {
        RadioButton {
            checked,
            text: text.into(),
        }
    }
}

impl egui::Widget for RadioButton {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let response = ui.add(egui::RadioButton::new(self.checked, self.text));
        paint_mark(ui, &response, self.checked, true, false);
        response
    }
}

/// [`egui::Ui::radio`] in Picasso's look.
pub fn radio(
    ui: &mut egui::Ui,
    checked: bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    ui.add(RadioButton::new(checked, text))
}

/// [`egui::Ui::radio_value`] in Picasso's look.
pub fn radio_value<V: PartialEq>(
    ui: &mut egui::Ui,
    current: &mut V,
    alternative: V,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let mut response = radio(ui, *current == alternative, text);
    if response.clicked() && *current != alternative {
        *current = alternative;
        response.mark_changed();
    }
    response
}

/// Rounding that makes `rect` a pill, its ends half circles: the dark labels
/// and notes laid over photos and pages.
pub fn pill_radius(rect: Rect) -> CornerRadius {
    CornerRadius::same((rect.height() / 2.0).round().clamp(0.0, 255.0) as u8)
}

pub fn primary_button(text: &str) -> egui::Button<'static> {
    filled_button(text, button(), palette().on_button)
}

pub fn danger_button(text: &str) -> egui::Button<'static> {
    filled_button(text, danger(), WHITE)
}

fn filled_button(text: &str, fill: Color32, color: Color32) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.to_owned()).color(color).strong())
        .fill(fill)
        .stroke(Stroke::NONE)
}

pub fn card_shadow() -> Shadow {
    Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(if is_dark() { 120 } else { 40 }),
    }
}

/// Application icon as a mipmapped texture, so it stays smooth when drawn
/// much smaller than its 256 px source.
pub fn load_logo(ctx: &egui::Context) -> egui::TextureHandle {
    let size = crate::ICON_SIZE;
    let image = egui::ColorImage::from_rgba_unmultiplied([size, size], crate::ICON_RGBA);
    let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    ctx.load_texture("picasso-logo", image, options)
}

pub fn paint_logo(painter: &egui::Painter, logo: &egui::TextureHandle, rect: Rect) {
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    painter.image(logo.id(), rect, uv, WHITE);
}

/// Map-pin mark: a round head of `radius` over a point, with a `hole` dot.
pub fn paint_pin(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    color: Color32,
    hole: Color32,
) {
    let head = center + Vec2::new(0.0, -0.45 * radius);
    painter.add(egui::Shape::convex_polygon(
        vec![
            head + Vec2::new(-0.84 * radius, 0.45 * radius),
            head + Vec2::new(0.84 * radius, 0.45 * radius),
            center + Vec2::new(0.0, 1.45 * radius),
        ],
        color,
        Stroke::NONE,
    ));
    painter.circle_filled(head, radius, color);
    painter.circle_filled(head, 0.36 * radius, hole);
}

/// Theme glyph about 14 points wide: a crescent moon when `moon`, otherwise
/// a sun with eight rays.
pub fn paint_theme_icon(painter: &egui::Painter, center: Pos2, moon: bool, color: Color32) {
    if !moon {
        painter.circle_filled(center, 3.4, color);
        for step in 0..8 {
            let angle = step as f32 * std::f32::consts::FRAC_PI_4;
            let dir = Vec2::angled(angle);
            painter.line_segment(
                [center + dir * 5.3, center + dir * 7.0],
                Stroke::new(1.5, color),
            );
        }
        return;
    }
    // Disc of `radius` minus the same disc shifted right by `cut`, swept
    // top to bottom as a triangle strip and tilted toward the upper right.
    let (radius, cut, rows) = (6.5_f32, 4.6_f32, 24);
    let tilt = Vec2::angled(-std::f32::consts::FRAC_PI_4);
    let place =
        |x: f32, y: f32| center + Vec2::new(x * tilt.x - y * tilt.y, x * tilt.y + y * tilt.x);
    let mut mesh = egui::Mesh::default();
    for row in 0..=rows {
        let y = -radius + 2.0 * radius * row as f32 / rows as f32;
        let half = (radius * radius - y * y).max(0.0).sqrt();
        mesh.colored_vertex(place(-half, y), color);
        mesh.colored_vertex(place(half.min(cut - half), y), color);
        if row > 0 {
            let i = mesh.vertices.len() as u32;
            mesh.add_triangle(i - 4, i - 3, i - 2);
            mesh.add_triangle(i - 3, i - 2, i - 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Darkens the bottom `depth` of `rect`, whose corners are rounded by
/// `radius`, from clear to black at `alpha`, so white text there reads on
/// any photo.
pub fn paint_bottom_fade(painter: &egui::Painter, rect: Rect, radius: f32, depth: f32, alpha: u8) {
    let depth = depth.min(rect.height());
    let top = rect.bottom() - depth;
    let radius = radius.min(rect.width() * 0.5).min(depth);
    let rows = 32;
    let mut mesh = egui::Mesh::default();
    for row in 0..=rows {
        let t = row as f32 / rows as f32;
        let y = top + depth * t;
        let below = y - (rect.bottom() - radius);
        let inset = if below > 0.0 {
            radius - (radius * radius - below * below).max(0.0).sqrt()
        } else {
            0.0
        };
        let color = Color32::from_black_alpha((f32::from(alpha) * t.powf(1.5)).round() as u8);
        mesh.colored_vertex(Pos2::new(rect.left() + inset, y), color);
        mesh.colored_vertex(Pos2::new(rect.right() - inset, y), color);
        if row > 0 {
            let i = mesh.vertices.len() as u32;
            mesh.add_triangle(i - 4, i - 3, i - 2);
            mesh.add_triangle(i - 3, i - 2, i - 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Glyphs for [`icon_button`], each about 14 points wide.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    RotateLeft,
    RotateRight,
    Undo,
    Redo,
    AddToAlbum,
    RemoveFromAlbum,
    Clipping,
    /// A wand with a spark, for automatic adjustments.
    Auto,
    More,
    /// A triangle pointing left, as ◀ is drawn on no system the same.
    Previous,
    /// A triangle pointing right.
    Next,
}

/// A button the size of a short text button with `icon` drawn in it.
pub fn icon_button(ui: &mut egui::Ui, icon: Icon, enabled: bool, selected: bool) -> egui::Response {
    let response = ui.add_enabled(enabled, egui::Button::new("     ").selected(selected));
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            ui.is_enabled() && enabled,
            selected,
            icon_label(icon),
        )
    });
    let color = if enabled {
        text()
    } else {
        muted().gamma_multiply(0.6)
    };
    paint_icon(ui.painter(), icon, response.rect.center(), color);
    response
}

/// Actions at the right end of a header row made with
/// `horizontal_wrapped`. When they didn't fit beside what comes first,
/// as measured last frame under `id`, they go on a line of their own, so a
/// narrow window or a long translation never lays them over the title.
pub fn end_actions<R>(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let key = actions_key(id);
    let needed = trailing_width(ui.ctx(), id);
    // A wrapping row offers its whole width to a layout; only what is
    // after the cursor is free.
    if ui.max_rect().right() - ui.cursor().min.x < needed {
        ui.end_row();
    }
    // Wider than a line of their own, right to left would push them out
    // past the left edge; they wrap from the left instead.
    if needed > ui.max_rect().width() {
        let row = ui.spacing().interact_size.y;
        return ui
            .scope_builder(
                egui::UiBuilder::new()
                    .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true)),
                |ui| {
                    let inner = add(ui);
                    // On one line again, they are as wide as they need.
                    if ui.min_rect().height() <= row + 1.0 {
                        ui.ctx()
                            .data_mut(|data| data.insert_temp(key, ui.min_rect().width()));
                        ui.ctx()
                            .request_discard("the header's actions fit on one line again");
                    }
                    inner
                },
            )
            .inner;
    }
    trailing(ui, id, add)
}

/// The row of buttons at the foot of a dialog, the same in every dialog:
/// set off by [`ACTIONS_GAP`] and against the right edge. `add` adds them
/// in reading order, Cancel first and the main action last, so the main
/// action sits in the corner and Tab reaches it last.
pub fn dialog_actions<R>(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(ACTIONS_GAP);
    trailing(ui, id, add)
}

/// Actions against the right end of a row, added in reading order so Tab
/// goes through them left to right, as a right-to-left layout wouldn't.
/// They start as far from the end as they were wide last frame, as
/// measured under `id`.
pub fn trailing<R>(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let key = actions_key(id);
    let needed = trailing_width(ui.ctx(), id);
    let top = ui.cursor().min;
    let right = ui.max_rect().right();
    let left = (right - needed).max(top.x);
    let rect = egui::Rect::from_min_max(
        egui::pos2(left, top.y),
        egui::pos2(right, top.y + ui.spacing().interact_size.y),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            let inner = add(ui);
            let width = ui.min_rect().width();
            if (width - needed).abs() > 0.5 {
                ui.ctx().data_mut(|data| data.insert_temp(key, width));
                // Lay the frame out again with the width now known, before it shows.
                ui.ctx()
                    .request_discard("the actions at the end of a row changed width");
            }
            inner
        },
    )
    .inner
}

/// How often a spinner moves: smooth enough to read as turning, where
/// egui's own spinner asks for every frame the display can show and keeps
/// the CPU busy through a long scan.
const SPIN_STEP: std::time::Duration = std::time::Duration::from_millis(66);

/// A busy spinner `size` points across, drawn like egui's but redrawn
/// about 15 times a second instead of at the display's full rate.
pub fn spinner(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::new(egui::Role::ProgressIndicator));
    if ui.is_rect_visible(rect) {
        ui.ctx().request_repaint_after(SPIN_STEP);
        let color = ui.visuals().strong_text_color();
        let radius = rect.height().min(rect.width()) * 0.5 - 2.0;
        let points = (radius.round() as u32).clamp(8, 128);
        let step = SPIN_STEP.as_secs_f64();
        let time = (ui.input(|input| input.time) / step).floor() * step;
        let start = time * std::f64::consts::TAU;
        let end = start + 240f64.to_radians() * time.sin();
        let line: Vec<Pos2> = (0..points)
            .map(|i| {
                let angle = egui::lerp(start..=end, i as f64 / points as f64);
                let (sin, cos) = angle.sin_cos();
                rect.center() + radius * egui::vec2(cos as f32, sin as f32)
            })
            .collect();
        ui.painter()
            .add(egui::Shape::line(line, Stroke::new(3.0, color)));
    }
    response
}

/// The keyboard focus ring around `rect`, drawn while `response` has focus,
/// for areas that draw themselves instead of being a widget.
pub fn focus_ring(ui: &egui::Ui, response: &egui::Response, rect: egui::Rect) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            6,
            egui::Stroke::new(2.0, button()),
            egui::StrokeKind::Outside,
        );
    }
}

/// A ring around whichever widget has keyboard focus, while focus is being
/// moved with the keyboard. egui draws a focused button like a pressed one,
/// which is hard to tell from its other states.
pub fn keyboard_focus_ring(ctx: &egui::Context) {
    let id = egui::Id::unique("keyboard-focus");
    let (tab, pointer) = ctx.input(|input| {
        (
            input.key_pressed(egui::Key::Tab),
            input.pointer.any_pressed(),
        )
    });
    if tab || pointer {
        ctx.data_mut(|data| data.insert_temp(id, tab));
    }
    if !ctx.data(|data| data.get_temp::<bool>(id)).unwrap_or(false) {
        return;
    }
    let Some(response) = ctx
        .memory(|memory| memory.focused())
        .and_then(|focused| ctx.read_response(focused))
    else {
        return;
    };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, id));
    painter.rect_stroke(
        response.rect,
        6,
        egui::Stroke::new(2.0, button()),
        egui::StrokeKind::Inside,
    );
}

/// Names a button that shows only a symbol or a painted icon, for screen
/// readers, and shows the name on hover.
pub fn named(response: egui::Response, name: &str) -> egui::Response {
    let enabled = response.enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    response.on_hover_text(name)
}

/// Names a drop-down list that shows only its choice, for screen readers,
/// which read `shown` as its value.
pub fn name_picker(response: &egui::Response, name: &str, shown: String) {
    let enabled = response.enabled();
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, name);
        info.current_text_value = Some(shown.clone());
        info
    });
}

/// How wide the actions [`trailing`] or [`end_actions`] put under `id` were
/// last frame.
pub fn trailing_width(ctx: &egui::Context, id: &str) -> f32 {
    ctx.data(|data| data.get_temp::<f32>(actions_key(id)))
        .unwrap_or(0.0)
}

/// Where the width of the actions under `id` is remembered.
fn actions_key(id: &str) -> egui::Id {
    egui::Id::unique(("end-actions", id))
}

fn icon_label(icon: Icon) -> &'static str {
    tr(match icon {
        Icon::RotateLeft => "Rotate Counterclockwise",
        Icon::RotateRight => "Rotate Clockwise",
        Icon::Undo => "Undo",
        Icon::Redo => "Redo",
        Icon::AddToAlbum => "Add to Album",
        Icon::RemoveFromAlbum => "Remove from Album",
        Icon::Clipping => "Show clipped highlights and shadows",
        Icon::Auto => "Auto adjust",
        Icon::More => "More",
        Icon::Previous => "Previous day",
        Icon::Next => "Next day",
    })
}

pub fn paint_icon(painter: &egui::Painter, icon: Icon, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.4, color);
    let arrowhead = |tip: Pos2, dir: Vec2| {
        let side = Vec2::new(-dir.y, dir.x) * 2.8;
        let back = tip - dir * 3.4;
        painter.add(egui::Shape::convex_polygon(
            vec![tip, back + side, back - side],
            color,
            Stroke::NONE,
        ));
    };
    match icon {
        Icon::RotateLeft | Icon::RotateRight => {
            // An open ring swept clockwise from upper right round to the
            // top, ending in an arrowhead; mirrored for the other way.
            let flip = if icon == Icon::RotateRight { 1.0 } else { -1.0 };
            let radius = 5.2;
            let (start, end) = (-40_f32.to_radians(), 255_f32.to_radians());
            let at = |angle: f32| center + Vec2::new(flip * angle.cos(), angle.sin()) * radius;
            let points: Vec<Pos2> = (0..=20)
                .map(|step| at(start + (end - start) * step as f32 / 20.0))
                .collect();
            painter.add(egui::Shape::line(points, stroke));
            let dir = Vec2::new(-flip * end.sin(), end.cos());
            arrowhead(at(end) + dir * 2.4, dir);
        }
        Icon::Undo | Icon::Redo => {
            // A straight stroke out to the arrowhead, coming back round a
            // half turn underneath.
            let flip = if icon == Icon::Undo { 1.0 } else { -1.0 };
            let point = |x: f32, y: f32| center + Vec2::new(flip * x, y);
            let mut points = vec![point(-3.0, -2.5), point(2.0, -2.5)];
            for step in 1..=12 {
                let angle =
                    -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * step as f32 / 12.0;
                points.push(point(2.0 + 3.25 * angle.cos(), 0.75 + 3.25 * angle.sin()));
            }
            points.push(point(-1.5, 4.0));
            painter.add(egui::Shape::line(points, stroke));
            arrowhead(point(-6.0, -2.5), Vec2::new(-flip, 0.0));
        }
        Icon::AddToAlbum | Icon::RemoveFromAlbum => {
            let front = Rect::from_center_size(center + Vec2::new(-1.0, 1.0), Vec2::new(11.0, 9.0));
            painter.rect_stroke(front, 2.0, stroke, egui::StrokeKind::Middle);
            painter.line_segment(
                [
                    front.left_top() + Vec2::new(2.5, -2.5),
                    front.right_top() + Vec2::new(2.5, -2.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    front.right_top() + Vec2::new(2.5, -2.5),
                    front.right_bottom() + Vec2::new(2.5, -2.5),
                ],
                stroke,
            );
            let mid = front.center();
            painter.line_segment(
                [mid - Vec2::new(2.5, 0.0), mid + Vec2::new(2.5, 0.0)],
                stroke,
            );
            if icon == Icon::AddToAlbum {
                painter.line_segment(
                    [mid - Vec2::new(0.0, 2.5), mid + Vec2::new(0.0, 2.5)],
                    stroke,
                );
            }
        }
        Icon::Clipping => {
            // A histogram's hill on its baseline, with the triangles at its
            // top corners that mark clipped shadows and highlights.
            let at = |x: f32, y: f32| center + Vec2::new(x, y);
            painter.line_segment([at(-7.5, 5.5), at(7.5, 5.5)], stroke);
            let hill = [
                at(-5.5, 5.5),
                at(-3.5, 1.5),
                at(-1.5, -1.0),
                at(0.5, -1.5),
                at(2.5, 0.5),
                at(4.5, 3.5),
                at(5.5, 5.5),
            ];
            painter.add(egui::Shape::line(hill.to_vec(), stroke));
            for flip in [-1.0, 1.0] {
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        at(7.5 * flip, -6.0),
                        at(7.5 * flip, -2.0),
                        at(3.5 * flip, -6.0),
                    ],
                    color,
                    Stroke::NONE,
                ));
            }
        }
        Icon::Auto => {
            // A wand from lower left, and a four-pointed spark past its tip.
            let at = |x: f32, y: f32| center + Vec2::new(x, y);
            painter.line_segment([at(-6.5, 6.5), at(1.5, -1.5)], Stroke::new(2.0, color));
            let spark = at(4.0, -4.0);
            // Two crossed diamonds, as a star isn't convex.
            for (long, short) in [
                (Vec2::new(0.0, 3.8), Vec2::new(1.1, 0.0)),
                (Vec2::new(3.8, 0.0), Vec2::new(0.0, 1.1)),
            ] {
                painter.add(egui::Shape::convex_polygon(
                    vec![spark - long, spark + short, spark + long, spark - short],
                    color,
                    Stroke::NONE,
                ));
            }
            painter.circle_filled(at(-2.0, -5.0), 0.9, color);
            painter.circle_filled(at(5.5, 2.5), 0.9, color);
        }
        Icon::More => {
            for x in [-5.0, 0.0, 5.0] {
                painter.circle_filled(center + Vec2::new(x, 0.0), 1.6, color);
            }
        }
        Icon::Previous | Icon::Next => {
            let (half_w, half_h) = (px(3.8), px(4.6));
            let dir = if icon == Icon::Next { 1.0 } else { -1.0 };
            painter.add(egui::Shape::convex_polygon(
                vec![
                    center + Vec2::new(dir * half_w, 0.0),
                    center + Vec2::new(-dir * half_w, -half_h),
                    center + Vec2::new(-dir * half_w, half_h),
                ],
                color,
                Stroke::NONE,
            ));
        }
    }
}

/// Help glyph about 15 points wide: a question mark in a ring.
pub fn paint_help_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.circle_stroke(center, 7.2, Stroke::new(1.4, color));
    painter.text(
        center + Vec2::new(0.0, 0.5),
        egui::Align2::CENTER_CENTER,
        "?",
        FontId::proportional(11.0),
        color,
    );
}

/// Gear outline with eight teeth, the same size as the help icon.
pub fn paint_settings_icon(painter: &egui::Painter, center: Pos2, color: Color32) {
    let (inner, outer) = (5.4_f32, 7.4_f32);
    let mut outline = Vec::with_capacity(32);
    for tooth in 0..8 {
        let angle = tooth as f32 * std::f32::consts::FRAC_PI_4;
        for (offset, radius) in [(-0.26, inner), (-0.15, outer), (0.15, outer), (0.26, inner)] {
            outline.push(center + Vec2::angled(angle + offset) * radius);
        }
    }
    painter.add(egui::Shape::closed_line(outline, Stroke::new(1.3, color)));
    painter.circle_stroke(center, 2.3, Stroke::new(1.3, color));
}

/// Badge for an edited photo: three slider tracks with knobs on a dark disc
/// of `radius`.
pub fn paint_edit_mark(painter: &egui::Painter, center: Pos2, radius: f32) {
    painter.circle_filled(center, radius, Color32::from_black_alpha(110));
    let half = radius * 0.5;
    let track = Stroke::new((radius * 0.12).max(1.0), WHITE);
    for (row, knob) in [(-1.0, -0.4), (0.0, 0.45), (1.0, -0.1)] {
        let y = center.y + row * radius * 0.36;
        painter.line_segment(
            [Pos2::new(center.x - half, y), Pos2::new(center.x + half, y)],
            track,
        );
        painter.circle_filled(Pos2::new(center.x + knob * half, y), radius * 0.17, WHITE);
    }
}

/// Draws `uv` of the texture into `rect`, turned `rotation` degrees clockwise.
///
/// Rotation is applied to the texture coordinates while drawing, so decoded
/// pixels, cached thumbnails, and the photo file all stay as they are. `rect`
/// is the on-screen box, already in the rotated aspect ratio.
pub fn paint_image(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    rect: Rect,
    uv: Rect,
    rotation: i32,
) {
    paint_image_rounded(painter, texture, rect, uv, rotation, 0.0);
}

/// Same as [`paint_image`], clipped to a rectangle with rounded corners.
pub fn paint_image_rounded(
    painter: &egui::Painter,
    texture: &egui::TextureHandle,
    rect: Rect,
    uv: Rect,
    rotation: i32,
    radius: f32,
) {
    let turns = rotation.div_euclid(90).rem_euclid(4) as usize;
    if turns == 0 && radius <= 0.5 {
        painter.image(texture.id(), rect, uv, WHITE);
        return;
    }
    // Texture corners for the screen corners, clockwise from top-left.
    let tex = [
        uv.left_top(),
        uv.right_top(),
        uv.right_bottom(),
        uv.left_bottom(),
    ];
    let [a, b, c, d] = [0, 1, 2, 3].map(|corner| tex[(corner + 4 - turns) % 4]);
    let uv_at = |pos: Pos2| {
        let s = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        let t = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
        let mix = |tl: f32, tr: f32, br: f32, bl: f32| {
            tl * (1.0 - s) * (1.0 - t) + tr * s * (1.0 - t) + br * s * t + bl * (1.0 - s) * t
        };
        Pos2::new(mix(a.x, b.x, c.x, d.x), mix(a.y, b.y, c.y, d.y))
    };
    let mut mesh = egui::Mesh::with_texture(texture.id());
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.center(),
        uv: uv_at(rect.center()),
        color: WHITE,
    });
    let outline = rounded_outline(rect, radius);
    for pos in &outline {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *pos,
            uv: uv_at(*pos),
            color: WHITE,
        });
    }
    let count = outline.len() as u32;
    for index in 0..count {
        mesh.add_triangle(0, 1 + index, 1 + (index + 1) % count);
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn rounded_outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    let radius = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    if radius <= 0.5 {
        return vec![
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
    }
    const STEPS: usize = 6;
    let quarter = std::f32::consts::FRAC_PI_2;
    let corners = [
        (Pos2::new(rect.left() + radius, rect.top() + radius), 2.0),
        (Pos2::new(rect.right() - radius, rect.top() + radius), 3.0),
        (
            Pos2::new(rect.right() - radius, rect.bottom() - radius),
            0.0,
        ),
        (Pos2::new(rect.left() + radius, rect.bottom() - radius), 1.0),
    ];
    let mut points = Vec::with_capacity(4 * (STEPS + 1));
    for (center, start) in corners {
        for step in 0..=STEPS {
            let angle = (start + step as f32 / STEPS as f32) * quarter;
            points.push(center + Vec2::new(angle.cos(), angle.sin()) * radius);
        }
    }
    points
}

pub fn cover_uv(width: usize, height: usize) -> Rect {
    let width = width as f32;
    let height = height as f32;
    if width <= 1.0 || height <= 1.0 || (width - height).abs() < 1.0 {
        return Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    }
    if width > height {
        let margin = (1.0 - height / width) * 0.5;
        Rect::from_min_max(egui::pos2(margin, 0.0), egui::pos2(1.0 - margin, 1.0))
    } else {
        let margin = (1.0 - width / height) * 0.5;
        Rect::from_min_max(egui::pos2(0.0, margin), egui::pos2(1.0, 1.0 - margin))
    }
}

pub fn frame(fill: Color32) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(18, 12))
}

pub fn toolbar_frame(fill: Color32) -> egui::Frame {
    egui::Frame::new().fill(fill).inner_margin(TOOLBAR_MARGIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_buttons_expose_names_and_states_to_accessibility() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let icons = [
            Icon::RotateLeft,
            Icon::RotateRight,
            Icon::Undo,
            Icon::Redo,
            Icon::AddToAlbum,
            Icon::RemoveFromAlbum,
            Icon::Clipping,
            Icon::Auto,
            Icon::More,
        ];
        let mut buttons = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                for icon in icons {
                    let response =
                        icon_button(ui, icon, icon != Icon::Undo, icon == Icon::Clipping);
                    buttons.push((response.id.accesskit_id(), icon));
                }
            });
        });
        output.textures_delta.clear();
        let update = output
            .platform_output
            .accesskit_update
            .take()
            .expect("accessibility update");
        for (id, icon) in buttons {
            let node = &update
                .nodes
                .iter()
                .find(|(node_id, _)| *node_id == id)
                .expect("button node")
                .1;
            assert_eq!(node.role(), egui::Role::Button);
            assert_eq!(node.label(), Some(icon_label(icon)));
            assert_eq!(node.is_disabled(), icon == Icon::Undo);
            assert_eq!(
                node.toggled(),
                Some(egui::accesskit::Toggled::from(icon == Icon::Clipping))
            );
        }
    }

    /// WCAG contrast ratio between two opaque colors, from 1 to 21.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let luminance = |color: Color32| {
            let linear = |channel: u8| {
                let c = f32::from(channel) / 255.0;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn both_themes_keep_text_readable() {
        for (name, p) in [("light", &LIGHT), ("dark", &DARK)] {
            let accent = p.accent;
            for (place, fill) in [
                ("bg", p.bg),
                ("sidebar", p.sidebar),
                ("toolbar", p.toolbar),
                ("select", p.select),
            ] {
                assert!(contrast(p.text, fill) >= 7.0, "{name} text on {place}");
                assert!(
                    contrast(accent, fill) >= 4.5,
                    "{name} accent text on {place}"
                );
            }
            for (place, fill) in [
                ("bg", p.bg),
                ("sidebar", p.sidebar),
                ("toolbar", p.toolbar),
                ("select", p.select),
                ("hover", p.hover),
            ] {
                assert!(contrast(p.muted, fill) >= 4.5, "{name} muted on {place}");
            }
        }
        assert!(contrast(WHITE, ACCENT) >= 4.5, "button text");
        assert!(contrast(WHITE, DANGER) >= 4.0, "danger button text");
    }

    #[test]
    fn an_open_menu_uses_the_theme_not_egui_defaults() {
        let mut light = LIGHT;
        light.text = Color32::from_rgb(1, 2, 3);
        light.control_hover = Color32::from_rgb(4, 5, 6);
        light.control_hover_line = Color32::from_rgb(7, 8, 9);
        ACTIVE.set([light, DARK]);
        let open = visuals(false).widgets.open;
        ACTIVE.set([LIGHT, DARK]);
        assert_eq!(open.fg_stroke, Stroke::new(1.0, light.text));
        assert_eq!(open.weak_bg_fill, light.control_hover);
        assert_eq!(open.bg_fill, light.control_hover);
        assert_eq!(open.bg_stroke, Stroke::new(1.0, light.control_hover_line));
    }
}
