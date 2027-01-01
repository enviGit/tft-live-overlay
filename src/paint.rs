//! Shapes, pictures and text with Direct2D and DirectWrite. The processor does
//! all of it, so the graphics card is left to the game, and nothing runs
//! between two pictures.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
};

use windows::{
    Foundation::Numerics::{Matrix3x2, Vector2},
    Win32::{
        Foundation::{RECT, SIZE},
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                    D2D1_PIXEL_FORMAT,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_BRUSH_PROPERTIES,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
                D2D1_BRUSH_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP,
                D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
                D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Bitmap,
                ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush, ID2D1StrokeStyle,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER,
                DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
                DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory,
                IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, IDWriteTextLayout,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{
                BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
                DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HBITMAP, HDC, HGDIOBJ,
                SelectObject,
            },
        },
    },
    core::{BOOL, HSTRING, PCWSTR, Result, w},
};

use crate::web::Icons;

/// The program's own icon, as a picture for `Op::Picture`.
pub const APP_ICON: &str = "app";
static APP_PIXELS: &[u8] = include_bytes!("../assets/icon-64.rgba");

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn inset(self, by: f32) -> Self {
        let (w, h) = (self.w - 2.0 * by, self.h - 2.0 * by);
        Self::new(self.x + by, self.y + by, w.max(0.0), h.max(0.0))
    }

    pub fn moved(self, x: f32, y: f32) -> Self {
        Self::new(self.x + x, self.y + y, self.w, self.h)
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }

    fn raw(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }

    fn rounded(self, radius: f32) -> D2D1_ROUNDED_RECT {
        let radius = radius.min(self.w / 2.0).min(self.h / 2.0);
        D2D1_ROUNDED_RECT {
            rect: self.raw(),
            radiusX: radius,
            radiusY: radius,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub rgb: [u8; 3],
    pub alpha: f32,
}

pub const fn rgb(value: u32) -> Color {
    let [_, red, green, blue] = value.to_be_bytes();
    Color {
        rgb: [red, green, blue],
        alpha: 1.0,
    }
}

impl Color {
    pub const fn fade(self, alpha: f32) -> Self {
        Self {
            rgb: self.rgb,
            alpha: self.alpha * alpha,
        }
    }

    /// The colour at this part of the way to another one.
    pub fn toward(self, other: Self, part: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * part;
        let channel = |at: usize| mix(self.rgb[at].into(), other.rgb[at].into()).round() as u8;
        Self {
            rgb: std::array::from_fn(channel),
            alpha: mix(self.alpha, other.alpha),
        }
    }

    fn raw(self) -> D2D1_COLOR_F {
        let [r, g, b] = self.rgb.map(|channel| f32::from(channel) / 255.0);
        D2D1_COLOR_F {
            r,
            g,
            b,
            a: self.alpha,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    /// The number of the round.
    Huge,
    /// Other numbers that matter.
    Value,
    Title,
    Body,
    Strong,
    Small,
    SmallStrong,
    /// Bold letters of this size.
    Bold(u16),
    /// Signs of the system's icon font in this size.
    Symbol(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// One thing to draw. Lengths are pixels at 100% scaling.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Box {
        at: Rect,
        radius: f32,
        color: Color,
    },
    Frame {
        at: Rect,
        radius: f32,
        color: Color,
        line: f32,
    },
    /// Always in the middle between the upper and the lower edge.
    Text {
        at: Rect,
        text: String,
        font: Font,
        color: Color,
        align: Align,
        wrap: bool,
    },
    Picture {
        at: Rect,
        radius: f32,
        id: String,
        alpha: f32,
    },
}

impl Op {
    pub fn moved(mut self, x: f32, y: f32) -> Self {
        let (Self::Box { at, .. }
        | Self::Frame { at, .. }
        | Self::Text { at, .. }
        | Self::Picture { at, .. }) = &mut self;
        *at = at.moved(x, y);
        self
    }
}

/// Drawings that are moved, faded and cut together.
pub struct Layer<'a> {
    pub ops: &'a [Op],
    pub clip: Option<Rect>,
    pub shift: [f32; 2],
    pub alpha: f32,
}

// ------------------------------------------------------------------- surface

/// Premultiplied BGRA pixels that Windows can put on the screen.
pub struct Surface {
    pub dc: HDC,
    pub size: [i32; 2],
    handle: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
}

impl Surface {
    pub fn new(size: [i32; 2]) -> Option<Self> {
        let [width, height] = size;
        if width <= 0 || height <= 0 {
            return None;
        }
        let header = BITMAPINFO {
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
        };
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
                size,
                handle,
                previous: SelectObject(dc, handle.into()),
                bits: bits.cast(),
            })
        }
    }

    pub fn pixels(&mut self) -> &mut [u8] {
        let bytes = self.size[0] as usize * self.size[1] as usize * 4;
        // SAFETY: the section holds this many bytes until it is deleted, and
        // GdiFlush makes sure that nothing is still being drawn.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, bytes)
        }
    }

    /// Puts the first `size` pixels of a picture over this one, moved to the
    /// right by `shift` and faded.
    pub fn lay(&mut self, from: &mut Self, size: [i32; 2], shift: i32, alpha: f32) {
        // In parts of 256, so that everything fits into 16 bits: the processor
        // then works on many pixels at once.
        let part = (alpha.clamp(0.0, 1.0) * 256.0).round() as u16;
        let (to_width, from_width) = (self.size[0] as usize, from.size[0] as usize);
        let rows = size[1].min(self.size[1]).min(from.size[1]).max(0) as usize;
        let (to_start, from_start) = (shift.max(0) as usize, (-shift).max(0) as usize);
        let whole = (size[0].max(0) as usize).min(from_width);
        let columns = whole
            .saturating_sub(from_start)
            .min(to_width.saturating_sub(to_start));
        let (to, from) = (self.pixels(), from.pixels());
        for row in 0..rows {
            let start = (row * to_width + to_start) * 4;
            let to = &mut to[start..start + columns * 4];
            let start = (row * from_width + from_start) * 4;
            let from = &from[start..start + columns * 4];
            let (to, from) = (to.as_chunks_mut::<4>().0, from.as_chunks::<4>().0);
            for (to, from) in to.iter_mut().zip(from) {
                let keep = 256 - (u16::from(from[3]) * part).div_ceil(256);
                for (to, from) in to.iter_mut().zip(from) {
                    *to = ((u16::from(*from) * part + u16::from(*to) * keep) >> 8) as u8;
                }
            }
        }
    }

    pub fn raw_size([width, height]: [i32; 2]) -> SIZE {
        SIZE {
            cx: width,
            cy: height,
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: all of them were created in `new`.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.handle.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

// ------------------------------------------------------------------- painter

#[derive(Clone, PartialEq, Eq, Hash)]
struct TextKey {
    text: String,
    font: Font,
    align: Align,
    wrap: bool,
    /// Quarters of a pixel.
    width: u32,
}

/// A text with all its letters in place.
struct Shaped {
    layout: IDWriteTextLayout,
    size: [f32; 2],
    /// The picture that used it last.
    used: u32,
}

/// Texts that are kept, so that only new ones have to be worked out.
const KEPT_TEXTS: usize = 500;
/// Wide enough for a text that must not be cut.
const ENDLESS: f32 = 10_000.0;

pub struct Painter {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    write: IDWriteFactory,
    /// For text, for large text and for signs.
    families: [PCWSTR; 3],
    formats: HashMap<(Font, Align, bool), IDWriteTextFormat>,
    texts: HashMap<TextKey, Shaped>,
    pictures: HashMap<String, ID2D1Bitmap>,
    count: u32,
}

thread_local! {
    static PAINTER: RefCell<Option<Painter>> = const { RefCell::new(None) };
    /// Icons of champions and items by id.
    static ICONS: RefCell<Icons> = RefCell::new(Icons::new());
    static ICON_AGE: Cell<u32> = const { Cell::new(0) };
}

/// Hands over icons for the next pictures.
pub fn add_icons(icons: Icons) {
    if !icons.is_empty() {
        ICON_AGE.set(ICON_AGE.get() + 1);
    }
    ICONS.with_borrow_mut(|known| known.extend(icons));
}

/// Changes whenever icons come in, as everything painted before lacks them.
pub fn icon_age() -> u32 {
    ICON_AGE.get()
}

pub fn with_icons<T>(action: impl FnOnce(&Icons) -> T) -> T {
    ICONS.with_borrow(action)
}

/// Runs `action` with this thread's painter, which is made when it is missing.
pub fn with<T>(action: impl FnOnce(&mut Painter) -> T) -> Result<T> {
    PAINTER.with_borrow_mut(|painter| {
        if painter.is_none() {
            *painter = Some(Painter::new()?);
        }
        let painter = painter.as_mut().expect("made above");
        Ok(action(painter))
    })
}

/// Draws into the surface. After an error everything is set up again.
pub fn paint(surface: &Surface, size: [i32; 2], scale: f32, layers: &[Layer]) -> Result<()> {
    let result = with(|painter| painter.paint(surface, size, scale, layers)).flatten();
    if result.is_err() {
        PAINTER.with_borrow_mut(|painter| *painter = None);
    }
    result
}

/// A picture on its own: premultiplied BGRA.
pub fn picture(size: [usize; 2], ops: &[Op]) -> Option<Vec<u8>> {
    let size = size.map(|side| side as i32);
    let mut surface = Surface::new(size)?;
    let layer = Layer {
        ops,
        clip: None,
        shift: [0.0; 2],
        alpha: 1.0,
    };
    paint(&surface, size, 1.0, &[layer]).ok()?;
    Some(surface.pixels().to_vec())
}

impl Painter {
    fn new() -> Result<Self> {
        // SAFETY: plain calls; every object frees itself.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: PIXELS,
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            })?;
            // ClearType needs to know what is behind the letters.
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&rgb(0).raw(), None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut fonts: Option<IDWriteFontCollection> = None;
            write.GetSystemFontCollection(&mut fonts, false)?;
            // The first one is the font of Windows 11, the second is always there.
            let first = |names: [PCWSTR; 2]| {
                let (mut at, mut exists) = (0, BOOL::default());
                let known = fonts.as_ref().is_some_and(|fonts| {
                    let found = fonts.FindFamilyName(names[0], &mut at, &mut exists);
                    found.is_ok() && exists.as_bool()
                });
                if known { names[0] } else { names[1] }
            };
            let families = [
                first([w!("Segoe UI Variable Text"), w!("Segoe UI")]),
                first([w!("Segoe UI Variable Display"), w!("Segoe UI")]),
                first([w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")]),
            ];
            Ok(Self {
                target,
                brush,
                write,
                families,
                formats: HashMap::new(),
                texts: HashMap::new(),
                pictures: HashMap::new(),
                count: 0,
            })
        }
    }

    fn format(&mut self, font: Font, align: Align, wrap: bool) -> Result<IDWriteTextFormat> {
        if let Some(format) = self.formats.get(&(font, align, wrap)) {
            return Ok(format.clone());
        }
        let [text, display, symbols] = self.families;
        let (normal, strong, bold): (DWRITE_FONT_WEIGHT, _, _) = (
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_WEIGHT_BOLD,
        );
        let (family, weight, size) = match font {
            Font::Huge => (display, bold, 23.0),
            Font::Value => (display, strong, 20.0),
            Font::Title => (text, strong, 16.0),
            Font::Body => (text, normal, 14.0),
            Font::Strong => (text, strong, 14.0),
            Font::Small => (text, normal, 12.0),
            Font::SmallStrong => (text, strong, 12.0),
            Font::Bold(size) => (text, bold, f32::from(size)),
            Font::Symbol(size) => (symbols, normal, f32::from(size)),
        };
        // SAFETY: the names are static.
        let format = unsafe {
            let format = self.write.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("pl-pl"),
            )?;
            format.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if wrap {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            } else {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let sign = self.write.CreateEllipsisTrimmingSign(&format)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                format.SetTrimming(&trimming, &sign)?;
            }
            format
        };
        self.formats.insert((font, align, wrap), format.clone());
        Ok(format)
    }

    fn shape(&mut self, key: TextKey) -> Result<(IDWriteTextLayout, [f32; 2])> {
        if let Some(known) = self.texts.get_mut(&key) {
            known.used = self.count;
            return Ok((known.layout.clone(), known.size));
        }
        let format = self.format(key.font, key.align, key.wrap)?;
        let letters: Vec<u16> = HSTRING::from(&key.text).to_vec();
        let width = key.width as f32 / 4.0;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `metrics` outlives the call.
        let layout = unsafe {
            let layout = self
                .write
                .CreateTextLayout(&letters, &format, width, ENDLESS)?;
            layout.GetMetrics(&mut metrics)?;
            layout
        };
        let size = [metrics.widthIncludingTrailingWhitespace, metrics.height];
        let used = self.count;
        self.texts.insert(
            key,
            Shaped {
                layout: layout.clone(),
                size,
                used,
            },
        );
        Ok((layout, size))
    }

    /// Room that a text takes, split into lines when a width is given.
    pub fn size_of(&mut self, text: &str, font: Font, width: Option<f32>) -> [f32; 2] {
        let key = TextKey {
            text: text.to_owned(),
            font,
            align: Align::Left,
            wrap: width.is_some(),
            width: (width.unwrap_or(ENDLESS) * 4.0) as u32,
        };
        let size = self.shape(key).map_or([0.0; 2], |(_, size)| size);
        size.map(f32::ceil)
    }

    fn paint(
        &mut self,
        surface: &Surface,
        [width, height]: [i32; 2],
        scale: f32,
        layers: &[Layer],
    ) -> Result<()> {
        self.count = self.count.wrapping_add(1);
        let area = RECT {
            left: 0,
            top: 0,
            right: width.min(surface.size[0]),
            bottom: height.min(surface.size[1]),
        };
        // SAFETY: the surface outlives the drawing, which ends below.
        unsafe {
            self.target.BindDC(surface.dc, &area)?;
            self.target.SetDpi(96.0 * scale, 96.0 * scale);
            self.target.BeginDraw();
            self.target.Clear(None);
        }
        let mut result = Ok(());
        for layer in layers.iter().filter(|layer| layer.alpha > 0.0) {
            if let Some(clip) = layer.clip {
                // SAFETY: taken back below.
                unsafe {
                    self.target
                        .PushAxisAlignedClip(&clip.raw(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                }
            }
            for op in layer.ops {
                result = result.and(self.draw(op, layer));
            }
            if layer.clip.is_some() {
                // SAFETY: goes with the call above.
                unsafe { self.target.PopAxisAlignedClip() };
            }
        }
        // SAFETY: goes with BeginDraw.
        unsafe { self.target.EndDraw(None, None)? };
        if self.texts.len() > KEPT_TEXTS {
            let now = self.count;
            self.texts.retain(|_, text| text.used == now);
        }
        result
    }

    fn draw(&mut self, op: &Op, layer: &Layer) -> Result<()> {
        let place = |at: &Rect| {
            let at = at.moved(layer.shift[0], layer.shift[1]);
            let hidden = layer.clip.is_some_and(|clip| {
                at.y > clip.y + clip.h || at.y + at.h < clip.y || at.x > clip.x + clip.w
            });
            (!hidden).then_some(at)
        };
        // SAFETY: called between BeginDraw and EndDraw; everything that is
        // passed outlives its call.
        unsafe {
            match op {
                Op::Box { at, radius, color } => {
                    let Some(at) = place(at) else { return Ok(()) };
                    self.brush.SetColor(&color.fade(layer.alpha).raw());
                    let shape = at.rounded(*radius);
                    self.target.FillRoundedRectangle(&shape, &self.brush);
                }
                Op::Frame {
                    at,
                    radius,
                    color,
                    line,
                } => {
                    let Some(at) = place(at) else { return Ok(()) };
                    self.brush.SetColor(&color.fade(layer.alpha).raw());
                    // The line lies inside of the shape.
                    let shape = at.inset(line / 2.0).rounded(radius - line / 2.0);
                    let style = None::<&ID2D1StrokeStyle>;
                    self.target
                        .DrawRoundedRectangle(&shape, &self.brush, *line, style);
                }
                Op::Text {
                    at,
                    text,
                    font,
                    color,
                    align,
                    wrap,
                } => {
                    let Some(at) = place(at).filter(|_| !text.is_empty()) else {
                        return Ok(());
                    };
                    let (layout, [_, height]) = self.shape(TextKey {
                        text: text.clone(),
                        font: *font,
                        align: *align,
                        wrap: *wrap,
                        width: (at.w * 4.0) as u32,
                    })?;
                    self.brush.SetColor(&color.fade(layer.alpha).raw());
                    let origin = Vector2 {
                        x: at.x,
                        y: at.y + (at.h - height) / 2.0,
                    };
                    self.target.DrawTextLayout(
                        origin,
                        &layout,
                        &self.brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
                Op::Picture {
                    at,
                    radius,
                    id,
                    alpha,
                } => {
                    let Some(at) = place(at) else { return Ok(()) };
                    let alpha = alpha * layer.alpha;
                    let Some(bitmap) = self.bitmap(id)? else {
                        // Still on its way from the network.
                        let empty = rgb(0x787880).fade(0.3 * alpha);
                        self.brush.SetColor(&empty.raw());
                        let shape = at.rounded(*radius);
                        self.target.FillRoundedRectangle(&shape, &self.brush);
                        return Ok(());
                    };
                    let size = bitmap.GetSize();
                    let edges = D2D1_BITMAP_BRUSH_PROPERTIES {
                        extendModeX: D2D1_EXTEND_MODE_CLAMP,
                        extendModeY: D2D1_EXTEND_MODE_CLAMP,
                        interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    };
                    let transform = Matrix3x2 {
                        m11: at.w / size.width,
                        m12: 0.0,
                        m21: 0.0,
                        m22: at.h / size.height,
                        m31: at.x,
                        m32: at.y,
                    };
                    let look = D2D1_BRUSH_PROPERTIES {
                        opacity: alpha,
                        transform,
                    };
                    let brush =
                        self.target
                            .CreateBitmapBrush(&bitmap, Some(&edges), Some(&look))?;
                    self.target
                        .FillRoundedRectangle(&at.rounded(*radius), &brush);
                }
            }
        }
        Ok(())
    }

    fn bitmap(&mut self, id: &str) -> Result<Option<ID2D1Bitmap>> {
        if let Some(bitmap) = self.pictures.get(id) {
            return Ok(Some(bitmap.clone()));
        }
        let pixels = if id == APP_ICON {
            Some(premultiplied(APP_PIXELS))
        } else {
            with_icons(|icons| icons.get(id).map(|pixels| premultiplied(pixels)))
        };
        let Some(pixels) = pixels else {
            return Ok(None);
        };
        // All of them are squares.
        let side = (pixels.len() / 4).isqrt() as u32;
        let size = D2D_SIZE_U {
            width: side,
            height: side,
        };
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: PIXELS,
            dpiX: 96.0,
            dpiY: 96.0,
        };
        // SAFETY: `pixels` holds side * side pixels, which are copied.
        let bitmap = unsafe {
            let start = pixels.as_ptr().cast::<c_void>();
            self.target
                .CreateBitmap(size, Some(start), side * 4, &properties)?
        };
        self.pictures.insert(id.to_owned(), bitmap.clone());
        Ok(Some(bitmap))
    }
}

const PIXELS: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};

/// From RGBA to premultiplied BGRA.
fn premultiplied(pixels: &[u8]) -> Vec<u8> {
    let (pixels, _) = pixels.as_chunks::<4>();
    let turned = pixels.iter().flat_map(|&[red, green, blue, alpha]| {
        let part = |channel: u8| (u16::from(channel) * u16::from(alpha) / 255) as u8;
        [part(blue), part(green), part(red), alpha]
    });
    turned.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(picture: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let start = (y * width + x) * 4;
        picture[start..start + 4].try_into().unwrap()
    }

    #[test]
    fn shapes_land_where_they_belong() {
        let ops = [
            Op::Box {
                at: Rect::new(4.0, 4.0, 24.0, 24.0),
                radius: 12.0,
                color: rgb(0xFF_0000),
            },
            Op::Box {
                at: Rect::new(40.0, 4.0, 10.0, 24.0),
                radius: 0.0,
                color: rgb(0x00_FF00).fade(0.5),
            },
        ];
        let picture = picture([60, 32], &ops).unwrap();
        assert_eq!(pixel(&picture, 60, 16, 16), [0, 0, 255, 255]);
        // Outside of the round corner, and beside everything.
        assert_eq!(pixel(&picture, 60, 5, 5), [0; 4]);
        assert_eq!(pixel(&picture, 60, 34, 16), [0; 4]);
        let [blue, green, red, alpha] = pixel(&picture, 60, 45, 16);
        assert!(blue == 0 && red == 0 && green.abs_diff(128) < 2 && alpha.abs_diff(128) < 2);
    }

    #[test]
    fn pictures_are_laid_over_each_other() {
        let red = |size: [i32; 2]| {
            let mut surface = Surface::new(size).unwrap();
            surface
                .pixels()
                .as_chunks_mut::<4>()
                .0
                .fill([0, 0, 255, 255]);
            surface
        };
        let mut below = red([8, 4]);
        let mut above = Surface::new([4, 9]).unwrap();
        above.pixels().as_chunks_mut::<4>().0.fill([128, 0, 0, 128]);
        // Half of the blue that is half as strong, past the right edge.
        below.lay(&mut above, [4, 2], 6, 0.5);
        let pixels = below.pixels().to_vec();
        assert_eq!(pixel(&pixels, 8, 5, 0), [0, 0, 255, 255]);
        let [blue, green, red, alpha] = pixel(&pixels, 8, 7, 1);
        assert!(blue.abs_diff(64) < 2 && green == 0 && red.abs_diff(191) < 2 && alpha > 253);
        assert_eq!(pixel(&pixels, 8, 7, 2), [0, 0, 255, 255]);
        // And past the left one, without any fading.
        above.pixels().as_chunks_mut::<4>().0.fill([9, 9, 9, 255]);
        below.lay(&mut above, [4, 4], -3, 1.0);
        let pixels = below.pixels().to_vec();
        assert_eq!(pixel(&pixels, 8, 0, 3), [9, 9, 9, 255]);
        assert_eq!(pixel(&pixels, 8, 1, 3), [0, 0, 255, 255]);
    }

    #[test]
    fn text_is_measured_split_and_drawn() {
        let long = "4 rerolle przed karuzelą w etapie 2, a potem jeszcze trochę czekania";
        let ([wide, line], [narrow, high]) = with(|painter| {
            let one = painter.size_of(long, Font::Small, None);
            (one, painter.size_of(long, Font::Small, Some(120.0)))
        })
        .unwrap();
        assert!(wide > 250.0 && line > 10.0);
        assert!(narrow <= 121.0 && high >= 3.0 * line - 3.0);
        let text = Op::Text {
            at: Rect::new(0.0, 0.0, 100.0, 24.0),
            text: "Zażółć gęślą jaźń".into(),
            font: Font::Strong,
            color: rgb(0xFF_FFFF),
            align: Align::Left,
            wrap: false,
        };
        let picture = picture([100, 24], &[text]).unwrap();
        assert!(picture.iter().any(|channel| *channel > 200));
    }

    #[test]
    fn pictures_get_round_corners() {
        let red = [200, 10, 20, 255].repeat(crate::web::ICON * crate::web::ICON);
        add_icons([("DA_Test".to_owned(), red)].into());
        let round = |id: &str| Op::Picture {
            at: Rect::new(0.0, 0.0, 20.0, 20.0),
            radius: 10.0,
            id: id.into(),
            alpha: 1.0,
        };
        let drawn = picture([20, 20], &[round("DA_Test")]).unwrap();
        assert_eq!(pixel(&drawn, 20, 10, 10), [20, 10, 200, 255]);
        assert_eq!(pixel(&drawn, 20, 0, 0), [0; 4]);
        // The own icon is there as well, and a missing one leaves a grey place.
        let own = picture([20, 20], &[round(APP_ICON)]).unwrap();
        assert!(pixel(&own, 20, 10, 10)[3] == 255);
        let missing = picture([20, 20], &[round("DA_Missing")]).unwrap();
        assert!((40..120).contains(&pixel(&missing, 20, 10, 10)[3]));
    }
}
