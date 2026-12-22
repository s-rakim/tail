//! Red, yellow and green buttons laid over the front window's own controls.

use super::{hwnd, raw, tracker, wide};
use crate::shared;
use orchard_core::{color::Rgb, lights::*};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Default)]
struct Overlay {
    window: isize,
    target: isize,
    place: RECT,
    scale: f32,
    patch: Option<Rgb>,
    hover: bool,
    pressed: Option<Button>,
    drawn: Option<(i32, i32, Rgb, bool, Option<Button>)>,
}

thread_local! {
    static OVERLAY: RefCell<Overlay> = RefCell::default();
}

/// Browsers draw their own caption buttons in the standard spot, so Windows
/// can't tell us where they are. Other custom title bars are left alone.
const STANDARD_SPOT: [&str; 6] = ["chrome.exe", "msedge.exe", "brave.exe", "vivaldi.exe", "code.exe", "cursor.exe"];

pub unsafe fn create() {
    let instance: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
    let class = wide("OrchardLights");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: instance,
        lpszClassName: class.ptr(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    });
    let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    if let Ok(w) = CreateWindowExW(ex, class.ptr(), None, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None) {
        OVERLAY.with_borrow_mut(|o| o.window = raw(w));
    }
}

/// Window rectangle with and without its invisible resize border.
pub fn frame(h: HWND) -> (RECT, RECT) {
    let (mut outer, mut inner) = (RECT::default(), RECT::default());
    unsafe {
        let _ = GetWindowRect(h, &mut outer);
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut inner as *mut _ as *mut _, size).is_err() {
            inner = outer;
        }
    }
    (outer, inner)
}

/// Where the front window keeps its buttons, in screen pixels.
fn buttons(h: HWND, scale: f32) -> Option<RECT> {
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32);
        let wanted = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || !style.contains(wanted) {
            return None;
        }
        let (outer, inner) = frame(h);
        let mut b = RECT::default();
        let size = size_of::<RECT>() as u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CAPTION_BUTTON_BOUNDS, &mut b as *mut _ as *mut _, size);
        let (min_w, std_w, std_h) = ((100.0 * scale) as i32, (138.0 * scale) as i32, (32.0 * scale) as i32);
        if b.right - b.left >= min_w && b.bottom - b.top >= std_h / 2 {
            b = RECT { left: outer.left + b.left, top: outer.top + b.top, right: outer.left + b.right, bottom: outer.top + b.bottom };
        } else if tracker::exe_name(h).is_some_and(|n| STANDARD_SPOT.contains(&n.as_str())) {
            b = RECT { left: inner.right - std_w, top: inner.top, right: inner.right, bottom: inner.top + std_h };
        } else {
            return None;
        }
        // Maximised windows hang a few pixels off the screen.
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() && IsZoomed(h).as_bool() {
            b.top = b.top.max(m.rcWork.top);
            b.right = b.right.min(m.rcWork.right);
        } else {
            // Leave the window's own one-pixel outline showing.
            b.top = b.top.max(inner.top + 1);
            b.right = b.right.min(inner.right - 1);
        }
        (b.right - b.left >= min_w && b.bottom - b.top >= std_h / 2).then_some(b)
    }
}

/// The most common color in a thin column just left of the buttons.
unsafe fn sample(b: &RECT, scale: f32) -> Option<Rgb> {
    let dc = GetDC(None);
    let x = b.left - (5.0 * scale) as i32;
    let mut seen: Vec<(COLORREF, u32)> = vec![];
    let step = ((b.bottom - b.top) / 9).max(1);
    for y in (b.top + 2..b.bottom - 2).step_by(step as usize) {
        let c = GetPixel(dc, x, y);
        if c.0 != u32::MAX {
            match seen.iter_mut().find(|s| s.0 == c) {
                Some(s) => s.1 += 1,
                None => seen.push((c, 1)),
            }
        }
    }
    ReleaseDC(None, dc);
    let c = seen.into_iter().max_by_key(|s| s.1)?.0 .0;
    Some(Rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8))
}

pub fn sync(resample: bool) {
    let on = shared().settings.lock().unwrap().traffic_lights;
    let target = tracker::front();
    // One of our menus being open doesn't take the app's buttons away.
    let active = unsafe { GetForegroundWindow() };
    let ours = active == target || tracker::pid(active) == std::process::id();
    OVERLAY.with_borrow_mut(|o| unsafe {
        let window = hwnd(o.window);
        let scale = (GetDpiForWindow(target).max(96)) as f32 / 96.0;
        let place = (on && ours && !tracker::is_fullscreen()).then(|| buttons(target, scale)).flatten();
        let Some(place) = place else {
            let _ = ShowWindow(window, SW_HIDE);
            o.target = 0;
            o.drawn = None;
            return;
        };
        let new_target = o.target != raw(target);
        o.target = raw(target);
        o.scale = scale;
        if new_target || resample {
            o.patch = sample(&place, scale).or(o.patch);
        }
        o.place = place;
        draw(o);
        // Sit directly above the target, below anything already covering it.
        let above = GetWindow(target, GW_HWNDPREV).ok().filter(|p| !p.is_invalid());
        if above != Some(window) {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(window, Some(above.unwrap_or(HWND_TOP)), 0, 0, 0, 0, flags);
        } else if !IsWindowVisible(window).as_bool() {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
    });
}

unsafe fn draw(o: &mut Overlay) {
    let (w, h) = (o.place.right - o.place.left, o.place.bottom - o.place.top);
    let patch = o.patch.unwrap_or(Rgb(243, 243, 243));
    let look = (w, h, patch, o.hover, o.pressed);
    let at = POINT { x: o.place.left, y: o.place.top };
    let window = hwnd(o.window);
    if o.drawn == Some(look) {
        let _ = SetWindowPos(window, None, at.x, at.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        return;
    }
    let px = render(w as usize, h as usize, o.scale, patch, o.hover, o.pressed);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(Some(screen));
    let mut bits = std::ptr::null_mut();
    if let Ok(bmp) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u8, px.len());
        let old = SelectObject(dc, bmp.into());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let size = SIZE { cx: w, cy: h };
        let origin = POINT::default();
        let done = UpdateLayeredWindow(window, Some(screen), Some(&at), Some(&size), Some(dc), Some(&origin), COLORREF(0), Some(&blend), ULW_ALPHA);
        o.drawn = done.is_ok().then_some(look);
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
    }
    let _ = DeleteDC(dc);
    ReleaseDC(None, screen);
}

unsafe extern "system" fn on_message(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let point = || ((lp.0 & 0xffff) as i16 as f32, (lp.0 >> 16 & 0xffff) as i16 as f32);
    let under = |o: &Overlay| {
        let (x, y) = point();
        let r = &o.place;
        hit(x + 0.5, y + 0.5, (r.right - r.left) as usize, (r.bottom - r.top) as usize, o.scale)
    };
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => OVERLAY.with_borrow_mut(|o| {
            let over = under(o).is_some();
            if over != o.hover {
                o.hover = over;
                draw(o);
            }
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: w, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut track);
        }),
        WM_MOUSELEAVE => OVERLAY.with_borrow_mut(|o| {
            o.hover = false;
            draw(o);
        }),
        WM_LBUTTONDOWN => {
            let (button, target) = OVERLAY.with_borrow_mut(|o| {
                o.pressed = under(o);
                draw(o);
                (o.pressed, o.target)
            });
            if button.is_some() {
                SetCapture(w);
            } else {
                // Between the lights it's still a title bar: let it drag.
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let at = LPARAM((p.y as isize) << 16 | (p.x as isize & 0xffff));
                let _ = PostMessageW(Some(hwnd(target)), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), at);
            }
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            let (button, target) = OVERLAY.with_borrow_mut(|o| {
                let button = o.pressed.take().filter(|b| under(o) == Some(*b));
                draw(o);
                (button, hwnd(o.target))
            });
            match button {
                Some(Button::Close) => tracker::close(target),
                Some(Button::Minimize) => tracker::minimize(target),
                Some(Button::Zoom) => tracker::toggle_zoom(target),
                None => {}
            }
        }
        _ => return DefWindowProcW(w, msg, wp, lp),
    }
    LRESULT(0)
}
