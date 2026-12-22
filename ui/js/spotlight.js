import { boot, call, forgets, glassy, h, isLive, on, patch, say, seat, state } from "./core.js";
import { appIcon, nameOf } from "./icons.js";
import { symbol } from "./symbols.js";

const input = h("input", { type: "text", placeholder: "Spotlight Search", spellcheck: "false", autocomplete: "off", role: "combobox", "aria-expanded": "false", "aria-controls": "results", "aria-label": "Search" });
const results = h("div.results", { id: "results", role: "listbox", hidden: true });
const box = glassy("search", { class: "box glass" }, h("label.field", null, symbol("search"), input), results);

let hits = [];
let picked = 0;
let turn = 0;

const close = () => call("view_close", { view: "spotlight" });

const COMMANDS = [
  { words: "lock screen", name: "Lock Screen", icon: "lock", locks: true, act: () => call("power", { action: "lock" }) },
  { words: "sleep", name: "Sleep", icon: "moon", act: () => call("power", { action: "sleep" }) },
  { words: "dark mode appearance light mode", name: "Switch Light or Dark", icon: "sun", act: () => patch({ appearance: state.dark ? "light" : "dark" }) },
  { words: "keep awake caffeine", name: "Keep Awake", icon: "cup", act: () => call("keep_awake", { on: !state.system.awake }) },
  { words: "mission control all windows", name: "Mission Control", icon: "window", act: () => call("menu_do", { action: "win+tab" }) },
  { words: "launchpad all apps", name: "Launchpad", icon: "grid", act: () => call("view_toggle", { view: "launchpad" }) },
  { words: "system settings preferences orchard", name: "System Settings", icon: "gear", act: () => call("settings_open", { pane: "appearance" }) },
  { words: "wallpaper background", name: "Wallpaper Settings", icon: "photo", act: () => call("settings_open", { pane: "wallpaper" }) },
  { words: "sandbox stick usb keyboard layout time zone", name: "Sandbox Settings", icon: "home", live: true, act: () => call("settings_open", { pane: "sandbox" }) },
  { words: "install run app open exe msi deb appimage", name: "Install or Run an App", icon: "plus", live: true, act: () => call("sandbox_set", { what: "open", value: "" }) },
  { words: "home screen startup login boot", name: "Home Screen Settings", icon: "home", windows: true, act: () => call("settings_open", { pane: "home" }) },
  { words: "customize apps icons colors", name: "Customize Apps", icon: "paint", act: () => call("settings_open", { pane: "apps" }) },
  { words: "empty trash recycle bin", name: "Open Trash", icon: "trash", act: () => call("open", { what: "shell:RecycleBinFolder" }) },
];

/** "timer 10", "10 min timer", "timer 90s" */
function timerFor(q) {
  const m = q.match(/^(?:timer\s+(\d{1,4})\s*(s|sec|secs|seconds?|h|hr|hours?|m|min|mins|minutes?)?|(\d{1,4})\s*(s|sec|secs|seconds?|h|hr|hours?|m|min|mins|minutes?)\s+timer)$/i);
  if (!m) return null;
  const n = Number(m[1] ?? m[3]);
  const unit = (m[2] ?? m[4] ?? "m")[0].toLowerCase();
  const seconds = n * { s: 1, m: 60, h: 3600 }[unit];
  if (!n || seconds > 86400) return null;
  const word = { s: "second", m: "minute", h: "hour" }[unit];
  return { name: `Start a ${n} ${word} timer`, icon: "timer", act: () => say("timer", seconds) };
}

async function search() {
  const q = input.value.trim();
  const mine = ++turn;
  if (!q) return show([]);
  const found = await call("search", { query: q });
  if (mine !== turn) return; // a newer keystroke has already asked again
  const low = q.toLowerCase();
  const commands = low.length > 1 ? COMMANDS.filter((c) => (isLive() ? !c.windows : !c.live) && !(c.locks && forgets()) && (c.words.split(" ").some((w) => w.startsWith(low)) || c.words.startsWith(low))).slice(0, 3) : [];
  const timer = timerFor(q);
  show([
    ...(found?.sum ? [{ group: "Calculator", kind: "sum", name: found.sum, note: "Enter to copy", icon: "check", act: () => navigator.clipboard.writeText(found.sum.replace(/,/g, "")) }] : []),
    ...(timer ? [{ group: "Timer", ...timer }] : []),
    ...(found?.apps ?? []).map((id) => ({ group: "Apps", id, name: nameOf(id), act: () => {
      say("launching", id);
      call("launch", { id });
    } })),
    ...commands.map((c) => ({ group: "Commands", ...c })),
    ...(found?.files ?? []).map((f) => ({ group: "Files", ...f, icon: f.folder ? "folder" : "document", note: f.path.split(/[\\/]/).slice(-3, -1).join(" › "), act: (e) => call(e?.ctrlKey ? "reveal" : "open", e?.ctrlKey ? { path: f.path } : { what: f.path }) })),
    { group: "Web", name: `Search the web for “${q}”`, icon: "globe", act: () => call("open", { what: `https://www.google.com/search?q=${encodeURIComponent(q)}` }) },
  ]);
}

function show(next) {
  hits = next;
  picked = 0;
  let group = null;
  results.hidden = !hits.length;
  input.setAttribute("aria-expanded", Boolean(hits.length));
  results.replaceChildren(...hits.flatMap((hit, i) => {
    const row = h("button", { class: `hit ${hit.kind ?? ""}`, id: `hit-${i}`, role: "option", tabindex: "-1", onclick: (e) => pick(i, e) },
      h("span.icon", null, hit.id ? appIcon(hit.id) : symbol(hit.icon)), h("b", null, hit.name), h("small", null, hit.note ?? ""));
    row.addEventListener("pointermove", () => picked !== i && select(i, false));
    hit.row = row;
    const title = hit.group !== group && h("h2", null, (group = hit.group));
    return title ? [title, row] : [row];
  }));
  results.scrollTop = 0;
  select(0);
}

function select(i, scroll = true) {
  picked = i;
  hits.forEach((x, n) => x.row.setAttribute("aria-selected", n === i));
  input.setAttribute("aria-activedescendant", hits[i] ? `hit-${i}` : "");
  if (scroll && i) hits[i]?.row.scrollIntoView({ block: "nearest" });
}

async function pick(i, event) {
  const hit = hits[i];
  if (!hit) return;
  if (hit.kind === "sum") await hit.act();
  await close();
  if (hit.kind !== "sum") hit.act(event);
}

input.addEventListener("input", search);
addEventListener("keydown", (e) => {
  if (e.isComposing) return;
  if (e.key === "Escape") {
    // First Escape clears what you typed, the second closes.
    if (input.value) {
      input.value = "";
      search();
    } else close();
  } else if (e.key === "Enter") pick(picked, e);
  else if (hits.length && (e.key === "ArrowDown" || e.key === "ArrowUp")) select((picked + (e.key === "ArrowDown" ? 1 : hits.length - 1)) % hits.length);
  else return;
  e.preventDefault();
});
addEventListener("pointerdown", (e) => !e.target.closest(".box") && close());
on("shown", () => {
  input.value = "";
  search();
  input.focus();
});

await boot(() => {
  document.body.append(box);
  const place = () => seat(box, { x: (state.screen.w - innerWidth) / 2, y: state.screen.h * 0.16 }, (innerWidth - 660) / 2, 20);
  place();
  on("screen", place);
  input.focus();
});
