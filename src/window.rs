//! The panel's window, and the icon beside the clock. Nothing is painted while
//! nothing changes: a timer for movements runs only as long as something moves.

use std::{cell::RefCell, time::Instant};

use serde_json::{Value, json};
use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, EnumDisplayMonitors, GetMonitorInfoW, HDC,
            HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
            MonitorFromPoint,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{
                GetCurrentProcess, GetCurrentThread, SetThreadPriority,
                THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_NORMAL, TerminateProcess,
            },
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        },
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                SetProcessDpiAwarenessContext,
            },
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetCapture, MOD_NOREPEAT, RegisterHotKey, ReleaseCapture,
                SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_F8, VK_LBUTTON,
                VK_RBUTTON,
            },
            Shell::{
                NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetForegroundWindow,
                GetMessagePos, GetMessageW, GetSystemMetrics, GetWindowRect, HICON, HWND_TOPMOST,
                IDC_ARROW, IMAGE_ICON, IsWindowVisible, KillTimer, LR_DEFAULTCOLOR, LoadCursorW,
                LoadImageW, MA_NOACTIVATE, MB_ICONERROR, MF_STRING, MSG, MessageBoxW, PostMessageW,
                PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, SM_CYSMICON,
                SM_SWAPBUTTON, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TPM_NONOTIFY,
                TPM_RETURNCMD, TrackPopupMenu, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow,
                WM_APP, WM_CAPTURECHANGED, WM_DESTROY, WM_DPICHANGED, WM_HOTKEY, WM_LBUTTONDOWN,
                WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL, WM_RBUTTONUP,
                WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

use crate::{
    lang::{LANGUAGES, tr},
    live::{Engine, Pace},
    pages::titles,
    paint::{self, Layer, Surface},
    panel::{Content, Frame, Panel, Sheet},
    screen::{area, game_window, keep_out},
    stats::REGIONS,
    ui::{Action, Screen, WIDE, WIDTH},
};

const TITLE: PCWSTR = w!("TFT Live");
/// Looks at the game.
const LOOK: usize = 1;
/// Moves what is moving.
const MOVE: usize = 2;
const MOVE_MS: u32 = 15;
/// The key that hides everything and brings it back.
const HIDE_KEY: i32 = 1;
/// What the icon beside the clock sends.
const TRAY: u32 = WM_APP + 1;
/// The other thread has seen something.
const SEEN: u32 = WM_APP + 2;
/// Lives in a module of Windows that nothing else here needs.
const WM_MOUSELEAVE: u32 = 675;
/// The button that clicks, in the messages about the mouse. As well from there.
const MK_LBUTTON: usize = 1;
/// The mouse may tremble this many pixels during a click.
const TREMBLE: i32 = 4;
/// One step of the wheel in the units of the panel.
const WHEEL: f32 = 64.0;

/// The button is down.
struct Grip {
    /// The head moves the window, and the rest what scrolls below it.
    is_head: bool,
    /// Of the mouse on the screen, and of the window at that moment.
    mouse: [i32; 2],
    window: [i32; 2],
    action: Option<Action>,
    drag: Drag,
    /// Windows has said that the button is down. It never does while a program
    /// with more rights is in front, and then its answer means nothing.
    is_sure: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Drag {
    /// Still a click.
    No,
    Window,
    /// Where the mouse was last.
    Scroll(i32),
}

struct App {
    engine: Engine,
    panel: Panel,
    dpi: u32,
    pace: Option<Pace>,
    looks: u32,
    /// The mouse is on the panel, as its own messages tell.
    is_pointed: bool,
    /// Whether this window was to be taken out of screenshots.
    asked: bool,
    /// The program sees the game behind this window.
    out: bool,
    /// The menu lies on this window as long as it is open.
    in_menu: bool,
    /// The upper left corner of the whole panel, as the player wants it.
    place: [i32; 2],
    /// Whether that is the place of the wide window.
    is_wide: bool,
    /// Width of the monitor in pixels.
    most: i32,
    /// Narrow views keep the right edge instead of the left one.
    is_right: bool,
    /// Where the window is, which can be further up to fit on the monitor.
    shown: [i32; 2],
    grip: Option<Grip>,
    surface: Option<Surface>,
    /// The open screen, and the last one.
    pictures: [Option<Picture>; 2],
    painted: Option<(Frame, [i32; 2], f32)>,
    /// Of the icons in the pictures.
    icon_age: u32,
    moving: bool,
    /// Something is new that the player does not see yet.
    is_late: bool,
    icon: HICON,
}

/// A drawn screen.
struct Picture {
    sheets: Vec<Sheet>,
    scale: f32,
    surface: Surface,
}

/// Makes room for a picture. The surface only grows, so that a movement does
/// not need a new one each time.
fn make_room(surface: &mut Option<Surface>, size: [i32; 2]) -> Option<&mut Surface> {
    let old = surface.as_ref().map_or([0; 2], |surface| surface.size);
    if old[0] < size[0] || old[1] < size[1] {
        *surface = None;
        *surface = Surface::new([old[0].max(size[0]), old[1].max(size[1])]);
    }
    surface.as_mut()
}

/// Draws a screen unless there is a picture of it already. Tells where it is.
fn draw(
    pictures: &mut [Option<Picture>; 2],
    content: &Content,
    scale: f32,
    taken: Option<usize>,
) -> Option<usize> {
    let same = |known: &Option<Picture>| {
        let known = known.as_ref();
        known.is_some_and(|known| known.scale == scale && known.sheets == content.sheets)
    };
    if let Some(at) = pictures.iter().position(same) {
        return Some(at);
    }
    let at = taken.map_or(0, |taken| 1 - taken);
    let mut surface = pictures[at].take().map(|picture| picture.surface);
    let size = in_pixels(content.size, scale);
    make_room(&mut surface, size)?;
    let surface = surface?;
    let layers: Vec<Layer> = content.sheets.iter().map(Sheet::layer).collect();
    paint::paint(&surface, size, scale, &layers).ok()?;
    pictures[at] = Some(Picture {
        sheets: content.sheets.clone(),
        scale,
        surface,
    });
    Some(at)
}

fn in_pixels(size: [f32; 2], scale: f32) -> [i32; 2] {
    size.map(|side| (side * scale).ceil() as i32)
}

/// What is left to do once the app is not borrowed any more.
enum Then {
    Nothing,
    Refresh,
    Quit,
}

impl App {
    /// Pixels for each unit of the panel. All of the wide window has to fit.
    fn scale(&self) -> f32 {
        let scale = self.dpi as f32 / 96.0;
        if self.engine.settings.wide {
            scale.min(self.most as f32 / WIDE)
        } else {
            scale
        }
    }

    /// Goes to the place that the player chose for the present view, or to the
    /// first one.
    fn take_place(&mut self) {
        let settings = &self.engine.settings;
        let (is_wide, right) = (settings.wide, settings.right);
        let known = if is_wide {
            settings.wide_place
        } else {
            settings.place
        };
        // The monitor may be gone.
        let known = known.filter(|&[x, y]| {
            let at = POINT { x, y };
            // SAFETY: a plain call.
            !unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONULL) }.is_invalid()
        });
        self.is_wide = is_wide;
        let width = if is_wide { WIDE } else { WIDTH } * self.scale();
        self.place = known.unwrap_or_else(|| {
            if !is_wide {
                return first_place(&monitor([0; 2]), width);
            }
            let game = game_window().and_then(area);
            let taken = monitor(game.map_or(self.shown, |game| {
                [
                    i32::midpoint(game.left, game.right),
                    i32::midpoint(game.top, game.bottom),
                ]
            }));
            let other = monitors().into_iter().find(|one| *one != taken);
            in_the_middle(&other.unwrap_or(taken), width)
        });
        let side = monitor(self.place);
        self.most = side.right - side.left;
        let middle = i32::midpoint(side.left, side.right);
        let is_right = right.unwrap_or(self.place[0] + width as i32 / 2 > middle);
        self.is_right = !is_wide && is_right;
    }

    /// How far a narrow view stands to the right of where the whole panel would
    /// begin. Right of the middle it keeps the right edge.
    fn lean(&self, width: i32) -> i32 {
        if self.is_right {
            in_pixels([WIDTH, 0.0], self.scale())[0] - width
        } else {
            0
        }
    }

    /// Where a window of this size stands.
    fn stand(&self, size: [i32; 2], monitor: &RECT) -> [i32; 2] {
        let [x, y] = self.place;
        fit([x + self.lean(size[0]), y], size, monitor)
    }

    /// Takes the place where the panel stands now for the one it belongs to.
    fn settle(&mut self) {
        let width = in_pixels(self.panel.size(), self.scale())[0];
        let monitor = monitor(self.shown);
        let [x, y] = self.shown;
        let is_right = x + width / 2 > i32::midpoint(monitor.left, monitor.right);
        self.is_right = is_right && !self.is_wide;
        self.place = [x - self.lean(width), y];
    }

    /// A point of the window in the units of the panel.
    fn point(&self, lparam: LPARAM) -> [f32; 2] {
        let scale = self.scale();
        both(lparam).map(|side| side as f32 / scale)
    }

    /// Takes hold of the panel, or lets go of it. The game goes first as long as
    /// nobody waits for the program.
    fn hold(&mut self, grip: Option<Grip>) {
        self.grip = grip;
        let waits = self.grip.is_some() || self.engine.is_offer_near();
        let priority = if waits {
            THREAD_PRIORITY_NORMAL
        } else {
            THREAD_PRIORITY_BELOW_NORMAL
        };
        // SAFETY: a plain call for this thread.
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), priority) };
    }

    /// Moves what the player holds to where the mouse is now.
    fn follow(&mut self, at: [i32; 2], now: Instant) {
        let scale = self.scale();
        let Some(grip) = &mut self.grip else { return };
        let far = [at[0] - grip.mouse[0], at[1] - grip.mouse[1]];
        if grip.drag == Drag::No && far.iter().any(|side| side.abs() > TREMBLE) {
            grip.drag = if grip.is_head {
                Drag::Window
            } else {
                Drag::Scroll(grip.mouse[1])
            };
            self.panel.press(None);
        }
        match &mut grip.drag {
            Drag::No => {}
            Drag::Window => {
                let to = [grip.window[0] + far[0], grip.window[1] + far[1]];
                let width = in_pixels(self.panel.size(), scale)[0];
                self.place = [to[0] - self.lean(width), to[1]];
            }
            Drag::Scroll(last) => {
                let by = (*last - at[1]) as f32 / scale;
                *last = at[1];
                let settings = &self.engine.settings;
                self.panel.scroll_by(by, settings, false, now);
            }
        }
    }

    /// Paints the window anew if it looks different, and says whether anything
    /// still moves. `fresh` when there may be something new on the screen.
    fn paint(&mut self, window: HWND, fresh: bool, now: Instant) -> bool {
        // Windows tells about a new monitor in the middle of a painting as well.
        // SAFETY: a plain call.
        self.dpi = unsafe { GetDpiForWindow(window) }.max(96);
        let age = paint::icon_age();
        if std::mem::replace(&mut self.icon_age, age) != age {
            (self.pictures, self.painted) = ([None, None], None);
        }
        if self.is_wide != self.engine.settings.wide {
            self.take_place();
        }
        let monitor = monitor(self.place);
        self.most = monitor.right - monitor.left;
        let scale = self.scale();
        self.panel.room = (monitor.bottom - monitor.top) as f32 / scale;
        if fresh || self.panel.has_knob() {
            self.panel.build(&self.engine, now);
        }
        let turning = self.panel.moving(now);
        let frame = self.panel.frame(&self.engine.settings, now);
        let size = in_pixels(frame.size, scale);
        self.shown = self.stand(size, &monitor);
        let new = (frame, self.shown, scale);
        if self.painted.as_ref() != Some(&new) && self.put(window, &new.0, size, scale).is_some() {
            self.painted = Some(new);
        }
        turning
    }

    fn put(&mut self, window: HWND, frame: &Frame, size: [i32; 2], scale: f32) -> Option<()> {
        let mut places = [None; 2];
        for (at, content) in frame.contents.iter().enumerate() {
            places[at] = Some(draw(&mut self.pictures, content, scale, places[0])?);
        }
        let surface = make_room(&mut self.surface, size)?;
        let layers: Vec<Layer> = frame.under.iter().map(Sheet::layer).collect();
        paint::paint(surface, size, scale, &layers).ok()?;
        for (content, at) in frame.contents.iter().zip(places) {
            let picture = self.pictures[at?].as_mut()?;
            let shift = (content.shift * scale).round() as i32;
            let part = in_pixels(content.size, scale);
            let part = [part[0], part[1].min(size[1])];
            surface.lay(&mut picture.surface, part, shift, content.alpha);
        }
        let [x, y] = self.shown;
        let (place, source, size) = (POINT { x, y }, POINT::default(), Surface::raw_size(size));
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
        .ok()
    }

    /// Does what a click asks for.
    fn act(&mut self, window: HWND, action: Action, now: Instant) -> Then {
        let Self { engine, panel, .. } = self;
        match action {
            Action::Open(screen) => panel.open(screen, &engine.settings, now),
            Action::Back => panel.back(&engine.settings, now),
            Action::Fold => engine.fold(),
            Action::EveryRival => engine.change(|settings| settings.every_rival ^= true),
            Action::Toggle(which) => {
                engine.change(|settings| *settings.switch(which) ^= true);
                let on = *engine.settings.switch(which);
                panel.turn(which, on, &engine.settings, now);
            }
            Action::View(view) => engine.change(|settings| settings.set_view(view)),
            Action::Language(at) => {
                engine.change(|settings| settings.language = LANGUAGES[at].code);
                panel.back(&engine.settings, now);
            }
            Action::SellKey(key) => {
                engine.change(|settings| settings.sell_key = key);
                panel.back(&engine.settings, now);
            }
            Action::Region(at) => {
                let slug = at.map_or("", |at| REGIONS[at].slug);
                engine.change(|settings| settings.region = slug);
                panel.back(&engine.settings, now);
            }
            Action::Tab(tab) => panel.choose_tab(tab),
            Action::Sheet(sheet) => panel.choose_sheet(sheet),
            Action::Comp(at) => {
                let comp = at.and_then(|at| engine.guide.comps.get(at));
                let key = comp.map(|comp| comp.key());
                engine.change(|settings| settings.comp = key);
                if at.is_some() {
                    // The game's own planner wants to know it as well.
                    engine.copy_comp(window);
                }
                panel.home(&engine.settings, now);
            }
            Action::Pin(at) => {
                let comp = engine.guide.comps.get(at).map(|comp| comp.key());
                let Some(key) = comp else {
                    return Then::Nothing;
                };
                engine.change(|settings| {
                    let known = settings.pinned.len();
                    settings.pinned.retain(|other| *other != key);
                    if settings.pinned.len() == known {
                        settings.pinned.push(key);
                    }
                });
            }
            Action::Ask(at) => {
                let id = engine.names.champions.get(at).map(|one| one.id.clone());
                let Some(id) = id else { return Then::Nothing };
                engine.change(|settings| {
                    let known = settings.asked.len();
                    settings.asked.retain(|asked| *asked != id);
                    if settings.asked.len() == known {
                        settings.asked.push(id);
                    }
                });
            }
            Action::Encounter(at) => {
                engine.set_encounter(at);
                panel.back(&engine.settings, now);
            }
            Action::Augment(at) => engine.set_augment(at),
            Action::CopyComp => engine.copy_comp(window),
            Action::Update if engine.take_update() => return Then::Quit,
            Action::Update => {}
            Action::CheckVersion => engine.check_version(),
            Action::CheckLists => engine.check_lists(),
            Action::Explain(_) => return Then::Nothing,
            Action::Quit => return Then::Quit,
        }
        Then::Refresh
    }

    /// The panel in numbers, for tests: every place to click on the screen.
    fn trace(&self) -> Value {
        let scale = self.scale();
        // Where it stands once nothing moves any more.
        let size = in_pixels(self.panel.size(), scale);
        let [left, top] = self.stand(size, &monitor(self.place));
        let zones = self.panel.places().into_iter().map(|(action, [x, y])| {
            let at = |side: f32, start: i32| start + (side * scale) as i32;
            json!([format!("{action:?}"), at(x, left), at(y, top)])
        });
        json!({
            "screen": format!("{:?}", self.panel.screen),
            "size": size,
            "place": [left, top],
            "scrolls": self.panel.can_scroll(),
            "scroll": self.panel.scroll() * scale,
            "seen": self.panel.is_seen,
            "steps": titles(&self.engine),
            "zones": zones.collect::<Vec<_>>(),
        })
    }
}

/// The two numbers that a message carries.
fn both(lparam: LPARAM) -> [i32; 2] {
    let half = |bits: isize| i32::from(bits as i16);
    [half(lparam.0), half(lparam.0 >> 16)]
}

/// All monitors, in the order of Windows.
fn monitors() -> Vec<RECT> {
    unsafe extern "system" fn add(
        _: HMONITOR,
        _: HDC,
        place: *mut RECT,
        all: LPARAM,
    ) -> windows::core::BOOL {
        let all = std::ptr::with_exposed_provenance_mut::<Vec<RECT>>(all.0 as usize);
        // SAFETY: Windows gives a valid place, and the list outlives the call
        // below, which is the only one that uses this function.
        unsafe { (*all).push(*place) };
        true.into()
    }
    let mut all: Vec<RECT> = Vec::new();
    let list = LPARAM((&raw mut all).expose_provenance() as isize);
    // SAFETY: the function is called back only before this call returns.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), list) };
    all
}

/// The monitor at this place, or the nearest one.
fn monitor([x, y]: [i32; 2]) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` outlives the call and knows its size.
    let known = unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).as_bool()
    };
    if known {
        info.rcMonitor
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    }
}

/// Moves a window only as far as it takes to have all of it on the monitor.
fn fit([x, y]: [i32; 2], [width, height]: [i32; 2], monitor: &RECT) -> [i32; 2] {
    let last = |end: i32, size: i32, start: i32| (end - size).max(start);
    [
        x.clamp(monitor.left, last(monitor.right, width, monitor.left)),
        y.clamp(monitor.top, last(monitor.bottom, height, monitor.top)),
    ]
}

/// Beside the board, left of the other players.
fn first_place(monitor: &RECT, width: f32) -> [i32; 2] {
    let part = |start: i32, end: i32, part: f32| start + ((end - start) as f32 * part) as i32;
    [
        part(monitor.left, monitor.right, 0.915) - width as i32,
        part(monitor.top, monitor.bottom, 0.10),
    ]
}

/// A little below the upper edge of a monitor.
fn in_the_middle(monitor: &RECT, width: f32) -> [i32; 2] {
    [
        i32::midpoint(monitor.left, monitor.right) - width as i32 / 2,
        monitor.top + (monitor.bottom - monitor.top) / 20,
    ]
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `action` on the app, unless Windows calls in the middle of another one.
fn with_app<T>(action: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(action))
}

/// The program's icon in the size that Windows wants beside the clock.
fn small_icon(instance: HINSTANCE) -> HICON {
    // Its number in the file, as Windows writes such names.
    let name = PCWSTR(std::ptr::without_provenance(1));
    // SAFETY: a number instead of a name is allowed. The icon stays loaded.
    let icon = unsafe {
        let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        LoadImageW(
            Some(instance),
            name,
            IMAGE_ICON,
            width,
            height,
            LR_DEFAULTCOLOR,
        )
    };
    icon.map(|icon| HICON(icon.0)).unwrap_or_default()
}

pub fn run() -> Result<()> {
    // SAFETY: called once, before any window exists. All of it may fail harmlessly.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        // The game wins any fight for processor time.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    // A second copy would draw everything twice. The first one shows itself when
    // it was hidden.
    // SAFETY: plain calls with static strings.
    unsafe {
        if let Ok(first) = FindWindowW(w!("TftLiveOverlay"), PCWSTR::null()) {
            if !IsWindowVisible(first).as_bool() {
                let _ = PostMessageW(Some(first), WM_HOTKEY, WPARAM(0), LPARAM(0));
            }
            return Ok(());
        }
    }
    // SAFETY: the class and all strings are static, and the window procedure
    // lives as long as the program.
    let (window, icon) = unsafe {
        let instance = HINSTANCE(GetModuleHandleW(PCWSTR::null())?.0);
        let icon = small_icon(instance);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("TftLiveOverlay"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class.lpszClassName,
            TITLE,
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )?;
        (window, icon)
    };
    // SAFETY: the window belongs to this thread.
    unsafe {
        let has_key = RegisterHotKey(Some(window), HIDE_KEY, MOD_NOREPEAT, VK_F8.0.into()).is_ok();
        let mut app = App {
            engine: Engine::new(wake(window)),
            panel: Panel::new(has_key),
            dpi: GetDpiForWindow(window).max(96),
            pace: None,
            looks: 0,
            is_pointed: false,
            asked: false,
            out: false,
            in_menu: false,
            place: [0; 2],
            is_wide: false,
            most: i32::MAX,
            is_right: false,
            shown: [0; 2],
            grip: None,
            surface: None,
            pictures: [None, None],
            painted: None,
            icon_age: 0,
            moving: false,
            is_late: false,
            icon,
        };
        app.take_place();
        APP.with(|known| *known.borrow_mut() = Some(app));
        tick(window);
        refresh(window);
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        refresh(window);
        tray(window, true);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// Ends the program at once. Everything is saved as soon as it changes, while
/// the text recognition of Windows may take seconds to say goodbye.
pub fn end() {
    // SAFETY: plain calls; nothing runs after them.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
}

pub fn complain(problem: &str) {
    // SAFETY: both strings outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(problem), TITLE, MB_ICONERROR) };
}

/// Shows the icon beside the clock, or takes it away.
fn tray(window: HWND, show: bool) {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: with_app(|app| app.icon).unwrap_or_default(),
        ..Default::default()
    };
    for (to, from) in data.szTip.iter_mut().zip("TFT Live".encode_utf16()) {
        *to = from;
    }
    let what = if show { NIM_ADD } else { NIM_DELETE };
    // SAFETY: `data` outlives the call. Without a taskbar it does nothing.
    let _ = unsafe { Shell_NotifyIconW(what, &data) };
}

/// Tells the thread of the window that there is something to hear.
fn wake(window: HWND) -> impl Fn() + Send + 'static {
    let window = window.0 as isize;
    move || {
        let window = HWND(window as *mut _);
        // SAFETY: a plain call. Without the window nobody has to know.
        let _ = unsafe { PostMessageW(Some(window), SEEN, WPARAM(0), LPARAM(0)) };
    }
}

/// Brings everything up to date, but not in the middle of a movement.
fn show(window: HWND, changed: bool) {
    let is_time = with_app(|app| {
        app.is_late |= changed;
        let is_still = !app.moving && app.grip.is_none();
        is_still && std::mem::take(&mut app.is_late)
    });
    if is_time == Some(true) {
        refresh(window);
    }
}

/// Asks for a look at the game, and follows its files.
fn tick(window: HWND) {
    // The game may take the mouse away, and then nobody says that the button is
    // up again.
    with_app(|app| {
        let is_over = app.grip.as_mut().is_some_and(|grip| {
            let pressed = is_pressed();
            grip.is_sure |= pressed;
            // SAFETY: a plain call.
            !pressed && (grip.is_sure || unsafe { GetCapture() } != window)
        });
        if is_over {
            app.hold(None);
            app.panel.press(None);
        }
    });
    let mut place = RECT::default();
    // SAFETY: `place` outlives the call.
    let _ = unsafe { GetWindowRect(window, &mut place) };
    let update = with_app(|app| {
        let covers = !app.out && !app.engine.hidden;
        // Where pictures show the panel, nobody knows where it will be.
        if covers && (app.moving || app.grip.is_some()) {
            return None;
        }
        let own = covers.then_some(&place);
        app.looks = app.looks.wrapping_add(1);
        let whole = app.pace.map_or(1, |pace| pace.whole);
        let quick = !app.looks.is_multiple_of(whole) && !app.engine.is_curious();
        let changed = if quick {
            app.engine.quick_look(own);
            false
        } else {
            app.engine.stands_at(&place);
            app.engine.tick(own)
        };
        Some(changed)
    });
    if let Some(Some(changed)) = update {
        keep_pace(window);
        show(window, changed);
    }
}

/// Sets when the next look comes. What was just seen may not wait.
fn keep_pace(window: HWND) {
    let timer = with_app(|app| {
        let wanted = app.engine.pace();
        let timer = (app.pace != Some(wanted)).then_some(wanted.milliseconds);
        app.pace = Some(wanted);
        if timer.is_some() && app.grip.is_none() {
            app.hold(None);
        }
        timer
    });
    if let Some(Some(milliseconds)) = timer {
        // SAFETY: the window belongs to this thread.
        unsafe { SetTimer(Some(window), LOOK, milliseconds, None) };
    }
}

/// Brings the panel and the drawings on the game up to date.
fn refresh(window: HWND) {
    let in_menu = with_app(|app| {
        let out = !app.engine.settings.shots;
        // SAFETY: a plain call. Hidden windows cannot be taken out everywhere.
        if app.asked != out && unsafe { IsWindowVisible(window) }.as_bool() {
            app.asked = out;
            app.out = keep_out(window, out);
            app.painted = None;
        }
        app.panel.is_seen = app.asked && !app.out;
        app.engine.draw(window);
        app.in_menu
    });
    let Some(in_menu) = in_menu else { return };
    paint(window, true);
    if !in_menu {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: the window belongs to this thread. The app is not borrowed,
        // because the call may come back to the window procedure.
        let _ = unsafe { SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
    }
    write_trace();
}

fn write_trace() {
    with_app(|app| {
        if app.engine.is_traced() {
            app.engine.write_trace(&app.trace());
        }
    });
}

/// Paints the moment, and keeps going for as long as something moves.
fn animate(window: HWND) {
    paint(window, false);
}

fn paint(window: HWND, fresh: bool) {
    let timer = with_app(|app| {
        // Nobody sees it.
        let moving = !app.engine.hidden && app.paint(window, fresh, Instant::now());
        let change = moving != app.moving;
        app.moving = moving;
        change.then_some(moving)
    });
    // SAFETY: the window belongs to this thread.
    unsafe {
        match timer.flatten() {
            Some(true) => {
                SetTimer(Some(window), MOVE, MOVE_MS, None);
            }
            Some(false) => {
                let _ = KillTimer(Some(window), MOVE);
            }
            None => {}
        }
    }
}

/// Hides everything, or brings it back.
fn hide_or_show(window: HWND) {
    let hidden = with_app(|app| {
        app.engine.hidden ^= true;
        app.is_pointed = false;
        app.engine.hidden
    });
    let Some(hidden) = hidden else { return };
    refresh(window);
    let show = if hidden { SW_HIDE } else { SW_SHOWNOACTIVATE };
    // SAFETY: the window belongs to this thread and the app is not borrowed.
    let _ = unsafe { ShowWindow(window, show) };
}

// ----------------------------------------------------------------- the mouse

fn mouse() -> [i32; 2] {
    let mut point = POINT::default();
    // SAFETY: `point` outlives the call.
    let _ = unsafe { GetCursorPos(&mut point) };
    [point.x, point.y]
}

/// Whether the button that clicks is down right now. Windows tells about the
/// physical buttons, which some people have swapped.
fn is_pressed() -> bool {
    // SAFETY: plain calls.
    unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let button = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(button.0.into()) < 0
    }
}

/// Where the mouse was when it sent the present message. A look at the game can
/// hold the messages up, and by now the mouse may be somewhere else.
fn sent_from() -> [i32; 2] {
    // SAFETY: a plain call.
    both(LPARAM(unsafe { GetMessagePos() } as isize))
}

fn button_down(window: HWND, lparam: LPARAM) {
    with_app(|app| {
        let point = app.point(lparam);
        let action = app.panel.click_at(point, Instant::now());
        app.panel.press(action);
        app.hold(Some(Grip {
            is_head: app.panel.is_head(point),
            mouse: sent_from(),
            window: app.shown,
            action,
            drag: Drag::No,
            is_sure: is_pressed(),
        }));
    });
    // SAFETY: the window belongs to this thread and the app is not borrowed.
    unsafe { SetCapture(window) };
    animate(window);
}

fn mouse_moved(window: HWND, wparam: WPARAM, lparam: LPARAM) {
    let now = Instant::now();
    with_app(|app| {
        app.is_pointed = true;
        // Nobody told when the button went up.
        if app.grip.is_some() && wparam.0 & MK_LBUTTON == 0 {
            app.hold(None);
            app.panel.press(None);
        }
        if app.grip.is_some() {
            app.follow(sent_from(), now);
        } else {
            let point = app.point(lparam);
            app.panel.point(Some(point), &app.engine.settings, now);
        }
    });
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    // SAFETY: `track` outlives the call.
    let _ = unsafe { TrackMouseEvent(&mut track) };
    animate(window);
}

fn button_up(window: HWND, lparam: LPARAM) {
    let now = Instant::now();
    let then = with_app(|app| {
        app.panel.press(None);
        // A quick pull may be over before any message about its way.
        app.follow(sent_from(), now);
        let Some(grip) = app.grip.take() else {
            return Then::Nothing;
        };
        app.hold(None);
        let point = app.point(lparam);
        match grip.drag {
            Drag::No => {}
            Drag::Window => {
                app.settle();
                let (place, is_right) = (app.place, app.is_right);
                app.engine
                    .change(|settings| settings.keep_place(place, is_right));
                return Then::Refresh;
            }
            Drag::Scroll(_) => return Then::Refresh,
        }
        let action = app.panel.click_at(point, now);
        match action.filter(|action| Some(*action) == grip.action) {
            Some(action) => app.act(window, action, now),
            None => Then::Nothing,
        }
    });
    // SAFETY: the app is not borrowed; without a capture it does nothing.
    let _ = unsafe { ReleaseCapture() };
    match then {
        Some(Then::Quit) => quit(window),
        Some(Then::Refresh) => {
            refresh(window);
            // Something else lies under the mouse now.
            with_app(|app| {
                let point = app.point(lparam);
                app.panel.point(Some(point), &app.engine.settings, now);
            });
            animate(window);
        }
        _ => animate(window),
    }
}

fn quit(window: HWND) {
    // SAFETY: the window belongs to this thread and the app is not borrowed.
    let _ = unsafe { DestroyWindow(window) };
}

// ------------------------------------------------------------------ the menu

/// A short menu of Windows for the icon beside the clock.
fn open_menu(window: HWND) {
    let texts = with_app(|app| {
        app.in_menu = true;
        let hide = if app.engine.hidden {
            tr("Show")
        } else {
            tr("Hide")
        };
        let hide = if app.panel.has_key {
            format!("{hide}\tF8")
        } else {
            hide.to_owned()
        };
        let settings = tr("Settings").to_owned();
        [hide, settings, tr("Quit").to_owned()]
    });
    let Some(texts) = texts else { return };
    let [x, y] = mouse();
    // SAFETY: the app is not borrowed, because the menu runs its own message
    // loop. The window has to be in front, or a click elsewhere would not close
    // the menu; the game gets its place back.
    let line = unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (at, text) in texts.iter().enumerate() {
            let _ = AppendMenuW(menu, MF_STRING, at + 1, &HSTRING::from(text));
        }
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY;
        let line = TrackPopupMenu(menu, flags, x, y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        // Unless another window was clicked in the meantime.
        if let Some(game) = game_window().filter(|_| GetForegroundWindow() == window) {
            let _ = SetForegroundWindow(game);
        }
        line.0
    };
    let hidden = with_app(|app| {
        app.in_menu = false;
        app.engine.hidden
    });
    match line {
        1 => hide_or_show(window),
        2 => {
            if hidden == Some(true) {
                hide_or_show(window);
            }
            with_app(|app| {
                let now = Instant::now();
                if app.engine.is_small() {
                    app.engine.fold();
                }
                if app.panel.screen != Screen::Settings {
                    app.panel.open(Screen::Settings, &app.engine.settings, now);
                }
            });
            refresh(window);
        }
        3 => quit(window),
        _ => {}
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER if wparam.0 == LOOK => tick(window),
        WM_TIMER => animate(window),
        SEEN => {
            let changed = with_app(|app| app.engine.hear());
            keep_pace(window);
            show(window, changed == Some(true));
            if with_app(|app| app.engine.is_trace_old()) == Some(true) {
                write_trace();
            }
        }
        WM_LBUTTONDOWN => button_down(window, lparam),
        WM_MOUSEMOVE => mouse_moved(window, wparam, lparam),
        WM_LBUTTONUP => button_up(window, lparam),
        // Another window may ask for the mouse in the middle of a pull.
        WM_CAPTURECHANGED if !is_pressed() => {
            with_app(|app| {
                app.hold(None);
                app.panel.press(None);
            });
        }
        WM_CAPTURECHANGED => {}
        WM_MOUSELEAVE => {
            with_app(|app| {
                app.is_pointed = false;
                if app.grip.is_none() {
                    let now = Instant::now();
                    app.panel.point(None, &app.engine.settings, now);
                }
            });
            animate(window);
        }
        WM_MOUSEWHEEL => {
            let steps = f32::from((wparam.0 >> 16) as i16) / 120.0;
            with_app(|app| {
                let now = Instant::now();
                let by = -steps * WHEEL;
                app.panel.scroll_by(by, &app.engine.settings, true, now);
                // Something else lies under the pointer now.
                if app.grip.is_none() {
                    let (at, scale) = (mouse(), app.scale());
                    let point = [0, 1].map(|side| (at[side] - app.shown[side]) as f32 / scale);
                    app.panel.point(Some(point), &app.engine.settings, now);
                }
            });
            animate(window);
            write_trace();
        }
        // The game keeps the keyboard.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        TRAY => match lparam.0 as u32 & 0xFFFF {
            WM_LBUTTONUP => hide_or_show(window),
            WM_RBUTTONUP => open_menu(window),
            _ => {}
        },
        WM_HOTKEY => hide_or_show(window),
        // The next painting asks for the new scale.
        WM_DPICHANGED => animate(window),
        WM_DESTROY => {
            tray(window, false);
            // SAFETY: only ends the message loop.
            unsafe { PostQuitMessage(0) };
        }
        _ if message == taskbar_message() => tray(window, true),
        // SAFETY: everything else is handled by Windows.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

/// Windows sends it when the taskbar was started again, without any icons.
fn taskbar_message() -> u32 {
    thread_local! {
        // SAFETY: the string is static.
        static MESSAGE: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    }
    MESSAGE.with(|message| *message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: RECT = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
    };

    #[test]
    fn a_window_moves_only_when_it_does_not_fit() {
        assert_eq!(fit([-900, 100], [320, 400], &MONITOR), [-900, 100]);
        assert_eq!(fit([-200, 900], [320, 400], &MONITOR), [-320, 680]);
        assert_eq!(fit([-2000, -5], [320, 400], &MONITOR), [-1920, 0]);
        // Larger than the monitor: at least its head is there.
        assert_eq!(fit([-900, 300], [320, 2000], &MONITOR), [-900, 0]);
    }

    #[test]
    fn the_first_place_is_between_the_board_and_the_players() {
        let [x, y] = first_place(&MONITOR, 320.0);
        assert_eq!((x + 1920 + 320, y), (1756, 108));
    }

    #[test]
    fn the_wide_window_starts_in_the_middle() {
        assert_eq!(in_the_middle(&MONITOR, 900.0), [-1410, 54]);
    }

    #[test]
    fn numbers_of_a_message_can_be_negative() {
        let lparam = LPARAM((-7_i16 as u16 as isize) | (300 << 16));
        assert_eq!(both(lparam), [-7, 300]);
    }
}
