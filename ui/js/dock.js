import { boot, call, clamp, glassy, h, on, patch, seat, state, watch } from "./core.js";
import { appIcon, nameOf } from "./icons.js";
import { weatherTile } from "./sky.js";

const GAP = 4;
const PAD = 7;
const DIVIDER = 15;
const FLOOR = 13; // from the window's bottom edge to the icons
const TRASH = "orchard:trash";
const DOWNLOADS = "orchard:downloads";
const WEATHER = "orchard:weather";
const WIDE = 2.3; // the weather tile is this many icons across

const across = (id) => (id === WEATHER ? WIDE : 1);
const draw = (id) => (id === WEATHER ? weatherTile() : appIcon(id));
const titleOf = (id) => (id === WEATHER ? "Weather" : nameOf(id));

const stage = h("nav.stage", { "aria-label": "Dock" });
const bar = glassy("div", { class: "bar glass" });
const label = glassy("div", { class: "label glass", role: "tooltip" }, h("span"));
const calm = matchMedia("(prefers-reduced-motion: reduce)");

/** One entry per thing in the dock: an app, a divider, or the bin. */
let items = [];
const slots = new Map();
const starting = new Map();

let pointer = null; // x inside the window, or null when away
let zoom = 0; // 0 flat, 1 fully magnified
let zoomTo = 0;
let frozen = null; // pointer position to hold while a menu is open
let drag = null;
let ticking = false;
let away = false;

const dock = () => state.settings.dock;

function plan() {
  const { pinned, indicators } = dock();
  const running = [...new Set(state.windows.map((w) => w.app))];
  const loose = running.filter((id) => !pinned.includes(id));
  const app = (id, pin) => ({ id, pin, running: indicators && running.includes(id) });
  return [
    ...pinned.map((id) => app(id, true)),
    ...(loose.length ? [{ id: "divider-1", divider: true }, ...loose.map((id) => app(id, false))] : []),
    { id: "divider-2", divider: true },
    { id: DOWNLOADS },
    { id: TRASH },
    ...(state.settings.weather.dock ? [{ id: WEATHER }] : []),
  ];
}

function build() {
  if (drag?.moving) return;
  items = plan();
  const keep = new Set(items.map((i) => i.id));
  for (const [id, s] of slots) {
    if (!keep.has(id)) {
      s.root.remove();
      s.dot?.remove();
      slots.delete(id);
    }
  }
  const M = dock().magnified;
  for (const it of items) {
    let s = slots.get(it.id);
    if (!s) {
      s = it.divider ? { root: h("div.divider") } : makeSlot(it.id);
      slots.set(it.id, s);
      stage.append(s.root, ...(s.dot ? [s.dot] : []));
    }
    if (it.divider) continue;
    s.root.style.width = `${M * across(it.id)}px`;
    s.root.style.height = `${M}px`;
    s.dot.hidden = !it.running;
    s.root.setAttribute("aria-label", titleOf(it.id));
    if (state.windows.some((w) => w.app === it.id)) stopBounce(it.id);
  }
  wake();
}

function makeSlot(id) {
  const lift = h("div.lift", null, draw(id));
  const root = h("button.slot", { tabindex: "-1" }, lift);
  root.addEventListener("pointerdown", (e) => grab(e, id));
  root.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    menu(id);
  });
  return { root, lift, dot: h("i.dot", { hidden: true }) };
}

function restyle() {
  for (const [id, s] of slots) s.lift?.replaceChildren(draw(id));
}

/* Geometry. Everything is worked out from the dock at rest, so the icon under
   the pointer stays under it while its neighbours grow. */
function rest() {
  // Shrink to fit when there's more in the dock than the screen has room for.
  const dividers = items.filter((i) => i.divider).length;
  const icons = items.reduce((n, i) => n + (i.divider ? 0 : across(i.id)), 0);
  const room = innerWidth - 24 - PAD * 2 - dividers * DIVIDER - (items.length - 1) * GAP;
  const S = Math.min(dock().size, Math.max(20, room / icons));
  const widths = items.map((i) => (i.divider ? DIVIDER : S * across(i.id)));
  const total = widths.reduce((a, w) => a + w + GAP, -GAP) + PAD * 2;
  return { S, widths, total, left: (innerWidth - total) / 2 };
}

function layout() {
  const { S, widths, total, left } = rest();
  const M = dock().magnify && !drag?.moving ? dock().magnified : S;
  const at = frozen ?? pointer;
  const reach = S * 2.7;
  let x = left + PAD;
  let shift = 0;
  const boxes = items.map((it, i) => {
    const mid = x + widths[i] / 2;
    // Distance to the middle of an icon, or to the nearest icon's worth of a wide tile.
    const far = Math.max(0, Math.abs(at - mid) - (widths[i] - S) / 2);
    const near = at === null || it.divider ? 0 : clamp(1 - far / reach, 0, 1);
    const height = S + (M - S) * zoom * (0.5 - Math.cos(near * Math.PI) / 2);
    const w = it.divider ? DIVIDER : height * across(it.id);
    // Growth left of the pointer pushes left, growth right of it pushes right.
    if (at !== null) shift += (w - widths[i]) * clamp((at - x) / widths[i], 0, 1);
    x += widths[i] + GAP;
    return { w, h: height, grew: w - widths[i] };
  });
  let cursor = left + PAD - shift;
  for (const b of boxes) {
    b.x = cursor;
    cursor += b.w + GAP;
  }
  const extra = boxes.reduce((a, b) => a + b.grew, 0);
  return { S, boxes, bar: { x: left - shift, w: total + extra, h: S + 12 } };
}

function frame() {
  const goal = frozen === null ? zoomTo : 1;
  zoom = calm.matches ? goal : zoom + (goal - zoom) * 0.24;
  if (Math.abs(goal - zoom) < 0.004) zoom = goal;

  const g = layout();
  const M = dock().magnified;
  stage.style.setProperty("--bar", `${g.bar.h}px`);
  bar.style.transform = `translateX(${g.bar.x.toFixed(2)}px)`;
  bar.style.width = `${g.bar.w.toFixed(2)}px`;
  bar.style.height = `${g.bar.h}px`;
  bar.style.setProperty("--r", `${(g.bar.h * 0.36).toFixed(1)}px`);
  const origin = { x: 0, y: state.screen.h - innerHeight };
  seat(bar, origin, g.bar.x, innerHeight - 7 - g.bar.h);

  let settling = zoom !== goal;
  items.forEach((it, i) => {
    const s = slots.get(it.id);
    const b = g.boxes[i];
    if (it.divider) {
      s.root.style.height = `${g.S - 10}px`;
      s.root.style.transform = `translateX(${(b.x + b.w / 2).toFixed(2)}px)`;
      return;
    }
    // Slide to new places while rearranging; otherwise track exactly.
    let x = b.x;
    if (drag?.moving || s.gliding) {
      const from = s.x ?? b.x;
      x = calm.matches ? b.x : from + (b.x - from) * 0.22;
      s.gliding = Math.abs(b.x - x) > 0.3;
      settling ||= s.gliding;
    }
    s.x = x;
    let y = 0;
    if (drag?.moving && drag.id === it.id) [x, y] = [drag.x, drag.y];
    s.root.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) scale(${(b.h / M).toFixed(4)})`;
    s.dot.style.transform = `translateX(${(x + b.w / 2).toFixed(2)}px)`;
  });

  drawLabel(g, origin);
  report(g);
  ticking = settling || Boolean(drag?.moving);
  if (ticking) requestAnimationFrame(frame);
}

function wake() {
  if (ticking || !items.length) return;
  ticking = true;
  requestAnimationFrame(frame);
}

function drawLabel(g, origin) {
  const removing = drag?.moving && drag.out;
  const at = frozen === null && !drag?.moving && zoomTo ? pointer : null;
  const i = removing
    ? items.findIndex((it) => it.id === drag.id)
    : at === null ? -1 : g.boxes.findIndex((b, n) => !items[n].divider && at >= b.x - GAP / 2 && at < b.x + b.w + GAP / 2);
  label.classList.toggle("on", i >= 0);
  if (i < 0) return;
  label.lastChild.textContent = removing ? "Remove" : titleOf(items[i].id);
  const b = g.boxes[i];
  const [w, hh] = [label.offsetWidth, label.offsetHeight];
  const x = clamp((removing ? drag.x : b.x) + b.w / 2 - w / 2, 4, innerWidth - w - 4);
  const y = Math.max(2, innerHeight - FLOOR - b.h - 9 - hh + (removing ? drag.y : 0));
  label.style.transform = `translate(${x.toFixed(1)}px, ${y.toFixed(1)}px)`;
  seat(label, origin, x, y);
}

/* Tell Rust which parts should catch the mouse. The rest lets clicks through. */
let sent = "";
let sentAt = 0;
let late = 0;
function report(g) {
  const rects = [];
  if (away) rects.push([0, innerHeight - 3, innerWidth, 3]);
  else {
    const top = innerHeight - 7 - g.bar.h;
    rects.push([g.bar.x, top, g.bar.w, innerHeight - top]);
    const tall = g.boxes.filter((b) => b.grew > 3);
    if (tall.length) {
      const [a, z] = [tall[0], tall.at(-1)];
      const peak = Math.max(...tall.map((b) => b.h));
      rects.push([a.x, innerHeight - FLOOR - peak, z.x + z.w - a.x, peak]);
    }
  }
  const round = rects.map((r) => r.map(Math.round));
  const key = JSON.stringify(round);
  if (key === sent) return;
  const wait = 50 - (performance.now() - sentAt);
  clearTimeout(late);
  if (wait > 0) {
    late = setTimeout(wake, wait);
    return;
  }
  sent = key;
  sentAt = performance.now();
  call("set_hits", { view: "dock", rects: round });
}

/* Hiding */
let hideTimer = 0;
function setAway(on) {
  clearTimeout(hideTimer);
  if (away === on) return;
  away = on;
  stage.classList.toggle("away", on);
  wake();
}
function maybeHide(delay = 450) {
  clearTimeout(hideTimer);
  if (!dock().autohide) return setAway(false);
  hideTimer = setTimeout(() => pointer === null && frozen === null && !drag && setAway(true), delay);
}

/* Pointer */
let leaveTimer = 0;
function enter(x) {
  if (frozen !== null) return;
  clearTimeout(leaveTimer);
  pointer = x;
  zoomTo = 1;
  setAway(false);
  wake();
}
function leave() {
  if (drag?.moving || pointer === null) return;
  zoomTo = 0;
  clearTimeout(leaveTimer);
  // Keep the last position while shrinking so icons settle where they are.
  leaveTimer = setTimeout(() => {
    pointer = null;
    wake();
    maybeHide();
  }, 280);
  wake();
}
addEventListener("pointermove", (e) => {
  if (drag) return pull(e);
  const g = layout();
  const height = pointer === null ? g.bar.h + 7 : FLOOR + dock().magnified + 4;
  const inside = e.clientY >= innerHeight - height && e.clientX >= g.bar.x - 2 && e.clientX <= g.bar.x + g.bar.w + 2;
  if (inside || (away && e.clientY > innerHeight - 4)) enter(e.clientX);
  else leave();
});
document.documentElement.addEventListener("pointerleave", leave);
on("leave", leave);
on("enter", (x) => away && enter(x));

/* Clicking, and dragging to rearrange */
function grab(e, id) {
  if (e.button !== 0) return;
  const { root } = slots.get(id);
  root.setPointerCapture(e.pointerId);
  const can = dock().pinned.includes(id) || state.windows.some((w) => w.app === id);
  drag = { id, can, x0: e.clientX, y0: e.clientY, moving: false, hold: setTimeout(() => menu(id), 650) };
  const end = () => {
    root.removeEventListener("pointerup", end);
    root.removeEventListener("pointercancel", end);
    drop();
  };
  root.addEventListener("pointerup", end);
  root.addEventListener("pointercancel", end);
}

function pull(e) {
  if (!drag.moving) {
    if (Math.hypot(e.clientX - drag.x0, e.clientY - drag.y0) < 7 || drag.menu) return;
    clearTimeout(drag.hold);
    if (!drag.can) return;
    drag.moving = true;
    slots.get(drag.id).root.classList.add("held");
  }
  const { S, left } = rest();
  drag.x = e.clientX - S / 2;
  drag.y = Math.min(0, e.clientY - (innerHeight - FLOOR - S / 2));
  drag.out = drag.y < -S * 1.1;
  const from = items.findIndex((i) => i.id === drag.id);
  const pins = items.filter((i) => i.pin).length;
  const last = items[from].pin ? pins - 1 : pins;
  const slot = Math.floor((e.clientX - left - PAD) / (S + GAP));
  const to = clamp(slot, 0, last);
  // An unpinned app only joins the pinned ones once it's dragged among them.
  if (!drag.out && to !== from && (items[from].pin || slot <= last)) {
    const [it] = items.splice(from, 1);
    it.pin = true;
    items.splice(to, 0, it);
  }
  wake();
}

function drop() {
  const d = drag;
  drag = null;
  clearTimeout(d.hold);
  if (!d.moving) {
    if (!d.menu) activate(d.id);
    return;
  }
  const s = slots.get(d.id);
  s.root.classList.remove("held");
  for (const x of slots.values()) x.gliding = true;
  s.x = d.x;
  if (d.out) {
    s.root.classList.add("gone");
    setTimeout(() => s.root.classList.remove("gone"), 400);
  }
  patch({ dock: { pinned: items.filter((i) => i.pin && !(d.out && i.id === d.id)).map((i) => i.id) } });
  leave();
  wake();
}

function activate(id) {
  if (id === WEATHER) return menu(id, "weather");
  if (id === "orchard:launchpad") return call("view_toggle", { view: "launchpad" });
  if (id === "orchard:settings") return call("settings_open", { pane: "appearance" });
  if (id === TRASH) return call("open", { what: "shell:RecycleBinFolder" });
  if (id === DOWNLOADS) return call("open", { what: "shell:Downloads" });
  if (state.windows.some((w) => w.app === id)) return call("app_do", { app: id, action: "show" });
  startBounce(id);
  call("launch", { id });
}

function startBounce(id) {
  if (!dock().bounce) return;
  slots.get(id)?.root.classList.add("starting");
  clearTimeout(starting.get(id));
  starting.set(id, setTimeout(() => stopBounce(id), 8000));
}
/** Lets the current hop land instead of cutting it off mid-air. */
function stopBounce(id) {
  clearTimeout(starting.get(id));
  starting.delete(id);
  const s = slots.get(id);
  if (!s?.root.classList.contains("starting")) return;
  s.lift.addEventListener("animationiteration", () => s.root.classList.remove("starting"), { once: true });
}

function menu(id, kind = `dock:${id}`) {
  if (drag) drag.menu = true;
  const g = layout();
  const b = g.boxes[items.findIndex((it) => it.id === id)];
  if (!b) return;
  frozen = pointer;
  call("popover_open", { kind, anchor: { center: b.x + b.w / 2, bottom: state.screen.h - FLOOR - b.h - 6 } });
  wake();
}
on("popover-closed", () => {
  if (frozen === null) return;
  frozen = null;
  leave();
});
on("launching", startBounce);

let look = "";
watch(["windows", "apps"], build);
watch(["settings", "dark"], () => {
  const { apps, iconStyle, iconTint, accent } = state.settings;
  const now = JSON.stringify([apps, iconStyle, iconTint, accent, state.dark]);
  if (look && now !== look) restyle();
  look = now;
  build();
  maybeHide(0);
});
watch(["weather"], () => slots.get(WEATHER)?.lift.replaceChildren(draw(WEATHER)));
watch(["system"], () => slots.get(TRASH)?.lift.replaceChildren(appIcon(TRASH)));
addEventListener("resize", wake);
// The calendar and clock icons show the real date and time.
setInterval(() => {
  for (const [id, s] of slots) if (/calendar|alarms/i.test(id)) s.lift?.replaceChildren(draw(id));
}, 30000);

await boot(() => {
  document.body.append(stage);
  stage.append(bar, label);
});
