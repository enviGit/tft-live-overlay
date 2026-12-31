//! Gold and comps: when to roll and how likely it works, which comps fit what
//! the player has, and the hands of Twisted Fate. Plain rules, like `advice`.

use std::collections::BTreeMap;

use crate::{
    advice::{Hand, copies_for},
    augments::Augments,
    client::{Player, Unit},
    encounters::{Encounter, Favour},
    guide::{Comp, Guide},
    items::{Held, Placed, Use},
    names::{Kind, Names, embedded, local_texts, texts},
    odds::{Question, chance},
    screen::{Card, Shop},
};

/// Gold that pays the most interest.
const BANK: u32 = 50;
/// Below this chance a goal is too far away.
const LONG_SHOT: f32 = 0.1;
/// More at once would only hide the rest.
const FITS: usize = 5;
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
}

#[derive(Clone, Debug, PartialEq)]
pub enum Money {
    Roll {
        champion: usize,
        stars: u8,
        /// Percent, for all copies that have to come from the shop.
        chance: u8,
        /// So many these are.
        need: u32,
        /// The duplicator that makes the last copy.
        then: Option<String>,
        spend: u32,
        keep: u32,
        /// Rerolls on top that cost nothing.
        free: u32,
        /// Buying the next level first: its price and the chance afterwards,
        /// when that is better.
        level: Option<(u32, u8)>,
    },
    /// So much is missing to the highest interest.
    Save(u32),
}

/// What there is for rolling.
#[derive(Clone, Copy)]
struct Purse {
    gold: u32,
    /// The part of it that may go into rerolls.
    paid: u32,
    free: u32,
}

/// How well a comp suits what the player has.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// Place in the guide.
    pub comp: usize,
    /// Champions of it that the player has.
    pub have: usize,
    pub of: usize,
    /// What else speaks for it, the strongest reason first.
    pub why: Vec<Reason>,
    score: f32,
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
    fn find(
        &self,
        comp: &Comp,
        champion: usize,
        need: u32,
        level: u8,
        purse: Purse,
    ) -> Option<f32> {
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
            gold: purse.gold,
            paid: purse.paid,
            free: purse.free,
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
        let paid = if spend < least { 0 } else { spend };
        // Free cards need gold only for what is bought from them.
        let cost = u32::from(self.names.champions[champion].cost);
        if level < from || (paid == 0 && (self.free == 0 || gold < cost)) {
            return save();
        }
        let purse = Purse {
            gold: if paid > 0 { spend } else { gold },
            paid,
            free: self.free,
        };
        let have = self.hand.copies(champion);
        let mut need = copies_for(stars) - have;
        // A duplicator waits for the last copy. Used earlier it only makes the
        // others rarer.
        let spare = self.duplicators(cost as u8).filter(|(id, _)| {
            let Some(Kind::Duplicator(limit)) = self.names.kind(id) else {
                return false;
            };
            let meant = self.to_copy(Some(comp), limit);
            meant.is_some_and(|(at, goal, _)| (at, goal) == (champion, stars))
        });
        let mut then = None;
        if let Some((id, count)) = spare {
            if need <= count {
                // Nothing to roll for. The advice on items says what to do.
                return save();
            }
            need -= count;
            then = Some(id.to_owned());
        }
        let mut likely = self.find(comp, champion, need, level, purse)?;
        if have == 0 && likely < LONG_SHOT {
            // The first copy is what this gold is really for.
            (stars, need, then) = (1, 1, None);
            likely = self.find(comp, champion, need, level, purse)?;
        }
        let percent = |share: f32| (share * 100.0).round() as u8;
        let price = self.needed.get(usize::from(level) - 1);
        let price = price.map(|xp| xp.saturating_sub(self.xp.unwrap_or(0)).div_ceil(4) * 4);
        let better = price.and_then(|price| {
            let rest = paid.checked_sub(price)?;
            let purse = Purse {
                gold: rest,
                paid: rest,
                ..purse
            };
            let then = self.find(comp, champion, need, level + 1, purse)?;
            (percent(then) > percent(likely)).then_some((price, percent(then)))
        });
        Some(Money::Roll {
            champion,
            stars,
            chance: percent(likely),
            need,
            then,
            spend: paid,
            keep: if paid > 0 { keep } else { 0 },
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
        let placed = self.placed.finished.iter().map(|(item, ..)| item);
        let held = self.items.into_iter().flatten();
        let held = held.filter(|(_, count)| **count > 0).map(|(id, _)| id);
        let mut all: Vec<&str> = worn.chain(placed).chain(held).map(|id| &**id).collect();
        all.retain(|id| {
            let kind = self.names.kind(id);
            kind.is_some_and(|kind| !matches!(kind, Kind::Component | Kind::Finished))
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
        let early = early.filter(|at| self.hand.has(*at) && !champions.contains(at));
        let tier = match &*comp.tier {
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
            score: have as f32
                + 0.3 * champions.iter().filter(on_sale).count() as f32
                + 0.4 * early.count() as f32
                + 0.5 * self.covered(comp) as f32
                + extra.sum::<f32>()
                + if carry { 0.5 } else { 0.0 }
                + tier,
            why,
        }
    }

    /// Comps that go well with what is there, the best first and only one for
    /// each carry. One good reason counts as much as two champions.
    pub fn fits(&self) -> Vec<Fit> {
        let comps = self.guide.comps.iter().enumerate();
        let mut found: Vec<Fit> = comps
            .map(|(at, comp)| self.fit(at, comp))
            .filter(|fit| fit.have >= 2 || !fit.why.is_empty())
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
        pub items: Held,
        pub placed: Placed,
        pub shop: Shop,
        pub level: u8,
        pub gold: u32,
        pub free: u32,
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
                items: Held::new(),
                placed: Placed::default(),
                shop: Shop::default(),
                level: 6,
                gold: 70,
                free: 0,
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
                shop: &self.shop,
                items: Some(&self.items),
                placed: &self.placed,
                level: Some(self.level),
                xp: Some(0),
                gold: Some(self.gold),
                free: self.free,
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
    use crate::{encounters::Encounters, items::Cause};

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
            need,
            spend,
            keep,
            ..
        }) = ask(&game)
        else {
            panic!("no roll");
        };
        assert_eq!((champion, stars, spend, keep), (carry, 2, 20, 50));
        assert_eq!(need, 2);
        // Free rerolls make it more likely.
        game.free = 8;
        let more = ask(&game);
        assert!(matches!(more, Some(Money::Roll { chance: more, free: 8, .. }) if more > chance));
        // They are worth something without spare gold, too.
        game.gold = 30;
        let only = ask(&game);
        assert!(matches!(
            only,
            Some(Money::Roll {
                spend: 0,
                keep: 0,
                chance: 1..,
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

    /// First the copies from the shop, then the duplicator.
    #[test]
    fn a_duplicator_makes_the_last_copy() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        game.field(carry, 2, &[]);
        game.hand.copy(carry);
        let need = |game: &Game| match game.facts().money(&comp) {
            Some(Money::Roll { need, then, .. }) => Some((need, then)),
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
