//! Puts together what is known about the running match, and asks the other
//! modules what follows from it.

use std::{
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::LazyLock,
    time::{Duration, Instant, SystemTime},
};

use serde_json::{Value, json};
use windows::Win32::{
    Foundation::{HWND, RECT},
    System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::{GetCurrentProcess, GetCurrentThread},
        WindowsProgramming::{QueryProcessCycleTime, QueryThreadCycleTime},
    },
};

use crate::{
    advice::{Buy, Facts, Hand, Unlock, Why},
    augments::{Augments, Cards},
    bench::Bench,
    client::{self, Log, Own, Phase, Player, Stats},
    coach::{self, Fate, Fit, Held, Items, Money},
    guide::{Comp, Guide},
    lang::{tr, use_polish},
    marks::{Drawing, Marks, Placed, State, Tag},
    names::Names,
    paint::add_icons,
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
    /// Nothing lies on the board and the shop: no choice of an augment, no Team
    /// Planner, no menu. None as long as it is not known.
    pub clear: Option<bool>,
    /// How far the lower part of the interface is from its usual place, as a
    /// part of the width.
    pub shift: f32,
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
pub struct Past {
    pub round: Round,
    pub level: Option<u8>,
    pub gold: Option<u32>,
    pub hp: Option<i64>,
    pub chance: Option<u8>,
}

/// Gold that came in, and maybe a champion that is gone for it.
#[derive(Default)]
struct Till {
    /// What the shop offered for the champion that was dragged over it.
    price: Option<(u32, Instant)>,
    /// Gold from an unknown source.
    income: Option<(u32, Instant)>,
    /// Start of the round, which brings gold by itself.
    planning: Option<Instant>,
}

impl Till {
    /// A price is good for this long after the champion was let go.
    const PRICE_LASTS: Duration = Duration::from_secs(4);
    /// Gold of the round itself comes in this time.
    const ROUND_PAYS: Duration = Duration::from_secs(6);

    /// Remembers gold that came in.
    fn earn(&mut self, gold: u32, now: Instant) {
        self.income = Some((gold, now));
    }

    /// Gold that is worth a look, with the price when it is known. Without one
    /// it has to be clear first that no round has just begun.
    fn sold(&mut self, now: Instant) -> Option<(u32, Option<u32>)> {
        let (gold, at) = self.income?;
        let price = self
            .price
            .filter(|(price, seen)| *price <= gold && at.duration_since(*seen) < Self::PRICE_LASTS);
        if let Some((price, _)) = price {
            (self.price, self.income) = (None, None);
            return Some((gold, Some(price)));
        }
        if now.duration_since(at) < Self::ROUND_PAYS / 2 {
            return None;
        }
        self.income = None;
        let calm = self
            .planning
            .is_some_and(|start| start < at && at.duration_since(start) >= Self::ROUND_PAYS);
        calm.then_some((gold, None))
    }
}

const DOUBLE_UP: u64 = 1160;
const TOCKERS: u64 = 1220;
/// After the client wrote the board down, its items are known. What the bench
/// loses right then is on that board already.
const BOARD_IS_NEW: Duration = Duration::from_secs(3);
/// Nobody puts on more items between two looks. The bench was covered.
const FAST_HANDS: usize = 3;
/// How long to say that something was copied.
const COPIED_SHOWS: Duration = Duration::from_secs(12);

/// Processor time and wall time spent since the start. The time is counted in
/// cycles: the usual clock of Windows misses work that is shorter than 16 ms,
/// and everything here is.
#[derive(Clone, Copy)]
struct Usage {
    cycles: u64,
    at: Instant,
}

/// Cycles in a second, measured once for a few milliseconds.
static CYCLES: LazyLock<f64> = LazyLock::new(|| {
    let cycles = || {
        let mut cycles = 0;
        // SAFETY: the pseudo handle of this thread needs no closing.
        let _ = unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut cycles) };
        cycles
    };
    let rate = |_| {
        let (start, before) = (Instant::now(), cycles());
        while start.elapsed() < Duration::from_millis(2) {
            std::hint::spin_loop();
        }
        (cycles() - before) as f64 / start.elapsed().as_secs_f64()
    };
    // Anything else that ran in between makes it lower.
    (0..4).map(rate).fold(1.0, f64::max)
});

impl Usage {
    fn now() -> Self {
        let mut cycles = 0;
        // SAFETY: the pseudo handle of this process needs no closing.
        let _ = unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut cycles) };
        Self {
            cycles,
            at: Instant::now(),
        }
    }

    /// Percent of one core since `earlier`.
    fn percent_since(&self, earlier: &Self) -> f64 {
        let wall = self.at.duration_since(earlier.at).as_secs_f64();
        let busy = self.cycles.saturating_sub(earlier.cycles) as f64 / *CYCLES;
        100.0 * busy / wall.max(0.001)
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
    /// The player put everything away with a key.
    pub hidden: bool,
    /// The panel stays open although it covers an augment.
    unfolded: bool,
    bench: Bench,
    fate: Fate,
    pub history: Vec<Past>,
    copied: Option<Instant>,
    till: Till,
    placed: coach::Placed,
    board_since: Option<Instant>,
    looks: u32,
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
        let settings = Settings::load();
        use_polish(settings.polish);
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
            settings,
            marks: Marks::default(),
            augments,
            hidden: false,
            unfolded: false,
            bench: Bench::default(),
            fate,
            history: Vec::new(),
            copied: None,
            till: Till::default(),
            placed: coach::Placed::default(),
            board_since: None,
            looks: 0,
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
        let version = &engine.guide.version;
        engine.web.icons(version, items.collect());
        // Any champion can be in the shop or in a comp.
        let champions = engine.names.champions.iter();
        let champions = champions.map(|one| ("tft-champion", one.id.clone()));
        engine.web.icons(version, champions.collect());
        engine
    }

    pub fn comp(&self) -> Option<&Comp> {
        self.guide.comps.get(self.chosen?)
    }

    /// Place of the chosen comp in the guide.
    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    /// Whether only the narrow bar is on show. A choice of augments needs the
    /// room, so the panel makes way by itself.
    pub fn is_small(&self) -> bool {
        self.settings.small || (self.live.offer.is_some() && !self.unfolded)
    }

    /// Between the whole panel and the bar.
    pub fn fold(&mut self) {
        let small = self.is_small();
        self.unfolded = small;
        self.change(|settings| settings.small = !small);
    }

    pub fn has(&self, champion: usize) -> bool {
        self.hand.has(champion)
    }

    pub fn in_shop(&self, champion: usize) -> bool {
        self.live.shop.contains(&Card::Champion(champion))
    }

    /// Finds the comp of the settings again and asks for its icons.
    fn find_comp(&mut self) {
        let key = self.settings.comp.as_deref();
        self.chosen = key.and_then(|key| self.guide.find(key));
        let Some(comp) = self.comp() else { return };
        let spots = comp.board.iter().flat_map(|spot| &spot.items);
        let kits = comp.early.iter().chain(&comp.other);
        let items = spots.chain(kits.flat_map(|kit| &kit.items));
        let items = items.chain(&comp.carousel);
        let mut wanted: Vec<_> = items.map(|item| ("tft-item", item.clone())).collect();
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
        if self.settings.polish != before.polish {
            self.translate();
        }
        if self.settings.comp != before.comp {
            self.find_comp();
        }
        self.think();
    }

    /// Takes all names and guides in the language of the settings.
    fn translate(&mut self) {
        use_polish(self.settings.polish);
        self.names = Names::embedded();
        self.guide = Guide::embedded(&self.names);
        self.guide.set_academy(self.web.comps(self.guide.set));
        self.augments = Augments::embedded();
        let scores = self.web.augments(self.guide.set);
        self.augments.set_scores(&scores);
        self.fate = Fate::embedded(&self.names);
        let key = self.settings.comp.as_deref();
        self.chosen = key.and_then(|key| self.guide.find(key));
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
                placed: &self.placed,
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
        let clear = self.is_clear();
        let planning = live.phase != Some(Phase::Combat) && clear;
        let units = if planning && self.settings.plan {
            self.placed()
        } else {
            Vec::new()
        };
        let buy = self.view.buy.iter().filter(|_| clear).map(|buy| Tag {
            slot: buy.slot,
            text: self.reason(buy.why),
            strong: buy.affordable && buy.why < Why::Copy,
        });
        let tags = buy.collect();
        let offer = live.offer.iter().flatten().enumerate();
        let grades = offer.filter_map(|(slot, card)| {
            let grade = self.augments.grade((*card)?)?;
            Some(Tag {
                slot,
                text: grade.to_owned(),
                strong: self.view.best == Some(slot),
            })
        });
        let drawing = Drawing {
            units,
            tags,
            grades: grades.collect(),
            shift: live.shift,
        };
        self.marks.out = !self.settings.shots;
        self.marks.show(own_window, area, drawing);
    }

    /// Whether the board and the shop can be drawn on. When the screen gives no
    /// sign at all, the drawings are better than nothing.
    fn is_clear(&self) -> bool {
        let lost = || self.eyes.as_ref().is_none_or(Eyes::is_lost);
        self.live.offer.is_none() && self.live.clear.unwrap_or_else(lost)
    }

    fn placed(&self) -> Vec<Placed> {
        let spots = self.comp().into_iter().flat_map(|comp| &comp.board);
        spots
            .map(|spot| {
                let champion = &self.names.champions[spot.champion];
                let mut fielded = self.live.own.iter().flat_map(|own| &own.units);
                let state = if fielded.any(|unit| unit.id == champion.id) {
                    State::Fielded
                } else if self.has(spot.champion) {
                    State::Held
                } else if self.in_shop(spot.champion) {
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
            Why::Unlock(champion) => {
                let name = &self.names.champions[champion].name;
                tr(format!("unlock {name}"), format!("odblokuj {name}"))
            }
            Why::New => tr("in plan", "do planu").into(),
            Why::Start => tr("early game", "na start").into(),
            Why::Copy => tr("copy", "kopia").into(),
            Why::Pair => tr("pair", "para").into(),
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
        let sold = self.see_sale(now);
        if self.live.offer.is_none() {
            self.unfolded = false;
        }
        // It ends by itself.
        let copied = self.copied.is_some();
        if !self.was_copied() {
            self.copied = None;
        }
        let ended = copied != self.copied.is_some();
        let changed = self.take_news() || self.live != before || ended || sold;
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
            self.till = Till::default();
            self.placed = coach::Placed::default();
            self.board_since = None;
            self.others.clear();
            self.history.clear();
            self.partner = Partner::default();
            if let Some(eyes) = &mut self.eyes {
                eyes.forget();
            }
        }
        self.live.playing = current.running;
        if !current.running {
            return;
        }
        if self.live.phase != current.phase && current.phase == Some(Phase::Planning) {
            self.till.planning = Some(now);
        }
        self.live.phase = current.phase;
        self.live.queue = current.queue.or(self.live.queue);
        if let Some(mut table) = stats.follow(current) {
            self.hand.see_board(&table.own.units, &self.names);
            self.live.queue = self.live.queue.or(table.own.queue);
            if self.live.queue == Some(DOUBLE_UP) {
                self.partner.take_out(table.own.hp, &mut table.others);
            }
            // Everything that was put on since the last fight is in there.
            self.placed = coach::Placed::default();
            self.board_since = Some(now);
            self.live.written = Some(table.written);
            self.live.own = Some(table.own);
            self.others = table.others;
        }
        let fighting = self.live.phase == Some(Phase::Combat);
        if fighting {
            self.live.offer = None;
        }
        // Little changes during a fight.
        self.looks = self.looks.wrapping_add(1);
        if fighting && !self.looks.is_multiple_of(2) {
            return;
        }
        let extras = Extras {
            offer: (self.settings.augments && !fighting).then_some(&self.augments),
            bench: self.settings.advice.then_some(&mut self.bench),
            tockers: self.live.queue == Some(TOCKERS),
        };
        let Some(eyes) = &mut self.eyes else { return };
        match eyes.look(game, own_window, &self.names, extras) {
            Ok(seen) => {
                self.problem = None;
                for new in seen {
                    self.take_in(new, now);
                }
            }
            Err(problem) => self.problem = Some(problem),
        }
    }

    /// Takes over one thing that was read on the screen.
    fn take_in(&mut self, new: Seen, now: Instant) {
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
                self.live.round = Some(round);
            }
            Seen::Clear(clear) => self.live.clear = Some(clear),
            Seen::Shift(shift) => self.live.shift = shift,
            Seen::Offer(offer) => self.live.offer = offer,
            Seen::Items(items) => {
                let known = self.live.items.as_ref();
                let new_board = self.board_since.is_some_and(|at| now - at < BOARD_IS_NEW);
                if let Some(before) = known.filter(|_| !new_board) {
                    let count = |held: &Held| held.values().map(|&count| usize::from(count)).sum();
                    let (old, left): (usize, usize) = (count(before), count(&items));
                    if old.saturating_sub(left) <= FAST_HANDS {
                        self.placed.see(before, &items, &self.names, now);
                    }
                }
                self.live.items = Some(items);
            }
            Seen::Gold(gold) => {
                if let (Some(before), Some(after)) = (self.live.gold, gold)
                    && after > before
                {
                    self.till.earn(after - before, now);
                }
                self.live.gold = gold;
            }
            Seen::Sale(Some(price)) => self.till.price = Some((price, now)),
            Seen::Sale(None) => {
                if let Some((_, seen)) = &mut self.till.price {
                    *seen = now;
                }
            }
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

    /// Takes sold champions out of the hand. Tells whether there were any.
    fn see_sale(&mut self, now: Instant) -> bool {
        let Some((gold, price)) = self.till.sold(now) else {
            return false;
        };
        let units = self.live.own.as_ref().map_or(&[][..], |own| &own.units[..]);
        let comp = self.chosen.and_then(|at| self.guide.comps.get(at));
        let gone = self.hand.see_sale(gold, price, units, comp, &self.names);
        let names = gone.iter().map(|at| &*self.names.champions[*at].name);
        let names: Vec<&str> = names.collect();
        if !names.is_empty() {
            let how = if price.is_some() { "seen" } else { "guessed" };
            self.write_down(&[format!("sold ({how}): {}", names.join(", "))]);
        }
        !gone.is_empty()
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
        let memory = memory();
        let polish = format!("CPU {percent:.1}% rdzenia, RAM {memory} MB");
        let english = format!("CPU {percent:.1}% of a core, RAM {memory} MB");
        let cost = tr(english, polish.replace('.', ","));
        let changed = cost != self.cost;
        self.cost = cost;
        changed
    }

    fn write_down(&mut self, notes: &[String]) {
        let seconds = self.started.at.elapsed().as_secs_f64();
        if self.events.len() < MAX_EVENTS {
            let stamped = notes.iter().map(|note| format!("{seconds:9.1} s  {note}"));
            self.events.extend(stamped);
        }
    }

    /// Writes down what changed, for the report. Always in English.
    fn note(&mut self, before: &Live) {
        let live = &self.live;
        let mut notes = Vec::new();
        if live.playing != before.playing {
            notes.push(if live.playing {
                "match runs".into()
            } else {
                "no match".into()
            });
        }
        if live.queue != before.queue
            && let Some(queue) = live.queue
        {
            notes.push(format!("mode {}", mode(queue)));
        }
        if live.phase != before.phase
            && let Some(phase) = live.phase
        {
            notes.push(format!("phase {phase:?}"));
        }
        if live.own != before.own
            && let Some(own) = &live.own
        {
            let late = live.written.and_then(|time| time.elapsed().ok());
            notes.push(format!(
                "HP {}, {} units on the board, read {:.1} s after the file changed",
                own.hp,
                own.units.len(),
                late.unwrap_or_default().as_secs_f64()
            ));
            // Next to the HP above, this tells later how good the guess is.
            if let Some((mean, worst, best)) = self.view.chance {
                notes.push(format!(
                    "chance {mean}% ({worst}-{best}%), {} rivals",
                    self.view.rivals.len()
                ));
            }
        }
        if live.clear != before.clear
            && let Some(clear) = live.clear
        {
            notes.push(
                if clear {
                    "board clear"
                } else {
                    "board covered"
                }
                .into(),
            );
        }
        if live.shift != before.shift {
            notes.push(format!("interface moved by {:+.4}", live.shift));
        }
        if live.round != before.round
            && let Some(round) = live.round
        {
            notes.push(format!("round {round}"));
        }
        let known = |value: Option<u32>| value.map_or("?".into(), |value| value.to_string());
        if live.playing && (live.level, live.xp) != (before.level, before.xp) {
            let (level, xp) = (known(live.level.map(u32::from)), known(live.xp));
            notes.push(format!("level {level}, XP {xp}"));
        }
        if live.playing && live.gold != before.gold {
            notes.push(format!("gold {}", known(live.gold)));
        }
        if live.shop != before.shop {
            notes.push(format!("shop: {}", self.shop_names().join(", ")));
            let buy = self.buys(", ");
            if !buy.is_empty() {
                notes.push(format!("tip: buy {buy}"));
            }
        }
        if live.offer != before.offer {
            let cards = live.offer.iter().flatten().map(|card| match card {
                Some(at) => {
                    let grade = self.augments.grade(*at).unwrap_or("no grade");
                    format!("{} ({grade})", self.augments.name(*at))
                }
                None => "?".into(),
            });
            let cards: Vec<String> = cards.collect();
            notes.push(format!("augments: {}", cards.join(", ")));
        }
        if live.items != before.items
            && let Some(items) = &live.items
        {
            let items = items
                .iter()
                .map(|(id, count)| format!("{count}x {}", self.names.item(id)));
            let items: Vec<String> = items.collect();
            notes.push(format!("items on the bench: {}", items.join(", ")));
            notes.push(format!("tip: {}", self.item_tips().join("; ")));
        }
        self.write_down(&notes);
    }

    /// Items to build and components to look for, in words.
    fn item_tips(&self) -> Vec<String> {
        let items = &self.view.items;
        let builds = items.builds.iter().map(|one| {
            let name = &self.names.champions[one.champion].name;
            let instead = if one.instead { ", instead" } else { "" };
            format!("{} ({name}{instead})", self.names.item(&one.item))
        });
        let next = items.next.iter().map(|id| self.names.item(id));
        let next = next.map(|item| format!("look for {item}"));
        builds.chain(next).collect()
    }

    pub fn is_traced(&self) -> bool {
        self.trace.is_some()
    }

    /// Everything that is known, for tests. Holds no names of players.
    pub fn write_trace(&self, panel: &Value) {
        let live = &self.live;
        if let Some(path) = &self.trace {
            let state = json!({
                "playing": live.playing,
                "queue": live.queue,
                "panel": panel,
                "phase": live.phase.map(|phase| format!("{phase:?}")),
                "clear": live.clear,
                "shift": live.shift,
                "round": live.round.map(|round| round.to_string()),
                "level": live.level,
                "xp": live.xp,
                "gold": live.gold,
                "shop": self.shop_names(),
                "hp": live.own.as_ref().map(|own| own.hp),
                "units": live.own.as_ref().map(|own| own.units.len()),
                "reads": self.eyes.as_ref().map(|eyes| eyes.spent.texts),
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
                "covered": self.view.items.covered,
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
                "hidden": self.hidden,
                "out": self.marks.out,
                // No names here, only numbers.
                "chance": self.view.chance,
                "rivals": self.view.rivals.iter().map(|one| (one.hp, one.chance, one.shared))
                    .collect::<Vec<_>>(),
                "held": self.placed().iter().filter(|unit| unit.state >= State::Held).count(),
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
        let Some(path) = beside("tft-live-report.txt") else {
            return;
        };
        let now = Usage::now();
        let mut text = format!(
            "TFT Live {}\nRan for {:.0} s\nCPU since the start: {:.2}% of one core\n",
            env!("CARGO_PKG_VERSION"),
            now.at.duration_since(self.started.at).as_secs_f64(),
            now.percent_since(&self.started),
        );
        if let Some(start) = &self.match_start {
            text += &format!(
                "CPU since the match began: {:.2}% of one core\n",
                now.percent_since(start)
            );
        }
        let spent = self
            .eyes
            .as_ref()
            .map(|eyes| eyes.spent)
            .unwrap_or_default();
        text += &format!(
            "RAM: {} MB\nPictures of the screen: {}, {} ms, mostly waiting\nTexts read: {}, {} ms\nDigits: {} ms, bench: {} ms\nDrawn on the game: {} times, {} ms\nLast problem: {}\n\n",
            memory(),
            spent.pictures,
            spent.taking.as_millis(),
            spent.texts,
            spent.reading.as_millis(),
            spent.digits.as_millis(),
            spent.bench.as_millis(),
            self.marks.painted,
            self.marks.spent.as_millis(),
            self.problem.as_deref().unwrap_or("none"),
        );
        text += &self.events.join("\n");
        let _ = std::fs::write(path, text.replace('\n', "\r\n"));
    }
}

pub fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Planning => tr("Planning", "Planowanie"),
        Phase::Combat => tr("Combat", "Walka"),
    }
}

pub fn mode(queue: u64) -> String {
    match queue {
        1090 => "Normal".into(),
        1100 => "Ranked".into(),
        1130 => "Hyper Roll".into(),
        DOUBLE_UP => "Double Up".into(),
        TOCKERS => "Tocker's Trials".into(),
        other => tr(format!("Queue {other}"), format!("Kolejka {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gold_of_the_round_is_not_a_sale() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut till = Till {
            planning: Some(start),
            ..Till::default()
        };
        till.earn(7, at(1));
        assert_eq!(till.sold(at(30)), None);
        // Later in the round it can be one, once it is clear that no other
        // round begins.
        till.earn(2, at(20));
        assert_eq!(till.sold(at(20)), None);
        assert_eq!(till.sold(at(23)), Some((2, None)));
        assert_eq!(till.sold(at(24)), None);
        till.earn(6, at(30));
        till.planning = Some(at(31));
        assert_eq!(till.sold(at(40)), None);
        // With the price on the screen there is nothing to wait for.
        till.price = Some((3, at(41)));
        till.earn(3, at(42));
        assert_eq!(till.sold(at(42)), Some((3, Some(3))));
        assert_eq!(till.sold(at(50)), None);
    }

    #[test]
    fn another_language_changes_all_names() {
        let mut engine = Engine::new();
        engine.settings = Settings::default();
        engine.translate();
        let at = engine.names.recipes.keys().next().unwrap().clone();
        let english = engine.names.item(&at);
        engine.settings.polish = true;
        engine.translate();
        let polish = engine.names.item(&at);
        assert_ne!(english, polish);
        assert_eq!(phase_name(Phase::Combat), "Walka");
        engine.settings.polish = false;
        engine.translate();
        assert_eq!(engine.names.item(&at), english);
    }
}
