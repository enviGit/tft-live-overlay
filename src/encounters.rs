//! The opening encounter: what is different in this match, and which one it is
//! by the text that the game shows in round 1-1.

use crate::{
    lang::local,
    names::{embedded, texts},
    ocr::Line,
};

/// Shorter texts are names of players that stand in the same place.
const LEAST_WORDS: usize = 4;

/// What an encounter is good for. Follows from what it gives; nobody publishes
/// numbers for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Favour {
    GoldAugments,
    PrismaticAugments,
    /// Comps that roll for champions of one price, or of any.
    Reroll(Option<u8>),
    Levels,
    Emblems,
    Items,
}

impl Favour {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "gold_augments" => Self::GoldAugments,
            "prismatic_augments" => Self::PrismaticAugments,
            "reroll1" => Self::Reroll(Some(1)),
            "reroll2" => Self::Reroll(Some(2)),
            "reroll3" => Self::Reroll(Some(3)),
            "reroll" => Self::Reroll(None),
            "levels" => Self::Levels,
            "emblems" => Self::Emblems,
            "items" => Self::Items,
            _ => return None,
        })
    }
}

pub struct Encounter {
    pub id: String,
    pub name: String,
    pub about: String,
    pub favour: Option<Favour>,
    /// Its text has a word of each group.
    words: Vec<Vec<String>>,
}

pub struct Encounters(Vec<Encounter>);

impl Encounters {
    pub fn embedded() -> Self {
        let data = embedded();
        let list = data["encounters"].as_array().into_iter().flatten();
        let list = list.filter_map(|entry| {
            let text = |key: &str| Some(local(entry[key].as_str()?));
            let words = entry["read"].as_array()?.iter();
            Some(Encounter {
                id: entry["id"].as_str()?.to_owned(),
                name: text("name")?,
                about: text("about")?,
                favour: entry["favours"].as_str().and_then(Favour::parse),
                words: words.map(texts).collect(),
            })
        });
        Self(list.collect())
    }

    pub fn list(&self) -> &[Encounter] {
        &self.0
    }

    #[cfg(test)]
    pub fn into_list(self) -> Vec<Encounter> {
        self.0
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.0.iter().position(|one| one.id == id)
    }

    /// The encounter that the text on the screen is about. The narrow ones come
    /// first in the data.
    pub fn find(&self, lines: &[Line]) -> Option<usize> {
        let words = lines.iter().flatten().map(|word| plain(&word.text));
        let words: Vec<String> = words.filter(|word| !word.is_empty()).collect();
        if words.len() < LEAST_WORDS {
            return None;
        }
        let text = words.join(" ");
        self.0.iter().position(|one| {
            let mut groups = one.words.iter();
            groups.all(|group| group.iter().any(|word| text.contains(&**word)))
        })
    }
}

/// Small letters without Polish accents, which OCR often loses.
fn plain(text: &str) -> String {
    let letter = |c: char| match c {
        'ą' => 'a',
        'ć' => 'c',
        'ę' => 'e',
        'ł' => 'l',
        'ń' => 'n',
        'ó' => 'o',
        'ś' => 's',
        'ź' | 'ż' => 'z',
        c => c,
    };
    text.chars()
        .flat_map(char::to_lowercase)
        .map(letter)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ocr::Word;

    fn find(text: &str) -> Option<String> {
        let lines: Vec<Line> = text
            .lines()
            .map(|line| {
                let words = line.split_whitespace();
                let word = |text: &str| Word {
                    text: text.into(),
                    ..Word::default()
                };
                words.map(word).collect()
            })
            .collect();
        let all = Encounters::embedded();
        Some(all.list()[all.find(&lines)?].name.clone())
    }

    #[test]
    fn the_data_is_complete() {
        let data = embedded();
        let list = data["encounters"].as_array().unwrap();
        let known = |favour: &str| Favour::parse(favour).is_some();
        let mut favours = list.iter().filter_map(|entry| entry["favours"].as_str());
        assert!(favours.all(known));
        let all = Encounters::embedded();
        assert_eq!(all.list().len(), list.len());
        assert!(all.list().iter().all(|one| !one.words.is_empty()));
        assert!(all.by_id("DA_19_CheaperLevels").is_some());
    }

    /// Word for word as recorded games show them.
    #[test]
    fn texts_from_the_screen_are_told_apart() {
        for (text, name) in [
            (
                "Ahri changes the first augment to be gold this\ngame.",
                "Golden Prelude",
            ),
            (
                "All augments offered this game will be prismatic\ntier. Gain 3 different 1-cost Prismatic Tour\nmembers.",
                "Prismatic Tour",
            ),
            (
                "Gain a 5-cost champion holding a recommended\nitem that cannot be fielded until Stage 4-6.",
                "Star Attraction",
            ),
            (
                "Smeech begins your journey with 3 random\nemblems.",
                "Emblem Ensemble",
            ),
            (
                "Nunu & Willump make the final augment round\nprismatic!",
                "Prismatic Finale",
            ),
            ("Gain +1 Augment rerolls this game.", "Scouting Party"),
            (
                "Teemo grants you free Shop rerolls every stage.",
                "Reroll Subscription",
            ),
            (
                "Rell turns the last augment to gold this game.",
                "Golden Finale",
            ),
            (
                "Mel changes all augments to gold tier this game.",
                "Golden Gala",
            ),
            (
                "Malzahar changes augments this game to be silver,\ngold, then prismatic tier.",
                "Augment Crescendo",
            ),
            (
                "Janna modifies each level to cost 2 XP less.",
                "Cheaper Levels",
            ),
            (
                "On Stage 3-3, all players gain 2 random completed\nitems and 2 Reforgers.",
                "Item Forge",
            ),
            (
                "Kobuko upgrades your starting champion to 2-star.",
                "Upgraded Start",
            ),
            (
                "Start with a random 3-cost champion this game.",
                "3 Cost Start",
            ),
            ("Jinx gives you two component anvils.", "Component Anvils"),
        ] {
            assert_eq!(find(text).as_deref(), Some(name), "{text}");
        }
        assert_eq!(find("Hazy Ice Tea Gottkaiser Paul 1 1"), None);
        assert_eq!(find("gold augment"), None);
    }

    /// The description of each one leads back to it, as some of them stand on
    /// the screen in the same words.
    #[test]
    fn descriptions_lead_to_their_encounter() {
        for one in Encounters::embedded().list() {
            assert_eq!(find(&one.about).as_ref(), Some(&one.name), "{}", one.about);
        }
        crate::lang::choose("pl");
        // The game's own Polish, from encounters of earlier sets.
        for (text, name) in [
            (
                "Annie zmienia wszystkie ulepszenia w tej grze na złote.",
                "Złota Gala",
            ),
            (
                "Aurora zamienia pierwsze ulepszenie w tej grze na pryzmatyczne.",
                "Pryzmatyczne otwarcie",
            ),
            (
                "Aurora zamienia ostatnie ulepszenie w tej grze na pryzmatyczne.",
                "Pryzmatyczny Finał",
            ),
            (
                "Zyskujesz w tej grze 1 wymianę ulepszeń.",
                "Drużyna Zwiadowcza",
            ),
            ("Vi rzuca ci dwa Kowadła Składników.", "Kowadła Składników"),
            (
                "Ryze zapewnia ci 3 losowe emblematy na dobry początek podróży.",
                "Zestaw Emblematów",
            ),
            (
                "Twisted Fate zapewnia ci darmowe odświeżenia na każdym etapie.",
                "Subskrypcja rolli",
            ),
            (
                "Twisted Fate zapewnia ci złoto na każdym etapie.",
                "Złota Subskrypcja",
            ),
            (
                "Arena pełna jest krabów z dodatkowymi łupami.",
                "Krabia Impreza",
            ),
        ] {
            assert_eq!(find(text).as_deref(), Some(name), "{text}");
        }
        crate::lang::choose("en");
    }
}
