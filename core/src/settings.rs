use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconStyle {
    Default,
    Dark,
    Clear,
    Tinted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IslandStyle {
    Notch,
    Pill,
}

/// How one app has been restyled. Empty fields fall back to the app's own look.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppLook {
    pub name: Option<String>,
    /// Data URL of a picture the user picked.
    pub image: Option<String>,
    /// Name of a built-in symbol to draw instead of the app's icon.
    pub symbol: Option<String>,
    pub plate: Option<String>,
    pub glyph: Option<String>,
    pub scale: Option<f32>,
    pub style: Option<IconStyle>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Dock {
    pub pinned: Vec<String>,
    pub size: u32,
    pub magnify: bool,
    pub magnified: u32,
    pub autohide: bool,
    pub bounce: bool,
    pub indicators: bool,
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            pinned: vec![],
            size: 54,
            magnify: true,
            magnified: 84,
            autohide: true,
            bounce: true,
            indicators: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MenuBar {
    pub background: bool,
    pub clock24: bool,
    pub seconds: bool,
    pub date: bool,
    pub battery_percent: bool,
    /// Hidden apps to keep in the menu bar, by program path.
    pub extras: Vec<String>,
}

impl Default for MenuBar {
    fn default() -> Self {
        Self { background: false, clock24: false, seconds: false, date: true, battery_percent: true, extras: vec![] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Island {
    pub enabled: bool,
    pub style: IslandStyle,
    pub media: bool,
    pub levels: bool,
    pub battery: bool,
}

impl Default for Island {
    fn default() -> Self {
        Self { enabled: true, style: IslandStyle::Notch, media: true, levels: true, battery: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    #[serde(default)]
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

impl Place {
    fn is_real(&self) -> bool {
        (-90.0..=90.0).contains(&self.lat) && (-180.0..=180.0).contains(&self.lon) && !self.name.trim().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Weather {
    /// The first one shows in the menu bar.
    pub places: Vec<Place>,
    pub fahrenheit: bool,
    pub menubar: bool,
    pub dock: bool,
}

impl Default for Weather {
    fn default() -> Self {
        Self { places: vec![], fahrenheit: false, menubar: true, dock: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Which defaults a saved file was written with. Missing means the first ones.
    #[serde(default = "first_revision")]
    pub revision: u32,
    pub appearance: Appearance,
    pub accent: String,
    /// The typeface for apps and Orchard's own text, by name.
    pub font: String,
    /// In percent. Only on the USB systems: Windows has its own switch for this.
    pub text_size: u32,
    /// Windows and menus move as they open, close and change places.
    pub motion: bool,
    pub icon_style: IconStyle,
    /// Color for tinted icons; `None` follows the accent.
    pub icon_tint: Option<String>,
    /// 0 is the clearest glass, 1 the most frosted.
    pub glass: f32,
    pub color_windows: bool,
    pub hide_taskbar: bool,
    pub launch_at_login: bool,
    pub startup_screen: bool,
    /// New app windows fill the screen as they open.
    pub full_size: bool,
    pub hide_desktop_icons: bool,
    pub traffic_lights: bool,
    pub spotlight_key: bool,
    pub volume_keys: bool,
    pub mac_shortcuts: bool,
    /// Top left, top right, bottom left, bottom right.
    pub corners: [String; 4],
    pub wallpaper: Option<String>,
    pub welcomed: bool,
    pub dock: Dock,
    pub menubar: MenuBar,
    pub island: Island,
    pub weather: Weather,
    pub apps: BTreeMap<String, AppLook>,
}

const REVISION: u32 = 1;

fn first_revision() -> u32 {
    0
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            revision: REVISION,
            appearance: Appearance::Light,
            accent: "#0A84FF".into(),
            font: "Inter".into(),
            text_size: 100,
            motion: true,
            icon_style: IconStyle::Default,
            icon_tint: None,
            glass: 0.35,
            color_windows: true,
            hide_taskbar: true,
            launch_at_login: false,
            startup_screen: true,
            full_size: true,
            hide_desktop_icons: false,
            traffic_lights: true,
            spotlight_key: true,
            volume_keys: true,
            mac_shortcuts: false,
            corners: std::array::from_fn(|_| "none".into()),
            wallpaper: None,
            welcomed: false,
            dock: Dock::default(),
            menubar: MenuBar::default(),
            island: Island::default(),
            weather: Weather::default(),
            apps: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        serde_json::from_str::<Settings>(text).unwrap_or_default().tidy()
    }

    /// Applies a JSON merge patch (RFC 7396). Objects merge, `null` removes.
    pub fn patched(&self, patch: &Value) -> Result<Self, String> {
        let mut value = serde_json::to_value(self).map_err(|e| e.to_string())?;
        merge(&mut value, patch);
        serde_json::from_value::<Settings>(value).map(Self::tidy).map_err(|e| e.to_string())
    }

    fn tidy(mut self) -> Self {
        // The dock used to stay up by default. Move earlier files over once;
        // after that it's up to the switch in Settings.
        if self.revision < 1 {
            self.dock.autohide = true;
        }
        self.revision = REVISION;
        self.dock.size = self.dock.size.clamp(32, 96);
        self.dock.magnified = self.dock.magnified.clamp(self.dock.size, 128);
        self.glass = if self.glass.is_finite() { self.glass.clamp(0.0, 1.0) } else { 0.35 };
        if crate::color::Rgb::parse(&self.accent).is_none() {
            self.accent = "#0A84FF".into();
        }
        self.text_size = self.text_size.clamp(80, 150);
        // This is passed to other programs and used in styles, so it has to be a plain name.
        if self.font.is_empty() || self.font.len() > 60 || !self.font.chars().all(|c| c.is_alphanumeric() || " -_.".contains(c)) || self.font.starts_with('-') {
            self.font = "Inter".into();
        }
        // These end up in the markup icons are drawn with, so nothing but a color
        // or a picture gets through.
        let color = |c: &mut Option<String>| *c = c.take().filter(|c| crate::color::Rgb::parse(c).is_some());
        color(&mut self.icon_tint);
        for look in self.apps.values_mut() {
            color(&mut look.plate);
            color(&mut look.glyph);
            look.image = look.image.take().filter(|i| i.starts_with("data:image/"));
            look.symbol = look.symbol.take().filter(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        }
        self.apps.retain(|_, look| *look != AppLook::default());
        self.weather.places.retain(Place::is_real);
        self.weather.places.truncate(12);
        self
    }

    /// Whether to open the Welcome page. Only ever true once, and never when
    /// the PC has just booted: that should land on the wallpaper, not a window.
    pub fn greet(&mut self, at_login: bool) -> bool {
        let first = !self.welcomed && !at_login;
        self.welcomed |= first;
        first
    }

    pub fn is_dark(&self, hour: u32) -> bool {
        match self.appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::Auto => !(7..19).contains(&hour),
        }
    }
}

fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(changes) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Default::default());
    }
    let map = target.as_object_mut().unwrap();
    for (key, change) in changes {
        if change.is_null() {
            map.remove(key);
        } else {
            merge(map.entry(key.clone()).or_insert(Value::Null), change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_colors_and_pictures_reach_the_icons() {
        let bad = "\"><img src=x onerror=alert(1)>";
        let s = Settings::default().patched(&json!({"iconTint": bad, "apps": {"a": {"plate": bad, "glyph": "#12345678", "image": "https://example.com/x.png", "symbol": bad}, "b": {"plate": "#ff0000", "image": "data:image/png;base64,AA==", "symbol": "globe"}}})).unwrap();
        assert_eq!(s.icon_tint, None);
        assert!(!s.apps.contains_key("a"));
        let b = &s.apps["b"];
        assert_eq!((b.plate.as_deref(), b.symbol.as_deref()), (Some("#ff0000"), Some("globe")));
        assert!(b.image.is_some());
    }

    #[test]
    fn text_stays_readable_and_fonts_are_plain_names() {
        let s = Settings::default().patched(&json!({"textSize": 900, "font": "Ubuntu Sans"})).unwrap();
        assert_eq!((s.text_size, s.font.as_str()), (150, "Ubuntu Sans"));
        for bad in ["", "-x", "a\"; }", "x<b>"] {
            assert_eq!(s.patched(&json!({"font": bad, "textSize": 1})).unwrap().font, "Inter");
        }
    }

    #[test]
    fn patches_only_what_changed() {
        let s = Settings::default().patched(&json!({"dock": {"size": 70}})).unwrap();
        assert_eq!(s.dock.size, 70);
        assert!(s.dock.magnify);
        assert_eq!(s.accent, "#0A84FF");
    }

    #[test]
    fn app_looks_can_be_added_edited_and_reset() {
        let s = Settings::default()
            .patched(&json!({"apps": {"chrome": {"plate": "#ff0000", "name": "Web"}}}))
            .unwrap();
        let s = s.patched(&json!({"apps": {"chrome": {"name": null}}})).unwrap();
        assert_eq!(s.apps["chrome"].plate.as_deref(), Some("#ff0000"));
        assert_eq!(s.apps["chrome"].name, None);
        let s = s.patched(&json!({"apps": {"chrome": null}})).unwrap();
        assert!(s.apps.is_empty());
    }

    #[test]
    fn survives_bad_input() {
        assert_eq!(Settings::parse("not json"), Settings::default());
        let s = Settings::parse(r#"{"accent":"blurple","dock":{"size":4000,"magnified":1}}"#);
        assert_eq!((s.accent.as_str(), s.dock.size, s.dock.magnified), ("#0A84FF", 96, 96));
        assert!(Settings::default().patched(&json!({"dock": {"size": "big"}})).is_err());
    }

    #[test]
    fn places_are_kept_only_if_they_exist() {
        let s = Settings::default()
            .patched(&json!({"weather": {"places": [
                {"name": "Lagos", "region": "Nigeria", "lat": 6.45, "lon": 3.39},
                {"name": "Nowhere", "lat": 412.0, "lon": 0.0},
                {"name": " ", "lat": 1.0, "lon": 1.0}
            ]}}))
            .unwrap();
        assert_eq!(s.weather.places.len(), 1);
        assert!(s.weather.menubar);
    }

    #[test]
    fn welcome_opens_once_and_never_at_boot() {
        let mut s = Settings::default();
        assert!(!s.greet(true), "booting must not open a window");
        assert!(s.greet(false));
        assert!(!s.greet(false) && !s.greet(true));
        // And it stays that way after a restart.
        let mut saved = Settings::parse(&serde_json::to_string(&s).unwrap());
        assert!(!saved.greet(false));
    }

    #[test]
    fn older_files_get_the_hiding_dock_once() {
        let s = Settings::parse(r#"{"dock":{"autohide":false,"size":60}}"#);
        assert!(s.dock.autohide && s.dock.size == 60);
        let s = s.patched(&json!({"dock": {"autohide": false}})).unwrap();
        assert!(!Settings::parse(&serde_json::to_string(&s).unwrap()).dock.autohide);
    }

    #[test]
    fn auto_follows_the_clock() {
        let s = Settings { appearance: Appearance::Auto, ..Default::default() };
        assert!(s.is_dark(23) && s.is_dark(6) && !s.is_dark(12));
    }
}
