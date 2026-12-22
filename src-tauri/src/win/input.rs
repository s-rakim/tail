//! Keyboard shortcuts, volume keys, hot corners, and letting clicks through
//! the empty parts of our windows.

use super::{audio, tracker};
use crate::{shared, views};
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub static VOLUME_KEYS: AtomicBool = AtomicBool::new(false);
pub static SPOTLIGHT_KEY: AtomicBool = AtomicBool::new(false);
pub static MAC_KEYS: AtomicBool = AtomicBool::new(false);

/// A key code no app listens for. Sent so a lone Alt press doesn't open menus.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } } }
}

fn send(keys: &[INPUT]) {
    unsafe { SendInput(keys, size_of::<INPUT>() as i32) };
}

/// Presses keys together, then lets go in reverse. Names like "ctrl+shift+t".
pub fn chord(keys: &str) {
    let codes = codes(keys);
    let mut all: Vec<INPUT> = codes.iter().map(|k| key(*k, false)).collect();
    all.extend(codes.iter().rev().map(|k| key(*k, true)));
    send(&all);
}

pub fn codes(keys: &str) -> Vec<VIRTUAL_KEY> {
    keys.split('+').filter_map(code).collect()
}

fn code(name: &str) -> Option<VIRTUAL_KEY> {
    Some(match name {
        "ctrl" => VK_CONTROL,
        "alt" => VK_MENU,
        "shift" => VK_SHIFT,
        "win" => VK_LWIN,
        "tab" => VK_TAB,
        "delete" => VK_DELETE,
        "plus" => VK_OEM_PLUS,
        "minus" => VK_OEM_MINUS,
        "f1" => VK_F1,
        "f11" => VK_F11,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        n if n.len() == 1 => VIRTUAL_KEY(n.as_bytes()[0].to_ascii_uppercase() as u16),
        _ => return None,
    })
}

fn down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) < 0 }
}

unsafe extern "system" fn on_key(n: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if n == HC_ACTION as i32 {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        let press = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if !k.flags.contains(LLKHF_INJECTED) && handle(VIRTUAL_KEY(k.vkCode as u16), press, k.flags.contains(LLKHF_ALTDOWN)) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, n, wp, lp)
}

/// Returns true when the key was ours and Windows shouldn't see it.
fn handle(vk: VIRTUAL_KEY, press: bool, alt: bool) -> bool {
    if VOLUME_KEYS.load(Relaxed) {
        let step = match vk {
            VK_VOLUME_UP => 1,
            VK_VOLUME_DOWN => -1,
            VK_VOLUME_MUTE => 0,
            _ => 2,
        };
        if step != 2 {
            if press {
                audio::ask(audio::Ask::Key(step));
            }
            return true;
        }
    }
    // Ctrl+Alt is how many keyboards type @ and €, so leave that alone.
    if !press || !alt {
        return false;
    }
    if down(VK_CONTROL) {
        if down(VK_SHIFT) && vk.0 == b'Q' as u16 {
            crate::app().exit(0);
            return true;
        }
        return false;
    }
    if vk == VK_SPACE && SPOTLIGHT_KEY.load(Relaxed) {
        send(&[key(NOTHING, false), key(NOTHING, true)]);
        std::thread::spawn(|| views::toggle("spotlight"));
        return true;
    }
    if !MAC_KEYS.load(Relaxed) || down(VK_LWIN) || !down(VK_LMENU) {
        return false;
    }
    let letter = vk.0 as u8;
    // Terminals keep every key exactly as they've always had it.
    if tracker::is_terminal(tracker::front()) {
        return false;
    }
    match letter {
        b'Q' | b'H' | b'M' => {
            send(&[key(NOTHING, false), key(NOTHING, true)]);
            std::thread::spawn(move || {
                let front = tracker::front();
                match letter {
                    b'M' => tracker::minimize(front),
                    b'H' => for_app_of_front(tracker::minimize),
                    _ => for_app_of_front(tracker::close),
                }
            });
            true
        }
        b'A' | b'B' | b'C' | b'F' | b'I' | b'K' | b'L' | b'N' | b'O' | b'P' | b'R' | b'S' | b'T' | b'U' | b'V' | b'W' | b'X' | b'Z' => {
            // Alt has to look released while the app reads Ctrl plus the letter,
            // then held again because the finger is still on it.
            send(&[
                key(VK_LCONTROL, false),
                key(VK_LMENU, true),
                key(vk, false),
                key(vk, true),
                key(VK_LCONTROL, true),
                key(VK_LMENU, false),
                key(NOTHING, false),
                key(NOTHING, true),
            ]);
            true
        }
        _ => false,
    }
}

fn for_app_of_front(act: fn(windows::Win32::Foundation::HWND)) {
    let front = super::raw(tracker::front());
    let windows = shared().windows.lock().unwrap().clone();
    let app = windows.iter().find(|w| w.hwnd == front).map(|w| w.app.clone());
    windows.iter().filter(|w| Some(&w.app) == app.as_ref()).for_each(|w| act(super::hwnd(w.hwnd)));
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let _hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
    std::thread::spawn(watch_cursor);
}

fn watch_cursor() {
    let mut inside = [false; 2];
    let mut corner = None;
    loop {
        std::thread::sleep(Duration::from_millis(12));
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p) }.is_err() {
            continue;
        }
        let held = down(VK_LBUTTON);
        for (i, label) in views::FLOATING.into_iter().enumerate() {
            let over = views::hits(label, p.x, p.y);
            // Don't let go halfway through a drag.
            if over == inside[i] || (inside[i] && held) {
                continue;
            }
            inside[i] = over;
            views::click_through(label, !over);
            if over {
                // A mouse at rest sends the page nothing, so say it's there.
                crate::emit_to(label, "enter", views::inside(label, p.x));
            }
        }
        let here = views::corner_at(p.x, p.y);
        if here != corner {
            corner = here;
            if let Some(c) = here.filter(|_| !held && !tracker::is_fullscreen()) {
                let action = shared().settings.lock().unwrap().corners[c].clone();
                views::run_corner(&action);
            }
        }
    }
}
