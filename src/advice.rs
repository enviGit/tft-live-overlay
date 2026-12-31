//! What to do next: champions worth buying, how to unlock the missing ones and
//! when to level. Plain rules over what the other modules found out. The rest
//! of the program works without this module.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    client::Unit,
    guide::Comp,
    names::{Names, Needs},
    screen::{Card, Round, Shop},
};

/// Champions named as a way to an unlock. More would not fit in a line.
const WAYS: usize = 3;

/// The champions that the player holds, as far as it can be known: the board
/// comes from the client's file, the bench from watching the shop. A sale is
/// not seen, so there can be fewer.
#[derive(Default)]
pub struct Hand {
    copies: BTreeMap<usize, u32>,
    /// Locked champions that have been in the shop or on the board.
    unlocked: BTreeSet<usize>,
    shop: Shop,
    /// What was bought from each card since the shop was last new.
    bought: Shop,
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
        for card in new {
            if let Card::Champion(champion) = card {
                self.unlocked.insert(champion);
            }
        }
        let before = std::mem::replace(&mut self.shop, new);
        // The shop is out of sight, or everything was sold out.
        if new == Shop::default() {
            return;
        }
        let same = |at: usize| match (before[at], new[at]) {
            (old, new) if old == new => true,
            (Card::Champion(_) | Card::Unread, Card::Empty) => true,
            // Back again: something had covered the card.
            (Card::Empty, back @ Card::Champion(_)) => self.bought[at] == back,
            _ => false,
        };
        if !(0..new.len()).all(same) {
            self.bought = Shop::default();
            return;
        }
        for at in 0..new.len() {
            match (before[at], new[at]) {
                (Card::Champion(champion), Card::Empty) => {
                    *self.copies.entry(champion).or_default() += 1;
                    self.bought[at] = before[at];
                }
                (Card::Empty, Card::Champion(champion)) => {
                    let copies = self.copies.entry(champion).or_default();
                    *copies = copies.saturating_sub(1);
                    self.bought[at] = Card::Empty;
                }
                _ => {}
            }
        }
    }

    pub fn see_board(&mut self, units: &[Unit], names: &Names) {
        let mut board: BTreeMap<usize, u32> = BTreeMap::new();
        for unit in units {
            if let Some(champion) = names.by_id(&unit.id) {
                *board.entry(champion).or_default() += copies_for(unit.stars);
            }
        }
        for (champion, copies) in board {
            let known = self.copies.entry(champion).or_default();
            *known = copies.max(*known);
        }
    }
}

/// Copies that make a champion of this many stars.
pub fn copies_for(stars: u8) -> u32 {
    3_u32.pow(u32::from(stars.clamp(1, 4)) - 1)
}

/// Everything the rules look at.
pub struct Facts<'a> {
    pub names: &'a Names,
    pub hand: &'a Hand,
    /// The own board of the last combat.
    pub units: &'a [Unit],
    pub shop: &'a Shop,
    pub comp: Option<&'a Comp>,
    pub level: Option<u8>,
    pub gold: Option<u32>,
    pub round: Option<Round>,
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
    /// One more copy for the plan.
    Copy,
    /// Two stars for a champion outside of the plan.
    Pair,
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
            let held = self.hand.copies(champion) + picked as u32;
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

    fn reason(&self, champion: usize, held: u32, unlocks: &[Unlock]) -> Option<Why> {
        let makes = match held + 1 {
            3 => Some(2),
            9 => Some(3),
            _ => None,
        };
        let spot = self
            .comp
            .and_then(|comp| comp.board.iter().find(|spot| spot.champion == champion));
        if let Some(spot) = spot {
            // Two stars are worth it for everyone, three only where it matters.
            let wanted = copies_for(spot.stars.unwrap_or(2).max(2));
            if held < wanted {
                return Some(match makes {
                    Some(stars) => Why::Stars(stars),
                    None if held == 0 => Why::New,
                    None => Why::Copy,
                });
            }
        }
        let early = self.round.is_some_and(|round| round.stage <= 2);
        let starts = |comp: &Comp| comp.early.iter().any(|kit| kit.champion == champion);
        if early && held == 0 && self.comp.is_some_and(starts) {
            return Some(Why::Start);
        }
        let helped = unlocks.iter().find(|one| one.ways.contains(&champion));
        if let Some(one) = helped.filter(|_| held == 0) {
            return Some(Why::Unlock(one.champion));
        }
        (makes == Some(2) && spot.is_none()).then_some(Why::Pair)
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
                        0 => format!("masz {gold} zł, nie wydawaj do końca walki"),
                        missing => format!("masz {gold} zł, brakuje {missing}"),
                    };
                }
            }
            Some(Needs::Holder {
                ids,
                traits,
                stars,
                items,
            }) => self.holder(&mut one, ids, traits, (*stars, *items)),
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
        if have.len() >= count {
            let bench = have.iter().filter(|at| self.on_board(**at).is_none());
            let bench: Vec<usize> = bench.copied().collect();
            let fielded = have.len() - bench.len();
            one.now = if fielded >= count {
                "warunek spełniony, szukaj w sklepie".into()
            } else {
                format!("masz komplet, wystaw: {}", self.list(&bench))
            };
            return;
        }
        // On sale first, then the cheap ones. Locked champions are no help.
        let on_sale = |at: usize| self.shop.contains(&Card::Champion(at));
        let locked =
            |at: usize| self.names.champions[at].unlock.is_some() && !self.hand.is_unlocked(at);
        other.retain(|at| on_sale(*at) || !locked(*at));
        other.sort_by_key(|at| (!on_sale(*at), self.names.champions[*at].cost));
        one.ways.clone_from(&other);
        other.truncate(WAYS);
        one.now = format!("masz {}/{count}, kup np. {}", have.len(), self.list(&other));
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
                missing.push(format!("itemów: {}", items - unit.items.len()));
            }
            one.now = if missing.is_empty() {
                "warunek spełniony, szukaj w sklepie".into()
            } else {
                format!("{}: brakuje {}", self.name(at), missing.join(" i "))
            };
            return;
        }
        let have: Vec<usize> = fits
            .iter()
            .copied()
            .filter(|at| self.hand.has(*at))
            .collect();
        if let Some(first) = have.first() {
            one.now = format!("wystaw: {}", self.name(*first));
            return;
        }
        let mut ways = fits;
        ways.sort_by_key(|at| self.names.champions[*at].cost);
        one.ways.clone_from(&ways);
        ways.truncate(WAYS);
        one.now = format!("kup np. {}", self.list(&ways));
    }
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
    use crate::guide::{Guide, Kit, Spot};

    struct Game {
        names: Names,
        hand: Hand,
        units: Vec<Unit>,
        shop: Shop,
        comp: Option<Comp>,
        level: Option<u8>,
        gold: Option<u32>,
        round: Option<Round>,
    }

    impl Game {
        fn new() -> Self {
            Self {
                names: Names::embedded(),
                hand: Hand::default(),
                units: Vec::new(),
                shop: Shop::default(),
                comp: None,
                level: Some(7),
                gold: Some(50),
                round: Some(Round { stage: 3, round: 2 }),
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
                level: self.level,
                gold: self.gold,
                round: self.round,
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
        // Unread once: whatever it was, it is not known who was bought.
        let unread = game.cards(["Jhin", "?", "Jhin", "Graves", "Elise"]);
        game.hand.see_shop(unread);
        game.hand.see_shop(covered);
        assert_eq!(game.hand.copies(game.at("Ahri")), 0);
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
        assert!(now.starts_with("masz 2/3, kup np. Graves"), "{now}");
        assert_eq!(game.buys(), [(1, Why::Unlock(game.at("Evelynn")))]);
        game.hold("Graves", 1);
        assert_eq!(game.now("Evelynn"), "masz komplet, wystaw: Graves");
        game.field("Graves", 1, 0);
        assert_eq!(game.now("Evelynn"), "warunek spełniony, szukaj w sklepie");
        // Seen in the shop: nothing left to unlock.
        let shop = game.cards(["Evelynn", "Graves", "Jhin", "", ""]);
        game.hand.see_shop(shop);
        assert!(game.facts().unlocks(&[]).is_empty());
    }

    #[test]
    fn unlocks_know_gold_items_and_stars() {
        let mut game = Game::new();
        assert_eq!(game.now("Pyke"), "masz 50 zł, brakuje 35");
        game.gold = Some(90);
        assert!(game.now("Pyke").contains("nie wydawaj"));
        game.level = Some(5);
        let found = game.facts().unlocks(&[game.at("Pyke")]);
        assert_eq!(found[0].level, Some(7));

        assert_eq!(game.now("Tibbers"), "kup np. Annie");
        game.field("Annie", 1, 0);
        assert_eq!(game.now("Tibbers"), "Annie: brakuje 2★ i itemów: 1");
        game.units.clear();
        game.field("Annie", 2, 1);
        assert!(game.now("Tibbers").starts_with("warunek spełniony"));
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
