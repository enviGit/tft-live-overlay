//! How comps do in Double Up. SeeMeta counts the matches of the patch and shows
//! every comp with its champions, the average place of the team and how often it
//! wins. Its comps have other names, so champions tell which of our
//! guides is meant.

use serde_json::{Value, json};

use crate::{
    bunny::{bare, plain},
    guide::{Comp, SITUATIONAL},
    names::Names,
};

pub const SITE: &str = "SeeMeta";

/// Four teams play, so this is the place of an average one.
const MIDDLE: f32 = 2.5;
/// Percent of all boards. A comp that is played this often has a place that is
/// half its own and half that of an average comp. A few lucky matches would
/// lift a rare one to the top otherwise.
const RARE: f32 = 1.0;
/// So much of both boards has to be the same.
const ALIKE: f32 = 0.65;
/// The worst place for each grade.
const GRADES: [(f32, &str); 3] = [(2.32, "S"), (2.41, "A"), (2.46, "B")];

/// A comp as it is on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Team {
    /// Who may be meant with each name. Two champions can share one.
    who: Vec<Vec<usize>>,
    place: f32,
    wins: f32,
    picks: f32,
}

/// What it means for one of our guides.
#[derive(Clone, Debug, PartialEq)]
pub struct Duo {
    /// From 1 to 4.
    pub place: f32,
    /// Percent of all matches.
    pub wins: f32,
    pub picks: f32,
    /// A letter, which counts rare comps less.
    pub tier: &'static str,
}

impl Team {
    pub fn parse(data: &Value, names: &Names) -> Option<Self> {
        let number = |key: &str| Some(data[key].as_f64()? as f32);
        let who = data["who"].as_array()?.iter().map(|ids| {
            let ids = ids.as_array().into_iter().flatten();
            ids.filter_map(|id| names.by_id(id.as_str()?)).collect()
        });
        Some(Self {
            who: who.collect(),
            place: number("place")?,
            wins: number("wins")?,
            picks: number("picks")?,
        })
    }

    pub fn save(&self, names: &Names) -> Value {
        let ids = |all: &Vec<usize>| -> Vec<String> {
            let ids = all.iter().map(|at| names.champions[*at].id.clone());
            ids.collect()
        };
        json!({
            "who": self.who.iter().map(ids).collect::<Vec<_>>(),
            "place": self.place,
            "wins": self.wins,
            "picks": self.picks,
        })
    }

    /// Which part of the bigger board is on both.
    fn alike(&self, champions: &[usize]) -> f32 {
        let is_there = |any: &&Vec<usize>| any.iter().any(|at| champions.contains(at));
        let same = self.who.iter().filter(is_there).count();
        same as f32 / self.who.len().max(champions.len()).max(1) as f32
    }

    fn tier(&self) -> &'static str {
        let place = (self.place * self.picks + MIDDLE * RARE) / (self.picks + RARE);
        let grade = GRADES.iter().find(|(worst, _)| place <= *worst);
        grade.map_or("C", |(_, letter)| letter)
    }
}

/// All comps on the page.
pub fn teams(page: &str, set: u64, names: &Names) -> Vec<Team> {
    let link = format!("/tft/set-{set}/champions/");
    // Every comp has a heading with its name.
    page.split("<h3")
        .skip(1)
        .filter_map(|html| {
            let who: Vec<Vec<usize>> = html
                .split(link.as_str())
                .skip(1)
                .filter_map(|rest| champion(rest.split_once('"')?.0, set, names))
                .collect();
            let team = Team {
                who,
                place: number(html, "Team place")?,
                wins: number(html, "Team win")?,
                picks: number(html, "Pick rate")?,
            };
            (team.who.len() > 3).then_some(team)
        })
        .collect()
}

/// Who a link to "TwistedFate" may be about.
fn champion(name: &str, set: u64, names: &Names) -> Option<Vec<usize>> {
    let wanted = bare(name, set);
    if wanted.is_empty() {
        return None;
    }
    let known = || names.champions.iter().map(|one| bare(&one.id, set));
    if let Some(at) = known().position(|name| name == wanted) {
        return Some(vec![at]);
    }
    let longer = known().enumerate();
    let longer = longer.filter(|(_, name)| name.starts_with(&wanted));
    let found: Vec<usize> = longer.map(|(at, _)| at).collect();
    (!found.is_empty()).then_some(found)
}

/// The number in the element after a label.
fn number(html: &str, label: &str) -> Option<f32> {
    let (_, rest) = html.split_once(label)?;
    let (_, rest) = rest.split_once("</span>")?;
    let text = plain(rest.split_once("</span")?.0);
    text.trim_end_matches('%').trim().parse().ok()
}

/// How a guide does in Double Up: like the comp on the page that it has most in
/// common with. None when there is no such comp, and for one that needs a certain
/// augment: the numbers belong to those who play it without.
pub fn grade(teams: &[Team], comp: &Comp) -> Option<Duo> {
    if comp.tier == SITUATIONAL {
        return None;
    }
    let champions = comp.champions();
    let has_carry = |team: &&Team| {
        comp.carry
            .is_none_or(|carry| team.who.iter().flatten().any(|at| *at == carry))
    };
    let close = teams.iter().filter(has_carry);
    let close = close.map(|team| (team.alike(&champions), team));
    let (_, team) = close
        .filter(|(alike, _)| *alike >= ALIKE)
        .max_by(|(a, one), (b, other)| a.total_cmp(b).then(one.picks.total_cmp(&other.picks)))?;
    Some(Duo {
        place: team.place,
        wins: team.wins,
        picks: team.picks,
        tier: team.tier(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::Spot;

    fn page(name: &str, champions: &[String], numbers: [&str; 3]) -> String {
        let one = |path: &String| format!("<a href=\"/en/tft/{path}\"><img alt></a>");
        let champions: String = champions.iter().map(one).collect();
        let labels = ["Team place", "Team win", "Pick rate"].iter().zip(numbers);
        let numbers = labels.map(|(label, number)| {
            format!("<span><span class=\"a\">{label}</span><span ct=\"b\">{number}</span></span>")
        });
        let numbers: String = numbers.collect();
        format!("<h3 class=\"c\">{name}</h3><div>{champions}</div><div>{numbers}</div>")
    }

    #[test]
    fn a_guide_gets_the_numbers_of_the_same_board() {
        let names = Names::embedded();
        let now = |name: &str| format!("set-19/champions/{name}");
        let text = page(
            "Akali &amp; friends",
            &["Akali", "Vi", "Jax", "Ahri"].map(now),
            ["2.20", "33.4%", "9.0"],
        );
        let rare = page(
            "Lucky",
            &["Kayle", "Jax", "Ahri", "Vi"].map(now),
            ["1.50", "80%", "0.1"],
        );
        let old = page(
            "Old",
            &["set-18/champions/Ahri"; 4].map(String::from),
            ["2.0", "1%", "1.0"],
        );
        let whole = format!("<h2>x</h2>{text}{rare}{old}<h3>End</h3>");
        let found = teams(&whole, 19, &names);
        assert_eq!(found.len(), 2);
        // Both forms of Akali, but not Viego for Vi.
        assert_eq!((found[0].who[0].len(), found[0].who[1].len()), (2, 1));
        let numbers = (found[0].place, found[0].wins, found[0].picks);
        assert_eq!(numbers, (2.2, 33.4, 9.0));
        assert_eq!((found[0].tier(), found[1].tier()), ("S", "A"));
        let kept = found[0].save(&names);
        assert_eq!(Team::parse(&kept, &names), Some(found[0].clone()));

        let at = |id: &str| names.by_id(id).unwrap();
        let spot = |id: &str| Spot {
            champion: at(id),
            row: 0,
            col: 0,
            stars: None,
            items: Vec::new(),
        };
        let mut comp = Comp {
            board: vec![spot("DA_AkaliKDA19"), spot("DA_Jax19"), spot("DA_19_Ahri")],
            carry: Some(at("DA_AkaliKDA19")),
            ..Comp::default()
        };
        assert_eq!(grade(&found, &comp).unwrap().place, 2.2);
        // Without the carry it is another comp, whatever else is the same.
        comp.carry = Some(at("DA_Viego19"));
        assert_eq!(grade(&found, &comp), None);
        comp.carry = None;
        comp.tier = SITUATIONAL.into();
        assert_eq!(grade(&found, &comp), None);
        comp.tier.clear();
        comp.board.truncate(1);
        assert_eq!(grade(&found, &comp), None);
    }
}
