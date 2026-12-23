// Talks to the Rust side, keeps a copy of its state, and paints the theme.
const tauri = window.__TAURI__;
export const native = Boolean(tauri);

const bridge = native
  ? {
      call: tauri.core.invoke,
      on: (event, fn) => tauri.webviewWindow.getCurrentWebviewWindow().listen(event, (e) => fn(e.payload)),
      say: tauri.event.emit,
    }
  : (await import("../dev/demo.js")).bridge;

export const { on, say } = bridge;

// WebKit leaves this one out.
globalThis.requestIdleCallback ??= (fn) => setTimeout(fn, 120);

/** Calls Rust. Failures are logged rather than thrown, so no button can jam. */
export async function call(name, args) {
  try {
    return await bridge.call(name, args);
  } catch (error) {
    console.error(name, error);
    return undefined;
  }
}

/** Like `call`, but hands you the error message to show. */
export async function attempt(name, args) {
  try {
    return { value: await bridge.call(name, args) };
  } catch (error) {
    return { error: String(error?.message ?? error) };
  }
}

export const state = { os: "windows", keeps: true, finder: "", settings: null, dark: false, apps: [], windows: [], media: null, audio: null, system: {}, weather: [], tray: [], screen: { w: innerWidth, h: innerHeight } };

/** True on the USB stick, where Orchard is the whole desktop and not a guest on Windows. */
export const isLive = () => state.os === "linux";
/** True when everything is gone after a restart. */
export const forgets = () => isLive() && !state.keeps;

const watchers = [];
/** Runs `fn` now-ish and whenever one of the named parts of state changes. */
export function watch(keys, fn) {
  watchers.push([keys, fn]);
}
function changed(...keys) {
  for (const [want, fn] of watchers) if (want.some((k) => keys.includes(k))) fn();
}

export const patch = (change) => call("settings_patch", { patch: change });

/** Loads state, follows it, then hands over to the page. */
export async function boot(start) {
  const wire = {
    windows: "windows", media: "media", system: "system", apps: "apps", screen: "screen", dark: "dark", weather: "weather", tray: "tray",
  };
  for (const [event, key] of Object.entries(wire)) {
    on(event, (value) => {
      state[key] = value;
      if (key === "dark" || key === "screen") paint();
      changed(key);
    });
  }
  on("audio", ({ audio }) => {
    state.audio = audio;
    changed("audio");
  });
  on("settings", ({ settings, dark }) => {
    Object.assign(state, { settings, dark });
    paint();
    changed("settings", "dark");
  });
  on("backdrop", setBackdrop);
  Object.assign(state, await call("state"));
  paint();
  await start();
  changed("settings", "dark", "windows", "media", "system", "apps", "audio", "screen", "weather", "tray");
  await setBackdrop(await call("backdrop"));
  call("ready", { view: location.pathname.match(/(\w+)\.html/)?.[1] ?? "" });
}

function paint() {
  const { settings: s, dark, screen } = state;
  const root = document.documentElement;
  root.toggleAttribute("data-dark", dark);
  root.toggleAttribute("data-still", s.motion === false);
  const set = (k, v) => root.style.setProperty(k, v);
  set("--accent", s.accent);
  // Inter is what the stylesheet starts with, after the Mac's own.
  if (s.font && s.font !== "Inter") set("--font", `"${s.font}", "Inter", sans-serif`);
  else root.style.removeProperty("--font");
  set("--on-accent", luma(s.accent) > 0.62 ? "#1c1c1e" : "#fff");
  set("--accent-text", dark ? mix(s.accent, "#ffffff", 0.35) : mix(s.accent, "#000000", luma(s.accent) > 0.5 ? 0.45 : 0.2));
  set("--glass", s.glass);
  set("--sw", `${screen.w}px`);
  set("--sh", `${screen.h}px`);
}

async function setBackdrop(b) {
  const root = document.documentElement;
  if (!b) {
    root.style.removeProperty("--wall");
    return;
  }
  root.style.setProperty("--wall-sharp", `url("${b.sharp}")`);
  root.style.setProperty("--wall", `url("${await vivid(b.blur)}")`);
  // Dark lettering on a bright sky, white on anything else.
  root.dataset.menu = b.top > 0.6 ? "dark" : "light";
}

let lastBlob;
/** Real glass picks up color from what's behind it, so lift the saturation. */
async function vivid(src) {
  const img = new Image();
  img.src = src;
  await img.decode();
  const canvas = new OffscreenCanvas(img.width, img.height);
  const ctx = canvas.getContext("2d");
  if ("filter" in ctx) ctx.filter = "saturate(1.55)";
  ctx.drawImage(img, 0, 0);
  if (!("filter" in ctx)) saturate(ctx, img.width, img.height, 1.55);
  const url = URL.createObjectURL(await canvas.convertToBlob({ type: "image/webp", quality: 0.92 }));
  if (lastBlob) setTimeout(URL.revokeObjectURL, 1000, lastBlob);
  return (lastBlob = url);
}

/** The same thing by hand, for browsers whose canvas has no filters. */
function saturate(ctx, w, hh, by) {
  const image = ctx.getImageData(0, 0, w, hh);
  const d = image.data;
  for (let i = 0; i < d.length; i += 4) {
    const grey = 0.213 * d[i] + 0.715 * d[i + 1] + 0.072 * d[i + 2];
    for (let k = i; k < i + 3; k++) d[k] = grey + (d[k] - grey) * by;
  }
  ctx.putImageData(image, 0, 0);
}

/** Lines an element's glass up with the desktop. `origin` is this window's
 *  top-left corner on screen. */
export function seat(el, origin, x = null, y = null) {
  if (x === null) {
    const box = el.getBoundingClientRect();
    [x, y] = [box.left, box.top];
  }
  el.style.setProperty("--gx", `${origin.x + x}px`);
  el.style.setProperty("--gy", `${origin.y + y}px`);
}

/** h("button.big", { onclick }, "Text", child) */
export function h(tag, props, ...children) {
  const [name, ...classes] = tag.split(".");
  const el = document.createElement(name || "div");
  if (classes.length) el.className = classes.join(" ");
  for (const [k, v] of Object.entries(props ?? {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "style" && typeof v === "object") for (const [p, x] of Object.entries(v)) el.style.setProperty(p, x);
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k in el && !["list", "style"].includes(k) && typeof v !== "string") el[k] = v;
    else el.setAttribute(k, v === true ? "" : v);
  }
  el.append(...children.flat(9).filter((c) => c !== null && c !== undefined && c !== false));
  return el;
}

addEventListener("pointermove", (e) => {
  const glass = e.target.closest?.(".glass");
  if (!glass || state.settings?.motion === false) return;
  const at = glass.getBoundingClientRect();
  glass.style.setProperty("--mx", `${e.clientX - at.left}px`);
  glass.style.setProperty("--my", `${e.clientY - at.top}px`);
}, { passive: true });

export const glassy = (tag, props, ...children) => h(`${tag}.glass`, props, h("span.rim"), ...children);

function channels(hex) {
  const n = parseInt(hex.slice(1), 16);
  return [n >> 16, (n >> 8) & 255, n & 255];
}
export function mix(a, b, t) {
  const [x, y] = [channels(a), channels(b)];
  return `#${x.map((v, i) => Math.round(v + (y[i] - v) * t).toString(16).padStart(2, "0")).join("")}`;
}
export function luma(hex) {
  const [r, g, b] = channels(hex);
  return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
}

/** Which symbol stands for a forecast. */
export const skyIcon = ({ sky, day = true }) => ({ clear: day ? "sun" : "moon", partly: day ? "partly" : "partlynight", cloudy: "cloud", fog: "fog", rain: "rain", snow: "snow", storm: "storm" })[sky];
export const degrees = (t) => `${Math.round(t) || 0}°`;

export const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

export function clock(date, { clock24, seconds } = {}) {
  return date
    .toLocaleTimeString([], { hour: "numeric", minute: "2-digit", second: seconds ? "2-digit" : undefined, hour12: !clock24 })
    .replace(/\s/g, "\u00a0");
}

export function minutes(total) {
  const t = Math.max(0, Math.round(total));
  const [hh, mm, ss] = [Math.floor(t / 3600), Math.floor((t % 3600) / 60), t % 60];
  const two = (n) => String(n).padStart(2, "0");
  return hh ? `${hh}:${two(mm)}:${two(ss)}` : `${mm}:${two(ss)}`;
}

/** Keeps a slider's filled part in step and reports moves at a sane rate. */
export function slider(value, onmove, props = {}) {
  let waiting = null;
  let queued = false;
  const flush = async () => {
    queued = true;
    while (waiting !== null) {
      const v = waiting;
      waiting = null;
      await onmove(v);
      await new Promise((r) => setTimeout(r, 40));
    }
    queued = false;
  };
  const el = h("input.slider", { type: "range", min: "0", max: "100", step: "1", ...props });
  const fill = () => el.style.setProperty("--v", `${((el.value - el.min) / (el.max - el.min)) * 100}%`);
  el.value = value;
  fill();
  el.addEventListener("input", () => {
    fill();
    waiting = Number(el.value);
    if (!queued) flush();
  });
  el.show = (v) => {
    if (el.matches(":active")) return;
    el.value = v;
    fill();
  };
  return el;
}
