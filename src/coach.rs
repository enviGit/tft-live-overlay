//! Items, gold and comps: what to build and for whom, when to roll and how
//! likely it works, which comps fit what the player has, and the hands of
//! Twisted Fate. Plain rules, like `advice`.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use crate::{
    advice::{Hand, copies_for},
    client::{Player, Unit},
    guide::{Comp, Guide},
    lang::local,
    names::{Names, embedded, texts},
    odds::{Question, chance},
    screen::{Card, Shop},
};

/// Items on the bench by id.
pub type Held = BTreeMap<String, u8>;

/// Gold that pays the most interest.
const BANK: u32 = 50;
/// Below this chance a goal is too far away.
const LONG_SHOT: f32 = 0.1;
/// More at once would only hide the rest.
const BUILDS: usize = 3;
const COMPONENTS: usize = 2;
const FITS: usize = 5;

pub struct Facts<'a> {
    pub names: &'a Names,
    pub guide: &'a Guide,
    pub hand: &'a Hand,
    /// The own board of the last combat.
    pub units: &'a [Unit],
    pub others: &'a [Player],
    pub shop: &'a Shop,
    /// Unknown until the bench was read.
    pub items: Option<&'a Held>,
    pub placed: &'a Placed,
    pub level: Option<u8>,
    pub xp: Option<u32>,
    pub gold: Option<u32>,
}

/// An item for a champion.
#[derive(Clone, Debug, PartialEq)]
pub struct Build {
    pub item: String,
    pub champion: usize,
    /// It is finished and only has to be put on.
    pub ready: bool,
    /// Not the best one, but one that works as well.
    pub instead: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Items {
    pub builds: Vec<Build>,
    /// Components to look for.
    pub next: Vec<String>,
    /// How many items of the comp are worn, held or can be built.
    pub covered: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Money {
    Roll {
        champion: usize,
        stars: u8,
        /// Percent.
        chance: u8,
        spend: u32,
        keep: u32,
        /// Buying the next level first: its price and the chance afterwards,
        /// when that is better.
        level: Option<(u32, u8)>,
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
    score: f32,
}

/// The plain version of a radiant item.
fn plain<'a>(id: &'a str, names: &Names) -> &'a str {
    let short = id.strip_suffix("Radiant").unwrap_or(id);
    let short = short.strip_suffix('_').unwrap_or(short);
    if names.recipes.contains_key(short) {
        short
    } else {
        id
    }
}

fn is_part(id: &str) -> bool {
    id.starts_with("DA_Component_")
}

/// Items that do the same to the enemy. It works once, however many of them
/// there are.
const EFFECTS: [&[&str]; 3] = [
    // Burn and wound.
    &["DA_Morellonomicon", "DA_RedBuff", "DA_SunfireCape"],
    // Less armor.
    &["DA_LastWhisper", "DA_Evenshroud"],
    // Less magic resist.
    &["DA_IonicSpark", "DA_VoidStaff"],
];

fn effect(id: &str) -> Option<usize> {
    EFFECTS.iter().position(|items| items.contains(&id))
}

/// Good items for a champion besides those that the comp gives it: first the
/// ones that its guide names, then those that suit the champion in general.
pub fn replacements(names: &Names, comp: Option<&Comp>, champion: usize) -> Vec<String> {
    let kit = |comp: &Comp| {
        let spots = comp.board.iter().filter(|spot| spot.champion == champion);
        let best: Vec<String> = spots.flat_map(|spot| spot.items.clone()).collect();
        let others = comp.other.iter().filter(|kit| kit.champion == champion);
        let others: Vec<String> = others.flat_map(|kit| kit.items.clone()).collect();
        (best, others)
    };
    let (best, named) = comp.map(kit).unwrap_or_default();
    let best: Vec<&str> = best.iter().map(|id| plain(id, names)).collect();
    let mut found: Vec<String> = Vec::new();
    for id in named.iter().chain(&names.champions[champion].good) {
        let id = plain(id, names);
        let new = !best.contains(&id) && !found.iter().any(|one| one == id);
        if new && names.recipes.contains_key(id) {
            found.push(id.to_owned());
        }
    }
    found
}

/// Items that went from the bench to champions after the last fight began. The
/// client writes the board down only when the next one starts.
#[derive(Default)]
pub struct Placed {
    /// Components that wait for a second one.
    parts: Vec<(String, Instant)>,
    /// Finished items, with their components when those were seen to go.
    finished: Vec<(String, Option<[String; 2]>, Instant)>,
}

/// An item that is back so soon was only moved around.
const MOVED: Duration = Duration::from_secs(4);

impl Placed {
    /// Compares the bench with how it was before.
    pub fn see(&mut self, before: &Held, now: &Held, names: &Names, time: Instant) {
        let count = |held: &Held, id: &str| held.get(id).copied().unwrap_or(0);
        for id in now.keys() {
            for _ in count(before, id)..count(now, id) {
                self.back(id, time);
            }
        }
        for id in before.keys() {
            for _ in count(now, id)..count(before, id) {
                self.gone(id, names, time);
            }
        }
    }

    /// Two components in a row become an item, as they went to one champion.
    fn gone(&mut self, id: &str, names: &Names, time: Instant) {
        if !is_part(id) {
            self.finished.push((id.to_owned(), None, time));
            return;
        }
        let Some((first, _)) = self.parts.last() else {
            self.parts.push((id.to_owned(), time));
            return;
        };
        let pair = |recipe: &[String; 2]| {
            let [a, b] = recipe;
            (a == first && b == id) || (a == id && b == first)
        };
        let item = names.recipes.iter().find(|(_, recipe)| pair(recipe));
        match item {
            Some((item, _)) => {
                let parts = [first.clone(), id.to_owned()];
                self.finished.push((item.clone(), Some(parts), time));
                self.parts.pop();
            }
            None => self.parts.push((id.to_owned(), time)),
        }
    }

    fn back(&mut self, id: &str, time: Instant) {
        let recent = |since: &Instant| time.duration_since(*since) < MOVED;
        let part = |(part, since): &(String, Instant)| part == id && recent(since);
        if let Some(at) = self.parts.iter().rposition(part) {
            self.parts.remove(at);
            return;
        }
        let item = self.finished.iter().rposition(|(item, parts, since)| {
            let from = parts
                .as_ref()
                .is_some_and(|parts| parts.iter().any(|one| one == id));
            recent(since) && (item == id || from)
        });
        let Some(at) = item else { return };
        let (item, parts, since) = self.finished.remove(at);
        if let Some([first, second]) = parts.filter(|_| item != id) {
            let other = if first == id { second } else { first };
            self.parts.push((other, since));
        }
    }
}

/// Takes one out of the counted things.
fn take(from: &mut BTreeMap<&str, u8>, id: &str) -> bool {
    match from.get_mut(id) {
        Some(count) if *count > 0 => {
            *count -= 1;
            true
        }
        _ => false,
    }
}

/// Takes two components out of one place.
fn take_two(from: &mut BTreeMap<&str, u8>, first: &str, second: &str) -> bool {
    if !take(from, first) {
        return false;
    }
    if take(from, second) {
        return true;
    }
    if let Some(count) = from.get_mut(first) {
        *count += 1;
    }
    false
}

/// Takes one component out of each of two places.
fn take_both(
    from: &mut BTreeMap<&str, u8>,
    other: &mut BTreeMap<&str, u8>,
    first: &str,
    second: &str,
) -> bool {
    for (one, two) in [(first, second), (second, first)] {
        if other.get(two).is_some_and(|count| *count > 0) && take(from, one) {
            return take(other, two);
        }
    }
    false
}

impl Facts<'_> {
    /// The items of the comp, or without one those that suit the strongest
    /// champions on the board. The most important first.
    fn wanted(&self, comp: Option<&Comp>) -> Vec<(String, usize)> {
        let kits: Vec<(usize, Vec<String>)> = if let Some(comp) = comp {
            let mut spots: Vec<_> = comp.board.iter().collect();
            spots.sort_by_key(|spot| {
                let carry = comp.carry == Some(spot.champion);
                std::cmp::Reverse((carry, spot.items.len()))
            });
            let kits = spots.into_iter();
            kits.map(|spot| (spot.champion, spot.items.clone()))
                .collect()
        } else {
            let known = self.units.iter();
            let known = known.filter_map(|unit| Some((self.names.by_id(&unit.id)?, unit)));
            let mut known: Vec<_> = known.collect();
            known.sort_by_key(|(at, unit)| {
                let cost = self.names.champions[*at].cost;
                std::cmp::Reverse((unit.items.len(), unit.stars, cost))
            });
            let kits = known.into_iter().take(2).map(|(at, _)| {
                let good = self.names.champions[at].good.iter();
                let good = good.filter(|id| self.names.recipes.contains_key(*id));
                (at, good.take(3).cloned().collect())
            });
            kits.collect()
        };
        let kits = kits.into_iter();
        kits.flat_map(|(at, items)| items.into_iter().map(move |item| (item, at)))
            .collect()
    }

    pub fn items(&self, comp: Option<&Comp>) -> Items {
        // An item may wait on another champion until the right one is there.
        let mut worn: BTreeMap<&str, u8> = BTreeMap::new();
        // Components that a champion holds alone, and the ones among them that
        // were given to somebody after the last look at the board.
        let (mut single, mut fresh) = (BTreeMap::new(), BTreeMap::new());
        for id in self.units.iter().flat_map(|unit| &unit.items) {
            let to = if is_part(id) { &mut single } else { &mut worn };
            *to.entry(plain(id, self.names)).or_default() += 1;
        }
        for (item, ..) in &self.placed.finished {
            *worn.entry(plain(item, self.names)).or_default() += 1;
        }
        for (part, _) in &self.placed.parts {
            *fresh.entry(&**part).or_default() += 1;
        }
        let mut held: BTreeMap<&str, u8> = BTreeMap::new();
        for (id, count) in self.items.into_iter().flatten() {
            *held.entry(plain(id, self.names)).or_default() += count;
        }
        let mut effects: Vec<usize> = worn.keys().filter_map(|id| effect(id)).collect();

        let mut found = Items::default();
        let mut missing: Vec<(&[String; 2], usize)> = Vec::new();
        let wanted = self.wanted(comp);
        let recipes = &self.names.recipes;
        for (item, champion) in &wanted {
            let id = plain(item, self.names);
            if take(&mut worn, id) {
                found.covered += 1;
                continue;
            }
            let build = |item: &str, ready, instead| Build {
                item: item.to_owned(),
                champion: *champion,
                ready,
                instead,
            };
            if take(&mut held, id) {
                found.covered += 1;
                effects.extend(effect(id));
                found.builds.push(build(item, true, false));
                continue;
            }
            // Somebody has this effect already, and a second one adds nothing.
            let useless = |id: &str| effect(id).is_some_and(|one| effects.contains(&one));
            let other = if useless(id) {
                let mut others = replacements(self.names, comp, *champion).into_iter();
                let Some(other) = others.find(|id| !useless(id)) else {
                    continue;
                };
                if take(&mut worn, &other) {
                    found.covered += 1;
                    continue;
                }
                Some(other)
            } else {
                None
            };
            let (id, instead) = (other.as_deref().unwrap_or(id), other.is_some());
            let Some((id, recipe)) = recipes.get_key_value(id) else {
                continue;
            };
            let [first, second] = recipe;
            // Finished just now on a champion that had one half of it.
            if take_both(&mut fresh, &mut single, first, second) {
                found.covered += 1;
                effects.extend(effect(id));
                continue;
            }
            let parts = take_two(&mut held, first, second)
                || take_both(&mut held, &mut fresh, first, second)
                || take_both(&mut held, &mut single, first, second);
            if parts {
                found.covered += 1;
                effects.extend(effect(id));
                found.builds.push(build(id, false, instead));
            } else {
                missing.push((recipe, *champion));
            }
        }
        // Nothing of the best fits together: a good one may.
        if found.builds.is_empty() {
            found
                .builds
                .extend(self.instead(comp, &missing, &held, &effects));
        }
        found.builds.truncate(BUILDS);
        // One that finishes something at once goes first.
        let left = |id: &str| {
            let has = |from: &BTreeMap<&str, u8>| from.get(id).is_some_and(|count| *count > 0);
            has(&held) || has(&fresh) || has(&single)
        };
        let mut next: Vec<&str> = Vec::new();
        for ([first, second], _) in &missing {
            match (left(first), left(second)) {
                (true, false) => next.push(second),
                (false, true) => next.push(first),
                _ => {}
            }
        }
        let needed = |id: &&String| missing.iter().any(|(recipe, _)| recipe.contains(id));
        let carousel = comp.into_iter().flat_map(|comp| &comp.carousel);
        next.extend(carousel.filter(needed).map(String::as_str));
        next.extend(
            missing
                .iter()
                .flat_map(|(recipe, _)| *recipe)
                .map(|id| &**id),
        );
        for id in next {
            if found.next.len() < COMPONENTS && !found.next.iter().any(|one| one == id) {
                found.next.push(id.to_owned());
            }
        }
        found
    }

    /// A good item that the components on the bench make for a champion that
    /// still lacks one.
    fn instead(
        &self,
        comp: Option<&Comp>,
        missing: &[(&[String; 2], usize)],
        held: &BTreeMap<&str, u8>,
        effects: &[usize],
    ) -> Option<Build> {
        missing.iter().find_map(|(_, champion)| {
            let others = replacements(self.names, comp, *champion).into_iter();
            let mut others = others.filter(|id| {
                let [first, second] = &self.names.recipes[id];
                let useless = effect(id).is_some_and(|one| effects.contains(&one));
                !useless && take_two(&mut held.clone(), first, second)
            });
            Some(Build {
                item: others.next()?,
                champion: *champion,
                ready: false,
                instead: true,
            })
        })
    }

    /// Copies of a champion, or of all champions of a price, that somebody has.
    fn gone(&self, counts: impl Fn(usize) -> bool) -> u32 {
        let alive = self.others.iter().filter(|player| player.hp > 0);
        let theirs = alive
            .flat_map(|player| &player.units)
            .filter(|unit| self.names.by_id(&unit.id).is_some_and(&counts))
            .map(|unit| copies_for(unit.stars));
        let all = 0..self.names.champions.len();
        let mine = all.filter(|at| counts(*at)).map(|at| self.hand.copies(at));
        theirs.sum::<u32>() + mine.sum::<u32>()
    }

    /// Chance to find `need` copies, or None when the shop never sells it.
    fn find(&self, comp: &Comp, champion: usize, need: u32, level: u8, gold: u32) -> Option<f32> {
        let champions = &self.names.champions;
        let cost = champions[champion].cost;
        let odds = self.guide.odds(level, cost)?;
        // Locked champions are not in the shop. Those of the plan will be.
        let on_sale = |at: &usize| {
            let one = &champions[*at];
            one.cost.min(5) == cost
                && (one.unlock.is_none()
                    || self.hand.is_unlocked(*at)
                    || comp.board.iter().any(|spot| spot.champion == *at))
        };
        let kinds = (0..champions.len()).filter(on_sale).count() as u32;
        let copies = self.guide.copies(cost);
        let left = copies.saturating_sub(self.gone(|at| at == champion));
        let all = self.gone(|at| champions[at].cost.min(5) == cost);
        Some(chance(&Question {
            cost: cost.into(),
            odds,
            left,
            pool: (copies * kinds).saturating_sub(all).max(left),
            need,
            gold,
        }))
    }

    /// The champion to roll for with the stars to reach.
    fn goal(&self, comp: &Comp) -> Option<(usize, u8)> {
        let open = comp.board.iter().filter_map(|spot| {
            let stars = match self.hand.copies(spot.champion) {
                0..3 => 2,
                3..9 if spot.stars == Some(3) => 3,
                _ => return None,
            };
            let cost = self.names.champions[spot.champion].cost;
            let carry = comp.carry == Some(spot.champion);
            (cost <= 5).then_some((carry, spot.items.len(), cost, spot.champion, stars))
        });
        open.max().map(|(.., champion, stars)| (champion, stars))
    }

    /// Rerolls spend what is above the highest interest from their level on;
    /// the others save until level 8 and spend it all there.
    pub fn money(&self, comp: &Comp) -> Option<Money> {
        let (gold, level) = (self.gold?, self.level?);
        let (from, keep, least) = match comp.tempo.as_deref()? {
            "reroll1" => (5, BANK, 2),
            "reroll2" => (6, BANK, 2),
            "reroll3" => (7, BANK, 2),
            _ => (8, 0, 20),
        };
        let save = || (gold < BANK).then(|| Money::Save(BANK - gold));
        let spend = gold.saturating_sub(keep);
        let Some((champion, mut stars)) = self.goal(comp) else {
            return save();
        };
        if level < from || spend < least {
            return save();
        }
        let have = self.hand.copies(champion);
        let mut need = copies_for(stars) - have;
        let mut likely = self.find(comp, champion, need, level, spend)?;
        if have == 0 && likely < LONG_SHOT {
            // The first copy is what this gold is really for.
            (stars, need) = (1, 1);
            likely = self.find(comp, champion, need, level, spend)?;
        }
        let percent = |share: f32| (share * 100.0).round() as u8;
        let price = self.names.xp.get(usize::from(level) - 1);
        let price = price.map(|xp| xp.saturating_sub(self.xp.unwrap_or(0)).div_ceil(4) * 4);
        let better = price.and_then(|price| {
            let rest = spend.checked_sub(price)?;
            let then = self.find(comp, champion, need, level + 1, rest)?;
            (then > likely).then_some((price, percent(then)))
        });
        Some(Money::Roll {
            champion,
            stars,
            chance: percent(likely),
            spend,
            keep,
            level: better,
        })
    }

    fn fit(&self, at: usize, comp: &Comp) -> Fit {
        let mut champions: Vec<usize> = comp.board.iter().map(|spot| spot.champion).collect();
        champions.sort_unstable();
        champions.dedup();
        let has = |at: &&usize| self.hand.has(**at);
        let on_sale = |at: &&usize| !has(at) && self.shop.contains(&Card::Champion(**at));
        let have = champions.iter().filter(has).count();
        let early = comp.early.iter().map(|kit| kit.champion);
        let early = early.filter(|at| self.hand.has(*at) && !champions.contains(at));
        let tier = match &*comp.tier {
            "S" => 0.6,
            "A" => 0.4,
            "B" => 0.2,
            "X" => -0.5,
            _ => 0.0,
        };
        let carry = comp.carry.is_some_and(|at| self.hand.has(at));
        Fit {
            comp: at,
            have,
            of: champions.len(),
            score: have as f32
                + 0.3 * champions.iter().filter(on_sale).count() as f32
                + 0.4 * early.count() as f32
                + 0.5 * self.items(Some(comp)).covered as f32
                + if carry { 0.5 } else { 0.0 }
                + tier,
        }
    }

    /// Comps that go well with what is there, the best first and only one for
    /// each carry.
    pub fn fits(&self) -> Vec<Fit> {
        let comps = self.guide.comps.iter().enumerate();
        let mut found: Vec<Fit> = comps
            .map(|(at, comp)| self.fit(at, comp))
            .filter(|fit| fit.have >= 2)
            .collect();
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut carries = Vec::new();
        found.retain(|fit| {
            let carry = self.guide.comps[fit.comp].carry;
            let new = carry.is_none() || !carries.contains(&carry);
            carries.push(carry);
            new
        });
        found.truncate(FITS);
        found
    }

    /// The first of the fitting comps that is clearly closer than the chosen one.
    pub fn plan_b(&self, chosen: usize, fits: &[Fit]) -> Option<Fit> {
        let comps = &self.guide.comps;
        let own = self.fit(chosen, comps.get(chosen)?);
        let closer = |fit: &&Fit| {
            comps[fit.comp].carry != comps[chosen].carry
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
        let hands = local(&data["hands"]).as_object().into_iter().flatten();
        let places = |ids| {
            let ids = texts(ids).into_iter();
            ids.filter_map(|id| names.by_id(&id)).collect()
        };
        Self {
            dealer: data["dealer"].as_str().and_then(|id| names.by_id(id)),
            cards: cards.map(|(key, ids)| (key.clone(), places(ids))).collect(),
            hands: hands
                .filter_map(|(key, hand)| {
                    let hand: [String; 2] = texts(hand).try_into().ok()?;
                    Some((key.clone(), hand.into()))
                })
                .collect(),
        }
    }

    /// Name and reward of the best hand in the shop. It pays only for a player
    /// who has Twisted Fate.
    pub fn hand(&self, shop: &Shop, hand: &Hand, names: &Names) -> Option<&(String, String)> {
        if !hand.has(self.dealer?) {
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Game {
        names: Names,
        guide: Guide,
        hand: Hand,
        units: Vec<Unit>,
        others: Vec<Player>,
        items: Held,
        placed: Placed,
        shop: Shop,
        level: u8,
        gold: u32,
    }

    impl Game {
        fn new() -> Self {
            let names = Names::embedded();
            Self {
                guide: Guide::embedded(&names),
                names,
                hand: Hand::default(),
                units: Vec::new(),
                others: Vec::new(),
                items: Held::new(),
                placed: Placed::default(),
                shop: Shop::default(),
                level: 6,
                gold: 70,
            }
        }

        fn facts(&self) -> Facts<'_> {
            Facts {
                names: &self.names,
                guide: &self.guide,
                hand: &self.hand,
                units: &self.units,
                others: &self.others,
                shop: &self.shop,
                items: Some(&self.items),
                placed: &self.placed,
                level: Some(self.level),
                xp: Some(0),
                gold: Some(self.gold),
            }
        }

        fn unit(&self, champion: usize, stars: u8, items: &[&str]) -> Unit {
            Unit {
                id: self.names.champions[champion].id.clone(),
                stars,
                items: items.iter().map(|id| (*id).to_owned()).collect(),
            }
        }

        fn field(&mut self, champion: usize, stars: u8, items: &[&str]) {
            self.units.push(self.unit(champion, stars, items));
            self.hand.see_board(&self.units, &self.names);
        }

        fn hold(&mut self, parts: &[&str]) {
            for part in parts {
                *self.items.entry((*part).to_owned()).or_default() += 1;
            }
        }

        fn comp(&self, tempo: &str) -> Comp {
            let found = |comp: &&Comp| comp.tempo.as_deref() == Some(tempo);
            self.guide.comps.iter().find(found).unwrap().clone()
        }

        fn cards(&self, names: [&str; 5]) -> Shop {
            names.map(|name| {
                let same = |c: &crate::names::Champion| c.name.replace('\u{2019}', "'") == name;
                let at = self.names.champions.iter().position(same);
                at.map_or(Card::Unread, Card::Champion)
            })
        }
    }

    const DEATHBLADE: &str = "DA_Deathblade";

    #[test]
    fn components_become_items_of_the_carry() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        // Nothing held: only what to look for.
        let found = game.facts().items(Some(&comp));
        assert!(found.builds.is_empty() && found.next.len() == COMPONENTS);

        let [first, second] = game.names.recipes[DEATHBLADE].clone();
        game.hold(&[&first, &second]);
        let build = |item: &str, ready| Build {
            item: item.into(),
            champion: carry,
            ready,
            instead: false,
        };
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.builds, [build(DEATHBLADE, false)]);
        // Finished on the bench, then worn by anybody.
        game.items.clear();
        game.hold(&["DA_DeathbladeRadiant"]);
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.builds, [build(DEATHBLADE, true)]);
        game.items.clear();
        game.field(0, 1, &[DEATHBLADE]);
        let found = game.facts().items(Some(&comp));
        assert!(found.builds.is_empty());
        assert_eq!(found.covered, 1);
        // A component that finishes an item is the first to look for.
        let [first, second] = game.names.recipes["DA_HandOfJustice"].clone();
        game.hold(&[&first]);
        assert_eq!(game.facts().items(Some(&comp)).next[0], second);
    }

    /// The case from the first match: all three items of the carry are built,
    /// but the file with the board comes only when the fight starts.
    #[test]
    fn items_count_as_soon_as_they_leave_the_bench() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let kit = comp
            .board
            .iter()
            .find(|spot| spot.champion == carry)
            .unwrap();
        let mut time = Instant::now();
        for item in &kit.items {
            time += 2 * MOVED;
            let mut bench = Held::new();
            let parts = &game.names.recipes[plain(item, &game.names)];
            for part in parts {
                *bench.entry(part.clone()).or_default() += 1;
            }
            game.placed.see(&Held::new(), &bench, &game.names, time);
            for part in parts {
                let before = bench.clone();
                *bench.get_mut(part).unwrap() -= 1;
                game.placed.see(&before, &bench, &game.names, time);
            }
        }
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.covered, kit.items.len());
        assert!(found.builds.is_empty());
        // Now the others are next, with what they really need.
        let open: Vec<&String> = comp
            .board
            .iter()
            .filter(|spot| spot.champion != carry)
            .flat_map(|spot| &spot.items)
            .filter_map(|item| game.names.recipes.get(plain(item, &game.names)))
            .flatten()
            .collect();
        assert!(found.next.iter().all(|id| open.contains(&id)));
    }

    #[test]
    fn an_item_that_comes_back_was_only_moved() {
        let names = Names::embedded();
        let mut placed = Placed::default();
        let time = Instant::now();
        let [first, second] = names.recipes[DEATHBLADE].clone();
        let held = |parts: &[&String]| {
            let mut held = Held::new();
            for part in parts {
                *held.entry((*part).clone()).or_default() += 1;
            }
            held
        };
        let (both, one, none) = (held(&[&first, &second]), held(&[&second]), Held::new());
        placed.see(&both, &one, &names, time);
        assert_eq!((placed.parts.len(), placed.finished.len()), (1, 0));
        placed.see(&one, &none, &names, time);
        assert_eq!(placed.finished[0].0, DEATHBLADE);
        // The second one goes back, then the first one as well.
        placed.see(&none, &one, &names, time);
        assert_eq!((placed.parts.len(), placed.finished.len()), (1, 0));
        placed.see(&one, &both, &names, time);
        assert!(placed.parts.is_empty());
        // Much later it is a new component.
        placed.see(&both, &one, &names, time);
        placed.see(&one, &both, &names, time + MOVED);
        assert_eq!(placed.parts.len(), 1);
    }

    #[test]
    fn the_same_effect_is_not_built_twice() {
        let mut game = Game::new();
        let ahri = game.names.by_id("DA_19_Ahri").unwrap();
        let mut comp = game.comp("reroll2");
        comp.board.truncate(1);
        comp.board[0].champion = ahri;
        comp.board[0].items = vec!["DA_Morellonomicon".into()];
        comp.carry = Some(ahri);
        let [first, second] = game.names.recipes["DA_Morellonomicon"].clone();
        game.hold(&[&first, &second]);
        let found = game.facts().items(Some(&comp));
        assert_eq!(found.builds[0].item, "DA_Morellonomicon");
        // Somebody burns already.
        game.field(0, 1, &["DA_RedBuff"]);
        let found = game.facts().items(Some(&comp));
        assert!(
            found
                .builds
                .iter()
                .all(|one| one.item != "DA_Morellonomicon")
        );
        let other = replacements(&game.names, Some(&comp), ahri);
        let other = other.iter().find(|id| effect(id) != Some(0)).unwrap();
        let parts = &game.names.recipes[other];
        if found.builds.is_empty() {
            assert!(found.next.iter().all(|id| parts.contains(id)));
        } else {
            assert!(found.builds[0].instead);
        }
        // One that is finished is still worth wearing.
        game.items.clear();
        game.hold(&["DA_Morellonomicon"]);
        assert!(game.facts().items(Some(&comp)).builds[0].ready);
    }

    #[test]
    fn a_good_item_fills_in_for_the_best() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let others = replacements(&game.names, Some(&comp), carry);
        assert!(!others.is_empty());
        let [first, second] = game.names.recipes[&others[0]].clone();
        game.hold(&[&first, &second]);
        let found = game.facts().items(Some(&comp));
        let [one] = &found.builds[..] else {
            panic!("one item")
        };
        // The same components may make one of the best items as well.
        assert!(one.instead || comp.board.iter().any(|spot| spot.items.contains(&one.item)));
    }

    #[test]
    fn without_a_comp_items_go_to_the_strongest_champion() {
        let mut game = Game::new();
        let ahri = game.names.by_id("DA_19_Ahri").unwrap();
        game.field(ahri, 2, &[]);
        let item = game.names.champions[ahri].good[0].clone();
        let [first, second] = game.names.recipes[&item].clone();
        game.hold(&[&first, &second]);
        let found = game.facts().items(None);
        assert_eq!(
            (&found.builds[0].item, found.builds[0].champion),
            (&item, ahri)
        );
        assert_eq!(Game::new().facts().items(None), Items::default());
    }

    #[test]
    fn rerolls_keep_the_interest() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let ask = |game: &Game| game.facts().money(&comp);
        // Two stars are out of reach for 20 gold, but the first copy is not.
        assert!(matches!(ask(&game), Some(Money::Roll { stars: 1, .. })));
        game.field(carry, 1, &[]);
        let Some(Money::Roll {
            champion,
            stars,
            chance,
            spend,
            keep,
            ..
        }) = ask(&game)
        else {
            panic!("no roll");
        };
        assert_eq!((champion, stars, spend, keep), (carry, 2, 20, 50));
        // Others who hold it make it harder.
        let rival = Player {
            name: "A".into(),
            hp: 50,
            units: vec![game.unit(carry, 3, &[]), game.unit(carry, 3, &[])],
        };
        game.others = vec![rival];
        assert!(matches!(ask(&game), Some(Money::Roll { chance: less, .. }) if less < chance));
        game.level = 5;
        assert_eq!(ask(&game), None);
        game.gold = 38;
        assert_eq!(ask(&game), Some(Money::Save(12)));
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
    fn a_finished_carry_gives_way_to_the_next_champion() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        game.field(carry, 2, &[]);
        assert_eq!(game.facts().goal(&comp), Some((carry, 3)));
        game.field(carry, 3, &[]);
        assert_ne!(game.facts().goal(&comp).unwrap().0, carry);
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
        assert!(fate.hand(&shop, &game.hand, &game.names).is_none());
        game.field(fate.dealer.unwrap(), 1, &[]);
        let hand = fate.hand(&shop, &game.hand, &game.names).unwrap();
        assert!(!hand.0.is_empty() && !hand.1.is_empty());
    }
}
