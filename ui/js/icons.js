// Draws app icons: the system's own art on a plate, or ours for the built-in apps,
// in whichever style the user picked for everything or for that one app.
import { call, h, luma, mix, state } from "./core.js";
import { markup } from "./symbols.js";

/** Friendlier names for things the system calls something else. */
const RENAMED = { "Microsoft.Windows.Explorer": "Finder", "org.gnome.Nautilus.desktop": "Finder", "org.gnome.Ptyxis.desktop": "Terminal", "org.gnome.Loupe.desktop": "Pictures", "org.gnome.clocks.desktop": "Clock", "org.gnome.Papers.desktop": "Documents", "net.nokyan.Resources.desktop": "Task Manager", "mpv.desktop": "Player", "xfce4-screenshooter.desktop": "Screenshot", "xfce-display-settings.desktop": "Displays", "xfce-mouse-settings.desktop": "Mouse and Touchpad", "org.pulseaudio.pavucontrol.desktop": "Sound", "blueman-manager.desktop": "Bluetooth", "nm-connection-editor.desktop": "Network", "orchard:launchpad": "Launchpad", "orchard:settings": "System Settings", "orchard:trash": "Trash", "orchard:downloads": "Downloads" };

const svg = (body) => `<svg viewBox="0 0 100 100" xmlns="http://www.w3.org/2000/svg">${body}</svg>`;

/* Each drawing takes a main color and a quieter one, so every icon style can
   recolor it. `plate` is its everyday background. */
const ART = {
  finder: {
    plate: ["#5cc4ff", "#1273ea"],
    draw: (a, b, ink) => `<path d="M19 33a7 7 0 0 1 7-7h14.500c2 0 3.900.8 5.300 2.200l4.200 4.300H74a7 7 0 0 1 7 7V44H19z" fill="${b}"/>
      <rect x="19" y="37" width="62" height="38" rx="7.500" fill="${a}"/>
      <path d="M39.500 48.500v5M60.500 48.500v5" stroke="${ink}" stroke-width="4" stroke-linecap="round"/>
      <path d="M37 60.500c7.500 6.600 18.500 6.600 26 0" stroke="${ink}" stroke-width="4" stroke-linecap="round" fill="none"/>`,
    ink: "#1565d8",
  },
  launchpad: {
    plate: ["#f7f7fa", "#d5d7de"],
    colors: ["#ff5f57", "#ff9f0a", "#ffd21f", "#34c759", "#22c7c0", "#0a84ff", "#5e5ce6", "#bf5af2", "#ff5fa2"],
    draw: (a, b, _, own) => Array.from({ length: 9 }, (_, i) =>
      `<rect x="${22.500 + (i % 3) * 20}" y="${22.500 + Math.floor(i / 3) * 20}" width="15" height="15" rx="4.600" fill="${own ? own[i] : i % 2 ? b : a}"/>`).join(""),
  },
  settings: {
    plate: ["#a9adb6", "#63666f"],
    draw: (a, b) => {
      const teeth = Array.from({ length: 12 }, (_, i) => `<rect x="46" y="17.500" width="8" height="12" rx="2.400" transform="rotate(${i * 30} 50 50)"/>`).join("");
      return `<g fill="${a}">${teeth}<path fill-rule="evenodd" d="M50 24a26 26 0 1 0 0 52 26 26 0 0 0 0-52zm0 9a17 17 0 1 1 0 34 17 17 0 0 1 0-34z"/></g>
        <g stroke="${b}" stroke-width="4.500" stroke-linecap="round"><path d="M50 50V34M50 50l13.900 8M50 50l-13.900 8"/></g><circle cx="50" cy="50" r="6" fill="${a}"/>`;
    },
  },
  terminal: {
    plate: ["#4a4c52", "#17181b"],
    draw: (a, b) => `<path d="m25 33 16 14.500L25 62" fill="none" stroke="${a}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/><path d="M48 64h25" stroke="${b}" stroke-width="7" stroke-linecap="round"/>`,
  },
  store: {
    plate: ["#46b7ff", "#0b6fe8"],
    draw: (a, b) => `<path d="M38 44V35a12 12 0 0 1 24 0v9" fill="none" stroke="${b}" stroke-width="6" stroke-linecap="round"/><path d="M27 39h46l3.300 32a7 7 0 0 1-7 7.700H30.700a7 7 0 0 1-7-7.700z" fill="${a}"/><path d="M39 50a11 11 0 0 0 22 0" fill="none" stroke="var(--plate-b)" stroke-width="4.500" stroke-linecap="round"/>`,
  },
  calculator: {
    plate: ["#55575d", "#1f2023"],
    draw: (a, b, ink) => `<rect x="25" y="19" width="50" height="14.500" rx="4.500" fill="${b}"/>` +
      Array.from({ length: 9 }, (_, i) => `<circle cx="${32.500 + (i % 3) * 17.500}" cy="${46 + Math.floor(i / 3) * 16.500}" r="6.700" fill="${i % 3 === 2 ? ink : a}"/>`).join(""),
    colors: { a: "#eceef2", b: "#8d9098", ink: "#ff9f0a" },
  },
  notes: {
    plate: ["#ffffff", "#f3f1ea"],
    draw: (a, b, ink) => `<path d="M-5-5h110v32H-5z" fill="${ink}"/><path d="M-5 27h110v3H-5z" fill="#000" fill-opacity=".09"/><g stroke="${b}" stroke-width="4" stroke-linecap="round"><path d="M20 46h60M20 60h60M20 74h36"/></g>`,
    colors: { a: "#fff", b: "#c9c6bc", ink: "#ffcf26" },
  },
  run: {
    plate: ["#72dd8f", "#1fa653"],
    draw: (a, b) => `<path d="M41 31.500c0-2.300 2.500-3.700 4.500-2.500l27 16.800a3 3 0 0 1 0 5l-27 16.800c-2 1.200-4.500-.200-4.500-2.500z" fill="${a}" stroke="${a}" stroke-width="4" stroke-linejoin="round" transform="translate(-4 1.600)"/>`,
  },
  mail: {
    plate: ["#5cc8ff", "#1470ee"],
    draw: (a, b) => `<rect x="18" y="29" width="64" height="43" rx="8.500" fill="${a}"/><path d="m22 35 22.500 18.500a9 9 0 0 0 11 0L78 35" fill="none" stroke="var(--plate-b)" stroke-width="4" stroke-linecap="round"/>`,
  },
  calendar: {
    plate: ["#ffffff", "#f1f1f4"],
    draw: (a, b, ink) => {
      const d = new Date();
      return `<text x="50" y="31" text-anchor="middle" font-family="Inter" font-weight="600" font-size="17" fill="${ink}">${d.toLocaleDateString([], { weekday: "short" })}</text>
        <text x="50" y="79" text-anchor="middle" font-family="Inter" font-weight="400" font-size="52" letter-spacing="-2" fill="${a}">${d.getDate()}</text>`;
    },
    colors: { a: "#1c1c1e", b: "#888", ink: "#ff3b30" },
    inkOnPlate: true,
  },
  photos: {
    plate: ["#ffffff", "#ececf1"],
    draw: (a, b, ink) => `<rect x="17" y="22" width="66" height="56" rx="10" fill="${b}"/><circle cx="64" cy="38" r="7.500" fill="${ink}"/><path d="M17 66.500 35.500 47a5 5 0 0 1 7.200 0L58 63l5-4.600a5 5 0 0 1 6.800.1L83 71v-3a10 10 0 0 1-10 10H27a10 10 0 0 1-10-10z" fill="${a}"/>`,
    colors: { a: "#33b26b", b: "#7fd0ff", ink: "#ffd43b" },
  },
  camera: {
    plate: ["#e9eaee", "#b9bcc5"],
    draw: (a, b, ink) => `<path d="M24 34h11l5-8h20l5 8h11a7 7 0 0 1 7 7v26a7 7 0 0 1-7 7H24a7 7 0 0 1-7-7V41a7 7 0 0 1 7-7z" fill="${a}"/><circle cx="50" cy="53" r="14.500" fill="${b}"/><circle cx="50" cy="53" r="8.500" fill="${ink}"/>`,
    colors: { a: "#3a3c43", b: "#9aa0ad", ink: "#22365e" },
  },
  clock: {
    plate: ["#3b3c42", "#101113"],
    draw: (a, b, ink) => {
      const d = new Date();
      const m = d.getMinutes() * 6;
      const hh = (d.getHours() % 12) * 30 + m / 12;
      return `<circle cx="50" cy="50" r="34" fill="${a}"/><g stroke="${b}" stroke-linecap="round"><path d="M50 50V31" stroke-width="5" transform="rotate(${hh} 50 50)"/><path d="M50 50V24" stroke-width="3.400" transform="rotate(${m} 50 50)"/></g><circle cx="50" cy="50" r="3.600" fill="${ink}"/>`;
    },
    colors: { a: "#fff", b: "#1c1c1e", ink: "#ff9f0a" },
  },
  weather: {
    plate: ["#3fa2f7", "#1b5fc9"],
    draw: (a, b, ink) => `<circle cx="40" cy="40" r="15.500" fill="${ink}"/><path d="M36 73a14 14 0 0 1-1.500-28A19 19 0 0 1 71 48.500 12.500 12.500 0 0 1 69.500 73z" fill="${a}"/>`,
    colors: { a: "#fff", b: "#cfe6ff", ink: "#ffd43b" },
  },
  music: {
    plate: ["#ff6b81", "#f0264b"],
    draw: (a) => `<path d="M42 67V33.500c0-2 1.300-3.600 3.200-4l22-4.700c2.500-.5 4.800 1.300 4.800 3.900V61" fill="none" stroke="${a}" stroke-width="6"/><ellipse cx="34.500" cy="67.500" rx="10" ry="8" fill="${a}"/><ellipse cx="64.500" cy="61.500" rx="10" ry="8" fill="${a}"/><path d="m42 43 30-6.500" stroke="${a}" stroke-width="7"/>`,
  },
  folder: {
    plate: ["#7fd0ff", "#2c97f0"],
    draw: (a, b, ink) => `<path d="M50 28v31M37 47.500 50 60.500l13-13" fill="none" stroke="${a}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/><path d="M29 73h42" stroke="${a}" stroke-width="7" stroke-linecap="round"/>`,
  },
};

/** The bin stands on its own, without a plate. */
function bin(full, tone) {
  const [body, rim, line] = tone;
  const paper = full ? `<path d="m32 25 9-11 11 8 9-9 8 13z" fill="#fff"/><path d="m41 14 11 8-4 6zM61 13l8 13H57z" fill="#d9dde4"/>` : "";
  return svg(`${paper}<path d="M23 27h54l-6 57a8 8 0 0 1-8 7H37a8 8 0 0 1-8-7z" fill="${body}"/>
    <g stroke="${line}" stroke-width="3.400" stroke-linecap="round"><path d="m38.500 40 2.600 38M50 40v38M61.500 40l-2.600 38"/></g>
    <rect x="18" y="21.500" width="64" height="9.500" rx="4.700" fill="${rim}"/>`);
}

const MATCH = [
  [/^(Microsoft\.Windows\.Explorer|org\.gnome\.Nautilus\.desktop)$/i, "finder"],
  [/^org\.gnome\.Ptyxis\.desktop$/, "terminal"],
  [/^org\.gnome\.TextEditor\.desktop$/, "notes"],
  [/^org\.gnome\.Calculator\.desktop$/, "calculator"],
  [/^org\.gnome\.Loupe\.desktop$/, "photos"],
  [/^xfce4-screenshooter\.desktop$/, "camera"],
  [/^mpv\.desktop$/, "music"],
  [/^org\.gnome\.clocks\.desktop$/, "clock"],
  [/^snap-store_snap-store\.desktop$/, "store"],
  [/^orchard-open\.desktop$/, "run"],
  [/^orchard:launchpad$/, "launchpad"],
  [/^orchard:settings$/, "settings"],
  [/^orchard:downloads$/, "folder"],
  [/immersivecontrolpanel/i, "settings"],
  [/WindowsTerminal|\\cmd\.exe$/i, "terminal"],
  [/WindowsStore/i, "store"],
  [/WindowsCalculator/i, "calculator"],
  [/WindowsNotepad|notepad\.exe$/i, "notes"],
  [/Windows\.Photos/i, "photos"],
  [/WindowsCamera/i, "camera"],
  [/WindowsAlarms/i, "clock"],
  [/BingWeather/i, "weather"],
  [/ZuneMusic/i, "music"],
  [/windowslive\.mail/i, "mail"],
  [/windowslive\.calendar/i, "calendar"],
];

const artFor = (id) => MATCH.find(([re]) => re.test(id))?.[1];
const loaded = new Map();

/** Fetches the system's icon for an app once and remembers it. */
function fetchIcon(id) {
  if (!loaded.has(id)) loaded.set(id, call("icon", { id }));
  return loaded.get(id);
}

export function nameOf(id) {
  const own = state.settings?.apps[id]?.name;
  return own || RENAMED[id] || state.apps.find((a) => a.id === id)?.name || state.windows.find((w) => w.app === id)?.name || id.split(/[\\/]/).pop().replace(/\.exe$/i, "");
}

export const originalName = (id) => RENAMED[id] || state.apps.find((a) => a.id === id)?.name || state.windows.find((w) => w.app === id)?.name || id;

/** Recolors any picture by brightness: dark parts sink, light parts glow. */
function tint(hex) {
  const id = `tint-${hex.slice(1)}`;
  if (!document.getElementById(id)) {
    // A pale color has no room above it, so it becomes the highlight instead.
    const pale = luma(hex) > 0.6;
    const [lo, mid, hi] = pale ? [mix(hex, "#000000", 0.75), mix(hex, "#000000", 0.42), hex] : [mix(hex, "#000000", 0.62), hex, mix(hex, "#ffffff", 0.72)];
    const table = (i) => [lo, mid, hi].map((c) => (parseInt(c.slice(1 + i * 2, 3 + i * 2), 16) / 255).toFixed(3)).join(" ");
    const holder = document.createElement("div");
    holder.innerHTML = `<svg width="0" height="0" style="position:absolute" aria-hidden="true"><filter id="${id}" color-interpolation-filters="sRGB">
      <feColorMatrix values=".3 .59 .11 0 0 .3 .59 .11 0 0 .3 .59 .11 0 0 0 0 0 1 0"/>
      <feComponentTransfer>${["R", "G", "B"].map((c, i) => `<feFunc${c} type="table" tableValues="${table(i)}"/>`).join("")}</feComponentTransfer></filter></svg>`;
    document.body.append(holder.firstElementChild);
  }
  return `url(#${id})`;
}

const shade = (hex) => [mix(hex, "#ffffff", luma(hex) > 0.9 ? 0 : 0.2), mix(hex, "#000000", 0.14)];
const DARK = ["#46474c", "#1b1b1e"];

/** Colors for our own drawings under each style. */
function palette(art, style, tone, glyph) {
  const own = { a: "#fff", b: "rgb(255 255 255 / .62)", ink: art.ink ?? "#fff", ...(Array.isArray(art.colors) ? {} : art.colors) };
  if (glyph) return { a: glyph, b: mix(glyph, "#888888", 0.4), ink: mix(glyph, luma(glyph) > 0.5 ? "#000000" : "#ffffff", 0.55) };
  if (style === "clear") return { a: "#fff", b: "rgb(255 255 255 / .6)", ink: "rgb(80 88 104 / .75)" };
  if (style === "tinted") return { a: mix(tone, "#ffffff", 0.35), b: tone, ink: art.inkOnPlate ? tone : mix(tone, "#000000", 0.55) };
  if (style === "dark") {
    const bright = luma(art.plate[0]) > 0.85;
    if (!bright) return { ...own, a: luma(art.plate[1]) < 0.15 ? own.a : art.plate[0], b: luma(art.plate[1]) < 0.15 ? own.b : art.plate[1] };
    return { a: own.a === "#1c1c1e" ? "#fff" : own.a, b: own.b, ink: own.ink };
  }
  return own;
}

/** Builds an icon element that fills whatever box it's put in. */
export function appIcon(id, extra = {}) {
  const { settings: s } = state;
  const look = { ...s.apps[id], ...extra };
  const style = look.style || s.iconStyle;
  const tone = s.iconTint || s.accent;
  const plate = h("span.plate");
  const el = h("span.app", { "data-look": style, "aria-hidden": "true" }, plate);
  const paint = (pair) => {
    el.style.setProperty("--plate-a", pair[0]);
    el.style.setProperty("--plate-b", pair[1]);
  };
  if (look.scale) el.style.setProperty("--scale", look.scale);

  if (id === "orchard:trash" && !look.symbol && !look.image) {
    el.dataset.bare = "";
    const metal = { clear: ["rgb(255 255 255 / .42)", "rgb(255 255 255 / .7)", "rgb(255 255 255 / .75)"], tinted: [mix(tone, "#000000", 0.45), tone, mix(tone, "#ffffff", 0.4)], dark: ["#4b4d54", "#77797f", "#8d9097"] };
    const own = look.plate ? [look.plate, mix(look.plate, "#ffffff", 0.35), mix(look.plate, "#ffffff", 0.5)] : null;
    plate.innerHTML = bin(state.system.trash > 0, own ?? metal[style] ?? ["#c3c9d3", "#e6e9ee", "#8f97a5"]);
    return el;
  }

  const base = look.plate ? shade(look.plate) : style === "dark" ? DARK : style === "tinted" ? [mix(tone, "#17171a", 0.76), mix(tone, "#0c0c0e", 0.88)] : null;

  if (look.symbol) {
    const plain = look.glyph ?? (style === "tinted" ? mix(tone, "#ffffff", 0.35) : "#ffffff");
    if (style !== "clear" || look.plate) paint(base ?? shade(s.accent));
    plate.innerHTML = svg(`<g transform="translate(50 50) scale(2.300) translate(-12 -12)" class="sym-in" fill="none" stroke="${plain}" stroke-width="1.700" stroke-linecap="round" stroke-linejoin="round" color="${plain}">${markup(look.symbol)}</g>`);
    plate.querySelectorAll(".f").forEach((n) => Object.assign(n.style, { fill: plain, stroke: "none" }));
    if (look.plate) plate.style.background = `linear-gradient(${base[0]}, ${base[1]})`;
    return el;
  }

  const art = !look.image && ART[artFor(id)];
  if (art) {
    paint(base ?? art.plate);
    const c = palette(art, style, tone, look.glyph);
    const colorful = Array.isArray(art.colors) && !look.glyph && (style === "default" || style === "dark") ? art.colors : null;
    plate.innerHTML = svg(art.draw(c.a, c.b, c.ink, colorful));
    if (look.plate) plate.style.background = `linear-gradient(${base[0]}, ${base[1]})`;
    return el;
  }

  const show = (icon) => {
    delete el.dataset.loading;
    if (!icon) {
      paint(base ?? ["#9aa0ab", "#6b707b"]);
      plate.innerHTML = svg(`<text x="50" y="68" text-anchor="middle" font-family="Inter" font-weight="600" font-size="50" fill="#fff">${(nameOf(id)[0] || "?").toUpperCase().replace(/[<&]/g, "")}</text>`);
      return;
    }
    const img = h("img", { src: icon.src, alt: "", draggable: "false" });
    // A plate the user picked should show, so full-bleed art shrinks onto it.
    if (icon.full && !look.plate) el.dataset.full = "";
    if (look.plate) plate.style.background = `linear-gradient(${base[0]}, ${base[1]})`;
    else if (base) paint(base);
    else if (icon.luma > 0.86) paint([mix(icon.color, "#000000", 0.55), mix(icon.color, "#000000", 0.75)]);
    if (look.glyph) img.style.filter = tint(look.glyph);
    else if (style === "tinted") img.style.filter = tint(tone);
    plate.replaceChildren(img);
  };
  if (look.image) {
    show({ src: look.image, full: true, color: "#888888", luma: 0.5 });
  } else {
    el.dataset.loading = "";
    fetchIcon(id).then(show);
  }
  return el;
}
