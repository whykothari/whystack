export function el(tag, props, ...children) {
  // dataset cannot be assigned, so its keys are copied onto the node's own dataset.
  const { dataset, ...rest } = props ?? {};
  const node = Object.assign(document.createElement(tag), rest);
  if (dataset) Object.assign(node.dataset, dataset);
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
  info: "M10 17.5a7.5 7.5 0 1 0 0-15 7.5 7.5 0 0 0 0 15zM10 9v5M10 6.2v.2",
  link: "M8.5 11.5a3 3 0 0 0 4.2 0l3-3a3 3 0 0 0-4.2-4.2l-1 1M11.5 8.5a3 3 0 0 0-4.2 0l-3 3a3 3 0 0 0 4.2 4.2l1-1",
  use: "M3 10h9M9 7l3 3-3 3M13 4h4v12h-4",
  sync: "M16 7a6.5 6.5 0 0 0-11.5-1.5M4 13a6.5 6.5 0 0 0 11.5 1.5M4.5 2.5v3h3M15.5 17.5v-3h-3",
  branch: "M6 3v14M6 13a4 4 0 0 1 4-4h2a3 3 0 0 0 3-3V3",
  close: "M5 5l10 10M15 5 5 15",
  warn: "M10 3 2 17h16L10 3zM10 8.5v4M10 14.8v.2",
  download: "M10 3v10M6 9l4 4 4-4M4 16h12",
  history: "M3.5 10a6.5 6.5 0 1 0 2-4.7M3 3v3.5h3.5M10 6.5V10l2.5 1.5",
  external: "M7 13l6-6M8.5 7H13v4.5",
  message: "M3 4h14v9H8l-4 3v-3H3z",
  bolt: "M11 2 4 11h5l-1 7 7-9h-5l1-7z",
  file: "M5 2.5h6.5L15 6v11.5H5zM11.5 2.5V6H15",
  terminal: "M3 4h14v12H3zM6 8l2.5 2L6 12M10 12h4",
  play: "M6 4l10 6-10 6z",
  search: "M9 15a6 6 0 1 0 0-12 6 6 0 0 0 0 12zM17 17l-3.8-3.8",
  grip: "M7.5 5h.01M12.5 5h.01M7.5 10h.01M12.5 10h.01M7.5 15h.01M12.5 15h.01",
  plus: "M10 4v12M4 10h12",
  copy: "M7 7h9v10H7zM4 13V3h9",
  chevron: "M8 5l5 5-5 5",
  chevronLeft: "M12 5l-5 5 5 5",
  plug: "M7.5 2.5v4M12.5 2.5v4M5 6.5h10v3a5 5 0 0 1-10 0zM10 14.5v3",
};

// The page runs at the root of the local server and under a folder on the hosted site, so every URL is relative.
export async function getJson(url, options) {
  const response = await fetch(url, options);
  const body = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(body.error ?? response.statusText);
  return body;
}

// A version with a build hash at its end, such as Cursor's 2026.11.22-e9042b2, shows without the hash.
// The full version stays in the tooltip of the version.
export const shortVersion = (v) => (v ? String(v).replace(/-[0-9a-f]{7,}$/, "") : v);
export const versionText = (v) => el("span", { title: v && shortVersion(v) !== v ? v : "" }, shortVersion(v));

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
  return el("span", { className: `badge ${tone}` }, ...[text].flat());
}

export function loadBadge(load) {
  if (load === "auto") return badge("auto", "on");
  if (load === "call") return badge("on call");
  if (load === "off") return badge("off", "warning");
  return badge("mixed", "warning");
}

export function pre(text) {
  return el("pre", {}, text);
}

export function field(label, ...value) {
  return el("div", { className: "field" }, el("span", { className: "muted" }, label), el("span", {}, ...value));
}

// A short note at the bottom of the window, such as "Saved". The status role makes a screen reader read it.
// One timer for each toast, so a toast in a modal does not keep the page toast on screen.
const toastTimers = new WeakMap();

// The top modal holds the focus. Go to opens over Usage but comes earlier in the page, so page order is no guide.
function topModal() {
  const open = [...document.querySelectorAll("dialog[open]")];
  return open.find((d) => d.contains(document.activeElement)) ?? open.at(-1) ?? null;
}

export function toast(text) {
  // An open modal makes the page inert and covers it, so the note shows in the top modal's own toast (WCAG 4.1.3).
  const host = topModal();
  let node = document.getElementById("toast");
  if (host) {
    node = host.querySelector(":scope > .toast");
    if (!node) {
      node = el("p", { className: "toast", role: "status" });
      // Under the modal's header, in the flow, so the note covers no control in the modal.
      const head = host.querySelector(":scope > header");
      if (head) head.after(node);
      else host.prepend(node);
    }
  }
  const target = node;
  target.textContent = "";
  clearTimeout(toastTimers.get(target));
  // A short wait first, so a screen reader reads the same note again. A timer, not a frame, because a background tab runs no frames.
  toastTimers.set(target, setTimeout(() => {
    target.textContent = text;
    toastTimers.set(target, setTimeout(() => (target.textContent = ""), 6000));
  }, 30));
}

// A selector that finds the same control after a redraw: its focus key, id, label, link, or tag and text.
function sameControl(node) {
  const attr = (name, value) => `${node.tagName}[${name}="${CSS.escape(value)}"]`;
  if (node.dataset.focusKey) return { selector: attr("data-focus-key", node.dataset.focusKey) };
  if (node.dataset.choice && node.closest("[data-limit]")) return { selector: `[data-limit="${CSS.escape(node.closest("[data-limit]").dataset.limit)}"] ${attr("data-choice", node.dataset.choice)}` };
  if (node.id) return { selector: `#${CSS.escape(node.id)}` };
  if (node.getAttribute("aria-label")) return { selector: attr("aria-label", node.getAttribute("aria-label")) };
  if (node.getAttribute("href")) return { selector: attr("href", node.getAttribute("href")) };
  return { selector: node.tagName, text: node.textContent };
}

// A note for a screen reader only. The page already shows the result, so a visible toast would only repeat it.
export function announce(text) {
  // An open modal makes the page inert, so a note goes to the top modal's own status line (WCAG 4.1.3).
  const host = topModal();
  let node = document.getElementById("announce");
  if (host) {
    node = host.querySelector(":scope > [data-announce]");
    if (!node) {
      node = host.appendChild(el("p", { className: "visually-hidden", role: "status" }));
      node.dataset.announce = "";
    }
  }
  node.textContent = "";
  // A short timer, not a frame: a background tab runs no frames, and the note must still change.
  setTimeout(() => (node.textContent = text), 30);
}

// A way back to a control that a redraw can replace while a modal covers it, such as a Usage button under Go to.
export function returnTo(node) {
  if (!node || node === document.body) return () => {};
  const match = sameControl(node);
  return () => {
    const twin = node.isConnected ? node : [...document.querySelectorAll(match.selector)].find((n) => match.text === undefined || n.textContent === match.text);
    if (!twin) return;
    // A read can move the row, so the control comes into view with the focus (WCAG 2.4.7).
    twin.focus({ preventScroll: true });
    twin.scrollIntoView({ block: "nearest" });
  };
}

// A redraw replaces the controls. The focus goes to the same control in the new content, so Tab goes on from there (WCAG 2.4.3).
export function keepFocus(container, redraw) {
  const focused = document.activeElement;
  const inside = focused && focused !== container && container.contains(focused);
  const match = inside ? sameControl(focused) : null;
  // A text field keeps its caret and selection across the redraw.
  if (match && typeof focused.selectionStart === "number") match.range = [focused.selectionStart, focused.selectionEnd];
  redraw();
  if (!match) return;
  // A node that the redraw moved, such as a kept heading, is still in the page but lost the focus.
  if (focused.isConnected) {
    if (document.activeElement !== focused) focused.focus({ preventScroll: true });
    return;
  }
  const twin = findTwin(container, match);
  if (twin) focusTwin(twin, match);
  // The new content can come after a read, so the match waits for focusLost().
  else lost = { container, match };
}

// The control that a redraw removed before its twin was drawn.
let lost = null;

function focusTwin(twin, match) {
  // A heading takes the focus only with a tabindex. The page put one on the old heading, so the new one gets it too.
  if (/^H[1-6]$/.test(twin.tagName) && !twin.hasAttribute("tabindex")) twin.tabIndex = -1;
  twin.focus({ preventScroll: true });
  // Only text fields have a selection. A checkbox or button twin throws on setSelectionRange.
  if (match.range && typeof twin.selectionStart === "number") twin.setSelectionRange(...match.range);
}

function findTwin(container, match) {
  return [...container.querySelectorAll(match.selector)].find((n) => match.text === undefined || n.textContent === match.text);
}

// After content comes in, the focus goes back to the lost control's twin, if the focus is still on the body (WCAG 2.4.3).
export function focusLost() {
  if (!lost) return;
  if (!lost.container.isConnected || (document.activeElement && document.activeElement !== document.body)) {
    lost = null;
    return;
  }
  const twin = findTwin(lost.container, lost.match);
  if (twin) {
    const { match } = lost;
    lost = null;
    focusTwin(twin, match);
  }
}

const inspector = () => document.getElementById("inspector");

// The control that opened the inspector. The focus goes back to it when the inspector closes.
let opener = null;

// Under 1100px the inspector floats over the main area, and under 720px over the sidebar too.
// What it covers is inert, so Tab cannot reach a control under it.
const floating = matchMedia("(max-width: 1100px)");
const covering = matchMedia("(max-width: 720px)");
const setInert = () => {
  const open = !inspector().hidden;
  document.getElementById("main").inert = open && floating.matches;
  document.querySelector(".sidebar").inert = open && covering.matches;
};
floating.addEventListener("change", setInert);
covering.addEventListener("change", setInert);

const lostFocus = () => !document.activeElement || document.activeElement === document.body;

// The focus moves into the inspector when it opens, or when new content replaces the focused control in it.
export function openInspector(title, ...nodes) {
  const wasHidden = inspector().hidden;
  if (wasHidden) opener = document.activeElement;
  const heading = document.getElementById("inspector-title");
  heading.textContent = title;
  document.getElementById("inspector-body").replaceChildren(...nodes.filter(Boolean));
  inspector().hidden = false;
  setInert();
  if (wasHidden || lostFocus()) heading.focus();
}

export function closeInspector() {
  if (inspector().hidden) return;
  const focusInside = inspector().contains(document.activeElement);
  inspector().hidden = true;
  setInert();
  if (focusInside || lostFocus()) {
    // A redraw can replace the opener. A control with the same focus key then takes the focus.
    const key = opener?.dataset?.focusKey;
    const twin = key && document.querySelector(`[data-focus-key="${CSS.escape(key)}"]`);
    if (opener?.isConnected) opener.focus();
    else if (twin) twin.focus();
    else (opener?.dataset?.fallback && document.querySelector(opener.dataset.fallback) || document.getElementById("main"))?.focus();
  }
  opener = null;
}

export function inspectorOpen() {
  return !inspector().hidden;
}
