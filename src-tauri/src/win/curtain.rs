//! The start-up screen. It goes up before anything else loads, so signing in
//! leads to Orchard instead of a glimpse of the Windows desktop.

use super::{raw, wide};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::*};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static READY: AtomicBool = AtomicBool::new(false);
static FRAME: AtomicU32 = AtomicU32::new(0);
static ALPHA: AtomicU32 = AtomicU32::new(255);

const TICK: u32 = 16;
/// However loading goes, never keep someone from their computer longer than this.
const LONGEST: u32 = 8000 / TICK;
/// Long enough to look deliberate when everything loads at once.
const SHORTEST: u32 = 700 / TICK;
const LOGO: &[u8] = include_bytes!("../../icons/128x128@2x.png");

pub fn raise() {
    std::thread::spawn(|| unsafe {
        // Must match what the rest of the app asks for later.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance: HINSTANCE = GetModuleHandleW(None).map(Into::into).unwrap_or_default();
        let class = wide("OrchardCurtain");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: instance, lpszClassName: class.ptr(), ..Default::default() });
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let Ok(window) = CreateWindowExW(ex, class.ptr(), None, WS_POPUP, x, y, w, h, None, None, Some(instance), None) else { return };
        WINDOW.store(raw(window), SeqCst);
        let _ = SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA);
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let _ = UpdateWindow(window);
        SetTimer(Some(window), 1, TICK, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

/// Call once the dock and menu bar are on screen.
pub fn lift() {
    READY.store(true, SeqCst);
}

#[cfg(test)]
pub fn is_up() -> bool {
    let w = WINDOW.load(SeqCst);
    w != 0 && unsafe { IsWindowVisible(super::hwnd(w)) }.as_bool()
}

unsafe extern "system" fn on_message(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let frame = FRAME.fetch_add(1, SeqCst);
            if (READY.load(SeqCst) && frame > SHORTEST) || frame > LONGEST {
                let alpha = ALPHA.load(SeqCst).saturating_sub(12);
                ALPHA.store(alpha, SeqCst);
                let _ = SetLayeredWindowAttributes(w, COLORREF(0), alpha as u8, LWA_ALPHA);
                if alpha == 0 {
                    let _ = DestroyWindow(w);
                }
            } else {
                if frame % 6 == 0 {
                    // Our own windows are topmost as well, and arrive after this one.
                    let _ = SetWindowPos(w, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                let bar = bar_rect(w);
                let _ = InvalidateRect(Some(w), Some(&bar), false);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            paint(w);
            LRESULT(0)
        }
        WM_DESTROY => {
            WINDOW.store(0, SeqCst);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(w, msg, wp, lp),
    }
}

/// Middle of the main screen, in this window's own coordinates.
unsafe fn middle(w: HWND) -> (i32, i32, f32) {
    let mut p = POINT { x: GetSystemMetrics(SM_CXSCREEN) / 2, y: GetSystemMetrics(SM_CYSCREEN) / 2 };
    let _ = ScreenToClient(w, &mut p);
    (p.x, p.y, GetDpiForSystem().max(96) as f32 / 96.0)
}

unsafe fn bar_rect(w: HWND) -> RECT {
    let (x, y, scale) = middle(w);
    let px = |v: f32| (v * scale).round() as i32;
    RECT { left: x - px(100.0), top: y + px(118.0), right: x + px(100.0), bottom: y + px(123.0) }
}

/// Fills quickly, then slows down as it nears the end, and jumps there when done.
fn progress() -> f32 {
    if READY.load(SeqCst) {
        return 1.0;
    }
    1.0 - (-(FRAME.load(SeqCst) as f32) * TICK as f32 / 1400.0).exp()
}

unsafe fn paint(w: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(w, &mut ps);
    let fill = |r: &RECT, c: u32| {
        let brush = CreateSolidBrush(COLORREF(c));
        FillRect(dc, r, brush);
        let _ = DeleteObject(brush.into());
    };
    let bar = bar_rect(w);
    let whole = ps.rcPaint.right - ps.rcPaint.left > bar.right - bar.left;
    if whole {
        fill(&ps.rcPaint, 0);
        draw_logo(dc, w);
    }
    let done = bar.left + ((bar.right - bar.left) as f32 * progress()) as i32;
    fill(&RECT { right: done, ..bar }, 0x00f2_f2f2);
    fill(&RECT { left: done, ..bar }, 0x0036_3636);
    let _ = EndPaint(w, &ps);
}

unsafe fn draw_logo(dc: HDC, w: HWND) {
    let Ok(img) = image::load_from_memory(LOGO) else { return };
    let (x, y, scale) = middle(w);
    let side = (112.0 * scale).round() as u32;
    let img = img.resize_exact(side, side, image::imageops::FilterType::Lanczos3).to_rgba8();
    // Already on black, so blending is just darkening by the transparency.
    let px: Vec<u8> = img.pixels().flat_map(|p| [2, 1, 0].map(|i| (p[i] as u32 * p[3] as u32 / 255) as u8).into_iter().chain([255])).collect();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side as i32,
            biHeight: -(side as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let (n, half) = (side as i32, side as i32 / 2);
    StretchDIBits(dc, x - half, y - half - (30.0 * scale) as i32, n, n, 0, 0, n, n, Some(px.as_ptr() as *const _), &info, DIB_RGB_COLORS, SRCCOPY);
}
