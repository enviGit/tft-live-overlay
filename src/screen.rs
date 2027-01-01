//! Small parts of the game's window: round, level, gold and shop. A part is
//! read only after it changed. Round and gold are read by the shape of their
//! digits, everything else with the text recognition of Windows, which is the
//! expensive step. Never touches the game process.

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, ClientToScreen, CreateCompatibleBitmap,
            CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HALFTONE,
            ReleaseDC, SRCCOPY, SelectObject, SetStretchBltMode, StretchBlt,
        },
        UI::WindowsAndMessaging::{
            FindWindowExW, FindWindowW, GWL_EXSTYLE, GetClientRect, GetCursorPos,
            GetForegroundWindow, GetWindowLongPtrW, GetWindowTextW, SetWindowDisplayAffinity,
            SetWindowLongPtrW, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_LAYERED,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    anvils::{self, Anvils},
    augments::{Augments, Cards},
    bench::Bench,
    digits,
    encounters::Encounters,
    glance::{Bought, Glance, Glimpse, Note},
    names::Names,
    ocr::{Line, Ocr, Word},
};

/// A part of the game's window, as fractions of its size.
#[derive(Clone, Copy)]
pub struct Part {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Part {
    fn moved(self, x: f32) -> Self {
        Self {
            x: self.x + x,
            ..self
        }
    }
}

const fn part(x: f32, y: f32, w: f32, h: f32) -> Part {
    Part { x, y, w, h }
}

// Places and sizes come from recorded games. The whole interface sits a little
// to the left in Tocker's Trials and moves again after an augment, so the
// places at the bottom are those of a ranked match, and `Eyes` adds the shift.
/// The round stands on the left in Tocker's Trials, more so from stage 2 on.
const ROUND: Part = part(0.335, 0.0, 0.135, 0.036);
/// Everything at the bottom that is read all the time, however it is shifted:
/// the bar, the names in the shop and the button for new cards. One copy of it
/// costs less than one of each.
const BOTTOM: Part = part(0.11, 0.812, 0.71, 0.186);
/// The bar above the shop with the level and the gold, however it is shifted.
const BAR: Part = part(0.11, 0.812, 0.49, 0.036);
const LEVEL: Part = part(0.14, 0.812, 0.10, 0.036);
const GOLD: Part = part(0.43, 0.812, 0.17, 0.036);
/// The row of names at the bottom of the shop.
const SHOP: Part = part(0.24, 0.958, 0.54, 0.040);
/// "Sell for 8g" takes the place of the shop while a champion is dragged.
const SALE: Part = part(0.36, 0.905, 0.20, 0.042);
/// The names on the cards of an augment choice, and all of the cards.
const OFFER_NAMES: Part = part(0.18, 0.465, 0.64, 0.085);
const OFFER: Part = part(0.18, 0.25, 0.64, 0.50);
/// Middles of the cards, and how far their text goes to each side.
pub const OFFER_CARDS: [f32; 3] = [0.2757, 0.5, 0.7236];
const OFFER_TEXT: f32 = 0.066;
/// Half the width of a card, and from where to where it can be clicked.
const OFFER_HALF: f32 = 0.10;
const OFFER_CLICKS: [f32; 2] = [0.20, 0.76];
/// The names on the cards of an anvil or a chest, which take the place of the
/// shop together with the bar above it. Nothing else is written on the cards.
const ANVIL: Part = part(0.20, 0.898, 0.61, 0.039);
/// Text is this bright in every colour, unlike the moving cards behind it.
const LIGHT: u8 = 120;
/// The box under the round that tells in round 1-1 what is special in this
/// match. It has up to four lines and grows downwards.
const ENCOUNTER: Part = part(0.385, 0.072, 0.23, 0.115);
/// The row of items at the left edge. The icons of the traits stand next to it.
const ITEMS: Part = part(0.0, 0.15, 0.029, 0.65);
/// The icons of the augments that were taken, in a row on the game itself. It is
/// centred, and stands a little further right in some fights. Little room above
/// and below keeps other icons from matching a part of one.
const TAKEN: Part = part(0.222, 0.2065, 0.09, 0.041);
/// Side of such an icon on a screen with 1080 lines.
const TAKEN_SIDE: f32 = 38.0;
/// The button for new cards. Its price stands behind a coin, and a number at the
/// right tells how many times it is free.
const REROLL: Part = part(0.169, 0.937, 0.070, 0.052);
const REROLL_PRICE: Part = part(0.1704, 0.9635, 0.0235, 0.0225);
const REROLL_FREE: Part = part(0.2205, 0.9385, 0.0165, 0.0185);
/// The button that leads back to the own board stands in place of the shop while
/// the board of somebody else is in sight. This is its plain part at the left.
const BACK: Part = part(0.4427, 0.888, 0.047, 0.042);
/// Its colour is the same in every arena: blue, green and red.
const BACK_PAINT: [u8; 3] = [92, 65, 37];
const BACK_MATCH: u8 = 18;
/// Looks without the button and without the gold until it counts as gone. The
/// mouse on it changes its colour.
const BACK_LASTS: u8 = 3;
const WHOLE: Part = part(0.0, 0.0, 1.0, 1.0);
/// Middle of the coin and the gold in a ranked match.
const GOLD_MIDDLE: f32 = 0.4958;
/// A smaller move is an error of the measurement.
const LEAST_SHIFT: f32 = 0.0015;
/// Height of the digits on a screen with 1080 lines, which is as much as is
/// ever taken from the screen for them.
const LINES: f32 = 1080.0;
const ROUND_DIGIT: f32 = 13.5;
const GOLD_DIGIT: f32 = 16.0;
const PRICE_DIGIT: f32 = 13.4;
const FREE_DIGIT: f32 = 12.4;
/// Text darker than this has a menu in front: augments or the Team Planner.
const BRIGHT_ROUND: u8 = 145;
const BRIGHT_GOLD: u8 = 165;
/// Looks without any number until the interface counts as covered.
const BLIND: u32 = 2;
/// Looks after which a number that is gone is forgotten.
const PATIENCE: u32 = 6;
/// Longest side on a 1080p screen; more pixels bring nothing.
const OFFER_SIDE: u32 = 2460;
const ITEMS_SIDE: u32 = 750;
const ENCOUNTER_SIDE: u32 = 900;
const BACK_SIDE: u32 = 90;
/// Items are looked at only every third time, unless they have just changed.
const ITEMS_EVERY: u32 = 3;
const REROLL_EVERY: u32 = 2;
/// The ground around the icons keeps moving, so there is no change to wait for.
const TAKEN_EVERY: u32 = 5;
/// The box with the encounter fades, and its text stays for several seconds.
const ENCOUNTER_EVERY: u32 = 2;
/// The encounter that takes this much XP off each level.
pub const CHEAPER: u32 = 2;
/// All of the cards are searched after so many tries with the names alone.
const WHOLE_EVERY: u32 = 3;
/// Quick looks at the shop go on for so long after it changed in a fight.
const BUSY: Duration = Duration::from_secs(3);
/// Names and numbers change from one picture of the game to the next, without
/// steps in between. Two looks that agree are enough, unless both of them show
/// the same picture.
const SETTLES: Duration = Duration::from_millis(50);
/// Empty space around the text. OCR misses text at the very edge.
const PADDING: u32 = 30;
/// Cards of the shop: where the first one starts and how wide each of them is,
/// as fractions of the window's width.
pub const CARDS: usize = 5;
pub const FIRST_CARD: f32 = 0.2475;
pub const CARD_WIDTH: f32 = 0.1055;
/// Difference in brightness that only text on a card has.
const WITH_TEXT: u8 = 80;
/// The interface of Tocker's Trials compared with a ranked match.
const TOCKERS_SHIFT: f32 = -0.0188;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Round {
    pub stage: u8,
    pub round: u8,
}

impl Round {
    /// "3-2" and "4+", the first round of stage 4, as levelling plans have them.
    pub fn of_step(text: &str) -> Option<Self> {
        let (stage, rest) = text.split_once(['-', '+'])?;
        let digits = rest.trim_start_matches(|c: char| !c.is_ascii_digit());
        let digits = digits.split(|c: char| !c.is_ascii_digit()).next()?;
        let first = text.contains('+') && !text.contains('-');
        Some(Self {
            stage: stage.trim().parse().ok()?,
            round: if first { 1 } else { digits.parse().ok()? },
        })
    }
}

impl std::fmt::Display for Round {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", self.stage, self.round)
    }
}

/// Something new on the screen.
#[derive(Debug, PartialEq)]
pub enum Seen {
    Round(Round),
    /// Nothing when it is there but cannot be read: better than an old number.
    Level(Option<(u8, Option<u32>)>),
    /// The next level costs less XP than usual.
    Cheaper,
    /// What is special in this match, as a place in `Encounters`.
    Encounter(usize),
    Gold(Option<u32>),
    /// Rerolls that cost nothing.
    Free(u32),
    Shop(Shop),
    /// Cards that are gone, noticed before the shop was read again.
    Bought(Bought),
    /// A champion is being dragged, and this is what a sale would bring.
    Sale(Option<u32>),
    /// None when the choice is over.
    Offer(Option<Cards>),
    /// The same for the items of an anvil or a chest.
    Anvil(Option<Vec<anvils::Card>>),
    /// Whether the interface is in sight, with no menu in front of the board.
    Clear(bool),
    /// Whether the board of somebody else is in sight.
    Away(bool),
    /// How far the interface is moved sideways, as a part of the width.
    Shift(f32),
    /// How many there are of each item on the bench.
    Items(BTreeMap<String, u8>),
    /// Augments whose icons stand on the game, by id.
    Taken(Vec<String>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Card {
    /// Bought, or the shop is not in sight.
    #[default]
    Empty,
    /// There is a name that could not be read.
    Unread,
    /// Place in `Names`.
    Champion(usize),
}

/// The five cards from left to right.
pub type Shop = [Card; CARDS];

/// The game's window. For tests a window with a given title takes its place.
pub fn game_window() -> Option<HWND> {
    if let Ok(title) = std::env::var("TFT_LIVE_WINDOW") {
        // SAFETY: the title outlives the call.
        return unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(title)) }.ok();
    }
    let mut last = None;
    loop {
        // SAFETY: plain queries. The title comes from Windows, not from the game.
        let window =
            unsafe { FindWindowExW(None, last, w!("UnrealWindow"), PCWSTR::null()) }.ok()?;
        let mut title = [0; 64];
        let length = unsafe { GetWindowTextW(window, &mut title) } as usize;
        let title = String::from_utf16_lossy(&title[..length.min(64)]);
        if title.trim().starts_with("TFT") || title.contains("Teamfight Tactics") {
            return Some(window);
        }
        last = Some(window);
    }
}

/// Something else may be in front of the game. Tests bring their own window.
pub fn in_front(game: HWND) -> bool {
    // SAFETY: a plain query.
    unsafe { GetForegroundWindow() == game || std::env::var_os("TFT_LIVE_WINDOW").is_some() }
}

/// Where the inside of the window is on the screen.
pub fn area(window: HWND) -> Option<RECT> {
    let (mut inside, mut corner) = (RECT::default(), POINT::default());
    // SAFETY: both structs outlive the calls.
    unsafe {
        GetClientRect(window, &mut inside).ok()?;
        if !ClientToScreen(window, &mut corner).as_bool() {
            return None;
        }
    }
    (inside.right > 0 && inside.bottom > 0).then_some(RECT {
        left: corner.x,
        top: corner.y,
        right: corner.x + inside.right,
        bottom: corner.y + inside.bottom,
    })
}

fn place(area: &RECT, part: Part) -> RECT {
    let (width, height) = (
        (area.right - area.left) as f32,
        (area.bottom - area.top) as f32,
    );
    let left = area.left + (part.x * width) as i32;
    let top = area.top + (part.y * height) as i32;
    RECT {
        left,
        top,
        right: left + ((part.w * width) as i32).max(1),
        bottom: top + ((part.h * height) as i32).max(1),
    }
}

/// The card of an augment choice under the pointer.
pub fn pointed_card(game: HWND) -> Option<usize> {
    let area = area(game)?;
    let mut point = POINT::default();
    // SAFETY: the struct outlives the call.
    unsafe { GetCursorPos(&mut point) }.ok()?;
    let part = |at: i32, start: i32, end: i32| (at - start) as f32 / (end - start) as f32;
    let (x, y) = (
        part(point.x, area.left, area.right),
        part(point.y, area.top, area.bottom),
    );
    let on_cards = (OFFER_CLICKS[0]..OFFER_CLICKS[1]).contains(&y);
    let mut cards = OFFER_CARDS.iter();
    cards
        .position(|middle| (x - middle).abs() < OFFER_HALF)
        .filter(|_| on_cards)
}

/// Takes a window out of every picture of the screen, so that the program sees
/// the game behind it. Works from Windows 10 2004 on. Tells whether it is out.
///
/// Windows 10 refuses this for a window that was painted with
/// `UpdateLayeredWindow`, unless it is visible and becomes a layered window
/// anew. That takes its picture away, so the caller has to paint it again.
pub fn keep_out(window: HWND, out: bool) -> bool {
    let affinity = if out {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    // SAFETY: plain calls for a window of this thread.
    let done = unsafe {
        SetWindowDisplayAffinity(window, affinity).is_ok() || {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            SetWindowLongPtrW(window, GWL_EXSTYLE, style & !(WS_EX_LAYERED.0 as isize));
            SetWindowLongPtrW(window, GWL_EXSTYLE, style);
            SetWindowDisplayAffinity(window, affinity).is_ok()
        }
    };
    done && out
}

/// How much smaller the numbers are taken from the screen, and how high they
/// are then, compared with a screen of 1080 lines.
fn size(area: &RECT) -> (f32, f32) {
    let lines = (area.bottom - area.top) as f32;
    let fit = (LINES / lines).min(1.0);
    (fit, lines * fit / LINES)
}

pub fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Remembers how a part looked and tells when it is worth reading.
#[derive(Default)]
struct Watch {
    last: Vec<u8>,
    /// Since when it looks like that.
    since: Option<Instant>,
    read: Vec<u8>,
    moving_since: Option<Instant>,
    /// Reads in a row that gave nothing.
    misses: u32,
    last_read: Option<Instant>,
    /// It was read only once since it changed.
    is_new: bool,
}

/// Something that keeps moving, such as an animation, is read this often.
const MOVING: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(8);
/// The player waits for the grades of the augments.
const HASTE: Duration = Duration::from_millis(500);
/// Reads of the same cards in a row.
const TRIES: u32 = 4;

impl Watch {
    /// True when the part changed and has settled, or could not be read before
    /// and deserves another try.
    fn is_due(&mut self, look: Vec<u8>, now: Instant) -> bool {
        self.is_due_within(look, now, MOVING, LONGEST_WAIT)
    }

    /// `moving` and `longest` are the waits for something that keeps moving, and
    /// for something that could not be read again and again.
    fn is_due_within(
        &mut self,
        look: Vec<u8>,
        now: Instant,
        moving: Duration,
        longest: Duration,
    ) -> bool {
        let moved = differ(&self.last, &look);
        let since = self.since.filter(|_| !moved).unwrap_or(now);
        self.since = Some(since);
        let settled = !moved && now.duration_since(since) >= SETTLES;
        self.last = look;
        let rested = |wait: Duration| {
            self.last_read
                .is_none_or(|last| now.duration_since(last) >= wait)
        };
        let retry = Duration::from_millis(400 << self.misses.min(5)).min(longest);
        let due = if !differ(&self.read, &self.last) {
            self.moving_since = None;
            self.misses > 0 && rested(retry)
        } else if settled {
            // Changes that keep giving nothing are not worth every tick.
            self.misses < 3 || rested(moving)
        } else {
            let since = *self.moving_since.get_or_insert(now);
            now.duration_since(since) >= moving && rested(retry)
        };
        if due {
            self.read.clone_from(&self.last);
            self.moving_since = None;
            self.last_read = Some(now);
            self.is_new = true;
        }
        due
    }

    /// True once, a moment after a read. What has just come may still shine, and
    /// too little changes then for another read.
    fn is_worth_a_second_look(&mut self, now: Instant) -> bool {
        let rested = self
            .last_read
            .is_some_and(|last| now.duration_since(last) >= MOVING);
        let due = self.is_new && rested;
        if due {
            self.is_new = false;
        }
        due
    }

    /// It looks different from what was read.
    fn is_open(&self) -> bool {
        differ(&self.read, &self.last)
    }

    /// It has changed a moment ago, and the next look may find it at rest.
    /// Something that keeps moving is not worth it.
    fn is_settling(&self, now: Instant) -> bool {
        self.is_open()
            && self
                .moving_since
                .is_some_and(|since| now.duration_since(since) < SETTLES * 8)
    }

    /// What was read is not on the screen any more, even if it comes back.
    fn forget(&mut self) {
        self.read.clear();
    }

    fn done(&mut self, success: bool) {
        self.misses = if success { 0 } else { self.misses + 1 };
    }

    /// One miss may be an animation that passes by.
    fn is_lost(&self) -> bool {
        self.misses > 1
    }
}

/// Cells of the picture that differ by more than noise.
pub fn differ(a: &[u8], b: &[u8]) -> bool {
    a.len() != b.len() || a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 14)
}

/// A number that is believed once two looks in a row agree, because the game
/// fades and counts in between.
struct Steady<T> {
    known: Option<T>,
    next: Option<T>,
    /// When the next one was seen first.
    since: Option<Instant>,
    misses: u32,
}

impl<T> Default for Steady<T> {
    fn default() -> Self {
        Self {
            known: None,
            next: None,
            since: None,
            misses: 0,
        }
    }
}

impl<T: Copy + PartialEq> Steady<T> {
    /// There is a new value, and the next look may confirm it.
    fn is_settling(&self, now: Instant) -> bool {
        self.misses == 0
            && self.next != self.known
            && self
                .since
                .is_some_and(|since| now.duration_since(since) < SETTLES * 8)
    }

    /// Returns the value when it is a new one and has settled.
    fn see(&mut self, new: Option<T>, now: Instant) -> Option<T> {
        self.misses = if new.is_some() { 0 } else { self.misses + 1 };
        let same = new.is_some() && new == self.next;
        if new.is_some() && !same {
            (self.next, self.since) = (new, Some(now));
        }
        let stayed = self
            .since
            .is_some_and(|since| now.duration_since(since) >= SETTLES);
        if same && stayed && self.known != new {
            self.known = new;
            return new;
        }
        None
    }
}

/// What was found in a strip, for as long as it looks the same.
struct Strip<T> {
    look: Vec<u8>,
    found: Option<T>,
}

impl<T> Default for Strip<T> {
    fn default() -> Self {
        Self {
            look: Vec::new(),
            found: None,
        }
    }
}

impl<T: Copy> Strip<T> {
    fn find(&mut self, image: &Image, read: impl FnOnce(&Image) -> Option<T>) -> Option<T> {
        let look = image.look(4);
        if differ(&self.look, &look) {
            self.look = look;
            self.found = read(image);
        }
        self.found
    }
}

#[derive(Default)]
struct Watches {
    level: Watch,
    shop: Watch,
    offer: Watch,
    items: Watch,
    encounter: Watch,
    anvil: Watch,
}

/// What to look for besides the round, the level, the gold and the shop.
pub struct Extras<'a> {
    /// Only while there may be a choice of augments.
    pub offer: Option<&'a Augments>,
    pub anvils: Option<&'a Anvils>,
    pub bench: Option<&'a mut Bench>,
    /// Icons of augments that were on offer, while nobody knows which was taken.
    pub taken: Option<&'a Bench>,
    /// Only while the match begins.
    pub encounters: Option<&'a Encounters>,
    /// The mode has the interface at the left.
    pub tockers: bool,
}

pub struct Eyes {
    ocr: Ocr,
    watches: Watches,
    round_strip: Strip<digits::Stage>,
    gold_strip: Strip<digits::Gold>,
    price_strip: Strip<u32>,
    free_strip: Strip<u32>,
    round: Steady<Round>,
    gold: Steady<u32>,
    free: Steady<u32>,
    /// None until the interface was found in this match.
    shift: Option<f32>,
    /// The shift that the others know.
    told: f32,
    /// A menu is in front, or nothing is.
    clear: Option<bool>,
    /// Looks in a row that found neither the round nor the gold.
    blind: u32,
    dragging: bool,
    glance: Glance,
    /// The last new shop, as long as nobody has read it.
    kept: Option<Image>,
    /// For the quick looks, which take a smaller picture.
    quick_gold: Strip<digits::Gold>,
    /// Gold in the newest picture, not sure yet.
    raw_gold: Option<u32>,
    /// Where the names of the augments are. Everything else on the cards moves.
    names_of_offer: Option<Part>,
    /// The names look as they did when all of them were read.
    is_offer_still: bool,
    /// An anvil or a chest is open.
    choosing: bool,
    /// Above zero while the board of somebody else is in sight.
    away: u8,
    looks: u32,
    /// Text recognitions so far, for tests.
    pub texts: u32,
}

impl Eyes {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            ocr: Ocr::new()?,
            watches: Watches::default(),
            round_strip: Strip::default(),
            gold_strip: Strip::default(),
            price_strip: Strip::default(),
            free_strip: Strip::default(),
            round: Steady::default(),
            gold: Steady::default(),
            free: Steady::default(),
            shift: None,
            told: 0.0,
            clear: None,
            blind: 0,
            dragging: false,
            glance: Glance::default(),
            kept: None,
            quick_gold: Strip::default(),
            raw_gold: None,
            names_of_offer: None,
            is_offer_still: false,
            choosing: false,
            away: 0,
            looks: 0,
            texts: 0,
        })
    }

    pub fn forget(&mut self) {
        self.watches = Watches::default();
        (self.round, self.gold) = (Steady::default(), Steady::default());
        self.free = Steady::default();
        (self.shift, self.clear, self.blind) = (None, None, 0);
        self.told = 0.0;
        self.dragging = false;
        self.names_of_offer = None;
        self.is_offer_still = false;
        (self.choosing, self.away) = (false, 0);
        (self.glance, self.kept) = (Glance::default(), None);
        self.raw_gold = None;
    }

    /// Whether the player seems to buy or to roll, or the gold has just changed.
    pub fn is_busy(&self) -> bool {
        let now = Instant::now();
        let is_new = self.gold.is_settling(now) || self.watches.shop.is_settling(now);
        self.clear == Some(true) && self.away == 0 && (is_new || self.glance.is_busy(now, BUSY))
    }

    /// Whether the next look had better be at everything.
    pub fn is_curious(&self) -> bool {
        let now = Instant::now();
        self.clear == Some(true)
            && (self.watches.level.is_settling(now) || self.watches.items.is_settling(now))
    }

    /// Looks at the shop and the gold only. Worth it while they are in sight.
    pub fn quick_look(
        &mut self,
        game: HWND,
        own: Option<&RECT>,
        names: &Names,
    ) -> Result<Vec<Seen>, String> {
        let mut seen = Vec::new();
        if self.choosing || self.away > 0 || self.clear != Some(true) {
            return Ok(seen);
        }
        let Some(area) = area(game).filter(|_| in_front(game)) else {
            return Ok(seen);
        };
        let free = |part: Part| own.is_none_or(|own| !overlap(&place(&area, part), own));
        if !free(SHOP) || !free(BAR) {
            return Ok(seen);
        }
        let (fit, height) = size(&area);
        let bottom = capture(&place(&area, BOTTOM), fit, u32::MAX)?;
        let image = bottom.part(inside(GOLD, BOTTOM));
        let read = |image: &Image| digits::gold(image, height * GOLD_DIGIT);
        let found = self.quick_gold.find(&image, read);
        if found.is_none() && free(BACK) && self.see_back(&area, &mut seen)? {
            return Ok(seen);
        }
        let bright = found.filter(|found| found.bright >= BRIGHT_GOLD);
        self.raw_gold = bright.map(|found| found.value);
        // Only a look at everything decides that the gold is gone.
        if self.raw_gold.is_some() {
            self.believe_gold(&mut seen);
            self.see_shop(&area, &bottom, self.told, names, &mut seen)?;
        }
        Ok(seen)
    }

    /// Compares the cards with those that were read.
    fn see_cards(
        &mut self,
        small: &Image,
        names: &Names,
        seen: &mut Vec<Seen>,
    ) -> Result<(), String> {
        let now = glimpse(small);
        let mut again = true;
        while std::mem::take(&mut again) {
            for note in self.glance.see(&now, self.raw_gold, Instant::now()) {
                match note {
                    Note::Bought(cards) => seen.push(Seen::Bought(cards)),
                    Note::Keep => self.kept = Some(small.clone()),
                    Note::ReadKept => {
                        let Some(kept) = self.kept.take() else {
                            continue;
                        };
                        let large = kept.clear_text(WHOLE, 2, 0);
                        let shop = self.read_shop(&large, &kept, names)?;
                        self.glance.learn_kept(&shop, |at| names.price(at));
                        self.watches.shop.forget();
                        if shop != Shop::default() {
                            seen.push(Seen::Shop(shop));
                            // Now it can tell who is gone.
                            again = true;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether all three cards were there in the last look and none of them
    /// moved. They fade as soon as one is taken.
    pub fn is_offer_still(&self) -> bool {
        self.is_offer_still
    }

    /// Neither the round nor the gold was found in this match so far.
    pub fn is_lost(&self) -> bool {
        self.clear.is_none() && self.blind > 100
    }

    fn read(&mut self, image: &Image) -> Result<Vec<Line>, String> {
        self.texts += 1;
        self.ocr.read(image)
    }

    /// One look at the game. `own` is the overlay's window when it is in the
    /// picture and may cover a part.
    pub fn look(
        &mut self,
        game: HWND,
        own: Option<&RECT>,
        names: &Names,
        extras: Extras,
    ) -> Result<Vec<Seen>, String> {
        if !in_front(game) {
            return Ok(Vec::new());
        }
        let area = area(game).ok_or("the game window is gone")?;
        let free = |part: Part| own.is_none_or(|own| !overlap(&place(&area, part), own));
        let mut seen = Vec::new();
        self.looks = self.looks.wrapping_add(1);

        self.is_offer_still = false;

        // The two strips with numbers. Text on a larger screen has more pixels
        // than are needed.
        let (fit, height) = size(&area);
        let usual = if extras.tockers { TOCKERS_SHIFT } else { 0.0 };
        let mut signs = Signs::default();
        if free(ROUND) {
            let image = capture(&place(&area, ROUND), fit, u32::MAX)?;
            signs.round = self.see_round(&image, height * ROUND_DIGIT, &mut seen);
        }
        let bottom = if free(BAR) || free(SHOP) {
            Some(capture(&place(&area, BOTTOM), fit, u32::MAX)?)
        } else {
            None
        };
        if let Some(bottom) = bottom.as_ref().filter(|_| free(BAR)) {
            let strip = bottom.part(inside(GOLD, BOTTOM));
            signs.gold = self.see_gold(&strip, height * GOLD_DIGIT, usual, &mut seen);
        }
        if free(ROUND) || free(BAR) {
            self.see_menu(&signs, &mut seen);
        }
        let shift = self.shift.unwrap_or(usual);
        if shift != self.told {
            self.told = shift;
            seen.push(Seen::Shift(shift));
        }

        // Next to the board of somebody else there are their items, and neither
        // the shop nor the gold. Everything keeps the value it had.
        if signs.gold.is_some() {
            self.come_back(&mut seen);
        } else if free(BACK) && self.see_back(&area, &mut seen)? {
            return Ok(seen);
        }

        // An anvil hides the level, the gold and the shop.
        match extras.anvils.filter(|_| self.clear != Some(false)) {
            Some(anvils) if signs.gold.is_none() && free(BAR) && free(ANVIL) => {
                self.see_anvil(&area, anvils, &mut seen)?;
            }
            _ => self.close_anvil(&mut seen),
        }

        // Behind a menu everything keeps the value it had.
        if self.clear != Some(false)
            && !self.choosing
            && let Some(bottom) = &bottom
        {
            if free(BAR) {
                let level = bottom.part(inside(LEVEL.moved(shift), BOTTOM));
                self.see_level(&level, &names.xp, &mut seen)?;
            }
            if extras.bench.is_some()
                && self.looks.is_multiple_of(REROLL_EVERY)
                && free(REROLL.moved(shift))
            {
                let image = bottom.part(inside(REROLL.moved(shift), BOTTOM));
                self.see_rerolls(&image, height, &mut seen);
            }
            if free(SHOP) {
                self.see_shop(&area, bottom, shift, names, &mut seen)?;
            }
        }
        if self.clear != Some(false)
            && let Some(bench) = extras.bench.filter(|bench| bench.is_ready())
            && (self.looks.is_multiple_of(ITEMS_EVERY) || self.watches.items.is_open())
            && free(ITEMS)
        {
            let image = capture(&place(&area, ITEMS), 1.0, ITEMS_SIDE)?;
            let (now, watch) = (Instant::now(), &mut self.watches.items);
            if watch.is_due(image.look(8), now) || watch.is_worth_a_second_look(now) {
                watch.done(true);
                seen.push(Seen::Items(bench.count(&image)));
            }
        }
        if self.clear == Some(true)
            && let Some(row) = extras.taken.filter(|row| row.is_ready())
            && self.looks.is_multiple_of(TAKEN_EVERY)
            && free(TAKEN)
        {
            let image = capture(&place(&area, TAKEN), fit, u32::MAX)?;
            let taken = row.taken(&image, height * TAKEN_SIDE);
            if !taken.is_empty() {
                seen.push(Seen::Taken(taken));
            }
        }
        if let Some(encounters) = extras.encounters
            && self.looks.is_multiple_of(ENCOUNTER_EVERY)
            && free(ENCOUNTER)
        {
            self.see_encounter(&area, encounters, &mut seen)?;
        }
        match extras.offer {
            // Also with the panel in front of a card: it makes way as soon as
            // the other two are known.
            Some(augments) if self.clear != Some(true) || self.names_of_offer.is_some() => {
                self.see_offer(&area, own, augments, &mut seen)?;
            }
            _ => {
                self.watches.offer = Watch::default();
                if self.names_of_offer.take().is_some() {
                    seen.push(Seen::Offer(None));
                }
            }
        }
        Ok(seen)
    }

    /// Looks for the button that leads back, and tells whether the player is at
    /// the board of somebody else.
    fn see_back(&mut self, area: &RECT, seen: &mut Vec<Seen>) -> Result<bool, String> {
        if capture(&place(area, BACK), 1.0, BACK_SIDE)?.is_back() {
            if self.away == 0 {
                seen.push(Seen::Away(true));
            }
            self.away = BACK_LASTS;
        } else if self.away == 1 {
            self.come_back(seen);
        } else {
            self.away = self.away.saturating_sub(1);
        }
        if self.away > 0 {
            self.gold.misses = 0;
        }
        Ok(self.away > 0)
    }

    fn come_back(&mut self, seen: &mut Vec<Seen>) {
        if std::mem::take(&mut self.away) > 0 {
            seen.push(Seen::Away(false));
        }
    }

    /// Tells how bright the round is when it can be read.
    fn see_round(&mut self, image: &Image, digit: f32, seen: &mut Vec<Seen>) -> Option<bool> {
        let found = self
            .round_strip
            .find(image, |image| digits::stage(image, digit));
        let round = found.map(|found| Round {
            stage: found.stage,
            round: found.round,
        });
        if let Some(round) = self.round.see(round, Instant::now()) {
            seen.push(Seen::Round(round));
        }
        found.map(|found| found.bright >= BRIGHT_ROUND)
    }

    fn see_gold(
        &mut self,
        image: &Image,
        digit: f32,
        usual: f32,
        seen: &mut Vec<Seen>,
    ) -> Option<bool> {
        let found = self
            .gold_strip
            .find(image, |image| digits::gold(image, digit));
        let bright = found.filter(|found| found.bright >= BRIGHT_GOLD);
        self.raw_gold = bright.map(|found| found.value);
        self.believe_gold(seen);
        if let Some(found) = bright {
            let middle = GOLD.x + found.middle / image.width as f32 * GOLD.w;
            let shift = middle - GOLD_MIDDLE;
            if (shift - self.shift.unwrap_or(usual)).abs() > LEAST_SHIFT {
                self.shift = Some(shift);
            }
        } else if self.clear != Some(true) || self.choosing {
            self.gold.misses = 0;
        } else if self.gold.misses >= PATIENCE && self.gold.known.take().is_some() {
            // It is there, but it cannot be read: better none than an old one.
            seen.push(Seen::Gold(None));
        }
        found.map(|_| bright.is_some())
    }

    /// Takes over the gold of the newest picture once it has stayed.
    fn believe_gold(&mut self, seen: &mut Vec<Seen>) {
        if let Some(gold) = self.gold.see(self.raw_gold, Instant::now()) {
            seen.push(Seen::Gold(Some(gold)));
        }
    }

    /// How many rerolls are free. While the button cannot be read, such as under
    /// the mouse, the last number stays.
    fn see_rerolls(&mut self, button: &Image, height: f32, seen: &mut Vec<Seen>) {
        let price = button.part(inside(REROLL_PRICE, REROLL));
        let read = |image: &Image| digits::count(image, height * PRICE_DIGIT);
        let free = self.price_strip.find(&price, read).map(|price| {
            if price > 0 {
                return 0;
            }
            let count = button.part(inside(REROLL_FREE, REROLL));
            let read = |image: &Image| digits::count(image, height * FREE_DIGIT);
            // It costs nothing, so there is at least this one.
            self.free_strip
                .find(&count, read)
                .map_or(1, |count| count.max(1))
        });
        if let Some(free) = self.free.see(free, Instant::now()) {
            self.glance.is_free = free > 0;
            seen.push(Seen::Free(free));
        }
    }

    /// Decides from the numbers whether something lies in front of the game.
    fn see_menu(&mut self, signs: &Signs, seen: &mut Vec<Seen>) {
        let sign = signs.round.or(signs.gold);
        self.blind = if sign.is_some() { 0 } else { self.blind + 1 };
        let clear = match sign {
            Some(clear) => Some(clear),
            // Before the first number there is nothing to compare with.
            None if self.blind >= BLIND && self.clear.is_some() => Some(false),
            None => self.clear,
        };
        if clear != self.clear {
            self.clear = clear;
            seen.extend(clear.map(Seen::Clear));
        }
    }

    fn see_encounter(
        &mut self,
        area: &RECT,
        encounters: &Encounters,
        seen: &mut Vec<Seen>,
    ) -> Result<(), String> {
        let place = place(area, ENCOUNTER);
        let look = capture(&place, 1.0, u32::MAX)?.look(8);
        if !self.watches.encounter.is_due(look, Instant::now()) {
            return Ok(());
        }
        let side = ENCOUNTER_SIDE.min(self.ocr.max_side);
        let image = capture(&place, 2.0, side)?;
        let found = encounters.find(&self.read(&image)?);
        self.watches.encounter.done(found.is_some());
        seen.extend(found.map(Seen::Encounter));
        Ok(())
    }

    fn see_level(
        &mut self,
        image: &Image,
        needed: &[u32],
        seen: &mut Vec<Seen>,
    ) -> Result<(), String> {
        if !self.watches.level.is_due(image.look(4), Instant::now()) {
            return Ok(());
        }
        let (mut best, mut cheaper) = ((None, None), false);
        for scale in [3, 2, 4] {
            let lines = self.read(&image.clear_text(WHOLE, scale, PADDING))?;
            let words: Vec<&str> = lines.iter().flatten().map(|word| &*word.text).collect();
            let found = level_and_xp(&words, needed);
            best = (best.0.or(found.0), best.1.or(found.1));
            cheaper |= found.2;
            if best.0.is_some() && best.1.is_some() {
                break;
            }
        }
        let (level, xp) = best;
        self.watches.level.done(level.is_some());
        if level.is_some() || self.watches.level.is_lost() {
            seen.push(Seen::Level(level.map(|level| (level, xp))));
        }
        if cheaper {
            seen.push(Seen::Cheaper);
        }
        Ok(())
    }

    fn see_shop(
        &mut self,
        area: &RECT,
        bottom: &Image,
        shift: f32,
        names: &Names,
        seen: &mut Vec<Seen>,
    ) -> Result<(), String> {
        let small = bottom.part(inside(SHOP.moved(shift), BOTTOM));
        self.see_cards(&small, names, seen)?;
        if !self.watches.shop.is_due(small.look(6), Instant::now()) {
            return Ok(());
        }
        let row = place(area, SHOP.moved(shift));
        let large = capture(&row, 2.0, self.ocr.max_side)?;
        let shop = self.read_shop(&large, &small, names)?;
        let whole = shop != Shop::default() && !shop.contains(&Card::Unread);
        self.watches.shop.done(whole);
        if shop == Shop::default() {
            let panel = capture(&place(area, SALE.moved(shift)), 2.0, self.ocr.max_side)?;
            let price = sale(&self.read(&panel)?);
            if price.is_some() || self.dragging {
                // The cards come back as soon as the champion is let go.
                self.dragging = price.is_some();
                self.watches.shop.misses = 1;
                seen.extend(price.map(|price| Seen::Sale(Some(price))));
                return Ok(());
            }
        }
        if self.dragging {
            self.dragging = false;
            seen.push(Seen::Sale(None));
        }
        self.glance
            .learn(&shop, glimpse(&small), |at| names.price(at));
        seen.push(Seen::Shop(shop));
        Ok(())
    }

    /// Reads all five cards. The second picture is the same row in its real size.
    fn read_shop(&mut self, large: &Image, small: &Image, names: &Names) -> Result<Shop, String> {
        let mut shop = [Card::Empty; CARDS];
        let has_text = std::array::from_fn(|at| small.contrast(name_on_card(at)) >= WITH_TEXT);
        // The second picture only fills what the first one has left open.
        for picture in [large, small] {
            for (name, left) in find_names(&self.read(picture)?, names) {
                if let Some(card) = card_at(left).and_then(|at| shop.get_mut(at))
                    && *card == Card::Empty
                {
                    *card = Card::Champion(name);
                }
            }
            if is_whole(&shop, &has_text) {
                return Ok(shop);
            }
        }
        // Without any name the shop is closed or covered.
        if shop == [Card::Empty; CARDS] {
            return Ok(shop);
        }
        for (at, card) in shop.iter_mut().enumerate() {
            let place = name_on_card(at);
            if *card != Card::Empty || !has_text[at] {
                continue;
            }
            // OCR skips very short names, such as Vi, unless they are repeated.
            let mut found = None;
            for (scale, gap) in [(3, 3), (3, 6), (2, 4)] {
                let Some(row) = small.clear_text(place, scale, 0).repeated(gap) else {
                    break;
                };
                let words = self.read(&row)?.into_iter().flatten();
                found = words
                    .filter_map(|word| short_name(&word.text, names))
                    .next();
                if found.is_some() {
                    break;
                }
            }
            *card = found.map_or(Card::Unread, Card::Champion);
        }
        Ok(shop)
    }

    /// Looks for items to choose from where the shop is usually.
    fn see_anvil(
        &mut self,
        area: &RECT,
        anvils: &Anvils,
        seen: &mut Vec<Seen>,
    ) -> Result<(), String> {
        let place = place(area, ANVIL);
        let look = capture(&place, 1.0, u32::MAX)?.look(8);
        if !self.watches.anvil.is_due(look, Instant::now()) {
            return Ok(());
        }
        let image = capture(&place, 2.0, self.ocr.max_side)?;
        let mut cards = anvils.find(&self.read(&image.clear_text(WHOLE, 1, PADDING))?);
        // From parts of the text to parts of the picture without its edge, and
        // then to parts of the screen.
        let whole = (image.width + 2 * PADDING) as f32;
        for card in &mut cards {
            let middle = (card.middle * whole - PADDING as f32) / image.width as f32;
            card.middle = ANVIL.x + middle * ANVIL.w;
        }
        self.watches.anvil.done(cards.len() > 1);
        if cards.len() > 1 {
            self.choosing = true;
            seen.push(Seen::Anvil(Some(cards)));
        } else if self.watches.anvil.is_lost() {
            self.close_anvil(seen);
        }
        Ok(())
    }

    fn close_anvil(&mut self, seen: &mut Vec<Seen>) {
        if std::mem::take(&mut self.choosing) {
            self.watches.anvil = Watch::default();
            seen.push(Seen::Anvil(None));
        }
    }

    /// The panel at `own` is wiped out of the picture, or its texts would be
    /// taken for names.
    fn see_offer(
        &mut self,
        area: &RECT,
        own: Option<&RECT>,
        augments: &Augments,
        seen: &mut Vec<Seen>,
    ) -> Result<(), String> {
        let part = self.names_of_offer.unwrap_or(OFFER_NAMES);
        let small = capture(&place(area, part), 1.0, u32::MAX)?;
        let small = small.without(&place(area, part), own);
        let look = small.names_only(part).look(12);
        let misses = self.watches.offer.misses;
        self.is_offer_still = self.names_of_offer.is_some()
            && misses == 0
            && !differ(&self.watches.offer.read, &look);
        // The same text will not turn into names by reading it again.
        let longest = if misses < TRIES {
            2 * HASTE
        } else {
            LONGEST_WAIT
        };
        let watch = &mut self.watches.offer;
        if !watch.is_due_within(look, Instant::now(), HASTE, longest) {
            return Ok(());
        }
        // The names stand somewhere else than expected, perhaps.
        let whole = self.names_of_offer.is_none() && misses % WHOLE_EVERY == WHOLE_EVERY - 1;
        let part = if whole { OFFER } else { part };
        let side = OFFER_SIDE.min(self.ocr.max_side);
        let image = capture(&place(area, part), 2.0, side)?;
        let image = image.without(&place(area, part), own);
        let found = augments.find(&self.read(&image)?);
        let count = found.cards.iter().flatten().count();
        self.watches.offer.done(count == found.cards.len());
        if count > 1 {
            if self.names_of_offer.is_none() {
                let names = if whole {
                    around(OFFER, found.top, found.bottom)
                } else {
                    part
                };
                self.names_of_offer = Some(names);
            }
            seen.push(Seen::Offer(Some(found.cards)));
        } else if (self.clear == Some(true) || self.watches.offer.is_lost())
            && self.names_of_offer.take().is_some()
        {
            seen.push(Seen::Offer(None));
        }
        Ok(())
    }
}

/// What the numbers say about a menu in front: whether each of them that can be
/// read has its usual brightness.
#[derive(Default)]
struct Signs {
    round: Option<bool>,
    gold: Option<bool>,
}

/// `part` as a part of `whole`.
fn inside(part: Part, whole: Part) -> Part {
    Part {
        x: (part.x - whole.x) / whole.w,
        y: (part.y - whole.y) / whole.h,
        w: part.w / whole.w,
        h: part.h / whole.h,
    }
}

/// How the sentence with the price starts in the languages of the program. The
/// Polish game has two words for it, German an "ö" that OCR may lose.
const SALE_WORDS: [&str; 5] = ["sell", "sprzed", "vend", "erlös", "erlos"];

/// The price in "Sell for 8g" or "Sprzedaj za 8 szt. zlota".
fn sale(lines: &[Line]) -> Option<u32> {
    lines.iter().find_map(|line| {
        let text = text(line).to_lowercase();
        if !SALE_WORDS.iter().any(|word| text.contains(word)) {
            return None;
        }
        let digits = text.trim_start_matches(|c: char| !c.is_ascii_digit());
        let digits = digits.split(|c: char| !c.is_ascii_digit()).next()?;
        digits.parse().ok().filter(|price| (1..200).contains(price))
    })
}

/// The rows from `top` to `bottom` of a part, with room for one more line above
/// and below. The next name may need two.
fn around(whole: Part, top: f32, bottom: f32) -> Part {
    const LINE: f32 = 0.08;
    let (top, bottom) = ((top - LINE).max(0.0), (bottom + LINE).min(1.0));
    Part {
        y: whole.y + top * whole.h,
        h: (bottom - top) * whole.h,
        ..whole
    }
}

/// Top-down BGRA pixels.
#[derive(Clone)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

static COPIES: AtomicU32 = AtomicU32::new(0);

/// Copies of the screen so far, for tests.
pub fn copies() -> u32 {
    COPIES.load(Ordering::Relaxed)
}

/// Copies a part of the screen, enlarged `scale` times, within `max_side` pixels.
fn capture(from: &RECT, scale: f32, max_side: u32) -> Result<Image, String> {
    COPIES.fetch_add(1, Ordering::Relaxed);
    let (w, h) = (from.right - from.left, from.bottom - from.top);
    let fit = (max_side as f32 / w.max(h) as f32).min(scale);
    let out_w = ((w as f32 * fit) as i32).max(1);
    let out_h = ((h as f32 * fit) as i32).max(1);
    let mut pixels = vec![0u8; out_w as usize * out_h as usize * 4];
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: out_w,
            biHeight: -out_h, // negative = top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: every handle is released below on all paths, and `pixels` holds
    // exactly out_w * out_h 32-bit pixels, as described by `header`.
    let (copied, lines) = unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, out_w, out_h);
        let previous = SelectObject(memory, bitmap.into());
        // Smooths what is resized; a plain copy is cheaper without it.
        if (out_w, out_h) != (w, h) {
            SetStretchBltMode(memory, HALFTONE);
        }
        let copied = StretchBlt(
            memory,
            0,
            0,
            out_w,
            out_h,
            Some(screen),
            from.left,
            from.top,
            w,
            h,
            SRCCOPY,
        )
        .as_bool();
        SelectObject(memory, previous);
        let lines = GetDIBits(
            memory,
            bitmap,
            0,
            out_h as u32,
            Some(pixels.as_mut_ptr().cast::<c_void>()),
            &mut header,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        (copied, lines)
    };
    if !copied || lines != out_h {
        return Err("Windows returned no screen image".into());
    }
    // GDI leaves alpha at 0; OCR expects opaque pixels.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
    Ok(Image {
        width: out_w as u32,
        height: out_h as u32,
        pixels,
    })
}

impl Image {
    /// Whether nearly all of it has the colour of the button that leads back.
    fn is_back(&self) -> bool {
        let pixels = self.pixels.as_chunks::<4>().0;
        let fits = |pixel: &&[u8; 4]| {
            let mut pairs = pixel.iter().zip(BACK_PAINT);
            pairs.all(|(now, paint)| now.abs_diff(paint) <= BACK_MATCH)
        };
        let fitting = pixels.iter().filter(fits).count();
        !pixels.is_empty() && fitting * 20 >= pixels.len() * 19
    }

    /// Brightness of the picture in cells of `cell` pixels.
    fn look(&self, cell: u32) -> Vec<u8> {
        let (columns, rows) = (self.width.div_ceil(cell), self.height.div_ceil(cell));
        let mut sums = vec![(0u32, 0u32); (columns * rows) as usize];
        for (y, row) in self
            .pixels
            .chunks_exact(self.width as usize * 4)
            .enumerate()
        {
            let first = (y as u32 / cell * columns) as usize;
            for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
                let sum = &mut sums[first + x / cell as usize];
                sum.0 += u32::from(pixel[0].max(pixel[1]).max(pixel[2]));
                sum.1 += 1;
            }
        }
        sums.iter()
            .map(|(sum, count)| (sum / count.max(&1)) as u8)
            .collect()
    }

    /// Black where a window lies. `from` is the place of the picture.
    fn without(mut self, from: &RECT, window: Option<&RECT>) -> Self {
        let Some(window) = window.filter(|window| overlap(from, window)) else {
            return self;
        };
        let (width, height) = (self.width as usize, self.height as usize);
        // Pixels of the picture between two places on the screen.
        let span = |[from, to]: [i32; 2], [start, end]: [i32; 2], count: usize| {
            let scale = count as f32 / (end - start) as f32;
            let first = ((from - start) as f32 * scale).floor().max(0.0) as usize;
            let last = ((to - start) as f32 * scale).ceil().max(0.0) as usize;
            first.min(count)..last.min(count)
        };
        let columns = span([window.left, window.right], [from.left, from.right], width);
        let rows = span([window.top, window.bottom], [from.top, from.bottom], height);
        for row in rows {
            let row = row * width;
            let hidden = &mut self.pixels[(row + columns.start) * 4..(row + columns.end) * 4];
            for pixel in hidden.as_chunks_mut::<4>().0 {
                *pixel = [0, 0, 0, 255];
            }
        }
        self
    }

    /// White where the cards of an offer have light text, black elsewhere. The
    /// cards glow and move all the time, their text does not. `part` is the
    /// place of the picture on the screen.
    fn names_only(&self, part: Part) -> Self {
        let width = self.width as usize;
        let on_card = |column: usize| {
            let x = part.x + (column as f32 + 0.5) / width as f32 * part.w;
            let mut cards = OFFER_CARDS.iter();
            cards.any(|middle| (x - middle).abs() < OFFER_TEXT)
        };
        let on_card: Vec<bool> = (0..width).map(on_card).collect();
        let pixels = self.pixels.as_chunks::<4>().0.iter().enumerate();
        let pixels = pixels.flat_map(|(at, [b, g, r, _])| {
            let light = on_card[at % width] && *b.min(g).min(r) > LIGHT;
            [if light { 255 } else { 0 }; 4]
        });
        Self {
            width: self.width,
            height: self.height,
            pixels: pixels.collect(),
        }
    }

    /// A copy of a part.
    fn part(&self, part: Part) -> Self {
        let (width, height) = (self.width as f32, self.height as f32);
        let clamp = |at: f32, end: u32| (at.max(0.0) as u32).min(end);
        let (left, top) = (
            clamp(part.x * width, self.width - 1),
            clamp(part.y * height, self.height - 1),
        );
        let right = clamp((part.x + part.w) * width + 0.5, self.width).max(left + 1);
        let bottom = clamp((part.y + part.h) * height + 0.5, self.height).max(top + 1);
        let rows = self.pixels.chunks_exact(self.width as usize * 4);
        let rows = rows.skip(top as usize).take((bottom - top) as usize);
        Self {
            width: right - left,
            height: bottom - top,
            pixels: rows
                .flat_map(|row| &row[left as usize * 4..right as usize * 4])
                .copied()
                .collect(),
        }
    }

    /// Difference between the brightest and the darkest place of a part.
    fn contrast(&self, part: Part) -> u8 {
        let (width, height) = (self.width as f32, self.height as f32);
        let columns = (part.x * width) as usize..((part.x + part.w) * width) as usize;
        let rows = (part.y * height) as usize..((part.y + part.h) * height) as usize;
        let (mut low, mut high) = (u8::MAX, 0);
        for row in rows {
            for column in columns.clone() {
                let at = (row * self.width as usize + column) * 4;
                let Some(pixel) = self.pixels.get(at..at + 3) else {
                    continue;
                };
                let bright = pixel[0].max(pixel[1]).max(pixel[2]);
                (low, high) = (low.min(bright), high.max(bright));
            }
        }
        high.saturating_sub(low)
    }

    /// The dark text of a picture four times in a row, with a gap of its height
    /// divided by `gap` in between.
    fn repeated(&self, gap: usize) -> Option<Self> {
        const TIMES: usize = 4;
        let (width, height) = (self.width as usize, self.height as usize);
        let is_dark = |(at, pixel): (usize, &[u8; 4])| (pixel[0] < 145).then_some(at);
        let pixels = self.pixels.as_chunks::<4>().0.iter().enumerate();
        let dark: Vec<usize> = pixels.filter_map(is_dark).collect();
        let (left, right) = (
            dark.iter().map(|at| at % width).min()?,
            dark.iter().map(|at| at % width).max()?,
        );
        let (top, bottom) = (dark.first()? / width, dark.last()? / width);
        let (text_w, text_h) = (right - left + 1, bottom - top + 1);
        let (step, padding) = (text_w + text_h.div_ceil(gap), PADDING as usize);
        let (full_w, full_h) = (TIMES * step + 2 * padding, text_h + 2 * padding);
        let mut pixels = vec![255; full_w * full_h * 4];
        for row in 0..text_h.min(height) {
            let from = ((top + row) * width + left) * 4;
            let line = &self.pixels[from..from + text_w * 4];
            for time in 0..TIMES {
                let to = ((padding + row) * full_w + padding + time * step) * 4;
                pixels[to..to + line.len()].copy_from_slice(line);
            }
        }
        Some(Self {
            width: full_w as u32,
            height: full_h as u32,
            pixels,
        })
    }

    /// Dark text on white, enlarged, from a part of the image. Coloured text on
    /// a busy background becomes readable for OCR.
    fn clear_text(&self, part: Part, scale: u32, padding: u32) -> Self {
        let (width, height) = (self.width as f32, self.height as f32);
        let (left, top) = (part.x * width, part.y * height);
        let wide = ((part.w * width) as u32 * scale).max(1);
        let tall = ((part.h * height) as u32 * scale).max(1);
        let bright = |x: usize, y: usize| {
            let x = x.min(self.width as usize - 1);
            let y = y.min(self.height as usize - 1);
            let at = (y * self.width as usize + x) * 4;
            let [b, g, r] = [0, 1, 2].map(|channel| self.pixels[at + channel]);
            f32::from(b.max(g).max(r))
        };
        let mut light = Vec::with_capacity((wide * tall) as usize);
        for y in 0..tall {
            for x in 0..wide {
                let place =
                    |at: u32, start: f32| (start + (at as f32 + 0.5) / scale as f32 - 0.5).max(0.0);
                let (x, y) = (place(x, left), place(y, top));
                let (column, row) = (x as usize, y as usize);
                let (dx, dy) = (x.fract(), y.fract());
                let upper = bright(column, row) * (1.0 - dx) + bright(column + 1, row) * dx;
                let lower = bright(column, row + 1) * (1.0 - dx) + bright(column + 1, row + 1) * dx;
                light.push(upper * (1.0 - dy) + lower * dy);
            }
        }
        // The darkest fifth counts as the background.
        let mut sorted = light.clone();
        sorted.sort_by(f32::total_cmp);
        let (low, high) = (sorted[sorted.len() / 5], sorted[sorted.len() - 1]);
        let (full_w, full_h) = (wide + 2 * padding, tall + 2 * padding);
        let mut pixels = vec![255; (full_w * full_h * 4) as usize];
        for (index, value) in light.into_iter().enumerate() {
            let (x, y) = (index as u32 % wide + padding, index as u32 / wide + padding);
            let dark = ((value - low) / (high - low + 1.0)).clamp(0.0, 1.0);
            let at = ((y * full_w + x) * 4) as usize;
            pixels[at..at + 3].fill((255.0 * (1.0 - dark)) as u8);
        }
        Self {
            width: full_w,
            height: full_h,
            pixels,
        }
    }
}

fn text(line: &[Word]) -> String {
    let words: Vec<&str> = line.iter().map(|word| word.text.as_str()).collect();
    words.join(" ")
}

/// From words such as "Lvl.", "7", "6/60". The last value tells that the level
/// costs less than usual.
fn level_and_xp(words: &[&str], needed: &[u32]) -> (Option<u8>, Option<u32>, bool) {
    let level = words
        .iter()
        .filter_map(|word| word.trim_end_matches('.').parse::<u8>().ok())
        .find(|level| (1..=11).contains(level));
    let xp = words.iter().find_map(|word| {
        let (have, need) = word.split_once('/')?;
        let (have, need): (u32, u32) = (have.parse().ok()?, need.parse().ok()?);
        let expected = *needed.get(usize::from(level?) - 1)?;
        let cheaper = need + CHEAPER == expected;
        ((need == expected || cheaper) && have < need).then_some((have, cheaper))
    });
    let cheaper = xp.is_some_and(|(_, cheaper)| cheaper);
    (level, xp.map(|(have, _)| have), cheaper)
}

/// "Vi", or "ViViViVi" when OCR sees no gaps.
fn short_name(text: &str, names: &Names) -> Option<usize> {
    names.closest(text).or_else(|| {
        let letters: Vec<char> = text.chars().collect();
        let length = letters.len() / 4;
        let same = letters
            .chunks_exact(length.max(1))
            .all(|part| part == &letters[..length]);
        let whole = length >= 2 && letters.len().is_multiple_of(4) && same;
        names.closest(&whole.then(|| letters[..length].iter().collect::<String>())?)
    })
}

/// The card with a name that starts at `left`, a fraction of `SHOP`.
fn card_at(left: f32) -> Option<usize> {
    let at = (SHOP.x + left * SHOP.w - FIRST_CARD) / CARD_WIDTH;
    (at >= 0.0 && at < CARDS as f32).then_some(at as usize)
}

/// The name of a card as a part of `SHOP`, without the cost on its right.
fn name_on_card(at: usize) -> Part {
    let left = FIRST_CARD + at as f32 * CARD_WIDTH - SHOP.x;
    part(left / SHOP.w, 0.22, 0.75 * CARD_WIDTH / SHOP.w, 0.67)
}

/// Whether every card with a text is known.
fn is_whole(shop: &Shop, has_text: &[bool; CARDS]) -> bool {
    let mut cards = shop.iter().zip(has_text);
    *shop != Shop::default() && cards.all(|(card, has_text)| *card != Card::Empty || !has_text)
}

/// How the names look in a picture of `SHOP`.
fn glimpse(row: &Image) -> Glimpse {
    let cards = std::array::from_fn(name_on_card);
    Glimpse {
        looks: cards.map(|card| row.part(card).look(6)),
        text: cards.map(|card| row.contrast(card) >= WITH_TEXT),
    }
}

/// All champions in the lines with the left edge of each.
fn find_names(lines: &[Line], names: &Names) -> Vec<(usize, f32)> {
    let mut found = Vec::new();
    for line in lines {
        let mut start = 0;
        while start < line.len() {
            // A cost next to a name is not a part of it.
            if !line[start].text.chars().any(char::is_alphabetic) {
                start += 1;
                continue;
            }
            let longest = (line.len() - start).min(3);
            let hit = (1..=longest).rev().find_map(|count| {
                let name = names.closest(&text(&line[start..start + count]))?;
                Some((name, count))
            });
            match hit {
                Some((name, count)) => {
                    found.push((name, line[start].left));
                    start += count;
                }
                None => start += 1,
            }
        }
    }
    found
}

/// The strip between the gold and the shop, where drawings disturb nothing.
#[cfg(test)]
pub fn free_above_shop() -> (f32, f32) {
    (GOLD.y + GOLD.h, SALE.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_read_once_after_it_settles() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut watch = Watch::default();
        // The first look has nothing to compare with.
        assert!(!watch.is_due(vec![10; 4], at(0)));
        assert!(watch.is_due(vec![12; 4], at(400)));
        watch.done(true);
        // Noise is no change.
        assert!(!watch.is_due(vec![20; 4], at(800)));
        assert!(!watch.is_due(vec![90; 4], at(1200)));
        assert!(watch.is_due(vec![90; 4], at(1600)));
        watch.done(true);
        assert!(!watch.is_due(vec![90; 4], at(60_000)));
        // A shop that opens is read at once, even after many misses.
        watch.misses = 5;
        assert!(!watch.is_due(vec![0; 4], at(60_400)));
        assert!(watch.is_due(vec![0; 4], at(60_800)));
    }

    /// Colours from a recording, on four arenas.
    #[test]
    fn the_button_that_leads_back_is_known_by_its_colour() {
        let plain = |[r, g, b]: [u8; 3], odd: usize| {
            let mut pixels = [b, g, r, 255].repeat(90 * 45);
            pixels[..odd * 4].fill(200);
            let (width, height) = (90, 45);
            Image {
                width,
                height,
                pixels,
            }
        };
        for paint in [[38, 58, 88], [37, 61, 90], [36, 68, 95], [35, 71, 97]] {
            assert!(plain(paint, 100).is_back());
        }
        assert!(!plain([36, 68, 95], 400).is_back());
        // Cards of the shop, and the button under the mouse.
        for paint in [[85, 50, 109], [76, 87, 138], [60, 110, 150], [0, 0, 0]] {
            assert!(!plain(paint, 0).is_back());
        }
    }

    /// The panel lies on the third card, and the cards glow.
    #[test]
    fn only_the_names_of_an_offer_count() {
        let from = RECT {
            left: 100,
            top: 50,
            right: 1329,
            bottom: 142,
        };
        let light = |value: u8| Image {
            width: 1229,
            height: 92,
            pixels: [value, value, value, 255].repeat(1229 * 92),
        };
        let panel = RECT {
            left: 1000,
            top: 0,
            right: 1320,
            bottom: 90,
        };
        let image = light(200).without(&from, Some(&panel));
        let at = |image: &Image, x: usize, y: usize| image.pixels[(y * 1229 + x) * 4];
        assert_eq!((at(&image, 899, 0), at(&image, 900, 0)), (200, 0));
        assert_eq!((at(&image, 1219, 39), at(&image, 1220, 39)), (0, 200));
        assert_eq!((at(&image, 1000, 39), at(&image, 1000, 40)), (0, 200));
        let far = RECT {
            left: 1400,
            right: 1700,
            ..panel
        };
        assert_eq!(at(&light(200).without(&from, Some(&far)), 1228, 0), 200);
        // Light between the cards and dim light on them do not matter.
        let names = light(200).names_only(OFFER_NAMES);
        let middle =
            |card: usize| ((OFFER_CARDS[card] - OFFER_NAMES.x) / OFFER_NAMES.w * 1229.0) as usize;
        assert!((0..3).all(|card| at(&names, middle(card), 40) == 255));
        assert_eq!(at(&names, usize::midpoint(middle(0), middle(1)), 40), 0);
        assert_eq!(at(&light(100).names_only(OFFER_NAMES), middle(1), 40), 0);
    }

    #[test]
    fn a_change_asks_for_another_look_unless_it_goes_on() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut watch = Watch::default();
        assert!(!watch.is_due(vec![0; 4], start));
        assert!(watch.is_settling(start));
        assert!(watch.is_due(vec![0; 4], at(65)));
        assert!(!watch.is_settling(at(65)));
        // It never rests.
        for tick in 2..20 {
            assert!(!watch.is_due(
                vec![if tick % 2 == 0 { 100 } else { 200 }; 4],
                at(tick * 65)
            ));
        }
        assert!(!watch.is_settling(at(20 * 65)));
    }

    #[test]
    fn something_that_keeps_moving_is_read_rarely() {
        let start = Instant::now();
        let mut watch = Watch::default();
        let mut reads = 0;
        for tick in 0..150u64 {
            let look = vec![if tick % 2 == 0 { 0 } else { 200 }; 4];
            let now = start + Duration::from_millis(tick * 400);
            if watch.is_due(look, now) {
                reads += 1;
                watch.done(false);
            }
        }
        // A minute of an animation that never gives any text.
        assert!((4..=12).contains(&reads), "{reads}");
    }

    #[test]
    fn numbers_count_once_two_looks_agree() {
        let mut gold = Steady::default();
        let seen = [
            Some(12),
            Some(11),
            Some(11),
            None,
            Some(11),
            Some(1),
            Some(10),
        ];
        let mut now = Instant::now();
        let mut see = |gold: &mut Steady<u32>, one| {
            now += Duration::from_millis(70);
            gold.see(one, now)
        };
        let new: Vec<Option<u32>> = seen.into_iter().map(|one| see(&mut gold, one)).collect();
        assert_eq!(new, [None, None, Some(11), None, None, None, None]);
        assert_eq!((see(&mut gold, Some(10)), gold.misses), (Some(10), 0));
        assert_eq!((see(&mut gold, None), gold.misses), (None, 1));
        // Forgotten, then back again.
        gold.known = None;
        assert_eq!(see(&mut gold, Some(10)), Some(10));
    }

    #[test]
    fn a_number_in_the_same_picture_proves_nothing() {
        let (start, mut gold) = (Instant::now(), Steady::default());
        let mut see = |ms| gold.see(Some(12), start + Duration::from_millis(ms));
        assert_eq!([see(0), see(10), see(65)], [None, None, Some(12)]);
    }

    #[test]
    fn a_part_settles_however_often_it_is_looked_at() {
        let (start, mut watch) = (Instant::now(), Watch::default());
        let due = (0..10u64).map(|look| {
            let fades = [40, 90, 140, 190][(look as usize).min(3)];
            let now = start + Duration::from_millis(65 * look);
            let due = watch.is_due(vec![fades; 4], now);
            if due {
                watch.done(true);
            }
            due
        });
        let due: Vec<u64> = (0..10)
            .zip(due)
            .filter_map(|(at, due)| due.then_some(at))
            .collect();
        assert_eq!(due, [4]);
    }

    #[test]
    fn a_strip_is_read_again_only_after_a_change() {
        let image = |shade: u8| Image {
            width: 8,
            height: 8,
            pixels: vec![shade; 256],
        };
        let mut strip = Strip::default();
        assert_eq!(strip.find(&image(10), |_| Some(1)), Some(1));
        assert_eq!(strip.find(&image(16), |_| Some(2)), Some(1));
        // Many small steps are a change in the end.
        assert_eq!(strip.find(&image(26), |_| Some(3)), Some(3));
        assert_eq!(strip.find(&image(90), |_| None), None);
    }

    #[test]
    fn the_sale_panel_tells_the_price() {
        let line = |words: &str| -> Line {
            let word = |text: &str| Word {
                text: text.to_owned(),
                ..Word::default()
            };
            words.split(' ').map(word).collect()
        };
        assert_eq!(sale(&[line("Sell for 8g")]), Some(8));
        assert_eq!(sale(&[line("Vendre pour 3 PO")]), Some(3));
        assert_eq!(sale(&[line("Erlös: 12 Gold")]), Some(12));
        assert_eq!(sale(&[line("x"), line("Sprzedaj za 17")]), Some(17));
        assert_eq!(sale(&[line("Heartsteel 8")]), None);
        assert_eq!(sale(&[line("Sell for")]), None);
    }

    #[test]
    fn a_part_can_be_cut_out() {
        let bar = part(0.1, 0.8, 0.5, 0.1);
        let level = inside(part(0.2, 0.8, 0.1, 0.1), bar);
        assert!((level.x - 0.2).abs() < 0.001 && (level.w - 0.2).abs() < 0.001);
        let pixels: Vec<u8> = (0..40_u8).flat_map(|at| [at; 4]).collect();
        let image = Image {
            width: 10,
            height: 4,
            pixels,
        };
        let cut = image.part(part(0.2, 0.25, 0.3, 0.5));
        assert_eq!((cut.width, cut.height), (3, 2));
        let shades: Vec<u8> = cut.pixels.iter().step_by(4).copied().collect();
        assert_eq!(shades, [12, 13, 14, 22, 23, 24]);
        // Outside of the picture there is still something to look at.
        let edge = image.part(part(1.2, 0.0, 0.5, 1.0));
        assert_eq!((edge.width, edge.height), (1, 4));
    }

    #[test]
    fn a_changed_digit_changes_the_look() {
        let picture = |bright: std::ops::Range<usize>| {
            let mut pixels = vec![30u8; 40 * 20 * 4];
            for y in 6..14 {
                for x in bright.clone() {
                    pixels[(y * 40 + x) * 4..][..3].fill(240);
                }
            }
            Image {
                width: 40,
                height: 20,
                pixels,
            }
            .look(4)
        };
        assert_eq!(picture(10..12).len(), 50);
        assert!(differ(&picture(10..12), &picture(10..15)));
        assert!(!differ(&picture(10..12), &picture(10..12)));
    }

    #[test]
    fn steps_of_a_plan_are_rounds() {
        let step = |text: &str| Round::of_step(text).map(|round| (round.stage, round.round));
        assert_eq!(step("4+"), Some((4, 1)));
        assert_eq!(step("3-5 (40g+)"), Some((3, 5)));
        assert_eq!(step("2-7"), Some((2, 7)));
        assert_eq!(step("later"), None);
    }

    #[test]
    fn numbers_are_checked() {
        let xp = [2, 2, 6, 10, 20, 36, 60, 68, 68];
        let read = |words: &[&str]| level_and_xp(words, &xp);
        assert_eq!(read(&["Lvl.", "7", "6/60"]), (Some(7), Some(6), false));
        assert_eq!(read(&["Lvl.", "8", "6/60"]), (Some(8), None, false));
        assert_eq!(read(&["Lvl.", "12"]), (None, None, false));
        // The old limit stays for a moment after a level.
        for (level, pair) in xp.windows(2).enumerate() {
            let (level, old) = ((level + 2).to_string(), format!("0/{}", pair[0]));
            assert!(!read(&["Lvl.", &level, &old]).2, "{level} {old}");
        }
        // The encounter with cheaper levels.
        assert_eq!(read(&["Lvl.", "7", "6/58"]), (Some(7), Some(6), true));
    }

    #[test]
    fn names_belong_to_the_card_they_start_on() {
        let names = Names::embedded();
        let line = |words: &[(&str, f32)]| -> Line {
            let word = |(text, left): &(&str, f32)| Word {
                text: (*text).to_owned(),
                left: *left,
                ..Word::default()
            };
            words.iter().map(word).collect()
        };
        let lines = [line(&[
            ("Jhin", 0.03),
            ("1", 0.12),
            ("Twisted", 0.42),
            ("Fate", 0.5),
        ])];
        let found: Vec<(&str, Option<usize>)> = find_names(&lines, &names)
            .into_iter()
            .map(|(at, left)| (names.champions[at].name.as_str(), card_at(left)))
            .collect();
        assert_eq!(found, [("Jhin", Some(0)), ("Twisted Fate", Some(2))]);
        assert_eq!((card_at(0.0), card_at(1.0)), (None, None));
        // The places of the names stay inside the picture.
        for at in 0..CARDS {
            let name = name_on_card(at);
            assert!(name.x >= 0.0 && name.x + name.w <= 1.0);
            assert_eq!(card_at(name.x + 0.01), Some(at));
            assert!(name.y + name.h <= 1.0);
        }
    }

    #[test]
    fn a_shop_is_whole_when_every_text_is_known() {
        let [a, b] = [1, 2].map(Card::Champion);
        let none = Card::Empty;
        let shop = [a, b, none, a, b];
        assert!(is_whole(&shop, &[true, true, false, true, true]));
        assert!(!is_whole(&shop, &[true; CARDS]));
        // A shop without any name deserves the second picture.
        assert!(!is_whole(&Shop::default(), &[false; CARDS]));
    }

    #[test]
    fn short_names_are_repeated_close_to_each_other() {
        // One dark block of 6 x 9 pixels.
        let mut pixels = vec![255u8; 50 * 20 * 4];
        for y in 5..14 {
            pixels[(y * 50 + 20) * 4..(y * 50 + 26) * 4].fill(0);
        }
        let image = Image {
            width: 50,
            height: 20,
            pixels,
        };
        let row = image.repeated(3).unwrap();
        assert_eq!(
            (row.width, row.height),
            (4 * 9 + 2 * PADDING, 9 + 2 * PADDING)
        );
        let dark = row.pixels.as_chunks::<4>().0.iter().filter(|p| p[0] == 0);
        assert_eq!(dark.count(), 4 * 6 * 9);
        let empty = Image {
            pixels: vec![255; 50 * 20 * 4],
            ..image
        };
        assert!(empty.repeated(3).is_none());

        let names = Names::embedded();
        let vi = names.closest("Vi");
        assert!(vi.is_some());
        assert_eq!(short_name("Vi", &names), vi);
        assert_eq!(short_name("ViViViVi", &names), vi);
        assert_eq!(short_name("ViViVi", &names), None);
        assert_eq!(short_name("Qq", &names), None);
        assert_eq!(short_name("", &names), None);
    }

    #[test]
    fn the_names_of_an_offer_have_room_around_them() {
        let names = around(OFFER, 0.4, 0.5);
        assert!((names.y - 0.41).abs() < 0.001 && (names.h - 0.13).abs() < 0.001);
        assert_eq!((names.x, names.w), (OFFER.x, OFFER.w));
        let all = around(OFFER, 0.0, 1.0);
        assert_eq!((all.y, all.h), (OFFER.y, OFFER.h));
    }

    #[test]
    fn the_overlay_can_cover_a_part() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        assert!(overlap(&rect(0, 0, 10, 10), &rect(9, 9, 20, 20)));
        assert!(!overlap(&rect(0, 0, 10, 10), &rect(10, 0, 20, 10)));
    }
}
