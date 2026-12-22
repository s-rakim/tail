// The wide weather tile at the end of the dock.
import { degrees, h, mix, state } from "./core.js";

const SKY = {
  clear: ["#2f8df0", "#7cc4fb"], partly: ["#3a92ee", "#79bdf5"], cloudy: ["#6f93b5", "#a5bccf"], fog: ["#8697a6", "#b9c4cc"],
  rain: ["#3f5f84", "#6f91b3"], snow: ["#7ea6cc", "#c2d8ea"], storm: ["#2c3a57", "#566a8c"],
};
const NIGHT = { clear: ["#0c1a3d", "#2b4478"], partly: ["#101e42", "#33497a"], cloudy: ["#232d42", "#46536b"] };

/** A cloud whose bottom edge sits on `y`, `s` times its natural 60 wide. */
const cloud = (x, y, s, fill, opacity = 1) =>
  `<path transform="translate(${x} ${y}) scale(${s})" opacity="${opacity}" fill="url(#${fill})" d="M12 0C4 0-1-5-1-11.500c0-6 4.500-10.600 10.300-11.200C11-31 18-37 26.500-37c8 0 15 5 17.700 12.300 1-.2 2-.3 3-.3C54.500-25 60-19.500 60-12.400 60-5.500 54.500 0 47.600 0z"/>`;
const drops = (color) => [[158, 84], [172, 88], [186, 84], [200, 88], [214, 84]].map(([x, y]) => `<path d="M${x} ${y}l-4 9" stroke="${color}" stroke-width="3" stroke-linecap="round"/>`).join("");

function scene(sky, day) {
  const orb = day
    ? `<circle cx="184" cy="38" r="34" fill="#ffd94d" opacity=".22"/><circle cx="184" cy="38" r="21" fill="url(#sun)"/>`
    : `<g fill="#fff"><circle cx="132" cy="22" r="1.500" opacity=".8"/><circle cx="154" cy="42" r="1.100" opacity=".6"/><circle cx="214" cy="18" r="1.300" opacity=".7"/><circle cx="120" cy="58" r="1" opacity=".5"/></g><path d="M194 22a21 21 0 1 0 12 33 17.500 17.500 0 0 1-12-33z" fill="#f4eed8"/>`;
  return {
    clear: orb,
    partly: orb + cloud(158, 83, 1.35, "pale"),
    cloudy: cloud(120, 62, 0.95, "pale", 0.55) + cloud(156, 84, 1.4, "pale"),
    fog: cloud(154, 62, 1.3, "pale", 0.85) + `<g stroke="#fff" stroke-width="5" stroke-linecap="round" opacity=".7"><path d="M140 74h84M156 86h74"/></g>`,
    rain: cloud(152, 74, 1.4, "grey") + drops("#a9d4ff"),
    snow: cloud(152, 72, 1.4, "pale") + `<g fill="#fff">${[[160, 84], [176, 90], [192, 83], [208, 90], [222, 84]].map(([x, y]) => `<circle cx="${x}" cy="${y}" r="3"/>`).join("")}</g>`,
    storm: cloud(152, 70, 1.4, "grey") + `<path d="M192 58l-15 20h10l-6 17 18-23h-10l8-14z" fill="#ffd43b"/>`,
  }[sky];
}

export function weatherTile() {
  const { settings: s, weather } = state;
  const report = weather[0];
  const f = report?.forecast;
  const [sky, day] = f ? [f.sky, f.day] : ["cloudy", true];
  const tone = s.iconTint || s.accent;
  // With nothing to report yet it's still a friendly blue, not a grey sulk.
  const colors = s.iconStyle === "tinted" ? [mix(tone, "#17171a", 0.7), mix(tone, "#17171a", 0.4)]
    : s.iconStyle === "clear" ? ["rgb(255 255 255 / .22)", "rgb(255 255 255 / .42)"]
    : !f ? ["#3f97ec", "#7fbdf3"] : (!day && NIGHT[sky]) || SKY[sky];
  const art = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  art.setAttribute("viewBox", "0 0 230 100");
  art.setAttribute("preserveAspectRatio", "xMaxYMid slice");
  art.innerHTML = `<defs><linearGradient id="pale" x2="0" y2="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#cfe0f3"/></linearGradient>
    <linearGradient id="grey" x2="0" y2="1"><stop stop-color="#dfe7f0"/><stop offset="1" stop-color="#9fb1c6"/></linearGradient>
    <linearGradient id="sun" x2="0" y2="1"><stop stop-color="#ffe46b"/><stop offset="1" stop-color="#ffb627"/></linearGradient></defs>${scene(sky, day)}`;
  return h("span.sky-tile", { style: { "--a": colors[0], "--b": colors[1] }, "data-look": s.iconStyle },
    art,
    h("span.reading", null,
      h("b.num", null, f ? degrees(f.temp) : "—"),
      h("span", null, report ? report.place.name : "Add a place")));
}
