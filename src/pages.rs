//! What the screens of the panel show.

use crate::{
    advice::Why,
    coach::{self, Money},
    guide::{ACADEMY, Comp, Kit, OWN},
    lang::tr,
    live::{Engine, mode, phase_name},
    paint::{Align, Font},
    settings::Switch,
    ui::{
        Action, BLUE, Face, GREEN, GREY, Lead, Number, ORANGE, PURPLE, Part, Pill, RED, Row,
        SECOND, Scene, Screen, THIRD, Tab, Trail, WHITE, WIDTH, YELLOW, chance_color, sign,
    },
};

/// The shop itself is marked as well, so a few rows are enough.
const BUYS: usize = 3;

pub struct Pages<'a> {
    pub engine: &'a Engine,
    pub screen: Screen,
    /// None picks the most useful one.
    pub tab: Option<Tab>,
    /// Another program may already use the key that hides everything.
    pub has_key: bool,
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
    tr(format!("{amount} gold"), format!("{amount} zł"))
}

fn have_of(fit: &coach::Fit) -> String {
    let (have, of) = (fit.have, fit.of);
    tr(
        format!("You have {have} of {of}"),
        format!("Masz {have} z {of}"),
    )
}

fn first_up(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn tempo(comp: &Comp) -> &'static str {
    match comp.tempo.as_deref() {
        Some("reroll1") => tr("Reroll of 1-costs", "Reroll postaci za 1"),
        Some("reroll2") => tr("Reroll of 2-costs", "Reroll postaci za 2"),
        Some("reroll3") => tr("Reroll of 3-costs", "Reroll postaci za 3"),
        Some("fast") => tr("Fast level 8", "Szybki 8. poziom"),
        _ => tr("Flexible", "Sytuacyjna"),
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
                tr("No match", "Poza meczem")
            } else {
                tr("Waiting for TFT", "Czekam na TFT")
            };
            pill.text(text, Font::Strong, WHITE);
            return pill.finish();
        }
        let round = number(live.round).unwrap_or_else(|| tr("Match", "Mecz").into());
        pill.text(&round, Font::Title, WHITE);
        if let Some(gold) = live.gold {
            pill.text(&gold.to_string(), Font::Title, YELLOW);
        }
        if let Some(level) = live.level {
            pill.text(
                &tr(format!("Lvl {level}"), format!("Poz. {level}")),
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
            let round = number(live.round).unwrap_or_else(|| tr("Match", "Mecz").into());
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
            if engine.settings.advice {
                self.now(body);
            }
            self.plan(body);
            self.locked(body);
            self.chance(body);
            if engine.settings.readings {
                self.readings(body);
            }
        } else {
            let sub = if live.open {
                tr("TFT is open, no match", "TFT włączone, poza meczem")
            } else {
                tr("Waiting for TFT", "Czekam na TFT")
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
        }
        if let Some(problem) = &engine.problem {
            body.note(&first_up(problem), ORANGE);
        }
    }

    /// The chosen comp, or where to choose one.
    fn chosen(&self) -> Row {
        let Some(comp) = self.engine.comp() else {
            return Row::new(tr("Choose a comp", "Wybierz kompozycję"))
                .color(BLUE)
                .opens(Screen::Comps);
        };
        let sub = match self.have(comp) {
            Some((have, of)) if self.engine.live.playing => tr(
                format!("You have {have} of {of} champions"),
                format!("Masz {have} z {of} postaci"),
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
            Row::new(tr("Copied", "Skopiowane"))
                .sub(tr(
                    "Paste it in the game's Team Planner",
                    "Wklej w Team Plannerze w grze",
                ))
                .lead(Lead::Sign(sign::CHECK, GREEN))
        } else {
            Row::new(tr(
                "Copy the Team Planner code",
                "Kopiuj kod do Team Plannera",
            ))
            .sub(tr(
                "The game then marks these champions in the shop",
                "Gra podświetli wtedy te postacie w sklepie",
            ))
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
            .and_then(|level| self.engine.names.xp.get(usize::from(level).checked_sub(1)?));
        body.numbers([
            Number {
                name: tr("Gold", "Złoto"),
                value: number(live.gold),
                color: YELLOW,
                of: None,
            },
            Number {
                name: tr("Level", "Poziom"),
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

    /// What to do now, the most urgent first.
    fn now(&self, body: &mut Part) {
        let (engine, view) = (self.engine, &self.engine.view);
        let mut rows = Vec::new();
        if let Some((name, reward)) = &view.hand {
            rows.push(
                Row::new(tr(
                    "Keep this shop until combat",
                    "Zostaw ten sklep do walki",
                ))
                .sub(tr(
                    format!("{name}. Reward: {reward}"),
                    format!("{name}. Nagroda: {reward}"),
                ))
                .lead(Lead::Sign(sign::STAR, PURPLE))
                .wrap(),
            );
        }
        for buy in view.buy.iter().filter(|buy| buy.affordable).take(BUYS) {
            let cost = engine.names.champions[buy.champion].cost;
            let reason = match buy.why {
                Why::Copy => tr("another copy", "kolejna kopia").into(),
                why => engine.reason(why),
            };
            rows.push(
                Row::new(self.name(buy.champion))
                    .sub(format!("{} \u{b7} {reason}", tr("Buy", "Kup")))
                    .lead(self.champion(buy.champion))
                    .trail(Trail::Value(gold(cost), WHITE)),
            );
        }
        if let Some((level, price)) = view.level {
            let sub = match engine.live.gold {
                Some(have) if have < price => tr(
                    format!("{} gold missing", price - have),
                    format!("Brakuje {} zł", price - have),
                ),
                _ => tr("As planned", "Według planu").into(),
            };
            rows.push(
                Row::new(tr(
                    format!("Go to level {level}"),
                    format!("Wbij {level}. poziom"),
                ))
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
                spend,
                keep,
                level,
            }) => {
                if let Some((price, chance)) = level {
                    rows.push(
                        Row::new(tr(
                            "Level up first, then roll",
                            "Najpierw poziom, potem roll",
                        ))
                        .sub(tr(
                            format!("The chance grows to {chance}%"),
                            format!("Szansa rośnie do {chance}%"),
                        ))
                        .lead(Lead::Sign(sign::LEVEL, BLUE))
                        .trail(Trail::Value(gold(price), WHITE)),
                    );
                }
                let keep = match keep {
                    0 => String::new(),
                    keep => tr(format!(", keep {keep} gold"), format!(", zostaw {keep} zł")),
                };
                rows.push(
                    Row::new(format!(
                        "{}: {} {}",
                        tr("Roll", "Rolluj"),
                        self.name(*champion),
                        stars(*goal)
                    ))
                    .sub(tr(
                        format!("Chance about {chance}%{keep}"),
                        format!("Szansa ok. {chance}%{keep}"),
                    ))
                    .lead(Lead::Sign(sign::ROLL, GREEN))
                    .trail(Trail::Value(gold(spend), WHITE)),
                );
            }
            Some(Money::Save(missing)) => rows.push(
                Row::new(tr("Save gold", "Oszczędzaj"))
                    .sub(tr(
                        format!("{missing} gold to full interest"),
                        format!("{missing} zł do pełnych odsetek"),
                    ))
                    .lead(Lead::Sign(sign::SAVE, ORANGE)),
            ),
            None => {}
        }
        for one in &view.items.builds {
            let what = if one.ready {
                tr("Put on", "Załóż")
            } else {
                tr("Build", "Zbuduj")
            };
            let who = self.name(one.champion);
            let sub = if one.instead {
                format!("{who} \u{b7} {}", tr("replacement", "zamiennik"))
            } else {
                tr(format!("For {who}"), format!("Dla: {who}"))
            };
            rows.push(
                Row::new(format!("{what} {}", engine.names.item(&one.item)))
                    .sub(sub)
                    .lead(Lead::Item(one.item.clone())),
            );
        }
        if !view.items.next.is_empty() {
            rows.push(
                Row::new(tr("Components to look for", "Szukaj komponentów"))
                    .trail(Trail::Items(view.items.next.clone())),
            );
        }
        if rows.is_empty() {
            rows.push(Row::new(tr("Nothing urgent", "Nic pilnego")).color(SECOND));
        }
        body.heading(tr("Now", "Teraz"));
        body.card(&rows);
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
            body.note(
                tr(
                    "Code copied. Paste it in the Team Planner.",
                    "Kod skopiowany. Wklej go w Team Plannerze.",
                ),
                GREEN,
            );
        }
    }

    fn fitting(&self, fit: &coach::Fit) -> Row {
        let comp = &self.engine.guide.comps[fit.comp];
        self.comp_row(fit.comp, comp).sub(have_of(fit))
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
        if comp.tier.is_empty() {
            row
        } else {
            row.trail(Trail::Tier(comp.tier.clone()))
        }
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
                    Some(level) => row.trail(Trail::Text(tr(
                        format!("Lvl {level}"),
                        format!("Poz. {level}"),
                    ))),
                    None => row,
                }
            })
            .collect();
        if !rows.is_empty() {
            body.heading(tr("Unlock", "Odblokuj"));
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
        let row = Row::new(tr("Chance to win", "Szansa na wygraną"))
            .trail(Trail::Large(format!("{mean}%"), chance_color(mean)))
            .trail(Trail::Sign(if open { sign::UP } else { sign::DOWN }))
            .action(Action::EveryRival);
        body.range(&mut card, &row, worst, mean, best);
        if open {
            for one in &view.rivals {
                let shared = match one.shared {
                    0 => String::new(),
                    count => tr(
                        format!(" \u{b7} shared champions: {count}"),
                        format!(" \u{b7} wspólne postacie: {count}"),
                    ),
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
                let row = Row::new(tr("Taken by others", "Zajęte przez rywali"))
                    .sub(taken.join(", "))
                    .wrap();
                body.row(&mut card, &row);
            }
        }
        body.close_card(card);
    }

    /// What was read, as it is.
    fn readings(&self, body: &mut Part) {
        let engine = self.engine;
        let mut rows = Vec::new();
        let shop = engine.shop_names();
        if !shop.is_empty() {
            rows.push(Row::new(tr("Shop", "Sklep")).sub(shop.join(", ")).wrap());
        }
        let board = engine.live.own.iter().flat_map(|own| &own.units);
        rows.extend(board.map(|unit| {
            let name = engine.names.champion(&unit.id);
            Row::new(format!("{name} {}", stars(unit.stars)))
                .trail(Trail::Items(unit.items.clone()))
        }));
        if !rows.is_empty() {
            body.heading(tr(
                "Readings and the board of the last fight",
                "Odczyty i plansza z ostatniej walki",
            ));
            body.card(&rows);
        }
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
        head.bar(tr("Settings", "Ustawienia"));
        let comp = engine.comp().map_or(tr("None", "Brak"), |comp| &comp.name);
        let asked = engine.settings.asked.len();
        body.card(&[
            Row::new(tr("Comp", "Kompozycja"))
                .lead(Lead::Sign(sign::STAR, ORANGE))
                .trail(Trail::Text(comp.to_owned()))
                .opens(Screen::Comps),
            Row::new(tr("How to unlock a champion", "Jak odblokować postać"))
                .lead(Lead::Sign(sign::UNLOCK, PURPLE))
                .trail(Trail::Text(match asked {
                    0 => String::new(),
                    count => count.to_string(),
                }))
                .opens(Screen::Unlocks),
            Row::new(tr("Cheat sheets", "Ściąga"))
                .lead(Lead::Sign(sign::BOOK, BLUE))
                .opens(Screen::Sheets),
        ]);
        body.heading(tr("Show in the game", "Pokazuj w grze"));
        body.card(&[
            self.switch(tr("Plan on the board", "Plan na planszy"), Switch::Plan),
            self.switch(tr("Tips", "Podpowiedzi"), Switch::Advice),
            self.switch(tr("Augment grades", "Oceny augmentów"), Switch::Augments),
            self.switch(tr("Rivals and chance", "Rywale i szansa"), Switch::Rivals),
        ]);
        body.heading(tr("Appearance", "Wygląd"));
        let sizes = tr(["Small", "Medium", "Large"], ["Mały", "Średni", "Duży"]);
        let sizes = sizes.into_iter().enumerate();
        let sizes = sizes.map(|(at, name)| (name, engine.settings.size == at, Action::Size(at)));
        body.card(&[
            self.switch(tr("Transparency", "Przezroczystość"), Switch::Transparency),
            self.switch(tr("Animations", "Animacje"), Switch::Animations),
            self.switch(
                tr("Transitions", "Przejścia między ekranami"),
                Switch::Transitions,
            ),
            Row::new(tr("Size", "Rozmiar")).trail(Trail::Choice(sizes.collect())),
            Row::new(tr("Language", "Język")).trail(Trail::Choice(vec![
                ("English", !engine.settings.polish, Action::Polish(false)),
                ("Polski", engine.settings.polish, Action::Polish(true)),
            ])),
        ]);
        body.heading(tr("For testing", "Do testów"));
        body.card(&[
            self.switch(
                tr("Visible in screenshots", "Widoczne na zrzutach"),
                Switch::Shots,
            ),
            self.switch(tr("Show readings", "Pokaż odczyty"), Switch::Readings),
        ]);
        body.note(
            tr(
                "While screenshots show the panel, the program cannot read what lies under it.",
                "Gdy okienko widać na zrzutach, program nie czyta tego, co pod nim leży.",
            ),
            THIRD,
        );
        body.card(&[Row::new(tr("Quit", "Zakończ program"))
            .color(RED)
            .action(Action::Quit)]);
        let key = if self.has_key {
            tr(
                "F8 hides and shows everything.",
                "F8 chowa i pokazuje wszystko.",
            )
        } else {
            tr(
                "Another program uses F8.",
                "F8 jest zajęty przez inny program.",
            )
        };
        let about = format!(
            "{key}\nTFT Live {} \u{b7} {}",
            env!("CARGO_PKG_VERSION"),
            engine.cost
        );
        body.small(&about, THIRD, Align::Center);
    }

    fn comps(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar(tr("Comp", "Kompozycja"));
        let fits = &engine.view.fits;
        let tab = self
            .tab
            .unwrap_or(if fits.is_empty() { Tab::Own } else { Tab::Fits });
        body.tabs(&[
            (
                tr("Fitting", "Pasujące"),
                tab == Tab::Fits,
                Action::Tab(Tab::Fits),
            ),
            (OWN, tab == Tab::Own, Action::Tab(Tab::Own)),
            (ACADEMY, tab == Tab::Academy, Action::Tab(Tab::Academy)),
        ]);
        let of = |source: &str| -> Vec<Row> {
            let all = engine.guide.comps.iter().enumerate();
            let all = all.filter(|(_, comp)| comp.source == source);
            all.map(|(at, comp)| self.comp_row(at, comp)).collect()
        };
        let rows = match tab {
            Tab::Fits => fits.iter().map(|fit| self.fitting(fit)).collect(),
            Tab::Own => of(OWN),
            Tab::Academy => of(ACADEMY),
        };
        if rows.is_empty() {
            let text = match tab {
                Tab::Fits => tr(
                    "Comps that fit your champions show up here during a match.",
                    "Tu pojawią się kompozycje pasujące do Twoich postaci w meczu.",
                ),
                _ => tr(
                    "The list is still on its way.",
                    "Lista jeszcze się pobiera.",
                ),
            };
            body.card(&[Row::new(text).color(SECOND).wrap()]);
        }
        body.card(&rows);
        if engine.comp().is_some() {
            body.card(&[Row::new(tr("Play without a comp", "Graj bez kompozycji"))
                .action(Action::Comp(None))]);
        }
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
            head.bar(tr("Comp", "Kompozycja"));
            body.card(&[self.chosen()]);
            return;
        };
        head.bar(&comp.name);
        body.card(&[
            self.copy(),
            Row::new(tr("Change the comp", "Zmień kompozycję"))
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
                items: coach::replacements(&engine.names, Some(comp), kit.champion),
            })
            .filter(|kit| !kit.items.is_empty())
            .collect();
        let carousel = comp
            .carousel
            .iter()
            .map(|id| Row::new(engine.names.item(id)).lead(Lead::Item(id.clone())));
        let parts = [
            (tr("Stages", "Etapy"), text(engine.guide.hints(comp))),
            (tr("Hints", "Wskazówki"), text(&comp.tips)),
            (tr("Best items", "Najlepsze itemy"), kits(&best)),
            (
                tr("Good replacements", "Zamienniki, gdy nie siądą"),
                kits(&instead),
            ),
            (tr("Early game", "Na start"), kits(&comp.early)),
            (tr("From the carousel", "Z karuzeli"), carousel.collect()),
            (
                tr("Best augments", "Najlepsze augmenty"),
                augments(&comp.augments),
            ),
            (
                tr("Good augments", "Dobre augmenty"),
                augments(&comp.good_augments),
            ),
        ];
        for (title, rows) in parts {
            if !rows.is_empty() {
                body.heading(title);
                body.card(&rows);
            }
        }
        body.small(
            &format!("{}: {}", tr("Source", "Źródło"), comp.source),
            THIRD,
            Align::Center,
        );
    }

    fn unlocks(&self, head: &mut Part, body: &mut Part) {
        let engine = self.engine;
        head.bar(tr("How to unlock", "Jak odblokować"));
        body.height += 4.0;
        body.note(
            tr(
                "Choose a champion to see your progress during a match.",
                "Zaznacz postać, a w meczu zobaczysz swój postęp.",
            ),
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
                    .map(|level| tr(format!("Level {level}. "), format!("{level}. poziom. ")));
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
        head.bar(tr("Cheat sheets", "Ściąga"));
        let mut rows = Vec::new();
        if engine.comp().is_some() {
            rows.push(
                Row::new(tr("Guide of the comp", "Poradnik kompozycji"))
                    .lead(Lead::Sign(sign::STAR, ORANGE))
                    .opens(Screen::Guide),
            );
        }
        rows.push(
            Row::new(tr("Match history", "Historia meczu"))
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
        head.bar(tr("Match history", "Historia meczu"));
        let known = |value: Option<String>| value.unwrap_or_else(|| "?".into());
        let rows: Vec<Row> = self
            .engine
            .history
            .iter()
            .rev()
            .map(|past| {
                let row =
                    Row::new(format!("{} {}", tr("Round", "Runda"), past.round)).sub(format!(
                        "{} {} \u{b7} {} \u{b7} HP {}",
                        tr("Level", "Poziom"),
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
            let text = tr(
                "Every round of the match adds a line.",
                "Wpis dochodzi po każdej rundzie meczu.",
            );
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
    use crate::lang::use_polish;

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
        engine.settings.comp = Some(engine.guide.comps[0].key());
        engine.change(|settings| settings.asked.clear());
        let knob = |_, on| f32::from(u8::from(on));
        let mut screens = vec![
            Screen::Main,
            Screen::Settings,
            Screen::Comps,
            Screen::Guide,
            Screen::Unlocks,
            Screen::Sheets,
            Screen::History,
        ];
        screens.extend((0..engine.guide.sheets.len()).map(Screen::Sheet));
        for (screen, polish) in screens.iter().flat_map(|one| [(*one, false), (*one, true)]) {
            use_polish(polish);
            let pages = Pages {
                engine: &engine,
                screen,
                tab: None,
                has_key: true,
                knob: &knob,
            };
            let scene = pages.build();
            assert!(scene.head.height > 40.0 && scene.body.height > 40.0);
            for zone in scene.head.zones.iter().chain(&scene.body.zones) {
                assert!(zone.at.x >= 0.0 && zone.at.x + zone.at.w <= WIDTH);
                assert!(zone.at.w > 10.0 && zone.at.h > 10.0, "{screen:?}");
            }
        }
    }
}
