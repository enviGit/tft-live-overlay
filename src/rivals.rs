//! The other players: how strong they are next to the own board and which
//! champions they take out of the shared pool. The client's file has the
//! boards of the last combat. It does not tell who comes next.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    advice::copies_for,
    client::{Player, Unit},
    guide::{Comp, Guide},
    names::Names,
};

/// One line of the list. The name stays on the screen: it is never written to
/// the report.
#[derive(Clone, PartialEq)]
pub struct Rival {
    pub name: String,
    pub hp: i64,
    /// Chance to beat this board, in percent.
    pub chance: u8,
    /// Champions of the chosen comp on this board.
    pub shared: usize,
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
    pub fn take_out(&mut self, own_hp: i64, others: &mut Vec<Player>) {
        let same = others.iter().filter(|other| other.hp == own_hp);
        let same: Vec<String> = same.map(|other| other.name.clone()).collect();
        match &mut self.maybe {
            Some(maybe) => maybe.retain(|name| same.contains(name)),
            None => self.maybe = Some(same),
        }
        if let Some([partner]) = self.maybe.as_deref() {
            others.retain(|other| other.name != *partner);
        }
    }
}

/// Strength of a board. A rule of thumb, not statistics: a star is worth 60%,
/// a finished item 20%, a gold of cost 25% and a step of a trait 5%.
pub fn strength(units: &[Unit], names: &Names) -> f64 {
    let mut traits: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut sum = 0.0;
    for unit in units {
        let known = names.by_id(&unit.id).map(|at| &names.champions[at]);
        let cost = known.map_or(1, |champion| champion.cost);
        for name in known.into_iter().flat_map(|champion| &champion.traits) {
            traits.entry(name).or_default().insert(&unit.id);
        }
        let items = unit.items.iter().take(3).map(|item| {
            if item.starts_with("DA_Component_") {
                0.07
            } else {
                0.2
            }
        });
        sum += (1.0 + 0.25 * f64::from(cost.saturating_sub(1)))
            * 1.6_f64.powi(i32::from(unit.stars.max(1)) - 1)
            * (1.0 + items.sum::<f64>());
    }
    let steps = traits
        .iter()
        .map(|(name, units)| names.steps(name, units.len()));
    sum * (1.0 + 0.05 * steps.sum::<usize>() as f64)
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
pub fn compare(own: &[Unit], players: &[Player], comp: Option<&Comp>, names: &Names) -> Vec<Rival> {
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
            Rival {
                name: player.name.clone(),
                hp: player.hp,
                chance: chance(mine, strength(&player.units, names)),
                shared: units.intersection(&wanted).count(),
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

/// Champions of the comp that others hold, the most wanted first.
pub fn taken(players: &[Player], comp: &Comp, guide: &Guide, names: &Names) -> Vec<Taken> {
    let mut found: Vec<Taken> = comp
        .board
        .iter()
        .map(|spot| {
            let champion = &names.champions[spot.champion];
            // Those of a player who is out go back to the pool.
            let alive = players.iter().filter(|player| player.hp > 0);
            let units = alive.flat_map(|player| &player.units);
            Taken {
                champion: spot.champion,
                copies: units
                    .filter(|unit| unit.id == champion.id)
                    .map(|unit| copies_for(unit.stars))
                    .sum(),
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
        let found = compare(&own, &players, Some(comp), &names);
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
}
