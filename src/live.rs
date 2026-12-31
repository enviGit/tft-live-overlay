//! Puts together what is known about the running match, and asks the other
//! modules what follows from it.

use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use serde_json::json;
use windows::Win32::{
    Foundation::{FILETIME, HWND, RECT},
    System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::{GetCurrentProcess, GetProcessTimes},
    },
};

use crate::{
    advice::{Buy, Facts, Hand, Unlock, Why},
    augments::{Augments, Cards},
    bench::Bench,
    client::{self, Log, Own, Phase, Player, Stats},
    coach::{self, Fate, Fit, Held, Items, Money},
    guide::{Comp, Guide},
    marks::{Drawing, Marks, Placed, State, Tag, add_icons},
    names::Names,
    planner,
    rivals::{self, Partner, Rival, Taken},
    screen::{self, Card, Extras, Eyes, Round, Seen, Shop},
    settings::{Settings, beside},
    web::{ICON, News, Web},
};

/// Between two looks while a match runs, and while there is nothing to see.
pub const PLAYING_MS: u32 = 400;
pub const WAITING_MS: u32 = 2000;
const NEW_FILE_EVERY: Duration = Duration::from_secs(5);
const REPORT_EVERY: Duration = Duration::from_secs(60);
/// Lines of the report; a long evening must not grow it forever.
const MAX_EVENTS: usize = 4000;

/// Everything on show. Empty fields are simply not known.
#[derive(Clone, Default, PartialEq)]
pub struct Live {
    /// The game's window exists.
    pub open: bool,
    /// Nothing covers the game.
    pub in_front: bool,
    pub playing: bool,
    pub queue: Option<u64>,
    pub phase: Option<Phase>,
    pub round: Option<Round>,
    pub level: Option<u8>,
    pub xp: Option<u32>,
    pub gold: Option<u32>,
    pub shop: Shop,
    /// The augments to choose from right now.
    pub offer: Option<Cards>,
    /// Items on the bench, once they were read.
    pub items: Option<Held>,
    pub own: Option<Own>,
    /// When the client wrote `own`.
    pub written: Option<SystemTime>,
}

/// What follows from the data. Empty parts are switched off or have nothing
/// to say.
#[derive(Default, PartialEq)]
pub struct View {
    pub buy: Vec<Buy>,
    pub unlocks: Vec<Unlock>,
    /// The level of the plan and its price.
    pub level: Option<(u8, u32)>,
    /// The average, the worst and the best chance to win a fight.
    pub chance: Option<(u8, u8, u8)>,
    pub rivals: Vec<Rival>,
    pub taken: Vec<Taken>,
    /// Slot of the best augment on offer.
    pub best: Option<usize>,
    pub items: Items,
    pub money: Option<Money>,
    /// Comps that fit, the best first.
    pub fits: Vec<Fit>,
    /// One that is clearly closer than the chosen comp.
    pub plan_b: Option<Fit>,
    /// Name and reward of the hand that Twisted Fate would get.
    pub hand: Option<(String, String)>,
}

/// A round as it was when the next one came.
struct Past {
    round: Round,
    level: Option<u8>,
    gold: Option<u32>,
    hp: Option<i64>,
    chance: Option<u8>,
}

/// A page that takes the place of the usual text.
#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    /// The guide of the chosen comp.
    Comp,
    History,
    /// Place in the sheets of the guide.
    Sheet(usize),
}

const DOUBLE_UP: u64 = 1160;
const TOCKERS: u64 = 1220;
/// The choice of an augment opens within this time after the round starts.
const OFFER_COMES: Duration = Duration::from_secs(20);
/// The same for a round that may have none.
const OFFER_MAY_COME: Duration = Duration::from_secs(10);
const OFFER_ROUNDS: [Round; 3] = [
    Round { stage: 2, round: 1 },
    Round { stage: 3, round: 2 },
    Round { stage: 4, round: 2 },
];
/// How long to say that something was copied.
const COPIED_SHOWS: Duration = Duration::from_secs(12);

/// Processor time and wall time spent since the start.
#[derive(Clone, Copy)]
struct Usage {
    cpu: Duration,
    at: Instant,
}

impl Usage {
    fn now() -> Self {
        let mut times = [FILETIME::default(); 4];
        let [created, ended, kernel, user] = &mut times;
        // SAFETY: the pseudo handle of this process needs no closing.
        let _ = unsafe { GetProcessTimes(GetCurrentProcess(), created, ended, kernel, user) };
        let of = |time: &FILETIME| {
            (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
        };
        Self {
            cpu: Duration::from_nanos((of(&times[2]) + of(&times[3])) * 100),
            at: Instant::now(),
        }
    }

    /// Percent of one core since `earlier`.
    fn percent_since(&self, earlier: &Self) -> f64 {
        let wall = self.at.duration_since(earlier.at).as_secs_f64();
        100.0 * (self.cpu.saturating_sub(earlier.cpu)).as_secs_f64() / wall.max(0.001)
    }
}

/// Memory in use, in MB.
fn memory() -> u64 {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: `counters` has exactly `size` bytes.
    let _ = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    counters.WorkingSetSize as u64 >> 20
}

pub struct Engine {
    pub live: Live,
    pub view: View,
    pub names: Names,
    pub guide: Guide,
    pub settings: Settings,
    pub marks: Marks,
    pub augments: Augments,
    pub page: Option<Page>,
    /// The player put everything away with a key.
    pub hidden: bool,
    bench: Bench,
    fate: Fate,
    history: Vec<Past>,
    round_since: Instant,
    /// The choice of this round was seen, and it is over.
    offer_over: bool,
    copied: Option<Instant>,
    was_choosing: bool,
    /// Place of the chosen comp in the guide.
    chosen: Option<usize>,
    hand: Hand,
    others: Vec<Player>,
    partner: Partner,
    web: Web,
    /// Why the screen cannot be read.
    pub problem: Option<String>,
    pub cost: String,
    log: Option<Log>,
    stats: Option<Stats>,
    eyes: Option<Eyes>,
    match_number: u32,
    checked_file: Instant,
    started: Usage,
    /// Start of the current match.
    match_start: Option<Usage>,
    measured: Usage,
    events: Vec<String>,
    reported: Instant,
    trace: Option<PathBuf>,
}

impl Engine {
    pub fn new() -> Self {
        let folder = client::folder();
        let (eyes, problem) = match Eyes::new() {
            Ok(eyes) => (Some(eyes), None),
            Err(problem) => (None, Some(problem)),
        };
        let now = Usage::now();
        let (names, web) = (Names::embedded(), Web::new());
        let mut guide = Guide::embedded(&names);
        guide.set_academy(web.comps(guide.set));
        let mut augments = Augments::embedded();
        augments.set_scores(&web.augments(guide.set));
        let fate = Fate::embedded(&names);
        let mut engine = Self {
            live: Live::default(),
            view: View::default(),
            names,
            guide,
            settings: Settings::load(),
            marks: Marks::default(),
            augments,
            page: None,
            hidden: false,
            bench: Bench::default(),
            fate,
            history: Vec::new(),
            round_since: now.at,
            offer_over: false,
            copied: None,
            was_choosing: false,
            chosen: None,
            hand: Hand::default(),
            others: Vec::new(),
            partner: Partner::default(),
            web,
            problem,
            cost: String::new(),
            log: folder.as_deref().map(Log::new),
            stats: folder.as_deref().map(Stats::new),
            eyes,
            match_number: 0,
            checked_file: now.at,
            started: now,
            match_start: None,
            measured: now,
            events: Vec::new(),
            reported: now.at,
            trace: std::env::var_os("TFT_LIVE_TRACE").map(Into::into),
        };
        engine.find_comp();
        // Everything that can lie on the bench and be built into something.
        let recipes = &engine.names.recipes;
        let mut items: Vec<&String> = recipes.values().flatten().chain(recipes.keys()).collect();
        items.sort();
        items.dedup();
        let items = items.into_iter().map(|id| ("tft-item", id.clone()));
        engine.web.icons(&engine.guide.version, items.collect());
        engine
    }

    pub fn comp(&self) -> Option<&Comp> {
        self.guide.comps.get(self.chosen?)
    }

    /// Finds the comp of the settings again and asks for its icons.
    fn find_comp(&mut self) {
        let key = self.settings.comp.as_deref();
        self.chosen = key.and_then(|key| self.guide.find(key));
        let Some(comp) = self.comp() else { return };
        let mut wanted = Vec::new();
        for spot in &comp.board {
            let champion = &self.names.champions[spot.champion];
            wanted.push(("tft-champion", champion.id.clone()));
            for item in &spot.items {
                wanted.push(("tft-item", item.clone()));
            }
        }
        wanted.sort();
        wanted.dedup();
        self.web.icons(&self.guide.version, wanted);
    }

    /// Takes over what the player changed in the menu.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        change(&mut self.settings);
        if self.settings == before {
            return;
        }
        self.settings.save();
        if self.settings.comp != before.comp {
            self.find_comp();
            self.page = self.page.filter(|page| *page != Page::Comp);
        }
        self.think();
    }

    /// Whether something came from the network or the disk.
    fn take_news(&mut self) -> bool {
        let mut any = false;
        while let Some(news) = self.web.news() {
            any = true;
            match news {
                News::Augments(scores) => self.augments.set_scores(&scores),
                News::Icons(icons) => {
                    for (id, pixels) in &icons {
                        let part = id.starts_with("DA_Component_");
                        if part || self.names.recipes.contains_key(id) {
                            self.bench.learn(id, ICON, pixels);
                        }
                    }
                    add_icons(icons);
                    self.marks.repaint();
                }
                News::Comps(comps) => {
                    let before = self.comp().cloned();
                    self.guide.set_academy(comps);
                    let key = self.settings.comp.as_deref();
                    self.chosen = key.and_then(|key| self.guide.find(key));
                    if self.comp() != before.as_ref() {
                        self.find_comp();
                    }
                }
            }
        }
        any
    }

    /// Works out what follows from the data that is known now.
    fn think(&mut self) {
        let mut view = View::default();
        let live = &self.live;
        let units = live.own.as_ref().map_or(&[][..], |own| &own.units[..]);
        let comp = self.comp();
        if live.playing && self.settings.advice {
            let facts = Facts {
                names: &self.names,
                hand: &self.hand,
                units,
                shop: &live.shop,
                comp,
                level: live.level,
                gold: live.gold,
                round: live.round,
            };
            let asked = self.settings.asked.iter();
            let asked: Vec<usize> = asked.filter_map(|id| self.names.by_id(id)).collect();
            view.unlocks = facts.unlocks(&asked);
            view.buy = facts.buy(&view.unlocks);
            if let (Some(comp), Some(round), Some(level)) = (comp, live.round, live.level) {
                let needed = &self.names.xp;
                view.level = self.guide.level_up(comp, round, level, live.xp, needed);
            }
            let facts = coach::Facts {
                names: &self.names,
                guide: &self.guide,
                hand: &self.hand,
                units,
                others: &self.others,
                shop: &live.shop,
                items: live.items.as_ref(),
                level: live.level,
                xp: live.xp,
                gold: live.gold,
            };
            view.items = facts.items(comp);
            // Saving for a level and rolling exclude each other.
            view.money = comp
                .filter(|_| view.level.is_none())
                .and_then(|comp| facts.money(comp));
            view.fits = facts.fits();
            view.plan_b = self
                .chosen
                .and_then(|chosen| facts.plan_b(chosen, &view.fits));
            let hand = self.fate.hand(&live.shop, &self.hand, &self.names);
            view.hand = hand.cloned();
        }
        if let Some(cards) = &live.offer {
            view.best = self.augments.best(cards, comp);
        }
        if live.playing && self.settings.rivals && !units.is_empty() {
            view.rivals = rivals::compare(units, &self.others, comp, &self.names);
            view.chance = rivals::overall(&view.rivals);
            if let Some(comp) = comp {
                view.taken = rivals::taken(&self.others, comp, &self.guide, &self.names);
            }
        }
        self.view = view;
    }

    /// Draws on the game, or takes the drawings away.
    pub fn draw(&mut self, own_window: HWND) {
        let live = &self.live;
        let area = screen::game_window().and_then(screen::area);
        let shown = live.playing && live.in_front && !self.hidden;
        let Some(area) = area.filter(|_| shown) else {
            self.marks.hide();
            return;
        };
        // The board belongs to the fight while one is on.
        let planning = live.phase != Some(Phase::Combat) && !self.choosing();
        let units = if planning && self.settings.plan {
            self.placed()
        } else {
            Vec::new()
        };
        let buy = self.view.buy.iter().map(|buy| Tag {
            slot: buy.slot,
            text: self.reason(buy.why),
            strong: buy.affordable && buy.why < Why::Copy,
        });
        let tags = buy.collect();
        let offer = live.offer.iter().flatten().enumerate();
        let grades = offer.filter_map(|(slot, card)| {
            let grade = self.augments.grade((*card)?)?;
            let strong = self.view.best == Some(slot);
            let text = if strong {
                format!("{grade}  najlepszy")
            } else {
                grade.to_owned()
            };
            Some(Tag { slot, text, strong })
        });
        let drawing = Drawing {
            units,
            tags,
            grades: grades.collect(),
        };
        self.marks.out = !self.settings.shots;
        self.marks.show(own_window, area, drawing);
    }

    /// The cards of a choice lie where the board is, or are about to.
    fn choosing(&self) -> bool {
        let round = self.live.round;
        let soon = round.is_some_and(|round| OFFER_ROUNDS.contains(&round))
            && !self.offer_over
            && self.round_since.elapsed() < OFFER_COMES;
        self.live.offer.is_some() || (self.settings.augments && soon)
    }

    /// Whether to look for a choice of augments. In Tocker's Trials the rounds
    /// that have one are not known, so every round is checked.
    fn expects_offer(&self) -> bool {
        let live = &self.live;
        let Some(round) = live.round else {
            return false;
        };
        let wait = if OFFER_ROUNDS.contains(&round) {
            OFFER_COMES
        } else if live.queue == Some(TOCKERS) {
            OFFER_MAY_COME
        } else {
            Duration::ZERO
        };
        self.settings.augments
            && live.phase != Some(Phase::Combat)
            && (live.offer.is_some() || self.round_since.elapsed() < wait)
    }

    fn placed(&self) -> Vec<Placed> {
        let spots = self.comp().into_iter().flat_map(|comp| &comp.board);
        spots
            .map(|spot| {
                let champion = &self.names.champions[spot.champion];
                let state = if self.hand.has(spot.champion) {
                    State::Held
                } else if self.live.shop.contains(&Card::Champion(spot.champion)) {
                    State::InShop
                } else {
                    State::Missing
                };
                Placed {
                    row: spot.row,
                    col: spot.col,
                    cost: champion.cost,
                    id: champion.id.clone(),
                    name: champion.name.clone(),
                    items: spot.items.clone(),
                    stars: spot.stars.unwrap_or_default(),
                    state,
                }
            })
            .collect()
    }

    /// Why to buy, short enough for a card.
    pub fn reason(&self, why: Why) -> String {
        match why {
            Why::Stars(stars) => "\u{2605}".repeat(stars.into()),
            Why::Unlock(champion) => format!("odblokuj {}", self.names.champions[champion].name),
            Why::New => "do planu".into(),
            Why::Start => "na start".into(),
            Why::Copy => "kopia".into(),
            Why::Pair => "para \u{2605}\u{2605}".into(),
        }
    }

    /// Puts the chosen comp into the clipboard for the game's Team Planner.
    pub fn copy_comp(&mut self, window: HWND) {
        let comp = self.comp();
        let code = comp.and_then(|comp| planner::code(comp, self.guide.set, &self.names));
        let copied = code.is_some_and(|code| planner::copy(window, &code));
        self.copied = copied.then(Instant::now);
    }

    pub fn was_copied(&self) -> bool {
        let copied = self.copied;
        copied.is_some_and(|at| at.elapsed() < COPIED_SHOWS)
    }

    /// Title and lines of the open page. "# " starts a heading.
    pub fn page(&self) -> Option<(String, Vec<String>)> {
        match self.page? {
            Page::Comp => self.comp_page(),
            Page::History => {
                let known = |value: Option<String>| value.unwrap_or_else(|| "?".into());
                let mut lines: Vec<String> = self
                    .history
                    .iter()
                    .map(|past| {
                        let mut line = format!(
                            "{}: poziom {}, {} zł, HP {}",
                            past.round,
                            known(past.level.map(|level| level.to_string())),
                            known(past.gold.map(|gold| gold.to_string())),
                            known(past.hp.map(|hp| hp.to_string())),
                        );
                        if let Some(chance) = past.chance {
                            line += &format!(", szansa {chance}%");
                        }
                        line
                    })
                    .collect();
                if lines.is_empty() {
                    lines.push("Jeszcze nic: wpis dochodzi po każdej rundzie.".into());
                }
                Some(("Historia meczu".into(), lines))
            }
            Page::Sheet(at) => {
                let sheet = self.guide.sheets.get(at)?;
                Some((sheet.title.clone(), sheet.lines.clone()))
            }
        }
    }

    fn comp_page(&self) -> Option<(String, Vec<String>)> {
        let comp = self.comp()?;
        let items = |ids: &[String]| {
            let ids: Vec<String> = ids.iter().map(|id| self.names.item(id)).collect();
            ids.join(", ")
        };
        let kits = |kits: &[crate::guide::Kit]| {
            let kits: Vec<String> = kits
                .iter()
                .map(|kit| {
                    let name = &self.names.champions[kit.champion].name;
                    match items(&kit.items) {
                        items if items.is_empty() => name.clone(),
                        items => format!("{name}: {items}"),
                    }
                })
                .collect();
            kits
        };
        let augments = |ids: &[String]| {
            let ids: Vec<&str> = ids
                .iter()
                .filter_map(|id| self.augments.name_of(id))
                .collect();
            if ids.is_empty() {
                Vec::new()
            } else {
                vec![ids.join(", ")]
            }
        };
        let carousel = items(&comp.carousel);
        let carousel = (!carousel.is_empty()).then_some(carousel);
        let parts = [
            ("Etapy", self.guide.hints(comp).to_vec()),
            ("Wskazówki", comp.tips.clone()),
            ("Na start", kits(&comp.early)),
            ("Z karuzeli", carousel.into_iter().collect()),
            ("Najlepsze augmenty", augments(&comp.augments)),
            ("Dobre augmenty", augments(&comp.good_augments)),
            ("Inne itemy", kits(&comp.other)),
        ];
        let mut lines = vec![format!("Źródło: {}", comp.source)];
        for (title, part) in parts {
            if !part.is_empty() {
                lines.push(format!("# {title}"));
                lines.extend(part);
            }
        }
        Some((format!("{}  {}", comp.tier, comp.name), lines))
    }

    /// Looks at all sources once. `own_window` is the place of the overlay when
    /// it hides something from the program. Returns whether something on show
    /// changed.
    pub fn tick(&mut self, own_window: Option<&RECT>) -> bool {
        let now = Instant::now();
        let before = self.live.clone();
        let game = screen::game_window();
        self.live.open = game.is_some();
        self.live.in_front = game.is_some_and(screen::in_front);
        match game {
            Some(game) => self.look(game, own_window, now),
            None => self.live.playing = false,
        }
        // Both of them end by themselves.
        let (copied, choosing) = (self.copied.is_some(), self.choosing());
        if !self.was_copied() {
            self.copied = None;
        }
        let ended = copied != self.copied.is_some() || choosing != self.was_choosing;
        self.was_choosing = choosing;
        let changed = self.take_news() || self.live != before || ended;
        if changed {
            self.think();
            self.note(&before);
        }
        let measured = self.measure(now);
        changed || measured
    }

    fn look(&mut self, game: HWND, own_window: Option<&RECT>, now: Instant) {
        let (Some(log), Some(stats)) = (&mut self.log, &mut self.stats) else {
            return;
        };
        if now.duration_since(self.checked_file) >= NEW_FILE_EVERY {
            self.checked_file = now;
            log.check_for_new_file();
        }
        log.follow();
        let current = &log.current;
        if current.number != self.match_number {
            self.match_number = current.number;
            self.match_start = Some(Usage::now());
            self.live = Live {
                open: true,
                in_front: self.live.in_front,
                ..Live::default()
            };
            self.hand = Hand::default();
            self.others.clear();
            self.history.clear();
            self.offer_over = false;
            self.partner = Partner::default();
            if let Some(eyes) = &mut self.eyes {
                eyes.forget();
            }
        }
        self.live.playing = current.running;
        if !current.running {
            return;
        }
        self.live.phase = current.phase;
        self.live.queue = current.queue.or(self.live.queue);
        if let Some(mut table) = stats.follow(current) {
            self.hand.see_board(&table.own.units, &self.names);
            self.live.queue = self.live.queue.or(table.own.queue);
            if self.live.queue == Some(DOUBLE_UP) {
                self.partner.take_out(table.own.hp, &mut table.others);
            }
            self.live.written = Some(table.written);
            self.live.own = Some(table.own);
            self.others = table.others;
        }
        if self.live.phase == Some(Phase::Combat) {
            self.live.offer = None;
        }
        let extras = Extras {
            offer: self.expects_offer().then_some(&self.augments),
            bench: self.settings.advice.then_some(&mut self.bench),
        };
        let Some(eyes) = &mut self.eyes else { return };
        match eyes.look(game, own_window, &self.names, extras, now) {
            Ok(seen) => {
                self.problem = None;
                for new in seen {
                    match new {
                        Seen::Round(round) => {
                            if let Some(before) = self.live.round.filter(|old| *old != round) {
                                self.history.push(Past {
                                    round: before,
                                    level: self.live.level,
                                    gold: self.live.gold,
                                    hp: self.live.own.as_ref().map(|own| own.hp),
                                    chance: self.view.chance.map(|(mean, ..)| mean),
                                });
                            }
                            if self.live.round != Some(round) {
                                self.live.round = Some(round);
                                self.live.offer = None;
                                (self.round_since, self.offer_over) = (now, false);
                            }
                        }
                        Seen::Offer(offer) => {
                            self.offer_over = offer.is_none();
                            self.live.offer = offer;
                        }
                        Seen::Items(items) => self.live.items = Some(items),
                        Seen::Gold(gold) => self.live.gold = gold,
                        Seen::Shop(shop) => {
                            self.hand.see_shop(shop);
                            self.live.shop = shop;
                        }
                        Seen::Level(level) => {
                            self.live.level = level.map(|(level, _)| level);
                            self.live.xp = level.and_then(|(_, xp)| xp);
                        }
                    }
                }
            }
            Err(problem) => self.problem = Some(problem),
        }
    }

    /// Updates the cost on show every few seconds and saves the report.
    fn measure(&mut self, now: Instant) -> bool {
        if self.live.playing && now.duration_since(self.reported) >= REPORT_EVERY {
            self.reported = now;
            self.save_report();
        }
        if now.duration_since(self.measured.at) < Duration::from_secs(5) {
            return false;
        }
        let usage = Usage::now();
        let percent = usage.percent_since(&self.measured);
        self.measured = usage;
        let cost = format!("CPU {percent:.1}% rdzenia, RAM {} MB", memory()).replace('.', ",");
        let changed = cost != self.cost;
        self.cost = cost;
        changed
    }

    /// Writes down what changed, for the report and for tests.
    fn note(&mut self, before: &Live) {
        let live = &self.live;
        let seconds = self.started.at.elapsed().as_secs_f64();
        let mut notes = Vec::new();
        if live.playing != before.playing {
            notes.push(if live.playing {
                "mecz trwa".into()
            } else {
                "poza meczem".into()
            });
        }
        if live.queue != before.queue
            && let Some(queue) = live.queue
        {
            notes.push(format!("tryb: {}", mode(queue)));
        }
        if live.phase != before.phase
            && let Some(phase) = live.phase
        {
            notes.push(format!("faza: {} (log)", phase_name(phase)));
        }
        if live.own != before.own
            && let Some(own) = &live.own
        {
            let late = live.written.and_then(|time| time.elapsed().ok());
            notes.push(format!(
                "HP {}, jednostek na planszy {} (plik, {:.1} s po zapisie)",
                own.hp,
                own.units.len(),
                late.unwrap_or_default().as_secs_f64()
            ));
            // Next to the HP above, this tells later how good the guess is.
            if let Some((mean, worst, best)) = self.view.chance {
                notes.push(format!(
                    "szansa śr. {mean}% ({worst}-{best}%), rywali: {}",
                    self.view.rivals.len()
                ));
            }
        }
        if live.round != before.round
            && let Some(round) = live.round
        {
            notes.push(format!("runda {round} (ekran)"));
        }
        let known = |value: Option<u32>| value.map_or("?".into(), |value| value.to_string());
        if live.playing && (live.level, live.xp) != (before.level, before.xp) {
            let (level, xp) = (known(live.level.map(u32::from)), known(live.xp));
            notes.push(format!("poziom {level}, XP {xp} (ekran)"));
        }
        if live.playing && live.gold != before.gold {
            notes.push(format!("złoto {} (ekran)", known(live.gold)));
        }
        if live.shop != before.shop {
            notes.push(format!("sklep: {} (ekran)", self.shop_names().join(", ")));
            let buy = self.buys(", ");
            if !buy.is_empty() {
                notes.push(format!("podpowiedź: kup {buy}"));
            }
        }
        if live.offer != before.offer
            && let Some(offer) = &live.offer
        {
            let cards = offer.iter().map(|card| match card {
                Some(at) => {
                    let grade = self.augments.grade(*at).unwrap_or("bez oceny");
                    format!("{} ({grade})", self.augments.name(*at))
                }
                None => "?".into(),
            });
            let cards: Vec<String> = cards.collect();
            notes.push(format!("augmenty: {} (ekran)", cards.join(", ")));
        }
        if live.items != before.items
            && let Some(items) = &live.items
        {
            let items = items
                .iter()
                .map(|(id, count)| format!("{count}x {}", self.names.item(id)));
            let items: Vec<String> = items.collect();
            notes.push(format!("itemy na ławce: {} (ekran)", items.join(", ")));
        }
        if self.events.len() < MAX_EVENTS {
            let stamped = notes.iter().map(|note| format!("{seconds:9.1} s  {note}"));
            self.events.extend(stamped);
        }
    }

    /// Everything that is known, for tests. Holds no names of players.
    pub fn write_trace(&self) {
        let live = &self.live;
        if let Some(path) = &self.trace {
            let state = json!({
                "playing": live.playing,
                "queue": live.queue,
                "phase": live.phase.map(phase_name),
                "round": live.round.map(|round| round.to_string()),
                "level": live.level,
                "xp": live.xp,
                "gold": live.gold,
                "shop": self.shop_names(),
                "hp": live.own.as_ref().map(|own| own.hp),
                "units": live.own.as_ref().map(|own| own.units.len()),
                "reads": self.eyes.as_ref().map(|eyes| eyes.reads),
                "comp": self.comp().map(|comp| &comp.name),
                "comps": self.guide.comps.len(),
                "buy": self.buys(";"),
                "unlock": self.view.unlocks.iter().map(|one| {
                    format!("{}: {}", self.names.champions[one.champion].name, one.now)
                }).collect::<Vec<_>>(),
                "plan_level": self.view.level,
                "offer": live.offer.map(|cards| cards.map(|card| {
                    card.map(|at| (self.augments.name(at), self.augments.grade(at)))
                })),
                "best": self.view.best,
                "items": live.items,
                "build": self.view.items.builds.iter().map(|one| {
                    let name = &self.names.champions[one.champion].name;
                    format!("{} ({name})", self.names.item(&one.item))
                }).collect::<Vec<_>>(),
                "next": self.view.items.next,
                "money": self.view.money.as_ref().map(|money| match money {
                    Money::Save(missing) => json!({ "save": missing }),
                    Money::Roll { champion, stars, chance, spend, .. } => json!({
                        "roll": self.names.champions[*champion].name,
                        "stars": stars, "chance": chance, "spend": spend,
                    }),
                }),
                "fits": self.view.fits.iter().map(|fit| &self.guide.comps[fit.comp].name)
                    .collect::<Vec<_>>(),
                "past": self.history.len(),
                "copied": self.was_copied(),
                "page": self.page().map(|(title, _)| title),
                "hidden": self.hidden,
                "out": self.marks.out,
                // No names here, only numbers.
                "chance": self.view.chance,
                "rivals": self.view.rivals.iter().map(|one| (one.hp, one.chance, one.shared))
                    .collect::<Vec<_>>(),
                "held": self.placed().iter().filter(|unit| unit.state == State::Held).count(),
                "painted": self.marks.painted,
            });
            let file = OpenOptions::new().create(true).append(true).open(path);
            let _ = file.and_then(|mut file| writeln!(file, "{state}"));
        }
    }

    /// Empty when the shop is not in sight.
    pub fn shop_names(&self) -> Vec<&str> {
        if self.live.shop == Shop::default() {
            return Vec::new();
        }
        let name = |card: &Card| match card {
            Card::Empty => "-",
            Card::Unread => "?",
            Card::Champion(at) => self.names.champions.get(*at).map_or("?", |c| &c.name),
        };
        self.live.shop.iter().map(name).collect()
    }

    /// What to buy and why, the best first.
    pub fn buys(&self, separator: &str) -> String {
        let buys = self.view.buy.iter().filter(|buy| buy.affordable);
        let buys = buys.map(|buy| {
            let name = &self.names.champions[buy.champion].name;
            format!("{name} ({})", self.reason(buy.why))
        });
        buys.collect::<Vec<_>>().join(separator)
    }

    /// A text file next to the program. Holds no names and no ids of players.
    pub fn save_report(&self) {
        let Some(path) = beside("tft-live-raport.txt") else {
            return;
        };
        let now = Usage::now();
        let mut text = format!(
            "TFT Live {}\nCzas działania: {:.0} s\nCPU od startu: {:.2}% jednego rdzenia\n",
            env!("CARGO_PKG_VERSION"),
            now.at.duration_since(self.started.at).as_secs_f64(),
            now.percent_since(&self.started),
        );
        if let Some(start) = &self.match_start {
            text += &format!(
                "CPU od początku meczu: {:.2}% jednego rdzenia\n",
                now.percent_since(start)
            );
        }
        text += &format!(
            "RAM: {} MB\nOdczyty tekstu z ekranu: {}\nRysowanie na grze: {} razy, razem {} ms\nOstatni problem: {}\n\n",
            memory(),
            self.eyes.as_ref().map_or(0, |eyes| eyes.reads),
            self.marks.painted,
            self.marks.spent.as_millis(),
            self.problem.as_deref().unwrap_or("brak"),
        );
        text += &self.events.join("\n");
        let _ = std::fs::write(path, text.replace('\n', "\r\n"));
    }
}

pub fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Planning => "planowanie",
        Phase::Combat => "walka",
    }
}

pub fn mode(queue: u64) -> String {
    match queue {
        1090 => "Normal".into(),
        1100 => "Ranked".into(),
        1130 => "Hyper Roll".into(),
        DOUBLE_UP => "Double Up".into(),
        TOCKERS => "Tocker's Trials".into(),
        other => format!("kolejka {other}"),
    }
}
