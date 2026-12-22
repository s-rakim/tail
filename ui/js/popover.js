import { attempt, boot, call, degrees, forgets, glassy, h, isLive, on, patch, say, skyIcon, slider, state, watch } from "./core.js";
import { nameOf } from "./icons.js";
import { symbol } from "./symbols.js";

/** Room around the panel for its shadow. */
const EDGE = 16;
const ACCENTS = [["Blue", "#0A84FF"], ["Purple", "#A550A7"], ["Pink", "#F74F9E"], ["Red", "#FF5257"], ["Orange", "#F7821B"], ["Yellow", "#FFC600"], ["Green", "#62BA46"], ["Graphite", "#8C8C8C"]];

let kind = null;
let anchor = null;
let panel = null;
let live = null; // redraws the open panel when state changes
let asked = 0;
let held = null; // the menu item the button went down on

const close = () => call("view_close", { view: "popover" });
// Closing hands the keyboard back to the app behind, so that has to finish first
// or it would undo a Hide.
const run = (fn) => async () => {
  await close();
  fn();
};
const keys = (chord) => () => call("menu_do", { action: chord });
const open = (what) => run(() => call("open", { what }));
const settings = (pane) => () => call("settings_open", { pane });
const power = (action) => () => call("power", { action });

const installOrRun = run(() => call("sandbox_set", { what: "open", value: "" }));

/* Menus are lists of [label, action, shortcut, more]. A lone "-" is a divider. */
const MENUS = {
  apple: () => isLive() ? [
    ["About This PC", settings("about")],
    "-",
    ["System Settings…", settings("appearance")],
    ["App Center…", open("ms-windows-store:")],
    ["Install or Run an App…", installOrRun],
    "-",
    ["Task Manager…", open("taskmgr.exe")],
    "-",
    ["Sleep", power("sleep")],
    ["Restart…", () => confirm("restart", "Restart now?", "Restart")],
    ["Shut Down…", () => confirm("shutdown", "Shut down now?", "Shut Down")],
    "-",
    ...(forgets() ? [] : [["Lock Screen", power("lock")]]),
    ["Restart Desktop…", () => confirm("logout", "Restart the desktop?", "Restart Desktop"), "Ctrl Alt Shift Q"],
  ] : [
    ["About This PC", settings("about")],
    "-",
    ["System Settings…", settings("appearance")],
    ["Microsoft Store…", open("ms-windows-store:")],
    "-",
    ["Task Manager…", open("taskmgr.exe")],
    "-",
    ["Sleep", power("sleep")],
    ["Restart…", () => confirm("restart", "Restart now?", "Restart")],
    ["Shut Down…", () => confirm("shutdown", "Shut down now?", "Shut Down")],
    "-",
    ["Lock Screen", power("lock")],
    ["Log Out…", () => confirm("logout", "Log out now?", "Log Out")],
    "-",
    ["Quit Orchard", () => call("quit"), "Ctrl Alt Shift Q"],
  ],
  app: () => {
    const front = state.windows.find((w) => w.focused);
    if (!front) return [["New Window", run(() => call("launch", { id: state.finder }))], "-", ["Empty Trash…", () => confirm("trash", "Empty the trash?", "Empty Trash"), null, { off: !state.system.trash }]];
    const name = nameOf(front.app);
    return [
      [`Customize ${name}…`, settings(`apps:${front.app}`)],
      "-",
      [`Hide ${name}`, run(() => call("app_do", { app: front.app, action: "hide" }))],
      ["Hide All", keys("win+d")],
      "-",
      [`Quit ${name}`, run(() => call("app_do", { app: front.app, action: "quit" })), "Alt F4"],
    ];
  },
  file: () => [
    ["New", keys("ctrl+n"), "Ctrl N"],
    ["New Tab", keys("ctrl+t"), "Ctrl T"],
    ["Open…", keys("ctrl+o"), "Ctrl O"],
    "-",
    ["Close Tab", keys("ctrl+w"), "Ctrl W"],
    ["Save", keys("ctrl+s"), "Ctrl S"],
    ["Save As…", keys("ctrl+shift+s"), "Ctrl Shift S"],
    "-",
    ["Print…", keys("ctrl+p"), "Ctrl P"],
  ],
  edit: () => [
    ["Undo", keys("ctrl+z"), "Ctrl Z"],
    ["Redo", keys("ctrl+y"), "Ctrl Y"],
    "-",
    ["Cut", keys("ctrl+x"), "Ctrl X"],
    ["Copy", keys("ctrl+c"), "Ctrl C"],
    ["Paste", keys("ctrl+v"), "Ctrl V"],
    ["Select All", keys("ctrl+a"), "Ctrl A"],
    "-",
    ["Find…", keys("ctrl+f"), "Ctrl F"],
  ],
  view: () => [
    ["Actual Size", keys("ctrl+0"), "Ctrl 0"],
    ["Zoom In", keys("ctrl+plus"), "Ctrl +"],
    ["Zoom Out", keys("ctrl+minus"), "Ctrl −"],
    "-",
    ["Reload", keys("ctrl+r"), "Ctrl R"],
    ["Enter Full Screen", keys("f11"), "F11"],
  ],
  window: () => {
    const front = state.windows.find((w) => w.focused);
    const mine = state.windows.filter((w) => w.app === front?.app);
    return [
      ["Minimize", keys("minimize"), null, { off: !front }],
      ["Zoom", keys("zoom"), null, { off: !front }],
      ["Move to Left Side", keys("left"), null, { off: !front }],
      ["Move to Right Side", keys("right"), null, { off: !front }],
      "-",
      ["Mission Control", keys("win+tab"), "Win Tab"],
      ...(mine.length ? ["-", ...mine.map(windowRow)] : []),
    ];
  },
  help: () => [
    ["App Help", keys("f1"), "F1"],
    "-",
    ...(isLive() ? [["Welcome to Orchard…", settings("welcome")]] : []),
    ["Orchard Settings…", settings("appearance")],
    ...(isLive() ? [
      ["Displays…", open("ms-settings:display")],
      ["Mouse and Touchpad…", open("ms-settings:mousetouchpad")],
    ] : [["Windows Settings…", open("ms-settings:")]]),
  ],
};

const windowRow = (w) => [w.title, run(() => call("window_do", { window: w.hwnd, action: "focus" })), null, { tick: w.focused }];

function dockMenu(id) {
  if (id === "orchard:trash") return [["Open", open("shell:RecycleBinFolder")], "-", ["Empty Trash…", () => confirm("trash", "Empty the trash?", "Empty Trash"), null, { off: !state.system.trash }], "-", ["Customize…", settings(`apps:${id}`)]];
  if (id === "orchard:weather") return [["Edit Places…", settings("weather")], ["Remove from Dock", run(() => patch({ weather: { dock: false } }))]];
  if (id === "orchard:downloads") return [["Open Downloads", open("shell:Downloads")], "-", ["Customize…", settings(`apps:${id}`)]];
  const windows = state.windows.filter((w) => w.app === id);
  const { pinned } = state.settings.dock;
  const kept = pinned.includes(id);
  const ours = id.startsWith("orchard:");
  return [
    ...(windows.length ? [...windows.map(windowRow), "-"] : []),
    ...(ours ? [] : [[windows.length ? "New Window" : "Open", run(() => {
      say("launching", id);
      call("launch", { id });
    })]]),
    ["Keep in Dock", run(() => patch({ dock: { pinned: kept ? pinned.filter((p) => p !== id) : [...pinned, id] } })), null, { tick: kept }],
    ["Customize…", settings(`apps:${id}`)],
    ...(windows.length ? ["-", ["Hide", run(() => call("app_do", { app: id, action: "hide" }))], ["Quit", run(() => call("app_do", { app: id, action: "quit" }))]] : []),
    ...(ours ? ["-", ["Dock Settings…", settings("dock")]] : []),
  ];
}

/** An app's own menu, sent over by the app. */
const trayRow = (id) => (r) => r.line ? "-" : [`${"\u2003".repeat(r.depth)}${r.label}`, () => call("tray_pick", { id, row: r.id }), null, { off: r.off, tick: r.tick ?? undefined }];

let last = null;
/** False for the pointer event a browser makes up when a menu appears under a
 *  pointer that's standing still. The arrow keys would start from there. */
function moved(e) {
  const at = `${e.screenX} ${e.screenY}`;
  const real = last !== null && last !== at;
  last = at;
  return real;
}

function menuPanel(rows) {
  const ticks = rows.some((r) => r[3]?.tick !== undefined);
  return glassy("div", { class: "panel glass menu", role: "menu" }, rows.map((row) => {
    if (row === "-") return h("hr");
    const [label, act, hint, { off, tick } = {}] = row;
    const el = h("button", { role: "menuitem", disabled: Boolean(off), onclick: act }, ticks && h("i", { style: { width: "15px", display: "flex" } }, tick && symbol("check")), h("span", null, label), hint && h("kbd", null, hint));
    for (const kind of ["pointerenter", "pointermove"]) el.addEventListener(kind, (e) => moved(e) && el.focus());
    el.addEventListener("pointerleave", () => el.blur());
    return el;
  }));
}

/** Swaps the menu for a question. Used for things that can't be undone. */
function confirm(action, question, yes) {
  const act = action === "trash" ? run(() => call("empty_trash")) : power(action);
  const detail = { trash: `${state.system.trash} item${state.system.trash === 1 ? "" : "s"} will be deleted for good.`, restart: forgets() ? "This session will be cleared. Upload or copy anything you want to keep first." : "Apps with unsaved work may stop the restart.", shutdown: forgets() ? "This session will be cleared. Upload or copy anything you want to keep first." : "Apps with unsaved work may stop the shutdown.", logout: "Your open apps will close." }[action];
  const go = h("button.btn.main", { onclick: act }, yes);
  live = null;
  mount(glassy("div", { class: "panel glass sheet", role: "alertdialog", "aria-label": question },
    h("header", { style: { "margin-bottom": "2px" } }, question),
    h("p", { style: { color: "var(--ink-2)" } }, detail),
    h("div", { style: { display: "flex", "justify-content": "flex-end", gap: "8px", "margin-top": "14px" } }, h("button.btn", { onclick: close }, "Cancel"), go)));
  go.focus();
}

function fat(value, onmove, name) {
  const el = slider(value, onmove, { class: "slider fat", "aria-label": name });
  const fill = () => el.style.setProperty("--n", el.value / 100);
  const show = el.show;
  el.show = (v) => {
    show(v);
    fill();
  };
  el.addEventListener("input", fill);
  fill();
  return el;
}

const pressed = (el, on) => el.setAttribute("aria-pressed", Boolean(on));

/** A round button with a name and a status line. */
function tile(icon, name, onpress) {
  const status = h("small");
  const el = h("button.tile.half", { onclick: onpress }, h("span.disc", null, symbol(icon)), h("div", null, h("b", null, name), status));
  el.show = (on, text) => {
    pressed(el, on);
    status.textContent = text;
  };
  return el;
}

function radioTile(icon, name, which) {
  let on = null;
  const el = tile(icon, name, async () => {
    if (which === "wifi" && isLive() && on) return swap("wifi");
    if (on === null) return call("open", { what: which === "wifi" ? "ms-settings:network-wifi" : "ms-settings:bluetooth" });
    on = !on;
    draw();
    await call("set_radio", { wifi: which === "wifi", on });
    refresh();
  });
  const draw = () => {
    const connected = which === "wifi" && state.system.network?.wifi && state.system.network.name;
    el.show(on, on === null ? "Not available" : on ? connected || "On" : "Off");
  };
  const refresh = async () => {
    on = (await call("radios"))?.[which] ?? null;
    draw();
  };
  draw();
  refresh();
  return el;
}

function soundFader() {
  const vol = fat((state.audio?.level ?? 0) * 100, (v) => call("volume", { level: v / 100 }), "Volume");
  const icon = h("button", { "aria-label": "Mute", onclick: () => call("mute", { on: !state.audio?.muted }) });
  const device = h("p");
  const el = h("div.tile.full.fader", null, h("h2", null, "Sound"), h("div.row", null, icon, vol), device);
  el.show = () => {
    const a = state.audio;
    const level = !a || a.muted ? 0 : a.level;
    vol.disabled = !a;
    vol.show(level * 100);
    icon.replaceChildren(symbol(level === 0 ? "volume0" : level < 0.5 ? "volume1" : "volume2"));
    device.textContent = a ? a.device : "No speakers or headphones found";
  };
  el.show();
  return el;
}

function controlCenter() {
  const dark = tile("moon", "Dark Mode", () => patch({ appearance: state.dark ? "light" : "dark" }));
  const awake = tile("cup", "Keep Awake", () => call("keep_awake", { on: !state.system.awake }));
  const sound = soundFader();

  const art = h("div.art");
  const title = h("b");
  const artist = h("small");
  const play = h("button", { "aria-label": "Play or pause", onclick: () => call("media_do", { action: "toggle" }) });
  const song = h("div.tile.full.song", null, art, h("div", null, title, artist), play, h("button", { "aria-label": "Next", onclick: () => call("media_do", { action: "next" }) }, symbol("next")));

  const light = fat(70, (v) => call("set_brightness", { level: v / 100 }), "Brightness");
  const display = h("div.tile.full.fader", { hidden: true }, h("h2", null, "Display"), h("div.row", null, symbol("sun"), light));
  call("brightness").then((v) => {
    if (v === null || v === undefined) return;
    light.show(v * 100);
    display.hidden = false;
    if (kind === "control") place();
  });

  const dots = ACCENTS.map(([name, c]) => h("button.swatch", { title: name, "aria-label": `${name} accent`, style: { "--c": c }, onclick: () => patch({ accent: c }) }));

  live = () => {
    dark.show(state.dark, state.dark ? "On" : "Off");
    awake.show(state.system.awake, state.system.awake ? "Screen stays on" : "Off");
    sound.show();
    const m = state.media;
    song.hidden = !m;
    if (m) {
      title.textContent = m.title;
      artist.textContent = m.artist;
      art.style.backgroundImage = m.art ? `url("${m.art}")` : "";
      play.replaceChildren(symbol(m.playing ? "pause" : "play"));
    }
    dots.forEach((d, i) => pressed(d, ACCENTS[i][1].toLowerCase() === state.settings.accent.toLowerCase()));
  };
  live();
  return glassy("div", { class: "panel glass control", role: "dialog", "aria-label": "Control Center" },
    radioTile("wifi", "Wi‑Fi", "wifi"), radioTile("bluetooth", "Bluetooth", "bluetooth"), dark, awake, song, display, sound,
    h("div.tile.full.fader", null, h("h2", null, "Accent"), h("div.swatches", null, dots)));
}

/** Shows another panel where this one is. */
function swap(next) {
  kind = next;
  live = null;
  mount(PANELS[next](), true);
}

/** Wi-Fi networks in range, and a way to join one. */
function networks() {
  const list = h("div.networks");
  let busy = null;
  let error = null;
  let asking = null;
  const field = h("input", { type: "password", "aria-label": "Password", placeholder: "Password", autocomplete: "off" });
  const join = async (name, password) => {
    [busy, error] = [name, null];
    draw();
    ({ error } = await attempt("wifi_join", { name, password }));
    if (!error) asking = null;
    busy = null;
    await look();
  };
  field.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (e.key === "Enter" && field.value.length > 7) join(asking, field.value);
    if (e.key === "Escape") {
      asking = null;
      draw();
    }
  });
  let found = null;
  const draw = () => {
    if (!list.isConnected && found) return;
    list.replaceChildren(...(found ?? []).slice(0, 9).flatMap((n) => [
      h("button.link.net", { "aria-current": n.joined, disabled: Boolean(busy), onclick: () => {
        if (n.joined) return;
        error = null;
        asking = n.locked ? n.name : null;
        field.value = "";
        // A network used before may not need asking about.
        join(n.name, null).then(() => asking === null || field.focus());
      } }, h("i", { style: { opacity: 0.35 + n.strength / 155 } }, symbol("wifi")), h("span", null, n.name), busy === n.name ? h("small", null, "Joining…") : n.joined ? symbol("check") : n.locked && symbol("lock")),
      asking === n.name && !busy && h("div.pass", null, field, h("button.btn.main", { onclick: () => field.value.length > 7 && join(n.name, field.value) }, "Join")),
      asking === n.name && error && field.value && h("p.quiet", { role: "alert" }, error),
    ].filter(Boolean)));
    if (found && !found.length) list.append(h("p.quiet", null, "No networks in range."));
    if (!found) list.append(h("p.quiet", null, "Looking for networks…"));
    if (asking && !busy) field.focus();
    if (kind === "wifi") place();
  };
  const look = async () => {
    found = (await call("wifi_list")) ?? [];
    if (kind === "wifi") draw();
  };
  requestAnimationFrame(draw);
  look();
  return list;
}

function wifiSheet() {
  const box = h("input.switch", { type: "checkbox", "aria-label": "Wi‑Fi", onchange: () => call("set_radio", { wifi: true, on: box.checked }) });
  call("radios").then((r) => {
    box.checked = Boolean(r?.wifi);
    box.disabled = r?.wifi === null || r?.wifi === undefined;
  });
  const line = h("div.line");
  live = () => {
    const n = state.system.network;
    line.replaceChildren(h("span.disc", { "aria-pressed": Boolean(n) }, symbol(n ? (n.wifi ? "wifi" : "ethernet") : "offline")), h("div", null, h("div", null, n ? n.name : "Not connected"), h("small", null, n ? (n.wifi ? "Connected" : "Connected by cable") : (isLive() ? "Pick a network below" : "Join a network in Windows Settings"))));
  };
  live();
  return glassy("div", { class: "panel glass sheet" }, h("header", null, "Wi‑Fi", box), line, h("hr"), ...(isLive() ? [networks(), h("hr")] : []), h("button.link", { onclick: open("ms-settings:network-wifi") }, "Network Settings…"));
}

function batterySheet() {
  const text = h("div.line");
  live = () => {
    const b = state.system.battery;
    const left = b?.remaining ? ` ${Math.floor(b.remaining / 60)} hr ${b.remaining % 60} min left.` : "";
    text.textContent = !b ? "This PC has no battery." : b.charging ? "Charging." : b.plugged ? "Plugged in and full." : `On battery.${left}`;
    head.lastChild.textContent = b ? `${b.percent}%` : "";
  };
  const head = h("header", null, "Battery", h("span.num", { style: { "font-weight": 400, color: "var(--ink-2)" } }));
  live();
  return glassy("div", { class: "panel glass sheet" }, head, text, ...(isLive() ? [] : [h("hr"), h("button.link", { onclick: open("ms-settings:powersleep") }, "Battery Settings…")]));
}

function calendarSheet() {
  const today = new Date();
  let month = new Date(today.getFullYear(), today.getMonth(), 1);
  const title = h("span");
  const days = h("div.days.num");
  const first = new Intl.Locale(navigator.language).getWeekInfo?.().firstDay ?? 7;
  const draw = () => {
    title.textContent = month.toLocaleDateString([], { month: "long", year: "numeric" });
    const lead = (month.getDay() - (first % 7) + 7) % 7;
    const cells = [];
    for (let i = 0; i < 7; i++) cells.push(h("span.head", null, new Date(2024, 8, 1 + (first % 7) + i).toLocaleDateString([], { weekday: "narrow" })));
    for (let i = 0; i < 42; i++) {
      const d = new Date(month.getFullYear(), month.getMonth(), 1 - lead + i);
      const el = h("span", null, d.getDate());
      el.classList.toggle("out", d.getMonth() !== month.getMonth());
      el.classList.toggle("now", d.toDateString() === today.toDateString());
      cells.push(el);
    }
    days.replaceChildren(...cells);
  };
  const go = (n) => () => {
    month = n === 0 ? new Date(today.getFullYear(), today.getMonth(), 1) : new Date(month.getFullYear(), month.getMonth() + n, 1);
    draw();
  };
  draw();
  live = null;
  return glassy("div", { class: "panel glass sheet calendar" },
    h("header", null, title, h("nav", null,
      h("button", { "aria-label": "Previous month", onclick: go(-1) }, symbol("back")),
      h("button", { "aria-label": "This month", onclick: go(0) }, h("i", { style: { width: "6px", height: "6px", "border-radius": "50%", background: "currentColor" } })),
      h("button", { "aria-label": "Next month", onclick: go(1) }, symbol("chevron")))),
    days, h("hr"), h("button.link", { onclick: isLive() ? settings("sandbox") : open("ms-settings:dateandtime") }, "Date & Time Settings…"));
}

const colored = (f) => h("i", { class: `sky ${f.sky} ${f.day === false ? "night" : ""}` }, symbol(skyIcon(f)));

function weatherSheet() {
  let at = 0;
  const box = glassy("div", { class: "panel glass sheet weather", role: "dialog", "aria-label": "Weather" });
  const edit = (text) => h("button.link", { onclick: settings("weather") }, text);
  const hourName = (n) => new Date(2024, 0, 1, n).toLocaleTimeString([], { hour: "numeric", hour12: !state.settings.menubar.clock24 }).replace(/\s/g, "\u00a0");

  live = () => {
    const report = state.weather[at] ?? state.weather[(at = 0)];
    const rim = box.firstChild;
    if (!report) {
      box.replaceChildren(rim, h("header", null, "Weather"), h("p", { class: "quiet" }, "Add a place to see its forecast here and in the menu bar."), h("button.btn.main.wide", { onclick: settings("weather") }, "Add a Place"));
      return;
    }
    const f = report.forecast;
    if (!f) {
      box.replaceChildren(rim, h("header", null, report.place.name), h("p", { class: "quiet" }, "Waiting for the forecast. If this doesn’t change, check your connection."), h("hr"), h("button.link", { onclick: () => call("refresh_weather") }, "Try Again"), edit("Edit Places…"));
      return;
    }
    const [lo, hi] = [Math.min(...f.days.map((d) => d.low)), Math.max(...f.days.map((d) => d.high))];
    const part = (t) => `${((t - lo) / Math.max(1, hi - lo)) * 100}%`;
    const unit = state.settings.weather.fahrenheit ? "mph" : "km/h";
    box.replaceChildren(rim,
      h("div.current", null,
        h("div", null, h("b", null, report.place.name), h("strong.num", null, degrees(f.temp))),
        h("div", null, colored(f), h("span", null, f.text), h("span.num", null, `H ${degrees(f.days[0]?.high ?? f.temp)}  L ${degrees(f.days[0]?.low ?? f.temp)}`))),
      h("p", { class: "quiet num" }, `Feels like ${degrees(f.feels)}. Wind ${Math.round(f.wind)} ${unit}. Humidity ${Math.round(f.humidity)}%.`),
      h("div.hours.num", { tabindex: "0", "aria-label": "Next 24 hours" }, f.hours.map((x, i) => h("div", null, h("small", null, i ? hourName(x.hour) : "Now"), colored(x), h("span", null, degrees(x.temp))))),
      h("div.week.num", null, f.days.map((d, i) => h("div", null,
        h("span", null, i ? new Date(`${d.date}T12:00`).toLocaleDateString([], { weekday: "short" }) : "Today"),
        colored(d), h("small", null, d.wet >= 20 ? `${Math.round(d.wet)}%` : ""), h("span", { class: "low" }, degrees(d.low)),
        h("i.range", null, h("i", { style: { left: part(d.low), right: `calc(100% - ${part(d.high)})` } })), h("span", null, degrees(d.high))))),
      ...(state.weather.length > 1 ? [h("hr"), ...state.weather.map((r, i) => i !== at && h("button.link.place", { onclick: () => {
        at = i;
        live();
        place();
      } }, h("span", null, r.place.name), r.forecast && colored(r.forecast), h("span.num", null, r.forecast ? degrees(r.forecast.temp) : "–"))).filter(Boolean)] : []),
      h("hr"), edit("Edit Places…"),
      h("button.credit", { onclick: open("https://open-meteo.com/") }, "Weather data by Open-Meteo.com"));
  };
  live();
  return box;
}

/** Apps that run without a window, the ones usually tucked behind an arrow. */
function traySheet() {
  const grid = h("div.extras");
  const none = h("p", { class: "quiet" }, "Apps that run in the background show up here.");
  live = () => {
    const open = new Set(state.settings.menubar.extras);
    grid.hidden = !state.tray.length;
    none.hidden = Boolean(state.tray.length);
    grid.replaceChildren(...state.tray.map((t) => {
      const click = (how) => call("tray_click", { id: t.id, how });
      let wait = 0;
      const el = h("button.extra", { title: t.tip || t.name, onclick: () => {
        // Hold on for a moment in case it's the first half of a double click.
        clearTimeout(wait);
        wait = setTimeout(click, 220, "left");
      }, ondblclick: () => {
        clearTimeout(wait);
        click("double");
      } }, t.icon ? h("img", { src: t.icon, alt: "" }) : symbol("window"), h("span", null, t.name), open.has(t.exe) && h("i", { title: "Kept in the menu bar" }));
      el.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        click("right");
      });
      return el;
    }));
  };
  live();
  return glassy("div", { class: "panel glass sheet tray", role: "dialog", "aria-label": "Hidden apps" },
    h("header", null, "Hidden Apps"), grid, none, h("hr"),
    h("button.link", { onclick: settings("menubar") }, "Choose What Stays in the Menu Bar…"),
    !isLive() && h("button.link", { onclick: () => call("peek_taskbar") }, "Show or Hide the Windows Taskbar"));
}

const PANELS = { tray: traySheet, weather: weatherSheet, control: controlCenter, wifi: wifiSheet, battery: batterySheet, calendar: calendarSheet };

function mount(el, fresh = false) {
  panel = el;
  panel.classList.toggle("fresh", fresh);
  document.body.replaceChildren(panel);
  place();
}

/** Measures the panel and asks Rust to put the window around it. */
function place() {
  const { offsetWidth: w, offsetHeight: hh } = panel;
  const { w: sw, h: sh } = state.screen;
  let x;
  let y;
  if (anchor.center !== undefined) {
    [x, y] = [anchor.center - w / 2, anchor.bottom - hh];
    panel.style.setProperty("--from", "50% 100%");
  } else {
    [x, y] = [anchor.side === "end" ? anchor.right - w : anchor.left, anchor.y];
    panel.style.setProperty("--from", anchor.side === "end" ? "100% 0" : "0 0");
  }
  x = Math.max(8, Math.min(x, sw - w - 8));
  y = Math.max(6, Math.min(y, sh - hh - 8));
  panel.style.setProperty("--gx", `${x}px`);
  panel.style.setProperty("--gy", `${y}px`);
  // The window can't hang off the left edge, so the panel moves inside it.
  const left = Math.min(EDGE, x);
  panel.style.left = `${left}px`;
  call("popover_show", { x: x - left, y: y - 6, w: w + left + EDGE, h: hh + 6 + 40 });
}

on("popover", (next) => {
  ({ kind, anchor } = next);
  asked = performance.now();
  live = last = held = null;
  const rows = anchor.rows ? anchor.rows.map(trayRow(kind.slice(5))) : kind.startsWith("dock:") ? dockMenu(kind.slice(5)) : MENUS[kind]?.();
  mount(rows ? menuPanel(rows) : PANELS[kind](), !rows);
});
on("popover-closed", () => {
  kind = panel = live = null;
  document.body.replaceChildren();
});

addEventListener("keydown", (e) => {
  if (e.key === "Escape") return close();
  if (!panel?.matches(".menu")) return;
  const rows = [...panel.querySelectorAll("button:not(:disabled)")];
  const at = rows.indexOf(document.activeElement);
  const to = { ArrowDown: at + 1, ArrowUp: at < 0 ? -1 : at - 1, Home: 0, End: -1 }[e.key];
  if (to !== undefined) {
    e.preventDefault();
    rows.at(to % rows.length)?.focus();
  } else if (e.key.length === 1) {
    rows.find((r) => r.textContent.toLowerCase().startsWith(e.key.toLowerCase()))?.focus();
  }
});
// Clicking the see-through margin counts as clicking away. Press and drag from
// the menu bar works too: letting go over an item picks it.
const rowAt = (e) => e.target.closest?.(".menu button:not(:disabled)");
addEventListener("pointerdown", (e) => {
  held = rowAt(e);
  if (!e.target.closest(".panel")) close();
});
addEventListener("pointerup", (e) => {
  const row = rowAt(e);
  // Pressed and let go on the same item is an ordinary click, which the item
  // hears about by itself.
  if (row && row !== held && performance.now() - asked > 300) row.click();
  held = null;
});

watch(["settings", "dark", "system", "media", "audio"], () => live?.());
watch(["weather", "tray"], () => {
  if (kind !== "weather" && kind !== "tray") return;
  live?.();
  place();
});
await boot(() => {});
