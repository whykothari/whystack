import { el, icon, openInspector, closeInspector, inspectorOpen } from "./dom.js";
import { buildModel } from "./model.js";
import { setupResize } from "./resize.js";
import { setupCheck } from "./check.js";
import { stackRoute } from "./stack.js";
import { welcome } from "./welcome.js";

const AREAS = {
  stack: { name: "Stack", icon: "stack" },
  mac: { name: "This Mac", icon: "mac", line: "The links that whystack link made, and their health.", panels: ["Links", "Check", "Settings that differ"] },
  projects: { name: "Projects", icon: "folder", line: "Repos that use a role through whystack use.", panels: ["Projects"] },
  usage: { name: "Usage", icon: "chart", line: "Skill loads per project in the last 30 days.", panels: ["Skill loads", "Unused skills"] },
};

const view = document.getElementById("view");
const crumbs = document.getElementById("crumbs");
const nav = document.getElementById("nav");
const refSelect = document.getElementById("ref");
const state = { model: null, error: null, crumbs: [] };
const welcomeCrumb = { label: "Welcome", href: "#/" };

function placeholderArea(id) {
  const { name, line, panels } = AREAS[id];
  return [
    el("h1", {}, name),
    el("p", { className: "muted" }, line),
    el("div", { className: "grid" }, ...panels.map((title) =>
      el("section", { className: "card panel" },
        el("h3", {}, title),
        el("div", { className: "items" }, ...[1, 2, 3].map((n) =>
          el("button", { type: "button", className: "card", onclick: () => openInspector(`${title} ${n}`, el("p", { className: "muted" }, "Detail for one item comes here. No data yet.")) }, `Placeholder ${n}`)))))),
  ];
}

function route(parts) {
  if (!(parts[0] in AREAS)) return { crumbs: [welcomeCrumb], nodes: welcome(state.model) };
  const areaCrumbs = [welcomeCrumb, { label: AREAS[parts[0]].name, href: `#/${parts[0]}` }];
  if (parts[0] !== "stack") return { crumbs: areaCrumbs, nodes: placeholderArea(parts[0]) };
  if (state.error) return { crumbs: areaCrumbs, nodes: [el("h1", {}, "Stack"), el("p", { className: "warn" }, state.error)] };
  if (!state.model) return { crumbs: areaCrumbs, nodes: [el("p", { className: "muted" }, "Reading the repo.")] };
  return stackRoute(parts, state.model);
}

function renderNav(active) {
  const items = [["", "Welcome", "home"], ...Object.entries(AREAS).map(([id, area]) => [id, area.name, area.icon])];
  nav.replaceChildren(...items.map(([id, name, iconName]) =>
    el("a", { href: `#/${id}`, className: id === active ? "nav-item active" : "nav-item" }, icon(iconName), name)));
}

function render() {
  const parts = location.hash.replace(/^#\/?/, "").split("/").filter(Boolean);
  const { crumbs: trail, nodes } = route(parts);
  state.crumbs = trail;
  closeInspector();
  renderNav(parts[0] in AREAS ? parts[0] : "");
  view.replaceChildren(...nodes);
  // The sidebar already names the area, so the trail shows only from the third level down, without Welcome.
  const shown = trail.length > 2 ? trail.slice(1) : [];
  crumbs.replaceChildren(...shown.map((c, i) => (i === shown.length - 1 ? el("span", {}, c.label) : el("a", { href: c.href }, c.label))));
  crumbs.hidden = shown.length === 0;
}

async function getJson(url) {
  const response = await fetch(url);
  const body = await response.json();
  if (!response.ok) throw new Error(body.error ?? response.statusText);
  return body;
}

async function load(reference) {
  state.model = null;
  state.error = null;
  render();
  try {
    const { files } = await getJson(`/api/files?ref=${encodeURIComponent(reference)}`);
    state.model = buildModel(files);
  } catch (error) {
    state.error = `Cannot read the repo: ${error.message}`;
  }
  render();
}

async function start() {
  try {
    const { current, branches } = await getJson("/api/refs");
    refSelect.replaceChildren(
      el("option", { value: "worktree" }, "Working tree"),
      ...branches.map((b) => el("option", { value: b }, b === current ? `${b} (checked out)` : b)));
  } catch (error) {
    state.error = `Cannot list branches: ${error.message}`;
  }
  await load(refSelect.value);
}

// Dev mode only: reload when a file in ui/web changes, or when the server comes back after a restart.
async function watchDev() {
  const first = await getJson("/api/dev").catch(() => null);
  if (!first?.dev) return;
  let lost = false;
  setInterval(async () => {
    const now = await getJson("/api/dev").catch(() => null);
    if (!now) lost = true;
    else if (lost || now.stamp !== first.stamp) location.reload();
  }, 1000);
}

for (const slot of document.querySelectorAll("[data-icon]")) slot.replaceWith(icon(slot.dataset.icon));
refSelect.addEventListener("change", () => load(refSelect.value));
document.getElementById("inspector-close").addEventListener("click", closeInspector);
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  if (inspectorOpen()) closeInspector();
  else if (state.crumbs.length > 1) location.hash = state.crumbs[state.crumbs.length - 2].href;
});
window.addEventListener("hashchange", render);
setupResize();
setupCheck();
start();
watchDev();
