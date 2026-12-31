//! Chance to find copies of a champion in the shop for some gold.

const SLOTS: usize = 5;
/// Price of new cards.
pub const REROLL: u32 = 2;

/// Copies in the shared pool, seen from one card of the shop.
#[derive(Clone, Copy)]
pub struct Pool {
    /// How often a card has the price of the champion at the player's level.
    pub odds: f32,
    /// Copies that nobody holds.
    pub left: u32,
    /// The same for all champions of this price together.
    pub all: u32,
}

impl Pool {
    /// Whether the next card is the champion, after so many copies were taken.
    fn card(self, taken: u32) -> f32 {
        let left = self.left.saturating_sub(taken) as f32;
        (self.odds * left / self.all.saturating_sub(taken).max(1) as f32).min(1.0)
    }
}

/// Gold and what it may be spent on.
#[derive(Clone, Copy)]
pub struct Purse {
    pub gold: u32,
    /// Rolling stops here. A champion that shows up may still be bought.
    pub keep: u32,
    /// Rerolls that cost nothing.
    pub free: u32,
}

impl Purse {
    /// Rerolls when nothing is bought on the way.
    pub fn rolls(self) -> u32 {
        self.free + self.gold.saturating_sub(self.keep) / REROLL
    }
}

/// How likely it is to find copies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chance {
    /// At least one of them.
    pub next: f32,
    /// As many as are wanted.
    pub all: f32,
}

/// Follows every number of copies found, roll by roll, until the gold is gone.
/// Copies are bought as they show up, which leaves less for rolling. Free
/// rerolls come first, as in the game.
pub fn chance(pool: Pool, cost: u32, need: u32, purse: Purse) -> Chance {
    let Purse { gold, keep, free } = purse;
    // More than there are cannot be found, but the first ones can.
    let aim = need.min(pool.left) as usize;
    if aim == 0 || cost == 0 {
        let all = f32::from(u8::from(need == 0));
        return Chance { next: all, all };
    }
    let mut found = vec![0.0_f32; aim + 1];
    found[0] = 1.0;
    for rolls in 0_u32.. {
        let mut rolled = false;
        // What all rerolls cost, this one included.
        let price = (rolls + 1).saturating_sub(free) * REROLL;
        let least = if rolls < free { 0 } else { keep };
        let mut next = vec![0.0; aim + 1];
        next[aim] = found[aim];
        for (have, share) in found.iter().copied().enumerate().take(aim) {
            if share == 0.0 {
                continue;
            }
            let left = gold.checked_sub(price + have as u32 * cost);
            let Some(gold) = left.filter(|left| *left >= least) else {
                next[have] += share;
                continue;
            };
            rolled = true;
            for (hits, likely) in one_shop(pool, have as u32).into_iter().enumerate() {
                let bought = hits.min((gold / cost) as usize).min(aim - have);
                next[have + bought] += share * likely;
            }
        }
        found = next;
        if !rolled {
            break;
        }
    }
    let whole = aim as u32 == need;
    Chance {
        next: (1.0 - found[0]).clamp(0.0, 1.0),
        all: if whole { found[aim].min(1.0) } else { 0.0 },
    }
}

/// Chance that so many shops have at least one of several champions.
pub fn any(pools: &[Pool], rolls: u32) -> f32 {
    let card: f32 = pools.iter().map(|pool| pool.card(0)).sum();
    let none = (1.0 - card).max(0.0);
    1.0 - none.powi((rolls * SLOTS as u32) as i32)
}

/// Gold that it takes on average to roll for all copies and to buy them. None
/// when there are not enough.
pub fn price(pool: Pool, cost: u32, need: u32) -> Option<u32> {
    if pool.left < need || pool.odds <= 0.0 {
        return None;
    }
    let shops = (0..need).map(|taken| 1.0 / (SLOTS as f32 * pool.card(taken)));
    let rolls = shops.sum::<f32>() * REROLL as f32;
    Some(rolls.round() as u32 + need * cost)
}

/// How likely each number of copies is in a single shop.
fn one_shop(pool: Pool, taken: u32) -> [f32; SLOTS + 1] {
    let mut hits = [0.0; SLOTS + 1];
    hits[0] = 1.0;
    for _ in 0..SLOTS {
        let mut next = [0.0; SLOTS + 1];
        for (found, share) in hits.into_iter().enumerate() {
            let hit = pool.card(taken + found as u32);
            next[found] += share * (1.0 - hit);
            if found < SLOTS {
                next[found + 1] += share * hit;
            }
        }
        hits = next;
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool(odds: f32, copies: u32, kinds: u32, gone: u32) -> Pool {
        Pool {
            odds,
            left: copies - gone,
            all: copies * kinds - gone,
        }
    }

    fn purse(gold: u32, keep: u32, free: u32) -> Purse {
        Purse { gold, keep, free }
    }

    /// The expected values come from drawing 20 000 random shops.
    #[test]
    fn chances_match_a_simulation() {
        let close = |found: f32, expected: f32| {
            assert!((found - expected).abs() < 0.01, "{found} is not {expected}");
        };
        let ask = |pool, cost, need, gold| chance(pool, cost, need, purse(gold, 0, 0)).all;
        close(ask(pool(0.3, 10, 22, 0), 4, 1, 30), 0.591);
        close(ask(pool(0.15, 9, 23, 2), 5, 1, 40), 0.354);
        close(ask(pool(0.1, 10, 22, 4), 4, 2, 50), 0.028);
    }

    #[test]
    fn edges_make_sense() {
        let ask = |left, need, gold| {
            let all = 200;
            let pool = Pool {
                odds: 0.3,
                left,
                all,
            };
            chance(pool, 4, need, purse(gold, 0, 0))
        };
        assert_eq!(ask(5, 0, 0).all, 1.0);
        assert_eq!(ask(5, 1, 1).all, 0.0);
        // Two are too many, but the first one may come.
        let (one, two) = (ask(1, 1, 90), ask(1, 2, 90));
        assert_eq!((two.all, two.next), (0.0, one.next));
        assert!(ask(9, 2, 20).all < ask(9, 2, 50).all);
        assert!(ask(9, 2, 50).all < ask(9, 2, 90).all);
        assert!(ask(9, 2, 50).next > ask(9, 2, 50).all);
        // An empty pool must not divide by zero.
        let empty = Pool {
            odds: 1.0,
            left: 1,
            all: 0,
        };
        assert!((0.0..=1.0).contains(&chance(empty, 1, 1, purse(4, 0, 0)).all));
    }

    /// Three copies of a 3-cost on level 7 with a little more than 50 gold.
    #[test]
    fn a_hit_may_be_bought_with_the_saved_gold() {
        let three = pool(0.43, 18, 13, 3);
        let one = chance(three, 3, 6, purse(52, 50, 0));
        assert!((0.1..0.2).contains(&one.next), "{one:?}");
        assert!(one.all < 0.01);
        // The saved gold is not for rolling.
        assert_eq!(chance(three, 3, 6, purse(51, 50, 0)).next, 0.0);
        let more = chance(three, 3, 6, purse(60, 50, 0));
        assert!(more.next > 3.0 * one.next);
        assert_eq!(purse(60, 50, 2).rolls(), 7);
    }

    #[test]
    fn free_rerolls_are_worth_their_price() {
        let two = Pool {
            odds: 0.4,
            left: 25,
            all: 400,
        };
        let ask = |need, gold, keep, free| chance(two, 2, need, purse(gold, keep, free)).all;
        // Eight free ones are as good as 16 gold more.
        let (free, gold) = (ask(2, 20, 0, 8), ask(2, 36, 0, 0));
        assert!((free - gold).abs() < 0.001, "{free} {gold}");
        // Gold may be there for the champion only.
        assert!(ask(1, 2, 2, 1) > 0.1 && ask(1, 2, 2, 1) < ask(1, 2, 2, 8));
        assert_eq!((ask(1, 2, 2, 0), ask(1, 1, 1, 8)), (0.0, 0.0));
    }

    #[test]
    fn several_champions_are_easier_to_find_than_one() {
        let four = pool(0.3, 10, 13, 0);
        let alone = any(&[four], 10);
        let one = chance(four, 4, 1, purse(24, 4, 0)).next;
        assert!((alone - one).abs() < 0.01, "{alone} {one}");
        assert!(any(&[four; 3], 10) > alone && any(&[], 10) == 0.0);
    }

    #[test]
    fn the_price_of_many_copies() {
        // One card in 40 is the champion: eight shops for each copy.
        let even = Pool {
            odds: 0.5,
            left: 1000,
            all: 20_000,
        };
        assert_eq!(price(even, 3, 1), Some(16 + 3));
        let six = price(even, 3, 6).unwrap();
        assert!((6 * 19..6 * 19 + 3).contains(&six));
        assert_eq!(price(pool(0.3, 10, 13, 8), 4, 3), None);
    }
}
