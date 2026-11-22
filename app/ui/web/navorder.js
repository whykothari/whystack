// The order of the sidebar areas, per view, as the owner set it. Drag an area to move it.
// Without a mouse: Alt+Up or Alt+Down on a focused area. With clicks only: "Move ... up" in Go to.
// The order stays in this browser only. It is a preference, not stack config.

import { el, icon } from "./dom.js";

const key = (view) => `whystack-ui.nav-order.${view}`;

function read(view) {
  try {
    const saved = JSON.parse(localStorage.getItem(key(view)));
    return Array.isArray(saved) ? saved : null;
  } catch {
    return null;
  }
}

function write(view, ids) {
  try {
    localStorage.setItem(key(view), JSON.stringify(ids));
  } catch {
    // Storage can be off, as in a private window. The order then lasts until the page reloads.
  }
}

// A screen reader hears where a moved area is now. Nothing shows on the screen.
function announce(text) {
  let live = document.getElementById("nav-live");
  if (!live) {
    live = el("p", { id: "nav-live", className: "visually-hidden", role: "status" });
    document.body.append(live);
  }
  live.textContent = text;
}

// The saved order first. An area that the saved order does not know, such as a new page, keeps its default place.
export function ordered(view, ids) {
  const saved = read(view);
  if (!saved) return ids;
  const out = saved.filter((id) => ids.includes(id));
  ids.forEach((id, i) => {
    if (!out.includes(id)) out.splice(Math.min(i, out.length), 0, id);
  });
  return out;
}

// view: the view name. ids: its areas in default order. item(id): the link of one area. onChange: draws the sidebar again.
export function navOrder({ view, ids, item, name, onChange }) {
  const move = (id, to, focusKey) => {
    const order = ordered(view, ids).filter((other) => other !== id);
    const place = Math.max(0, Math.min(order.length, to));
    order.splice(place, 0, id);
    write(view, order);
    onChange(focusKey);
    announce(`${name(id)} is now ${place + 1} of ${order.length}.`);
  };

  function build() {
    return ordered(view, ids).map((id, index) => {
      const link = item(id);
      link.dataset.id = id;
      link.dataset.key = `nav:${id}`;
      // The browser's own link drag would show a second, ghost copy, so the page runs its own drag.
      link.draggable = false;
      link.append(el("span", { className: "nav-grip", title: "Drag to move, or use Go to" }, icon("grip")));
      link.addEventListener("keydown", (event) => {
        if (!event.altKey || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) return;
        event.preventDefault();
        move(id, index + (event.key === "ArrowUp" ? -1 : 1), link.dataset.key);
      });
      return link;
    });
  }

  return { build, move };
}

// Drag on the sidebar with a mouse or pen. The area itself lifts and follows the pointer, and the other areas
// slide out of the way, so only one copy of the area shows. A narrow window lays the areas out in a row, so it reads x there.
// Touch keeps the sidebar scroll. Esc stops a drag. actions.move() saves the new place.
const START = 4; // pixels the pointer must move before a press becomes a drag, so a click still opens the area

const narrow = matchMedia("(max-width: 720px)");

export function dragToReorder(nav, actions) {
  let drag = null;

  const finish = (save) => {
    if (!drag) return;
    const { link, others, from, to, started } = drag;
    drag = null;
    if (!started) return;
    nav.classList.remove("sorting");
    link.classList.remove("dragging");
    for (const a of [link, ...others]) a.style.transform = "";
    // A drag ends with a click, which must not open the area. Only that one click is stopped.
    const stop = (event) => event.preventDefault();
    nav.addEventListener("click", stop, { once: true, capture: true });
    setTimeout(() => nav.removeEventListener("click", stop, { capture: true }));
    if (save && to !== from) actions.move()(link.dataset.id, to, `nav:${link.dataset.id}`);
  };

  nav.addEventListener("pointerdown", (event) => {
    const link = event.target.closest?.("a.nav-item[data-id]");
    if (!link || event.button !== 0 || event.pointerType === "touch" || event.altKey || event.metaKey || event.ctrlKey || event.shiftKey) return;
    // The narrow Pages menu is a 2-column grid. The drag works on one axis only, so it is off there.
    if (narrow.matches) return;
    const items = [...nav.querySelectorAll("a.nav-item[data-id]")];
    const horizontal = getComputedStyle(nav).flexDirection === "row" && getComputedStyle(nav).display === "flex";
    const at = (a) => (horizontal ? a.offsetLeft + a.offsetWidth / 2 : a.offsetTop + a.offsetHeight / 2);
    const from = items.indexOf(link);
    const next = items[from + 1] ?? items[from - 1];
    // One slot: the size of the area plus the gap to its neighbour.
    const slot = next ? Math.abs(at(next) - at(link)) : 0;
    drag = { link, others: items.filter((a) => a !== link), centers: items.map(at), from, to: from, horizontal, slot, start: horizontal ? event.clientX : event.clientY, started: false, pointer: event.pointerId };
  });

  nav.addEventListener("pointermove", (event) => {
    if (!drag || event.pointerId !== drag.pointer) return;
    const delta = (drag.horizontal ? event.clientX : event.clientY) - drag.start;
    if (!drag.started) {
      if (Math.abs(delta) < START) return;
      drag.started = true;
      nav.classList.add("sorting");
      drag.link.classList.add("dragging");
      // Capture keeps the drag going when the pointer leaves the sidebar. A pointer that is gone cannot be captured.
      try {
        nav.setPointerCapture(event.pointerId);
      } catch {
        // The drag still works while the pointer stays over the sidebar.
      }
    }
    const { link, centers, from, horizontal, slot } = drag;
    const axis = horizontal ? "X" : "Y";
    link.style.transform = `translate${axis}(${delta}px)`;
    const center = centers[from] + delta;
    const to = centers.filter((c, i) => i !== from && c < center).length;
    if (to === drag.to) return;
    drag.to = to;
    centers.forEach((_, i) => {
      if (i === from) return;
      const a = drag.others[i < from ? i : i - 1];
      const shift = from < to && i > from && i <= to ? -slot : to < from && i >= to && i < from ? slot : 0;
      a.style.transform = shift ? `translate${axis}(${shift}px)` : "";
    });
  });

  nav.addEventListener("pointerup", () => finish(true));
  nav.addEventListener("pointercancel", () => finish(false));
  nav.addEventListener("lostpointercapture", () => finish(true));
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && drag?.started) {
      event.preventDefault();
      finish(false);
    }
  });
}
