//! Small parts of the game's window: round, level, gold and shop. Every part is
//! compared with how it looked before, and text recognition, which is the
//! expensive step, runs only after a change. Never touches the game process.

use std::{
    collections::BTreeMap,
    ffi::c_void,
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
            FindWindowExW, FindWindowW, GetClientRect, GetForegroundWindow, GetWindowTextW,
            SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::{
    augments::{Augments, Cards},
    bench::Bench,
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

const fn part(x: f32, y: f32, w: f32, h: f32) -> Part {
    Part { x, y, w, h }
}

// Places and sizes come from recorded games, see `tft-lite-overlay`.
const ROUND: Part = part(0.388, 0.0, 0.04, 0.036);
const LEVEL: Part = part(0.14, 0.812, 0.10, 0.036);
const GOLD: Part = part(0.478, 0.812, 0.05, 0.036);
const SHOP: Part = part(0.24, 0.90, 0.54, 0.10);
/// Only the names, enough to notice a change.
const SHOP_NAMES: Part = part(0.24, 0.955, 0.54, 0.04);
/// The cards of an augment choice.
const OFFER: Part = part(0.18, 0.25, 0.64, 0.50);
/// The row of items at the left edge.
const ITEMS: Part = part(0.0, 0.15, 0.05, 0.65);
const WHOLE: Part = part(0.0, 0.0, 1.0, 1.0);
/// Tightly around the digits, as a part of `ROUND`.
const ROUND_DIGITS: Part = part(0.1, 0.11, 0.8, 0.83);
/// Longest side on a 1080p screen; more pixels bring nothing.
const ROUND_SIDE: u32 = 77;
const LEVEL_SIDE: u32 = 192;
const GOLD_SIDE: u32 = 96;
const OFFER_SIDE: u32 = 2460;
const ITEMS_SIDE: u32 = 750;
/// Items are looked at only every third time.
const ITEMS_EVERY: u32 = 3;
/// The same for the search for augments.
const SEARCH_EVERY: u32 = 2;
/// Empty space around the text. OCR misses text at the very edge.
const PADDING: u32 = 30;
/// Cards of the shop: where the first one starts and how wide each of them is,
/// as fractions of the window's width.
pub const CARDS: usize = 5;
pub const FIRST_CARD: f32 = 0.2455;
pub const CARD_WIDTH: f32 = 0.1047;
/// Difference in brightness that only text on a card has.
const WITH_TEXT: u8 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Round {
    pub stage: u8,
    pub round: u8,
}

impl Round {
    /// "3-2" and "4+", the first round of stage 4, as levelling plans have them.
    pub fn of_step(text: &str) -> Option<Self> {
        if let Some((stage, _)) = text.split_once('+')
            && let Ok(stage) = stage.trim().parse()
        {
            return Some(Self { stage, round: 1 });
        }
        Self::find(text)
    }

    /// Finds "3-2" in text read from the screen.
    fn find(text: &str) -> Option<Self> {
        let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        let digit = |at: usize| chars.get(at).and_then(|c| c.to_digit(10));
        (0..chars.len()).find_map(|at| {
            // OCR may return any of the longer dashes.
            let dash = matches!(
                chars.get(at + 1)?,
                '-' | '\u{2010}'..='\u{2015}' | '\u{2212}'
            );
            let stage = digit(at)?;
            let alone = at == 0 || digit(at - 1).is_none();
            let digits: Vec<u32> = (at + 2..).map_while(digit).collect();
            let round = digits.iter().fold(0, |sum, next| (sum * 10 + next).min(99));
            // Tocker's Trials goes up to 3-10.
            (dash && alone && (1..=9).contains(&stage) && (1..=10).contains(&round)).then_some(
                Self {
                    stage: stage as u8,
                    round: round as u8,
                },
            )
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
    Gold(Option<u32>),
    Shop(Shop),
    /// None when the choice is over.
    Offer(Option<Cards>),
    /// How many there are of each item on the bench.
    Items(BTreeMap<String, u8>),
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

/// Takes a window out of every picture of the screen, so that the program sees
/// the game behind it. Works from Windows 10 2004 on. Tells whether it is out.
pub fn keep_out(window: HWND, out: bool) -> bool {
    let affinity = if out {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    // SAFETY: a plain call for a window of this thread.
    unsafe { SetWindowDisplayAffinity(window, affinity) }.is_ok() && out
}

fn overlap(a: &RECT, b: &RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Remembers how a part looked and tells when it is worth reading.
#[derive(Default)]
struct Watch {
    last: Vec<u8>,
    read: Vec<u8>,
    moving_since: Option<Instant>,
    /// Reads in a row that gave nothing.
    misses: u32,
    last_read: Option<Instant>,
}

/// Something that keeps moving, such as an animation, is read this often.
const MOVING: Duration = Duration::from_secs(2);
const LONGEST_WAIT: Duration = Duration::from_secs(8);

impl Watch {
    /// True when the part changed and has settled, or could not be read before
    /// and deserves another try.
    fn is_due(&mut self, look: Vec<u8>, now: Instant) -> bool {
        let settled = !differ(&self.last, &look);
        self.last = look;
        let rested = |wait: Duration| {
            self.last_read
                .is_none_or(|last| now.duration_since(last) >= wait)
        };
        let retry = Duration::from_millis(400 << self.misses.min(5)).min(LONGEST_WAIT);
        let due = if !differ(&self.read, &self.last) {
            self.moving_since = None;
            self.misses > 0 && rested(retry)
        } else if settled {
            // Changes that keep giving nothing are not worth every tick.
            self.misses < 3 || rested(MOVING)
        } else {
            let since = *self.moving_since.get_or_insert(now);
            now.duration_since(since) >= MOVING && rested(retry)
        };
        if due {
            self.read.clone_from(&self.last);
            self.moving_since = None;
            self.last_read = Some(now);
        }
        due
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
fn differ(a: &[u8], b: &[u8]) -> bool {
    a.len() != b.len() || a.iter().zip(b).any(|(a, b)| a.abs_diff(*b) > 14)
}

#[derive(Default)]
struct Watches {
    round: Watch,
    level: Watch,
    gold: Watch,
    shop: Watch,
    offer: Watch,
    items: Watch,
}

/// What to look for besides the round, the level, the gold and the shop.
pub struct Extras<'a> {
    /// Only while there may be a choice of augments.
    pub offer: Option<&'a Augments>,
    pub bench: Option<&'a mut Bench>,
}

pub struct Eyes {
    ocr: Ocr,
    watches: Watches,
    /// A round that does not fit, until it is seen a second time.
    odd_round: Option<Round>,
    round: Option<Round>,
    /// Where the names of the augments are. Everything else on the cards moves.
    names_of_offer: Option<Part>,
    looks: u32,
    /// Text recognitions so far, for the report.
    pub reads: u32,
}

impl Eyes {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            ocr: Ocr::new()?,
            watches: Watches::default(),
            odd_round: None,
            round: None,
            names_of_offer: None,
            looks: 0,
            reads: 0,
        })
    }

    pub fn forget(&mut self) {
        self.watches = Watches::default();
        (self.round, self.odd_round) = (None, None);
        self.names_of_offer = None;
    }

    /// One look at the game. `own` is the overlay's window when it is in the
    /// picture and may cover a part.
    pub fn look(
        &mut self,
        game: HWND,
        own: Option<&RECT>,
        names: &Names,
        extras: Extras,
        now: Instant,
    ) -> Result<Vec<Seen>, String> {
        if !in_front(game) {
            return Ok(Vec::new());
        }
        let area = area(game).ok_or("the game window is gone")?;
        let free = |part: Part| own.is_none_or(|own| !overlap(&place(&area, part), own));
        let looks = |part: Part, cell: u32| -> Result<Vec<u8>, String> {
            Ok(capture(&place(&area, part), 1, u32::MAX)?.look(cell))
        };
        let mut seen = Vec::new();
        let watches = &mut self.watches;

        if free(ROUND) && watches.round.is_due(looks(ROUND, 4)?, now) {
            self.reads += 1;
            let image = capture(&place(&area, ROUND), 1, ROUND_SIDE)?;
            let found = read_round(&self.ocr, &image)?;
            let new = found.filter(|new| fits(self.round, &mut self.odd_round, *new));
            watches.round.done(new.is_some());
            if let Some(new) = new {
                self.round = Some(new);
                seen.push(Seen::Round(new));
            }
        }
        if free(LEVEL) && watches.level.is_due(looks(LEVEL, 4)?, now) {
            self.reads += 1;
            let image = capture(&place(&area, LEVEL), 1, LEVEL_SIDE)?;
            let (level, xp) = read_level(&self.ocr, &image, &names.xp)?;
            watches.level.done(level.is_some());
            if level.is_some() || watches.level.is_lost() {
                seen.push(Seen::Level(level.map(|level| (level, xp))));
            }
        }
        if free(GOLD) && watches.gold.is_due(looks(GOLD, 4)?, now) {
            self.reads += 1;
            let image = capture(&place(&area, GOLD), 1, GOLD_SIDE)?;
            let gold = read_gold(&self.ocr, &image)?;
            watches.gold.done(gold.is_some());
            if gold.is_some() || watches.gold.is_lost() {
                seen.push(Seen::Gold(gold));
            }
        }
        if free(SHOP) && watches.shop.is_due(looks(SHOP_NAMES, 6)?, now) {
            self.reads += 1;
            let place = place(&area, SHOP);
            let large = capture(&place, 2, self.ocr.max_side)?;
            let small = capture(&place, 1, self.ocr.max_side)?;
            let shop = read_shop(&self.ocr, &large, &small, names)?;
            let whole = shop != Shop::default() && !shop.contains(&Card::Unread);
            watches.shop.done(whole);
            seen.push(Seen::Shop(shop));
        }
        if let Some(augments) = extras.offer {
            let part = self.names_of_offer.unwrap_or(OFFER);
            // Until the names are found, this is a large part of the screen.
            let turn = self.names_of_offer.is_some() || self.looks.is_multiple_of(SEARCH_EVERY);
            if turn && free(part) && watches.offer.is_due(looks(part, 8)?, now) {
                self.reads += 1;
                let image = capture(&place(&area, part), 2, OFFER_SIDE.min(self.ocr.max_side))?;
                let found = augments.find(&self.ocr.read(&image)?);
                let count = found.cards.iter().flatten().count();
                watches.offer.done(count == found.cards.len());
                if count > 1 {
                    if self.names_of_offer.is_none() {
                        self.names_of_offer = Some(around(OFFER, found.top, found.bottom));
                    }
                    seen.push(Seen::Offer(Some(found.cards)));
                } else if watches.offer.is_lost() && self.names_of_offer.take().is_some() {
                    seen.push(Seen::Offer(None));
                }
            }
        } else if self.names_of_offer.take().is_some() {
            watches.offer = Watch::default();
        }
        self.looks = self.looks.wrapping_add(1);
        if let Some(bench) = extras.bench.filter(|bench| bench.is_ready())
            && self.looks.is_multiple_of(ITEMS_EVERY)
            && free(ITEMS)
            && watches.items.is_due(looks(ITEMS, 8)?, now)
        {
            let image = capture(&place(&area, ITEMS), 1, ITEMS_SIDE)?;
            watches.items.done(true);
            seen.push(Seen::Items(bench.count(&image)));
        }
        Ok(seen)
    }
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

/// Rounds only go forward. One that does not is believed the second time.
fn fits(known: Option<Round>, odd: &mut Option<Round>, new: Round) -> bool {
    let plausible = known.is_none_or(|old| new >= old && new.stage <= old.stage + 1);
    if plausible || *odd == Some(new) {
        *odd = None;
        return true;
    }
    *odd = Some(new);
    false
}

/// Top-down BGRA pixels.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Copies a part of the screen, enlarged `scale` times, within `max_side` pixels.
fn capture(from: &RECT, scale: u32, max_side: u32) -> Result<Image, String> {
    let (w, h) = (from.right - from.left, from.bottom - from.top);
    let fit = (max_side as f32 / w.max(h) as f32).min(scale as f32);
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

/// Sizes are tried until one gives a round.
fn read_round(ocr: &Ocr, image: &Image) -> Result<Option<Round>, String> {
    for scale in [3, 5, 2] {
        let lines = ocr.read(&image.clear_text(ROUND_DIGITS, scale, PADDING))?;
        if let Some(round) = lines.iter().find_map(|line| Round::find(&text(line))) {
            return Ok(Some(round));
        }
    }
    // The tight cut assumes the usual interface size.
    let lines = ocr.read(&image.clear_text(WHOLE, 3, PADDING))?;
    Ok(lines.iter().find_map(|line| Round::find(&text(line))))
}

fn read_level(
    ocr: &Ocr,
    image: &Image,
    needed: &[u32],
) -> Result<(Option<u8>, Option<u32>), String> {
    let mut best = (None, None);
    for scale in [3, 2, 4] {
        let lines = ocr.read(&image.clear_text(WHOLE, scale, PADDING))?;
        let words: Vec<&str> = lines.iter().flatten().map(|word| &*word.text).collect();
        let (level, xp) = level_and_xp(&words, needed);
        best = (best.0.or(level), best.1.or(xp));
        if best.0.is_some() && best.1.is_some() {
            break;
        }
    }
    Ok(best)
}

/// From words such as "Lvl.", "7", "6/60".
fn level_and_xp(words: &[&str], needed: &[u32]) -> (Option<u8>, Option<u32>) {
    let level = words
        .iter()
        .filter_map(|word| word.trim_end_matches('.').parse::<u8>().ok())
        .find(|level| (1..=11).contains(level));
    let xp = words.iter().find_map(|word| {
        let (have, need) = word.split_once('/')?;
        let (have, need): (u32, u32) = (have.parse().ok()?, need.parse().ok()?);
        let expected = *needed.get(usize::from(level?) - 1)?;
        (need == expected && have < need).then_some(have)
    });
    (level, xp)
}

/// Scale of the picture and the space between the repeated numbers, in percent
/// of their height. Windows misses or mistakes some numbers at every one of
/// them (11 when it is tight, 9 when it is wide), so two have to agree. Chosen
/// on 0 to 110 in six fonts: none wrong, one of 666 not read.
const GOLD_TRIES: [(u32, usize); 4] = [(4, 90), (3, 110), (3, 70), (4, 50)];

fn read_gold(ocr: &Ocr, image: &Image) -> Result<Option<u32>, String> {
    let mut found = Vec::new();
    for (scale, space) in GOLD_TRIES {
        let Some(number) = repeat_number(&image.clear_text(WHOLE, scale, 0), space) else {
            continue;
        };
        let lines = ocr.read(&number)?;
        let words = lines.iter().flatten().map(|word| &*word.text);
        if let Some(gold) = one_of_three(&words.collect::<String>()) {
            if found.contains(&gold) {
                return Ok(Some(gold));
            }
            found.push(gold);
        }
    }
    Ok(None)
}

/// A connected dark shape in a picture.
struct Shape {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
    pixels: Vec<usize>,
}

impl Shape {
    fn width(&self) -> usize {
        self.right - self.left + 1
    }

    fn height(&self) -> usize {
        self.bottom - self.top + 1
    }

    /// The coin in front of the gold. Two digits that touch are wider.
    fn is_round(&self) -> bool {
        (85..=120).contains(&(self.width() * 100 / self.height()))
    }

    /// Whether this is the digit to the left of `next`. A 1 has a lot of empty
    /// space around it, so the size and the line count more than the distance.
    fn is_before(&self, next: &Self) -> bool {
        let percent = |part: usize| part * 100 / next.height();
        percent(self.top.abs_diff(next.top)) <= 15
            && percent(self.bottom.abs_diff(next.bottom)) <= 15
            && percent(next.left.saturating_sub(self.right)) <= 50
            && !self.is_round()
    }
}

/// OCR does not see a single digit, but it does see three of them. The coin in
/// front and the border around are left out. `image` is dark on white, `space`
/// is in percent of the number's height.
fn repeat_number(image: &Image, space: usize) -> Option<Image> {
    const TIMES: usize = 3;
    let (width, height) = (image.width as usize, image.height as usize);
    let dark = |at: usize| image.pixels[at * 4] < 145;
    let mut seen = vec![false; width * height];
    let mut shapes: Vec<Shape> = Vec::new();
    for start in 0..width * height {
        if seen[start] || !dark(start) {
            continue;
        }
        seen[start] = true;
        let mut pixels = vec![start];
        let mut next = 0;
        while let Some(at) = pixels.get(next).copied() {
            next += 1;
            let (x, y) = (at % width, at / width);
            let around = [
                (x > 0).then(|| at - 1),
                (x + 1 < width).then(|| at + 1),
                (y > 0).then(|| at - width),
                (y + 1 < height).then(|| at + width),
            ];
            for other in around.into_iter().flatten() {
                if !seen[other] && dark(other) {
                    seen[other] = true;
                    pixels.push(other);
                }
            }
        }
        let columns = pixels.iter().map(|at| at % width);
        let rows = pixels.iter().map(|at| at / width);
        let shape = Shape {
            left: columns.clone().min().unwrap_or(0),
            right: columns.max().unwrap_or(0),
            top: rows.clone().min().unwrap_or(0),
            bottom: rows.max().unwrap_or(0),
            pixels,
        };
        let inside =
            shape.left > 0 && shape.top > 0 && shape.right + 1 < width && shape.bottom + 1 < height;
        if inside && shape.height() * 10 >= height * 3 {
            shapes.push(shape);
        }
    }
    // From the last digit to the left.
    shapes.sort_by_key(|shape| shape.left);
    let mut digits: Vec<Shape> = Vec::new();
    while let Some(shape) = shapes.pop() {
        match digits.last() {
            None if shape.is_round() => {}
            Some(next) if !shape.is_before(next) => break,
            _ => digits.push(shape),
        }
    }
    let left = digits.last()?.left;
    let right = digits.iter().map(|digit| digit.right).max()?;

    let padding = PADDING as usize;
    let step = right - left + 1 + digits.last()?.height() * space / 100;
    let (full_w, full_h) = (TIMES * step + 2 * padding, height + 2 * padding);
    let mut pixels = vec![255; full_w * full_h * 4];
    for at in digits.iter().flat_map(|digit| &digit.pixels) {
        for time in 0..TIMES {
            let x = at % width - left + time * step + padding;
            let to = ((at / width + padding) * full_w + x) * 4;
            pixels[to..to + 3].copy_from_slice(&image.pixels[at * 4..at * 4 + 3]);
        }
    }
    Some(Image {
        width: full_w as u32,
        height: full_h as u32,
        pixels,
    })
}

/// "646464" is 64. Anything that does not repeat was misread.
fn one_of_three(text: &str) -> Option<u32> {
    let digit = |letter| match letter {
        'o' | 'O' => Some('0'),
        'l' | 'I' | '|' => Some('1'),
        '0'..='9' => Some(letter),
        _ => None,
    };
    let digits: String = text.chars().filter_map(digit).collect();
    let (first, rest) = digits.split_at(digits.len() / 3);
    let same = !first.is_empty() && rest == first.repeat(2);
    same.then(|| first.parse().ok())?
        .filter(|gold| *gold <= 300)
}

/// Reads all five cards. The second picture is the same shop in its real size.
fn read_shop(ocr: &Ocr, large: &Image, small: &Image, names: &Names) -> Result<Shop, String> {
    let mut lines = ocr.read(large)?;
    lines.extend(ocr.read(small)?);
    let mut shop = [Card::Empty; CARDS];
    for (name, left) in find_names(&lines, names) {
        if let Some(card) = card_at(left).and_then(|at| shop.get_mut(at))
            && *card == Card::Empty
        {
            *card = Card::Champion(name);
        }
    }
    // Without any name the shop is closed or covered.
    if shop == [Card::Empty; CARDS] {
        return Ok(shop);
    }
    for (at, card) in shop.iter_mut().enumerate() {
        let place = name_on_card(at);
        if *card != Card::Empty || small.contrast(place) < WITH_TEXT {
            continue;
        }
        // OCR skips very short names, such as Vi, unless they are repeated.
        let mut found = None;
        for (scale, gap) in [(3, 3), (3, 6), (2, 4)] {
            let Some(row) = small.clear_text(place, scale, 0).repeated(gap) else {
                break;
            };
            let words = ocr.read(&row)?.into_iter().flatten();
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

/// "Vi", or "ViViViVi" when OCR sees no gaps.
fn short_name(text: &str, names: &Names) -> Option<usize> {
    names.closest(text).or_else(|| {
        let letters: Vec<char> = text.chars().collect();
        let length = letters.len() / 4;
        let same = letters
            .chunks_exact(length.max(1))
            .all(|part| part == &letters[..length]);
        let whole = length >= 2 && letters.len() % 4 == 0 && same;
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
    part(left / SHOP.w, 0.55, 0.75 * CARD_WIDTH / SHOP.w, 0.40)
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
    (GOLD.y + GOLD.h, SHOP.y)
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
    fn rounds_go_forward_unless_seen_twice() {
        let round = |stage, round| Round { stage, round };
        let mut odd = None;
        assert!(fits(None, &mut odd, round(4, 5)));
        assert!(fits(Some(round(2, 7)), &mut odd, round(3, 1)));
        assert!(!fits(Some(round(3, 1)), &mut odd, round(8, 1)));
        assert!(!fits(Some(round(3, 1)), &mut odd, round(2, 1)));
        assert!(fits(Some(round(3, 1)), &mut odd, round(2, 1)));
        assert_eq!(Round::find("x 4 \u{2014} 2"), Some(round(4, 2)));
        assert_eq!(Round::find("0 4 \u{2013} 2 16"), None);
        assert_eq!(Round::find("16"), None);
        assert_eq!(Round::find("3-10"), Some(round(3, 10)));
        assert_eq!(Round::find("3-11"), None);
        assert_eq!(Round::find("3-0"), None);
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
        assert_eq!(step("later"), None);
    }

    #[test]
    fn numbers_are_checked() {
        let xp = [2, 2, 6, 10, 20, 36, 60, 68, 68];
        assert_eq!(
            level_and_xp(&["Lvl.", "7", "6/60"], &xp),
            (Some(7), Some(6))
        );
        assert_eq!(level_and_xp(&["Lvl.", "8", "6/60"], &xp), (Some(8), None));
        assert_eq!(level_and_xp(&["Lvl.", "12"], &xp), (None, None));
        assert_eq!(one_of_three("50 50 50"), Some(50));
        assert_eq!(one_of_three("e 64 64 6"), None);
        assert_eq!(one_of_three("ooo"), Some(0));
        assert_eq!(one_of_three("1O1O1O"), Some(10));
        assert_eq!(one_of_three(""), None);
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
        assert_eq!((card_at(0.0), card_at(0.99)), (None, None));
        // The places of the names stay inside the picture.
        for at in 0..CARDS {
            let name = name_on_card(at);
            assert!(name.x >= 0.0 && name.x + name.w <= 1.0);
            assert_eq!(card_at(name.x + 0.01), Some(at));
        }
    }

    #[test]
    fn a_narrow_digit_is_kept_and_the_coin_is_not() {
        let number = |blocks: &[(usize, usize, usize, usize)]| {
            let (width, height) = (90, 40);
            let mut pixels = vec![255u8; width * height * 4];
            for &(x, y, w, h) in blocks {
                for row in y..y + h {
                    pixels[(row * width + x) * 4..(row * width + x + w) * 4].fill(0);
                }
            }
            let image = Image {
                width: width as u32,
                height: height as u32,
                pixels,
            };
            // The digits are 20 high, so the space is 10.
            repeat_number(&image, 50).map(|row| (row.width - 2 * PADDING) / 3 - 10)
        };
        let border = (0, 0, 90, 2);
        let coin = (10, 11, 19, 18);
        // A 1 with 7 empty pixels before the 2.
        assert_eq!(
            number(&[border, coin, (40, 10, 4, 20), (51, 10, 11, 20)]),
            Some(22)
        );
        // The coin stays out, however close it is.
        assert_eq!(
            number(&[border, (30, 11, 19, 18), (51, 10, 11, 20)]),
            Some(11)
        );
        // Two digits that touch each other.
        assert_eq!(number(&[border, coin, (40, 10, 27, 20)]), Some(27));
        assert_eq!(number(&[border, coin]), None);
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
