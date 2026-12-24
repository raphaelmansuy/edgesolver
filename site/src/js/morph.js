// Update an element to match new HTML while keeping existing nodes, so focus, slider drags and CSS transitions survive.
export function morph(target, html) {
  const next = document.createElement("div");
  next.innerHTML = html;
  children(target, next);
}
function children(a, b) {
  const from = [...a.childNodes], to = [...b.childNodes];
  to.forEach((n, i) => {
    const o = from[i];
    if (!o) a.append(n);
    else if (o.nodeName !== n.nodeName) o.replaceWith(n);
    else if (n.nodeType !== 1) { if (o.data !== n.data) o.data = n.data; }
    else node(o, n);
  });
  from.slice(to.length).forEach((n) => n.remove());
}
function node(a, b) {
  for (const { name } of [...a.attributes]) if (!b.hasAttribute(name)) a.removeAttribute(name);
  for (const { name, value } of [...b.attributes]) if (a.getAttribute(name) !== value) a.setAttribute(name, value);
  if (a.nodeName === "INPUT" && a.value !== b.getAttribute("value")) a.value = b.getAttribute("value");
  children(a, b);
}
