//! Drawings on top of the game: where the champions of the plan go, which cards
//! of the shop are worth buying, and the grades of augments and items on offer. Each
//! picture is painted only when what it shows has changed, into a window that
//! lets every click through. The hexes come from `tft-lite-overlay`, measured
//! on recorded games.

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT},
        Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION},
        UI::WindowsAndMessaging::{
            CreateWindowExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

use crate::{
    lang::tr,
    paint::{Align, Font, Op, Rect, Surface, picture, with_icons},
    screen::{CARD_WIDTH, CARDS, FIRST_CARD, OFFER_CARDS, keep_out},
    ui,
    web::{ICON, Icons},
};

/// From hexes to the screen, measured on the grid that the game shows while a
/// champion is dragged. The camera never moves on the player's own board.
/// Columns: across, down, constant; the result is a part of the screen height
/// and of the width of a 16:9 screen of that height.
const CAMERA: [[f32; 3]; 3] = [
    [0.034_482, -0.010_837, 0.292_788],
    [0.000_016, 0.032_748, 0.414_232],
    [0.000_001, -0.021_803, 1.0],
];
/// Hexes are drawn a little smaller, so that neighbours do not touch.
const HEX: f32 = 0.93;
/// Width of a front hex at a height of 1080, which the sizes below refer to.
const HEX_WIDTH: f32 = 114.7;

/// Upper edge of the cards in the shop, above everything that is read there.
const TAGS_AT: f32 = 0.876;
const TAG_HEIGHT: f32 = 0.022;
/// Middles of the three augment cards, and the free place under them.
const GRADES_AT: f32 = 0.769;
const GRADE_HEIGHT: f32 = 0.034;
/// The free place under the names of the items that an anvil offers.
const ITEMS_AT: f32 = 0.955;
const ITEM_HEIGHT: f32 = 0.029;

type Color = [u8; 3];
const DARK: Color = [16, 16, 20];
const GOLD: Color = ui::YELLOW.rgb;

/// How much there is of a champion of the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// A small sign tells where it will stand.
    Missing,
    /// On sale right now.
    InShop,
    /// Bought. Nobody writes down where it stands, so its hex stays marked.
    Held,
}

/// One champion of the plan on its hex.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub row: usize,
    pub col: usize,
    /// 0 for something that a trait brings.
    pub cost: u8,
    pub id: String,
    pub items: Vec<String>,
    pub stars: u8,
    pub state: State,
}

/// A word on a card of the shop, or under an augment.
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub slot: usize,
    pub text: String,
    /// The best choice, or a good one that there is gold for.
    pub strong: bool,
}

/// What an item of an anvil is good for.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    /// Of its card, as a part of the width.
    pub middle: f32,
    pub tier: Option<String>,
    /// The item that a component finishes.
    pub makes: Option<String>,
    /// Who would wear it.
    pub champions: Vec<String>,
    /// The best choice.
    pub strong: bool,
}

impl Offered {
    pub fn says_something(&self) -> bool {
        self.strong || self.tier.is_some() || self.makes.is_some() || !self.champions.is_empty()
    }
}

/// What to draw. Empty lists show nothing.
#[derive(Default)]
pub struct Drawing {
    pub units: Vec<Placed>,
    pub tags: Vec<Tag>,
    pub grades: Vec<Tag>,
    pub items: Vec<Offered>,
    /// How far the shop is from its usual place, as a part of the width.
    pub shift: f32,
}

// ------------------------------------------------------------------- windows

/// All drawings. Belongs to the thread that made it, like every window.
#[derive(Default)]
pub struct Marks {
    board: Layer,
    shop: Layer,
    offer: Layer,
    anvil: Layer,
    /// Keeps the drawings out of screenshots.
    pub out: bool,
    /// The champions as they were painted last, for this size of the screen.
    tiles: Vec<(Placed, Canvas)>,
    units: Vec<Placed>,
    tags: Vec<Tag>,
    grades: Vec<Tag>,
    items: Vec<Offered>,
    shift: f32,
    area: RECT,
    /// For tests.
    pub painted: u32,
}

/// One window and what it does right now.
#[derive(Default)]
struct Layer {
    window: Option<HWND>,
    visible: bool,
    /// Whether it was taken out of screenshots.
    out: bool,
}

impl Marks {
    /// Icons came in, so everything has to be painted again.
    pub fn repaint(&mut self) {
        self.tiles.clear();
        self.units.clear();
        self.tags.clear();
        self.grades.clear();
        self.items.clear();
    }

    /// Shows this over the game. `above` is the window that stays in front.
    pub fn show(&mut self, above: HWND, area: RECT, drawing: Drawing) {
        let Drawing {
            units,
            tags,
            grades,
            items,
            shift,
        } = drawing;
        let out = self.out;
        if area != self.area {
            self.repaint();
            self.area = area;
        }
        if units.is_empty() {
            self.board.hide();
        } else if self.board.is_old(out) || units != self.units {
            let canvas = self.paint_board(&units);
            let title = w!("TFT Live board");
            self.board.put(above, &canvas, area, title, out);
            self.units = units;
            self.painted += 1;
        }
        if tags.is_empty() {
            self.shop.hide();
        } else if self.shop.is_old(out) || tags != self.tags || shift != self.shift {
            let canvas = shop_tags(&Screen::new(size(area)), &tags, shift);
            let title = w!("TFT Live shop");
            self.shop.put(above, &canvas, area, title, out);
            (self.tags, self.shift) = (tags, shift);
            self.painted += 1;
        }
        if grades.is_empty() {
            self.offer.hide();
        } else if self.offer.is_old(out) || grades != self.grades {
            let screen = Screen::new(size(area));
            let canvas = tag_row(
                &screen,
                &grades,
                &OFFER_CARDS,
                [GRADES_AT, GRADE_HEIGHT],
                grade,
            );
            let title = w!("TFT Live augments");
            self.offer.put(above, &canvas, area, title, out);
            self.grades = grades;
            self.painted += 1;
        }
        if items.is_empty() {
            self.anvil.hide();
        } else if self.anvil.is_old(out) || items != self.items {
            let canvas = item_row(&Screen::new(size(area)), &items);
            let title = w!("TFT Live items");
            self.anvil.put(above, &canvas, area, title, out);
            self.items = items;
            self.painted += 1;
        }
    }

    pub fn hide(&mut self) {
        self.board.hide();
        self.shop.hide();
        self.offer.hide();
        self.anvil.hide();
    }

    /// Paints the champions that changed and puts all of them together.
    fn paint_board(&mut self, units: &[Placed]) -> Canvas {
        let screen = Screen::new(size(self.area));
        self.tiles.retain(|(unit, _)| units.contains(unit));
        for unit in units {
            if !self.tiles.iter().any(|(known, _)| known == unit) {
                let tile = with_icons(|icons| tile(&screen, unit, icons));
                self.tiles.push((unit.clone(), tile));
            }
        }
        // Windows mixes the whole window with every picture of the game, so it
        // is no larger than what it shows.
        let mut around = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (_, tile) in &self.tiles {
            let (left, top) = (tile.left as f32, tile.top as f32);
            around = [
                around[0].min(left),
                around[1].min(top),
                around[2].max(left + tile.width as f32),
                around[3].max(top + tile.height as f32),
            ];
        }
        let mut canvas = Canvas::new(around);
        for (_, tile) in &self.tiles {
            canvas.over(tile);
        }
        canvas
    }
}

impl Layer {
    /// Whether it has to be painted, no matter what it shows.
    fn is_old(&self, out: bool) -> bool {
        !self.visible || self.out != out
    }

    fn hide(&mut self) {
        if let Some(window) = self.window.filter(|_| self.visible) {
            // SAFETY: the window belongs to this thread.
            let _ = unsafe { ShowWindow(window, SW_HIDE) };
        }
        self.visible = false;
    }

    fn put(&mut self, above: HWND, canvas: &Canvas, area: RECT, title: PCWSTR, out: bool) {
        if self.window.is_none() {
            self.window = open_window(title);
        }
        let Some(window) = self.window else { return };
        if !upload(window, canvas, area) {
            self.hide();
            return;
        }
        if !self.visible {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            // SAFETY: both windows belong to this thread.
            unsafe {
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(window, Some(above), 0, 0, 0, 0, flags);
            }
        }
        self.visible = true;
        // New windows start inside of screenshots.
        if self.out != out {
            self.out = out;
            keep_out(window, out);
            upload(window, canvas, area);
        }
    }
}

fn open_window(title: PCWSTR) -> Option<HWND> {
    let style =
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    // SAFETY: plain call; the system's own window class is enough.
    unsafe {
        CreateWindowExW(
            style,
            w!("STATIC"),
            title,
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
    }
    .ok()
}

fn size(area: RECT) -> [i32; 2] {
    [area.right - area.left, area.bottom - area.top]
}

fn upload(window: HWND, canvas: &Canvas, area: RECT) -> bool {
    let size = [canvas.width as i32, canvas.height as i32];
    let Some(mut surface) = Surface::new(size) else {
        return false;
    };
    surface.pixels().copy_from_slice(&canvas.pixels);
    let place = POINT {
        x: area.left + canvas.left,
        y: area.top + canvas.top,
    };
    let (source, size) = (POINT::default(), Surface::raw_size(size));
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: every pointer outlives the call; Windows copies the picture.
    unsafe {
        UpdateLayeredWindow(
            window,
            None,
            Some(&place),
            Some(&size),
            Some(surface.dc),
            Some(&source),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    }
    .is_ok()
}

// ------------------------------------------------------------------ geometry

/// Turns parts of the screen into pixels. Other shapes than 16:9 show more at
/// the sides, so everything keeps its distance from the middle.
struct Screen {
    middle: f32,
    height: f32,
}

impl Screen {
    fn new([width, height]: [i32; 2]) -> Self {
        Self {
            middle: width as f32 / 2.0,
            height: height as f32,
        }
    }

    fn at(&self, x: f32, y: f32) -> [f32; 2] {
        let wide = self.height * 16.0 / 9.0;
        [self.middle + (x - 0.5) * wide, y * self.height]
    }

    /// A point of the board. The unit is the radius of a hex, counted from the
    /// centre of the front left one.
    fn board(&self, x: f32, y: f32) -> [f32; 2] {
        let [across, down, depth] = CAMERA.map(|row| row[0] * x + row[1] * y + row[2]);
        self.at(across / depth, down / depth)
    }

    fn hex(&self, row: usize, col: usize) -> [[f32; 2]; 6] {
        let (x, y) = hex_center(row, col);
        std::array::from_fn(|corner| {
            let angle = std::f32::consts::FRAC_PI_3 * (corner as f32 + 0.5);
            self.board(x + HEX * angle.cos(), y + HEX * angle.sin())
        })
    }
}

fn hex_center(row: usize, col: usize) -> (f32, f32) {
    let shift = if row % 2 == 1 { 0.5 } else { 0.0 };
    (3_f32.sqrt() * (col as f32 + shift), 1.5 * row as f32)
}

// ------------------------------------------------------------------- painting

/// One champion with nothing around it.
fn tile(screen: &Screen, unit: &Placed, icons: &Icons) -> Canvas {
    let hex = screen.hex(unit.row, unit.col);
    let (x, y) = hex_center(unit.row, unit.col);
    let [x, y] = screen.board(x, y);
    let ends = |axis: usize| {
        let values = hex.iter().map(|corner| corner[axis]);
        values.fold((f32::MAX, f32::MIN), |(low, high), value| {
            (low.min(value), high.max(value))
        })
    };
    let ((left, right), (top, bottom)) = (ends(0), ends(1));
    // Hexes near the player look larger.
    let scale = (right - left) / HEX / HEX_WIDTH;
    let mut canvas = Canvas::new([left - 2.0, top - 2.0, right + 2.0, bottom + 2.0]);
    let is_thing = unit.cost == 0;
    let color = if is_thing {
        ui::WHITE.rgb
    } else {
        ui::cost_color(unit.cost).rgb
    };
    let icon = icons.get(&unit.id);
    // Out of the way at the lower edge, so that the board stays visible: who
    // belongs here, how many stars it needs and which items.
    let size = 19.0 * scale;
    let y = y + 24.0 * scale;
    let (line, width) = match unit.state {
        State::InShop => (GOLD, 2.4),
        _ => (color, 1.6),
    };
    canvas.polygon(&hex, line, 0.7, Some(width * scale));
    let (icon_step, star_step) = (size + 2.0 * scale, 10.0 * scale);
    let mut at = x - unit.items.len() as f32 * icon_step / 2.0;
    match icon {
        // The sign of its trait is white and has no background.
        Some(icon) if is_thing => {
            canvas.disc([at, y], size / 2.0, DARK);
            canvas.icon([at, y], size * 0.72, icon, 0.0);
        }
        Some(icon) => canvas.icon([at, y], size, icon, size / 2.0),
        // Still on its way from the network.
        None => canvas.disc([at, y], size / 2.0, color),
    }
    canvas.ring([at, y], size / 2.0, color, 1.4 * scale);
    for item in &unit.items {
        at += icon_step;
        if let Some(icon) = icons.get(item) {
            canvas.icon([at, y], size, icon, 4.5 * scale);
        }
    }
    // Under the icons, where the hex gets narrow.
    let y = y + 13.0 * scale;
    for star in 0..unit.stars {
        let x = x + (f32::from(star) - f32::from(unit.stars - 1) / 2.0) * star_step;
        canvas.star([x, y], 5.6 * scale, DARK);
        canvas.star([x, y], 4.2 * scale, GOLD);
    }
    canvas
}

fn shop_tags(screen: &Screen, tags: &[Tag], shift: f32) -> Canvas {
    let middle = |slot: usize| FIRST_CARD + shift + (slot as f32 + 0.5) * CARD_WIDTH;
    let middles: [f32; CARDS] = std::array::from_fn(middle);
    tag_row(screen, tags, &middles, [TAGS_AT, TAG_HEIGHT], label)
}

/// One capsule for each tag. `middles` are the places of the cards from left to
/// right, all of them parts of the screen. `capsule` draws one around a point.
fn tag_row(
    screen: &Screen,
    tags: &[Tag],
    middles: &[f32],
    [at, height]: [f32; 2],
    capsule: fn(&Tag, [f32; 2], f32) -> Vec<Op>,
) -> Canvas {
    let half = height / 2.0 + 0.001;
    let side = (middles[1] - middles[0]) / 2.0;
    let [left, top] = screen.at(middles[0] - side, at - half).map(f32::floor);
    let [right, bottom] = screen.at(middles[middles.len() - 1] + side, at + half);
    let ops: Vec<Op> = tags
        .iter()
        .filter_map(|tag| {
            let [x, y] = screen.at(*middles.get(tag.slot)?, at);
            Some(capsule(tag, [x - left, y - top], height * screen.height))
        })
        .flatten()
        .collect();
    Canvas::drawn([left, top, right - left, bottom - top], &ops)
}

fn words(at: Rect, text: &str, size: f32, color: crate::paint::Color) -> Op {
    Op::Text {
        at,
        text: text.to_owned(),
        font: Font::Bold(size.round() as u16),
        color,
        align: Align::Center,
        wrap: false,
    }
}

/// Why to buy a card: yellow when it is really worth it.
fn label(tag: &Tag, [x, y]: [f32; 2], height: f32) -> Vec<Op> {
    let size = height * 0.56;
    let [wide, _] = ui::measure(&tag.text, Font::Bold(size.round() as u16), None);
    let width = wide + height * 0.9;
    let at = Rect::new(x - width / 2.0, y - height / 2.0, width, height);
    let (back, front) = if tag.strong {
        (ui::YELLOW, ui::PANEL)
    } else {
        (ui::PANEL.fade(0.88), ui::WHITE)
    };
    let radius = height / 2.0;
    vec![
        Op::Box {
            at,
            radius,
            color: back,
        },
        words(at, &tag.text, size, front),
    ]
}

/// The grade of an augment in the colour of its letter. The best one says so.
fn grade(tag: &Tag, [x, y]: [f32; 2], height: f32) -> Vec<Op> {
    let size = height * 0.56;
    let color = ui::tier_color(&tag.text);
    let [wide, _] = ui::measure(&tag.text, Font::Bold(size.round() as u16), None);
    let chip = (height * 1.5).max(wide + height * 0.9);
    let best = tr("Best pick");
    let more = if tag.strong {
        let small = Font::Bold((size * 0.78).round() as u16);
        ui::measure(best, small, None)[0] + height * 0.8
    } else {
        0.0
    };
    let at = Rect::new(
        x - (chip + more) / 2.0,
        y - height / 2.0,
        chip + more,
        height,
    );
    let radius = height / 2.0;
    let mut ops = vec![Op::Box {
        at,
        radius,
        color: ui::PANEL.fade(0.92),
    }];
    let left = Rect { w: chip, ..at };
    ops.push(Op::Box {
        at: left.inset(height * 0.09),
        radius,
        color,
    });
    ops.push(words(left, &tag.text, size, ui::PANEL));
    if tag.strong {
        let right = Rect::new(at.x + chip, at.y, more - height * 0.25, height);
        ops.push(words(right, best, size * 0.78, ui::WHITE));
        ops.push(Op::Frame {
            at,
            radius,
            color,
            line: (height * 0.05).max(1.0),
        });
    }
    ops
}

/// A capsule under the name of each item of an anvil.
fn item_row(screen: &Screen, items: &[Offered]) -> Canvas {
    let height = ITEM_HEIGHT * screen.height;
    let all = items.iter().map(|item| {
        let [x, y] = screen.at(item.middle, ITEMS_AT);
        (x, y, offered(item, height))
    });
    let all: Vec<(f32, f32, (f32, Vec<Op>))> = all.collect();
    let mut around = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (x, y, (width, _)) in &all {
        around = [
            around[0].min(x - width / 2.0 - 1.0),
            around[1].min(y - height / 2.0 - 1.0),
            around[2].max(x + width / 2.0 + 2.0),
            around[3].max(y + height / 2.0 + 2.0),
        ];
    }
    let [left, top] = [around[0].floor(), around[1].floor()];
    let ops = all.into_iter().flat_map(|(x, y, (width, ops))| {
        let (x, y) = (x - width / 2.0 - left, y - height / 2.0 - top);
        ops.into_iter().map(move |op| op.moved(x, y))
    });
    let ops: Vec<Op> = ops.collect();
    Canvas::drawn([left, top, around[2] - left, around[3] - top], &ops)
}

/// How good an item is, what it finishes and who would wear it. Starts at the
/// upper left corner and tells the width.
fn offered(item: &Offered, height: f32) -> (f32, Vec<Op>) {
    let (gap, size) = (height * 0.12, height * 0.56);
    let side = height - 2.0 * gap;
    let mut ops = Vec::new();
    let mut x = gap;
    let color = item.tier.as_deref().map_or(ui::YELLOW, ui::tier_color);
    if let Some(tier) = &item.tier {
        let at = Rect::new(x, gap, side * 1.45, side);
        let radius = side / 2.0;
        ops.push(Op::Box { at, radius, color });
        ops.push(words(at, tier, size, ui::PANEL));
        x += at.w + gap;
    }
    // Next to the words there is less room.
    let shown = if item.strong { 2 } else { 3 };
    let made = item.makes.iter().map(|id| (id, side * 0.22));
    let champions = item.champions.iter().map(|id| (id, side / 2.0));
    for (id, radius) in made.chain(champions).take(shown) {
        ops.push(Op::Picture {
            at: Rect::new(x, gap, side, side),
            radius,
            id: id.clone(),
            alpha: 1.0,
        });
        x += side + gap;
    }
    if item.strong {
        let best = tr("Best pick");
        let small = Font::Bold((size * 0.78).round() as u16);
        let [wide, _] = ui::measure(best, small, None);
        let at = Rect::new(x, 0.0, wide + height * 0.6, height);
        ops.push(words(at, best, size * 0.78, ui::WHITE));
        x += at.w;
    }
    let at = Rect::new(0.0, 0.0, x, height);
    let radius = height / 2.0;
    let back = Op::Box {
        at,
        radius,
        color: ui::PANEL.fade(0.92),
    };
    ops.insert(0, back);
    if item.strong {
        ops.push(Op::Frame {
            at,
            radius,
            color,
            line: (height * 0.06).max(1.0),
        });
    }
    (x, ops)
}

/// Premultiplied BGRA, the form that Windows blends over the screen. Shapes
/// are given in pixels of the monitor.
struct Canvas {
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    fn new([left, top, right, bottom]: [f32; 4]) -> Self {
        let (left, top) = (left.floor() as i32, top.floor() as i32);
        let width = (right.ceil() as i32 - left).max(1) as usize;
        let height = (bottom.ceil() as i32 - top).max(1) as usize;
        Self {
            left,
            top,
            width,
            height,
            pixels: vec![0; width * height * 4],
        }
    }

    /// A picture of shapes and text, whose corner lies at whole pixels.
    fn drawn([left, top, width, height]: [f32; 4], ops: &[Op]) -> Self {
        let mut canvas = Self::new([
            left.floor(),
            top.floor(),
            left.floor() + width,
            top.floor() + height,
        ]);
        if let Some(pixels) = picture([canvas.width, canvas.height], ops) {
            canvas.pixels = pixels;
        }
        canvas
    }

    fn blend(&mut self, column: usize, row: usize, color: Color, alpha: f32) {
        let start = (row * self.width + column) * 4;
        let [red, green, blue] = color;
        let source = [blue, green, red, 255];
        for (under, over) in self.pixels[start..start + 4].iter_mut().zip(source) {
            *under = (f32::from(over) * alpha + f32::from(*under) * (1.0 - alpha)).round() as u8;
        }
    }

    /// Calls `pixel` for each pixel around a shape, with its centre, and mixes
    /// in what it returns.
    fn paint(&mut self, around: [f32; 4], pixel: impl Fn(f32, f32) -> Option<(Color, f32)>) {
        let [left, top, right, bottom] = around;
        let clip = |value: f32, start: i32, size: usize| {
            (value as i32 - start).clamp(0, size as i32) as usize
        };
        let columns =
            clip(left - 1.0, self.left, self.width)..clip(right + 2.0, self.left, self.width);
        for row in clip(top - 1.0, self.top, self.height)..clip(bottom + 2.0, self.top, self.height)
        {
            let y = self.top as f32 + row as f32 + 0.5;
            for column in columns.clone() {
                let x = self.left as f32 + column as f32 + 0.5;
                if let Some((color, alpha)) = pixel(x, y).filter(|(_, alpha)| *alpha > 0.0) {
                    self.blend(column, row, color, alpha);
                }
            }
        }
    }

    /// Fills a convex shape, or draws a line of some width along its inside.
    fn polygon(&mut self, points: &[[f32; 2]], color: Color, alpha: f32, line: Option<f32>) {
        let distance = |x: f32, y: f32| {
            let next = points.iter().cycle().skip(1);
            points.iter().zip(next).fold(f32::MIN, |far, (from, to)| {
                let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
                let out = (dy * (x - from[0]) - dx * (y - from[1])) / dx.hypot(dy);
                far.max(out)
            })
        };
        let ends = |axis: usize| {
            let values = points.iter().map(|point| point[axis]);
            values.fold((f32::MAX, f32::MIN), |(low, high), v| {
                (low.min(v), high.max(v))
            })
        };
        let ((left, right), (top, bottom)) = (ends(0), ends(1));
        self.paint([left, top, right, bottom], |x, y| {
            let cover = cover(outline(distance(x, y), line));
            Some((color, cover * alpha))
        });
    }

    fn disc(&mut self, center: [f32; 2], radius: f32, color: Color) {
        self.paint(square(center, radius), |x, y| {
            let away = (x - center[0]).hypot(y - center[1]) - radius;
            Some((color, cover(away)))
        });
    }

    fn ring(&mut self, center: [f32; 2], radius: f32, color: Color, line: f32) {
        self.paint(square(center, radius), |x, y| {
            let away = (x - center[0]).hypot(y - center[1]) - radius;
            Some((color, cover(outline(away, Some(line)))))
        });
    }

    fn star(&mut self, center: [f32; 2], radius: f32, color: Color) {
        /// Half of the angle between two points.
        const PART: f32 = std::f32::consts::TAU / 10.0;
        let inner = radius * 0.5;
        // One of its ten sides, from a point to the notch beside it.
        let (across, down) = (inner * PART.cos() - radius, inner * PART.sin());
        let length = across.hypot(down);
        self.paint(square(center, radius), |x, y| {
            let (dx, dy) = (x - center[0], y - center[1]);
            // All sides look the same, so every point is folded onto one.
            let angle = dx.atan2(-dy).rem_euclid(2.0 * PART);
            let angle = angle.min(2.0 * PART - angle);
            let far = dx.hypot(dy);
            let (u, v) = (far * angle.cos() - radius, far * angle.sin());
            let away = (down * u - across * v) / length;
            Some((color, cover(away)))
        });
    }

    /// An icon of the pack, smoothly scaled, with rounded corners.
    fn icon(&mut self, center: [f32; 2], size: f32, pixels: &[u8], radius: f32) {
        let rect = square(center, size / 2.0);
        self.paint(rect, |x, y| {
            let part = |value: f32, start: f32| {
                let at = (value - start) / size * ICON as f32 - 0.5;
                at.clamp(0.0, ICON as f32 - 1.0)
            };
            let (u, v) = (part(x, rect[0]), part(y, rect[1]));
            let (column, row) = (u as usize, v as usize);
            let (right, down) = (u.fract(), v.fract());
            let sample = |column: usize, row: usize, channel: usize| {
                let (column, row) = (column.min(ICON - 1), row.min(ICON - 1));
                f32::from(pixels[(row * ICON + column) * 4 + channel])
            };
            let mixed: [f32; 4] = std::array::from_fn(|channel| {
                let top = sample(column, row, channel) * (1.0 - right)
                    + sample(column + 1, row, channel) * right;
                let bottom = sample(column, row + 1, channel) * (1.0 - right)
                    + sample(column + 1, row + 1, channel) * right;
                top * (1.0 - down) + bottom * down
            });
            let cover = cover(rounded_distance(rect, radius, x, y));
            let [red, green, blue, alpha] = mixed;
            Some(([red as u8, green as u8, blue as u8], alpha / 255.0 * cover))
        });
    }

    /// Lays another picture over this one.
    fn over(&mut self, tile: &Self) {
        let (left, top) = (tile.left - self.left, tile.top - self.top);
        for row in 0..tile.height {
            let to = row as i32 + top;
            if to < 0 || to >= self.height as i32 {
                continue;
            }
            for column in 0..tile.width {
                let at = column as i32 + left;
                let from = (row * tile.width + column) * 4;
                let pixel = &tile.pixels[from..from + 4];
                if pixel[3] == 0 || at < 0 || at >= self.width as i32 {
                    continue;
                }
                let start = (to as usize * self.width + at as usize) * 4;
                let rest = 255 - u16::from(pixel[3]);
                for (under, over) in self.pixels[start..start + 4].iter_mut().zip(pixel) {
                    *under = over.saturating_add((u16::from(*under) * rest / 255) as u8);
                }
            }
        }
    }
}

/// How much of a pixel is inside, from the distance to the edge.
fn cover(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

/// Keeps only a line of this width inside the edge.
fn outline(distance: f32, line: Option<f32>) -> f32 {
    line.map_or(distance, |width| {
        (distance + width / 2.0).abs() - width / 2.0
    })
}

fn square([x, y]: [f32; 2], half: f32) -> [f32; 4] {
    [x - half, y - half, x + half, y + half]
}

fn rounded_distance([left, top, right, bottom]: [f32; 4], radius: f32, x: f32, y: f32) -> f32 {
    let across = (x - (left + right) / 2.0).abs() - (right - left) / 2.0 + radius;
    let down = (y - (top + bottom) / 2.0).abs() - (bottom - top) / 2.0 + radius;
    across.max(0.0).hypot(down.max(0.0)) + across.max(down).min(0.0) - radius
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: [i32; 2] = [1920, 1080];

    impl Canvas {
        /// Blue, green, red, alpha at a point of the monitor.
        fn pixel(&self, x: f32, y: f32) -> [u8; 4] {
            let column = (x as i32 - self.left) as usize;
            let row = (y as i32 - self.top) as usize;
            let start = (row * self.width + column) * 4;
            self.pixels[start..start + 4].try_into().unwrap()
        }

        fn is_premultiplied(&self) -> bool {
            let (pixels, _) = self.pixels.as_chunks::<4>();
            pixels
                .iter()
                .all(|p| p[..3].iter().all(|channel| *channel <= p[3]))
        }
    }

    fn unit(row: usize, col: usize, state: State) -> Placed {
        Placed {
            row,
            col,
            cost: 4,
            id: "DA_19_Ahri".into(),
            items: vec!["DA_AdaptiveHelm".into()],
            stars: 3,
            state,
        }
    }

    fn marks() -> Marks {
        Marks {
            area: RECT {
                left: 0,
                top: 0,
                right: FULL_HD[0],
                bottom: FULL_HD[1],
            },
            ..Marks::default()
        }
    }

    #[test]
    fn hexes_lie_where_the_game_has_them() {
        // Read off a frame of the game with the grid switched on.
        let screen = Screen::new(FULL_HD);
        for (row, left, right, y) in [
            (0, 0.2928, 0.6511, 0.414),
            (1, 0.3168, 0.6872, 0.479),
            (2, 0.2785, 0.6619, 0.548),
            (3, 0.3037, 0.7010, 0.623),
        ] {
            for (col, x) in [(0, left), (6, right)] {
                let (hex_x, hex_y) = hex_center(row, col);
                let [found_x, found_y] = screen.board(hex_x, hex_y);
                assert!((found_x / 1920.0 - x).abs() < 0.001, "{row} {col}");
                assert!((found_y / 1080.0 - y).abs() < 0.001, "{row} {col}");
            }
        }
        // On a wider screen the board stays in the middle.
        let wide = Screen::new([2560, 1080]);
        let [x, y] = screen.board(1.0, 1.0);
        assert_eq!(wide.board(1.0, 1.0), [x + 320.0, y]);
    }

    #[test]
    fn only_the_hexes_of_the_plan_are_painted() {
        let mut marks = marks();
        let units = [unit(3, 6, State::Missing), unit(0, 0, State::InShop)];
        let canvas = marks.paint_board(&units);
        let screen = Screen::new(FULL_HD);
        // The middle of the left edge.
        let edge = |canvas: &Canvas, row, col| {
            let hex = screen.hex(row, col);
            let left = hex.iter().map(|corner| corner[0]).fold(f32::MAX, f32::min);
            let ends = hex.iter().filter(|corner| corner[0] < left + 12.0);
            let ends: Vec<_> = ends.collect();
            let middle = |axis: usize| {
                ends.iter().map(|corner| corner[axis]).sum::<f32>() / ends.len() as f32
            };
            // The line is thin, so look for it around its middle.
            let near = (-2..=2).map(|step| {
                let x = middle(0) + step as f32;
                canvas.pixel(x, middle(1))[3]
            });
            near.max().unwrap_or(0)
        };
        assert!(edge(&canvas, 3, 6) > 60 && edge(&canvas, 0, 0) > 60);
        assert_eq!((edge(&canvas, 3, 5), edge(&canvas, 1, 3)), (0, 0));
        assert!(canvas.is_premultiplied());
        // The middle of the hex stays free, whether it is bought or not.
        let (x, y) = hex_center(3, 6);
        let [x, y] = screen.board(x, y);
        for state in [State::Missing, State::InShop, State::Held] {
            let canvas = marks.paint_board(&[unit(3, 6, state)]);
            assert_eq!(canvas.pixel(x, y), [0; 4]);
            assert_eq!(marks.tiles.len(), 1);
        }
        // Nothing is cut off at the edges, not even in the last row.
        let corners = (0..4).flat_map(|row| [0, 6].map(|col| unit(row, col, State::Missing)));
        let canvas = marks.paint_board(&corners.collect::<Vec<_>>());
        for row in 0..4 {
            for corner in screen.hex(row, 0).iter().chain(&screen.hex(row, 6)) {
                let x = corner[0] as i32 - canvas.left;
                let y = corner[1] as i32 - canvas.top;
                assert!(x >= 0 && x <= canvas.width as i32);
                assert!(y >= 0 && y <= canvas.height as i32);
            }
        }
    }

    #[test]
    fn grades_of_items_stay_on_their_cards() {
        let screen = Screen::new(FULL_HD);
        let item = |middle: f32, strong: bool| Offered {
            middle,
            tier: Some("S".into()),
            makes: None,
            champions: vec!["DA_19_Ahri".into(); 3],
            strong,
        };
        // The cards of a recorded match.
        let middles = [0.314, 0.4405, 0.567, 0.694];
        let height = ITEM_HEIGHT * 1080.0;
        for language in ["en", "de", "es", "fr", "it", "pl", "pt"] {
            crate::lang::choose(language);
            for strong in [false, true] {
                let (width, _) = offered(&item(0.5, strong), height);
                assert!(width < 0.114 * 1920.0, "{language}: {width}");
            }
        }
        crate::lang::choose("en");
        let items = middles.map(|middle| item(middle, middle == 0.314));
        let canvas = item_row(&screen, &items);
        assert!(canvas.is_premultiplied());
        for middle in middles {
            let pixel = canvas.pixel(middle * 1920.0, ITEMS_AT * 1080.0);
            assert!(pixel[3] > 200, "{pixel:?}");
        }
        // Free between two cards, and within the screen.
        assert_eq!(canvas.pixel(0.377 * 1920.0, ITEMS_AT * 1080.0), [0; 4]);
        assert!(canvas.top as usize + canvas.height < 1060);
    }

    #[test]
    fn a_line_stays_inside_its_shape() {
        let mut canvas = Canvas::new([0.0, 0.0, 40.0, 40.0]);
        let shape = [[35.0, 35.0], [5.0, 35.0], [5.0, 5.0], [35.0, 5.0]];
        canvas.polygon(&shape, [255, 0, 0], 1.0, Some(4.0));
        assert_eq!(canvas.pixel(7.0, 20.0), [0, 0, 255, 255]);
        assert_eq!(canvas.pixel(20.0, 20.0), [0; 4]);
        assert_eq!(canvas.pixel(3.0, 20.0), [0; 4]);
        canvas.polygon(&shape, [0, 0, 255], 0.5, None);
        assert_eq!(canvas.pixel(20.0, 20.0), [128, 0, 0, 128]);
        assert!(canvas.is_premultiplied());
    }

    #[test]
    fn icons_keep_their_colours_and_lose_their_corners() {
        let mut canvas = Canvas::new([0.0, 0.0, 60.0, 60.0]);
        let icon: Vec<u8> = [10, 200, 30, 255].repeat(ICON * ICON);
        canvas.icon([30.0, 30.0], 50.0, &icon, 25.0);
        assert_eq!(canvas.pixel(30.0, 30.0), [30, 200, 10, 255]);
        assert_eq!(canvas.pixel(7.0, 7.0), [0; 4]);
    }

    #[test]
    fn tags_leave_the_parts_that_are_read_alone() {
        let tag = |slot, strong| Tag {
            slot,
            text: "in plan".into(),
            strong,
        };
        let canvas = shop_tags(&Screen::new(FULL_HD), &[tag(0, true), tag(4, false)], 0.0);
        let (top, bottom) = (canvas.top, canvas.top + canvas.height as i32);
        let (above, below) = crate::screen::free_above_shop();
        assert!(top as f32 >= above * 1080.0 && bottom as f32 <= below * 1080.0);
        assert!(canvas.is_premultiplied());
        let column = |slot: f32| {
            let x = (FIRST_CARD + (slot + 0.5) * CARD_WIDTH) * 1920.0;
            (0..canvas.height).any(|row| canvas.pixel(x, (canvas.top + row as i32) as f32)[3] > 0)
        };
        assert!(column(0.0) && !column(2.0) && column(4.0));
        // The shop of Tocker's Trials lies further to the left.
        let moved = shop_tags(&Screen::new(FULL_HD), &[tag(0, true)], -0.0188);
        assert_eq!(canvas.left - moved.left, 36);
    }

    #[test]
    fn stars_have_points_and_notches() {
        let mut canvas = Canvas::new([0.0, 0.0, 40.0, 40.0]);
        canvas.star([20.0, 20.0], 16.0, [255, 0, 0]);
        assert_eq!(canvas.pixel(20.0, 20.0)[3], 255);
        // The upper point is there, and the notch at the bottom is free.
        assert!(canvas.pixel(20.0, 7.0)[3] > 0);
        assert_eq!(canvas.pixel(20.0, 32.0)[3], 0);
    }

    #[test]
    fn the_best_grade_is_wider() {
        let tag = |strong| Tag {
            slot: 1,
            text: "S".into(),
            strong,
        };
        let width = |strong| {
            let Op::Box { at, .. } = &grade(&tag(strong), [200.0, 20.0], 36.0)[0] else {
                panic!("the capsule")
            };
            assert!((at.x + at.w / 2.0 - 200.0).abs() < 0.01);
            at.w
        };
        assert!(width(true) > width(false) + 30.0);
    }
}
