//! Comps to choose from: the ones that come with the program and those from
//! TFTAcademy, kept on disk between the runs.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{
    lang::local,
    names::{Names, embedded, local_texts, texts},
    screen::Round,
};

pub const ROWS: usize = 4;
pub const COLUMNS: usize = 7;
/// XP bought at once, which is also its price.
const XP_STEP: u32 = 4;

/// Row 0 is the front line, row 3 the back line; columns run left to right.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// Place in `Names`.
    pub champion: usize,
    pub row: usize,
    pub col: usize,
    /// Star level the comp is built around, when it matters.
    pub stars: Option<u8>,
    /// Ids.
    pub items: Vec<String>,
}

/// A champion with items, wherever it stands.
#[derive(Clone, Debug, PartialEq)]
pub struct Kit {
    /// Place in `Names`.
    pub champion: usize,
    /// Ids.
    pub items: Vec<String>,
}

impl Kit {
    fn parse(data: &Value, names: &Names) -> Option<Self> {
        Some(Self {
            champion: names.by_id(data["id"].as_str()?)?,
            items: texts(&data["items"]),
        })
    }

    fn save(&self, names: &Names) -> Value {
        json!({ "id": names.champions[self.champion].id, "items": self.items })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comp {
    pub name: String,
    /// A letter, or empty for situational comps.
    pub tier: String,
    pub source: &'static str,
    /// Key of the levelling plan.
    pub tempo: Option<String>,
    pub board: Vec<Spot>,
    /// The champion that everything is built around.
    pub carry: Option<usize>,
    /// The item that the comp cannot do without, mostly an emblem.
    pub core: Option<String>,
    /// Who holds out until the comp is ready.
    pub early: Vec<Kit>,
    /// Other items that work.
    pub other: Vec<Kit>,
    /// Items to take first, by id.
    pub carousel: Vec<String>,
    /// Ids: the ones to hope for, and others that fit.
    pub augments: Vec<String>,
    pub good_augments: Vec<String>,
    pub tips: Vec<String>,
}

pub const OWN: &str = "BunnyMuffins";
pub const ACADEMY: &str = "TFTAcademy";

/// What two variants of a comp do differently.
#[derive(Debug, Default, PartialEq)]
pub struct Difference {
    /// Only on the first board, and only on the second one.
    pub gone: Vec<usize>,
    pub new: Vec<usize>,
    /// On both, with other items.
    pub items: Vec<usize>,
}

impl Comp {
    /// Tells comps apart in the settings.
    pub fn key(&self) -> String {
        format!("{}/{}", self.source, self.name)
    }

    /// Every champion of the final board once.
    pub fn champions(&self) -> Vec<usize> {
        let mut all: Vec<usize> = self.board.iter().map(|spot| spot.champion).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    fn has(&self, champion: usize) -> bool {
        self.board.iter().any(|spot| spot.champion == champion)
    }

    /// The same idea: played the same way with one other champion at most.
    /// Comps around one augment have no tier and stay on their own.
    fn is_variant_of(&self, other: &Self) -> bool {
        let rated = |comp: &Self| !matches!(&*comp.tier, "" | "X");
        let missing = |from: &Self, to: &Self| {
            let all = from.champions().into_iter();
            all.filter(|at| !to.has(*at)).count()
        };
        rated(self)
            && rated(other)
            && self.tempo == other.tempo
            && missing(self, other) <= 1
            && missing(other, self) <= 1
    }

    pub fn difference(&self, other: &Self) -> Difference {
        let items = |comp: &Self, champion: usize| {
            let spots = comp.board.iter().filter(|spot| spot.champion == champion);
            let mut items: Vec<String> = spots.flat_map(|spot| spot.items.clone()).collect();
            items.sort_unstable();
            items
        };
        let mut found = Difference::default();
        for at in self.champions() {
            if !other.has(at) {
                found.gone.push(at);
            } else if items(self, at) != items(other, at) {
                found.items.push(at);
            }
        }
        let new = other.champions().into_iter();
        found.new = new.filter(|at| !self.has(*at)).collect();
        found
    }

    fn parse(data: &Value, source: &'static str, names: &Names) -> Option<Self> {
        let board: Vec<Spot> = data["board"]
            .as_array()?
            .iter()
            .filter_map(|spot| {
                let place = |key: &str, size: usize| {
                    let at = spot[key].as_u64()? as usize;
                    (at < size).then_some(at)
                };
                Some(Spot {
                    champion: names.by_id(spot["id"].as_str()?)?,
                    row: place("row", ROWS)?,
                    col: place("col", COLUMNS)?,
                    stars: spot["stars"].as_u64().map(|stars| stars as u8),
                    items: texts(&spot["items"]),
                })
            })
            .collect();
        let kits = |key: &str| {
            let list = data[key].as_array().into_iter().flatten();
            list.filter_map(|kit| Kit::parse(kit, names)).collect()
        };
        (!board.is_empty()).then_some(Self {
            carry: data["carry"].as_str().and_then(|id| names.by_id(id)),
            core: data["core"].as_str().map(str::to_owned),
            early: kits("early"),
            other: kits("other"),
            carousel: texts(&data["carousel"]),
            augments: texts(&data["augments"]),
            good_augments: texts(&data["good_augments"]),
            tips: local_texts(&data["tips"]),
            name: data["name"].as_str()?.to_owned(),
            tier: data["tier"].as_str().unwrap_or_default().to_owned(),
            source,
            tempo: data["tempo"].as_str().map(str::to_owned),
            board,
        })
    }

    fn save(&self, names: &Names) -> Value {
        let spot = |spot: &Spot| {
            json!({
                "id": names.champions[spot.champion].id,
                "row": spot.row,
                "col": spot.col,
                "stars": spot.stars,
                "items": spot.items,
            })
        };
        let kits = |kits: &[Kit]| -> Value { kits.iter().map(|kit| kit.save(names)).collect() };
        json!({
            "carry": self.carry.map(|at| &names.champions[at].id),
            "core": self.core,
            "early": kits(&self.early),
            "other": kits(&self.other),
            "carousel": self.carousel,
            "augments": self.augments,
            "good_augments": self.good_augments,
            "tips": self.tips,
            "name": self.name,
            "tier": self.tier,
            "tempo": self.tempo,
            "board": self.board.iter().map(spot).collect::<Vec<_>>(),
        })
    }
}

/// A page to look something up. Lines that start with "# " are headings.
pub struct Sheet {
    pub title: String,
    pub lines: Vec<String>,
}

pub struct Guide {
    pub set: u64,
    /// Version of the game's pictures.
    pub version: String,
    pub comps: Vec<Comp>,
    /// For each comp the best one that it is a variant of, or itself.
    leads: Vec<usize>,
    /// How good each emblem is in general, by id.
    emblem_tiers: BTreeMap<String, String>,
    /// Copies of each champion that all players share, by cost.
    copies: Vec<u32>,
    /// How often a card has each price, by the player's level.
    odds: Vec<Vec<f32>>,
    pub sheets: Vec<Sheet>,
    /// What to do on each levelling plan, in words.
    hints: BTreeMap<String, Vec<String>>,
    /// From which round on which level.
    tempo: BTreeMap<String, Vec<(Round, u8)>>,
}

impl Guide {
    pub fn embedded(names: &Names) -> Self {
        let data = embedded();
        let plans = data["tempo"].as_object().into_iter().flatten();
        let step = |step: &Value| {
            let round = Round::of_step(step[0].as_str()?)?;
            Some((round, step[1].as_u64()? as u8))
        };
        let copies = data["copies"].as_array().into_iter().flatten();
        let odds = data["odds"].as_array().into_iter().flatten();
        let shares = |level: &Value| {
            let shares = level.as_array().into_iter().flatten();
            shares
                .filter_map(|share| Some(share.as_f64()? as f32))
                .collect()
        };
        let sheets = data["sheets"].as_array().into_iter().flatten();
        let hints = data["plans"].as_object().into_iter().flatten();
        let comps = parse_comps(&data["comps"], OWN, names);
        Self {
            set: data["set"].as_u64().unwrap_or_default(),
            version: data["version"].as_str().unwrap_or_default().to_owned(),
            leads: find_leads(&comps),
            comps,
            emblem_tiers: BTreeMap::new(),
            copies: copies
                .filter_map(|count| Some(count.as_u64()? as u32))
                .collect(),
            odds: odds.map(shares).collect(),
            sheets: sheets
                .filter_map(|sheet| {
                    Some(Sheet {
                        title: local(sheet["title"].as_str()?),
                        lines: local_texts(&sheet["lines"]),
                    })
                })
                .collect(),
            hints: hints
                .map(|(key, lines)| (key.clone(), local_texts(lines)))
                .collect(),
            tempo: plans
                .map(|(key, steps)| {
                    let steps = steps.as_array().into_iter().flatten();
                    (key.clone(), steps.filter_map(step).collect())
                })
                .collect(),
        }
    }

    /// Champions above 5 gold come from the most expensive bag that is known.
    pub fn copies(&self, cost: u8) -> u32 {
        let at = usize::from(cost.max(1)) - 1;
        let last = self.copies.last().copied().unwrap_or(9);
        self.copies.get(at).copied().unwrap_or(last)
    }

    /// How often a card in the shop has this price.
    pub fn odds(&self, level: u8, cost: u8) -> Option<f32> {
        let level = self.odds.get(usize::from(level).checked_sub(1)?)?;
        level.get(usize::from(cost).checked_sub(1)?).copied()
    }

    pub fn hints(&self, comp: &Comp) -> &[String] {
        let hints = comp.tempo.as_ref().and_then(|key| self.hints.get(key));
        hints.map_or(&[], |hints| hints)
    }

    pub fn find(&self, key: &str) -> Option<usize> {
        self.comps.iter().position(|comp| comp.key() == key)
    }

    /// Replaces the comps from TFTAcademy.
    pub fn set_academy(&mut self, comps: Vec<Comp>) {
        self.comps.retain(|comp| comp.source != ACADEMY);
        self.comps.extend(comps);
        self.leads = find_leads(&self.comps);
    }

    pub fn set_emblem_tiers(&mut self, tiers: BTreeMap<String, String>) {
        self.emblem_tiers = tiers;
    }

    pub fn emblem_tier(&self, id: &str) -> Option<&str> {
        self.emblem_tiers.get(id).map(String::as_str)
    }

    /// The best of the variants that a comp belongs to.
    pub fn lead(&self, at: usize) -> usize {
        self.leads.get(at).copied().unwrap_or(at)
    }

    /// All variants of a comp with itself, the best one first.
    pub fn variants(&self, at: usize) -> Vec<usize> {
        let lead = self.lead(at);
        let others = 0..self.comps.len();
        let others = others.filter(|other| *other != lead && self.lead(*other) == lead);
        std::iter::once(lead).chain(others).collect()
    }

    /// The level that the plan has in this round.
    fn planned(&self, comp: &Comp, round: Round) -> Option<u8> {
        let steps = self.tempo.get(comp.tempo.as_ref()?)?;
        let now = steps.iter().rev().find(|(start, _)| *start <= round)?;
        Some(now.1)
    }

    /// The level to reach and its price, when the plan is ahead of the player.
    pub fn level_up(
        &self,
        comp: &Comp,
        round: Round,
        level: u8,
        xp: Option<u32>,
        needed: &[u32],
    ) -> Option<(u8, u32)> {
        let to = self.planned(comp, round)?;
        if level == 0 || level >= to {
            return None;
        }
        let steps = needed.get(usize::from(level) - 1..usize::from(to) - 1)?;
        let missing = steps.iter().sum::<u32>().saturating_sub(xp.unwrap_or(0));
        Some((to, missing.div_ceil(XP_STEP) * XP_STEP))
    }
}

fn find_leads(comps: &[Comp]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..comps.len()).collect();
    // Stable, so of equal ones the first in the list leads.
    order.sort_by_key(|at| place(&comps[*at]));
    let mut leads: Vec<usize> = (0..comps.len()).collect();
    let mut found: Vec<usize> = Vec::new();
    for at in order {
        let mut known = found.iter();
        match known.find(|lead| comps[at].is_variant_of(&comps[**lead])) {
            Some(lead) => leads[at] = *lead,
            None => found.push(at),
        }
    }
    leads
}

/// S first, situational comps (X) last.
fn place(comp: &Comp) -> usize {
    let tier = comp.tier.chars().next();
    tier.and_then(|tier| "SABCD".find(tier)).unwrap_or(9)
}

pub fn parse_comps(list: &Value, source: &'static str, names: &Names) -> Vec<Comp> {
    let list = list.as_array().into_iter().flatten();
    list.filter_map(|comp| Comp::parse(comp, source, names))
        .collect()
}

pub fn save_comps(comps: &[Comp], names: &Names) -> Value {
    comps.iter().map(|comp| comp.save(names)).collect()
}

/// The answer of TFTAcademy in our own form.
pub fn academy(data: &Value, set: u64, names: &Names) -> Vec<Comp> {
    let guides = data["guides"].as_array().into_iter().flatten();
    let mut comps: Vec<Comp> = guides
        .filter(|guide| guide["isPublic"] == true && guide["set"].as_u64() == Some(set))
        .filter_map(|guide| {
            let mut taken = Vec::new();
            let units = guide["finalComp"].as_array()?.iter();
            // Summons are not champions and stay out.
            let board: Vec<Spot> = units
                .filter_map(|unit| {
                    let place = unit["boardIndex"].as_u64()? as usize;
                    let champion = names.by_id(unit["apiName"].as_str()?)?;
                    if place >= ROWS * COLUMNS || taken.contains(&place) {
                        return None;
                    }
                    taken.push(place);
                    Some(Spot {
                        champion,
                        row: place / COLUMNS,
                        col: place % COLUMNS,
                        stars: unit["stars"]
                            .as_u64()
                            .filter(|stars| *stars >= 3)
                            .map(|stars| stars as u8),
                        items: texts(&unit["items"]),
                    })
                })
                .collect();
            let ids = |key: &str| -> Vec<String> {
                let list = guide[key].as_array().into_iter().flatten();
                list.filter(|one| one["disabled"] != true)
                    .filter_map(|one| Some(one["apiName"].as_str()?.to_owned()))
                    .collect()
            };
            let kits = |key: &str| {
                let list = guide[key].as_array().into_iter().flatten();
                let kit = |unit: &Value| {
                    Some(Kit {
                        champion: names.by_id(unit["apiName"].as_str()?)?,
                        items: texts(&unit["items"]),
                    })
                };
                list.filter_map(kit).collect()
            };
            let tips = guide["tips"].as_array().into_iter().flatten();
            let tips = tips.filter_map(|tip| {
                let stage = tip["stage"].as_str()?;
                Some(format!("{stage}: {}", tip["tip"].as_str()?.trim()))
            });
            let carry = guide["mainChampion"]["apiName"].as_str();
            (!board.is_empty()).then_some(Comp {
                carry: carry.and_then(|id| names.by_id(id)),
                core: guide["mainItem"]["apiName"].as_str().map(str::to_owned),
                early: kits("earlyComp"),
                other: kits("altBuilds"),
                carousel: ids("carousel"),
                augments: ids("augments"),
                good_augments: ids("overlayAugments"),
                tips: tips.collect(),
                name: guide["title"].as_str()?.to_owned(),
                tier: guide["tier"].as_str().unwrap_or_default().to_owned(),
                source: ACADEMY,
                tempo: tempo_for(guide["style"].as_str().unwrap_or_default()),
                board,
            })
        })
        .collect();
    comps.sort_by_key(place);
    comps
}

fn tempo_for(style: &str) -> Option<String> {
    let plan = match style {
        "1-Cost Reroll" => "reroll1",
        "2-Cost Reroll" => "reroll2",
        "3-Cost Reroll" => "reroll3",
        "4-Cost Fast 8" | "Fast 9" => "fast",
        _ => return None,
    };
    Some(plan.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(stage: u8, round: u8) -> Round {
        Round { stage, round }
    }

    #[test]
    fn embedded_comps_are_complete() {
        let names = Names::embedded();
        let guide = Guide::embedded(&names);
        assert_eq!(guide.comps.len(), 5);
        assert!(guide.comps.iter().all(|comp| comp.board.len() >= 8));
        assert!(guide.comps.iter().all(|comp| comp.tempo.is_some()));
        assert!(guide.comps.iter().all(|comp| comp.carry.is_some()));
        assert!(guide.comps.iter().all(|comp| !comp.tips.is_empty()));
        assert!(guide.comps.iter().all(|comp| !guide.hints(comp).is_empty()));
        assert_eq!((guide.odds(8, 4), guide.odds(3, 5)), (Some(0.3), Some(0.0)));
        assert_eq!(
            (guide.odds(0, 1), guide.odds(12, 1), guide.odds(8, 6)),
            (None, None, None)
        );
        assert_eq!(guide.sheets.len(), 10);
        assert!(guide.sheets.iter().all(|sheet| sheet.lines.len() > 3));
        assert_eq!(
            (guide.copies(1), guide.copies(5), guide.copies(7)),
            (30, 9, 9)
        );
        let key = guide.comps[1].key();
        assert_eq!(guide.find(&key), Some(1));
        assert_eq!(guide.find("BunnyMuffins/nope"), None);
    }

    #[test]
    fn variants_of_a_comp_are_found() {
        let names = Names::embedded();
        let mut guide = Guide::embedded(&names);
        assert!((0..5).all(|at| guide.variants(at) == [at]));
        // The same comp with one other champion and other items.
        let mut other = guide.comps[1].clone();
        let new = (0..names.champions.len())
            .find(|at| !other.has(*at))
            .unwrap();
        let old = other.board[0].champion;
        other.board[0].champion = new;
        let armed = 1 + other.board[1..]
            .iter()
            .position(|s| !s.items.is_empty())
            .unwrap();
        let champion = other.board[armed].champion;
        other.board[armed].items.pop();
        (other.source, other.name, other.tier) = (ACADEMY, "Other".into(), "S".into());
        let found = guide.comps[1].difference(&other);
        assert_eq!(
            found,
            Difference {
                gone: vec![old],
                new: vec![new],
                items: vec![champion]
            }
        );
        let mut alone = other.clone();
        alone.tier = "X".into();
        guide.set_academy(vec![other, alone]);
        // Both are rated S, so the one that comes first leads.
        assert_eq!((guide.lead(5), guide.variants(5)), (1, vec![1, 5]));
        assert_eq!((guide.lead(6), guide.variants(0)), (6, vec![0]));
    }

    #[test]
    fn comps_survive_being_saved() {
        let names = Names::embedded();
        let mut guide = Guide::embedded(&names);
        guide.comps[0].core = Some("DA_KDA19_Emblem".into());
        let saved = save_comps(&guide.comps, &names);
        assert_eq!(parse_comps(&saved, OWN, &names), guide.comps);
    }

    #[test]
    fn the_plan_tells_the_level_and_its_price() {
        let names = Names::embedded();
        let guide = Guide::embedded(&names);
        let fast = |comp: &&Comp| comp.tempo.as_deref() == Some("reroll2");
        let comp = guide.comps.iter().find(fast).unwrap();
        let ask = |stage, number, level, xp| {
            guide.level_up(comp, round(stage, number), level, xp, &names.xp)
        };
        // Level 5 needs 20 XP, 6 are there: four clicks.
        assert_eq!(ask(3, 2, 5, Some(6)), Some((6, 16)));
        assert_eq!(ask(3, 2, 4, None), Some((6, 32)));
        assert_eq!(ask(3, 2, 6, None), None);
        assert_eq!(ask(1, 2, 1, None), None);
    }

    #[test]
    fn academy_comps_are_understood() {
        let names = Names::embedded();
        let data = json!({ "guides": [
            { "title": "Test", "set": 19, "tier": "X", "isPublic": true, "style": "Fast 9", "finalComp": [
                { "apiName": "DA_Qiyana19", "boardIndex": 0, "items": ["DA_Deathblade"], "stars": 3 },
                { "apiName": "DA_Leona19", "boardIndex": 27, "items": [], "stars": 2 },
                { "apiName": "DA_Ekko19", "boardIndex": 27, "items": [] },
                { "apiName": "TFT19_InfernalIdol", "boardIndex": 3 }
            ],
              "mainChampion": { "apiName": "DA_Qiyana19", "cost": 2 },
              "earlyComp": [{ "apiName": "DA_Ekko19", "items": ["DA_HandOfJustice"], "stars": 2 }],
              "carousel": [{ "apiName": "DA_Component_BFSword" }],
              "augments": [{ "apiName": "DA_SoloPlate", "disabled": false }, { "apiName": "DA_Old", "disabled": true }],
              "overlayAugments": [{ "apiName": "DA_TradeSector" }],
              "tips": [{ "stage": "Stage 2", "tip": "Win " }] },
            { "title": "Best", "set": 19, "tier": "S", "isPublic": true, "finalComp": [
                { "apiName": "DA_Ekko19", "boardIndex": 8 }
            ] },
            { "title": "Draft", "set": 19, "tier": "S", "isPublic": false, "finalComp": [
                { "apiName": "DA_Ekko19", "boardIndex": 8 }
            ] },
            { "title": "Old", "set": 18, "tier": "S", "isPublic": true, "finalComp": [
                { "apiName": "DA_Ekko19", "boardIndex": 8 }
            ] }
        ] });
        let comps = academy(&data, 19, &names);
        let titles: Vec<&str> = comps.iter().map(|comp| &*comp.name).collect();
        assert_eq!(titles, ["Best", "Test"]);
        let test = &comps[1];
        assert_eq!(test.tempo.as_deref(), Some("fast"));
        assert_eq!(test.board.len(), 2);
        assert_eq!((test.board[1].row, test.board[1].col), (3, 6));
        assert_eq!((test.board[0].stars, test.board[1].stars), (Some(3), None));
        assert_eq!(test.carry, names.by_id("DA_Qiyana19"));
        assert_eq!(test.early[0].items, ["DA_HandOfJustice"]);
        assert_eq!(test.carousel, ["DA_Component_BFSword"]);
        assert_eq!(test.augments, ["DA_SoloPlate"]);
        assert_eq!(test.good_augments, ["DA_TradeSector"]);
        assert_eq!(test.tips, ["Stage 2: Win"]);
        assert_eq!(comps[0].carry, None);
        let saved = save_comps(&comps, &names);
        assert_eq!(parse_comps(&saved, ACADEMY, &names), comps);
        assert!(academy(&json!({}), 19, &names).is_empty());
    }
}
