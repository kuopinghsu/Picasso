//! The KDE Plasma color scheme in use, read from `kdeglobals`, and the color
//! schemes installed for Plasma, copied into Picasso's themes folder.
//!
//! The mapping is the one OxideMerge uses for **Use the KDE Plasma color
//! scheme**: the window color, the header, the view, and the hover and
//! pressed states. A scheme names one appearance, light or dark, from how
//! light its window is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::theme_file::{self, CustomTheme};

type Rgba = [u8; 4];

/// A Plasma color scheme turned into Picasso's colors for one appearance.
#[derive(Clone, Debug)]
pub(super) struct Scheme {
    pub dark: bool,
    pub theme: CustomTheme,
}

/// The `kdeglobals` file of the KDE Plasma session: in `$XDG_CONFIG_HOME`,
/// else `~/.config`. On Windows the home directory is `%USERPROFILE%` when
/// `HOME` is unset. Tests are given a path that is not a file, so they never
/// follow the color scheme of the machine they run on.
pub fn kdeglobals_path() -> Option<PathBuf> {
    if cfg!(test) {
        return Some(std::env::temp_dir().join("picasso-test-no-kdeglobals"));
    }
    config_dir().map(|dir| dir.join("kdeglobals"))
}

/// Whether this session has a KDE Plasma color scheme to follow.
pub fn available() -> bool {
    kdeglobals_path().is_some_and(|path| path.is_file())
}

/// The setting is offered only when a KDE Plasma `kdeglobals` file is present.
/// Ready-made themes such as Breeze and Oxygen are available everywhere.
pub fn offer() -> bool {
    available()
}

/// When `kdeglobals` was last written, or none when it is not there.
pub fn modified() -> Option<std::time::SystemTime> {
    std::fs::metadata(kdeglobals_path()?).ok()?.modified().ok()
}

/// What a read of `kdeglobals` produced. A read that fails while the file is
/// still there is [`Read::Unread`], so the colors already on screen stay and
/// the next look tries again. [`Read::Absent`] is a file that is missing, is
/// not UTF-8 text, or has no window color. Those stay as they are until the
/// file changes.
pub enum Read {
    Scheme(Scheme),
    Absent,
    Unread,
}

/// The color scheme in `kdeglobals`.
pub fn read_current() -> Read {
    let Some(path) = kdeglobals_path() else {
        return Read::Absent;
    };
    classify(std::fs::read_to_string(path))
}

/// A missing file and a file that is not UTF-8 text have no scheme to follow.
/// Any other error may be transient, so the next look tries again.
fn classify(result: std::io::Result<String>) -> Read {
    match result {
        Ok(text) => parse(&text).map_or(Read::Absent, Read::Scheme),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData
            ) =>
        {
            Read::Absent
        }
        Err(_) => Read::Unread,
    }
}

/// One Plasma color scheme chosen for copying.
struct Piece {
    stem: String,
    scheme: Scheme,
}

/// Copies the color schemes installed for Plasma into `folder`, as Picasso
/// theme files. `system` is the `XDG_DATA_DIRS` scheme directories, first
/// listed first: the first file of a name is the one those directories
/// contribute. `user` is the scheme directory in `XDG_DATA_HOME`, and a
/// scheme there takes priority over a system scheme of the same name.
/// A light and a dark variant of one scheme, such as Breeze Light and Breeze
/// Dark, are written as one theme file under the shared name. A scheme that
/// is already a ready-made theme is not copied. Existing files in `folder`
/// are kept. Returns how many files were written.
pub fn install_into(system: &[PathBuf], user: Option<&Path>, folder: &Path) -> usize {
    let mut chosen: BTreeMap<String, PathBuf> = BTreeMap::new();
    for dir in system {
        collect_schemes(dir, &mut chosen, false);
    }
    if let Some(dir) = user {
        collect_schemes(dir, &mut chosen, true);
    }
    let mut groups: BTreeMap<String, Vec<Piece>> = BTreeMap::new();
    for (stem, path) in chosen {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(scheme) = parse(&text) else {
            continue;
        };
        let family = appearance_family(&scheme.theme.name).to_string();
        groups
            .entry(family)
            .or_default()
            .push(Piece { stem, scheme });
    }
    let ready = ready_made_names();
    let mut written = 0;
    for (family, pieces) in groups {
        written += publish_group(folder, &family, &pieces, &ready);
    }
    written
}

/// Writes one theme file for `pieces`, which share `family`. A single light
/// scheme and a single dark scheme are the two appearances of that theme.
/// Anything else is copied one file per scheme, as it was chosen.
fn publish_group(folder: &Path, family: &str, pieces: &[Piece], ready: &[String]) -> usize {
    let lights: Vec<&Piece> = pieces.iter().filter(|piece| !piece.scheme.dark).collect();
    let darks: Vec<&Piece> = pieces.iter().filter(|piece| piece.scheme.dark).collect();
    if lights.len() <= 1 && darks.len() <= 1 {
        return publish_family(
            folder,
            family,
            lights.first().copied(),
            darks.first().copied(),
            ready,
        );
    }
    pieces.iter().map(|piece| publish_stem(folder, piece)).sum()
}

/// Writes `family` with the light and dark appearances it has. A ready-made
/// theme of that name is not written. A previous one-appearance copy of a
/// variant is removed when it is still the file this installer wrote.
fn publish_family(
    folder: &Path,
    family: &str,
    light: Option<&Piece>,
    dark: Option<&Piece>,
    ready: &[String],
) -> usize {
    let dest = folder.join(theme_file::file_name(family));
    let mut written = 0;
    if !ready.iter().any(|name| name == family) && std::fs::symlink_metadata(&dest).is_err() {
        if let Some(text) = scheme_json(
            family,
            light.map(|piece| &piece.scheme),
            dark.map(|piece| &piece.scheme),
        ) {
            if std::fs::create_dir_all(folder).is_ok()
                && theme_file::publish_file(&dest, &text, false).is_ok()
            {
                written = 1;
            }
        }
    }
    for piece in light.into_iter().chain(dark) {
        let old = folder.join(format!("{}.json", piece.stem));
        if old == dest {
            continue;
        }
        let (light, dark) = if piece.scheme.dark {
            (None, Some(&piece.scheme))
        } else {
            (Some(&piece.scheme), None)
        };
        let Some(text) = scheme_json(&piece.scheme.theme.name, light, dark) else {
            continue;
        };
        if std::fs::read_to_string(&old).ok().as_deref() == Some(text.as_str()) {
            let _ = std::fs::remove_file(&old);
        }
    }
    written
}

/// Copies one scheme under its own file name. An existing file is kept.
fn publish_stem(folder: &Path, piece: &Piece) -> usize {
    let dest = folder.join(format!("{}.json", piece.stem));
    if std::fs::symlink_metadata(&dest).is_ok() {
        return 0;
    }
    let (light, dark) = if piece.scheme.dark {
        (None, Some(&piece.scheme))
    } else {
        (Some(&piece.scheme), None)
    };
    let Some(text) = scheme_json(&piece.scheme.theme.name, light, dark) else {
        return 0;
    };
    if std::fs::create_dir_all(folder).is_ok()
        && theme_file::publish_file(&dest, &text, false).is_ok()
    {
        1
    } else {
        0
    }
}

/// Adds the `.colors` files in `dir` to `chosen`. When `replace` is set, a
/// file replaces one of the same name already chosen.
fn collect_schemes(dir: &Path, chosen: &mut BTreeMap<String, PathBuf>, replace: bool) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("colors") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if replace {
            chosen.insert(stem.to_string(), path);
        } else {
            chosen.entry(stem.to_string()).or_insert(path);
        }
    }
}

/// Copies Plasma's installed color schemes into Picasso's themes folder.
/// Tests leave the machine's themes folder alone.
pub fn install_user() {
    if cfg!(test) {
        return;
    }
    let (system, user) = scheme_sources();
    install_into(&system, user.as_deref(), &theme_file::folder());
}

/// The color scheme in `text` (`kdeglobals` or a `.colors` file), or none
/// when it names no window color.
pub fn parse(text: &str) -> Option<Scheme> {
    let groups = groups(text);
    let get = |group: &str, key: &str| groups.get(group).and_then(|g| g.get(key)).copied();
    let window = over(get("Window", "BackgroundNormal")?, [0, 0, 0, 255]);
    let text_color = get("Window", "ForegroundNormal")?;
    let fg = readable_on(window, over(text_color, window), 4.5);
    let view = get("View", "BackgroundNormal").map_or(window, |c| over(c, window));
    let accent = get("Selection", "BackgroundNormal").or(get("View", "DecorationFocus"));
    let focus = get("View", "DecorationFocus").or(accent);
    let frame_contrast = frame_contrast(text);
    let mut ui = Map::new();
    let set = |ui: &mut Map<String, Value>, key: &str, color: Rgba| {
        ui.insert(key.to_string(), Value::from(hex(color)));
    };
    set(&mut ui, "background", window);
    set(&mut ui, "text", fg);
    // Breeze paints the menu bar with Header, unless the window text would not read on it.
    let bar = get("Header", "BackgroundNormal")
        .map(|c| over(c, window))
        .filter(|bar| contrast(fg, *bar) >= 4.5)
        .unwrap_or(window);
    set(&mut ui, "bar_background", bar);
    set(&mut ui, "view_background", view);
    if let Some(c) = get("View", "BackgroundAlternate") {
        set(&mut ui, "view_background_alt", over(c, view));
    }
    // Breeze draws frames and menus in the window color moved 30% toward the view.
    set(&mut ui, "frame_background", mix(window, view, 0.3));
    set(&mut ui, "menu_background", mix(window, view, 0.3));
    if let Some(c) = get("Window", "ForegroundInactive") {
        set(
            &mut ui,
            "text_dim",
            readable_on(window, over(c, window), 3.0),
        );
    }
    if let Some(c) = get("Button", "BackgroundNormal") {
        set(&mut ui, "control", over(c, window));
    }
    set(&mut ui, "border", mix(window, fg, frame_contrast));
    set(
        &mut ui,
        "border_strong",
        mix(window, fg, (frame_contrast * 1.5).min(1.0)),
    );
    // Hover at 30% is Breeze's menu-item tint. Raised buttons only lean toward it.
    if let Some(h) = get("View", "DecorationHover").or(focus) {
        let h = over(h, window);
        let button = get("Button", "BackgroundNormal").map_or(window, |c| over(c, window));
        set(&mut ui, "control_hover", mix(button, h, 0.15));
        set(&mut ui, "control_pressed", mix(button, h, 0.3));
        set(&mut ui, "item_hover", tint(h, 0.3));
    }
    if let Some(c) = accent {
        let accent = over(c, window);
        set(&mut ui, "accent", accent);
        set(&mut ui, "item_selected", mix(view, accent, 0.5));
        let label = get("Selection", "ForegroundNormal").unwrap_or(fg);
        let label = readable_on(accent, over(label, accent), 4.5);
        set(&mut ui, "accent_text", label);
    }
    for (key, color) in [
        ("success", get("View", "ForegroundPositive")),
        ("warning", get("View", "ForegroundNeutral")),
        ("danger", get("View", "ForegroundNegative")),
    ] {
        if let Some(c) = color {
            set(&mut ui, key, readable_on(window, over(c, window), 4.5));
        }
    }
    let dark = luminance(window) < 0.25;
    let group = if dark { "dark" } else { "light" };
    let value = serde_json::json!({
        "name": scheme_name(text),
        group: { "ui": ui }
    });
    let imported = theme_file::import(&value.to_string()).ok()?;
    let theme = if dark {
        imported.dark?
    } else {
        imported.light?
    };
    Some(Scheme { dark, theme })
}

/// The scheme name without a trailing light or dark variant, so Breeze Light
/// and Breeze Dark are both Breeze. The name is kept when stripping would
/// leave it empty.
pub(super) fn appearance_family(name: &str) -> &str {
    let spaced = name
        .strip_suffix(" Light")
        .or_else(|| name.strip_suffix(" Dark"));
    if let Some(base) = spaced.filter(|base| !base.is_empty()) {
        return base;
    }
    for suffix in ["Light", "Dark"] {
        let Some(base) = name.strip_suffix(suffix).filter(|base| !base.is_empty()) else {
            continue;
        };
        let camel = base
            .chars()
            .next_back()
            .is_some_and(|last| last.is_lowercase())
            && suffix
                .chars()
                .next()
                .is_some_and(|first| first.is_uppercase());
        if camel {
            return base;
        }
    }
    name
}

/// The names of the ready-made themes.
pub(super) fn ready_made_names() -> Vec<String> {
    theme_file::PRESETS
        .iter()
        .filter_map(|text| theme_file::import(text).ok())
        .map(|theme| theme.name().to_string())
        .collect()
}

/// Whether `name` is a light or dark variant of a ready-made theme, such as
/// Breeze Light beside the ready-made Breeze.
pub(super) fn split_ready_made(name: &str, ready: &[String]) -> bool {
    let family = appearance_family(name);
    family != name && ready.iter().any(|item| item == family)
}

/// A theme file named `name` holding the appearances `light` and `dark` have.
fn scheme_json(name: &str, light: Option<&Scheme>, dark: Option<&Scheme>) -> Option<String> {
    let group = |label: &str, scheme: &Scheme| {
        let lines: Vec<String> = theme_file::KEYS
            .iter()
            .filter_map(|key| {
                scheme
                    .theme
                    .colors
                    .get(*key)
                    .map(|color| format!("    \"{key}\": \"{color}\""))
            })
            .collect();
        (!lines.is_empty()).then(|| format!("  \"{label}\": {{\n{}\n  }}", lines.join(",\n")))
    };
    let mut groups = Vec::new();
    if let Some(scheme) = light {
        groups.extend(group("light", scheme));
    }
    if let Some(scheme) = dark {
        groups.extend(group("dark", scheme));
    }
    if groups.is_empty() {
        return None;
    }
    Some(format!(
        "{{\n  \"$schema\": \"{}\",\n  \"name\": {},\n{}\n}}\n",
        theme_file::SCHEMA,
        serde_json::Value::from(name),
        groups.join(",\n")
    ))
}

/// System scheme directories, in `XDG_DATA_DIRS` order, and the user's.
fn scheme_sources() -> (Vec<PathBuf>, Option<PathBuf>) {
    let mut system = Vec::new();
    let data_dirs = std::env::var_os("XDG_DATA_DIRS").filter(|d| !d.is_empty());
    let data_dirs = data_dirs
        .as_deref()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    for dir in std::env::split_paths(&data_dirs) {
        // An empty or relative entry would read a `color-schemes` folder in
        // the current directory. XDG directories are absolute.
        if dir.is_absolute() {
            system.push(dir.join("color-schemes"));
        }
    }
    let user = data_home().map(|home| home.join("color-schemes"));
    (system, user)
}

fn data_home() -> Option<PathBuf> {
    absolute_dir("XDG_DATA_HOME").or_else(|| home_dir().map(|home| home.join(".local/share")))
}

fn config_dir() -> Option<PathBuf> {
    absolute_dir("XDG_CONFIG_HOME").or_else(|| home_dir().map(|home| home.join(".config")))
}

/// `$HOME`, or on Windows `%USERPROFILE%` when `HOME` is unset. A relative
/// value is ignored, so it cannot name a folder in the current directory.
fn home_dir() -> Option<PathBuf> {
    absolute_dir("HOME").or_else(|| cfg!(windows).then(|| absolute_dir("USERPROFILE")).flatten())
}

fn absolute_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
}

/// The `[Colors:…]` groups, by group and key. `[Colors:Header][Inactive]` is
/// the dimmed header, not the header. A key with a qualifier fills the plain
/// key when that is absent, and does not replace it.
fn groups(text: &str) -> BTreeMap<String, BTreeMap<String, Rgba>> {
    let mut groups: BTreeMap<String, BTreeMap<String, Rgba>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines().map(str::trim) {
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            current = name
                .strip_prefix("Colors:")
                .filter(|group| !group.contains(']'))
                .map(str::to_string);
            continue;
        }
        let (Some(group), Some((key, value))) = (&current, line.split_once('=')) else {
            continue;
        };
        let parts: Vec<u8> = value
            .split(',')
            .map_while(|part| part.trim().parse().ok())
            .collect();
        let color = match parts[..] {
            [r, g, b] if value.split(',').count() == 3 => [r, g, b, 255],
            [r, g, b, a] if value.split(',').count() == 4 => [r, g, b, a],
            _ => continue,
        };
        let raw = key.trim();
        let plain = raw.split('[').next().unwrap_or_default().trim();
        if plain.is_empty() {
            continue;
        }
        let slot = groups.entry(group.clone()).or_default();
        if raw.contains('[') {
            slot.entry(plain.to_string()).or_insert(color);
        } else {
            slot.insert(plain.to_string(), color);
        }
    }
    groups
}

fn scheme_name(text: &str) -> String {
    let general = |key: &str| {
        text.lines()
            .skip_while(|line| line.trim() != "[General]")
            .skip(1)
            .take_while(|line| !line.trim_start().starts_with('['))
            .find_map(|line| {
                let (k, v) = line.trim().split_once('=')?;
                let v = v.trim();
                (k.trim() == key && !v.is_empty()).then_some(v.to_string())
            })
    };
    general("Name")
        .or_else(|| general("ColorScheme"))
        .unwrap_or_else(|| "KDE Plasma".to_string())
}

/// `[KDE] frameContrast`, the "Frames and outlines" contrast, 0.2 by default.
fn frame_contrast(text: &str) -> f32 {
    let mut in_kde = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_kde = line == "[KDE]";
        } else if let Some(value) = line.strip_prefix("frameContrast=").filter(|_| in_kde) {
            if let Ok(value) = value.trim().parse::<f32>() {
                return value.clamp(0.0, 1.0);
            }
        }
    }
    0.2
}

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let channel = |x: u8, y: u8| {
        (f32::from(x) + (f32::from(y) - f32::from(x)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(a[0], b[0]),
        channel(a[1], b[1]),
        channel(a[2], b[2]),
        255,
    ]
}

/// `color` at `strength` opacity, a tint over whatever it is drawn on.
fn tint(color: Rgba, strength: f32) -> Rgba {
    let alpha = (strength * 255.0).round().clamp(0.0, 255.0) as u8;
    [color[0], color[1], color[2], alpha]
}

/// `color` drawn over the opaque `bg`.
fn over(color: Rgba, bg: Rgba) -> Rgba {
    mix(
        bg,
        [color[0], color[1], color[2], 255],
        f32::from(color[3]) / 255.0,
    )
}

fn luminance(color: Rgba) -> f32 {
    let channel = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color[0]) + 0.7152 * channel(color[1]) + 0.0722 * channel(color[2])
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `ink` moved away from `bg` until its contrast is at least `min`.
fn readable_on(bg: Rgba, ink: Rgba, min: f32) -> Rgba {
    if contrast(ink, bg) >= min {
        return ink;
    }
    let toward = if contrast([0, 0, 0, 255], bg) >= contrast([255, 255, 255, 255], bg) {
        [0, 0, 0, 255]
    } else {
        [255, 255, 255, 255]
    };
    let mut color = ink;
    for _ in 0..16 {
        color = mix(color, toward, 0.18);
        if contrast(color, bg) >= min {
            return color;
        }
    }
    toward
}

fn hex(color: Rgba) -> String {
    if color[3] == 255 {
        format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2])
    } else {
        format!(
            "#{:02X}{:02X}{:02X}{:02X}",
            color[0], color[1], color[2], color[3]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: &str = r"
[General]
Name=Breeze Dark
ColorScheme=BreezeDark

[Colors:Window]
BackgroundNormal=35,38,41
ForegroundNormal=239,240,241
ForegroundInactive=161,169,177

[Colors:View]
BackgroundNormal=27,30,32
BackgroundAlternate=35,38,41
DecorationFocus=61,174,233
DecorationHover=61,174,233
ForegroundPositive=26,117,65
ForegroundNeutral=166,78,0
ForegroundNegative=179,56,68

[Colors:Header]
BackgroundNormal=49,54,59
ForegroundNormal=239,240,241

[Colors:Header][Inactive]
BackgroundNormal=1,2,3

[Colors:Button]
BackgroundNormal=49,54,59

[Colors:Selection]
BackgroundNormal=61,174,233
ForegroundNormal=252,252,252

[KDE]
frameContrast=0.2
";

    #[test]
    fn a_missing_kdeglobals_is_absent() {
        assert!(matches!(read_current(), Read::Absent));
        assert!(!offer());
    }

    #[test]
    fn text_that_is_not_utf8_is_absent_and_a_failed_read_is_tried_again() {
        let invalid = std::io::Error::new(std::io::ErrorKind::InvalidData, "not utf-8");
        assert!(matches!(classify(Err(invalid)), Read::Absent));
        let missing = std::io::Error::new(std::io::ErrorKind::NotFound, "gone");
        assert!(matches!(classify(Err(missing)), Read::Absent));
        let busy = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "busy");
        assert!(matches!(classify(Err(busy)), Read::Unread));
    }

    #[test]
    fn a_dark_scheme_maps_its_window_header_and_hover() {
        let scheme = parse(DARK).unwrap();
        assert!(scheme.dark);
        assert_eq!(scheme.theme.name, "Breeze Dark");
        let p = super::super::theme::custom_palette(true, &scheme.theme);
        assert_eq!(p.bg, eframe::egui::Color32::from_rgb(35, 38, 41));
        assert_eq!(p.toolbar, eframe::egui::Color32::from_rgb(49, 54, 59));
        assert_eq!(p.field, eframe::egui::Color32::from_rgb(27, 30, 32));
        assert_ne!(p.bg, eframe::egui::Color32::from_rgb(1, 2, 3));
        assert_eq!(p.button, eframe::egui::Color32::from_rgb(61, 174, 233));
        let [r, g, b, _] = p.on_button.to_array();
        assert!(contrast([r, g, b, 255], [61, 174, 233, 255]) >= 4.5);

        let without_label = DARK.replace("ForegroundNormal=252,252,252", "");
        let scheme = parse(&without_label).unwrap();
        let p = super::super::theme::custom_palette(true, &scheme.theme);
        let [r, g, b, _] = p.on_button.to_array();
        assert!(contrast([r, g, b, 255], [61, 174, 233, 255]) >= 4.5);
    }

    #[test]
    fn a_light_window_is_the_light_theme_and_a_scheme_without_a_header_uses_it_for_the_bar() {
        let light = "[Colors:Window]\nBackgroundNormal=252,252,252\nForegroundNormal=35,38,41\n";
        let scheme = parse(light).unwrap();
        assert!(!scheme.dark);
        assert_eq!(scheme.theme.name, "KDE Plasma");
        let p = super::super::theme::custom_palette(false, &scheme.theme);
        assert_eq!(p.bg, p.toolbar);
    }

    #[test]
    fn installed_schemes_are_copied_into_themes_folder_once() {
        let dir = std::env::temp_dir().join(format!("picasso-kde-schemes-{}", std::process::id()));
        let folder = dir.join("themes");
        let schemes = dir.join("color-schemes");
        std::fs::create_dir_all(&schemes).unwrap();
        let sea = DARK.replace("Name=Breeze Dark", "Name=Sea Dark");
        std::fs::write(schemes.join("SeaDark.colors"), &sea).unwrap();
        assert_eq!(
            install_into(std::slice::from_ref(&schemes), None, &folder),
            1
        );
        let written = std::fs::read_to_string(folder.join("Sea.json")).unwrap();
        let imported = super::super::theme_file::import(&written).unwrap();
        assert_eq!(imported.name(), "Sea");
        assert!(imported.light.is_none() && imported.dark.is_some());
        // The same scheme is already present.
        assert_eq!(install_into(&[schemes], None, &folder), 0);
        assert_eq!(
            std::fs::read_to_string(folder.join("Sea.json")).unwrap(),
            written
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_light_and_dark_variant_are_one_theme_file() {
        let dir = std::env::temp_dir().join(format!("picasso-kde-pair-{}", std::process::id()));
        let folder = dir.join("themes");
        let schemes = dir.join("color-schemes");
        std::fs::create_dir_all(&schemes).unwrap();
        let dark = DARK
            .replace("Name=Breeze Dark", "Name=Sea Dark")
            .replace("ColorScheme=BreezeDark", "ColorScheme=SeaDark");
        let light = "\
[General]
Name=Sea Light
ColorScheme=SeaLight
[Colors:Window]
BackgroundNormal=252,252,252
ForegroundNormal=35,38,41
";
        std::fs::write(schemes.join("SeaDark.colors"), &dark).unwrap();
        std::fs::write(schemes.join("SeaLight.colors"), light).unwrap();
        let dark_scheme = parse(&dark).unwrap();
        let light_scheme = parse(light).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("SeaDark.json"),
            scheme_json(&dark_scheme.theme.name, None, Some(&dark_scheme)).unwrap(),
        )
        .unwrap();
        std::fs::write(
            folder.join("SeaLight.json"),
            scheme_json(&light_scheme.theme.name, Some(&light_scheme), None).unwrap(),
        )
        .unwrap();
        assert_eq!(install_into(&[schemes], None, &folder), 1);
        let imported = super::super::theme_file::import(
            &std::fs::read_to_string(folder.join("Sea.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(imported.name(), "Sea");
        assert!(imported.light.is_some() && imported.dark.is_some());
        assert!(!folder.join("SeaDark.json").exists());
        assert!(!folder.join("SeaLight.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn installed_breeze_variants_are_not_copied_beside_the_ready_made_theme() {
        let dir = std::env::temp_dir().join(format!("picasso-kde-breeze-{}", std::process::id()));
        let folder = dir.join("themes");
        let schemes = dir.join("color-schemes");
        std::fs::create_dir_all(&schemes).unwrap();
        let light = DARK
            .replace("Name=Breeze Dark", "Name=Breeze Light")
            .replace("ColorScheme=BreezeDark", "ColorScheme=BreezeLight")
            .replace("BackgroundNormal=35,38,41", "BackgroundNormal=252,252,252")
            .replace("ForegroundNormal=239,240,241", "ForegroundNormal=35,38,41");
        std::fs::write(schemes.join("BreezeDark.colors"), DARK).unwrap();
        std::fs::write(schemes.join("BreezeLight.colors"), &light).unwrap();
        let dark_scheme = parse(DARK).unwrap();
        let light_scheme = parse(&light).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("BreezeDark.json"),
            scheme_json(&dark_scheme.theme.name, None, Some(&dark_scheme)).unwrap(),
        )
        .unwrap();
        std::fs::write(
            folder.join("BreezeLight.json"),
            scheme_json(&light_scheme.theme.name, Some(&light_scheme), None).unwrap(),
        )
        .unwrap();
        // An edited copy is not the file the installer wrote, so it stays.
        let edited = scheme_json(&dark_scheme.theme.name, None, Some(&dark_scheme))
            .unwrap()
            .replace("#232629", "#111111");
        // The edited file uses a different name path: keep a second folder's file below.
        assert_eq!(
            install_into(std::slice::from_ref(&schemes), None, &folder),
            0
        );
        assert!(!folder.join("BreezeDark.json").exists());
        assert!(!folder.join("BreezeLight.json").exists());
        assert!(!folder.join("Breeze.json").exists());
        let kept = dir.join("kept");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join("BreezeDark.json"), &edited).unwrap();
        assert_eq!(install_into(&[schemes], None, &kept), 0);
        assert_eq!(
            std::fs::read_to_string(kept.join("BreezeDark.json")).unwrap(),
            edited
        );
        let ready = ready_made_names();
        assert!(split_ready_made("Breeze Light", &ready));
        assert!(split_ready_made("Breeze Dark", &ready));
        assert!(split_ready_made("BreezeLight", &ready));
        assert!(split_ready_made("Oxygen Dark", &ready));
        assert!(!split_ready_made("Breeze", &ready));
        assert!(!split_ready_made("Oxygen", &ready));
        assert!(!split_ready_made("Breeze Classic", &ready));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_user_scheme_replaces_a_system_scheme_of_the_same_name() {
        let dir = std::env::temp_dir().join(format!("picasso-kde-user-{}", std::process::id()));
        let folder = dir.join("themes");
        let first = dir.join("usr-local");
        let second = dir.join("usr");
        let user = dir.join("home");
        for path in [&first, &second, &user] {
            std::fs::create_dir_all(path).unwrap();
        }
        let user_scheme = "\
[General]
Name=User Sea
[Colors:Window]
BackgroundNormal=252,252,252
ForegroundNormal=35,38,41
";
        let sea = DARK.replace("Name=Breeze Dark", "Name=Sea Dark");
        std::fs::write(first.join("SeaDark.colors"), &sea).unwrap();
        std::fs::write(second.join("SeaDark.colors"), user_scheme).unwrap();
        std::fs::write(user.join("SeaDark.colors"), user_scheme).unwrap();
        // The user's file is the oldest, and the later system directory is the newest.
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let mid = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(2_000_000);
        let new = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(3_000_000);
        set_modified(&user.join("SeaDark.colors"), old);
        set_modified(&first.join("SeaDark.colors"), mid);
        set_modified(&second.join("SeaDark.colors"), new);
        // Among system directories the first listed wins, so the later one does not.
        assert_eq!(install_into(&[first.clone(), second], None, &folder), 1);
        let system_copy = std::fs::read_to_string(folder.join("Sea.json")).unwrap();
        assert_eq!(
            super::super::theme_file::import(&system_copy)
                .unwrap()
                .name(),
            "Sea"
        );
        // In one pass the user's scheme is the one written, though its file is the oldest.
        let user_folder = dir.join("themes-user");
        assert_eq!(install_into(&[first], Some(&user), &user_folder), 1);
        let written = std::fs::read_to_string(user_folder.join("User Sea.json")).unwrap();
        assert_eq!(
            super::super::theme_file::import(&written).unwrap().name(),
            "User Sea"
        );
        // A user's copy stays even when the source scheme is newer.
        let kept = "{\n  \"name\": \"Kept\"\n}\n";
        let dest = user_folder.join("User Sea.json");
        std::fs::write(&dest, kept).unwrap();
        set_modified(&dest, std::time::SystemTime::UNIX_EPOCH);
        assert_eq!(install_into(&[], Some(&user), &user_folder), 0);
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), kept);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn set_modified(path: &std::path::Path, time: std::time::SystemTime) {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .unwrap();
        file.set_modified(time).unwrap();
    }
}
