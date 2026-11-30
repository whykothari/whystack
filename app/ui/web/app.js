import { el, icon, getJson, closeInspector, inspectorOpen, toast, keepFocus } from "./dom.js";
import { buildModel } from "./model.js";
import { setupResize, stepPanel } from "./resize.js";
import { setupCheck } from "./check.js";
import { local, hasRepo, watchStamp } from "./mode.js";
import { stackRoute } from "./stack.js";
import { welcome } from "./welcome.js";
import { setupPalette } from "./palette.js";
import { navOrder, dragToReorder, ordered } from "./navorder.js";
import { installArea, changesArea as historyArea, feedbackArea } from "./hosted.js";

// Only the local app runs these parts, so the hosted page does not load them.
const [edit, plugins, projects, manage, sidefoot, usage, notices] = local
  ? await Promise.all([import("./edit.js"), import("./plugins.js"), import("./projects.js"), import("./manage.js"), import("./sidefoot.js"), import("./usagemodal.js"), import("./notices.js")])
  : [{}, {}, {}, {}, {}, {}, {}];
const { rolesArea, rolePage, skillsArea, newSkillPage, skillPage, toolsArea, hooksArea, hasDrafts } = edit;
const { pluginsArea } = plugins;
const { workspacesSection, projectAtPage } = projects;
const { macArea, providersArea, projectsArea, projectPage, usageArea, updatesArea, setupPage, prefetchUsage } = manage;
const { setupFooter } = sidefoot;
const { openUsage, closeUsage, prefetchTokens } = usage;

const AREAS = {
  welcome: { name: "Welcome", icon: "home" },
  stack: { name: "Stack", icon: "stack" },
  roles: { name: "Roles", icon: "stack" },
  skills: { name: "Skills", icon: "bolt" },
  tools: { name: "Tools", icon: "terminal" },
  plugins: { name: "Plugins", icon: "link" },
  hooks: { name: "Hooks", icon: "hook" },
  mac: { name: "This computer", icon: "mac" },
  providers: { name: "Providers", icon: "plug" },
  projects: { name: "Projects", icon: "folder" },
  usage: { name: "Usage", icon: "chart" },
  updates: { name: "Updates", icon: "download" },
  install: { name: "Install", icon: "download" },
  changes: { name: "What changed", icon: "history" },
  feedback: { name: "Feedback", icon: "message" },
  setup: { name: "Set up", icon: "home" },
};

// Hosted: the public page of main. Manage: the local app, on the working tree.
// Setup: the local app before the owner picks a folder for the repo.
const VIEWS = {
  hosted: { name: "Hosted", areas: ["welcome", "stack", "install", "changes", "feedback"] },
  manage: { name: "Manage", areas: ["welcome", "mac", "projects", "roles", "plugins", "skills", "tools", "hooks", "providers"] },
  setup: { name: "Setup", areas: ["setup"] },
};

const view = document.getElementById("view");
const crumbs = document.getElementById("crumbs");
const nav = document.getElementById("nav");
const navToggle = document.getElementById("nav-toggle");

// A narrow window hides the area list behind one button that names the current page.
function setNavOpen(open) {
  navToggle.ariaExpanded = String(open);
  document.querySelector(".sidebar").classList.toggle("open", open);
}
const state = { view: local ? "manage" : "hosted", model: null, error: null, crumbs: [] };

const areasOf = () => VIEWS[state.view].areas;
const home = () => areasOf()[0];
const hrefOf = (area) => (area === "welcome" ? "#/" : `#/${area}`);

// An area that this view does not have opens the view's first area, so an old link never shows a page that does not fit.
function areaFor(parts) {
  // Updates has no place in the sidebar list. The update button and the Go to list open it.
  const pages = local && hasRepo ? [...areasOf(), "updates"] : areasOf();
  return pages.includes(parts[0]) ? parts[0] : home();
}

const USAGE_TABS = ["tokens", "cost", "limits", "skills"];

// #/usage opens the Usage modal over the page that was open, as in T3 Code. Closing it goes back there.
// #/usage/analytics/<provider> is the older link to the skill counts, so it opens the Skills tab.
function usageRoute(parts) {
  if (parts[0] !== "usage" || !local || !hasRepo) {
    closeUsage?.();
    state.behind = location.hash || "#/";
    return parts;
  }
  const skills = parts[1] === "analytics" || parts[1] === "skills";
  openUsage({
    tab: skills ? "skills" : USAGE_TABS.includes(parts[1]) ? parts[1] : null,
    provider: skills ? parts[2] : undefined,
    onClose: () => (location.hash = state.behind ?? "#/"),
  });
  return (state.behind ?? "").replace(/^#\/?/, "").split("/").filter(Boolean);
}

function route(parts, area) {
  const homeCrumb = { label: AREAS[home()].name, href: hrefOf(home()) };
  const areaCrumbs = area === home() ? [homeCrumb] : [homeCrumb, { label: AREAS[area]?.name ?? area, href: hrefOf(area) }];
  const page = (nodes, trail = areaCrumbs) => ({ crumbs: trail, nodes });
  if (EDIT_AREAS.includes(area)) {
    if (state.error) return page([el("p", { className: "warn" }, state.error)]);
    if (!state.model) return page([el("p", { className: "muted" }, "Reading the repo.")]);
    const [nodes, label] = editRoute(area, parts, state.model);
    return label ? page(nodes, [...areaCrumbs, { label, href: location.hash }]) : page(nodes);
  }
  switch (area) {
    case "welcome":
      return page(welcome(state.model, state.view));
    case "mac":
      return page(macArea(render));
    case "providers":
      // The company goes in the trail, so the tab title names it (WCAG 2.4.2).
      return parts[1]
        ? page(providersArea(render, decodeURIComponent(parts[1])), [...areaCrumbs, { label: decodeURIComponent(parts[1]), href: location.hash }])
        : page(providersArea(render, null));
    case "projects":
      if (parts[1] === "at" && parts[2]) {
        const dir = decodeURIComponent(parts[2]);
        const crumb = { label: dir.split("/").filter(Boolean).at(-1) ?? dir, href: `#/projects/at/${parts[2]}` };
        if (parts[3] === "changes") return page(projectAtPage(dir, { changes: true }), [...areaCrumbs, crumb, { label: "Changes", href: location.hash }]);
        if (parts[3] === "preview") return page(projectAtPage(dir, { preview: true }), [...areaCrumbs, crumb, { label: "Preview", href: location.hash }]);
        return page(projectAtPage(dir), [...areaCrumbs, crumb]);
      }
      if (parts[1]) return page(projectPage(parts[1], state.model, render), [...areaCrumbs, { label: "Project", href: `#/projects/${parts[1]}` }]);
      return page([...projectsArea(render), ...workspacesSection(render)]);
    case "updates":
      return page(updatesArea(render));
    case "usage":
      if (parts[1] === "analytics") return page(usageArea(render, "analytics", parts[2]), [...areaCrumbs, { label: "Skills and tools", href: "#/usage/analytics" }]);
      return page(usageArea(render));
    case "install":
      return page(installArea());
    case "changes":
      return page(historyArea());
    case "feedback":
      return page(feedbackArea());
    case "setup":
      return page(setupPage());
  }
  if (state.error) return page([el("h1", {}, "Stack"), el("p", { className: "warn" }, state.error)]);
  if (!state.model) return page([el("p", { className: "muted" }, "Reading the repo.")]);
  return stackRoute(parts, state.model);
}

const EDIT_AREAS = ["roles", "skills", "tools", "plugins", "hooks"];

// Reads the working tree again after an edit, and draws the page again, so no label on it is stale.
// The focus goes back to the control with the same data-key, and the note shows at the bottom.
async function refreshModel(note) {
  const { files } = await getJson(filesUrl);
  state.model = buildModel(files);
  const key = document.activeElement?.dataset?.key;
  const scroll = document.getElementById("main").scrollTop;
  render();
  document.getElementById("main").scrollTop = scroll;
  if (key) view.querySelector(`[data-key="${CSS.escape(key)}"]`)?.focus({ preventScroll: true });
  if (note) toast(note);
}

// The Go to list: the areas of this view, and in Manage the roles, skills, and tools too.
function paletteEntries() {
  const areas = areasOf().filter((id) => id !== "setup").map((id) => ({ label: AREAS[id].name, hint: "page", href: hrefOf(id) }));
  if (local && hasRepo) areas.push({ label: "Usage", hint: "page", href: "#/usage" }, { label: "Updates", hint: "page", href: "#/updates" });
  const model = state.model;
  const { widths, moves } = layoutEntries();
  if (!model) return [...areas, ...widths, ...moves];
  if (state.view !== "manage") {
    return [...areas, ...widths, ...model.roles.map((r) => ({ label: r.name, hint: "role", href: `#/stack/role/${encodeURIComponent(r.name)}` })), ...moves];
  }
  const skills = (owner, list) => list.flatMap((o) => o.skills.map((s) => ({ label: s.name, hint: `skill in ${o.name}`, href: `#/skills/${owner}/${o.name}/${s.name}` })));
  return [
    ...areas,
    ...widths,
    { label: "New skill", hint: "action", href: "#/skills/new" },
    ...model.roles.map((r) => ({ label: r.name, hint: "role", href: `#/roles/${r.name}` })),
    ...model.tools.map((t) => ({ label: t.name, hint: "tool", href: `#/tools/${t.name}` })),
    ...skills("roles", model.roles),
    ...skills("tools", model.tools),
    ...moves,
  ];
}

// The sidebar order and the panel widths, with clicks only. A drag must not be the only way with a pointer (WCAG 2.5.7).
function layoutEntries() {
  const ids = ordered(state.view, areasOf());
  const moves = ids.flatMap((id, i) => [
    i > 0 ? { label: `Move ${AREAS[id].name} up`, hint: "sidebar", run: () => navMove(id, i - 1, null) } : null,
    i < ids.length - 1 ? { label: `Move ${AREAS[id].name} down`, hint: "sidebar", run: () => navMove(id, i + 1, null) } : null,
  ]).filter(Boolean);
  const width = (name, label) => [
    { label: `Wider ${label}`, hint: "layout", run: () => stepPanel(name, 2) },
    { label: `Narrower ${label}`, hint: "layout", run: () => stepPanel(name, -2) },
  ];
  // Under 720px the panels have fixed widths, so only the moves stay.
  const widths = matchMedia("(max-width: 720px)").matches ? [] : [...width("sidebar", "sidebar"), ...(inspectorOpen() ? width("inspector", "inspector") : [])];
  return { widths, moves };
}

// The pages of Roles, Skills, Tools, Plugins, and Hooks, with the label of a page under the area.
function editRoute(area, parts, model) {
  const [, a, b, c, ...more] = parts.map(decodeURIComponent);
  switch (area) {
    case "roles":
      return a ? [rolePage(a, model, refreshModel), a] : [rolesArea(model, refreshModel)];
    case "tools":
      return a ? [toolsArea(model, refreshModel, a), a.replace(/^@/, "")] : [toolsArea(model, refreshModel)];
    case "plugins":
      return [pluginsArea(model)];
    case "hooks":
      return [hooksArea(model, refreshModel)];
    case "skills":
      if (a === "new") return [newSkillPage(model, refreshModel, b && c ? `${b}/${c}` : null), "New skill"];
      if (a && b && c) return [skillPage(`${a}/${b}`, c, more.join("/"), model, refreshModel), c];
      return [skillsArea(model)];
  }
  return [[]];
}

// The sidebar keeps the owner's order. home() still uses the default order, so the first page never moves.
let navActive = null;
let navMove = () => {};

function renderNav(active, focusKey) {
  navActive = active;
  const order = navOrder({
    view: state.view,
    ids: areasOf(),
    item: (id) => el("a", { href: hrefOf(id), className: id === active ? "nav-item active" : "nav-item", ariaCurrent: id === active ? "page" : null }, icon(AREAS[id].icon), AREAS[id].name),
    name: (id) => AREAS[id].name,
    onChange: (key) => renderNav(navActive, key),
  });
  navMove = order.move;
  navToggle.textContent = `Pages: ${AREAS[active]?.name ?? "whystack"}`;
  // An async redraw keeps the focus on the same sidebar link (WCAG 2.4.3).
  keepFocus(nav, () => nav.replaceChildren(...order.build()));
  if (focusKey) nav.querySelector(`[data-key="${CSS.escape(focusKey)}"]`)?.focus();
}

// The page can draw the chosen item's details after a read, so the focus waits for the heading.
// It moves only while no control has the focus, so a user who moved on keeps their place.
function focusDetail() {
  const go = () => {
    const heading = view.querySelector(".split-detail h2");
    if (!heading || (document.activeElement && document.activeElement !== document.body)) return Boolean(heading);
    heading.tabIndex = -1;
    heading.focus({ preventScroll: true });
    heading.scrollIntoView({ block: "nearest" });
    return true;
  };
  if (go()) return;
  const watch = new MutationObserver(() => { if (go()) watch.disconnect(); });
  watch.observe(view, { childList: true, subtree: true });
  setTimeout(() => watch.disconnect(), 5000);
}

// The first heading of the page, else main. The focus goes there after a page change, so a screen reader reads the new page.
function focusPage() {
  const heading = view.querySelector("h1");
  if (heading) {
    heading.tabIndex = -1;
    heading.focus({ preventScroll: true });
  } else {
    document.getElementById("main").focus({ preventScroll: true });
  }
}

// Set by hashchange. Other renders, such as data that comes in, keep the focus and the scroll where they are.
let navigated = false;
let shownPage = null;

function render() {
  const moved = navigated;
  navigated = false;
  const parts = usageRoute(location.hash.replace(/^#\/?/, "").split("/").filter(Boolean));
  // Opening or closing Usage changes the hash but not the page under it. The page stays as it is,
  // so its scroll and the control that opened Usage are still there when the modal closes.
  const pageKey = parts.join("/");
  if (moved && pageKey === shownPage) return;
  const sameArea = shownPage !== null && shownPage.split("/")[0] === parts[0] && parts.length > 1;
  shownPage = pageKey;
  const area = areaFor(parts);
  const { crumbs: trail, nodes } = route(parts, area);
  state.crumbs = trail;
  closeInspector();
  renderNav(area);
  keepFocus(view, () => view.replaceChildren(...nodes.filter(Boolean)));
  // The sidebar already names the area, so the trail shows only below an area's own page, and starts at the area.
  const areaAt = area === home() || !areasOf().includes(area) ? 0 : 1;
  const shown = trail.length > areaAt + 1 ? trail.slice(areaAt) : [];
  crumbs.replaceChildren(...shown.map((c, i) => (i === shown.length - 1 ? el("span", {}, c.label) : el("a", { href: c.href }, c.label))));
  crumbs.hidden = shown.length === 0;
  const title = trail.at(-1)?.label ?? AREAS[area]?.name ?? "";
  document.title = title && title !== "Welcome" ? `${title} · whystack` : "whystack";
  if (moved) {
    // A new choice in a list on the same page, such as a company, puts the focus on the chosen item's heading.
    if (sameArea && parts[0] === "providers") focusDetail();
    else {
      document.getElementById("main").scrollTop = 0;
      focusPage();
    }
  }
}

// The local app asks the server for the working tree. The hosted site has no server, so main is in files.json next to the page.
const filesUrl = local ? "api/files" : "files.json";

async function load() {
  render();
  try {
    state.model = buildModel((await getJson(filesUrl)).files);
  } catch (error) {
    state.error = `Cannot read the repo: ${error.message}`;
  }
  render();
}

// Watch mode only: reload when a file in ui/web changes, or when the server comes back after a restart.
function watchPages() {
  if (!watchStamp) return;
  let lost = false;
  setInterval(async () => {
    const now = await getJson("api/mode").catch(() => null);
    if (!now) lost = true;
    else if (lost || now.watch !== watchStamp) location.reload();
  }, 1000);
}

function hideStatusBar() {
  document.querySelector(".statusbar").hidden = true;
  document.documentElement.style.setProperty("--status-height", "0px");
}

async function start() {
  if (!local) {
    // The hosted page shows main only, so it has no status bar.
    hideStatusBar();
    return load();
  }
  if (!hasRepo) {
    hideStatusBar();
    // The first-run setup has no sidebar: there is no stack yet to go to.
    document.documentElement.classList.add("first-run");
    document.querySelector(".sidebar").hidden = true;
    document.querySelector('[data-resize="sidebar"]').hidden = true;
    document.getElementById("palette-open").hidden = true;
    state.view = "setup";
    return render();
  }
  setupCheck();
  notices.setupNotices(document.getElementById("notices"));
  prefetchUsage();
  prefetchTokens();
  setupFooter({ onUsage: () => (location.hash = "#/usage") });
  load();
}

for (const slot of document.querySelectorAll("[data-icon]")) slot.replaceWith(icon(slot.dataset.icon));
document.getElementById("inspector-close").addEventListener("click", closeInspector);
// Esc closes the inspector, else goes up one page. In a text field, Esc stays with the field, so typed text is safe.
const typing = (node) => node.matches?.("textarea, select, input:not([type=checkbox], [type=radio], [type=button], [type=submit])");
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || event.defaultPrevented || document.getElementById("palette").open) return;
  // A modal closes itself on Esc. The page under it stays where it is.
  if (document.querySelector("dialog.app-modal[open]")) return;
  const inInspector = document.getElementById("inspector").contains(event.target);
  if (inspectorOpen() && (inInspector || !typing(event.target))) closeInspector();
  // Esc goes up one level below an area. On an area's top page it does nothing, as in Linear and Raycast.
  else if (!typing(event.target) && state.crumbs.length > 2) location.hash = state.crumbs[state.crumbs.length - 2].href;
});
document.getElementById("skip").addEventListener("click", focusPage);
navToggle.addEventListener("click", () => {
  const open = navToggle.ariaExpanded !== "true";
  setNavOpen(open);
  if (open) (nav.querySelector(".active") ?? nav.querySelector("a"))?.focus();
});
// Esc closes the open list and gives the focus back to its button.
nav.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || navToggle.ariaExpanded !== "true") return;
  event.preventDefault();
  setNavOpen(false);
  navToggle.focus();
});
dragToReorder(nav, { move: () => navMove });
setupPalette(paletteEntries);
// A reload or a closed tab would lose typed text that is not saved, so the browser asks first.
window.addEventListener("beforeunload", (event) => {
  if (hasDrafts?.()) event.preventDefault();
});
window.addEventListener("hashchange", () => {
  navigated = true;
  setNavOpen(false);
  render();
});
// A link to the page that is open now changes no hash. The page sends "redraw" to draw itself again, such as the
// preview of Apply, which then runs a new dry run.
window.addEventListener("redraw", () => {
  navigated = true;
  shownPage = null;
  render();
});
setupResize();
start();
watchPages();
