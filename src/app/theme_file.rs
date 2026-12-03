//! Custom theme colors: the colors the user changed for the light and dark
//! themes, kept in the settings, and the JSON theme files they are exported
//! to and imported from.
//!
//! A theme file holds the light theme, the dark one, or both:
//!
//! ```json
//! {
//!   "name": "Darkroom",
//!   "light": { "bg": "#F4F4F4", "accent": "#2F6FB0" },
//!   "dark": { "bg": "#1A1A1A", "stage": "#121212" }
//! }
//! ```
//!
//! Colors are `#RRGGBB`, keyed by [`KEYS`]. Every color may be left out: it
//! then keeps the built-in color of that theme. OxideMerge theme files are
//! read too, their colors mapped to Picasso's.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use eframe::egui::Color32;
use serde_json::{Map, Value};

use crate::i18n::{tr, trf};

use super::theme::{self, Palette};

/// The JSON Schema of theme files, for editors that complete and check them.
pub const SCHEMA: &str =
    "https://raw.githubusercontent.com/kuopinghsu/picasso/main/docs/theme.schema.json";

/// Extension of theme files.
pub const EXT: &str = "json";

/// Theme files larger than this are refused; a complete theme is a few
/// kilobytes.
const MAX_FILE: u64 = 1 << 20;

/// The colors of a theme by their key, in the order of [`slots`].
pub const KEYS: [&str; 33] = [
    "bg",
    "toolbar",
    "tray",
    "sidebar",
    "stage",
    "well",
    "select",
    "hover",
    "placeholder",
    "text",
    "muted",
    "hairline",
    "accent",
    "button",
    "on_button",
    "window",
    "field",
    "faint",
    "selection",
    "control",
    "control_fill",
    "control_line",
    "control_hover",
    "control_hover_line",
    "control_active",
    "control_active_line",
    "danger",
    "pin",
    "gold",
    "green",
    "star",
    "folder",
    "album",
];

/// The colors of `p`, in the order of [`KEYS`].
pub fn slots(p: &mut Palette) -> [&mut Color32; KEYS.len()] {
    [
        &mut p.bg,
        &mut p.toolbar,
        &mut p.tray,
        &mut p.sidebar,
        &mut p.stage,
        &mut p.well,
        &mut p.select,
        &mut p.hover,
        &mut p.placeholder,
        &mut p.text,
        &mut p.muted,
        &mut p.hairline,
        &mut p.accent,
        &mut p.button,
        &mut p.on_button,
        &mut p.window,
        &mut p.field,
        &mut p.faint,
        &mut p.selection,
        &mut p.control,
        &mut p.control_fill,
        &mut p.control_line,
        &mut p.control_hover,
        &mut p.control_hover_line,
        &mut p.control_active,
        &mut p.control_active_line,
        &mut p.danger,
        &mut p.pin,
        &mut p.gold,
        &mut p.green,
        &mut p.star,
        &mut p.folder,
        &mut p.album,
    ]
}

/// The colors of `p`, in the order of [`KEYS`].
pub fn colors(mut p: Palette) -> [Color32; KEYS.len()] {
    slots(&mut p).map(|slot| *slot)
}

/// English name of the color of `key`, translated with `tr` where shown.
pub fn label(key: &str) -> &'static str {
    match key {
        "bg" => "Page background",
        "toolbar" => "Header and toolbars",
        "tray" => "Status bar",
        "sidebar" => "Side panels",
        "stage" => "Behind the photo",
        "well" => "Charts and graphs",
        "select" => "Selected item",
        "hover" => "Item under the pointer",
        "placeholder" => "Photo not loaded yet",
        "text" => "Text",
        "muted" => "Secondary text",
        "hairline" => "Dividers",
        "accent" => "Accent",
        "button" => "Primary buttons",
        "on_button" => "Text on primary buttons",
        "window" => "Menus and windows",
        "field" => "Text fields",
        "faint" => "List stripes",
        "selection" => "Selected text",
        "control" => "Buttons",
        "control_fill" => "Checkboxes and sliders",
        "control_line" => "Button outlines",
        "control_hover" => "Button under the pointer",
        "control_hover_line" => "Its outline",
        "control_active" => "Button being pressed",
        "control_active_line" => "Its outline when pressed",
        "danger" => "Warnings and delete buttons",
        "pin" => "Map pins",
        "gold" => "Places with photos",
        "green" => "Statistics",
        "star" => "Stars",
        "folder" => "Folders",
        "album" => "Albums",
        _ => "",
    }
}

/// The groups the editor lists the colors in: an English heading and the
/// keys under it, in the order of [`KEYS`].
pub const GROUPS: [(&str, std::ops::Range<usize>); 4] = [
    ("Pages", 0..9),
    ("Text and accents", 9..15),
    ("Controls", 15..26),
    ("Marks", 26..33),
];

/// The colors the user changed for one theme, as `#RRGGBB` by key; the
/// others keep their built-in colors.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomTheme {
    /// Name given to the theme, written to theme files.
    pub name: String,
    pub colors: BTreeMap<String, String>,
}

impl CustomTheme {
    /// Whether no color is changed.
    pub fn is_default(&self) -> bool {
        self.colors.is_empty()
    }

    /// The changed color of `key`, if it is changed and readable.
    pub fn get(&self, key: &str) -> Option<Color32> {
        let [r, g, b] = parse_color(self.colors.get(key)?)?;
        Some(Color32::from_rgb(r, g, b))
    }

    pub fn set(&mut self, key: &str, color: Color32) {
        self.colors.insert(key.to_string(), hex(color));
    }

    /// Puts the changed colors into `p`.
    pub fn apply(&self, p: &mut Palette) {
        for (slot, key) in slots(p).into_iter().zip(KEYS) {
            if let Some(color) = self.get(key) {
                *slot = color;
            }
        }
    }

    /// Forgets the colors that are the built-in ones of the dark or light
    /// theme, which need no change.
    fn drop_built_in(&mut self, dark: bool) {
        let built_in = colors(theme::built_in(dark));
        self.colors.retain(|key, value| {
            KEYS.iter()
                .position(|k| k == key)
                .is_some_and(|i| hex(built_in[i]) != *value)
        });
    }
}

/// `#RRGGBB` in either case as red, green and blue. `#RRGGBBAA`, as
/// OxideMerge themes may have, is read without its alpha.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().strip_prefix('#')?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// `#RRGGBB`.
pub fn hex(color: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", color.r(), color.g(), color.b())
}

/// A theme: the colors of the light theme, the dark one, or both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub light: Option<CustomTheme>,
    pub dark: Option<CustomTheme>,
}

impl Imported {
    /// The themes it has, light first, with whether each is the dark one.
    pub fn themes(&self) -> impl Iterator<Item = (bool, &CustomTheme)> {
        [(false, &self.light), (true, &self.dark)]
            .into_iter()
            .filter_map(|(dark, theme)| Some((dark, theme.as_ref()?)))
    }

    /// The name of the theme, as its first appearance gives it.
    pub fn name(&self) -> &str {
        self.themes().next().map_or("", |(_, t)| t.name.as_str())
    }
}

/// Why a theme file can't be imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeError {
    /// The file can't be read.
    Read(String),
    TooLarge,
    /// Not JSON; the parser's message, with the line and column.
    Json(String),
    NotObject,
    /// Neither `light` nor `dark` is there.
    MissingAppearance,
    /// A key that must hold text holds something else.
    NotText(String),
    /// `light` or `dark` is not an object.
    NotGroup(String),
    /// A key the format doesn't have.
    UnknownKey(String),
    /// A color that is not `#RRGGBB`.
    BadColor {
        key: String,
        value: String,
    },
}

impl std::fmt::Display for ThemeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            ThemeError::Read(error) => trf("Can't read the theme file: {}", &[error]),
            ThemeError::TooLarge => tr("The theme file is larger than 1 MB.").to_string(),
            ThemeError::Json(error) => trf("The theme file is not valid JSON: {}", &[error]),
            ThemeError::NotObject => tr("The theme file must hold a JSON object.").to_string(),
            ThemeError::MissingAppearance => {
                tr("The theme file must have a \"light\" or a \"dark\" group of colors, or both.")
                    .to_string()
            }
            ThemeError::NotText(key) => trf("\"{}\" must be text.", &[key]),
            ThemeError::NotGroup(key) => trf("\"{}\" must be an object of colors.", &[key]),
            ThemeError::UnknownKey(key) => trf("Unknown key \"{}\" in the theme file.", &[key]),
            ThemeError::BadColor { key, value } => trf(
                "\"{}\" is \"{}\", which is not a color: use #RRGGBB.",
                &[key, value],
            ),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for ThemeError {}

/// Reads a theme file's text, refusing anything that is not exactly the
/// format: an unknown key is more likely a typing mistake than a color that
/// should be quietly ignored. Colors equal to the built-in ones are not kept
/// as changes.
pub fn import(text: &str) -> Result<Imported, ThemeError> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| ThemeError::Json(error.to_string()))?;
    let object = value.as_object().ok_or(ThemeError::NotObject)?;
    let mut name = String::new();
    let mut imported = Imported::default();
    for (key, value) in object {
        match key.as_str() {
            // For editors that check the file against a schema.
            "$schema" => {}
            "name" => {
                let text = value
                    .as_str()
                    .ok_or_else(|| ThemeError::NotText(key.clone()))?;
                name = text.trim().to_string();
            }
            "light" => imported.light = Some(import_group(key, value, false)?),
            "dark" => imported.dark = Some(import_group(key, value, true)?),
            _ => return Err(ThemeError::UnknownKey(key.clone())),
        }
    }
    if imported.light.is_none() && imported.dark.is_none() {
        return Err(ThemeError::MissingAppearance);
    }
    for theme in [&mut imported.light, &mut imported.dark]
        .into_iter()
        .flatten()
    {
        theme.name.clone_from(&name);
    }
    Ok(imported)
}

/// Reads the `light` or `dark` group of a theme file.
fn import_group(group: &str, value: &Value, dark: bool) -> Result<CustomTheme, ThemeError> {
    let object = value
        .as_object()
        .ok_or_else(|| ThemeError::NotGroup(group.to_string()))?;
    if object.contains_key("ui") {
        return oxidemerge_group(group, object, dark);
    }
    let mut theme = CustomTheme::default();
    for (key, value) in object {
        let path = format!("{group}.{key}");
        if !KEYS.contains(&key.as_str()) {
            return Err(ThemeError::UnknownKey(path));
        }
        let color = read_color(&path, value)?;
        theme.colors.insert(key.clone(), color);
    }
    theme.drop_built_in(dark);
    Ok(theme)
}

fn read_color(path: &str, value: &Value) -> Result<String, ThemeError> {
    let [r, g, b] = value
        .as_str()
        .and_then(parse_color)
        .ok_or_else(|| ThemeError::BadColor {
            key: path.to_string(),
            value: value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_string),
        })?;
    Ok(hex(Color32::from_rgb(r, g, b)))
}

/// Picasso's colors from the `ui` colors of a group of an OxideMerge theme
/// file, which has a few colors more and some fewer; its `diff` and
/// `syntax` colors have nothing to color here.
fn oxidemerge_group(
    group: &str,
    object: &Map<String, Value>,
    dark: bool,
) -> Result<CustomTheme, ThemeError> {
    let path = format!("{group}.ui");
    let ui = object
        .get("ui")
        .and_then(Value::as_object)
        .ok_or_else(|| ThemeError::NotGroup(path.clone()))?;
    let mut from = BTreeMap::new();
    for (key, value) in ui {
        let [r, g, b] =
            value
                .as_str()
                .and_then(parse_color)
                .ok_or_else(|| ThemeError::BadColor {
                    key: format!("{path}.{key}"),
                    value: value.to_string(),
                })?;
        from.insert(key.as_str(), Color32::from_rgb(r, g, b));
    }
    let built_in = theme::built_in(dark);
    let get = |key: &str| from.get(key).copied();
    let surface = get("surface").unwrap_or(built_in.bg);
    let text = get("text").unwrap_or(built_in.text);
    let mix = |a: Color32, b: Color32, t: f32| {
        let channel =
            |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
        Color32::from_rgb(
            channel(a.r(), b.r()),
            channel(a.g(), b.g()),
            channel(a.b(), b.b()),
        )
    };
    let sidebar = get("surface_alt")
        .filter(|c| *c != surface)
        .unwrap_or(get("chrome").unwrap_or_else(|| mix(surface, text, 0.03)));
    let control = get("control").unwrap_or(built_in.control);
    let mut p = built_in;
    p.bg = surface;
    p.toolbar = get("chrome").unwrap_or(surface);
    p.tray = p.toolbar;
    p.sidebar = sidebar;
    p.stage = mix(surface, if dark { Color32::BLACK } else { text }, 0.12);
    p.well = mix(sidebar, text, 0.05);
    p.select = get("accent_soft").unwrap_or(built_in.select);
    p.hover = get("control_hover").unwrap_or(mix(sidebar, text, 0.06));
    p.placeholder = mix(sidebar, text, 0.05);
    p.text = text;
    p.muted = get("text_dim").unwrap_or(built_in.muted);
    p.hairline = get("border").unwrap_or(built_in.hairline);
    p.button = get("accent").unwrap_or(built_in.button);
    p.on_button = get("on_accent").unwrap_or(built_in.on_button);
    // OxideMerge's accent is a fill. Where a dark theme writes on it in its
    // own color, it can't be read on the page either, so the theme's own
    // side color, made for marks, stands in; OxideMerge's stock side color
    // says nothing about the theme, so it never does.
    let generic = |c: &Color32| {
        [
            Color32::from_rgb(0x4E, 0x62, 0xE0),
            Color32::from_rgb(0x8C, 0x9E, 0xFF),
        ]
        .contains(c)
    };
    p.accent = match get("side_left") {
        Some(side) if dark && !generic(&side) && get("on_accent") == Some(p.button) => side,
        _ => p.button,
    };
    p.window = if dark {
        sidebar
    } else {
        mix(surface, Color32::WHITE, 0.5)
    };
    p.field = get("input").unwrap_or(built_in.field);
    p.faint = if dark { p.field } else { sidebar };
    p.selection = mix(p.select, p.accent, 0.2);
    p.control = control;
    p.control_fill = get("border_strong").unwrap_or(built_in.control_fill);
    p.control_line = get("border_strong").unwrap_or(built_in.control_line);
    p.control_hover = get("control_hover").unwrap_or(built_in.control_hover);
    p.control_hover_line = mix(p.control_hover, text, 0.2);
    p.control_active = get("control_active").unwrap_or(built_in.control_active);
    p.control_active_line = mix(p.control_active, text, 0.28);
    p.danger = get("danger").unwrap_or(built_in.danger);
    p.pin = get("danger").unwrap_or(built_in.pin);
    p.gold = get("warning").unwrap_or(built_in.gold);
    p.star = get("warning").unwrap_or(built_in.star);
    p.green = get("success").unwrap_or(built_in.green);
    p.folder = get("folder").unwrap_or(built_in.folder);
    p.album = get("side_middle").unwrap_or(built_in.album);
    let mut theme = CustomTheme::default();
    for (key, color) in KEYS.into_iter().zip(colors(p)) {
        theme.set(key, color);
    }
    theme.drop_built_in(dark);
    Ok(theme)
}

/// The colors of `theme` for the dark or light theme as the lines of a
/// group: every color, changed or built in, so a file shows all there is to
/// change.
fn export_group(theme: &CustomTheme, dark: bool) -> String {
    let palette = theme::custom_palette(dark, theme);
    let lines: Vec<String> = KEYS
        .into_iter()
        .zip(colors(palette))
        .map(|(key, color)| format!("    \"{key}\": \"{}\"", hex(color)))
        .collect();
    format!("{{\n{}\n  }}", lines.join(",\n"))
}

/// The theme file named `name` holding the light and the dark theme, each
/// with every color in the order of [`KEYS`].
pub fn export(name: &str, light: &CustomTheme, dark: &CustomTheme) -> String {
    format!(
        "{{\n  \"$schema\": \"{SCHEMA}\",\n  \"name\": {},\n  \"light\": {},\n  \"dark\": {}\n}}\n",
        Value::from(name.trim()),
        export_group(light, false),
        export_group(dark, true)
    )
}

/// The changed colors of both themes as they are kept in the settings: the
/// format of a theme file, without the colors that are built in.
pub fn to_setting(light: &CustomTheme, dark: &CustomTheme) -> Value {
    let group = |theme: &CustomTheme| {
        Value::Object(
            theme
                .colors
                .iter()
                .map(|(key, color)| (key.clone(), Value::from(color.as_str())))
                .collect(),
        )
    };
    let name = if light.name.is_empty() {
        &dark.name
    } else {
        &light.name
    };
    let mut setting = Map::new();
    setting.insert("name".into(), Value::from(name.as_str()));
    setting.insert("light".into(), group(light));
    setting.insert("dark".into(), group(dark));
    Value::Object(setting)
}

/// The light and dark themes kept in the settings by [`to_setting`]. Unknown
/// keys and colors that can't be read lose just themselves, never the rest.
pub fn from_setting(value: Option<&Value>) -> (CustomTheme, CustomTheme) {
    let Some(value) = value else {
        return Default::default();
    };
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let group = |key: &str| {
        let mut theme = CustomTheme {
            name: name.to_string(),
            ..Default::default()
        };
        if let Some(colors) = value.get(key).and_then(Value::as_object) {
            for (key, color) in colors {
                if KEYS.contains(&key.as_str()) {
                    if let Ok(color) = read_color(key, color) {
                        theme.colors.insert(key.clone(), color);
                    }
                }
            }
        }
        theme
    };
    (group("light"), group("dark"))
}

/// Reads and checks the theme file at `path`.
pub fn read_file(path: &Path) -> Result<Imported, ThemeError> {
    let read = |error: std::io::Error| ThemeError::Read(format!("{}: {error}", path.display()));
    if std::fs::metadata(path).map_err(read)?.len() > MAX_FILE {
        return Err(ThemeError::TooLarge);
    }
    let bytes = std::fs::read(path).map_err(read)?;
    let text = String::from_utf8(bytes)
        .map_err(|_| ThemeError::Json(tr("the file is not UTF-8 text").to_string()))?;
    let mut imported = import(text.strip_prefix('\u{feff}').unwrap_or(&text))?;
    // A theme without a name of its own is named after its file.
    if let Some(stem) = path.file_stem() {
        let stem = stem.to_string_lossy().replace(['_', '-'], " ");
        for theme in [&mut imported.light, &mut imported.dark]
            .into_iter()
            .flatten()
        {
            if theme.name.is_empty() {
                theme.name.clone_from(&stem);
            }
        }
    }
    Ok(imported)
}

/// Writes the theme file named `name` with the `light` and `dark` colors
/// to `path`, with `.json` added when it has another extension or none,
/// through a temporary file so a crash never leaves half a file. Returns
/// where it was written.
pub fn write_file(
    path: &Path,
    name: &str,
    light: &CustomTheme,
    dark: &CustomTheme,
) -> std::io::Result<PathBuf> {
    // Not every save dialog adds the extension, and the themes folder lists
    // only files that have it.
    let approved_path = path.extension().is_some_and(|ext| ext == EXT);
    let path = if approved_path {
        path.to_path_buf()
    } else {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(EXT);
        PathBuf::from(name)
    };
    use ring::rand::{SecureRandom, SystemRandom};

    let mut random = [0; 16];
    SystemRandom::new()
        .fill(&mut random)
        .map_err(|_| std::io::Error::other("could not generate a temporary file name"))?;
    let temporary = path.with_file_name(format!(
        ".picasso-theme-{:032x}.tmp",
        u128::from_ne_bytes(random)
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = file.write_all(export(name, light, dark).as_bytes());
    drop(file);
    let published = written.and_then(|()| {
        if approved_path {
            std::fs::rename(&temporary, &path)
        } else {
            // The save dialog checked a different path. Publish only if
            // the destination is still absent, even with concurrent exports.
            std::fs::hard_link(&temporary, &path)
        }
    });
    if !approved_path || published.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    published?;
    Ok(path)
}

/// A file name for the exported theme: its name, or a general one when it
/// has none.
pub fn file_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = name.trim();
    let name = if name.is_empty() {
        "picasso-theme"
    } else {
        name
    };
    format!("{name}.{EXT}")
}

/// The themes folder, `themes` in Picasso's settings folder, where themes
/// are exported first and whose theme files the editor lists.
pub fn folder() -> PathBuf {
    crate::db::config_dir().join("themes")
}

/// The `themes` folder that comes with Picasso, found from where it runs:
/// beside the program (the Windows `.zip` and the Linux `.tar.gz`), in the
/// app's resources on macOS, or in `share/picasso/themes` beside `bin` (the
/// `.deb`, the AppImage and `make install`). A build run from the source
/// uses the source's own.
pub fn bundled_folder() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    let dir = exe.parent()?;
    let mut places = vec![
        dir.join("themes"),
        dir.join("../Resources/themes"),
        dir.join("../share/picasso/themes"),
    ];
    if cfg!(debug_assertions) || dir.ends_with("target/release") {
        places.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("themes"));
    }
    places.into_iter().find(|place| place.is_dir())
}

/// A theme file of the themes folder.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Its file name.
    pub file: String,
    pub theme: Imported,
}

/// The theme files of `dir` that can be read, by name. Files that can't
/// are left out: loading one would only fail.
pub fn list(dir: &Path) -> Vec<Entry> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut all: Vec<Entry> = read
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            if path.extension()? != EXT {
                return None;
            }
            Some(Entry {
                file: path.file_name()?.to_string_lossy().into_owned(),
                theme: read_file(&path).ok()?,
            })
        })
        .collect();
    all.sort_by_key(|entry| (entry.theme.name().to_lowercase(), entry.file.clone()));
    all
}

/// The ready-made themes of the editor, each with a light and a dark theme:
/// the best known of the theme files in the `themes` folder of the source
/// (see its README for their sources). The others there are imported.
pub const PRESETS: [&str; 8] = [
    include_str!("../../themes/catppuccin.json"),
    include_str!("../../themes/dracula.json"),
    include_str!("../../themes/github.json"),
    include_str!("../../themes/gruvbox.json"),
    include_str!("../../themes/nord.json"),
    include_str!("../../themes/one.json"),
    include_str!("../../themes/solarized.json"),
    include_str!("../../themes/tokyo-night.json"),
];

/// Every theme file of the `themes` folder of the source, ready-made or not,
/// for the tests that check them all.
#[cfg(test)]
const SAMPLES: [&str; 29] = [
    include_str!("../../themes/breeze-classic.json"),
    include_str!("../../themes/breeze.json"),
    include_str!("../../themes/catppuccin-frappe.json"),
    include_str!("../../themes/catppuccin-macchiato.json"),
    include_str!("../../themes/catppuccin.json"),
    include_str!("../../themes/colorblind-blue-orange.json"),
    include_str!("../../themes/colorblind-teal-rose.json"),
    include_str!("../../themes/darkroom.json"),
    include_str!("../../themes/dracula.json"),
    include_str!("../../themes/eldritch-abyss.json"),
    include_str!("../../themes/eldritch-cthulhu.json"),
    include_str!("../../themes/github.json"),
    include_str!("../../themes/gruvbox.json"),
    include_str!("../../themes/high-contrast.json"),
    include_str!("../../themes/lavender.json"),
    include_str!("../../themes/nord.json"),
    include_str!("../../themes/ocean.json"),
    include_str!("../../themes/one.json"),
    include_str!("../../themes/oxygen-cold.json"),
    include_str!("../../themes/oxygen.json"),
    include_str!("../../themes/paper.json"),
    include_str!("../../themes/rose-pine.json"),
    include_str!("../../themes/slate.json"),
    include_str!("../../themes/solarized-bordered.json"),
    include_str!("../../themes/solarized.json"),
    include_str!("../../themes/tokyo-night-storm.json"),
    include_str!("../../themes/tokyo-night.json"),
    include_str!("../../themes/yinkie.json"),
    include_str!("../../themes/zion.json"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CustomTheme {
        let mut theme = CustomTheme {
            name: "Soft \"grey\"".into(),
            ..Default::default()
        };
        theme.colors.insert("bg".into(), "#ECEDEF".into());
        theme.colors.insert("accent".into(), "#3E6FD8".into());
        theme
    }

    fn dark_sample() -> CustomTheme {
        let mut theme = CustomTheme {
            name: "Soft \"grey\"".into(),
            ..Default::default()
        };
        theme.colors.insert("stage".into(), "#000000".into());
        theme
    }

    #[test]
    fn keys_labels_and_groups_cover_every_color() {
        let mut p = theme::LIGHT;
        assert_eq!(slots(&mut p).len(), KEYS.len());
        for key in KEYS {
            assert!(!label(key).is_empty(), "{key} has no label");
        }
        let covered: usize = GROUPS.iter().map(|(_, keys)| keys.len()).sum();
        assert_eq!(covered, KEYS.len());
        assert_eq!(GROUPS[3].1.end, KEYS.len());
        for pair in GROUPS.windows(2) {
            assert_eq!(pair[0].1.end, pair[1].1.start);
        }
        // Each color has a slot of its own.
        let mut p = theme::LIGHT;
        for (i, slot) in slots(&mut p).into_iter().enumerate() {
            *slot = Color32::from_rgb(i as u8, 0, 0);
        }
        let all = colors(p);
        for (i, color) in all.iter().enumerate() {
            assert_eq!(color.r(), i as u8);
        }
    }

    #[test]
    fn exported_themes_import_as_they_were() {
        let (light, dark) = (sample(), dark_sample());
        let text = export(&light.name, &light, &dark);
        let back = import(&text).unwrap();
        assert_eq!(back.light, Some(light));
        assert_eq!(back.dark, Some(dark));
        assert_eq!(back.name(), "Soft \"grey\"");
        // The file lists every color of both themes, changed or not.
        let value: Value = serde_json::from_str(&text).unwrap();
        for group in ["light", "dark"] {
            assert_eq!(value[group].as_object().unwrap().len(), KEYS.len());
        }
        assert_eq!(value["$schema"], SCHEMA);
        // The built-in theme exports and imports as no change at all.
        let plain = CustomTheme::default();
        let back = import(&export("", &plain, &plain)).unwrap();
        assert_eq!(back.light, Some(plain.clone()));
        assert_eq!(back.dark, Some(plain));
    }

    #[test]
    fn the_settings_keep_the_changed_colors() {
        let (light, dark) = (sample(), dark_sample());
        let setting = to_setting(&light, &dark);
        assert_eq!(setting["light"].as_object().unwrap().len(), 2);
        assert_eq!(from_setting(Some(&setting)), (light, dark));
        assert_eq!(from_setting(None), Default::default());
        // Unknown keys and unreadable colors lose only themselves.
        let odd = serde_json::json!({
            "name": "Odd",
            "light": {"bg": "#101010", "nope": "#FFFFFF", "text": 3},
            "dark": "night"
        });
        let (light, dark) = from_setting(Some(&odd));
        assert_eq!(light.colors.len(), 1);
        assert_eq!(light.name, "Odd");
        assert!(dark.is_default());
    }

    #[test]
    fn written_theme_files_read_back() {
        let dir = std::env::temp_dir().join(format!("picasso-themes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(file_name(&sample().name));
        assert!(path.ends_with("Soft _grey_.json"));
        assert_eq!(file_name("  "), "picasso-theme.json");
        assert_eq!(
            write_file(&path, &sample().name, &sample(), &dark_sample()).unwrap(),
            path
        );
        let bare = write_file(&dir.join("bare"), "", &sample(), &dark_sample()).unwrap();
        assert_eq!(bare, dir.join("bare.json"));
        let original = std::fs::read(&bare).unwrap();
        let collision = write_file(&dir.join("bare"), "Replacement", &sample(), &dark_sample());
        assert_eq!(
            collision.unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read(&bare).unwrap(), original);
        std::fs::remove_file(bare).unwrap();
        let back = read_file(&path).unwrap();
        assert_eq!(back.light, Some(sample()));
        assert_eq!(back.dark, Some(dark_sample()));
        // A theme without a name is named after its file.
        let unnamed = dir.join("night_owl.json");
        std::fs::write(&unnamed, r##"{"dark": {"bg": "#011627"}}"##).unwrap();
        assert_eq!(read_file(&unnamed).unwrap().name(), "night owl");
        assert!(matches!(
            read_file(&dir.join("none.json")),
            Err(ThemeError::Read(_))
        ));
        std::fs::write(&path, b"\xff\xfe{}").unwrap();
        assert!(matches!(read_file(&path), Err(ThemeError::Json(_))));
        // The folder lists the theme files it can read, by name.
        std::fs::write(dir.join("broken.json"), "{").unwrap();
        std::fs::write(dir.join("notes.txt"), "not a theme").unwrap();
        let names: Vec<String> = list(&dir)
            .iter()
            .map(|entry| entry.theme.name().to_string())
            .collect();
        assert_eq!(names, ["night owl"]);
        assert!(list(&dir.join("none")).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn short_themes_change_only_what_they_name() {
        let imported = import(r##"{"dark": {"bg": "#2a2b30"}}"##).unwrap();
        assert!(imported.light.is_none());
        let dark = imported.dark.unwrap();
        assert_eq!(dark.colors["bg"], "#2A2B30");
        let p = theme::custom_palette(true, &dark);
        assert_eq!(p.bg, Color32::from_rgb(0x2A, 0x2B, 0x30));
        assert_eq!(p.accent, theme::DARK.accent);
        // A built-in color is no change.
        let same = format!(r#"{{"light": {{"text": "{}"}}}}"#, hex(theme::LIGHT.text));
        assert!(import(&same).unwrap().light.unwrap().is_default());
    }

    #[test]
    fn invalid_theme_files_are_refused_with_the_reason() {
        let err = |text: &str| import(text).unwrap_err();
        assert!(matches!(err("{"), ThemeError::Json(_)));
        assert_eq!(err("[1, 2]"), ThemeError::NotObject);
        assert_eq!(err(r#"{"name": "x"}"#), ThemeError::MissingAppearance);
        assert_eq!(
            err(r#"{"light": {}, "name": 3}"#),
            ThemeError::NotText("name".into())
        );
        assert_eq!(
            err(r#"{"dark": "night"}"#),
            ThemeError::NotGroup("dark".into())
        );
        assert_eq!(
            err(r##"{"light": {"surface": "#FFFFFF"}}"##),
            ThemeError::UnknownKey("light.surface".into())
        );
        assert_eq!(
            err(r##"{"light": {}, "colours": {}}"##),
            ThemeError::UnknownKey("colours".into())
        );
        assert_eq!(
            err(r##"{"light": {"bg": "white"}}"##),
            ThemeError::BadColor {
                key: "light.bg".into(),
                value: "white".into()
            }
        );
        for error in [ThemeError::TooLarge, err("[]"), err("{")] {
            assert!(!error.to_string().is_empty());
        }
    }

    #[test]
    fn oxidemerge_themes_are_read_too() {
        let text = r##"{"name": "Om", "dark": {
            "ui": {"surface": "#2E3440", "chrome": "#434C5E", "text": "#E5E9F0",
                   "accent": "#4C566A", "on_accent": "#FFFFFF", "side_left": "#8C9EFF"},
            "diff": {"added": "#556259"}
        }}"##;
        let imported = import(text).unwrap();
        let dark = imported.dark.unwrap();
        assert_eq!(dark.name, "Om");
        let p = theme::custom_palette(true, &dark);
        assert_eq!(p.bg, Color32::from_rgb(0x2E, 0x34, 0x40));
        assert_eq!(p.toolbar, Color32::from_rgb(0x43, 0x4C, 0x5E));
        assert_eq!(p.button, Color32::from_rgb(0x4C, 0x56, 0x6A));
        // OxideMerge's stock side color isn't the theme's, so the accent
        // stays.
        assert_eq!(p.accent, p.button);
        let own = r##"{"dark": {"ui": {"surface": "#1E1E2E", "text": "#CDD6F4",
            "accent": "#CBA6F7", "on_accent": "#CBA6F7", "side_left": "#89B4FA",
            "side_middle": "#F5C2E7", "danger": "#F38BA8", "warning": "#F9E2AF",
            "success": "#A6E3A1", "folder": "#FAB387"}}}"##;
        let p = theme::custom_palette(true, &import(own).unwrap().dark.unwrap());
        assert_eq!(p.accent, Color32::from_rgb(0x89, 0xB4, 0xFA));
        assert_eq!(p.pin, Color32::from_rgb(0xF3, 0x8B, 0xA8));
        assert_eq!(p.star, Color32::from_rgb(0xF9, 0xE2, 0xAF));
        assert_eq!(p.gold, p.star);
        assert_eq!(p.green, Color32::from_rgb(0xA6, 0xE3, 0xA1));
        assert_eq!(p.folder, Color32::from_rgb(0xFA, 0xB3, 0x87));
        assert_eq!(p.album, Color32::from_rgb(0xF5, 0xC2, 0xE7));
        let bad = r##"{"light": {"ui": {"surface": "pink"}}}"##;
        assert!(matches!(import(bad), Err(ThemeError::BadColor { .. })));
    }

    #[test]
    fn the_schema_names_every_color_and_the_ready_made_themes_point_to_it() {
        let schema: Value =
            serde_json::from_str(include_str!("../../docs/theme.schema.json")).unwrap();
        assert_eq!(schema["$id"], SCHEMA);
        let colors = schema["$defs"]["theme"]["properties"].as_object().unwrap();
        let named: Vec<&str> = colors.keys().map(String::as_str).collect();
        let mut keys = KEYS.to_vec();
        keys.sort_unstable();
        assert_eq!(named, keys);
        for text in SAMPLES {
            let file: Value = serde_json::from_str(text).unwrap();
            assert_eq!(file["$schema"], SCHEMA);
        }
    }

    #[test]
    fn the_tests_check_every_theme_file_and_the_ready_made_ones_are_among_them() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("themes");
        assert_eq!(list(&dir).len(), SAMPLES.len());
        for text in PRESETS {
            assert!(SAMPLES.contains(&text));
        }
    }

    #[test]
    fn color_blind_themes_set_states_apart_by_lightness() {
        // Without hue to go by, the page, a hovered item and a selected one
        // must still differ in lightness, and selected text from selected
        // items.
        let color_blind = SAMPLES.iter().filter(|text| {
            text.contains("\"name\": \"Blue & Orange") || text.contains("\"name\": \"Teal & Rose")
        });
        let mut checked = 0;
        for text in color_blind {
            checked += 1;
            let imported = import(text).unwrap();
            for (dark, theme) in imported.themes() {
                let p = theme::custom_palette(dark, theme);
                let name = imported.name();
                for (a, b, what) in [
                    (p.bg, p.select, "selected item"),
                    (p.bg, p.hover, "hovered item"),
                    (p.hover, p.select, "hovered and selected"),
                    (p.select, p.selection, "selected text"),
                ] {
                    assert!(contrast(a, b) >= 1.25, "{name} {dark}: {what}");
                }
            }
        }
        assert_eq!(checked, 2);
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
    fn every_theme_file_has_both_themes_and_readable_text() {
        let mut names = std::collections::HashSet::new();
        for text in SAMPLES {
            let imported = import(text).unwrap();
            let name = imported.name().to_string();
            assert!(!name.is_empty() && names.insert(name.clone()), "{name}");
            for (dark, theme) in [(false, &imported.light), (true, &imported.dark)] {
                let theme = theme.as_ref().unwrap_or_else(|| panic!("{name}: {dark}"));
                assert!(!theme.is_default(), "{name}");
                let p = theme::custom_palette(dark, theme);
                for (place, fill) in [
                    ("bg", p.bg),
                    ("sidebar", p.sidebar),
                    ("toolbar", p.toolbar),
                    ("select", p.select),
                ] {
                    assert!(
                        contrast(p.text, fill) >= 7.0,
                        "{name} {dark} text on {place}"
                    );
                    assert!(
                        contrast(p.accent, fill) >= 4.5,
                        "{name} {dark} accent on {place}"
                    );
                    assert!(
                        contrast(p.muted, fill) >= 4.5,
                        "{name} {dark} muted on {place}"
                    );
                }
                assert!(contrast(p.text, p.window) >= 7.0, "{name} {dark} window");
                assert!(contrast(p.text, p.field) >= 7.0, "{name} {dark} field");
                assert!(
                    contrast(p.on_button, p.button) >= 4.5,
                    "{name} {dark} button text"
                );
                assert!(
                    contrast(Color32::WHITE, p.danger) >= 4.0,
                    "{name} {dark} delete button text"
                );
            }
        }
    }
}
