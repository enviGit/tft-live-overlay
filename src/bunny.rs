//! Comps from the page of BunnyMuffins. It is made for readers, but every board
//! on it links to a team builder, and the link holds the whole board: "3." and
//! then JSON, compressed and written in base64. Boards, tiers, levelling plans
//! and augments are read, the text of the guides is not.

use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;
use serde_json::Value;

use crate::{
    guide::{COLUMNS, Comp, OWN, ROWS, SITUATIONAL, Spot, Thing, place},
    names::Names,
};

const BOARD: &str = "team-builder?board=";
/// The class of the buttons that switch between the boards of a comp.
const TAB: &str = "gb-tabs__button";
/// A board takes less than one kilobyte.
const MAX_BOARD: usize = 64 * 1024;

struct Heading {
    /// It starts a tier, not a comp.
    is_tier: bool,
    text: String,
    start: usize,
    end: usize,
}

/// All comps of a set on the page, the best tier first.
pub fn comps(page: &str, set: u64, names: &Names) -> Vec<Comp> {
    let heads = headings(page);
    let mut tier = None;
    let mut comps: Vec<Comp> = Vec::new();
    for (at, head) in heads.iter().enumerate() {
        if head.is_tier {
            tier = tier_of(&head.text);
            continue;
        }
        let Some(tier) = tier else {
            continue;
        };
        let end = heads.get(at + 1).map_or(page.len(), |next| next.start);
        for comp in section(&page[head.end..end], &head.text, tier, set, names) {
            // The page repeats some of them.
            if comps.iter().all(|known| known.name != comp.name) {
                comps.push(comp);
            }
        }
    }
    comps.sort_by_key(place);
    comps
}

/// Everything between two headings: a comp and its variants.
fn section(html: &str, title: &str, tier: &str, set: u64, names: &Names) -> Vec<Comp> {
    let title = if tier == SITUATIONAL {
        let short = title.strip_suffix(" Augment").unwrap_or(title);
        short.strip_suffix(" Hero").unwrap_or(short)
    } else {
        title
    };
    let codes: Vec<&str> = html.split(BOARD).skip(1).map(word).collect();
    let tabs: Vec<String> = html
        .split(TAB)
        .skip(1)
        // Their frame has a class that starts the same way.
        .filter(|rest| !rest.starts_with('s'))
        .map(|rest| inner(rest, "</button"))
        .collect();
    let tempo = html
        .split_once("<summary")
        .and_then(|(_, rest)| tempo_of(&inner(rest, "</summary")));
    // The link to the statistics names those that the comp is about.
    let about: Vec<usize> = html
        .split("CHAMPION")
        .skip(1)
        .filter_map(|rest| {
            let rest = rest.strip_prefix("*ID:");
            names.by_id(word(rest?))
        })
        .collect();
    let boards = codes.iter().enumerate().filter_map(|(at, code)| {
        let data = board(code).filter(|data| data[0].as_u64() == Some(set))?;
        let label = tabs.get(at).map_or("", String::as_str);
        let name = match (codes.len(), label) {
            (1, _) | (_, "Standard") => title.to_owned(),
            (_, "") if at == 0 => title.to_owned(),
            (_, "") => format!("{title} ({})", at + 1),
            _ => format!("{title} ({label})"),
        };
        let mut comp = Comp {
            name,
            tier: tier.to_owned(),
            source: OWN,
            family: Some(title.to_owned()),
            tempo: tempo.clone(),
            ..read(&data, set, names)
        };
        comp.carry = carry(&comp, &about, names);
        if tier == SITUATIONAL {
            let id = comp.carry.map(|at| &names.champions[at].id);
            comp.needs = id.map(|id| format!("{id}_HeroAugment"));
        }
        (!comp.board.is_empty()).then_some(comp)
    });
    boards.collect()
}

/// What a link holds: the set, everybody with a place and items, an emblem of
/// the team builder, and augments of each rarity.
fn read(data: &Value, set: u64, names: &Names) -> Comp {
    let mut comp = Comp::default();
    let mut taken = Vec::new();
    for unit in data[1].as_array().into_iter().flatten() {
        let (Some(code), Some(place)) = (unit[0].as_str(), unit[1].as_u64()) else {
            continue;
        };
        // Places count from 1. The last two bits are about the stars.
        let Some(at) = (place as usize / 4).checked_sub(1) else {
            continue;
        };
        if at >= ROWS * COLUMNS || taken.contains(&at) {
            continue;
        }
        if let Some(champion) = champion(code, set, names) {
            // Items that matter most are in a list of their own.
            let items = unit.as_array().into_iter().flatten().skip(2);
            let items = items.filter_map(|item| item.as_str().or_else(|| item[0].as_str()));
            comp.board.push(Spot {
                champion,
                row: at / COLUMNS,
                col: at % COLUMNS,
                stars: (place % 4 == 1).then_some(3),
                items: items.map(|item| id_of(item, set)).collect(),
            });
        } else if let Some(thing) = Thing::of(code, at) {
            comp.things.push(thing);
        } else {
            continue;
        }
        taken.push(at);
    }
    let mut worn = comp.board.iter().flat_map(|spot| &spot.items);
    comp.core = worn.find(|item| names.trait_of(item).is_some()).cloned();
    let augments = data[3].as_array().into_iter().flatten();
    let augments = augments.flat_map(|rarity| rarity.as_array().into_iter().flatten());
    comp.augments = augments
        .filter_map(|one| Some(id_of(one.as_str()?, set)))
        .collect();
    comp
}

/// The champion that everything is built around: one that the page asks the
/// statistics for, and rather somebody with items than a tank.
fn carry(comp: &Comp, about: &[usize], names: &Names) -> Option<usize> {
    let mut worn: Vec<&Spot> = comp.board.iter().collect();
    worn.sort_by_key(|spot| std::cmp::Reverse(spot.items.len()));
    let worn: Vec<usize> = worn.iter().map(|spot| spot.champion).collect();
    let about: Vec<usize> = about
        .iter()
        .copied()
        .filter(|at| worn.contains(at))
        .collect();
    if comp.tier == SITUATIONAL && !about.is_empty() {
        return about.first().copied();
    }
    let strikes = |at: &&usize| names.toughness(**at) < 2;
    let leads = |at: &&usize| strikes(at) && comp.is_geared(**at);
    let found = about.iter().find(leads);
    let found = found.or_else(|| about.iter().find(strikes));
    let found = found.or_else(|| worn.iter().find(leads));
    found.or(about.first()).or(worn.first()).copied()
}

fn champion(code: &str, set: u64, names: &Names) -> Option<usize> {
    let id = id_of(code, set);
    names.by_id(&id).or_else(|| {
        let wanted = bare(&id, set);
        let mut all = names.champions.iter();
        all.position(|one| bare(&one.id, set) == wanted)
    })
}

/// The game's own id. The page has a digit for how it starts.
fn id_of(code: &str, set: u64) -> String {
    match code.split_at_checked(1) {
        Some(("3", rest)) => format!("DA_{set}_{rest}"),
        Some(("4", rest)) => format!("DA_{rest}"),
        _ => code.to_owned(),
    }
}

/// An id without what the two write differently: "DA_Ahri19" on the page is
/// "DA_19_Ahri" in the game.
pub fn bare(id: &str, set: u64) -> String {
    let id = id.replace("DA_", "").replace(&set.to_string(), "");
    let letters = id.chars().filter(char::is_ascii_alphabetic);
    letters.map(|letter| letter.to_ascii_lowercase()).collect()
}

fn tier_of(heading: &str) -> Option<&'static str> {
    let (first, rest) = heading.split_once(' ')?;
    let known = ["S", "A", "B", "C", "D"];
    match first {
        _ if !rest.starts_with("Tier") => None,
        "Special" => Some(SITUATIONAL),
        _ => known.into_iter().find(|tier| *tier == first),
    }
}

/// "2 Cost Reroll" or "Fast 8/9".
fn tempo_of(text: &str) -> Option<String> {
    let first = text.chars().next()?;
    match first {
        '1'..='3' if text.contains("Cost") => Some(format!("reroll{first}")),
        _ => text.starts_with("Fast").then(|| "fast".into()),
    }
}

fn headings(page: &str) -> Vec<Heading> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = page[from..].find("<h") {
        let start = from + at;
        from = start + 2;
        let is_tier = match page.as_bytes().get(from) {
            Some(b'2') => true,
            Some(b'3') => false,
            _ => continue,
        };
        let Some(length) = page[from..].find("</h") else {
            break;
        };
        found.push(Heading {
            is_tier,
            text: inner(&page[from..], "</h"),
            start,
            end: from + length,
        });
        from += length;
    }
    found
}

/// The letters, digits and signs that an id or a board is made of.
fn word(text: &str) -> &str {
    let ends = |letter: char| !letter.is_ascii_alphanumeric() && !"._-".contains(letter);
    &text[..text.find(ends).unwrap_or(text.len())]
}

/// The text of an element, from inside its first tag.
fn inner(html: &str, end: &str) -> String {
    let html = html.split_once(end).map_or("", |(before, _)| before);
    plain(html.split_once('>').map_or("", |(_, text)| text))
}

/// Text without tags, with plain quotes and single spaces.
pub fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(at) = rest.find(['<', '&']) {
        text += &rest[..at];
        rest = &rest[at..];
        if rest.starts_with('<') {
            rest = rest.split_once('>').map_or("", |(_, after)| after);
            continue;
        }
        let sign = rest[1..].split_once(';');
        let sign = sign.and_then(|(name, after)| Some((entity(name)?, after)));
        let (letter, after) = sign.unwrap_or(('&', &rest[1..]));
        text.push(letter);
        rest = after;
    }
    text += rest;
    let text = text.replace(['\u{2018}', '\u{2019}'], "'");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn entity(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let hex = number.strip_prefix(['x', 'X']);
        let number = match hex {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        };
        return char::from_u32(number.ok()?);
    }
    Some(match name {
        "amp" => '&',
        "nbsp" => ' ',
        "quot" => '"',
        "apos" | "lsquo" | "rsquo" => '\'',
        _ => return None,
    })
}

fn board(code: &str) -> Option<Value> {
    let packed = base64(code.strip_prefix("3.")?)?;
    let raw = decompress_to_vec_zlib_with_limit(&packed, MAX_BOARD).ok()?;
    serde_json::from_slice(&raw).ok()
}

/// The kind of base64 that addresses use.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut held, mut bits) = (0_u32, 0);
    for letter in text.bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        held = (held << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [19,[["4Qiyana19",5,["4Deathblade"],"4EdgeOfNight","4HandOfJustice"],
    /// ["4Leona19",19],["4Ahri19",92,"4KDA19_Emblem"],["5Set19_InfernalIdol",60],
    /// ["4Nobody19",64],["4Ekko19",400]],"",[["4PandorasBench"],["3PyramidScheme"]]]
    const REROLL: &str = "3.eNoljsEOgyAQBf-FMwdp1YSjjSa1bdTGoyENyipEhQTpwb8v0ONs3mxmIBQPA0rf6uSaE4pwhj2WwJ0cNy4AMYzSSizQzo1apEMe71yLdn58D6emMPDCC8xfJzRyIa0KSC9-_ywLQj_VPm6wx3nWg_OXWs9gNd9qYTaE8ySajRmNOIObp_FQrasJmCYJ8zEo9nY-wVh-3EBPMv68dqfluxL9JGH3VYz9AFD8QmE";
    /// [19,[["4SeraphineIndie19",89,"4BlueBuff","4VoidStaff"],["4Nasus19",12]]]
    const OTHER: &str = "3.eNqLNrTUiY5WMglOLUosyMjMS_XMS8lMNbRU0rGw1FEyccopTXUqTUtTArLD8jNTgksSgZxYHaAOv8Ti0mKQQkOj2NhYACr1Ff4";
    /// [19,[["4Zac19",16,"4WarmogsArmor","4Crownguard","4SpiritVisage"],
    /// ["4Olaf19",61,"4Deathblade"]]]
    const HERO: &str = "3.eNqLNrTUiY5WMolKTDa0VNIxNNNRMglPLMrNTy92BJJFSkC-c1F-eV56aWJRCogXXJBZlFkSllmcmJ6qFKsD1Oufk5gG0mxmCJR2SU0syUjKSUwBSsbGAgBmnx1y";
    /// [18,[["4Zac19",16]]]
    const OLD: &str = "3.eNqLNrTQiY5WMolKTDa0VNIxNIuNjQUANucFUQ";

    fn link(code: &str) -> String {
        format!("<a href=\"https://teamfight.lol/team-builder?board={code}\" rel=\"x\"><img></a>")
    }

    fn page() -> String {
        let stats = |id: &str| {
            format!("<a href=\"https://x/explorer?filters=CHAMPION*ID:{id}%2BST:3&amp;t=1\">")
        };
        let tabs = "<div class=\"gb-tabs__buttons\"><button class=\"x gb-tabs__button\">Standard\
            </button><button class=\"gb-tabs__button\"><b>Seraphine</b></button></div>";
        [
            "<header><h1>Comps</h1></header><h2 id=\"x\">Meta Summary</h2><h3>Nothing</h3>",
            &link(REROLL),
            "<h2 class=\"y\" id=\"a\">A Tier: Solid &amp; good</h2>",
            "<h3 id=\"q\">Qiyana&#8217;s <i>Reroll</i>&nbsp;Comp</h3>",
            tabs,
            &link(REROLL),
            &link(OTHER),
            "<summary>2 Cost Reroll</summary>",
            &stats("DA_Leona19"),
            &stats("DA_Qiyana19"),
            "<h3>Last Set</h3>",
            &link(OLD),
            "<h3>Broken</h3>",
            &link("3.AAAA"),
            &link("4.x"),
            "<h2>S Tier: Best</h2><h3>Seraphine</h3><summary>Fast 8/9</summary>",
            &link(OTHER),
            "<h3>Seraphine</h3>",
            &link(OTHER),
            "<h2>Special Tier: These</h2><h3>Axe Crescendo Olaf Hero Augment</h3>",
            &link(HERO),
            &stats("DA_Olaf19"),
            "<h2>FAQ</h2><h3>Why?</h3>",
            &link(HERO),
        ]
        .concat()
    }

    #[test]
    fn the_page_is_understood() {
        let names = Names::embedded();
        let comps = comps(&page(), 19, &names);
        let known: Vec<_> = comps.iter().map(|one| (&*one.name, &*one.tier)).collect();
        let expected = [
            ("Seraphine", "S"),
            ("Qiyana's Reroll Comp", "A"),
            ("Qiyana's Reroll Comp (Seraphine)", "A"),
            ("Axe Crescendo Olaf", "X"),
        ];
        assert_eq!(known, expected);
        let at = |id: &str| names.by_id(id).unwrap();
        let [fast, reroll, variant, hero] = &comps[..] else {
            panic!("{known:?}")
        };
        let places = reroll.board.iter().map(|spot| {
            let id = &*names.champions[spot.champion].id;
            (id, spot.row, spot.col, spot.stars)
        });
        let expected = [
            ("DA_Qiyana19", 0, 0, Some(3)),
            ("DA_Leona19", 0, 3, None),
            ("DA_19_Ahri", 3, 1, None),
        ];
        assert_eq!(places.collect::<Vec<_>>(), expected);
        let items = ["DA_Deathblade", "DA_EdgeOfNight", "DA_HandOfJustice"];
        assert_eq!(reroll.board[0].items, items);
        assert_eq!(reroll.core.as_deref(), Some("DA_KDA19_Emblem"));
        assert_eq!(reroll.tempo.as_deref(), Some("reroll2"));
        assert_eq!(reroll.augments, ["DA_PandorasBench", "DA_19_PyramidScheme"]);
        // Leona is a tank.
        assert_eq!(reroll.carry, Some(at("DA_Qiyana19")));
        let idol = &reroll.things[0];
        assert_eq!((&*idol.from, idol.row, idol.col), ("Rock", 2, 0));
        assert_eq!(variant.family, reroll.family);
        assert_eq!(variant.carry, Some(at("DA_Seraphine19_Indie")));
        assert_eq!((fast.tempo.as_deref(), &fast.needs), (Some("fast"), &None));
        // Zac has more items, but the comp is about Olaf.
        assert_eq!(hero.carry, Some(at("DA_Olaf19")));
        assert_eq!(hero.needs.as_deref(), Some("DA_Olaf19_HeroAugment"));
    }

    #[test]
    fn another_page_has_no_comps() {
        let names = Names::embedded();
        assert!(comps("<title>Just a moment...</title><h2", 19, &names).is_empty());
        assert!(comps("", 19, &names).is_empty());
        assert!(comps(&page(), 20, &names).is_empty());
    }

    #[test]
    fn text_loses_its_tags() {
        assert_eq!(
            plain("K&#x2019;Sante &amp;&nbsp; <b>Kai</b> & co"),
            "K'Sante & Kai & co"
        );
        assert_eq!(plain("a <b"), "a");
        assert_eq!(base64("SGk_-w"), Some(vec![0x48, 0x69, 0x3f, 0xfb]));
        assert_eq!(base64("a+"), None);
    }
}
