//! An emblem that nobody planned for can make a champion of the comp needless.

use std::cmp::Reverse;

use crate::{client::PLACES, coach::Facts, guide::Comp, names::Kind};

/// Champions to take instead.
const INSTEAD: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Spare {
    pub emblem: String,
    /// Only there for the trait that the emblem gives.
    pub champion: usize,
    /// Who switches on more in this place, the best first.
    pub instead: Vec<usize>,
}

impl Spare {
    /// The comp without the champion that is not needed.
    pub fn left(&self, comp: &Comp) -> Comp {
        let mut left = comp.clone();
        left.board.retain(|spot| spot.champion != self.champion);
        left
    }
}

impl Facts<'_> {
    /// Emblems on the bench or on the board that the comp has no plan for.
    fn extra_emblems(&self, comp: &Comp) -> Vec<&str> {
        let worn = self.units.iter().flat_map(|unit| &unit.items);
        let held = self.items.into_iter().flatten();
        let held = held.filter(|(_, count)| **count > 0).map(|(id, _)| id);
        let planned = |id: &str| {
            let mut items = comp.board.iter().flat_map(|spot| &spot.items);
            comp.core.as_deref() == Some(id) || items.any(|item| item == id)
        };
        let mut found: Vec<&str> = worn
            .chain(held)
            .map(String::as_str)
            .filter(|id| self.names.trait_of(id).is_some() && !planned(id))
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// How many of these have a trait.
    fn with(&self, champions: &[usize], id: &str) -> usize {
        let has = |at: &&usize| {
            self.names.champions[**at]
                .traits
                .iter()
                .any(|own| own == id)
        };
        champions.iter().filter(has).count()
    }

    /// Champions of the comp that something on the bench is for, which the plan
    /// does not mention: nobody else would wear it as well.
    pub fn waited_for(&self, comp: &Comp) -> Vec<usize> {
        let held = self.items.into_iter().flatten();
        let held = held.filter(|(id, count)| {
            let kind = self.names.kind(id);
            let is_worn = matches!(
                kind,
                Some(Kind::Finished | Kind::Artifact | Kind::Radiant)
            );
            **count > 0 && is_worn
        });
        let best = held.filter_map(|(id, _)| {
            let known = self.use_of(comp, id).and_then(|one| one.champion);
            known.or_else(|| {
                let open = comp.board.iter().filter(|spot| spot.items.len() < PLACES);
                let all = open.map(|spot| (self.fit_of(spot.champion, id), spot.champion));
                let best = all.max_by_key(|(fit, at)| (*fit, Reverse(*at)))?;
                (best.0 > 0).then_some(best.1)
            })
        });
        best.collect()
    }

    pub fn spare(&self, comp: &Comp) -> Option<Spare> {
        let all = &self.names.champions;
        let board = comp.champions();
        let mut busy = self.waited_for(comp);
        let geared = self.units.iter().filter(|unit| !unit.items.is_empty());
        busy.extend(geared.filter_map(|unit| self.names.by_id(&unit.id)));
        let found = self.extra_emblems(comp).into_iter().filter_map(|emblem| {
            let given = self.names.trait_of(emblem)?;
            let has = |at: usize| all[at].traits.iter().any(|own| own == given);
            // Somebody has to wear it.
            let mut spots = comp.board.iter();
            if !spots.any(|spot| !has(spot.champion) && spot.items.len() < PLACES) {
                return None;
            }
            // Every step of the plan stands without this champion.
            let is_needless = |at: usize| {
                all[at].traits.iter().all(|own| {
                    let count = self.with(&board, own);
                    let left = count - 1 + usize::from(own == given);
                    self.names.steps(own, left) >= self.names.steps(own, count)
                })
            };
            let holds = |at: usize| {
                let spots = comp.board.iter().filter(|spot| spot.champion == at);
                spots.map(|spot| spot.items.len()).sum::<usize>()
            };
            let needless = board.iter().copied().filter(|at| {
                has(*at)
                    && comp.carry != Some(*at)
                    && holds(*at) < 2
                    && !busy.contains(at)
                    && is_needless(*at)
            });
            let options = needless.filter_map(|champion| {
                let left: Vec<usize> = board.iter().copied().filter(|at| *at != champion).collect();
                let (gain, instead) = self.in_place_of(champion, &left, given)?;
                let spare = Spare {
                    emblem: emblem.to_owned(),
                    champion,
                    instead,
                };
                Some(((gain, Reverse(holds(champion))), spare))
            });
            options.max_by_key(|(worth, _)| *worth)
        });
        found
            .max_by_key(|(worth, _)| *worth)
            .map(|(_, spare)| spare)
    }

    /// Champions that are worth as much and switch on another step of a trait.
    fn in_place_of(
        &self,
        champion: usize,
        left: &[usize],
        given: &str,
    ) -> Option<(usize, Vec<usize>)> {
        let all = &self.names.champions;
        let can_be_had = |at: usize| all[at].unlock.is_none() || self.hand.is_unlocked(at);
        let gain = |at: usize| -> usize {
            let steps = all[at].traits.iter().map(|own| {
                let count = self.with(left, own) + usize::from(own == given);
                self.names.steps(own, count + 1) - self.names.steps(own, count)
            });
            steps.sum()
        };
        let others = (0..all.len()).filter(|at| {
            *at != champion
                && !left.contains(at)
                && all[*at].cost >= all[champion].cost
                && can_be_had(*at)
        });
        let mut found: Vec<(usize, u8, usize)> = others
            .map(|at| (gain(at), all[at].cost, at))
            .filter(|(gain, ..)| *gain > 0)
            .collect();
        found.sort_by_key(|(gain, cost, at)| (Reverse((*gain, *cost)), *at));
        found.truncate(INSTEAD);
        let best = found.first()?.0;
        Some((best, found.into_iter().map(|(.., at)| at).collect()))
    }
}

#[cfg(test)]
mod tests {
    use crate::coach::testing::Game;

    fn emblem_of(game: &Game, id: &str) -> String {
        let mut all = game.names.emblems();
        all.find(|emblem| game.names.trait_of(emblem) == Some(id))
            .unwrap()
            .clone()
    }

    #[test]
    fn a_rock_emblem_frees_the_place_of_pyke() {
        let mut game = Game::new();
        let comp = game
            .guide
            .comps
            .iter()
            .find(|comp| comp.name == "Trickshot Vayne");
        let comp = comp.unwrap().clone();
        assert_eq!(game.facts().spare(&comp), None);
        let emblem = emblem_of(&game, "Rock");
        game.hold(&[&emblem]);
        let spare = game.facts().spare(&comp).unwrap();
        let name = |at: usize| &*game.names.champions[at].name;
        let instead: Vec<&str> = spare.instead.iter().map(|at| name(*at)).collect();
        assert_eq!(name(spare.champion), "Pyke", "{instead:?}");
        let left = spare.left(&comp);
        assert_eq!(left.board.len() + 1, comp.board.len());
        // Whoever comes switches on something, and the plan loses nothing.
        for at in &spare.instead {
            assert!(!comp.champions().contains(at));
            assert!(game.names.champions[*at].cost >= 5, "{instead:?}");
        }
        // Items of the comp do not wait for somebody who is not needed.
        game.hold(&["DA_InfinityEdge"]);
        let builds = game.facts().items(Some(&left)).builds;
        assert!(builds.iter().all(|one| one.champion != spare.champion));
    }

    /// From a real match: with a Renegade emblem Graves is only one more
    /// Renegade, but nobody else has a use for the Titanic Hydra on the bench.
    #[test]
    fn whoever_an_item_waits_for_is_needed() {
        let mut game = Game::new();
        let mut comps = game.guide.comps.iter();
        let comp = comps.find(|comp| comp.name.starts_with("Qiyana Evelynn"));
        let comp = comp.unwrap().clone();
        let mut all = game.names.champions.iter();
        let graves = all.position(|one| one.name == "Graves").unwrap();
        let emblem = emblem_of(&game, "Renegade");
        game.hold(&[&emblem]);
        let freed = |game: &Game| game.facts().spare(&comp).map(|one| one.champion);
        let before = freed(&game);
        game.hold(&["DA_Artifact_TitanicHydra"]);
        assert_eq!(game.facts().waited_for(&comp), [graves]);
        assert_ne!(freed(&game), Some(graves), "{before:?}");
        // The same when he wears it already.
        game.items.clear();
        game.hold(&[&emblem]);
        game.field(graves, 1, &["DA_Artifact_TitanicHydra"]);
        assert_ne!(freed(&game), Some(graves));
    }

    #[test]
    fn a_planned_emblem_frees_nobody() {
        let mut game = Game::new();
        let all: Vec<String> = game.names.emblems().cloned().collect();
        for comp in game.guide.comps.clone() {
            for emblem in &all {
                game.items.clear();
                game.hold(&[emblem]);
                let Some(spare) = game.facts().spare(&comp) else {
                    continue;
                };
                assert_ne!(comp.carry, Some(spare.champion), "{}", comp.name);
                assert!(!spare.instead.is_empty());
                let mut planned = comp.clone();
                planned.core = Some(emblem.clone());
                assert_eq!(game.facts().spare(&planned), None);
            }
        }
    }
}
