// The cover scene of the PDF guide: messy notes go in, bikes leave for every customer.
import { bikeIso, box, COLORS as C, cyl, dark, disc, flat, light, lorry, LOTS, P, person, poly, quadL, quadR, roof, shadow, tree, winL, winR } from "../src/js/art.js";
import { robot } from "../illustrations-agents.mjs";

const INK = C.ink;
const step = 4.7, road = 1.7;

const awning = (x, y, z, w, a, b) => Array.from({ length: 6 }, (_, i) => poly([P(x + (i * w) / 6, y, z), P(x + ((i + 1) * w) / 6, y, z), P(x + ((i + 1) * w) / 6, y + 0.42, z - 0.3), P(x + (i * w) / 6, y + 0.42, z - 0.3)], i % 2 ? a : b)).join("");
const bikes = (list) => list.map(([x, y, c]) => bikeIso(x, y, c)).join("");

const chain = () => shadow(0.3, 0.3, 2.2, 1.4) + box(0.3, 0.3, 0, 2.2, 1.4, 1.35, C.cream) + box(0.22, 0.22, 1.35, 2.36, 1.56, 0.16, C.coral) + quadL(0.45, 1.75, 1.7, 0.15, 0.82, "#8fd4f7") + quadL(1.9, 2.3, 1.7, 0, 0.82, INK) + bikes([[1.0, 1.72, C.blue]]) + awning(0.3, 1.7, 1.2, 2.2, C.coral, "#fff") +
  winR(2.5, 0.55, 0.45, 2, 0.55, 0.32, 0.42, "#8ccdf0") + bikes([[0.55, 2.65, C.blue], [1.15, 2.7, C.sun], [1.75, 2.75, C.green]]) + person(2.6, 2.4, C.pink) + tree(2.75, 0.5, 0.85);
const post = () => shadow(0.4, 0.35, 1.9, 1.5) + box(0.4, 0.35, 0, 1.9, 1.5, 1.35, C.sun) + box(0.3, 0.25, 1.35, 2.1, 1.7, 0.15, INK) + quadL(1.6, 2.05, 1.85, 0, 0.75, INK) + quadL(0.58, 1.4, 1.852, 0.5, 1.12, "#fff") +
  (() => { const [a, b] = P(0.58, 1.852, 1.12), [c, d] = P(0.99, 1.852, 0.76), [e, f] = P(1.4, 1.852, 1.12); return `<path d="M${a} ${b}L${c} ${d}L${e} ${f}" fill="none" stroke="${INK}" stroke-width="2.5" stroke-linejoin="round"/>`; })() +
  winR(2.3, 0.6, 0.5, 2, 0.6, 0.34, 0.42, "#fff1c2") + box(0.5, 2.3, 0, 0.42, 0.42, 0.36, C.wood) + bikes([[1.35, 2.6, C.coral], [2.05, 2.65, C.coral]]) + person(2.7, 2.2, C.blue, "#8d5a3b") + tree(2.75, 0.55, 0.8);
const share = () => flat(0.15, 0.15, 2.7, 2.7, "#e9eefb") + shadow(0.3, 0.3, 0.8, 0.8) + box(0.3, 0.3, 0, 0.8, 0.8, 1.25, C.green) + box(0.22, 0.22, 1.25, 0.96, 0.96, 0.12, "#fff") + quadL(0.45, 0.95, 1.1, 0.45, 1.0, "#cdf3e6") +
  [0, 1, 2, 3].map((i) => box(1.3 + i * 0.38, 0.62, 0, 0.1, 0.1, 0.42, INK) + bikeIso(1.45 + i * 0.38, 1.0, C.green)).join("") + [0, 1, 2, 3, 4].map((i) => box(0.5 + i * 0.46, 1.72, 0, 0.1, 0.1, 0.42, INK) + bikeIso(0.66 + i * 0.46, 2.12, C.green)).join("") + person(2.6, 2.55, C.coral) + tree(2.7, 0.4, 0.8);
const port = () => flat(0, 0, 3, 3, C.water) + flat(0, 0, 3, 0.75, "#d9dfee") + [[0.4, 2.6], [1.3, 2.75], [2.3, 2.55], [0.25, 1.1]].map(([x, y]) => { const [a, b] = P(x, y); return `<path d="M${a - 9} ${b}q4.5-4 9 0t9 0" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" opacity=".7"/>`; }).join("") +
  poly([P(0.3, 1.2, 0.1), P(2.45, 1.2, 0.1), P(2.45, 2.1, 0.1), P(0.3, 2.1, 0.1)], "#3b8fc2") + box(0.35, 1.2, 0.05, 2.1, 0.85, 0.5, C.coral, "#ffe7dd") + quadL(0.35, 2.45, 2.051, 0.05, 0.17, INK) + quadR(2.451, 1.2, 2.05, 0.05, 0.17, INK) +
  box(0.45, 1.35, 0.55, 0.5, 0.55, 0.75, "#fff") + winL(0.52, 1.9, 0.9, 2, 0.2, 0.13, 0.18, "#7fd0f5") + cyl(0.7, 1.55, 1.3, 0.1, 0.32, INK) + box(1.1, 1.32, 0.55, 0.55, 0.6, 0.38, C.blue) + box(1.72, 1.32, 0.55, 0.55, 0.6, 0.38, C.sun) + box(1.1, 1.32, 0.93, 0.55, 0.6, 0.38, C.green) +
  box(0.3, 0.2, 0, 0.36, 0.36, 0.34, C.wood) + box(0.72, 0.24, 0, 0.36, 0.36, 0.34, light(C.wood)) + person(1.5, 0.5, C.sun) + person(1.9, 0.45, C.blue, "#8d5a3b");
const park = () => [[0.4, 0.5, 1], [1.2, 0.35, 0.8], [2.2, 0.5, 1.05], [0.45, 1.5, 0.85], [2.6, 1.5, 0.9], [0.6, 2.5, 1], [2.5, 2.6, 0.8]].map(([x, y, s]) => tree(x, y, s)).join("");

function cube() {
  const h = 2.15, a = 0.3, w = 2.4;
  const base = box(0.05, 0.05, 0, 2.9, 2.9, 0.16, INK, "#36406f");
  return base + quadL(a, a + w, a + w, 0.16, 0.16 + h, C.coral) + quadR(a + w, a, a + w, 0.16, 0.16 + h, C.blue) + flat(a, a, w, w, C.sun, 0.16 + h) +
    quadL(a + 0.72, a + 1.68, a + w + 0.001, 0.16, 1.32, INK) + quadL(a + 0.86, a + 1.54, a + w + 0.002, 0.16, 1.18, "#ffe08a");
}

export function coverScene(sent) {
  const W = 3 * step + road, D = W;
  let s = `<g opacity=".12" transform="translate(0 92)">${flat(-0.6, -0.6, W + 1.2, D + 1.2, INK)}</g>`;
  s += box(-0.6, -0.6, -1.05, W + 1.2, D + 1.2, 0.6, "#e8c98d") + box(-0.4, -0.4, -0.45, W + 0.8, D + 0.8, 0.45, "#6cc07a", C.grass);
  for (let i = 0; i <= 3; i++) s += flat(0, i * step, W, road, C.road) + flat(i * step, 0, road, D, C.road);
  const dash = (x0, y0, x1, y1) => { const [a, b] = P(x0, y0), [c, d] = P(x1, y1); return `<path d="M${a} ${b}L${c} ${d}" stroke="#fff" stroke-opacity=".6" stroke-width="2" stroke-dasharray="9 10"/>`; };
  for (let i = 0; i <= 3; i++) s += dash(0.8, i * step + 0.85, W - 0.8, i * step + 0.85) + dash(i * step + 0.85, 0.8, i * step + 0.85, D - 0.8);
  const lots = [[park], [LOTS.factory, "Factory"], [LOTS.projects, "Web shop", sent.webshop], [LOTS.battery, "Batteries"], [cube], [post, "Post", sent.post], [share, "Bike share", sent.bikeshare], [chain, "Bike chain", sent.chain], [port, "Nordic importer", sent.nordic]];
  const vans = { 0: [[3.2, 0.35, C.sun]], 1: [[0.6, 0.95, C.green], [9.6, 0.3, C.coral]], 2: [[2.6, 0.95, C.pink], [8.4, 0.35, C.sun], [12.4, 0.95, C.blue]], 3: [[2.2, 0.3, C.blue], [7.4, 0.95, C.coral], [12.1, 0.35, C.green]] };
  let signs = "";
  for (let r = 0; r <= 3; r++) {
    s += vans[r].map(([x, y, c]) => lorry(x, r * step + y, c, 0.95)).join("");
    if (r === 3) break;
    for (let c = 0; c < 3; c++) {
      const [draw, name, bikesSent] = lots[r * 3 + c];
      const [dx, dy] = P(c * step + road, r * step + road);
      s += `<g transform="translate(${dx} ${dy})">${flat(0, 0, 3, 3, "#a9e2a6")}${draw()}</g>`;
      if (!name) continue;
      const label = bikesSent ? `${name}  ${bikesSent.toLocaleString("en-US")}` : name;
      const w = label.length * 7.6 + (bikesSent ? 50 : 26);
      signs += `<g transform="translate(${dx} ${dy + 109})"><rect x="${-w / 2}" y="-14" width="${w}" height="28" rx="9" fill="#fff" stroke="${INK}" stroke-width="2.5"/>${bikesSent ? `<circle cx="${-w / 2 + 17}" r="8.5" fill="#0b7a5e"/><path d="M${-w / 2 + 13} 0l3 3.4 5.4-6.4" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>` : ""}<text x="${bikesSent ? 11 : 0}" y="5.2" text-anchor="middle" font-family="Fredoka" font-weight="600" font-size="15" fill="${INK}">${label}</text></g>`;
    }
  }
  const [cx, cy] = P(step + road + 1.5, step + road + 1.5, 2.31);
  const bot = `<g transform="translate(${cx - 76} ${cy - 150}) scale(.76)">${robot(1).replace(/<\/?svg[^>]*>/g, "")}</g>`;

  const note = (x, y, turn, color, lines, scale = 1) => `<g transform="translate(${x} ${y}) rotate(${turn}) scale(${scale})"><rect x="4" y="6" width="150" height="${34 + lines.length * 21}" rx="5" fill="${INK}" opacity=".14"/><rect width="150" height="${34 + lines.length * 21}" rx="5" fill="${color}"/><rect x="55" y="-7" width="40" height="15" rx="2" fill="#fff" opacity=".65"/>${lines.map((l, i) => `<text x="14" y="${33 + i * 21}" font-family="Fredoka" font-weight="500" font-size="16.5" fill="${INK}">${l}</text>`).join("")}</g>`;
  const paper = note(-478, -98, -9, "#fff", ["Only 6,000", "battery packs!!"]) + note(-330, -168, 7, "#ffe08a", ["80% of each", "or we pay"]) + note(-452, 46, 6, "#ffd3c9", ["All 1,600", "or none"], 0.96) + note(-292, -28, -7, "#d6f3e7", ["Second shift?", "$60,000"], 0.96) + note(-172, -112, 11, "#fff", ["One plan", "by noon"], 0.86);
  const flow = `<path d="M-120 -8C-86 14-74 52-66 92" fill="none" stroke="${INK}" stroke-width="5" stroke-linecap="round" stroke-dasharray="1 13"/>`;
  const plan = `<g transform="translate(214 -150) rotate(4)"><rect x="5" y="8" width="236" height="150" rx="16" fill="${INK}"/><rect width="236" height="150" rx="16" fill="#fff" stroke="${INK}" stroke-width="4"/><rect x="18" y="18" width="126" height="29" rx="8" fill="#0b7a5e"/><text x="81" y="38.5" text-anchor="middle" font-family="Fredoka" font-weight="600" font-size="17" fill="#fff">Proven best</text><text x="18" y="91" font-family="Fredoka" font-weight="600" font-size="37" fill="${INK}">${sent.profit}</text><text x="18" y="121" font-family="Atkinson" font-size="17" fill="#3d466d">Every contract kept</text></g><path d="M70 92C96 34 134-24 194-52" fill="none" stroke="#0b7a5e" stroke-width="5" stroke-linecap="round" stroke-dasharray="1 13"/>`;
  return `<svg class="scene" viewBox="-512 -196 1024 850" role="img" aria-label="Messy notes fall towards a friendly robot that stands on the Kortral cube in the middle of a small town. Lorries leave with bikes for every customer, next to a card that says: proven best, ${sent.profit}.">${s}${signs}${flow}${bot}${paper}${plan}</svg>`;
}
