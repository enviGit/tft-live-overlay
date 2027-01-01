//! Notices which augment was taken. The game writes that nowhere, but the
//! pointer was on its card. Every choice gives a single augment, so a better
//! guess takes the place of an earlier one.

use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

use crate::{augments::Cards, screen::Round};

/// The offer is gone for so long at most when the program notices it.
const POINTED_LASTS: Duration = Duration::from_millis(2500);
/// The rounds in which augments are on offer.
const USUAL: [Round; 3] = [round(2, 1), round(3, 2), round(4, 2)];

const fn round(stage: u8, round: u8) -> Round {
    Round { stage, round }
}

/// An offer that went away.
struct Choice {
    round: Option<Round>,
    /// Every card that was on offer.
    cards: BTreeSet<usize>,
    /// What seems to have been taken.
    taken: Option<usize>,
    /// The player said so.
    is_sure: bool,
}

impl Choice {
    fn is_usual(&self) -> bool {
        self.round.is_some_and(|round| USUAL.contains(&round))
    }
}

#[derive(Default)]
pub struct Choosing {
    /// Every card of the offer that is open.
    shown: BTreeSet<usize>,
    /// All three cards of it were read at once.
    is_whole: bool,
    /// The last one under the pointer.
    pointed: Option<(usize, Instant)>,
    /// The last one under the pointer before the cards began to fade. Whoever
    /// has clicked moves on, maybe over another card.
    aimed: Option<(usize, Instant)>,
    past: Vec<Choice>,
}

impl Choosing {
    /// A card that was not read at this moment changes nothing.
    pub fn point(&mut self, cards: &Cards, slot: usize, is_still: bool, now: Instant) {
        if let Some(at) = cards[slot] {
            self.pointed = Some((at, now));
            if is_still {
                self.aimed = self.pointed;
            }
        }
    }

    /// Somebody who looks at the board in between has taken nothing, so the
    /// last choice goes on when its cards are back.
    pub fn open(&mut self, cards: &Cards) {
        self.is_whole |= cards.iter().all(Option::is_some);
        if let Some(last) = self.past.last().filter(|last| !last.is_sure) {
            // A single reroll changes one card.
            let same = cards.iter().flatten().filter(|at| last.cards.contains(at));
            if same.count() > 1 {
                let last = self.past.pop();
                self.shown
                    .extend(last.into_iter().flat_map(|one| one.cards));
                self.is_whole = true;
            }
        }
        self.shown.extend(cards.iter().flatten());
    }

    /// The offer went away. Augments come `once` in a stage, except in modes of
    /// their own.
    pub fn close(&mut self, now: Instant, round: Option<Round>, once: bool) {
        let fresh = |seen: Option<(usize, Instant)>| {
            let seen = seen.filter(|(_, since)| now.duration_since(*since) < POINTED_LASTS);
            seen.map(|(at, _)| at)
        };
        let aimed = fresh(self.aimed.take());
        let pointed = fresh(self.pointed.take());
        let new = Choice {
            round,
            cards: std::mem::take(&mut self.shown),
            taken: aimed.or(pointed),
            is_sure: false,
        };
        // Other words in the middle of the screen can look like two names.
        if !std::mem::take(&mut self.is_whole) && !new.is_usual() {
            return;
        }
        let same = |old: &Choice| {
            let rounds = old.round.zip(round);
            rounds.is_some_and(|(old, new)| old == new || once && old.stage == new.stage)
        };
        match self.past.iter_mut().find(|old| same(old)) {
            Some(old) if old.is_sure || old.is_usual() && !new.is_usual() => {}
            Some(old) => *old = new,
            None => self.past.push(new),
        }
    }

    /// The player says that an augment was taken, or that it was not.
    pub fn correct(&mut self, at: usize) {
        let mut past = self.past.iter_mut().rev();
        if let Some(choice) = past.find(|one| one.cards.contains(&at)) {
            choice.taken = (choice.taken != Some(at)).then_some(at);
            choice.is_sure = true;
        }
    }

    /// The augments of the player, the first one first.
    pub fn taken(&self) -> Vec<usize> {
        let mut found = Vec::new();
        for at in self.past.iter().filter_map(|one| one.taken) {
            if !found.contains(&at) {
                found.push(at);
            }
        }
        found
    }

    /// All that were on offer.
    pub fn offered(&self) -> BTreeSet<usize> {
        let past = self.past.iter().flat_map(|one| &one.cards);
        past.chain(&self.shown).copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARDS: Cards = [Some(1), Some(2), Some(3)];

    fn later(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    /// One whole offer from its first look to its end.
    fn take(choice: &mut Choosing, cards: Cards, slot: usize, at: Option<Round>, now: Instant) {
        choice.open(&cards);
        choice.point(&cards, slot, true, now);
        choice.close(now, at, true);
    }

    #[test]
    fn the_augment_under_the_pointer_was_taken() {
        let (now, mut choice) = (Instant::now(), Choosing::default());
        let at = Some(round(2, 1));
        choice.open(&CARDS);
        choice.point(&CARDS, 1, true, now);
        // The cards fade away, and one is not read any more.
        choice.point(&[Some(1), None, None], 1, false, now);
        choice.close(later(now, 1000), at, true);
        assert_eq!(choice.taken(), [2]);
        // The same cards again, one after the other and one of them new.
        choice.open(&[Some(9), None, None]);
        assert_eq!(choice.taken(), [2]);
        choice.open(&[Some(9), Some(2), None]);
        choice.open(&[Some(9), Some(2), Some(3)]);
        assert!(choice.taken().is_empty());
        choice.point(&[Some(9), Some(2), Some(3)], 0, true, later(now, 5000));
        choice.close(later(now, 5000), at, true);
        assert_eq!(choice.taken(), [9]);
        // The pointer was there too long ago.
        choice.open(&[Some(4), Some(5), Some(6)]);
        choice.point(&[Some(4), Some(5), Some(6)], 0, true, later(now, 6000));
        choice.close(later(now, 9000), Some(round(3, 2)), true);
        assert_eq!(choice.taken(), [9]);
        assert_eq!(choice.offered(), (1..=6).chain([9]).collect());
    }

    #[test]
    fn the_way_back_from_a_card_is_no_choice() {
        let (now, mut choice) = (Instant::now(), Choosing::default());
        choice.open(&CARDS);
        choice.point(&CARDS, 0, true, now);
        // Taken, and while the cards fade the pointer crosses another one.
        choice.point(&CARDS, 1, false, later(now, 200));
        choice.point(&CARDS, 2, false, later(now, 400));
        choice.close(later(now, 600), Some(round(2, 1)), true);
        assert_eq!(choice.taken(), [1]);
        // Cards that never stood still are better than nothing.
        choice.open(&[Some(4), Some(5), Some(6)]);
        choice.point(&[Some(4), Some(5), Some(6)], 2, false, now);
        choice.close(now, Some(round(3, 2)), true);
        assert_eq!(choice.taken(), [1, 6]);
    }

    #[test]
    fn a_stage_has_one_augment() {
        let (now, mut choice) = (Instant::now(), Choosing::default());
        let other = [Some(4), Some(5), Some(6)];
        take(&mut choice, CARDS, 0, Some(round(2, 1)), now);
        // Every card was rerolled out of sight.
        take(&mut choice, other, 1, Some(round(2, 1)), now);
        assert_eq!(choice.taken(), [5]);
        // Something that looked like an offer later in the stage.
        take(
            &mut choice,
            [Some(7), Some(8), Some(9)],
            0,
            Some(round(2, 5)),
            now,
        );
        assert_eq!(choice.taken(), [5]);
        // The other way round the usual round counts as well.
        take(
            &mut choice,
            [Some(7), Some(8), Some(9)],
            0,
            Some(round(3, 1)),
            now,
        );
        take(&mut choice, CARDS, 2, Some(round(3, 2)), now);
        assert_eq!(choice.taken(), [5, 3]);
        // In a mode of its own only the same round does.
        choice.open(&[Some(7), Some(8), Some(9)]);
        choice.point(&[Some(7), Some(8), Some(9)], 0, true, now);
        choice.close(now, Some(round(3, 4)), false);
        assert_eq!(choice.taken(), [5, 3, 7]);
    }

    #[test]
    fn two_words_are_no_offer() {
        let (now, mut choice) = (Instant::now(), Choosing::default());
        let some = [Some(1), None, Some(3)];
        take(&mut choice, some, 0, Some(round(2, 4)), now);
        assert!(choice.taken().is_empty() && choice.offered().is_empty());
        // At the right time the third one may have a name nobody knows.
        take(&mut choice, some, 0, Some(round(3, 2)), now);
        assert_eq!(choice.taken(), [1]);
    }

    #[test]
    fn the_player_has_the_last_word() {
        let (now, mut choice) = (Instant::now(), Choosing::default());
        let at = Some(round(2, 1));
        take(&mut choice, CARDS, 0, at, now);
        // Another card of the same choice takes its place.
        choice.correct(3);
        assert_eq!(choice.taken(), [3]);
        take(&mut choice, [Some(4), Some(5), Some(6)], 0, at, now);
        assert_eq!(choice.taken(), [3]);
        choice.correct(3);
        assert!(choice.taken().is_empty());
        choice.correct(99);
        assert!(choice.taken().is_empty());
    }
}
