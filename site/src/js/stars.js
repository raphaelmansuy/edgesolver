// Stars are kept only in this browser.
const KEY = "kortral-stars";
const read = () => { try { return JSON.parse(localStorage.getItem(KEY)) ?? {}; } catch { return {}; } };
export const best = (id) => read()[id] ?? 0;
export function award(id, n) {
  const all = read();
  if (n <= (all[id] ?? 0)) return;
  try { localStorage.setItem(KEY, JSON.stringify({ ...all, [id]: n })); } catch { /* private mode: play on without saving */ }
}
