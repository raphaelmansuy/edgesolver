import { best } from "./stars.js";

const calm = matchMedia("(prefers-reduced-motion: reduce)");
if (calm.matches) document.querySelectorAll("svg").forEach((s) => s.pauseAnimations?.());

// Hovering a sign lifts its building, and the other way round.
document.querySelectorAll(".town a").forEach((a) => {
  const id = a.dataset.id ?? a.dataset.for;
  const both = document.querySelectorAll(`.town [data-id="${id}"], .town [data-for="${id}"]`);
  for (const [on, off] of [["pointerenter", "pointerleave"], ["focus", "blur"]]) {
    a.addEventListener(on, () => both.forEach((x) => x.classList.add("hot")));
    a.addEventListener(off, () => both.forEach((x) => x.classList.remove("hot")));
  }
});

const cards = [...document.querySelectorAll(".card[data-id]")];
let total = 0;
for (const c of cards) {
  const n = best(c.dataset.id);
  total += n;
  if (n) c.querySelector(".earned").textContent = `${"★".repeat(n)}${"☆".repeat(3 - n)}`;
}
if (total) { const t = document.querySelector("#tally"); t.hidden = false; t.textContent = `You have ${total} of ${cards.length * 3} stars.`; }

const count = document.querySelector("#count");
document.querySelector("#filters").addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  document.querySelectorAll("#filters button").forEach((x) => x.setAttribute("aria-pressed", x === b));
  const want = b.dataset.value;
  let shown = 0;
  cards.forEach((c) => { c.hidden = want !== "all" && c.dataset.value !== want; shown += !c.hidden; });
  document.querySelectorAll(".shelfgroup").forEach((g) => { g.hidden = !g.querySelector(".card:not([hidden])"); });
  count.textContent = `${shown} game${shown === 1 ? "" : "s"}`;
});
