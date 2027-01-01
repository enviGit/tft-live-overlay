//! Gold and comps: when to roll and how likely it works, which comps fit what
//! the player has, and the hands of Twisted Fate. Plain rules, like `advice`.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
    slice,
};

use crate::{
    advice::{Hand, LATE, copies_for, is_near_three},
    augments::Augments,
    client::{Player, Unit},
    encounters::{Encounter, Favour},
    guide::{Comp, Guide, Late, SITUATIONAL},
    items::{Held, Placed, Use},
    names::{Kind, Names, embedded, local_texts, texts},
    odds::{Chance, Pool, Purse, any, chance, price},
    rivals,
    screen::{Card, Shop},
};

/// Gold that pays the most interest.
const BANK: u32 = 50;
/// XP bought at once, which is also its price.
const XP_STEP: u32 = 4;
/// XP that every round brings by itself.
const ROUND_XP: u32 = 2;
/// Champions to roll for at the same time. More would only hide the rest.
const AIMS: usize = 3;
/// A higher level has to make rolling better by this much.
const BETTER: f32 = 0.02;
/// More at once would only hide the rest.
const FITS: usize = 5;
/// The list is not filled further than this by comps with a single champion.
const WEAK_FITS: usize = 3;
/// The last level of the early game.
pub const EARLY: u8 = 5;
/// So many of the best augments of a guide are gold and prismatic anyway.
const USUAL_GOLD: usize = 4;
const USUAL_PRISMATIC: usize = 2;

pub struct Facts<'a> {
    pub names: &'a Names,
    pub guide: &'a Guide,
    pub augments: &'a Augments,
    pub hand: &'a Hand,
    /// The own board of the last combat.
    pub units: &'a [Unit],
    pub others: &'a [Player],
    /// The partner in Double Up, who buys from the same pool.
    pub mate: Option<&'a Player>,
    pub shop: &'a Shop,
    /// Unknown until the bench was read.
    pub items: Option<&'a Held>,
    pub placed: &'a Placed,
    pub level: Option<u8>,
    pub xp: Option<u32>,
    pub gold: Option<u32>,
    /// Rerolls that cost nothing.
    pub free: u32,
    /// XP for each level, which depends on the encounter.
    pub needed: &'a [u32],
    pub encounter: Option<&'a Encounter>,
    /// Who makes the chosen comp better late in the match.
    pub late: &'a [Late],
    /// Augments that were on offer in this match.
    pub offered: &'a BTreeSet<usize>,
    /// Whether it is time to look for three stars of expensive champions.
    pub hunts: bool,
    /// Two teams of two.
    pub is_duo: bool,
}

/// An expensive champion that is close to three stars.
#[derive(Clone, Debug, PartialEq)]
pub struct Chase {
    pub champion: usize,
    /// Copies that have to come from the shop.
    pub need: u32,
    /// Copies on the boards of others, and how many there are at all.
    pub others: u32,
    pub of: u32,
    /// The others have left enough of them.
    pub is_open: bool,
    /// To find all of them with all the gold.
    pub chance: f32,
}

/// A champion to roll for.
#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    pub champion: usize,
    /// The stars to reach.
    pub stars: u8,
    /// Copies that have to come from the shop for them.
    pub need: u32,
    pub chance: Chance,
    /// Gold for all of these copies on average, with the rerolls.
    pub price: Option<u32>,
    /// The duplicator that makes the last copy.
    pub then: Option<String>,
}

impl Chase {
    /// Whether rolling is about the same stars.
    pub fn is(&self, aim: &Aim) -> bool {
        (self.champion, 3) == (aim.champion, aim.stars)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Money {
    Roll {
        /// The most important one first.
        aims: Vec<Aim>,
        /// Chance that at least one of them shows up.
        any: f32,
        rolls: u32,
        spend: u32,
        keep: u32,
        /// Rerolls on top that cost nothing.
        free: u32,
        /// Buying the next level first: its price and the chance for one of
        /// them afterwards, when that is better.
        level: Option<(u32, f32)>,
    },
    /// Gold that rolling has no use for buys XP.
    Push {
        level: u8,
        /// What is missing to that level, or to the point from which the XP of
        /// the next round does the rest.
        price: u32,
        /// The part of it that costs no interest.
        spend: u32,
        /// Whether the next round does the rest. Buying the last few XP would
        /// waste gold when there is no hurry.
        waits: bool,
        /// The comp has everything that can be rolled for on this level.
        done: bool,
    },
    /// So much is missing to the highest interest.
    Save(u32),
}

/// How well a comp suits what the player has.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// Place in the guide.
    pub comp: usize,
    /// Champions of it that the player has.
    pub have: usize,
    pub of: usize,
    /// Those that it only has in its early game.
    pub early: Vec<usize>,
    /// What else speaks for it, the strongest reason first.
    pub why: Vec<Reason>,
    score: f32,
    /// Enough speaks for it, not a single champion.
    is_strong: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    /// An artifact, a radiant item, an emblem or a duplicator that is there.
    Item(Use),
    /// What the encounter of this match gives.
    Encounter(Favour),
}

impl Reason {
    fn worth(&self) -> f32 {
        match self {
            Self::Item(one) => one.worth,
            Self::Encounter(_) => 1.0,
        }
    }
}

impl Facts<'_> {
    /// Copies of a champion, or of all champions of a price, that somebody has.
    fn gone(&self, counts: impl Fn(usize) -> bool) -> u32 {
        let all = self.others.iter().chain(self.mate);
        let alive = all.filter(|player| player.hp > 0);
        let theirs = alive
            .flat_map(|player| &player.units)
            .filter(|unit| self.names.by_id(&unit.id).is_some_and(&counts))
            .map(|unit| copies_for(unit.stars));
        let all = 0..self.names.champions.len();
        let mine = all.filter(|at| counts(*at)).map(|at| self.hand.copies(at));
        theirs.sum::<u32>() + mine.sum::<u32>()
    }

    /// How many copies of a champion are left, or None when the shop never sells
    /// it.
    fn pool(&self, comp: Option<&Comp>, champion: usize, level: u8) -> Option<Pool> {
        let champions = &self.names.champions;
        let cost = champions[champion].cost;
        let odds = self.guide.odds(level, cost)?;
        // Locked champions are not in the shop. Those of the plan will be.
        let on_sale = |at: &usize| {
            let one = &champions[*at];
            one.cost.min(5) == cost
                && (one.unlock.is_none()
                    || self.hand.is_unlocked(*at)
                    || self.hand.has(*at)
                    || comp.is_some_and(|comp| comp.has(*at)))
        };
        let kinds = (0..champions.len()).filter(on_sale).count() as u32;
        let copies = self.guide.copies(cost);
        let left = copies.saturating_sub(self.gone(|at| at == champion));
        let all = self.gone(|at| champions[at].cost.min(5) == cost);
        Some(Pool {
            odds,
            left,
            all: (copies * kinds).saturating_sub(all).max(left),
        })
    }

    /// Whether the shop never offers a champion yet.
    fn is_locked(&self, champion: usize) -> bool {
        self.names.champions[champion].unlock.is_some() && !self.hand.is_unlocked(champion)
    }

    /// Champions that still need copies, with the stars to reach. The most
    /// important one first: three stars that are close for an expensive one,
    /// then the carry and those with the most items, and at last those that only
    /// a high level brings. Nobody rolls for a locked one.
    fn goals(&self, comp: &Comp) -> Vec<(usize, u8)> {
        let champions = &self.names.champions;
        let planned = comp.board.iter().filter_map(|spot| {
            let stars = match self.hand.copies(spot.champion) {
                0..3 => 2,
                3..9 if spot.stars == Some(3) => 3,
                _ => return None,
            };
            let cost = champions[spot.champion].cost;
            let carry = comp.carry == Some(spot.champion);
            let order = (1, carry, spot.items.len(), cost, spot.champion);
            (cost <= 5).then_some((order, stars))
        });
        let near = (0..champions.len()).filter(|at| {
            let cost = champions[*at].cost;
            self.hunts && cost <= 5 && is_near_three(cost, self.hand.copies(*at))
        });
        let near = near.map(|at| {
            let order = (2, comp.carry == Some(at), 0, champions[at].cost, at);
            (order, 3)
        });
        let is_late = self.level.is_some_and(|level| level > LATE);
        let late = self.late.iter().filter(|_| is_late).map(|one| one.champion);
        let late = late.filter(|at| champions[*at].cost <= 5 && self.hand.copies(*at) < 3);
        let late = late.map(|at| ((0, false, 0, champions[at].cost, at), 2));
        let mut found: Vec<_> = planned.chain(near).chain(late).collect();
        found.sort_unstable_by(|a, b| b.cmp(a));
        let mut all: Vec<(usize, u8)> = Vec::new();
        for ((.., champion), stars) in found {
            let is_new = all.iter().all(|(other, _)| *other != champion);
            if is_new && !self.is_locked(champion) {
                all.push((champion, stars));
            }
        }
        all
    }

    /// What it takes to reach the stars of a goal. None when rolling is no help
    /// any more, or not on this level.
    fn aim(
        &self,
        comp: &Comp,
        (champion, stars): (usize, u8),
        level: u8,
        purse: Purse,
    ) -> Option<(Aim, Pool)> {
        let pool = self.pool(Some(comp), champion, level)?;
        let cost = self.names.champions[champion].cost;
        let mut need = copies_for(stars).checked_sub(self.hand.copies(champion))?;
        // A duplicator waits for the last copy. Used earlier it only makes the
        // others rarer.
        let spare = self.duplicators(cost).filter(|(id, _)| {
            let Some(Kind::Duplicator(limit)) = self.names.kind(id) else {
                return false;
            };
            let meant = self.to_copy(Some(comp), limit);
            meant.is_some_and(|(at, goal, _)| (at, goal) == (champion, stars))
        });
        let mut then = None;
        if let Some((id, count)) = spare {
            // Enough of them, and the advice on items says what to do.
            need = need.checked_sub(count).filter(|need| *need > 0)?;
            then = Some(id.to_owned());
        }
        // Out of reach while others hold the copies.
        if pool.left < need {
            return None;
        }
        let chance = chance(pool, cost.into(), need, purse);
        let aim = Aim {
            champion,
            stars,
            need,
            chance,
            price: price(pool, cost.into(), need),
            then,
        };
        (chance.next > 0.0).then_some((aim, pool))
    }

    /// The expensive champion that is closest to three stars, once the match is
    /// old enough for it.
    pub fn chase(&self, comp: Option<&Comp>) -> Option<Chase> {
        let cost = |at: usize| self.names.champions[at].cost;
        let copies = |at: usize| self.hand.copies(at);
        let near = (0..self.names.champions.len())
            .filter(|at| cost(*at) <= 5 && is_near_three(cost(*at), copies(*at)));
        let champion = near
            .filter(|_| self.hunts)
            .max_by_key(|at| (copies(*at), cost(*at), Reverse(*at)))?;
        let cost = cost(champion);
        let spare = self.duplicators(cost).map_or(0, |(_, count)| count);
        let need = copies_for(3) - copies(champion);
        // Enough duplicators, and the advice on items says what to do.
        let need = need.checked_sub(spare).filter(|need| *need > 0)?;
        let others = [self.others, self.mate.map_or(&[][..], slice::from_ref)];
        let others = others.map(|all| rivals::copies(all, champion, self.names));
        let others = others.iter().sum::<u32>();
        let of = self.guide.copies(cost);
        let purse = Purse {
            gold: self.gold.unwrap_or(0),
            keep: 0,
            free: self.free,
        };
        let pool = self
            .level
            .and_then(|level| self.pool(comp, champion, level));
        Some(Chase {
            champion,
            need,
            others,
            of,
            is_open: others + copies(champion) + need <= of,
            chance: pool.map_or(0.0, |pool| chance(pool, cost.into(), need, purse).all),
        })
    }

    /// XP to the next level. None on the last one.
    fn missing(&self, level: u8) -> Option<u32> {
        let needed = self.needed.get(usize::from(level).checked_sub(1)?)?;
        Some(needed.saturating_sub(self.xp.unwrap_or(0)))
    }

    /// What the next level costs right now.
    fn next_level(&self, level: u8) -> Option<u32> {
        Some(self.missing(level)?.div_ceil(XP_STEP) * XP_STEP)
    }

    /// What the next level costs without a hurry, and whether the next round
    /// brings the last XP.
    fn slow_level(&self, level: u8) -> Option<(u32, bool)> {
        let missing = self.missing(level)?;
        let last = missing % XP_STEP;
        if self.xp.is_some() && (1..=ROUND_XP).contains(&last) {
            return Some((missing - last, true));
        }
        Some((self.next_level(level)?, false))
    }

    /// Rerolls spend what is above the highest interest from their level on;
    /// the others save until level 8 and spend it all there. Gold that has
    /// nothing to do goes into levels.
    pub fn money(&self, comp: &Comp) -> Option<Money> {
        let (gold, level) = (self.gold?, self.level?);
        let (from, keep, least) = match comp.tempo.as_deref()? {
            "reroll1" => (5, BANK, 2),
            "reroll2" => (6, BANK, 2),
            "reroll3" => (7, BANK, 2),
            _ => (LATE, 0, 20),
        };
        let save = || (gold < BANK).then(|| Money::Save(BANK - gold));
        let push = |done| {
            let spare = gold.checked_sub(BANK)? / XP_STEP * XP_STEP;
            let (price, waits) = self.slow_level(level)?;
            (spare > 0 || price == 0).then_some(Money::Push {
                level: level + 1,
                price,
                spend: spare.min(price),
                waits,
                done,
            })
        };
        if level < from {
            return push(false).or_else(save);
        }
        let spend = gold.saturating_sub(keep);
        let spend = if spend < least { 0 } else { spend };
        let purse = Purse {
            gold,
            // Free cards need gold only for what is bought from them.
            keep: if spend > 0 { keep } else { gold },
            free: self.free,
        };
        let goals = self.goals(comp);
        let any_goal = |level, purse: Purse| {
            let found = goals
                .iter()
                .filter_map(|goal| self.aim(comp, *goal, level, purse));
            let (aims, pools): (Vec<Aim>, Vec<Pool>) = found.take(AIMS).unzip();
            let any = any(&pools, purse.rolls());
            (aims, any)
        };
        // Whether there is anything to roll for does not depend on the gold.
        let rich = Purse {
            gold: 100,
            keep: 0,
            free: 0,
        };
        if any_goal(level, rich).0.is_empty() {
            return push(true).or_else(save);
        }
        let (aims, likely) = any_goal(level, purse);
        if aims.is_empty() {
            return save();
        }
        let better = self.next_level(level).and_then(|price| {
            let rest = Purse {
                gold: gold - Some(price).filter(|price| *price <= spend)?,
                ..purse
            };
            let (_, after) = any_goal(level + 1, rest);
            (after > likely + BETTER).then_some((price, after))
        });
        Some(Money::Roll {
            aims,
            any: likely,
            rolls: purse.rolls(),
            spend,
            keep: if spend > 0 { keep } else { 0 },
            free: self.free,
            level: better,
        })
    }

    /// Duplicators on the bench for a champion of this price: the first one, and
    /// how many there are.
    pub fn duplicators(&self, cost: u8) -> Option<(&str, u32)> {
        let held = self.items.into_iter().flatten();
        let mut found = held.filter(|(id, count)| {
            let kind = self.names.kind(id);
            **count > 0 && matches!(kind, Some(Kind::Duplicator(limit)) if cost <= limit)
        });
        let (id, count) = found.next()?;
        let more: u32 = found.map(|(_, count)| u32::from(*count)).sum();
        Some((id, u32::from(*count) + more))
    }

    /// Special items that the player has, wherever they are.
    fn specials(&self) -> Vec<&str> {
        let worn = self.units.iter().flat_map(|unit| &unit.items);
        let placed = self.placed.finished.iter().map(|one| &one.item);
        let held = self.items.into_iter().flatten();
        let held = held.filter(|(_, count)| **count > 0).map(|(id, _)| id);
        let mut all: Vec<&str> = worn.chain(placed).chain(held).map(|id| &**id).collect();
        all.retain(|id| {
            let kind = self.names.kind(id);
            let usual = [Kind::Component, Kind::Finished, Kind::Remover];
            kind.is_some_and(|kind| !usual.contains(&kind))
        });
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Whether the encounter of this match suits a comp, from 0 to 1. There are
    /// no numbers for it, so it follows from what the encounter gives and what
    /// the comp needs.
    fn favour(&self, comp: &Comp) -> Option<(Favour, f32)> {
        let favour = self.encounter?.favour?;
        let tempo = comp.tempo.as_deref().unwrap_or_default();
        let augments = |rarity, usual| {
            let known = comp.augments.iter();
            let count = known.filter(|id| self.augments.rarity(id) == Some(rarity));
            count.count().saturating_sub(usual) as f32 / 2.0
        };
        let fit = match favour {
            Favour::GoldAugments => augments("Gold", USUAL_GOLD),
            Favour::PrismaticAugments => augments("Prismatic", USUAL_PRISMATIC),
            Favour::Reroll(cost) => {
                let found = tempo
                    .strip_prefix("reroll")
                    .and_then(|cost| cost.parse().ok());
                let same = |found: u8| cost.is_none_or(|cost| cost == found);
                f32::from(u8::from(found.is_some_and(same)))
            }
            Favour::Levels => f32::from(u8::from(tempo == "fast")),
            Favour::Emblems => {
                let emblem = |id: &String| self.names.trait_of(id).is_some();
                let mut worn = comp.board.iter().flat_map(|spot| &spot.items);
                let has = comp.core.as_ref().is_some_and(emblem) || worn.any(emblem);
                f32::from(u8::from(has))
            }
            Favour::Items => {
                let holders = comp.board.iter().filter(|spot| spot.items.len() >= 3);
                holders.count().saturating_sub(2) as f32 / 2.0
            }
        };
        (fit > 0.0).then_some((favour, fit.min(1.0)))
    }

    fn fit(&self, at: usize, comp: &Comp) -> Fit {
        let champions = comp.champions();
        let has = |at: &&usize| self.hand.has(**at);
        let on_sale = |at: &&usize| !has(at) && self.shop.contains(&Card::Champion(**at));
        let have = champions.iter().filter(has).count();
        let early = comp.early.iter().map(|kit| kit.champion);
        let mut early: Vec<usize> = early.filter(|at| !champions.contains(at)).collect();
        early.sort_unstable();
        early.dedup();
        let sold = champions.iter().chain(&early).filter(on_sale).count();
        early.retain(|at| self.hand.has(*at));
        // The shop has what is missing for two stars.
        let pairs = champions.iter().chain(&early).filter(|at| {
            let cards = self.shop.iter();
            let cards = cards.filter(|card| **card == Card::Champion(**at)).count() as u32;
            let copies = self.hand.copies(**at);
            (1..3).contains(&copies) && copies + cards >= 3
        });
        let pairs = pairs.count();
        // The guide's board for the early game is worth most while it is early.
        let is_early = self.level.is_none_or(|level| level <= EARLY);
        let early_worth = if is_early { 0.7 } else { 0.3 };
        let duo = self.guide.duo(at).filter(|_| self.is_duo);
        let tier = match duo.map_or(&*comp.tier, |duo| duo.tier) {
            "S" => 0.6,
            "A" => 0.4,
            "B" => 0.2,
            "X" => -0.5,
            _ => 0.0,
        };
        let carry = comp.carry.is_some_and(|at| self.hand.has(at));
        let specials = self.specials().into_iter();
        let specials = specials.filter_map(|id| self.use_of(comp, id));
        let mut why: Vec<Reason> = specials.map(Reason::Item).collect();
        let favour = self.favour(comp);
        why.extend(favour.map(|(favour, _)| Reason::Encounter(favour)));
        why.sort_by(|a, b| b.worth().total_cmp(&a.worth()));
        let extra = why.iter().map(|one| match one {
            Reason::Item(one) => one.worth,
            Reason::Encounter(_) => favour.map_or(0.0, |(_, fit)| fit),
        });
        Fit {
            comp: at,
            have,
            of: champions.len(),
            is_strong: 2 * (have + early.len() + pairs) + sold >= 4 && have + early.len() > 0
                || !why.is_empty(),
            score: have as f32
                + 0.3 * sold as f32
                + 0.5 * pairs as f32
                + early_worth * early.len() as f32
                + 0.5 * self.covered(comp) as f32
                + extra.sum::<f32>()
                + if carry { 0.5 } else { 0.0 }
                + tier,
            early,
            why,
        }
    }

    /// Whether a situational comp has the augment or the item that it is made
    /// for. The program sees which augments were on offer, not which was taken.
    fn is_open(&self, comp: &Comp) -> bool {
        let needs = comp.needs.iter();
        let mut needs = needs.filter_map(|id| self.augments.by_id(id));
        comp.tier != SITUATIONAL
            || needs.any(|at| self.offered.contains(&at))
            || comp
                .core
                .as_deref()
                .is_some_and(|core| self.specials().contains(&core))
    }

    /// Comps that go well with what is there, the best first and only one for
    /// each carry. One good reason counts as much as two champions. A few that
    /// have a single champion fill the list up.
    pub fn fits(&self) -> Vec<Fit> {
        let comps = self.guide.comps.iter().enumerate();
        let mut found: Vec<Fit> = comps
            .filter(|(_, comp)| self.is_open(comp))
            .map(|(at, comp)| self.fit(at, comp))
            .filter(|fit| fit.is_strong || fit.have + fit.early.len() > 0)
            .collect();
        found.sort_by(|a, b| {
            let strong = b.is_strong.cmp(&a.is_strong);
            strong.then(b.score.total_cmp(&a.score))
        });
        let (mut carries, mut leads) = (Vec::new(), Vec::new());
        found.retain(|fit| {
            let carry = self.guide.comps[fit.comp].carry;
            let lead = self.guide.lead(fit.comp);
            let new = !leads.contains(&lead) && (carry.is_none() || !carries.contains(&carry));
            leads.push(lead);
            carries.push(carry);
            new
        });
        let mut place = 0;
        found.retain(|fit| {
            place += 1;
            place <= if fit.is_strong { FITS } else { WEAK_FITS }
        });
        found
    }

    /// The first of the fitting comps that is clearly closer than the chosen one.
    pub fn plan_b(&self, chosen: usize, fits: &[Fit]) -> Option<Fit> {
        let comps = &self.guide.comps;
        let own = self.fit(chosen, comps.get(chosen)?);
        let closer = |fit: &&Fit| {
            comps[fit.comp].carry != comps[chosen].carry
                && self.guide.lead(fit.comp) != self.guide.lead(chosen)
                && fit.have >= own.have + 2
                && fit.score > own.score
        };
        fits.iter().find(closer).cloned()
    }
}

/// The hands that Twisted Fate pays for when they are in the shop.
pub struct Fate {
    dealer: Option<usize>,
    /// Champions that count for the special hands.
    cards: BTreeMap<String, Vec<usize>>,
    /// Name and reward.
    hands: BTreeMap<String, (String, String)>,
}

impl Fate {
    pub fn embedded(names: &Names) -> Self {
        let data = &embedded()["fate"];
        let cards = data["cards"].as_object().into_iter().flatten();
        let hands = data["hands"].as_object().into_iter().flatten();
        let places = |ids| {
            let ids = texts(ids).into_iter();
            ids.filter_map(|id| names.by_id(&id)).collect()
        };
        Self {
            dealer: data["dealer"].as_str().and_then(|id| names.by_id(id)),
            cards: cards.map(|(key, ids)| (key.clone(), places(ids))).collect(),
            hands: hands
                .filter_map(|(key, hand)| {
                    let hand: [String; 2] = local_texts(hand).try_into().ok()?;
                    Some((key.clone(), hand.into()))
                })
                .collect(),
        }
    }

    /// Name and reward of the best hand in the shop. It pays only while Twisted
    /// Fate is on the board, which is known from the last fight.
    pub fn hand(
        &self,
        shop: &Shop,
        units: &[Unit],
        hand: &Hand,
        names: &Names,
    ) -> Option<&(String, String)> {
        let dealer = self.dealer?;
        let mut known = units.iter().filter_map(|unit| names.by_id(&unit.id));
        if !known.any(|at| at == dealer) || !hand.has(dealer) {
            return None;
        }
        self.hands.get(self.best(shop, names)?)
    }

    fn best(&self, shop: &Shop, names: &Names) -> Option<&'static str> {
        let cards: Vec<Option<usize>> = shop
            .iter()
            .map(|card| match card {
                Card::Champion(at) => Some(*at),
                _ => None,
            })
            .collect();
        let of = |key: &str| self.cards.get(key).map_or(&[][..], |cards| cards);
        let count = |key: &str| {
            let fits = cards.iter().flatten().filter(|at| of(key).contains(at));
            fits.count()
        };
        let kinds = |key: &str| {
            let fits = of(key).iter().filter(|at| cards.contains(&Some(**at)));
            fits.count()
        };
        let seven = |card: &Option<usize>| card.is_some_and(|at| of("sevens").contains(&at));
        if count("graves") >= 4 {
            return Some("graves");
        }
        if count("jhins") == 4 {
            return Some("jhins");
        }
        if cards.windows(3).any(|three| three.iter().all(seven)) {
            return Some("sevens");
        }
        if kinds("royal") >= 5 {
            return Some("royal");
        }
        if !of("fire").is_empty() && kinds("fire") == of("fire").len() {
            return Some("fire");
        }
        let costs: Vec<u8> = cards
            .iter()
            .flatten()
            .map(|at| names.champions[*at].cost)
            .collect();
        let same = costs
            .iter()
            .map(|cost| costs.iter().filter(|other| *other == cost).count());
        match same.max()? {
            5.. => Some("five"),
            4 => Some("four"),
            3 => Some("three"),
            _ => None,
        }
    }
}

/// A match to try the rules on.
#[cfg(test)]
pub mod testing {
    use super::*;

    pub struct Game {
        pub names: Names,
        pub guide: Guide,
        pub augments: Augments,
        pub encounter: Option<Encounter>,
        pub needed: Vec<u32>,
        pub hand: Hand,
        pub units: Vec<Unit>,
        pub others: Vec<Player>,
        pub mate: Option<Player>,
        pub items: Held,
        pub placed: Placed,
        pub shop: Shop,
        pub level: u8,
        pub gold: u32,
        pub free: u32,
        pub late: Vec<Late>,
        pub offered: BTreeSet<usize>,
        pub hunts: bool,
    }

    impl Game {
        pub fn new() -> Self {
            let names = Names::embedded();
            Self {
                guide: Guide::embedded(&names),
                augments: Augments::embedded(),
                encounter: None,
                needed: names.xp.clone(),
                names,
                hand: Hand::default(),
                units: Vec::new(),
                others: Vec::new(),
                mate: None,
                items: Held::new(),
                placed: Placed::default(),
                shop: Shop::default(),
                level: 6,
                gold: 70,
                free: 0,
                late: Vec::new(),
                offered: BTreeSet::new(),
                hunts: true,
            }
        }

        pub fn facts(&self) -> Facts<'_> {
            Facts {
                names: &self.names,
                guide: &self.guide,
                augments: &self.augments,
                encounter: self.encounter.as_ref(),
                needed: &self.needed,
                hand: &self.hand,
                units: &self.units,
                others: &self.others,
                mate: self.mate.as_ref(),
                shop: &self.shop,
                items: Some(&self.items),
                placed: &self.placed,
                level: Some(self.level),
                xp: Some(0),
                gold: Some(self.gold),
                free: self.free,
                late: &self.late,
                offered: &self.offered,
                hunts: self.hunts,
                is_duo: false,
            }
        }

        pub fn unit(&self, champion: usize, stars: u8, items: &[&str]) -> Unit {
            Unit {
                id: self.names.champions[champion].id.clone(),
                stars,
                items: items.iter().map(|id| (*id).to_owned()).collect(),
            }
        }

        pub fn field(&mut self, champion: usize, stars: u8, items: &[&str]) {
            self.units.push(self.unit(champion, stars, items));
            self.hand.see_board(&self.units, &self.names);
        }

        pub fn hold(&mut self, parts: &[&str]) {
            for part in parts {
                *self.items.entry((*part).to_owned()).or_default() += 1;
            }
        }

        pub fn comp(&self, tempo: &str) -> Comp {
            let found = |comp: &&Comp| comp.tempo.as_deref() == Some(tempo);
            self.guide.comps.iter().find(found).unwrap().clone()
        }

        pub fn cards(&self, names: [&str; 5]) -> Shop {
            names.map(|name| {
                let same = |c: &crate::names::Champion| c.name.replace('\u{2019}', "'") == name;
                let at = self.names.champions.iter().position(same);
                at.map_or(Card::Unread, Card::Champion)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{testing::Game, *};
    use crate::{encounters::Encounters, guide::Kit, items::Cause};

    /// A comp that is built around an emblem.
    fn comp_with(emblem: &str, game: &Game) -> Comp {
        let found = game.guide.comps.iter().find(|comp| {
            let mut worn = comp.board.iter().flat_map(|spot| &spot.items);
            worn.any(|item| item == emblem)
        });
        found.cloned().unwrap_or_else(|| {
            let mut comp = game.guide.comps[0].clone();
            comp.core = Some(emblem.into());
            comp
        })
    }

    #[test]
    fn special_items_speak_for_a_comp() {
        let mut game = Game::new();
        let emblem = "DA_KDA19_Emblem";
        let comp = comp_with(emblem, &game);
        game.guide.comps = vec![game.guide.comps[1].clone(), comp];
        assert!(game.facts().fits().is_empty());
        game.hold(&[emblem]);
        let fits = game.facts().fits();
        assert_eq!((fits[0].comp, fits[0].have), (1, 0));
        let [Reason::Item(one), ..] = &fits[0].why[..] else {
            panic!("no reason")
        };
        assert_eq!((&*one.item, &one.cause), (emblem, &Cause::Guide));
        // Components and ordinary items are part of every comp.
        game.items.clear();
        game.hold(&["DA_Deathblade", "DA_Component_BFSword"]);
        assert!(game.facts().specials().is_empty());
        // Worn by somebody it still counts.
        game.field(0, 1, &["DA_DeathbladeRadiant"]);
        assert_eq!(game.facts().specials(), ["DA_DeathbladeRadiant"]);
    }

    #[test]
    fn the_encounter_speaks_for_comps_that_use_it() {
        let mut game = Game::new();
        let ask = |game: &mut Game, id: &str, comp: &Comp| {
            let all = Encounters::embedded();
            let at = all.by_id(id).unwrap();
            game.encounter = all.into_list().into_iter().nth(at);
            game.facts().favour(comp)
        };
        let reroll = game.comp("reroll2");
        let fast = game.comp("fast");
        let rolls = "DA_19_RerollSubscription";
        let found = ask(&mut game, rolls, &reroll);
        assert_eq!(found, Some((Favour::Reroll(None), 1.0)));
        assert_eq!(ask(&mut game, rolls, &fast), None);
        let levels = "DA_19_CheaperLevels";
        let found = ask(&mut game, levels, &fast);
        assert_eq!(found, Some((Favour::Levels, 1.0)));
        assert_eq!(ask(&mut game, levels, &reroll), None);
        let comp = game.guide.comps.iter().position(|comp| *comp == fast);
        ask(&mut game, levels, &fast);
        let fits = game.facts().fits();
        let fit = fits.iter().find(|fit| Some(fit.comp) == comp).unwrap();
        assert_eq!(fit.why, [Reason::Encounter(Favour::Levels)]);
    }

    /// Everyone to roll for with the copies that are missing.
    fn aims(game: &Game, comp: &Comp) -> Vec<(usize, u8, u32)> {
        let Some(Money::Roll { aims, .. }) = game.facts().money(comp) else {
            return Vec::new();
        };
        let aims = aims.iter();
        aims.map(|one| (one.champion, one.stars, one.need))
            .collect()
    }

    /// Chance for the next copy of the most important champion.
    fn next(game: &Game, comp: &Comp) -> f32 {
        match game.facts().money(comp) {
            Some(Money::Roll { aims, .. }) => aims[0].chance.next,
            _ => 0.0,
        }
    }

    #[test]
    fn rerolls_keep_the_interest() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        assert_eq!(aims(&game, &comp)[0], (carry, 2, 3));
        game.field(carry, 1, &[]);
        let Some(Money::Roll {
            aims,
            any,
            rolls,
            spend,
            keep,
            ..
        }) = game.facts().money(&comp)
        else {
            panic!("no roll");
        };
        assert_eq!((spend, keep, rolls), (20, 50, 10));
        assert_eq!((aims[0].champion, aims[0].need), (carry, 2));
        // Whoever else is missing is on the list as well.
        assert_eq!(aims.len(), AIMS);
        let one = aims[0].chance;
        assert!(any > one.next && one.next > one.all, "{any} {one:?}");
        assert!(aims[0].price.unwrap() > 4);
        // Free rerolls make it more likely.
        game.free = 8;
        assert!(next(&game, &comp) > one.next);
        // They are worth something without spare gold, too.
        game.gold = 30;
        let only = game.facts().money(&comp);
        assert!(matches!(
            only,
            Some(Money::Roll {
                spend: 0,
                keep: 0,
                rolls: 8,
                ..
            })
        ));
        (game.gold, game.free) = (70, 0);
        // Others who hold it make it harder.
        let rival = Player {
            name: "A".into(),
            hp: 50,
            units: vec![game.unit(carry, 3, &[]), game.unit(carry, 3, &[])],
        };
        game.others = vec![rival];
        let less = next(&game, &comp);
        assert!(less > 0.0 && less < one.next);
        game.level = 5;
        game.gold = 38;
        assert_eq!(game.facts().money(&comp), Some(Money::Save(12)));
        // The others spend it all on level 8.
        let fast = Comp {
            tempo: Some("fast".into()),
            ..comp.clone()
        };
        game.level = 8;
        let found = game.facts().money(&fast);
        assert!(matches!(
            found,
            Some(Money::Roll {
                spend: 38,
                keep: 0,
                ..
            })
        ));
    }

    #[test]
    fn nobody_rolls_for_copies_that_are_gone() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        game.field(carry, 2, &[]);
        let all = game.guide.copies(game.names.champions[carry].cost);
        let hold = |game: &Game, copies: u32| Player {
            name: "A".into(),
            hp: 50,
            units: (0..copies).map(|_| game.unit(carry, 1, &[])).collect(),
        };
        let rolls = |game: &Game| aims(game, &comp).contains(&(carry, 3, 6));
        // Three are here and six are missing.
        game.others = vec![hold(&game, all - 9)];
        assert!(rolls(&game));
        game.others = vec![hold(&game, all - 8)];
        assert!(!rolls(&game));
        // The partner buys from the same pool.
        game.mate = game.others.pop();
        assert!(!rolls(&game));
    }

    /// From a real match: level 7, three copies of a 3-cost, a few gold more
    /// than the interest needs. The answer was 0% for everything.
    #[test]
    fn a_single_reroll_is_worth_something() {
        let mut game = Game::new();
        let comp = game.comp("reroll3");
        let mut spots = comp.board.iter();
        let three = |spot: &&crate::guide::Spot| {
            spot.stars == Some(3) && game.names.champions[spot.champion].cost == 3
        };
        let champion = spots.find(three).unwrap().champion;
        (game.level, game.gold) = (7, 52);
        game.field(champion, 2, &[]);
        let Some(Money::Roll { aims, .. }) = game.facts().money(&comp) else {
            panic!("no roll");
        };
        let one = aims.iter().find(|one| one.champion == champion).unwrap();
        assert_eq!((one.stars, one.need), (3, 6));
        assert!(one.chance.next > 0.1, "{one:?}");
        assert!(one.price.unwrap() > 60, "{one:?}");
    }

    #[test]
    fn gold_without_a_goal_goes_into_levels() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        // Too early to roll, and more gold brings no more interest.
        (game.level, game.gold) = (5, 63);
        let price = game.needed[4];
        let push = |level, price: u32, spend, done| Money::Push {
            level,
            price: price.div_ceil(4) * 4,
            spend,
            waits: false,
            done,
        };
        assert_eq!(
            game.facts().money(&comp),
            Some(push(6, price, price.min(12), false))
        );
        // Everybody is finished.
        for spot in &comp.board {
            game.field(spot.champion, 3, &[]);
        }
        (game.level, game.gold) = (8, 70);
        let price = game.needed[7];
        assert_eq!(game.facts().money(&comp), Some(push(9, price, 20, true)));
        game.gold = 40;
        assert_eq!(game.facts().money(&comp), Some(Money::Save(10)));
        // From level 9 on there are better champions to look for.
        let late = (0..game.names.champions.len()).find(|at| {
            let one = &game.names.champions[*at];
            one.cost == 5 && one.unlock.is_none() && !game.hand.has(*at)
        });
        game.late = vec![Late {
            champion: late.unwrap(),
            level: Some(9),
            instead: Vec::new(),
            items: Vec::new(),
        }];
        assert!(aims(&game, &comp).is_empty());
        (game.level, game.gold) = (9, 80);
        assert_eq!(aims(&game, &comp), [(late.unwrap(), 2, 3)]);
        game.late.clear();
        // There is nothing above the last level.
        (game.level, game.gold) = (10, 90);
        assert_eq!(game.facts().money(&comp), None);
    }

    /// The shop cannot offer Vayne before she is unlocked.
    #[test]
    fn nobody_rolls_for_a_locked_champion() {
        let mut game = Game::new();
        let comp = game.comp("reroll3");
        let shop = game.cards(["Vayne", "Zoe", "Lux", "Swain", "Sett"]);
        let Card::Champion(vayne) = shop[0] else {
            panic!("no Vayne")
        };
        for spot in comp.board.iter().filter(|spot| spot.champion != vayne) {
            game.field(spot.champion, 3, &[]);
        }
        (game.level, game.gold) = (8, 70);
        assert!(aims(&game, &comp).is_empty());
        let found = game.facts().money(&comp);
        assert!(matches!(found, Some(Money::Push { done: true, .. })));
        game.hand.see_shop(shop);
        assert_eq!(aims(&game, &comp), [(vayne, 2, 3)]);
    }

    /// Without a hurry the 2 XP of a round are not bought.
    #[test]
    fn the_next_round_brings_the_last_xp() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        (game.level, game.gold) = (5, 63);
        let needed = game.needed[4];
        let push = |missing| {
            let mut facts = game.facts();
            facts.xp = Some(needed - missing);
            match facts.money(&comp) {
                Some(Money::Push {
                    price,
                    spend,
                    waits,
                    ..
                }) => (price, spend, waits),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(push(8), (8, 8, false));
        assert_eq!(push(7), (8, 8, false));
        assert_eq!(push(6), (4, 4, true));
        assert_eq!(push(5), (4, 4, true));
        assert_eq!(push(2), (0, 0, true));
        assert_eq!(push(14), (12, 12, true));
        // An unknown number of XP promises nothing.
        let mut facts = game.facts();
        facts.xp = None;
        let found = facts.money(&comp);
        assert!(matches!(found, Some(Money::Push { waits: false, .. })));
    }

    /// Seven copies of a 4-cost that the plan wants at two stars only.
    #[test]
    fn three_stars_of_an_expensive_champion_are_worth_a_try() {
        let mut game = Game::new();
        let comp = game.comp("fast");
        let four = |at: &usize| {
            let one = &game.names.champions[*at];
            one.cost == 4 && one.unlock.is_none()
        };
        let four = (0..game.names.champions.len()).find(four).unwrap();
        (game.level, game.gold) = (8, 60);
        game.field(four, 2, &[]);
        assert!(aims(&game, &comp).iter().all(|one| *one != (four, 3, 6)));
        game.field(four, 2, &[]);
        game.hand.copy(four);
        assert_eq!(aims(&game, &comp)[0], (four, 3, 2));
        // Somebody else holds two of the ten.
        let units = vec![game.unit(four, 1, &[]), game.unit(four, 1, &[])];
        game.others = vec![Player {
            name: "A".into(),
            hp: 50,
            units,
        }];
        assert_ne!(aims(&game, &comp)[0].0, four);
    }

    /// First the copies from the shop, then the duplicator.
    #[test]
    fn a_duplicator_makes_the_last_copy() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        game.field(carry, 2, &[]);
        game.hand.copy(carry);
        let need = |game: &Game| match game.facts().money(&comp) {
            Some(Money::Roll { aims, .. }) => {
                let mut aims = aims.into_iter();
                let one = aims.find(|one| one.champion == carry);
                one.map(|one| (one.need, one.then))
            }
            _ => None,
        };
        // Four of nine are there.
        assert_eq!(need(&game), Some((5, None)));
        let duplicator = "DA_Consumable_LesserChampionDuplicator";
        game.hold(&[duplicator]);
        assert_eq!(need(&game), Some((4, Some(duplicator.into()))));
        let gives = game.facts().items(Some(&comp)).gives;
        assert_eq!(
            (gives[0].champion, &gives[0].cause),
            (Some(carry), &Cause::Last(3))
        );
        // With eight copies it is time to use it.
        (0..4).for_each(|_| game.hand.copy(carry));
        assert_eq!(need(&game), None);
        let gives = game.facts().items(Some(&comp)).gives;
        assert_eq!(
            (gives[0].champion, &gives[0].cause),
            (Some(carry), &Cause::Copies(3))
        );
    }

    #[test]
    fn a_finished_carry_gives_way_to_the_next_champion() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        game.field(carry, 2, &[]);
        assert_eq!(game.facts().goals(&comp)[0], (carry, 3));
        game.field(carry, 3, &[]);
        assert_ne!(game.facts().goals(&comp)[0].0, carry);
    }

    /// From a real match: Yunara and Elise stood on the board and no comp was
    /// suggested, because both belong to the early game of the guides. Later the
    /// comp for an augment came, before there was one to choose.
    #[test]
    fn comps_for_the_first_champions() {
        let mut game = Game::new();
        let at = |game: &Game, name: &str| {
            let mut all = game.names.champions.iter();
            all.position(|one| one.name == name).unwrap()
        };
        let (yunara, elise) = (at(&game, "Yunara"), at(&game, "Elise"));
        let gnar = at(&game, "Gnar");
        let kit = |champion| Kit {
            champion,
            items: Vec::new(),
        };
        let mut early = game.guide.comps[0].clone();
        early.early = vec![kit(yunara), kit(elise)];
        let mut other = game.comp("reroll2");
        other.carry = Some(gnar);
        other.early = vec![kit(gnar)];
        let augment = "DA_Elise19_HeroAugment";
        let mut hero = early.clone();
        hero.tier = SITUATIONAL.into();
        hero.carry = Some(elise);
        hero.needs = Some(augment.into());
        game.guide.comps = vec![other, hero, early];
        game.level = 3;
        let fits = |game: &Game| -> Vec<(usize, usize)> {
            let fits = game.facts().fits();
            fits.iter().map(|one| (one.comp, one.early.len())).collect()
        };
        assert!(fits(&game).is_empty());
        // Even one champion is better than an empty list.
        game.field(elise, 1, &[]);
        assert_eq!(fits(&game), [(2, 1)]);
        game.field(yunara, 1, &[]);
        assert_eq!(fits(&game), [(2, 2)]);
        // Two more in the shop finish two stars.
        game.hand.copy(gnar);
        assert_eq!(fits(&game), [(2, 2), (0, 1)]);
        assert!(!game.facts().fits()[1].is_strong);
        game.shop[0] = Card::Champion(gnar);
        game.shop[3] = Card::Champion(gnar);
        assert!(game.facts().fits()[1].is_strong);
        let offered = game.augments.by_id(augment).unwrap();
        game.offered.insert(offered);
        assert!(fits(&game).contains(&(1, 2)));
    }

    #[test]
    fn comps_follow_the_champions_that_are_there() {
        let mut game = Game::new();
        assert!(game.facts().fits().is_empty());
        let champions: Vec<usize> = game.guide.comps[1]
            .board
            .iter()
            .map(|spot| spot.champion)
            .collect();
        for champion in &champions[..5] {
            game.field(*champion, 1, &[]);
        }
        let fits = game.facts().fits();
        assert_eq!((fits[0].comp, fits[0].have), (1, 5));
        assert!(game.facts().plan_b(1, &fits).is_none());
        let other = (0..game.guide.comps.len())
            .find(|at| fits.iter().all(|fit| fit.comp != *at || fit.have <= 3) && *at != 1);
        let found = game.facts().plan_b(other.unwrap(), &fits);
        assert_eq!(found.map(|fit| fit.comp), Some(1));
    }

    #[test]
    fn hands_need_twisted_fate_and_the_best_one_wins() {
        let mut game = Game::new();
        let fate = Fate::embedded(&game.names);
        let best = |game: &Game, cards| fate.best(&game.cards(cards), &game.names);
        assert_eq!(
            best(&game, ["Jhin", "Jhin", "Ashe", "Jhin", "Jhin"]),
            Some("jhins")
        );
        assert_eq!(best(&game, ["Jhin"; 5]), Some("five"));
        assert_eq!(best(&game, ["Graves"; 5]), Some("graves"));
        assert_eq!(
            best(&game, ["Ashe", "Viego", "Qiyana", "Mel", "Elise"]),
            Some("royal")
        );
        assert_eq!(
            best(&game, ["Ashe", "Sona", "Sona", "Rakan", "Elise"]),
            Some("sevens")
        );
        // The same three, but not next to each other.
        assert_eq!(
            best(&game, ["Sona", "Ashe", "Sona", "Rakan", "Elise"]),
            Some("three")
        );
        assert_eq!(best(&game, ["?"; 5]), None);

        let shop = game.cards(["Jhin"; 5]);
        let ask = |game: &Game| {
            let hand = fate.hand(&shop, &game.units, &game.hand, &game.names);
            hand.cloned()
        };
        assert!(ask(&game).is_none());
        // On the bench he deals nothing.
        let dealer = fate.dealer.unwrap();
        game.hand.copy(dealer);
        assert!(ask(&game).is_none());
        game.field(dealer, 1, &[]);
        let hand = ask(&game).unwrap();
        assert!(!hand.0.is_empty() && !hand.1.is_empty());
    }
}
