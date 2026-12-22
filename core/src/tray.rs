//! Reads the messages apps send the taskbar to manage their tray icons.
//!
//! The layout is the same for 32 and 64-bit apps: a signature, what to do,
//! then the app's NOTIFYICONDATA with every handle cut down to 32 bits.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Add,
    Modify,
    Delete,
    SetVersion,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub action: Action,
    pub hwnd: u32,
    pub id: u32,
    /// Fields below are only there when the app said it filled them in.
    pub callback: Option<u32>,
    pub icon: Option<u32>,
    pub tip: Option<String>,
    pub hidden: Option<bool>,
    pub guid: Option<[u8; 16]>,
    pub version: u32,
}

const SIGNATURE: u32 = 0x3475_3423;
const TIP: usize = 32;
const STATE: usize = 288;
const VERSION: usize = 808;
const GUID: usize = 944;
/// `cbSize` of the Windows 95 structure, whose tip is half as long.
const FIRST_EDITION: u32 = 152;

pub fn parse(data: &[u8]) -> Option<Notice> {
    let u32_at = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    if u32_at(0)? != SIGNATURE {
        return None;
    }
    let action = match u32_at(4)? {
        0 => Action::Add,
        1 => Action::Modify,
        2 => Action::Delete,
        4 => Action::SetVersion,
        _ => return None,
    };
    let flags = u32_at(20)?;
    let has = |bit: u32| flags & bit != 0;
    let tip = || {
        let room = if u32_at(8)? <= FIRST_EDITION { 128 } else { 256 };
        let units: Vec<u16> = data.get(TIP..TIP + room)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&units))
    };
    let hidden = || (u32_at(STATE + 4)? & 1 != 0).then_some(u32_at(STATE)? & 1 != 0);
    Some(Notice {
        action,
        hwnd: u32_at(12)?,
        id: u32_at(16)?,
        callback: has(1).then(|| u32_at(24)).flatten(),
        icon: has(2).then(|| u32_at(28)).flatten(),
        tip: has(4).then(tip).flatten(),
        hidden: has(8).then(hidden).flatten(),
        guid: has(32).then(|| data.get(GUID..GUID + 16)?.try_into().ok()).flatten(),
        version: u32_at(VERSION).unwrap_or(0),
    })
}

/// Windows' own sound, network and battery icons. The menu bar has its own.
pub fn is_built_in(guid: &[u8; 16]) -> bool {
    let first = u32::from_le_bytes([guid[0], guid[1], guid[2], guid[3]]);
    (0x7820_ae73..=0x7820_ae75).contains(&first)
}

/// What to put in a tray callback for a mouse event at a screen position.
pub fn callback(version: u32, id: u32, event: u32, x: i32, y: i32) -> (usize, isize) {
    if version >= 4 {
        let at = (x as u16 as u32) | (y as u16 as u32) << 16;
        (at as usize, (event & 0xffff | id << 16) as isize)
    } else {
        (id as usize, event as isize)
    }
}

/// Builds a message, for trying the receiving end without a real app.
pub fn compose(action: u32, hwnd: u32, id: u32, flags: u32, callback: u32, icon: u32, tip: &str, version: u32) -> Vec<u8> {
    let mut d = vec![0u8; 964];
    for (at, v) in [(0, SIGNATURE), (4, action), (8, 956), (12, hwnd), (16, id), (20, flags), (24, callback), (28, icon), (VERSION, version)] {
        d[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    for (slot, unit) in d[TIP..TIP + 254].chunks_exact_mut(2).zip(tip.encode_utf16()) {
        slot.copy_from_slice(&unit.to_le_bytes());
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_app_filled_in_and_nothing_else() {
        let n = parse(&compose(0, 0x10066, 7, 1 | 2 | 4, 0x8001, 0xabc, "Chat – 3 unread", 0)).unwrap();
        assert_eq!((n.action, n.hwnd, n.id, n.callback, n.icon), (Action::Add, 0x10066, 7, Some(0x8001), Some(0xabc)));
        assert_eq!(n.tip.as_deref(), Some("Chat – 3 unread"));
        let n = parse(&compose(1, 1, 7, 4, 0x9999, 0x9999, "Idle", 0)).unwrap();
        assert_eq!((n.callback, n.icon, n.hidden, n.guid), (None, None, None, None));
    }

    #[test]
    fn hiding_needs_both_the_state_and_its_mask() {
        let mut d = compose(1, 1, 1, 8, 0, 0, "", 0);
        assert_eq!(parse(&d).unwrap().hidden, None);
        d[STATE + 4] = 1;
        assert_eq!(parse(&d).unwrap().hidden, Some(false));
        d[STATE] = 1;
        assert_eq!(parse(&d).unwrap().hidden, Some(true));
    }

    #[test]
    fn short_or_foreign_messages_are_refused() {
        let d = compose(0, 1, 1, 7, 1, 1, "x", 0);
        assert!(parse(&d[..12]).is_none());
        assert!(parse(&[0; 964]).is_none());
        assert!(parse(&[]).is_none());
        // An old app's message stops after its shorter tip. Still usable.
        let mut old = d[..160].to_vec();
        old[8..12].copy_from_slice(&152u32.to_le_bytes());
        assert_eq!(parse(&old).unwrap().tip.as_deref(), Some("x"));
    }

    #[test]
    fn callbacks_match_the_version_the_app_asked_for() {
        assert_eq!(callback(0, 7, 0x202, 100, 5), (7, 0x202));
        assert_eq!(callback(4, 7, 0x202, 100, 5), (5 << 16 | 100, 7 << 16 | 0x202));
        assert_eq!(callback(4, 1, 0x7b, -10, 5).0, 5 << 16 | 0xfff6);
    }

    #[test]
    fn skips_windows_own_icons() {
        let mut g = [0u8; 16];
        g[..4].copy_from_slice(&0x7820_ae73u32.to_le_bytes());
        assert!(is_built_in(&g));
        g[0] = 0x78;
        assert!(!is_built_in(&g));
    }
}
