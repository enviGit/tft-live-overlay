//! The other players: how strong they are next to the own board and which
//! champions they take out of the shared pool. The client's file has the
//! boards of the last combat. It does not tell who comes next.

use std::collections::BTreeSet;

use crate::{
    advice::copies_for,
    board::traits,
    client::{PLACES, Player, Unit},
    guide::{Comp, Guide},
    names::Names,
    screen::Round,
    stats::{self, Damage},
};

/// Copies on a board that look like somebody wants three stars: a champion of
/// two stars and another one beside it. The bench of others is not known.
const HUNTS: u32 = 4;
/// More warnings at once would only hide each other.
const THREATS: usize = 3;
/// Most of those with two stars stay there.
const EARLY: usize = 2;
/// Only a champion that carries is worth nine copies.
const CARRIES: usize = 2;
/// With so many champions a player is on level 7 or 8, where expensive ones
/// show up often.
const LATE_BOARD: usize = 7;
/// From this stage on it does not matter how the boards look.
const LATE_STAGE: u8 = 5;

/// One line of the list. The name stays on the screen and is never written down.
#[derive(Clone, PartialEq)]
pub struct Rival {
    pub name: String,
    pub hp: i64,
    /// Chance to beat this board, in percent.
    pub chance: u8,
    /// Champions of the chosen comp on this board.
    pub shared: usize,
    /// The guide that this board looks most like, as a place in the list.
    pub comp: Option<usize>,
    pub damage: Option<Damage>,
    /// Whoever wears the items, or else the strongest one.
    pub carry: Option<usize>,
    /// The champions with their stars, the strongest first, each one once.
    pub units: Vec<(usize, u8)>,
}

/// Somebody who may get three stars on an expensive champion, or has them.
#[derive(Clone, PartialEq)]
pub struct Threat {
    pub name: String,
    pub champion: usize,
    /// Copies on the board.
    pub copies: u32,
    /// So many copies in other hands make it impossible.
    pub stops: u32,
}

impl Threat {
    /// There are two stars and nothing else yet. More copies may lie on the
    /// bench, which the game does not tell.
    pub fn is_early(&self) -> bool {
        self.copies < HUNTS
    }
}

/// A champion of the chosen comp that others hold as well.
#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    pub champion: usize,
    pub copies: u32,
    pub of: u32,
}

/// Finds the partner in Double Up. Partners share their HP, so after a few
/// fights only one player has had the same HP all the time.
#[derive(Default)]
pub struct Partner {
    maybe: Option<Vec<String>>,
}

impl Partner {
    /// Takes the partner out of the list as soon as it is clear who it is.
    pub fn take_out(&mut self, own_hp: i64, others: &mut Vec<Player>) -> Option<Player> {
        let same = others.iter().filter(|other| other.hp == own_hp);
        let same: Vec<String> = same.map(|other| other.name.clone()).collect();
        match &mut self.maybe {
            Some(maybe) => maybe.retain(|name| same.contains(name)),
            None => self.maybe = Some(same),
        }
        let Some([partner]) = self.maybe.as_deref() else {
            return None;
        };
        let at = others.iter().position(|other| other.name == *partner)?;
        Some(others.remove(at))
    }
}

/// Strength of a board. A rule of thumb, not statistics: a star is worth 60%,
/// a finished item 20%, a gold of cost 25% and a step of a trait 5%.
pub fn strength(units: &[Unit], names: &Names) -> f64 {
    let sum: f64 = units.iter().map(|unit| weight(unit, names)).sum();
    let traits = traits(units, names).into_iter();
    let steps = traits.map(|(name, count)| names.steps(name, count));
    sum * (1.0 + 0.05 * steps.sum::<usize>() as f64)
}

/// What one champion adds to a board.
fn weight(unit: &Unit, names: &Names) -> f64 {
    let known = names.by_id(&unit.id).map(|at| &names.champions[at]);
    let cost = known.map_or(1, |champion| champion.cost);
    let parts = unit.items.iter();
    let parts = parts.filter(|item| item.starts_with("DA_Component_"));
    let (worn, parts) = (unit.worn().min(PLACES), parts.count().min(PLACES));
    let items = 0.2 * worn.saturating_sub(parts) as f64 + 0.07 * parts as f64;
    (1.0 + 0.25 * f64::from(cost.saturating_sub(1)))
        * 1.6_f64.powi(i32::from(unit.stars.max(1)) - 1)
        * (1.0 + items)
}

/// The known champions of a board, the strongest first, each one once.
fn strongest(units: &[Unit], names: &Names) -> Vec<(usize, u8)> {
    let mut all: Vec<&Unit> = units.iter().collect();
    all.sort_by(|one, other| weight(other, names).total_cmp(&weight(one, names)));
    let mut found: Vec<(usize, u8)> = Vec::new();
    for unit in all {
        let Some(at) = names.by_id(&unit.id) else {
            continue;
        };
        if found.iter().all(|(known, _)| *known != at) {
            found.push((at, unit.stars));
        }
    }
    found
}

/// Percent, never quite 0 or 100. Being 20% stronger wins two fights of three.
fn chance(own: f64, other: f64) -> u8 {
    if own <= 0.0 {
        return 1;
    }
    let percent = 100.0 / (1.0 + (other / own).powi(4));
    percent.round().clamp(1.0, 99.0) as u8
}

/// Everyone still in the game, the most dangerous one first.
pub fn compare(
    own: &[Unit],
    players: &[Player],
    comp: Option<&Comp>,
    guide: &Guide,
    names: &Names,
) -> Vec<Rival> {
    let mine = strength(own, names);
    let wanted: BTreeSet<&str> = comp
        .into_iter()
        .flat_map(|comp| &comp.board)
        .map(|spot| &*names.champions[spot.champion].id)
        .collect();
    let mut found: Vec<Rival> = players
        .iter()
        .filter(|player| player.hp > 0 && !player.units.is_empty())
        .map(|player| {
            let units: BTreeSet<&str> = player.units.iter().map(|unit| &*unit.id).collect();
            let board: Vec<usize> = units.iter().filter_map(|id| names.by_id(id)).collect();
            let strikers = player.units.iter().filter_map(|unit| {
                // Whoever wears the items does the damage.
                Some((names.by_id(&unit.id)?, 1 + 3 * unit.worn() as u32))
            });
            let known = player
                .units
                .iter()
                .filter_map(|unit| Some((names.by_id(&unit.id)?, unit.worn(), unit.stars.into())));
            let known: Vec<_> = known.collect();
            let strong = strongest(&player.units, names);
            let first = strong.first().map(|(at, _)| *at);
            Rival {
                name: player.name.clone(),
                hp: player.hp,
                chance: chance(mine, strength(&player.units, names)),
                shared: units.intersection(&wanted).count(),
                comp: guide.closest(&board),
                damage: Damage::of(strikers, names),
                carry: stats::carry(&known, names).or(first),
                units: strong,
            }
        })
        .collect();
    found.sort_by_key(|rival| rival.chance);
    found
}

/// The average, the worst and the best chance.
pub fn overall(rivals: &[Rival]) -> Option<(u8, u8, u8)> {
    let chances = || rivals.iter().map(|rival| rival.chance);
    let sum: usize = chances().map(usize::from).sum();
    let mean = sum.checked_div(rivals.len())?;
    Some((mean as u8, chances().min()?, chances().max()?))
}

/// Whether three stars of a champion for 4 or 5 gold are worth a thought: most
/// of those who are still in the game have the level for it.
pub fn is_late(players: &[Player], round: Option<Round>) -> bool {
    let alive = players.iter().filter(|player| player.hp > 0);
    let boards: Vec<usize> = alive.map(|player| player.units.len()).collect();
    let big = boards.iter().filter(|size| **size >= LATE_BOARD).count();
    round.is_some_and(|round| round.stage >= LATE_STAGE)
        || !boards.is_empty() && 4 * big >= 3 * boards.len()
}

/// Copies of a champion on the boards of those who are still in the game.
pub fn copies(players: &[Player], champion: usize, names: &Names) -> u32 {
    let id = &names.champions[champion].id;
    let alive = players.iter().filter(|player| player.hp > 0);
    let units = alive.flat_map(|player| &player.units);
    let same = units.filter(|unit| unit.id == *id);
    same.map(|unit| copies_for(unit.stars)).sum()
}

/// Who is close to three stars on an expensive champion, and is not stopped by
/// the copies that others hold. `own` tells those of the player.
pub fn threats(
    players: &[Player],
    own: impl Fn(usize) -> u32,
    guide: &Guide,
    names: &Names,
) -> Vec<Threat> {
    let whole = copies_for(3);
    let mut found = Vec::new();
    for player in players.iter().filter(|player| player.hp > 0) {
        let mut seen: Vec<usize> = player
            .units
            .iter()
            .filter_map(|unit| names.by_id(&unit.id))
            .filter(|at| (4..=5).contains(&names.champions[*at].cost))
            .collect();
        seen.sort_unstable();
        seen.dedup();
        for champion in seen {
            let copies = copies(std::slice::from_ref(player), champion, names);
            let all = self::copies(players, champion, names) + own(champion);
            let of = guide.copies(names.champions[champion].cost);
            // Copies that nobody is seen with. Some may be on a bench.
            let free = of.saturating_sub(all);
            let hunts = copies >= HUNTS || carries(player, champion, names);
            if copies >= whole || hunts && copies + free >= whole {
                found.push(Threat {
                    name: player.name.clone(),
                    champion,
                    copies,
                    stops: (copies + free + 1).saturating_sub(whole),
                });
            }
        }
    }
    found.sort_by_key(|threat| std::cmp::Reverse(threat.copies));
    let close = found.iter().filter(|threat| !threat.is_early()).count();
    found.truncate(THREATS.min(close + EARLY));
    found
}

/// Whether somebody plays around a champion, with two stars and items on it.
fn carries(player: &Player, champion: usize, names: &Names) -> bool {
    let id = &names.champions[champion].id;
    let mut units = player.units.iter().filter(|unit| unit.id == *id);
    units.any(|unit| unit.stars >= 2 && unit.worn() >= CARRIES)
}

/// Champions of the comp that others hold, the most wanted first.
pub fn taken(players: &[Player], comp: &Comp, guide: &Guide, names: &Names) -> Vec<Taken> {
    let mut found: Vec<Taken> = comp
        .board
        .iter()
        .map(|spot| {
            let champion = &names.champions[spot.champion];
            Taken {
                champion: spot.champion,
                // Those of a player who is out go back to the pool.
                copies: copies(players, spot.champion, names),
                of: guide.copies(champion.cost),
            }
        })
        .filter(|taken| taken.copies > 0)
        .collect();
    found.sort_by_key(|taken| std::cmp::Reverse(taken.copies * 100 / taken.of.max(1)));
    found.dedup_by_key(|taken| taken.champion);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(names: &Names, name: &str, stars: u8, items: usize) -> Unit {
        let champion = names.champions.iter().find(|c| c.name == name).unwrap();
        Unit {
            id: champion.id.clone(),
            stars,
            items: vec!["DA_AdaptiveHelm".into(); items],
        }
    }

    fn player(name: &str, hp: i64, units: Vec<Unit>) -> Player {
        Player {
            name: name.into(),
            hp,
            units,
        }
    }

    #[test]
    fn the_partner_is_the_one_with_the_same_hp() {
        let mut partner = Partner::default();
        let mut left = |own: i64, hp: [i64; 3]| {
            let names = ["A", "B", "C"].into_iter().zip(hp);
            let mut others: Vec<Player> = names.map(|(n, hp)| player(n, hp, vec![])).collect();
            partner.take_out(own, &mut others);
            others
                .iter()
                .map(|one| one.name.clone())
                .collect::<String>()
        };
        // Everyone starts alike, so nobody is left out yet.
        assert_eq!(left(100, [100, 100, 100]), "ABC");
        assert_eq!(left(90, [100, 90, 90]), "ABC");
        assert_eq!(left(80, [80, 80, 70]), "AC");
        // A rival who catches up later is still a rival.
        assert_eq!(left(60, [60, 60, 60]), "AC");
        // Without a partner in the file nobody disappears.
        let mut others = vec![player("A", 50, vec![])];
        Partner::default().take_out(100, &mut others);
        assert_eq!(others.len(), 1);
    }

    #[test]
    fn stars_items_and_traits_make_a_board_stronger() {
        let names = Names::embedded();
        let of = |units: &[Unit]| strength(units, &names);
        let plain = of(&[unit(&names, "Ahri", 1, 0)]);
        assert!(of(&[unit(&names, "Ahri", 2, 0)]) > 1.5 * plain);
        assert!(of(&[unit(&names, "Ahri", 1, 3)]) > 1.5 * plain);
        assert!(of(&[unit(&names, "Elise", 1, 0)]) < plain);
        // Together two Choreographers switch their trait on.
        let choreographer = |champion: &&crate::names::Champion| {
            champion.name != "Ahri" && champion.traits.iter().any(|t| t == "Choreographer")
        };
        let friend = names.champions.iter().find(choreographer).unwrap();
        let (ahri, friend) = (unit(&names, "Ahri", 1, 0), unit(&names, &friend.name, 1, 0));
        let apart = of(std::slice::from_ref(&ahri)) + of(std::slice::from_ref(&friend));
        assert!(of(&[ahri, friend]) > apart);
        assert_eq!(of(&[]), 0.0);
        // Unknown champions count as cheap ones.
        let unknown = Unit {
            id: "DA_New19".into(),
            stars: 1,
            items: Vec::new(),
        };
        assert_eq!(of(&[unknown]), 1.0);
    }

    #[test]
    fn chances_make_sense() {
        assert_eq!(chance(10.0, 10.0), 50);
        assert_eq!(chance(12.0, 10.0), 67);
        assert_eq!(chance(10.0, 12.0), 33);
        assert_eq!((chance(0.0, 5.0), chance(500.0, 1.0)), (1, 99));
    }

    #[test]
    fn rivals_are_sorted_and_the_dead_are_gone() {
        let names = Names::embedded();
        let guide = Guide::embedded(&names);
        let comp = &guide.comps[0];
        let first = names.champions[comp.board[0].champion].name.clone();
        let own = [unit(&names, "Ahri", 2, 3)];
        let players = [
            player("weak", 40, vec![unit(&names, "Elise", 1, 0)]),
            player(
                "strong",
                12,
                vec![unit(&names, "Ahri", 3, 3), unit(&names, &first, 2, 0)],
            ),
            player("dead", 0, vec![unit(&names, &first, 3, 3)]),
        ];
        let found = compare(&own, &players, Some(comp), &guide, &names);
        let of = |name: &str| names.champions.iter().position(|one| one.name == name);
        let strong = found.iter().find(|one| one.name == "strong").unwrap();
        // The one with the items carries, and everybody is listed once.
        assert_eq!(strong.carry, of("Ahri"));
        assert_eq!(strong.units[0], (of("Ahri").unwrap(), 3));
        assert_eq!(strong.units.len(), if first == "Ahri" { 1 } else { 2 });
        let weak = found.iter().find(|one| one.name == "weak").unwrap();
        assert_eq!(
            (weak.carry, &*weak.units),
            (of("Elise"), &[(of("Elise").unwrap(), 1)][..])
        );
        let order: Vec<&str> = found.iter().map(|rival| &*rival.name).collect();
        assert_eq!(order, ["strong", "weak"]);
        assert!(found[0].chance < 50 && found[1].chance > 50);
        assert_eq!((found[0].shared, found[1].shared), (1, 0));
        let (mean, worst, best) = overall(&found).unwrap();
        assert!(worst < mean && mean < best);
        assert_eq!(overall(&[]), None);

        let taken = taken(&players, comp, &guide, &names);
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].champion, comp.board[0].champion);
        assert_eq!(taken[0].copies, 3);
    }

    #[test]
    fn a_board_tells_its_comp_and_its_damage() {
        let names = Names::embedded();
        let guide = Guide::embedded(&names);
        let comp = &guide.comps[0];
        let board = comp.champions();
        let units = board.iter().map(|at| Unit {
            id: names.champions[*at].id.clone(),
            stars: 2,
            items: Vec::new(),
        });
        let players = [
            player("copy", 40, units.collect()),
            player("magic", 40, vec![unit(&names, "Ahri", 2, 3)]),
        ];
        let own = [unit(&names, "Ahri", 2, 3)];
        let found = compare(&own, &players, None, &guide, &names);
        let of = |name: &str| found.iter().find(|one| one.name == name).unwrap();
        assert_eq!(of("copy").comp, Some(0));
        assert_eq!(of("magic").comp, None);
        assert_eq!(of("magic").damage, Some(Damage::Magic));
    }

    #[test]
    fn three_stars_are_a_threat_while_the_copies_are_there() {
        let names = Names::embedded();
        let guide = Guide::embedded(&names);
        let expensive = names.champions.iter().find(|one| one.cost == 4).unwrap();
        let expensive = expensive.name.clone();
        let at = names.by_id(&unit(&names, &expensive, 1, 0).id).unwrap();
        let two = || unit(&names, &expensive, 2, 0);
        let mut players = vec![
            player("hunter", 30, vec![two(), unit(&names, &expensive, 1, 0)]),
            player("other", 30, vec![unit(&names, "Elise", 3, 0)]),
        ];
        let seen = |players: &[Player], own: u32| {
            let found = threats(players, |_| own, &guide, &names);
            let found = found
                .iter()
                .map(|one| (one.champion, one.copies, one.stops));
            found.collect::<Vec<_>>()
        };
        // There are ten of them, and nine are needed.
        assert_eq!(seen(&players, 0), [(at, 4, 2)]);
        assert_eq!(seen(&players, 1), [(at, 4, 1)]);
        assert_eq!(seen(&players, 2), []);
        // A single one of two stars is nothing special.
        players[0].units.pop();
        assert_eq!(seen(&players, 0), []);
        // With items on it more copies may be on the bench. The pool has to
        // have enough of them left.
        players[0].units = vec![unit(&names, &expensive, 2, 2)];
        assert_eq!(seen(&players, 0), [(at, 3, 2)]);
        assert_eq!(seen(&players, 1), [(at, 3, 1)]);
        assert_eq!(seen(&players, 2), []);
        players[1].units = vec![unit(&names, &expensive, 2, 0)];
        assert_eq!(seen(&players, 0), []);
        // Of many such players only some are shown, after those who are closer.
        let others = names.champions.iter().filter(|one| one.cost == 4).skip(1);
        players.extend(others.take(3).map(|one| {
            let units = vec![unit(&names, &one.name, 2, 3)];
            player(&one.name, 30, units)
        }));
        assert_eq!(seen(&players, 0).len(), EARLY);
        players[1].units.clear();
        players[0].units.push(unit(&names, &expensive, 1, 0));
        let found = seen(&players, 0);
        assert_eq!((found.len(), found[0]), (THREATS, (at, 4, 2)));
        players.truncate(2);
        // It is too late to stop this one.
        players[0].units = vec![unit(&names, &expensive, 3, 0)];
        assert_eq!(seen(&players, 1)[0].1, 9);
        players[0].hp = 0;
        assert_eq!(seen(&players, 0), []);
    }

    #[test]
    fn it_is_late_once_most_boards_are_big() {
        let names = Names::embedded();
        let big = |count: usize| player("A", 9, vec![unit(&names, "Elise", 1, 0); count]);
        let round = |stage| Some(Round { stage, round: 2 });
        assert!(!is_late(&[big(7), big(6), big(5)], round(4)));
        assert!(is_late(&[big(7), big(8), big(7), big(6)], round(4)));
        assert!(is_late(&[big(3)], round(5)) && !is_late(&[], None));
    }
}
