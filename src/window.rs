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
            OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, ScreenToClient, SelectObject, SetBkMode,
            SetTextColor, TRANSPARENT, TextOutW,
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
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
                GetMessageW, GetWindowRect, HTCAPTION, HTCLIENT, HWND_TOPMOST, IDC_ARROW,
                LWA_ALPHA, LoadCursorW, MB_ICONERROR, MSG, MessageBoxW, PostQuitMessage,
                RegisterClassW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
                SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, TranslateMessage,
                WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP, WM_NCHITTEST, WM_PAINT, WM_TIMER,
                WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
                WS_POPUP,
            },
        },
    },
    core::{HSTRING, PCWSTR, Result, w},
};

use crate::live::{Engine, PLAYING_MS, WAITING_MS, mode, phase_name};

const TITLE: PCWSTR = w!("TFT Live Overlay");
const TIMER: usize = 1;

// Sizes at 100% scaling.
const WIDTH: i32 = 330;
const LINE: i32 = 21;
const MARGIN: i32 = 10;
const CLOSE: i32 = 26;

const BACK: COLORREF = rgb(0x12, 0x16, 0x1f);
const BRIGHT: COLORREF = rgb(0xf0, 0xf2, 0xf5);
const NORMAL: COLORREF = rgb(0xc3, 0xc9, 0xd4);
const DIM: COLORREF = rgb(0x84, 0x8d, 0x9c);
const GOLDEN: COLORREF = rgb(0xf2, 0xc1, 0x4e);

const fn rgb(r: u32, g: u32, b: u32) -> COLORREF {
    COLORREF(r | (g << 8) | (b << 16))
}

struct App {
    engine: Engine,
    lines: Vec<(String, COLORREF)>,
    font: HFONT,
    dpi: i32,
    timer_ms: u32,
}

impl App {
    fn scaled(&self, size: i32) -> i32 {
        size * self.dpi / 96
    }

    fn height(&self) -> i32 {
        self.scaled(2 * MARGIN + LINE * self.lines.len() as i32)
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
        };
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
    // Now, not when the process ends: by then Windows has stopped the threads
    // of the text recognition and letting go of it would wait forever.
    drop(APP.take());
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
        let changed = app.engine.tick(&place);
        let first = app.timer_ms == 0;
        let wanted = if app.engine.live.playing {
            PLAYING_MS
        } else {
            WAITING_MS
        };
        let timer = (app.timer_ms != wanted).then_some(wanted);
        app.timer_ms = wanted;
        if changed || first {
            app.lines = lines(&app.engine);
        }
        let size = (changed || first).then(|| (app.scaled(WIDTH), app.height()));
        (timer, size)
    });
    let Some((timer, size)) = update else { return };
    // SAFETY: the window belongs to this thread. The app is not borrowed any
    // more, because these calls may come back to the window procedure.
    unsafe {
        if let Some(milliseconds) = timer {
            SetTimer(Some(window), TIMER, milliseconds, None);
        }
        if let Some((width, height)) = size {
            let flags = SWP_NOMOVE | SWP_NOACTIVATE;
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, width, height, flags);
            let _ = InvalidateRect(Some(window), None, false);
        }
    }
}

/// The text of the window.
fn lines(engine: &Engine) -> Vec<(String, COLORREF)> {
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
        let shop = engine.shop_names();
        if !shop.is_empty() {
            lines.push((format!("Sklep: {}", shop.join(", ")), NORMAL));
        }
        if let Some(own) = &live.own {
            lines.push(("Plansza z ostatniej walki:".to_owned(), DIM));
            for unit in &own.units {
                let items: Vec<String> = unit
                    .items
                    .iter()
                    .map(|item| engine.names.item(item))
                    .collect();
                let stars = "\u{2605}".repeat(unit.stars.into());
                let name = engine.names.champion(&unit.id);
                lines.push((format!("{name} {stars}  {}", items.join(", ")), NORMAL));
            }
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
        for (row, (text, color)) in app.lines.iter().enumerate() {
            SetTextColor(target, *color);
            let close = if row == 0 { app.scaled(CLOSE) } else { 0 };
            let room = area.right - 2 * margin - close;
            draw(
                target,
                text,
                margin,
                margin + app.scaled(LINE) * row as i32,
                room,
            );
        }
        SetTextColor(target, DIM);
        draw(
            target,
            "\u{00d7}",
            area.right - app.scaled(18),
            app.scaled(5),
            app.scaled(18),
        );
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

/// Whether a point given in screen coordinates is on the cross.
fn on_close(window: HWND, lparam: LPARAM, on_screen: bool) -> bool {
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
    let size = with_app(|app| app.scaled(CLOSE)).unwrap_or(CLOSE);
    point.x >= area.right - size && point.y <= size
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
        // The whole window can be dragged, apart from the cross.
        WM_NCHITTEST => {
            let hit = if on_close(window, lparam, true) {
                HTCLIENT
            } else {
                HTCAPTION
            };
            return LRESULT(hit as isize);
        }
        WM_LBUTTONUP if on_close(window, lparam, false) => {
            // SAFETY: the window belongs to this thread.
            let _ = unsafe { DestroyWindow(window) };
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
