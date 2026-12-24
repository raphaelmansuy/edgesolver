// The joiner's problem as a picture: tables across, chairs up.
const svg = document.querySelector("#plot"), slider = document.querySelector("#profit");
const X = (t) => 60 + t * 7.6, Y = (c) => 370 - c * 3.3;
const best = 2600;
const line = (t0, c0, t1, c1, cls) => `<line class="${cls}" x1="${X(t0)}" y1="${Y(c0)}" x2="${X(t1)}" y2="${Y(c1)}"/>`;
function draw() {
  const p = Number(slider.value);
  const area = [[0, 0], [40, 0], [40, 20], [20, 60], [0, 80]].map(([t, c]) => `${X(t)},${Y(c)}`).join(" ");
  const ticks = [0, 20, 40, 60].map((t) => `<text x="${X(t)}" y="390" text-anchor="middle">${t}</text>`).join("") + [0, 20, 40, 60, 80, 100].map((c) => `<text x="50" y="${Y(c) + 5}" text-anchor="end">${c}</text>`).join("");
  svg.innerHTML = `<defs><clipPath id="frame"><rect x="60" y="20" width="480" height="350"/></clipPath></defs><rect x="60" y="20" width="480" height="350" fill="#f4f8fe"/>${ticks}<text x="300" y="414" text-anchor="middle">Tables</text><text x="16" y="195" text-anchor="middle" transform="rotate(-90 16 195)">Chairs</text>
  <g clip-path="url(#frame)"><polygon class="area" points="${area}"/>${line(0, 100, 50, 0, "r1")}${line(0, 80, 80, 0, "r2")}${line(40, 0, 40, 110, "r3")}${line(0, p / 30, p / 40, 0, "profit")}</g>
  <text class="r1t" x="${X(5) + 8}" y="${Y(92)}">Work: 100 hours</text><text class="r2t" x="${X(45)}" y="${Y(41)}">Wood: 80 planks</text><text class="r3t" x="${X(40) + 8}" y="${Y(96)}">Demand: 40 tables</text>
  <circle cx="${X(20)}" cy="${Y(60)}" r="${p === best ? 11 : 6}" class="${p === best ? "hit" : "dot"}"/>${p === best ? `<text class="hit-t" x="${X(20) + 18}" y="${Y(60) - 8}">20 tables, 60 chairs</text>` : ""}`;
  document.querySelector("#profit-out").textContent = `$${p.toLocaleString("en-US")}`;
  document.querySelector("#plot-says").textContent = p < best ? "Many plans on this line keep every rule. You can do better, so keep sliding." : p === best ? "This is it. Only one plan is left, and it is a corner. $2,600 is the most she can earn." : "No plan on this line keeps every rule. That much profit is impossible.";
}
slider.addEventListener("input", draw);
draw();
