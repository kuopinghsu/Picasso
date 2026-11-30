//! The interface and Story editor fonts of Settings: each a family and a
//! size, both following the desktop until changed.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

use super::{system_fonts, theme};
use crate::config::Config;

/// Sizes the interface font offers, in points.
pub const UI_SIZES: std::ops::RangeInclusive<u8> = 6..=24;
/// Sizes the Story editor font offers, in points.
pub const STORY_SIZES: std::ops::RangeInclusive<u8> = 8..=40;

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
    fn load(config: &Config, key: &str, sizes: std::ops::RangeInclusive<u8>) -> Self {
        let valid_sizes = f32::from(*sizes.start())..=f32::from(*sizes.end());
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
        let ui_family = self.ui_family();
        if let Some(name) = load(&mut fonts, ui_family, 400) {
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, name);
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
        .or_insert_with(|| Arc::new(FontData::from_blob(Arc::new(face.bytes), face.index)));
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
