//! Chance to find copies of a champion in the shop for some gold.

const SLOTS: usize = 5;
/// Price of new cards.
const REROLL: u32 = 2;

pub struct Question {
    /// Price of the champion.
    pub cost: u32,
    /// How often a card has this price at the player's level.
    pub odds: f32,
    /// Copies that nobody holds.
    pub left: u32,
    /// The same for all champions of this price together.
    pub pool: u32,
    /// Copies that are wanted.
    pub need: u32,
    /// Gold for the copies and the rerolls together.
    pub gold: u32,
    /// The part of it that may go into rerolls.
    pub paid: u32,
    /// Rerolls that cost nothing.
    pub free: u32,
}

/// Follows every number of copies found, roll by roll, until the gold is gone.
/// Copies are bought as they show up, which leaves less for rolling. Free
/// rerolls come first, as in the game.
pub fn chance(question: &Question) -> f32 {
    let Question {
        cost,
        odds,
        left,
        pool,
        need,
        gold,
        paid,
        free,
    } = *question;
    if need == 0 {
        return 1.0;
    }
    if left < need || cost == 0 {
        return 0.0;
    }
    let need = need as usize;
    let mut found = vec![0.0_f32; need + 1];
    found[0] = 1.0;
    for rolls in 0.. {
        let mut rolled = false;
        // What all rerolls cost, this one included.
        let price = (rolls + 1_u32).saturating_sub(free) * REROLL;
        let mut next = vec![0.0; need + 1];
        next[need] = found[need];
        for (have, share) in found.iter().copied().enumerate().take(need) {
            if share == 0.0 {
                continue;
            }
            let left_over = gold.checked_sub(price + have as u32 * cost);
            let Some(gold) = left_over.filter(|_| price <= paid) else {
                next[have] += share;
                continue;
            };
            rolled = true;
            let taken = have as u32;
            let shop = one_shop(odds, left - taken, pool.saturating_sub(taken));
            for (hits, likely) in shop.into_iter().enumerate() {
                let bought = hits.min((gold / cost) as usize).min(need - have);
                next[have + bought] += share * likely;
            }
        }
        found = next;
        if !rolled {
            break;
        }
    }
    found[need].min(1.0)
}

/// How likely each number of copies is in a single shop.
fn one_shop(odds: f32, left: u32, pool: u32) -> [f32; SLOTS + 1] {
    let mut hits = [0.0; SLOTS + 1];
    hits[0] = 1.0;
    for _ in 0..SLOTS {
        let mut next = [0.0; SLOTS + 1];
        for (found, share) in hits.into_iter().enumerate() {
            let taken = found as u32;
            let part = left.saturating_sub(taken) as f32 / pool.saturating_sub(taken).max(1) as f32;
            let hit = (odds * part).min(1.0);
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

    /// The expected values come from drawing 20 000 random shops.
    #[test]
    fn chances_match_a_simulation() {
        let close = |question: Question, expected: f32| {
            let found = chance(&question);
            assert!((found - expected).abs() < 0.01, "{found} is not {expected}");
        };
        let ask = |cost, odds, copies: u32, kinds: u32, gone: u32, need, gold| Question {
            cost,
            odds,
            left: copies - gone,
            pool: copies * kinds - gone,
            need,
            gold,
            paid: gold,
            free: 0,
        };
        close(ask(4, 0.3, 10, 22, 0, 1, 30), 0.591);
        close(ask(5, 0.15, 9, 23, 2, 1, 40), 0.354);
        close(ask(4, 0.1, 10, 22, 4, 2, 50), 0.028);
    }

    #[test]
    fn edges_make_sense() {
        let ask = |left, need, gold| {
            chance(&Question {
                cost: 4,
                odds: 0.3,
                left,
                pool: 200,
                need,
                gold,
                paid: gold,
                free: 0,
            })
        };
        assert_eq!(ask(5, 0, 0), 1.0);
        assert_eq!(ask(5, 1, 1), 0.0);
        assert_eq!(ask(1, 2, 90), 0.0);
        assert!(ask(9, 2, 20) < ask(9, 2, 50) && ask(9, 2, 50) < ask(9, 2, 90));
        // An empty pool must not divide by zero.
        let empty = Question {
            cost: 1,
            odds: 1.0,
            left: 1,
            pool: 0,
            need: 1,
            gold: 4,
            paid: 4,
            free: 0,
        };
        assert!((0.0..=1.0).contains(&chance(&empty)));
    }

    #[test]
    fn free_rerolls_are_worth_their_price() {
        let ask = |need, gold, paid, free| {
            chance(&Question {
                cost: 2,
                odds: 0.4,
                left: 25,
                pool: 400,
                need,
                gold,
                paid,
                free,
            })
        };
        // Eight free ones are as good as 16 gold more.
        let (free, gold) = (ask(2, 20, 20, 8), ask(2, 36, 36, 0));
        assert!((free - gold).abs() < 0.001, "{free} {gold}");
        // Gold may be there for the champion only.
        assert!(ask(1, 2, 0, 1) > 0.1 && ask(1, 2, 0, 1) < ask(1, 2, 0, 8));
        assert_eq!((ask(1, 2, 0, 0), ask(1, 1, 0, 8)), (0.0, 0.0));
    }
}
