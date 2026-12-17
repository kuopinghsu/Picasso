//! Interface language. Text is written in English in the code and looked up
//! in each language's `TABLE` of (English, translation) pairs; `{}` marks a
//! value filled in by `trf`.

mod de;
mod es;
mod fr;
mod it;
mod ja;
mod ko;
mod pt_br;
mod zh_hans;
mod zh_hant;

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    English,
    TraditionalChinese,
    SimplifiedChinese,
    Japanese,
    Korean,
    German,
    Spanish,
    French,
    Italian,
    Portuguese,
}

impl Lang {
    pub const ALL: [Lang; 10] = [
        Lang::English,
        Lang::TraditionalChinese,
        Lang::SimplifiedChinese,
        Lang::Japanese,
        Lang::Korean,
        Lang::German,
        Lang::Spanish,
        Lang::French,
        Lang::Italian,
        Lang::Portuguese,
    ];

    /// Name of the language written in that language, for the picker.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::English => "English",
            Lang::TraditionalChinese => "繁體中文",
            Lang::SimplifiedChinese => "简体中文",
            Lang::Japanese => "日本語",
            Lang::Korean => "한국어",
            Lang::German => "Deutsch",
            Lang::Spanish => "Español",
            Lang::French => "Français",
            Lang::Italian => "Italiano",
            Lang::Portuguese => "Português (Brasil)",
        }
    }

    /// Value stored in the `language` setting.
    pub fn code(self) -> &'static str {
        match self {
            Lang::English => "en",
            Lang::TraditionalChinese => "zh-Hant",
            Lang::SimplifiedChinese => "zh-Hans",
            Lang::Japanese => "ja",
            Lang::Korean => "ko",
            Lang::German => "de",
            Lang::Spanish => "es",
            Lang::French => "fr",
            Lang::Italian => "it",
            Lang::Portuguese => "pt-BR",
        }
    }

    /// Font families that draw Chinese characters the way this language
    /// writes them, best first: Traditional and Simplified Chinese,
    /// Japanese, and Korean each draw many of the same characters
    /// differently, and place 。 and ， differently. Empty for the others.
    pub fn han_families(self) -> &'static [&'static str] {
        match self {
            Lang::TraditionalChinese => &[
                "PingFang TC",
                "Microsoft JhengHei UI",
                "Microsoft JhengHei",
                "Noto Sans CJK TC",
                "Source Han Sans TC",
                "Noto Sans TC",
            ],
            Lang::SimplifiedChinese => &[
                "PingFang SC",
                "Microsoft YaHei UI",
                "Microsoft YaHei",
                "Noto Sans CJK SC",
                "Source Han Sans SC",
                "Noto Sans SC",
            ],
            Lang::Japanese => &[
                "Hiragino Sans",
                "Yu Gothic UI",
                "Meiryo UI",
                "Noto Sans CJK JP",
                "Source Han Sans",
                "Noto Sans JP",
            ],
            Lang::Korean => &[
                "Apple SD Gothic Neo",
                "Malgun Gothic",
                "Noto Sans CJK KR",
                "Source Han Sans KR",
                "Noto Sans KR",
            ],
            _ => &[],
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|lang| lang.code() == code)
    }

    /// Reads a system locale such as `zh-TW`, `zh-Hant-HK`, `zh_CN.UTF-8`,
    /// or `fr-CA`. Chinese without a script or region reads as Simplified,
    /// and every Portuguese locale gets the Brazilian text.
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let tag = locale
            .split(['.', '@'])
            .next()?
            .replace('_', "-")
            .to_ascii_lowercase();
        let mut parts = tag.split('-');
        match parts.next()? {
            "en" => Some(Lang::English),
            "ja" => Some(Lang::Japanese),
            "ko" => Some(Lang::Korean),
            "de" => Some(Lang::German),
            "es" => Some(Lang::Spanish),
            "fr" => Some(Lang::French),
            "it" => Some(Lang::Italian),
            "pt" => Some(Lang::Portuguese),
            "zh" => {
                let traditional = parts.any(|part| matches!(part, "hant" | "tw" | "hk" | "mo"));
                Some(if traditional {
                    Lang::TraditionalChinese
                } else {
                    Lang::SimplifiedChinese
                })
            }
            _ => None,
        }
    }

    /// (English, translation) pairs. English itself has none.
    fn strings(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Lang::English => &[],
            Lang::TraditionalChinese => zh_hant::TABLE,
            Lang::SimplifiedChinese => zh_hans::TABLE,
            Lang::Japanese => ja::TABLE,
            Lang::Korean => ko::TABLE,
            Lang::German => de::TABLE,
            Lang::Spanish => es::TABLE,
            Lang::French => fr::TABLE,
            Lang::Italian => it::TABLE,
            Lang::Portuguese => pt_br::TABLE,
        }
    }

    fn index(self) -> usize {
        Lang::ALL.iter().position(|item| *item == self).unwrap_or(0)
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

#[cfg(test)]
thread_local! {
    /// The language of this thread alone, so a test can draw the window in
    /// one while the others go on in English.
    static THREAD: std::cell::Cell<Option<Lang>> = const { std::cell::Cell::new(None) };
}

pub fn current() -> Lang {
    #[cfg(test)]
    if let Some(lang) = THREAD.with(std::cell::Cell::get) {
        return lang;
    }
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize % Lang::ALL.len()]
}

/// Sets the language of this thread alone, or with `None` follows [`set`]
/// again.
#[cfg(test)]
pub fn set_for_thread(lang: Option<Lang>) {
    THREAD.with(|thread| thread.set(lang));
}

pub fn set(lang: Lang) {
    CURRENT.store(lang.index() as u8, Ordering::Relaxed);
}

/// The first preferred system language Picasso has text for, else English.
pub fn system() -> Lang {
    sys_locale::get_locales()
        .find_map(|locale| Lang::from_locale(&locale))
        .unwrap_or(Lang::English)
}

/// `text` in the current language. Text without a translation stays English.
pub fn tr(text: &'static str) -> &'static str {
    let lang = current();
    if lang == Lang::English {
        return text;
    }
    table(lang).get(text).copied().unwrap_or(text)
}

/// `tr(text)` with each `{}` replaced by the next value in `args`.
pub fn trf(text: &'static str, args: &[&dyn Display]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut parts = tr(text).split("{}").peekable();
    while let Some(part) = parts.next() {
        out.push_str(part);
        if parts.peek().is_some() {
            if let Some(arg) = args.next() {
                out.push_str(&arg.to_string());
            }
        }
    }
    out
}

/// Lookup map for `lang`, built the first time the language is used.
pub(crate) fn table(lang: Lang) -> &'static HashMap<&'static str, &'static str> {
    static MAPS: [OnceLock<HashMap<&'static str, &'static str>>; Lang::ALL.len()] =
        [const { OnceLock::new() }; Lang::ALL.len()];
    MAPS[lang.index()].get_or_init(|| lang.strings().iter().copied().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_system_locales() {
        assert_eq!(Lang::from_locale("zh-TW"), Some(Lang::TraditionalChinese));
        assert_eq!(
            Lang::from_locale("zh-Hant-HK"),
            Some(Lang::TraditionalChinese)
        );
        assert_eq!(
            Lang::from_locale("zh_CN.UTF-8"),
            Some(Lang::SimplifiedChinese)
        );
        assert_eq!(
            Lang::from_locale("zh-Hans-SG"),
            Some(Lang::SimplifiedChinese)
        );
        assert_eq!(Lang::from_locale("ja-JP"), Some(Lang::Japanese));
        assert_eq!(Lang::from_locale("ko-KR"), Some(Lang::Korean));
        assert_eq!(Lang::from_locale("de_AT.UTF-8"), Some(Lang::German));
        assert_eq!(Lang::from_locale("es-419"), Some(Lang::Spanish));
        assert_eq!(Lang::from_locale("fr-CA"), Some(Lang::French));
        assert_eq!(Lang::from_locale("it-CH"), Some(Lang::Italian));
        assert_eq!(Lang::from_locale("pt-PT"), Some(Lang::Portuguese));
        assert_eq!(Lang::from_locale("en-US"), Some(Lang::English));
        assert_eq!(Lang::from_locale("nl-NL"), None);
        assert_eq!(Lang::from_code("zh-Hant"), Some(Lang::TraditionalChinese));
        assert_eq!(Lang::from_code("pt-BR"), Some(Lang::Portuguese));
    }

    #[test]
    fn chinese_characters_follow_the_language_not_the_system() {
        for lang in Lang::ALL {
            let families = lang.han_families();
            let cjk = matches!(
                lang,
                Lang::TraditionalChinese | Lang::SimplifiedChinese | Lang::Japanese | Lang::Korean
            );
            assert_eq!(!families.is_empty(), cjk, "{lang:?}");
        }
        // Each language's Noto font, as Linux has it, is on its own list
        // and on no other.
        for (lang, noto) in [
            (Lang::TraditionalChinese, "Noto Sans CJK TC"),
            (Lang::SimplifiedChinese, "Noto Sans CJK SC"),
            (Lang::Japanese, "Noto Sans CJK JP"),
            (Lang::Korean, "Noto Sans CJK KR"),
        ] {
            for other in Lang::ALL {
                assert_eq!(other.han_families().contains(&noto), other == lang);
            }
        }
    }

    #[test]
    fn every_language_translates_the_same_text() {
        let reference: Vec<&str> = zh_hant::TABLE.iter().map(|(en, _)| *en).collect();
        let unique: std::collections::HashSet<&str> = reference.iter().copied().collect();
        assert_eq!(unique.len(), reference.len(), "duplicate English text");
        for lang in Lang::ALL.into_iter().filter(|lang| *lang != Lang::English) {
            let keys: Vec<&str> = lang.strings().iter().map(|(en, _)| *en).collect();
            for en in &reference {
                assert!(keys.contains(en), "{lang:?} is missing {en:?}");
            }
            for en in &keys {
                assert!(unique.contains(en), "{lang:?} has unknown text {en:?}");
            }
            assert_eq!(keys.len(), reference.len(), "{lang:?} has duplicate rows");
        }
    }

    #[test]
    fn translations_keep_placeholders() {
        for lang in Lang::ALL {
            for (en, text) in lang.strings() {
                assert_eq!(
                    text.matches("{}").count(),
                    en.matches("{}").count(),
                    "{lang:?}: {text:?}"
                );
                assert!(!text.trim().is_empty(), "{lang:?} leaves {en:?} empty");
            }
        }
    }

    #[test]
    fn asian_languages_leave_only_names_in_english() {
        let names = ["HDR", "Reinhard", "Drago", "Kodachrome", "Markdown"];
        for lang in [
            Lang::TraditionalChinese,
            Lang::SimplifiedChinese,
            Lang::Japanese,
            Lang::Korean,
        ] {
            for (en, text) in lang.strings() {
                let words = en
                    .split(|c: char| !c.is_alphabetic())
                    .filter(|word| word.len() > 1);
                if en == text && words.clone().count() > 0 {
                    assert!(
                        words.into_iter().all(|word| names.contains(&word)),
                        "{lang:?} leaves {en:?} in English"
                    );
                }
            }
        }
    }

    /// Words with more than one Traditional Chinese form, and the one Picasso
    /// uses in the window, README_zh-TW.md, and the user guide. The others are
    /// mostly the words of mainland China, and appear when text is copied from
    /// the Simplified Chinese table.
    const ZH_HANT_TERMS: &[(&str, &str)] = &[
        ("相片庫", "圖庫"),
        ("照片庫", "圖庫"),
        ("媒體庫", "圖庫"),
        ("照片", "相片"),
        ("縮略圖", "縮圖"),
        ("略縮圖", "縮圖"),
        ("文件夾", "資料夾"),
        ("元數據", "中繼資料"),
        ("元資料", "中繼資料"),
        ("無損編輯", "非破壞性編輯"),
        ("航跡", "軌跡"),
        ("回收站", "垃圾桶"),
        ("屏幕", "螢幕"),
        ("視頻", "影片"),
        ("默認", "預設"),
        ("菜單", "選單"),
        ("鼠標", "滑鼠"),
        ("軟件", "軟體"),
        ("信息", "訊息"),
        ("網絡", "網路"),
        ("發布", "發佈"),
        ("用戶", "使用者"),
        ("數據", "資料"),
        ("質量", "品質"),
        ("打印", "列印"),
        ("搜索", "搜尋"),
        ("導出", "匯出"),
        ("導入", "匯入"),
        ("支持", "支援"),
        ("設置", "設定"),
        ("窗口", "視窗"),
        ("緩存", "快取"),
        ("字體", "字型"),
        ("分辨率", "解析度"),
    ];
    /// Simplified characters that have a different Traditional form.
    const SIMPLIFIED_ONLY: &str = "图张设选时个这们为动无开关删编辑档夹缩览页键录视频显据库标";

    fn zh_hant_wording(source: &str, text: &str) -> Vec<String> {
        let mut found = Vec::new();
        for (word, standard) in ZH_HANT_TERMS {
            if text.contains(word) {
                found.push(format!("{source}: {word} should be {standard}: {text}"));
            }
        }
        if let Some(c) = text.chars().find(|c| SIMPLIFIED_ONLY.contains(*c)) {
            found.push(format!("{source}: Simplified {c}: {text}"));
        }
        found
    }

    #[test]
    fn traditional_chinese_uses_one_word_for_each_thing() {
        let mut found: Vec<String> = zh_hant::TABLE
            .iter()
            .flat_map(|(_, text)| zh_hant_wording("window", text))
            .collect();
        for name in ["README_zh-TW.md", "docs/USER_GUIDE_zh-TW.adoc"] {
            let doc = std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name),
            )
            .unwrap();
            for (line, text) in doc.lines().enumerate() {
                found.extend(zh_hant_wording(&format!("{name}:{}", line + 1), text));
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }

    /// The headings, list items, table rows, and code blocks of a Markdown
    /// file in order, and every `code` span in it, sorted.
    fn markdown_outline(name: &str) -> (Vec<String>, Vec<String>) {
        let text =
            std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name))
                .unwrap();
        let mut outline = Vec::new();
        let mut spans = Vec::new();
        let mut in_code = false;
        for line in text.lines() {
            if line.starts_with("```") {
                in_code = !in_code;
                outline.push("code block".to_string());
                continue;
            }
            if in_code {
                continue;
            }
            if line.starts_with('#') {
                outline.push(line.split(' ').next().unwrap_or_default().to_string());
            } else if line.starts_with("- ") {
                outline.push("list item".into());
            } else if line.starts_with('|') {
                outline.push(format!(
                    "table row of {} cells",
                    line.matches('|').count() - 1
                ));
            }
            spans.extend(line.split('`').skip(1).step_by(2).map(str::to_string));
        }
        spans.sort();
        (outline, spans)
    }

    /// The same for an AsciiDoc file, with its anchors, description list
    /// terms, images, and notes as well, and its keys among the spans.
    fn asciidoc_outline(name: &str) -> (Vec<String>, Vec<String>) {
        let text =
            std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(name))
                .unwrap();
        let mut outline = Vec::new();
        let mut spans = Vec::new();
        let mut in_code = false;
        for line in text.lines() {
            if line == "----" {
                in_code = !in_code;
                outline.push("code block".to_string());
                continue;
            }
            if in_code {
                continue;
            }
            if line.starts_with('=') {
                outline.push(line.split(' ').next().unwrap_or_default().to_string());
            } else if line.starts_with("[#") {
                outline.push(line.to_string());
            } else if line.starts_with("* ") || line.starts_with(". ") {
                outline.push("list item".into());
            } else if line.ends_with("::") {
                outline.push("term".into());
            } else if line == "|===" {
                outline.push("table".into());
            } else if line.starts_with('|') {
                outline.push(format!("table row of {} cells", line.matches('|').count()));
            } else if line.starts_with("image::") {
                outline.push("image".into());
            } else if line.starts_with("NOTE:") {
                outline.push("note".into());
            }
            spans.extend(line.split('`').skip(1).step_by(2).map(str::to_string));
            spans.extend(
                line.split("kbd:[")
                    .skip(1)
                    .filter_map(|rest| rest.split(']').next())
                    .map(|key| format!("kbd:[{key}]")),
            );
        }
        spans.sort();
        (outline, spans)
    }

    fn assert_same_outline(en: &str, zh: &str, outline: fn(&str) -> (Vec<String>, Vec<String>)) {
        let (en_outline, en_spans) = outline(en);
        let (zh_outline, zh_spans) = outline(zh);
        assert_eq!(
            en_outline, zh_outline,
            "{en} and {zh} have different sections, lists, or tables"
        );
        let only = |a: &[String], b: &[String]| -> Vec<String> {
            let mut rest = b.to_vec();
            a.iter()
                .filter(|span| match rest.iter().position(|other| other == *span) {
                    Some(at) => {
                        rest.remove(at);
                        false
                    }
                    None => true,
                })
                .cloned()
                .collect()
        };
        assert!(
            en_spans == zh_spans,
            "code spans differ\nonly in {en}: {:?}\nonly in {zh}: {:?}",
            only(&en_spans, &zh_spans),
            only(&zh_spans, &en_spans)
        );
    }

    #[test]
    fn the_two_readmes_say_the_same_things() {
        assert_same_outline("README.md", "README_zh-TW.md", markdown_outline);
    }

    #[test]
    fn the_two_user_guides_say_the_same_things() {
        assert_same_outline(
            "docs/USER_GUIDE.adoc",
            "docs/USER_GUIDE_zh-TW.adoc",
            asciidoc_outline,
        );
    }

    /// The string literals in the first argument of a call, given the code
    /// after its opening parenthesis: `"A"`, or both of `if x { "A" } else { "B" }`.
    fn first_argument_literals(code: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut depth = 0;
        let mut chars = code.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => break,
                '/' if chars.peek() == Some(&'/') => {
                    chars.by_ref().find(|c| *c == '\n');
                }
                '"' => {
                    let mut text = String::new();
                    while let Some(c) = chars.next() {
                        match c {
                            '"' => break,
                            '\\' => match chars.next() {
                                Some('n') => text.push('\n'),
                                // A line continuation: the break and the next line's indent go.
                                Some('\n') => {
                                    while chars.next_if(|c| c.is_whitespace()).is_some() {}
                                }
                                Some(other) => text.push(other),
                                None => break,
                            },
                            other => text.push(other),
                        }
                    }
                    found.push(text);
                }
                _ => {}
            }
        }
        found
    }

    /// Text in each `tr(…)` and `trf(…, …)` call of the source files: the
    /// literals written in the call itself, not those it reaches through a
    /// variable, a constant, or a function.
    fn source_texts() -> Vec<(String, String)> {
        fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path.file_name().is_some_and(|name| name != "i18n") {
                        walk(&path, files);
                    }
                } else if path.extension().is_some_and(|ext| ext == "rs")
                    && !path.ends_with("src/i18n.rs")
                {
                    files.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut found = Vec::new();
        for file in files {
            let code = std::fs::read_to_string(&file).unwrap();
            let name = file.file_name().unwrap().to_string_lossy().into_owned();
            for call in ["tr(", "trf("] {
                for (at, _) in code.match_indices(call) {
                    let before = code[..at].chars().next_back();
                    if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == ':')
                        && !code[..at].ends_with("i18n::")
                    {
                        continue;
                    }
                    for text in first_argument_literals(&code[at + call.len()..]) {
                        found.push((name.clone(), text));
                    }
                }
            }
        }
        found
    }

    #[test]
    fn the_source_scan_reads_every_literal_of_the_first_argument() {
        assert_eq!(first_argument_literals(r#""Star")"#), ["Star"]);
        assert_eq!(
            first_argument_literals(r#"if on { "Unstar" } else { "Star" }).clicked()"#),
            ["Unstar", "Star"]
        );
        assert_eq!(
            first_argument_literals(r#"match sort { Sort::Name => "Name", _ => "Date" })"#),
            ["Name", "Date"]
        );
        assert_eq!(
            first_argument_literals("\"{} of {}\", &[&\"a\", &\"b\"])"),
            ["{} of {}"]
        );
        assert_eq!(
            first_argument_literals("\n    // a \"quote\"\n    \"Said \\\"hi\\\"\",\n)"),
            ["Said \"hi\""]
        );
        assert!(first_argument_literals("label).to_string()").is_empty());
    }

    #[test]
    fn every_text_in_the_source_is_translated() {
        let known: std::collections::HashSet<&str> =
            zh_hant::TABLE.iter().map(|(en, _)| *en).collect();
        let texts = source_texts();
        assert!(
            texts.len() > 300,
            "the source scan found only {} texts",
            texts.len()
        );
        let missing: Vec<String> = texts
            .into_iter()
            .filter(|(_, text)| {
                text.replace("{} px", "").chars().any(char::is_alphabetic)
                    && !known.contains(text.as_str())
            })
            .map(|(file, text)| format!("{file}: {text:?}"))
            .collect();
        assert!(
            missing.is_empty(),
            "not in the translation tables:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn fills_placeholders_in_order() {
        assert_eq!(
            trf("Can't watch {}: {}", &[&"D:\\Photos", &"denied"]),
            "Can't watch D:\\Photos: denied"
        );
        assert_eq!(trf("{} photos", &[&3]), "3 photos");
    }
}
