//! Notices purchases in the shop at once. Names are read when the picture has
//! settled, but a player who rolls buys a card and asks for new ones within the
//! same second. So the looks of the cards are compared several times a second,
//! and the gold tells whether a card that changed was really bought.

use std::time::{Duration, Instant};

use crate::screen::{CARDS, Card, Shop, differ};

/// Price of new cards.
const REROLL: u32 = 2;
/// The gold follows the cards within this time.
const GOLD_FOLLOWS: Duration = Duration::from_millis(1000);
/// New cards may still be fading in for this long.
const FADES: Duration = Duration::from_millis(300);
/// Gold that went elsewhere, such as into experience, is let go after this time.
const STRAY: Duration = Duration::from_millis(500);

/// Something has to look the same for this long, however often it is looked at.
/// The cards turn, and the gold counts up and down.
pub const SETTLES: Duration = Duration::from_millis(120);

/// How the names of the five cards look right now.
#[derive(Clone, Debug, Default)]
pub struct Glimpse {
    pub looks: [Vec<u8>; CARDS],
    /// Whether there is any text at all.
    pub text: [bool; CARDS],
}

impl Glimpse {
    fn is_same(&self, other: &Self, at: usize) -> bool {
        self.text[at] == other.text[at] && !differ(&self.looks[at], &other.looks[at])
    }
}

/// A card that was read, and how its name looked then.
struct Name {
    champion: usize,
    price: u32,
    look: Vec<u8>,
}

/// The cards of a shop. None was bought or could not be read.
type Known = [Option<Name>; CARDS];

/// Cards that changed right before the whole shop did.
struct Doubt {
    cards: Bought,
    price: u32,
    /// What the new cards cost.
    reroll: u32,
    gold: u32,
    since: Instant,
}

/// Who was bought from which card.
pub type Bought = [Option<usize>; CARDS];

#[derive(Debug, PartialEq)]
pub enum Note {
    Bought(Bought),
    /// A card is gone from a shop that nobody has read so far. The picture
    /// that was kept of it is worth reading now.
    ReadKept,
    /// These cards are new: keep the picture.
    Keep,
}

#[derive(Default)]
pub struct Glance {
    /// The next new cards cost nothing.
    pub is_free: bool,
    known: Option<Known>,
    /// Cards that are not read yet.
    kept: Option<Glimpse>,
    /// Cards that looked changed the last time, and since when they are blank.
    open: [Option<Option<Instant>>; CARDS],
    /// Gold before the open cards changed.
    calm: Option<u32>,
    /// Since when gold is missing that fits no card.
    stray: Option<Instant>,
    doubt: Option<Doubt>,
    /// What the newest look read, and since when.
    raw: Option<(u32, Instant)>,
    /// The same for a while.
    gold: Option<u32>,
    moved: Option<Instant>,
}

impl Glance {
    /// Whether the cards changed so recently that the player is likely to buy
    /// or to roll.
    pub fn is_busy(&self, time: Instant, lasts: Duration) -> bool {
        self.moved
            .is_some_and(|moved| time.duration_since(moved) < lasts)
    }

    /// Takes over what the cards say. `price` is that of a champion.
    pub fn learn(&mut self, shop: &Shop, look: Glimpse, price: impl Fn(usize) -> u32) {
        self.kept = None;
        let mut old = self.known.take().unwrap_or_default();
        let both = old.iter().zip(shop).filter_map(|(old, new)| match new {
            Card::Champion(new) => Some(old.as_ref()?.champion == *new),
            Card::Empty | Card::Unread => None,
        });
        let both: Vec<bool> = both.collect();
        let same = !both.is_empty() && both.iter().all(|same| *same);
        if !same {
            (self.open, self.stray) = ([None; CARDS], None);
        }
        let mut known = Known::default();
        for (at, look) in look.looks.into_iter().enumerate() {
            known[at] = match shop[at] {
                Card::Champion(champion) => Some(Name {
                    champion,
                    price: price(champion),
                    look,
                }),
                // Something covers it, but it is known who that is.
                Card::Unread if same => old[at].take(),
                Card::Empty | Card::Unread => None,
            };
        }
        self.known = known.iter().any(Option::is_some).then_some(known);
    }

    /// The picture that was kept is read. What is gone from it since then shows
    /// in the next look.
    pub fn learn_kept(&mut self, shop: &Shop, price: impl Fn(usize) -> u32) {
        if let Some(look) = self.kept.take() {
            self.learn(shop, look, price);
        }
    }

    /// One look at the cards and the gold.
    pub fn see(&mut self, now: &Glimpse, gold: Option<u32>, time: Instant) -> Vec<Note> {
        let same = self.raw.filter(|(before, _)| Some(*before) == gold);
        self.raw = same.or(gold.map(|gold| (gold, time)));
        if let Some((gold, since)) = self.raw
            && time.duration_since(since) >= SETTLES
        {
            self.gold = Some(gold);
        }
        let mut notes: Vec<Note> = self.settle(time).into_iter().collect();
        if let Some(known) = &self.known {
            let names = known.iter().enumerate();
            let names = names.filter_map(|(at, name)| Some((at, name.as_ref()?)));
            let (same, changed): (Vec<_>, Vec<_>) =
                names.partition(|(at, name)| !differ(&name.look, &now.looks[*at]));
            let changed: Vec<usize> = changed.into_iter().map(|(at, _)| at).collect();
            let same = same.len();
            if same > 0 && changed.len() <= 2 * same {
                notes.extend(self.same_shop(now, &changed, time));
                return notes;
            }
            self.leave(time);
        }
        self.unread_shop(now, time, &mut notes);
        notes
    }

    /// Some cards may be gone, but it is still the shop that was read.
    fn same_shop(&mut self, now: &Glimpse, changed: &[usize], time: Instant) -> Option<Note> {
        let before = std::mem::take(&mut self.open);
        if changed.is_empty() {
            (self.calm, self.stray) = (self.gold, None);
            return None;
        }
        self.moved = Some(time);
        let known = self.known.as_mut()?;
        for at in changed {
            let since = before[*at].flatten().unwrap_or(time);
            self.open[*at] = Some((!now.text[*at]).then_some(since));
        }
        let price = |at: usize| known[at].as_ref().map_or(0, |name| name.price);
        // Blank for a while: nothing passes over a card that long.
        let blank = |at: &usize| {
            let since = self.open[*at].flatten();
            since.is_some_and(|since| time.duration_since(since) >= SETTLES)
        };
        let (mut sure, open): (Vec<usize>, Vec<usize>) = changed.iter().copied().partition(blank);
        let paid: u32 = sure.iter().map(|at| price(*at)).sum();
        // The mouse or its hint covers a card that was just clicked. It counts
        // when exactly its price is gone.
        let spent = self.calm.zip(self.gold);
        let spent = spent.map_or(0, |(calm, gold)| calm.saturating_sub(gold + paid));
        if spent > 0 {
            let all: u32 = open.iter().map(|at| price(*at)).sum();
            let mut fits = open.iter().filter(|at| price(**at) == spent);
            if all == spent {
                sure.extend(&open);
            } else if let (Some(at), None) = (fits.next(), fits.next()) {
                sure.push(*at);
            }
        }
        if sure.is_empty() {
            // It went elsewhere, or gold came in.
            let since = *self.stray.get_or_insert(time);
            if spent == 0 || time.duration_since(since) >= STRAY {
                self.stray = None;
                self.calm = self.gold.or(self.calm);
            }
            return None;
        }
        let paid: u32 = sure.iter().map(|at| price(*at)).sum();
        self.calm = self.calm.map(|calm| calm.saturating_sub(paid));
        let mut bought = [None; CARDS];
        for at in sure {
            self.open[at] = None;
            bought[at] = known[at].take().map(|name| name.champion);
        }
        Some(Note::Bought(bought))
    }

    /// The shop that was read is gone. Cards that had just changed were bought
    /// if the gold says so.
    fn leave(&mut self, time: Instant) {
        let open = std::mem::take(&mut self.open);
        self.stray = None;
        let Some((known, gold)) = self.known.take().zip(self.calm.take()) else {
            return;
        };
        let mut cards = [None; CARDS];
        let mut price = 0;
        for at in (0..CARDS).filter(|at| open[*at].is_some()) {
            if let Some(name) = &known[at] {
                cards[at] = Some(name.champion);
                price += name.price;
            }
        }
        if price > 0 {
            self.doubt = Some(Doubt {
                cards,
                price,
                reroll: if self.is_free { 0 } else { REROLL },
                gold,
                since: time,
            });
        }
    }

    /// Decides about cards that changed right before new ones came.
    fn settle(&mut self, time: Instant) -> Option<Note> {
        let doubt = self.doubt.as_ref()?;
        if self.spent(doubt) == Some(doubt.price + doubt.reroll) {
            let cards = doubt.cards;
            self.doubt = None;
            return Some(Note::Bought(cards));
        }
        if time.duration_since(doubt.since) > GOLD_FOLLOWS {
            self.doubt = None;
        }
        None
    }

    /// Gold that is gone since the cards changed.
    fn spent(&self, doubt: &Doubt) -> Option<u32> {
        doubt.gold.checked_sub(self.gold?)
    }

    fn unread_shop(&mut self, now: &Glimpse, time: Instant, notes: &mut Vec<Note>) {
        if let Some(kept) = &self.kept {
            if (0..CARDS).all(|at| kept.is_same(now, at)) {
                self.calm = self.gold;
                return;
            }
            let with_text = |at: &usize| kept.text[*at];
            let new = |at: &usize| !kept.is_same(now, *at);
            let changed = (0..CARDS).filter(with_text).filter(new).count();
            let same = (0..CARDS).filter(with_text).count() - changed;
            let more = (0..CARDS).any(|at| now.text[at] && !kept.text[at]);
            if same > 0 && !more && changed <= 2 * same {
                notes.push(Note::ReadKept);
                return;
            }
        }
        // Rolled again: the gold can tell nothing about the last roll any more.
        let old = |doubt: &Doubt| {
            let rolled = doubt.reroll > 0 && self.spent(doubt) == Some(doubt.reroll);
            time.duration_since(doubt.since) > FADES || rolled
        };
        if self.doubt.as_ref().is_some_and(old) {
            self.doubt = None;
        }
        if now.text.iter().any(|text| *text) {
            self.moved = Some(time);
        }
        self.calm = None;
        self.kept = Some(now.clone());
        notes.push(Note::Keep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: [Note; 0] = [];

    /// A shop as numbers: 0 is a blank card, everything else a name.
    fn look(cards: [u8; CARDS]) -> Glimpse {
        Glimpse {
            looks: cards.map(|card| vec![card.wrapping_mul(40); 3]),
            text: cards.map(|card| card > 0),
        }
    }

    struct Game {
        glance: Glance,
        time: Instant,
    }

    impl Game {
        /// Five champions, each costs as much as its number.
        fn new() -> Self {
            let mut game = Self {
                glance: Glance::default(),
                time: Instant::now(),
            };
            game.read([1, 2, 3, 4, 5]);
            assert_eq!(game.see([1, 2, 3, 4, 5], 50), NOTHING);
            assert_eq!(game.see([1, 2, 3, 4, 5], 50), NOTHING);
            game
        }

        fn read(&mut self, cards: [u8; CARDS]) {
            let shop = cards.map(|card| match card {
                0 => Card::Empty,
                card => Card::Champion(card.into()),
            });
            self.glance.learn(&shop, look(cards), |at| at as u32);
        }

        fn see(&mut self, cards: [u8; CARDS], gold: u32) -> Vec<Note> {
            self.time += Duration::from_millis(130);
            self.glance.see(&look(cards), Some(gold), self.time)
        }
    }

    fn bought(at: usize, champion: usize) -> Note {
        let mut cards = [None; CARDS];
        cards[at] = Some(champion);
        Note::Bought(cards)
    }

    #[test]
    fn a_card_that_stays_blank_was_bought() {
        let mut game = Game::new();
        assert_eq!(game.see([1, 0, 3, 4, 5], 50), NOTHING);
        assert_eq!(game.see([1, 0, 3, 4, 5], 48), [bought(1, 2)]);
        assert_eq!(game.see([1, 0, 3, 4, 5], 48), NOTHING);
        // One that comes back was only covered.
        assert_eq!(game.see([1, 0, 3, 0, 5], 48), NOTHING);
        assert_eq!(game.see([1, 0, 3, 4, 5], 48), NOTHING);
        assert_eq!(game.see([1, 0, 3, 4, 5], 48), NOTHING);
    }

    #[test]
    fn the_mouse_on_a_card_does_not_hide_a_purchase() {
        let mut game = Game::new();
        // 6 is something else in place of the name.
        assert_eq!(game.see([1, 2, 6, 4, 5], 50), NOTHING);
        assert_eq!(game.see([1, 2, 6, 4, 5], 50), NOTHING);
        assert_eq!(game.see([1, 2, 6, 4, 5], 47), NOTHING);
        assert_eq!(game.see([1, 2, 6, 4, 5], 47), [bought(2, 3)]);
        // Experience costs something else, and later the card is bought.
        for _ in 0..6 {
            assert_eq!(game.see([1, 6, 6, 4, 5], 43), NOTHING);
        }
        // Reading the names again in between changes nothing.
        let [a, .., d, e] = [1, 2, 3, 4, 5].map(Card::Champion);
        let shop = [a, Card::Unread, Card::Unread, d, e];
        game.glance
            .learn(&shop, look([1, 6, 6, 4, 5]), |at| at as u32);
        assert_eq!(game.see([1, 6, 6, 4, 5], 41), NOTHING);
        assert_eq!(game.see([1, 6, 6, 4, 5], 41), [bought(1, 2)]);
    }

    #[test]
    fn bought_and_rolled_at_once() {
        let mut game = Game::new();
        assert_eq!(game.see([1, 0, 3, 4, 5], 50), NOTHING);
        assert_eq!(game.see([3, 4, 1, 5, 2], 46), [Note::Keep]);
        assert_eq!(game.see([3, 4, 1, 5, 2], 46), [bought(1, 2)]);
        assert_eq!(game.see([3, 4, 1, 5, 2], 46), NOTHING);
    }

    #[test]
    fn a_free_roll_costs_only_what_was_bought() {
        let mut game = Game::new();
        game.glance.is_free = true;
        assert_eq!(game.see([1, 0, 3, 4, 5], 50), NOTHING);
        assert_eq!(game.see([3, 4, 1, 5, 2], 48), [Note::Keep]);
        assert_eq!(game.see([3, 4, 1, 5, 2], 48), [bought(1, 2)]);
        // Rolling alone leaves the gold as it is.
        let mut game = Game::new();
        game.glance.is_free = true;
        assert_eq!(game.see([1, 0, 3, 4, 5], 50), NOTHING);
        assert_eq!(game.see([3, 4, 1, 5, 2], 50), [Note::Keep]);
        assert_eq!(game.see([3, 4, 1, 5, 2], 50), NOTHING);
        assert_eq!(game.see([3, 4, 1, 5, 2], 50), NOTHING);
    }

    #[test]
    fn a_roll_alone_buys_nothing() {
        let mut game = Game::new();
        // The old cards fade away one after the other.
        assert_eq!(game.see([1, 0, 3, 4, 5], 50), NOTHING);
        assert_eq!(game.see([3, 4, 1, 5, 2], 48), [Note::Keep]);
        assert_eq!(game.see([3, 4, 1, 5, 2], 48), NOTHING);
        // Rolling on costs as much as that card, but it is another roll.
        assert_eq!(game.see([5, 5, 2, 1, 1], 48), [Note::Keep]);
        assert_eq!(game.see([5, 5, 2, 1, 1], 46), NOTHING);
        assert_eq!(game.see([5, 5, 2, 1, 1], 46), NOTHING);
    }

    #[test]
    fn a_shop_that_was_never_read_is_read_from_the_kept_picture() {
        let mut game = Game::new();
        assert_eq!(game.see([3, 4, 1, 5, 2], 48), [Note::Keep]);
        assert_eq!(game.see([3, 4, 1, 5, 2], 48), NOTHING);
        assert_eq!(game.see([3, 0, 1, 5, 2], 48), [Note::ReadKept]);
        let shop = [3, 4, 1, 5, 2].map(Card::Champion);
        game.glance.learn_kept(&shop, |at| at as u32);
        assert_eq!(game.see([3, 0, 1, 5, 2], 44), NOTHING);
        assert_eq!(game.see([3, 0, 1, 5, 2], 44), [bought(1, 4)]);
    }

    #[test]
    fn a_shop_out_of_sight_sells_nothing() {
        let mut game = Game::new();
        assert_eq!(game.see([0; CARDS], 50), [Note::Keep]);
        assert_eq!(game.see([0; CARDS], 50), NOTHING);
        assert_eq!(game.see([1, 2, 3, 4, 5], 50), [Note::Keep]);
        assert_eq!(game.see([1, 2, 3, 4, 5], 50), NOTHING);
    }
}
