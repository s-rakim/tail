import { boot, call, clock, h, minutes, on, slider, state, watch } from "./core.js";
import { symbol } from "./symbols.js";

/* What the island can show, and how big it gets for each: width, height, radius. */
const SIZE = {
  notch: { rest: [190, 32, 11], media: [264, 32, 11], timer: [276, 32, 11], level: [330, 44, 18], note: [330, 42, 17], player: [384, 194, 32], idle: [360, 134, 30], countdown: [330, 104, 30] },
  pill: { rest: [118, 24, 12], media: [206, 24, 12], timer: [150, 24, 12], level: [290, 36, 18], note: [270, 34, 17], player: [380, 184, 38], idle: [350, 118, 32], countdown: [320, 84, 40] },
};

const island = h("section.island", { "aria-label": "Dynamic Island" });
const moon = h("button.moon", { "aria-label": "Pause or resume timer", tabindex: "-1" });
const views = {};
const view = (name, cls, ...inner) => {
  views[name] = h("div", { class: `view ${cls}` }, ...inner);
  island.append(views[name]);
  return views[name];
};

let hover = false;
let flash = null; // a passing message: volume, brightness, power
let flashTimer = 0;
let timer = null; // { end, total, left when paused }
let shown = "";
let shownSplit = false;
let pausedAt = 0;

const bars = () => h("div.bars", { "aria-hidden": "true" }, h("i"), h("i"), h("i"), h("i"));
const ring = () => {
  const box = h("span");
  box.innerHTML = `<svg class="ring" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8"/><circle cx="10" cy="10" r="8" pathLength="100"/></svg>`;
  return box.firstChild;
};
const button = (cls, name, label, act) => h("button", { class: cls, "aria-label": label, tabindex: "-1", onclick: act }, symbol(name));
const media = (action, value) => call("media_do", { action, value });

/* Now playing */
const smallArt = h("div.art");
const bigArt = h("div.art");
const title = h("b");
const artist = h("span");
const elapsed = h("span.num");
const length = h("span.num");
const seek = slider(0, (v) => media("seek", (v / 1000) * (state.media?.duration ?? 0)), { max: "1000", "aria-label": "Position", tabindex: "-1" });
const toggle = button("key wide", "play", "Play or pause", () => media("toggle"));
let heard = 0; // when we last got a position from Rust

view("rest", "none");
view("media", "compact", smallArt, bars());
view("player", "player",
  bigArt,
  h("div.words", null, title, artist),
  bars(),
  h("div.seek", null, elapsed, seek, length),
  h("div.keys", null, button("key", "previous", "Previous", () => media("previous")), toggle, button("key", "next", "Next", () => media("next"))));

/* Levels and notices */
const levelIcon = h("span");
const meter = h("i");
const levelText = h("span.num");
view("level", "level", levelIcon, h("div.meter", null, meter), levelText);
const noteText = h("span");
const noteValue = h("span.num");
view("note", "note", noteText, noteValue);

/* Resting, opened */
const bigClock = h("b.num");
const today = h("span");
view("idle", "idle",
  h("header", null, bigClock, today),
  h("div.chips", { role: "group", "aria-label": "Start a timer" },
    ...[5, 15, 25, 60].map((m) => h("button.btn.num", { tabindex: "-1", "aria-label": `Start a ${m} minute timer`, onclick: () => startTimer(m * 60) }, m === 60 ? "1 hr" : `${m} min`))));

/* Timer */
const smallRing = ring();
const smallLeft = h("span.num");
view("timer", "compact", smallRing, smallLeft);
const bigLeft = h("b.num");
const pauseButton = button("round go", "pause", "Pause or resume timer", pauseTimer);
view("countdown", "countdown", pauseButton, button("round", "close", "Cancel timer", stopTimer), bigLeft);
const moonRing = ring();
moon.append(moonRing);
moon.addEventListener("click", pauseTimer);

function startTimer(seconds) {
  timer = { end: Date.now() + seconds * 1000, total: seconds, left: null };
  hover = false;
  tick();
  render();
}
function pauseTimer() {
  if (!timer) return;
  if (timer.left === null) timer.left = remaining();
  else {
    timer.end = Date.now() + timer.left * 1000;
    timer.left = null;
  }
  render();
}
function stopTimer() {
  timer = null;
  render();
}
const remaining = () => timer.left ?? Math.max(0, (timer.end - Date.now()) / 1000);

function tick() {
  if (timer) {
    const left = remaining();
    if (left <= 0) {
      timer = null;
      call("chime");
      say({ kind: "note", tone: "", icon: "bell", text: "Timer finished", value: "" }, 6000);
    } else {
      smallLeft.textContent = bigLeft.textContent = minutes(Math.ceil(left));
      for (const r of [smallRing, moonRing]) r.style.setProperty("--v", (left / timer.total) * 100);
    }
  }
  const m = state.media;
  if (m) {
    const at = Math.min(m.duration || Infinity, m.position + (m.playing ? (performance.now() - heard) / 1000 : 0));
    elapsed.textContent = minutes(at);
    length.textContent = m.duration ? `-${minutes(m.duration - at)}` : "";
    seek.show(m.duration ? (at / m.duration) * 1000 : 0);
  }
  const now = new Date();
  bigClock.textContent = clock(now, state.settings.menubar);
  today.textContent = now.toLocaleDateString([], { weekday: "long", month: "long", day: "numeric" });
  // A song that's been paused for a while stops taking up room.
  if (shown === "media" && pick() !== "media") render();
}

function say(what, ms = 1600) {
  flash = what;
  clearTimeout(flashTimer);
  flashTimer = setTimeout(() => {
    flash = null;
    render();
  }, ms);
  render();
}

function pick() {
  const song = state.settings.island.media && state.media;
  if (flash) return flash.kind;
  if (hover) return song ? "player" : timer ? "countdown" : "idle";
  if (song && (song.playing || (!timer && Date.now() - pausedAt < 30000))) return "media";
  return timer ? "timer" : "rest";
}

function render() {
  const { style } = state.settings.island;
  document.body.classList.toggle("notch", style === "notch");
  document.body.classList.toggle("pill", style === "pill");
  const name = pick();
  const [w, hh, r] = SIZE[style][name];
  const [oldW, oldH] = SIZE[style][shown] ?? [0, 0];
  island.style.setProperty("--w", `${w}px`);
  island.style.setProperty("--h", `${hh}px`);
  island.style.setProperty("--r", `${r}px`);
  if (name !== shown) island.classList.toggle("small", w * hh < oldW * oldH);
  island.classList.toggle("big", hh > 60);
  for (const [k, el] of Object.entries(views)) {
    el.classList.toggle("on", k === name);
    el.inert = k !== name;
  }
  const split = Boolean(timer) && name === "media";
  moon.classList.toggle("on", split);
  if (flash?.kind === "level") {
    levelIcon.replaceChildren(symbol(flash.icon));
    meter.style.setProperty("--v", `${flash.value * 100}%`);
    levelText.textContent = Math.round(flash.value * 100);
  }
  if (flash?.kind === "note") {
    views.note.classList.toggle("good", flash.tone === "good");
    views.note.classList.toggle("bad", flash.tone === "bad");
    noteText.replaceChildren(flash.text);
    noteValue.replaceChildren(flash.value, symbol(flash.icon));
  }
  if (timer) pauseButton.replaceChildren(symbol(timer.left === null ? "pause" : "play"));
  if (shown !== name || split !== shownSplit) {
    const extra = split ? 40 : 0;
    // A touch generous, and right up to the screen edge so it's easy to hit.
    const x = (innerWidth - w - extra) / 2 - 4;
    call("set_hits", { view: "island", rects: [[x, 0, w + extra + 8, hh + (style === "pill" ? 7 : 3)]] });
  }
  shown = name;
  shownSplit = split;
}

/** Picks a lively color out of the cover for the little bars. */
async function toneOf(src) {
  if (!src) return "#fff";
  const img = new Image();
  img.src = src;
  await img.decode();
  const ctx = new OffscreenCanvas(12, 12).getContext("2d");
  ctx.drawImage(img, 0, 0, 12, 12);
  const { data } = ctx.getImageData(0, 0, 12, 12);
  let best = [-1, 255, 255, 255];
  for (let i = 0; i < data.length; i += 4) {
    const [r, g, b] = data.slice(i, i + 3);
    const score = (Math.max(r, g, b) - Math.min(r, g, b)) * Math.max(r, g, b);
    if (score > best[0]) best = [score, r, g, b];
  }
  const lift = 241 / Math.max(best[1], best[2], best[3], 1);
  return `rgb(${best.slice(1).map((v) => Math.round(v * lift + 14)).join(" ")})`;
}

let cover = null;
let wasPlaying = false;
function drawMedia() {
  const m = state.media;
  heard = performance.now();
  island.classList.toggle("playing", Boolean(m?.playing));
  if (wasPlaying && !m?.playing) pausedAt = Date.now();
  wasPlaying = Boolean(m?.playing);
  if (m) {
    title.textContent = m.title;
    artist.textContent = m.artist;
    toggle.replaceChildren(symbol(m.playing ? "pause" : "play"));
    if (cover !== m.art) {
      cover = m.art;
      for (const a of [smallArt, bigArt]) a.style.backgroundImage = m.art ? `url("${m.art}")` : "";
      toneOf(m.art).then((c) => island.style.setProperty("--tone", c));
    }
  }
  tick();
  render();
}

let leaving = 0;
island.addEventListener("pointerenter", () => {
  clearTimeout(leaving);
  hover = true;
  if (flash?.kind !== "level") flash = null;
  render();
});
function leave() {
  if (!hover || island.matches(":active")) return;
  clearTimeout(leaving);
  leaving = setTimeout(() => {
    hover = false;
    render();
  }, 180);
}
island.addEventListener("pointerleave", leave);
on("leave", leave);

on("audio", ({ audio, show }) => {
  if (!show || !audio || !state.settings?.island.levels) return;
  const v = audio.muted ? 0 : audio.level;
  say({ kind: "level", icon: v === 0 ? "volume0" : v < 0.5 ? "volume1" : "volume2", value: v });
});
on("timer", startTimer);

let power = null;
function drawPower() {
  const b = state.system.battery;
  if (b && power && state.settings.island.battery) {
    if (b.plugged && !power.plugged) say({ kind: "note", tone: "good", icon: "bolt", text: "Charging", value: `${b.percent}%` }, 2600);
    else if (!b.plugged && b.percent <= 20 && power.percent > 20) say({ kind: "note", tone: "bad", icon: "bolt", text: "Low battery", value: `${b.percent}%` }, 5000);
  }
  power = b;
}

watch(["settings"], () => {
  shown = "";
  render();
});
watch(["media"], drawMedia);
watch(["system"], drawPower);

await boot(() => {
  document.body.append(island, moon);
  setInterval(tick, 250);
});
