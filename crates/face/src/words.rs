//! The words of the interface in the languages of the portal that the font has, and the
//! translations of texts that plugins bring.

use std::collections::BTreeMap;

const FILES: [(Language, &str); 8] = [
    (Language::De, include_str!("../i18n/de.json")),
    (Language::Es, include_str!("../i18n/es.json")),
    (Language::Fr, include_str!("../i18n/fr.json")),
    (Language::It, include_str!("../i18n/it.json")),
    (Language::Nl, include_str!("../i18n/nl.json")),
    (Language::Pl, include_str!("../i18n/pl.json")),
    (Language::Pt, include_str!("../i18n/pt.json")),
    (Language::Ru, include_str!("../i18n/ru.json")),
];

/// The languages that the screen speaks. Others are shown in English.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    De,
    #[default]
    En,
    Es,
    Fr,
    It,
    Nl,
    Pl,
    Pt,
    Ru,
}

impl Language {
    pub const ALL: [Self; 9] = [
        Self::De,
        Self::En,
        Self::Es,
        Self::Fr,
        Self::It,
        Self::Nl,
        Self::Pl,
        Self::Pt,
        Self::Ru,
    ];

    /// The language of a tag such as `pl`, `pt-BR` or `de_AT`. English for the rest.
    pub fn from_tag(tag: &str) -> Self {
        let main = tag
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|language| language.tag() == main)
            .unwrap_or_default()
    }

    pub fn tag(self) -> &'static str {
        match self {
            Self::De => "de",
            Self::En => "en",
            Self::Es => "es",
            Self::Fr => "fr",
            Self::It => "it",
            Self::Nl => "nl",
            Self::Pl => "pl",
            Self::Pt => "pt",
            Self::Ru => "ru",
        }
    }

    /// Whether numbers have a comma before the decimals.
    pub fn comma(self) -> bool {
        self != Self::En
    }
}

/// The most translations of texts of plugins that are kept.
pub const MAX_TRANSLATIONS: usize = 512;

/// The words of one language, and what plugins have told in it.
#[derive(Debug, Default)]
pub struct Words {
    language: Language,
    own: BTreeMap<Box<str>, Box<str>>,
    plugins: BTreeMap<Box<str>, Box<str>>,
}

impl Words {
    pub fn new(language: Language) -> Self {
        let mut words = Self::default();
        words.speak(language);
        words
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn speak(&mut self, language: Language) {
        if language != self.language {
            self.plugins.clear();
        }
        self.language = language;
        self.own = FILES
            .iter()
            .find(|(one, _)| *one == language)
            .and_then(|(_, text)| serde_json::from_str::<BTreeMap<Box<str>, Box<str>>>(text).ok())
            .unwrap_or_default();
    }

    /// Takes the translations that the runtime brings for texts of plugins, besides the ones that it
    /// brought before.
    pub fn learn(&mut self, translations: impl IntoIterator<Item = (String, String)>) {
        let new: Vec<(Box<str>, Box<str>)> = translations
            .into_iter()
            .filter(|(english, _)| english.len() <= crate::model::MAX_TEXT)
            .take(MAX_TRANSLATIONS)
            .map(|(english, other)| (english.into(), crate::model::short(&other)))
            .collect();
        if self.plugins.len() + new.len() > MAX_TRANSLATIONS {
            self.plugins.clear();
        }
        self.plugins.extend(new);
    }

    /// Whether a text of a plugin has a translation.
    pub fn knows(&self, text: &str) -> bool {
        self.plugins.contains_key(text)
    }

    /// A word of the interface. The English text is the key.
    pub fn t<'a>(&'a self, english: &'a str) -> &'a str {
        self.own.get(english).map_or(english, |word| word)
    }

    /// A text that a plugin sent, in the language when the runtime brought a translation.
    pub fn heard<'a>(&'a self, text: &'a str) -> &'a str {
        self.plugins.get(text).map_or(text, |word| word)
    }

    pub(crate) fn heap(&self) -> usize {
        let sum = |map: &BTreeMap<Box<str>, Box<str>>| {
            map.iter()
                .map(|(k, v)| 8 + k.len().div_ceil(8) * 8 + 8 + v.len().div_ceil(8) * 8 + 48)
                .sum::<usize>()
        };
        sum(&self.own) + sum(&self.plugins)
    }
}

/// The text of a name from a program, as a label: `cleaningTime` and `cleaning-time` read well.
pub fn label_of(name: &str) -> String {
    let mut words = String::new();
    let mut before: Option<char> = None;
    for ch in name.chars() {
        if matches!(ch, '-' | '_' | '.' | ':') {
            words.push(' ');
        } else {
            if ch.is_uppercase() && before.is_some_and(|b| b.is_lowercase() || b.is_ascii_digit()) {
                words.push(' ');
            }
            words.extend(ch.to_lowercase());
        }
        before = Some(ch);
    }
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Lower case without marks, so that "Łazienka" is found by "laz".
pub fn plain(text: &str) -> String {
    const FOLD: &str = "aaaaaaaceeeeiiiidnooooo×ouuuuytsaaaaaaaceeeeiiiidnooooo÷ouuuuytyaaaaaaccccccccddddeeeeeeeeeegggggggghhhhiiiiiiiiiiĳĳjjkkkllllllŀŀllnnnnnnŉnnoooooooorrrrrrssssssssttttttuuuuuuuuuuuuwwyyyzzzzzzſ";
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            '\u{c0}'..='ſ' => FOLD.chars().nth(ch as usize - 0xC0).unwrap_or(ch),
            'ё' => 'е',
            'й' => 'и',
            _ => ch,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_language_forgets_the_translations_of_plugins_and_the_same_one_keeps_them() {
        let mut words = Words::new(Language::Pl);
        words.learn([("Kitchen".to_owned(), "Kuchnia".to_owned())]);
        words.speak(Language::Pl);
        assert!(words.knows("Kitchen"));
        words.speak(Language::De);
        assert!(!words.knows("Kitchen"));
    }

    fn keys(text: &str) -> Vec<String> {
        let map: BTreeMap<String, String> = serde_json::from_str(text).expect("json");
        assert!(map.values().all(|word| !word.is_empty()));
        map.into_keys().collect()
    }

    #[test]
    fn no_language_misses_a_word_or_has_one_too_many() {
        let first = keys(FILES[0].1);
        assert!(first.len() > 50);
        for (language, text) in FILES {
            assert_eq!(keys(text), first, "{language:?}");
        }
    }

    #[test]
    fn every_word_the_screen_asks_for_is_in_the_files() {
        let sources = [
            include_str!("look.rs"),
            include_str!("draw.rs"),
            include_str!("face.rs"),
            include_str!("facet.rs"),
        ];
        let first = keys(FILES[0].1);
        let mut found = 0;
        for source in sources {
            for part in source.split(".t(\"").skip(1) {
                let word = part.split('"').next().unwrap_or("");
                assert!(first.iter().any(|key| key == word), "{word}");
                found += 1;
            }
        }
        assert!(found > 20, "{found}");
    }

    #[test]
    fn a_language_speaks_and_the_others_fall_back_to_english() {
        let mut words = Words::new(Language::Pl);
        assert_eq!(words.t("Not responding"), "Nie odpowiada");
        assert_eq!(words.t("Unknown text"), "Unknown text");
        words.speak(Language::En);
        assert_eq!(words.t("Not responding"), "Not responding");
        assert_eq!(Language::from_tag("pt-BR"), Language::Pt);
        assert_eq!(Language::from_tag("DE_at"), Language::De);
        assert_eq!(Language::from_tag("ja"), Language::En);
        assert!(Language::De.comma() && !Language::En.comma());
        assert_eq!(words.language(), Language::En);
        for language in Language::ALL {
            assert_eq!(Language::from_tag(language.tag()), language);
        }
    }

    #[test]
    fn texts_of_plugins_go_through_what_the_runtime_brought() {
        let mut words = Words::new(Language::Pl);
        assert_eq!(words.heard("Brightness"), "Brightness");
        words.learn([("Brightness".to_owned(), "Jasność".to_owned())]);
        assert_eq!(words.heard("Brightness"), "Jasność");
        assert!(words.heap() > 100);
    }

    #[test]
    fn names_of_programs_read_as_labels() {
        assert_eq!(label_of("cleaningTime"), "Cleaning time");
        assert_eq!(label_of("no_effect"), "No effect");
        assert_eq!(label_of("freezing-rain"), "Freezing rain");
        assert_eq!(label_of(""), "");
    }

    #[test]
    fn folding_ignores_case_and_marks() {
        assert_eq!(plain("Łazienka"), "lazienka");
        assert_eq!(plain("Café Zażółć"), "cafe zazolc");
        assert_eq!(plain("Ёлка Йод"), "елка иод");
        assert_eq!(plain("Straße"), "strase");
    }
}
