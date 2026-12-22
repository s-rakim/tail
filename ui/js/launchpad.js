import { boot, call, h, on, say, state, watch } from "./core.js";
import { appIcon, nameOf } from "./icons.js";
import { symbol } from "./symbols.js";

const input = h("input", { type: "text", placeholder: "Search", spellcheck: "false", autocomplete: "off", "aria-label": "Search apps" });
const pages = h("div.pages");
const dots = h("nav.dots", { "aria-label": "Pages" });
const pad = h("main.pad", null, h("label.find", null, symbol("search"), input), pages, dots);

let stale = true;
let page = 0;

const close = () => call("view_close", { view: "launchpad" });

function shape() {
  return { cols: innerWidth < 900 ? 5 : 7, rows: innerHeight < 720 ? 4 : 5 };
}

async function start(id) {
  await close();
  if (id === "orchard:settings") return call("settings_open", { pane: "appearance" });
  say("launching", id);
  call("launch", { id });
}

function draw() {
  stale = false;
  const q = input.value.trim().toLowerCase();
  const { cols, rows } = shape();
  const ids = [...state.apps.map((a) => a.id), "orchard:settings"];
  const found = ids
    .map((id) => ({ id, name: nameOf(id) }))
    .filter((a) => !q || a.name.toLowerCase().includes(q))
    .sort((a, b) => (q ? b.name.toLowerCase().startsWith(q) - a.name.toLowerCase().startsWith(q) : 0) || a.name.localeCompare(b.name));
  const size = cols * rows;
  const count = Math.max(1, Math.ceil(found.length / size));
  pages.style.setProperty("--cols", cols);
  pages.style.setProperty("--rows", rows);
  pages.replaceChildren(...Array.from({ length: count }, (_, p) => h("div.page", null,
    found.slice(p * size, (p + 1) * size).map(({ id, name }) => {
      const cell = h("button.cell", { onclick: () => start(id) }, h("span.icon", null, appIcon(id)), h("span", null, name));
      cell.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        close();
        call("settings_open", { pane: `apps:${id}` });
      });
      return cell;
    }),
    !found.length && h("p.empty", null, `No apps match “${input.value.trim()}”`))));
  dots.replaceChildren(...(count > 1 ? Array.from({ length: count }, (_, p) => h("button", { "aria-label": `Page ${p + 1}`, onclick: () => turnTo(p) }, h("i"))) : []));
  page = 0;
  mark();
}

function mark() {
  [...dots.children].forEach((d, i) => d.setAttribute("aria-current", i === page));
}
function turnTo(p) {
  page = Math.max(0, Math.min(pages.children.length - 1, p));
  pages.scrollTo({ left: page * innerWidth, behavior: "smooth" });
  mark();
}
pages.addEventListener("scrollend", () => {
  page = Math.round(pages.scrollLeft / innerWidth);
  mark();
});

// One notch of the wheel is one page, however chatty the mouse is.
let wheeled = 0;
addEventListener("wheel", (e) => {
  if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
  const now = performance.now();
  if (now - wheeled < 380 || Math.abs(e.deltaY) < 8) return;
  wheeled = now;
  turnTo(page + Math.sign(e.deltaY));
}, { passive: true });

input.addEventListener("input", draw);
addEventListener("keydown", (e) => {
  const cells = [...(pages.children[page]?.querySelectorAll(".cell") ?? [])];
  const at = cells.indexOf(document.activeElement);
  const { cols } = shape();
  if (e.key === "Escape") {
    if (!input.value) return close();
    input.value = "";
    draw();
    input.focus();
  } else if (e.key === "Enter" && document.activeElement === input) cells[0]?.click();
  else if (e.key === "PageDown" || e.key === "PageUp") turnTo(page + (e.key === "PageDown" ? 1 : -1));
  else if (e.key.startsWith("Arrow") && (at >= 0 || e.key === "ArrowDown")) {
    const to = at < 0 ? 0 : at + { ArrowRight: 1, ArrowLeft: -1, ArrowDown: cols, ArrowUp: -cols }[e.key];
    if (to < 0) input.focus();
    else cells[to]?.focus();
  } else {
    if (e.key.length === 1 && !e.ctrlKey && document.activeElement !== input) input.focus();
    return;
  }
  e.preventDefault();
});
pad.addEventListener("click", (e) => !e.target.closest("button, label") && close());

on("shown", () => {
  if (input.value || stale) {
    input.value = "";
    draw();
  }
  turnTo(0);
  pad.classList.remove("fresh");
  void pad.offsetWidth; // restarts the entrance
  pad.classList.add("fresh");
  input.focus();
});
// Redraw while hidden so opening is instant.
watch(["apps", "settings", "dark"], () => {
  stale = true;
  requestIdleCallback(() => stale && !input.value && draw());
});
addEventListener("resize", draw);

await boot(() => {
  document.body.append(pad);
});
