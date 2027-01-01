//! What to do now. Every step knows how urgent it is, so the player can take
//! them from the top, and the narrow views show the first ones only.

use super::{Pages, chance_color, gold, number, percent, star_warning, stars};
use crate::{
    advice::Why,
    board::Swap,
    client::Phase,
    coach::{Aim, Money},
    items::{Cause, Use},
    lang::{fill, tr},
    live::Engine,
    paint::Font,
    screen::Round,
    ui::{
        Action, BLUE, GREEN, Lead, PURPLE, Part, Pill, Row, SECOND, Scene, Screen, Span, Trail,
        WHITE, YELLOW, sign,
    },
};

/// Cards of the shop to buy. The shop itself is marked as well.
const BUYS: usize = 3;
/// Steps in the compact view.
const FEW: usize = 3;
/// Pictures behind the first step in the bar.
const NEXT: usize = 2;
/// Comps that fit, in the compact view.
const FITS: usize = 2;
/// Every stage but the first has its carousel in this round.
const CAROUSEL: u8 = 4;
/// Faces of those to roll for at the end of a line.
const FACES: usize = 2;
/// How clear somebody is who leaves the board.
const LEAVES: f32 = 0.45;

/// Until when a step has to be done, the shortest time first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    /// The game waits for an answer.
    Answer,
    /// Gone with the next cards in the shop.
    Shop,
    /// Makes the board stronger and costs nothing.
    Board,
    Items,
    Gold,
    /// Good to know. There is nothing to do yet.
    Later,
}

impl Urgency {
    /// Nobody moves on the board during a fight, so that waits for its end.
    fn place(self, is_fight: bool) -> u8 {
        match self {
            Self::Board if is_fight => Self::Gold as u8 * 2 + 1,
            _ => self as u8 * 2,
        }
    }
}

/// Something to do.
pub struct Step {
    pub urgency: Urgency,
    /// With everything there is to say about it.
    pub rows: Vec<Row>,
    /// The same in one line.
    pub short: Row,
}

impl Step {
    fn new(urgency: Urgency, row: Row, short: Row) -> Self {
        Self {
            urgency,
            rows: vec![row],
            short,
        }
    }

    /// One whose first line says enough.
    fn plain(urgency: Urgency, row: Row) -> Self {
        let short = row.clone().brief();
        Self::new(urgency, row, short)
    }
}

/// The most urgent step first. Those that are equally urgent keep their order.
pub fn sort(steps: &mut [Step], is_fight: bool) {
    steps.sort_by_key(|step| step.urgency.place(is_fight));
}

/// The first line of every step, for tests.
pub fn titles(engine: &Engine) -> Vec<String> {
    let pages = Pages {
        engine,
        screen: Screen::Main,
        tab: None,
        sheet: 0,
        has_key: true,
        is_seen: false,
        knob: &|_, _| 0.0,
    };
    let steps = pages.steps().into_iter();
    steps.map(|step| step.short.title().to_owned()).collect()
}

impl Pages<'_> {
    pub(super) fn is_fight(&self) -> bool {
        self.engine.live.phase == Some(Phase::Combat)
    }

    /// A portrait for the end of a row.
    fn face(&self, at: usize, alpha: f32) -> Trail {
        let champion = &self.engine.names.champions[at];
        Trail::Champion(champion.id.clone(), champion.cost, alpha)
    }

    /// Everything to do, the most urgent first.
    pub(super) fn steps(&self) -> Vec<Step> {
        let (engine, view) = (self.engine, &self.engine.view);
        if !engine.settings.advice {
            return Vec::new();
        }
        let mut steps = Vec::new();
        steps.extend(self.answer());
        if let Some((name, reward)) = &view.hand {
            let row = Row::new(tr("Keep this shop until combat"))
                .sub(fill(
                    "{name}. Likely reward: {reward}",
                    &[("name", &name), ("reward", &reward)],
                ))
                .lead(Lead::Sign(sign::STAR, PURPLE));
            steps.push(Step::plain(Urgency::Shop, row));
        }
        steps.extend(self.purchases());
        steps.extend(view.swaps.iter().map(|one| self.fielding(one)));
        if let Some((level, price)) = view.level {
            let missing = price.saturating_sub(engine.live.gold.unwrap_or(price));
            let (urgency, color, sub) = if missing > 0 {
                let sub = fill("{missing} gold missing", &[("missing", &missing)]);
                (Urgency::Later, SECOND, sub)
            } else {
                (Urgency::Gold, WHITE, tr("As planned").into())
            };
            let row = Row::new(fill("Go to level {level}", &[("level", &level)]))
                .sub(sub)
                .lead(Lead::Sign(sign::LEVEL, BLUE))
                .trail(Trail::Value(gold(price), color));
            steps.push(Step::plain(urgency, row));
        }
        match &view.money {
            // New cards would take the hand away.
            Some(Money::Roll { .. }) if view.hand.is_some() => {}
            Some(money) => steps.extend(self.spending(money)),
            None => {}
        }
        let chase = self.chase().into_iter();
        steps.extend(chase.map(|row| Step::plain(Urgency::Later, row)));
        for one in &view.items.builds {
            let row = self.to_build(one);
            let short = Row::new(row.title())
                .lead(Lead::Item(one.item.clone()))
                .trail(self.face(one.champion, 1.0));
            steps.push(Step::new(Urgency::Items, row, short));
        }
        steps.extend(view.items.gives.iter().filter_map(|one| self.giving(one)));
        if let Some(one) = &view.misplaced {
            // Without a remover there is nothing to do about it.
            let urgency = if one.remover.is_some() {
                Urgency::Items
            } else {
                Urgency::Later
            };
            steps.push(Step::plain(urgency, self.to_move(one)));
        }
        let rows = [self.to_free(), self.to_keep()].into_iter().flatten();
        steps.extend(rows.map(|row| Step::plain(Urgency::Later, row)));
        steps.extend(self.parts());
        sort(&mut steps, self.is_fight());
        steps
    }

    /// The best of what the game lets the player choose from.
    fn answer(&self) -> Option<Step> {
        let (engine, view) = (self.engine, &self.engine.view);
        let take = |name: &str| fill("Take {name}", &[("name", &name)]);
        if let Some(cards) = &engine.live.offer {
            let card = cards.get(view.best?).copied().flatten()?;
            let row = Row::new(take(engine.augments.name(card)))
                .sub(tr("The best of these"))
                .lead(Lead::Sign(sign::STAR, PURPLE));
            return Some(Step::plain(Urgency::Answer, row));
        }
        let (cards, best) = (engine.live.anvil.as_ref()?, view.best_item?);
        let id = &cards.get(best)?.id;
        let who = view.choices.get(best)?.champions.first();
        let title = if self.needs_name(id) {
            take(&engine.names.item(id))
        } else {
            tr("Take this item").to_owned()
        };
        let row = Row::new(title).lead(Lead::Item(id.clone()));
        let short = match who {
            Some(at) => row.clone().trail(self.face(*at, 1.0)),
            None => row.clone(),
        };
        let sub = who.map_or_else(|| tr("The best of these").into(), |at| self.whom(*at, None));
        Some(Step::new(Urgency::Answer, row.sub(sub), short))
    }

    /// Cards of the shop. One that goes straight to the board is a step of its
    /// own.
    fn purchases(&self) -> Vec<Step> {
        let (engine, view) = (self.engine, &self.engine.view);
        let fights = |champion: usize| {
            let mut bought = view.swaps.iter().filter(|swap| swap.price.is_some());
            bought.any(|swap| swap.new == champion)
        };
        let buys = view.buy.iter().filter(|buy| buy.affordable);
        let buys = buys.filter(|buy| !fights(buy.champion)).take(BUYS);
        let steps = buys.map(|buy| {
            let price = gold(engine.names.champions[buy.champion].cost);
            let reason = match buy.why {
                Why::Copy => tr("another copy").into(),
                why => engine.reason(why),
            };
            let name = self.name(buy.champion);
            let row = |title: &str| {
                Row::new(title)
                    .lead(self.champion(buy.champion))
                    .trail(Trail::Value(price.clone(), WHITE))
            };
            let long = row(name).sub(format!("{} \u{b7} {reason}", tr("Buy")));
            Step::new(Urgency::Shop, long, row(&format!("{} {name}", tr("Buy"))))
        });
        steps.collect()
    }

    /// Somebody who should fight, from the bench or from the shop.
    fn fielding(&self, one: &Swap) -> Step {
        let row = self.swap(one);
        let mut short = Row::new(row.title()).lead(self.champion(one.new));
        if let Some(out) = one.out {
            short = short.trail(self.face(out, LEAVES));
        }
        let urgency = match one.price {
            Some(price) => {
                short = short.trail(Trail::Value(gold(price), WHITE));
                Urgency::Shop
            }
            None => Urgency::Board,
        };
        Step::new(urgency, row, short)
    }

    /// What the gold is for.
    fn spending(&self, money: &Money) -> Vec<Step> {
        let Money::Roll {
            aims, rolls, level, ..
        } = money
        else {
            let urgency = match money {
                Money::Push { spend: 1.., .. } => Urgency::Gold,
                _ => Urgency::Later,
            };
            let row = self.saving(money).into_iter();
            return row.map(|row| Step::plain(urgency, row)).collect();
        };
        let mut steps = Vec::new();
        if let Some((price, chance)) = level {
            let row = Row::new(tr("Level up first, then roll"))
                .sub(fill(
                    "The chance grows to {chance}",
                    &[("chance", &percent(*chance))],
                ))
                .lead(Lead::Sign(sign::LEVEL, BLUE))
                .trail(Trail::Value(gold(price), WHITE));
            steps.push(Step::plain(Urgency::Gold, row));
        }
        let mut short = Row::new(fill("Roll: {count}x", &[("count", rolls)]))
            .lead(Lead::Sign(sign::ROLL, GREEN));
        for aim in aims.iter().take(FACES) {
            short = short.trail(self.face(aim.champion, 1.0));
        }
        steps.push(Step {
            urgency: Urgency::Gold,
            rows: self.rolling(money),
            short,
        });
        steps
    }

    /// Something finished that waits on the bench.
    fn giving(&self, one: &Use) -> Option<Step> {
        let row = self.to_give(one)?;
        let waits = matches!(
            one.cause,
            Cause::Last(_) | Cause::Full | Cause::Opens { now: false, .. }
        );
        let urgency = if waits {
            Urgency::Later
        } else {
            Urgency::Items
        };
        let short = Row::new(row.title())
            .lead(Lead::Item(one.item.clone()))
            .trail(self.face(one.champion?, 1.0));
        Some(Step::new(urgency, row, short))
    }

    /// Components to look for. They matter most around a carousel.
    fn parts(&self) -> Option<Step> {
        let (live, items) = (&self.engine.live, &self.engine.view.items);
        let next = &items.next;
        if next.is_empty() {
            return None;
        }
        let round = live.round.filter(|_| self.engine.has_rivals());
        let (urgency, title) = match round {
            Some(round) if is_carousel(round) => (Urgency::Answer, tr("From the carousel")),
            Some(round) if is_carousel(after(round)) && self.is_fight() => {
                (Urgency::Shop, tr("From the next carousel"))
            }
            _ => (Urgency::Later, tr("Components to look for")),
        };
        let mut who: Vec<&str> = items.next_for.iter().map(|at| self.name(*at)).collect();
        who.dedup();
        let row = Row::new(title)
            .sub(fill("For {who}", &[("who", &who.join(", "))]))
            .trail(Trail::Items(next.clone()));
        Some(Step::plain(urgency, row))
    }

    /// Every step with its reason.
    pub(super) fn now(&self, body: &mut Part) {
        let steps = self.steps();
        let mut rows: Vec<Row> = Vec::new();
        for step in steps {
            let stands_out = rows.is_empty() && step.urgency < Urgency::Later;
            let mut own = step.rows.into_iter();
            let head = own.next();
            rows.extend(head.map(|row| if stands_out { row.first() } else { row }));
            rows.extend(own);
        }
        if rows.is_empty() {
            rows.push(Row::new(tr("Nothing urgent")).color(SECOND));
        }
        body.heading(if self.is_fight() {
            tr("For the next round")
        } else {
            tr("Now")
        });
        body.card(&rows);
    }

    /// The compact view: the first steps, one warning and the plan.
    pub(super) fn compact(&self, head: &mut Part, body: &mut Part) {
        let (engine, live) = (self.engine, &self.engine.live);
        (head.span, body.span) = (Span::Slim, Span::Slim);
        let round = number(live.round).unwrap_or_else(|| tr("Match").into());
        let mut words = vec![(round, Font::Title, WHITE)];
        words.extend(
            live.gold
                .map(|gold| (gold.to_string(), Font::Title, YELLOW)),
        );
        if let Some((mean, ..)) = engine.view.chance {
            words.push((format!("{mean}%"), Font::Strong, chance_color(mean)));
        }
        words.extend(live.level.map(|level| {
            let level = fill("Lvl {level}", &[("level", &level)]);
            (level, Font::Body, SECOND)
        }));
        head.slim_head(
            &words,
            &[
                (sign::UP, Action::Fold),
                (sign::GEAR, Action::Open(Screen::Settings)),
                (sign::BOOK, Action::Open(Screen::Sheets)),
            ],
        );
        if live.augments.is_empty() {
            self.taken(body);
        }
        if engine.settings.advice {
            let steps = self.steps().into_iter().take(FEW).enumerate();
            let mut rows: Vec<Row> = steps
                .map(|(at, step)| match (at, step.urgency) {
                    (_, Urgency::Later) => step.short.color(SECOND),
                    (0, _) => step.short.first(),
                    _ => step.short,
                })
                .collect();
            if rows.is_empty() {
                rows.push(Row::new(tr("Nothing urgent")).color(SECOND));
            }
            body.card(&rows);
        }
        if let Some(threat) = engine.view.threats.first() {
            let (text, color) = star_warning(threat);
            let title = format!("{} {}", self.name(threat.champion), stars(3));
            body.card(&[Row::new(title)
                .color(color)
                .lead(self.champion(threat.champion))
                .trail(Trail::Text(text))]);
        }
        let mut card = body.open_card();
        body.row(&mut card, &self.chosen().brief());
        if let Some(comp) = engine.comp() {
            let board = comp.board.iter().map(|spot| spot.champion);
            body.strip(&self.faces(board.collect()));
        } else {
            for fit in engine.view.fits.iter().take(FITS) {
                let comp = &engine.guide.comps[fit.comp];
                body.row(&mut card, &self.comp_row(fit.comp, comp).brief());
            }
        }
        body.close_card(card);
    }

    /// The bar: the most important numbers and the next step.
    pub(super) fn pill(&self) -> Scene {
        let (engine, live) = (self.engine, &self.engine.live);
        let mut pill = Pill::default();
        if !live.playing {
            pill.app();
            let text = if live.open {
                tr("No match")
            } else {
                tr("Waiting for TFT")
            };
            pill.text(text, Font::Strong, WHITE);
            return pill.finish();
        }
        let round = number(live.round).unwrap_or_else(|| tr("Match").into());
        pill.text(&round, Font::Title, WHITE);
        if let Some(gold) = live.gold {
            pill.text(&gold.to_string(), Font::Title, YELLOW);
        }
        if let Some((mean, ..)) = engine.view.chance {
            pill.text(&format!("{mean}%"), Font::Strong, chance_color(mean));
        }
        // A bar that only says what can wait would be in the way.
        let mut steps = self.steps().into_iter();
        let first = steps.next();
        if let Some(step) = first.filter(|step| step.urgency < Urgency::Later) {
            pill.lead(step.short.picture());
            // Without the name of the item there is room to say who gets it.
            let who = step.short.item_for();
            let who = who.filter(|(item, _)| !self.needs_name(item));
            let who = who.and_then(|(_, id)| engine.names.by_id(id));
            let title = step.short.title();
            match who {
                Some(at) => pill.title(&format!("{title} \u{b7} {}", self.name(at))),
                None => pill.title(title),
            }
            let next = steps.filter(|step| step.urgency < Urgency::Later);
            for step in next.take(NEXT) {
                pill.lead(step.short.picture());
            }
        }
        pill.finish()
    }

    /// The rolls with everybody that they are for.
    fn rolling(&self, money: &Money) -> Vec<Row> {
        let Money::Roll {
            aims,
            any,
            rolls,
            spend,
            keep,
            free,
            ..
        } = money
        else {
            return Vec::new();
        };
        let mut sub = Vec::new();
        if aims.len() > 1 {
            let any = percent(*any);
            sub.push(fill("{chance} to find one of them", &[("chance", &any)]));
        }
        if *free > 0 {
            sub.push(fill("free rolls: {free}", &[("free", free)]));
        }
        if *keep > 0 {
            sub.push(fill("keep {keep} gold", &[("keep", keep)]));
        }
        let head = Row::new(fill("Roll: {count}x", &[("count", rolls)]))
            .sub(super::first_up(&sub.join(", ")))
            .lead(Lead::Sign(sign::ROLL, GREEN));
        let head = if *spend > 0 {
            head.trail(Trail::Value(gold(spend), WHITE))
        } else {
            head
        };
        let aims = aims.iter().map(|aim: &Aim| self.aim(aim));
        [head].into_iter().chain(aims).collect()
    }

    /// An emblem that makes somebody needless. It has been done once somebody
    /// better is there instead.
    fn to_free(&self) -> Option<Row> {
        let engine = self.engine;
        let one = engine.view.spare.as_ref().filter(|one| {
            engine.has(one.champion) || !one.instead.iter().any(|at| engine.has(*at))
        })?;
        let emblem = engine.names.item(&one.emblem);
        let given = engine.names.trait_of(&one.emblem).unwrap_or_default();
        let who: Vec<&str> = one.instead.iter().map(|at| self.name(*at)).collect();
        let sub = fill(
            "{name} is not needed for {trait} any more. Better: {who}",
            &[
                ("name", &self.name(one.champion)),
                ("trait", &engine.names.trait_name(given)),
                ("who", &who.join(", ")),
            ],
        );
        let row = Row::new(fill("{item} frees a place", &[("item", &emblem)]))
            .sub(sub)
            .lead(Lead::Item(one.emblem.clone()));
        Some(row)
    }

    /// A component that should stay, while the rest changes every round.
    fn to_keep(&self) -> Option<Row> {
        let (part, champion) = self.engine.view.keep.as_ref()?;
        let rest = tr("What stays on the bench changes every round.");
        let sub = match champion {
            Some(at) => {
                let on = fill("Put it on {name}.", &[("name", &self.name(*at))]);
                format!("{on} {rest}")
            }
            None => rest.to_owned(),
        };
        let title = if self.needs_name(part) {
            let name = self.engine.names.item(part);
            fill("Hold on to {item}", &[("item", &name)])
        } else {
            tr("Hold on to this component").to_owned()
        };
        let row = Row::new(title).sub(sub).lead(Lead::Item(part.clone()));
        Some(row)
    }
}

fn is_carousel(round: Round) -> bool {
    round.stage > 1 && round.round == CAROUSEL
}

fn after(round: Round) -> Round {
    Round {
        round: round.round + 1,
        ..round
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(all: &[Urgency], is_fight: bool) -> Vec<Urgency> {
        let steps = all.iter();
        let steps = steps.map(|urgency| Step::plain(*urgency, Row::new("")));
        let mut steps: Vec<Step> = steps.collect();
        sort(&mut steps, is_fight);
        steps.iter().map(|step| step.urgency).collect()
    }

    #[test]
    fn what_cannot_wait_comes_first() {
        use Urgency::{Answer, Board, Gold, Items, Later, Shop};
        let all = [Later, Gold, Items, Board, Shop, Answer];
        assert_eq!(
            order(&all, false),
            [Answer, Shop, Board, Items, Gold, Later]
        );
        // The board rests during a fight, while the shop is open.
        assert_eq!(order(&all, true), [Answer, Shop, Items, Gold, Board, Later]);
    }

    #[test]
    fn the_same_urgency_keeps_its_order() {
        let steps = ["level", "roll", "buy"].map(|title| {
            let urgency = if title == "buy" {
                Urgency::Shop
            } else {
                Urgency::Gold
            };
            Step::plain(urgency, Row::new(title))
        });
        let mut steps = Vec::from(steps);
        sort(&mut steps, false);
        let titles: Vec<&str> = steps.iter().map(|step| step.short.title()).collect();
        assert_eq!(titles, ["buy", "level", "roll"]);
    }

    #[test]
    fn carousels_come_once_in_a_stage() {
        let round = |stage, round| Round { stage, round };
        assert!(is_carousel(round(2, 4)) && is_carousel(after(round(3, 3))));
        assert!(!is_carousel(round(1, 4)) && !is_carousel(round(2, 5)));
    }
}
