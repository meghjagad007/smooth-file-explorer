//! The window: one without a frame, whose islands are drawn by the compositor and whose gaps move it.
use crate::app::{App, Cmd, Hit, Pointer};
use crate::model::Mods;
use crate::{disk, drag};
use smooth_platform::{bridge, clipboard, util};
use std::cell::RefCell;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW};
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = bridge::EXPLORER;
const TICK: usize = 1;
const CALM: usize = 2;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_NCMOUSELEAVE: u32 = 0x02A2;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Do something with the program, unless it is busy with something that led here.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}
/// The same, and then everything that follows from it.
pub fn then(h: HWND, f: impl FnOnce(&mut App)) {
    let Some((cmds, wait)) = with(|a| {
        f(a);
        a.flush();
        (std::mem::take(&mut a.cmds), a.wait.take())
    }) else {
        return;
    };
    unsafe {
        if let Some(ms) = wait {
            SetTimer(Some(h), TICK, ms, None);
        }
        SetTimer(Some(h), CALM, 8000, None);
    }
    // These may send messages back here, so nothing is borrowed any more.
    for c in cmds {
        obey(h, c);
    }
}

/// Whether no files are being changed.
pub fn idle() -> bool {
    with(|a| a.idle()).unwrap_or(true)
}

fn obey(h: HWND, c: Cmd) {
    unsafe {
        match c {
            Cmd::Minimise => _ = ShowWindow(h, SW_MINIMIZE),
            Cmd::Maximise => _ = ShowWindow(h, if IsZoomed(h).as_bool() { SW_RESTORE } else { SW_MAXIMIZE }),
            Cmd::Quit => _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)),
            Cmd::Title(t) => _ = SetWindowTextW(h, &HSTRING::from(t)),
            Cmd::Open(p) => _ = util::open(&p),
            Cmd::OpenWith(p) => {
                let p = HSTRING::from(p);
                _ = SHOpenWithDialog(Some(h), &OPENASINFO { pcszFile: PCWSTR(p.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC });
            }
            Cmd::Reveal(p) => _ = util::reveal(&p),
            Cmd::Properties(p) => _ = SHObjectProperties(Some(h), SHOP_FILEPATH, &HSTRING::from(p), None),
            Cmd::Clip(c) => _ = clipboard::write(util::id(h), &c),
            Cmd::Files(f, cut) => {
                if clipboard::write_files(util::id(h), &f, cut) {
                    then(h, |a| a.clipped(f, cut));
                }
            }
            Cmd::Drag(f, loose) => drag::start(util::id(h), &f, loose),
            Cmd::LetGo => drag::let_go(),
            Cmd::Capture(true) => _ = SetCapture(h),
            Cmd::Capture(false) => _ = ReleaseCapture(),
            Cmd::Cursor(p) => {
                let c = match p {
                    Pointer::Arrow => IDC_ARROW,
                    Pointer::Text => IDC_IBEAM,
                    Pointer::Hand => IDC_HAND,
                    Pointer::Wide => IDC_SIZEWE,
                };
                _ = LoadCursorW(None, c).map(|c| SetCursor(Some(c)));
            }
        }
    }
}

fn mods() -> Mods {
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
    Mods { ctrl: down(VK_CONTROL), shift: down(VK_SHIFT), alt: down(VK_MENU) }
}
fn point(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32)
}
fn inside(h: HWND, l: LPARAM) -> (i32, i32) {
    let (x, y) = point(l);
    let mut p = POINT { x, y };
    unsafe { _ = ScreenToClient(h, &mut p) };
    (p.x, p.y)
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            // All of the window is ours. A maximised one sticks out of the screen by its frame.
            WM_NCCALCSIZE if w.0 != 0 => {
                if IsZoomed(h).as_bool() {
                    let dpi = GetDpiForWindow(h);
                    let edge = GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    let r = &mut (*(l.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    r.left += edge;
                    r.right -= edge;
                    r.top += edge;
                    r.bottom -= edge;
                }
                return LRESULT(0);
            }
            WM_NCPAINT => return LRESULT(0),
            WM_NCACTIVATE => return DefWindowProcW(h, m, w, LPARAM(-1)),
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCHITTEST => {
                let (x, y) = inside(h, l);
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let edge = 9 * GetDpiForWindow(h) as i32 / 96;
                if !IsZoomed(h).as_bool() {
                    let side = |v: i32, end: i32| (v < edge) as u32 + 2 * (v >= end - edge) as u32;
                    let hit = match (side(x, r.right), side(y, r.bottom)) {
                        (1, 1) => HTTOPLEFT,
                        (2, 1) => HTTOPRIGHT,
                        (1, 2) => HTBOTTOMLEFT,
                        (2, 2) => HTBOTTOMRIGHT,
                        (1, _) => HTLEFT,
                        (2, _) => HTRIGHT,
                        (_, 1) => HTTOP,
                        (_, 2) => HTBOTTOM,
                        _ => HTNOWHERE,
                    };
                    if hit != HTNOWHERE {
                        return LRESULT(hit as isize);
                    }
                }
                return LRESULT(match with(|a| a.under(x, y)) {
                    Some(Hit::Caption) => HTCAPTION,
                    // Windows shows its layouts for a button that says it is this one.
                    Some(Hit::Maximise) => HTMAXBUTTON,
                    _ => HTCLIENT,
                } as isize);
            }
            WM_NCMOUSEMOVE => {
                let (x, y) = inside(h, l);
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                then(h, |a| a.moved(x, y, mods()));
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 as u32 == HTMAXBUTTON => return LRESULT(0),
            WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => {
                obey(h, Cmd::Maximise);
                return LRESULT(0);
            }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => then(h, |a| a.elsewhere()),
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                let _ = TrackMouseEvent(&mut t);
                let (x, y) = point(l);
                then(h, |a| a.moved(x, y, mods()));
                return LRESULT(0);
            }
            WM_MOUSELEAVE | WM_NCMOUSELEAVE => then(h, |a| a.left()),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (x, y) = point(l);
                then(h, |a| a.press(x, y, mods(), m == WM_LBUTTONDBLCLK));
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let (x, y) = point(l);
                then(h, |a| a.release(x, y));
                return LRESULT(0);
            }
            WM_CAPTURECHANGED => then(h, |a| a.lost()),
            WM_RBUTTONDOWN => return LRESULT(0),
            WM_RBUTTONUP => {
                let (x, y) = point(l);
                then(h, |a| a.context(x, y));
                return LRESULT(0);
            }
            WM_MBUTTONUP => {
                let (x, y) = point(l);
                then(h, |a| a.middle(x, y));
                return LRESULT(0);
            }
            WM_XBUTTONUP => {
                then(h, |a| a.travel(w.0 >> 16 & 0xffff == 1));
                return LRESULT(1);
            }
            WM_MOUSEWHEEL => {
                let (x, y) = inside(h, l);
                then(h, |a| a.wheel(x, y, (w.0 >> 16) as i16 as f32 / 120.0, mods()));
                return LRESULT(0);
            }
            WM_SETCURSOR if l.0 as u32 & 0xffff == HTCLIENT => {
                let p = with(|a| a.pointer).unwrap_or(Pointer::Arrow);
                obey(h, Cmd::Cursor(p));
                return LRESULT(1);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let mut taken = false;
                then(h, |a| taken = a.key(VIRTUAL_KEY(w.0 as u16), mods()));
                if taken {
                    // Or the letter would be typed as well.
                    let mut q = MSG::default();
                    let _ = PeekMessageW(&mut q, Some(h), WM_CHAR, WM_CHAR, PM_REMOVE);
                    let _ = PeekMessageW(&mut q, Some(h), WM_SYSCHAR, WM_SYSCHAR, PM_REMOVE);
                    return LRESULT(0);
                }
            }
            WM_CHAR => {
                then(h, |a| a.char(w.0 as u16));
                return LRESULT(0);
            }
            WM_ACTIVATE => then(h, |a| a.activated(w.0 & 0xffff != WA_INACTIVE as usize)),
            WM_SIZE if w.0 as u32 != SIZE_MINIMIZED => {
                let (x, y) = point(l);
                then(h, |a| a.resized(x, y, w.0 as u32 == SIZE_MAXIMIZED));
            }
            WM_GETMINMAXINFO => {
                let k = GetDpiForWindow(h) as i32;
                let i = &mut *(l.0 as *mut MINMAXINFO);
                i.ptMinTrackSize = POINT { x: 720 * k / 96, y: 420 * k / 96 };
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                then(h, |a| a.scaled((w.0 & 0xffff) as f32 / 96.0));
                let r = &*(l.0 as *const RECT);
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                return LRESULT(0);
            }
            WM_SETTINGCHANGE => then(h, |a| a.look(true)),
            WM_DISPLAYCHANGE => then(h, |a| a.recover()),
            WM_TIMER if w.0 == TICK => {
                let _ = KillTimer(Some(h), TICK);
                then(h, |a| a.tick());
                return LRESULT(0);
            }
            // Nothing happened for a while, and nothing will run until something does.
            WM_TIMER if w.0 == CALM => {
                let _ = KillTimer(Some(h), CALM);
                with(|a| a.calm());
                return LRESULT(0);
            }
            disk::WAKE => {
                then(h, |a| a.news());
                return LRESULT(0);
            }
            WM_QUERYENDSESSION => {
                then(h, |a| _ = a.unsaved());
                return LRESULT(1);
            }
            WM_CLOSE if with(|a| a.unsaved()) == Some(true) => {
                then(h, |_| {});
                return LRESULT(0);
            }
            // What is being copied or moved goes on without the window.
            WM_CLOSE if with(|a| a.close()) == Some(false) => {
                let _ = ShowWindow(h, SW_HIDE);
                return LRESULT(0);
            }
            WM_DESTROY => {
                drag::refuse(util::id(h));
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(h, &mut p);
                let r = p.rcNormalPosition;
                let max = p.showCmd == SW_SHOWMAXIMIZED.0 as u32 || p.flags.contains(WPF_RESTORETOMAXIMIZED);
                with(|a| a.keep([r.left, r.top, r.right, r.bottom], max));
                // All is on the disk. What Windows still has to tidy up must not keep a program alive that nobody sees.
                util::thread("end", || {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0);
                });
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ if m == bridge::changed() => {
                then(h, |a| a.look(true));
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, m, w, l)
    }
}

pub fn run(at: Option<String>) -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        smooth_compose::gfx::prepare();
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        // Animations need it for as long as the thread runs.
        let _queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
        windows::Win32::System::Ole::OleInitialize(None)?;
        let hi = GetModuleHandleW(None)?;
        let icon = LoadIconW(Some(hi.into()), PCWSTR(1 as _)).unwrap_or_default();
        let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hIcon: icon, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        if RegisterClassW(&wc) == 0 {
            return Err(Error::from_thread());
        }
        let kept = App::kept();
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, CLASS, w!("Smooth File Explorer"), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 1280, 800, None, None, Some(hi.into()), None)?;
        // The glass brings its own shadow, rim and corners.
        let set = |a: DWMWINDOWATTRIBUTE, v: u32| _ = DwmSetWindowAttribute(h, a, &v as *const _ as _, 4);
        set(DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED.0 as u32);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0 as u32);
        set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
        set(DWMWA_USE_HOSTBACKDROPBRUSH, 1);

        let scale = GetDpiForWindow(h) as f32 / 96.0;
        let app = App::new(h, scale, kept.clone(), at)?;
        APP.set(Some(app));

        let seen = kept.window.map(|[left, top, right, bottom]| RECT { left, top, right, bottom }).filter(|r| !MonitorFromRect(r, MONITOR_DEFAULTTONULL).is_invalid());
        let r = seen.unwrap_or_else(|| {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut i);
            let (a, k) = (i.rcWork, scale);
            let (w, t) = (((1320.0 * k) as i32).min(a.right - a.left), ((820.0 * k) as i32).min(a.bottom - a.top));
            let (x, y) = ((a.left + a.right - w) / 2, (a.top + a.bottom - t) / 2);
            RECT { left: x, top: y, right: x + w, bottom: y + t }
        });
        // Whoever starts this may want it to stay in the background.
        let mut s = STARTUPINFOW::default();
        GetStartupInfoW(&mut s);
        let asked = SHOW_WINDOW_CMD(s.wShowWindow as i32);
        let behind = s.dwFlags.contains(STARTF_USESHOWWINDOW) && matches!(asked, SW_SHOWNOACTIVATE | SW_SHOWMINNOACTIVE | SW_SHOWMINIMIZED);
        let show = if behind {
            asked
        } else if kept.maximised {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNORMAL
        };
        let p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: show.0 as u32, rcNormalPosition: r, ..Default::default() };
        // Files that are known already are in the first picture.
        then(h, |a| a.news());
        SetWindowPlacement(h, &p)?;
        // The new frame counts from now on.
        let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        then(h, |a| a.enter());
        drag::accept(util::id(h));

        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        APP.set(None);
        Ok(())
    }
}

pub fn failed(e: &Error) {
    unsafe { MessageBoxW(None, &HSTRING::from(format!("Smooth File Explorer cannot start.\n\n{e}")), w!("Smooth File Explorer"), MB_ICONERROR) };
}
