// Drag a panel edge to change its width, as in VS Code. Arrow keys work on a focused edge, a double click resets it, and Go to has "Wider" and "Narrower".

const PANELS = {
  sidebar: { min: 180, max: 480, initial: 220, edge: "left" },
  inspector: { min: 408, max: 720, initial: 408, edge: "right" },
};
const MAIN_MIN = 320;
const STEP = 16;
const root = document.documentElement;

const storageKey = (name) => `whystack-ui.${name}-width`;

function read(name) {
  try {
    return Number(localStorage.getItem(storageKey(name))) || null;
  } catch {
    return null;
  }
}

function save(name, width) {
  try {
    localStorage.setItem(storageKey(name), String(width));
  } catch {
    // Storage can be off, as in a private window. The width then lasts until the page reloads.
  }
}

function current(name) {
  return parseFloat(getComputedStyle(root).getPropertyValue(`--${name}-width`)) || PANELS[name].initial;
}

// Main keeps at least MAIN_MIN pixels, so a wide panel never pushes it off the screen.
function clamp(name, width) {
  const { min, max } = PANELS[name];
  const other = name === "sidebar" ? "inspector" : "sidebar";
  const otherTakesRoom = other === "sidebar" || !document.getElementById("inspector").hidden;
  const room = innerWidth - MAIN_MIN - (otherTakesRoom ? current(other) : 0);
  return Math.round(Math.max(min, Math.min(max, room, width)));
}

function apply(name, width) {
  const value = clamp(name, width);
  root.style.setProperty(`--${name}-width`, `${value}px`);
  document.querySelector(`[data-resize="${name}"]`).setAttribute("aria-valuenow", String(value));
  return value;
}

function wire(handle) {
  const name = handle.dataset.resize;
  const { min, max, initial, edge } = PANELS[name];
  handle.setAttribute("aria-valuemin", String(min));
  handle.setAttribute("aria-valuemax", String(max));

  handle.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    handle.setPointerCapture(event.pointerId);
    handle.classList.add("dragging");
    document.body.classList.add("resizing");
    const move = (e) => apply(name, edge === "left" ? e.clientX : innerWidth - e.clientX);
    const stop = () => {
      handle.removeEventListener("pointermove", move);
      handle.classList.remove("dragging");
      document.body.classList.remove("resizing");
      save(name, current(name));
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("lostpointercapture", stop, { once: true });
  });

  handle.addEventListener("dblclick", () => save(name, apply(name, initial)));

  handle.addEventListener("keydown", (event) => {
    const grow = edge === "left" ? "ArrowRight" : "ArrowLeft";
    const shrink = edge === "left" ? "ArrowLeft" : "ArrowRight";
    if (event.key !== grow && event.key !== shrink) return;
    event.preventDefault();
    save(name, apply(name, current(name) + (event.key === grow ? STEP : -STEP)));
  });
}

// A click in Go to changes a width too, so a drag is not the only way with a pointer (WCAG 2.5.7).
export function stepPanel(name, steps) {
  return save(name, apply(name, current(name) + steps * STEP));
}

function applySaved() {
  for (const name of Object.keys(PANELS)) apply(name, read(name) ?? PANELS[name].initial);
}

export function setupResize() {
  applySaved();
  // A smaller window can leave too little room for main. The saved width comes back when the window grows again.
  addEventListener("resize", applySaved);
  for (const handle of document.querySelectorAll("[data-resize]")) wire(handle);
}
