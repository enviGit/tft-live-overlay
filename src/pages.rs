//! What the screens of the panel show.

use crate::{
    advice::{LATE, Why},
    coach::{self, Money, Reason},
    encounters::Favour,
    guide::{ACADEMY, Comp, Kit, OWN},
    items::{self, Build, Cause, Pick, Source, Use},
    lang::{LANGUAGES, fill, place, tr},
    live::{Engine, mode, phase_name},
    names::{Effect, Kind},
    paint::{Align, Font},
    screen::Round,
    settings::Switch,
    ui::{
        Action, BLUE, Face, GREEN, GREY, Lead, Number, ORANGE, PURPLE, Part, Pill, RED, Row,
        SECOND, Scene, Screen, THIRD, Tab, Trail, WHITE, WIDTH, YELLOW, chance_color, sign,
    },
    update::{self, Update},
};

/// The shop itself is marked as well, so a few rows are enough.
const BUYS: usize = 3;
/// Champions of the late game on the first page. The guide has all of them.
const LATE_ROWS: usize = 4;
/// Reasons under a comp that fits.
const REASONS: usize = 2;
/// Until then the encounter is news.
const NEWS: Round = Round { stage: 2, round: 1 };

pub struct Pages<'a> {
    pub engine: &'a Engine,
    pub screen: Screen,
    /// None picks the most useful one.
    pub tab: Option<Tab>,
    /// Another program may already use the key that hides everything.
    pub has_key: bool,
    pub is_seen: bool,
    /// Where the knob of a switch is, from 0 to 1.
    pub knob: &'a dyn Fn(Switch, bool) -> f32,
}

fn number(value: Option<impl ToString>) -> Option<String> {
    value.map(|value| value.to_string())
}

fn stars(count: u8) -> String {
    "\u{2605}".repeat(count.into())
}

fn gold(amount: impl std::fmt::Display) -> String {
    fill("{amount} gold", &[("amount", &amount)])
}

fn have_of(fit: &coach::Fit) -> String {
    let (have, of) = (fit.have, fit.of);
    fill("You have {have} of {of}", &[("have", &have), ("of", &of)])
}

fn first_up(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn tempo(comp: &Comp) -> &'static str {
    match comp.tempo.as_deref() {
        Some("reroll1") => tr("Reroll of 1-costs"),
        Some("reroll2") => tr("Reroll of 2-costs"),
        Some("reroll3") => tr("Reroll of 3-costs"),
        Some("fast") => tr("Fast level 8"),
        _ => tr("Flexible"),
    }
}

/// Somebody has the effect already, so a second item with it would be wasted.
fn is_done(effect: Effect) -> &'static str {
    match effect {
        Effect::Wound => tr("healing is cut already"),
        Effect::Sunder => tr("armor is cut already"),
        Effect::Shred => tr("magic resist is cut already"),
    }
}

fn effect_name(effect: Effect) -> &'static str {
    match effect {
        Effect::Wound => tr("Less healing"),
        Effect::Sunder => tr("Less armor"),
        Effect::Shred => tr("Less magic resist"),
    }
}

/// Why a comp goes well with an encounter.
fn favour(favour: Favour) -> &'static str {
    match favour {
        Favour::GoldAugments => tr("likes gold augments"),
        Favour::PrismaticAugments => tr("likes prismatic augments"),
        Favour::Reroll(_) => tr("helps this reroll"),
        Favour::Levels => tr("helps to level fast"),
        Favour::Emblems => tr("has use for emblems"),
        Favour::Items => tr("has use for many items"),
    }
}

impl Pages<'_> {
    pub fn build(&self) -> Scene {
        if self.screen == Screen::Main && self.engine.is_small() {
            return self.pill();
        }
        let mut scene = Scene {
            width: WIDTH,
            ..Scene::default()
        };
        let (head, body) = (&mut scene.head, &mut scene.body);
        match self.screen {
            Screen::Main => self.main(head, body),
            Screen::Settings => self.settings(head, body),
            Screen::Comps => self.comps(head, body),
            Screen::Guide => self.guide(head, body),
            Screen::Unlocks => self.unlocks(head, body),
            Screen::Sheets => self.sheets(head, body),
            Screen::Sheet(at) => self.sheet(at, head, body),
            Screen::History => self.history(head, body),
            Screen::Languages => self.languages(head, body),
            Screen::Encounters => self.encounters(head, body),
        }
        body.height += 2.0;
        scene
    }

    fn champion(&self, at: usize) -> Lead {
        let champion = &self.engine.names.champions[at];
        Lead::Champion {
            id: champion.id.clone(),
            cost: champion.cost,
        }
    }

    fn name(&self, at: usize) -> &str {
        &self.engine.names.champions[at].name
    }

    /// With the traits when two champions share a name, as Akali does.
    fn full_name(&self, at: usize) -> String {
        let names = &self.engine.names;
        let one = &names.champions[at];
        if names
            .champions
            .iter()
            .filter(|c| c.name == one.name)
            .count()
            < 2
        {
            return one.name.clone();
        }
        let traits = one.traits.iter().map(|id| names.trait_name(id));
        let traits: Vec<&str> = traits.collect();
        format!("{} ({})", one.name, traits.join(", "))
    }

    fn pill(&self) -> Scene {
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
        if let Some(level) = live.level {
            pill.text(
                &fill("Lvl {level}", &[("level", &level)]),
                Font::Body,
                SECOND,
            );
        }
        for buy in engine.view.buy.iter().filter(|buy| buy.affordable).take(3) {
            let champion = &engine.names.champions[buy.champion];
            pill.champion(&champion.id, champion.cost);
        }
        if let Some((mean, ..)) = engine.view.chance {
            pill.text(&format!("{mean}%"), Font::Strong, chance_color(mean));
        }
        pill.finish()
    }

    // ------------------------------------------------------------- the match

    fn main(&self, head: &mut Part, body: &mut Part) {
        let (engine, live) = (self.engine, &self.engine.live);
        if live.playing {
            let round = number(live.round).unwrap_or_else(|| tr("Match").into());
            let mode = live.queue.map(mode);
            let phase = live.phase.map(|phase| phase_name(phase).to_owned());
            let sub: Vec<String> = mode.into_iter().chain(phase).collect();
            let sub = sub.join(" \u{b7} ");
            let buttons = [
                (sign::CLOSE, Action::Quit),
                (sign::GEAR, Action::Open(Screen::Settings)),
                (sign::UP, Action::Fold),
            ];
            head.title(false, &round, &sub, &buttons);
            self.numbers(body);
            self.news(body);
            if engine.settings.advice {
                self.now(body);
            }
            self.plan(body);
            if live.level.is_some_and(|level| level >= LATE) {
                let mut rows = self.late();
                rows.truncate(LATE_ROWS);
                if !rows.is_empty() {
                    body.heading(tr("Late game"));
                    body.card(&rows);
                }
            }
            self.locked(body);
            self.chance(body);
        } else {
            let sub = if live.open {
                tr("TFT is open, no match")
            } else {
                tr("Waiting for TFT")
            };
            let buttons = [
                (sign::CLOSE, Action::Quit),
                (sign::GEAR, Action::Open(Screen::Settings)),
            ];
            head.title(true, "TFT Live", sub, &buttons);
            let mut rows = vec![self.chosen()];
            if engine.comp().is_some() {
                rows.push(self.copy());
            }
            body.card(&rows);
            self.update(body);
        }
        if let Some(problem) = &engine.problem {
            body.note(&first_up(problem), ORANGE);
        }
    }

    /// The chosen comp, or where to choose one.
    fn chosen(&self) -> Row {
        let Some(comp) = self.engine.comp() else {
            return Row::new(tr("Choose a comp"))
                .color(BLUE)
                .opens(Screen::Comps);
        };
        let sub = match self.have(comp) {
            Some((have, of)) if self.engine.live.playing => fill(
                "You have {have} of {of} champions",
                &[("have", &have), ("of", &of)],
            ),
            _ => tempo(comp).into(),
        };
        let row = Row::new(&*comp.name).sub(sub).opens(Screen::Guide);
        if comp.tier.is_empty() {
            row
        } else {
            row.lead(Lead::Tier(comp.tier.clone()))
        }
    }

    /// Hands the comp over to the game's own planner.
    fn copy(&self) -> Row {
        let row = if self.engine.was_copied() {
            Row::new(tr("Copied"))
                .sub(tr("Paste it in the game's Team Planner"))
                .lead(Lead::Sign(sign::CHECK, GREEN))
        } else {
            Row::new(tr("Copy the Team Planner code"))
                .sub(tr("The game then marks these champions in the shop"))
                .lead(Lead::Sign(sign::COPY, BLUE))
        };
        row.action(Action::CopyComp).wrap()
    }

    fn have(&self, comp: &Comp) -> Option<(usize, usize)> {
        let faces = self.faces(comp);
        let have = faces.iter().filter(|face| face.held).count();
        (!faces.is_empty()).then_some((have, faces.len()))
    }

    /// The champions of a comp by their price, each of them once.
    fn faces(&self, comp: &Comp) -> Vec<Face> {
        let mut all: Vec<usize> = comp.board.iter().map(|spot| spot.champion).collect();
        let champions = &self.engine.names.champions;
        all.sort_by_key(|at| (champions[*at].cost, *at));
        all.dedup();
        all.into_iter()
            .map(|at| {
                let held = self.engine.has(at);
                Face {
                    id: champions[at].id.clone(),
                    cost: champions[at].cost,
                    held,
                    missing: !held && !self.engine.in_shop(at),
                }
            })
            .collect()
    }

    fn numbers(&self, body: &mut Part) {
        let live = &self.engine.live;
        let need = live
            .level
            .and_then(|level| self.engine.needed.get(usize::from(level).checked_sub(1)?));
        body.numbers([
            Number {
                name: tr("Gold"),
                value: number(live.gold),
                color: YELLOW,
                of: None,
            },
            Number {
                name: tr("Level"),
                value: number(live.level),
                color: WHITE,
                of: live.xp.zip(need.copied()),
            },
            Number {
                name: "HP",
                value: number(live.own.as_ref().map(|own| own.hp)),
                color: WHITE,
                of: None,
            },
        ]);
    }

    /// What is special in this match, while it is new.
    fn news(&self, body: &mut Part) {
        let live = &self.engine.live;
        let news = live.round.is_none_or(|round| round <= NEWS);
        if let Some(at) = live.encounter.filter(|_| news) {
            let one = &self.engine.encounters.list()[at];
            body.card(&[Row::new(&*one.name)
                .sub(&*one.about)
                .lead(Lead::Sign(sign::STAR, PURPLE))
                .opens(Screen::Encounters)
                .wrap()]);
        }
    }

    /// A newer version of the program.
    fn update(&self, body: &mut Part) {
        let Some(update) = &self.engine.update else {
            return;
        };
        let (title, sub) = update::words(update);
        let row = Row::new(title).sub(sub).wrap();
        body.card(&[match update {
            Update::Loading(_) => row.lead(Lead::Sign(sign::ROLL, GREY)),
            _ => row
                .lead(Lead::Sign(sign::ROLL, GREEN))
                .action(Action::Update),
        }]);
    }

    /// What to do now, the most urgent first.
    fn now(&self, body: &mut Part) {
        let (engine, view) = (self.engine, &self.engine.view);
        let mut rows = Vec::new();
        if let Some((name, reward)) = &view.hand {
            rows.push(
                Row::new(tr("Keep this shop until combat"))
                    .sub(fill(
                        "{name}. Likely reward: {reward}",
                        &[("name", &name), ("reward", &reward)],
                    ))
                    .lead(Lead::Sign(sign::STAR, PURPLE))
                    .wrap(),
            );
        }
        for buy in view.buy.iter().filter(|buy| buy.affordable).take(BUYS) {
            let cost = engine.names.champions[buy.champion].cost;
            let reason = match buy.why {
                Why::Copy => tr("another copy").into(),
                why => engine.reason(why),
            };
            rows.push(
                Row::new(self.name(buy.champion))
                    .sub(format!("{} \u{b7} {reason}", tr("Buy")))
                    .lead(self.champion(buy.champion))
                    .trail(Trail::Value(gold(cost), WHITE)),
            );
        }
        if let Some((level, price)) = view.level {
            let sub = match engine.live.gold {
                Some(have) if have < price => {
                    fill("{missing} gold missing", &[("missing", &(price - have))])
                }
                _ => tr("As planned").into(),
            };
            rows.push(
                Row::new(fill("Go to level {level}", &[("level", &level)]))
                    .sub(sub)
                    .lead(Lead::Sign(sign::LEVEL, BLUE))
                    .trail(Trail::Value(gold(price), WHITE)),
            );
        }
        match &view.money {
            // New cards would take the hand away.
            Some(Money::Roll { .. }) if view.hand.is_some() => {}
            Some(Money::Roll {
                champion,
                stars: goal,
                chance,
                need,
                then,
                spend,
                keep,
                free,
                level,
            }) => {
                if let Some((price, chance)) = level {
                    rows.push(
                        Row::new(tr("Level up first, then roll"))
                            .sub(fill(
                                "The chance grows to {chance}%",
                                &[("chance", &chance)],
                            ))
                            .lead(Lead::Sign(sign::LEVEL, BLUE))
                            .trail(Trail::Value(gold(price), WHITE)),
                    );
                }
                let mut more = String::new();
                if *free > 0 {
                    more += &fill(", free rolls: {free}", &[("free", free)]);
                }
                if *keep > 0 {
                    more += &fill(", keep {keep} gold", &[("keep", keep)]);
                }
                let values: [(&str, &dyn std::fmt::Display); 3] =
                    [("chance", chance), ("need", need), ("keep", &more)];
                let mut sub = if *need > 1 {
                    fill("{chance}% for all {need} missing copies{keep}", &values)
                } else {
                    fill("Chance about {chance}%{keep}", &values)
                };
                if let Some(id) = then {
                    let item = self.engine.names.item(id);
                    sub += "\n";
                    sub += &fill("Then use {item}", &[("item", &item)]);
                }
                let row = Row::new(format!(
                    "{}: {} {}",
                    tr("Roll"),
                    self.name(*champion),
                    stars(*goal)
                ))
                .sub(sub)
                .lead(Lead::Sign(sign::ROLL, GREEN))
                .wrap();
                rows.push(if *spend > 0 {
                    row.trail(Trail::Value(gold(spend), WHITE))
                } else {
                    row
                });
            }
            Some(Money::Save(missing)) => rows.push(
                Row::new(tr("Save gold"))
                    .sub(fill(
                        "{missing} gold to full interest",
                        &[("missing", &missing)],
                    ))
                    .lead(Lead::Sign(sign::SAVE, ORANGE)),
            ),
            None => {}
        }
        rows.extend(view.items.builds.iter().map(|one| self.to_build(one)));
        rows.extend(view.items.gives.iter().filter_map(|one| self.to_give(one)));
        if !view.items.next.is_empty() {
            rows.push(
                Row::new(tr("Components to look for")).trail(Trail::Items(view.items.next.clone())),
            );
        }
        if rows.is_empty() {
            rows.push(Row::new(tr("Nothing urgent")).color(SECOND));
        }
        body.heading(tr("Now"));
        body.card(&rows);
    }

    /// Whom something is for, and why.
    fn whom(&self, champion: usize, why: Option<String>) -> String {
        let who = self.name(champion);
        match why {
            Some(why) => format!("{who} \u{b7} {why}"),
            None => fill("For {who}", &[("who", &who)]),
        }
    }

    fn cause(&self, cause: &Cause) -> String {
        let name = |id: &str| self.engine.names.trait_name(id).to_owned();
        match cause {
            Cause::Guide => tr("from the guide").into(),
            Cause::Suits => tr("a good item here").into(),
            Cause::Room => tr("has room for items").into(),
            Cause::Step(id, step) => {
                let name = name(id);
                fill(
                    "completes {step} {name}",
                    &[("step", &step), ("name", &name)],
                )
            }
            Cause::Trait(id) => {
                let name = name(id);
                fill("one more {name}", &[("name", &name)])
            }
            Cause::Copies(goal) => fill("makes {stars}", &[("stars", &stars(*goal))]),
            Cause::Last(goal) => {
                let goal = stars(*goal);
                fill("for the last copy of {stars}", &[("stars", &goal)])
            }
        }
    }

    /// An item to build or to put on, with other choices at the end of the row.
    fn to_build(&self, one: &Build) -> Row {
        let what = if one.ready { tr("Put on") } else { tr("Build") };
        let why = match &one.why {
            Pick::Best => None,
            Pick::Parts => Some(tr("replacement").into()),
            Pick::Has(effect) => Some(is_done(*effect).into()),
            Pick::Team => Some(tr("room for one more champion").into()),
            Pick::Emblem(cause) => Some(self.cause(cause)),
        };
        let row = Row::new(format!("{what} {}", self.engine.names.item(&one.item)))
            .sub(self.whom(one.champion, why))
            .lead(Lead::Item(one.item.clone()))
            .wrap();
        if one.others.is_empty() {
            return row;
        }
        row.trail(Trail::Text(tr("or").into()))
            .trail(Trail::Items(one.others.clone()))
    }

    /// Something finished that waits on the bench.
    fn to_give(&self, one: &Use) -> Option<Row> {
        let names = &self.engine.names;
        let what = match names.kind(&one.item) {
            Some(Kind::Duplicator(_)) if matches!(one.cause, Cause::Last(_)) => tr("Keep"),
            Some(Kind::Duplicator(_)) => tr("Use"),
            _ => tr("Put on"),
        };
        let row = Row::new(format!("{what} {}", names.item(&one.item)))
            .sub(self.whom(one.champion?, Some(self.cause(&one.cause))))
            .lead(Lead::Item(one.item.clone()));
        Some(row.wrap())
    }

    fn plan(&self, body: &mut Part) {
        let engine = self.engine;
        body.heading("Plan");
        let mut card = body.open_card();
        body.row(&mut card, &self.chosen());
        if let Some(comp) = engine.comp() {
            body.strip(&self.faces(comp));
            if let Some(other) = &engine.view.plan_b {
                let name = &engine.guide.comps[other.comp].name;
                let row = Row::new(&**name)
                    .sub(format!("Plan B \u{b7} {}", have_of(other)))
                    .opens(Screen::Comps);
                body.row(&mut card, &row);
            }
        } else {
            for fit in engine.view.fits.iter().take(3) {
                body.row(&mut card, &self.fitting(fit));
            }
        }
        body.close_card(card);
        if engine.was_copied() {
            body.note(tr("Code copied. Paste it in the Team Planner."), GREEN);
        }
    }

    fn fitting(&self, fit: &coach::Fit) -> Row {
        let comp = &self.engine.guide.comps[fit.comp];
        let mut sub = have_of(fit);
        for reason in fit.why.iter().take(REASONS) {
            sub += &format!("\n{}", self.reason(reason));
        }
        self.comp_row(fit.comp, comp).sub(sub).wrap()
    }

    fn reason(&self, reason: &Reason) -> String {
        let engine = self.engine;
        match reason {
            Reason::Item(one) => {
                let item = engine.names.item(&one.item);
                let who = one.champion.map(|at| self.name(at).to_owned());
                let what = match (&one.cause, who) {
                    (Cause::Step(..) | Cause::Trait(_), _) | (_, None) => self.cause(&one.cause),
                    (_, Some(who)) => who,
                };
                format!("{item} \u{b7} {what}")
            }
            Reason::Encounter(what) => {
                let at = engine.live.encounter;
                let one = at.and_then(|at| engine.encounters.list().get(at));
                let name = one.map_or("", |one| &one.name);
                format!("{name} \u{b7} {}", favour(*what))
            }
        }
    }

    fn comp_row(&self, at: usize, comp: &Comp) -> Row {
        let mut row = Row::new(&*comp.name)
            .sub(tempo(comp))
            .action(Action::Comp(Some(at)));
        let main = comp
            .carry
            .or_else(|| comp.board.first().map(|spot| spot.champion));
        if let Some(main) = main {
            row = row.lead(self.champion(main));
        }
        if self.engine.chosen() == Some(at) {
            row = row.trail(Trail::Check);
        }
        if !comp.tier.is_empty() {
            row = row.trail(Trail::Tier(comp.tier.clone()));
        }
        row.trail(Trail::Pin(self.is_pinned(comp), at))
    }

    fn is_pinned(&self, comp: &Comp) -> bool {
        self.engine.settings.pinned.contains(&comp.key())
    }

    /// What the guide adds and swaps late in the match.
    fn late(&self) -> Vec<Row> {
        let late = self.engine.late.iter().flat_map(|(_, late)| late);
        let rows = late.map(|one| {
            let instead: Vec<&str> = one.instead.iter().map(|at| self.name(*at)).collect();
            let sub = match one.level {
                Some(level) => fill("Add at level {level}", &[("level", &level)]),
                None if instead.is_empty() => tr("Fits as well").into(),
                None => fill("Instead of {who}", &[("who", &instead.join(" / "))]),
            };
            let row = Row::new(self.name(one.champion))
                .sub(sub)
                .lead(self.champion(one.champion));
            if one.items.is_empty() {
                row
            } else {
                row.trail(Trail::Items(one.items.clone()))
            }
        });
        rows.collect()
    }

    fn locked(&self, body: &mut Part) {
        let engine = self.engine;
        let rows: Vec<Row> = engine
            .view
            .unlocks
            .iter()
            .map(|one| {
                let mut sub = one.rule.clone();
                if !one.now.is_empty() {
                    sub += &format!("\n{}", first_up(&one.now));
                }
                let row = Row::new(self.name(one.champion))
                    .sub(sub)
                    .lead(self.champion(one.champion))
                    .wrap();
                match one.level {
                    Some(level) => {
                        row.trail(Trail::Text(fill("Lvl {level}", &[("level", &level)])))
                    }
                    None => row,
                }
            })
            .collect();
        if !rows.is_empty() {
            body.heading(tr("Unlock"));
            body.card(&rows);
        }
    }

    fn chance(&self, body: &mut Part) {
        let (engine, view) = (self.engine, &self.engine.view);
        let Some((mean, worst, best)) = view.chance else {
            return;
        };
        let open = engine.settings.every_rival;
        let mut card = body.open_card();
        let row = Row::new(tr("Chance to win"))
            .trail(Trail::Large(format!("{mean}%"), chance_color(mean)))
            .trail(Trail::Sign(if open { sign::UP } else { sign::DOWN }))
            .action(Action::EveryRival);
        body.range(&mut card, &row, worst, mean, best);
        if open {
            for one in &view.rivals {
                let shared = match one.shared {
                    0 => String::new(),
                    count => fill(" \u{b7} shared champions: {count}", &[("count", &count)]),
                };
                let row = Row::new(&*one.name)
                    .sub(format!("HP {}{shared}", one.hp))
                    .trail(Trail::Value(
                        format!("{}%", one.chance),
                        chance_color(one.chance),
                    ));
                body.row(&mut card, &row);
            }
            let taken: Vec<String> = view
                .taken
                .iter()
                .take(4)
                .map(|one| format!("{} {}/{}", self.name(one.champion), one.copies, one.of))
                .collect();
            if !taken.is_empty() {
                let row = Row::new(tr("Taken by others")).sub(taken.join(", ")).wrap();
                body.row(&mut card, &row);
            }
        }
        body.close_card(card);
    }

    // -------------------------------------------------------------- settings

    fn switch(&self, title: &str, which: Switch) -> Row {
        let mut settings = self.engine.settings.clone();
        let on = *settings.switch(which);
        Row::new(title)
            .trail(Trail::Switch((self.knob)(which, on)))
            .action(Action::Toggle(which))
    }

    fn settings(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar(tr("Settings"));
        let comp = engine.comp().map_or(tr("None"), |comp| &comp.name);
        let asked = engine.settings.asked.len();
        body.card(&[
            Row::new(tr("Comp"))
                .lead(Lead::Sign(sign::STAR, ORANGE))
                .trail(Trail::Text(comp.to_owned()))
                .opens(Screen::Comps),
            Row::new(tr("How to unlock a champion"))
                .lead(Lead::Sign(sign::UNLOCK, PURPLE))
                .trail(Trail::Text(match asked {
                    0 => String::new(),
                    count => count.to_string(),
                }))
                .opens(Screen::Unlocks),
            Row::new(tr("Cheat sheets"))
                .lead(Lead::Sign(sign::BOOK, BLUE))
                .opens(Screen::Sheets),
        ]);
        body.heading(tr("Show in the game"));
        body.card(&[
            self.switch(tr("Plan on the board"), Switch::Plan),
            self.switch(tr("Augment grades"), Switch::Augments),
        ]);
        body.heading(tr("At your own risk"));
        body.card(&[
            self.switch(tr("Tips"), Switch::Advice),
            self.switch(tr("Rivals and chance"), Switch::Rivals),
        ]);
        body.note(
            tr("What to buy, build and roll for, and who is ahead. Riot's rules do not allow this to other programs, so it is off until you switch it on."),
            THIRD,
        );
        body.heading(tr("Appearance"));
        let language = &LANGUAGES[place(engine.settings.language)];
        let sizes = [tr("Small"), tr("Medium"), tr("Large")];
        let sizes = sizes.into_iter().enumerate();
        let sizes = sizes.map(|(at, name)| (name, engine.settings.size == at, Action::Size(at)));
        body.card(&[
            self.switch(tr("Transparency"), Switch::Transparency),
            self.switch(tr("Animations"), Switch::Animations),
            self.switch(tr("Transitions"), Switch::Transitions),
            Row::new(tr("Size")).trail(Trail::Choice(sizes.collect())),
            Row::new(tr("Language"))
                .trail(Trail::Text(language.name.to_owned()))
                .opens(Screen::Languages),
            self.switch(tr("Visible in screenshots"), Switch::Shots),
        ]);
        let note = if self.is_seen {
            tr(
                "Windows does not keep the panel out of screenshots on this computer. The program cannot read what lies under it.",
            )
        } else {
            tr("While screenshots show the panel, the program cannot read what lies under it.")
        };
        body.note(note, if self.is_seen { ORANGE } else { THIRD });
        self.update(body);
        body.card(&[self.switch(tr("Update by itself"), Switch::Updates)]);
        body.card(&[Row::new(tr("Quit")).color(RED).action(Action::Quit)]);
        let key = if self.has_key {
            tr("F8 hides and shows everything.")
        } else {
            tr("Another program uses F8.")
        };
        let about = format!("{key}\nTFT Live {}", env!("CARGO_PKG_VERSION"));
        body.small(&about, THIRD, Align::Center);
    }

    fn comps(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar(tr("Comp"));
        let fits = &engine.view.fits;
        let tab = self
            .tab
            .unwrap_or(if fits.is_empty() { Tab::Own } else { Tab::Fits });
        body.tabs(&[
            (tr("Fitting"), tab == Tab::Fits, Action::Tab(Tab::Fits)),
            (OWN, tab == Tab::Own, Action::Tab(Tab::Own)),
            (ACADEMY, tab == Tab::Academy, Action::Tab(Tab::Academy)),
        ]);
        if tab == Tab::Fits && engine.live.playing {
            let known = engine.live.encounter;
            let name = known.map(|at| engine.encounters.list()[at].name.clone());
            let name = name.unwrap_or_else(|| tr("Choose").into());
            body.card(&[Row::new("Encounter")
                .trail(Trail::Text(name))
                .opens(Screen::Encounters)]);
        }
        let pinned = engine.settings.pinned.iter();
        let pinned = pinned.filter_map(|key| engine.guide.find(key));
        let pinned: Vec<Row> = pinned
            .map(|at| self.comp_row(at, &engine.guide.comps[at]))
            .collect();
        if !pinned.is_empty() {
            body.heading(tr("Pinned"));
            body.card(&pinned);
            body.heading(tr("All"));
        }
        let of = |source: &str| -> Vec<Row> {
            let all = engine.guide.comps.iter().enumerate();
            let all = all.filter(|(at, comp)| comp.source == source && self.is_listed(*at));
            all.map(|(at, comp)| self.comp_row(at, comp)).collect()
        };
        let rows = match tab {
            Tab::Fits => fits.iter().map(|fit| self.fitting(fit)).collect(),
            Tab::Own => of(OWN),
            Tab::Academy => of(ACADEMY),
        };
        if rows.is_empty() {
            let text = match tab {
                Tab::Fits if !engine.settings.advice => {
                    tr("Switch on Tips in the settings to see what fits your champions.")
                }
                Tab::Fits => tr("Comps that fit your champions show up here during a match."),
                _ => tr("The list is still on its way."),
            };
            body.card(&[Row::new(text).color(SECOND).wrap()]);
        }
        body.card(&rows);
        if engine.comp().is_some() {
            body.card(&[Row::new(tr("Play without a comp")).action(Action::Comp(None))]);
        }
    }

    /// Variants of a comp share one place in a list. It belongs to the chosen
    /// one, or else to the best.
    fn is_listed(&self, at: usize) -> bool {
        let guide = &self.engine.guide;
        let same = |other: &usize| guide.comps[*other].source == guide.comps[at].source;
        let same: Vec<usize> = guide.variants(at).into_iter().filter(same).collect();
        let chosen = self.engine.chosen().filter(|chosen| same.contains(chosen));
        chosen.or(same.first().copied()) == Some(at)
    }

    /// What another variant does differently.
    fn difference(&self, comp: &Comp, other: &Comp) -> String {
        let found = comp.difference(other);
        let names = |all: &[usize]| {
            let names: Vec<&str> = all.iter().map(|at| self.name(*at)).collect();
            names.join(", ")
        };
        let (new, gone) = (names(&found.new), names(&found.gone));
        let mut parts = Vec::new();
        match (new.is_empty(), gone.is_empty()) {
            (false, false) => parts.push(fill(
                "{new} instead of {gone}",
                &[("new", &new), ("gone", &gone)],
            )),
            (false, true) => parts.push(fill("also {new}", &[("new", &new)])),
            (true, false) => parts.push(fill("without {gone}", &[("gone", &gone)])),
            (true, true) => {}
        }
        if !found.items.is_empty() {
            let who = names(&found.items);
            parts.push(fill("other items: {who}", &[("who", &who)]));
        }
        if parts.is_empty() {
            parts.push(tr("other positions").into());
        }
        first_up(&parts.join("; "))
    }

    /// All guides to the same idea, to switch between them.
    fn variants(&self, body: &mut Part) {
        let engine = self.engine;
        let Some((chosen, comp)) = engine.chosen().zip(engine.comp()) else {
            return;
        };
        let all = engine.guide.variants(chosen);
        if all.len() < 2 {
            return;
        }
        let rows = all.into_iter().map(|at| {
            let other = &engine.guide.comps[at];
            let sub = if at == chosen {
                tr("The one you play").into()
            } else {
                self.difference(comp, other)
            };
            self.comp_row(at, other).sub(sub).wrap()
        });
        body.heading(tr("Variants"));
        body.card(&rows.collect::<Vec<_>>());
    }

    /// Emblems for the comp: who wears them and what for.
    fn emblems(&self, comp: &Comp) -> Vec<Row> {
        let engine = self.engine;
        let good = engine.facts().good_emblems(comp).into_iter();
        let rows = good.map(|one| {
            let cause = self.cause(&one.cause);
            let sub = match one.champion {
                Some(at) => format!("{} \u{b7} {cause}", self.name(at)),
                None => first_up(&cause),
            };
            let row = Row::new(engine.names.item(&one.item))
                .sub(sub)
                .lead(Lead::Item(one.item.clone()))
                .wrap();
            match engine.guide.emblem_tier(&one.item) {
                Some(tier) => row.trail(Trail::Tier(tier.to_owned())),
                None => row,
            }
        });
        rows.collect()
    }

    /// Who cuts healing, armor and magic resist, or which items would.
    fn against(&self, comp: &Comp) -> Vec<Row> {
        let names = &self.engine.names;
        let found = self.engine.facts().against(Some(comp)).into_iter();
        let rows = found.map(|(effect, source)| {
            let row = Row::new(effect_name(effect)).wrap();
            let later = tr("In the comp");
            match source {
                Source::Item(id) => {
                    let have = tr("You have it");
                    row.sub(format!("{have}: {}", names.item(&id)))
                        .trail(Trail::Check)
                }
                Source::Champion(at) => {
                    let have = tr("On your board");
                    row.sub(format!("{have}: {}", self.name(at)))
                        .trail(Trail::Check)
                }
                Source::Planned(id, at) => row
                    .sub(format!("{later}: {}", self.name(at)))
                    .trail(Trail::Items(vec![id])),
                Source::Later(at) => row.sub(format!("{later}: {}", self.name(at))),
                Source::Nothing => {
                    let all = names.recipes.keys();
                    let all = all.filter(|id| names.effect(id) == Some(effect));
                    row.sub(tr("Not in the comp"))
                        .trail(Trail::Items(all.cloned().collect()))
                }
            }
        });
        rows.collect()
    }

    /// The champion of a kit, its items in words and in pictures.
    fn kit(&self, kit: &Kit) -> Row {
        let names: Vec<String> = kit
            .items
            .iter()
            .map(|id| self.engine.names.item(id))
            .collect();
        Row::new(self.name(kit.champion))
            .sub(names.join(", "))
            .lead(self.champion(kit.champion))
            .trail(Trail::Items(kit.items.clone()))
            .wrap()
    }

    fn guide(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        let Some(comp) = engine.comp() else {
            head.bar(tr("Comp"));
            body.card(&[self.chosen()]);
            return;
        };
        head.bar(&comp.name);
        body.card(&[
            self.copy(),
            Row::new(tr("Change the comp"))
                .lead(Lead::Sign(sign::STAR, ORANGE))
                .opens(Screen::Comps),
        ]);
        let text = |lines: &[String]| -> Vec<Row> {
            lines.iter().map(|line| Row::new(&**line).wrap()).collect()
        };
        let kits = |kits: &[Kit]| -> Vec<Row> { kits.iter().map(|kit| self.kit(kit)).collect() };
        let augments = |ids: &[String]| -> Vec<Row> {
            ids.iter()
                .filter_map(|id| Some(Row::new(engine.augments.name_of(id)?)))
                .collect()
        };
        let mut best: Vec<Kit> = comp
            .board
            .iter()
            .filter(|spot| !spot.items.is_empty())
            .map(|spot| Kit {
                champion: spot.champion,
                items: spot.items.clone(),
            })
            .collect();
        best.sort_by_key(|kit| {
            let carry = comp.carry == Some(kit.champion);
            std::cmp::Reverse((carry, kit.items.len()))
        });
        let instead: Vec<Kit> = best
            .iter()
            .take(3)
            .map(|kit| Kit {
                champion: kit.champion,
                items: items::replacements(&engine.names, Some(comp), kit.champion),
            })
            .filter(|kit| !kit.items.is_empty())
            .collect();
        let carousel = comp
            .carousel
            .iter()
            .map(|id| Row::new(engine.names.item(id)).lead(Lead::Item(id.clone())));
        // An ordinary item stands with its champion below.
        let core = comp.core.iter().filter(|id| {
            let kind = engine.names.kind(id);
            matches!(kind, Some(Kind::Emblem | Kind::Artifact | Kind::Radiant))
        });
        let core = core.map(|id| Row::new(engine.names.item(id)).lead(Lead::Item(id.clone())));
        self.variants(body);
        let parts = [
            (tr("The comp needs"), core.collect()),
            (tr("Stages"), text(engine.guide.hints(comp))),
            (tr("Hints"), text(&comp.tips)),
            (tr("Best items"), kits(&best)),
            (tr("Good replacements"), kits(&instead)),
            (tr("Good emblems"), self.emblems(comp)),
            (tr("Weaken the enemy"), self.against(comp)),
            (tr("Early game"), kits(&comp.early)),
            (tr("Late game"), self.late()),
            (tr("From the carousel"), carousel.collect()),
            (tr("Best augments"), augments(&comp.augments)),
            (tr("Good augments"), augments(&comp.good_augments)),
        ];
        for (title, rows) in parts {
            if !rows.is_empty() {
                body.heading(title);
                body.card(&rows);
            }
        }
        let late = engine.late.as_ref().map(|(from, _)| *from);
        if let Some(from) = late.filter(|from| Some(*from) != engine.chosen()) {
            let name = engine.guide.comps[from].key();
            let text = fill("Late game from {name}", &[("name", &name)]);
            body.small(&text, THIRD, Align::Center);
        }
        body.small(
            &format!("{}: {}", tr("Source"), comp.source),
            THIRD,
            Align::Center,
        );
    }

    fn encounters(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar("Encounter");
        body.height += 4.0;
        body.note(
            tr("Read from the screen in round 1-1. Choose another one if it is wrong."),
            SECOND,
        );
        let known = engine.live.encounter;
        let row = |row: Row, at: Option<usize>| {
            let row = row.action(Action::Encounter(at)).wrap();
            if at == known {
                row.trail(Trail::Check)
            } else {
                row
            }
        };
        body.card(&[row(Row::new(tr("None or unknown")), None)]);
        let mut all: Vec<_> = engine.encounters.list().iter().enumerate().collect();
        all.sort_by_key(|(_, one)| &one.name);
        let rows = all.into_iter();
        let rows = rows.map(|(at, one)| row(Row::new(&*one.name).sub(&*one.about), Some(at)));
        body.card(&rows.collect::<Vec<_>>());
    }

    fn languages(&self, head: &mut Part, body: &mut Part) {
        head.bar(tr("Language"));
        let chosen = place(self.engine.settings.language);
        let rows = LANGUAGES.iter().enumerate().map(|(at, language)| {
            let row = Row::new(language.name).action(Action::Language(at));
            if at == chosen {
                row.trail(Trail::Check)
            } else {
                row
            }
        });
        body.card(&rows.collect::<Vec<_>>());
        body.note(
            tr("Hints in the guides stay in the language of their source. The game may use another language than the panel."),
            THIRD,
        );
    }

    fn unlocks(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar(tr("How to unlock"));
        body.height += 4.0;
        body.note(
            tr("Choose a champion to see your progress during a match."),
            SECOND,
        );
        let locked = engine.names.champions.iter().enumerate();
        let mut locked: Vec<_> = locked
            .filter_map(|(at, one)| Some((at, one, one.unlock.as_ref()?)))
            .collect();
        locked.sort_by(|(_, a, _), (_, b, _)| (a.cost, &a.name).cmp(&(b.cost, &b.name)));
        let rows: Vec<Row> = locked
            .into_iter()
            .map(|(at, one, unlock)| {
                let level = unlock
                    .level
                    .map(|level| fill("Level {level}. ", &[("level", &level)]));
                let row = Row::new(self.full_name(at))
                    .sub(format!("{}{}", level.unwrap_or_default(), unlock.text))
                    .lead(self.champion(at))
                    .action(Action::Ask(at))
                    .wrap();
                if engine.settings.asked.contains(&one.id) {
                    row.trail(Trail::Check)
                } else {
                    row
                }
            })
            .collect();
        body.card(&rows);
    }

    fn sheets(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar(tr("Cheat sheets"));
        let mut rows = Vec::new();
        if engine.comp().is_some() {
            rows.push(
                Row::new(tr("Guide of the comp"))
                    .lead(Lead::Sign(sign::STAR, ORANGE))
                    .opens(Screen::Guide),
            );
        }
        rows.push(
            Row::new(tr("Match history"))
                .lead(Lead::Sign(sign::CLOCK, GREY))
                .opens(Screen::History),
        );
        body.card(&rows);
        let sheets = engine.guide.sheets.iter().enumerate();
        let sheets = sheets.map(|(at, sheet)| Row::new(&*sheet.title).opens(Screen::Sheet(at)));
        body.card(&sheets.collect::<Vec<_>>());
    }

    fn sheet(&self, at: usize, head: &mut Part, body: &mut Part) {
        let Some(sheet) = self.engine.guide.sheets.get(at) else {
            return;
        };
        head.bar(&sheet.title);
        let mut rows: Vec<Row> = Vec::new();
        for line in &sheet.lines {
            if let Some(heading) = line.strip_prefix("# ") {
                body.card(&rows);
                rows.clear();
                body.heading(heading);
            } else {
                rows.push(line_row(line));
            }
        }
        body.card(&rows);
    }

    fn history(&self, head: &mut Part, body: &mut Part) {
        head.bar(tr("Match history"));
        let known = |value: Option<String>| value.unwrap_or_else(|| "?".into());
        let rows: Vec<Row> = self
            .engine
            .history
            .iter()
            .rev()
            .map(|past| {
                let row = Row::new(format!("{} {}", tr("Round"), past.round)).sub(format!(
                    "{} {} \u{b7} {} \u{b7} HP {}",
                    tr("Level"),
                    known(number(past.level)),
                    gold(known(number(past.gold))),
                    known(number(past.hp)),
                ));
                match past.chance {
                    Some(chance) => {
                        row.trail(Trail::Value(format!("{chance}%"), chance_color(chance)))
                    }
                    None => row,
                }
            })
            .collect();
        if rows.is_empty() {
            let text = tr("Every round of the match adds a line.");
            body.card(&[Row::new(text).color(SECOND).wrap()]);
        }
        body.card(&rows);
    }
}

/// "48%: 2 zł" and "Koszt 1: 30" have a value, which goes to the right.
fn line_row(line: &str) -> Row {
    const SHORT: usize = 10;
    match line.split_once(": ") {
        Some((share, text)) if share.ends_with('%') => Row::new(first_up(text))
            .trail(Trail::Value(share.to_owned(), SECOND))
            .wrap(),
        Some((name, value)) if value.chars().count() <= SHORT => Row::new(name)
            .trail(Trail::Value(value.to_owned(), WHITE))
            .wrap(),
        _ => Row::new(line).wrap(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::choose;

    #[test]
    fn values_of_sheets_go_to_the_right() {
        let value = |text: &str, color| Trail::Value(text.into(), color);
        let share = Row::new("2 zł + Przekuwacz").trail(value("3%", SECOND));
        assert_eq!(line_row("3%: 2 zł + Przekuwacz"), share.wrap());
        let count = Row::new("Koszt 1").trail(value("30", WHITE));
        assert_eq!(line_row("Koszt 1: 30"), count.wrap());
        let long = "Uwaga: to zdanie jest zbyt długie na wartość";
        assert_eq!(line_row(long), Row::new(long).wrap());
    }

    #[test]
    fn every_screen_can_be_drawn() {
        let mut engine = Engine::new();
        let comp = Some(engine.guide.comps[0].key());
        engine.change(|settings| settings.comp = comp);
        // A match with everything on it that takes a row.
        engine.live.playing = true;
        (engine.settings.advice, engine.settings.rivals) = (true, true);
        let artifact = engine.names.wearable().find(|id| id.contains("Artifact"));
        let parts = engine.names.recipes.values().flatten();
        let held = parts.chain(artifact).map(|id| (id.clone(), 2));
        engine.live.items = Some(held.collect());
        engine.set_encounter(Some(0));
        assert!(!engine.view.items.builds.is_empty());
        let knob = |_, on| f32::from(u8::from(on));
        let mut screens = vec![
            Screen::Main,
            Screen::Settings,
            Screen::Comps,
            Screen::Guide,
            Screen::Unlocks,
            Screen::Sheets,
            Screen::History,
            Screen::Encounters,
            Screen::Languages,
        ];
        screens.extend((0..engine.guide.sheets.len()).map(Screen::Sheet));
        let all = LANGUAGES.iter();
        for (screen, language) in all.flat_map(|one| screens.iter().map(move |at| (*at, one))) {
            choose(language.code);
            let pages = Pages {
                engine: &engine,
                screen,
                tab: None,
                has_key: true,
                is_seen: true,
                knob: &knob,
            };
            let scene = pages.build();
            assert!(scene.head.height > 40.0 && scene.body.height > 40.0);
            for zone in scene.head.zones.iter().chain(&scene.body.zones) {
                assert!(zone.at.x >= 0.0 && zone.at.x + zone.at.w <= WIDTH);
                assert!(
                    zone.at.w > 10.0 && zone.at.h > 10.0,
                    "{screen:?} {}",
                    language.name
                );
            }
        }
    }
}
