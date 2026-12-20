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

const [edit, plugins, projects, manage, sidefoot, usage, notices, roles, registries, marketitem, marketplace, hooks] = local
  ? await Promise.all([import("./edit.js"), import("./plugins.js"), import("./projects.js"), import("./manage.js"), import("./sidefoot.js"), import("./usagemodal.js"), import("./notices.js"), import("./roles.js"), import("./registries.js"), import("./marketitem.js"), import("./marketplace.js"), import("./hooks.js")])
  : [{}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}];
const { rolesArea } = roles;
const { updatesBox } = registries;
const { marketplaceArea } = marketplace;
const { marketplaceItem } = marketitem;
const { skillsArea, newSkillPage, skillPage, hasDrafts } = edit;
const { pluginsArea } = plugins;
const { workspacesSection, projectAtPage } = projects;
const { macArea, providersArea, projectsArea, projectPage, updatesArea, setupPage, prefetchUsage } = manage;
const { setupFooter } = sidefoot;
const { openUsage, closeUsage, prefetchTokens } = usage;

const AREAS = {
  welcome: { name: "Welcome", icon: "home" },
  stack: { name: "Stack", icon: "stack" },
  roles: { name: "Roles", icon: "stack" },
  skills: { name: "Skills", icon: "bolt" },
  plugins: { name: "Plugins", icon: "link" },
  marketplace: { name: "Marketplace", icon: "download" },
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

const VIEWS = {
  hosted: { name: "Hosted", areas: ["welcome", "stack", "install", "changes", "feedback"] },
  manage: { name: "Manage", areas: ["welcome", "mac", "projects", "roles", "plugins", "skills", "hooks", "marketplace", "providers"] },
  setup: { name: "Setup", areas: ["setup"] },
};

const view = document.getElementById("view");
const crumbs = document.getElementById("crumbs");
const nav = document.getElementById("nav");
const navToggle = document.getElementById("nav-toggle");

function setNavOpen(open) {
  navToggle.ariaExpanded = String(open);
  document.querySelector(".sidebar").classList.toggle("open", open);
}
const state = { view: local ? "manage" : "hosted", model: null, error: null, crumbs: [] };

const areasOf = () => VIEWS[state.view].areas;
const home = () => areasOf()[0];
const hrefOf = (area) => (area === "welcome" ? "#/" : `#/${area}`);

function areaFor(parts) {
  const pages = local && hasRepo ? [...areasOf(), "updates"] : areasOf();
  return pages.includes(parts[0]) ? parts[0] : home();
}

const USAGE_TABS = ["tokens", "cost", "limits", "skills"];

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
    if (!label && area !== "marketplace") nodes.splice(1, 0, updatesBox(area, refreshModel));
    return label ? page(nodes, [...areaCrumbs, { label, href: location.hash }]) : page(nodes);
  }
  switch (area) {
    case "welcome":
      return page(welcome(state.model, state.view));
    case "mac":
      return page(macArea(render));
    case "providers":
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
      if (parts[1] === "mode" && parts[2]) {
        const dir = decodeURIComponent(parts[2]);
        return page(projectPage(dir, state.model, render), [...areaCrumbs, { label: dir.split("/").filter(Boolean).at(-1) ?? dir, href: location.hash }]);
      }
      return page([...projectsArea(render), ...workspacesSection(render)]);
    case "updates":
      return page(updatesArea(render));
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

const EDIT_AREAS = ["roles", "skills", "plugins", "hooks", "marketplace"];

async function refreshModel(note) {
  const { files, times } = await getJson(filesUrl);
  state.model = { ...buildModel(files), times: times ?? {} };
  const key = document.activeElement?.dataset?.key;
  const scroll = document.getElementById("main").scrollTop;
  render();
  document.getElementById("main").scrollTop = scroll;
  if (key) view.querySelector(`[data-key="${CSS.escape(key)}"]`)?.focus({ preventScroll: true });
  if (location.hash.startsWith("#/hooks/")) focusDetail();
  if (note) toast(note);
}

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
    ...model.tools.map((t) => ({ label: t.name, hint: "tool plugin", href: `#/plugins/${encodeURIComponent(t.name)}` })),
    ...(model.shelf
      ? model.shelfSkills.map((s) => ({ label: s.name, hint: "stack skill", href: `#/skills/${s.name}` }))
      : skills("roles", model.roles)),
    ...skills("plugins", model.tools),
    ...moves,
  ];
}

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
  const widths = matchMedia("(max-width: 720px)").matches ? [] : [...width("sidebar", "sidebar"), ...(inspectorOpen() ? width("inspector", "inspector") : [])];
  return { widths, moves };
}

function editRoute(area, parts, model) {
  const [, a, b, c, ...more] = parts.map(decodeURIComponent);
  switch (area) {
    case "roles":
      if (a === "new") return [rolesArea(model, refreshModel, "new", b ?? null), "New role"];
      return a ? [rolesArea(model, refreshModel, a, b ?? null), a] : [rolesArea(model, refreshModel)];
    case "plugins":
      if (a === "new") return [pluginsArea(model, refreshModel, null, "new"), "New plugin"];
      if (a === "type") return c ? [pluginsArea(model, refreshModel, b, c, more[0] ?? null), c.replace(/^@/, "")] : [pluginsArea(model, refreshModel, b)];
      return a ? [pluginsArea(model, refreshModel, null, a, b ?? null), a.replace(/^@/, "")] : [pluginsArea(model, refreshModel)];
    case "hooks":
      return [hooks.hooksArea(model, refreshModel, a, b), a === "new" ? "New hook" : a ? "Hook" : null];
    case "marketplace":
      return c ? [marketplaceItem(a, b, c, refreshModel), c] : [marketplaceArea(refreshModel)];
    case "skills":
      if (a === "new") return [newSkillPage(model, refreshModel, b && c ? `${b}/${c}` : null), "New skill"];
      if (a === "roles" && c && model.shelf) return [skillPage("skills", c, more.join("/"), model, refreshModel), c];
      if ((a === "roles" || a === "plugins") && b && c) return [skillPage(`${a}/${b}`, c, more.join("/"), model, refreshModel), c];
      if (a && a !== "roles" && a !== "plugins") return [skillPage("skills", a, [b, c, ...more].filter(Boolean).join("/"), model, refreshModel), a];
      return [skillsArea(model, refreshModel)];
  }
  return [[]];
}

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
  keepFocus(nav, () => nav.replaceChildren(...order.build()));
  if (focusKey) nav.querySelector(`[data-key="${CSS.escape(focusKey)}"]`)?.focus();
}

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

function focusPage() {
  const heading = view.querySelector("h1");
  if (heading) {
    heading.tabIndex = -1;
    heading.focus({ preventScroll: true });
  } else {
    document.getElementById("main").focus({ preventScroll: true });
  }
}

let navigated = false;
let shownPage = null;

function render() {
  const moved = navigated;
  navigated = false;
  const parts = usageRoute(location.hash.replace(/^#\/?/, "").split("/").filter(Boolean));
  if (parts[0] === "tools") return location.replace(parts[1] ? `#/plugins/${parts[1]}` : "#/plugins/type/tool");
  const pageKey = parts.join("/");
  if (moved && pageKey === shownPage) return;
  const sameArea = shownPage !== null && shownPage.split("/")[0] === parts[0] && parts.length > 1;
  const sameRole = moved && sameArea && parts[0] === "roles" && parts[1] !== "new" && shownPage.split("/")[1] === parts[1];
  const main = document.getElementById("main");
  const held = sameRole ? main.scrollTop : null;
  shownPage = pageKey;
  const area = areaFor(parts);
  const { crumbs: trail, nodes } = route(parts, area);
  state.crumbs = trail;
  closeInspector();
  renderNav(area);
  keepFocus(view, () => view.replaceChildren(...nodes.filter(Boolean)));
  const areaAt = area === home() || !areasOf().includes(area) ? 0 : 1;
  const shown = trail.length > areaAt + 1 ? trail.slice(areaAt) : [];
  crumbs.replaceChildren(...shown.map((c, i) => (i === shown.length - 1 ? el("span", {}, c.label) : el("a", { href: c.href }, c.label))));
  const tail = view.querySelector(":scope > .crumb-tail");
  if (tail) crumbs.append(tail);
  crumbs.hidden = shown.length === 0;
  const title = trail.at(-1)?.label ?? AREAS[area]?.name ?? "";
  document.title = title && title !== "Welcome" ? `${title} · whystack` : "whystack";
  if (moved) {
    view.style.minHeight = "";
    if (sameArea && (parts[0] === "providers" || parts[0] === "plugins" || parts[0] === "hooks")) focusDetail();
    else if (held !== null) {
      const end = view.getBoundingClientRect().bottom - main.getBoundingClientRect().top + main.scrollTop + parseFloat(getComputedStyle(main).paddingBottom);
      const lack = held + main.clientHeight - Math.min(main.scrollHeight, end);
      if (lack > 0) view.style.minHeight = `${view.offsetHeight + lack}px`;
      main.scrollTop = held;
      view.querySelector(".tabs .tab.active")?.focus({ preventScroll: true });
    } else {
      main.scrollTop = 0;
      focusPage();
    }
  }
}

const filesUrl = local ? "api/files" : "files.json";

async function load() {
  render();
  try {
    const { files, times } = await getJson(filesUrl);
    state.model = { ...buildModel(files), times: times ?? {} };
  } catch (error) {
    state.error = `Cannot read the repo: ${error.message}`;
  }
  render();
}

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
    hideStatusBar();
    return load();
  }
  if (!hasRepo) {
    hideStatusBar();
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
const typing = (node) => node.matches?.("textarea, select, input:not([type=checkbox], [type=radio], [type=button], [type=submit])");
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || event.defaultPrevented || document.getElementById("palette").open) return;
  if (document.querySelector("dialog.app-modal[open]")) return;
  const inInspector = document.getElementById("inspector").contains(event.target);
  if (inspectorOpen() && (inInspector || !typing(event.target))) closeInspector();
  else if (!typing(event.target) && state.crumbs.length > 2) location.hash = state.crumbs[state.crumbs.length - 2].href;
});
document.getElementById("skip").addEventListener("click", focusPage);
navToggle.addEventListener("click", () => {
  const open = navToggle.ariaExpanded !== "true";
  setNavOpen(open);
  if (open) (nav.querySelector(".active") ?? nav.querySelector("a"))?.focus();
});
nav.addEventListener("keydown", (event) => {
  if (event.key !== "Escape" || navToggle.ariaExpanded !== "true") return;
  event.preventDefault();
  setNavOpen(false);
  navToggle.focus();
});
document.addEventListener("pointerdown", (event) => {
  if (navToggle.ariaExpanded === "true" && !event.target.closest(".sidebar")) setNavOpen(false);
});
dragToReorder(nav, { move: () => navMove });
setupPalette(paletteEntries);
window.addEventListener("beforeunload", (event) => {
  if (hasDrafts?.()) event.preventDefault();
});
window.addEventListener("hashchange", () => {
  navigated = true;
  setNavOpen(false);
  render();
});
window.addEventListener("redraw", () => {
  navigated = true;
  shownPage = null;
  render();
});
setupResize();
start();
watchPages();
