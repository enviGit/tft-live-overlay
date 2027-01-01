//! Anvils and chests: which items they offer in place of the shop, who would use
//! each of them, and which one is the best.

use crate::{
    client::Unit,
    coach::Facts,
    guide::Comp,
    items::{Cause, Source},
    names::{Kind, Names, embedded, spellings},
    ocr::{Line, Word},
};

/// How alike a misread name has to be.
const MIN_SCORE: f64 = 0.80;
/// The free space between the names of two cards, as a part of the picture.
/// Words of one name stand closer.
const BETWEEN: f32 = 0.02;
/// Texts whose middles are closer than this are on the same card.
const SAME_CARD: f32 = 0.08;
/// Champions shown with an item.
const SHOWN: usize = 3;
/// A smaller lead does not make a best one.
const LEAD: f32 = 0.15;

/// An item on offer.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    /// Where its name stands: first as a part of the picture, later of the
    /// screen.
    pub middle: f32,
}

/// The names of all items, for reading.
pub struct Anvils {
    list: Vec<(String, Vec<String>)>,
}

/// What an item on offer is good for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// How good it is in general, "S" to "C".
    pub tier: Option<String>,
    /// Who would wear it, the best first.
    pub champions: Vec<usize>,
    /// What a component finishes together with one at hand.
    pub makes: Option<String>,
    pub worth: f32,
}

fn normalize(text: &str) -> String {
    let letters = text.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

impl Anvils {
    pub fn embedded(names: &Names) -> Self {
        let data = embedded();
        let list = names.wearable().filter_map(|id| {
            let english = data["items"][id].as_str()?;
            Some((id.clone(), spellings(id, english, normalize)))
        });
        Self {
            list: list.collect(),
        }
    }

    /// The item whose name is most like the text, and how much it is.
    fn closest(&self, text: &str) -> Option<(f64, &str)> {
        let query = normalize(text);
        if query.chars().count() < 4 {
            return None;
        }
        let score = |name: &String| {
            if *name == query {
                1.0
            } else {
                strsim::normalized_levenshtein(name, &query)
            }
        };
        let all = self.list.iter().filter_map(|(id, names)| {
            let best = names.iter().map(score).max_by(f64::total_cmp)?;
            (best >= MIN_SCORE).then_some((best, &**id))
        });
        all.max_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// The items from left to right. A long name goes on in a second line.
    pub fn find(&self, lines: &[Line]) -> Vec<Card> {
        let texts: Vec<Text> = lines.iter().flat_map(|line| split(line)).collect();
        let mut found: Vec<(f64, Card)> = Vec::new();
        for upper in &texts {
            let below = |lower: &&Text| {
                lower.top > upper.top && (lower.middle - upper.middle).abs() < SAME_CARD
            };
            let both = texts.iter().filter(below);
            let both = both.map(|lower| format!("{} {}", upper.text, lower.text));
            for text in std::iter::once(upper.text.clone()).chain(both) {
                if let Some((score, id)) = self.closest(&text) {
                    let (id, middle) = (id.to_owned(), upper.middle);
                    found.push((score, Card { id, middle }));
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut cards: Vec<Card> = Vec::new();
        for (_, card) in found {
            let near = |other: &Card| (other.middle - card.middle).abs() < SAME_CARD;
            if !cards.iter().any(near) {
                cards.push(card);
            }
        }
        cards.sort_by(|a, b| a.middle.total_cmp(&b.middle));
        cards
    }
}

/// Words that belong together.
struct Text {
    text: String,
    middle: f32,
    top: f32,
}

/// The texts of the single cards in one line of all of them.
fn split(line: &[Word]) -> Vec<Text> {
    let near = |a: &Word, b: &Word| b.left - right(a) < BETWEEN;
    let parts = line.chunk_by(near).filter_map(|words| {
        let (first, last) = (words.first()?, words.last()?);
        let text: Vec<&str> = words.iter().map(|word| &*word.text).collect();
        Some(Text {
            text: text.join(" "),
            middle: (first.left + right(last)) / 2.0,
            top: first.top,
        })
    });
    parts.collect()
}

fn right(word: &Word) -> f32 {
    2.0 * word.middle - word.left
}

/// The place of the best choice, if one is clearly ahead.
pub fn best(choices: &[Choice]) -> Option<usize> {
    let mut order: Vec<usize> = (0..choices.len()).collect();
    order.sort_by(|a, b| choices[*b].worth.total_cmp(&choices[*a].worth));
    match order[..] {
        [first, second, ..] if choices[first].worth - choices[second].worth >= LEAD => Some(first),
        _ => None,
    }
}

impl Facts<'_> {
    /// What each item on offer is good for. Without `advice` only what the
    /// lists say, no matter how the match goes.
    pub fn choices_of(&self, comp: Option<&Comp>, cards: &[Card], advice: bool) -> Vec<Choice> {
        let one = |card: &Card| {
            if self.names.kind(&card.id) == Some(Kind::Component) {
                return self.component(comp, &card.id, advice);
            }
            self.finished(comp, &card.id, advice)
        };
        cards.iter().map(one).collect()
    }

    /// An item that is ready to wear: how good it is in general, and for whom.
    fn finished(&self, comp: Option<&Comp>, id: &str, advice: bool) -> Choice {
        let tier = self.guide.item_tier(id).map(str::to_owned);
        let general = match tier.as_deref() {
            Some("S") => 2.0,
            Some("A") => 1.5,
            Some("B") => 1.0,
            Some("C" | "D") => 0.5,
            _ => 0.8,
        };
        // Three items are enough, and hardly any is worth wearing twice.
        let wears = |champion: usize| {
            let plain = self.names.plain(id);
            let same = |unit: &&Unit| self.names.by_id(&unit.id) == Some(champion);
            let mut worn = self.here().filter(same).flat_map(|unit| &unit.items);
            worn.any(|item| self.names.plain(item) == plain)
        };
        let has_room =
            |champion: &usize| !advice || (self.can_take(comp, *champion, id) && !wears(*champion));
        let planned = comp.and_then(|comp| self.use_of(comp, id));
        let planned = planned.filter(|one| one.champion.is_none_or(|at| has_room(&at)));
        let mut champions: Vec<usize> = planned.iter().filter_map(|one| one.champion).collect();
        // Then everybody else whose lists have it.
        let board = comp.into_iter().flat_map(|comp| &comp.board);
        let board = board.map(|spot| spot.champion);
        let own = self.here().filter(|_| advice);
        let own = own.filter_map(|unit| self.names.by_id(&unit.id));
        for at in board.chain(own) {
            if self.suits(at, id) && has_room(&at) && !champions.contains(&at) {
                champions.push(at);
            }
        }
        champions.truncate(SHOWN);
        let mut worth = general;
        worth += match &planned {
            Some(one) if one.cause != Cause::Full => one.worth,
            _ if !champions.is_empty() => 0.6,
            _ => 0.0,
        };
        // The second one that does the same to the enemy adds nothing.
        let does = self.names.effect(id).filter(|_| advice);
        if let Some(does) = does {
            let against = self.against(comp);
            let mut same = against.iter().filter(|(effect, _)| *effect == does);
            if same.any(|(_, from)| matches!(from, Source::Item(_) | Source::Champion(_))) {
                worth -= 1.0;
            }
        }
        Choice {
            tier,
            champions,
            makes: None,
            worth,
        }
    }

    /// A component: what it finishes right now, or else how many of the items
    /// to come need it.
    fn component(&self, comp: Option<&Comp>, id: &str, advice: bool) -> Choice {
        if !advice {
            return Choice::default();
        }
        let (now, all) = self.uses_of_part(comp, id);
        let mut choice = Choice {
            worth: 0.2 * all.len().min(4) as f32,
            champions: all.iter().map(|(champion, _)| *champion).take(1).collect(),
            ..Choice::default()
        };
        if let Some((place, champion, item)) = now {
            choice.worth += 2.0 - 0.2 * place.min(5) as f32;
            choice.champions = vec![champion];
            choice.makes = Some(item);
        } else if let Some(first) = all.iter().map(|(_, place)| *place).min() {
            choice.worth += 0.1 / (1 + first) as f32;
        }
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{coach::testing::Game, guide::Guide};

    fn word(text: &str, left: f32, width: f32) -> Word {
        Word {
            text: text.into(),
            left,
            middle: left + width / 2.0,
            top: 0.2,
            bottom: 0.4,
        }
    }

    /// The same, one line lower.
    fn below(text: &str, left: f32, width: f32) -> Word {
        Word {
            top: 0.6,
            bottom: 0.8,
            ..word(text, left, width)
        }
    }

    fn cards(ids: &[&str]) -> Vec<Card> {
        let cards = ids.iter().map(|id| Card {
            id: (*id).into(),
            middle: 0.5,
        });
        cards.collect()
    }

    /// From a recorded match: four artifacts, and in Polish a long name that
    /// goes on below.
    #[test]
    fn names_are_sorted_into_cards() {
        let anvils = Anvils::embedded(&Names::embedded());
        let line = vec![
            word("Eternal", 0.156, 0.036),
            word("Pact", 0.196, 0.025),
            word("Mittens", 0.372, 0.042),
            word("Gold", 0.555, 0.023),
            word("Collector", 0.582, 0.052),
            word("Silvermere", 0.753, 0.057),
            word("Dawn", 0.814, 0.027),
        ];
        let found = anvils.find(&[line]);
        let ids: Vec<&str> = found.iter().map(|card| &*card.id).collect();
        assert_eq!(
            ids,
            [
                "DA_Artifact_EternalPact",
                "DA_Artifact_Mittens",
                "DA_Artifact_GoldCollector",
                "DA_Artifact_SilvermereDawn"
            ]
        );
        assert!((found[0].middle - 0.1885).abs() < 0.001);
        let first = vec![
            word("Absurdalnie", 0.150, 0.06),
            word("Wielka", 0.214, 0.03),
            word("Łza", 0.36, 0.02),
            word("Bogini", 0.385, 0.03),
        ];
        let second = vec![below("Różdżka", 0.175, 0.045)];
        let found = anvils.find(&[first, second]);
        let ids: Vec<&str> = found.iter().map(|card| &*card.id).collect();
        assert_eq!(
            ids,
            [
                "DA_Component_NeedlesslyLargeRod",
                "DA_Component_TearOfTheGoddess"
            ]
        );
        // Champions and their traits are nothing to wear.
        let shop = vec![word("Taric", 0.1, 0.04), word("Renekton", 0.4, 0.06)];
        assert!(anvils.find(&[shop]).is_empty());
    }

    #[test]
    fn the_component_that_finishes_an_item_is_best() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let spot = comp.board.iter().find(|spot| spot.champion == carry);
        let recipes = &game.names.recipes;
        let items = spot.unwrap().items.iter();
        let mut recipes = items.filter_map(|id| Some((id.clone(), recipes.get(id)?.clone())));
        let (item, [first, second]) = recipes.next().unwrap();
        let other = [
            "DA_Component_NegatronCloak",
            "DA_Component_GiantsBelt",
            "DA_Component_ChainVest",
        ];
        let other = other.into_iter().find(|id| *id != first && *id != second);
        let offer = cards(&[other.unwrap(), &second]);
        game.hold(&[&first]);
        let found = game.facts().choices_of(Some(&comp), &offer, true);
        assert_eq!(best(&found), Some(1), "{found:?}");
        assert_eq!(found[1].makes.as_deref(), Some(&*item));
        assert_eq!(found[1].champions, [carry]);
        // Without advice nothing is said about the match.
        let quiet = game.facts().choices_of(Some(&comp), &offer, false);
        assert!(quiet.iter().all(|one| *one == Choice::default()));
        assert_eq!(best(&quiet), None);
    }

    #[test]
    fn a_good_item_needs_somebody_to_wear_it() {
        let mut game = Game::new();
        let comp = game.comp("reroll2");
        let carry = comp.carry.unwrap();
        let spot = comp.board.iter().find(|spot| spot.champion == carry);
        let kit = spot.unwrap().items.clone();
        let names = &game.names;
        let nobody = names.wearable().find(|id| {
            let fits = comp.board.iter().any(|spot| {
                names.champions[spot.champion].good.contains(id) || spot.items.contains(id)
            });
            names.kind(id) == Some(Kind::Finished) && !fits
        });
        let nobody = nobody.unwrap().clone();
        let tiers = [
            (kit[0].clone(), "A".to_owned()),
            (nobody.clone(), "S".into()),
        ];
        let mut guide = Guide::embedded(names);
        guide.set_item_tiers(tiers.into());
        game.guide = guide;
        let offer = cards(&[&nobody, &kit[0]]);
        let found = game.facts().choices_of(Some(&comp), &offer, true);
        assert_eq!(found[0].tier.as_deref(), Some("S"));
        assert!(found[0].champions.is_empty(), "{found:?}");
        assert_eq!(found[1].champions.first(), Some(&carry));
        assert_eq!(best(&found), Some(1), "{found:?}");
        // Once the carry is full, the item is for others.
        let full = [
            "DA_Artifact_Mittens",
            "DA_Artifact_Fishbones",
            "DA_Artifact_LichBane",
        ];
        game.field(carry, 2, &full);
        let found = game.facts().choices_of(Some(&comp), &offer, true);
        assert!(!found[1].champions.contains(&carry), "{found:?}");
    }
}
