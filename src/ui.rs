//! Building blocks of the panel: cards with rows, one accent colour, and
//! colour otherwise only where it means something.

use crate::{
    paint::{self, APP_ICON, Align, Color, Font, Op, Rect, rgb},
    settings::Switch,
};

pub const WIDTH: f32 = 320.0;
/// The panel of the compact view.
pub const SLIM: f32 = 264.0;
const EDGE: f32 = 12.0;
const CARD_WIDTH: f32 = WIDTH - 2.0 * EDGE;
const CARD_RADIUS: f32 = 13.0;
/// Inside of a card, left and right.
const PAD: f32 = 12.0;
const GAP: f32 = 10.0;
/// From one column of the wide window to the next one.
const COLUMN: f32 = CARD_WIDTH + GAP;
pub const COLUMNS: usize = 3;
/// The window for a second monitor.
pub const WIDE: f32 = WIDTH + (COLUMNS - 1) as f32 * COLUMN;
/// A longer list goes on in the next column.
const ROWS: usize = 8;
/// Pictures at the start of a row.
const LEAD: f32 = 30.0;
const SLIM_LEAD: f32 = 24.0;
pub const PILL: f32 = 40.0;
/// Room for a step in the bar.
const LONGEST: f32 = 190.0;

pub const PANEL: Color = rgb(0x1C_1C1E);
pub const WHITE: Color = rgb(0xFF_FFFF);
pub const SECOND: Color = rgb(0xEB_EBF5).fade(0.62);
pub const THIRD: Color = rgb(0xEB_EBF5).fade(0.40);
pub const BLUE: Color = rgb(0x0A_84FF);
pub const GREEN: Color = rgb(0x30_D158);
pub const RED: Color = rgb(0xFF_453A);
pub const ORANGE: Color = rgb(0xFF_9F0A);
pub const YELLOW: Color = rgb(0xFF_D60A);
pub const PURPLE: Color = rgb(0xBF_5AF2);
pub const GREY: Color = rgb(0x98_989D);
const DARK: Color = rgb(0x1C_1C1E);
const FILL: Color = rgb(0x78_7880);
const CARD: Color = WHITE.fade(0.075);
const TIP: Color = rgb(0x3A_3A3C);
const LINE: Color = WHITE.fade(0.085);

/// Signs of the system's icon font, the same in Windows 10 and 11.
pub mod sign {
    pub const BACK: char = '\u{e72b}';
    pub const BOOK: char = '\u{e736}';
    pub const BOX: char = '\u{e7b8}';
    pub const CHECK: char = '\u{e73e}';
    pub const CLOSE: char = '\u{e711}';
    pub const COPY: char = '\u{e8c8}';
    pub const DOWN: char = '\u{e70d}';
    pub const SUN: char = '\u{e706}';
    pub const GEAR: char = '\u{e713}';
    pub const INFO: char = '\u{e946}';
    pub const LEVEL: char = '\u{e74a}';
    pub const NEXT: char = '\u{e76c}';
    pub const PEOPLE: char = '\u{e716}';
    pub const ROLL: char = '\u{e72c}';
    pub const SAVE: char = '\u{e8c7}';
    pub const STAR: char = '\u{e734}';
    pub const STARRED: char = '\u{e735}';
    pub const UNLOCK: char = '\u{e785}';
    pub const UP: char = '\u{e70e}';
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    Main,
    Settings,
    Comps,
    /// The guide of the chosen comp.
    Guide,
    /// Everything to look up, on tabs.
    Sheets,
    /// What is special in this match.
    Encounters,
    /// The augments that were on offer, and which were taken.
    Augments,
    Languages,
    /// The key that sells.
    Keys,
    /// Who the other players of the match are.
    Lobby,
    /// Where the player plays.
    Regions,
}

/// Lists of comps to choose from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Fits,
    All,
    /// What works in Double Up.
    Duo,
}

/// What a click does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Open(Screen),
    Back,
    /// Folds the panel into a bar, or unfolds it.
    Fold,
    /// A place in `VIEWS`.
    View(usize),
    EveryRival,
    Toggle(Switch),
    /// A place in `LANGUAGES`.
    Language(usize),
    /// The key that sells, or None for the one that the game has.
    SellKey(Option<u8>),
    /// A place in `stats::REGIONS`, or None for what the Riot Client says.
    Region(Option<usize>),
    Tab(Tab),
    /// One of the sheets to look something up.
    Sheet(usize),
    Comp(Option<usize>),
    /// Keeps a comp at the top of the lists, or not any more.
    Pin(usize),
    /// Asks for help with a locked champion, or not any more.
    Ask(usize),
    /// Tells what is special in this match.
    Encounter(Option<usize>),
    /// Tells that an augment was taken, or that it was not.
    Augment(usize),
    CopyComp,
    /// Goes on with a newer version of the program.
    Update,
    /// Looks for one.
    CheckVersion,
    /// Downloads comps and grades again.
    CheckLists,
    /// Only for the mouse on it: one of the `tips` of the screen shows up.
    Explain(usize),
    Quit,
}

/// A place that can be clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub at: Rect,
    pub action: Action,
    /// Of the light that shows up under the mouse.
    pub light: Rect,
    pub radius: f32,
}

impl Zone {
    fn moved(self, x: f32, y: f32) -> Self {
        Self {
            at: self.at.moved(x, y),
            light: self.light.moved(x, y),
            ..self
        }
    }
}

pub fn cost_color(cost: u8) -> Color {
    match cost {
        1 => GREY,
        2 => GREEN,
        3 => BLUE,
        4 => PURPLE,
        5 | 6 => YELLOW,
        _ => rgb(0xFF_A8E2),
    }
}

/// For the letter of a comp or the grade of an augment.
pub fn tier_color(tier: &str) -> Color {
    match tier.chars().next() {
        Some('S') => rgb(0xFF_6961),
        Some('A') => ORANGE,
        Some('B') => YELLOW,
        Some('C') => GREEN,
        // Good only with the right augment, item or encounter.
        Some('X') => BLUE,
        _ => GREY,
    }
}

/// As the game colours the steps of a trait.
pub fn look_color(look: u8) -> Color {
    match look {
        6 => rgb(0x9F_ECFF),
        5 => rgb(0xFF_CC4D),
        3 => rgb(0xBC_C8D6),
        _ => rgb(0xD8_9A6A),
    }
}

/// How often a reward comes, in percent.
pub fn share_color(share: u32) -> Color {
    match share {
        0..10 => ORANGE,
        10..40 => YELLOW,
        _ => GREEN,
    }
}

pub fn chance_color(chance: u8) -> Color {
    match chance {
        0..40 => rgb(0xFF_6961),
        40..60 => WHITE,
        _ => GREEN,
    }
}

/// Room of a text, split into lines when a width is given.
pub fn measure(text: &str, font: Font, width: Option<f32>) -> [f32; 2] {
    paint::with(|painter| painter.size_of(text, font, width)).unwrap_or([60.0, 16.0])
}

// ---------------------------------------------------------------------- rows

#[derive(Clone, Debug, PartialEq)]
pub enum Lead {
    None,
    Champion {
        id: String,
        cost: u8,
    },
    Item(String),
    Sign(char, Color),
    Tier(String),
    /// Some gold, or something else that is counted.
    Coin(String, Color),
    /// Any champion of this price.
    Cost(u8),
}

/// What stands at the end of a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Trail {
    Text(String),
    Value(String, Color),
    Large(String, Color),
    /// A small sign, such as an arrow.
    Sign(char),
    Check,
    /// How far the knob is to the right.
    Switch(f32),
    Tier(String),
    Items(Vec<String>),
    /// A portrait with the price and how clear it is.
    Champion(String, u8, f32),
    /// Whether a comp is pinned, and its place in the guide.
    Pin(bool, usize),
}

/// The shop sells champions for 1 to 5 gold.
pub const PRICES: usize = 5;
const BETWEEN: f32 = 8.0;
const ITEM: f32 = 22.0;

impl Trail {
    fn width(&self) -> f32 {
        match self {
            Self::Text(text) => measure(text, Font::Body, None)[0].min(130.0),
            Self::Value(text, _) => measure(text, Font::Strong, None)[0],
            Self::Large(text, _) => measure(text, Font::Value, None)[0],
            Self::Sign(_) => 12.0,
            Self::Check => 14.0,
            Self::Switch(_) => 40.0,
            Self::Tier(_) | Self::Pin(..) | Self::Champion(..) => 22.0,
            Self::Items(items) => items.len() as f32 * (ITEM + 3.0) - 3.0,
        }
    }
}

/// A trait with the number of its champions, in the colour of its step.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub icon: String,
    pub text: String,
    pub color: Color,
}

impl Mark {
    const HEIGHT: f32 = 19.0;

    /// Only some letters, without a picture.
    pub fn plain(text: impl Into<String>, color: Color) -> Self {
        Self {
            icon: String::new(),
            text: text.into(),
            color,
        }
    }

    fn width(&self) -> f32 {
        let room = if self.icon.is_empty() { 14.0 } else { 29.0 };
        measure(&self.text, Font::SmallStrong, None)[0] + room
    }
}

/// A small portrait with a few letters on its lower edge.
#[derive(Clone, Debug, PartialEq)]
pub struct Portrait {
    pub id: String,
    pub cost: u8,
    pub text: String,
    pub color: Color,
}

impl Portrait {
    const SIZE: f32 = 24.0;
    /// With the letters, which hang over a little.
    const HEIGHT: f32 = 28.0;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    lead: Lead,
    title: String,
    color: Color,
    strong: bool,
    /// The one to look at before all others.
    first: bool,
    sub: String,
    /// Champions below the text, as many as fit in one line.
    portraits: Vec<Portrait>,
    /// Small signs below them, as many as fit in one line.
    marks: Vec<Mark>,
    /// Shows up with the mouse on a small sign behind the title.
    tip: String,
    trail: Vec<Trail>,
    action: Option<Action>,
}

impl Row {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            lead: Lead::None,
            title: title.into(),
            color: WHITE,
            strong: false,
            first: false,
            sub: String::new(),
            portraits: Vec::new(),
            marks: Vec::new(),
            tip: String::new(),
            trail: Vec::new(),
            action: None,
        }
    }

    pub fn lead(mut self, lead: Lead) -> Self {
        self.lead = lead;
        self
    }

    pub fn sub(mut self, sub: impl Into<String>) -> Self {
        self.sub = sub.into();
        self.strong = !self.sub.is_empty();
        self
    }

    /// The same in one line.
    pub fn brief(mut self) -> Self {
        self.strong = false;
        self.sub.clear();
        self.portraits.clear();
        self.marks.clear();
        self
    }

    /// Stands out from the other rows.
    pub fn first(mut self) -> Self {
        (self.strong, self.first) = (true, true);
        self
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn picture(&self) -> &Lead {
        &self.lead
    }

    /// The item in front of the row and the champion at its end.
    pub fn item_for(&self) -> Option<(&str, &str)> {
        let Lead::Item(item) = &self.lead else {
            return None;
        };
        self.trail.iter().find_map(|one| match one {
            Trail::Champion(id, ..) => Some((&**item, &**id)),
            _ => None,
        })
    }

    pub fn portraits(mut self, portraits: Vec<Portrait>) -> Self {
        self.portraits = portraits;
        self
    }

    pub fn marks(mut self, marks: Vec<Mark>) -> Self {
        self.marks = marks;
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    pub fn tip(mut self, tip: impl Into<String>) -> Self {
        self.tip = tip.into();
        self
    }

    pub fn trail(mut self, trail: Trail) -> Self {
        self.trail.push(trail);
        self
    }

    pub fn action(mut self, action: Action) -> Self {
        self.action = Some(action);
        self
    }

    /// Leads to another screen.
    pub fn opens(self, screen: Screen) -> Self {
        self.action(Action::Open(screen))
            .trail(Trail::Sign(sign::NEXT))
    }
}

// --------------------------------------------------------------------- parts

/// How much room a part has from left to right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Span {
    /// With low rows, for the compact view.
    Slim,
    #[default]
    Usual,
    /// As wide as all columns together.
    Wide,
}

/// The start of a heading or a card, where another column can begin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Block {
    op: usize,
    zone: usize,
    top: f32,
    /// What follows belongs to it.
    is_heading: bool,
}

/// Drawings from top to bottom, with the places to click.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub ops: Vec<Op>,
    pub zones: Vec<Zone>,
    /// Words that show up with the mouse on their sign.
    pub tips: Vec<String>,
    pub height: f32,
    pub span: Span,
    /// Becomes several columns, so long lists are cut into pieces.
    pub is_flowing: bool,
    blocks: Vec<Block>,
}

/// Room around the words of a tip.
const TIP_PAD: f32 = 10.0;

/// The words of a tip on top of everything else, in the column of their sign.
/// `height` is that of the panel.
pub fn bubble(text: &str, sign: Rect, height: f32) -> Vec<Op> {
    let width = CARD_WIDTH - 2.0 * TIP_PAD;
    let [_, high] = measure(text, Font::Small, Some(width));
    let high = high + 2.0 * TIP_PAD;
    let (upper, lower) = (sign.y, sign.y + sign.h);
    let column = ((sign.x - EDGE) / COLUMN).floor().max(0.0);
    let y = if lower + high + EDGE <= height {
        lower
    } else {
        (upper - high).max(EDGE)
    };
    let at = Rect::new(EDGE + column * COLUMN, y, CARD_WIDTH, high);
    vec![
        Op::Box {
            at,
            radius: TIP_PAD,
            color: TIP,
        },
        Op::Frame {
            at,
            radius: TIP_PAD,
            color: WHITE.fade(0.18),
            line: 1.0,
        },
        Op::Text {
            at: at.inset(TIP_PAD),
            text: text.to_owned(),
            font: Font::Small,
            color: WHITE.fade(0.86),
            align: Align::Left,
            wrap: true,
        },
    ]
}

/// The whole panel. The body scrolls under the head.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub width: f32,
    pub head: Part,
    pub body: Part,
}

/// Where each column begins when blocks with these upper edges, and the end
/// after them, are spread so that the longest column is as short as possible.
fn starts_of_columns(tops: &[f32]) -> Vec<usize> {
    let count = tops.len() - 1;
    let spread = |most: f32| {
        let mut starts = vec![0];
        for at in 1..count {
            let first = tops[*starts.last().expect("never empty")];
            if tops[at + 1] - first > most {
                starts.push(at);
            }
        }
        starts
    };
    let heights = tops.windows(2).map(|two| two[1] - two[0]);
    let (mut low, mut high) = (heights.fold(0.0, f32::max), tops[count] - tops[0]);
    if spread(low).len() <= COLUMNS {
        return spread(low);
    }
    while high - low > 1.0 {
        let middle = f32::midpoint(low, high);
        if spread(middle).len() <= COLUMNS {
            high = middle;
        } else {
            low = middle;
        }
    }
    spread(high)
}

/// A card that is still growing.
pub struct Card {
    op: usize,
    top: f32,
    empty: bool,
}

impl Part {
    pub fn new(span: Span) -> Self {
        Self {
            span,
            ..Self::default()
        }
    }

    /// One that `flow` makes columns of.
    pub fn flowing() -> Self {
        Self {
            is_flowing: true,
            ..Self::default()
        }
    }

    pub fn width(&self) -> f32 {
        match self.span {
            Span::Slim => SLIM,
            Span::Usual => WIDTH,
            Span::Wide => WIDE,
        }
    }

    /// A heading keeps the card below it.
    fn begin(&mut self, is_heading: bool) {
        if self.blocks.last().is_some_and(|last| last.is_heading) && !is_heading {
            if let Some(last) = self.blocks.last_mut() {
                last.is_heading = false;
            }
            return;
        }
        self.blocks.push(Block {
            op: self.ops.len(),
            zone: self.zones.len(),
            top: self.height,
            is_heading,
        });
    }

    /// Puts parts next to each other, each of them in a column of its own.
    pub fn beside(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut all = Self::new(Span::Wide);
        for (place, part) in parts.into_iter().enumerate() {
            all.join(part, [place as f32 * COLUMN, 0.0]);
        }
        all
    }

    /// Adds the drawings of another part at a place.
    fn join(&mut self, part: Self, [x, y]: [f32; 2]) {
        let known = self.tips.len();
        self.height = self.height.max(y + part.height);
        let ops = part.ops.into_iter().map(|op| op.moved(x, y));
        self.ops.extend(ops);
        self.zones.extend(part.zones.into_iter().map(|zone| Zone {
            action: match zone.action {
                Action::Explain(tip) => Action::Explain(known + tip),
                action => action,
            },
            ..zone.moved(x, y)
        }));
        self.tips.extend(part.tips);
    }

    /// Spreads everything over the columns, from top to bottom and then to the
    /// right, so that the longest one is as short as possible.
    pub fn flow(mut self) -> Self {
        let mut blocks = std::mem::take(&mut self.blocks);
        if blocks.first().is_none_or(|first| first.op > 0) {
            blocks.insert(0, Block::default());
        }
        blocks[0].top = 0.0;
        let end = Block {
            op: self.ops.len(),
            zone: self.zones.len(),
            top: self.height,
            is_heading: false,
        };
        let tops: Vec<f32> = blocks.iter().chain([&end]).map(|one| one.top).collect();
        let starts = starts_of_columns(&tops);
        let mut all = Self {
            tips: self.tips,
            ..Self::new(Span::Wide)
        };
        let (mut ops, mut zones) = (self.ops.into_iter(), self.zones.into_iter());
        for (place, first) in starts.iter().enumerate() {
            let from = blocks[*first];
            let to = starts.get(place + 1).map_or(end, |next| blocks[*next]);
            let (x, y) = (place as f32 * COLUMN, -from.top);
            let ops = ops.by_ref().take(to.op - from.op);
            all.ops.extend(ops.map(|op| op.moved(x, y)));
            let zones = zones.by_ref().take(to.zone - from.zone);
            all.zones.extend(zones.map(|zone| zone.moved(x, y)));
            all.height = all.height.max(to.top - from.top);
        }
        all
    }

    fn card_width(&self) -> f32 {
        self.width() - 2.0 * EDGE
    }

    pub fn fill(&mut self, at: Rect, radius: f32, color: Color) {
        self.ops.push(Op::Box { at, radius, color });
    }

    pub fn text(&mut self, at: Rect, text: &str, font: Font, color: Color, align: Align) {
        self.words(at, text, font, color, align, false);
    }

    fn words(&mut self, at: Rect, text: &str, font: Font, color: Color, align: Align, wrap: bool) {
        self.ops.push(Op::Text {
            at,
            text: text.to_owned(),
            font,
            color,
            align,
            wrap,
        });
    }

    fn sign(&mut self, at: Rect, sign: char, size: u16, color: Color) {
        let text = sign.to_string();
        self.text(at, &text, Font::Symbol(size), color, Align::Center);
    }

    pub fn item(&mut self, at: Rect, id: &str) {
        self.ops.push(Op::Picture {
            at,
            radius: at.w * 0.24,
            id: id.to_owned(),
            alpha: 1.0,
        });
    }

    /// A round portrait in the colour of its price.
    pub fn champion(&mut self, at: Rect, id: &str, cost: u8, alpha: f32) {
        self.ops.push(Op::Picture {
            at: at.inset(1.0),
            radius: at.w / 2.0,
            id: id.to_owned(),
            alpha,
        });
        self.ops.push(Op::Frame {
            at,
            radius: at.w / 2.0,
            color: cost_color(cost).fade(alpha),
            line: 1.6,
        });
    }

    /// The small green sign on the edge of a portrait.
    pub fn badge(&mut self, portrait: Rect) {
        let (x, y) = (portrait.x + portrait.w, portrait.y + portrait.h);
        let at = Rect::new(x - 10.0, y - 10.0, 13.0, 13.0);
        self.fill(at, 6.5, GREEN);
        self.sign(at, sign::CHECK, 8, rgb(0x06_250F));
    }

    /// A price in its colour, for any champion that has it.
    fn cost(&mut self, at: Rect, cost: u8) {
        let color = cost_color(cost);
        self.fill(at, at.w * 0.28, color.fade(0.22));
        self.ops.push(Op::Frame {
            at,
            radius: at.w * 0.28,
            color,
            line: 1.6,
        });
        let text = cost.to_string();
        self.text(at, &text, Font::Bold(13), WHITE, Align::Center);
    }

    pub fn tier(&mut self, at: Rect, tier: &str) {
        self.fill(at, 6.0, tier_color(tier));
        self.text(at, tier, Font::Bold(13), DARK, Align::Center);
    }

    pub fn button(&mut self, x: f32, y: f32, sign: char, action: Action) {
        let at = Rect::new(x, y, 28.0, 28.0);
        self.fill(at, 14.0, FILL.fade(0.28));
        self.sign(at, sign, 12, WHITE.fade(0.86));
        self.zones.push(Zone {
            at: at.inset(-2.0),
            action,
            light: at,
            radius: 14.0,
        });
    }

    /// Buttons from right to left. Returns where they begin.
    fn buttons(&mut self, y: f32, gap: f32, buttons: &[(char, Action)]) -> f32 {
        let mut right = self.width() - EDGE;
        for (sign, action) in buttons {
            right -= 28.0;
            self.button(right, y, *sign, *action);
            right -= gap;
        }
        right
    }

    /// The head of the compact view: as many words as there is room for.
    pub fn slim_head(&mut self, words: &[(String, Font, Color)], buttons: &[(char, Action)]) {
        let right = self.buttons(8.0, 4.0, buttons);
        let mut x = EDGE + 4.0;
        for (text, font, color) in words {
            let [width, _] = measure(text, *font, None);
            if x + width > right {
                break;
            }
            let at = Rect::new(x, 8.0, width + 1.0, 28.0);
            self.text(at, text, *font, *color, Align::Left);
            x += width + 9.0;
        }
        self.height = 44.0;
    }

    /// The head of the first screen.
    pub fn title(&mut self, app: bool, title: &str, sub: &str, buttons: &[(char, Action)]) {
        let right = self.buttons(16.0, 7.0, buttons);
        let mut left = EDGE + 4.0;
        if app {
            let at = Rect::new(EDGE + 2.0, 13.0, 34.0, 34.0);
            self.ops.push(Op::Picture {
                at,
                radius: 0.0,
                id: APP_ICON.into(),
                alpha: 1.0,
            });
            left = at.x + at.w + 10.0;
        }
        let font = if app { Font::Title } else { Font::Huge };
        let room = right - left;
        let title_at = Rect::new(left, 10.0, room, 24.0);
        self.text(title_at, title, font, WHITE, Align::Left);
        let sub_at = Rect::new(left, 34.0, room, 16.0);
        self.text(sub_at, sub, Font::Small, SECOND, Align::Left);
        self.height = 60.0;
    }

    /// The head of the other screens.
    pub fn bar(&mut self, title: &str) {
        self.button(EDGE, 12.0, sign::BACK, Action::Back);
        let side = EDGE + 28.0 + 8.0;
        let at = Rect::new(side, 12.0, self.width() - 2.0 * side, 28.0);
        self.text(at, title, Font::Title, WHITE, Align::Center);
        self.height = 50.0;
    }

    pub fn heading(&mut self, text: &str) {
        self.begin(true);
        let at = Rect::new(
            EDGE + PAD,
            self.height + 2.0,
            self.card_width() - 2.0 * PAD,
            16.0,
        );
        self.text(at, text, Font::SmallStrong, SECOND, Align::Left);
        self.height += 23.0;
    }

    /// A heading with a sign that explains it.
    pub fn heading_with(&mut self, text: &str, tip: String) {
        let [width, _] = measure(text, Font::SmallStrong, None);
        let middle = self.height + 10.0;
        self.heading(text);
        self.info(EDGE + PAD + width, middle, tip);
    }

    /// The sign of a tip, right behind a text that ends at `x`.
    fn info(&mut self, x: f32, middle: f32, tip: String) {
        let at = Rect::new(x + 2.0, middle - 11.0, 22.0, 22.0);
        self.sign(at, sign::INFO, 12, SECOND);
        self.zones.push(Zone {
            at,
            action: Action::Explain(self.tips.len()),
            light: at,
            radius: at.w / 2.0,
        });
        self.tips.push(tip);
    }

    /// The same for a heading that matters as much as what follows.
    pub fn step_with(&mut self, text: &str, tip: &str) {
        let [width, _] = measure(text, Font::Strong, None);
        let middle = self.height + 12.0;
        self.step(text);
        let most = self.card_width() - 2.0 * PAD - 22.0;
        self.info(EDGE + PAD + width.min(most), middle, tip.to_owned());
    }

    /// A heading that matters as much as what follows, such as a price.
    pub fn step(&mut self, text: &str) {
        self.begin(true);
        let width = self.card_width() - 2.0 * PAD;
        let [_, height] = measure(text, Font::Strong, Some(width));
        let at = Rect::new(EDGE + PAD, self.height + 3.0, width, height);
        self.words(at, text, Font::Strong, WHITE, Align::Left, true);
        self.height += height + 9.0;
    }

    /// Small words under a card.
    pub fn note(&mut self, text: &str, color: Color) {
        self.small(text, color, Align::Left);
    }

    pub fn small(&mut self, text: &str, color: Color, align: Align) {
        let width = self.card_width() - 2.0 * PAD;
        let [_, height] = measure(text, Font::Small, Some(width));
        let at = Rect::new(EDGE + PAD, self.height - 4.0, width, height);
        self.words(at, text, Font::Small, color, align, true);
        self.height += height + GAP - 2.0;
    }

    pub fn card(&mut self, rows: &[Row]) {
        let size = if self.is_flowing { ROWS } else { usize::MAX };
        for rows in rows.chunks(size) {
            let mut card = self.open_card();
            for row in rows {
                self.row(&mut card, row);
            }
            self.close_card(card);
        }
    }

    pub fn open_card(&mut self) -> Card {
        self.begin(false);
        let op = self.ops.len();
        self.fill(Rect::default(), CARD_RADIUS, CARD);
        Card {
            op,
            top: self.height,
            empty: true,
        }
    }

    /// Room above something in a card that has none of its own.
    pub fn gap(&mut self, by: f32) {
        self.height += by;
    }

    pub fn close_card(&mut self, card: Card) {
        let height = self.height - card.top;
        self.ops[card.op] = Op::Box {
            at: Rect::new(EDGE, card.top, self.card_width(), height),
            radius: CARD_RADIUS,
            color: CARD,
        };
        self.height += GAP;
    }

    pub fn row(&mut self, card: &mut Card, row: &Row) {
        let top = self.height;
        let (left, right) = (EDGE, EDGE + self.card_width());
        let (size, pad, low) = if self.span == Span::Slim {
            (SLIM_LEAD, 10.0, [32.0, 34.0])
        } else {
            (LEAD, 14.0, [38.0, 46.0])
        };
        let mut start = left + PAD;
        if row.lead != Lead::None {
            start += size + 10.0 - 2.0;
        }
        let trail: f32 = row.trail.iter().map(|one| one.width() + BETWEEN).sum();
        let room = right - PAD - trail - start;
        let font = if row.strong { Font::Strong } else { Font::Body };
        let lines = |text: &str, font: Font| {
            if text.is_empty() {
                return 0.0;
            }
            measure(text, font, Some(room))[1]
        };
        let (title, sub) = (lines(&row.title, font), lines(&row.sub, Font::Small));
        let is_plain = row.sub.is_empty() && row.lead == Lead::None;
        let least = low[usize::from(!is_plain)];
        let marks = if row.marks.is_empty() {
            0.0
        } else {
            Mark::HEIGHT + 5.0
        };
        let portraits = if row.portraits.is_empty() {
            0.0
        } else {
            Portrait::HEIGHT + 5.0
        };
        let height = (title + sub + portraits + marks + pad).max(least);
        if row.first {
            let at = Rect::new(left, top, right - left, height);
            self.fill(at.inset(3.0), CARD_RADIUS - 3.0, BLUE.fade(0.24));
        } else if !card.empty {
            let line = Rect::new(start, top, right - start, 1.0);
            self.fill(line, 0.0, LINE);
        }
        card.empty = false;

        let middle = top + height / 2.0;
        // Beside many lines the picture stays with the first ones.
        let lead_middle = if height > 70.0 { top + 26.0 } else { middle };
        let at = Rect::new(left + PAD - 2.0, lead_middle - size / 2.0, size, size);
        self.lead(at, &row.lead);
        let y = middle - (title + sub + portraits + marks) / 2.0;
        let at = Rect::new(start, y, room, title);
        self.words(at, &row.title, font, row.color, Align::Left, true);
        if sub > 0.0 {
            let at = Rect::new(start, y + title, room, sub);
            self.words(at, &row.sub, Font::Small, SECOND, Align::Left, true);
        }
        let mut x = start;
        for one in &row.portraits {
            if x + Portrait::SIZE > start + room {
                break;
            }
            self.portrait(one, x, y + title + sub + 5.0);
            x += Portrait::SIZE + 4.0;
        }
        x = start;
        for one in &row.marks {
            if x + one.width() > start + room {
                break;
            }
            x += self.mark(one, x, y + title + sub + portraits + 5.0) + 4.0;
        }
        // The light goes below the parts that have their own.
        if let Some(action) = row.action {
            let at = Rect::new(left, top, self.card_width(), height);
            self.zones.push(Zone {
                at,
                action,
                light: at.inset(3.0),
                radius: CARD_RADIUS - 3.0,
            });
        }
        if !row.tip.is_empty() {
            let [width, _] = measure(&row.title, font, None);
            self.info(start + width, y + title / 2.0, row.tip.clone());
        }
        let mut end = right - PAD;
        for one in row.trail.iter().rev() {
            let width = one.width();
            let at = Rect::new(end - width, top, width, height);
            self.trail(one, at);
            end -= width + BETWEEN;
        }
        self.height += height;
    }

    /// The picture at the start of a row.
    fn lead(&mut self, at: Rect, lead: &Lead) {
        match lead {
            Lead::None => {}
            Lead::Champion { id, cost } => self.champion(at, id, *cost, 1.0),
            Lead::Item(id) => self.item(at, id),
            Lead::Sign(sign, color) => {
                self.fill(at, at.w * 0.27, *color);
                self.sign(at, *sign, (at.w / 2.0) as u16, WHITE);
            }
            Lead::Tier(tier) => self.tier(at.inset((at.w - 22.0) / 2.0), tier),
            Lead::Coin(text, color) => {
                self.fill(at.inset(1.0), at.w / 2.0, *color);
                self.text(at, text, Font::Bold(12), DARK, Align::Center);
            }
            Lead::Cost(cost) => self.cost(at.inset(2.0), *cost),
        }
    }

    fn trail(&mut self, trail: &Trail, at: Rect) {
        let middle = at.y + at.h / 2.0;
        let square = |size: f32| Rect::new(at.x, middle - size / 2.0, size, size);
        match trail {
            Trail::Text(text) => self.text(at, text, Font::Body, SECOND, Align::Right),
            Trail::Value(text, color) => self.text(at, text, Font::Strong, *color, Align::Right),
            Trail::Large(text, color) => self.text(at, text, Font::Value, *color, Align::Right),
            Trail::Sign(sign) => self.sign(at, *sign, 10, THIRD),
            Trail::Check => self.sign(at, sign::CHECK, 14, BLUE),
            Trail::Switch(on) => {
                let at = Rect::new(at.x, middle - 12.0, 40.0, 24.0);
                self.fill(at, 12.0, FILL.fade(0.36).toward(GREEN, *on));
                let knob = Rect::new(at.x + 2.0 + 16.0 * on, at.y + 2.0, 20.0, 20.0);
                self.fill(knob, 10.0, WHITE);
            }
            Trail::Tier(tier) => self.tier(square(22.0), tier),
            Trail::Champion(id, cost, alpha) => self.champion(square(ITEM), id, *cost, *alpha),
            Trail::Items(items) => {
                for (place, id) in items.iter().enumerate() {
                    let x = place as f32 * (ITEM + 3.0);
                    self.item(square(ITEM).moved(x, 0.0), id);
                }
            }
            Trail::Pin(on, comp) => {
                let (sign, color) = if *on {
                    (sign::STARRED, YELLOW)
                } else {
                    (sign::STAR, THIRD)
                };
                self.sign(at, sign, 15, color);
                self.zones.push(Zone {
                    // Easy to hit without choosing the comp by mistake.
                    at: Rect::new(at.x - BETWEEN, at.y, at.w + BETWEEN + PAD, at.h),
                    action: Action::Pin(*comp),
                    light: square(30.0).moved(-4.0, 0.0),
                    radius: 8.0,
                });
            }
        }
    }

    /// Words of which one is chosen, together as wide as the cards.
    pub fn tabs(&mut self, all: &[(&'static str, bool, Action)]) {
        self.begin(false);
        let at = Rect::new(EDGE, self.height, self.card_width(), 32.0);
        let width = (at.w - 4.0) / all.len() as f32;
        self.fill(at, 8.0, FILL.fade(0.26));
        for (place, (text, chosen, action)) in all.iter().enumerate() {
            let x = at.x + 2.0 + place as f32 * width;
            let one = Rect::new(x, at.y + 2.0, width, at.h - 4.0);
            if *chosen {
                self.fill(one, 6.0, WHITE.fade(0.24));
            }
            let color = if *chosen { WHITE } else { WHITE.fade(0.78) };
            self.text(one, text, Font::SmallStrong, color, Align::Center);
            self.zones.push(Zone {
                at: one,
                action: *action,
                light: one,
                radius: 6.0,
            });
        }
        self.height += 32.0 + GAP;
    }

    /// Tabs that take as many lines as they need.
    pub fn chips(&mut self, all: &[(&str, bool, Action)]) {
        const HEIGHT: f32 = 26.0;
        self.begin(false);
        let (left, right) = (EDGE, EDGE + self.card_width());
        let mut x = left;
        for (text, chosen, action) in all {
            let width = measure(text, Font::SmallStrong, None)[0] + 20.0;
            if x > left && x + width > right {
                x = left;
                self.height += HEIGHT + 5.0;
            }
            let at = Rect::new(x, self.height, width, HEIGHT);
            let (fill, color) = if *chosen {
                (BLUE, WHITE)
            } else {
                (FILL.fade(0.26), WHITE.fade(0.86))
            };
            self.fill(at, HEIGHT / 2.0, fill);
            self.text(at, text, Font::SmallStrong, color, Align::Center);
            self.zones.push(Zone {
                at,
                action: *action,
                light: at,
                radius: HEIGHT / 2.0,
            });
            x += width + 5.0;
        }
        self.height += HEIGHT + GAP;
    }

    fn portrait(&mut self, one: &Portrait, x: f32, y: f32) {
        let at = Rect::new(x, y, Portrait::SIZE, Portrait::SIZE);
        self.champion(at, &one.id, one.cost, 1.0);
        if one.text.is_empty() {
            return;
        }
        let font = Font::Bold(9);
        let width = measure(&one.text, font, None)[0] + 6.0;
        let middle = x + Portrait::SIZE / 2.0;
        let edge = Rect::new(
            middle - width / 2.0,
            y + Portrait::HEIGHT - 12.0,
            width,
            12.0,
        );
        self.fill(edge, 6.0, DARK);
        self.text(edge, &one.text, font, one.color, Align::Center);
    }

    fn mark(&mut self, mark: &Mark, x: f32, y: f32) -> f32 {
        let at = Rect::new(x, y, mark.width(), Mark::HEIGHT);
        self.fill(at, Mark::HEIGHT / 2.0, mark.color.fade(0.2));
        if mark.icon.is_empty() {
            self.text(at, &mark.text, Font::SmallStrong, mark.color, Align::Center);
            return at.w;
        }
        self.ops.push(Op::Picture {
            at: Rect::new(x + 6.0, y + 2.5, 14.0, 14.0),
            radius: 0.0,
            id: mark.icon.clone(),
            alpha: 1.0,
        });
        let text = Rect::new(x + 22.0, y, at.w - 22.0, at.h);
        self.text(text, &mark.text, Font::SmallStrong, mark.color, Align::Left);
        at.w
    }

    /// Signs on a card of their own, in as many lines as they need.
    pub fn marks(&mut self, all: &[Mark]) {
        let mut card = self.open_card();
        card.empty = false;
        let (left, right) = (EDGE + PAD, EDGE + self.card_width() - PAD);
        let (mut x, mut y) = (left, self.height + 11.0);
        for one in all {
            if x > left && x + one.width() > right {
                (x, y) = (left, y + Mark::HEIGHT + 6.0);
            }
            x += self.mark(one, x, y) + 6.0;
        }
        self.height = y + Mark::HEIGHT + 11.0;
        self.close_card(card);
    }

    /// Places for a number of each price, next to the name of the line.
    fn columns(&self, height: f32) -> [Rect; PRICES] {
        const NAME: f32 = 84.0;
        let width = (self.card_width() - 2.0 * PAD - NAME) / PRICES as f32;
        let left = EDGE + PAD + NAME;
        std::array::from_fn(|at| {
            let x = left + width * at as f32;
            Rect::new(x, self.height, width, height)
        })
    }

    fn line_name(&mut self, card: &mut Card, name: &str, height: f32, color: Color) {
        let at = Rect::new(EDGE + PAD, self.height, 84.0, height);
        if !card.empty {
            let line = Rect::new(at.x, at.y, self.card_width() - PAD, 1.0);
            self.fill(line, 0.0, LINE);
        }
        card.empty = false;
        self.text(at, name, Font::Small, color, Align::Left);
    }

    /// The first line of a table: all prices.
    pub fn prices(&mut self, card: &mut Card, name: &str) {
        const HEIGHT: f32 = 36.0;
        self.line_name(card, name, HEIGHT, SECOND);
        for (column, cost) in self.columns(HEIGHT).into_iter().zip(1..) {
            let middle = column.x + column.w / 2.0;
            let at = Rect::new(middle - 11.0, column.y + 7.0, 22.0, 22.0);
            self.cost(at, cost);
        }
        self.height += HEIGHT;
    }

    /// Another line of it. The highest number stands out, and so does the line
    /// that counts right now.
    pub fn line(&mut self, card: &mut Card, name: &str, all: [u32; PRICES], unit: &str, lit: bool) {
        const HEIGHT: f32 = 28.0;
        if lit {
            let at = Rect::new(
                EDGE + 3.0,
                self.height + 2.0,
                self.card_width() - 6.0,
                HEIGHT - 3.0,
            );
            self.fill(at, 8.0, BLUE.fade(0.32));
        }
        self.line_name(card, name, HEIGHT, if lit { WHITE } else { SECOND });
        let most = all.iter().max().copied().unwrap_or_default();
        for ((at, value), cost) in self.columns(HEIGHT).into_iter().zip(all).zip(1..) {
            let (text, color) = match value {
                0 => ("\u{b7}".into(), THIRD),
                _ => (format!("{value}{unit}"), cost_color(cost)),
            };
            let font = if value == most {
                Font::Strong
            } else {
                Font::Small
            };
            self.text(at, &text, font, color, Align::Center);
        }
        self.height += HEIGHT;
    }

    /// Three numbers side by side.
    pub fn numbers(&mut self, all: [Number; 3]) {
        let card = self.open_card();
        let top = self.height;
        let width = (self.card_width() - 2.0 * PAD) / 3.0;
        for (place, number) in all.into_iter().enumerate() {
            let x = EDGE + PAD + width * place as f32;
            let at = Rect::new(x, top + 8.0, width, 15.0);
            self.text(at, number.name, Font::Small, SECOND, Align::Left);
            let (text, color) = match &number.value {
                Some(value) => (value.as_str(), number.color),
                None => ("?", THIRD),
            };
            let [wide, _] = measure(text, Font::Value, None);
            let at = Rect::new(x, top + 23.0, width, 26.0);
            self.text(at, text, Font::Value, color, Align::Left);
            let Some((have, need)) = number.of else {
                continue;
            };
            let at = Rect::new(x + wide + 5.0, top + 27.0, width - wide - 5.0, 20.0);
            let text = format!("{have}/{need}");
            self.text(at, &text, Font::Small, SECOND, Align::Left);
            let bar = Rect::new(x, top + 51.0, width - 22.0, 3.0);
            self.fill(bar, 1.5, WHITE.fade(0.16));
            let part = (have as f32 / need.max(1) as f32).min(1.0);
            let done = Rect::new(bar.x, bar.y, (bar.w * part).max(3.0), bar.h);
            self.fill(done, 1.5, BLUE);
        }
        self.height += 62.0;
        self.close_card(card);
    }

    /// Portraits next to each other, as large as they fit into a card.
    pub fn strip(&mut self, all: &[Face]) {
        let width = self.card_width() - 2.0 * PAD;
        let count = all.len().max(1) as f32;
        let size = ((width - (count - 1.0) * 4.0) / count).min(30.0);
        // Spread over the whole card, but never far apart.
        let step = ((width - size) / (count - 1.0).max(1.0)).min(size + 14.0);
        for (place, face) in all.iter().enumerate() {
            let x = EDGE + PAD + step * place as f32;
            let at = Rect::new(x, self.height + 1.0, size, size);
            let alpha = if face.missing { 0.36 } else { 1.0 };
            self.champion(at, &face.id, face.cost, alpha);
            if face.held {
                self.badge(at);
            }
        }
        self.height += size + 13.0;
    }

    /// The average with everything between the worst and the best.
    pub fn range(&mut self, card: &mut Card, row: &Row, low: u8, mean: u8, high: u8) {
        let trail: f32 = row.trail.iter().map(|one| one.width() + BETWEEN).sum();
        let top = self.height;
        self.row(card, row);
        let height = 56.0;
        self.height = top + height;
        // The words move up to make room for the bar.
        for op in self.ops.iter_mut().rev() {
            if let Op::Text { at, text, .. } = op
                && *text == row.title
            {
                at.y = top + 9.0;
                break;
            }
        }
        if let Some(zone) = self.zones.last_mut() {
            zone.at.h = height;
            zone.light.h = height - 6.0;
        }
        let bar = Rect::new(
            EDGE + PAD,
            top + 37.0,
            self.card_width() - 2.0 * PAD - trail,
            5.0,
        );
        self.fill(bar, 2.5, WHITE.fade(0.14));
        let at = |percent: u8| bar.x + bar.w * f32::from(percent.min(100)) / 100.0;
        let wide = (at(high) - at(low)).max(5.0);
        let color = chance_color(mean).fade(0.55);
        self.fill(Rect::new(at(low), bar.y, wide, bar.h), 2.5, color);
        let middle = Rect::new(at(mean) - 2.0, bar.y - 2.5, 4.0, 10.0);
        self.fill(middle, 2.0, WHITE);
    }
}

pub struct Number {
    pub name: &'static str,
    pub value: Option<String>,
    pub color: Color,
    pub of: Option<(u32, u32)>,
}

/// A champion of the plan.
pub struct Face {
    pub id: String,
    pub cost: u8,
    pub held: bool,
    pub missing: bool,
}

/// The narrow bar. Its parts follow each other from the left.
#[derive(Default)]
pub struct Pill {
    part: Part,
    x: f32,
}

impl Pill {
    pub fn app(&mut self) {
        self.x += 10.0;
        self.part.ops.push(Op::Picture {
            at: Rect::new(self.x, 9.0, 22.0, 22.0),
            radius: 0.0,
            id: APP_ICON.into(),
            alpha: 1.0,
        });
        self.x += 22.0;
    }

    pub fn text(&mut self, text: &str, font: Font, color: Color) {
        self.x += if self.x == 0.0 { 15.0 } else { 9.0 };
        let [width, _] = measure(text, font, None);
        let at = Rect::new(self.x, 0.0, width + 1.0, PILL - 1.0);
        self.part.text(at, text, font, color, Align::Left);
        self.x += width;
    }

    /// A step, cut off where it would make the bar too long.
    pub fn title(&mut self, text: &str) {
        self.x += 8.0;
        let [width, _] = measure(text, Font::Strong, None);
        let width = (width + 1.0).min(LONGEST);
        let at = Rect::new(self.x, 0.0, width, PILL - 1.0);
        self.part.text(at, text, Font::Strong, WHITE, Align::Left);
        self.x += width;
    }

    pub fn lead(&mut self, lead: &Lead) {
        self.x += 8.0;
        self.part.lead(Rect::new(self.x, 8.0, 24.0, 24.0), lead);
        self.x += 24.0;
    }

    pub fn finish(mut self) -> Scene {
        self.part
            .button(self.x + 10.0, 6.0, sign::DOWN, Action::Fold);
        self.part.height = PILL;
        Scene {
            width: self.x + 10.0 + 28.0 + 6.0,
            head: self.part,
            body: Part::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_grow_with_their_text_and_can_be_clicked() {
        let mut part = Part::default();
        let long = "4 rerolle przed karuzelą w etapie 2, a potem jeszcze trochę czekania";
        part.card(&[
            Row::new("Plan").action(Action::Fold),
            Row::new("Plan"),
            Row::new(long),
        ]);
        let [zone] = part.zones[..] else {
            panic!("one zone")
        };
        assert!(zone.at.contains(100.0, 10.0) && !zone.at.contains(100.0, 40.0));
        // Two rows of one line, one with more, and the gap under the card.
        assert!(part.height > 38.0 * 3.0 + GAP);
        let Op::Box { at, .. } = part.ops[0] else {
            panic!("the card")
        };
        assert_eq!((at.y, at.h), (0.0, part.height - GAP));
    }

    #[test]
    fn a_choice_has_a_zone_for_each_word() {
        let mut part = Part::default();
        part.tabs(&[
            ("Pełny", false, Action::View(0)),
            ("Szeroki", true, Action::View(3)),
        ]);
        let actions: Vec<Action> = part.zones.iter().map(|zone| zone.action).collect();
        assert_eq!(actions, [Action::View(0), Action::View(3)]);
        let [first, second] = part.zones[..] else {
            panic!("two zones")
        };
        assert!(first.at.x + first.at.w <= second.at.x + 0.01);
        assert!(second.at.x + second.at.w <= EDGE + CARD_WIDTH);
    }

    #[test]
    fn columns_are_as_even_as_the_blocks_allow() {
        // Six of the same height, and one that is longer than all the others.
        let even: Vec<f32> = (0..=6).map(|at| at as f32 * 50.0).collect();
        assert_eq!(starts_of_columns(&even), [0, 2, 4]);
        assert_eq!(starts_of_columns(&[0.0, 20.0, 40.0, 340.0]), [0, 2]);
        assert_eq!(starts_of_columns(&[0.0, 300.0, 320.0, 340.0]), [0, 1]);
        assert_eq!(starts_of_columns(&[0.0, 10.0]), [0]);
        assert_eq!(starts_of_columns(&[0.0, 0.0]), [0]);
    }

    #[test]
    fn a_long_list_goes_on_in_the_next_column() {
        let rows: Vec<Row> = (0..3 * ROWS)
            .map(|at| Row::new("Row").action(Action::Ask(at)))
            .collect();
        let mut part = Part::flowing();
        part.heading_with("Heading", "Tip".into());
        part.card(&rows);
        let high = part.height;
        let part = part.flow();
        assert_eq!((part.width(), part.tips.len()), (WIDE, 1));
        assert!(part.height < high / 2.0);
        // Everything is still there, in the same order.
        let asked = part.zones.iter().filter_map(|zone| match zone.action {
            Action::Ask(at) => Some((at, zone.at)),
            _ => None,
        });
        for (place, (at, zone)) in asked.enumerate() {
            let column = (place / ROWS) as f32 * COLUMN;
            assert_eq!(at, place);
            assert!((zone.x - EDGE - column).abs() < 0.01, "{zone:?}");
            assert!(zone.y >= 0.0 && zone.y + zone.h <= part.height);
        }
    }

    #[test]
    fn parts_beside_each_other_keep_their_tips() {
        let column = |tip: &str| {
            let mut part = Part::default();
            part.heading_with("Heading", tip.into());
            part
        };
        let part = Part::beside([column("one"), column("two"), Part::default()]);
        assert_eq!(part.tips, ["one", "two"]);
        let [first, second] = part.zones[..] else {
            panic!("two signs")
        };
        assert_eq!(first.action, Action::Explain(0));
        assert_eq!(second.action, Action::Explain(1));
        assert_eq!(second.at, first.at.moved(COLUMN, 0.0));
        // The words show up in the column of their sign.
        let Op::Box { at, .. } = bubble("two", second.at, 400.0)[0] else {
            panic!("the box of the tip")
        };
        assert!((at.x - EDGE - COLUMN).abs() < 0.01);
    }

    #[test]
    fn many_tabs_take_several_lines() {
        let mut part = Part::default();
        let names = [
            "Odds",
            "Twisted Fate",
            "Orbs",
            "True Damage",
            "Hyperpop",
            "Miss Fortune",
        ];
        let all = names.map(|name| (name, name == "Orbs", Action::Sheet(0)));
        part.chips(&all);
        assert_eq!(part.zones.len(), all.len());
        let inside = |zone: &Zone| zone.at.x >= EDGE && zone.at.x + zone.at.w <= WIDTH - EDGE;
        assert!(part.zones.iter().all(inside));
        let lines = part.zones.last().unwrap().at.y / 31.0;
        assert!((1.0..4.0).contains(&lines), "{lines}");
    }

    #[test]
    fn a_table_has_a_column_for_each_price() {
        let mut part = Part::default();
        let mut card = part.open_card();
        part.prices(&mut card, "Level");
        part.line(&mut card, "7", [16, 30, 43, 10, 1], "%", true);
        part.line(&mut card, "1", [100, 0, 0, 0, 0], "%", false);
        part.close_card(card);
        let texts = part.ops.iter().filter_map(|op| match op {
            Op::Text { text, font, .. } => Some((text.as_str(), *font)),
            _ => None,
        });
        let texts: Vec<(&str, Font)> = texts.collect();
        assert!(texts.contains(&("43%", Font::Strong)) && texts.contains(&("16%", Font::Small)));
        assert_eq!(
            texts.iter().filter(|(text, _)| *text == "\u{b7}").count(),
            4
        );
    }

    #[test]
    fn the_bar_is_as_wide_as_its_parts() {
        let mut pill = Pill::default();
        pill.text("3-2", Font::Title, WHITE);
        let short = pill.finish().width;
        let mut pill = Pill::default();
        pill.text("3-2", Font::Title, WHITE);
        pill.lead(&Lead::Champion {
            id: "DA_Jax19".into(),
            cost: 2,
        });
        let scene = pill.finish();
        assert!(scene.width > short + 30.0 && scene.head.height == PILL);
    }
}
