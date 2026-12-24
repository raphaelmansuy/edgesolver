// Cutting stock: fit customer widths onto big paper rolls.
export const PIECES = [
  { id: "poster", name: "Poster", width: 90, need: 4 },
  { id: "gift", name: "Gift wrap", width: 68, need: 5 },
  { id: "label", name: "Labels", width: 56, need: 6 },
  { id: "till", name: "Till roll", width: 38, need: 7 },
];
export const knobs = [
  { id: "width", label: "Width of the big roll", min: 190, max: 250, step: 5, value: 220, unit: "cm" },
];
export const ROLL_COST = 180;
export const goal = { dir: "min", label: "Big rolls used", format: (v) => `${v} roll${v === 1 ? "" : "s"}` };

export const scenario = ({ width }) => ({ width });
export const filled = (roll) => roll.reduce((sum, p) => sum + PIECES[p].width, 0);
export const empty = () => ({ rolls: [[]] });

/** Rule of thumb: one product at a time. Fill rolls with posters, then gift wrap, and so on. */
export function rule(s) {
  const rolls = [];
  PIECES.forEach((p, i) => {
    for (let k = 0; k < p.need; k++) {
      const last = rolls.at(-1);
      if (last && filled(last) + p.width <= s.width) last.push(i);
      else rolls.push([i]);
    }
  });
  return { rolls };
}
export function score(s, plan) {
  const count = PIECES.map((_, i) => plan.rolls.flat().filter((p) => p === i).length);
  const short = PIECES.reduce((n, p, i) => n + Math.max(0, p.need - count[i]), 0);
  const over = plan.rolls.filter((r) => filled(r) > s.width).length;
  const rolls = plan.rolls.filter((r) => r.length);
  const waste = rolls.reduce((n, r) => n + Math.max(0, s.width - filled(r)), 0);
  return {
    value: rolls.length,
    count,
    waste: rolls.length ? waste / (rolls.length * s.width) : 0,
    rules: [
      { text: "Cut every piece customers ordered", state: short ? "todo" : "ok", note: short ? `${short} pieces to go` : "order complete" },
      { text: `Pieces fit within ${s.width} cm`, state: over ? "bad" : "ok", note: over ? `${over} roll overfilled` : "all fit" },
    ],
  };
}

/** Every sensible way to cut one roll: no room left for another needed piece. */
export function patterns(s) {
  const out = [];
  const walk = (i, left, counts) => {
    if (i === PIECES.length) {
      if (PIECES.every((p, k) => counts[k] === p.need || p.width > left)) out.push(counts);
      return;
    }
    for (let n = Math.min(PIECES[i].need, Math.floor(left / PIECES[i].width)); n >= 0; n--) walk(i + 1, left - n * PIECES[i].width, [...counts, n]);
  };
  walk(0, s.width, []);
  return out;
}
const label = (c) => `cut_${c.map((n, i) => (n ? `${n}${PIECES[i].id}` : "")).filter(Boolean).join("_")}`;
export function request(s) {
  const all = patterns(s);
  return {
    action: "lp",
    language: "LP file",
    timeLimitMs: 4000,
    source: `\\ One number per cutting pattern: how many big rolls to cut that way
Minimize
 rolls: ${all.map(label).join(" + ")}
Subject To
${PIECES.map((p, i) => ` ${p.id}: ${all.filter((c) => c[i]).map((c) => `${c[i]} ${label(c)}`).join(" + ")} >= ${p.need}`).join("\n")}
Bounds
${all.map((c) => ` 0 <= ${label(c)} <= ${Math.max(...PIECES.map((p) => p.need))}`).join("\n")}
General
 ${all.map(label).join(" ")}
End`,
  };
}
export function decode(s, r) {
  const left = PIECES.map((p) => p.need);
  const rolls = [];
  for (const c of patterns(s))
    for (let k = Math.round(r.decisions[label(c)]); k > 0; k--) {
      const roll = c.flatMap((n, i) => Array(Math.min(n, left[i])).fill(i));
      roll.forEach((i) => left[i]--);
      if (roll.length) rolls.push(roll);
    }
  return { rolls };
}
export const insight = (s, plan) => {
  const sc = score(s, plan);
  const extra = score(s, rule(s)).value - sc.value;
  return `Kortral needs ${sc.value} rolls and throws away ${(sc.waste * 100).toFixed(0)}% of the paper. ${extra > 0 ? `Cutting one product at a time needs ${extra} more, which is $${(extra * ROLL_COST).toLocaleString("en-US")} of paper at $${ROLL_COST} a roll. The saving comes from mixing: a wide piece and a narrow one can close a gap that neither could fill alone.` : "At this width, cutting one product at a time happens to do just as well."}`;
};
