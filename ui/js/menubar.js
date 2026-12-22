import { boot, call, clock, degrees, glassy, h, on, seat, skyIcon, state, watch } from "./core.js";
import { nameOf } from "./icons.js";
import { symbol } from "./symbols.js";

let open = null;

function item(kind, props, ...content) {
  const el = h("button", { class: "item", "aria-haspopup": "menu", "aria-expanded": "false", "data-kind": kind, tabindex: "-1", ...props }, ...content);
  const show = () => {
    const box = el.getBoundingClientRect();
    // Menus hang from the item's left edge; panels on the right hang from the right.
    call("popover_open", { kind, anchor: { left: box.left, right: box.right, y: 34, side: el.closest(".end") ? "end" : "start" } });
  };
  el.addEventListener("pointerdown", (e) => e.button === 0 && show());
  // Once one menu is open, sliding along the bar opens the others.
  el.addEventListener("pointerenter", () => open && open !== kind && show());
  return el;
}

const plain = (label, name, act) => h("button", { class: "item", "aria-label": label, title: label, tabindex: "-1", onclick: act }, symbol(name));

const appName = item("app", { class: "item app-name" }, "Finder");
const battery = item("battery", { "aria-label": "Battery" });
const network = item("wifi", { "aria-label": "Network" });
const weather = item("weather", { class: "item num", "aria-label": "Weather" });
const time = item("calendar", { class: "item num", "aria-label": "Date and time" });
const hidden = item("tray", { "aria-label": "Hidden apps", title: "Hidden apps" }, symbol("hidden"));
const kept = h("span.kept");
const strip = glassy("div", { class: "strip glass" });

function drawClock() {
  const { menubar } = state.settings;
  const now = new Date();
  const day = now.toLocaleDateString([], { weekday: "short", month: "short", day: "numeric" }).replace(/,/g, "");
  time.textContent = `${menubar.date ? `${day}\u2002` : ""}${clock(now, menubar)}`;
}

function drawStatus() {
  const { battery: b, network: n } = state.system;
  battery.hidden = !b;
  if (b) {
    const cell = h("span.battery", { style: { "--p": b.percent } }, h("i"), b.plugged && symbol("bolt"));
    cell.classList.toggle("low", b.percent <= 20 && !b.plugged);
    cell.classList.toggle("power", b.plugged);
    battery.replaceChildren(...(state.settings.menubar.batteryPercent ? [h("span.num", null, `${b.percent}%`)] : []), cell);
  }
  network.replaceChildren(symbol(!n ? "offline" : n.wifi ? "wifi" : "ethernet"));
}

function drawWeather() {
  weather.hidden = !state.settings.weather.menubar;
  const f = state.weather[0]?.forecast;
  weather.replaceChildren(symbol(f ? skyIcon(f) : "partly"), ...(f ? [h("span", null, degrees(f.temp))] : []));
}

/** Hidden apps the user chose to keep in view. */
function drawKept() {
  const { extras } = state.settings.menubar;
  kept.replaceChildren(...state.tray.filter((t) => extras.includes(t.exe)).map((t) => {
    const click = (how) => call("tray_click", { id: t.id, how });
    const el = h("button", { class: "item", "aria-label": t.tip || t.name, title: t.tip || t.name, tabindex: "-1", onclick: () => click("left"), ondblclick: () => click("double") }, t.icon ? h("img", { src: t.icon, alt: "" }) : symbol("window"));
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      click("right");
    });
    return el;
  }));
}

function drawApp() {
  const front = state.windows.find((w) => w.focused);
  appName.textContent = front ? nameOf(front.app) : "Finder";
}

function drawStrip() {
  const { background } = state.settings.menubar;
  strip.hidden = !background;
  document.documentElement.toggleAttribute("data-strip", background);
}

const mark = (kind) => {
  open = kind;
  document.querySelectorAll(".item[data-kind]").forEach((el) => el.setAttribute("aria-expanded", el.dataset.kind === kind));
};
on("popover", ({ kind }) => mark(kind));
on("popover-closed", () => mark(null));

watch(["windows", "settings", "apps"], drawApp);
watch(["system", "settings"], drawStatus);
watch(["weather", "settings"], drawWeather);
watch(["tray", "settings"], drawKept);
watch(["settings"], () => {
  drawStrip();
  drawClock();
});

await boot(() => {
  document.body.append(
    strip,
    h("nav.side", { "aria-label": "Menus" },
      item("apple", { class: "item logo", "aria-label": "Orchard menu" }, symbol("tree")),
      appName,
      ...["File", "Edit", "View", "Window", "Help"].map((n) => item(n.toLowerCase(), null, n))),
    h("nav.side.end", { "aria-label": "Status" },
      hidden,
      kept,
      weather,
      battery,
      network,
      plain("Spotlight", "search", () => call("view_toggle", { view: "spotlight" })),
      item("control", { "aria-label": "Control Center" }, symbol("sliders")),
      time),
  );
  seat(strip, { x: 0, y: 0 }, 0, 0);
  setInterval(drawClock, 1000);
});
