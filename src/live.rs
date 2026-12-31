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
    client::{self, Log, Own, Phase, Player, Stats},
    guide::{Comp, Guide},
    marks::{Marks, Placed, State, Tag, add_icons},
    names::Names,
    rivals::{self, Partner, Rival, Taken},
    screen::{self, Card, Eyes, Round, Seen, Shop},
    settings::{Settings, beside},
    web::{News, Web},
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
}

const DOUBLE_UP: u64 = 1160;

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
        let mut engine = Self {
            live: Live::default(),
            view: View::default(),
            names,
            guide,
            settings: Settings::load(),
            marks: Marks::default(),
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
        }
        self.think();
        self.write_trace();
    }

    /// Whether something came from the network or the disk.
    fn take_news(&mut self) -> bool {
        let mut any = false;
        while let Some(news) = self.web.news() {
            any = true;
            match news {
                News::Icons(icons) => {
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
            };
            let asked = self.settings.asked.iter();
            let asked: Vec<usize> = asked.filter_map(|id| self.names.by_id(id)).collect();
            view.unlocks = facts.unlocks(&asked);
            view.buy = facts.buy(&view.unlocks);
            if let (Some(comp), Some(round), Some(level)) = (comp, live.round, live.level) {
                let needed = &self.names.xp;
                view.level = self.guide.level_up(comp, round, level, live.xp, needed);
            }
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
        let Some(area) = area.filter(|_| live.playing && live.in_front) else {
            self.marks.hide();
            return;
        };
        // The board belongs to the fight while one is on.
        let planning = live.phase != Some(Phase::Combat);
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
        self.marks.show(own_window, area, units, tags);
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
            Why::Copy => "kopia".into(),
            Why::Pair => "para \u{2605}\u{2605}".into(),
        }
    }

    /// Looks at all sources once. Returns whether something on show changed.
    pub fn tick(&mut self, own_window: &RECT) -> bool {
        let now = Instant::now();
        let before = self.live.clone();
        let game = screen::game_window();
        self.live.open = game.is_some();
        self.live.in_front = game.is_some_and(screen::in_front);
        match game {
            Some(game) => self.look(game, own_window, now),
            None => self.live.playing = false,
        }
        let changed = self.take_news() || self.live != before;
        if changed {
            self.think();
            self.note(&before);
        }
        let measured = self.measure(now);
        changed || measured
    }

    fn look(&mut self, game: HWND, own_window: &RECT, now: Instant) {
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
        let Some(eyes) = &mut self.eyes else { return };
        match eyes.look(game, own_window, &self.names, now) {
            Ok(seen) => {
                self.problem = None;
                for new in seen {
                    match new {
                        Seen::Round(round) => self.live.round = Some(round),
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
        if self.events.len() < MAX_EVENTS {
            let stamped = notes.iter().map(|note| format!("{seconds:9.1} s  {note}"));
            self.events.extend(stamped);
        }
        self.write_trace();
    }

    /// Everything that is known, for tests. Holds no names of players.
    fn write_trace(&self) {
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
        1220 => "Tocker's Trials".into(),
        other => format!("kolejka {other}"),
    }
}
