export function el(tag, props, ...children) {
  const { dataset, ...rest } = props ?? {};
  const node = Object.assign(document.createElement(tag), rest);
  if (dataset) Object.assign(node.dataset, dataset);
  node.append(...children.filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}

// Icons: Lucide 1.70.0 (lucide.dev).
//
// ISC License
//
// Copyright (c) 2026 Lucide Icons and Contributors
//
// Permission to use, copy, modify, and/or distribute this software for any
// purpose with or without fee is hereby granted, provided that the above
// copyright notice and this permission notice appear in all copies.
//
// THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
// WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
// MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
// ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
// WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
// ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
// OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
//
// check, info, link, log-in, x, triangle-alert, download, arrow-up-right, search, plus, chevron-right,
// and lock come from Feather:
//
// The MIT License (MIT)
//
// Copyright (c) 2013-present Cole Bemis
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.
const ICONS = {
  home: '<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/><path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  stack: '<path d="M12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83z"/><path d="M2 12a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 12"/><path d="M2 17a1 1 0 0 0 .58.91l8.6 3.91a2 2 0 0 0 1.65 0l8.58-3.9A1 1 0 0 0 22 17"/>',
  mac: '<path d="M18 5a2 2 0 0 1 2 2v8.526a2 2 0 0 0 .212.897l1.068 2.127a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45l1.068-2.127A2 2 0 0 0 4 15.526V7a2 2 0 0 1 2-2z"/><path d="M20.054 15.987H3.946"/>',
  branch: '<line x1="6" x2="6" y1="3" y2="15"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>',
  folder: '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
  chart: '<path d="M3 3v16a2 2 0 0 0 2 2h16"/><path d="M18 17V9"/><path d="M13 17V5"/><path d="M8 17v-3"/>',
  coin: '<path d="M13.744 17.736a6 6 0 1 1-7.48-7.48"/><path d="M15 6h1v4"/><path d="m6.134 14.768.866-.5 2 3.464"/><circle cx="16" cy="8" r="6"/>',
  gauge: '<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  info: '<circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/>',
  link: '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
  use: '<path d="M12 10v6"/><path d="M9 13h6"/><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
  sync: '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
  hook: '<path d="m17.586 11.414-5.93 5.93a1 1 0 0 1-8-8l3.137-3.137a.707.707 0 0 1 1.207.5V10"/><path d="M20.414 8.586 22 7"/><circle cx="19" cy="10" r="2"/>',
  close: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  pencil: '<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/><path d="m15 5 4 4"/>',
  trash: '<path d="M10 11v6"/><path d="M14 11v6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M3 6h18"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  warn: '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
  download: '<path d="M12 15V3"/><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/>',
  history: '<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l4 2"/>',
  external: '<path d="M7 7h10v10"/><path d="M7 17 17 7"/>',
  message: '<path d="M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z"/>',
  bolt: '<path d="M15.914 4a1.5 1.5 0 00-2.474-1.561l-9 9A1.5 1.5 0 005.5 14h4.002a.5.5 0 01.471.666L8.086 20a1.5 1.5 0 002.475 1.56l9-9A1.5 1.5 0 0018.5 10h-3.997a.5.5 0 01-.472-.667z"/>',
  "square-plus": '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M8 12h8"/><path d="M12 8v8"/>',
  "square-dot": '<rect width="18" height="18" x="3" y="3" rx="2"/><circle cx="12" cy="12" r="1.5" fill="currentColor"/>',
  diff: '<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M9 10h6"/><path d="M12 7v6"/><path d="M9 17h6"/>',
  file: '<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/><path d="M14 2v5a1 1 0 0 0 1 1h5"/>',
  terminal: '<path d="m7 11 2-2-2-2"/><path d="M11 13h4"/><rect width="18" height="18" x="3" y="3" rx="2" ry="2"/>',
  play: '<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/>',
  search: '<path d="m21 21-4.34-4.34"/><circle cx="11" cy="11" r="8"/>',
  grip: '<circle cx="9" cy="12" r="1"/><circle cx="9" cy="5" r="1"/><circle cx="9" cy="19" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="15" cy="5" r="1"/><circle cx="15" cy="19" r="1"/>',
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  panel: '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18"/>',
  more: '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  chevron: '<path d="m9 18 6-6-6-6"/>',
  chevronLeft: '<path d="m15 18-6-6 6-6"/>',
  lock: '<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
  signin: '<path d="m10 17 5-5-5-5"/><path d="M15 12H3"/><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/>',
  spinner: '<path d="M21 12a9 9 0 1 1-6.219-8.56"/>',
  eye: '<path d="M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0"/><circle cx="12" cy="12" r="3"/>',
  eyeOff: '<path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49"/><path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/><path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/><path d="m2 2 20 20"/>',
  undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11"/>',
  save: '<path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7"/><path d="M7 3v4a1 1 0 0 0 1 1h7"/>',
  sortUp: '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
  sortDown: '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
  sortBoth: '<path d="m7 15 5 5 5-5"/><path d="m7 9 5-5 5 5"/>',
  plug: '<path d="M12 22v-5"/><path d="M15 8V2"/><path d="M17 8a1 1 0 0 1 1 1v4a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1z"/><path d="M9 8V2"/>',
};

export async function getJson(url, options) {
  const response = await fetch(url, options);
  const body = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(body.error ?? response.statusText);
  return body;
}

export function readStored(key) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function store(key, text) {
  try {
    localStorage.setItem(key, text);
  } catch {}
}

export const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
export const changeCounts = (added, removed) => [el("span", { className: "token-add" }, `+${added}`), " ", el("span", { className: "token-del" }, `\u2212${removed}`)];
export const shortVersion = (v) => (v ? String(v).replace(/-[0-9a-f]{7,}$/, "") : v);
export const versionText = (v) => el("span", { title: v && shortVersion(v) !== v ? v : "" }, shortVersion(v));

export function postJson(url, data) {
  return getJson(url, { method: "POST", body: JSON.stringify(data ?? {}) });
}

export function icon(name) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  svg.innerHTML = ICONS[name];
  return svg;
}

export function badge(text, tone = "muted") {
  return el("span", { className: `badge ${tone}` }, ...[text].flat());
}

export function loadBadge(load) {
  if (load === "auto") return badge("auto", "on");
  if (load === "call") return badge("on call");
  return badge("mixed", "warning");
}

export function pre(text) {
  return el("pre", {}, text);
}

export function field(label, ...value) {
  return el("div", { className: "field" }, el("span", { className: "muted" }, label), el("span", {}, ...value));
}

const liveTimers = new WeakMap();

function speak(node, text, clearAfter = 0) {
  node.textContent = "";
  clearTimeout(liveTimers.get(node));
  liveTimers.set(node, setTimeout(() => {
    node.textContent = text;
    if (clearAfter) liveTimers.set(node, setTimeout(() => (node.textContent = ""), clearAfter));
  }, 30));
}

function topModal() {
  const open = [...document.querySelectorAll("dialog[open]")];
  return open.find((d) => d.contains(document.activeElement)) ?? open.at(-1) ?? null;
}

export function toast(text) {
  const host = topModal();
  let node = document.getElementById("toast");
  if (host) {
    node = host.querySelector(":scope > .toast");
    if (!node) {
      node = el("p", { className: "toast", role: "status" });
      const head = host.querySelector(":scope > header");
      if (head) head.after(node);
      else host.prepend(node);
    }
  }
  speak(node, text, 6000);
}

function sameControl(node) {
  const attr = (name, value) => `${node.tagName}[${name}="${CSS.escape(value)}"]`;
  if (node.dataset.focusKey) return { selector: attr("data-focus-key", node.dataset.focusKey) };
  if (node.dataset.choice && node.closest("[data-limit]")) return { selector: `[data-limit="${CSS.escape(node.closest("[data-limit]").dataset.limit)}"] ${attr("data-choice", node.dataset.choice)}` };
  if (node.id) return { selector: `#${CSS.escape(node.id)}` };
  if (node.getAttribute("aria-label")) return { selector: attr("aria-label", node.getAttribute("aria-label")) };
  if (node.getAttribute("href")) return { selector: attr("href", node.getAttribute("href")) };
  return { selector: node.tagName, text: node.textContent };
}

export function announce(text) {
  const host = topModal();
  let node = document.getElementById("announce");
  if (host) {
    node = host.querySelector(":scope > [data-announce]");
    if (!node) {
      node = host.appendChild(el("p", { className: "visually-hidden", role: "status" }));
      node.dataset.announce = "";
    }
  }
  speak(node, text);
}

export function returnTo(node) {
  if (!node || node === document.body) return () => {};
  const match = sameControl(node);
  return () => {
    const twin = node.isConnected ? node : findTwin(document, match);
    if (!twin) return;
    twin.focus({ preventScroll: true });
    twin.scrollIntoView({ block: "nearest" });
  };
}

export function keepFocus(container, redraw) {
  const focused = document.activeElement;
  const inside = focused && focused !== container && container.contains(focused);
  const match = inside ? sameControl(focused) : null;
  if (match && typeof focused.selectionStart === "number") match.range = [focused.selectionStart, focused.selectionEnd];
  redraw();
  if (!match) return;
  if (focused.isConnected) {
    if (document.activeElement !== focused) focused.focus({ preventScroll: true });
    return;
  }
  const twin = findTwin(container, match);
  if (twin) focusTwin(twin, match);
  else lost = { container, match };
}

let lost = null;

function focusTwin(twin, match) {
  if (/^H[1-6]$/.test(twin.tagName) && !twin.hasAttribute("tabindex")) twin.tabIndex = -1;
  twin.focus({ preventScroll: true });
  if (match.range && typeof twin.selectionStart === "number") twin.setSelectionRange(...match.range);
}

function findTwin(container, match) {
  return [...container.querySelectorAll(match.selector)].find((n) => match.text === undefined || n.textContent === match.text);
}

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

let opener = null;

const floating = matchMedia("(max-width: 960px)");
const covering = matchMedia("(max-width: 720px)");
const setInert = () => {
  const open = !inspector().hidden;
  document.getElementById("main").inert = open && floating.matches;
  document.querySelector(".sidebar").inert = open && covering.matches;
};
floating.addEventListener("change", setInert);
covering.addEventListener("change", setInert);

const lostFocus = () => !document.activeElement || document.activeElement === document.body;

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

export function closeOnBackdrop(dialog, busy = () => false) {
  let downOnBackdrop = false;
  dialog.addEventListener("pointerdown", (event) => (downOnBackdrop = event.target === dialog));
  dialog.addEventListener("click", (event) => {
    if (downOnBackdrop && event.target === dialog && !busy()) dialog.close();
    downOnBackdrop = false;
  });
}

export function foldToggle(button, root, noun, state) {
  const draw = () => {
    root.classList.toggle("folded", state.folded);
    button.ariaExpanded = String(!state.folded);
    button.ariaLabel = button.title = `${state.folded ? "Show" : "Hide"} ${noun}`;
  };
  button.onclick = () => {
    state.folded = !state.folded;
    draw();
  };
  draw();
}

export function placeMenu(menu, box, below, width) {
  if (box.bottom < 0 || box.top > innerHeight) return menu.hidePopover();
  menu.style.setProperty("top", below ? `${Math.round(box.bottom + 4)}px` : "auto");
  menu.style.setProperty("bottom", below ? "auto" : `${Math.round(innerHeight - box.top + 4)}px`);
  menu.style.setProperty("left", `${Math.round(Math.max(8, Math.min(box.left, innerWidth - width - 8)))}px`);
}

export function menuKeys(menu, opener, itemsOf) {
  menu.addEventListener("keydown", (event) => {
    const items = itemsOf();
    const at = items.indexOf(document.activeElement);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      menu.hidePopover();
      opener.focus();
    }
  });
}

export function roleMenu(opener, menu, width = 180) {
  menu.style.width = `${width}px`;
  menu.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    const box = opener.getBoundingClientRect();
    menu.style.maxHeight = `${Math.max(80, innerHeight - box.bottom - 12)}px`;
    menu.style.setProperty("top", `${Math.round(box.bottom + 4)}px`);
    menu.style.setProperty("left", `${Math.max(4, Math.round(box.right - width))}px`);
  });
  menu.addEventListener("toggle", (event) => {
    opener.ariaExpanded = String(event.newState === "open");
    if (event.newState === "open") menu.querySelector(".role-menu-item")?.focus();
  });
  menu.addEventListener("click", (event) => event.target.closest("a") && menu.hidePopover());
  menuKeys(menu, opener, () => [...menu.querySelectorAll(".role-menu-item")]);
  opener.popoverTargetElement = menu;
  return [opener, menu];
}
