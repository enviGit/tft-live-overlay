//! What tactics.tools counts in the matches of everybody: how a champion does
//! with each artifact and radiant item, and what single players like to play.
//! Its pages hold their data as JSON for their own scripts, so nothing has to be
//! picked out of the text.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::{client::RiotId, names::Names};

const HOME: &str = "https://tactics.tools";
/// Matches that a number needs to count half. Rare ones are mostly luck.
const RARE: f32 = 1000.0;
/// An item that makes this little difference is as good as any other.
const USEFUL: f32 = 0.05;
const HARMFUL: f32 = -0.05;
/// Matches with a known board, before somebody is said to like anything.
const ENOUGH: usize = 4;
/// Ranked, normal and Double Up. Tocker's Trials and events are played
/// differently.
const QUEUES: [u64; 3] = [1090, 1100, DOUBLE_UP];
const DOUBLE_UP: u64 = 1160;
/// A board with fewer champions of this set is from another one.
const KNOWN: usize = 4;

/// How a champion does with an item next to the same champion with others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Record {
    pub matches: u32,
    /// So many places better at the end, on average.
    pub better: f32,
}

/// The items that a champion was seen with, by id.
pub type Kit = BTreeMap<String, Record>;

impl Record {
    /// The same, but a few matches say less than many.
    pub fn sure(self) -> f32 {
        let matches = self.matches as f32;
        self.better * matches / (matches + RARE)
    }

    pub fn is_useful(self) -> bool {
        self.sure() >= USEFUL
    }

    pub fn is_harmful(self) -> bool {
        self.sure() <= HARMFUL
    }
}

/// The data that a page was made from.
fn data(page: &str) -> Option<Value> {
    let (_, rest) = page.split_once("id=\"__NEXT_DATA__\"")?;
    let (_, rest) = rest.split_once('>')?;
    let (text, _) = rest.split_once("</script>")?;
    let mut data: Value = serde_json::from_str(text).ok()?;
    Some(data.pointer_mut("/props/pageProps")?.take())
}

pub fn champion_page(id: &str) -> String {
    format!("{HOME}/units/{}", id.to_lowercase())
}

/// How a champion does with artifacts and radiant items, from its page. The
/// others are in the guides.
pub fn worn(page: &str, champion: &str) -> Option<Kit> {
    let data = data(page)?;
    // The site writes some names in its own way, such as KaiSa.
    let shown = data["unitId"].as_str()?;
    if !shown.eq_ignore_ascii_case(champion) {
        return None;
    }
    let items = data["unitData"]["items"].as_array()?.iter();
    let special = |id: &str| id.contains("Artifact") || id.contains("Radiant");
    let items = items.filter_map(|one| {
        let id = one["items"].as_str().filter(|id| special(id))?;
        let worn = Record {
            matches: one["count"].as_u64()?.try_into().ok()?,
            // A lower place is a better one.
            better: -one["adjDelta"].as_f64()? as f32,
        };
        Some((id.to_owned(), worn))
    });
    Some(items.collect())
}

pub fn save(kit: &Kit) -> Value {
    let all = kit.iter();
    all.map(|(id, worn)| (id.clone(), json!([worn.matches, worn.better])))
        .collect()
}

pub fn parse(kept: &Value) -> Kit {
    let all = kept.as_object().into_iter().flatten();
    all.filter_map(|(id, worn)| {
        let worn = Record {
            matches: worn[0].as_u64()?.try_into().ok()?,
            better: worn[1].as_f64()? as f32,
        };
        Some((id.clone(), worn))
    })
    .collect()
}

/// Where somebody plays, as the site writes it, for the player, and as Riot's
/// own programs write it.
pub struct Region {
    pub slug: &'static str,
    pub name: &'static str,
    riot: &'static [&'static str],
}

const fn region(slug: &'static str, name: &'static str, riot: &'static [&'static str]) -> Region {
    Region { slug, name, riot }
}

pub static REGIONS: [Region; 17] = [
    region("euw", "EUW", &["EUW1"]),
    region("eune", "EUNE", &["EUN1"]),
    region("na", "NA", &["NA1"]),
    region("br", "BR", &["BR1"]),
    region("jp", "JP", &["JP1"]),
    region("kr", "KR", &[]),
    region("lan", "LAN", &["LA1"]),
    region("las", "LAS", &["LA2"]),
    region("me", "ME", &["ME1"]),
    region("oce", "OCE", &["OC1"]),
    region("ph", "PH", &["PH2"]),
    region("ru", "RU", &[]),
    region("sg", "SEA", &["SG", "SG2"]),
    region("th", "TH", &["TH2"]),
    region("tr", "TR", &["TR1"]),
    region("tw", "TW", &["TW2"]),
    region("vn", "VN", &["VN2"]),
];

impl Region {
    /// The region with this name, however it is written.
    pub fn find(text: &str) -> Option<&'static Self> {
        let same = |other: &str| other.eq_ignore_ascii_case(text);
        let mut all = REGIONS.iter();
        all.find(|one| same(one.slug) || same(one.name) || one.riot.iter().any(|name| same(name)))
    }
}

/// The address of a player's public page.
pub fn player_page(region: &str, who: &RiotId) -> String {
    let (name, tag) = (encoded(&who.name), encoded(&who.tag));
    format!("{HOME}/player/{region}/{name}/{tag}")
}

/// Text as it stands in an address.
fn encoded(text: &str) -> String {
    let mut found = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            found.push(byte.into());
        } else {
            found += &format!("%{byte:02X}");
        }
    }
    found
}

/// What the site knows about a player. Kept only while the program runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    /// Such as "Diamond II", with the points.
    pub rank: Option<(String, u64)>,
    /// Matches of this set and the average place in them.
    pub games: Option<(u64, f32)>,
    /// The last matches of this set, the newest first.
    pub boards: Vec<Past>,
}

/// One of the last matches of somebody.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Past {
    pub champions: Vec<usize>,
    pub carry: Option<usize>,
    /// None in Double Up, where two share a place.
    pub place: Option<u8>,
}

impl Profile {
    /// Reads a player's page.
    pub fn read(page: &str, names: &Names) -> Option<Self> {
        let data = data(page)?;
        let data = &data["initialData"];
        let info = data["playerInfo"].as_object()?;
        let league = info.get("rankedLeague").unwrap_or(&Value::Null);
        let rank = league[0].as_str().zip(league[1].as_u64());
        let matches = data["matches"].as_array().into_iter().flatten();
        let matches = matches.filter(|one| {
            let queue = one["queueId"].as_u64();
            queue.is_some_and(|queue| QUEUES.contains(&queue))
        });
        let boards = matches.map(|one| Past::read(one, names));
        let boards: Vec<_> = boards.filter(|one| one.champions.len() >= KNOWN).collect();
        let season = &data["seasonStats"];
        let games = season["games"].as_u64().filter(|games| *games > 0);
        let games = games.zip(season["avgPlace"].as_f64());
        Some(Self {
            rank: rank.map(|(name, points)| (rank_name(name), points)),
            // The numbers may still be those of the set before.
            games: games
                .filter(|_| !boards.is_empty())
                .map(|(games, place)| (games, place as f32)),
            boards,
        })
    }

    /// Everybody who carried, with the number of boards, the most frequent first.
    pub fn carries(&self) -> Vec<(usize, usize)> {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for carry in self.boards.iter().filter_map(|one| one.carry) {
            *counts.entry(carry).or_default() += 1;
        }
        let mut all: Vec<_> = counts.into_iter().collect();
        all.sort_by_key(|(at, count)| (std::cmp::Reverse(*count), *at));
        all
    }

    /// Somebody who plays the same thing in more than half of the matches.
    pub fn one_trick(&self) -> Option<usize> {
        let (carry, count) = *self.carries().first()?;
        let boards = self.boards.len();
        (boards >= ENOUGH && 2 * count > boards).then_some(carry)
    }

    /// The average place with a champion as the carry.
    pub fn place_with(&self, champion: usize) -> Option<f32> {
        let same = self.boards.iter().filter(|one| one.carry == Some(champion));
        let places: Vec<f32> = same.filter_map(|one| one.place.map(f32::from)).collect();
        (!places.is_empty()).then(|| places.iter().sum::<f32>() / places.len() as f32)
    }

    /// Whether a champion is on almost every other board.
    pub fn likes(&self, champion: usize) -> bool {
        let has = |one: &&Past| one.champions.contains(&champion);
        let count = self.boards.iter().filter(has).count();
        self.boards.len() >= ENOUGH && 5 * count >= 2 * self.boards.len()
    }

    /// Whether the carries are about attack or about magic. None for both.
    pub fn damage(&self, names: &Names) -> Option<Damage> {
        let carries = self.carries().into_iter();
        Damage::of(carries.map(|(at, count)| (at, count as u32)), names)
    }
}

/// "GRANDMASTER I" is "Grandmaster", as only one step exists there.
fn rank_name(name: &str) -> String {
    let (tier, step) = name.split_once(' ').unwrap_or((name, ""));
    let mut letters = tier.chars();
    let first = letters.next().into_iter();
    let tier: String = first.chain(letters.flat_map(char::to_lowercase)).collect();
    match &*tier {
        "Master" | "Grandmaster" | "Challenger" => tier,
        _ if step.is_empty() => tier,
        _ => format!("{tier} {step}"),
    }
}

impl Past {
    fn read(one: &Value, names: &Names) -> Self {
        let units = one["info"]["units"].as_array().into_iter().flatten();
        let units = units.filter_map(|unit| {
            let champion = names.by_id(unit["id"].as_str()?)?;
            let items = unit["items2"].as_array().map_or(0, Vec::len);
            Some((champion, items, unit["tier"].as_u64().unwrap_or(1)))
        });
        let units: Vec<_> = units.collect();
        let carry = carry(&units, names);
        let mut champions: Vec<usize> = units.into_iter().map(|(at, ..)| at).collect();
        champions.sort_unstable();
        champions.dedup();
        let place = one["info"]["placement"].as_u64();
        let place = place.filter(|_| one["queueId"] != DOUBLE_UP);
        let place = place.and_then(|place| u8::try_from(place).ok());
        Self {
            champions,
            carry,
            place: place.filter(|place| (1..=8).contains(place)),
        }
    }
}

/// The champion with the most items that does not only take damage. Each comes
/// with the number of its items and its stars.
pub fn carry(units: &[(usize, usize, u64)], names: &Names) -> Option<usize> {
    let carries = units.iter().filter(|(at, items, _)| {
        let strikes = names.damage(*at).into_iter().max() == Some(2);
        *items > 1 && strikes && names.toughness(*at) < 2
    });
    let carry = carries.max_by_key(|(at, items, stars)| (*items, *stars, names.price(*at)));
    carry.map(|(at, ..)| *at)
}

/// What most of the damage comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Damage {
    Attack,
    Magic,
}

impl Damage {
    /// Of several champions, each with its weight. None when it is mixed.
    pub fn of(champions: impl Iterator<Item = (usize, u32)>, names: &Names) -> Option<Self> {
        let (mut attack, mut magic) = (0, 0);
        for (champion, weight) in champions {
            let [first, second] = names.damage(champion).map(u32::from);
            attack += weight * first;
            magic += weight * second;
        }
        if attack > 2 * magic {
            Some(Self::Attack)
        } else if magic > 2 * attack {
            Some(Self::Magic)
        } else {
            None
        }
    }

    /// As players write it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Attack => "AD",
            Self::Magic => "AP",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(props: &Value) -> String {
        let data = json!({ "props": { "pageProps": props } });
        format!("<html><script id=\"__NEXT_DATA__\" type=\"a\">{data}</script></html>")
    }

    #[test]
    fn items_help_or_harm_a_champion() {
        let one = |id: &str, count: u32, delta: f32| json!({ "items": id, "count": count, "adjDelta": delta });
        let text = page(&json!({
            "unitId": "DA_Jax19",
            "unitData": { "items": [
                one("DA_TitansResolve", 200_000, -0.26),
                one("DA_Artifact_Dawncore", 10_000, -0.36),
                one("DA_Artifact_HellfireHatchet", 700, 0.35),
                one("DA_BloodthirsterRadiant", 20, -0.9),
            ] },
        }));
        assert_eq!(worn(&text, "DA_19_Ahri"), None);
        assert_eq!(worn("<html></html>", "DA_Jax19"), None);
        let kit = worn(&text, "DA_Jax19").unwrap();
        // Everybody can build the first one, and the guides know it.
        assert_eq!(kit.len(), 3);
        assert!(kit["DA_Artifact_Dawncore"].is_useful());
        assert!(kit["DA_Artifact_HellfireHatchet"].is_harmful());
        // Twenty matches prove nothing.
        assert!(!kit["DA_BloodthirsterRadiant"].is_useful());
        assert_eq!(parse(&save(&kit)), kit);
        assert_eq!(
            champion_page("DA_Jax19"),
            "https://tactics.tools/units/da_jax19"
        );
    }

    #[test]
    fn names_may_be_written_in_another_way() {
        let text = page(&json!({
            "unitId": "DA_KaiSa19",
            "unitData": { "items": [
                { "items": "DA_Artifact_TitanicHydra", "count": 14_000, "adjDelta": -0.56 },
            ] },
        }));
        assert_eq!(worn(&text, "DA_Kaisa19").unwrap().len(), 1);
        let names = Names::embedded();
        assert!(names.by_id("DA_KaiSa19").is_some());
        assert_eq!(names.by_id("DA_KaiSa19"), names.by_id("DA_Kaisa19"));
    }

    #[test]
    fn a_profile_tells_what_somebody_likes() {
        let names = Names::embedded();
        let place_of = |carry: &str| if carry == "DA_Ashe19" { 7 } else { 2 };
        let game = |queue: u64, carry: &str| {
            let unit =
                |id: &str, items: usize| json!({ "id": id, "tier": 2, "items2": vec!["x"; items] });
            json!({ "queueId": queue, "info": { "placement": place_of(carry), "units": [
                unit(carry, 3), unit("DA_Alistar19", 3), unit("DA_Amumu19", 0), unit("DA_19_Ahri", 0),
            ] } })
        };
        let games = [
            game(1100, "DA_Aphelios19"),
            game(1100, "DA_Aphelios19"),
            game(1160, "DA_Aphelios19"),
            game(1090, "DA_Ashe19"),
            // Another mode and another set.
            game(1220, "DA_Ashe19"),
            json!({ "queueId": 1100, "info": { "units": [{ "id": "DA_18_Ornn" }] } }),
        ];
        let text = page(&json!({ "initialData": {
            "playerInfo": { "rankedLeague": ["DIAMOND II", 45] },
            "seasonStats": { "games": 120, "avgPlace": 4.1 },
            "matches": games,
        } }));
        let found = Profile::read(&text, &names).unwrap();
        assert_eq!(found.rank, Some(("Diamond II".into(), 45)));
        assert_eq!(found.games, Some((120, 4.1)));
        let places: Vec<Option<u8>> = found.boards.iter().map(|one| one.place).collect();
        // Two share a place in Double Up.
        assert_eq!(places, [Some(2), Some(2), None, Some(7)]);
        let at = |id: &str| names.by_id(id).unwrap();
        assert_eq!(found.carries()[0], (at("DA_Aphelios19"), 3));
        assert_eq!(found.one_trick(), Some(at("DA_Aphelios19")));
        assert_eq!(found.place_with(at("DA_Aphelios19")), Some(2.0));
        assert_eq!(found.place_with(at("DA_Alistar19")), None);
        assert_eq!(found.damage(&names), Some(Damage::Attack));
        assert!(found.likes(at("DA_Alistar19")) && !found.likes(at("DA_Ashe19")));
        // Nothing of this set, so the numbers are old as well.
        let text = page(&json!({ "initialData": {
            "playerInfo": { "rankedLeague": null },
            "seasonStats": { "games": 9, "avgPlace": 4.2 },
            "matches": [],
        } }));
        assert_eq!(Profile::read(&text, &names), Some(Profile::default()));
        assert_eq!(
            Profile::read(&page(&json!({ "initialData": null })), &names),
            None
        );
        assert_eq!(rank_name("GRANDMASTER I"), "Grandmaster");
    }

    #[test]
    fn addresses_and_regions_are_written_right() {
        let who = RiotId {
            name: "A b/\u{142}".into(),
            tag: "EUW".into(),
        };
        let region = Region::find("EUW1").unwrap();
        let address = player_page(region.slug, &who);
        assert_eq!(
            address,
            "https://tactics.tools/player/euw/A%20b%2F%C5%82/EUW"
        );
        assert_eq!(Region::find("eun1").unwrap().name, "EUNE");
        assert_eq!(Region::find("LA2").unwrap().slug, "las");
        assert!(Region::find("moon").is_none());
    }
}
