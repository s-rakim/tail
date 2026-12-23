// Mission Control for the USB stick: every open window, side by side.
import { boot, call, h, on, state, watch } from "./core.js";
import { appIcon, nameOf } from "./icons.js";

const GAP = 34;
const NAME = 30; // room under each window for its title
const board = h("main.board");
const strip = h("nav.spaces", { "aria-label": "Desktops" });
const close = () => call("view_close", { view: "mission" });
let shots = [];
let turn = 0;

const go = async (hwnd) => {
  await close();
  call("window_do", { window: hwnd, action: "focus" });
};

/** Splits windows into rows, then finds the biggest size at which all of them fit. */
function arrange(list) {
  const [W, H] = [innerWidth - 120, innerHeight - 190];
  let best = null;
  for (let rows = 1; rows <= Math.min(5, list.length); rows++) {
    const per = Math.ceil(list.length / rows);
    const lines = Array.from({ length: rows }, (_, i) => list.slice(i * per, (i + 1) * per)).filter((l) => l.length);
    const room = (H - (lines.length - 1) * GAP) / lines.length - NAME;
    // Within a row everything is equally tall, so its width sets the limit.
    const tall = Math.min(room, ...lines.map((l) => (W - (l.length - 1) * GAP) / l.reduce((a, s) => a + s.w / s.h, 0)));
    if (!best || tall > best.tall) best = { lines, tall };
  }
  return best;
}

function draw() {
  const windows = state.windows.map((w) => ({ ...w, ...(shots.find((s) => s.hwnd === w.hwnd) ?? { w: 4, h: 3 }) }));
  if (!windows.length) return board.replaceChildren(h("p.empty", null, "No windows are open"));
  const { lines, tall } = arrange(windows);
  board.replaceChildren(...lines.map((line) => h("div.line", { style: { gap: `${GAP}px` } }, line.map((w) => {
    const high = Math.min(tall, w.picture ? w.h : 220);
    return h("button.shot", { "aria-label": `${nameOf(w.app)}, ${w.title}`, onclick: () => go(w.hwnd) },
      h("span.view", { style: { width: `${(high * w.w) / w.h}px`, height: `${high}px` } }, w.picture ? h("img", { src: w.picture, alt: "" }) : h("span.stand", null, appIcon(w.app))),
      h("span.name", null, h("span.tiny", null, appIcon(w.app)), h("span", null, w.title || nameOf(w.app))));
  }))));
}

/** The desktops, along the top. Picking one slides over to it. */
async function desktops() {
  const s = await call("spaces");
  strip.replaceChildren(...(s && s.count > 1 ? Array.from({ length: s.count }, (_, i) => h("button.space", {
    "aria-current": String(i === s.now),
    onclick: async () => {
      await close();
      call("space_go", { to: i });
    },
  }, `Desktop ${i + 1}`)) : []));
}

on("shown", async () => {
  desktops();
  const mine = ++turn;
  shots = [];
  draw();
  board.classList.remove("fresh");
  void board.offsetWidth; // restarts the entrance
  board.classList.add("fresh");
  const next = (await call("shots")) ?? [];
  if (mine !== turn) return;
  shots = next;
  draw();
  board.querySelector(".shot")?.focus();
});
on("hidden", () => {
  turn++;
  shots = [];
  board.replaceChildren();
});
watch(["windows"], () => board.childElementCount && draw());

board.addEventListener("click", (e) => !e.target.closest(".shot") && close());
addEventListener("keydown", (e) => {
  const all = [...board.querySelectorAll(".shot")];
  const at = all.indexOf(document.activeElement);
  if (e.key === "Escape") close();
  else if (e.key.startsWith("Arrow") && all.length) all.at((at + (["ArrowRight", "ArrowDown"].includes(e.key) ? 1 : -1)) % all.length).focus();
  else return;
  e.preventDefault();
});

await boot(() => {
  document.body.append(board, strip);
});
