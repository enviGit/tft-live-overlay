//! Comps to choose from: the ones that come with the program and those from
//! BunnyMuffins and TFTAcademy, kept on disk between the runs. Guides to the
//! same idea are variants of one comp, whoever wrote them.

use std::{cmp::Reverse, collections::BTreeMap};

use serde_json::{Value, json};

use crate::{
    duo::{self, Duo, Team},
    lang::local,
    names::{Names, embedded, local_texts, texts},
    screen::Round,
    stats::{self, Record},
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

/// Who makes the finished comp better late in the match.
#[derive(Clone, Debug, PartialEq)]
pub struct Late {
    /// Place in `Names`.
    pub champion: usize,
    /// Joins at this level.
    pub level: Option<u8>,
    /// Takes the place of one of these.
    pub instead: Vec<usize>,
    /// Ids.
    pub items: Vec<String>,
}

impl Late {
    fn parse(data: &Value, names: &Names) -> Option<Self> {
        let instead = texts(&data["instead"]);
        Some(Self {
            champion: names.by_id(data["id"].as_str()?)?,
            level: data["level"].as_u64().map(|level| level as u8),
            instead: instead.iter().filter_map(|id| names.by_id(id)).collect(),
            items: texts(&data["items"]),
        })
    }

    fn save(&self, names: &Names) -> Value {
        let id = |at: &usize| names.champions[*at].id.clone();
        json!({
            "id": id(&self.champion),
            "level": self.level,
            "instead": self.instead.iter().map(id).collect::<Vec<_>>(),
            "items": self.items,
        })
    }
}

/// Something that a trait puts on the board besides champions, and part of its
/// name in the guides.
const THINGS: [(&str, &str); 4] = [
    ("BeachPopInstrument", "Beach Pop"),
    ("InfernalIdol", "Rock"),
    ("Maracas", "Beach Pop"),
    ("Ukelele", "Beach Pop"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// The trait that brings it.
    pub from: String,
    pub row: usize,
    pub col: usize,
}

impl Thing {
    fn parse(data: &Value) -> Option<Self> {
        let place = |key: &str, size: u64| data[key].as_u64().filter(|at| *at < size);
        Some(Self {
            from: data["from"].as_str()?.to_owned(),
            row: place("row", ROWS as u64)? as usize,
            col: place("col", COLUMNS as u64)? as usize,
        })
    }

    fn save(&self) -> Value {
        json!({ "from": self.from, "row": self.row, "col": self.col })
    }

    /// From its name in a guide and its place, counted row by row.
    pub fn of(id: &str, place: usize) -> Option<Self> {
        let (_, from) = THINGS.iter().find(|(part, _)| id.contains(part))?;
        (place < ROWS * COLUMNS).then(|| Self {
            from: (*from).to_owned(),
            row: place / COLUMNS,
            col: place % COLUMNS,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comp {
    pub name: String,
    /// A letter, or empty for situational comps.
    pub tier: String,
    pub source: &'static str,
    /// What its source calls the comp that this is a variant of.
    pub family: Option<String>,
    /// Key of the levelling plan.
    pub tempo: Option<String>,
    pub board: Vec<Spot>,
    /// What traits put next to the champions.
    pub things: Vec<Thing>,
    /// The champion that everything is built around.
    pub carry: Option<usize>,
    /// The item that the comp cannot do without, mostly an emblem.
    pub core: Option<String>,
    /// The augment that a situational comp is made for.
    pub needs: Option<String>,
    /// Who holds out until the comp is ready.
    pub early: Vec<Kit>,
    /// What to add and to swap once it is.
    pub late: Vec<Late>,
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
/// The tier of comps that only work with a certain augment or item.
pub const SITUATIONAL: &str = "X";
/// So many champions in common make two comps alike.
const CLOSE: usize = 6;
/// So many champions of a comp make a board look like it.
const LIKE: usize = 4;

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

    pub fn has(&self, champion: usize) -> bool {
        self.board.iter().any(|spot| spot.champion == champion)
    }

    /// Whether a champion wears two items or more.
    pub fn is_geared(&self, champion: usize) -> bool {
        let mut spots = self.board.iter();
        spots.any(|spot| spot.champion == champion && spot.items.len() >= 2)
    }

    /// The same idea: a source says so, or both are made for the same augment,
    /// or they are played the same way with one other champion at most. It may
    /// be two when each of them gives items to the carry of the other one.
    fn is_variant_of(&self, other: &Self) -> bool {
        if self.source == other.source && self.family.is_some() && self.family == other.family
            || self.needs.is_some() && self.needs == other.needs
        {
            return true;
        }
        let rated = |comp: &Self| !matches!(&*comp.tier, "" | SITUATIONAL);
        if !rated(self) || !rated(other) || self.tempo != other.tempo {
            return false;
        }
        let missing = |from: &Self, to: &Self| {
            let all = from.champions().into_iter();
            all.filter(|at| !to.has(*at)).count()
        };
        let shares = |from: &Self, to: &Self| from.carry.is_some_and(|at| to.is_geared(at));
        let apart = missing(self, other).max(missing(other, self));
        apart <= 1 || apart == 2 && shares(self, other) && shares(other, self)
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
        let late = data["late"].as_array().into_iter().flatten();
        let things = data["things"].as_array().into_iter().flatten();
        (!board.is_empty()).then_some(Self {
            late: late.filter_map(|one| Late::parse(one, names)).collect(),
            things: things.filter_map(Thing::parse).collect(),
            carry: data["carry"].as_str().and_then(|id| names.by_id(id)),
            core: data["core"].as_str().map(str::to_owned),
            family: data["family"].as_str().map(str::to_owned),
            needs: data["needs"].as_str().map(str::to_owned),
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
            "family": self.family,
            "needs": self.needs,
            "early": kits(&self.early),
            "late": self.late.iter().map(|one| one.save(names)).collect::<Vec<_>>(),
            "other": kits(&self.other),
            "carousel": self.carousel,
            "augments": self.augments,
            "good_augments": self.good_augments,
            "tips": self.tips,
            "name": self.name,
            "tier": self.tier,
            "tempo": self.tempo,
            "board": self.board.iter().map(spot).collect::<Vec<_>>(),
            "things": self.things.iter().map(Thing::save).collect::<Vec<_>>(),
        })
    }
}

/// A page to look something up.
pub struct Sheet {
    pub key: String,
    pub title: String,
    /// For its tab.
    pub short: String,
    /// Those that start with "# " are headings.
    pub lines: Vec<String>,
    /// For each line the pictures that go with it: ids, or what `make_data`
    /// calls the rewards without one.
    pub marks: Vec<Vec<String>>,
}

pub struct Guide {
    pub set: u64,
    /// Version of the game's pictures.
    pub version: String,
    pub comps: Vec<Comp>,
    /// For each comp the best one that it is a variant of, or itself.
    leads: Vec<usize>,
    /// How good each finished item is in general, by id.
    item_tiers: BTreeMap<String, String>,
    /// How comps do in Double Up, and what that means for each of `comps`.
    teams: Vec<Team>,
    duo: Vec<Option<Duo>>,
    /// How champions do with special items, by the champion's id.
    worn: BTreeMap<String, stats::Kit>,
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
            duo: vec![None; comps.len()],
            comps,
            item_tiers: BTreeMap::new(),
            teams: Vec::new(),
            worn: BTreeMap::new(),
            copies: copies
                .filter_map(|count| Some(count.as_u64()? as u32))
                .collect(),
            odds: odds.map(shares).collect(),
            sheets: sheets
                .filter_map(|sheet| {
                    let marks = sheet["marks"].as_array().into_iter().flatten();
                    Some(Sheet {
                        key: sheet["key"].as_str()?.to_owned(),
                        title: local(sheet["title"].as_str()?),
                        short: local(sheet["short"].as_str()?),
                        lines: local_texts(&sheet["lines"]),
                        marks: marks.map(texts).collect(),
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

    /// Replaces the comps of a source, unless there are no new ones.
    pub fn set_comps(&mut self, source: &str, mut comps: Vec<Comp>) {
        if comps.is_empty() {
            return;
        }
        // The hints that come with the program go on with the same comp.
        let silent = |comp: &&mut Comp| comp.source == OWN && comp.tips.is_empty();
        for comp in comps.iter_mut().filter(silent) {
            let mut all = self.comps.iter();
            let same = all.find(|old| old.key() == comp.key() && old.is_variant_of(comp));
            comp.tips = same.map(|old| old.tips.clone()).unwrap_or_default();
        }
        self.comps.retain(|comp| comp.source != source);
        self.comps.extend(comps);
        self.leads = find_leads(&self.comps);
        self.borrow_starts();
        self.grade_teams();
    }

    /// Replaces the numbers from Double Up, unless there are no new ones.
    pub fn set_teams(&mut self, teams: Vec<Team>) {
        if !teams.is_empty() {
            self.teams = teams;
            self.grade_teams();
        }
    }

    fn grade_teams(&mut self) {
        let comps = self.comps.iter();
        self.duo = comps.map(|comp| duo::grade(&self.teams, comp)).collect();
    }

    /// How a comp does in Double Up, if somebody has counted it.
    pub fn duo(&self, at: usize) -> Option<&Duo> {
        self.duo.get(at)?.as_ref()
    }

    pub fn set_worn(&mut self, champion: String, kit: stats::Kit) {
        self.worn.insert(champion, kit);
    }

    /// How a champion does with a special item, given by their ids.
    pub fn worn(&self, champion: &str, item: &str) -> Option<Record> {
        self.worn.get(champion)?.get(item).copied()
    }

    /// How many champions have such numbers.
    pub fn worn_count(&self) -> usize {
        self.worn.len()
    }

    /// The comp that a board looks most like, if it looks like any.
    pub fn closest(&self, board: &[usize]) -> Option<usize> {
        let same = |at: usize| {
            let all = self.comps[at].champions();
            let same = all.iter().filter(|at| board.contains(at)).count();
            (same, Reverse(all.len()), Reverse(place(&self.comps[at])))
        };
        let all = (0..self.comps.len()).map(|at| (same(at), Reverse(at)));
        let ((same, ..), Reverse(at)) = all.max()?;
        (same >= LIKE && 2 * same >= board.len()).then_some(at)
    }

    /// BunnyMuffins does not say who holds out until the comp is ready, or what
    /// to take from the carousel. The closest variant from TFTAcademy does.
    fn borrow_starts(&mut self) {
        for at in 0..self.comps.len() {
            if self.comps[at].source != OWN {
                continue;
            }
            let variants = self.variants(at).into_iter();
            let variants = variants.filter(|other| self.comps[*other].source == ACADEMY);
            let closest = variants
                .filter(|other| !self.comps[*other].early.is_empty())
                .max_by_key(|other| (self.shared(at, *other), Reverse(*other)));
            let from = closest.map(|other| &self.comps[other]);
            let (early, carousel) = from.map_or_else(Default::default, |from| {
                (from.early.clone(), from.carousel.clone())
            });
            (self.comps[at].early, self.comps[at].carousel) = (early, carousel);
        }
    }

    /// How many champions two comps have in common.
    fn shared(&self, one: usize, other: usize) -> usize {
        let all = self.comps[other].champions().into_iter();
        all.filter(|champion| self.comps[one].has(*champion))
            .count()
    }

    /// Who wrote the guides to this idea, the source of the comp itself first.
    pub fn sources(&self, at: usize) -> Vec<&'static str> {
        let mut found = vec![self.comps[at].source];
        for other in self.variants(at) {
            let source = self.comps[other].source;
            if !found.contains(&source) {
                found.push(source);
            }
        }
        found
    }

    pub fn set_item_tiers(&mut self, tiers: BTreeMap<String, String>) {
        self.item_tiers = tiers;
    }

    pub fn item_tier(&self, id: &str) -> Option<&str> {
        self.item_tiers.get(id).map(String::as_str)
    }

    /// The best of the variants that a comp belongs to.
    pub fn lead(&self, at: usize) -> usize {
        self.leads.get(at).copied().unwrap_or(at)
    }

    /// All variants of a comp with itself, the best ones first.
    pub fn variants(&self, at: usize) -> Vec<usize> {
        let lead = self.lead(at);
        let mut all: Vec<usize> = (0..self.comps.len()).collect();
        all.retain(|other| self.lead(*other) == lead);
        all.sort_by_key(|other| (*other != lead, place(&self.comps[*other])));
        all
    }

    /// What makes a comp better late in the match, and the comp whose guide
    /// says so: a guide that is silent about it borrows from the closest one.
    pub fn late(&self, at: usize) -> Option<(usize, Vec<Late>)> {
        let comp = self.comps.get(at)?;
        let shared = |other: usize| self.shared(at, other);
        let from = if comp.late.is_empty() {
            let others = 0..self.comps.len();
            let others = others.filter(|other| !self.comps[*other].late.is_empty());
            others
                .filter(|other| shared(*other) >= CLOSE)
                .max_by_key(|other| (shared(*other), Reverse(*other)))?
        } else {
            at
        };
        let mut late = self.comps[from].late.clone();
        late.retain(|one| !comp.has(one.champion));
        for one in &mut late {
            one.instead.retain(|old| comp.has(*old));
        }
        (!late.is_empty()).then_some((from, late))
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

/// For each comp the best one of its kind. A variant of a variant belongs to it
/// as well.
fn find_leads(comps: &[Comp]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..comps.len()).collect();
    // Of equal ones TFTAcademy leads, whose guides say more. Stable, so after
    // that the first in the list.
    order.sort_by_key(|at| (place(&comps[*at]), comps[*at].source != ACADEMY));
    let mut leads: Vec<usize> = (0..comps.len()).collect();
    for (done, at) in order.iter().enumerate() {
        let mut known = order[..done].iter();
        if let Some(other) = known.find(|other| comps[*at].is_variant_of(&comps[**other])) {
            leads[*at] = leads[*other];
        }
    }
    leads
}

/// S first, situational comps (X) last.
pub fn place(comp: &Comp) -> usize {
    place_of(&comp.tier)
}

pub fn place_of(tier: &str) -> usize {
    let tier = tier.chars().next();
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
            let things = units.clone().filter_map(|unit| {
                let place = unit["boardIndex"].as_u64()? as usize;
                Thing::of(unit["apiName"].as_str()?, place)
            });
            let things = things.collect();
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
                needs: guide["mainAugment"]["apiName"]
                    .as_str()
                    .filter(|_| guide["tier"] == SITUATIONAL)
                    .map(str::to_owned),
                early: kits("earlyComp"),
                late: academy_late(guide, names),
                other: kits("altBuilds"),
                carousel: ids("carousel"),
                augments: ids("augments"),
                good_augments: ids("overlayAugments"),
                tips: tips.collect(),
                name: guide["title"].as_str()?.to_owned(),
                tier: guide["tier"].as_str().unwrap_or_default().to_owned(),
                source: ACADEMY,
                family: None,
                tempo: tempo_for(guide["style"].as_str().unwrap_or_default()),
                board,
                things,
            })
        })
        .collect();
    comps.sort_by_key(place);
    comps
}

/// Who joins at which level, then who takes whose place.
fn academy_late(guide: &Value, names: &Names) -> Vec<Late> {
    let list = |key: &str| {
        let list = guide[key].as_array().into_iter().flatten();
        let late = |unit: &Value| {
            let before = texts(&unit["predecessors"]);
            let level = before.iter().find_map(|id| id.strip_prefix("TFT_Flex_Lv"));
            Some(Late {
                champion: names.by_id(unit["apiName"].as_str()?)?,
                level: level.and_then(|level| level.parse().ok()),
                instead: before.iter().filter_map(|id| names.by_id(id)).collect(),
                items: texts(&unit["items"]),
            })
        };
        list.filter_map(late).collect::<Vec<_>>()
    };
    let mut late = list("levelUpUnits");
    late.sort_by_key(|one| one.level);
    for one in list("maxCap") {
        // Once is enough for somebody who joins anyway.
        let known = late.iter().any(|other| other.champion == one.champion);
        if !known || !one.instead.is_empty() {
            late.push(one);
        }
    }
    late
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
        for sheet in &guide.sheets {
            assert_eq!(sheet.lines.len(), sheet.marks.len(), "{}", sheet.key);
            assert!(sheet.lines.len() > 3 || sheet.key == "odds");
            assert!(sheet.short.chars().count() <= 14, "{}", sheet.short);
        }
        assert_eq!(
            (guide.copies(1), guide.copies(5), guide.copies(7)),
            (30, 9, 9)
        );
        let key = guide.comps[1].key();
        assert_eq!(guide.find(&key), Some(1));
        assert_eq!(guide.find("BunnyMuffins/nope"), None);
    }

    #[test]
    fn the_late_plan_may_come_from_a_comp_that_is_alike() {
        let names = Names::embedded();
        let mut guide = Guide::embedded(&names);
        assert_eq!(guide.late(0), None);
        let own = guide.comps[0].clone();
        let mut new = (0..names.champions.len()).filter(|at| !own.has(*at));
        let [joins, better, stranger] = [(); 3].map(|()| new.next().unwrap());
        let old = own.board[1].champion;
        let late = |champion, level, instead: &[usize]| Late {
            champion,
            level,
            instead: instead.to_vec(),
            items: Vec::new(),
        };
        let mut other = own.clone();
        (other.source, other.name) = (ACADEMY, "Other".into());
        other.board[0].champion = stranger;
        other.late = vec![
            late(joins, Some(9), &[]),
            late(better, None, &[old]),
            // On the own board already, so there is nothing to say about it.
            late(own.board[0].champion, None, &[stranger]),
        ];
        guide.set_comps(ACADEMY, vec![other]);
        let expected = vec![late(joins, Some(9), &[]), late(better, None, &[old])];
        assert_eq!(guide.late(0), Some((5, expected)));
        assert_eq!(guide.late(1), None);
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
        guide.set_comps(ACADEMY, vec![other, alone]);
        // Both are rated S, so TFTAcademy leads.
        assert_eq!((guide.lead(5), guide.variants(1)), (5, vec![5, 1]));
        assert_eq!((guide.lead(6), guide.variants(0)), (6, vec![0]));
        assert_eq!(guide.sources(1), [OWN, ACADEMY]);
        assert_eq!(guide.sources(0), [OWN]);
    }

    #[test]
    fn two_sources_may_mean_the_same() {
        let names = Names::embedded();
        let mut guide = Guide::embedded(&names);
        let own = guide.comps[4].clone();
        let mut new = (0..names.champions.len()).filter(|at| !own.has(*at));
        let mut change = |comp: &mut Comp, skip: usize, count: usize| {
            let plain = comp.board.iter_mut().filter(|spot| spot.items.is_empty());
            for (spot, new) in plain.skip(skip).take(count).zip(&mut new) {
                spot.champion = new;
            }
        };
        let mut two = own.clone();
        (two.source, two.name) = (ACADEMY, "Two".into());
        two.early = vec![Kit {
            champion: own.board[0].champion,
            items: Vec::new(),
        }];
        two.tips = vec!["Tip".into()];
        change(&mut two, 0, 2);
        // Two others and another carry without items: something else.
        let mut stranger = two.clone();
        stranger.name = "Stranger".into();
        stranger.carry = stranger
            .board
            .iter()
            .find(|spot| spot.items.is_empty())
            .map(|spot| spot.champion);
        assert!(two.is_variant_of(&own) && !stranger.is_variant_of(&own));
        // Far from the first one, but close to its variant.
        let mut four = two.clone();
        four.name = "Four".into();
        change(&mut four, 2, 1);
        assert!(four.is_variant_of(&two) && !four.is_variant_of(&own));
        guide.set_comps(ACADEMY, vec![two.clone(), four]);
        assert_eq!(guide.variants(4).len(), 3);
        assert_eq!(guide.comps[4].early, two.early);
        assert!(guide.comps[0].early.is_empty());
        // A new list of the other source keeps the hints of the program.
        let mut fresh = own.clone();
        fresh.tips.clear();
        let mut hero = own.clone();
        (hero.name, hero.tier) = ("Hero".into(), SITUATIONAL.into());
        (hero.needs, hero.tips) = (Some("DA_Olaf19_HeroAugment".into()), Vec::new());
        let mut other_hero = guide.comps[0].clone();
        other_hero.name = "Other".into();
        (other_hero.needs, other_hero.tier) = (hero.needs.clone(), SITUATIONAL.into());
        let mut tab = guide.comps[1].clone();
        (tab.name, tab.family) = ("Tab".into(), Some("Family".into()));
        let mut other_tab = guide.comps[2].clone();
        (other_tab.name, other_tab.family) = ("Other tab".into(), Some("Family".into()));
        guide.set_comps(OWN, vec![fresh, hero, other_hero, tab, other_tab]);
        assert_eq!(guide.comps.len(), 7);
        let find = |name: &str| guide.comps.iter().position(|comp| comp.name == name);
        let at = guide.find(&own.key()).unwrap();
        assert_eq!(guide.comps[at].tips, own.tips);
        assert!(guide.comps[find("Hero").unwrap()].tips.is_empty());
        let same = |a: &str, b: &str| {
            let [a, b] = [a, b].map(|name| guide.lead(find(name).unwrap()));
            a == b
        };
        assert!(same("Hero", "Other") && same("Tab", "Other tab"));
        assert!(!same("Hero", &own.name) && !same("Tab", "Hero"));
        // Nothing new changes nothing.
        guide.set_comps(OWN, Vec::new());
        assert_eq!(guide.comps.len(), 7);
    }

    #[test]
    fn comps_survive_being_saved() {
        let names = Names::embedded();
        let mut guide = Guide::embedded(&names);
        guide.comps[0].core = Some("DA_KDA19_Emblem".into());
        guide.comps[1].family = Some("Jazz".into());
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
                { "apiName": "TFT19_Demonvision_InfernalIdol", "boardIndex": 17 }
            ],
              "mainChampion": { "apiName": "DA_Qiyana19", "cost": 2 },
              "earlyComp": [{ "apiName": "DA_Ekko19", "items": ["DA_HandOfJustice"], "stars": 2 }],
              "levelUpUnits": [
                { "apiName": "DA_Pyke19", "items": [], "predecessors": ["TFT_Flex_Lv10"] },
                { "apiName": "DA_Rell19", "items": [], "predecessors": ["TFT_Flex_Lv9"] }
              ],
              "maxCap": [
                { "apiName": "DA_KSante19", "items": [], "predecessors": ["DA_Leona19"] },
                { "apiName": "DA_Pyke19", "items": [], "predecessors": [] },
                { "apiName": "DA_Zeri19", "items": [], "predecessors": [] }
              ],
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
        let [idol] = &test.things[..] else {
            panic!("{:?}", test.things)
        };
        assert_eq!((&*idol.from, idol.row, idol.col), ("Rock", 2, 3));
        // Their signs are known.
        for (_, from) in THINGS {
            assert!(!names.trait_icon(from).is_empty(), "{from}");
        }
        assert_eq!(test.early[0].items, ["DA_HandOfJustice"]);
        let late = test.late.iter().map(|one| {
            let name = &*names.champions[one.champion].name;
            (name, one.level, one.instead.len())
        });
        let late: Vec<_> = late.collect();
        let expected = [
            ("Rell", Some(9), 0),
            ("Pyke", Some(10), 0),
            ("K'Sante", None, 1),
            ("Zeri", None, 0),
        ];
        assert_eq!(late, expected);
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
