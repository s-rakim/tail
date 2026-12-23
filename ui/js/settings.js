import { attempt, boot, call, degrees, forgets, h, isLive, native, on, patch, slider, state, watch } from "./core.js";
import { appIcon, nameOf, originalName } from "./icons.js";
import { forApps, symbol } from "./symbols.js";

const ACCENTS = [["Blue", "#0A84FF"], ["Purple", "#A550A7"], ["Pink", "#F74F9E"], ["Red", "#FF5257"], ["Orange", "#F7821B"], ["Yellow", "#FFC600"], ["Green", "#62BA46"], ["Graphite", "#8C8C8C"]];
const PLATES = [["White", "#FFFFFF"], ["Silver", "#C9CCD4"], ["Black", "#1C1C1E"], ["Red", "#FF453A"], ["Orange", "#FF9F0A"], ["Yellow", "#FFD60A"], ["Green", "#30D158"], ["Teal", "#40C8E0"], ["Blue", "#0A84FF"], ["Indigo", "#5E5CE6"], ["Purple", "#BF5AF2"], ["Pink", "#FF6EA9"]];
const WALLS = [["ribbon", "Ribbon"], ["orchard", "Orchard"], ["persimmon", "Persimmon"], ["dragon", "Dragon"]];
const small = (id, tone) => `url("../wallpapers/small/${id === "dragon" ? id : `${id}-${tone}`}.jpg")`;

const main = h("main");
const side = h("aside", { "aria-label": "Settings sections" });
let pane = "appearance";
let app = null;
let filter = "";

/* Building blocks */
const group = (...rows) => h("section.group", null, ...rows);
const heading = (text) => h("h2", null, text);
const hint = (text) => h("p.hint", null, text);
const row = (title, note, control) => h("div.row", null, h("div", null, title, note && h("small", null, note)), ...[control].flat().filter(Boolean));
const tall = (title, control) => h("div.row.tall", null, h("div", null, title), control);
const pressed = (el, on) => {
  el.setAttribute("aria-pressed", Boolean(on));
  return el;
};

/** Reads "dock.size" out of the settings; writes it back the same way. */
const get = (path) => path.split(".").reduce((o, k) => o[k], state.settings);
const put = (path, value) => patch(path.split(".").reduceRight((v, k) => ({ [k]: v }), value));

function toggle(title, note, path) {
  const box = h("input.switch", { type: "checkbox", "aria-label": title, onchange: () => put(path, box.checked) });
  box.checked = get(path);
  return h("label.row", null, h("div", null, title, note && h("small", null, note)), box);
}

function range(title, note, path, [min, max, step = 1], show = (v) => v) {
  const out = h("output.num", null, show(get(path)));
  const el = slider(get(path), (v) => put(path, v), { min, max, step, "aria-label": title });
  el.addEventListener("input", () => (out.textContent = show(Number(el.value))));
  return row(title, note, [el, out]);
}

function dot(name, value, current, act, what) {
  return pressed(h("button.color", { title: name, "aria-label": `${name} ${what}`, style: { "--c": value }, onclick: () => act(value) }), current?.toLowerCase() === value.toLowerCase());
}

/** Preset colors, then a picker for anything else. */
function colors(what, presets, current, act, empty) {
  const known = !current || presets.some(([, c]) => c.toLowerCase() === current.toLowerCase());
  const input = h("input", { type: "color", "aria-label": `Custom ${what}`, value: (current ?? "#0a84ff").toLowerCase() });
  input.addEventListener("change", () => act(input.value));
  const any = pressed(h("span.color.any", { title: "Custom color", style: known ? {} : { "--c": current } }, input), !known);
  if (!known) any.style.background = current;
  return h("div.colors", null,
    empty && pressed(h("button.color.none", { title: empty, "aria-label": empty, onclick: () => act(null) }), !current),
    presets.map(([n, c]) => dot(n, c, current, act, what)), any);
}

const choice = (label, on, act, preview) => pressed(h("button.choice", { onclick: act }, preview, h("span", null, label)), on);

/* Sections */
const wallpaperName = () => (WALLS.some(([id]) => id === state.settings.wallpaper) ? state.settings.wallpaper : "ribbon");
const shot = (tone) => small(wallpaperName(), tone);
const mini = (kind) => h("div", { class: `mini ${kind === "auto" ? "split" : ""}`, style: { "--shot": shot(kind === "dark" ? "dark" : "light"), "--shot2": shot("dark"), "--pane": kind === "dark" ? "#2b2b2e" : kind === "auto" ? "linear-gradient(90deg, #f7f7f9 41%, #2b2b2e 41%)" : "#f7f7f9" } }, h("i"));

const sample = () => [state.finder, "orchard:launchpad", "orchard:settings", isLive() ? "org.gnome.TextEditor.desktop" : "notepad.exe"];
const colorOthers = () => (isLive() ? "Color other apps to match" : "Color Windows apps to match");

const here = (p) => !p.only || p.only === state.os;

/** A button that needs a second press, for things that close everything. */
function twice(first, second, act) {
  const el = h("button.btn", { onclick: () => (el.textContent === second ? act() : (el.textContent = second)), onblur: () => (el.textContent = first) }, first);
  return el;
}

const PANES = {
  welcome: {
    title: "Welcome",
    draw: () => isLive() ? [
      h("div.hello", null, h("img", { src: "icon.png", alt: "" }), h("p", null, forgets() ? "This is a Clean Session. It runs in memory and clears itself when you shut down, and your PC’s own drives can only be read, so test whatever you like." : "Everything here is saved on this disk, encrypted, and waiting the next time you start it. Your PC’s own drives can only be read. For anything risky, restart into a Clean Session.")),
      group(
        row("Install or run an app", "Double-click it in Finder, or choose it here", h("button.btn", { onclick: () => call("sandbox_set", { what: "open", value: "" }) }, "Choose File…")),
        row("Get online", "Wi‑Fi is in the menu bar, near the clock", symbol("wifi", 20)),
        row("Find anything", "Apps, files, sums and timers", h("span.keycap", null, "Alt Space")),
        row("See every window", null, h("span.keycap", null, "Win Tab")),
        row("If the desktop gets stuck", "Closes your apps and starts it again", h("span.keycap", null, "Ctrl Alt Shift Q"))),
      h("div.actions", { style: { "justify-content": "flex-end" } },
        h("button.btn", { onclick: () => go("appearance") }, "Change the Look"),
        h("button.btn.main", { onclick: () => go("sandbox") }, "Set Clock and Keyboard")),
    ] : [
      h("div.hello", null, h("img", { src: "icon.png", alt: "" }), h("p", null, "The dock, menu bar and island are running now. The Windows taskbar is hidden while Orchard is open and comes back when you quit.")),
      group(
        row("Find anything", "Apps, files, sums and timers", h("span.keycap", null, "Alt Space")),
        row("Quit in a hurry", "Puts Windows back the way it was", h("span.keycap", null, "Ctrl Alt Shift Q")),
        row("Find your hidden apps", "Background apps are behind this arrow in the menu bar", symbol("hidden", 20))),
      heading("Start with"),
      group(
        toggle("Make Orchard my home screen", "Sign in and go straight to your wallpaper, dock and menu bar, with no windows open", "launchAtLogin"),
        toggle("Color Windows apps to match", "Applies your accent and light or dark mode everywhere", "colorWindows"),
        toggle("Mac window buttons", "Red, yellow and green on the front window", "trafficLights")),
      h("div.actions", { style: { "justify-content": "flex-end" } },
        h("button.btn", { onclick: () => go("apps") }, "Customize Apps"),
        h("button.btn.main", { onclick: async () => {
          await wall("ribbon");
          go("appearance");
        } }, "Use the Ribbon Wallpaper"),
      ),
    ],
  },
  appearance: {
    title: "Appearance",
    icon: ["paint", "#5ac8fa", "#0a6cff"],
    draw: () => {
      const s = state.settings;
      return [
        group(h("div.choices", null, [["Light", "light"], ["Dark", "dark"], ["Auto", "auto"]].map(([n, v]) => choice(n, s.appearance === v, () => patch({ appearance: v }), mini(v))))),
        hint("Auto turns dark at 7 in the evening and light again at 7 in the morning."),
        group(
          row("Accent color", null, colors("accent", ACCENTS, s.accent, (c) => c && patch({ accent: c }))),
          range("Glass", "How much shows through the dock and menus", "glass", [0, 1, 0.05], (v) => (v < 0.3 ? "Clear" : v < 0.7 ? "Tinted" : "Solid")),
          toggle(colorOthers(), isLive() ? "Applies the accent and light or dark mode to every app that supports it" : "Applies the accent and light or dark mode to Windows and its apps", "colorWindows")),
        ...(isLive() ? [heading("Text and motion"), text()] : []),
        heading("App icons"),
        group(
          h("div.choices", null, [["Default", "default"], ["Dark", "dark"], ["Clear", "clear"], ["Tinted", "tinted"]].map(([n, v]) => choice(n, s.iconStyle === v, () => patch({ iconStyle: v }), h("div.trio", null, sample().map((id) => appIcon(id, { style: v })))))),
          s.iconStyle === "tinted" && row("Icon tint", null, colors("icon tint", ACCENTS, s.iconTint, (c) => patch({ iconTint: c }), "Match accent")),
          row("One app at a time", "Give any app its own icon, colors and name", h("button.btn", { onclick: () => go("apps") }, "Customize Apps…"))),
      ];
    },
  },
  sandbox: { title: "Sandbox", icon: ["home", "#34c78a", "#118a5c"], only: "linux", draw: sandbox },
  home: {
    title: "Home Screen",
    icon: ["home", "#34c78a", "#118a5c"],
    only: "windows",
    draw: () => {
      const on = state.settings.launchAtLogin;
      return [
        group(
          toggle("Make Orchard my home screen", "Sign in and go straight to your wallpaper, dock and menu bar, with no windows open", "launchAtLogin"),
          on && toggle("Show the start-up screen", "Covers the Windows desktop while the dock and menu bar load", "startupScreen")),
        hint("The Windows lock and sign-in screen still comes first. No app can replace that."),
        group(toggle("Hide the icons on the desktop", "Your files stay in the Desktop folder, and the icons return when Orchard quits", "hideDesktopIcons")),
      ];
    },
  },
  apps: { title: "Customize Apps", icon: ["grid", "#ff8ac1", "#e8407f"], draw: studio },
  wallpaper: {
    title: "Wallpaper",
    icon: ["photo", "#64d2ff", "#2aa7d8"],
    draw: () => [
      group(h("div.walls", null, WALLS.map(([id, name]) => choice(name, state.settings.wallpaper === id, () => wall(id), h("div.mini.split", { style: { "--shot": small(id, "light"), "--shot2": small(id, "dark") } }))))),
      hint("Ribbon, Orchard and Persimmon have a day and a night version, and switch with light and dark mode. Dragon is always dark."),
      group(row("Your own picture", "The dock and menus take their color from it", h("button.btn", { onclick: async () => {
        const { value, error } = await attempt("pick_wallpaper");
        if (error) return complain(error);
        if (value) patch({ wallpaper: null });
      } }, "Choose Picture…"))),
    ],
  },
  dock: {
    title: "Dock",
    icon: ["dock", "#5e5ce6", "#3a38b8"],
    draw: () => [
      group(
        range("Size", null, "dock.size", [32, 96]),
        toggle("Magnify icons under the pointer", null, "dock.magnify"),
        state.settings.dock.magnify && range("Magnified size", null, "dock.magnified", [Math.max(48, state.settings.dock.size), 128])),
      group(
        toggle("Hide the dock until I reach for it", "Move the pointer to the bottom of the screen to show it", "dock.autohide"),
        toggle("Bounce apps while they open", null, "dock.bounce"),
        toggle("Show dots under open apps", null, "dock.indicators")),
      hint("Drag icons to rearrange them. Drag one up and off the dock to remove it."),
      heading("App windows"),
      group(toggle("Open apps at full size", "New windows fill the screen, right down to the bottom edge. The dock slides over them when you reach for it", "fullSize")),
    ],
  },
  menubar: {
    title: "Menu Bar",
    icon: ["menubar", "#98989f", "#636369"],
    draw: () => [
      group(toggle("Show a background", "Off, the menu bar is see-through", "menubar.background")),
      heading("Clock"),
      group(toggle("Show the date", null, "menubar.date"), toggle("Use a 24-hour clock", null, "menubar.clock24"), toggle("Show seconds", null, "menubar.seconds")),
      heading("Battery"),
      group(toggle("Show the percentage", null, "menubar.batteryPercent")),
      heading("Hidden apps"),
      hiddenApps(),
      hint("Apps that run in the background. Turn one on to keep it in the menu bar; the rest stay behind the arrow. Click for the app, right-click for its menu."),
    ],
  },
  island: {
    title: "Dynamic Island",
    icon: ["island", "#3a3a3d", "#0c0c0d"],
    draw: () => {
      const s = state.settings.island;
      const look = (kind) => h("div.mini", { style: { "--shot": shot(state.dark ? "dark" : "light") } }, h("b", { style: { position: "absolute", top: kind === "pill" ? "9%" : "0", left: "31%", width: "38%", height: "16%", background: "#000", "border-radius": kind === "pill" ? "20px" : "0 0 7px 7px" } }));
      return [
        group(toggle("Show the island", null, "island.enabled")),
        s.enabled && group(h("div.choices", null, choice("Notch", s.style === "notch", () => put("island.style", "notch"), look("notch")), choice("Pill", s.style === "pill", () => put("island.style", "pill"), look("pill")))),
        s.enabled && heading("Show in the island"),
        s.enabled && group(toggle("What’s playing", "From any app that supports media keys", "island.media"), toggle("Volume changes", null, "island.levels"), toggle("Charging and low battery", null, "island.battery")),
        s.enabled && hint("Point at the island to open it. With nothing playing, it offers timers."),
      ];
    },
  },
  weather: { title: "Weather", icon: ["partly", "#4db5ff", "#1f6fe0"], draw: weather },
  windows: {
    title: "Windows",
    icon: ["window", "#ff9f0a", "#e07a00"],
    only: "windows",
    draw: () => [
      group(toggle("Mac window buttons", "Covers the front window’s buttons with red, yellow and green ones", "trafficLights")),
      hint("They sit where Windows puts its own, on the right. Apps that draw unusual title bars keep their original buttons."),
      group(toggle("Hide the Windows taskbar", "It always comes back when Orchard quits", "hideTaskbar")),
    ],
  },
  keyboard: {
    title: "Keyboard & Corners",
    icon: ["keyboard", "#8e8e93", "#5b5b60"],
    draw: () => {
      const names = ["Top left", "Top right", "Bottom left", "Bottom right"];
      const acts = [["none", "Nothing"], ["mission", "Mission Control"], ["desktop", "Show desktop"], ["launchpad", "Launchpad"], ...(isLive() ? [] : [["lock", "Lock screen"]])];
      return [
        group(
          toggle("Alt Space opens Spotlight", null, "spotlightKey"),
          !isLive() && toggle("Volume keys use the island", "Sixteen steps, and no Windows volume pop-up", "volumeKeys"),
          toggle("Alt works like Command", "Alt C copies, Alt V pastes, Alt W closes a tab, Alt Q quits, Alt H hides", "macShortcuts")),
        hint(`With Alt as Command, Alt plus a letter no longer opens an app’s own menus. AltGr still types special characters, and ${isLive() ? "Terminal keeps all its" : "terminals such as PowerShell keep all their"} usual keys.`),
        heading("Hot corners"),
        group(names.map((n, i) => {
          const pick = h("select", { "aria-label": n, onchange: () => patch({ corners: state.settings.corners.map((c, k) => (k === i ? pick.value : c)) }) }, acts.map(([v, t]) => h("option", { value: v }, t)));
          pick.value = state.settings.corners[i];
          return row(n, null, pick);
        })),
      ];
    },
  },
  about: {
    title: "About This PC",
    icon: ["laptop", "#98989f", "#636369"],
    draw: () => {
      const facts = h("dl.facts");
      const version = h("p.num", null, "\u00a0");
      call("about").then((a) => {
        if (!a) return;
        version.textContent = `Version ${a.version}`;
        facts.replaceChildren(...[["Name", a.name], ["Processor", a.chip], ["Memory", `${a.memory}\u00a0GB`], ["System", a.windows]].flatMap(([k, v]) => [h("dt", null, k), h("dd", null, v)]));
      });
      return [
        h("div.hello", null, h("img", { src: "icon.png", alt: "" }), h("h3", null, "Orchard"), version, facts),
        !isLive() && group(
          row("Quit Orchard", "Brings back the taskbar and your original colors", h("button.btn", { onclick: () => call("quit") }, "Quit"))),
      ];
    },
  },
};

const wall = (name) => patch({ wallpaper: name });

/** Typeface and text size. The list of typefaces takes a moment to arrive. */
function text() {
  const now = state.settings.font;
  const el = h("select", { "aria-label": "Font", onchange: () => patch({ font: el.value }) }, h("option", { value: now }, now));
  call("sandbox").then((s) => {
    if (!s) return;
    const all = s.fonts.includes(now) ? s.fonts : [now, ...s.fonts];
    el.replaceChildren(...all.map((f) => h("option", { value: f }, f === "Inter" ? "Inter (Standard)" : f)));
    el.value = now;
  });
  return group(
    row("Font", "For apps, menus and window titles", el),
    range("Text size", "In apps and System Settings. The menu bar and dock keep their size", "textSize", [80, 150, 5], (v) => `${v}%`),
    toggle("Animations", "Windows and menus move as they open, close and change desktops. Turn this off if things feel slow", "motion"));
}

/* What only the USB stick has: where changes go, and the clock and keyboard
   that Windows would otherwise look after. */
const gigabytes = (n) => `${(n / 1e9).toFixed(n < 1e10 ? 1 : 0)}\u00a0GB`;
function sandbox() {
  const box = h("div");
  const send = async (what, value) => {
    const { error } = await attempt("sandbox_set", { what, value });
    if (error) complain(error);
  };
  const pick = (label, value, options, what) => {
    const el = h("select", { "aria-label": label, onchange: () => send(what, el.value) }, options.map(([v, t]) => h("option", { value: v }, t)));
    el.value = value;
    return el;
  };
  call("sandbox").then((s) => {
    if (!s) return;
    const zones = s.zones.map((z) => [z, z.replace(/_/g, " ").replace("/", ": ")]);
    if (!s.zones.includes(s.zone)) zones.unshift([s.zone, s.zone]);
    // These names count backwards: Etc/GMT-3 is three hours ahead.
    for (const z of zones) z[1] = z[0].startsWith("Etc/GMT") ? z[0].slice(4).replace(/[+-]/, (c) => (c === "-" ? "+" : "−")).replace("GMT", "UTC") : z[1];
    box.replaceChildren(...[
      !forgets() && group(
        row("This session is saved", "Apps, files and settings are kept on this disk, encrypted with your password"),
        row("Room left", "On the disk, for apps and files", h("output.num", null, `${gigabytes(s.free)} of ${gigabytes(s.total)}`)),
        row("Test something risky", "Choose Clean Session as the PC starts. It can’t reach anything saved here", twice("Restart…", "Restart Now?", () => call("power", { action: "restart" })))),
      !forgets() && hint("To reset Orchard or change your password, restart and choose More. Files in Shared open in Windows too, but aren’t encrypted. Always shut down before you unplug the disk."),
      forgets() && group(
        row("This session clears itself", "Apps, files, settings and passwords all go when you shut down or restart", twice("Restart Clean…", "Clear and Restart?", () => call("power", { action: "restart" }))),
        row("Room left this session", "Kept in memory, so the stick never fills up", h("output.num", null, `${gigabytes(s.free)} of ${gigabytes(s.total)}`))),
      forgets() && hint("To keep a file, upload it from Firefox or copy it to another USB drive. Your PC’s own drives can only be read from here, so nothing you test can change Windows."),
      heading("Apps"),
      group(
        row("Install or run an app", "EXE, MSI, AppImage, DEB and scripts", h("button.btn", { onclick: () => send("open", "") }, "Choose File…"))),
      heading("Clock and keyboard"),
      group(
        row("Time zone", null, pick("Time zone", s.zone, zones, "zone")),
        row("Keyboard layout", null, pick("Keyboard layout", s.layout, s.layouts, "layout"))),
    ].filter(Boolean));
  });
  return [box];
}

function hiddenApps() {
  const { extras } = state.settings.menubar;
  const apps = new Map(state.tray.map((t) => [t.exe, t]));
  if (!apps.size) return group(h("p.row.hint", null, "Nothing is running in the background right now."));
  return group([...apps.values()].map((t) => {
    const box = h("input.switch", { type: "checkbox", "aria-label": `Keep ${t.name} in the menu bar`, onchange: () => patch({ menubar: { extras: box.checked ? [...extras, t.exe] : extras.filter((x) => x !== t.exe) } }) });
    box.checked = extras.includes(t.exe);
    return h("label.row", null, h("div.extra-app", null, t.icon ? h("img", { src: t.icon, alt: "" }) : symbol("window", 20), t.name), box);
  }));
}

/* Places for the weather */
let asking = 0;
function weather() {
  const { places, fahrenheit } = state.settings.weather;
  const save = (next) => patch({ weather: { places: next } });
  const same = (a, b) => a.lat === b.lat && a.lon === b.lon;
  const results = h("div");
  const find = h("input", { type: "text", placeholder: "City, town or postcode", "aria-label": "Add a place", spellcheck: "false", autocomplete: "off" });

  const add = async (p) => {
    find.blur();
    if (!places.some((x) => same(x, p))) await save([...places, p]);
    draw();
  };
  const look = async () => {
    const q = find.value.trim();
    const mine = ++asking;
    if (q.length < 2) return results.replaceChildren();
    // Wait for a pause in typing before asking.
    await new Promise((r) => setTimeout(r, 280));
    if (mine !== asking) return;
    const { value, error } = await attempt("find_places", { query: q });
    if (mine !== asking) return;
    if (error) return results.replaceChildren(h("p.row.error", { role: "alert" }, error));
    if (!value.length) return results.replaceChildren(h("p.row.hint", null, `No places found for “${q}”. Try the nearest town.`));
    results.replaceChildren(...value.map((p) => {
      const have = places.some((x) => same(x, p));
      return row(p.name, p.region, h("button.btn", { disabled: have, "aria-label": `Add ${p.name}, ${p.region}`, onclick: () => add(p) }, have ? "Added" : "Add"));
    }));
  };
  find.addEventListener("input", look);
  find.addEventListener("keydown", (e) => e.key === "Enter" && results.querySelector(".btn:not(:disabled)")?.click());

  const units = h("select", { "aria-label": "Temperature", onchange: () => patch({ weather: { fahrenheit: units.value === "f" } }) }, h("option", { value: "c" }, "Celsius"), h("option", { value: "f" }, "Fahrenheit"));
  units.value = fahrenheit ? "f" : "c";
  const temp = (p) => state.weather.find((r) => same(r.place, p))?.forecast;
  return [
    group(h("label.row.finder", null, symbol("search", 16), find), results),
    heading("Your places"),
    places.length
      ? group(places.map((p, i) => row(p.name, i ? p.region : `${p.region ? `${p.region}. ` : ""}Shown in the dock and menu bar`, [
          h("output.num", null, temp(p) ? degrees(temp(p).temp) : ""),
          i > 0 && h("button.btn", { "aria-label": `Show ${p.name} in the dock and menu bar`, onclick: () => save([p, ...places.filter((x) => x !== p)]) }, "Show First"),
          h("button.btn", { "aria-label": `Remove ${p.name}`, onclick: () => save(places.filter((x) => x !== p)) }, "Remove"),
        ])))
      : group(h("p.row.hint", null, "No places yet. Search for one above.")),
    group(row("Temperature", null, units), toggle("Show weather in the dock", null, "weather.dock"), toggle("Show weather in the menu bar", null, "weather.menubar")),
    hint("Forecasts come from Open-Meteo. It’s sent each place’s rough position, to about a kilometer, and nothing else about you."),
  ];
}

/* One app's own look */
function studio() {
  const everything = [state.finder, "orchard:launchpad", "orchard:settings", "orchard:downloads", "orchard:trash"];
  const seen = new Set([...everything, ...state.settings.dock.pinned, ...state.windows.map((w) => w.app), ...state.apps.map((a) => a.id)]);
  const ids = [...seen];
  app ??= state.settings.dock.pinned[2] ?? ids[0];
  const list = h("div.list");
  const fill = () => {
    const found = ids.filter((id) => nameOf(id).toLowerCase().includes(filter.toLowerCase()));
    list.replaceChildren(...found.map((id) => {
      const el = h("button", { "aria-current": id === app, onclick: () => {
        app = id;
        draw();
      } }, appIcon(id), h("span", null, nameOf(id)), state.settings.apps[id] && h("i", { title: "Customized" }));
      return el;
    }));
    if (!found.length) list.append(h("p.hint", { style: { padding: "8px" } }, "No apps match."));
  };
  const find = h("input", { type: "search", placeholder: "Search apps", "aria-label": "Search apps", spellcheck: "false", oninput: () => {
    filter = find.value;
    fill();
  } });
  find.value = filter;
  fill();
  requestAnimationFrame(() => list.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest" }));
  return [h("div.studio", null, h("div.shelf", null, find, list), h("div", null, editor(app)))];
}

function editor(id) {
  const look = state.settings.apps[id] ?? {};
  const set = (change) => patch({ apps: { [id]: change } });
  const name = h("input", { type: "text", "aria-label": "Name", placeholder: originalName(id), maxlength: "40", spellcheck: "false" });
  name.value = look.name ?? originalName(id);
  name.addEventListener("change", () => {
    const text = name.value.trim();
    set({ name: text && text !== originalName(id) ? text : null });
  });
  name.addEventListener("keydown", (e) => e.key === "Enter" && name.blur());
  const styles = h("select", { "aria-label": "Icon style", onchange: () => set({ style: styles.value || null }) },
    [["", "Same as other apps"], ["default", "Default"], ["dark", "Dark"], ["clear", "Clear"], ["tinted", "Tinted"]].map(([v, t]) => h("option", { value: v }, t)));
  styles.value = look.style ?? "";
  const size = slider((look.scale ?? 1) * 100, (v) => set({ scale: v === 100 ? null : v / 100 }), { min: 60, max: 140, step: 5, "aria-label": "Art size" });
  const pick = async () => {
    const { value, error } = await attempt("pick_picture");
    if (error) return complain(error);
    if (value) set({ image: value, symbol: null });
  };
  return [
    h("section.group", null,
      h("div.show", null, appIcon(id), name),
      tall("Background", colors("background", PLATES, look.plate, (c) => set({ plate: c }), "Original background")),
      tall("Icon color", colors("icon color", PLATES, look.glyph, (c) => set({ glyph: c }), "Original colors")),
      row("Art size", null, size),
      row("Style", null, styles)),
    h("section.group", null,
      row("Picture", "PNG, JPG, WebP or ICO", h("div.actions", null, h("button.btn", { onclick: pick }, "Choose Picture…"), (look.image || look.symbol) && h("button.btn", { onclick: () => set({ image: null, symbol: null }) }, "Use Original"))),
      h("div.symbols", { role: "group", "aria-label": "Symbols" }, forApps.map((s) => pressed(h("button", { "aria-label": s, title: s, onclick: () => set({ symbol: look.symbol === s ? null : s, image: null }) }, symbol(s)), look.symbol === s)))),
    h("div.actions", { style: { "justify-content": "flex-end" } }, h("button.btn", { disabled: !Object.keys(look).length, onclick: () => patch({ apps: { [id]: null } }) }, `Reset ${originalName(id)}`)),
  ];
}

function complain(text) {
  main.querySelector(".error")?.remove();
  main.append(h("p.error", { role: "alert" }, text));
}

/* Shell */
function go(next) {
  const [name, ...rest] = next.split(":");
  pane = PANES[name] && here(PANES[name]) ? name : "appearance";
  if (pane === "apps" && rest.length) app = rest.join(":");
  main.scrollTop = 0;
  draw();
}

function draw() {
  const top = main.scrollTop;
  const listTop = main.querySelector(".list")?.scrollTop;
  const focus = document.activeElement?.getAttribute("aria-label");
  document.title = PANES[pane].title;
  main.replaceChildren(h("h1", null, PANES[pane].title), ...PANES[pane].draw().filter(Boolean));
  main.scrollTop = top;
  if (listTop !== undefined && main.querySelector(".list")) main.querySelector(".list").scrollTop = listTop;
  if (focus) main.querySelector(`[aria-label="${CSS.escape(focus)}"]`)?.focus();
  side.querySelectorAll("a").forEach((a) => (a.dataset.pane === pane ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current")));
}

function frame() {
  const win = native ? window.__TAURI__.window.getCurrentWindow() : null;
  const light = (label, color, icon, act) => h("button", { "aria-label": label, onclick: act }, h("i", { style: { "--c": color } }, symbol(icon)));
  return [
    h("div.drag", { "data-tauri-drag-region": true }),
    h("div.lights", null,
      light("Close", "#ff5f57", "close", () => win?.close()),
      light("Minimize", "#febc2e", "minus", () => win?.minimize()),
      light("Zoom", "#28c840", "plus", () => win?.toggleMaximize())),
  ];
}

on("pane", go);
// Redrawing puts focus back where it was. Only keyboard users need to see that.
addEventListener("pointerdown", () => document.documentElement.toggleAttribute("data-mouse", true), true);
addEventListener("keydown", () => document.documentElement.toggleAttribute("data-mouse", false), true);
// A slider being dragged is already right; redrawing would pull it from under the pointer.
watch(["tray"], () => pane === "menubar" && main.childElementCount && draw());
watch(["weather"], () => pane === "weather" && document.activeElement?.type !== "text" && main.childElementCount && draw());
watch(["settings", "dark", "apps"], () => {
  if (main.childElementCount && !document.querySelector(".slider:active") && document.activeElement?.type !== "text") draw();
});

await boot(() => {
  side.append(...Object.entries(PANES).filter(([, p]) => p.icon && here(p)).flatMap(([id, p]) => [
    h("a", { href: `#${id}`, "data-pane": id, onclick: (e) => {
      e.preventDefault();
      go(id);
    } }, h("i", { style: { "--c1": p.icon[1], "--c2": p.icon[2] } }, symbol(p.icon[0])), p.title),
    ["wallpaper", "island"].includes(id) && h("hr"),
  ]).filter(Boolean));
  document.body.append(...frame(), side, main);
  go(decodeURIComponent(location.hash.slice(1)) || "appearance");
});
