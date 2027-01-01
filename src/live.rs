//! Puts together what is known about the running match, and asks the other
//! modules what follows from it.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::Input::KeyboardAndMouse::GetAsyncKeyState,
};

use crate::{
    advice::{Buy, Facts, Hand, LATE, Proof, Unlock, Why},
    anvils::{self, Anvils, Choice},
    augments::{Augments, Cards},
    board::{Gain, Move, Swap},
    choosing::Choosing,
    client::{self, Log, Own, Phase, Player, RiotId, Stats},
    coach::{self, Chase, Fate, Fit, Money},
    duo,
    encounters::Encounters,
    guide::{Comp, Guide, Late, OWN, Spot, Thing},
    hotkeys::Hotkeys,
    items::{self, Held, Items, Source},
    lang::{self, fill, tr},
    marks::{Drawing, Marks, Offered, Placed, State, Tag},
    names::{Effect, Kind, Names},
    pages::is_id,
    paint::add_icons,
    planner,
    rivals::{self, Partner, Rival, Taken, Threat},
    screen::{self, CHEAPER, Card, Eyes, Round, Seen, Shop},
    settings::Settings,
    sight::{Art, Sight, Texts, Wants, What},
    spare::Spare,
    stands,
    stats::{Damage, Profile, Region},
    update::{self, Update},
    web::{BUNNY_LIST, DUO_LIST, ICON, LISTS, Look, News, Patch, Web, patch_of},
};

/// How often there is a look at the game.
#[derive(Clone, Copy, PartialEq)]
pub struct Pace {
    /// Between two looks. Windows rounds it up to its own steps of about 16.
    pub milliseconds: u32,
    /// Every so many of them are looks at everything, the others at the shop.
    pub whole: u32,
}

/// Nothing to see yet.
const WAITING: Pace = Pace {
    milliseconds: 2000,
    whole: 1,
};
/// A match runs.
const CALM: Pace = Pace {
    milliseconds: 400,
    whole: 1,
};
/// The player buys or rolls, or something has just changed. Every look makes
/// Windows put the screen together once more, which costs the graphics card and
/// does not show up as work of this program. So nobody looks this often for
/// nothing.
const BUSY: Pace = Pace {
    milliseconds: 130,
    whole: 3,
};
/// A choice of augments may come up or is there.
const CHOOSING: Pace = Pace {
    milliseconds: 200,
    whole: 1,
};
/// Augments come up right after a fight.
const OFFER_COMES: Duration = Duration::from_secs(6);
const NEW_FILE_EVERY: Duration = Duration::from_secs(5);
/// The program may stay open for days.
const UPDATE_EVERY: Duration = Duration::from_secs(12 * 60 * 60);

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
    /// The player looks at the board of somebody else.
    pub away: bool,
    /// How far the lower part of the interface is from its usual place, as a
    /// part of the width.
    pub shift: f32,
    pub round: Option<Round>,
    /// What is special in this match, as a place in `Encounters`.
    pub encounter: Option<usize>,
    pub level: Option<u8>,
    pub xp: Option<u32>,
    pub gold: Option<u32>,
    /// Rerolls that cost nothing.
    pub free: u32,
    pub shop: Shop,
    /// The augments to choose from right now.
    pub offer: Option<Cards>,
    /// All that were on offer in this match.
    pub offered: BTreeSet<usize>,
    /// Those that the player has most likely taken.
    pub augments: Vec<usize>,
    /// The items of an anvil or a chest to choose from right now.
    pub anvil: Option<Vec<anvils::Card>>,
    /// Items on the bench, once they were read.
    pub items: Option<Held>,
    pub own: Option<Own>,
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
    /// Who else may get three stars on an expensive champion.
    pub threats: Vec<Threat>,
    /// The own expensive champion that is close to three stars.
    pub chase: Option<Chase>,
    /// Slot of the best augment on offer.
    pub best: Option<usize>,
    /// What the items of an anvil are good for, and the place of the best one.
    pub choices: Vec<Choice>,
    /// Whom an emblem makes needless.
    pub spare: Option<Spare>,
    /// A component to keep while the bench is shuffled, and who can wear it.
    pub keep: Option<(String, Option<usize>)>,
    pub best_item: Option<usize>,
    pub items: Items,
    /// Who takes healing, armor and magic resist from the enemy.
    pub against: Vec<(Effect, Source)>,
    pub money: Option<Money>,
    /// Champions from the bench that should fight.
    pub swaps: Vec<Swap>,
    /// Items that sit on the wrong champion.
    pub misplaced: Option<Move>,
    /// Comps that fit, the best first.
    pub fits: Vec<Fit>,
    /// One that is clearly closer than the chosen comp.
    pub plan_b: Option<Fit>,
    /// Name and reward of the hand that Twisted Fate would get.
    pub hand: Option<(String, String)>,
}

/// Another player of this match and the public profile. Nothing of it is kept.
#[derive(Clone, PartialEq)]
pub struct Guest {
    pub id: RiotId,
    /// None while the site is asked. Inside, None when it knows nothing.
    pub profile: Option<Option<Profile>>,
    /// The name of the comp that most of the last boards look like, and how
    /// many of them do.
    pub comp: Option<(String, usize)>,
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
    /// Gold from an unknown source, the oldest first.
    income: Vec<Income>,
    /// Start of the round, which brings gold by itself, and whether it did.
    planning: Option<Instant>,
    paid: bool,
    /// The key that sells was pressed.
    key: Option<Instant>,
    /// The last gold that was not the pay of a round.
    last: Option<Instant>,
    /// When the player came back from the board of somebody else.
    back: Option<Instant>,
    fighting: bool,
}

struct Income {
    gold: u32,
    at: Instant,
    /// Right after the key that sells.
    by_key: bool,
    /// Wins and orbs pay during a fight.
    in_fight: bool,
}

impl Till {
    /// A price is good for this long after the champion was let go.
    const PRICE_LASTS: Duration = Duration::from_secs(4);
    /// Gold of the round itself comes in this time.
    const ROUND_PAYS: Duration = Duration::from_secs(6);
    /// From the second stage on it is at least this much.
    const LEAST_PAY: u32 = 5;
    /// The gold shows up this long after the key was pressed.
    const KEY_LASTS: Duration = Duration::from_secs(2);
    /// The gold is read again this long after the player came back.
    const BACK_PAYS: Duration = Duration::from_secs(2);

    /// A new round begins.
    fn begin(&mut self, now: Instant) {
        (self.planning, self.paid) = (Some(now), false);
    }

    /// Remembers gold that came in.
    fn earn(&mut self, gold: u32, now: Instant) {
        // It came in some time while the board of somebody else was in sight.
        if let Some(back) = self.back.take()
            && now.duration_since(back) < Self::BACK_PAYS
        {
            self.paid = true;
            return;
        }
        let start = self.planning.filter(|start| *start <= now);
        let is_new = start.is_some_and(|start| now.duration_since(start) < Self::ROUND_PAYS);
        if is_new && !self.paid && gold >= Self::LEAST_PAY {
            self.paid = true;
            return;
        }
        self.last = Some(now);
        let key = self.key;
        self.income.push(Income {
            gold,
            at: now,
            by_key: key.is_some_and(|key| now.duration_since(key) < Self::KEY_LASTS),
            in_fight: self.fighting,
        });
    }

    /// Whether gold came in a moment ago, as it does for a champion. Items take
    /// a little longer to be read.
    fn was_paid(&self, now: Instant) -> bool {
        let last = self.last;
        last.is_some_and(|last| now.duration_since(last) < Self::PRICE_LASTS)
    }

    /// Gold that is worth a look, and what speaks for a sale. Without a sign of
    /// the player it has to be clear first that no round has just begun.
    fn sold(&mut self, now: Instant) -> Option<(u32, Proof)> {
        if let Some((price, seen)) = self.price {
            let fits =
                |one: &Income| price <= one.gold && one.at.duration_since(seen) < Self::PRICE_LASTS;
            if let Some(at) = self.income.iter().position(fits) {
                self.price = None;
                return Some((self.income.remove(at).gold, Proof::Price(price)));
            }
        }
        if let Some(at) = self.income.iter().position(|one| one.by_key) {
            return Some((self.income.remove(at).gold, Proof::Key));
        }
        // Several champions may be sold in a row.
        while let Some(&Income {
            gold, at, in_fight, ..
        }) = self.income.first()
        {
            if now.duration_since(at) < Self::ROUND_PAYS / 2 {
                break;
            }
            self.income.remove(0);
            let calm = self
                .planning
                .is_some_and(|start| start < at && at.duration_since(start) >= Self::ROUND_PAYS);
            if calm && !in_fight {
                return Some((gold, Proof::Calm));
            }
        }
        None
    }
}

const DOUBLE_UP: u64 = 1160;
const TOCKERS: u64 = 1220;
/// No interest, and levels come by themselves.
const HYPER_ROLL: u64 = 1130;
/// What could not be downloaded is asked for again after this time.
const ICONS_AGAIN: Duration = Duration::from_secs(60);
/// After the client wrote the board down, its items are known. What the bench
/// loses right then is on that board already.
const BOARD_IS_NEW: Duration = Duration::from_secs(3);
/// Nobody puts on more items between two looks. The bench was covered.
const FAST_HANDS: usize = 3;
/// How long to say that something was copied.
const COPIED_SHOWS: Duration = Duration::from_secs(12);

/// The encounter stands on the screen in this round. Without a round it is not
/// searched for any longer than `OPENING`.
const FIRST: Round = Round { stage: 1, round: 1 };
const OPENING: Duration = Duration::from_secs(90);
/// This one also shows in the XP that a level needs.
const CHEAPER_LEVELS: &str = "DA_19_CheaperLevels";
/// So many lower prices have to be read before they count.
const CHEAP_READS: u32 = 2;

pub struct Engine {
    pub live: Live,
    pub view: View,
    pub names: Arc<Names>,
    pub guide: Guide,
    pub settings: Settings,
    pub marks: Marks,
    pub augments: Augments,
    pub encounters: Arc<Encounters>,
    choice: Choosing,
    /// XP for each level in this match.
    pub needed: Vec<u32>,
    /// How often a level was cheaper than usual.
    cheap: u32,
    /// The player put everything away with a key.
    pub hidden: bool,
    /// The panel stays open although it covers an augment.
    unfolded: bool,
    /// The panel lies on the game, and not on another monitor.
    is_on_game: bool,
    fate: Fate,
    pub history: Vec<Past>,
    copied: Option<Instant>,
    till: Till,
    placed: items::Placed,
    /// Who was copied by a duplicator, how often, and when.
    doubled: Option<(usize, u32, Instant)>,
    board_since: Option<Instant>,
    looks: u32,
    /// Place of the chosen comp in the guide.
    chosen: Option<usize>,
    /// What the comp is missing late in the match, and whose guide says so.
    pub late: Option<(usize, Vec<Late>)>,
    hand: Hand,
    /// Something outside of `live` has changed since the advice was worked out:
    /// a purchase, or the boards of the others.
    stale: bool,
    others: Vec<Player>,
    /// The partner in Double Up, once it is clear who it is.
    mate: Option<Player>,
    /// Icons that are still missing, and when they were asked for.
    missing: Vec<(&'static str, String)>,
    is_offline: bool,
    asked_icons: Instant,
    partner: Partner,
    /// Who else plays, once somebody has asked for it.
    pub lobby: Vec<Guest>,
    /// The match and the region that this was asked for.
    asked: Option<(u32, &'static str)>,
    hotkeys: Hotkeys,
    /// Where the player plays, by the settings of the Riot Client.
    pub home: Option<&'static Region>,
    web: Web,
    /// Why the screen cannot be read.
    pub problem: Option<String>,
    log: Option<Log>,
    stats: Option<Stats>,
    sight: Option<Sight>,
    match_number: u32,
    checked_file: Instant,
    /// When the current match was seen first.
    match_start: Instant,
    /// A newer version of the program.
    pub update: Option<Update>,
    checked_version: Instant,
    /// When each of the lists and the version were looked up.
    looks_at_lists: [Look; LISTS.len()],
    pub version: Look,
    /// The newest patch of the game.
    pub patch: Option<Patch>,
    /// Riot has newer data than the program.
    pub is_dated: bool,
    trace: Option<PathBuf>,
    /// Copies of the screen that the trace knows.
    traced: u32,
}

impl Engine {
    /// `wake` is called in another thread whenever there is something to
    /// `hear`.
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let folder = client::folder();
        let (eyes, problem) = match Eyes::new() {
            Ok(eyes) => (Some(eyes), None),
            Err(problem) => (None, Some(problem)),
        };
        let now = Instant::now();
        let settings = Settings::load();
        lang::choose(settings.language);
        let (names, web) = (Arc::new(Names::embedded()), Web::new());
        let mut guide = Guide::embedded(&names);
        for (source, comps) in web.comps(guide.set, false) {
            guide.set_comps(source, comps);
        }
        guide.set_item_tiers(web.items(guide.set, false));
        guide.set_teams(web.teams(guide.set, false));
        let mut augments = Augments::embedded();
        augments.set_scores(&web.augments(guide.set, false));
        let fate = Fate::embedded(&names);
        let encounters = Arc::new(Encounters::embedded());
        let texts = Texts {
            names: names.clone(),
            augments: augments.clone(),
            anvils: Anvils::embedded(&names),
            encounters: encounters.clone(),
        };
        let sight = eyes.map(|eyes| Sight::new(eyes, texts, wake));
        let mut engine = Self {
            live: Live::default(),
            view: View::default(),
            needed: names.xp.clone(),
            names,
            guide,
            settings,
            marks: Marks::default(),
            augments,
            encounters,
            choice: Choosing::default(),
            cheap: 0,
            hidden: false,
            unfolded: false,
            is_on_game: true,
            fate,
            history: Vec::new(),
            copied: None,
            till: Till::default(),
            placed: items::Placed::default(),
            doubled: None,
            board_since: None,
            looks: 0,
            chosen: None,
            late: None,
            hand: Hand::default(),
            stale: false,
            others: Vec::new(),
            mate: None,
            missing: Vec::new(),
            is_offline: false,
            asked_icons: Instant::now(),
            partner: Partner::default(),
            lobby: Vec::new(),
            asked: None,
            hotkeys: Hotkeys::new(folder.as_deref()),
            home: client::region().and_then(|name| Region::find(&name)),
            web,
            problem,
            log: folder.as_deref().map(Log::new),
            stats: folder.as_deref().map(Stats::new),
            sight,
            match_number: 0,
            checked_file: now,
            match_start: now,
            update: None,
            checked_version: now,
            looks_at_lists: [Look::Never; LISTS.len()],
            version: Look::Never,
            patch: None,
            is_dated: false,
            trace: std::env::var_os("TFT_LIVE_TRACE").map(Into::into),
            traced: 0,
        };
        // A choice that says the same as the game is none.
        if engine.settings.sell_key == engine.hotkeys.code() {
            engine.settings.sell_key = None;
        }
        engine.find_comp();
        // Everything that can lie on the bench and is of use for somebody.
        let rewards = engine.guide.sheets.iter().flat_map(|sheet| &sheet.marks);
        let rewards = rewards.flatten().filter(|mark| is_id(mark));
        let mut items: Vec<&String> = engine.names.wearable().chain(rewards).collect();
        items.retain(|id| engine.names.by_id(id).is_none());
        items.sort();
        items.dedup();
        let items = items.into_iter().map(|id| ("tft-item", id.clone()));
        let version = &engine.guide.version;
        engine.web.icons(version, items.collect());
        // Any champion can be in the shop or in a comp.
        let champions = engine.names.champions.iter();
        let champions = champions.map(|one| ("tft-champion", one.id.clone()));
        let traits = engine.names.trait_icons();
        let traits = traits.map(|id| ("tft-trait", id.to_owned()));
        engine.web.icons(version, champions.chain(traits).collect());
        engine.web.update(engine.settings.updates);
        engine.web.patch();
        engine
    }

    /// How old the comps and grades are. When only a page that is made for
    /// readers does not answer, the others still count.
    pub fn lists(&self) -> Look {
        let all = self.looks_at_lists.iter().enumerate();
        let all = all.filter(|(at, look)| *at < BUNNY_LIST || **look != Look::Failed);
        Look::of(&all.map(|(_, look)| *look).collect::<Vec<_>>())
    }

    /// Those of these pages that did not answer.
    pub fn silent(&self) -> Vec<&'static str> {
        let pages = [(BUNNY_LIST, OWN), (DUO_LIST, duo::SITE)].into_iter();
        let silent = pages.filter(|(at, _)| self.looks_at_lists[*at] == Look::Failed);
        silent.map(|(_, name)| name).collect()
    }

    /// Downloads comps and grades again. What is new arrives as news.
    pub fn check_lists(&mut self) {
        if self.lists().is_over() {
            self.look_at_lists(true);
        }
    }

    fn look_at_lists(&self, forced: bool) {
        let set = self.guide.set;
        self.web.comps(set, forced);
        self.web.augments(set, forced);
        self.web.items(set, forced);
        self.web.teams(set, forced);
        self.web.patch();
    }

    /// Looks for a newer version of the program.
    pub fn check_version(&mut self) {
        if self.update.is_none() && self.version.is_over() {
            self.checked_version = Instant::now();
            self.web.update(self.settings.updates);
        }
    }

    /// Installs a newer version, starts it, or shows where to get it. Returns
    /// whether this one has to close.
    pub fn take_update(&mut self) -> bool {
        match self.update.clone() {
            Some(Update::Found(release)) => {
                self.web.install(release.clone());
                self.update = Some(Update::Loading(release));
            }
            Some(Update::Ready(_)) => {
                update::plan_restart();
                return true;
            }
            Some(Update::Failed(release)) => update::open_page(&release),
            Some(Update::Loading(_)) | None => {}
        }
        false
    }

    pub fn comp(&self) -> Option<&Comp> {
        self.guide.comps.get(self.chosen?)
    }

    /// Place of the chosen comp in the guide.
    pub fn chosen(&self) -> Option<usize> {
        self.chosen
    }

    /// Whether only the narrow bar is on show. A choice of augments needs the
    /// room, so a panel on the game makes way by itself.
    pub fn is_small(&self) -> bool {
        let covers = self.live.offer.is_some() && self.is_on_game;
        self.settings.small || (covers && !self.unfolded)
    }

    /// Tells where the panel is. While it makes way, its place says nothing.
    pub fn stands_at(&mut self, panel: &RECT) {
        let game = screen::game_window().and_then(screen::area);
        if let Some(game) = game.filter(|_| self.live.offer.is_none()) {
            self.is_on_game = screen::overlap(&game, panel);
        }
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

    fn find_late(&mut self) {
        self.late = self.chosen.and_then(|chosen| self.guide.late(chosen));
    }

    fn late(&self) -> &[Late] {
        self.late.as_ref().map_or(&[], |(_, late)| late)
    }

    /// Finds the comp of the settings again and asks for its icons.
    fn find_comp(&mut self) {
        let key = self.settings.comp.as_deref();
        self.chosen = key.and_then(|key| self.guide.find(key));
        self.find_late();
        let Some(comp) = self.comp() else { return };
        let spots = comp.board.iter().flat_map(|spot| &spot.items);
        let kits = comp.early.iter().chain(&comp.other);
        let items = spots.chain(kits.flat_map(|kit| &kit.items));
        let items = items.chain(&comp.carousel).chain(&comp.core);
        let items = items.chain(self.late().iter().flat_map(|one| &one.items));
        let mut wanted: Vec<_> = items.map(|item| ("tft-item", item.clone())).collect();
        wanted.sort();
        wanted.dedup();
        self.web.icons(&self.guide.version, wanted);
        let champions = comp.champions().into_iter();
        let champions = champions.map(|at| self.names.champions[at].id.clone());
        self.web.worn(self.guide.set, champions.collect());
    }

    /// Takes over what the player changed in the menu.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        change(&mut self.settings);
        if self.settings == before {
            return;
        }
        if self.settings.comp != before.comp {
            self.settings.is_played = false;
        }
        self.settings.save();
        if self.settings.language != before.language {
            self.translate();
        }
        if self.settings.comp != before.comp {
            self.find_comp();
        }
        if !self.settings.lobby {
            (self.lobby, self.asked) = (Vec::new(), None);
        }
        self.meet();
        self.think();
    }

    /// Takes all names and guides in the language of the settings.
    fn translate(&mut self) {
        lang::choose(self.settings.language);
        self.names = Arc::new(Names::embedded());
        self.guide = Guide::embedded(&self.names);
        for (source, comps) in self.web.comps(self.guide.set, false) {
            self.guide.set_comps(source, comps);
        }
        let tiers = self.web.items(self.guide.set, false);
        self.guide.set_item_tiers(tiers);
        let teams = self.web.teams(self.guide.set, false);
        self.guide.set_teams(teams);
        self.encounters = Arc::new(Encounters::embedded());
        self.augments = Augments::embedded();
        if let Some(sight) = &self.sight {
            sight.read(Texts {
                names: self.names.clone(),
                augments: self.augments.clone(),
                anvils: Anvils::embedded(&self.names),
                encounters: self.encounters.clone(),
            });
        }
        let scores = self.web.augments(self.guide.set, false);
        self.augments.set_scores(&scores);
        self.fate = Fate::embedded(&self.names);
        self.find_comp();
    }

    /// Whether something came from the network or the disk.
    fn take_news(&mut self) -> bool {
        let mut any = false;
        while let Some(news) = self.web.news() {
            any = true;
            match news {
                News::Augments(scores) => self.augments.set_scores(&scores),
                News::Items(tiers) => self.guide.set_item_tiers(tiers),
                News::Teams(teams) => self.guide.set_teams(teams),
                News::Worn(all) => {
                    for (champion, kit) in all {
                        self.guide.set_worn(champion, kit);
                    }
                }
                News::Guest(id, profile) => self.welcome(&id, profile),
                News::Update(update) => self.update = Some(update),
                News::List(which, look) => self.looks_at_lists[which] = look,
                News::Version(look) => self.version = look,
                // Pages with comps are often slower than the game.
                News::Patch(patch) => self.patch = self.patch.max(Some(patch)),
                News::Data(data) => self.is_dated = data != patch_of(&self.guide.version),
                News::Icons(icons, missing) => {
                    // The network is there again, so the lists can come as well.
                    let is_back = missing.is_empty() && !icons.is_empty() && self.is_offline;
                    self.is_offline = !missing.is_empty() || self.is_offline && !is_back;
                    if is_back && self.looks_at_lists.contains(&Look::Failed) {
                        self.look_at_lists(false);
                    }
                    self.missing.extend(missing);
                    for (id, pixels) in &icons {
                        let art = if self.names.kind(id).is_some() {
                            Art::Item
                        } else if self.augments.by_id(id).is_some() {
                            Art::Augment
                        } else {
                            continue;
                        };
                        if let Some(sight) = &self.sight {
                            sight.learn(art, id, ICON, pixels);
                        }
                    }
                    add_icons(icons);
                    self.marks.repaint();
                }
                News::Comps(source, comps) => {
                    let before = self.comp().cloned();
                    self.guide.set_comps(source, comps);
                    let key = self.settings.comp.as_deref();
                    self.chosen = key.and_then(|key| self.guide.find(key));
                    self.find_late();
                    if self.comp() != before.as_ref() {
                        self.find_comp();
                    }
                }
            }
        }
        any
    }

    /// Where the player plays: as chosen, or else as the Riot Client has it.
    pub fn region(&self) -> Option<&'static Region> {
        Region::find(self.settings.region).or(self.home)
    }

    /// The key that sells: as chosen, or else as the game has it.
    fn sell_key(&self) -> Option<u8> {
        self.settings.sell_key.or_else(|| self.hotkeys.code())
    }

    /// The same key in words, as the game has it.
    pub fn game_key(&self) -> String {
        let name = self.hotkeys.name();
        name.unwrap_or_else(|| tr("No key").into())
    }

    /// Asks once in every match who the others are. In Tocker's Trials there is
    /// nobody else.
    fn meet(&mut self) {
        let is_known = self.live.queue.is_some_and(|queue| queue != TOCKERS);
        let wanted = self.settings.lobby && self.live.playing && is_known;
        let Some(region) = self.region().filter(|_| wanted) else {
            return;
        };
        let names = self.stats.as_ref().map_or(&[][..], |stats| &stats.names);
        let asked = Some((self.match_number, region.slug));
        if names.is_empty() || self.asked == asked {
            return;
        }
        self.asked = asked;
        let guests = names.iter().map(|id| Guest {
            id: id.clone(),
            profile: None,
            comp: None,
        });
        self.lobby = guests.collect();
        self.web.guests(region.slug, names.to_vec());
    }

    /// Takes in what a site knows about one of the others.
    fn welcome(&mut self, id: &RiotId, profile: Option<Profile>) {
        let boards = profile.iter().flat_map(|profile| &profile.boards);
        let comps = boards.filter_map(|one| self.guide.closest(&one.champions));
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        for comp in comps.map(|at| self.guide.lead(at)) {
            *counts.entry(comp).or_default() += 1;
        }
        let most = counts.into_iter().max_by_key(|(_, count)| *count);
        let most = most.filter(|(_, count)| *count > 1);
        let comp = most.map(|(at, count)| (self.guide.comps[at].name.clone(), count));
        // The match may be over by now.
        if let Some(guest) = self.lobby.iter_mut().find(|guest| guest.id == *id) {
            (guest.profile, guest.comp) = (Some(profile), comp);
        }
    }

    /// Two teams of two: a win of the partner counts as well.
    pub fn is_duo(&self) -> bool {
        self.live.playing && self.live.queue == Some(DOUBLE_UP)
    }

    /// Whether to look for three stars of champions for 4 and 5 gold. Against
    /// others only once most of them have the level for it.
    fn hunts(&self) -> bool {
        self.live.queue == Some(TOCKERS) || rivals::is_late(&self.others, self.live.round)
    }

    /// What is known, for the advice on items, gold and comps.
    pub fn facts(&self) -> coach::Facts<'_> {
        let live = &self.live;
        let all = self.encounters.list();
        coach::Facts {
            names: &self.names,
            guide: &self.guide,
            augments: &self.augments,
            hand: &self.hand,
            units: live.own.as_ref().map_or(&[][..], |own| &own.units[..]),
            others: &self.others,
            mate: self.mate.as_ref(),
            shop: &live.shop,
            items: live.items.as_ref(),
            placed: &self.placed,
            level: live.level,
            xp: live.xp,
            gold: live.gold,
            free: live.free,
            needed: &self.needed,
            encounter: live.encounter.and_then(|at| all.get(at)),
            late: self.late(),
            offered: &live.offered,
            hunts: self.hunts(),
            is_duo: self.is_duo(),
        }
    }

    /// Whether other players are in this kind of match.
    pub fn has_rivals(&self) -> bool {
        self.live.queue != Some(TOCKERS)
    }

    /// Whether this kind of match begins with an encounter.
    pub fn has_encounters(&self) -> bool {
        self.has_rivals()
    }

    /// Takes over what is special in this match. The player may know better.
    pub fn set_encounter(&mut self, encounter: Option<usize>) {
        self.live.encounter = encounter;
        self.think();
    }

    /// Works out what follows from the data that is known now.
    fn think(&mut self) {
        let cheap = self.encounters.by_id(CHEAPER_LEVELS);
        let less = if cheap.is_some() && self.live.encounter == cheap {
            CHEAPER
        } else {
            0
        };
        let needed = self.names.xp.iter();
        self.needed = needed
            .map(|xp| if *xp > less { xp - less } else { *xp })
            .collect();
        let mut view = View::default();
        let live = &self.live;
        let units = live.own.as_ref().map_or(&[][..], |own| &own.units[..]);
        let comp = self.comp();
        let mut left = None;
        if live.playing && self.settings.advice {
            let asked = self.settings.asked.iter();
            let asked: Vec<usize> = asked.filter_map(|id| self.names.by_id(id)).collect();
            view.spare = comp.and_then(|comp| self.facts().spare(comp));
            // Whoever is not needed gets no gold, no items and no place, and has
            // not to be unlocked. The player may still want them.
            let spare = view.spare.as_ref();
            let spare = spare.filter(|one| !asked.contains(&one.champion));
            left = spare.zip(comp).map(|(one, comp)| one.left(comp));
            let wanted = left.as_ref().or(comp);
            let late: Vec<usize> = self.late().iter().map(|one| one.champion).collect();
            let facts = Facts {
                late: &late,
                names: &self.names,
                hand: &self.hand,
                units,
                shop: &live.shop,
                comp: wanted,
                level: live.level,
                gold: live.gold,
                round: live.round,
                hunts: self.hunts(),
            };
            view.unlocks = facts.unlocks(&asked);
            view.buy = facts.buy(&view.unlocks);
            let has_bank = live.queue != Some(HYPER_ROLL);
            if let (Some(comp), Some(round), Some(level)) = (comp, live.round, live.level)
                && has_bank
            {
                let needed = &self.needed;
                view.level = self.guide.level_up(comp, round, level, live.xp, needed);
            }
            let facts = self.facts();
            if let Some(spare) = spare {
                view.unlocks.retain(|one| one.champion != spare.champion);
            }
            view.items = facts.items(wanted);
            view.against = facts.against(wanted);
            // Saving for a level and rolling exclude each other.
            view.money = wanted
                .filter(|_| view.level.is_none() && has_bank)
                .and_then(|comp| facts.money(comp));
            view.chase = facts.chase(wanted);
            // The board is known from the last fight, so there is none before it.
            view.swaps = facts.swaps(wanted);
            let price = |at: usize| self.names.price(at);
            let spent = view.buy.iter().filter(|buy| buy.affordable);
            let spent: u32 = spent.map(|buy| price(buy.champion)).sum();
            for swap in view.swaps.iter().filter(|swap| swap.price.is_some()) {
                let mut cards = live.shop.iter();
                let slot = cards.position(|card| *card == Card::Champion(swap.new));
                let is_known = view.buy.iter().any(|buy| buy.champion == swap.new);
                if let Some(slot) = slot.filter(|_| !is_known) {
                    view.buy.push(Buy {
                        slot,
                        champion: swap.new,
                        why: Why::Board,
                        affordable: live
                            .gold
                            .is_some_and(|gold| gold >= spent + price(swap.new)),
                    });
                }
            }
            view.misplaced = wanted.and_then(|comp| facts.misplaced(comp));
            view.fits = facts.fits();
            view.plan_b = self
                .chosen
                .and_then(|chosen| facts.plan_b(chosen, &view.fits));
            let hand = self.fate.hand(&live.shop, units, &self.hand, &self.names);
            view.hand = hand.cloned();
        }
        if let Some(cards) = live.offer.as_ref().filter(|_| self.settings.advice) {
            view.best = self.augments.best(cards, comp, &self.names, &live.augments);
        }
        if self.settings.advice && self.augments.shuffles(&live.augments) {
            let wearers = left.as_ref().or(comp);
            view.keep = self.facts().to_keep(wearers, &view.items.builds);
        }
        if let Some(cards) = &live.anvil {
            let advice = self.settings.advice;
            let wearers = left.as_ref().or(comp);
            view.choices = self.facts().choices_of(wearers, cards, advice);
            view.best_item = anvils::best(&view.choices).filter(|_| advice);
        }
        if live.playing && self.settings.rivals && !units.is_empty() {
            view.rivals = rivals::compare(units, &self.others, comp, &self.guide, &self.names);
            view.chance = rivals::overall(&view.rivals);
            if self.hunts() {
                // The partner holds copies back as well.
                let mate = self.mate.as_slice();
                let own = |at: usize| self.hand.copies(at) + rivals::copies(mate, at, &self.names);
                view.threats = rivals::threats(&self.others, own, &self.guide, &self.names);
            }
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
            let mut units = self.placed();
            units.extend(self.things(&units));
            units
        } else {
            Vec::new()
        };
        // An anvil takes the place of the shop.
        let shop = clear && live.anvil.is_none();
        let buy = self.view.buy.iter().filter(|_| shop).map(|buy| Tag {
            slot: buy.slot,
            text: self.reason_for(buy),
            strong: buy.affordable && buy.why < Why::Copy,
        });
        let tags = buy.collect();
        let offer = live.offer.iter().flatten().enumerate();
        let grades = offer.filter_map(|(slot, card)| {
            let at = (*card)?;
            let grade = self.augments.grade(at)?;
            let is_other = self
                .comp()
                .is_some_and(|comp| self.augments.is_for_others(at, comp, &self.names));
            let grade = if is_other { tr("other comp") } else { grade };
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
            items: if clear { self.on_offer() } else { Vec::new() },
            shift: live.shift,
        };
        self.marks.out = !self.settings.shots;
        self.marks.show(own_window, area, drawing);
    }

    /// What to draw on the cards of an anvil.
    fn on_offer(&self) -> Vec<Offered> {
        let cards = self.live.anvil.iter().flatten();
        let all = cards.zip(&self.view.choices).enumerate();
        let all = all.map(|(at, (card, choice))| {
            let champions = choice.champions.iter();
            Offered {
                middle: card.middle,
                tier: choice.tier.clone(),
                makes: choice.makes.clone(),
                champions: champions
                    .map(|at| self.names.champions[*at].id.clone())
                    .collect(),
                strong: self.view.best_item == Some(at),
            }
        });
        all.filter(Offered::says_something).collect()
    }

    /// Whether the board and the shop can be drawn on. When the screen gives no
    /// sign at all, the drawings are better than nothing.
    fn is_clear(&self) -> bool {
        let lost = || {
            let sight = self.sight.as_ref();
            sight.is_none_or(|sight| sight.state.is_lost)
        };
        let is_home = self.live.offer.is_none() && !self.live.away;
        is_home && self.live.clear.unwrap_or_else(lost)
    }

    fn placed(&self) -> Vec<Placed> {
        let spots = self.comp().map_or(&[][..], |comp| &comp.board);
        let wishes = self.augments.wishes(&self.live.augments);
        let hexes = stands::arrange(spots, &self.names, &wishes);
        spots
            .iter()
            .zip(hexes)
            .map(|(spot, [row, col])| {
                let at = self.stands_on(spot);
                let champion = &self.names.champions[at];
                let state = if self.has(at) {
                    State::Held
                } else if self.settings.advice && self.in_shop(at) {
                    State::InShop
                } else {
                    State::Missing
                };
                Placed {
                    row,
                    col,
                    cost: champion.cost,
                    id: champion.id.clone(),
                    items: spot.items.clone(),
                    stars: spot.stars.unwrap_or_default(),
                    state,
                }
            })
            .collect()
    }

    /// The idol of Rock and the instruments of Beach Pop, where nobody stands.
    fn things(&self, units: &[Placed]) -> Vec<Placed> {
        let things = self.comp().into_iter().flat_map(|comp| &comp.things);
        let is_free = |thing: &&Thing| {
            let mut units = units.iter();
            units.all(|unit| [unit.row, unit.col] != [thing.row, thing.col])
        };
        things
            .filter(is_free)
            .map(|thing| Placed {
                row: thing.row,
                col: thing.col,
                cost: 0,
                id: self.names.trait_icon(&thing.from).to_owned(),
                items: Vec::new(),
                stars: 0,
                state: State::Held,
            })
            .collect()
    }

    /// Who belongs on a hex: late in the match a better champion, once it is
    /// bought.
    fn stands_on(&self, spot: &Spot) -> usize {
        let is_late = self.live.level.is_some_and(|level| level >= LATE);
        let mut better = self.late().iter().filter(|one| {
            is_late && one.instead.contains(&spot.champion) && self.has(one.champion)
        });
        better.next().map_or(spot.champion, |one| one.champion)
    }

    /// Why to buy, short enough for a card.
    pub fn reason(&self, why: Why) -> String {
        match why {
            Why::Stars(stars) => "\u{2605}".repeat(stars.into()),
            Why::Unlock(champion) => {
                let name = &self.names.champions[champion].name;
                fill("unlock {name}", &[("name", &name)])
            }
            Why::New => tr("in plan").into(),
            Why::Start => tr("early game").into(),
            Why::Late => tr("late game").into(),
            Why::Copy => tr("copy").into(),
            Why::Pair => tr("pair").into(),
            Why::Board => tr("better board").into(),
        }
    }

    /// The same, and for a better board what makes it better.
    fn reason_for(&self, buy: &Buy) -> String {
        let mut swaps = self.view.swaps.iter();
        let swap = swaps.find(|one| one.new == buy.champion && one.price.is_some());
        match swap.filter(|_| buy.why == Why::Board).map(|one| &one.why) {
            Some(Gain::Step(id, step)) => format!("{step} {}", self.names.trait_name(id)),
            Some(Gain::Plan) => self.reason(Why::New),
            Some(Gain::Late) => self.reason(Why::Late),
            Some(Gain::Place) => tr("free place").into(),
            _ => self.reason(buy.why),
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
        self.see_key(now);
        match game {
            Some(game) => self.look(game, own_window, now),
            None => self.live.playing = false,
        }
        let is_other_key = self.live.open && self.hotkeys.follow(now);
        let sold = self.see_sale(now);
        let stale = std::mem::take(&mut self.stale) || is_other_key;
        if self.live.offer.is_none() {
            self.unfolded = false;
        }
        // It ends by itself.
        let copied = self.copied.is_some();
        if !self.was_copied() {
            self.copied = None;
        }
        let ended = copied != self.copied.is_some();
        let changed = self.take_news() || self.live != before || ended || sold || stale;
        if changed {
            self.think();
        }
        if !self.missing.is_empty() && now.duration_since(self.asked_icons) >= ICONS_AGAIN {
            self.asked_icons = now;
            let missing = std::mem::take(&mut self.missing);
            self.web.icons(&self.guide.version, missing);
        }
        let is_time = now.duration_since(self.checked_version) >= UPDATE_EVERY;
        if !self.live.playing && is_time {
            self.checked_version = now;
            self.look_at_lists(false);
            if self.update.is_none() {
                self.web.update(self.settings.updates);
            }
        }
        changed
    }

    /// Whether the key that sells was pressed since the last look. No other key
    /// is ever asked for, and this one only while the game is in front.
    fn see_key(&mut self, now: Instant) {
        let key = self.sell_key();
        if let Some(key) = key.filter(|_| self.live.playing && self.live.in_front) {
            // SAFETY: a plain call.
            let state = unsafe { GetAsyncKeyState(key.into()) };
            if state != 0 {
                self.till.key = Some(now);
            }
        }
    }

    /// Whether the player may be waiting for the grades of augments.
    pub fn is_offer_near(&self) -> bool {
        let live = &self.live;
        let planned = self.till.planning;
        let new = planned.is_some_and(|since| since.elapsed() < OFFER_COMES);
        let wanted = live.playing && live.in_front && self.settings.augments;
        wanted && live.phase != Some(Phase::Combat) && (new || live.clear == Some(false))
    }

    pub fn pace(&self) -> Pace {
        let live = &self.live;
        let sight = self.sight.as_ref();
        let is_busy = sight.is_some_and(|sight| sight.state.is_busy || sight.state.is_curious);
        if !live.playing {
            WAITING
        } else if self.is_offer_near() {
            CHOOSING
        } else if live.in_front && is_busy {
            BUSY
        } else {
            CALM
        }
    }

    /// Something besides the shop has changed a moment ago.
    pub fn is_curious(&self) -> bool {
        self.sight
            .as_ref()
            .is_some_and(|sight| sight.state.is_curious)
    }

    /// Asks for a look at the shop only. A player who rolls buys a card and
    /// takes it out of sight within half a second.
    pub fn quick_look(&mut self, own_window: Option<&RECT>) {
        self.see_key(Instant::now());
        let live = &self.live;
        if live.clear != Some(true) || live.away || live.anvil.is_some() {
            return;
        }
        if let (Some(game), Some(sight)) = (screen::game_window(), &mut self.sight) {
            sight.look(self.match_number, game, own_window, What::Shop);
        }
    }

    /// Takes in what was seen since the last time. Tells whether anything is
    /// different now.
    pub fn hear(&mut self) -> bool {
        let now = Instant::now();
        let mut before = None;
        while let Some(report) = self.sight.as_mut().and_then(Sight::hear) {
            // The match may be over by now, or another one.
            if report.number != self.match_number || !self.live.playing {
                continue;
            }
            if let Some((cards, slot, is_still)) = report.pointed
                && self.live.offer.is_some()
            {
                self.choice.point(&cards, slot, is_still, now);
            }
            let seen = match report.seen {
                Ok(seen) => {
                    if report.is_whole && self.problem.take().is_some() {
                        self.stale = true;
                    }
                    seen
                }
                Err(problem) if report.is_whole => {
                    self.stale |= self.problem.as_ref() != Some(&problem);
                    self.problem = Some(problem);
                    continue;
                }
                Err(_) => continue,
            };
            if seen.is_empty() {
                continue;
            }
            before.get_or_insert_with(|| self.live.clone());
            for new in seen {
                // The look may be older than the fight.
                if self.till.fighting && matches!(new, Seen::Offer(Some(_))) {
                    continue;
                }
                self.take_in(new, now);
            }
        }
        let sold = before.is_some() && self.see_sale(now);
        let is_new = before.is_some_and(|before| before != self.live);
        let changed = std::mem::take(&mut self.stale) || sold || is_new;
        if changed {
            self.think();
        }
        changed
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
            self.match_start = now;
            self.cheap = 0;
            self.choice = Choosing::default();
            self.live = Live {
                open: true,
                in_front: self.live.in_front,
                ..Live::default()
            };
            self.hand = Hand::default();
            self.till = Till::default();
            self.placed = items::Placed::default();
            self.board_since = None;
            self.others.clear();
            self.mate = None;
            self.history.clear();
            self.partner = Partner::default();
            self.lobby.clear();
            stats.names.clear();
            if let Some(sight) = &self.sight {
                sight.forget();
            }
        }
        self.live.playing = current.running;
        if !current.running {
            // Nobody is remembered longer than the match.
            self.lobby.clear();
            stats.names.clear();
            // The next match starts from nothing. A comp that was chosen for it
            // has not been played yet.
            if self.settings.is_played && !self.settings.keep_comp {
                self.change(|settings| settings.comp = None);
            }
            return;
        }
        if self.settings.comp.is_some() && !self.settings.is_played {
            self.settings.is_played = true;
            self.settings.save();
        }
        self.till.fighting = current.phase == Some(Phase::Combat);
        if self.live.phase != current.phase && current.phase == Some(Phase::Planning) {
            self.till.begin(now);
        }
        self.live.phase = current.phase;
        self.live.queue = current.queue.or(self.live.queue);
        if self.live.queue == Some(TOCKERS) {
            self.live.encounter = None;
        }
        if let Some(mut table) = stats.follow(current) {
            self.hand.see_board(&table.own.units, &self.names);
            self.live.queue = self.live.queue.or(table.own.queue);
            if self.live.queue == Some(DOUBLE_UP) {
                self.mate = self.partner.take_out(table.own.hp, &mut table.others);
            }
            // Everything that was put on since the last fight is in there.
            self.placed = items::Placed::default();
            self.board_since = Some(now);
            self.live.own = Some(table.own);
            self.others = table.others;
            self.stale = true;
        }
        self.meet();
        let fighting = self.live.phase == Some(Phase::Combat);
        if fighting {
            self.see_offer(None, now);
        }
        // Little changes during a fight.
        self.looks = self.looks.wrapping_add(1);
        if fighting && !self.looks.is_multiple_of(2) {
            return;
        }
        let opening = match self.live.round {
            Some(round) => round == FIRST,
            None => now.duration_since(self.match_start) < OPENING,
        };
        let search = opening && self.live.encounter.is_none() && self.has_encounters();
        let wants = Wants {
            offer: self.settings.augments && !fighting,
            cards: self.live.offer,
            anvils: self.settings.augments,
            bench: self.settings.advice,
            taken: self.settings.augments && self.choice.is_open(now),
            encounters: search,
            tockers: self.live.queue == Some(TOCKERS),
            hurry: self.is_offer_near(),
        };
        if let Some(sight) = &mut self.sight {
            sight.look(self.match_number, game, own_window, What::All(wants));
        }
    }

    /// Items that a champion wore in the last fight are back on the bench, as it
    /// was sold or a remover was used. Returns the bench before that with them,
    /// so that nobody takes them for new ones.
    fn see_undressed(&mut self, before: &Held, after: &Held, now: Instant) -> Held {
        let mut before = before.clone();
        let count = |held: &Held, id: &str| held.get(id).copied().unwrap_or(0);
        let is_used = |id: &String| {
            let golden = id.contains("Golden") || count(after, id) < count(&before, id);
            golden && self.names.kind(id) == Some(Kind::Remover)
        };
        let sure = self.till.was_paid(now) || before.keys().any(is_used);
        if let Some(own) = &mut self.live.own {
            for id in items::undress(&mut own.units, &before, after, sure) {
                *before.entry(id).or_default() += 1;
            }
        }
        before
    }

    /// A duplicator that is gone from the bench has copied somebody, most likely
    /// the champion that it is meant for. One that is back soon was only moved.
    fn see_copy(&mut self, after: &Held, now: Instant) {
        let none = Held::new();
        let before = self.live.items.as_ref().unwrap_or(&none);
        let count = |held: &Held, id: &str| held.get(id).copied().unwrap_or(0);
        let limit = |id: &str| match self.names.kind(id) {
            Some(Kind::Duplicator(limit)) => Some(limit),
            _ => None,
        };
        let less = |id: &&String| count(after, id) < count(before, id);
        let used = before.keys().filter(less).find_map(|id| limit(id));
        let more = |id: &&String| count(after, id) > count(before, id);
        let back = after.keys().filter(more).any(|id| limit(id).is_some());
        if let Some(limit) = used {
            let meant = self.facts().copied(self.comp(), limit);
            if let Some((champion, stars, missing)) = meant {
                // Nobody uses one for three stars before the last copy, so one
                // more was bought unseen. The next fight tells for sure.
                let last = stars == 3 && missing == 2;
                let copies = if last { 2 } else { 1 };
                (0..copies).for_each(|_| self.hand.copy(champion));
                self.doubled = Some((champion, copies, now));
            }
        } else if back
            && let Some((champion, copies, since)) = self.doubled.take()
            && now.duration_since(since) < items::MOVED
        {
            (0..copies).for_each(|_| self.hand.undo_copy(champion));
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
            Seen::Encounter(at) => self.live.encounter = Some(at),
            Seen::Cheaper => {
                self.cheap += 1;
                let is_open = self.live.encounter.is_none() && self.has_encounters();
                if is_open && self.cheap >= CHEAP_READS {
                    self.live.encounter = self.encounters.by_id(CHEAPER_LEVELS);
                }
            }
            Seen::Clear(clear) => self.live.clear = Some(clear),
            Seen::Away(away) => {
                self.live.away = away;
                self.till.back = (!away).then_some(now);
            }
            Seen::Shift(shift) => self.live.shift = shift,
            Seen::Offer(offer) => self.see_offer(offer, now),
            Seen::Taken(ids) => {
                let found = ids.iter().filter_map(|id| self.augments.by_id(id));
                self.choice.confirm(&found.collect::<Vec<_>>());
                self.tell_choices();
            }
            Seen::Anvil(cards) => self.live.anvil = cards,
            Seen::Items(items) => {
                let known = self.live.items.clone();
                let new_board = self.board_since.is_some_and(|at| now - at < BOARD_IS_NEW);
                if let Some(before) = &known.filter(|_| !new_board) {
                    let count = |held: &Held| held.values().map(|&count| usize::from(count)).sum();
                    let (old, left): (usize, usize) = (count(before), count(&items));
                    if old.saturating_sub(left) <= FAST_HANDS {
                        let before = &self.see_undressed(before, &items, now);
                        let (names, advice) = (&self.names, &self.view.items);
                        let meant = |id: &str| advice.meant(id, names);
                        self.placed.see(before, &items, names, meant, now);
                        self.see_copy(&items, now);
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
            Seen::Free(free) => self.live.free = free,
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
            Seen::Bought(cards) => {
                self.stale |= self.hand.buy(&cards);
                for (card, who) in self.live.shop.iter_mut().zip(cards) {
                    if who.is_some_and(|who| *card == Card::Champion(who)) {
                        *card = Card::Empty;
                    }
                }
            }
            Seen::Level(level) => {
                self.live.level = level.map(|(level, _)| level);
                self.live.xp = level.and_then(|(_, xp)| xp);
            }
        }
    }

    fn see_offer(&mut self, offer: Option<Cards>, now: Instant) {
        match &offer {
            Some(cards) => {
                let new = self.choice.open(cards);
                let ids = new.iter().filter_map(|at| self.augments.id(*at));
                let icons: Vec<_> = ids.map(|id| ("tft-augment", id.to_owned())).collect();
                if !icons.is_empty() {
                    self.web.icons(&self.guide.version, icons);
                }
            }
            None if self.live.offer.is_some() => {
                let once = self.live.queue != Some(TOCKERS);
                self.choice.close(now, self.live.round, once);
            }
            None => return,
        }
        self.live.offer = offer;
        self.tell_choices();
    }

    fn tell_choices(&mut self) {
        self.live.offered = self.choice.offered();
        self.live.augments = self.choice.taken();
    }

    /// The player corrects what was taken.
    pub fn set_augment(&mut self, at: usize) {
        self.choice.correct(at);
        self.tell_choices();
        self.think();
    }

    /// Takes sold champions out of the hand. Tells whether there were any.
    fn see_sale(&mut self, now: Instant) -> bool {
        let Some((gold, proof)) = self.till.sold(now) else {
            return false;
        };
        let units = self.live.own.as_ref().map_or(&[][..], |own| &own.units[..]);
        let comp = self.chosen.and_then(|at| self.guide.comps.get(at));
        let gone = self.hand.see_sale(gold, proof, units, comp, &self.names);
        !gone.is_empty()
    }

    pub fn is_traced(&self) -> bool {
        self.trace.is_some()
    }

    /// Copies of the screen so far.
    fn grabs(&self) -> u32 {
        self.sight.as_ref().map_or(0, |sight| sight.state.grabs)
    }

    /// The trace lags behind the looks that found nothing new.
    pub fn is_trace_old(&self) -> bool {
        self.is_traced() && self.grabs() >= self.traced + 5
    }

    /// Everything that is known, for tests. Holds no names of players.
    pub fn write_trace(&mut self, panel: &Value) {
        self.traced = self.grabs();
        let live = &self.live;
        if let Some(path) = &self.trace {
            let state = json!({
                "playing": live.playing,
                "queue": live.queue,
                "panel": panel,
                "phase": live.phase.map(|phase| format!("{phase:?}")),
                "clear": live.clear,
                "away": live.away,
                "shift": live.shift,
                "round": live.round.map(|round| round.to_string()),
                "level": live.level,
                "xp": live.xp,
                "gold": live.gold,
                "free": live.free,
                "shop": self.shop_names(),
                "late": self.late().iter().map(|one| {
                    (&self.names.champions[one.champion].name, one.level, one.instead.len())
                }).collect::<Vec<_>>(),
                "pinned": self.settings.pinned.len(),
                "copies": self.hand.all().map(|(at, copies)| {
                    (&self.names.champions[at].name, copies)
                }).collect::<BTreeMap<_, _>>(),
                "hp": live.own.as_ref().map(|own| own.hp),
                "units": live.own.as_ref().map(|own| own.units.len()),
                "grabs": self.grabs(),
                "quick": self.sight.as_ref().map(|sight| sight.state.is_quick),
                "reads": self.sight.as_ref().map(|sight| sight.state.texts),
                "comp": self.comp().map(|comp| &comp.name),
                "comps": self.guide.comps.len(),
                "bunny": self.guide.comps.iter().filter(|one| one.family.is_some()).count(),
                "bunny_look": format!("{:?}", self.looks_at_lists[BUNNY_LIST]),
                "duo_look": format!("{:?}", self.looks_at_lists[DUO_LIST]),
                "duo": (0..self.guide.comps.len()).filter_map(|at| {
                    Some((self.guide.comps[at].key(), self.guide.duo(at)?.tier))
                }).collect::<BTreeMap<_, _>>(),
                "worn": self.guide.worn_count(),
                "chase": self.view.chase.as_ref().map(|one| {
                    let name = &self.names.champions[one.champion].name;
                    json!([name, one.need, one.others, one.of, one.is_open, one.chance])
                }),
                "threats": self.view.threats.iter().map(|one| {
                    (&self.names.champions[one.champion].name, one.copies, one.stops)
                }).collect::<Vec<_>>(),
                "home": self.region().map(|region| region.slug),
                "sells": self.sell_key(),
                // Only how many, never who.
                "lobby": self.lobby.iter().map(|guest| {
                    let profile = guest.profile.as_ref();
                    json!([profile.is_some(), profile.and_then(Option::as_ref).map(|one| {
                        (one.boards.len(), one.one_trick().map(|at| &self.names.champions[at].name))
                    })])
                }).collect::<Vec<_>>(),
                "groups": (0..self.guide.comps.len()).filter(|at| {
                    self.guide.lead(*at) == *at
                }).count(),
                "drawn_things": self.things(&self.placed()).len(),
                "things": self.guide.comps.iter().filter(|one| !one.things.is_empty()).count(),
                "buy": self.buys(";"),
                "unlock": self.view.unlocks.iter().map(|one| {
                    format!("{}: {}", self.names.champions[one.champion].name, one.now)
                }).collect::<Vec<_>>(),
                "plan_level": self.view.level,
                "offer": live.offer.map(|cards| cards.map(|card| {
                    card.map(|at| (self.augments.name(at), self.augments.grade(at)))
                })),
                "best": self.view.best,
                "augments": live.augments.iter().map(|at| self.augments.name(*at))
                    .collect::<Vec<_>>(),
                "keep": self.view.keep,
                "spare": self.view.spare.as_ref().map(|one| {
                    let name = |at: usize| &*self.names.champions[at].name;
                    let instead: Vec<_> = one.instead.iter().map(|at| name(*at)).collect();
                    json!([one.emblem, name(one.champion), instead])
                }),
                "stands": self.placed().iter().map(|unit| [unit.row, unit.col])
                    .collect::<Vec<_>>(),
                "anvil": live.anvil.iter().flatten().zip(&self.view.choices).map(|(card, one)| {
                    let names = one.champions.iter();
                    let names = names.map(|at| &self.names.champions[*at].name);
                    json!([card.id, one.tier, names.collect::<Vec<_>>(), one.makes, card.middle])
                }).collect::<Vec<_>>(),
                "best_item": self.view.best_item,
                "items": live.items,
                "build": self.view.items.builds.iter().map(|one| {
                    let name = &self.names.champions[one.champion].name;
                    format!("{} ({name})", self.names.item(&one.item))
                }).collect::<Vec<_>>(),
                "choices": self.view.items.builds.iter().map(|one| {
                    json!([format!("{:?}", one.why), one.others])
                }).collect::<Vec<_>>(),
                "gives": self.view.items.gives.iter().map(|one| {
                    let name = one.champion.map(|at| &self.names.champions[at].name);
                    json!([one.item, name, format!("{:?}", one.cause)])
                }).collect::<Vec<_>>(),
                "against": self.view.against.iter().map(|(_, source)| format!("{source:?}"))
                    .collect::<Vec<_>>(),
                "encounter": live.encounter.map(|at| &self.encounters.list()[at].name),
                "needed": self.needed,
                "why": self.view.fits.iter().map(|fit| fit.why.len()).collect::<Vec<_>>(),
                "covered": self.view.items.covered,
                "next": self.view.items.next,
                "money": self.view.money.as_ref().map(|money| match money {
                    Money::Save(missing) => json!({ "save": missing }),
                    Money::Push { level, price, spend, waits, done } => json!({
                        "push": level, "price": price, "spend": spend, "waits": waits,
                        "done": done,
                    }),
                    Money::Roll { aims, any, rolls, spend, .. } => json!({
                        "roll": self.names.champions[aims[0].champion].name,
                        "stars": aims[0].stars, "need": aims[0].need, "then": aims[0].then,
                        "chance": aims[0].chance.next, "any": any, "rolls": rolls,
                        "spend": spend, "aims": aims.iter().map(|one| {
                            (&self.names.champions[one.champion].name, one.need, one.chance.next)
                        }).collect::<Vec<_>>(),
                    }),
                }),
                "swaps": self.view.swaps.iter().map(|one| {
                    let name = |at: usize| &self.names.champions[at].name;
                    json!([one.out.map(name), name(one.new), format!("{:?}", one.why), one.price])
                }).collect::<Vec<_>>(),
                "misplaced": self.view.misplaced.as_ref().map(|one| {
                    let name = |at: usize| &self.names.champions[at].name;
                    json!([name(one.from), name(one.to), one.items, one.sell, one.remover])
                }),
                "fits": self.view.fits.iter().map(|fit| &self.guide.comps[fit.comp].name)
                    .collect::<Vec<_>>(),
                "past": self.history.len(),
                "copied": self.was_copied(),
                "lists": format!("{:?}", self.lists()),
                "version": format!("{:?}", self.version),
                "patch": self.patch.map(|patch| patch.to_string()),
                "update": self.update.as_ref().map(|update| format!("{update:?}")),
                "hidden": self.hidden,
                "out": self.marks.out,
                // No names here, only numbers.
                "chance": self.view.chance,
                "rivals": self.view.rivals.iter()
                    .map(|one| {
                        let carry = one.carry.map(|at| &self.names.champions[at].name);
                        let damage = one.damage.map(Damage::name);
                        (one.hp, one.chance, one.shared, damage, carry, one.units.len())
                    })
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
            format!("{name} ({})", self.reason_for(buy))
        });
        buys.collect::<Vec<_>>().join(separator)
    }
}

pub fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Planning => tr("Planning"),
        Phase::Combat => tr("Combat"),
    }
}

pub fn mode(queue: u64) -> String {
    match queue {
        1090 => "Normal".into(),
        1100 => "Ranked".into(),
        HYPER_ROLL => "Hyper Roll".into(),
        DOUBLE_UP => "Double Up".into(),
        TOCKERS => "Tocker's Trials".into(),
        other => fill("Queue {other}", &[("other", &other)]),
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
        assert_eq!(till.sold(at(23)), Some((2, Proof::Calm)));
        assert_eq!(till.sold(at(24)), None);
        till.earn(6, at(30));
        till.planning = Some(at(31));
        assert_eq!(till.sold(at(40)), None);
        // With the price on the screen there is nothing to wait for.
        till.price = Some((3, at(41)));
        till.earn(3, at(42));
        assert_eq!(till.sold(at(42)), Some((3, Proof::Price(3))));
        assert_eq!(till.sold(at(50)), None);
        // Two in a row are two sales.
        till.earn(3, at(51));
        till.earn(4, at(52));
        assert_eq!(till.sold(at(53)), None);
        assert_eq!(till.sold(at(54)), Some((3, Proof::Calm)));
        assert_eq!(till.sold(at(54)), None);
        assert_eq!(till.sold(at(55)), Some((4, Proof::Calm)));
        // Whatever came in during a visit to another board is no sale.
        till.back = Some(at(60));
        till.earn(9, at(61));
        assert_eq!(till.sold(at(70)), None);
        till.earn(3, at(80));
        assert_eq!(till.sold(at(83)), Some((3, Proof::Calm)));
        // A fight pays for a win, and orbs fall. The key still tells.
        till.fighting = true;
        till.earn(1, at(90));
        assert_eq!(till.sold(at(95)), None);
        till.key = Some(at(96));
        till.earn(1, at(96));
        assert_eq!(till.sold(at(96)), Some((1, Proof::Key)));
    }

    /// The key tells about a sale at once, also right after the round has paid.
    #[test]
    fn a_key_that_sells_leaves_no_doubt() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut till = Till::default();
        till.begin(start);
        till.key = Some(at(1));
        till.earn(9, at(1));
        assert_eq!(till.sold(at(1)), None);
        till.earn(3, at(2));
        assert_eq!(till.sold(at(2)), Some((3, Proof::Key)));
        // Long after the key it is any other gold.
        till.earn(3, at(4));
        assert_eq!(till.sold(at(4)), None);
        assert_eq!(till.sold(at(30)), None);
    }

    #[test]
    fn another_language_changes_all_names() {
        let mut engine = Engine::new(|| {});
        engine.settings = Settings::default();
        engine.translate();
        let at = engine.names.recipes.keys().next().unwrap().clone();
        let english = engine.names.item(&at);
        engine.settings.language = "pl";
        engine.translate();
        let polish = engine.names.item(&at);
        assert_ne!(english, polish);
        assert_eq!(phase_name(Phase::Combat), "Walka");
        engine.settings.language = "en";
        engine.translate();
        assert_eq!(engine.names.item(&at), english);
    }
}
