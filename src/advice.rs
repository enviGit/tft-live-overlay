//! What to do next: champions worth buying, how to unlock the missing ones and
//! when to level. Plain rules over what the other modules found out. The rest
//! of the program works without this module.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    board::{spread, traits},
    client::Unit,
    glance::Bought,
    guide::{Comp, Spot},
    lang::{fill, tr},
    names::{Names, Needs},
    screen::{CARDS, Card, Round, Shop},
};

/// Champions named as a way to an unlock. More would not fit in a line.
const WAYS: usize = 3;

/// The champions that the player holds, as far as it can be known: the board
/// comes from the client's file, the bench from watching the shop, and sales
/// from the gold that comes in.
#[derive(Default)]
pub struct Hand {
    copies: BTreeMap<usize, u32>,
    /// Copies among them that a duplicator has probably made.
    guessed: BTreeMap<usize, u32>,
    /// Locked champions that have been in the shop or on the board.
    unlocked: BTreeSet<usize>,
    offer: Offer,
    /// The one before, as the newest may turn out to be a wrong reading.
    last: Offer,
}

/// What speaks for a sale when gold comes in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Proof {
    /// The champion was dragged to the shop, which showed this price.
    Price(u32),
    /// The key that sells was pressed.
    Key,
    /// Nothing else brings gold at this time.
    Calm,
}

/// A shop, from its first look to the next new one.
#[derive(Default)]
struct Offer {
    /// Who was on each card, also after it was bought or could not be read.
    cards: [Option<usize>; CARDS],
    bought: [bool; CARDS],
}

impl Offer {
    /// Whether these cards are what is left of this shop.
    fn is_shown_by(&self, new: &Shop) -> bool {
        let (mut same, mut gone) = (0, 0);
        for (at, card) in new.iter().enumerate() {
            match (*card, self.cards[at]) {
                (Card::Champion(new), Some(old)) if new != old => return false,
                (Card::Champion(_), Some(_)) => same += 1,
                (Card::Empty, Some(_)) if !self.bought[at] => gone += 1,
                _ => {}
            }
        }
        // Hardly anything is left at once: more likely it was covered.
        same > 0 && gone <= 2 * same
    }
}

impl Hand {
    pub fn copies(&self, champion: usize) -> u32 {
        self.copies.get(&champion).copied().unwrap_or(0)
    }

    pub fn has(&self, champion: usize) -> bool {
        self.copies(champion) > 0
    }

    pub fn is_unlocked(&self, champion: usize) -> bool {
        self.unlocked.contains(&champion) || self.has(champion)
    }

    /// A card that disappears while others stay was bought.
    pub fn see_shop(&mut self, new: Shop) {
        // The shop is out of sight, or everything was sold out.
        if new == Shop::default() {
            return;
        }
        if !self.offer.is_shown_by(&new) {
            // Something lay over the shop for a moment, and it is back.
            if self.last.is_shown_by(&new) {
                std::mem::swap(&mut self.offer, &mut self.last);
            } else {
                self.last = std::mem::take(&mut self.offer);
            }
        }
        for (at, card) in new.into_iter().enumerate() {
            match card {
                Card::Champion(champion) => {
                    self.unlocked.insert(champion);
                    self.offer.cards[at] = Some(champion);
                    if std::mem::take(&mut self.offer.bought[at]) {
                        let copies = self.copies.entry(champion).or_default();
                        *copies = copies.saturating_sub(1);
                    }
                }
                Card::Empty if !self.offer.bought[at] => {
                    if let Some(champion) = self.offer.cards[at] {
                        *self.copies.entry(champion).or_default() += 1;
                        self.offer.bought[at] = true;
                    }
                }
                Card::Empty | Card::Unread => {}
            }
        }
    }

    /// Cards that were gone before the shop could be read again.
    pub fn buy(&mut self, cards: &Bought) -> bool {
        let is_from = |offer: &Offer| {
            let mut pairs = cards.iter().zip(&offer.cards);
            pairs.all(|(card, old)| card.is_none() || card == old)
        };
        let offer = if is_from(&self.offer) {
            &mut self.offer
        } else if is_from(&self.last) {
            &mut self.last
        } else {
            return false;
        };
        let mut any = false;
        for (card, bought) in cards.iter().zip(&mut offer.bought) {
            if let Some(champion) = card
                && !std::mem::replace(bought, true)
            {
                *self.copies.entry(*champion).or_default() += 1;
                any = true;
            }
        }
        any
    }

    /// A duplicator is used up, most likely on this champion.
    pub fn copy(&mut self, champion: usize) {
        *self.copies.entry(champion).or_default() += 1;
        *self.guessed.entry(champion).or_default() += 1;
    }

    /// It was only moved around.
    pub fn undo_copy(&mut self, champion: usize) {
        if let Some(guess) = self.guessed.get_mut(&champion).filter(|guess| **guess > 0) {
            *guess -= 1;
            let copies = self.copies.entry(champion).or_default();
            *copies = copies.saturating_sub(1);
        }
    }

    /// Everyone with the number of copies, for tests.
    pub fn all(&self) -> impl Iterator<Item = (usize, u32)> {
        self.copies
            .iter()
            .map(|(champion, copies)| (*champion, *copies))
    }

    /// Gold came in, most likely for a champion. Returns who is gone now.
    pub fn see_sale(
        &mut self,
        gold: u32,
        proof: Proof,
        units: &[Unit],
        comp: Option<&Comp>,
        names: &Names,
    ) -> Vec<usize> {
        let price = match proof {
            Proof::Price(price) => Some(price),
            Proof::Key | Proof::Calm => None,
        };
        let sum = price.filter(|price| *price <= gold).unwrap_or(gold);
        // Everyone who is worth this much, with the copies that would go.
        let mut found: Vec<(u8, usize, u32)> = Vec::new();
        for (at, held) in &self.copies {
            let champion = &names.champions[*at];
            let spots = comp.into_iter().flat_map(|comp| &comp.board);
            let wanted = spots.filter(|spot| spot.champion == *at).map(enough).max();
            let planned = wanted.is_some();
            // What is ready for the plan stays: rather somebody was sold who was
            // never seen.
            let keep = wanted.filter(|wanted| held >= wanted).unwrap_or(0);
            // Without a sign of the player it can be gold from anywhere, and
            // champions of the plan are not what a player sells.
            if planned && proof == Proof::Calm {
                continue;
            }
            let fielded = units.iter().any(|unit| unit.id == champion.id);
            let order = 2 * u8::from(planned) + u8::from(fielded);
            for stars in 1..=3_u8 {
                let size = copies_for(stars);
                let there = held / size % 3;
                let worth = worth(champion.cost, stars);
                // Several of them may be sold between two looks.
                let most = if price.is_some() { there.min(1) } else { there };
                let sold = (1..=most).find(|count| count * worth == sum);
                if let Some(count) = sold.filter(|count| held - count * size >= keep) {
                    found.push((order, *at, count * size));
                    break;
                }
            }
        }
        let Some(first) = found.iter().map(|(order, ..)| *order).min() else {
            return match price {
                Some(_) => Vec::new(),
                None => self.see_sales(gold, proof, comp, names),
            };
        };
        found.retain(|(order, ..)| *order == first);
        // A wrong tip is worse than a missing one, so all that fit are gone. The
        // next fight tells who is still there.
        for (_, at, copies) in &found {
            let held = self.copies.entry(*at).or_default();
            *held = held.saturating_sub(*copies);
        }
        found.into_iter().map(|(_, at, _)| at).collect()
    }

    /// Two different champions that were sold between two looks. Only when no
    /// other two are worth as much.
    fn see_sales(
        &mut self,
        gold: u32,
        proof: Proof,
        comp: Option<&Comp>,
        names: &Names,
    ) -> Vec<usize> {
        let wanted = |at: usize| {
            let spots = comp.into_iter().flat_map(|comp| &comp.board);
            spots.filter(|spot| spot.champion == at).map(enough).max()
        };
        let mut single = Vec::new();
        for (at, held) in &self.copies {
            let wanted = wanted(*at);
            if wanted.is_some() && proof == Proof::Calm {
                continue;
            }
            // What is ready for the plan stays here as well.
            let keep = wanted.filter(|wanted| held >= wanted).unwrap_or(0);
            for stars in 1..=3_u8 {
                let size = copies_for(stars);
                if !(held / size).is_multiple_of(3) && held - size >= keep {
                    single.push((*at, size, worth(names.champions[*at].cost, stars)));
                }
            }
        }
        let mut pairs = Vec::new();
        for (place, one) in single.iter().enumerate() {
            let others = single[place + 1..].iter();
            let fits = others.filter(|other| other.0 != one.0 && other.2 + one.2 == gold);
            pairs.extend(fits.map(|other| [*one, *other]));
        }
        let [pair] = pairs[..] else { return Vec::new() };
        for (at, size, _) in pair {
            let held = self.copies.entry(at).or_default();
            *held = held.saturating_sub(size);
        }
        pair.map(|(at, ..)| at).to_vec()
    }

    pub fn see_board(&mut self, units: &[Unit], names: &Names) {
        let mut board: BTreeMap<usize, (u32, u8)> = BTreeMap::new();
        for unit in units {
            if let Some(champion) = names.by_id(&unit.id) {
                let (copies, stars) = board.entry(champion).or_default();
                *copies += copies_for(unit.stars);
                *stars = unit.stars.max(*stars);
            }
        }
        for (&champion, &(copies, stars)) in &board {
            // The shop does not tell one form of a champion from another, but
            // the board does.
            let name = &names.champions[champion].name;
            let forms = names.champions.iter().enumerate();
            let forms = forms.filter(|(_, one)| one.name == *name);
            let forms = forms.filter(|(at, _)| !board.contains_key(at));
            let bought = forms.filter_map(|(at, _)| self.copies.remove(&at));
            let bought: u32 = bought.sum();
            let known = self.copies.entry(champion).or_default();
            *known += bought;
            let guess = self.guessed.remove(&champion).unwrap_or(0);
            // With that copy there would be one more star.
            if *known >= copies_for(stars + 1) {
                *known = known.saturating_sub(guess);
            }
            *known = copies.max(*known);
        }
    }
}

/// Copies that the plan needs. Two stars are worth it for everyone, three only
/// where it matters.
fn enough(spot: &Spot) -> u32 {
    copies_for(spot.stars.unwrap_or(2).max(2))
}

/// From this level on the comp stands, and better champions are worth a place.
pub const LATE: u8 = 8;

/// Whether three stars of an expensive champion are close. They win a match,
/// whatever the plan says.
pub fn is_near_three(cost: u8, copies: u32) -> bool {
    cost >= 4 && (6..9).contains(&copies)
}

/// Copies that make a champion of this many stars.
pub fn copies_for(stars: u8) -> u32 {
    3_u32.pow(u32::from(stars.clamp(1, 4)) - 1)
}

/// What the shop pays for a champion.
pub fn worth(cost: u8, stars: u8) -> u32 {
    let whole = u32::from(cost) * copies_for(stars);
    if stars > 1 && cost > 1 {
        whole - 1
    } else {
        whole
    }
}

/// Everything the rules look at.
pub struct Facts<'a> {
    pub names: &'a Names,
    pub hand: &'a Hand,
    /// The own board of the last combat.
    pub units: &'a [Unit],
    pub shop: &'a Shop,
    pub comp: Option<&'a Comp>,
    /// Champions that join the comp or take a place in it late in the match.
    pub late: &'a [usize],
    pub level: Option<u8>,
    pub gold: Option<u32>,
    pub round: Option<Round>,
    /// Whether it is time to look for three stars of expensive champions.
    pub hunts: bool,
}

/// Why a champion is worth buying, the best reason first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Why {
    /// The copy that makes this many stars, for the plan.
    Stars(u8),
    /// Unlocks this champion, or brings it one step closer.
    Unlock(usize),
    /// Missing in the plan.
    New,
    /// Holds out until the plan is ready.
    Start,
    /// Makes the finished plan better.
    Late,
    /// One more copy for the plan.
    Copy,
    /// Two stars for a champion outside of the plan.
    Pair,
    /// Better than somebody who fights now.
    Board,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Buy {
    pub slot: usize,
    pub champion: usize,
    pub why: Why,
    /// There is gold for this one after the better ones.
    pub affordable: bool,
}

impl Facts<'_> {
    /// The best buy first.
    pub fn buy(&self, unlocks: &[Unlock]) -> Vec<Buy> {
        let mut found: Vec<Buy> = Vec::new();
        for (slot, card) in self.shop.iter().enumerate() {
            let Card::Champion(champion) = *card else {
                continue;
            };
            // Copies in the same shop count one after the other.
            let picked = found.iter().filter(|buy| buy.champion == champion).count();
            let held = self.held(champion) + picked as u32;
            if let Some(why) = self.reason(champion, held, unlocks) {
                found.push(Buy {
                    slot,
                    champion,
                    why,
                    affordable: true,
                });
            }
        }
        found.sort_by_key(|buy| (buy.why, buy.slot));
        if let Some(mut gold) = self.gold {
            for buy in &mut found {
                let price = u32::from(self.names.champions[buy.champion].cost);
                buy.affordable = gold >= price;
                if buy.affordable {
                    gold -= price;
                }
            }
        }
        found
    }

    /// Copies of a champion in all of its forms.
    fn held(&self, champion: usize) -> u32 {
        let all = 0..self.names.champions.len();
        let forms = all.filter(|at| self.is_same(*at, champion));
        forms.map(|at| self.hand.copies(at)).sum()
    }

    /// The shop does not tell one form of a champion from another.
    fn is_same(&self, one: usize, other: usize) -> bool {
        one == other || self.name(one) == self.name(other)
    }

    fn is_in_late_plan(&self, champion: usize) -> bool {
        self.late.iter().any(|at| self.is_same(*at, champion))
    }

    fn reason(&self, champion: usize, held: u32, unlocks: &[Unlock]) -> Option<Why> {
        let makes = match held + 1 {
            3 => Some(2),
            9 => Some(3),
            _ => None,
        };
        let spots = self.comp.into_iter().flat_map(|comp| &comp.board);
        let spots = spots.filter(|spot| self.is_same(spot.champion, champion));
        let wanted = spots.map(enough).max();
        if wanted.is_some_and(|wanted| held < wanted) {
            return Some(match makes {
                Some(stars) => Why::Stars(stars),
                None if held == 0 => Why::New,
                None => Why::Copy,
            });
        }
        if self.hunts && is_near_three(self.names.champions[champion].cost, held) {
            return Some(makes.map_or(Why::Copy, Why::Stars));
        }
        let early = self.round.is_some_and(|round| round.stage <= 2);
        let starts = |comp: &Comp| comp.early.iter().any(|kit| kit.champion == champion);
        if early && held == 0 && self.comp.is_some_and(starts) {
            return Some(Why::Start);
        }
        let is_late = self.level.is_some_and(|level| level >= LATE);
        if is_late && held < copies_for(2) && self.is_in_late_plan(champion) {
            return Some(makes.map_or(Why::Late, Why::Stars));
        }
        let helped = unlocks.iter().find(|one| one.ways.contains(&champion));
        if let Some(one) = helped.filter(|_| held == 0) {
            return Some(Why::Unlock(one.champion));
        }
        // Next to a plan only for someone who already fights.
        let useful = self.comp.is_none() || self.on_board(champion).is_some();
        (makes == Some(2) && wanted.is_none() && useful).then_some(Why::Pair)
    }

    /// Champions of the plan that are still locked, then the ones asked for.
    pub fn unlocks(&self, asked: &[usize]) -> Vec<Unlock> {
        let plan = self.comp.into_iter().flat_map(|comp| &comp.board);
        let mut wanted: Vec<usize> = plan.map(|spot| spot.champion).collect();
        wanted.extend(asked);
        let mut found: Vec<Unlock> = Vec::new();
        for champion in wanted {
            if found.iter().any(|one| one.champion == champion) {
                continue;
            }
            found.extend(self.unlock(champion));
        }
        found
    }

    fn unlock(&self, champion: usize) -> Option<Unlock> {
        if self.hand.is_unlocked(champion) {
            return None;
        }
        let rule = self.names.champions[champion].unlock.as_ref()?;
        let mut one = Unlock {
            champion,
            rule: rule.text.clone(),
            level: rule
                .level
                .filter(|needed| self.level.is_some_and(|level| level < *needed)),
            now: String::new(),
            ways: Vec::new(),
        };
        match &rule.needs {
            Some(Needs::Champions { count, traits }) => self.count(&mut one, *count, traits),
            Some(Needs::Gold(needed)) => {
                if let Some(gold) = self.gold {
                    one.now = match needed.saturating_sub(gold) {
                        0 => fill(
                            "you have {gold} gold, keep it until combat ends",
                            &[("gold", &gold)],
                        ),
                        missing => fill(
                            "you have {gold} gold, {missing} missing",
                            &[("gold", &gold), ("missing", &missing)],
                        ),
                    };
                }
            }
            Some(Needs::Holder {
                ids,
                traits,
                stars,
                items,
            }) => self.holder(&mut one, ids, traits, (*stars, *items)),
            Some(Needs::Traits(count)) => self.spread(&mut one, *count),
            None => {}
        }
        Some(one)
    }

    fn name(&self, champion: usize) -> &str {
        &self.names.champions[champion].name
    }

    fn list(&self, champions: &[usize]) -> String {
        let names: Vec<&str> = champions.iter().map(|one| self.name(*one)).collect();
        names.join(", ")
    }

    fn on_board(&self, champion: usize) -> Option<&Unit> {
        let id = &self.names.champions[champion].id;
        self.units.iter().find(|unit| unit.id == *id)
    }

    /// So many different champions with one of the traits.
    fn count(&self, one: &mut Unlock, count: usize, traits: &[String]) {
        let champions = self.names.champions.iter().enumerate();
        let fits: Vec<usize> = champions
            .filter(|(_, champion)| champion.traits.iter().any(|name| traits.contains(name)))
            .map(|(at, _)| at)
            .filter(|at| *at != one.champion)
            .collect();
        let (have, mut other): (Vec<usize>, Vec<usize>) =
            fits.into_iter().partition(|at| self.hand.has(*at));
        let on_sale = |at: usize| self.shop.contains(&Card::Champion(at));
        if have.len() >= count {
            let bench = have.iter().filter(|at| self.on_board(**at).is_none());
            let bench: Vec<usize> = bench.copied().collect();
            let fielded = have.len() - bench.len();
            one.now = if fielded >= count {
                ready()
            } else {
                let bench = self.list(&bench);
                fill("you have them all, field {bench}", &[("bench", &bench)])
            };
            other.retain(|at| on_sale(*at));
            if let Some((old, new, gold)) = self.cheaper(&have, &other) {
                let (old, name) = (self.name(old), self.name(new));
                one.now += ". ";
                one.now += &fill(
                    "{new} does the same as {old} and brings you to {gold} gold",
                    &[("new", &name), ("old", &old), ("gold", &gold)],
                );
                one.ways.push(new);
            }
            return;
        }
        // On sale first, then those of the plan, then the cheap ones, where a
        // trait for the board is worth a gold. Locked champions are no help.
        let locked =
            |at: usize| self.names.champions[at].unlock.is_some() && !self.hand.is_unlocked(at);
        other.retain(|at| on_sale(*at) || !locked(*at));
        other.sort_by_key(|at| {
            let price = i32::from(self.names.champions[*at].cost) - self.helps(*at);
            (!on_sale(*at), !self.is_planned(*at), price)
        });
        one.ways.clone_from(&other);
        other.truncate(WAYS);
        let (have, other) = (have.len(), self.list(&other));
        one.now = fill(
            "you have {have}/{count}, buy {other}",
            &[("have", &have), ("count", &count), ("other", &other)],
        );
    }

    fn is_planned(&self, champion: usize) -> bool {
        let mut spots = self.comp.into_iter().flat_map(|comp| &comp.board);
        spots.any(|spot| spot.champion == champion)
    }

    /// How many traits of the board go one step up with this champion.
    fn helps(&self, champion: usize) -> i32 {
        if self.on_board(champion).is_some() {
            return 0;
        }
        let (names, now) = (self.names, traits(self.units, self.names));
        let own = names.champions[champion].traits.iter();
        let own = own.filter(|id| {
            let have = now.get(id.as_str()).copied().unwrap_or(0);
            !names.is_unique(id) && names.next_step(id, have).is_some()
        });
        own.count() as i32
    }

    /// Somebody on sale who costs less than one that nobody needs, when the
    /// difference brings more interest. Tells the gold after it as well.
    fn cheaper(&self, have: &[usize], on_sale: &[usize]) -> Option<(usize, usize, u32)> {
        let gold = self.gold.filter(|gold| *gold < 50)?;
        let names = self.names;
        let spare = have.iter().copied();
        let spare = spare.filter(|at| !self.is_planned(*at) && self.hand.copies(*at) == 1);
        let pairs = spare.flat_map(|old| on_sale.iter().map(move |new| (old, *new)));
        let found = pairs.filter_map(|(old, new)| {
            let saved = names.price(old).checked_sub(names.price(new))?;
            let after = gold + saved;
            (after / 10 > gold / 10).then_some((old, new, after))
        });
        found.max_by_key(|(_, new, after)| (self.helps(*new), *after))
    }

    /// So many traits at once, for one fight.
    fn spread(&self, one: &mut Unlock, count: usize) {
        if self.units.is_empty() {
            return;
        }
        // Without the level there are not enough places for them.
        let level = self.level.filter(|_| one.level.is_none());
        let found = spread(self.names, self.units, self.hand, self.shop, level, count);
        if found.have >= count {
            one.now = ready();
            return;
        }
        one.now = fill(
            "{have} of {count} traits",
            &[("have", &found.have), ("count", &count)],
        );
        if found.reach < count {
            return;
        }
        let changes = found.changes.iter().map(|(out, new)| match out {
            Some(out) => format!("{} → {}", self.name(*out), self.name(*new)),
            None => format!("+ {}", self.name(*new)),
        });
        let changes: Vec<String> = changes.collect();
        let changes = changes.join(", ");
        one.now += ". ";
        one.now += &fill("For one fight: {changes}", &[("changes", &changes)]);
        let new = found.changes.iter().map(|(_, new)| *new);
        one.ways = new.filter(|at| !self.hand.has(*at)).collect();
    }

    /// One champion with enough stars and items.
    fn holder(
        &self,
        one: &mut Unlock,
        ids: &[String],
        traits: &[String],
        (stars, items): (u8, usize),
    ) {
        let champions = self.names.champions.iter().enumerate();
        let fits: Vec<usize> = champions
            .filter(|(_, champion)| {
                ids.contains(&champion.id) || champion.traits.iter().any(|t| traits.contains(t))
            })
            .map(|(at, _)| at)
            .filter(|at| *at != one.champion)
            .collect();
        // The one on the board that is closest to it.
        let best = fits
            .iter()
            .filter_map(|at| Some((*at, self.on_board(*at)?)))
            .max_by_key(|(_, unit)| (unit.stars.min(stars), unit.items.len().min(items)));
        if let Some((at, unit)) = best {
            let mut missing = Vec::new();
            if unit.stars < stars {
                missing.push(format!("{stars}★"));
                one.ways.push(at);
            }
            if unit.items.len() < items {
                let count = items - unit.items.len();
                missing.push(match count {
                    1 => tr("1 item").into(),
                    _ => fill("{count} items", &[("count", &count)]),
                });
            }
            one.now = if missing.is_empty() {
                ready()
            } else {
                let name = self.name(at);
                let missing = missing.join(tr(" and "));
                fill(
                    "{name} needs {missing}",
                    &[("name", &name), ("missing", &missing)],
                )
            };
            return;
        }
        let have: Vec<usize> = fits
            .iter()
            .copied()
            .filter(|at| self.hand.has(*at))
            .collect();
        if let Some(first) = have.first() {
            let name = self.name(*first);
            one.now = fill("field {name}", &[("name", &name)]);
            return;
        }
        let mut ways = fits;
        ways.sort_by_key(|at| self.names.champions[*at].cost);
        one.ways.clone_from(&ways);
        ways.truncate(WAYS);
        let ways = self.list(&ways);
        one.now = fill("buy {ways}", &[("ways", &ways)]);
    }
}

fn ready() -> String {
    tr("done, look for it in the shop").into()
}

/// How to get a locked champion.
#[derive(Clone, Debug, PartialEq)]
pub struct Unlock {
    pub champion: usize,
    /// The rule in words.
    pub rule: String,
    /// The level that is needed first.
    pub level: Option<u8>,
    /// Where the player stands. Empty when no source can tell.
    pub now: String,
    /// Champions that bring it closer when bought.
    pub ways: Vec<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::{Guide, Kit};

    struct Game {
        names: Names,
        hand: Hand,
        units: Vec<Unit>,
        shop: Shop,
        comp: Option<Comp>,
        late: Vec<usize>,
        level: Option<u8>,
        gold: Option<u32>,
        round: Option<Round>,
        hunts: bool,
    }

    impl Game {
        fn new() -> Self {
            Self {
                names: Names::embedded(),
                hand: Hand::default(),
                units: Vec::new(),
                shop: Shop::default(),
                comp: None,
                late: Vec::new(),
                level: Some(7),
                gold: Some(50),
                round: Some(Round { stage: 3, round: 2 }),
                hunts: true,
            }
        }

        fn at(&self, name: &str) -> usize {
            // The Polish names have a curly apostrophe.
            let same = |c: &crate::names::Champion| c.name.replace('\u{2019}', "'") == name;
            self.names.champions.iter().position(same).expect(name)
        }

        fn cards(&self, names: [&str; 5]) -> Shop {
            names.map(|name| match name {
                "" => Card::Empty,
                "?" => Card::Unread,
                name => Card::Champion(self.at(name)),
            })
        }

        fn hold(&mut self, name: &str, copies: u32) {
            let at = self.at(name);
            self.hand.copies.insert(at, copies);
        }

        fn field(&mut self, name: &str, stars: u8, items: usize) {
            let id = self.names.champions[self.at(name)].id.clone();
            let items = vec!["DA_AdaptiveHelm".to_owned(); items];
            self.units.push(Unit { id, stars, items });
            self.hand.see_board(&self.units, &self.names);
        }

        fn facts(&self) -> Facts<'_> {
            Facts {
                names: &self.names,
                hand: &self.hand,
                units: &self.units,
                shop: &self.shop,
                comp: self.comp.as_ref(),
                late: &self.late,
                level: self.level,
                gold: self.gold,
                round: self.round,
                hunts: self.hunts,
            }
        }

        fn buys(&self) -> Vec<(usize, Why)> {
            let facts = self.facts();
            let found = facts.buy(&facts.unlocks(&[]));
            found.iter().map(|buy| (buy.slot, buy.why)).collect()
        }

        fn now(&self, name: &str) -> String {
            let found = self.facts().unlocks(&[self.at(name)]);
            found.first().map(|one| one.now.clone()).unwrap_or_default()
        }

        fn plan(&mut self, spots: &[(&str, Option<u8>)]) {
            let board = spots.iter().enumerate().map(|(col, (name, stars))| Spot {
                champion: self.at(name),
                row: 0,
                col,
                stars: *stars,
                items: Vec::new(),
            });
            self.comp = Some(Comp {
                name: "Test".into(),
                board: board.collect(),
                ..Comp::default()
            });
        }
    }

    #[test]
    fn a_card_that_disappears_was_bought() {
        let mut game = Game::new();
        let (jhin, ahri) = (game.at("Jhin"), game.at("Ahri"));
        let full = game.cards(["Jhin", "Ahri", "Jhin", "Graves", "Elise"]);
        game.hand.see_shop(full);
        assert_eq!(game.hand.copies(jhin), 0);
        // Two at once.
        let less = game.cards(["", "Ahri", "", "Graves", "Elise"]);
        game.hand.see_shop(less);
        assert_eq!((game.hand.copies(jhin), game.hand.copies(ahri)), (2, 0));
        // A new shop has nothing to do with it.
        let new = game.cards(["Ahri", "Ahri", "", "Graves", "Elise"]);
        game.hand.see_shop(new);
        assert_eq!((game.hand.copies(jhin), game.hand.copies(ahri)), (2, 0));
        // Neither has a shop that goes out of sight and comes back.
        game.hand.see_shop(Shop::default());
        game.hand.see_shop(new);
        assert_eq!(game.hand.copies(ahri), 0);
    }

    #[test]
    fn a_card_that_comes_back_was_only_covered() {
        let mut game = Game::new();
        let full = game.cards(["Jhin", "Ahri", "Jhin", "Graves", "Elise"]);
        let covered = game.cards(["Jhin", "", "Jhin", "Graves", "Elise"]);
        game.hand.see_shop(full);
        game.hand.see_shop(covered);
        assert_eq!(game.hand.copies(game.at("Ahri")), 1);
        game.hand.see_shop(full);
        assert_eq!(game.hand.copies(game.at("Ahri")), 0);
        // Unread for a moment: it is still known who that was.
        let unread = game.cards(["Jhin", "?", "Jhin", "Graves", "Elise"]);
        game.hand.see_shop(unread);
        assert_eq!(game.hand.copies(game.at("Ahri")), 0);
        game.hand.see_shop(covered);
        assert_eq!(game.hand.copies(game.at("Ahri")), 1);
    }

    #[test]
    fn a_covered_shop_does_not_hide_who_was_bought() {
        let mut game = Game::new();
        let ahri = game.at("Ahri");
        // From a real match: something over the shop was read as a card.
        let covered = game.cards(["", "Rell", "", "", ""]);
        game.hand
            .see_shop(game.cards(["Jhin", "Ahri", "Zoe", "Graves", "Elise"]));
        game.hand.see_shop(covered);
        let less = game.cards(["Jhin", "", "Zoe", "Graves", "Elise"]);
        game.hand.see_shop(less);
        assert_eq!(game.hand.copies(ahri), 1);
        game.hand.see_shop(covered);
        game.hand.see_shop(less);
        assert_eq!(game.hand.copies(ahri), 1);
        // It would look like four purchases if the card fits by chance.
        game.hand
            .see_shop(game.cards(["Jhin", "Rell", "Zoe", "Graves", "Elise"]));
        game.hand.see_shop(covered);
        let names = ["Jhin", "Zoe", "Graves", "Elise"];
        let sum: u32 = names
            .iter()
            .map(|name| game.hand.copies(game.at(name)))
            .sum();
        assert_eq!(sum, 0);
    }

    #[test]
    fn two_stars_are_enough_unless_the_plan_wants_three() {
        let mut game = Game::new();
        game.plan(&[("Ahri", None), ("Zoe", Some(3))]);
        game.shop = game.cards(["Ahri", "Zoe", "", "", ""]);
        game.field("Ahri", 2, 0);
        game.field("Zoe", 2, 0);
        assert_eq!(game.buys(), [(1, Why::Copy)]);
        // Somebody unknown was sold for just as much as Ahri is worth.
        let ahri = game.at("Ahri");
        let price = worth(game.names.champions[ahri].cost, 2);
        let (comp, names) = (game.comp.as_ref(), &game.names);
        let hand = &mut game.hand;
        hand.see_sale(price, Proof::Price(price), &game.units, comp, names);
        assert_eq!(hand.copies(ahri), 3);
        // A copy too many is sold without harm.
        hand.copies.insert(ahri, 4);
        let cost = u32::from(names.champions[ahri].cost);
        hand.see_sale(cost, Proof::Price(cost), &game.units, comp, names);
        assert_eq!(hand.copies(ahri), 3);
        assert_eq!(game.buys(), [(1, Why::Copy)]);
    }

    #[test]
    fn the_last_copies_of_an_expensive_champion_are_worth_buying() {
        let mut game = Game::new();
        let four = |one: &&crate::names::Champion| one.cost == 4 && one.unlock.is_none();
        let name = game.names.champions.iter().find(four).unwrap().name.clone();
        game.plan(&[(&name, None)]);
        game.shop = game.cards([&name, "", "", "", ""]);
        game.hold(&name, 5);
        assert!(game.buys().is_empty());
        game.hold(&name, 7);
        assert_eq!(game.buys(), [(0, Why::Copy)]);
        // Nobody finds three of them while the others are on level 6.
        game.hunts = false;
        assert!(game.buys().is_empty());
        game.hunts = true;
        game.hold(&name, 8);
        assert_eq!(game.buys(), [(0, Why::Stars(3))]);
    }

    #[test]
    fn late_champions_wait_for_a_high_level() {
        let mut game = Game::new();
        game.plan(&[("Ahri", None)]);
        game.late = vec![game.at("Jhin")];
        game.shop = game.cards(["Jhin", "Zoe", "", "", ""]);
        assert!(game.buys().is_empty());
        game.level = Some(LATE);
        assert_eq!(game.buys(), [(0, Why::Late)]);
        game.hold("Jhin", 2);
        assert_eq!(game.buys(), [(0, Why::Stars(2))]);
        game.hold("Jhin", 3);
        assert!(game.buys().is_empty());
    }

    #[test]
    fn forms_of_a_champion_count_together() {
        let mut game = Game::new();
        let all = game.names.champions.iter().enumerate();
        let forms: Vec<usize> = all
            .filter(|(_, one)| one.name == "Akali")
            .map(|(at, _)| at)
            .collect();
        assert_eq!(forms.len(), 2);
        game.plan(&[("Akali", None)]);
        game.comp.as_mut().unwrap().board[0].champion = forms[1];
        game.shop = game.cards(["Akali", "", "", "", ""]);
        assert_eq!(game.buys(), [(0, Why::New)]);
        game.hand.copies.insert(forms[1], 3);
        assert!(game.buys().is_empty());
        // Bought as the first form, and fielded as the other one.
        game.hand = Hand::default();
        game.hand.copies.insert(forms[0], 1);
        let unit = Unit {
            id: game.names.champions[forms[1]].id.clone(),
            stars: 1,
            items: Vec::new(),
        };
        for _ in 0..2 {
            game.hand
                .see_board(std::slice::from_ref(&unit), &game.names);
            let copies = forms.iter().map(|at| game.hand.copies(*at));
            assert_eq!(copies.collect::<Vec<_>>(), [0, 1]);
        }
    }

    #[test]
    fn a_purchase_counts_once_however_it_is_noticed() {
        let mut game = Game::new();
        let ahri = game.at("Ahri");
        let bought = [None, Some(ahri), None, None, None];
        game.hand
            .see_shop(game.cards(["Jhin", "Ahri", "Zoe", "Graves", "Elise"]));
        assert!(game.hand.buy(&bought));
        game.hand
            .see_shop(game.cards(["Jhin", "", "Zoe", "Graves", "Elise"]));
        assert!(!game.hand.buy(&bought));
        assert_eq!(game.hand.copies(ahri), 1);
        // The new shop was read before the gold told about the old one.
        game.hand
            .see_shop(game.cards(["Elise", "Ahri", "Zoe", "Graves", "Jhin"]));
        game.hand
            .see_shop(game.cards(["Jhin", "Jhin", "Jhin", "Zoe", "Zoe"]));
        assert!(game.hand.buy(&bought));
        assert_eq!(game.hand.copies(ahri), 2);
    }

    #[test]
    fn the_board_counts_in_copies() {
        let mut game = Game::new();
        game.field("Ahri", 2, 0);
        assert_eq!(game.hand.copies(game.at("Ahri")), 3);
        // More on the bench than on the board stays known.
        game.hold("Ahri", 5);
        game.field("Jhin", 1, 0);
        assert_eq!(game.hand.copies(game.at("Ahri")), 5);
    }

    #[test]
    fn the_plan_decides_what_to_buy() {
        let mut game = Game::new();
        game.plan(&[("Ahri", None), ("Jhin", Some(3)), ("Graves", None)]);
        game.shop = game.cards(["Elise", "Ahri", "Jhin", "Graves", "Graves"]);
        game.hold("Jhin", 2);
        game.hold("Graves", 1);
        let expected = [
            (2, Why::Stars(2)),
            // One Graves is there, so the second one in the shop makes two stars.
            (4, Why::Stars(2)),
            (1, Why::New),
            (3, Why::Copy),
        ];
        assert_eq!(game.buys(), expected);
        // Two stars are enough for Graves, but not for Jhin.
        game.hold("Graves", 3);
        game.hold("Jhin", 3);
        assert_eq!(game.buys(), [(1, Why::New), (2, Why::Copy)]);
        game.hold("Jhin", 8);
        assert_eq!(game.buys()[0], (2, Why::Stars(3)));
    }

    #[test]
    fn the_early_board_counts_in_the_first_two_stages() {
        let mut game = Game::new();
        game.plan(&[("Ahri", None)]);
        let early = vec![Kit {
            champion: game.at("Elise"),
            items: Vec::new(),
        }];
        game.comp.as_mut().unwrap().early = early;
        game.shop = game.cards(["Elise", "Jhin", "", "", ""]);
        assert!(game.buys().is_empty());
        game.round = Some(Round { stage: 2, round: 5 });
        assert_eq!(game.buys(), [(0, Why::Start)]);
        game.hold("Elise", 1);
        assert!(game.buys().is_empty());
    }

    #[test]
    fn gold_goes_to_the_best_reason() {
        let mut game = Game::new();
        game.plan(&[("Ahri", None), ("Jhin", None)]);
        game.shop = game.cards(["Ahri", "Jhin", "", "", ""]);
        game.hold("Jhin", 2);
        let cost = |name: &str| u32::from(game.names.champions[game.at(name)].cost);
        game.gold = Some(cost("Jhin") + cost("Ahri") - 1);
        let found = game.facts().buy(&[]);
        let can: Vec<(usize, bool)> = found.iter().map(|b| (b.slot, b.affordable)).collect();
        assert_eq!(can, [(1, true), (0, false)]);
        // Without a plan only a pair is worth a word.
        game.comp = None;
        assert_eq!(game.buys(), [(1, Why::Pair)]);
        // With another plan only when the champion fights already.
        game.plan(&[("Graves", None)]);
        assert!(game.buys().is_empty());
        game.field("Jhin", 1, 0);
        assert_eq!(game.buys(), [(1, Why::Pair)]);
    }

    #[test]
    fn champions_are_worth_their_copies_less_one() {
        assert_eq!((worth(1, 1), worth(1, 2), worth(1, 3)), (1, 3, 9));
        assert_eq!((worth(3, 1), worth(3, 2), worth(3, 3)), (3, 8, 26));
    }

    #[test]
    fn sold_champions_are_gone() {
        let mut game = Game::new();
        let cost = |game: &Game, name: &str| game.names.champions[game.at(name)].cost;
        let (elise, ahri) = (game.at("Elise"), game.at("Ahri"));
        game.plan(&[("Ahri", None)]);
        game.hold("Elise", 2);
        game.hold("Ahri", 1);
        let sell = |game: &mut Game, gold, proof| {
            let (names, comp) = (&game.names, game.comp.as_ref());
            game.hand.see_sale(gold, proof, &game.units, comp, names)
        };
        // Both between two looks.
        let gold = 2 * u32::from(cost(&game, "Elise"));
        assert_eq!(sell(&mut game, gold, Proof::Calm), [elise]);
        assert_eq!(game.hand.copies(elise), 0);
        // Gold alone does not take a champion of the plan away.
        let gold = u32::from(cost(&game, "Ahri"));
        assert!(sell(&mut game, gold, Proof::Calm).is_empty());
        assert_eq!(sell(&mut game, gold + 2, Proof::Price(gold)), [ahri]);
        assert_eq!(game.hand.copies(ahri), 0);
        // The key that sells does.
        game.hold("Ahri", 1);
        assert_eq!(sell(&mut game, gold, Proof::Key), [ahri]);
        assert_eq!(game.hand.copies(ahri), 0);
        // Two stars and a copy: the price tells which of them is gone.
        game.hold("Elise", 4);
        assert_eq!(sell(&mut game, 3, Proof::Price(3)), [elise]);
        assert_eq!(game.hand.copies(elise), 1);
        assert!(sell(&mut game, 77, Proof::Calm).is_empty());
        assert!(sell(&mut game, 77, Proof::Key).is_empty());
        // Two different ones between two looks, a 3-cost and a 4-cost.
        let (viego, garen) = (game.at("Viego"), game.at("Garen"));
        game.hold("Viego", 1);
        game.hold("Garen", 1);
        let mut gone = sell(&mut game, 7, Proof::Calm);
        gone.sort_unstable();
        let mut both = [viego, garen];
        both.sort_unstable();
        assert_eq!(gone, both);
        assert_eq!((game.hand.copies(viego), game.hand.copies(garen)), (0, 0));
    }

    #[test]
    fn unlocks_count_different_champions() {
        let mut game = Game::new();
        // Evelynn wants 3 of K/DA or Renegade.
        game.plan(&[("Evelynn", Some(3))]);
        game.field("Kai'Sa", 1, 0);
        game.field("Qiyana", 1, 0);
        game.shop = game.cards(["Elise", "Graves", "Jhin", "", ""]);
        let now = game.now("Evelynn");
        assert!(now.starts_with("you have 2/3, buy Graves"), "{now}");
        assert_eq!(game.buys(), [(1, Why::Unlock(game.at("Evelynn")))]);
        game.hold("Graves", 1);
        assert_eq!(game.now("Evelynn"), "you have them all, field Graves");
        game.field("Graves", 1, 0);
        assert_eq!(game.now("Evelynn"), ready());
        // Seen in the shop: nothing left to unlock.
        let shop = game.cards(["Evelynn", "Graves", "Jhin", "", ""]);
        game.hand.see_shop(shop);
        assert!(game.facts().unlocks(&[]).is_empty());
    }

    #[test]
    fn one_champion_may_do_for_another() {
        let mut game = Game::new();
        // Zac wants 5 of Beach Pop or Juggernaut.
        for name in ["Taric", "Olaf", "Zoe"] {
            game.field(name, 1, 0);
        }
        game.shop = game.cards(["Ekko", "Annie", "Jhin", "", ""]);
        // Annie costs less, and she is an Arcanist like Zoe.
        let now = game.now("Zac");
        assert!(now.starts_with("you have 3/5, buy Annie, Ekko"), "{now}");
        game.field("Gragas", 1, 0);
        game.field("Ekko", 1, 0);
        game.gold = Some(49);
        let now = game.now("Zac");
        assert!(
            now.ends_with("Annie does the same as Ekko and brings you to 50 gold"),
            "{now}"
        );
        // It has to bring interest.
        game.gold = Some(47);
        assert_eq!(game.now("Zac"), ready());
        game.gold = Some(53);
        assert_eq!(game.now("Zac"), ready());
    }

    #[test]
    fn unlocks_know_gold_items_and_stars() {
        let mut game = Game::new();
        assert_eq!(game.now("Pyke"), "you have 50 gold, 35 missing");
        game.gold = Some(90);
        assert!(game.now("Pyke").contains("keep it"));
        game.level = Some(5);
        let found = game.facts().unlocks(&[game.at("Pyke")]);
        assert_eq!(found[0].level, Some(7));

        assert_eq!(game.now("Tibbers"), "buy Annie");
        game.field("Annie", 1, 0);
        assert_eq!(game.now("Tibbers"), "Annie needs 2★ and 1 item");
        game.units.clear();
        game.field("Annie", 2, 1);
        assert_eq!(game.now("Tibbers"), ready());
        // Nothing but the rule is known here.
        let found = game.facts().unlocks(&[game.at("Gwen")]);
        assert!(found[0].now.is_empty() && !found[0].rule.is_empty());
        // Champions without a lock need no help.
        assert!(game.facts().unlocks(&[game.at("Jhin")]).is_empty());
    }

    #[test]
    fn every_embedded_comp_can_be_followed() {
        let mut game = Game::new();
        for comp in Guide::embedded(&game.names).comps {
            game.comp = Some(comp);
            let locked = game.facts().unlocks(&[]);
            assert!(locked.iter().all(|one| !one.rule.is_empty()));
        }
    }
}
