//! The own board: who should make way for whom, items that wait on the wrong
//! champion, and many traits at once for an unlock. Plain rules, like `advice`.
//! The client writes the board down when a fight begins, so all of it is about
//! the board of the last fight.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use crate::{
    advice::{Hand, LATE},
    client::{Unit, extra_places},
    coach::Facts,
    guide::Comp,
    names::{Kind, Names, Needs},
    rivals::strength,
    screen::{Card, Shop},
};

/// More at once would only hide the rest.
const SWAPS: usize = 2;
/// A swap has to make the board better by this much.
const WORTH: f64 = 1.04;
/// What one more gold of interest in each round is worth next to the board, and
/// one gold that is spent.
const INTEREST: f64 = 1.04;
const SPENT: f64 = 1.005;
/// What it is worth that the shop is full of champions of a cost: the second
/// star may come by chance.
const LUCK: f64 = 0.1;
/// What a step of a trait is worth on top of `strength`, because it is what a
/// swap is mostly made for.
const STEP: f64 = 0.02;
/// A champion with less than this part of the strength does not take over items.
const EQUAL: f64 = 0.8;
/// Traits that are the point of a comp begin here, and what each champion of
/// them adds to the board.
const LONG: usize = 5;
const LONG_WORTH: f64 = 0.05;
/// Two changes at once have to be better by this much than one after the other.
const TOGETHER: f64 = 1.02;
/// Without more stars, a new trait or a place in the plan somebody has to cost
/// this much more to be worth the place of another one.
const DEARER: u8 = 2;
/// Changes for an unlock, and how many boards are followed on the way.
const CHANGES: usize = 4;
const BOARDS: usize = 6;

/// Why the board gets better.
#[derive(Clone, Debug, PartialEq)]
pub enum Gain {
    /// The same champion stands there twice.
    Twice,
    /// Switches on this step of a trait.
    Step(String, usize),
    /// Belongs to the plan.
    Plan,
    /// Belongs to the plan for a high level.
    Late,
    /// Costs less, and the gold after it brings more interest.
    Interest(u32),
    /// Brings a locked champion of the plan closer.
    Unlock,
    /// One more fights, and nothing else speaks for this one.
    Place,
    /// So many stars instead of fewer.
    Stars(u8),
    /// Costs so much more gold than the one that makes way, at as many stars.
    Cost { new: u8, old: u8 },
}

/// A champion from the bench or the shop that should fight.
#[derive(Clone, Debug, PartialEq)]
pub struct Swap {
    /// None when there is a free place.
    pub out: Option<usize>,
    pub new: usize,
    pub why: Gain,
    /// What it costs in the shop. None when it waits on the bench.
    pub price: Option<u32>,
}

/// Items that wait on a champion until the right one is there.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub from: usize,
    pub to: usize,
    pub items: Vec<String>,
    /// The plan has no use for the first one.
    pub sell: bool,
    /// Something on the bench that takes them off.
    pub remover: Option<String>,
}

/// How far a board is from having many traits.
#[derive(Debug, Default, PartialEq)]
pub struct Spread {
    /// Traits that count now, and after all changes.
    pub have: usize,
    pub reach: usize,
    /// Who makes way, if there is no free place, and who comes in.
    pub changes: Vec<(Option<usize>, usize)>,
}

/// How many champions of each trait there are, everyone once, or how many stars
/// they have where those count. Emblems are part of it.
pub fn traits<'a>(units: &'a [Unit], names: &'a Names) -> BTreeMap<&'a str, usize> {
    let mut found: BTreeMap<&str, BTreeMap<&str, u8>> = BTreeMap::new();
    for unit in units {
        let known = names.by_id(&unit.id).into_iter();
        let own = known.flat_map(|at| names.champions[at].traits.iter().map(String::as_str));
        let given = unit.items.iter().filter_map(|item| names.trait_of(item));
        for name in own.chain(given) {
            let stars = found.entry(name).or_default().entry(&unit.id).or_default();
            *stars = unit.stars.max(*stars);
        }
    }
    let count = |name: &str, units: &BTreeMap<&str, u8>| {
        if names.counts_stars(name) {
            units.values().map(|&stars| usize::from(stars.max(1))).sum()
        } else {
            units.len()
        }
    };
    let found = found.iter();
    found.map(|(name, all)| (*name, count(name, all))).collect()
}

/// A trait that a comp switches on.
#[derive(Clone, Debug, PartialEq)]
pub struct Active {
    pub id: String,
    pub count: usize,
    /// How the game colours it.
    pub look: u8,
}

/// What a comp plays, the strongest trait first. Traits that every champion
/// has for itself are left out.
pub fn played(comp: &Comp, names: &Names) -> Vec<Active> {
    let units: Vec<Unit> = comp
        .board
        .iter()
        .map(|spot| Unit {
            id: names.champions[spot.champion].id.clone(),
            // Two stars are the usual ones in a finished comp.
            stars: spot.stars.unwrap_or(2),
            items: spot.items.clone(),
        })
        .collect();
    let found = traits(&units, names);
    let found = found.into_iter().filter(|(id, _)| !names.is_unique(id));
    let mut found: Vec<Active> = found
        .filter_map(|(id, count)| {
            Some(Active {
                id: id.to_owned(),
                count,
                look: names.look(id, count)?,
            })
        })
        .collect();
    found.sort_by_key(|one| std::cmp::Reverse((one.look, one.count)));
    found
}

/// Somebody who waits: the place in that list, and whose place on the board it
/// would be. None is a free one.
type Change = (usize, Option<usize>);

/// Who waits, and the price in the shop.
type Waiting = (Unit, Option<u32>);

/// A board after one change or two.
struct Attempt {
    gain: f64,
    changes: Vec<Change>,
    board: Vec<Unit>,
    gold: u32,
    is_weaker: bool,
}

/// Gold that comes for the gold that is kept.
fn interest(gold: u32) -> u32 {
    (gold / 10).min(5)
}

fn stars_of(copies: u32) -> u8 {
    match copies {
        0..3 => 1,
        3..9 => 2,
        _ => 3,
    }
}

impl Facts<'_> {
    fn champion_of(&self, unit: &Unit) -> Option<usize> {
        self.names.by_id(&unit.id)
    }

    /// Whether a champion was on the board in the last fight, in any form.
    fn fights(&self, champion: usize) -> bool {
        let champions = &self.names.champions;
        let mut known = self.units.iter().filter_map(|unit| self.champion_of(unit));
        known.any(|other| champions[other].name == champions[champion].name)
    }

    /// Places of champions without items, and without any that wait for them.
    fn places(&self, comp: Option<&Comp>, board: &[Unit]) -> Vec<Option<usize>> {
        let kept = comp.map_or_else(Vec::new, |comp| self.waited_for(comp));
        let bare = board.iter().enumerate().filter(|(_, unit)| {
            let known = self.champion_of(unit);
            unit.items.is_empty() && known.is_none_or(|at| !kept.contains(&at))
        });
        bare.map(|(at, _)| Some(at)).collect()
    }

    /// Whether a change breaks up a trait that collects something for later,
    /// such as the Bling of True Damage. The guides do that late in a match.
    fn breaks_up(&self, comp: Option<&Comp>, before: &[Unit], after: &[Unit]) -> bool {
        let new = after.iter().filter(|unit| !before.contains(unit));
        let mut new = new.filter_map(|unit| self.champion_of(unit));
        if new.all(|at| self.planned(comp, at) > 1) {
            return false;
        }
        let left = traits(after, self.names);
        let mut had = traits(before, self.names).into_iter();
        had.any(|(id, count)| {
            let left = left.get(id).copied().unwrap_or(0);
            self.names.gathers(id) && self.names.steps(id, left) < self.names.steps(id, count)
        })
    }

    fn unit(&self, champion: usize, copies: u32) -> Unit {
        Unit {
            id: self.names.champions[champion].id.clone(),
            stars: stars_of(copies),
            items: Vec::new(),
        }
    }

    /// Champions that wait on the bench, as far as it is known, and those in
    /// the shop with their prices.
    fn waiting(&self) -> Vec<Waiting> {
        let held = self.hand.all().filter(|(_, copies)| *copies > 0);
        let held = held.filter(|(at, _)| !self.fights(*at));
        let mut all: Vec<_> = held
            .map(|(at, copies)| (self.unit(at, copies), None))
            .collect();
        for card in self.shop {
            let Card::Champion(at) = *card else { continue };
            let new = self.unit(at, self.hand.copies(at) + 1);
            let as_good = |(one, _): &Waiting| one.id == new.id && one.stars >= new.stars;
            if !self.fights(at) && !all.iter().any(as_good) {
                all.push((new, Some(self.names.price(at))));
            }
        }
        all
    }

    /// The gold after somebody was bought, and somebody else sold for it.
    fn gold_after(&self, gold: u32, price: u32, comp: Option<&Comp>, out: Option<&Unit>) -> u32 {
        let out = out.and_then(|unit| self.champion_of(unit));
        // Copies of more than one star or for the plan are not sold.
        let out = out.filter(|at| self.planned(comp, *at) == 0 && self.hand.copies(*at) == 1);
        gold + out.map_or(0, |at| self.names.price(at)) - price
    }

    /// How much a champion with one star may still grow on this level.
    fn hope(&self, unit: &Unit) -> f64 {
        let odds = self
            .level
            .zip(self.champion_of(unit))
            .and_then(|(level, at)| {
                let cost = self.names.champions[at].cost;
                self.guide.odds(level, cost)
            });
        let odds = odds.filter(|_| unit.stars <= 1).unwrap_or(0.0);
        1.0 + LUCK * f64::from(odds)
    }

    /// Champions on a board that the locked ones of the plan still need.
    fn towards_unlocks(&self, known: &[usize], comp: Option<&Comp>) -> usize {
        let champions = &self.names.champions;
        let spots = comp.into_iter().flat_map(|comp| &comp.board);
        let locked = spots.filter(|spot| !self.hand.is_unlocked(spot.champion));
        let steps = locked.filter_map(|spot| {
            let rule = champions[spot.champion].unlock.as_ref()?;
            let Some(Needs::Champions { count, traits }) = &rule.needs else {
                return None;
            };
            let fits = |at: &&usize| {
                let mut own = champions[**at].traits.iter();
                **at != spot.champion && own.any(|id| traits.contains(id))
            };
            Some(known.iter().filter(fits).count().min(*count))
        });
        steps.sum()
    }

    /// How much a champion belongs to the plan. Late in the match the better
    /// ones count more than those whose place they take.
    fn planned(&self, comp: Option<&Comp>, champion: usize) -> usize {
        let is_late = self.level.is_some_and(|level| level >= LATE);
        if is_late && self.late.iter().any(|one| one.champion == champion) {
            return 2;
        }
        let mut spots = comp.into_iter().flat_map(|comp| &comp.board);
        usize::from(spots.any(|spot| spot.champion == champion))
    }

    /// What a board is worth next to another one of the same player. Long traits
    /// and the plan count more than the bare strength says.
    fn value(&self, units: &[Unit], comp: Option<&Comp>) -> f64 {
        let traits = traits(units, self.names);
        let long = traits.iter().filter_map(|(name, count)| {
            let step = self.names.reached(name, *count)?;
            let is_long = step >= LONG && !self.names.counts_stars(name);
            is_long.then_some(LONG_WORTH * step as f64)
        });
        let shared = traits.iter().filter(|(id, _)| !self.names.is_unique(id));
        let steps: usize = shared.map(|(id, count)| self.names.steps(id, *count)).sum();
        let mut known: Vec<usize> = units
            .iter()
            .filter_map(|unit| self.champion_of(unit))
            .collect();
        known.sort_unstable();
        known.dedup();
        // The second one of a champion brings no trait and no stars.
        let double = units.len().saturating_sub(known.len()) as i32;
        let planned: usize = known.iter().map(|at| self.planned(comp, *at)).sum();
        let unlocks = self.towards_unlocks(&known, comp);
        let more = 1.0
            + long.sum::<f64>()
            + STEP * steps as f64
            + 0.05 * planned as f64
            + 0.04 * unlocks as f64;
        strength(units, self.names) * more * 0.9_f64.powi(double)
    }

    /// Why a new champion is better than the one that makes way. None when only
    /// the rule of thumb says so, and nothing that the player could see.
    fn gain(
        &self,
        comp: Option<&Comp>,
        (before, after): (&[Unit], &[Unit]),
        out: Option<usize>,
        new: usize,
    ) -> Option<Gain> {
        let twice = |at: usize| {
            let same = before.iter().filter(|u| self.champion_of(u) == Some(at));
            same.count() > 1
        };
        if out.is_some_and(twice) {
            return Some(Gain::Twice);
        }
        let old = traits(before, self.names);
        let steps = traits(after, self.names).into_iter().filter_map(|(id, n)| {
            let step = self.names.reached(id, n)?;
            let had = old.get(id).and_then(|n| self.names.reached(id, *n));
            // One that a single champion switches on is nothing to aim for.
            (step > 1 && had.is_none_or(|had| had < step)).then_some((step, id))
        });
        let step = steps.max();
        let planned = self.planned(comp, new);
        match step {
            Some((step, id)) if step > 2 || planned == 0 => {
                return Some(Gain::Step(id.to_owned(), step));
            }
            _ if planned > 1 => return Some(Gain::Late),
            _ if planned > 0 => return Some(Gain::Plan),
            _ => {}
        }
        let unlocks = |units: &[Unit]| {
            let known = units.iter().filter_map(|unit| self.champion_of(unit));
            let known: BTreeSet<usize> = known.collect();
            self.towards_unlocks(&known.into_iter().collect::<Vec<_>>(), comp)
        };
        if unlocks(after) > unlocks(before) {
            return Some(Gain::Unlock);
        }
        let Some(out) = out else {
            return Some(Gain::Place);
        };
        let now = traits(after, self.names);
        let is_broken = old.iter().any(|(id, count)| {
            let left = now.get(id).copied().unwrap_or(0);
            !self.names.is_unique(id) && self.names.steps(id, left) < self.names.steps(id, *count)
        });
        if is_broken {
            return None;
        }
        let stars = |units: &[Unit], at: usize| {
            let same = units
                .iter()
                .filter(|unit| self.champion_of(unit) == Some(at));
            same.map(|unit| unit.stars.max(1)).max().unwrap_or(1)
        };
        let (had, has) = (stars(before, out), stars(after, new));
        let cost = |at: usize| self.names.champions[at].cost;
        if has > had {
            Some(Gain::Stars(has))
        } else if has == had && cost(new) >= cost(out) + DEARER {
            Some(Gain::Cost {
                new: cost(new),
                old: cost(out),
            })
        } else {
            None
        }
    }

    /// The board after some changes, if there is enough gold for them.
    fn attempt(
        &self,
        comp: Option<&Comp>,
        (board, gold): (&[Unit], u32),
        waiting: &[Waiting],
        changes: Vec<Change>,
    ) -> Option<Attempt> {
        let mut next = board.to_vec();
        let (mut after, mut hope) = (gold, 1.0);
        for &(place, out) in &changes {
            let (new, price) = &waiting[place];
            if let Some(price) = *price {
                if price > after {
                    return None;
                }
                let out = out.map(|out| &board[out]);
                after = self.gold_after(after, price, comp, out);
                // Copies on the bench were chosen for a reason.
                hope *= out.map_or(1.0, |out| self.hope(new) / self.hope(out));
            }
            match out {
                Some(out) => next[out] = new.clone(),
                None => next.push(new.clone()),
            }
        }
        if self.breaks_up(comp, board, &next) {
            return None;
        }
        let is_clear = |&(place, out): &Change| {
            let out = out.map(|out| self.champion_of(&board[out]));
            match (self.champion_of(&waiting[place].0), out) {
                (Some(new), None) => self.gain(comp, (board, &next), None, new).is_some(),
                (Some(new), Some(Some(out))) => {
                    self.gain(comp, (board, &next), Some(out), new).is_some()
                }
                _ => true,
            }
        };
        let bare = self.value(&next, comp) / self.value(board, comp).max(0.1);
        let steps = f64::from(interest(after)) - f64::from(interest(gold));
        let more = f64::from(after) - f64::from(gold);
        let is_weaker = bare < 0.995;
        if !is_weaker && !changes.iter().all(is_clear) {
            return None;
        }
        Some(Attempt {
            gain: bare * INTEREST.powf(steps) * SPENT.powf(more) * hope,
            changes,
            board: next,
            gold: after,
            is_weaker,
        })
    }

    /// Two champions with the same trait, when only both of them together make
    /// the board better.
    fn pair(
        &self,
        comp: Option<&Comp>,
        start: (&[Unit], u32),
        waiting: &[Waiting],
        free: usize,
    ) -> Option<Attempt> {
        let bare = self.places(comp, start.0);
        let outs: Vec<[Option<usize>; 2]> = match free {
            0 => (0..bare.len())
                .flat_map(|at| bare[at + 1..].iter().map(move |other| (at, *other)))
                .map(|(at, other)| [bare[at], other])
                .collect(),
            1 => bare.iter().map(|out| [None, *out]).collect(),
            _ => vec![[None, None]],
        };
        let traits = |unit: &Unit| {
            let known = self.champion_of(unit).into_iter();
            known.flat_map(|at| &self.names.champions[at].traits)
        };
        let mut best: Option<Attempt> = None;
        for (at, (one, _)) in waiting.iter().enumerate() {
            for (other, (two, _)) in waiting.iter().enumerate().skip(at + 1) {
                let shared = traits(one).any(|id| traits(two).any(|same| same == id));
                if one.id == two.id || !shared {
                    continue;
                }
                for [first, second] in &outs {
                    let changes = vec![(at, *first), (other, *second)];
                    let found = self.attempt(comp, start, waiting, changes);
                    let found = found.filter(|found| !found.is_weaker);
                    let top = best.as_ref().map_or(0.0, |best| best.gain);
                    best = found.filter(|found| found.gain > top).or(best);
                }
            }
        }
        best
    }

    /// The best single change.
    fn single(
        &self,
        comp: Option<&Comp>,
        start: (&[Unit], u32),
        waiting: &[Waiting],
        free: usize,
    ) -> Option<Attempt> {
        let outs: Vec<Option<usize>> = if free > 0 {
            vec![None]
        } else {
            self.places(comp, start.0)
        };
        let all = (0..waiting.len()).flat_map(|at| outs.iter().map(move |out| (at, *out)));
        let all = all.filter_map(|change| self.attempt(comp, start, waiting, vec![change]));
        let good = all.filter(|one| free > 0 || one.gain >= WORTH);
        good.reduce(|best, one| if one.gain > best.gain { one } else { best })
    }

    /// Champions on the bench and in the shop that would make the board better.
    /// Nobody with items makes way, because taking them off costs something.
    pub fn swaps(&self, comp: Option<&Comp>) -> Vec<Swap> {
        let Some(level) = self.level.filter(|_| !self.units.is_empty()) else {
            return Vec::new();
        };
        // Those that were sold since the last fight have left a free place.
        let is_there = |unit: &&Unit| {
            let known = self.champion_of(unit);
            known.is_none_or(|at| self.hand.has(at))
        };
        let mut board: Vec<Unit> = self.units.iter().filter(is_there).cloned().collect();
        let (mut all, gold) = (self.waiting(), self.gold.unwrap_or(0));
        let places = |board: &[Unit]| usize::from(level) + extra_places(board);
        let free = |board: &[Unit]| places(board).saturating_sub(board.len());
        let mut found = Vec::new();
        // The board is known from the last fight only. Whoever waits on the bench
        // has a free place by now, or gets it from the game when the next fight
        // begins, so it is not free for the shop. The player only has to know who
        // is the best when there are more of them than places.
        let mut own = all.iter().filter(|(_, price)| price.is_none()).count();
        let is_choice = own > free(&board);
        while own > 0 && free(&board) > 0 {
            let Some(best) = self.single(comp, (&board, gold), &all[..own], 1) else {
                break;
            };
            if is_choice && found.len() < SWAPS {
                found.extend(
                    self.explain(comp, &board, &all, &best)
                        .into_iter()
                        .flatten(),
                );
            }
            for (place, _) in best.changes {
                all.remove(place);
                own -= 1;
            }
            board = best.board;
        }
        // One more copy of somebody who fights is no new champion.
        all.retain(|(one, _)| board.iter().all(|unit| unit.id != one.id));
        let filled = found.clone();
        let (mut now, mut purse, mut waiting) = (board.clone(), gold, all.clone());
        let mut whole = 1.0;
        while found.len() < SWAPS {
            let start = (&now[..], purse);
            let Some(best) = self.single(comp, start, &waiting, free(&now)) else {
                break;
            };
            let Some(swaps) = self.explain(comp, &now, &waiting, &best) else {
                break;
            };
            found.extend(swaps);
            whole *= best.gain;
            for (place, _) in best.changes {
                waiting.remove(place);
            }
            (now, purse) = (best.board, best.gold);
        }
        let start = (&board[..], gold);
        let pair = self.pair(comp, start, &all, free(&board));
        let pair = pair.filter(|pair| pair.gain >= WORTH && pair.gain > whole * TOGETHER);
        let pair = pair.and_then(|pair| self.explain(comp, &board, &all, &pair));
        let Some(pair) = pair else { return found };
        filled.into_iter().chain(pair).take(SWAPS).collect()
    }

    /// The changes in words. None when somebody unknown is part of them, who
    /// has no name to tell.
    fn explain(
        &self,
        comp: Option<&Comp>,
        board: &[Unit],
        waiting: &[Waiting],
        done: &Attempt,
    ) -> Option<Vec<Swap>> {
        let changes = done.changes.iter().map(|&(place, out)| {
            let (new, price) = &waiting[place];
            let new = self.champion_of(new)?;
            let out = match out {
                Some(out) => Some(self.champion_of(&board[out])?),
                None => None,
            };
            let why = if done.is_weaker {
                Gain::Interest(done.gold)
            } else {
                self.gain(comp, (board, &done.board), out, new)?
            };
            Some(Swap {
                out,
                new,
                why,
                price: *price,
            })
        });
        changes.collect()
    }

    /// Items of the plan that somebody else wears while the right champion is
    /// there and has room.
    pub fn misplaced(&self, comp: &Comp) -> Option<Move> {
        let names = self.names;
        let alone = |unit: Unit| strength(&[unit], names);
        let bare = |at: usize, stars: u8| {
            alone(Unit {
                id: names.champions[at].id.clone(),
                stars,
                items: Vec::new(),
            })
        };
        // The golden one comes first, as it is never used up.
        let held = self.items.into_iter().flatten();
        let mut held = held.filter(|(_, count)| **count > 0).map(|(id, _)| id);
        let remover = held.find(|id| names.kind(id) == Some(Kind::Remover));
        let mut best: Option<Move> = None;
        for unit in self.units {
            let Some(from) = self.champion_of(unit).filter(|at| self.hand.has(*at)) else {
                continue;
            };
            let mut spots = comp.board.iter();
            if spots.any(|spot| spot.champion == from && !spot.items.is_empty()) {
                continue;
            }
            let mut found: BTreeMap<usize, Vec<String>> = BTreeMap::new();
            for item in &unit.items {
                let kind = names.kind(item);
                if matches!(kind, None | Some(Kind::Component | Kind::Duplicator(_))) {
                    continue;
                }
                let to = self.use_of(comp, item).and_then(|one| one.champion);
                let Some(to) = to.filter(|to| *to != from && self.hand.has(*to)) else {
                    continue;
                };
                let stars = stars_of(self.hand.copies(to));
                let items = found.entry(to).or_default();
                let fits =
                    items.len() < self.room(Some(comp), to) && self.can_take(Some(comp), to, item);
                if fits && bare(to, stars) >= EQUAL * bare(from, unit.stars) {
                    items.push(item.clone());
                }
            }
            let most = found.into_iter().max_by_key(|(_, items)| items.len());
            let Some((to, items)) = most.filter(|(_, items)| !items.is_empty()) else {
                continue;
            };
            if best
                .as_ref()
                .is_none_or(|one| one.items.len() < items.len())
            {
                let sell = self.planned(Some(comp), from) == 0;
                best = Some(Move {
                    from,
                    to,
                    items,
                    sell,
                    remover: remover.cloned(),
                });
            }
        }
        best
    }
}

/// One of the boards that are tried for many traits.
#[derive(Clone)]
struct Trial {
    /// Champion, stars, traits from emblems, and items that are in the way.
    units: Vec<(usize, u8, Vec<usize>, usize)>,
    changes: Vec<(Option<usize>, usize)>,
    /// Changes are more or less easy to make.
    effort: f32,
    count: usize,
    score: f32,
}

/// The traits that count for an unlock: more than one champion can have them.
struct Common<'a> {
    names: &'a Names,
    ids: Vec<&'a str>,
    /// For each champion.
    of: Vec<Vec<usize>>,
}

impl<'a> Common<'a> {
    fn new(names: &'a Names) -> Self {
        let ids = names.trait_ids().map(String::as_str);
        let ids: Vec<&str> = ids.filter(|id| !names.is_unique(id)).collect();
        let place = |id: &String| ids.iter().position(|other| other == id);
        let champions = names.champions.iter();
        let of = champions.map(|one| one.traits.iter().filter_map(place).collect());
        Self {
            names,
            of: of.collect(),
            ids,
        }
    }

    /// Works out how many traits are on, and how good the board is on the way.
    fn rate(&self, trial: &mut Trial) {
        let mut counts = vec![0_usize; self.ids.len()];
        let mut seen: Vec<usize> = Vec::new();
        let mut items = 0;
        for (champion, _, given, worn) in &trial.units {
            items += worn;
            let new = !seen.contains(champion);
            seen.push(*champion);
            for at in self.of[*champion].iter().filter(|_| new).chain(given) {
                let stars = self.names.counts_stars(self.ids[*at]);
                counts[*at] += if stars {
                    usize::from(trial.stars(*champion))
                } else {
                    1
                };
            }
        }
        let (mut on, mut close) = (0, 0.0);
        for (id, count) in self.ids.iter().zip(counts) {
            let first = self.names.first_step(id).unwrap_or(usize::MAX);
            if count >= first {
                on += 1;
            } else {
                close += count as f32 / first as f32;
            }
        }
        trial.count = on;
        trial.score = 10.0 * on as f32 + 3.0 * close + 0.5 * items as f32 - trial.effort;
    }
}

impl Trial {
    fn stars(&self, champion: usize) -> u8 {
        let same = self.units.iter().filter(|(at, ..)| *at == champion);
        same.map(|(_, stars, ..)| *stars).max().unwrap_or(1)
    }
}

/// How to get so many traits at once with a few changes, for one fight. Only
/// from the level on that has the places for them.
pub fn spread(
    names: &Names,
    units: &[Unit],
    hand: &Hand,
    shop: &Shop,
    level: Option<u8>,
    goal: usize,
) -> Spread {
    let common = Common::new(names);
    let own = units.iter().filter_map(|unit| {
        let champion = names.by_id(&unit.id)?;
        let given = unit.items.iter().filter_map(|item| names.trait_of(item));
        let given = given.filter_map(|id| common.ids.iter().position(|other| *other == id));
        Some((champion, unit.stars, given.collect(), unit.worn()))
    });
    let mut first = Trial {
        units: own.collect(),
        changes: Vec::new(),
        effort: 0.0,
        count: 0,
        score: 0.0,
    };
    common.rate(&mut first);
    let have = first.count;
    let found = |trial: &Trial| Spread {
        have,
        reach: trial.count,
        changes: trial.changes.clone(),
    };
    let Some(level) = level.filter(|_| have < goal && !units.is_empty()) else {
        return found(&first);
    };
    let places = usize::from(level) + extra_places(units);
    // Everyone who could come in, with the effort to get them.
    let new = names.champions.iter().enumerate().filter_map(|(at, one)| {
        let effort = if hand.has(at) {
            0.0
        } else if shop.contains(&Card::Champion(at)) {
            0.5
        } else if one.cost <= 4 && (one.unlock.is_none() || hand.is_unlocked(at)) {
            1.5 + 0.2 * f32::from(one.cost)
        } else {
            return None;
        };
        let stars = stars_of(hand.copies(at));
        (!common.of[at].is_empty()).then_some((at, stars, effort))
    });
    let new: Vec<(usize, u8, f32)> = new.collect();
    let mut best = first.clone();
    let mut trials = vec![first];
    for _ in 0..CHANGES {
        let mut next: Vec<Trial> = Vec::new();
        for trial in &trials {
            for (champion, stars, effort) in &new {
                if trial.units.iter().any(|(at, ..)| at == champion) {
                    continue;
                }
                let is_full = trial.units.len() >= places;
                let outs = if is_full { trial.units.len() } else { 1 };
                for out in 0..outs {
                    let mut one = trial.clone();
                    let unit = (*champion, *stars, Vec::new(), 0);
                    let gone = if is_full {
                        let (gone, ..) = std::mem::replace(&mut one.units[out], unit);
                        // Who has just come in stays.
                        if one.changes.iter().any(|(_, new)| *new == gone) {
                            continue;
                        }
                        Some(gone)
                    } else {
                        one.units.push(unit);
                        None
                    };
                    one.changes.push((gone, *champion));
                    one.effort += effort + 1.0;
                    common.rate(&mut one);
                    next.push(one);
                }
            }
        }
        next.sort_by(|a, b| b.score.total_cmp(&a.score));
        // The same champions in another order are the same board.
        let mut kept: Vec<Vec<usize>> = Vec::new();
        next.retain(|trial| {
            let mut all: Vec<usize> = trial.units.iter().map(|(at, ..)| *at).collect();
            all.sort_unstable();
            let is_new = kept.len() < BOARDS && !kept.contains(&all);
            if is_new {
                kept.push(all);
            }
            is_new
        });
        let better = |one: &&Trial| one.count > best.count;
        let top = next.iter().filter(better);
        if let Some(one) = top.max_by_key(|one| (one.count, Reverse(one.changes.len()))) {
            best = one.clone();
        }
        if best.count >= goal || next.is_empty() {
            break;
        }
        trials = next;
    }
    found(&best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{advice::copies_for, coach::testing::Game, guide::Late};

    fn at(game: &Game, name: &str) -> usize {
        let mut all = game.names.champions.iter();
        all.position(|one| one.name == name).expect(name)
    }

    fn field(game: &mut Game, names: &[(&str, u8)]) {
        for (name, stars) in names {
            let at = at(game, name);
            game.field(at, *stars, &[]);
        }
    }

    /// On the bench.
    fn hold(game: &mut Game, name: &str, copies: u32) {
        let at = at(game, name);
        (0..copies).for_each(|_| game.hand.copy(at));
    }

    #[test]
    fn a_comp_tells_what_it_plays() {
        let game = Game::new();
        let find = |name: &str| {
            let comp = game.guide.comps.iter().find(|comp| comp.name == name);
            played(comp.unwrap(), &game.names)
        };
        let looks: Vec<u8> = find("Qiyana Evelynn Reroll")
            .iter()
            .map(|one| one.look)
            .collect();
        assert!(!looks.is_empty() && looks.is_sorted_by(|a, b| a >= b));
        for comp in &game.guide.comps {
            let played = played(comp, &game.names);
            assert!(played.iter().any(|one| one.look > 1), "{}", comp.name);
            let has_icon = |one: &Active| !game.names.trait_icon(&one.id).is_empty();
            assert!(played.iter().all(has_icon));
        }
    }

    #[test]
    fn traits_count_everyone_once() {
        let mut game = Game::new();
        field(&mut game, &[("Lillia", 2), ("Lillia", 1), ("Gragas", 1)]);
        let lucian = at(&game, "Lucian");
        game.field(lucian, 1, &["DA_IllBeats19_Emblem"]);
        let found = traits(&game.units, &game.names);
        assert_eq!((found["Bodyguard"], found["Illbeats"]), (1, 1));
        // Stars count here, and the better one of the two.
        assert_eq!(found["K/DA"], 3);
    }

    /// From a real match: the same champion fights twice while another one waits.
    #[test]
    fn nobody_should_stand_there_twice() {
        let mut game = Game::new();
        game.level = 3;
        field(&mut game, &[("Lux", 2), ("Annie", 1), ("Annie", 1)]);
        hold(&mut game, "Elise", 1);
        let swaps = game.facts().swaps(None);
        let twice = Swap {
            out: Some(at(&game, "Annie")),
            new: at(&game, "Elise"),
            why: Gain::Step("Ionic Spark".into(), 3),
            price: None,
        };
        // The step of the trait does not matter for the reason.
        assert_eq!((swaps[0].out, swaps[0].new), (twice.out, twice.new));
        assert_eq!(swaps[0].why, Gain::Twice);
        assert_eq!(swaps.len(), 1);
    }

    /// Six Ionic Spark and two Juggernauts, with the seventh on the bench.
    #[test]
    fn a_step_of_a_long_trait_is_worth_a_champion() {
        let mut game = Game::new();
        game.level = 7;
        let six = ["Yunara", "Lux", "Annie", "Briar", "Aurora", "Shyvana"];
        field(&mut game, &six.map(|name| (name, 2)));
        field(&mut game, &[("Taric", 2)]);
        assert!(game.facts().swaps(None).is_empty());
        hold(&mut game, "Elise", 3);
        let swaps = game.facts().swaps(None);
        let step = Swap {
            out: Some(at(&game, "Taric")),
            new: at(&game, "Elise"),
            why: Gain::Step("Ionic Spark".into(), 7),
            price: None,
        };
        assert_eq!(swaps, [step]);
        // With items on it nobody makes way.
        let last = game.units.last_mut().unwrap();
        last.items.push("DA_Deathblade".into());
        let swaps = game.facts().swaps(None);
        assert!(swaps.iter().all(|one| one.out != Some(at(&game, "Taric"))));
    }

    #[test]
    fn a_free_place_gets_somebody() {
        let mut game = Game::new();
        game.level = 4;
        assert!(game.facts().swaps(None).is_empty());
        field(&mut game, &[("Lux", 2), ("Annie", 2), ("Zoe", 1)]);
        // Somebody from the shop is welcome there.
        let briar = at(&game, "Briar");
        game.shop[0] = Card::Champion(briar);
        let swaps = game.facts().swaps(None);
        assert_eq!((swaps[0].out, swaps[0].new), (None, briar));
        // With one on the bench the place is taken, with two there is a choice.
        game.shop[0] = Card::Unread;
        hold(&mut game, "Olaf", 1);
        assert!(game.facts().swaps(None).is_empty());
        hold(&mut game, "Sett", 1);
        let swaps = game.facts().swaps(None);
        assert!(swaps[0].out.is_none() && swaps[0].price.is_none());
    }

    /// From a real match: Taric was bought and stood next to Olaf, and the same
    /// place was promised to Ziggs and Varus until the next fight.
    #[test]
    fn a_place_is_given_away_once() {
        let mut game = Game::new();
        (game.level, game.gold) = (2, 10);
        field(&mut game, &[("Olaf", 1)]);
        let ask = |game: &Game| -> Vec<_> {
            let found = game.facts().swaps(None).into_iter();
            found.map(|one| (one.out, one.new)).collect()
        };
        for (slot, name) in ["Taric", "Ziggs", "Varus"].iter().enumerate() {
            game.shop[slot] = Card::Champion(at(&game, name));
        }
        assert_eq!(ask(&game), [(None, at(&game, "Taric"))]);
        hold(&mut game, "Taric", 1);
        game.shop[0] = Card::Unread;
        assert!(ask(&game).is_empty(), "{:?}", ask(&game));
        // Also when the first champion of the match is sold already.
        game.units = vec![game.unit(at(&game, "Zoe"), 1, &[])];
        assert!(ask(&game).is_empty(), "{:?}", ask(&game));
    }

    #[test]
    fn better_champions_take_over_late() {
        let mut game = Game::new();
        let (vi, taric) = (at(&game, "Vi"), at(&game, "Taric"));
        game.level = 3;
        field(&mut game, &[("Taric", 2), ("Zoe", 3), ("Yorick", 2)]);
        hold(&mut game, "Vi", 1);
        let mut comp = game.comp("fast");
        comp.board.truncate(3);
        for (spot, name) in comp.board.iter_mut().zip(["Taric", "Zoe", "Yorick"]) {
            spot.champion = at(&game, name);
        }
        game.late = vec![Late {
            champion: vi,
            level: None,
            instead: vec![taric],
            items: Vec::new(),
        }];
        // The plan stands, so there is no reason yet.
        assert!(game.facts().swaps(Some(&comp)).is_empty());
        game.level = 9;
        for name in ["Lux", "Annie", "Elise", "Yunara", "Briar", "Sett"] {
            let one = at(&game, name);
            game.field(one, 2, &["DA_Deathblade"]);
        }
        let late = Swap {
            out: Some(taric),
            new: vi,
            why: Gain::Late,
            price: None,
        };
        assert_eq!(game.facts().swaps(Some(&comp)), [late]);
    }

    /// From a real match: Mel is bought, and Bard still wears her items.
    #[test]
    fn items_follow_the_champion_that_they_are_for() {
        let mut game = Game::new();
        let comp = game.comp("fast");
        let carry = comp.carry.unwrap();
        let spot = comp.board.iter().find(|spot| spot.champion == carry);
        let items: Vec<String> = spot.unwrap().items.clone();
        let items: Vec<&str> = items.iter().take(2).map(|id| &**id).collect();
        let holder = at(&game, "Jax");
        game.field(holder, 2, &items);
        assert_eq!(game.facts().misplaced(&comp), None);
        game.hand.copy(carry);
        let found = game.facts().misplaced(&comp).unwrap();
        assert_eq!((found.from, found.to, found.sell), (holder, carry, true));
        assert_eq!(found.items, items);
        // Nobody has to be sold with a remover.
        assert_eq!(found.remover, None);
        let (one, golden) = (
            "DA_Consumable_ItemRemover",
            "DA_Consumable_GoldenItemRemover",
        );
        game.hold(&[one]);
        let remover = |game: &Game| game.facts().misplaced(&comp).unwrap().remover;
        assert_eq!(remover(&game).as_deref(), Some(one));
        // It is nothing to wear.
        assert!(game.facts().items(Some(&comp)).gives.is_empty());
        game.hold(&[golden]);
        assert_eq!(remover(&game).as_deref(), Some(golden));
        // Full already.
        game.field(carry, 1, &["DA_Deathblade", "DA_RedBuff", "DA_LastWhisper"]);
        assert_eq!(game.facts().misplaced(&comp), None);
    }

    /// From a real match: Annie is an Arcanist like Zoe, so she is better than
    /// Ekko there, and she saves the interest. Without another Arcanist Ekko
    /// stays.
    #[test]
    fn the_shop_may_have_somebody_better() {
        let mut game = Game::new();
        let team = [("Zoe", 2), ("Taric", 2), ("Olaf", 2), ("Gragas", 2)];
        field(&mut game, &team);
        field(&mut game, &[("Ekko", 1)]);
        let (annie, ekko) = (at(&game, "Annie"), at(&game, "Ekko"));
        game.level = 5;
        game.shop[2] = Card::Champion(annie);
        game.gold = 49;
        let swap = Swap {
            out: Some(ekko),
            new: annie,
            why: Gain::Step("Arcanist".into(), 2),
            price: Some(2),
        };
        assert_eq!(game.facts().swaps(None), std::slice::from_ref(&swap));
        game.gold = 45;
        assert_eq!(game.facts().swaps(None), [swap]);
        let mut other = Game::new();
        let team = [("Jhin", 2), ("Taric", 2), ("Olaf", 2), ("Gragas", 2)];
        field(&mut other, &team);
        field(&mut other, &[("Ekko", 1)]);
        other.level = 5;
        other.shop[2] = Card::Champion(annie);
        for gold in [45, 49] {
            other.gold = gold;
            assert!(other.facts().swaps(None).is_empty(), "{gold}");
        }
        // Too expensive.
        game.gold = 1;
        assert!(game.facts().swaps(None).is_empty());
        // One that costs more is stronger, and a free place is for anybody.
        let ahri = at(&game, "Ahri");
        game.shop[2] = Card::Champion(ahri);
        game.gold = 9;
        let found = game.facts().swaps(None);
        assert_eq!((found[0].new, found[0].price), (ahri, Some(4)));
        assert!(found[0].out.is_some());
        game.level = 6;
        assert_eq!(game.facts().swaps(None)[0].out, None);
    }

    /// From a real match: somebody without a trait for the board was said to be
    /// stronger, and nothing told why.
    #[test]
    fn a_better_champion_has_a_reason() {
        let mut game = Game::new();
        let team = [("Jhin", 2), ("Taric", 2), ("Olaf", 2), ("Gragas", 2)];
        field(&mut game, &team);
        field(&mut game, &[("Ekko", 1)]);
        (game.level, game.gold) = (5, 20);
        let why = |game: &Game| -> Vec<Gain> {
            let found = game.facts().swaps(None).into_iter();
            found.map(|one| one.why).collect()
        };
        // One gold more in cost is no reason.
        let other = game.names.champions.iter().position(|one| {
            let mut traits = one.traits.iter();
            one.cost == 4 && !traits.any(|id| ["Juggernaut", "Bodyguard"].contains(&&**id))
        });
        game.shop[0] = Card::Champion(other.unwrap());
        let found = why(&game);
        assert!(
            found.iter().all(|one| matches!(one, Gain::Step(..))),
            "{found:?}"
        );
        // A free place is for anybody, and that is the reason.
        game.level = 6;
        let found = why(&game);
        assert!(
            matches!(found[0], Gain::Place | Gain::Step(..)),
            "{found:?}"
        );
        // Two stars on the bench are better than one on the board.
        let mut game = Game::new();
        field(&mut game, &[("Jhin", 2), ("Zoe", 1)]);
        game.level = 2;
        hold(&mut game, "Kai'Sa", 3);
        let swaps = game.facts().swaps(None);
        assert_eq!(swaps[0].why, Gain::Stars(2), "{swaps:?}");
    }

    /// From a real match: Aurora costs more than Kennen, but without him True
    /// Damage collects nothing any more. Somebody else may make way.
    #[test]
    fn a_trait_that_pays_out_later_stays_whole() {
        let mut game = Game::new();
        let team = [
            ("Qiyana", 2),
            ("Ekko", 2),
            ("Kennen", 1),
            ("K'Sante", 1),
            ("Leona", 1),
        ];
        // One of the other tanks makes way, never Kennen.
        let tanks = ["K'Sante", "Leona"].map(|name| at(&game, name));
        field(&mut game, &team);
        game.level = 5;
        game.gold = 50;
        let aurora = at(&game, "Aurora");
        game.shop[2] = Card::Champion(aurora);
        let outs = |game: &Game| -> Vec<_> {
            let found = game.facts().swaps(None);
            found.iter().map(|one| (one.out, one.new)).collect()
        };
        let [(Some(out), new)] = outs(&game)[..] else {
            panic!("{:?}", outs(&game))
        };
        assert!(tanks.contains(&out) && new == aurora);
        // Two of them collect nothing, so Kennen may go.
        let mut game = Game::new();
        let team = [("Ekko", 2), ("Kennen", 1), ("Graves", 1), ("Yorick", 1)];
        field(&mut game, &team);
        (game.level, game.gold) = (4, 60);
        game.shop[2] = Card::Champion(aurora);
        let kennen = at(&game, "Kennen");
        assert_eq!(outs(&game), [(Some(kennen), aurora)]);
    }

    /// From a real match: Viego and Garen fight, and then Annie comes. Only
    /// together with Briar from the bench she makes five Ionic Spark.
    #[test]
    fn two_may_be_better_than_one_after_the_other() {
        let mut game = Game::new();
        (game.level, game.gold) = (5, 20);
        let team = ["Elise", "Viego", "Garen"];
        field(&mut game, &team.map(|name| (name, 1)));
        let (sett, yunara) = (at(&game, "Sett"), at(&game, "Yunara"));
        game.field(sett, 1, &["DA_IonicSpark19_Emblem"]);
        game.field(yunara, 2, &["DA_Deathblade", "DA_LastWhisper"]);
        hold(&mut game, "Briar", 1);
        let before = game.facts().swaps(None);
        assert!(before.iter().all(|one| one.price.is_none()), "{before:?}");
        game.shop[1] = Card::Champion(at(&game, "Annie"));
        let swaps = game.facts().swaps(None);
        let five = Gain::Step("Ionic Spark".into(), 5);
        assert_eq!(swaps.len(), 2, "{swaps:?}");
        assert!(swaps.iter().all(|one| one.why == five), "{swaps:?}");
        let mut outs: Vec<usize> = swaps.iter().filter_map(|one| one.out).collect();
        outs.sort_unstable();
        let mut gone = ["Viego", "Garen"].map(|name| at(&game, name));
        gone.sort_unstable();
        assert_eq!(outs, gone);
        // Without the gold for her everything stays.
        game.gold = 0;
        let poor = game.facts().swaps(None);
        assert!(poor.iter().all(|one| one.why != five), "{poor:?}");
    }

    #[test]
    fn many_traits_need_few_changes() {
        let mut game = Game::new();
        let team = [
            "Taric", "Zoe", "Yorick", "Olaf", "Swain", "Galio", "Lucian", "Jhin", "Amumu",
        ];
        field(&mut game, &team.map(|name| (name, 1)));
        let ask = |game: &Game, level| {
            let shop = Shop::default();
            spread(&game.names, &game.units, &game.hand, &shop, Some(level), 9)
        };
        let found = ask(&game, 9);
        assert!(found.have < 9 && found.reach >= 9, "{found:?}");
        assert!((1..=CHANGES).contains(&found.changes.len()));
        // Amumu has a trait of his own only, so he is the first to go.
        let gone: Vec<usize> = found.changes.iter().filter_map(|(out, _)| *out).collect();
        assert!(gone.contains(&at(&game, "Amumu")), "{found:?}");
        let unique = |champion: usize| {
            let traits = &game.names.champions[champion].traits;
            traits.iter().all(|id| game.names.is_unique(id))
        };
        assert!(found.changes.iter().all(|(_, new)| !unique(*new)));
        // Champions at hand are the easiest ones.
        for (_, new) in &found.changes {
            game.hand.copy(*new);
        }
        assert_eq!(ask(&game, 9).changes.len(), found.changes.len());
        // Two free places: nobody has to go for them.
        let more = ask(&game, 11);
        assert_eq!(more.changes[0].0, None);
    }

    #[test]
    fn the_copies_tell_the_stars() {
        assert_eq!([1, 2, 3, 8, 9].map(stars_of), [1, 1, 2, 2, 3]);
        assert_eq!((copies_for(2), copies_for(3)), (3, 9));
    }
}
