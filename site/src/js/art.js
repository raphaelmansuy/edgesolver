// Hand-built isometric drawing kit and every building in Kortral Town. Pure string output:
// the build uses it to pre-render the town, and the games use it in the browser.
const U = 34;
const INK = "#1b2245";
export const COLORS = {
  ink: INK, sky: "#cfeafc", grass: "#8fd694", grassDark: "#6cc07a", road: "#5b678f", path: "#f3e3bd", water: "#58b8ec",
  coral: "#ff6a4d", sun: "#ffc629", blue: "#2f6bf0", pink: "#ec4f93", green: "#12a07c", cream: "#fff3d9", white: "#ffffff",
  brick: "#e4825f", slate: "#7c8bb8", wood: "#c98a4b", steel: "#b9c6e2",
};
const C = COLORS;
const r2 = (n) => Math.round(n * 10) / 10;
const rgb = (c) => { const h = c.length === 4 ? c.replace(/[^#]/g, "$&$&") : c; return [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)); };
export const mix = (a, b, t) => `#${rgb(a).map((v, i) => Math.round(v + (rgb(b)[i] - v) * t).toString(16).padStart(2, "0")).join("")}`;
const light = (c) => mix(c, "#ffffff", 0.34);
const dark = (c) => mix(c, "#27307a", 0.3);

export const P = (x, y, z = 0) => [r2((x - y) * 0.866 * U), r2((x + y) * 0.5 * U - z * U)];
const poly = (pts, fill, extra = "") => `<polygon points="${pts.map((p) => p.join()).join(" ")}" fill="${fill}" ${extra}/>`;
const quadL = (x0, x1, y, z0, z1, fill, e) => poly([P(x0, y, z0), P(x1, y, z0), P(x1, y, z1), P(x0, y, z1)], fill, e);
const quadR = (x, y0, y1, z0, z1, fill, e) => poly([P(x, y1, z0), P(x, y0, z0), P(x, y0, z1), P(x, y1, z1)], fill, e);
const flat = (x, y, w, d, fill, z = 0) => poly([P(x, y, z), P(x + w, y, z), P(x + w, y + d, z), P(x, y + d, z)], fill);
const box = (x, y, z, w, d, h, c, top) =>
  quadL(x, x + w, y + d, z, z + h, c) + quadR(x + w, y, y + d, z, z + h, dark(c)) + flat(x, y, w, d, top ?? light(c), z + h);
const shadow = (x, y, w, d) => `<g opacity=".16">${flat(x + 0.12, y - 0.32, w + 0.22, d + 0.2, INK)}</g>`;
function disc(x, y, z, r, fill, extra = "") {
  const [cx, cy] = P(x, y, z);
  return `<ellipse cx="${cx}" cy="${cy}" rx="${r2(r * U * 1.2247)}" ry="${r2(r * U * 0.7071)}" fill="${fill}" ${extra}/>`;
}
function cyl(x, y, z, r, h, c, top) {
  const [cx, cy] = P(x, y, z);
  const a = r2(r * U * 1.2247), b = r2(r * U * 0.7071), H = r2(h * U);
  return `<path d="M${r2(cx - a)} ${r2(cy - H)}V${cy}A${a} ${b} 0 0 0 ${r2(cx + a)} ${cy}V${r2(cy - H)}Z" fill="${c}"/>` +
    `<path d="M${r2(cx + a * 0.25)} ${r2(cy - H)}V${r2(cy + b * 0.97)}A${a} ${b} 0 0 0 ${r2(cx + a)} ${cy}V${r2(cy - H)}Z" fill="${dark(c)}"/>` +
    `<path d="M${r2(cx - a * 0.72)} ${r2(cy - H + b * 0.6)}V${r2(cy + b * 0.62)}" stroke="#fff" stroke-opacity=".45" stroke-width="${r2(a * 0.16)}"/>` +
    disc(x, y, z + h, r, top ?? light(c));
}
function cone(x, y, z, r, h, c) {
  const [cx, cy] = P(x, y, z);
  const a = r2(r * U * 1.2247), b = r2(r * U * 0.7071);
  return `<path d="M${r2(cx - a)} ${cy}A${a} ${b} 0 0 0 ${r2(cx + a)} ${cy}L${cx} ${r2(cy - h * U)}Z" fill="${c}"/><path d="M${r2(cx + a * 0.2)} ${r2(cy + b)}A${a} ${b} 0 0 0 ${r2(cx + a)} ${cy}L${cx} ${r2(cy - h * U)}Z" fill="${dark(c)}"/>`;
}
/** Pitched roof with the ridge along x. */
function roof(x, y, z, w, d, h, c) {
  const m = y + d / 2;
  return poly([P(x, y, z), P(x + w, y, z), P(x + w, m, z + h), P(x, m, z + h)], light(c)) +
    poly([P(x + w, y, z), P(x + w, y + d, z), P(x + w, m, z + h)], mix(C.cream, "#27307a", 0.18)) +
    poly([P(x, y + d, z), P(x + w, y + d, z), P(x + w, m, z + h), P(x, m, z + h)], c);
}
const winL = (x, y, z, n = 1, step = 0.55, w = 0.3, h = 0.36, c = "#ffe9a3") => Array.from({ length: n }, (_, i) => quadL(x + i * step, x + i * step + w, y, z, z + h, c)).join("");
const winR = (x, y, z, n = 1, step = 0.55, w = 0.3, h = 0.36, c = "#f3d078") => Array.from({ length: n }, (_, i) => quadR(x, y + i * step, y + i * step + w, z, z + h, c)).join("");
export function tree(x, y, s = 1, c = "#3fae69") {
  const [cx, cy] = P(x, y);
  const k = s * U;
  return `<ellipse cx="${r2(cx + k * 0.12)}" cy="${cy}" rx="${r2(k * 0.36)}" ry="${r2(k * 0.17)}" fill="${INK}" opacity=".16"/>` +
    `<path d="M${cx} ${cy}V${r2(cy - k * 0.5)}" stroke="#8a5a34" stroke-width="${r2(k * 0.11)}" stroke-linecap="round"/>` +
    `<circle cx="${cx}" cy="${r2(cy - k * 0.72)}" r="${r2(k * 0.34)}" fill="${c}"/><circle cx="${r2(cx - k * 0.1)}" cy="${r2(cy - k * 0.83)}" r="${r2(k * 0.2)}" fill="${light(c)}" opacity=".75"/>`;
}
export function person(x, y, c, skin = "#e9b48a", s = 1) {
  const [cx, cy] = P(x, y);
  const k = s * U;
  return `<ellipse cx="${cx}" cy="${cy}" rx="${r2(k * 0.13)}" ry="${r2(k * 0.06)}" fill="${INK}" opacity=".2"/><path d="M${cx} ${r2(cy - k * 0.07)}V${r2(cy - k * 0.24)}" stroke="${c}" stroke-width="${r2(k * 0.17)}" stroke-linecap="round"/><circle cx="${cx}" cy="${r2(cy - k * 0.42)}" r="${r2(k * 0.095)}" fill="${skin}"/>`;
}
/** Little lorry pointing along +x. */
export const lorry = (x, y, c, s = 1) =>
  `<g opacity=".18">${flat(x + 0.03, y - 0.1, 0.98 * s, 0.5 * s, INK)}</g>` + disc(x + 0.2 * s, y + 0.44 * s, 0.05, 0.09 * s, INK) + disc(x + 0.78 * s, y + 0.44 * s, 0.05, 0.09 * s, INK) +
  box(x, y, 0.1, 0.66 * s, 0.44 * s, 0.5 * s, c) + box(x + 0.68 * s, y + 0.02, 0.1, 0.26 * s, 0.4 * s, 0.34 * s, C.white) + quadR(x + 0.945 * s, y + 0.06, y + 0.38 * s, 0.24, 0.24 + 0.17 * s, "#7fd0f5");
const smoke = (x, y, z) => { const [a, b] = P(x, y, z); return [0, 1, 2].map((i) => `<circle class="smoke" style="animation-delay:${-i * 1.3}s" cx="${a}" cy="${b}" r="6" fill="#fff"/>`).join(""); };

const LOTS = {
  routes: () => shadow(0.35, 0.35, 1.7, 1.5) + box(0.35, 0.35, 0, 1.7, 1.5, 1.15, C.coral) + box(0.25, 0.25, 1.15, 1.9, 1.7, 0.14, C.cream) +
    quadL(0.5, 1.15, 1.85, 0, 0.8, "#fff") + quadL(1.27, 1.9, 1.85, 0, 0.8, "#fff") + [0.2, 0.4, 0.6].map((z) => quadL(0.5, 1.15, 1.852, z, z + 0.03, "#d5def5") + quadL(1.27, 1.9, 1.852, z, z + 0.03, "#d5def5")).join("") +
    winR(2.05, 0.6, 0.45, 2, 0.6) + pin(1.2, 1.1, 1.35) + lorry(1.75, 2.1, C.sun) + lorry(0.45, 2.3, C.blue) + tree(2.7, 0.5, 0.9) + person(2.75, 1.7, C.blue),
  depots: () => shadow(0.25, 0.3, 2.4, 1.6) + box(0.25, 0.3, 0, 2.4, 1.6, 0.95, C.steel) + [0, 0.8, 1.6].map((dx) => saw(0.25 + dx, 0.3, 0.95, 0.8, 1.6, 0.5, C.blue)).join("") +
    [0.45, 1.2, 1.95].map((x) => quadL(x, x + 0.5, 1.9, 0, 0.62, INK) + quadL(x, x + 0.5, 1.9, 0.3, 0.62, C.sun)).join("") +
    box(0.45, 2.2, 0, 0.36, 0.36, 0.3, C.wood) + box(0.95, 2.35, 0, 0.36, 0.36, 0.3, C.wood) + box(0.6, 2.25, 0.3, 0.32, 0.32, 0.28, light(C.wood)) + lorry(1.75, 2.25, C.green, 0.95) + person(1.45, 2.8, C.coral),
  workshop: () => shadow(0.4, 0.4, 1.8, 1.5) + box(0.4, 0.4, 0, 1.8, 1.5, 1, C.sun) + roof(0.28, 0.28, 1, 2.04, 1.74, 0.85, C.coral) + quadL(0.6, 1.0, 1.9, 0, 0.62, C.blue) + winL(1.2, 1.9, 0.32, 2, 0.46, 0.34, 0.4) + winR(2.2, 0.75, 0.35, 2, 0.6) +
    box(2.35, 1.75, 0, 0.44, 0.44, 0.44, C.blue) + box(2.0, 2.3, 0, 0.44, 0.44, 0.44, C.pink) + box(2.2, 2.0, 0.44, 0.42, 0.42, 0.42, C.green) + trainToy(0.45, 2.35) + tree(2.75, 0.55, 0.85),
  factory: () => shadow(0.3, 0.4, 2.3, 1.5) + cyl(0.7, 0.65, 0, 0.17, 2.7, C.brick, INK) + cyl(1.35, 0.65, 0, 0.17, 2.3, C.brick, INK) + smoke(0.7, 0.65, 2.8) + smoke(1.35, 0.65, 2.4) + box(0.3, 0.9, 0, 2.3, 1.1, 1.05, C.blue) + [0, 0.77, 1.54].map((dx) => saw(0.3 + dx, 0.9, 1.05, 0.76, 1.1, 0.42, C.slate)).join("") +
    winL(0.5, 2, 0.45, 3, 0.42, 0.3, 0.34) + quadL(1.85, 2.35, 2, 0, 0.7, INK) + gear(2.6, 1.5, 0.62) + bikeIso(0.6, 2.55, C.coral) + bikeIso(1.45, 2.6, C.pink) + person(2.6, 2.5, C.sun),
  rolls: () => shadow(0.3, 0.3, 2.2, 1.3) + box(0.3, 0.3, 0, 2.2, 1.3, 1.2, C.cream) + box(0.2, 0.2, 1.2, 2.4, 1.5, 0.14, C.green) + winL(0.5, 1.6, 0.6, 4, 0.48, 0.32, 0.34, "#8fd4f7") + winR(2.5, 0.5, 0.6, 2, 0.5, 0.3, 0.34, "#6fb9e0") +
    lyingRoll(0.4, 2.05, 0.42, 1.1, "#fff") + lyingRoll(0.62, 2.6, 0.3, 0.8, C.pink) + cyl(2.05, 2.2, 0, 0.3, 0.75, "#fff", light(C.wood)) + disc(2.05, 2.2, 0.76, 0.1, C.wood) + cyl(2.6, 2.5, 0, 0.22, 0.5, C.sun, light(C.wood)) + disc(2.6, 2.5, 0.51, 0.08, C.wood),
  blend: () => shadow(0.3, 0.3, 2.2, 1.5) + cyl(0.7, 0.7, 0, 0.42, 1.9, C.sun) + cone(0.7, 0.7, 1.9, 0.48, 0.42, C.coral) + cyl(1.65, 0.6, 0, 0.42, 2.2, C.green) + cone(1.65, 0.6, 2.2, 0.48, 0.42, C.coral) + pipe(1.2, 1.1) + box(0.75, 1.35, 0, 1.4, 0.8, 0.8, C.cream) + quadL(1.2, 1.7, 2.15, 0, 0.55, C.blue) + winL(0.85, 2.15, 0.3, 1) +
    sack(2.45, 1.65) + sack(2.65, 2.05) + sack(2.35, 2.3) + dog(0.75, 2.65) + tree(2.7, 0.6, 0.85),
  rota: () => shadow(0.35, 0.35, 2.1, 1.6) + box(0.35, 0.35, 0, 1.1, 1.6, 2.1, C.white) + box(1.45, 0.35, 0, 1, 1.6, 1.25, "#dcebff") + [0.35, 0.85, 1.35].map((z, i) => winL(0.5, 1.95, z + 0.05, 2, 0.45, 0.28, 0.3, i === 1 ? "#33407a" : "#ffe08a")).join("") + winL(1.6, 1.95, 0.8, 2, 0.4, 0.26, 0.28, "#33407a") + quadL(1.75, 2.15, 1.95, 0, 0.55, C.green) +
    winR(2.45, 0.6, 0.35, 2, 0.6, 0.32, 0.32) + winR(2.45, 0.6, 0.8, 2, 0.6, 0.32, 0.32, "#27307a") + cross(0.9, 1.955, 1.8) + disc(1.95, 1.15, 1.27, 0.34, C.pink) + disc(1.95, 1.15, 1.275, 0.26, "#fff") + person(0.7, 2.5, C.green) + person(1.1, 2.7, C.blue, "#8d5a3b") + person(2.6, 2.4, C.pink, "#c98a5e") + tree(2.75, 0.5, 0.85),
  promises: () => shadow(0.5, 0.5, 1.5, 1.4) + box(0.5, 0.5, 0, 1.5, 1.4, 1.5, "#8c6bd8") + box(0.42, 0.42, 1.5, 1.66, 1.56, 0.12, C.cream) + winL(0.65, 1.9, 0.85, 3, 0.43, 0.3, 0.42) + quadL(0.7, 1.1, 1.9, 0, 0.62, INK) + winL(1.3, 1.9, 0.18, 1, 0, 0.5, 0.42, "#ffe08a") + winR(2, 0.7, 0.85, 2, 0.6, 0.34, 0.42) + winR(2, 0.7, 0.2, 2, 0.6, 0.34, 0.42) + magnifier(1.25, 1.2, 1.65) + person(2.5, 2.2, C.wood) + tree(2.7, 0.7, 0.9) + lamp(0.45, 2.5) + person(1.5, 2.6, C.coral, "#8d5a3b"),
  battery: () => shadow(0.4, 0.4, 0.95, 0.95) + turbine(2.35, 0.55) + cyl(0.95, 0.95, 0, 0.5, 1.75, "#e8eefc") + cyl(0.95, 0.95, 0.1, 0.505, 1.05, C.green, light(C.green)) + `<g opacity=".35">${cyl(0.95, 0.95, 1.15, 0.5, 0.6, "#cfe0ff")}</g>` + cyl(0.95, 0.95, 1.75, 0.2, 0.18, C.slate) + bolt(0.95, 1.35, 0.72) + [0, 1].map((k) => solar(0.35 + k * 1.15, 1.85)).join("") + person(2.75, 2.3, C.sun),
  projects: () => shadow(0.5, 0.5, 1.5, 1.5) + box(0.5, 0.5, 0, 1.5, 1.5, 2.9, "#4f8df7") + Array.from({ length: 6 }, (_, k) => winL(0.62, 2, 0.35 + k * 0.42, 4, 0.33, 0.24, 0.26, k % 2 ? "#d7efff" : "#ffe08a") + winR(2, 0.62, 0.35 + k * 0.42, 4, 0.33, 0.24, 0.26, k % 3 ? "#a9d3fb" : "#ffd86b")).join("") +
    box(0.7, 1.45, 2.9, 0.28, 0.28, 0.35, C.coral) + box(1.1, 1.2, 2.9, 0.28, 0.28, 0.65, C.sun) + box(1.5, 0.95, 2.9, 0.28, 0.28, 1, C.green) + tree(2.6, 2.4, 0.8) + tree(0.5, 2.6, 0.8) + tree(2.65, 0.6, 0.8) + person(1.6, 2.5, INK) + person(1.9, 2.6, C.coral, "#8d5a3b"),
  tickets: () => flat(0.2, 0.2, 2.6, 2.6, "#a7e0a0") + shadow(0.3, 0.3, 2.2, 0.9) + box(0.3, 0.3, 0, 2.3, 0.9, 0.3, C.wood) + box(0.35, 0.35, 0.3, 0.12, 0.12, 1.4, INK) + box(2.42, 0.35, 0.3, 0.12, 0.12, 1.4, INK) + quadL(0.42, 2.48, 0.48, 0.3, 1.6, C.pink) + quadL(0.95, 1.95, 0.482, 0.6, 1.3, C.sun) + box(0.25, 0.3, 1.65, 2.4, 0.9, 0.14, C.blue) + box(0.45, 0.85, 0.3, 0.3, 0.25, 0.7, INK) + box(2.15, 0.85, 0.3, 0.3, 0.25, 0.7, INK) + person(1.3, 1.0, C.white) + bunting() +
    Array.from({ length: 34 }, (_, i) => [0.35 + ((i * 0.37) % 2.3), 1.5 + Math.floor(i / 6.2) * 0.23 + ((i * 7) % 3) * 0.03, i]).sort((a, b) => a[0] + a[1] - b[0] - b[1]).map(([x, y, i]) => `<g class="bob" style="animation-delay:${-(i % 7) * 0.13}s">${person(x, y, [C.coral, C.blue, C.sun, C.green, C.pink][i % 5], ["#e9b48a", "#8d5a3b", "#c98a5e"][i % 3], 0.85)}</g>`).join(""),
  studio: () => flat(0.2, 0.2, 2.6, 2.6, "#ecd2a0") + box(0.4, 0.5, 0, 1.5, 1.4, 0.35, C.slate) + [[0.45, 0.55], [1.7, 0.55], [0.45, 1.7], [1.7, 1.7]].map(([x, y]) => box(x, y, 0.35, 0.14, 0.14, 0.8, C.steel)).join("") + box(0.4, 0.5, 1.15, 1.5, 1.4, 0.1, C.steel) + crane(2.35, 0.7) + box(0.5, 2.3, 0, 0.6, 0.2, 0.2, C.wood) + box(0.55, 2.35, 0.2, 0.5, 0.18, 0.18, light(C.wood)) + cone(1.5, 2.5, 0, 0.13, 0.42, C.coral) + cone(2.5, 2.3, 0, 0.13, 0.42, C.coral) + person(2.0, 2.4, C.sun),
};
function pin(x, y, z) { const [a, b] = P(x, y, z); return `<g class="hoverup"><path d="M${a} ${b}c-20-24-24-32-24-42a24 24 0 0 1 48 0c0 10-4 18-24 42z" fill="${C.pink}"/><path d="M${a} ${b}c20-24 24-32 24-42a24 24 0 0 0-24-24z" fill="${dark(C.pink)}" opacity=".55"/><circle cx="${a}" cy="${b - 42}" r="10" fill="#fff"/></g>`; }
function saw(x, y, z, w, d, h, c) { return poly([P(x + w, y, z), P(x + w, y + d, z), P(x, y + d, z + h), P(x, y, z + h)], light(c)) + poly([P(x, y + d, z), P(x + w, y + d, z), P(x, y + d, z + h)], c); }
function trainToy(x, y) { return [0, 0.42, 0.84].map((dx, i) => disc(x + dx + 0.12, y + 0.26, 0.05, 0.07, INK) + disc(x + dx + 0.28, y + 0.26, 0.05, 0.07, INK) + box(x + dx, y, 0.1, 0.38, 0.26, i === 2 ? 0.4 : 0.24, [C.green, C.sun, C.coral][i])).join("") + cyl(x + 1.12, y + 0.13, 0.5, 0.05, 0.18, INK); }
function gear(x, y, z) { const [a, b] = P(x, y, z); return `<g transform="translate(${a} ${b}) skewY(-30) scale(.866 1)"><g class="spin">${Array.from({ length: 8 }, (_, i) => `<rect x="-4" y="-19" width="8" height="38" rx="2" transform="rotate(${i * 45})" fill="${C.sun}"/>`).join("")}<circle r="14" fill="${C.sun}"/><circle r="6" fill="${dark(C.blue)}"/></g></g>`; }
function bikeIso(x, y, c) { const [a, b] = P(x, y); return `<g transform="translate(${a} ${b})" fill="none" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><g stroke="${INK}"><ellipse cx="-9" cy="-9" rx="6" ry="7.5"/><ellipse cx="11" cy="1" rx="6" ry="7.5"/></g><path d="M-9-9l5-9 12 4-7 9zM11 1L7-18l5 1M-4-18l-1-4" stroke="${c}"/></g>`; }
function lyingRoll(x, y, r, len, c) {
  const [a, b] = P(x, y, r), [e, f] = P(x + len, y, r), k = r * U;
  return `<path d="M${r2(a - k * 0.5)} ${r2(b - k * 0.87)}L${r2(e - k * 0.5 + k * 0.6)} ${r2(f - k * 0.98)}L${r2(e + k * 0.2)} ${r2(f + k * 0.95)}L${r2(a - k * 0.3)} ${r2(b + k * 0.85)}Q${r2(a - k * 1.1)} ${b} ${r2(a - k * 0.5)} ${r2(b - k * 0.87)}Z" fill="${mix(c, "#27307a", 0.14)}"/>` +
    `<ellipse cx="${r2(e + k * 0.15)}" cy="${f}" rx="${r2(k * 0.72)}" ry="${r2(k)}" transform="rotate(18 ${e} ${f})" fill="${mix(c, "#fff3d9", 0.4)}" stroke="${mix(c, "#27307a", 0.22)}" stroke-width="1.5"/><ellipse cx="${r2(e + k * 0.15)}" cy="${f}" rx="${r2(k * 0.42)}" ry="${r2(k * 0.6)}" transform="rotate(18 ${e} ${f})" fill="none" stroke="${mix(c, "#27307a", 0.22)}" stroke-width="1.2"/><ellipse cx="${r2(e + k * 0.15)}" cy="${f}" rx="${r2(k * 0.2)}" ry="${r2(k * 0.28)}" transform="rotate(18 ${e} ${f})" fill="${C.wood}"/>`;
}
function pipe(x, y) { const [a, b] = P(x, y, 1.7), [c, d] = P(x + 0.2, y + 0.5, 0.8); return `<path d="M${a} ${b}L${c} ${d}" stroke="${C.slate}" stroke-width="9" stroke-linecap="round"/>`; }
function sack(x, y) { const [a, b] = P(x, y); return `<path d="M${a - 11} ${b}q-4-15 4-20l-3-5h20l-3 5q8 5 4 20z" fill="${C.wood}"/><path d="M${a - 6} ${b - 12}h12" stroke="${C.cream}" stroke-width="5"/>`; }
export function dog(x, y) { const [a, b] = P(x, y); return `<g transform="translate(${a} ${b})"><path class="wag" d="M-15-15q-8-6-7-12" stroke="#a9693a" stroke-width="4" fill="none" stroke-linecap="round"/><rect x="-16" y="-18" width="26" height="12" rx="6" fill="#c98a4b"/><path d="M-11-8V0M-5-8V0M3-8V0M7-8V0" stroke="#a9693a" stroke-width="3.6" stroke-linecap="round"/><circle cx="12" cy="-20" r="8" fill="#c98a4b"/><path d="M7-26q-6 3-4 11l5-4z" fill="#7d4a26"/><circle cx="14" cy="-22" r="1.5" fill="${INK}"/><circle cx="19.5" cy="-18.5" r="2" fill="${INK}"/></g>`; }
function cross(x, y, z) { return quadL(x - 0.09, x + 0.09, y, z - 0.23, z + 0.23, C.coral) + quadL(x - 0.23, x + 0.23, y, z - 0.09, z + 0.09, C.coral); }
function magnifier(x, y, z) { const [a, b] = P(x, y, z); return `<g class="hoverup"><path d="M${a + 13} ${b - 14}l19 17" stroke="${C.wood}" stroke-width="9" stroke-linecap="round"/><circle cx="${a}" cy="${b - 28}" r="20" fill="#cdeefc" fill-opacity=".85" stroke="${C.sun}" stroke-width="7"/><path d="M${a - 10} ${b - 34}q4-7 11-7" stroke="#fff" stroke-width="4" fill="none" stroke-linecap="round"/></g>`; }
function lamp(x, y) { const [a, b] = P(x, y); return `<circle cx="${a}" cy="${b - 36}" r="13" fill="#ffe08a" opacity=".45"/><path d="M${a} ${b}v-32" stroke="${INK}" stroke-width="3"/><circle cx="${a}" cy="${b - 36}" r="5.5" fill="#ffe08a" stroke="${INK}" stroke-width="2"/>`; }
function turbine(x, y) { const [a, b] = P(x, y, 0); const t = b - 112; return `<path d="M${a - 4} ${b}L${a - 1.5} ${t}h3L${a + 4} ${b}z" fill="#eef3ff"/><path d="M${a} ${t}h1.5L${a + 4} ${b}H${a + 1}z" fill="#b9c6e2"/><g transform="translate(${a} ${t})"><g class="spin">${[0, 120, 240].map((d) => `<path d="M0 0C6-10 5-32 0-46C-4-32-4-10 0 0Z" transform="rotate(${d})" fill="#fff" stroke="#c8d3ea" stroke-width="1"/>`).join("")}</g><circle r="4" fill="${C.coral}"/></g>`; }
function bolt(x, y, z) { const [a, b] = P(x, y, z); return `<path d="M${a + 4} ${b - 24}l-14 20h9l-5 18 17-23h-9z" fill="${C.sun}" stroke="#fff" stroke-width="2" stroke-linejoin="round"/>`; }
function solar(x, y) { return poly([P(x, y, 0.55), P(x + 0.95, y, 0.55), P(x + 0.95, y + 0.75, 0.12), P(x, y + 0.75, 0.12)], "#2948a8", 'stroke="#fff" stroke-width="2"') + [1, 2, 3].map((i) => { const [a, b] = P(x + 0.2375 * i, y, 0.55), [c, d] = P(x + 0.2375 * i, y + 0.75, 0.12); return `<path d="M${a} ${b}L${c} ${d}" stroke="#7ea2f5" stroke-width="1.2"/>`; }).join("") + (() => { const [a, b] = P(x, y + 0.375, 0.335), [c, d] = P(x + 0.95, y + 0.375, 0.335); return `<path d="M${a} ${b}L${c} ${d}" stroke="#7ea2f5" stroke-width="1.2"/>`; })(); }
function bunting() { const [a, b] = P(0.2, 2.75, 1), [c, d] = P(2.75, 2.75, 1), [e, f] = P(0.2, 2.75), [g, h] = P(2.75, 2.75); const n = 9; return `<path d="M${e} ${f}V${b}M${g} ${h}V${d}" stroke="${INK}" stroke-width="2.5"/><path d="M${a} ${b}Q${(a + c) / 2} ${(b + d) / 2 + 22} ${c} ${d}" stroke="${INK}" stroke-width="1.2" fill="none"/>` + Array.from({ length: n }, (_, i) => { const t = (i + 0.5) / n; const x = r2((1 - t) ** 2 * a + 2 * t * (1 - t) * ((a + c) / 2) + t * t * c), y = r2((1 - t) ** 2 * b + 2 * t * (1 - t) * ((b + d) / 2 + 22) + t * t * d); return `<path d="M${x - 4} ${y}h8l-4 9z" fill="${[C.coral, C.sun, C.blue, C.green][i % 4]}"/>`; }).join(""); }
function crane(x, y) { const [a, b] = P(x, y); const t = b - 128; return `<g stroke="${C.sun}" stroke-width="4" fill="none"><path d="M${a - 6} ${b}V${t}M${a + 6} ${b}V${t}"/><path stroke-width="2" d="${Array.from({ length: 8 }, (_, i) => `M${a - 6} ${b - i * 16}l12-16`).join("")}"/><path d="M${a - 104} ${t}H${a + 32}M${a} ${t - 20}L${a - 88} ${t}M${a} ${t - 20}L${a + 26} ${t}M${a} ${t - 20}V${t}"/></g><rect x="${a + 18}" y="${t}" width="16" height="14" fill="${C.slate}"/><g class="sway" style="transform-origin:${a - 76}px ${t}px"><path d="M${a - 76} ${t}v44" stroke="${INK}" stroke-width="1.8"/><rect x="${a - 91}" y="${t + 44}" width="30" height="20" rx="3" fill="${C.coral}"/></g>`; }

/** One building on its own little tile. */
export function lot(id, { tile = true, cls = "" } = {}) {
  const ground = tile ? box(0, 0, -0.22, 3, 3, 0.22, "#6cc07a", C.grass) : "";
  return `<svg class="lot ${cls}" viewBox="-96 -122 192 236" aria-hidden="true" focusable="false">${ground}${LOTS[id]()}</svg>`;
}

/** The whole town: 4 × 3 lots with roads, traffic, water and clouds. */
export function town(entries) {
  const step = 4.7, R = step - 3, W = 4 * step + R, D = 3 * step + R;
  let signs = "";
  let s = `<g opacity=".1" transform="translate(0 74)">${flat(-0.5, -0.5, W + 1, D + 1, INK)}</g>`;
  s += box(-0.5, -0.5, -0.75, W + 1, D + 1, 0.45, "#e8c98d") + box(-0.35, -0.35, -0.3, W + 0.7, D + 0.7, 0.3, "#6cc07a", C.grass);
  for (let r = 0; r <= 3; r++) s += flat(0, r * step, W, R, C.road);
  for (let c = 0; c <= 4; c++) s += flat(c * step, 0, R, D, C.road);
  const dash = (x0, y0, x1, y1) => { const [a, b] = P(x0, y0), [c, d] = P(x1, y1); return `<path d="M${a} ${b}L${c} ${d}" stroke="#fff" stroke-opacity=".6" stroke-width="2" stroke-dasharray="9 10"/>`; };
  for (let r = 0; r <= 3; r++) s += dash(R / 2, r * step + R / 2, W - R / 2, r * step + R / 2);
  for (let c = 0; c <= 4; c++) s += dash(c * step + R / 2, R / 2, c * step + R / 2, D - R / 2);
  const traffic = (r, color, dur, begin, back) => {
    const y = r * step + (back ? 0.3 : R / 2 + 0.15);
    const [a, b] = P(0.1, y), [c, d] = P(W - 1.1, y);
    const path = back ? `M${c - a} ${d - b}L0 0` : `M0 0L${c - a} ${d - b}`;
    return `<g class="traffic">${lorry(0.1, y, color, 0.8)}<animateMotion dur="${dur}s" begin="${begin}s" repeatCount="indefinite" path="${path}"/></g>`;
  };
  s += traffic(0, C.sun, 21, -4);
  for (let r = 0; r < 3; r++) {
    for (let c = 0; c < 4; c++) {
      const e = entries[r * 4 + c];
      const [dx, dy] = P(c * step + R, r * step + R);
      const [lx, ly] = [dx, dy + 108];
      const w = e.short.length * 8.4 + 24;
      s += `<a class="site" data-id="${e.id}" href="${e.href}" aria-label="${e.short}: ${e.title}"><g transform="translate(${dx} ${dy})">${flat(0, 0, 3, 3, e.id === "tickets" ? "#a7e0a0" : "#a9e2a6")}<g class="lift">${LOTS[e.id]()}</g></g></a>`;
      signs += `<a class="signlink" href="${e.href}" tabindex="-1" aria-hidden="true" data-for="${e.id}"><g class="sign" transform="translate(${lx} ${ly})"><rect x="${-w / 2}" y="-13" width="${w}" height="26" rx="8" fill="#fff" stroke="${INK}" stroke-width="2.5"/><text y="5" text-anchor="middle">${e.short}</text></g></a>`;
    }
    s += traffic(r + 1, [C.coral, C.blue, C.pink][r], 17 + r * 3, -r * 5, r === 1) + (r === 1 ? traffic(r + 1, C.green, 24, -12) : "");
  }
  s += signs;
  const cloud = (x, y, k, d) => `<g class="cloud" style="animation-duration:${d}s"><g transform="translate(${x} ${y}) scale(${k})" fill="#fff"><circle r="22"/><circle cx="26" cy="-10" r="28"/><circle cx="56" cy="0" r="21"/><rect x="-20" y="0" width="96" height="22" rx="11"/></g></g>`;
  s += cloud(-440, 210, 0.7, 46) + cloud(340, -20, 1.1, 60) + cloud(500, 110, 0.6, 38);
  return `<svg class="town" viewBox="-505 -122 1150 818" role="group" aria-label="Map of Kortral Town. Every building is a playable business problem.">${s}</svg>`;
}

/** Flat character heads with a mood: 1 happy, 0 fine, -1 cross. */
const FOLK = [["#e9b48a", "#3b2a20"], ["#8d5a3b", "#1c1512"], ["#f2cda6", "#c4632b"], ["#c98a5e", "#20161c"], ["#f0c39c", "#e0b04a"], ["#a86f48", "#2c1c12"], ["#edbd93", "#7a4b2a"], ["#7a4a30", "#15100e"]];
export function face(i, mood = 0, coat = [C.coral, C.blue, C.green, C.sun, C.pink, "#8c6bd8", "#2bb3c0", "#f08a3c"][i % 8]) {
  const [skin, hair] = FOLK[i % FOLK.length];
  const style = [
    `<path d="M10 24C8 8 40 6 38 24c-4-7-10-9-14-9s-11 3-14 9z"/>`, `<path d="M10 25C2 14 9 2 24 2s22 12 14 23c-3-6-8-8-14-8s-11 2-14 8z"/>`, `<path d="M9 34C4 8 44 8 39 34l-4-14c-7 1-15-1-19-5l-4 7z"/>`,
    `<path d="M10 22C9 9 38 5 38 22l-3-4-22 1z"/>`, `<path d="M10 25C6 6 42 6 38 25c-2-6-8-10-14-10S12 19 10 25z"/><circle cx="24" cy="7" r="6"/>`, `<path d="M11 20C12 9 36 9 37 20c-8-3-18-3-26 0z"/>`, `<path d="M8 38C5 6 43 6 40 38l-4-16c-8 0-17-3-20-7-1 4-3 7-4 8z"/>`, `<path d="M10 23c0-6 3-11 7-12 2-4 12-5 15 0 4 1 7 6 6 12-9-6-19-6-28 0z"/>`,
  ][i % 8];
  const mouth = mood > 0 ? "M18 32q6 6.5 12 0" : mood < 0 ? "M18 35q6-6 12 0" : "M19 33h10";
  const brow = mood < 0 ? `<path d="M15 21l6 2.5M33 21l-6 2.5" stroke="${INK}" stroke-width="2" stroke-linecap="round"/>` : "";
  return `<svg class="face" viewBox="0 0 48 48" aria-hidden="true"><path d="M7 48q2-10 17-10t17 10z" fill="${coat}"/><circle cx="24" cy="26" r="14" fill="${skin}"/><g fill="${hair}">${style}</g><circle cx="19" cy="27" r="1.9" fill="${INK}"/><circle cx="29" cy="27" r="1.9" fill="${INK}"/>${brow}<path d="${mouth}" stroke="${INK}" stroke-width="2.2" fill="none" stroke-linecap="round"/></svg>`;
}

// Building blocks for other scenes, such as the cover of the PDF guide.
export { bikeIso, box, cyl, dark, disc, flat, light, poly, quadL, quadR, roof, shadow, winL, winR, LOTS };
