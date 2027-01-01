//! What the screens of the panel show.

use crate::{
    advice::{LATE, copies_for},
    board::{self, Gain, Move, Swap},
    coach::{self, Aim, Chase, EARLY, Money, Reason},
    duo::{self, Duo},
    encounters::Favour,
    guide::{self, ACADEMY, Comp, Kit, Sheet},
    items::{self, Build, Cause, Pick, Source, Use},
    lang::{LANGUAGES, fill, place, tr},
    live::{Engine, Guest, mode, phase_name},
    names::{Effect, Kind},
    paint::{Align, Color, with_icons},
    rivals::Threat,
    screen::Round,
    settings::{KEYS, Switch},
    stats::{Profile, REGIONS},
    ui::{
        Action, BLUE, Face, GREEN, GREY, Lead, Mark, Number, ORANGE, PRICES, PURPLE, Part,
        Portrait, RED, Row, SECOND, Scene, Screen, Span, THIRD, Tab, Trail, WHITE, YELLOW,
        chance_color, look_color, share_color, sign,
    },
    update::{self, Update},
    web::{Look, now},
};

mod steps;

pub use steps::titles;

/// Champions of the late game on the first page. The guide has all of them.
const LATE_ROWS: usize = 4;
/// Traits of a comp in a list. Its guide has all of them.
const MARKS: usize = 4;
/// Reasons under a comp that fits.
const REASONS: usize = 2;
/// Pictures at the end of a reward. More would leave no room for its text.
const MORE_PICTURES: usize = 2;
/// Percent. Below it the price of all copies says more than the chance.
const WORTH_TELLING: u32 = 5;
/// Until then the encounter is news.
const NEWS: Round = Round { stage: 2, round: 1 };
/// What somebody in the lobby likes to play most, and the main champions on the
/// board of a rival. About as many as fit in one line.
const PORTRAITS: usize = 7;
/// How many good items to name besides the best ones, as they share one line.
const REPLACEMENTS: usize = 6;
/// A line of a sheet that explains the one before it.
const TIP: &str = "? ";
/// The last matches of somebody, with their places.
const MATCHES: usize = 9;

pub struct Pages<'a> {
    pub engine: &'a Engine,
    pub screen: Screen,
    /// None picks the most useful one.
    pub tab: Option<Tab>,
    /// The place of a sheet, or of the match history after the last one.
    pub sheet: usize,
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

/// How long ago something was looked up.
fn looked(look: Look) -> String {
    let at = match look {
        Look::Never => return tr("Not checked yet").into(),
        Look::Now => return tr("Checking").into(),
        Look::Failed => return tr("No answer, try again later").into(),
        Look::Done(at) => at,
    };
    match now().saturating_sub(at) / 60 {
        0 => tr("checked just now").into(),
        minutes @ 1..60 => fill("checked {count} min ago", &[("count", &minutes)]),
        minutes => fill("checked {count} h ago", &[("count", &(minutes / 60))]),
    }
}

fn have_of(fit: &coach::Fit) -> String {
    let (have, of) = (fit.have, fit.of);
    fill("You have {have} of {of}", &[("have", &have), ("of", &of)])
}

fn key_note() -> &'static str {
    tr(
        "With the key that sells a champion in the game, the program knows at once that somebody is gone. It comes from the game's own hotkeys, or you choose it here. The program looks at this key only, and only during a match.",
    )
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

/// Riot wants these words in every product, as they are.
const NOTICE: &str = "TFT Live isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.";

fn place_in_duo(duo: &Duo) -> String {
    let place = format!("{:.2}", duo.place);
    fill("Average place {place} of 4", &[("place", &place)])
}

fn wins_in_duo(duo: &Duo) -> String {
    let (wins, picks) = (format!("{:.0}", duo.wins), format!("{:.1}", duo.picks));
    fill(
        "First in {wins}% of the matches, on {picks}% of the boards",
        &[("wins", &wins), ("picks", &picks)],
    )
}

/// How many copies the others leave. Their benches cannot be seen.
fn others_hold(chase: &Chase) -> String {
    let numbers: [(&str, &dyn std::fmt::Display); 2] =
        [("count", &chase.others), ("of", &chase.of)];
    match chase.others {
        0 => tr("Nobody else has one on the board").into(),
        _ if chase.is_open => fill("Others have {count} of {of} on the board", &numbers),
        _ => fill("Out of reach: others hold {count} of {of}", &numbers),
    }
}

/// How close somebody is to three stars, in a few words and a colour.
fn star_warning(threat: &Threat) -> (String, Color) {
    if threat.copies >= copies_for(3) {
        return (tr("too late").into(), RED);
    }
    let color = if threat.is_early() { YELLOW } else { ORANGE };
    (fill("Hold {stops}", &[("stops", &threat.stops)]), color)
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

/// A card with a heading, unless there is nothing to tell.
fn section(body: &mut Part, title: &str, rows: &[Row]) {
    if !rows.is_empty() {
        body.heading(title);
        body.card(rows);
    }
}

fn lines(texts: &[String]) -> Vec<Row> {
    texts.iter().map(|text| Row::new(&**text)).collect()
}

impl Pages<'_> {
    pub fn build(&self) -> Scene {
        if self.screen == Screen::Main && self.engine.is_small() {
            return self.pill();
        }
        let mut scene = Scene::default();
        if self.engine.settings.wide {
            scene.head = Part::new(Span::Wide);
            // During a match every column has its own things to tell.
            if self.screen != Screen::Main || !self.engine.live.playing {
                scene.body = Part::flowing();
            }
        }
        let (head, body) = (&mut scene.head, &mut scene.body);
        match self.screen {
            Screen::Main => self.main(head, body),
            Screen::Settings => self.settings(head, body),
            Screen::Comps => self.comps(head, body),
            Screen::Guide => self.guide(head, body),
            Screen::Sheets => self.sheets(head, body),
            Screen::Languages => self.languages(head, body),
            Screen::Keys => self.keys(head, body),
            Screen::Lobby => self.lobby(head, body),
            Screen::Regions => self.regions(head, body),
            Screen::Encounters => self.encounters(head, body),
            Screen::Augments => self.augments(head, body),
        }
        if scene.body.is_flowing {
            scene.body = scene.body.flow();
        }
        scene.body.height += 2.0;
        scene.width = scene.body.width();
        scene
    }

    fn champion(&self, at: usize) -> Lead {
        let champion = &self.engine.names.champions[at];
        Lead::Champion {
            id: champion.id.clone(),
            cost: champion.cost,
        }
    }

    /// A small one, with a few letters below.
    fn portrait(&self, at: usize, text: String, color: Color) -> Portrait {
        let champion = &self.engine.names.champions[at];
        Portrait {
            id: champion.id.clone(),
            cost: champion.cost,
            text,
            color,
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

    // ------------------------------------------------------------- the match

    fn main(&self, head: &mut Part, body: &mut Part) {
        let (engine, live) = (self.engine, &self.engine.live);
        let is_wide = engine.settings.wide;
        if live.playing && engine.settings.compact && !is_wide {
            self.compact(head, body);
        } else if live.playing {
            let round = number(live.round).unwrap_or_else(|| tr("Match").into());
            let mode = live.queue.map(mode);
            let phase = live.phase.map(|phase| phase_name(phase).to_owned());
            let sub: Vec<String> = mode.into_iter().chain(phase).collect();
            let sub = sub.join(" \u{b7} ");
            let buttons = [
                (sign::CLOSE, Action::Quit),
                (sign::GEAR, Action::Open(Screen::Settings)),
                (sign::BOOK, Action::Open(Screen::Sheets)),
                (sign::UP, Action::Fold),
            ];
            head.title(false, &round, &sub, &buttons);
            if is_wide {
                *body = Part::beside(self.columns());
            } else {
                self.match_now(body);
            }
        } else {
            let sub = if live.open {
                tr("TFT is open, no match")
            } else {
                tr("Waiting for TFT")
            };
            let buttons = [
                (sign::CLOSE, Action::Quit),
                (sign::GEAR, Action::Open(Screen::Settings)),
                (sign::BOOK, Action::Open(Screen::Sheets)),
            ];
            head.title(true, "TFT Live", sub, &buttons);
            let mut rows = vec![self.chosen()];
            if engine.comp().is_some() {
                rows.push(self.copy());
                rows.push(self.without());
            }
            body.card(&rows);
            self.update(body);
            // There is room for what is one click away elsewhere.
            if is_wide {
                match engine.comp() {
                    Some(comp) => self.about(comp, body),
                    None => section(body, tr("All"), &self.ranked()),
                }
            }
        }
        if let Some(problem) = &engine.problem {
            body.note(&first_up(problem), ORANGE);
        }
    }

    /// The match from top to bottom, the next step first.
    fn match_now(&self, body: &mut Part) {
        let (engine, live) = (self.engine, &self.engine.live);
        self.numbers(body);
        self.news(body);
        // They change the plan, so somebody has to say which ones it were.
        let is_asked = live.augments.is_empty();
        if is_asked {
            self.taken(body);
        }
        if engine.settings.advice {
            self.now(body);
        }
        self.threats(body);
        // During a fight there is time to see how it may end.
        let is_fight = self.is_fight();
        if is_fight {
            self.chance(body);
        }
        // Who the others are matters most before the first decisions.
        let is_new = engine.live.round.is_none_or(|round| round < NEWS);
        if is_new {
            self.table(body);
        }
        self.plan(body);
        self.start(body);
        if live.level.is_some_and(|level| level >= LATE) {
            let mut rows = self.late();
            rows.truncate(LATE_ROWS);
            section(body, tr("Late game"), &rows);
        }
        self.locked(body);
        if !is_fight {
            self.chance(body);
        }
        if !is_new {
            self.table(body);
        }
        if !is_asked {
            self.taken(body);
        }
    }

    /// The match side by side: what to do now, the way of the comp, and the
    /// others with the items to aim for.
    fn columns(&self) -> [Part; 3] {
        let engine = self.engine;
        let [mut now, mut way, mut others]: [Part; 3] = Default::default();
        self.numbers(&mut now);
        self.news(&mut now);
        if engine.settings.advice {
            self.now(&mut now);
        }
        self.threats(&mut now);
        self.taken(&mut now);
        self.plan(&mut way);
        self.start(&mut way);
        section(&mut way, tr("Late game"), &self.late());
        self.locked(&mut way);
        self.chance(&mut others);
        self.table(&mut others);
        if let Some(comp) = engine.comp() {
            let best = self.holders(comp);
            section(&mut way, tr("Stages"), &lines(engine.guide.hints(comp)));
            section(&mut others, tr("Best items"), &self.kits(&best));
            let instead = self.replacements(comp, &best);
            section(&mut others, tr("Good replacements"), &self.kits(&instead));
            section(&mut others, tr("Weaken the enemy"), &self.against(comp));
        }
        [now, way, others]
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

    fn without(&self) -> Row {
        Row::new(tr("Play without a comp")).action(Action::Comp(None))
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
        row.action(Action::CopyComp)
    }

    fn have(&self, comp: &Comp) -> Option<(usize, usize)> {
        let board = comp.board.iter().map(|spot| spot.champion);
        let faces = self.faces(board.collect());
        let have = faces.iter().filter(|face| face.held).count();
        (!faces.is_empty()).then_some((have, faces.len()))
    }

    /// The champions of a comp by their price, each of them once.
    fn faces(&self, mut all: Vec<usize>) -> Vec<Face> {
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
                .opens(Screen::Encounters)]);
        }
    }

    /// The augments of the player, as far as the program knows them.
    fn taken(&self, body: &mut Part) {
        let live = &self.engine.live;
        if self.engine.settings.augments && live.offer.is_none() && !live.offered.is_empty() {
            let names = live.augments.iter();
            let names: Vec<&str> = names.map(|at| self.engine.augments.name(*at)).collect();
            let sub = if names.is_empty() {
                tr("Which one did you take?").to_owned()
            } else {
                names.join(", ")
            };
            body.card(&[Row::new(tr("Your augments"))
                .sub(sub)
                .opens(Screen::Augments)]);
        }
    }

    /// A newer version of the program.
    fn update(&self, body: &mut Part) {
        let Some(update) = &self.engine.update else {
            return;
        };
        let (title, sub) = update::words(update);
        let row = Row::new(title).sub(sub);
        body.card(&[match update {
            Update::Loading(_) => row.lead(Lead::Sign(sign::ROLL, GREY)),
            _ => row
                .lead(Lead::Sign(sign::ROLL, GREEN))
                .action(Action::Update),
        }]);
    }

    /// A champion to roll for. The number at the end is for the next copy.
    fn aim(&self, aim: &Aim) -> Row {
        let need = aim.need;
        let all = (aim.chance.all * 100.0).round() as u32;
        let mut sub = match aim.price {
            _ if need == 1 => tr("1 copy missing").to_owned(),
            _ if all >= WORTH_TELLING => fill(
                "{need} copies missing, {chance}% for all of them",
                &[("need", &need), ("chance", &all)],
            ),
            Some(price) => fill(
                "{need} copies missing, about {price} gold for all of them",
                &[("need", &need), ("price", &price)],
            ),
            None => fill(
                "{need} copies missing, but others hold too many",
                &[("need", &need)],
            ),
        };
        if let Some(chase) = self.engine.view.chase.as_ref().filter(|one| one.is(aim)) {
            sub += "\n";
            sub += &others_hold(chase);
        }
        if let Some(id) = &aim.then {
            let item = self.engine.names.item(id);
            sub += "\n";
            sub += &fill("Then use {item}", &[("item", &item)]);
        }
        let next = (aim.chance.next * 100.0).round() as u8;
        Row::new(format!("{} {}", self.name(aim.champion), stars(aim.stars)))
            .sub(sub)
            .lead(self.champion(aim.champion))
            .trail(Trail::Value(percent(aim.chance.next), chance_color(next)))
    }

    /// Three stars of an expensive champion that the plan does not roll for.
    fn chase(&self) -> Option<Row> {
        let view = &self.engine.view;
        let chase = view.chase.as_ref()?;
        if let Some(Money::Roll { aims, .. }) = &view.money
            && view.hand.is_none()
            && aims.iter().any(|aim| chase.is(aim))
        {
            return None;
        }
        // Too far away to do anything about it now.
        if chase.is_open && chase.chance < 0.01 {
            return None;
        }
        let need = match chase.need {
            1 => tr("1 copy missing").to_owned(),
            need => fill("{need} copies missing", &[("need", &need)]),
        };
        let mut sub = format!("{need}\n{}", others_hold(chase));
        let row = Row::new(format!("{} {}", self.name(chase.champion), stars(3)))
            .lead(self.champion(chase.champion));
        if !chase.is_open {
            return Some(row.sub(sub));
        }
        sub += &format!("\n{}", tr("Chance with all of your gold"));
        let color = chance_color((chase.chance * 100.0).round() as u8);
        Some(
            row.sub(sub)
                .trail(Trail::Value(percent(chase.chance), color)),
        )
    }

    /// Others who are close to three stars on an expensive champion.
    fn threats(&self, body: &mut Part) {
        let threats = self.engine.view.threats.iter();
        let rows = threats.map(|one| {
            let whole = copies_for(3);
            let (_, color) = star_warning(one);
            let sub = if one.copies >= whole {
                tr("Has three stars already").to_owned()
            } else if one.is_early() {
                fill(
                    "Has two stars, and three are still possible. Look at the bench there, and hold {stops} yourself to stop it",
                    &[("stops", &one.stops)],
                )
            } else {
                fill(
                    "{count} of {whole} copies are on the board. Hold {stops} yourself to stop it",
                    &[
                        ("count", &one.copies),
                        ("whole", &whole),
                        ("stops", &one.stops),
                    ],
                )
            };
            Row::new(format!("{}: {}", one.name, self.name(one.champion)))
                .sub(sub)
                .lead(self.champion(one.champion))
                .trail(Trail::Value(stars(3), color))
        });
        let rows: Vec<Row> = rows.collect();
        if !rows.is_empty() {
            body.heading(tr("Watch out"));
            body.card(&rows);
        }
    }

    /// Gold that is not for rolling.
    fn saving(&self, money: &Money) -> Option<Row> {
        Some(match money {
            Money::Roll { .. } => return None,
            Money::Save(missing) => Row::new(tr("Save gold"))
                .sub(fill(
                    "{missing} gold to full interest",
                    &[("missing", missing)],
                ))
                .lead(Lead::Sign(sign::SAVE, ORANGE)),
            Money::Push {
                level,
                price,
                spend,
                waits,
                done,
            } => {
                if *price == 0 {
                    return Some(
                        Row::new(fill("Level {level} comes by itself", &[("level", level)]))
                            .sub(tr("The next round brings the last XP"))
                            .lead(Lead::Sign(sign::LEVEL, BLUE)),
                    );
                }
                let why = if *done {
                    tr("Nothing left to roll for on this level")
                } else {
                    tr("More than 50 gold brings no more interest")
                };
                let sub = if spend < price {
                    let price = fill("{price} gold to the level", &[("price", price)]);
                    format!("{why}\n{price}")
                } else if *waits {
                    format!("{why}\n{}", tr("The next round brings the last XP"))
                } else {
                    why.to_owned()
                };
                Row::new(fill("Push level {level}", &[("level", level)]))
                    .sub(sub)
                    .lead(Lead::Sign(sign::LEVEL, BLUE))
                    .trail(Trail::Value(gold(spend), WHITE))
            }
        })
    }

    /// Somebody from the bench who makes the board better.
    fn swap(&self, one: &Swap) -> Row {
        let why = match &one.why {
            Gain::Twice => tr("stands there twice").into(),
            Gain::Step(id, step) => {
                let name = self.engine.names.trait_name(id);
                fill(
                    "completes {step} {name}",
                    &[("step", step), ("name", &name)],
                )
            }
            Gain::Plan => tr("part of the plan").into(),
            Gain::Late => tr("better late in the match").into(),
            Gain::Interest(gold) => fill("brings you to {gold} gold", &[("gold", gold)]),
            Gain::Unlock => tr("helps to unlock somebody of the plan").into(),
            Gain::Place => tr("one more champion fights").into(),
            Gain::Stars(stars) => fill(
                "comes with {stars}",
                &[("stars", &"\u{2605}".repeat((*stars).into()))],
            ),
            Gain::Cost { new, old } => fill(
                "costs {new} gold, not {old}, so it is stronger",
                &[("new", new), ("old", old)],
            ),
        };
        let place = match one.out {
            Some(out) => fill("Instead of {name}", &[("name", &self.name(out))]),
            None => tr("There is a free place").into(),
        };
        let new = self.name(one.new);
        let title = if one.price.is_some() {
            fill("Buy and field {name}", &[("name", &new)])
        } else {
            fill("Field {name}", &[("name", &new)])
        };
        let row = Row::new(title)
            .sub(format!("{place} \u{b7} {why}"))
            .lead(self.champion(one.new));
        match one.price {
            Some(price) => row.trail(Trail::Value(gold(price), WHITE)),
            None => row,
        }
    }

    /// Items that wait on somebody else.
    fn to_move(&self, one: &Move) -> Row {
        let (from, to) = (self.name(one.from), self.name(one.to));
        let one_use = self.engine.names.item("DA_Consumable_ItemRemover");
        let how = if let Some(remover) = &one.remover {
            let item = self.engine.names.item(remover);
            fill("Use {item} on {from}", &[("item", &item), ("from", &from)])
        } else if one.sell {
            fill(
                "Wait for: {item}. Sell {from} only as a last resort",
                &[("item", &one_use), ("from", &from)],
            )
        } else {
            fill(
                "{from} has them. It takes: {item}",
                &[("from", &from), ("item", &one_use)],
            )
        };
        Row::new(fill("Items for {to}", &[("to", &to)]))
            .sub(how)
            .lead(self.champion(one.to))
            .trail(Trail::Items(one.items.clone()))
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
            Cause::Proven(worn) => {
                let better = format!("{:.2}", worn.better);
                fill(
                    "{better} places better in {count} matches",
                    &[("better", &better), ("count", &worn.matches)],
                )
            }
            Cause::Room => tr("has room for items").into(),
            Cause::Full => tr("best here, but no room").into(),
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
            Cause::Opens { champion, now } => {
                let name = self.name(*champion);
                let opens = fill("unlocks {name}", &[("name", &name)]);
                let first = if *now {
                    Cause::Copies(2)
                } else {
                    Cause::Last(2)
                };
                format!("{}, {opens}", self.cause(&first))
            }
        }
    }

    /// Whether the row of an item needs its name next to the picture.
    fn needs_name(&self, id: &str) -> bool {
        !self.engine.names.is_well_known(id) || with_icons(|icons| !icons.contains_key(id))
    }

    /// What to do with the item in front of the row.
    fn with_item(&self, what: &str, id: &str) -> String {
        if self.needs_name(id) {
            format!("{what} {}", self.engine.names.item(id))
        } else {
            what.trim_end_matches([':', ' ', '\u{a0}']).to_owned()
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
        let row = Row::new(self.with_item(what, &one.item))
            .sub(self.whom(one.champion, why))
            .lead(Lead::Item(one.item.clone()));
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
            _ if matches!(
                one.cause,
                Cause::Last(_) | Cause::Full | Cause::Opens { now: false, .. }
            ) =>
            {
                tr("Keep")
            }
            Some(Kind::Duplicator(_)) => tr("Use"),
            _ => tr("Put on"),
        };
        let row = Row::new(self.with_item(what, &one.item))
            .sub(self.whom(one.champion?, Some(self.cause(&one.cause))))
            .lead(Lead::Item(one.item.clone()));
        Some(row)
    }

    fn plan(&self, body: &mut Part) {
        let engine = self.engine;
        body.heading("Plan");
        let mut card = body.open_card();
        body.row(&mut card, &self.chosen());
        if let Some(comp) = engine.comp() {
            let board = comp.board.iter().map(|spot| spot.champion);
            body.strip(&self.faces(board.collect()));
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

    /// The board that the guide starts with and who holds the items, for as long
    /// as the match is young.
    fn start(&self, body: &mut Part) {
        let live = &self.engine.live;
        let is_early = live.round.is_none_or(|round| round.stage <= 3)
            && live.level.is_none_or(|level| level <= EARLY);
        let Some(comp) = self.engine.comp().filter(|_| is_early) else {
            return;
        };
        if comp.early.is_empty() {
            return;
        }
        body.heading(tr("Early game"));
        let mut card = body.open_card();
        body.gap(9.0);
        let all = comp.early.iter().map(|kit| kit.champion);
        body.strip(&self.faces(all.collect()));
        for kit in comp.early.iter().filter(|kit| !kit.items.is_empty()) {
            let row = Row::new(self.name(kit.champion))
                .lead(self.champion(kit.champion))
                .trail(Trail::Items(kit.items.clone()));
            body.row(&mut card, &row);
        }
        body.close_card(card);
    }

    fn fitting(&self, fit: &coach::Fit) -> Row {
        let comp = &self.engine.guide.comps[fit.comp];
        let mut sub = have_of(fit);
        if !fit.early.is_empty() {
            let who: Vec<&str> = fit.early.iter().map(|at| self.name(*at)).collect();
            sub += &format!("\n{}: {}", tr("Early game"), who.join(", "));
        }
        let needs = comp.needs.as_deref();
        if let Some(name) = needs.and_then(|id| self.engine.augments.name_of(id)) {
            sub += &format!("\n{}", fill("Only with {augment}", &[("augment", &name)]));
        }
        for reason in fit.why.iter().take(REASONS) {
            sub += &format!("\n{}", self.reason(reason));
        }
        self.comp_row(fit.comp, comp).sub(sub)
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

    /// How good a comp is in the match that runs, or in general.
    fn tier<'b>(&'b self, at: usize, comp: &'b Comp) -> &'b str {
        let duo = self.engine.guide.duo(at);
        let duo = duo.filter(|_| self.engine.is_duo());
        duo.map_or(&comp.tier, |duo| duo.tier)
    }

    fn comp_row(&self, at: usize, comp: &Comp) -> Row {
        self.graded(at, comp, self.tier(at, comp))
    }

    fn graded(&self, at: usize, comp: &Comp, tier: &str) -> Row {
        let mut row = Row::new(&*comp.name)
            .sub(tempo(comp))
            .action(Action::Comp(Some(at)));
        let main = comp
            .carry
            .or_else(|| comp.board.first().map(|spot| spot.champion));
        if let Some(main) = main {
            row = row.lead(self.champion(main));
        }
        let marks = self.traits(comp).into_iter().map(|(mark, _)| mark);
        row = row.marks(marks.take(MARKS).collect());
        if self.engine.chosen() == Some(at) {
            row = row.trail(Trail::Check);
        }
        if !tier.is_empty() {
            row = row.trail(Trail::Tier(tier.to_owned()));
        }
        row.trail(Trail::Pin(self.is_pinned(comp), at))
    }

    /// What a comp plays: signs with the numbers, and the names of the traits.
    fn traits(&self, comp: &Comp) -> Vec<(Mark, &str)> {
        let names = &self.engine.names;
        let played = board::played(comp, names).into_iter();
        let marks = played.map(|one| {
            let known = names.trait_ids().find(|id| **id == one.id);
            let mark = Mark {
                icon: names.trait_icon(&one.id).to_owned(),
                text: one.count.to_string(),
                color: look_color(one.look),
            };
            (mark, known.map_or("", |id| names.trait_name(id)))
        });
        marks.collect()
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
                    .lead(self.champion(one.champion));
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
                let damage = one
                    .damage
                    .map(|damage| format!(" \u{b7} {}", damage.name()));
                let comp = one.comp.and_then(|at| engine.guide.comps.get(at));
                let comp = comp.map(|comp| format!("\n{}", comp.name));
                let (damage, comp) = (damage.unwrap_or_default(), comp.unwrap_or_default());
                let board = one.units.iter().take(PORTRAITS).map(|(at, stars)| {
                    let (text, color) = match stars {
                        0 | 1 => (String::new(), WHITE),
                        2 => ("\u{2605}\u{2605}".into(), WHITE),
                        _ => ("\u{2605}\u{2605}\u{2605}".into(), YELLOW),
                    };
                    self.portrait(*at, text, color)
                });
                let trick = self.trick_of(&one.name).map(|at| self.trick(at));
                let row = Row::new(&*one.name)
                    .lead(one.carry.map_or(Lead::None, |at| self.champion(at)))
                    .sub(format!("HP {}{damage}{shared}{comp}", one.hp))
                    .portraits(board.collect())
                    .marks(trick.into_iter().collect())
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
                let row = Row::new(tr("Taken by others")).sub(taken.join(", "));
                body.row(&mut card, &row);
            }
        }
        body.close_card(card);
    }

    // ----------------------------------------------------------------- lobby

    /// Marks somebody who plays one champion again and again.
    fn trick(&self, champion: usize) -> Mark {
        Mark {
            icon: self.engine.names.champions[champion].id.clone(),
            text: tr("One-trick").into(),
            color: ORANGE,
        }
    }

    /// What a rival always plays, when the lobby is known. Two players with the
    /// same name cannot be told apart.
    fn trick_of(&self, name: &str) -> Option<usize> {
        let mut same = self.engine.lobby.iter().filter(|one| one.id.name == name);
        let guest = same.next()?;
        if same.next().is_some() {
            return None;
        }
        guest.profile.as_ref()?.as_ref()?.one_trick()
    }

    /// Who else plays, in one line.
    fn table(&self, body: &mut Part) {
        let engine = self.engine;
        if !engine.settings.lobby || !engine.has_rivals() {
            return;
        }
        if engine.region().is_none() {
            body.card(&[Row::new(tr("Lobby"))
                .sub(tr("Choose your region"))
                .lead(Lead::Sign(sign::PEOPLE, ORANGE))
                .opens(Screen::Regions)]);
            return;
        }
        if engine.lobby.is_empty() {
            return;
        }
        let known = || {
            let all = engine.lobby.iter();
            all.filter_map(|guest| guest.profile.as_ref()?.as_ref())
        };
        let tricks: Vec<usize> = known().filter_map(Profile::one_trick).collect();
        let carry = engine.comp().and_then(|comp| comp.carry);
        let same = known().filter(|one| carry.is_some_and(|carry| one.likes(carry)));
        let same = same.count();
        let mut parts = Vec::new();
        if engine.lobby.iter().any(|guest| guest.profile.is_none()) {
            parts.push(tr("Checking").to_owned());
        }
        if same > 0 {
            parts.push(fill("want your carry: {count}", &[("count", &same)]));
        }
        if !tricks.is_empty() {
            let count = tricks.len();
            parts.push(fill("one-tricks: {count}", &[("count", &count)]));
        }
        let tricks = tricks.into_iter().take(PORTRAITS);
        let tricks = tricks.map(|at| self.portrait(at, String::new(), WHITE));
        if parts.is_empty() {
            parts.push(tr("Nobody stands out").to_owned());
        }
        body.card(&[Row::new(tr("Lobby"))
            .sub(first_up(&parts.join(", ")))
            .portraits(tricks.collect())
            .lead(Lead::Sign(
                sign::PEOPLE,
                if same > 0 { ORANGE } else { BLUE },
            ))
            .opens(Screen::Lobby)]);
    }

    /// Champions of the chosen comp that somebody often plays.
    fn wants(&self, profile: &Profile) -> Vec<usize> {
        let comp = self.engine.comp();
        let mut all = comp.map(Comp::champions).unwrap_or_default();
        all.retain(|at| profile.likes(*at));
        all.sort_by_key(|at| std::cmp::Reverse(self.engine.names.champions[*at].cost));
        all
    }

    fn lobby(&self, head: &mut Part, body: &mut Part) {
        head.bar(tr("Lobby"));
        let mut all: Vec<&Guest> = self.engine.lobby.iter().collect();
        // Those who take the most from the own comp first.
        all.sort_by_key(|guest| {
            let profile = guest.profile.as_ref().and_then(Option::as_ref);
            std::cmp::Reverse(profile.map(|profile| self.wants(profile).len()))
        });
        if all.is_empty() {
            let text = tr("Shows up at the start of a match with other players.");
            body.card(&[Row::new(text).color(SECOND)]);
        }
        let rows: Vec<Row> = all.into_iter().map(|guest| self.guest(guest)).collect();
        body.card(&rows);
        body.small(
            tr("Numbers in colour are places in the last matches, the newest first. From public profiles on tactics.tools, some of them are a few days old."),
            THIRD,
            Align::Center,
        );
    }

    fn guest(&self, guest: &Guest) -> Row {
        let row = Row::new(&*guest.id.name).lead(Lead::Sign(sign::PEOPLE, GREY));
        let profile = match &guest.profile {
            None => return row.sub(tr("Checking")),
            Some(None) => return row.sub(tr("No public profile")),
            Some(Some(profile)) => profile,
        };
        let mut lines = Vec::new();
        let rank = profile.rank.as_ref();
        let rank = rank.map(|(name, points)| format!("{name}, {points} LP"));
        let damage = profile.damage(&self.engine.names);
        let damage = damage.map(|damage| damage.name().to_owned());
        let first: Vec<String> = rank.into_iter().chain(damage).collect();
        if !first.is_empty() {
            lines.push(first.join(" \u{b7} "));
        }
        if let Some((games, place)) = profile.games {
            let place = format!("{place:.1}");
            lines.push(fill(
                "Average place {place} in {games} matches",
                &[("place", &place), ("games", &games)],
            ));
        }
        if profile.boards.is_empty() {
            lines.push(tr("No matches of this set yet").into());
            return row.sub(lines.join("\n"));
        }
        let carries = profile.carries();
        let trick = profile.one_trick();
        if let Some(at) = trick {
            let name = self.name(at);
            lines.push(match profile.place_with(at) {
                Some(place) => fill(
                    "One-trick: {name}, average place {place}",
                    &[("name", &name), ("place", &format!("{place:.1}"))],
                ),
                None => fill("One-trick: {name}", &[("name", &name)]),
            });
        }
        if let Some((comp, count)) = &guest.comp {
            let of = profile.boards.len();
            lines.push(fill(
                "{comp} in {count} of {of} matches",
                &[("comp", comp), ("count", count), ("of", &of)],
            ));
        }
        let wants = self.wants(profile);
        if !wants.is_empty() {
            let names: Vec<&str> = wants.iter().map(|at| self.name(*at)).collect();
            let names = names.join(", ");
            lines.push(fill("Often plays your {names}", &[("names", &names)]));
        }
        let row = match carries.first() {
            Some((at, _)) => Row::new(&*guest.id.name).lead(self.champion(*at)),
            None => row,
        };
        // Everybody who carried, with the number of matches.
        let played = carries.iter().take(PORTRAITS);
        let played = played.map(|(at, count)| self.portrait(*at, format!("{count}x"), WHITE));
        let places = profile.boards.iter().filter_map(|one| one.place);
        let places = places.take(MATCHES).map(|place| {
            let color = match place {
                1 => YELLOW,
                2..=4 => GREEN,
                _ => GREY,
            };
            Mark::plain(place.to_string(), color)
        });
        let trick = trick.map(|at| self.trick(at));
        row.sub(lines.join("\n"))
            .portraits(played.collect())
            .marks(trick.into_iter().chain(places).collect())
    }

    fn regions(&self, head: &mut Part, body: &mut Part) {
        head.bar(tr("Region"));
        let chosen = self.engine.settings.region;
        let row = |row: Row, at: Option<usize>| {
            let row = row.action(Action::Region(at));
            if at.map_or("", |at| REGIONS[at].slug) == chosen {
                row.trail(Trail::Check)
            } else {
                row
            }
        };
        let home = match self.engine.home {
            Some(region) => region.name.to_owned(),
            None => tr("Not found on this computer").into(),
        };
        body.card(&[row(Row::new(tr("As in the Riot Client")).sub(home), None)]);
        let rows = REGIONS.iter().enumerate();
        let rows = rows.map(|(at, region)| row(Row::new(region.name), Some(at)));
        body.card(&rows.collect::<Vec<_>>());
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
        body.heading(tr("Show in the game"));
        body.card(&[
            self.switch(tr("Plan on the board"), Switch::Plan),
            self.switch(tr("Augment and item grades"), Switch::Augments),
        ]);
        let risk = [
            tr(
                "What to buy, build and roll for, and who is ahead. Riot's rules do not allow this to other programs, so it is off until you switch it on.",
            ),
            tr(
                "For the lobby, the names of the other players go to tactics.tools, which has their public profiles. Nothing else about a match is ever sent.",
            ),
        ];
        body.heading_with(tr("At your own risk"), risk.join("\n\n"));
        body.card(&[
            self.switch(tr("Tips"), Switch::Advice),
            self.switch(tr("Rivals and chance"), Switch::Rivals),
            self.switch(tr("Who is in the lobby"), Switch::Lobby),
        ]);
        let key = match engine.settings.sell_key {
            Some(key) => char::from(key).to_string(),
            None => engine.game_key(),
        };
        let region = engine.region().map_or(tr("Choose"), |region| region.name);
        body.card(&[
            Row::new(tr("Key that sells"))
                .tip(key_note())
                .trail(Trail::Text(key))
                .opens(Screen::Keys),
            Row::new(tr("Region"))
                .trail(Trail::Text(region.to_owned()))
                .opens(Screen::Regions),
            self.switch(tr("Keep the comp after a match"), Switch::KeepComp),
        ]);
        let views = tr(
            "Full, Compact and Bar lie on the game. Wide is a window for a second monitor, with everything side by side.",
        );
        body.heading_with(tr("View"), views.to_owned());
        let views = [tr("Full"), tr("Compact"), tr("Bar"), tr("Wide")];
        let view = engine.settings.view();
        let views = views.into_iter().enumerate();
        let views = views.map(|(at, name)| (name, view == at, Action::View(at)));
        body.tabs(&views.collect::<Vec<_>>());
        body.heading(tr("Appearance"));
        let language = &LANGUAGES[place(engine.settings.language)];
        let shots = self.switch(tr("Visible in screenshots"), Switch::Shots);
        // In colour when something is wrong.
        let shots = if self.is_seen {
            shots.color(ORANGE).tip(tr(
                "Windows does not keep the panel out of screenshots on this computer. The program cannot read what lies under it.",
            ))
        } else {
            shots.tip(tr(
                "While screenshots show the panel, the program cannot read what lies under it.",
            ))
        };
        body.card(&[
            self.switch(tr("Transparency"), Switch::Transparency),
            self.switch(tr("Animations"), Switch::Animations),
            self.switch(tr("Transitions"), Switch::Transitions),
            Row::new(tr("Language"))
                .trail(Trail::Text(language.name.to_owned()))
                .opens(Screen::Languages),
            shots,
        ]);
        body.heading(tr("Updates"));
        self.update(body);
        body.card(&self.checks());
        body.card(&[Row::new(tr("Quit")).color(RED).action(Action::Quit)]);
        let key = if self.has_key {
            tr("F8 hides and shows everything.")
        } else {
            tr("Another program uses F8.")
        };
        body.small(key, THIRD, Align::Center);
    }

    /// How new the data and the program are, with a click to look again.
    fn checks(&self) -> Vec<Row> {
        let engine = self.engine;
        let check = |row: Row, look: Look, action: Action| match look {
            Look::Now => row,
            _ => row
                .trail(Trail::Value(tr("Check").into(), BLUE))
                .action(action),
        };
        let mut age = first_up(&looked(engine.lists()));
        for source in engine.silent() {
            let silent = fill(
                "No answer from {source}, its last comps stay",
                &[("source", &source)],
            );
            age += &format!("\n{silent}");
        }
        let lists = Row::new(tr("Comps and grades"))
            .lead(Lead::Sign(sign::STAR, ORANGE))
            .sub(age);
        let mut rows = vec![check(lists, engine.lists(), Action::CheckLists)];
        if let Some(patch) = &engine.patch {
            let mut row = Row::new(tr("Newest TFT patch"))
                .lead(Lead::Sign(sign::BOOK, PURPLE))
                .trail(Trail::Text(patch.to_string()));
            if engine.is_dated {
                row = row.sub(tr(
                    "Names and numbers in this program are from an older patch",
                ));
            }
            rows.push(row);
        }
        let license = tr("Free and open source, under the MIT license.");
        let program = Row::new(format!("TFT Live {}", env!("CARGO_PKG_VERSION")))
            .tip(format!("{license}\n\n{NOTICE}"))
            .lead(Lead::Sign(sign::ROLL, BLUE));
        rows.push(if engine.update.is_some() {
            program
        } else {
            let sub = match engine.version {
                Look::Done(_) => {
                    format!("{} \u{b7} {}", tr("Up to date"), looked(engine.version))
                }
                look => looked(look),
            };
            check(program.sub(sub), engine.version, Action::CheckVersion)
        });
        rows.push(self.switch(tr("Update by itself"), Switch::Updates));
        rows
    }

    fn comps(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar(tr("Comp"));
        let fits = &engine.view.fits;
        let tab = self
            .tab
            .unwrap_or(if fits.is_empty() { Tab::All } else { Tab::Fits });
        body.tabs(&[
            (tr("Fitting"), tab == Tab::Fits, Action::Tab(Tab::Fits)),
            (tr("All"), tab == Tab::All, Action::Tab(Tab::All)),
            ("Double Up", tab == Tab::Duo, Action::Tab(Tab::Duo)),
        ]);
        if tab == Tab::Fits && engine.live.playing && engine.has_encounters() {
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
            body.heading(match tab {
                Tab::Fits => tr("Fitting"),
                Tab::All => tr("All"),
                Tab::Duo => "Double Up",
            });
        }
        let rows: Vec<Row> = match tab {
            Tab::Fits => fits.iter().map(|fit| self.fitting(fit)).collect(),
            Tab::All => self.ranked(),
            Tab::Duo => {
                let known = self.duos().into_iter();
                let row = |(at, duo): (usize, &Duo)| {
                    let comp = &engine.guide.comps[at];
                    let sub = format!("{}\n{}", place_in_duo(duo), wins_in_duo(duo));
                    self.graded(at, comp, duo.tier).sub(sub)
                };
                known.map(row).collect()
            }
        };
        let text = match tab {
            Tab::Fits if !rows.is_empty() => None,
            Tab::Fits if !engine.settings.advice => Some(tr(
                "Switch on Tips in the settings to see what fits your champions.",
            )),
            Tab::Fits => Some(tr(
                "Comps that fit your champions show up here during a match.",
            )),
            Tab::All => {
                let mut all = engine.guide.comps.iter();
                let is_there = all.any(|comp| comp.source == ACADEMY);
                (!is_there).then(|| tr("The list is still on its way."))
            }
            Tab::Duo => rows.is_empty().then(|| tr("The list is still on its way.")),
        };
        if let Some(text) = text {
            body.card(&[Row::new(text).color(SECOND)]);
        }
        body.card(&rows);
        if tab == Tab::Duo {
            let source = format!("{}: {}", tr("Source"), duo::SITE);
            body.small(&source, THIRD, Align::Center);
        }
        if engine.comp().is_some() {
            body.card(&[self.without()]);
        }
    }

    /// Every comp once, the best first.
    fn ranked(&self) -> Vec<Row> {
        let comps = &self.engine.guide.comps;
        let mut all: Vec<usize> = (0..comps.len()).collect();
        all.retain(|at| self.is_listed(*at));
        all.sort_by_key(|at| guide::place_of(self.tier(*at, &comps[*at])));
        let rows = all.into_iter().map(|at| self.comp_row(at, &comps[at]));
        rows.collect()
    }

    /// Comps with numbers from Double Up, the best first and one of each kind.
    fn duos(&self) -> Vec<(usize, &Duo)> {
        let guide = &self.engine.guide;
        let all = 0..guide.comps.len();
        let mut all: Vec<_> = all.filter_map(|at| Some((at, guide.duo(at)?))).collect();
        all.sort_by(|(a, one), (b, other)| {
            let tiers = guide::place_of(one.tier).cmp(&guide::place_of(other.tier));
            let places = one.place.total_cmp(&other.place);
            let general = guide::place(&guide.comps[*a]).cmp(&guide::place(&guide.comps[*b]));
            tiers.then(places).then(general)
        });
        let mut leads = Vec::new();
        all.retain(|(at, _)| {
            let lead = guide.lead(*at);
            let is_new = !leads.contains(&lead);
            leads.push(lead);
            is_new
        });
        all
    }

    /// Variants of a comp share one place in a list, whoever wrote them. It
    /// belongs to the chosen one, or else to the best.
    fn is_listed(&self, at: usize) -> bool {
        let same = self.engine.guide.variants(at);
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
            self.comp_row(at, other).sub(sub)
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
                .lead(Lead::Item(one.item.clone()));
            match engine.guide.item_tier(&one.item) {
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
            let row = Row::new(effect_name(effect));
            let later = tr("In the comp");
            match source {
                Source::Item(id) => {
                    let have = tr("You have it");
                    let row = if self.needs_name(&id) {
                        row.sub(format!("{have}: {}", names.item(&id)))
                    } else {
                        row.sub(have)
                    };
                    row.trail(Trail::Items(vec![id])).trail(Trail::Check)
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

    /// Names of the items that have no picture yet. The others speak for
    /// themselves.
    fn without_icon(&self, items: &[String]) -> String {
        let missing: Vec<String> = with_icons(|icons| {
            let missing = items.iter().filter(|id| !icons.contains_key(*id));
            missing.map(|id| self.engine.names.item(id)).collect()
        });
        missing.join(", ")
    }

    /// The champion of each kit, and its items in pictures.
    fn kits(&self, kits: &[Kit]) -> Vec<Row> {
        let rows = kits.iter().map(|kit| {
            Row::new(self.name(kit.champion))
                .sub(self.without_icon(&kit.items))
                .lead(self.champion(kit.champion))
                .trail(Trail::Items(kit.items.clone()))
        });
        rows.collect()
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
        self.about(comp, body);
    }

    /// Who holds which items in the comp, the carry first.
    fn holders(&self, comp: &Comp) -> Vec<Kit> {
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
        best
    }

    /// What the first of them can hold instead.
    fn replacements(&self, comp: &Comp, best: &[Kit]) -> Vec<Kit> {
        let kits = best.iter().take(3).map(|kit| {
            let names = &self.engine.names;
            let mut items = items::replacements(names, Some(comp), kit.champion);
            items.truncate(REPLACEMENTS);
            Kit {
                champion: kit.champion,
                items,
            }
        });
        kits.filter(|kit| !kit.items.is_empty()).collect()
    }

    /// Everything that the guides tell about a comp.
    fn about(&self, comp: &Comp, body: &mut Part) {
        let engine = self.engine;
        let augments = |ids: &[String]| -> Vec<Row> {
            ids.iter()
                .filter_map(|id| Some(Row::new(engine.augments.name_of(id)?)))
                .collect()
        };
        let best = self.holders(comp);
        let instead = self.replacements(comp, &best);
        // An ordinary item stands with its champion below.
        let core = comp.core.iter().filter(|id| {
            let kind = engine.names.kind(id);
            matches!(kind, Some(Kind::Emblem | Kind::Artifact | Kind::Radiant))
        });
        let core = core.map(|id| Row::new(engine.names.item(id)).lead(Lead::Item(id.clone())));
        let traits = self.traits(comp).into_iter();
        let traits: Vec<Mark> = traits
            .map(|(mark, name)| Mark {
                text: format!("{} {name}", mark.text),
                ..mark
            })
            .collect();
        if !traits.is_empty() {
            body.heading(tr("Traits"));
            body.marks(&traits);
        }
        let duo = engine.chosen().and_then(|at| engine.guide.duo(at));
        if let Some(duo) = duo {
            body.heading("Double Up");
            body.card(&[Row::new(place_in_duo(duo))
                .sub(wins_in_duo(duo))
                .lead(Lead::Tier(duo.tier.into()))]);
        }
        self.variants(body);
        for (title, rows) in [
            (tr("The comp needs"), core.collect()),
            (tr("Stages"), lines(engine.guide.hints(comp))),
            (tr("Hints"), lines(&comp.tips)),
            (tr("Best items"), self.kits(&best)),
            (tr("Good replacements"), self.kits(&instead)),
            (tr("Good emblems"), self.emblems(comp)),
            (tr("Weaken the enemy"), self.against(comp)),
            (tr("Early game"), self.kits(&comp.early)),
            (tr("Late game"), self.late()),
        ] {
            section(body, title, &rows);
        }
        // The pictures need a single row, which is its own heading.
        if !comp.carousel.is_empty() {
            body.card(&[Row::new(tr("From the carousel"))
                .sub(self.without_icon(&comp.carousel))
                .trail(Trail::Items(comp.carousel.clone()))]);
        }
        section(body, tr("Best augments"), &augments(&comp.augments));
        section(body, tr("Good augments"), &augments(&comp.good_augments));
        // The early and the late game may be from another guide.
        let mut sources = vec![comp.source];
        let late = engine.late.as_ref();
        let late = late.map(|(from, _)| engine.guide.comps[*from].source);
        let early = (comp.source == guide::OWN && !comp.early.is_empty()).then_some(ACADEMY);
        for source in early.into_iter().chain(late) {
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        let sources = format!("{}: {}", tr("Source"), sources.join(", "));
        body.small(&sources, THIRD, Align::Center);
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
            let row = row.action(Action::Encounter(at));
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

    fn augments(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar(tr("Your augments"));
        body.height += 4.0;
        body.note(
            tr("The program takes the card that your pointer was on. Choose another one if it is wrong."),
            SECOND,
        );
        let taken = &engine.live.augments;
        let row = |at: &usize| {
            let row = Row::new(engine.augments.name(*at)).action(Action::Augment(*at));
            if taken.contains(at) {
                row.trail(Trail::Check)
            } else {
                row
            }
        };
        let others = engine.live.offered.iter();
        let others = others.filter(|at| !taken.contains(at));
        body.card(&taken.iter().chain(others).map(row).collect::<Vec<_>>());
    }

    fn keys(&self, head: &mut Part, body: &mut Part) {
        head.bar(tr("Key that sells"));
        let chosen = self.engine.settings.sell_key;
        let row = Row::new(tr("As in the game"))
            .sub(self.engine.game_key())
            .action(Action::SellKey(None));
        body.card(&[match chosen {
            Some(_) => row,
            None => row.trail(Trail::Check),
        }]);
        let keys: Vec<_> = KEYS
            .char_indices()
            .map(|(at, _)| (&KEYS[at..=at], Some(KEYS.as_bytes()[at])))
            .map(|(name, key)| (name, key == chosen, Action::SellKey(key)))
            .collect();
        body.chips(&keys);
        body.note(key_note(), THIRD);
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

    fn unlocks(&self, body: &mut Part) {
        let engine = self.engine;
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
                    .action(Action::Ask(at));
                if engine.settings.asked.contains(&one.id) {
                    row.trail(Trail::Check)
                } else {
                    row
                }
            })
            .collect();
        body.card(&rows);
    }

    /// Everything to look up, one tap away from each other.
    fn sheets(&self, head: &mut Part, body: &mut Part) {
        let sheets = &self.engine.guide.sheets;
        // The last two are no sheets from the data.
        let unlocks = sheets.len() + 1;
        let unlock = tr("How to unlock");
        head.bar(match sheets.get(self.sheet) {
            Some(sheet) => &sheet.title,
            None if self.sheet == unlocks => unlock,
            None => tr("Match history"),
        });
        let tabs = sheets.iter().map(|sheet| &*sheet.short);
        let tabs = tabs.chain([tr("History")]).enumerate();
        let tabs = [(unlocks, unlock)].into_iter().chain(tabs);
        let tabs: Vec<_> = tabs
            .map(|(at, name)| (name, at == self.sheet, Action::Sheet(at)))
            .collect();
        head.chips(&tabs);
        match sheets.get(self.sheet) {
            Some(sheet) if sheet.key == "odds" => self.odds(sheet, body),
            Some(sheet) => self.sheet(sheet, body),
            None if self.sheet == unlocks => self.unlocks(body),
            None => self.history(body),
        }
    }

    /// The numbers behind every reroll, with the player's level in the light.
    fn odds(&self, sheet: &Sheet, body: &mut Part) {
        let guide = &self.engine.guide;
        let note = |at: usize| sheet.lines.get(at).map_or("", |line| line);
        body.step_with(tr("Shop odds"), note(1));
        let mut card = body.open_card();
        body.prices(&mut card, tr("Level"));
        for level in 1_u8.. {
            let all: [Option<f32>; PRICES] =
                std::array::from_fn(|at| guide.odds(level, at as u8 + 1));
            if all.iter().all(Option::is_none) {
                break;
            }
            let all = all.map(|share| (share.unwrap_or(0.0) * 100.0).round() as u32);
            let lit = self.engine.live.level == Some(level);
            body.line(&mut card, &level.to_string(), all, "%", lit);
        }
        body.close_card(card);
        body.step_with(tr("Copies of each champion"), note(0));
        let mut card = body.open_card();
        body.prices(&mut card, tr("Cost"));
        let copies = std::array::from_fn(|at| guide.copies(at as u8 + 1));
        body.line(&mut card, tr("Copies"), copies, "", false);
        body.close_card(card);
    }

    fn sheet(&self, sheet: &Sheet, body: &mut Part) {
        let mut rows: Vec<Row> = Vec::new();
        let mut lines = sheet.lines.iter().zip(&sheet.marks).peekable();
        while let Some((line, marks)) = lines.next() {
            if let Some(tip) = line.strip_prefix(TIP) {
                let row = rows.pop().map(|row| row.tip(tip));
                rows.extend(row);
                continue;
            }
            match line.strip_prefix("# ") {
                // One with a picture has a single text, right after it.
                Some(heading) if !marks.is_empty() => {
                    let text = lines.next().map_or("", |(text, _)| text);
                    let row = Row::new(heading).sub(text);
                    rows.push(row.lead(self.picture(marks)));
                }
                Some(heading) => {
                    body.card(&rows);
                    rows.clear();
                    let tip = lines.next_if(|(line, _)| line.starts_with(TIP));
                    match tip.and_then(|(line, _)| line.strip_prefix(TIP)) {
                        Some(tip) => body.step_with(heading, tip),
                        None => body.step(heading),
                    }
                }
                None if marks.is_empty() => rows.push(Row::new(line).color(SECOND)),
                None => rows.push(self.reward(line, marks)),
            }
        }
        body.card(&rows);
    }

    /// "48%: 2 gold" has a chance, which goes to the right.
    fn reward(&self, line: &str, marks: &[String]) -> Row {
        let (share, text) = split_share(line);
        let row = Row::new(first_up(text)).lead(self.picture(marks));
        // The first picture stands in front. Others only when they are known.
        let more = marks.iter().filter(|mark| self.is_item(mark));
        let more = more.skip(usize::from(marks.iter().any(|mark| self.is_item(mark))));
        let more: Vec<String> = more.take(MORE_PICTURES).cloned().collect();
        let row = if more.is_empty() {
            row
        } else {
            row.trail(Trail::Items(more))
        };
        match share {
            Some(share) => row.trail(Trail::Value(format!("{share}%"), share_color(share))),
            None => row,
        }
    }

    fn is_item(&self, mark: &str) -> bool {
        self.engine.names.by_id(mark).is_none() && is_id(mark)
    }

    /// The picture for a reward: of the first item or champion with a name, or
    /// else a sign for its kind.
    fn picture(&self, marks: &[String]) -> Lead {
        let named = marks.iter().find(|mark| is_id(mark));
        let Some(mark) = named.or(marks.first()) else {
            return Lead::None;
        };
        if let Some(champion) = self.engine.names.by_id(mark) {
            return self.champion(champion);
        }
        if is_id(mark) {
            return Lead::Item(mark.clone());
        }
        let (kind, count) = mark.split_once(':').unwrap_or((mark, ""));
        match kind {
            "champion" => match count.parse() {
                Ok(cost) => Lead::Cost(cost),
                Err(_) => Lead::Sign(sign::STAR, GREY),
            },
            "gold" => Lead::Coin(count.to_owned(), YELLOW),
            "xp" => Lead::Coin(count.to_owned(), BLUE),
            "reroll" => Lead::Sign(sign::ROLL, GREEN),
            "tactician" => Lead::Item("DA_TacticiansCrown".into()),
            "spatula_or_pan" => Lead::Item("DA_Component_Spatula".into()),
            "radiant" | "all_radiant" => Lead::Sign(sign::SUN, ORANGE),
            "artifact" | "artifact_anvil" => Lead::Sign(sign::BOX, RED),
            "item" | "item_anvil" => Lead::Sign(sign::BOX, BLUE),
            "unlock" => Lead::Sign(sign::UNLOCK, PURPLE),
            "emblem" => Lead::Sign(sign::STAR, PURPLE),
            _ => Lead::Sign(sign::BOX, GREY),
        }
    }

    fn history(&self, body: &mut Part) {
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
            body.card(&[Row::new(text).color(SECOND)]);
        }
        body.card(&rows);
    }
}

/// Never a plain 0%, because these are only told when there is a chance.
fn percent(share: f32) -> String {
    match (share * 100.0).round() as u32 {
        0 => tr("under 1%").into(),
        100 if share < 1.0 => "99%".into(),
        percent => format!("{percent}%"),
    }
}

/// Whether it is the game's own name of an item or a champion.
pub fn is_id(mark: &str) -> bool {
    mark.starts_with("DA_") || mark.starts_with("TFT_")
}

/// "48%: 2 gold" has a chance in front.
fn split_share(line: &str) -> (Option<u32>, &str) {
    let split = line.split_once("%: ");
    let split = split.and_then(|(share, text)| Some((share.parse().ok()?, text)));
    split.map_or((None, line), |(share, text)| (Some(share), text))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::{
        client::RiotId,
        duo::Team,
        lang::choose,
        stats::Past,
        ui::{COLUMNS, PILL, SLIM, WIDE, WIDTH},
    };

    #[test]
    fn a_chance_is_never_told_as_nothing() {
        let texts = [0.002, 0.004, 0.02, 0.994, 0.999, 1.0].map(percent);
        assert_eq!(texts, ["under 1%", "under 1%", "2%", "99%", "99%", "100%"]);
    }

    #[test]
    fn rewards_have_a_chance_and_a_picture() {
        assert_eq!(
            split_share("3%: 2 gold + Reforger"),
            (Some(3), "2 gold + Reforger")
        );
        assert_eq!(split_share("Up to 3%: rare"), (None, "Up to 3%: rare"));
        let engine = Engine::new(|| {});
        let knob = |_, _| 0.0;
        let pages = pages(&engine, Screen::Sheets, 0, &knob);
        let marks = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();
        let coin = Lead::Coin("6".into(), YELLOW);
        assert_eq!(pages.picture(&marks(&["gold:6"])), coin);
        assert_eq!(
            pages.picture(&marks(&["champion:4", "gold:6"])),
            Lead::Cost(4)
        );
        // Something with a name of its own says more than gold.
        let reforger = Lead::Item("DA_Reforger".into());
        assert_eq!(pages.picture(&marks(&["gold:2", "DA_Reforger"])), reforger);
        let qiyana = pages.picture(&marks(&["DA_Qiyana19"]));
        assert!(matches!(qiyana, Lead::Champion { cost: 2, .. }));
        // Every kind of reward has a sign of its own.
        for sheet in &engine.guide.sheets {
            for mark in sheet.marks.iter().flatten() {
                let plain = pages.picture(std::slice::from_ref(mark));
                assert_ne!(plain, Lead::None);
                let known = ["component", "component_anvil"].contains(&&**mark);
                assert!(known || plain != Lead::Sign(sign::BOX, GREY), "{mark}");
            }
        }
    }

    fn pages<'a>(
        engine: &'a Engine,
        screen: Screen,
        sheet: usize,
        knob: &'a dyn Fn(Switch, bool) -> f32,
    ) -> Pages<'a> {
        Pages {
            engine,
            screen,
            tab: None,
            sheet,
            has_key: true,
            is_seen: true,
            knob,
        }
    }

    #[test]
    fn every_screen_can_be_drawn() {
        let mut engine = Engine::new(|| {});
        let comp = Some(engine.guide.comps[0].key());
        engine.change(|settings| settings.comp = comp);
        // A match with everything on it that takes a row.
        engine.live.playing = true;
        (engine.settings.advice, engine.settings.rivals) = (true, true);
        let artifact = engine.names.wearable().find(|id| id.contains("Artifact"));
        let parts = engine.names.recipes.values().flatten();
        let held = parts.chain(artifact).map(|id| (id.clone(), 2));
        engine.live.items = Some(held.collect());
        engine.live.offered = (0..9).collect();
        engine.live.augments = vec![2, 5];
        let chosen = engine.comp().unwrap().champions();
        let who = |at: &usize| [engine.names.champions[*at].id.clone()];
        let team = json!({
            "who": chosen.iter().map(who).collect::<Vec<_>>(),
            "place": 2.1, "wins": 33.3, "picks": 4.5,
        });
        let team = Team::parse(&team, &engine.names).unwrap();
        engine.guide.set_teams(vec![team]);
        assert!(engine.guide.duo(engine.chosen().unwrap()).is_some());
        engine.settings.lobby = true;
        let profile = Profile {
            rank: Some(("Grandmaster".into(), 1200)),
            games: Some((321, 3.9)),
            boards: vec![
                Past {
                    champions: chosen.clone(),
                    carry: chosen.first().copied(),
                    place: Some(3),
                };
                9
            ],
        };
        let guest = |name: &str, profile| Guest {
            id: RiotId {
                name: name.into(),
                tag: "TEST".into(),
            },
            profile,
            comp: Some(("Some Comp".into(), 7)),
        };
        engine.lobby = vec![
            guest("One", Some(Some(profile))),
            guest("Two", Some(Some(Profile::default()))),
            guest("Three", Some(None)),
            guest("Four", None),
        ];
        engine.set_encounter(Some(0));
        assert!(!engine.view.items.builds.is_empty());
        let threat = |copies| Threat {
            name: "A player with a long name".into(),
            champion: chosen[0],
            copies,
            stops: 2,
        };
        engine.view.threats = vec![threat(9), threat(4)];
        engine.view.chase = Some(Chase {
            champion: chosen[0],
            need: 2,
            others: 1,
            of: 10,
            is_open: true,
            chance: 0.34,
        });
        let knob = |_, on| f32::from(u8::from(on));
        let screens = [
            Screen::Main,
            Screen::Settings,
            Screen::Comps,
            Screen::Guide,
            Screen::Encounters,
            Screen::Augments,
            Screen::Languages,
            Screen::Keys,
            Screen::Lobby,
            Screen::Regions,
        ];
        let sheets = (0..=engine.guide.sheets.len() + 1).map(|at| (Screen::Sheets, at));
        let screens: Vec<_> = screens
            .map(|one| (one, 0))
            .into_iter()
            .chain(sheets)
            .collect();
        let all = LANGUAGES.iter();
        let all = all.flat_map(|one| screens.iter().map(move |at| (*at, one)));
        let mut heights = Vec::new();
        for ((screen, sheet), language) in all.clone() {
            choose(language.code);
            let scene = pages(&engine, screen, sheet, &knob).build();
            assert!(scene.head.height > 40.0 && scene.body.height > 40.0);
            for zone in scene.head.zones.iter().chain(&scene.body.zones) {
                assert!(zone.at.x >= 0.0 && zone.at.x + zone.at.w <= WIDTH);
                assert!(
                    zone.at.w > 10.0 && zone.at.h > 10.0,
                    "{screen:?} {}",
                    language.name
                );
            }
            heights.push(scene.body.height);
        }
        // The narrow views have room for every language as well.
        for (at, language) in LANGUAGES.iter().flat_map(|one| [(1, one), (2, one)]) {
            choose(language.code);
            engine.settings.set_view(at);
            let scene = pages(&engine, Screen::Main, 0, &knob).build();
            for zone in scene.head.zones.iter().chain(&scene.body.zones) {
                assert!(zone.at.x >= 0.0 && zone.at.x + zone.at.w <= scene.width);
            }
            if at == 1 {
                assert_eq!(scene.width, SLIM);
                assert!(scene.head.height + scene.body.height < 420.0);
            } else {
                assert!(scene.head.height == PILL && scene.width < WIDTH + 100.0);
            }
        }
        // The wide window has the same in columns, and is lower for that.
        let comp = engine.chosen();
        let sides = |engine: &Engine, screen, sheet| {
            let scene = pages(engine, screen, sheet, &knob).build();
            assert_eq!((scene.width, scene.head.width()), (WIDE, WIDE));
            for zone in &scene.body.zones {
                let column = (zone.at.x / (WIDE / COLUMNS as f32)).floor();
                let end = (zone.at.x + zone.at.w) / (WIDE / COLUMNS as f32);
                assert!(end <= column + 1.05, "{screen:?} {zone:?}");
            }
            scene.body.height
        };
        engine.settings.set_view(3);
        for (((screen, sheet), language), usual) in all.zip(heights) {
            choose(language.code);
            let wide = sides(&engine, screen, sheet);
            assert!(wide <= usual + 0.1 || screen == Screen::Main, "{screen:?}");
        }
        engine.live.playing = false;
        assert!(sides(&engine, Screen::Main, 0) > 300.0);
        engine.change(|settings| settings.comp = None);
        assert!(sides(&engine, Screen::Main, 0) > 300.0);
        let comp = comp.map(|at| engine.guide.comps[at].key());
        engine.change(|settings| settings.comp = comp);
        engine.live.playing = true;
        engine.settings.set_view(0);
        choose(LANGUAGES[0].code);
        // Comps for Double Up have a list of their own.
        let mut duo = pages(&engine, Screen::Comps, 0, &knob);
        duo.tab = Some(Tab::Duo);
        assert_eq!(duo.duos().len(), 1);
        assert!(duo.build().body.height > 100.0);
        // The first board of the guide, until the match is not young any more.
        let height = |engine: &Engine| pages(engine, Screen::Main, 0, &knob).build().body.height;
        engine.live.level = Some(4);
        let at = engine.chosen().unwrap();
        engine.guide.comps[at].early.clear();
        let without = height(&engine);
        engine.guide.comps[at].early = engine.guide.comps[at].board[..4]
            .iter()
            .map(|spot| Kit {
                champion: spot.champion,
                items: spot.items.clone(),
            })
            .collect();
        assert!(height(&engine) > without + 60.0);
        engine.live.level = Some(8);
        let late = height(&engine);
        engine.guide.comps[at].early.clear();
        assert!((height(&engine) - late).abs() < 0.1);
    }
}
