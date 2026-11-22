// Go to: Cmd+K or Ctrl+K opens a list of pages, roles, skills, tools, and sidebar actions. Type to filter, arrows to move, Enter to open.
// It is a modal <dialog>, so the browser keeps the focus in it and Esc closes it.

import { el, returnTo } from "./dom.js";

const MAX_SHOWN = 50;

let entriesOf = () => [];
let shown = [];
let active = 0;

const dialog = () => document.getElementById("palette");
const input = () => document.getElementById("palette-input");
const list = () => document.getElementById("palette-list");

// Each letter of the query in order, so "nsk" finds "New skill". A match at the start of a word ranks first.
function score(label, query) {
  const text = label.toLowerCase();
  if (!query) return 1;
  const at = text.indexOf(query);
  if (at === 0) return 4;
  if (at > 0) return text[at - 1] === " " || text[at - 1] === "/" ? 3 : 2;
  let from = 0;
  for (const letter of query) {
    from = text.indexOf(letter, from) + 1;
    if (!from) return 0;
  }
  return 1;
}

function show() {
  const query = input().value.trim().toLowerCase();
  shown = entriesOf()
    .map((entry) => ({ entry, rank: score(`${entry.label} ${entry.hint ?? ""}`, query) }))
    .filter((e) => e.rank > 0)
    .sort((a, b) => b.rank - a.rank)
    .slice(0, MAX_SHOWN)
    .map((e) => e.entry);
  active = 0;
  list().replaceChildren(...(shown.length
    ? shown.map((entry, i) => {
      // The hint shows on the first row of each kind, and on every row whose name is not alone, so two rows never look the same.
      const twin = shown.some((other) => other !== entry && other.label === entry.label);
      const first = entry.hint !== shown[i - 1]?.hint || twin;
      const option = el("li", { id: `palette-${i}`, role: "option", className: "palette-option" },
        el("span", {}, entry.label), entry.hint && first ? el("span", { className: "muted" }, entry.hint) : null);
      if (entry.hint) option.ariaLabel = `${entry.label}, ${entry.hint}`;
      option.onclick = () => go(entry);
      option.onpointermove = () => mark(i);
      return option;
    })
    : [el("li", { className: "palette-empty muted" }, "Nothing matches.")]));
  // The list is not a live region, so a screen reader hears the count from the status line.
  document.getElementById("palette-status").textContent = shown.length ? `${shown.length} ${shown.length === 1 ? "match" : "matches"}.` : "Nothing matches.";
  mark(0);
}

function mark(index) {
  if (!shown.length) {
    input().removeAttribute("aria-activedescendant");
    return;
  }
  active = (index + shown.length) % shown.length;
  for (const [i, option] of [...list().children].entries()) option.ariaSelected = String(i === active);
  input().setAttribute("aria-activedescendant", `palette-${active}`);
  list().children[active]?.scrollIntoView({ block: "nearest" });
}

// An entry opens a page (href) or does an action (run).
function go(entry) {
  dialog().close();
  if (entry.run) entry.run();
  else location.hash = entry.href;
}

// The focus goes back to the control that opened Go to, also when a redraw replaced it (WCAG 2.4.3).
let back = () => {};

export function openPalette() {
  if (dialog().open) return;
  back = returnTo(document.activeElement);
  input().value = "";
  show();
  dialog().showModal();
  input().focus();
}

// entries: a function that gives [{ label, hint, href }] for the view that shows now.
export function setupPalette(entries) {
  entriesOf = entries;
  const mac = /Mac|iPhone|iPad/.test(navigator.userAgent);
  document.querySelector("#palette-open kbd").textContent = mac ? "⌘K" : "Ctrl K";
  input().addEventListener("input", show);
  input().addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      mark(active + (event.key === "ArrowDown" ? 1 : -1));
    } else if (event.key === "Enter" && shown[active]) {
      event.preventDefault();
      go(shown[active]);
    }
  });
  // The browser puts the focus back only on the same node. A redrawn opener needs the twin.
  // A go to a page moves the focus itself, so back runs only when the focus has nowhere to go.
  dialog().addEventListener("close", () => setTimeout(() => {
    if (document.activeElement === document.body) back();
  }));
  // A click on the dark area outside the box closes it.
  dialog().addEventListener("click", (event) => {
    if (event.target === dialog()) dialog().close();
  });
  document.getElementById("palette-open").addEventListener("click", openPalette);
  document.addEventListener("keydown", (event) => {
    if (event.key.toLowerCase() === "k" && (event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey) {
      event.preventDefault();
      if (dialog().open) dialog().close();
      else openPalette();
    }
  });
}
