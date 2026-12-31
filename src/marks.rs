//! Drawings on top of the game: where the champions of the plan go, which cards
//! of the shop are worth buying, and the grades of the augments on offer. Each picture is painted only when what
//! it shows has changed, into a window that lets every click through. The hexes
//! come from `tft-lite-overlay`, measured on recorded games.

use std::{
    ffi::c_void,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, POINT, RECT, SIZE},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
            BLENDFUNCTION, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW,
            DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC, DeleteObject, FW_SEMIBOLD, GdiFlush,
            GetTextExtentPoint32W, HBITMAP, HDC, HGDIOBJ, OUT_DEFAULT_PRECIS, SelectObject,
            SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WS_EX_LAYERED,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
    core::{PCWSTR, w},
};

use crate::{
    screen::{CARD_WIDTH, CARDS, FIRST_CARD, keep_out},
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
const OFFER: [f32; 3] = [0.2757, 0.5, 0.7236];
const GRADES_AT: f32 = 0.769;
const GRADE_HEIGHT: f32 = 0.030;

type Color = [u8; 3];
const DARK: Color = [12, 16, 26];
const WHITE: Color = [240, 238, 230];
const GOLD: Color = [242, 193, 78];

/// How much there is of a champion of the plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Missing,
    /// On sale right now.
    InShop,
    /// Bought: only a small sign stays, so that the champion can be seen.
    Held,
}

/// One champion of the plan on its hex.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub row: usize,
    pub col: usize,
    pub cost: u8,
    pub id: String,
    /// Stands in for a missing icon.
    pub name: String,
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

/// What to draw. Empty lists show nothing.
#[derive(Default)]
pub struct Drawing {
    pub units: Vec<Placed>,
    pub tags: Vec<Tag>,
    pub grades: Vec<Tag>,
}

fn cost_color(cost: u8) -> Color {
    match cost {
        1 => [140, 150, 166],
        2 => [56, 178, 108],
        3 => [66, 142, 232],
        4 => [196, 84, 222],
        5 | 6 => [240, 186, 62],
        _ => [255, 176, 226],
    }
}

// ------------------------------------------------------------------- windows

/// All drawings. Belongs to the thread that made it, like every window.
#[derive(Default)]
pub struct Marks {
    board: Layer,
    shop: Layer,
    offer: Layer,
    /// Keeps the drawings out of screenshots.
    pub out: bool,
    /// The champions as they were painted last, for this size of the screen.
    tiles: Vec<(Placed, Canvas)>,
    units: Vec<Placed>,
    tags: Vec<Tag>,
    grades: Vec<Tag>,
    area: RECT,
    /// For the report.
    pub painted: u32,
    pub spent: Duration,
}

/// One window and what it does right now.
#[derive(Default)]
struct Layer {
    window: Option<HWND>,
    visible: bool,
    /// Whether it is out of screenshots.
    out: bool,
}

impl Marks {
    /// Icons came in, so everything has to be painted again.
    pub fn repaint(&mut self) {
        self.tiles.clear();
        self.units.clear();
        self.tags.clear();
        self.grades.clear();
    }

    /// Shows this over the game. `above` is the window that stays in front.
    pub fn show(&mut self, above: HWND, area: RECT, drawing: Drawing) {
        let Drawing {
            units,
            tags,
            grades,
        } = drawing;
        for layer in [&mut self.board, &mut self.shop, &mut self.offer] {
            layer.keep_out(self.out);
        }
        if area != self.area {
            self.repaint();
            self.area = area;
        }
        if units.is_empty() {
            self.board.hide();
        } else if !self.board.visible || units != self.units {
            let start = Instant::now();
            let canvas = self.paint_board(&units);
            self.board.put(above, &canvas, area, w!("TFT Live board"));
            self.units = units;
            self.count(start);
        }
        if tags.is_empty() {
            self.shop.hide();
        } else if !self.shop.visible || tags != self.tags {
            let start = Instant::now();
            let canvas = shop_tags(&Screen::new(size(area)), &tags);
            self.shop.put(above, &canvas, area, w!("TFT Live shop"));
            self.tags = tags;
            self.count(start);
        }
        if grades.is_empty() {
            self.offer.hide();
        } else if !self.offer.visible || grades != self.grades {
            let start = Instant::now();
            let screen = Screen::new(size(area));
            let canvas = tag_row(&screen, &grades, &OFFER, GRADES_AT, GRADE_HEIGHT);
            self.offer
                .put(above, &canvas, area, w!("TFT Live augments"));
            self.grades = grades;
            self.count(start);
        }
        // New windows start inside of screenshots.
        for layer in [&mut self.board, &mut self.shop, &mut self.offer] {
            layer.keep_out(self.out);
        }
    }

    pub fn hide(&mut self) {
        self.board.hide();
        self.shop.hide();
        self.offer.hide();
    }

    fn count(&mut self, start: Instant) {
        self.painted += 1;
        self.spent += start.elapsed();
    }

    /// Paints the champions that changed and puts all of them together.
    fn paint_board(&mut self, units: &[Placed]) -> Canvas {
        let screen = Screen::new(size(self.area));
        self.tiles.retain(|(unit, _)| units.contains(unit));
        for unit in units {
            if !self.tiles.iter().any(|(known, _)| known == unit) {
                let tile = ICONS.with_borrow(|icons| tile(&screen, unit, icons));
                self.tiles.push((unit.clone(), tile));
            }
        }
        let [left, top] = screen.at(0.235, 0.325);
        let [right, bottom] = screen.at(0.75, 0.68);
        let mut canvas = Canvas::new([left, top, right, bottom]);
        for (_, tile) in &self.tiles {
            canvas.over(tile);
        }
        canvas
    }
}

thread_local! {
    /// Icons of the chosen comp.
    static ICONS: std::cell::RefCell<Icons> = std::cell::RefCell::new(Icons::new());
}

/// Hands over icons for the next drawings.
pub fn add_icons(icons: Icons) {
    ICONS.with_borrow_mut(|known| known.extend(icons));
}

impl Layer {
    fn keep_out(&mut self, out: bool) {
        if let Some(window) = self.window.filter(|_| self.out != out) {
            self.out = keep_out(window, out);
        }
    }

    fn hide(&mut self) {
        if let Some(window) = self.window.filter(|_| self.visible) {
            // SAFETY: the window belongs to this thread.
            let _ = unsafe { ShowWindow(window, SW_HIDE) };
        }
        self.visible = false;
    }

    fn put(&mut self, above: HWND, canvas: &Canvas, area: RECT, title: PCWSTR) {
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
    let size = SIZE {
        cx: canvas.width as i32,
        cy: canvas.height as i32,
    };
    let Some(mut bitmap) = Bitmap::new(size) else {
        return false;
    };
    bitmap.pixels().copy_from_slice(&canvas.pixels);
    let place = POINT {
        x: area.left + canvas.left,
        y: area.top + canvas.top,
    };
    let source = POINT::default();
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
            Some(bitmap.dc),
            Some(&source),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    }
    .is_ok()
}

fn bitmap_header(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // negative = top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A picture that GDI can draw into, with its pixels in reach.
struct Bitmap {
    dc: HDC,
    handle: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    bytes: usize,
}

impl Bitmap {
    fn new(size: SIZE) -> Option<Self> {
        if size.cx <= 0 || size.cy <= 0 {
            return None;
        }
        let header = bitmap_header(size.cx, size.cy);
        let mut bits: *mut c_void = std::ptr::null_mut();
        // SAFETY: `header` and `bits` outlive the calls; released in drop.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let handle = CreateDIBSection(Some(dc), &header, DIB_RGB_COLORS, &mut bits, None, 0);
            let Ok(handle) = handle else {
                let _ = DeleteDC(dc);
                return None;
            };
            Some(Self {
                dc,
                handle,
                previous: SelectObject(dc, handle.into()),
                bits: bits.cast(),
                bytes: size.cx as usize * size.cy as usize * 4,
            })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the section holds this many bytes until it is deleted, and
        // GdiFlush makes sure that nothing is still being drawn.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.bytes)
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: all of them were created in `new`.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.handle.into());
            let _ = DeleteDC(self.dc);
        }
    }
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
    let color = cost_color(unit.cost);
    let icon = icons.get(&unit.id);
    if unit.state == State::Held {
        // Out of the way: a thin line, and at the lower edge who belongs here
        // with which items.
        canvas.polygon(&hex, color, 0.8, Some(2.0 * scale));
        let size = 18.0 * scale;
        let step = size + 2.0 * scale;
        let first = x - step * unit.items.len() as f32 / 2.0;
        let y = y + 27.0 * scale;
        match icon {
            Some(icon) => canvas.icon([first, y], size, icon, size / 2.0),
            None => canvas.disc([first, y], size / 2.0, color),
        }
        for (slot, item) in unit.items.iter().enumerate() {
            if let Some(icon) = icons.get(item) {
                canvas.icon(
                    [first + step * (slot + 1) as f32, y],
                    size,
                    icon,
                    3.0 * scale,
                );
            }
        }
        return canvas;
    }
    let (line, width) = match unit.state {
        State::InShop => (GOLD, 5.0),
        _ => (color, 3.0),
    };
    canvas.polygon(&hex, DARK, 0.62, None);
    canvas.polygon(&hex, line, 0.95, Some(width * scale));
    let (center, radius) = ([x, y - 6.0 * scale], 25.0 * scale);
    match icon {
        Some(icon) => canvas.icon(center, radius * 2.0, icon, radius),
        None => {
            let short: String = unit.name.chars().take(7).collect();
            canvas.text(center, 0.5, 17.0 * scale, &short, WHITE);
        }
    }
    canvas.ring(center, radius + scale, color, 2.0 * scale);
    let size = 20.0 * scale;
    let middle = (unit.items.len() as f32 - 1.0) / 2.0;
    for (slot, item) in unit.items.iter().enumerate() {
        let at = [
            x + (slot as f32 - middle) * (size + 2.0 * scale),
            y + 26.0 * scale,
        ];
        if let Some(icon) = icons.get(item) {
            canvas.icon(at, size, icon, 4.0 * scale);
        }
    }
    let middle = (f32::from(unit.stars) - 1.0) / 2.0;
    for star in 0..unit.stars {
        let at = [
            x + (f32::from(star) - middle) * 11.0 * scale,
            y - 35.0 * scale,
        ];
        canvas.disc(at, 5.0 * scale, DARK);
        canvas.disc(at, 3.6 * scale, GOLD);
    }
    canvas
}

fn shop_tags(screen: &Screen, tags: &[Tag]) -> Canvas {
    let middle = |slot: usize| FIRST_CARD + (slot as f32 + 0.5) * CARD_WIDTH;
    let middles: [f32; CARDS] = std::array::from_fn(middle);
    tag_row(screen, tags, &middles, TAGS_AT, TAG_HEIGHT)
}

/// One label for each tag. `middles` are the places of the cards from left to
/// right, all of them parts of the screen.
fn tag_row(screen: &Screen, tags: &[Tag], middles: &[f32], at: f32, height: f32) -> Canvas {
    let half = height / 2.0 + 0.001;
    let side = (middles[1] - middles[0]) / 2.0;
    let [left, top] = screen.at(middles[0] - side, at - half);
    let [right, bottom] = screen.at(middles[middles.len() - 1] + side, at + half);
    let mut canvas = Canvas::new([left, top, right, bottom]);
    for tag in tags {
        let Some(middle) = middles.get(tag.slot) else {
            continue;
        };
        let color = if tag.strong { GOLD } else { WHITE };
        let place = screen.at(*middle, at);
        canvas.label(place, height * screen.height, &tag.text, color, tag.strong);
    }
    canvas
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

    fn rounded(
        &mut self,
        rect: [f32; 4],
        radius: f32,
        color: Color,
        alpha: f32,
        line: Option<f32>,
    ) {
        self.paint(rect, |x, y| {
            let away = rounded_distance(rect, radius, x, y);
            Some((color, cover(outline(away, line)) * alpha))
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

    /// `anchor` is the part of the text left of the given point.
    fn text(&mut self, at: [f32; 2], anchor: f32, size: f32, text: &str, color: Color) {
        let Some(mask) = Mask::new(text, size) else {
            return;
        };
        // Whole pixels, or the letters get blurred.
        let left = (at[0] - mask.width as f32 * anchor).round();
        let top = (at[1] - mask.height as f32 / 2.0).round();
        let (right, bottom) = (left + mask.width as f32, top + mask.height as f32);
        self.paint([left, top, right, bottom], |x, y| {
            if x < left || y < top || x >= right || y >= bottom {
                return None;
            }
            let (column, row) = ((x - left) as usize, (y - top) as usize);
            let cover = *mask.cover.get(row * mask.width + column)?;
            Some((color, f32::from(cover) / 255.0))
        });
    }

    /// A dark capsule with a text.
    fn label(&mut self, center: [f32; 2], height: f32, text: &str, color: Color, framed: bool) {
        let size = height * 0.6;
        let Some(mask) = Mask::new(text, size) else {
            return;
        };
        let width = mask.width as f32 + height * 0.64;
        let (left, top) = (center[0] - width / 2.0, center[1] - height / 2.0);
        let rect = [left, top, left + width, top + height];
        let radius = height * 0.3;
        self.rounded(rect, radius, DARK, 0.9, None);
        self.text(center, 0.5, size, text, color);
        if framed {
            self.rounded(rect, radius, color, 1.0, Some(height * 0.07));
        }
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

/// A line of text as Windows draws it: how much of each pixel is covered.
struct Mask {
    width: usize,
    height: usize,
    cover: Vec<u8>,
}

impl Mask {
    fn new(text: &str, size: f32) -> Option<Self> {
        let text: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the font is deselected and deleted on every path.
        unsafe {
            let font = CreateFontW(
                -(size.round() as i32).max(1),
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, font.into());
            let mut extent = SIZE::default();
            let measured = GetTextExtentPoint32W(dc, &text, &mut extent).as_bool();
            SelectObject(dc, previous);
            let _ = DeleteDC(dc);

            let bitmap = Bitmap::new(extent).filter(|_| measured && !text.is_empty());
            let mask = bitmap.map(|mut bitmap| {
                let previous = SelectObject(bitmap.dc, font.into());
                SetBkMode(bitmap.dc, TRANSPARENT);
                SetTextColor(bitmap.dc, COLORREF(0x00FF_FFFF));
                let _ = TextOutW(bitmap.dc, 0, 0, &text);
                // White on black, so any channel tells the cover.
                let cover = bitmap.pixels().iter().skip(1).step_by(4).copied();
                let cover = cover.collect();
                SelectObject(bitmap.dc, previous);
                Self {
                    width: extent.cx as usize,
                    height: extent.cy as usize,
                    cover,
                }
            });
            let _ = DeleteObject(font.into());
            mask
        }
    }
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
            name: "Ahri".into(),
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
        let alpha = |canvas: &Canvas, row, col| {
            let (x, y) = hex_center(row, col);
            // Beside the name, which may leave a hole in the middle.
            let [x, y] = screen.board(x, y + 0.6);
            canvas.pixel(x, y)[3]
        };
        assert!(alpha(&canvas, 3, 6) > 120 && alpha(&canvas, 0, 0) > 120);
        assert_eq!((alpha(&canvas, 3, 5), alpha(&canvas, 1, 3)), (0, 0));
        assert!(canvas.is_premultiplied());
        // Once bought, the middle of the hex is free again.
        let canvas = marks.paint_board(&[unit(3, 6, State::Held)]);
        let (x, y) = hex_center(3, 6);
        let [x, y] = screen.board(x, y);
        assert_eq!(canvas.pixel(x, y), [0; 4]);
        assert_eq!(marks.tiles.len(), 1);
        // Nothing is cut off at the edges, not even in the last row.
        for row in 0..4 {
            for corner in screen.hex(row, 0).iter().chain(&screen.hex(row, 6)) {
                let x = corner[0] as i32 - canvas.left;
                let y = corner[1] as i32 - canvas.top;
                assert!(x > 2 && x < canvas.width as i32 - 2);
                assert!(y > 2 && y < canvas.height as i32 - 2);
            }
        }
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
            text: "do planu".into(),
            strong,
        };
        let canvas = shop_tags(&Screen::new(FULL_HD), &[tag(0, true), tag(4, false)]);
        let (top, bottom) = (canvas.top, canvas.top + canvas.height as i32);
        let (above, below) = crate::screen::free_above_shop();
        assert!(top as f32 >= above * 1080.0 && bottom as f32 <= below * 1080.0);
        assert!(canvas.is_premultiplied());
        let column = |slot: f32| {
            let x = (FIRST_CARD + (slot + 0.5) * CARD_WIDTH) * 1920.0;
            (0..canvas.height).any(|row| canvas.pixel(x, (canvas.top + row as i32) as f32)[3] > 0)
        };
        assert!(column(0.0) && !column(2.0) && column(4.0));
    }

    #[test]
    fn text_has_a_shape() {
        let mask = Mask::new("Ahri żółć", 20.0).unwrap();
        assert_eq!(mask.cover.len(), mask.width * mask.height);
        assert!(mask.width > 50 && mask.cover.iter().any(|cover| *cover > 200));
        assert!(Mask::new("", 20.0).is_none());
    }
}
