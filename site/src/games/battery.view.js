import { COLORS as C } from "../js/art.js";
import { BUY, SELL, cash, levels } from "./battery.model.js";

export const help = "Tap an hour once to charge the battery, twice to sell, three times to rest. Buy when bars are short, sell when they are tall.";
export const act = ({ plan, what, arg }) => (what === "hour" ? { act: plan.act.with(arg, plan.act[arg] === BUY ? SELL : plan.act[arg] === SELL ? 0 : BUY) } : undefined);
const WORD = { [BUY]: "charging", [SELL]: "selling", 0: "resting" };

export function draw({ s, plan, locked }) {
  const lv = levels(plan);
  const top = 172, low = -20, y = (v) => ((v - low) / (top - low)) * 100;
  const peak = Math.max(0, ...lv);
  return `<div class="scroll" tabindex="0" role="group" aria-label="The day, scroll sideways to see all 24 hours"><div class="day"><svg class="sky" viewBox="0 0 960 74" preserveAspectRatio="none" aria-hidden="true"><defs><linearGradient id="sky"><stop offset="0" stop-color="#27307a"/><stop offset=".22" stop-color="#4a5bb8"/><stop offset=".32" stop-color="#ffc98a"/><stop offset=".42" stop-color="#9fdcfb"/><stop offset=".66" stop-color="#9fdcfb"/><stop offset=".78" stop-color="#ffb07a"/><stop offset=".88" stop-color="#4a5bb8"/><stop offset="1" stop-color="#27307a"/></linearGradient></defs><rect width="960" height="74" rx="14" fill="url(#sky)"/><circle cx="545" cy="32" r="19" fill="${C.sun}"/><path d="M78 20a17 17 0 1 0 17 25 14 14 0 0 1-17-25z" fill="#fff3d9"/><g fill="#fff" opacity=".8"><circle cx="150" cy="18" r="2"/><circle cx="196" cy="42" r="1.6"/><circle cx="34" cy="50" r="1.6"/><circle cx="900" cy="22" r="2"/><circle cx="926" cy="50" r="1.6"/><circle cx="860" cy="46" r="1.6"/></g></svg>
  <div class="bars">${s.prices.map((p, h) => {
    const a = plan.act[h], money = cash(s, h, a);
    return `<button type="button" class="hour ${a === BUY ? "buy" : a === SELL ? "sell" : ""} ${lv[h] > s.size || lv[h] < 0 ? "bad" : ""}" data-do="hour" data-arg="${h}" ${locked ? "disabled" : ""} aria-label="${h}:00, price $${p}, ${WORD[a]}"><span class="price" style="bottom:${y(Math.max(p, 0))}%">${p}</span><i class="pbar" style="bottom:${y(Math.min(p, 0))}%;height:${y(Math.max(p, 0)) - y(Math.min(p, 0))}%"></i><span class="money">${a ? `${money < 0 ? "−" : "+"}${Math.abs(Math.round(money))}` : ""}</span></button>`;
  }).join("")}<span class="zero" style="bottom:${y(0)}%"></span></div>
  <div class="charge" role="img" aria-label="Energy in the battery through the day, at most ${peak} of ${s.size} megawatt hours">${lv.map((v) => `<span class="${v > s.size || v < 0 ? "bad" : ""}"><i style="height:${Math.max(0, Math.min(1, v / s.size)) * 100}%"></i></span>`).join("")}</div>
  <div class="clock">${s.prices.map((_, h) => `<span>${h % 3 ? "" : `${h}h`}</span>`).join("")}</div></div></div>
  <p class="legend"><span><i class="sw" style="background:${C.green}"></i> Charging</span><span><i class="sw" style="background:${C.coral}"></i> Selling</span><span>Bars show the price of 1 MWh in dollars. Lower strip: how full the battery is.</span></p>`;
}
