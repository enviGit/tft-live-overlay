//! Champions, traits and items of the set, and finding a champion in text from
//! the screen.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::lang::{all_names, local, name};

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
    /// So many traits at once. Those of a single champion do not count.
    Traits(usize),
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
            "traits" => Self::Traits(need.as_u64()? as usize),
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

/// What works on an enemy only once, however many sources there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Effect {
    /// Less healing.
    Wound,
    /// Less armor.
    Sunder,
    /// Less magic resist.
    Shred,
}

impl Effect {
    pub const ALL: [Self; 3] = [Self::Wound, Self::Sunder, Self::Shred];

    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "wound" => Self::Wound,
            "sunder" => Self::Sunder,
            "shred" => Self::Shred,
            _ => return None,
        })
    }
}

/// Items that a champion can wear or use up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Component,
    Finished,
    Artifact,
    Radiant,
    Emblem,
    /// With the highest price of a champion that it copies.
    Duplicator(u8),
    /// It takes all items off a champion. The golden one can do that again and
    /// again.
    Remover,
}

struct Trait {
    name: String,
    icon: String,
    /// How the game colours each step: 1 bronze, 3 silver, 5 gold, 6 prismatic.
    looks: Vec<u8>,
    /// Champions needed for each step. Empty when something else counts.
    steps: Vec<usize>,
    /// The steps are not the same in every match.
    varies: bool,
    /// The stars of the champions count, not the champions.
    stars: bool,
    /// It pays out over several rounds, and only while it is switched on.
    gathers: bool,
}

pub struct Names {
    pub champions: Vec<Champion>,
    traits: BTreeMap<String, Trait>,
    items: BTreeMap<String, String>,
    /// The two components of each item that can be built.
    pub recipes: BTreeMap<String, [String; 2]>,
    /// Of items and champions by id.
    effects: BTreeMap<String, Effect>,
    /// How much champions and finished items are about tanking, attack and
    /// magic, 0 to 2 each.
    roles: BTreeMap<String, [u8; 3]>,
    /// The trait that each emblem gives.
    emblems: BTreeMap<String, String>,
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
                let (id, english) = (entry["id"].as_str()?, entry["name"].as_str()?);
                Some(Champion {
                    id: id.to_owned(),
                    name: name(id, english),
                    cost: entry["cost"].as_u64()? as u8,
                    traits: texts(&entry["traits"]),
                    unlock: entry.get("unlock").map(|unlock| Unlock {
                        text: local(unlock["text"].as_str().unwrap_or_default()),
                        level: unlock["level"].as_u64().map(|level| level as u8),
                        needs: Needs::parse(&unlock["needs"]),
                    }),
                    planner: entry["planner"].as_u64().map(|number| number as u16),
                    good: texts(&entry["good"]),
                    spellings: spellings(id, english, normalize),
                })
            })
            .collect();
        let items = data["items"].as_object().into_iter().flatten();
        let recipes = data["recipes"].as_object().into_iter().flatten();
        let recipe = |(id, parts): (&String, &Value)| {
            let parts: [String; 2] = texts(parts).try_into().ok()?;
            Some((id.clone(), parts))
        };
        let roles = data["roles"].as_object().into_iter().flatten();
        let role = |(id, parts): (&String, &Value)| {
            let part = |at: usize| Some(parts[at].as_u64()? as u8);
            Some((id.clone(), [part(0)?, part(1)?, part(2)?]))
        };
        let traits = data["traits"].as_object().into_iter().flatten();
        let traits = traits.map(|(id, data)| {
            let steps = data["steps"].as_array().into_iter().flatten();
            let looks = data["looks"].as_array().into_iter().flatten();
            let one = Trait {
                name: name(id, id),
                icon: data["icon"].as_str().unwrap_or_default().to_owned(),
                looks: looks
                    .filter_map(|look| Some(look.as_u64()? as u8))
                    .collect(),
                steps: steps
                    .filter_map(|step| Some(step.as_u64()? as usize))
                    .collect(),
                varies: data["varies"] == true,
                stars: data["stars"] == true,
                gathers: data["gathers"] == true,
            };
            (id.clone(), one)
        });
        let effects = data["effects"].as_object().into_iter().flatten();
        let emblems = data["emblems"].as_object().into_iter().flatten();
        Self {
            champions,
            effects: effects
                .filter_map(|(id, kind)| Some((id.clone(), Effect::parse(kind.as_str()?)?)))
                .collect(),
            emblems: emblems
                .filter_map(|(id, name)| Some((id.clone(), name.as_str()?.to_owned())))
                .collect(),
            traits: traits.collect(),
            items: items
                .filter_map(|(id, english)| Some((id.clone(), name(id, english.as_str()?))))
                .collect(),
            recipes: recipes.filter_map(recipe).collect(),
            roles: roles.filter_map(role).collect(),
            xp: list("xp")
                .iter()
                .filter_map(|need| Some(need.as_u64()? as u32))
                .collect(),
        }
    }

    /// The game's own id, such as "DA_19_Ahri".
    pub fn trait_ids(&self) -> impl Iterator<Item = &String> {
        self.traits.keys()
    }

    /// What a champion costs in the shop.
    pub fn price(&self, champion: usize) -> u32 {
        self.champions[champion].cost.into()
    }

    /// However the letters are written: sites do not agree on KaiSa.
    pub fn by_id(&self, id: &str) -> Option<usize> {
        let mut all = self.champions.iter();
        all.position(|champion| champion.id.eq_ignore_ascii_case(id))
    }

    pub fn trait_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.traits.get(id).map_or(id, |found| &found.name)
    }

    /// How well the stats of an item go with a champion. 0 when they are wasted,
    /// None when the item has none.
    pub fn role_fit(&self, champion: usize, item: &str) -> Option<u8> {
        let own = self.roles.get(&self.champions[champion].id)?;
        let given = self.roles.get(item)?;
        let meets = |at: usize| given[at] == 2 && own[at] > 0;
        Some(if !(0..3).any(meets) {
            0
        } else if own[0] == 2 && (given[1] == 2 || given[2] == 2) {
            // A tank has no use for half of it.
            1
        } else {
            own.iter().zip(given).map(|(own, given)| own * given).sum()
        })
    }

    /// How much a champion is a tank, 0 to 2.
    pub fn toughness(&self, champion: usize) -> u8 {
        let role = self.roles.get(&self.champions[champion].id);
        role.map_or(0, |role| role[0])
    }

    /// How much a champion strikes with attack and with magic, 0 to 2 each.
    pub fn damage(&self, champion: usize) -> [u8; 2] {
        let role = self.roles.get(&self.champions[champion].id);
        role.map_or([0; 2], |role| [role[1], role[2]])
    }

    /// How many steps of a trait this many champions switch on.
    pub fn steps(&self, id: &str, champions: usize) -> usize {
        let steps = self.traits.get(id).into_iter().flat_map(|t| &t.steps);
        steps.filter(|step| **step <= champions).count()
    }

    /// The highest step of a trait that is on.
    pub fn reached(&self, id: &str, count: usize) -> Option<usize> {
        let steps = &self.traits.get(id)?.steps;
        steps.iter().copied().filter(|step| *step <= count).max()
    }

    /// How the game colours a trait with this many champions.
    pub fn look(&self, id: &str, count: usize) -> Option<u8> {
        let found = self.traits.get(id)?;
        let step = self.reached(id, count)?;
        let at = found.steps.iter().position(|one| *one == step)?;
        found.looks.get(at).copied()
    }

    pub fn trait_icon(&self, id: &str) -> &str {
        self.traits.get(id).map_or("", |found| &found.icon)
    }

    pub fn trait_icons(&self) -> impl Iterator<Item = &str> {
        self.traits.values().map(|found| &*found.icon)
    }

    pub fn first_step(&self, id: &str) -> Option<usize> {
        self.traits.get(id)?.steps.first().copied()
    }

    /// Whether the stars of the champions switch a trait on.
    pub fn counts_stars(&self, id: &str) -> bool {
        self.traits.get(id).is_some_and(|found| found.stars)
    }

    /// Whether a trait collects something from round to round, such as the
    /// Bling of True Damage. Whoever breaks it up loses more than one fight.
    pub fn gathers(&self, id: &str) -> bool {
        self.traits.get(id).is_some_and(|found| found.gathers)
    }

    /// Whether one champion is all that a trait ever takes.
    pub fn is_unique(&self, id: &str) -> bool {
        let found = self.traits.get(id);
        found.is_none_or(|one| !one.varies && one.steps.iter().all(|step| *step == 1))
    }

    /// The step of a trait that one more champion switches on.
    pub fn next_step(&self, id: &str, champions: usize) -> Option<usize> {
        let found = self.traits.get(id);
        let found = found.filter(|found| !found.varies && !found.stars)?;
        let next = champions + 1;
        found.steps.contains(&next).then_some(next)
    }

    /// The trait that an emblem gives.
    pub fn trait_of(&self, emblem: &str) -> Option<&str> {
        self.emblems.get(emblem).map(String::as_str)
    }

    pub fn emblems(&self) -> impl Iterator<Item = &String> {
        self.emblems.keys()
    }

    /// The plain version of a radiant item.
    pub fn plain<'a>(&self, id: &'a str) -> &'a str {
        let short = id.strip_suffix("Radiant").unwrap_or(id);
        let short = short.strip_suffix('_').unwrap_or(short);
        if self.recipes.contains_key(short) {
            short
        } else {
            id
        }
    }

    /// What an item or a champion does to the enemy.
    pub fn effect(&self, id: &str) -> Option<Effect> {
        self.effects.get(self.plain(id)).copied()
    }

    #[cfg(test)]
    pub fn effect_by_champion(&self, effect: Effect) -> usize {
        let mut all = self.champions.iter();
        all.position(|one| self.effect(&one.id) == Some(effect))
            .unwrap()
    }

    /// None for everything that is no use for a champion, such as chests.
    pub fn kind(&self, id: &str) -> Option<Kind> {
        if id.starts_with("DA_Component_") {
            Some(Kind::Component)
        } else if id.contains("Chest") || id.contains("Quest") {
            None
        } else if id.contains("Artifact") {
            Some(Kind::Artifact)
        } else if self.emblems.contains_key(id) {
            Some(Kind::Emblem)
        } else if id.contains("ChampionDuplicator") {
            // Tiny ones copy 1-costs, lesser ones up to 3-costs.
            Some(Kind::Duplicator(match id {
                _ if id.ends_with("_I") => 1,
                _ if id.contains("Lesser") => 3,
                _ => 7,
            }))
        } else if id.contains("ItemRemover") {
            Some(Kind::Remover)
        } else if self.recipes.contains_key(id) {
            Some(Kind::Finished)
        } else {
            (self.plain(id) != id).then_some(Kind::Radiant)
        }
    }

    /// Whether a picture is enough to know an item. Ordinary ones have been the
    /// same for years, while artifacts and emblems change with the sets.
    pub fn is_well_known(&self, id: &str) -> bool {
        matches!(
            self.kind(id),
            Some(Kind::Component | Kind::Finished | Kind::Radiant)
        )
    }

    /// What two components become.
    pub fn made_of(&self, one: &str, other: &str) -> Option<&str> {
        let mut all = self.recipes.iter();
        let found = all.find(|(_, [a, b])| (a == one && b == other) || (a == other && b == one));
        found.map(|(item, _)| &**item)
    }

    /// Everything that is worth recognising on the bench or at an anvil.
    pub fn wearable(&self) -> impl Iterator<Item = &String> {
        self.items.keys().filter(|id| self.kind(id).is_some())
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

/// A list of ids.
pub fn texts(data: &Value) -> Vec<String> {
    let list = data.as_array().into_iter().flatten();
    list.filter_map(|text| Some(text.as_str()?.to_owned()))
        .collect()
}

/// A list of sentences, in the language of the program.
pub fn local_texts(data: &Value) -> Vec<String> {
    let list = data.as_array().into_iter().flatten();
    list.filter_map(|text| Some(local(text.as_str()?)))
        .collect()
}

/// The names of something in all languages, made simple to compare.
pub fn spellings(id: &str, english: &str, simple: fn(&str) -> String) -> Vec<String> {
    let mut all: Vec<String> = all_names(id, english).map(simple).collect();
    all.sort();
    all.dedup();
    all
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
        crate::lang::choose("pl");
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
        assert_eq!(names.reached(&id, steps[1]), Some(steps[1]));
        assert_eq!(
            (names.reached(&id, 0), names.first_step(&id)),
            (None, Some(steps[0]))
        );
        let unique = ["Emo", "Superstar", "Heartsteel", "R&B", "K/DA", "Beach Pop"];
        assert_eq!(
            unique.map(|id| names.is_unique(id)),
            [true, true, false, false, false, false]
        );
        assert!(names.counts_stars("K/DA") && !names.counts_stars("Beach Pop"));
        assert!(names.gathers("True Damage") && names.gathers("Hyperpop"));
        assert!(!names.gathers("Bodyguard") && !names.gathers("Ionic Spark"));
        // One more champion can bring up to three stars.
        assert_eq!(
            (names.next_step("K/DA", 2), names.next_step("Beach Pop", 2)),
            (None, Some(3))
        );
    }

    #[test]
    fn items_have_kinds_and_effects() {
        let names = Names::embedded();
        let count = |kind: Kind| {
            names
                .wearable()
                .filter(|id| names.kind(id) == Some(kind))
                .count()
        };
        assert_eq!((count(Kind::Component), count(Kind::Emblem)), (10, 20));
        assert!(count(Kind::Artifact) > 25 && count(Kind::Radiant) > 30);
        assert_eq!(
            names.kind("DA_Consumable_LesserChampionDuplicator"),
            Some(Kind::Duplicator(3))
        );
        assert_eq!(
            (
                names.kind("DA_RadiantLuckyItemChest"),
                names.kind("DA_Reforger")
            ),
            (None, None)
        );
        assert_eq!(names.plain("DA_SunfireCape_Radiant"), "DA_SunfireCape");
        assert_eq!(names.effect("DA_SunfireCape_Radiant"), Some(Effect::Wound));
        assert_eq!(names.effect("DA_LastWhisper"), Some(Effect::Sunder));
        assert_eq!(
            (names.effect("DA_Malzahar19"), names.effect("DA_Deathblade")),
            (Some(Effect::Shred), None)
        );
        let known = |id: &String| names.by_id(id).is_some() || names.items.contains_key(id);
        assert!(names.effects.len() >= 10 && names.effects.keys().all(known));
        assert!(
            names
                .emblems
                .values()
                .all(|id| names.traits.contains_key(id))
        );
        let emblem = names.trait_of("DA_IllBeats19_Emblem").unwrap();
        assert_eq!(
            (names.next_step(emblem, 1), names.next_step(emblem, 9)),
            (Some(2), None)
        );
        // The steps of this one differ from match to match.
        assert_eq!(names.next_step("Collab", 2), None);
    }

    #[test]
    fn ids_become_names() {
        let names = Names::embedded();
        assert_eq!(names.item("DA_RedBuff"), "Red Buff");
        assert_eq!(names.item("DA_RenataGlasc99"), "Renata Glasc");
        assert_eq!(names.item("DA_Artifact_NewThing"), "New Thing");
        assert_eq!(names.item(""), "");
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
