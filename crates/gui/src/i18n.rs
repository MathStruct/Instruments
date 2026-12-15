//! Editor language and translations. English source strings live alongside their controls.

use std::{
    collections::BTreeMap,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicU8, Ordering},
    },
};

use egui::{FontData, FontDefinitions, FontFamily, epaint::text::FontTweak};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    #[default]
    English,
    German,
    SimplifiedChinese,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::English, Self::German, Self::SimplifiedChinese];

    pub const fn tag(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::German => "de",
            Self::SimplifiedChinese => "zh-Hans",
        }
    }

    pub const fn native_name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::German => "Deutsch",
            Self::SimplifiedChinese => "简体中文",
        }
    }

    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|language| tag.eq_ignore_ascii_case(language.tag()))
    }

    pub fn from_locale(locale: &str) -> Self {
        let base = locale.split(['-', '_', '.', '@']).next().unwrap_or("");
        if base.eq_ignore_ascii_case("de") {
            Self::German
        } else if base.eq_ignore_ascii_case("zh") {
            Self::SimplifiedChinese
        } else {
            Self::English
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(Language::English as u8);

pub fn current_language() -> Language {
    Language::ALL[CURRENT.load(Ordering::Relaxed) as usize]
}

pub fn set_language(language: Language) {
    CURRENT.store(language as u8, Ordering::Relaxed);
}

pub type Catalogue = BTreeMap<String, String>;

static GERMAN: LazyLock<Catalogue> =
    LazyLock::new(|| parse_catalogue(include_str!("../assets/i18n/de.toml")));
static CHINESE: LazyLock<Catalogue> =
    LazyLock::new(|| parse_catalogue(include_str!("../assets/i18n/zh-Hans.toml")));

fn parse_catalogue(source: &str) -> Catalogue {
    toml::from_str(source).expect("embedded editor translation catalogue is valid TOML")
}

pub fn catalogue(language: Language) -> Option<&'static Catalogue> {
    match language {
        Language::English => None,
        Language::German => Some(&GERMAN),
        Language::SimplifiedChinese => Some(&CHINESE),
    }
}

pub fn lookup(language: Language, key: &str, english: &'static str) -> &'static str {
    catalogue(language)
        .and_then(|entries| entries.get(key))
        .map_or(english, String::as_str)
}

pub(crate) fn lookup_key(namespace: &str, key: &str, english: &'static str) -> &'static str {
    let language = current_language();
    if language == Language::English {
        return english;
    }
    lookup(language, &format!("{namespace}.{key}"), english)
}

pub(crate) fn lookup_field(
    namespace: &str,
    key: &str,
    field: &str,
    english: &'static str,
) -> &'static str {
    let language = current_language();
    if language == Language::English {
        return english;
    }
    lookup(language, &format!("{namespace}.{key}.{field}"), english)
}

#[cfg(feature = "embedded-cjk-font")]
pub const CJK_FONT: &[u8] = include_bytes!("../assets/fonts/InstrumentsKaiSC-Subset.ttf");

pub(crate) fn install_fonts(ctx: &egui::Context) {
    #[cfg(feature = "embedded-cjk-font")]
    install(ctx, FontData::from_static(CJK_FONT));
    #[cfg(not(feature = "embedded-cjk-font"))]
    if !has_cjk_font(ctx) {
        ctx.set_fonts(FontDefinitions::default());
    }
}

pub fn install_cjk_font(ctx: &egui::Context, bytes: Vec<u8>) {
    install(ctx, FontData::from_owned(bytes));
}

pub fn has_cjk_font(ctx: &egui::Context) -> bool {
    ctx.data(|d| {
        d.get_temp::<bool>(egui::Id::unique("Instruments Kai SC"))
            .unwrap_or_default()
    })
}

fn install(ctx: &egui::Context, font: FontData) {
    let mut fonts = FontDefinitions::default();
    let name = "Instruments Kai SC";
    fonts.font_data.insert(
        name.to_owned(),
        Arc::new(font.tweak(FontTweak {
            scale: 1.05,
            ..Default::default()
        })),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push(name.to_owned());
    }
    ctx.set_fonts(fonts);
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(name), true));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_translation_uses_inline_english() {
        assert_eq!(
            lookup(Language::German, "ui.example.absent.short", "Fallback"),
            "Fallback"
        );
    }

    #[test]
    fn locale_mapping_uses_the_primary_language() {
        for (locale, expected) in [
            ("de-AT", Language::German),
            ("de_DE.UTF-8", Language::German),
            ("zh-TW", Language::SimplifiedChinese),
            ("fr", Language::English),
            ("", Language::English),
        ] {
            assert_eq!(Language::from_locale(locale), expected);
        }
    }

    #[test]
    fn lazy_font_covers_chinese() {
        let ctx = egui::Context::default();
        assert!(!has_cjk_font(&ctx));
        install_cjk_font(
            &ctx,
            include_bytes!("../assets/fonts/InstrumentsKaiSC-Subset.ttf").to_vec(),
        );
        assert!(has_cjk_font(&ctx));
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for id in [
                egui::FontId::proportional(14.),
                egui::FontId::monospace(14.),
            ] {
                assert!(ui.fonts_mut(|f| f.has_glyphs(&id, "中文")));
            }
        });
        output.textures_delta.clear();
    }
    #[cfg(feature = "embedded-cjk-font")]
    #[test]
    fn the_subset_covers_chinese_text_and_native_name() {
        use skrifa::{FontRef, MetadataProvider};
        let font = FontRef::new(CJK_FONT).unwrap();
        let cmap = font.charmap();
        for (key, text) in catalogue(Language::SimplifiedChinese).unwrap() {
            for c in text.chars().filter(|c| u32::from(*c) > 0xFF) {
                assert!(cmap.map(c).is_some(), "{key}: missing {c:?}");
            }
        }
        let name = Language::SimplifiedChinese.native_name();
        assert!(name.chars().all(|c| cmap.map(c).is_some()));

        let ctx = egui::Context::default();
        install_fonts(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for font_id in [
                egui::FontId::proportional(14.0),
                egui::FontId::monospace(14.0),
            ] {
                assert!(ui.fonts_mut(|fonts| fonts.has_glyphs(&font_id, name)));
                ui.label(egui::RichText::new(name).font(font_id));
            }
        });
        let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
        output.textures_delta.clear();
        assert!(!primitives.is_empty());
    }
}
