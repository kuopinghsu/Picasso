//! The interface font the desktop is set to, and the font families
//! installed, for the fonts of Settings.
//!
//! Sizes are in typographic points, as desktops give them; [`pt_to_px`]
//! turns them into egui points.

use std::sync::OnceLock;

/// A font of the desktop: the family to look up and the size, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemFont {
    /// The family to look up in the font database ("" = egui's own font).
    pub family: String,
    /// The name shown for it in Settings.
    pub label: String,
    pub size: f32,
}

impl SystemFont {
    #[cfg_attr(
        any(test, windows, all(unix, not(target_os = "macos"))),
        allow(dead_code)
    )]
    fn new(family: &str, label: &str, size: f32) -> Self {
        SystemFont {
            family: family.to_string(),
            label: label.to_string(),
            size,
        }
    }

    #[cfg_attr(any(test, target_os = "macos"), allow(dead_code))]
    fn named(family: &str, size: f32) -> Self {
        SystemFont {
            family: family.to_string(),
            label: family.to_string(),
            size,
        }
    }
}

/// The size of body text before the interface followed the desktop, in
/// egui points; the type scale of `theme` was made for it.
pub const CLASSIC_PX: f32 = 13.5;

/// Points to egui points: 96 pixels to 72 points on Linux and Windows, one
/// to one on macOS.
pub fn pt_to_px(pt: f32) -> f32 {
    if cfg!(target_os = "macos") {
        pt
    } else {
        pt * 96.0 / 72.0
    }
}

/// egui points to points, the inverse of [`pt_to_px`].
pub fn px_to_pt(px: f32) -> f32 {
    if cfg!(target_os = "macos") {
        px
    } else {
        px * 72.0 / 96.0
    }
}

/// The desktop's interface font, detected once.
pub fn ui() -> &'static SystemFont {
    static FONT: OnceLock<SystemFont> = OnceLock::new();
    FONT.get_or_init(detect)
}

/// Tests keep egui's font and the sizes of before, whatever desktop runs them.
#[cfg(test)]
fn detect() -> SystemFont {
    SystemFont {
        family: String::new(),
        label: String::new(),
        size: px_to_pt(CLASSIC_PX),
    }
}

/// The interface size on macOS, in points: AppKit's body text.
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
pub const MACOS_UI_PT: f32 = 13.0;

/// Windows' message font size by default, in points: the size of classic
/// Win32 dialogs.
#[cfg(any(test, windows))]
const WINDOWS_MESSAGE_PT: f32 = 9.0;

/// The interface size on Windows by default, in points: Fluent's 14px body
/// text, which modern Windows apps use, rather than the 9 pt of classic
/// dialogs.
#[cfg_attr(not(any(test, windows)), allow(dead_code))]
pub const WINDOWS_UI_PT: f32 = 10.5;

/// The interface size on Linux when the desktop names none, in points: the
/// default of GNOME's Cantarell and KDE's Noto Sans alike.
pub const LINUX_UI_PT: f32 = 10.0;

/// The interface size for a Windows message font of `message_pt`:
/// [`WINDOWS_UI_PT`] at the default, and larger or smaller in proportion
/// when the message font was changed.
#[cfg(any(test, windows))]
fn windows_ui_size(message_pt: f32) -> f32 {
    (message_pt * WINDOWS_UI_PT / WINDOWS_MESSAGE_PT * 2.0).round() / 2.0
}

#[cfg(all(not(test), target_os = "macos"))]
fn detect() -> SystemFont {
    SystemFont::new("System Font", "San Francisco", MACOS_UI_PT)
}

#[cfg(all(not(test), windows))]
fn detect() -> SystemFont {
    windows_message_font()
        .map(|f| SystemFont::named(&f.family, windows_ui_size(f.size)))
        .unwrap_or_else(|| SystemFont::named("Segoe UI", WINDOWS_UI_PT))
}

/// The message font of the system, as dialogs use it.
#[cfg(all(not(test), windows))]
fn windows_message_font() -> Option<SystemFont> {
    use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS,
    };
    // SAFETY: the structure is plain data the call fills in; its size is
    // set as it requires.
    let metrics = unsafe {
        let mut m: NONCLIENTMETRICSW = std::mem::zeroed();
        m.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
        let ok = SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            m.cbSize,
            (&mut m as *mut NONCLIENTMETRICSW).cast(),
            0,
        );
        (ok != 0).then_some(m)
    }?;
    let font = metrics.lfMessageFont;
    let len = font.lfFaceName.iter().position(|&c| c == 0).unwrap_or(32);
    let family = String::from_utf16_lossy(&font.lfFaceName[..len]);
    // A negative height is the em height in pixels; a positive one is the
    // cell height, with the internal leading, which only the font's metrics
    // would tell: the default size then.
    if font.lfHeight >= 0 {
        return (!family.is_empty()).then(|| SystemFont::named(&family, WINDOWS_MESSAGE_PT));
    }
    // SAFETY: takes no arguments and only reads the system DPI.
    let dpi = unsafe { GetDpiForSystem() }.max(1) as f32;
    let size = (font.lfHeight.unsigned_abs() as f32 * 72.0 / dpi * 2.0).round() / 2.0;
    (!family.is_empty() && size > 0.0).then(|| SystemFont::named(&family, size))
}

#[cfg(all(not(test), not(target_os = "macos"), not(windows)))]
fn detect() -> SystemFont {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_uppercase();
    let kde = desktop.contains("KDE") || std::env::var_os("KDE_FULL_SESSION").is_some();
    if kde {
        return kde_font(&kdeglobals().unwrap_or_default());
    }
    let gnome_like = ["GNOME", "UNITY", "CINNAMON", "BUDGIE", "PANTHEON", "MATE"]
        .iter()
        .any(|d| desktop.contains(d));
    if gnome_like {
        if let Some(ui) = gsettings("org.gnome.desktop.interface", "font-name") {
            return ui;
        }
    }
    SystemFont::named(&fc_family("sans-serif").unwrap_or_default(), LINUX_UI_PT)
}

#[cfg(all(not(test), not(target_os = "macos"), not(windows)))]
fn kdeglobals() -> Option<String> {
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|d| d.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".config")))?;
    std::fs::read_to_string(dir.join("kdeglobals")).ok()
}

/// The interface font of KDE Plasma's `kdeglobals`, or Plasma's default.
#[cfg_attr(any(test, target_os = "macos", windows), allow(dead_code))]
fn kde_font(kdeglobals: &str) -> SystemFont {
    let mut general = false;
    let mut ui = None;
    for line in kdeglobals.lines().map(str::trim) {
        if line.starts_with('[') {
            general = line == "[General]";
        } else if general {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "font" {
                    ui = qt_font(value);
                }
            }
        }
    }
    ui.unwrap_or_else(|| SystemFont::named("Noto Sans", LINUX_UI_PT))
}

/// A font as Qt writes it: "Noto Sans,10,-1,5,400,…", with the size in points, or -1 and the
/// size in pixels next.
#[cfg_attr(any(test, target_os = "macos", windows), allow(dead_code))]
fn qt_font(value: &str) -> Option<SystemFont> {
    let mut fields = value.split(',').map(str::trim);
    let family = fields.next().filter(|f| !f.is_empty())?;
    let points: f32 = fields.next()?.parse().ok()?;
    let size = if points > 0.0 {
        points
    } else {
        px_to_pt(fields.next()?.parse::<f32>().ok().filter(|p| *p > 0.0)?)
    };
    Some(SystemFont::named(family, size))
}

#[cfg(all(not(test), not(target_os = "macos"), not(windows)))]
fn gsettings(schema: &str, key: &str) -> Option<SystemFont> {
    let out = std::process::Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()?;
    pango_font(String::from_utf8_lossy(&out.stdout).trim(), has_family)
}

/// A font as GNOME stores it: "'Cantarell 11'", the family and then the size in points.
/// Style words after the family are dropped only while the name with them is not a family
/// `installed` knows: "Fira Sans Condensed" is a family of its own.
#[cfg_attr(any(test, target_os = "macos", windows), allow(dead_code))]
fn pango_font(value: &str, installed: impl Fn(&str) -> bool) -> Option<SystemFont> {
    let value = value.trim().trim_matches(|c| c == '\'' || c == '"').trim();
    let (family, size) = value.rsplit_once(' ')?;
    let size: f32 = size.parse().ok().filter(|s: &f32| *s > 0.0)?;
    let mut family = family.trim().trim_end_matches(',').trim();
    // Pango names the style after the family ("Cantarell Bold 11"); the family is looked up
    // without it.
    const STYLES: &[&str] = &[
        "Thin",
        "Ultra-Light",
        "Extra-Light",
        "Light",
        "Semi-Light",
        "Book",
        "Regular",
        "Normal",
        "Medium",
        "Semi-Bold",
        "Demi-Bold",
        "Bold",
        "Ultra-Bold",
        "Extra-Bold",
        "Heavy",
        "Black",
        "Italic",
        "Oblique",
        "Condensed",
        "Semi-Condensed",
        "Expanded",
        "Small-Caps",
    ];
    while let Some((rest, last)) = family.rsplit_once(' ') {
        if installed(family) || !STYLES.iter().any(|s| s.eq_ignore_ascii_case(last)) {
            break;
        }
        family = rest.trim_end();
    }
    (!family.is_empty()).then(|| SystemFont::named(family, size))
}

#[cfg(all(not(test), not(target_os = "macos"), not(windows)))]
fn fc_family(pattern: &str) -> Option<String> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{family[0]}", pattern])
        .output()
        .ok()?;
    let family = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!family.is_empty()).then_some(family)
}

/// The fonts installed, in the system and the user's font folders, read once.
fn database() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// Starts reading the installed fonts on another thread, for the first font lookup not to wait;
/// only once, however often called.
pub fn warm() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| {
            database();
            families();
        });
    });
}

/// [`families`] once they have been read, without waiting for them: `None` while [`warm`]
/// still reads them, which this starts if it hasn't.
pub fn families_if_ready() -> Option<&'static [Family]> {
    let ready = FAMILIES.get().map(Vec::as_slice);
    if ready.is_none() {
        warm();
    }
    ready
}

#[cfg_attr(any(test, target_os = "macos", windows), allow(dead_code))]
fn has_family(family: &str) -> bool {
    database()
        .faces()
        .any(|f| f.families.iter().any(|(n, _)| n == family))
}

static FAMILIES: OnceLock<Vec<Family>> = OnceLock::new();

/// An installed font family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    pub name: String,
    /// Whether its faces are fixed-width.
    pub mono: bool,
}

/// The font families installed, by name, without the hidden ones (named with a leading dot).
pub fn families() -> &'static [Family] {
    FAMILIES.get_or_init(|| {
        let mut by_name = std::collections::BTreeMap::<String, bool>::new();
        for face in database().faces() {
            let Some((name, _)) = face.families.first() else {
                continue;
            };
            if name.is_empty() || name.starts_with('.') {
                continue;
            }
            *by_name.entry(name.clone()).or_default() |= face.monospaced;
        }
        let mut list: Vec<Family> = by_name
            .into_iter()
            .map(|(name, mono)| Family { name, mono })
            .collect();
        list.sort_by_cached_key(|f| f.name.to_lowercase());
        list
    })
}

/// A face read from a font file.
pub struct Face {
    /// The file, or a name for it, unique to the face's data.
    pub path: String,
    /// The whole file, mapped into memory where it can be.
    pub bytes: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync>,
    pub index: u32,
    pub weight: u16,
}

/// The upright face of `family` nearest to `weight` (400 regular, 600 semibold, 700 bold).
pub fn face(family: &str, weight: u16) -> Option<Face> {
    if family.is_empty() {
        return None;
    }
    let db = database();
    let id = db.query(&fontdb::Query {
        families: &[fontdb::Family::Name(family)],
        weight: fontdb::Weight(weight),
        stretch: fontdb::Stretch::Normal,
        style: fontdb::Style::Normal,
    })?;
    let info = db.face(id)?;
    let path = match &info.source {
        fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) => p.display().to_string(),
        fontdb::Source::Binary(_) => format!("{family}:{weight}"),
    };
    let weight_found = info.weight.0;
    let index = info.index;
    let bytes: std::sync::Arc<dyn AsRef<[u8]> + Send + Sync> = match &info.source {
        fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => {
            let file = std::fs::File::open(path).ok()?;
            // SAFETY: font files are only replaced, not written in place, by
            // the font installers; a font removed while mapped stays readable.
            std::sync::Arc::new(unsafe { memmap2::Mmap::map(&file) }.ok()?)
        }
        fontdb::Source::Binary(_) => {
            std::sync::Arc::new(db.with_face_data(id, |data, _| data.to_vec())?)
        }
    };
    Some(Face {
        path,
        bytes,
        index,
        weight: weight_found,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_follows_its_message_font_at_the_fluent_size() {
        assert_eq!(windows_ui_size(WINDOWS_MESSAGE_PT), WINDOWS_UI_PT);
        assert_eq!(windows_ui_size(12.0), 14.0);
        assert_eq!(MACOS_UI_PT, 13.0);
        assert_eq!(LINUX_UI_PT, 10.0);
    }

    #[test]
    fn plasma_fonts_are_read_from_kdeglobals() {
        let ui =
            kde_font("[Colors:View]\nfont=Wrong,9\n[General]\nfont=Inter,11,-1,5,400,0,0,0,0,0\n");
        assert_eq!((ui.family.as_str(), ui.size), ("Inter", 11.0));
        let ui = kde_font("[General]\nfont=Inter,-1,16,5,400,0\n");
        assert_eq!(ui.size, px_to_pt(16.0));
        // Plasma's own default when the file says nothing.
        let ui = kde_font("[General]\nColorScheme=BreezeDark\n");
        assert_eq!((ui.family.as_str(), ui.size), ("Noto Sans", 10.0));
    }

    #[test]
    fn gnome_fonts_name_the_family_then_the_size() {
        let none = |_: &str| false;
        let f = pango_font("'Cantarell 11'", none).unwrap();
        assert_eq!((f.family.as_str(), f.size), ("Cantarell", 11.0));
        let f = pango_font("'Noto Sans Bold Italic 10.5'", none).unwrap();
        assert_eq!((f.family.as_str(), f.size), ("Noto Sans", 10.5));
        // A family whose own name ends in a style word keeps its first word.
        assert_eq!(pango_font("'Bold 9'", none).unwrap().family, "Bold");
        // An installed family keeps the style words of its own name.
        let fira = |f: &str| f == "Fira Sans Condensed";
        let f = pango_font("'Fira Sans Condensed Bold 10'", fira).unwrap();
        assert_eq!(f.family, "Fira Sans Condensed");
        assert!(pango_font("''", none).is_none());
        assert!(pango_font("'Cantarell'", none).is_none());
    }

    #[test]
    fn points_become_egui_points() {
        let px = pt_to_px(10.0);
        if cfg!(target_os = "macos") {
            assert_eq!(px, 10.0);
        } else {
            assert!((px - 13.333).abs() < 0.01);
        }
        assert!((px_to_pt(px) - 10.0).abs() < 1e-4);
    }

    #[test]
    fn installed_families_are_listed_once_without_hidden_ones() {
        let list = families();
        let mut names: Vec<&str> = list.iter().map(|f| f.name.as_str()).collect();
        assert!(names.iter().all(|n| !n.starts_with('.')));
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before);
        if let Some(first) = list.first() {
            let face = face(&first.name, 400).expect("a listed family has a face");
            assert!(!(*face.bytes).as_ref().is_empty());
        }
        assert!(face("", 400).is_none());
        assert!(face("No Such Family Anywhere", 400).is_none());
        assert_eq!(families_if_ready().map(<[Family]>::len), Some(list.len()));
    }
}
