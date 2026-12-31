//! Augments: which three are on offer, their grades from TFTAcademy, and the
//! one that suits the chosen comp best.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{
    guide::Comp,
    lang::is_polish,
    names::{embedded, texts},
    ocr::Line,
};

/// How alike a misread name has to be.
const MIN_SCORE: f64 = 0.80;
/// What an augment gains when the guide of the comp names it.
const FIRST_CHOICE: f32 = 1.0;
const GOOD_CHOICE: f32 = 0.6;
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
}

pub struct Augments {
    list: Vec<Augment>,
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
            let name = entry["name"].as_str()?;
            let polish = entry["pl"].as_str();
            Some(Augment {
                id: entry["id"].as_str()?.to_owned(),
                name: polish.filter(|_| is_polish()).unwrap_or(name).to_owned(),
                aliases: texts(&entry["aliases"]),
                rarity: entry["rarity"].as_str().map(str::to_owned),
                spellings: [Some(name), polish]
                    .into_iter()
                    .flatten()
                    .map(normalize)
                    .collect(),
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

    fn by_id(&self, id: &str) -> Option<usize> {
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

    /// The slot of the strongest augment. One that the comp wants counts more.
    pub fn best(&self, cards: &Cards, comp: Option<&Comp>) -> Option<usize> {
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
            .filter_map(|(slot, at)| Some((self.scores.get(&at)? + fit(at), slot)))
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
    fn grades_come_from_the_lists() {
        let data = json!({ "augments_tierlists": [
            { "set": 19, "stage": "All", "tier": { "S": ["DA_TradeSector", "DA_SoloPlate"], "C": ["DA_Nope"] } },
            { "set": 19, "stage": "2-1", "tier": { "C": ["DA_TradeSector"] } },
            { "set": 18, "stage": "All", "tier": { "D": ["DA_SoloPlate"] } },
        ]});
        let mut augments = Augments::embedded();
        augments.set_scores(&academy(&data, 19));
        let at = |id: &str| augments.by_id(id).unwrap();
        let (trade, solo) = (at("DA_TradeSector"), at("DA_SoloPlate"));
        assert_eq!(augments.grade(trade), Some("S-"));
        assert_eq!(augments.grade(solo), Some("S"));
        let other = (0..).find(|at| ![trade, solo].contains(at)).unwrap();
        assert_eq!(augments.grade(other), None);

        let cards = [Some(trade), Some(other), Some(solo)];
        assert_eq!(augments.best(&cards, None), Some(2));
        // The comp turns it around.
        let comp = Comp {
            augments: vec!["DA_TradeSector".into()],
            ..Comp::default()
        };
        assert_eq!(augments.best(&cards, Some(&comp)), Some(0));
        assert_eq!(augments.best(&[Some(solo), None, None], None), None);
        assert_eq!((grade(5.3), grade(1.0), grade(0.2)), ("S+", "D", "D-"));
    }
}
