export function el(tag, props, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children.filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}

const ICONS = {
  home: "M3 10.5 10 4l7 6.5M5 9v7h4v-4h2v4h4V9",
  stack: "M10 3 2.5 7 10 11l7.5-4L10 3zM2.5 10.5 10 14.5l7.5-4M2.5 14 10 18l7.5-4",
  mac: "M4 5h12v8H4zM2 15.5h16",
  folder: "M2.5 5h5l2 2h8v9h-15z",
  chart: "M3 17h14M6 14V10M10 14V5M14 14V8",
  check: "M4 10.5 8 14.5 16 6",
  link: "M8.5 11.5a3 3 0 0 0 4.2 0l3-3a3 3 0 0 0-4.2-4.2l-1 1M11.5 8.5a3 3 0 0 0-4.2 0l-3 3a3 3 0 0 0 4.2 4.2l1-1",
  use: "M3 10h9M9 7l3 3-3 3M13 4h4v12h-4",
  sync: "M16 7a6.5 6.5 0 0 0-11.5-1.5M4 13a6.5 6.5 0 0 0 11.5 1.5M4.5 2.5v3h3M15.5 17.5v-3h-3",
  branch: "M6 3v14M6 13a4 4 0 0 1 4-4h2a3 3 0 0 0 3-3V3",
  close: "M5 5l10 10M15 5 5 15",
  warn: "M10 3 2 17h16L10 3zM10 8.5v4M10 14.8v.2",
  download: "M10 3v10M6 9l4 4 4-4M4 16h12",
  history: "M3.5 10a6.5 6.5 0 1 0 2-4.7M3 3v3.5h3.5M10 6.5V10l2.5 1.5",
  message: "M3 4h14v9H8l-4 3v-3H3z",
  bolt: "M11 2 4 11h5l-1 7 7-9h-5l1-7z",
  diff: "M6 3v8M2 7h8M3 16h7M14 3v14",
  file: "M5 2.5h6.5L15 6v11.5H5zM11.5 2.5V6H15",
  terminal: "M3 4h14v12H3zM6 8l2.5 2L6 12M10 12h4",
  play: "M6 4l10 6-10 6z",
  plug: "M7.5 2.5v4M12.5 2.5v4M5 6.5h10v3a5 5 0 0 1-10 0zM10 14.5v3",
};

// The page runs at the root of the local server and under a folder on the hosted site, so every URL is relative.
export async function getJson(url, options) {
  const response = await fetch(url, options);
  const body = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(body.error ?? response.statusText);
  return body;
}

export function postJson(url, data) {
  return getJson(url, { method: "POST", body: JSON.stringify(data ?? {}) });
}

export function icon(name) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 20 20");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", ICONS[name]);
  svg.append(path);
  return svg;
}

export function badge(text, tone = "muted") {
  return el("span", { className: `badge ${tone}` }, text);
}

export function loadBadge(load) {
  if (load === "auto") return badge("auto", "accent");
  if (load === "call") return badge("on call");
  return badge("mixed", "warning");
}

export function pre(text) {
  return el("pre", {}, text);
}

export function field(label, ...value) {
  return el("div", { className: "field" }, el("span", { className: "muted" }, label), el("span", {}, ...value));
}

const inspector = () => document.getElementById("inspector");

export function openInspector(title, ...nodes) {
  document.getElementById("inspector-title").textContent = title;
  document.getElementById("inspector-body").replaceChildren(...nodes.filter(Boolean));
  inspector().hidden = false;
}

export function closeInspector() {
  inspector().hidden = true;
}

export function inspectorOpen() {
  return !inspector().hidden;
}
