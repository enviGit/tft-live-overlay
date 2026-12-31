//! Comps to choose from: the ones that come with the program and those from
//! TFTAcademy, kept on disk between the runs.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{
    names::{Names, embedded, texts},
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

#[derive(Clone, Debug, PartialEq)]
pub struct Comp {
    pub name: String,
    /// A letter, or empty for situational comps.
    pub tier: String,
    pub source: &'static str,
    /// Key of the levelling plan.
    pub tempo: Option<String>,
    pub board: Vec<Spot>,
}

pub const OWN: &str = "BunnyMuffins";
pub const ACADEMY: &str = "TFTAcademy";

impl Comp {
    /// Tells comps apart in the settings.
    pub fn key(&self) -> String {
        format!("{}/{}", self.source, self.name)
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
        (!board.is_empty()).then_some(Self {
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
        json!({
            "name": self.name,
            "tier": self.tier,
            "tempo": self.tempo,
            "board": self.board.iter().map(spot).collect::<Vec<_>>(),
        })
    }
}

pub struct Guide {
    pub set: u64,
    /// Version of the game's pictures.
    pub version: String,
    pub comps: Vec<Comp>,
    /// Copies of each champion that all players share, by cost.
    copies: Vec<u32>,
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
        Self {
            set: data["set"].as_u64().unwrap_or_default(),
            version: data["version"].as_str().unwrap_or_default().to_owned(),
            comps: parse_comps(&data["comps"], OWN, names),
            copies: copies
                .filter_map(|count| Some(count.as_u64()? as u32))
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

    pub fn find(&self, key: &str) -> Option<usize> {
        self.comps.iter().position(|comp| comp.key() == key)
    }

    /// Replaces the comps from TFTAcademy.
    pub fn set_academy(&mut self, comps: Vec<Comp>) {
        self.comps.retain(|comp| comp.source != ACADEMY);
        self.comps.extend(comps);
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
            (!board.is_empty()).then_some(Comp {
                name: guide["title"].as_str()?.to_owned(),
                tier: guide["tier"].as_str().unwrap_or_default().to_owned(),
                source: ACADEMY,
                tempo: tempo_for(guide["style"].as_str().unwrap_or_default()),
                board,
            })
        })
        .collect();
    // S first, situational comps (X) last.
    let place = |comp: &Comp| "SABCD".find(comp.tier.chars().next()?);
    comps.sort_by_key(|comp| place(comp).unwrap_or(9));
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
        assert_eq!(
            (guide.copies(1), guide.copies(5), guide.copies(7)),
            (30, 9, 9)
        );
        let key = guide.comps[1].key();
        assert_eq!(guide.find(&key), Some(1));
        assert_eq!(guide.find("BunnyMuffins/nope"), None);
    }

    #[test]
    fn comps_survive_being_saved() {
        let names = Names::embedded();
        let guide = Guide::embedded(&names);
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
            ] },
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
        assert!(academy(&json!({}), 19, &names).is_empty());
    }
}
