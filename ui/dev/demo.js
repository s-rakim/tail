// Stand-in for the Rust side, so the UI can be worked on in any browser.
// Not used when the app is running for real.
const shared = window.parent !== window && window.parent.__hub;

function makeHub() {
  const listeners = new Map();
  const say = (event, payload) => listeners.get(event)?.forEach((fn) => fn(structuredClone(payload)));
  const letter = (t, bg) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><circle cx="50" cy="50" r="50" fill="${bg}"/><text x="50" y="70" font-family="sans-serif" font-weight="800" font-size="56" fill="#fff" text-anchor="middle">${t}</text></svg>`)}`;
  const icons = { browser: letter("B", "#e8453c"), songs: letter("S", "#1db954"), chatter: letter("C", "#5865f2"), editor: letter("E", "#1f8ad2"), sketch: letter("P", "#a259ff"), games: letter("G", "#1b2838") };
  const app = (id, name) => ({ id, name });
  const apps = [
    app("Microsoft.Windows.Explorer", "File Explorer"), app("browser", "Browser"), app("songs", "Songs"), app("chatter", "Chatter"), app("editor", "Code Editor"), app("sketch", "Sketchpad"), app("games", "Games"),
    app("Microsoft.WindowsTerminal_x!App", "Terminal"), app("Microsoft.WindowsStore_x!App", "Microsoft Store"), app("Microsoft.WindowsCalculator_x!App", "Calculator"), app("Microsoft.WindowsNotepad_x!App", "Notepad"),
    app("microsoft.windowslive.mail", "Mail"), app("microsoft.windowslive.calendar", "Calendar"), app("Microsoft.Windows.Photos_x!App", "Photos"), app("Microsoft.WindowsCamera_x!App", "Camera"), app("Microsoft.WindowsAlarms_x!App", "Clock"), app("Microsoft.BingWeather_x!App", "Weather"), app("Microsoft.ZuneMusic_x!App", "Media Player"),
  ];
  const q = new URLSearchParams((window.parent !== window ? window.parent : window).location.search);
  const live = q.has("live");
  const state = {
    os: live ? "linux" : "windows",
    finder: "Microsoft.Windows.Explorer",
    dark: q.has("dark"),
    settings: {
      appearance: q.has("dark") ? "dark" : "light", accent: q.get("accent") ? `#${q.get("accent")}` : "#0A84FF", iconStyle: q.get("icons") || "default", iconTint: null, glass: 0.35,
      colorWindows: true, hideTaskbar: true, launchAtLogin: q.has("home"), startupScreen: true, fullSize: true, hideDesktopIcons: false, trafficLights: true, spotlightKey: true, volumeKeys: true, macShortcuts: false, corners: ["none", "none", "none", "none"], wallpaper: q.get("wall") || "ribbon", welcomed: true,
      dock: { pinned: ["Microsoft.Windows.Explorer", "orchard:launchpad", "browser", "microsoft.windowslive.mail", "songs", "Microsoft.Windows.Photos_x!App", "chatter", "microsoft.windowslive.calendar", "Microsoft.WindowsNotepad_x!App", "editor", "Microsoft.WindowsTerminal_x!App", "Microsoft.WindowsStore_x!App", "orchard:settings"], size: 54, magnify: true, magnified: 84, autohide: false, bounce: true, indicators: true },
      menubar: { background: false, clock24: false, seconds: false, date: true, batteryPercent: true, extras: ["c:\\apps\\chatter.exe"] },
      island: { enabled: true, style: q.get("island") || "notch", media: true, levels: true, battery: true },
      weather: { places: q.has("noweather") ? [] : [{ name: "Lisbon", region: "Portugal", lat: 38.72, lon: -9.13 }, { name: "Nairobi", region: "Kenya", lat: -1.28, lon: 36.82 }], fahrenheit: false, menubar: true, dock: true },
      apps: {},
    },
    weather: [],
    tray: q.has("notray") ? [] : [["Chatter", "C", "#5865f2"], ["Cloud Sync", "D", "#1f7fe0"], ["Songs", "S", "#1db954"], ["Security", "V", "#3f8f4f"], ["Game Launcher", "G", "#1b2838"], ["Graphics", "N", "#76b900"]].map(([name, l, c], i) => ({ id: `t${i}`, exe: `c:\\apps\\${name.toLowerCase()}.exe`, name, tip: `${name} is running`, icon: letter(l, c) })),
    apps,
    windows: [
      { hwnd: 1, app: "browser", name: "Browser", title: "Start page", minimized: false, focused: true },
      { hwnd: 2, app: "Microsoft.Windows.Explorer", name: "File Explorer", title: "Documents", minimized: false, focused: false },
      { hwnd: 3, app: "sketch", name: "Sketchpad", title: "Logo ideas", minimized: true, focused: false },
    ],
    media: q.has("quiet") ? null : { title: "Golden Hour Drive", artist: "The Night Porters", app: "songs", playing: true, position: 74, duration: 214, art: null },
    audio: { level: 0.56, muted: false, device: "Speakers" },
    system: { battery: { percent: 78, charging: false, plugged: false, remaining: 252, saver: false }, network: { name: "Home", wifi: true, bars: 4 }, trash: 3, awake: false },
    user: "you",
    screen: { w: innerWidth, h: innerHeight },
  };
  const merge = (t, p) => {
    for (const [k, v] of Object.entries(p)) {
      if (v === null) delete t[k];
      else if (typeof v === "object" && !Array.isArray(v)) merge((t[k] ??= {}), v);
      else t[k] = v;
    }
  };
  const art = async () => {
    const c = new OffscreenCanvas(240, 240), x = c.getContext("2d");
    const g = x.createLinearGradient(0, 0, 240, 240);
    ["#ffb36b", "#f2557a", "#4b2a8c"].forEach((s, i) => g.addColorStop(i / 2, s));
    x.fillStyle = g; x.fillRect(0, 0, 240, 240);
    x.fillStyle = "#ffe9bd"; x.beginPath(); x.arc(120, 128, 46, 0, 7); x.fill();
    x.fillStyle = "#2b1859"; x.fillRect(0, 160, 240, 80);
    const b = await c.convertToBlob();
    return new Promise((r) => { const f = new FileReader(); f.onload = () => r(f.result); f.readAsDataURL(b); });
  };
  const wall = () => { const w = state.settings.wallpaper || "ribbon"; return `../wallpapers/${w === "dragon" ? w : `${w}-${state.dark ? "dark" : "light"}`}.jpg`; };
  const backdrop = async () => {
    const img = new Image(); img.src = new URL(wall(), import.meta.url); await img.decode();
    const [w, hh] = [state.screen.w, state.screen.h];
    const k = Math.max(w / img.width, hh / img.height);
    const draw = (scale, blur) => {
      const c = document.createElement("canvas"); c.width = w * scale; c.height = hh * scale;
      const x = c.getContext("2d"); x.filter = blur ? `blur(${blur}px)` : "none";
      const [iw, ih] = [img.width * k * scale, img.height * k * scale];
      x.drawImage(img, (c.width - iw) / 2 - blur, (c.height - ih) / 2 - blur, iw + blur * 2, ih + blur * 2);
      return c;
    };
    const small = draw(0.25, 7);
    const d = small.getContext("2d").getImageData(0, 0, small.width, 8).data;
    let sum = 0; for (let i = 0; i < d.length; i += 4) sum += 0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2];
    return { blur: small.toDataURL("image/jpeg", 0.9), sharp: draw(0.8, 0).toDataURL("image/jpeg", 0.85), top: sum / (d.length / 4) / 255 };
  };
  const report = () => {
    const f = state.settings.weather.fahrenheit;
    const t = (c) => (f ? c * 1.8 + 32 : c);
    const skies = ["partly", "partly", "clear", "clear", "cloudy", "rain", "rain", "storm", "cloudy", "clear"];
    state.weather = state.settings.weather.places.map((place, n) => ({ place, forecast: {
      temp: t(17.4 + n * 6), feels: t(16.8 + n * 6), wind: 14, humidity: 63, sky: n ? "clear" : "partly", text: n ? "Clear" : "Partly cloudy", day: true,
      hours: Array.from({ length: 24 }, (_, i) => ({ hour: (10 + i) % 24, temp: t(17 + n * 6 + Math.sin(i / 4) * 4), sky: skies[i % 10], day: (10 + i) % 24 > 6 && (10 + i) % 24 < 20 })),
      days: Array.from({ length: 7 }, (_, i) => ({ date: new Date(Date.now() + i * 864e5).toISOString().slice(0, 10), low: t(9 + (i % 3) * 2 + n * 5), high: t(17 + ((i * 2) % 5) + n * 6), sky: skies[(i * 3) % 10], wet: [10, 0, 65, 80, 20, 5, 35][i] })),
    } }));
    say("weather", state.weather);
  };
  report();
  const bump = (audio, show) => { Object.assign(state.audio, audio); say("audio", { audio: state.audio, show }); };
  const handlers = {
    state: async () => { if (state.media && !state.media.art) state.media.art = await art(); return state; },
    backdrop,
    settings_patch: async ({ patch }) => {
      merge(state.settings, patch);
      if (patch.weather) report();
      const was = state.dark;
      state.dark = state.settings.appearance === "dark";
      say("settings", { settings: state.settings, dark: state.dark });
      if (was !== state.dark || patch.wallpaper) { say("backdrop", await backdrop()); say("demo-wall", wall()); }
    },
    tray_click: async ({ id, how }) => { (hub.clicks ??= []).push(`${id} ${how}`); handlers.view_close({ view: "popover" }); },
    find_places: async ({ query }) => [["Porto", "Portugal", 41.15, -8.61], ["Portland", "Oregon, United States", 45.52, -122.68], ["Port Harcourt", "Rivers State, Nigeria", 4.78, 7.01], ["Osaka", "Japan", 34.69, 135.5]].filter(([n]) => n.toLowerCase().startsWith(query.toLowerCase())).map(([name, region, lat, lon]) => ({ name, region, lat, lon })),
    icon: async ({ id }) => (icons[id] ? { src: icons[id], full: false, color: "#888888", luma: 0.4 } : null),
    file_icon: async () => null,
    wifi_list: async () => [["Home", 92, true, true], ["Cafe Guest", 61, false, false], ["Upstairs", 44, true, false]].map(([name, strength, locked, joined]) => ({ name, strength, locked, joined })),
    wifi_join: async ({ password }) => { await new Promise((r) => setTimeout(r, 700)); if (password !== "password") throw "That password didn’t work"; },
    sandbox: async () => ({ free: 9.4e9, total: 12.8e9, zone: "Africa/Nairobi", zones: ["Africa/Nairobi", "Europe/Lisbon"], layout: "us", layouts: [["us", "English (US)"], ["de", "German"]] }),
    sandbox_set: async () => {},
    shots: async () => [],
    launch: async ({ id }) => { setTimeout(() => { state.windows.push({ hwnd: Date.now(), app: id, name: id, title: "New window", minimized: false, focused: true }); say("windows", state.windows); }, 1200); },
    volume: async ({ level }) => bump({ level, muted: false }, false),
    mute: async ({ on }) => bump({ muted: on }, false),
    media_do: async ({ action, value }) => { if (action === "toggle") state.media.playing = !state.media.playing; if (action === "seek") state.media.position = value; say("media", state.media); },
    brightness: async () => 0.7,
    radios: async () => ({ wifi: true, bluetooth: false }),
    keep_awake: async ({ on }) => { state.system.awake = on; say("system", state.system); },
    empty_trash: async () => { state.system.trash = 0; say("system", state.system); },
    about: async () => ({ version: "1.0.0", name: "DESKTOP-ORCHARD", chip: "Example Processor 8-Core", memory: 16, windows: "Windows 11 24H2" }),
    search: async ({ query }) => {
      const s = query.toLowerCase();
      let sum = null; try { if (/^[\d\s+*/().-]+$/.test(query) && /[+*/-]/.test(query)) sum = String(Function(`return (${query})`)()); } catch { /* not a sum */ }
      return { sum, apps: apps.filter((a) => a.name.toLowerCase().includes(s)).slice(0, 6).map((a) => a.id), files: ["Budget 2026.xlsx", "Car photos", "Cover letter.docx"].filter((n) => n.toLowerCase().includes(s)).map((name) => ({ name, path: `C:\\Users\\you\\Documents\\${name}`, folder: !name.includes(".") })) };
    },
    popover_open: async ({ kind, anchor }) => { if (hub.popover === kind) return handlers.view_close({ view: "popover" }); hub.popover = kind; say("popover", { kind, anchor }); },
    popover_show: async (box) => say("demo-popover", box),
    view_close: async ({ view }) => { if (view === "popover") { hub.popover = null; say("popover-closed"); } say("demo-close", view); },
    view_toggle: async ({ view }) => say("demo-toggle", view),
    settings_open: async ({ pane }) => { handlers.view_close({ view: "popover" }); say("demo-settings", pane); },
  };
  const hub = {
    popover: null, state, say, bump, wall,
    call: async (name, args = {}) => structuredClone((await handlers[name]?.(args)) ?? null),
    on: (event, fn) => { (listeners.get(event) ?? listeners.set(event, new Set()).get(event)).add(fn); },
  };
  return hub;
}

export const hub = shared || (window.__hub = makeHub());
export const bridge = hub;
