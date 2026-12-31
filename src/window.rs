//! The overlay's window, drawn with plain GDI. It is painted only when a value
//! on it changes: no animations and no graphics engine in the background.

use std::cell::RefCell;

use windows::{
    Win32::{
        Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            BeginPaint, BitBlt, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap,
            CreateCompatibleDC, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DeleteDC,
            DeleteObject, EndPaint, FillRect, GetTextExtentPoint32W, HDC, HFONT, InvalidateRect,
            MONITOR_DEFAULTTONULL, MonitorFromPoint, OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY,
            ScreenToClient, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
        },
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        },
        UI::{
            HiDpi::{
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
                SetProcessDpiAwarenessContext,
            },
            Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, VK_F8},
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos, GetForegroundWindow,
                GetMessageW, GetWindowRect, HMENU, HTCAPTION, HTCLIENT, HWND_TOPMOST, IDC_ARROW,
                LWA_ALPHA, LoadCursorW, MB_ICONERROR, MF_CHECKED, MF_GRAYED, MF_POPUP,
                MF_SEPARATOR, MF_STRING, MSG, MessageBoxW, PostMessageW, PostQuitMessage,
                RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
                SWP_NOZORDER, SetForegroundWindow, SetLayeredWindowAttributes, SetTimer,
                SetWindowPos, ShowWindow, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu,
                TranslateMessage, WM_DESTROY, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_HOTKEY,
                WM_LBUTTONUP, WM_NCHITTEST, WM_NCRBUTTONUP, WM_NULL, WM_PAINT, WM_RBUTTONUP,
                WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

use crate::{
    coach::Money,
    guide::{ACADEMY, OWN},
    live::{Engine, PLAYING_MS, Page, WAITING_MS, mode, phase_name},
    screen::{game_window, keep_out},
};

const TITLE: PCWSTR = w!("TFT Live Overlay");
const TIMER: usize = 1;

// Sizes at 100% scaling.
const WIDTH: i32 = 330;
const LINE: i32 = 21;
const MARGIN: i32 = 10;
/// Width of each of the two buttons in the upper right corner.
const BUTTON: i32 = 26;
/// Letters that fit in a line, for text that may take several.
const LETTERS: usize = 40;
/// Longer texts continue in another column.
const COLUMN: usize = 34;
/// The key that hides everything and brings it back.
const HIDE_KEY: i32 = 1;

const BACK: COLORREF = rgb(0x12, 0x16, 0x1f);
const BRIGHT: COLORREF = rgb(0xf0, 0xf2, 0xf5);
const NORMAL: COLORREF = rgb(0xc3, 0xc9, 0xd4);
const DIM: COLORREF = rgb(0x84, 0x8d, 0x9c);
const GOLDEN: COLORREF = rgb(0xf2, 0xc1, 0x4e);
const GREEN: COLORREF = rgb(0x7f, 0xd1, 0x8b);
const RED: COLORREF = rgb(0xf0, 0x8a, 0x7c);

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    COLORREF(r | (g << 8) | (b << 16))
}

struct App {
    engine: Engine,
    lines: Vec<(String, COLORREF)>,
    font: HFONT,
    dpi: i32,
    timer_ms: u32,
    /// Another program may already use the key.
    has_key: bool,
    /// The program sees the game behind this window.
    out: bool,
    /// The menu lies on this window as long as it is open.
    in_menu: bool,
}

impl App {
    fn scaled(&self, size: i32) -> i32 {
        size * self.dpi / 96
    }

    fn columns(&self) -> usize {
        self.lines.len().div_ceil(COLUMN).max(1)
    }

    /// Lines in each column.
    fn rows(&self) -> usize {
        self.lines.len().div_ceil(self.columns())
    }

    fn size(&self) -> (i32, i32) {
        let width = self.scaled(WIDTH) * self.columns() as i32;
        let height = self.scaled(2 * MARGIN + LINE * self.rows() as i32);
        (width, height)
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `action` on the app, unless Windows calls in the middle of another one.
fn with_app<T>(action: impl FnOnce(&mut App) -> T) -> Option<T> {
    APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(action))
}

pub fn run() -> Result<()> {
    // SAFETY: called once, before any window exists. All of it may fail harmlessly.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
        // The game wins any fight for processor time.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    // SAFETY: the class and all strings are static, and the window procedure
    // lives as long as the program.
    let window = unsafe {
        let instance = HINSTANCE(GetModuleHandleW(PCWSTR::null())?.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("TftLiveOverlay"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class.lpszClassName,
            TITLE,
            WS_POPUP,
            330,
            60,
            WIDTH,
            LINE * 3,
            None,
            None,
            Some(instance),
            None,
        )?
    };
    // SAFETY: the window belongs to this thread.
    unsafe {
        let dpi = GetDpiForWindow(window).max(96) as i32;
        let font = CreateFontW(
            -15 * dpi / 96,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let app = App {
            engine: Engine::new(),
            lines: Vec::new(),
            font,
            dpi,
            timer_ms: 0,
            has_key: RegisterHotKey(Some(window), HIDE_KEY, MOD_NOREPEAT, VK_F8.0.into()).is_ok(),
            out: false,
            in_menu: false,
        };
        if let Some([x, y]) = app.engine.settings.place {
            // The monitor may be gone.
            if !MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_invalid() {
                SetWindowPos(window, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE)?;
            }
        }
        APP.with(|place| *place.borrow_mut() = Some(app));
        SetLayeredWindowAttributes(window, COLORREF(0), 235, LWA_ALPHA)?;
        tick(window);
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

pub fn complain(problem: &str) {
    // SAFETY: both strings outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(problem), TITLE, MB_ICONERROR) };
}

fn tick(window: HWND) {
    let mut place = RECT::default();
    // SAFETY: `place` outlives the call.
    let _ = unsafe { GetWindowRect(window, &mut place) };
    let update = with_app(|app| {
        let covers = !app.out && !app.engine.hidden;
        let changed = app.engine.tick(covers.then_some(&place));
        let first = app.timer_ms == 0;
        let wanted = if app.engine.live.playing {
            PLAYING_MS
        } else {
            WAITING_MS
        };
        let timer = (app.timer_ms != wanted).then_some(wanted);
        app.timer_ms = wanted;
        (timer, changed || first)
    });
    let Some((timer, changed)) = update else {
        return;
    };
    if let Some(milliseconds) = timer {
        // SAFETY: the window belongs to this thread.
        unsafe { SetTimer(Some(window), TIMER, milliseconds, None) };
    }
    if changed {
        refresh(window);
    }
}

/// Brings the text and the drawings up to date.
fn refresh(window: HWND) {
    let size = with_app(|app| {
        app.lines = lines(&app.engine);
        let out = !app.engine.settings.shots;
        if app.out != out {
            app.out = keep_out(window, out);
        }
        app.engine.draw(window);
        app.engine.write_trace();
        (app.size(), app.in_menu)
    });
    let Some(((width, height), in_menu)) = size else {
        return;
    };
    // SAFETY: the window belongs to this thread. The app is not borrowed any
    // more, because these calls may come back to the window procedure.
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOACTIVATE;
        let (top, flags) = if in_menu {
            (None, flags | SWP_NOZORDER)
        } else {
            (Some(HWND_TOPMOST), flags)
        };
        let _ = SetWindowPos(window, top, 0, 0, width, height, flags);
        let _ = InvalidateRect(Some(window), None, false);
    }
}

type Lines = Vec<(String, COLORREF)>;

/// The plan, what to buy and how to unlock the missing champions.
fn advice(engine: &Engine, lines: &mut Lines) {
    let view = &engine.view;
    lines.push(match engine.comp() {
        Some(comp) => (format!("Plan: {}", comp.name), NORMAL),
        None => ("Wybierz kompozycję: przycisk \u{2261}".to_owned(), GOLDEN),
    });
    if engine.was_copied() {
        let text = "Skopiowane: wklej w Team Plannerze";
        lines.push((text.to_owned(), GREEN));
    }
    if let Some((name, reward)) = &view.hand {
        wrap(lines, &format!("Układ w sklepie: {name}"), GOLDEN);
        wrap(
            lines,
            &format!("Zostaw go do walki. Nagroda: {reward}"),
            NORMAL,
        );
    }
    let buys = engine.buys(", ");
    if !buys.is_empty() {
        wrap(lines, &format!("Kup: {buys}"), GREEN);
    }
    if let Some((level, price)) = view.level {
        let now = match engine.live.gold {
            Some(gold) if gold < price => format!(", brakuje {}", price - gold),
            _ => String::new(),
        };
        let text = format!("Poziom {level} wg planu: {price} zł{now}");
        lines.push((text, GREEN));
    }
    match &view.money {
        // New cards would take the hand away.
        Some(Money::Roll { .. }) if view.hand.is_some() => {}
        Some(Money::Roll {
            champion,
            stars,
            chance,
            spend,
            keep,
            level,
        }) => {
            let name = &engine.names.champions[*champion].name;
            let stars = "\u{2605}".repeat((*stars).into());
            let keep = match keep {
                0 => String::new(),
                keep => format!(", zostaw {keep}"),
            };
            let text = format!("Rolluj za {spend} zł{keep}: {name} {stars} ok. {chance}%");
            wrap(lines, &text, GREEN);
            if let Some((price, chance)) = level {
                let text = format!("Lepiej: poziom za {price} zł, potem roll: {chance}%");
                wrap(lines, &text, GREEN);
            }
        }
        Some(Money::Save(missing)) => {
            let text = format!("Oszczędzaj: {missing} zł do pełnych odsetek");
            lines.push((text, NORMAL));
        }
        None => {}
    }
    for one in &view.items.builds {
        let what = if one.ready { "Załóż" } else { "Zbuduj" };
        let item = engine.names.item(&one.item);
        let name = &engine.names.champions[one.champion].name;
        wrap(lines, &format!("{what} {item} ({name})"), BRIGHT);
    }
    if !view.items.next.is_empty() {
        let next = view.items.next.iter().map(|id| engine.names.item(id));
        let next: Vec<String> = next.collect();
        wrap(lines, &format!("Szukaj: {}", next.join(", ")), NORMAL);
    }
    let fit = |fit: &crate::coach::Fit| {
        let name = &engine.guide.comps[fit.comp].name;
        format!("{name} ({} z {})", fit.have, fit.of)
    };
    if engine.comp().is_none() && !view.fits.is_empty() {
        let fits: Vec<String> = view.fits.iter().take(3).map(fit).collect();
        wrap(lines, &format!("Pasuje: {}", fits.join(", ")), GREEN);
    }
    if let Some(other) = &view.plan_b {
        wrap(lines, &format!("Plan B: {}", fit(other)), NORMAL);
    }
    for one in &view.unlocks {
        let name = &engine.names.champions[one.champion].name;
        let level = one.level.map(|level| format!("poziom {level}"));
        let now = (!one.now.is_empty()).then(|| one.now.clone());
        let parts: Vec<String> = level.into_iter().chain(now).collect();
        let colon = if parts.is_empty() { "" } else { ": " };
        let text = format!("Odblokuj {name}{colon}{}", parts.join(", "));
        wrap(lines, &text, BRIGHT);
        wrap(lines, &one.rule, DIM);
    }
}

fn rivals(engine: &Engine, lines: &mut Lines) {
    let view = &engine.view;
    if let Some((mean, worst, best)) = view.chance {
        let text = format!("Szansa na wygraną: ok. {mean}% ({worst}-{best}%)");
        lines.push((text, BRIGHT));
    }
    for one in &view.rivals {
        let shared = match one.shared {
            0 => String::new(),
            count => format!(", wspólne: {count}"),
        };
        let color = if one.chance < 50 { RED } else { NORMAL };
        // The name last: it is the part that may be cut.
        let text = format!("{}%, HP {}{shared}: {}", one.chance, one.hp, one.name);
        lines.push((text, color));
    }
    let taken = view.taken.iter().take(3).map(|one| {
        let name = &engine.names.champions[one.champion].name;
        format!("{name} {}/{}", one.copies, one.of)
    });
    let taken: Vec<String> = taken.collect();
    if !taken.is_empty() {
        wrap(lines, &format!("Zajęte: {}", taken.join(", ")), DIM);
    }
}

/// What was read, as it is.
fn readings(engine: &Engine, lines: &mut Lines) {
    let shop = engine.shop_names();
    if !shop.is_empty() {
        wrap(lines, &format!("Sklep: {}", shop.join(", ")), DIM);
    }
    let Some(own) = &engine.live.own else { return };
    lines.push(("Plansza z ostatniej walki:".to_owned(), DIM));
    for unit in &own.units {
        let items = unit.items.iter().map(|item| engine.names.item(item));
        let items: Vec<String> = items.collect();
        let stars = "\u{2605}".repeat(unit.stars.into());
        let name = engine.names.champion(&unit.id);
        lines.push((format!("{name} {stars}  {}", items.join(", ")), DIM));
    }
}

/// Splits a long text between words.
fn wrap(lines: &mut Lines, text: &str, color: COLORREF) {
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > LETTERS {
            lines.push((std::mem::take(&mut line), color));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line += word;
    }
    lines.push((line, color));
}

/// The text of the window.
fn lines(engine: &Engine) -> Lines {
    if let Some((title, texts)) = engine.page() {
        let mut lines = vec![(title, BRIGHT)];
        for text in texts {
            match text.strip_prefix("# ") {
                Some(heading) => wrap(&mut lines, heading, GOLDEN),
                None => wrap(&mut lines, &text, NORMAL),
            }
        }
        return lines;
    }
    let live = &engine.live;
    let mut lines = Vec::new();
    let mode = live.queue.map(mode).unwrap_or_default();
    lines.push(match (live.open, live.playing) {
        (false, _) => ("Czekam na TFT".to_owned(), DIM),
        (true, false) => ("TFT włączone, poza meczem".to_owned(), DIM),
        (true, true) if mode.is_empty() => ("Mecz trwa".to_owned(), DIM),
        (true, true) => (mode, DIM),
    });
    if live.playing {
        let known = |value: Option<String>| value.unwrap_or_else(|| "?".into());
        let mut round = format!("Runda {}", known(live.round.map(|round| round.to_string())));
        if let Some(phase) = live.phase {
            round += &format!(" - {}", phase_name(phase));
        }
        lines.push((round, BRIGHT));
        let level = known(live.level.map(|level| level.to_string()));
        let need = live
            .level
            .and_then(|level| engine.names.xp.get(usize::from(level) - 1));
        let xp = match (live.xp, need) {
            (Some(have), Some(need)) => format!(" ({have}/{need})"),
            _ => String::new(),
        };
        let gold = known(live.gold.map(|gold| gold.to_string()));
        let hp = known(live.own.as_ref().map(|own| own.hp.to_string()));
        lines.push((
            format!("Złoto {gold}   Poziom {level}{xp}   HP {hp}"),
            GOLDEN,
        ));
        advice(engine, &mut lines);
        rivals(engine, &mut lines);
        if engine.settings.readings {
            readings(engine, &mut lines);
        }
    }
    if let Some(problem) = &engine.problem {
        lines.push((problem.clone(), GOLDEN));
    }
    if !engine.cost.is_empty() {
        lines.push((engine.cost.clone(), DIM));
    }
    lines
}

/// Draws one line, cut with "..." when it is too long.
unsafe fn draw(target: HDC, text: &str, x: i32, y: i32, room: i32) {
    let mut letters: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    let mut cut = false;
    loop {
        let _ = unsafe { GetTextExtentPoint32W(target, &letters, &mut size) };
        if size.cx <= room || letters.len() < 5 {
            break;
        }
        letters.truncate(letters.len() - if cut { 4 } else { 1 });
        letters.extend("...".encode_utf16());
        cut = true;
    }
    let _ = unsafe { TextOutW(target, x, y, &letters) };
}

unsafe fn paint(window: HWND, app: &App) {
    let mut info = PAINTSTRUCT::default();
    let mut area = RECT::default();
    // SAFETY: called for WM_PAINT; every object is released again below.
    unsafe {
        let screen = BeginPaint(window, &mut info);
        let _ = GetClientRect(window, &mut area);
        // Drawn aside first, so that nothing flickers.
        let target = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, area.right, area.bottom);
        let old_bitmap = SelectObject(target, bitmap.into());
        let old_font = SelectObject(target, app.font.into());
        let back = CreateSolidBrush(BACK);
        FillRect(target, &area, back);
        SetBkMode(target, TRANSPARENT);
        let margin = app.scaled(MARGIN);
        let (rows, width) = (app.rows(), app.scaled(WIDTH));
        for (at, (text, color)) in app.lines.iter().enumerate() {
            SetTextColor(target, *color);
            let (column, row) = (at / rows, at % rows);
            let last = column + 1 == app.columns() && row == 0;
            let close = if last { app.scaled(2 * BUTTON) } else { 0 };
            let (x, y) = (width * column as i32, app.scaled(LINE) * row as i32);
            let room = width - 2 * margin - close;
            draw(target, text, x + margin, y + margin, room);
        }
        SetTextColor(target, DIM);
        for (place, sign) in ["\u{00d7}", "\u{2261}"].into_iter().enumerate() {
            let left = area.right - app.scaled(18 + BUTTON * place as i32);
            draw(target, sign, left, app.scaled(5), app.scaled(18));
        }
        let _ = BitBlt(
            screen,
            0,
            0,
            area.right,
            area.bottom,
            Some(target),
            0,
            0,
            SRCCOPY,
        );
        SelectObject(target, old_font);
        SelectObject(target, old_bitmap);
        let _ = DeleteObject(back.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(target);
        let _ = EndPaint(window, &info);
    }
}

#[derive(PartialEq)]
enum Button {
    Close,
    Menu,
}

/// The button at a point given in coordinates of the screen or of the window.
fn button(window: HWND, lparam: LPARAM, on_screen: bool) -> Option<Button> {
    let mut point = POINT {
        x: i32::from(lparam.0 as i16),
        y: i32::from((lparam.0 >> 16) as i16),
    };
    let mut area = RECT::default();
    // SAFETY: both structs outlive the calls.
    unsafe {
        if on_screen {
            let _ = ScreenToClient(window, &mut point);
        }
        let _ = GetClientRect(window, &mut area);
    }
    let size = with_app(|app| app.scaled(BUTTON)).unwrap_or(BUTTON);
    if point.y > size {
        return None;
    }
    match (area.right - point.x) / size {
        0 => Some(Button::Close),
        1 => Some(Button::Menu),
        _ => None,
    }
}

// ---------------------------------------------------------------------- menu

// What the lines of the menu stand for. Comps and champions count from theirs.
const NO_COMP: usize = 1;
const PLAN: usize = 2;
const ADVICE: usize = 3;
const RIVALS: usize = 4;
const READINGS: usize = 5;
const AUGMENTS: usize = 6;
const SHOTS: usize = 7;
const HIDE: usize = 8;
const COPY: usize = 9;
const COMP_PAGE: usize = 10;
const HISTORY: usize = 11;
const SHEETS: usize = 100;
const COMPS: usize = 1000;
const CHAMPIONS: usize = 5000;

/// A menu of Windows: nothing to draw, and it costs nothing while it is closed.
struct Menu(HMENU);

impl Menu {
    fn new() -> Result<Self> {
        // SAFETY: a plain call.
        unsafe { CreatePopupMenu() }.map(Self)
    }

    fn line(&self, id: usize, text: &str, checked: bool) {
        let flags = if checked {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        // An & would underline the next letter.
        let text = HSTRING::from(text.replace('&', "&&"));
        // SAFETY: Windows copies the text.
        let _ = unsafe { AppendMenuW(self.0, flags, id, &text) };
    }

    fn title(&self, text: &str) {
        // SAFETY: Windows copies the text.
        let _ = unsafe { AppendMenuW(self.0, MF_STRING | MF_GRAYED, 0, &HSTRING::from(text)) };
    }

    fn separator(&self) {
        // SAFETY: a plain call.
        let _ = unsafe { AppendMenuW(self.0, MF_SEPARATOR, 0, PCWSTR::null()) };
    }

    /// The other menu goes away together with this one.
    fn inside(&self, text: &str, other: Self) {
        // SAFETY: Windows copies the text and owns the other menu from now on.
        let _ = unsafe { AppendMenuW(self.0, MF_POPUP, other.0.0 as usize, &HSTRING::from(text)) };
    }
}

fn build_menu(engine: &Engine, has_key: bool) -> Result<Menu> {
    let (menu, comps, champions) = (Menu::new()?, Menu::new()?, Menu::new()?);
    let pages = Menu::new()?;
    let settings = &engine.settings;
    comps.line(NO_COMP, "Bez kompozycji", settings.comp.is_none());
    if !engine.view.fits.is_empty() {
        comps.separator();
        comps.title("Pasuje teraz");
        for fit in &engine.view.fits {
            let comp = &engine.guide.comps[fit.comp];
            let text = format!("{}  {} ({} z {})", comp.tier, comp.name, fit.have, fit.of);
            let checked = settings.comp.as_deref() == Some(&comp.key());
            comps.line(COMPS + fit.comp, &text, checked);
        }
    }
    for source in [OWN, ACADEMY] {
        let list = engine.guide.comps.iter().enumerate();
        let mut list = list.filter(|(_, comp)| comp.source == source).peekable();
        if list.peek().is_some() {
            comps.separator();
            comps.title(source);
        }
        for (at, comp) in list {
            let checked = settings.comp.as_deref() == Some(&comp.key());
            comps.line(
                COMPS + at,
                &format!("{}  {}", comp.tier, comp.name),
                checked,
            );
        }
    }
    let locked = engine.names.champions.iter().enumerate();
    let mut locked: Vec<_> = locked.filter(|(_, one)| one.unlock.is_some()).collect();
    locked.sort_by(|(_, a), (_, b)| (a.cost, &a.name).cmp(&(b.cost, &b.name)));
    for (at, one) in locked {
        // Akali comes in two versions.
        let traits: Vec<&str> = one
            .traits
            .iter()
            .map(|t| engine.names.trait_name(t))
            .collect();
        let text = format!("{} zł  {} ({})", one.cost, one.name, traits.join(", "));
        champions.line(CHAMPIONS + at, &text, settings.asked.contains(&one.id));
    }
    menu.inside("Kompozycja", comps);
    menu.inside("Jak odblokować", champions);
    let open = |page| engine.page == Some(page);
    if engine.comp().is_some() {
        pages.line(COMP_PAGE, "Poradnik kompozycji", open(Page::Comp));
    }
    pages.line(HISTORY, "Historia meczu", open(Page::History));
    pages.separator();
    for (at, sheet) in engine.guide.sheets.iter().enumerate() {
        pages.line(SHEETS + at, &sheet.title, open(Page::Sheet(at)));
    }
    menu.inside("Ściąga", pages);
    if engine.comp().is_some() {
        menu.line(COPY, "Skopiuj kod do Team Plannera", false);
    }
    menu.separator();
    menu.line(PLAN, "Plan na planszy", settings.plan);
    menu.line(ADVICE, "Podpowiedzi", settings.advice);
    menu.line(AUGMENTS, "Oceny augmentów", settings.augments);
    menu.line(RIVALS, "Rywale i szansa", settings.rivals);
    menu.line(READINGS, "Odczyty (do testów)", settings.readings);
    menu.separator();
    if has_key {
        menu.line(HIDE, "Ukryj wszystko (F8 pokazuje i ukrywa)", false);
    } else {
        menu.title("F8 jest zajęte przez inny program");
    }
    menu.line(
        SHOTS,
        "Widoczne na zrzutach (nie czyta wtedy pod sobą)",
        settings.shots,
    );
    Ok(menu)
}

fn choose(window: HWND, engine: &mut Engine, line: usize) {
    let page = match line {
        COMP_PAGE => Some(Page::Comp),
        HISTORY => Some(Page::History),
        SHEETS..COMPS => Some(Page::Sheet(line - SHEETS)),
        _ => None,
    };
    if page.is_some() {
        // The same line once more closes the page.
        engine.page = page.filter(|page| engine.page != Some(*page));
        return;
    }
    let before = engine.settings.comp.clone();
    let comp = line
        .checked_sub(COMPS)
        .and_then(|at| engine.guide.comps.get(at));
    let comp = comp.map(|comp| comp.key());
    let champion = line.checked_sub(CHAMPIONS);
    let champion = champion.and_then(|at| Some(engine.names.champions.get(at)?.id.clone()));
    engine.change(|settings| match line {
        NO_COMP => settings.comp = None,
        PLAN => settings.plan ^= true,
        ADVICE => settings.advice ^= true,
        RIVALS => settings.rivals ^= true,
        READINGS => settings.readings ^= true,
        AUGMENTS => settings.augments ^= true,
        SHOTS => settings.shots ^= true,
        COPY => {}
        CHAMPIONS.. => {
            let Some(id) = champion else { return };
            let known = settings.asked.len();
            settings.asked.retain(|asked| *asked != id);
            if settings.asked.len() == known {
                settings.asked.push(id);
            }
        }
        _ => settings.comp = comp.or(settings.comp.take()),
    });
    // The game's own planner wants to know a new comp as well.
    let new = engine.settings.comp != before && engine.comp().is_some();
    if line == COPY || new {
        engine.copy_comp(window);
    }
}

/// Hides everything, or brings it back.
fn hide_or_show(window: HWND) {
    let hidden = with_app(|app| {
        app.engine.hidden ^= true;
        app.engine.hidden
    });
    let Some(hidden) = hidden else { return };
    let show = if hidden { SW_HIDE } else { SW_SHOWNOACTIVATE };
    // SAFETY: the window belongs to this thread and the app is not borrowed.
    let _ = unsafe { ShowWindow(window, show) };
    refresh(window);
}

/// Closes the open page, or the program when there is none.
fn close(window: HWND) {
    let page = with_app(|app| app.engine.page.take());
    if page.flatten().is_some() {
        refresh(window);
    } else {
        // SAFETY: the window belongs to this thread.
        let _ = unsafe { DestroyWindow(window) };
    }
}

fn open_menu(window: HWND) {
    let menu = with_app(|app| {
        let menu = build_menu(&app.engine, app.has_key);
        app.in_menu = menu.is_ok();
        menu
    });
    let Some(Ok(menu)) = menu else { return };
    let mut point = POINT::default();
    // SAFETY: the app is not borrowed, because the menu runs its own message
    // loop. The window has to be in front, or a click elsewhere would not close
    // the menu; the game gets its place back.
    let line = unsafe {
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY;
        let line = TrackPopupMenu(menu.0, flags, point.x, point.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu.0);
        // Unless another window was clicked in the meantime.
        if let Some(game) = game_window().filter(|_| GetForegroundWindow() == window) {
            let _ = SetForegroundWindow(game);
        }
        line.0 as usize
    };
    with_app(|app| app.in_menu = false);
    if line == HIDE {
        hide_or_show(window);
    } else if line > 0 {
        with_app(|app| choose(window, &mut app.engine, line));
        refresh(window);
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER => tick(window),
        WM_PAINT => {
            // SAFETY: Windows asks this window to paint itself.
            if with_app(|app| unsafe { paint(window, app) }).is_none() {
                return unsafe { DefWindowProcW(window, message, wparam, lparam) };
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        // The whole window can be dragged, apart from the buttons.
        WM_NCHITTEST => {
            let hit = match button(window, lparam, true) {
                Some(_) => HTCLIENT,
                None => HTCAPTION,
            };
            return LRESULT(hit as isize);
        }
        WM_LBUTTONUP => match button(window, lparam, false) {
            Some(Button::Close) => close(window),
            Some(Button::Menu) => open_menu(window),
            None => {}
        },
        WM_NCRBUTTONUP | WM_RBUTTONUP => open_menu(window),
        WM_HOTKEY => hide_or_show(window),
        WM_EXITSIZEMOVE => {
            let mut area = RECT::default();
            // SAFETY: `area` outlives the call.
            let _ = unsafe { GetWindowRect(window, &mut area) };
            let place = Some([area.left, area.top]);
            with_app(|app| app.engine.change(|settings| settings.place = place));
        }
        WM_DESTROY => {
            with_app(|app| app.engine.save_report());
            // SAFETY: only ends the message loop.
            unsafe { PostQuitMessage(0) };
        }
        // SAFETY: everything else is handled by Windows.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_split_between_words() {
        let mut lines = Lines::new();
        wrap(&mut lines, "krótki", DIM);
        let long = "4 rerolle przed karuzelą w etapie 2, a potem jeszcze trochę czekania";
        wrap(&mut lines, long, DIM);
        let texts: Vec<&str> = lines.iter().map(|(text, _)| &**text).collect();
        assert_eq!(texts[0], "krótki");
        assert_eq!(texts[1..].join(" "), long);
        assert!(texts.len() == 3 && texts.iter().all(|text| text.chars().count() <= LETTERS));
    }
}
