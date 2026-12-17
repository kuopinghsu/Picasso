//! The interface and Story editor fonts of Settings: each a family and a
//! size, both following the desktop until changed.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

use super::{system_fonts, theme};
use crate::config::Config;

/// Sizes the interface font allows, in points.
pub const UI_SIZES: std::ops::RangeInclusive<f32> = 6.0..=24.0;
/// Sizes the Story editor font allows, in points.
pub const STORY_SIZES: std::ops::RangeInclusive<f32> = 8.0..=40.0;

/// The scales the size slider of Settings stops at, against the default
/// size.
pub const SCALES: [f32; 5] = [0.8, 1.0, 1.1, 1.3, 1.5];

/// A font of Settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontChoice {
    /// The family, "" for the default.
    pub family: String,
    /// The size in points, 0 for the default.
    pub size: f32,
}

impl FontChoice {
    /// The choice stored under `key` ("ui_font", "story_font").
    fn load(config: &Config, key: &str, valid_sizes: std::ops::RangeInclusive<f32>) -> Self {
        FontChoice {
            family: config
                .text(&format!("{key}_family"))
                .unwrap_or_default()
                .to_string(),
            size: config
                .number(&format!("{key}_size"))
                .filter(|size| valid_sizes.contains(size))
                .unwrap_or(0.0),
        }
    }

    pub fn save(&self, config: &mut Config, key: &str) {
        config.set(&format!("{key}_family"), self.family.as_str());
        config.set(&format!("{key}_size"), f64::from(self.size));
    }

    /// Whether both family and size are the defaults.
    pub fn is_default(&self) -> bool {
        self.family.is_empty() && self.size <= 0.0
    }

    /// The size used in points: the chosen one, else `default`, within
    /// `range`.
    pub fn size_in(&self, default: f32, range: &std::ops::RangeInclusive<f32>) -> f32 {
        let size = if self.size > 0.0 { self.size } else { default };
        size.clamp(*range.start(), *range.end())
    }

    /// The size of the scale `stop` of [`SCALES`] in points: `default`
    /// times it, to a tenth of a point and within `range`.
    pub fn scale_size(default: f32, stop: usize, range: &std::ops::RangeInclusive<f32>) -> f32 {
        let scale = SCALES[stop.min(SCALES.len() - 1)];
        ((default * scale * 10.0).round() / 10.0).clamp(*range.start(), *range.end())
    }

    /// The stops the slider shows, as indices into [`SCALES`]: those whose
    /// sizes differ once kept within `range`, as 1.3× and 1.5× of a large
    /// default can both be the largest size. Of stops of the same size, 1×
    /// is kept, or else the smallest scale.
    pub fn scale_stops(default: f32, range: &std::ops::RangeInclusive<f32>) -> Vec<usize> {
        let mut stops: Vec<usize> = Vec::new();
        for (i, &scale) in SCALES.iter().enumerate() {
            let size = Self::scale_size(default, i, range);
            match stops.last_mut() {
                Some(last) if (Self::scale_size(default, *last, range) - size).abs() < 0.05 => {
                    if scale == 1.0 {
                        *last = i;
                    }
                }
                _ => stops.push(i),
            }
        }
        stops
    }

    /// The stop of [`Self::scale_stops`] the size in use is on, if any: 1×
    /// while it follows the default.
    pub fn scale_stop(&self, default: f32, range: &std::ops::RangeInclusive<f32>) -> Option<usize> {
        let stops = Self::scale_stops(default, range);
        let one = stops.iter().position(|&i| SCALES[i] == 1.0);
        if self.size <= 0.0 {
            return one;
        }
        let size = self.size_in(default, range);
        let on = |p: &usize| (Self::scale_size(default, stops[*p], range) - size).abs() < 0.05;
        one.filter(on).or_else(|| (0..stops.len()).find(on))
    }

    /// Where the size in use falls along [`Self::scale_stops`], in stops:
    /// 2.5 is halfway between the third and the fourth.
    pub fn scale_at(&self, default: f32, range: &std::ops::RangeInclusive<f32>) -> f32 {
        if let Some(stop) = self.scale_stop(default, range) {
            return stop as f32;
        }
        let stops = Self::scale_stops(default, range);
        let size = self.size_in(default, range);
        let last = stops.len() - 1;
        let at = |p: usize| Self::scale_size(default, stops[p], range);
        if size <= at(0) {
            return 0.0;
        }
        (0..last)
            .find(|&p| size <= at(p + 1))
            .map_or(last as f32, |p| {
                let (a, b) = (at(p), at(p + 1));
                p as f32 + if b > a { (size - a) / (b - a) } else { 0.0 }
            })
    }

    /// Sets the size to the stop `stop` of [`Self::scale_stops`]; at 1× the
    /// font follows the default again.
    pub fn set_scale(&mut self, default: f32, stop: usize, range: &std::ops::RangeInclusive<f32>) {
        let stops = Self::scale_stops(default, range);
        let i = stops[stop.min(stops.len() - 1)];
        self.size = if SCALES[i] == 1.0 {
            0.0
        } else {
            Self::scale_size(default, i, range)
        };
    }

    /// Reads a size typed in points ("13", "12.5", "12,5" or "14pt"): to a
    /// tenth of a point within `range`, or `None` when it is no number.
    pub fn typed_size(text: &str, range: &std::ops::RangeInclusive<f32>) -> Option<f32> {
        let text = text.trim().trim_end_matches("pt").trim().replace(',', ".");
        let size: f32 = text.parse().ok().filter(|s: &f32| s.is_finite())?;
        Some(((size * 10.0).round() / 10.0).clamp(*range.start(), *range.end()))
    }
}

/// The fonts in use: the choices of Settings and what they come to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fonts {
    pub ui: FontChoice,
    pub story: FontChoice,
}

impl Fonts {
    pub fn load(config: &Config) -> Self {
        Fonts {
            ui: FontChoice::load(config, "ui_font", UI_SIZES),
            story: FontChoice::load(config, "story_font", STORY_SIZES),
        }
    }

    pub fn save(&self, config: &mut Config) {
        self.ui.save(config, "ui_font");
        self.story.save(config, "story_font");
    }

    /// The interface family to look up: the chosen one, else the desktop's.
    pub fn ui_family(&self) -> &str {
        if self.ui.family.is_empty() {
            &system_fonts::ui().family
        } else {
            &self.ui.family
        }
    }

    /// The Story editor family to look up: the chosen one, else the
    /// interface's.
    pub fn story_family(&self) -> &str {
        if self.story.family.is_empty() {
            self.ui_family()
        } else {
            &self.story.family
        }
    }

    /// Interface size in points: the chosen one, else the desktop's.
    pub fn ui_pt(&self) -> f32 {
        if self.ui.size > 0.0 {
            self.ui.size
        } else {
            system_fonts::ui().size
        }
    }

    /// Body text of the interface, in egui points.
    pub fn ui_px(&self) -> f32 {
        system_fonts::pt_to_px(self.ui_pt())
    }

    /// Story editor body size in points: the chosen one, else the
    /// interface's, grown as Story text is against the interface's.
    pub fn story_pt(&self) -> f32 {
        if self.story.size > 0.0 {
            self.story.size
        } else {
            let px = theme::STORY_CLASSIC_PX * self.ui_px() / system_fonts::CLASSIC_PX;
            (system_fonts::px_to_pt(px) * 2.0).round() / 2.0
        }
    }

    /// Body text of the Story editor, in egui points.
    pub fn story_px(&self) -> f32 {
        system_fonts::pt_to_px(self.story_pt())
    }

    /// Installs the fonts and sizes in `ctx`; [`theme::apply`] after it has
    /// the style follow the interface size.
    pub fn install(&self, ctx: &egui::Context) {
        ctx.set_fonts(self.definitions());
        theme::set_story_family(true);
        theme::set_ui_px(self.ui_px());
        theme::set_story_px(self.story_px());
    }

    /// egui's fonts, behind the chosen interface font, and the Story
    /// families: its font, its bold face, then the interface's.
    fn definitions(&self) -> FontDefinitions {
        let mut fonts = FontDefinitions::default();
        let symbols = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(FontFamily::Name(theme::SYMBOLS.into()), symbols);
        let ui_family = self.ui_family();
        // The interface font, then the language's own font for Chinese
        // characters, ahead of those found for other text later: the
        // system's lookup takes its first CJK font, which on Linux is
        // often the Japanese one.
        let han = crate::i18n::current()
            .han_families()
            .iter()
            .find_map(|family| load(&mut fonts, family, 400));
        let ui = load(&mut fonts, ui_family, 400);
        // A desktop font with Chinese characters of its own, such as
        // Windows' in Chinese, would draw Japanese in Chinese forms, so
        // the language's font goes first, as on a desktop in that language.
        let han_first = self.ui.family.is_empty()
            && ui
                .as_ref()
                .and_then(|name| fonts.font_data.get(name))
                .is_some_and(|data| has_char(data, '一'));
        let order = if han_first { [han, ui] } else { [ui, han] };
        let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
        for name in order.into_iter().rev().flatten() {
            if !proportional.contains(&name) {
                proportional.insert(0, name);
            }
        }
        let interface = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        let story_family = self.story_family();
        let regular = if story_family == ui_family {
            None
        } else {
            load(&mut fonts, story_family, 400)
        };
        let bold = load(&mut fonts, story_family, 700);
        let story: Vec<String> = regular.into_iter().chain(interface).collect();
        let story_bold = bold.into_iter().chain(story.iter().cloned()).collect();
        fonts
            .families
            .insert(FontFamily::Name(theme::STORY.into()), story);
        fonts
            .families
            .insert(FontFamily::Name(theme::STORY_BOLD.into()), story_bold);
        fonts
    }
}

/// Whether the face in `data` has a glyph for `c`.
fn has_char(data: &FontData, c: char) -> bool {
    use ab_glyph::Font as _;
    ab_glyph::FontRef::try_from_slice_and_index(data.bytes(), data.index)
        .is_ok_and(|font| font.glyph_id(c).0 != 0)
}

/// Adds the face of `family` nearest to `weight` to `fonts` and names it;
/// for a bold one, only a face at least semibold, as a variable font's
/// regular face takes its weight from the text itself.
fn load(fonts: &mut FontDefinitions, family: &str, weight: u16) -> Option<String> {
    let face = system_fonts::face(family, weight)?;
    if weight >= 600 && face.weight < 600 {
        return None;
    }
    let name = format!("{}#{}", face.path, face.index);
    fonts
        .font_data
        .entry(name.clone())
        .or_insert_with(|| Arc::new(FontData::from_blob(face.bytes, face.index)));
    Some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_sizes_must_fit_their_respective_pickers() {
        let dir = std::env::temp_dir().join(format!("picasso-font-sizes-{}", std::process::id()));
        let (_scratch, db) = super::super::headless::Scratch::new(dir.clone());
        let mut config = Config::load(&dir.join("config"), &db);
        config.set("ui_font_family", "Inter");

        for (ui, story, expected_ui, expected_story) in [
            (6.0, 40.0, 6.0, 40.0),
            (24.0, 8.0, 24.0, 8.0),
            (500.0, 6.0, 0.0, 0.0),
            (30.0, 30.0, 0.0, 30.0),
            (0.0, 41.0, 0.0, 0.0),
        ] {
            config.set("ui_font_size", ui);
            config.set("story_font_size", story);
            let fonts = Fonts::load(&config);
            assert_eq!(fonts.ui.size, expected_ui);
            assert_eq!(fonts.story.size, expected_story);
            assert_eq!(fonts.ui.family, "Inter");
        }
    }

    #[test]
    fn the_defaults_follow_the_desktop_and_story_follows_the_interface() {
        let fonts = Fonts::default();
        assert_eq!(fonts.ui_family(), system_fonts::ui().family);
        assert_eq!(fonts.story_family(), fonts.ui_family());
        assert_eq!(fonts.ui_px(), system_fonts::CLASSIC_PX);
        assert!((fonts.story_px() - theme::STORY_CLASSIC_PX).abs() < 0.5);

        let chosen = Fonts {
            ui: FontChoice {
                family: "Inter".into(),
                size: 12.0,
            },
            story: FontChoice::default(),
        };
        assert_eq!(chosen.story_family(), "Inter");
        assert_eq!(chosen.ui_pt(), 12.0);
        assert!(chosen.story_pt() > chosen.ui_pt());
    }

    #[test]
    fn scale_stops_follow_the_default_and_typed_sizes_are_read() {
        let range = STORY_SIZES;
        let mut font = FontChoice::default();
        assert_eq!(font.scale_stop(13.0, &range), Some(1));
        assert_eq!(font.scale_at(13.0, &range), 1.0);
        let sizes: Vec<f32> = (0..SCALES.len())
            .map(|i| FontChoice::scale_size(13.0, i, &range))
            .collect();
        assert_eq!(sizes, [10.4, 13.0, 14.3, 16.9, 19.5]);
        font.set_scale(13.0, 3, &range);
        assert_eq!(font.size, 16.9);
        assert_eq!(font.scale_stop(13.0, &range), Some(3));
        // 1× follows the default again rather than keeping its size.
        font.set_scale(13.0, 1, &range);
        assert_eq!(font.size, 0.0);
        font.size = 13.0;
        assert_eq!(font.scale_stop(13.0, &range), Some(1));
        // A size between two stops falls between them on the slider.
        font.size = 15.6;
        assert_eq!(font.scale_stop(13.0, &range), None);
        assert!((font.scale_at(13.0, &range) - 2.5).abs() < 0.01);
        font.size = 40.0;
        assert_eq!(font.scale_at(13.0, &range), 4.0);
        font.size = 8.0;
        assert_eq!(font.scale_at(13.0, &range), 0.0);
        // Stops of the same size once kept in range are shown once.
        let ui = 6.0..=18.0;
        assert_eq!(FontChoice::scale_stops(14.7, &ui), [0, 1, 2, 3]);
        let mut font = FontChoice::default();
        font.set_scale(14.7, 3, &ui);
        assert_eq!(font.size, 18.0);
        assert_eq!(FontChoice::scale_stops(6.0, &ui)[0], 1);
        // Typed sizes: points, a comma for the decimal, a unit, the range.
        assert_eq!(FontChoice::typed_size(" 12.5 ", &range), Some(12.5));
        assert_eq!(FontChoice::typed_size("12,5", &range), Some(12.5));
        assert_eq!(FontChoice::typed_size("14pt", &range), Some(14.0));
        assert_eq!(FontChoice::typed_size("13.26", &range), Some(13.3));
        assert_eq!(FontChoice::typed_size("99", &range), Some(40.0));
        assert_eq!(FontChoice::typed_size("2", &range), Some(8.0));
        assert_eq!(FontChoice::typed_size("big", &range), None);
        assert_eq!(FontChoice::typed_size("", &range), None);
        assert_eq!(FontChoice::typed_size("NaN", &range), None);
    }

    #[test]
    fn the_story_families_are_always_installed() {
        let fonts = Fonts {
            ui: FontChoice::default(),
            story: FontChoice {
                family: "No Such Family Anywhere".into(),
                size: 0.0,
            },
        }
        .definitions();
        let interface = &fonts.families[&FontFamily::Proportional];
        assert_eq!(
            &fonts.families[&FontFamily::Name(theme::STORY.into())],
            interface
        );
        assert_eq!(
            &fonts.families[&FontFamily::Name(theme::STORY_BOLD.into())],
            interface
        );
    }

    #[test]
    fn a_chosen_family_comes_first() {
        let Some(family) = system_fonts::families().first() else {
            return;
        };
        let fonts = Fonts {
            ui: FontChoice {
                family: family.name.clone(),
                size: 0.0,
            },
            story: FontChoice::default(),
        }
        .definitions();
        let first = &fonts.families[&FontFamily::Proportional][0];
        assert!(!FontDefinitions::builtin_font_names().contains(&first.as_str()));
    }
}
