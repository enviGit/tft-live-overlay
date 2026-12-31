//! Champions, traits and items of the set, and finding a champion in text from
//! the screen.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::lang::{is_polish, local, tr};

/// Made by `tools/make_data.py`.
const EMBEDDED: &str = include_str!("../data/game.json");
/// How alike a misread name has to be.
const MIN_SCORE: f64 = 0.75;

pub struct Champion {
    pub id: String,
    pub name: String,
    pub cost: u8,
    /// English names, see `Names::trait_name`.
    pub traits: Vec<String>,
    /// None for champions that are in the shop from the start.
    pub unlock: Option<Unlock>,
    /// Number in the codes of the game's Team Planner.
    pub planner: Option<u16>,
    /// Ids of items that it uses well, the best first.
    pub good: Vec<String>,
    spellings: Vec<String>,
}

/// What has to happen before a champion shows up in the shop.
pub struct Unlock {
    pub text: String,
    /// The player's level that is needed as well.
    pub level: Option<u8>,
    /// The condition, where the board or the gold can tell.
    pub needs: Option<Needs>,
}

pub enum Needs {
    /// Different champions with any of these traits.
    Champions { count: usize, traits: Vec<String> },
    /// Gold at the end of combat.
    Gold(u32),
    /// One champion, given by id or trait, with so many stars and items.
    Holder {
        ids: Vec<String>,
        traits: Vec<String>,
        stars: u8,
        items: usize,
    },
}

impl Needs {
    fn parse(data: &Value) -> Option<Self> {
        let (kind, need) = data.as_object()?.iter().next()?;
        let count = |key: &str| need[key].as_u64().unwrap_or_default();
        Some(match kind.as_str() {
            "champions" => Self::Champions {
                count: count("count") as usize,
                traits: texts(&need["traits"]),
            },
            "gold" => Self::Gold(need.as_u64()? as u32),
            "holder" => Self::Holder {
                ids: texts(&need["ids"]),
                traits: texts(&need["traits"]),
                stars: count("stars") as u8,
                items: count("items") as usize,
            },
            _ => return None,
        })
    }
}

struct Trait {
    name: String,
    /// Champions needed for each step. Empty when something else counts.
    steps: Vec<usize>,
}

pub struct Names {
    pub champions: Vec<Champion>,
    traits: BTreeMap<String, Trait>,
    items: BTreeMap<String, String>,
    /// The two components of each item that can be built.
    pub recipes: BTreeMap<String, [String; 2]>,
    /// XP needed to leave level 1, 2 and so on.
    pub xp: Vec<u32>,
}

impl Names {
    pub fn embedded() -> Self {
        let data = embedded();
        let list = |key: &str| data[key].as_array().cloned().unwrap_or_default();
        let champions = list("champions")
            .iter()
            .filter_map(|entry| {
                let name = entry["name"].as_str()?;
                let polish = entry["pl"].as_str();
                Some(Champion {
                    id: entry["id"].as_str()?.to_owned(),
                    name: polish.filter(|_| is_polish()).unwrap_or(name).to_owned(),
                    cost: entry["cost"].as_u64()? as u8,
                    traits: texts(&entry["traits"]),
                    unlock: entry.get("unlock").map(|unlock| Unlock {
                        text: local(&unlock["text"])
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                        level: unlock["level"].as_u64().map(|level| level as u8),
                        needs: Needs::parse(&unlock["needs"]),
                    }),
                    planner: entry["planner"].as_u64().map(|number| number as u16),
                    good: texts(&entry["good"]),
                    spellings: [Some(name), polish]
                        .into_iter()
                        .flatten()
                        .map(normalize)
                        .collect(),
                })
            })
            .collect();
        let items = data["items"].as_object().into_iter().flatten();
        let recipes = data["recipes"].as_object().into_iter().flatten();
        let recipe = |(id, parts): (&String, &Value)| {
            let parts: [String; 2] = texts(parts).try_into().ok()?;
            Some((id.clone(), parts))
        };
        let traits = data["traits"].as_object().into_iter().flatten();
        let traits = traits.map(|(id, data)| {
            let steps = data["steps"].as_array().into_iter().flatten();
            let one = Trait {
                name: tr(id.as_str(), data["pl"].as_str().unwrap_or(id)).to_owned(),
                steps: steps
                    .filter_map(|step| Some(step.as_u64()? as usize))
                    .collect(),
            };
            (id.clone(), one)
        });
        Self {
            champions,
            traits: traits.collect(),
            items: items
                .filter_map(|(id, name)| Some((id.clone(), local(name).as_str()?.to_owned())))
                .collect(),
            recipes: recipes.filter_map(recipe).collect(),
            xp: list("xp")
                .iter()
                .filter_map(|need| Some(need.as_u64()? as u32))
                .collect(),
        }
    }

    /// The game's own id, such as "DA_19_Ahri".
    pub fn by_id(&self, id: &str) -> Option<usize> {
        self.champions.iter().position(|champion| champion.id == id)
    }

    /// Unknown ids stay readable.
    pub fn champion(&self, id: &str) -> String {
        let known = self.by_id(id).map(|at| self.champions[at].name.clone());
        known.unwrap_or_else(|| tidy(id))
    }

    pub fn trait_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.traits.get(id).map_or(id, |found| &found.name)
    }

    /// How many steps of a trait this many champions switch on.
    pub fn steps(&self, id: &str, champions: usize) -> usize {
        let steps = self.traits.get(id).into_iter().flat_map(|t| &t.steps);
        steps.filter(|step| **step <= champions).count()
    }

    pub fn item(&self, id: &str) -> String {
        self.items.get(id).cloned().unwrap_or_else(|| tidy(id))
    }

    /// The champion whose name is closest to text read from the screen.
    pub fn closest(&self, text: &str) -> Option<usize> {
        let query = normalize(text);
        let length = query.chars().count();
        if length < 2 {
            return None;
        }
        let mut best: Option<(usize, f64)> = None;
        for (at, champion) in self.champions.iter().enumerate() {
            for name in &champion.spellings {
                let score = if *name == query {
                    1.0
                } else if length < 4 || name.chars().count() < 4 {
                    // One wrong letter in a very short name is another name.
                    continue;
                } else {
                    strsim::normalized_levenshtein(name, &query)
                };
                if score >= MIN_SCORE && best.is_none_or(|(_, other)| score > other) {
                    best = Some((at, score));
                }
            }
        }
        best.map(|(at, _)| at)
    }
}

/// The data of the set that comes with the program.
pub fn embedded() -> Value {
    serde_json::from_str(EMBEDDED).unwrap_or_default()
}

/// A list of texts, in the language of the program.
pub fn texts(data: &Value) -> Vec<String> {
    let list = data.as_array().into_iter().flatten();
    list.filter_map(|text| Some(local(text).as_str()?.to_owned()))
        .collect()
}

fn normalize(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// "DA_RenataGlasc19" becomes "Renata Glasc".
fn tidy(id: &str) -> String {
    let last = id
        .split('_')
        .rfind(|part| part.chars().any(char::is_alphabetic))
        .unwrap_or(id);
    let mut out = String::new();
    for c in last.trim_end_matches(|c: char| c.is_ascii_digit()).chars() {
        if c.is_uppercase() && out.ends_with(char::is_lowercase) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_names_are_complete() {
        let names = Names::embedded();
        assert!(names.champions.len() > 60);
        assert!(names.items.len() > 100);
        assert!(names.recipes.len() > 40);
        let parts = names.recipes.values().flatten();
        assert!(parts.clone().all(|part| names.items.contains_key(part)));
        assert!(names.champions.iter().all(|c| c.planner.is_some()));
        assert_eq!(names.xp.len(), 9);
        assert!(names.champions.iter().all(|c| !c.name.is_empty()));
        assert!(names.champions.iter().all(|c| (1..=7).contains(&c.cost)));
        assert_eq!(names.trait_name("Beach Pop"), "Beach Pop");
        assert_eq!(names.item("DA_RedBuff"), "Red Buff");
        crate::lang::use_polish(true);
        let polish = Names::embedded();
        assert_eq!(polish.trait_name("Beach Pop"), "Plażowy Pop");
        assert_eq!(polish.item("DA_RedBuff"), "Czerwone Wzmocnienie");
        let known = |name: &String| names.traits.contains_key(name);
        assert!(names.champions.iter().all(|c| c.traits.iter().all(known)));
    }

    #[test]
    fn unlocks_are_complete() {
        let names = Names::embedded();
        let locked = |name: &str| {
            let champion = names.champions.iter().find(|c| c.name == name);
            champion.and_then(|c| c.unlock.as_ref()).unwrap()
        };
        assert!(matches!(
            &locked("Evelynn").needs,
            Some(Needs::Champions { count: 3, traits }) if traits.len() == 2
        ));
        assert!(matches!(locked("Pyke").needs, Some(Needs::Gold(85))));
        assert_eq!(locked("Pyke").level, Some(7));
        let Some(Needs::Holder { ids, stars, .. }) = &locked("Tibbers").needs else {
            panic!("no holder");
        };
        assert_eq!((ids.len(), *stars), (1, 2));
        // Only the text says what this one wants.
        assert!(locked("Gwen").needs.is_none() && !locked("Gwen").text.is_empty());
    }

    #[test]
    fn traits_count_their_steps() {
        let names = Names::embedded();
        let id = names
            .traits
            .iter()
            .find(|(_, found)| found.steps.len() > 1)
            .map(|(id, _)| id.clone())
            .unwrap();
        let steps = names.traits[&id].steps.clone();
        assert_eq!(names.steps(&id, steps[0] - 1), 0);
        assert_eq!(names.steps(&id, steps[1]), 2);
        assert_eq!(names.steps("no such trait", 9), 0);
    }

    #[test]
    fn ids_become_names() {
        let names = Names::embedded();
        assert_eq!(names.champion("DA_19_Ahri"), "Ahri");
        assert_eq!(names.champion("DA_RenataGlasc99"), "Renata Glasc");
        assert_eq!(names.item("DA_Artifact_NewThing"), "New Thing");
        assert_eq!(names.champion(""), "");
    }

    #[test]
    fn misread_names_are_found_and_noise_is_not() {
        let names = Names::embedded();
        let find = |text: &str| {
            names
                .closest(text)
                .map(|at| names.champions[at].name.clone())
        };
        assert_eq!(find("Ahri").as_deref(), Some("Ahri"));
        assert_eq!(find("Aphe1ios").as_deref(), Some("Aphelios"));
        assert_eq!(find("4"), None);
        assert_eq!(find("Refresh now"), None);
    }
}
