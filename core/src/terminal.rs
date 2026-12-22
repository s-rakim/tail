//! Terminals give Ctrl plus a letter their own meanings: Ctrl+C stops the
//! running command, Ctrl+S freezes the screen. Orchard has to respect that.

/// Whether a window is a terminal, from its class and program name.
pub fn is_terminal(class: &str, exe: &str) -> bool {
    let classes = ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS", "mintty", "PseudoConsoleWindow"];
    let programs = [
        "windowsterminal.exe", "openconsole.exe", "conhost.exe", "cmd.exe", "powershell.exe", "powershell_ise.exe", "pwsh.exe",
        "wsl.exe", "alacritty.exe", "wezterm-gui.exe", "kitty.exe", "putty.exe", "tabby.exe", "hyper.exe", "warp.exe",
    ];
    // What Linux terminals call their windows.
    let linux = ["org.gnome.ptyxis", "gnome-terminal-server", "xfce4-terminal", "xterm", "konsole", "alacritty", "kitty", "org.wezfurlong.wezterm", "com.mitchellh.ghostty"];
    classes.contains(&class) || programs.contains(&exe.to_lowercase().as_str()) || linux.contains(&class.to_lowercase().as_str())
}

/// What a menu command should press in a terminal. Copy and friends live on
/// Ctrl+Shift there. `None` means pressing anything would do harm or nothing.
pub fn chord(menu: &str) -> Option<&str> {
    Some(match menu {
        "ctrl+c" => "ctrl+shift+c",
        "ctrl+v" => "ctrl+shift+v",
        "ctrl+a" => "ctrl+shift+a",
        "ctrl+f" => "ctrl+shift+f",
        "ctrl+t" => "ctrl+shift+t",
        "ctrl+n" => "ctrl+shift+n",
        "ctrl+w" => "ctrl+shift+w",
        "ctrl+0" | "ctrl+plus" | "ctrl+minus" | "f11" => menu,
        m if m.starts_with("win+") => menu,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_a_terminal_when_it_sees_one() {
        assert!(is_terminal("ConsoleWindowClass", "cmd.exe"));
        assert!(is_terminal("CASCADIA_HOSTING_WINDOW_CLASS", "WindowsTerminal.exe"));
        assert!(is_terminal("Window Class", "Alacritty.exe"));
        assert!(is_terminal("org.gnome.Ptyxis", "org.gnome.Ptyxis"));
        assert!(!is_terminal("Chrome_WidgetWin_1", "chrome.exe"));
        assert!(!is_terminal("Notepad", "notepad.exe"));
    }

    #[test]
    fn copying_never_interrupts_a_command() {
        assert_eq!(chord("ctrl+c"), Some("ctrl+shift+c"));
        // Suspend, freeze, end of file, cut a line: none of these from a menu.
        for harmful in ["ctrl+z", "ctrl+s", "ctrl+x", "ctrl+r", "ctrl+p", "ctrl+o", "ctrl+y"] {
            assert_eq!(chord(harmful), None, "{harmful}");
        }
        assert_eq!(chord("win+tab"), Some("win+tab"));
    }
}
