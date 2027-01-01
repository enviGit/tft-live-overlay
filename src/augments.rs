//! Augments: which three are on offer, their grades from TFTAcademy, and the
//! one that suits the chosen comp best.

use std::{collections::BTreeMap, sync::Arc};

use serde_json::Value;

use crate::{
    guide::Comp,
    lang,
    names::{Names, embedded, spellings, texts},
    ocr::Line,
    stands::Wish,
};

/// How alike a misread name has to be.
const MIN_SCORE: f64 = 0.80;
/// What an augment gains when the guide of the comp names it.
const FIRST_CHOICE: f32 = 1.0;
const GOOD_CHOICE: f32 = 0.6;
/// What each component that it gives adds when the bench is shuffled every
/// round, because anything on it becomes what the comp needs.
const WITH_SHUFFLES: f32 = 0.2;
/// A smaller lead does not make a best one.
const LEAD: f32 = 0.05;

/// The offer from left to right, as places in `Augments`.
pub type Cards = [Option<usize>; 3];

struct Augment {
    id: String,
    name: String,
    aliases: Vec<String>,
    spellings: Vec<String>,
    /// "Silver", "Gold" or "Prismatic".
    rarity: Option<String>,
    /// Components that it gives. A finished item counts as two.
    gives: u8,
    /// Items on the bench become others in every round.
    shuffles: bool,
    /// Where it wants the champions to stand.
    wish: Option<Wish>,
}

/// A copy shares the list, and has its own grades.
#[derive(Clone)]
pub struct Augments {
    list: Arc<[Augment]>,
    /// 5 is S and 1 is D.
    scores: BTreeMap<usize, f32>,
}

/// An offer and where its names are, as fractions of the picture's height.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub cards: Cards,
    pub top: f32,
    pub bottom: f32,
}

impl Augments {
    pub fn embedded() -> Self {
        let data = embedded();
        let list = data["augments"].as_array().into_iter().flatten();
        let list = list.filter_map(|entry| {
            let (id, english) = (entry["id"].as_str()?, entry["name"].as_str()?);
            Some(Augment {
                id: id.to_owned(),
                name: lang::name(id, english),
                aliases: texts(&entry["aliases"]),
                rarity: entry["rarity"].as_str().map(str::to_owned),
                spellings: spellings(id, english, normalize),
                gives: entry["gives"].as_u64().unwrap_or(0) as u8,
                shuffles: entry["shuffles"] == true,
                wish: Wish::of(&entry["place"]),
            })
        });
        Self {
            list: list.collect(),
            scores: BTreeMap::new(),
        }
    }

    pub fn name(&self, at: usize) -> &str {
        self.list.get(at).map_or("?", |augment| &augment.name)
    }

    pub fn id(&self, at: usize) -> Option<&str> {
        self.list.get(at).map(|augment| &*augment.id)
    }

    pub fn by_id(&self, id: &str) -> Option<usize> {
        let same = |augment: &Augment| augment.id == id || augment.aliases.iter().any(|a| a == id);
        self.list.iter().position(same)
    }

    /// Names in the guides of comps, for reading.
    pub fn name_of(&self, id: &str) -> Option<&str> {
        self.by_id(id).map(|at| self.name(at))
    }

    pub fn rarity(&self, id: &str) -> Option<&str> {
        self.list[self.by_id(id)?].rarity.as_deref()
    }

    /// Whether one of these makes other items of those on the bench.
    pub fn shuffles(&self, taken: &[usize]) -> bool {
        let mut taken = taken.iter().filter_map(|at| self.list.get(*at));
        taken.any(|augment| augment.shuffles)
    }

    /// Where these want the champions to stand.
    pub fn wishes(&self, taken: &[usize]) -> Vec<Wish> {
        let taken = taken.iter().filter_map(|at| self.list.get(*at)?.wish);
        taken.collect()
    }

    /// What an augment gains from those that were taken before. Items and an
    /// augment that shuffles them are good together, whichever comes first.
    fn together(&self, at: usize, taken: &[usize]) -> f32 {
        let gives = |at: &usize| self.list.get(*at).map_or(0, |augment| augment.gives);
        let is_mixer = self.shuffles(&[at]);
        let given: u8 = match (is_mixer, self.shuffles(taken)) {
            (false, true) => gives(&at),
            (true, false) => taken.iter().map(gives).sum(),
            _ => 0,
        };
        WITH_SHUFFLES * f32::from(given.min(4))
    }

    pub fn set_scores(&mut self, scores: &BTreeMap<String, f32>) {
        let known = scores.iter();
        let known = known.filter_map(|(id, score)| Some((self.by_id(id)?, *score)));
        self.scores = known.collect();
    }

    pub fn grade(&self, at: usize) -> Option<&'static str> {
        self.scores.get(&at).map(|score| grade(*score))
    }

    fn closest(&self, text: &str) -> Option<(usize, f64)> {
        let query = normalize(text);
        let length = query.chars().count();
        if length < 2 {
            return None;
        }
        let mut best: Option<(usize, f64)> = None;
        for (at, augment) in self.list.iter().enumerate() {
            for name in &augment.spellings {
                let score = if *name == query {
                    1.0
                } else if length < 4 || length.abs_diff(name.chars().count()) > 4 {
                    // One wrong letter in a very short name is another name.
                    continue;
                } else {
                    let other_rank = rank(name) != rank(&query);
                    strsim::normalized_levenshtein(name, &query)
                        - if other_rank { 0.08 } else { 0.0 }
                };
                if score >= MIN_SCORE && best.is_none_or(|(_, other)| score > other) {
                    best = Some((at, score));
                }
            }
        }
        best
    }

    /// Each third of the picture has one card.
    pub fn find(&self, lines: &[Line]) -> Found {
        let mut found = Found {
            cards: [None; 3],
            top: 1.0,
            bottom: 0.0,
        };
        for column in 0..3 {
            let parts: Vec<(String, f32, f32)> = lines
                .iter()
                .filter_map(|line| {
                    let words = line
                        .iter()
                        .filter(|word| ((word.middle * 3.0) as usize).min(2) == column);
                    let words: Vec<_> = words.collect();
                    let top = words.iter().map(|word| word.top).reduce(f32::min)?;
                    let bottom = words.iter().map(|word| word.bottom).reduce(f32::max)?;
                    let text: Vec<&str> = words.iter().map(|word| &*word.text).collect();
                    Some((text.join(" "), top, bottom))
                })
                .collect();
            // Long names wrap onto a second line.
            let wrapped = parts
                .windows(2)
                .map(|two| (format!("{} {}", two[0].0, two[1].0), two[0].1, two[1].2));
            let mut best: Option<(usize, f64, f32, f32)> = None;
            for (text, top, bottom) in parts.iter().cloned().chain(wrapped) {
                if let Some((at, score)) = self.closest(&text)
                    && best.is_none_or(|(_, other, ..)| score > other)
                {
                    best = Some((at, score, top, bottom));
                }
            }
            if let Some((at, _, top, bottom)) = best {
                found.cards[column] = Some(at);
                found.top = found.top.min(top);
                found.bottom = found.bottom.max(bottom);
            }
        }
        found
    }

    /// Whether an augment is about a trait or a champion that the comp lacks.
    /// Its grade says nothing then.
    pub fn is_for_others(&self, at: usize, comp: &Comp, names: &Names) -> bool {
        let named = |ids: &[String]| ids.iter().any(|id| self.by_id(id) == Some(at));
        let Some(augment) = self.list.get(at) else {
            return false;
        };
        if named(&comp.augments) || named(&comp.good_augments) {
            return false;
        }
        let team = comp.champions();
        if let Some(champion) = augment.id.strip_suffix("_HeroAugment") {
            let champion = names.by_id(champion);
            return champion.is_some_and(|champion| !team.contains(&champion));
        }
        let have = |wanted: &String| {
            let team = team.iter();
            let have = team.filter(|at| names.champions[**at].traits.contains(wanted));
            have.count()
        };
        let about = names.trait_ids();
        let about: Vec<_> = about.filter(|one| is_about(&augment.id, one)).collect();
        !about.is_empty() && about.into_iter().all(|one| have(one) < 2)
    }

    /// The slot of the strongest augment. One that the comp wants counts more,
    /// and so does one that goes well with those that were taken.
    pub fn best(
        &self,
        cards: &Cards,
        comp: Option<&Comp>,
        names: &Names,
        taken: &[usize],
    ) -> Option<usize> {
        let fit = |at: usize| {
            let wanted = |ids: &[String]| ids.iter().any(|id| self.by_id(id) == Some(at));
            match comp {
                Some(comp) if wanted(&comp.augments) => FIRST_CHOICE,
                Some(comp) if wanted(&comp.good_augments) => GOOD_CHOICE,
                _ => 0.0,
            }
        };
        let mut scores: Vec<(f32, usize)> = cards
            .iter()
            .enumerate()
            .filter_map(|(slot, card)| Some((slot, (*card)?)))
            .filter(|(_, at)| !comp.is_some_and(|comp| self.is_for_others(*at, comp, names)))
            .filter_map(|(slot, at)| Some((at, slot, self.scores.get(&at)?)))
            .map(|(at, slot, score)| (score + fit(at) + self.together(at, taken), slot))
            .collect();
        scores.sort_by(|a, b| b.0.total_cmp(&a.0));
        match scores[..] {
            [first, second, ..] if first.0 - second.0 > LEAD => Some(first.1),
            _ => None,
        }
    }
}

/// Scores by id from the answer of TFTAcademy. The overview gives the letter.
/// An augment that is better or worse at some stages gets a plus or a minus.
pub fn academy(data: &Value, set: u64) -> BTreeMap<String, f32> {
    let mut scores = BTreeMap::new();
    let mut stages: BTreeMap<String, Vec<f32>> = BTreeMap::new();
    let lists = data["augments_tierlists"].as_array().into_iter().flatten();
    for list in lists.filter(|list| list["set"].as_u64() == Some(set)) {
        for (letter, ids) in list["tier"].as_object().into_iter().flatten() {
            let Some(place) = "DCBAS".find(letter.as_str()).filter(|_| letter.len() == 1) else {
                continue;
            };
            let score = place as f32 + 1.0;
            for id in texts(ids) {
                if list["stage"] == "All" {
                    scores.insert(id, score);
                } else {
                    stages.entry(id).or_default().push(score);
                }
            }
        }
    }
    for (id, score) in &mut scores {
        if let Some(stages) = stages.get(id) {
            let mean = stages.iter().sum::<f32>() / stages.len() as f32;
            *score += (mean - *score).clamp(-1.0, 1.0) / 3.0;
        }
    }
    scores
}

/// Whether an id has the name of a trait in it as a word of its own, as in
/// "DA_Renegade19_HighRolling". Only ids with the number of a set are about its
/// traits: "DA_BodyguardTraining" is older than the trait and helps everybody.
fn is_about(id: &str, name: &str) -> bool {
    let name: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
    let mut pairs = id.as_bytes().windows(2);
    let has_set = pairs.any(|pair| pair.iter().all(u8::is_ascii_digit));
    let mut found = id.match_indices(&*name);
    has_set
        && !name.is_empty()
        && found.any(|(at, _)| !id[at + name.len()..].starts_with(char::is_lowercase))
}

fn grade(score: f32) -> &'static str {
    const GRADES: [[&str; 3]; 5] = [
        ["D-", "D", "D+"],
        ["C-", "C", "C+"],
        ["B-", "B", "B+"],
        ["A-", "A", "A+"],
        ["S-", "S", "S+"],
    ];
    let letter = score.round().clamp(1.0, 5.0);
    let sign = match score - letter {
        rest if rest < -0.12 => 0,
        rest if rest > 0.12 => 2,
        _ => 1,
    };
    GRADES[letter as usize - 1][sign]
}

/// Lower case without punctuation. OCR mixes up the letters of II and III.
fn normalize(text: &str) -> String {
    let mut clean = String::new();
    for c in text.to_lowercase().chars() {
        match c {
            '\'' | '\u{2019}' | '\u{2018}' | '`' | '\u{b4}' | '.' => {}
            c if c.is_alphanumeric() || matches!(c, '+' | '%' | '|') => clean.push(c),
            _ => clean.push(' '),
        }
    }
    let words = clean.split_whitespace().map(|word| {
        let numeral = word.trim_end_matches('+');
        let bars = numeral.chars().all(|c| matches!(c, 'i' | 'l' | '1' | '|'));
        if (2..=3).contains(&numeral.len()) && bars {
            format!("{}{}", "i".repeat(numeral.len()), &word[numeral.len()..])
        } else {
            word.replace('|', "l")
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Tells "Band of Thieves II" from "Band of Thieves II+", which are too alike
/// for the edit distance alone.
fn rank(normalized: &str) -> (usize, usize) {
    let last = normalized.rsplit(' ').next().unwrap_or("");
    let stem = last.trim_end_matches('+');
    let numeral = if stem.chars().all(|c| c == 'i') {
        stem.len()
    } else {
        0
    };
    (numeral, last.len() - stem.len())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::ocr::Word;

    fn line(top: f32, words: &[(&str, f32)]) -> Line {
        let word = |(text, middle): &(&str, f32)| Word {
            text: (*text).to_owned(),
            middle: *middle,
            top,
            bottom: top + 0.05,
            ..Word::default()
        };
        words.iter().map(word).collect()
    }

    #[test]
    fn every_card_is_found_in_its_own_third() {
        let augments = Augments::embedded();
        let lines = [
            line(
                0.4,
                &[
                    ("Trade", 0.1),
                    ("Sector", 0.15),
                    ("Advanced", 0.5),
                    ("So1o", 0.8),
                    ("Plate", 0.85),
                ],
            ),
            line(
                0.45,
                &[("Gain", 0.1), ("a", 0.15), ("Loan+", 0.5), ("free", 0.8)],
            ),
        ];
        let found = augments.find(&lines);
        let ids = found.cards.map(|card| &*augments.list[card.unwrap()].name);
        let name = |id: &str| augments.name_of(id).unwrap();
        assert_eq!(
            (ids[0], ids[2]),
            (name("DA_TradeSector"), name("DA_SoloPlate"))
        );
        assert!((found.top - 0.4).abs() < 0.001 && (found.bottom - 0.5).abs() < 0.001);
        assert_eq!(augments.find(&[]).cards, [None; 3]);
    }

    #[test]
    fn ranks_are_told_apart() {
        assert_eq!(normalize("Band of Thieves ll+"), "band of thieves ii+");
        assert_eq!(rank("band of thieves ii+"), (2, 1));
        assert_ne!(rank("advanced loan"), rank("advanced loan+"));
        let augments = Augments::embedded();
        let find = |text: &str| augments.closest(text).map(|(at, _)| at);
        assert!(find("Advanced Loan").is_some());
        assert_ne!(find("Advanced Loan"), find("Advanced Loan+"));
    }

    #[test]
    fn augments_of_another_comp_are_told_apart() {
        let (names, augments) = (Names::embedded(), Augments::embedded());
        let guide = crate::guide::Guide::embedded(&names);
        let comp = |name: &str| guide.comps.iter().find(|comp| comp.name == name).unwrap();
        let rolling = augments.by_id("DA_Renegade19_HighRolling").unwrap();
        assert!(augments.is_for_others(rolling, comp("Jazz Kayle"), &names));
        assert!(!augments.is_for_others(rolling, comp("Qiyana Evelynn Reroll"), &names));
        // Hero augments are about one champion: Olaf plays there, Annie does not.
        let hero = |id: &str| augments.by_id(id).unwrap();
        let (annie, olaf) = ("DA_Annie19_HeroAugment", "DA_Olaf19_HeroAugment");
        assert!(augments.is_for_others(hero(annie), comp("Jazz Kayle"), &names));
        assert!(!augments.is_for_others(hero(olaf), comp("Jazz Kayle"), &names));
        // One that the guide names is right, whatever it is about.
        let mut kayle = comp("Jazz Kayle").clone();
        kayle.good_augments = vec!["DA_Renegade19_HighRolling".into()];
        assert!(!augments.is_for_others(rolling, &kayle, &names));
        // Most are for everyone, also one that is called like a trait.
        for id in ["DA_TradeSector", "DA_BodyguardTraining"] {
            let at = augments.by_id(id).unwrap();
            assert!(!augments.is_for_others(at, &kayle, &names), "{id}");
        }
        assert!(!is_about("DA_BodyguardTraining", "Bodyguard"));
        assert!(is_about("DA_19_RockCrown", "Rock") && !is_about("DA_Rocket", "Rock"));
        assert!(is_about("DA_19_KDACirclet", "K/DA"));
    }

    #[test]
    fn grades_come_from_the_lists() {
        let data = json!({ "augments_tierlists": [
            { "set": 19, "stage": "All", "tier": { "S": ["DA_TradeSector", "DA_SoloPlate"], "C": ["DA_Nope"] } },
            { "set": 19, "stage": "2-1", "tier": { "C": ["DA_TradeSector"] } },
            { "set": 18, "stage": "All", "tier": { "D": ["DA_SoloPlate"] } },
        ]});
        let names = Names::embedded();
        let mut augments = Augments::embedded();
        augments.set_scores(&academy(&data, 19));
        let at = |id: &str| augments.by_id(id).unwrap();
        let (trade, solo) = (at("DA_TradeSector"), at("DA_SoloPlate"));
        assert_eq!(augments.grade(trade), Some("S-"));
        assert_eq!(augments.grade(solo), Some("S"));
        let other = (0..).find(|at| ![trade, solo].contains(at)).unwrap();
        assert_eq!(augments.grade(other), None);

        let cards = [Some(trade), Some(other), Some(solo)];
        assert_eq!(augments.best(&cards, None, &names, &[]), Some(2));
        // The comp turns it around.
        let comp = Comp {
            augments: vec!["DA_TradeSector".into()],
            ..Comp::default()
        };
        assert_eq!(augments.best(&cards, Some(&comp), &names, &[]), Some(0));
        assert_eq!(
            augments.best(&[Some(solo), None, None], None, &names, &[]),
            None
        );
        assert_eq!((grade(5.3), grade(1.0), grade(0.2)), ("S+", "D", "D-"));
    }
    #[test]
    fn a_shuffled_bench_is_good_with_items() {
        let names = Names::embedded();
        let mut augments = Augments::embedded();
        let at = |augments: &Augments, id: &str| augments.by_id(id).unwrap();
        let ids = ["DA_BeltSmith2", "DA_TradeSector", "DA_TwinGuardians"];
        let cards = ids.map(|id| Some(at(&augments, id)));
        let pandora = at(&augments, "DA_PandorasItemsI");
        augments.set_scores(&ids.iter().map(|id| ((*id).to_owned(), 3.0)).collect());
        assert_eq!(augments.best(&cards, None, &names, &[]), None);
        assert_eq!(augments.best(&cards, None, &names, &[pandora]), Some(0));
        // The other way round.
        let scores = ["DA_PandorasItemsI", "DA_TradeSector"];
        augments.set_scores(&scores.iter().map(|id| ((*id).to_owned(), 3.0)).collect());
        let cards = [Some(pandora), cards[1], None];
        let belts = at(&augments, "DA_BeltSmith2");
        assert_eq!(augments.best(&cards, None, &names, &[belts]), Some(0));
        assert!(augments.shuffles(&[belts, pandora]) && !augments.shuffles(&[belts]));
        let twins = at(&augments, "DA_TwinGuardians");
        assert_eq!(augments.wishes(&[belts, twins]), [Wish::Front(2)]);
    }
}
