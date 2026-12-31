//! The languages. English stands in the code and in the data. Each of the
//! others is a file in `data/lang` that is part of the program: names by the
//! ids of the game, and texts by the English ones. The choice belongs to the
//! thread of the window, which is the only one that shows texts.

use std::{cell::Cell, collections::HashMap, fmt::Display, sync::OnceLock};

use serde_json::Value;

pub struct Language {
    pub code: &'static str,
    /// What its speakers call it.
    pub name: &'static str,
    file: &'static str,
}

macro_rules! language {
    ($code:literal, $name:literal) => {
        Language {
            code: $code,
            name: $name,
            file: include_str!(concat!("../data/lang/", $code, ".json")),
        }
    };
}

/// English is the first one and needs no file.
pub const LANGUAGES: [Language; 7] = [
    Language {
        code: "en",
        name: "English",
        file: "{}",
    },
    language!("de", "Deutsch"),
    language!("es", "Español"),
    language!("fr", "Français"),
    language!("it", "Italiano"),
    language!("pl", "Polski"),
    language!("pt", "Português (Brasil)"),
];

/// Read once, when they are needed first.
static TABLES: [OnceLock<Table>; LANGUAGES.len()] = [const { OnceLock::new() }; LANGUAGES.len()];

thread_local! {
    static CHOSEN: Cell<usize> = const { Cell::new(0) };
}

struct Table {
    names: HashMap<String, String>,
    texts: HashMap<String, String>,
}

impl Table {
    fn parse(file: &str) -> Self {
        let data: Value = serde_json::from_str(file).unwrap_or_default();
        let map = |key: &str| {
            let all = data[key].as_object().into_iter().flatten();
            all.filter_map(|(key, text)| Some((key.clone(), text.as_str()?.to_owned())))
                .collect()
        };
        Self {
            names: map("names"),
            texts: map("texts"),
        }
    }
}

fn table(at: usize) -> &'static Table {
    TABLES[at].get_or_init(|| Table::parse(LANGUAGES[at].file))
}

/// The place of a language in the list, English when it is not known.
pub fn place(code: &str) -> usize {
    let same = |language: &Language| language.code == code;
    LANGUAGES.iter().position(same).unwrap_or(0)
}

/// Texts and names are in this language from now on.
pub fn choose(code: &str) {
    CHOSEN.set(place(code));
}

/// A text of the program in the chosen language.
pub fn tr(english: &'static str) -> &'static str {
    let texts = &table(CHOSEN.get()).texts;
    texts.get(english).map_or(english, |text| text)
}

/// The same for a text from the data.
pub fn local(english: &str) -> String {
    let texts = &table(CHOSEN.get()).texts;
    texts.get(english).map_or(english, |text| text).to_owned()
}

/// A text with values in the place of their names in braces.
pub fn fill(english: &'static str, values: &[(&str, &dyn Display)]) -> String {
    let mut text = tr(english).to_owned();
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), &value.to_string());
    }
    text
}

/// What the game calls something in the chosen language.
pub fn name(id: &str, english: &str) -> String {
    let names = &table(CHOSEN.get()).names;
    names.get(id).map_or(english, |name| name).to_owned()
}

/// What the game calls something in any language: the one of the game may be
/// another one than here.
pub fn all_names<'a>(id: &str, english: &'a str) -> impl Iterator<Item = &'a str> {
    let others = (1..LANGUAGES.len()).map(table);
    let others: Vec<&str> = others
        .filter_map(|table| Some(&**table.names.get(id)?))
        .collect();
    std::iter::once(english).chain(others)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_follow_the_language() {
        assert_eq!(
            (tr("Combat"), tr("no such text")),
            ("Combat", "no such text")
        );
        choose("pl");
        assert_eq!(
            (tr("Combat"), tr("no such text")),
            ("Walka", "no such text")
        );
        assert_eq!(local("Combat"), "Walka");
        assert_eq!(fill("{amount} gold", &[("amount", &7)]), "7 zł");
        assert_eq!(name("DA_RedBuff", "Red Buff"), "Czerwone Wzmocnienie");
        choose("xx");
        assert_eq!(fill("{amount} gold", &[("amount", &7)]), "7 gold");
        assert_eq!(name("DA_RedBuff", "Red Buff"), "Red Buff");
    }

    #[test]
    fn every_language_is_complete() {
        let size = |at| (table(at).names.len(), table(at).texts.len());
        for (at, language) in LANGUAGES.iter().enumerate().skip(1) {
            let (names, texts) = size(at);
            assert!(
                names > 300 && texts > 200,
                "{}: {names} {texts}",
                language.name
            );
        }
        let all: Vec<&str> = all_names("DA_RedBuff", "Red Buff").collect();
        assert_eq!(all.len(), LANGUAGES.len());
        assert!(all.contains(&"Czerwone Wzmocnienie"));
    }
}
