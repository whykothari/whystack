import { el, icon, getJson, openInspector, closeInspector, inspectorOpen } from "./dom.js";
import { buildModel } from "./model.js";
import { setupResize } from "./resize.js";
import { setupCheck } from "./check.js";
import { local, hasRepo, watchStamp } from "./mode.js";
import { CODE_LENGTH, CODE_PATTERN, savedDev, enterCode, forgetCode } from "./devaccess.js";
import { stackRoute, setChanges, showSkill } from "./stack.js";
import { welcome } from "./welcome.js";
import { dev, folderChange, fileChange, loadProblems, showProblems, fileArea, forgetFiles, loadDiff, changesArea, diffPage, forgetDiffs, loadArea } from "./dev.js";
import { macArea, providersArea, projectsArea, projectPage, usageArea, setupPage } from "./manage.js";
import { installArea, changesArea as historyArea, feedbackArea } from "./hosted.js";

const AREAS = {
  welcome: { name: "Welcome", icon: "home" },
  stack: { name: "Stack", icon: "stack" },
  mac: { name: "This computer", icon: "mac" },
  providers: { name: "Providers", icon: "plug" },
  projects: { name: "Projects", icon: "folder" },
  usage: { name: "Usage", icon: "chart" },
  diff: { name: "Changes", icon: "diff" },
  load: { name: "Load preview", icon: "bolt" },
  install: { name: "Install", icon: "download" },
  changes: { name: "What changed", icon: "history" },
  feedback: { name: "Feedback", icon: "message" },
  setup: { name: "Set up", icon: "home" },
};

// Hosted: the public page of main. Manage: every local user. Dev: devs with a code, for work on the stack itself.
// Setup: the local app before the owner picks a folder for the repo.
const VIEWS = {
  hosted: { name: "Hosted", areas: () => ["welcome", "stack", "install", "changes", "feedback"], ref: "main" },
  manage: { name: "Manage", areas: () => ["welcome", "stack", "mac", "providers", "projects", "usage"], ref: "worktree" },
  dev: { name: "Dev", areas: () => (dev.diff ? ["stack", "diff", "load"] : ["stack", "load"]) },
  setup: { name: "Setup", areas: () => ["setup"] },
};

const view = document.getElementById("view");
const crumbs = document.getElementById("crumbs");
const nav = document.getElementById("nav");
const refSelect = document.getElementById("ref");
const refItem = document.getElementById("ref-item");
const refLabel = document.getElementById("ref-label");
const beforeSelect = document.getElementById("before");
const beforeItem = document.getElementById("before-item");
const viewSwitch = document.getElementById("view-switch");
const diffSwitch = document.getElementById("diff-switch");
const problemsItem = document.getElementById("problems");
const checkItem = document.getElementById("check");
const state = { view: local ? "manage" : "hosted", dev: null, model: null, ref: null, error: null, crumbs: [], refs: null };

function stored(key) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Storage can be off, as in a private window. The choice then resets after a reload.
  }
}

const areasOf = () => VIEWS[state.view].areas();
const home = () => areasOf()[0];
const hrefOf = (area) => (area === "welcome" ? "#/" : `#/${area}`);

// An area that this view does not have opens the view's first area, so an old link never shows a page that does not fit.
// The dev view also opens files, which have no place in the sidebar.
function areaFor(parts) {
  if (state.view === "dev" && parts[0] === "file" && parts.length > 1) return "file";
  return areasOf().includes(parts[0]) ? parts[0] : home();
}

function route(parts, area) {
  const homeCrumb = { label: AREAS[home()].name, href: hrefOf(home()) };
  const areaCrumbs = area === home() ? [homeCrumb] : [homeCrumb, { label: AREAS[area]?.name ?? area, href: hrefOf(area) }];
  const page = (nodes, trail = areaCrumbs) => ({ crumbs: trail, nodes });
  const rest = parts.slice(1).join("/");
  switch (area) {
    case "welcome":
      return page(welcome(state.model, state.view));
    case "mac":
      return page(macArea(render));
    case "providers":
      return page(providersArea(render, parts[1] ? decodeURIComponent(parts[1]) : null));
    case "projects":
      if (parts[1]) return page(projectPage(parts[1], state.model, render), [...areaCrumbs, { label: "Project", href: `#/projects/${parts[1]}` }]);
      return page(projectsArea(render));
    case "usage":
      if (parts[1] === "analytics") return page(usageArea(render, "analytics", parts[2]), [...areaCrumbs, { label: "Skills and tools", href: "#/usage/analytics" }]);
      return page(usageArea(render));
    case "load":
      return page(loadArea(state.model, showSkill));
    case "diff":
      if (rest) return page(diffPage(rest, state.ref), [...areaCrumbs, { label: rest, href: `#/diff/${rest}` }]);
      return page(changesArea(state.ref));
    case "file":
      return page(fileArea(rest, state.ref), [homeCrumb, { label: rest, href: `#/file/${rest}` }]);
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
  const result = stackRoute(parts, state.model);
  // stackRoute starts its trail at Welcome. The dev view has no Welcome, so its trail starts at Stack.
  return area === home() ? { ...result, crumbs: result.crumbs.slice(1) } : result;
}

function renderNav(active) {
  nav.replaceChildren(...areasOf().map((id) =>
    el("a", { href: hrefOf(id), className: id === active ? "nav-item active" : "nav-item" }, icon(AREAS[id].icon), AREAS[id].name)));
}

function diffContext() {
  if (state.view !== "dev") return null;
  return { dev: true, folder: folderChange, file: fileChange, before: dev.diff ? dev.beforeModel : null };
}

function render() {
  const parts = location.hash.replace(/^#\/?/, "").split("/").filter(Boolean);
  const area = areaFor(parts);
  setChanges(diffContext());
  const { crumbs: trail, nodes } = route(parts, area);
  state.crumbs = trail;
  if (dev.keepInspector) dev.keepInspector = false;
  else closeInspector();
  renderNav(area);
  view.replaceChildren(...nodes.filter(Boolean));
  // The sidebar already names the area, so the trail shows only below an area's own page, and starts at the area.
  const areaAt = area === home() || !areasOf().includes(area) ? 0 : 1;
  const shown = trail.length > areaAt + 1 ? trail.slice(areaAt) : [];
  crumbs.replaceChildren(...shown.map((c, i) => (i === shown.length - 1 ? el("span", {}, c.label) : el("a", { href: c.href }, c.label))));
  crumbs.hidden = shown.length === 0;
}

// The local app asks the server. The hosted site has no server, so main is in files.json next to the page.
function filesUrl(reference) {
  return local ? `api/files?ref=${encodeURIComponent(reference)}` : "files.json";
}

async function load(reference) {
  if (state.ref === reference && (state.model || state.error)) {
    render();
    return refreshDev();
  }
  state.ref = reference;
  state.model = null;
  state.error = null;
  forgetFiles();
  forgetDiffs();
  render();
  refreshDev();
  try {
    const { files } = await getJson(filesUrl(reference));
    if (state.ref === reference) state.model = buildModel(files);
  } catch (error) {
    if (state.ref === reference) state.error = `Cannot read the repo: ${error.message}`;
  }
  render();
}

// Problems and the diff follow the branch that the dev view shows.
function refreshDev(force = false) {
  if (state.view !== "dev") return;
  if (force || dev.problemsRef !== state.ref) loadProblems(state.ref, renderIfFile);
  if (dev.diff && (force || dev.diffKey !== `${dev.before}\n${state.ref}`)) loadDiff(state.ref, render);
}

// Marks show on the file page, so it draws again when the problems come in. Other pages keep their state.
function renderIfFile() {
  if (location.hash.startsWith("#/file/")) {
    dev.keepInspector = inspectorOpen();
    render();
  }
  if (inspectorOpen() && document.getElementById("inspector-title").textContent === "Problems") showProblems(lintAgain);
}

function lintAgain() {
  forgetFiles();
  forgetDiffs();
  refreshDev(true);
  showProblems(lintAgain);
}

function renderSwitch() {
  viewSwitch.hidden = !state.dev;
  viewSwitch.replaceChildren(...["manage", "dev"].map((name) =>
    el("button", { type: "button", className: name === state.view ? "active" : "", ariaPressed: String(name === state.view), onclick: () => pickView(name) }, VIEWS[name].name)));
}

function renderDiffSwitch() {
  diffSwitch.replaceChildren(...[[false, "Normal"], [true, "Diff"]].map(([on, label]) =>
    el("button", { type: "button", className: on === dev.diff ? "active" : "", ariaPressed: String(on === dev.diff), onclick: () => setDiff(on) }, label)));
}

function showDevControls() {
  const isDev = state.view === "dev";
  refItem.hidden = !isDev;
  beforeItem.hidden = !(isDev && dev.diff);
  refLabel.hidden = !(isDev && dev.diff);
  diffSwitch.hidden = !isDev;
  problemsItem.hidden = !isDev;
  checkItem.hidden = !(local && state.view === "manage");
  renderDiffSwitch();
}

function setDiff(on) {
  dev.diff = on;
  store("whystack-ui.diff", on ? "on" : "off");
  showDevControls();
  if (!on && location.hash.startsWith("#/diff")) location.hash = "#/stack";
  refreshDev();
  render();
}

// Only a click on the switch saves the view, so the Manage view at start does not replace a saved Dev view.
function pickView(name) {
  store("whystack-ui.view", name);
  setView(name);
}

function setView(name) {
  state.view = name;
  showDevControls();
  renderSwitch();
  load(VIEWS[name].ref ?? refSelect.value);
}

function refOptions(select, selected) {
  const { current, branches } = state.refs;
  select.replaceChildren(
    el("option", { value: "worktree" }, "Working tree"),
    ...branches.map((b) => el("option", { value: b }, b === current ? `${b} (checked out)` : b)));
  select.value = selected;
}

async function fillRefs() {
  try {
    state.refs = await getJson("api/refs");
  } catch (error) {
    state.error = `Cannot list branches: ${error.message}`;
    return;
  }
  const known = (name) => name === "worktree" || state.refs.branches.includes(name);
  const before = stored("whystack-ui.before");
  // By default the diff shows the work that is not committed yet: the checked-out branch to the working tree.
  dev.before = known(before) ? before : state.refs.current || "worktree";
  refOptions(refSelect, "worktree");
  refOptions(beforeSelect, dev.before);
}

function devSection() {
  if (state.dev) {
    const forget = el("button", { type: "button" }, "Forget code");
    forget.onclick = async () => {
      await forgetCode();
      state.dev = null;
      pickView("manage");
      showAbout();
    };
    return [el("h4", {}, "Dev access"), el("p", {}, `Dev view on for ${state.dev}.`), forget];
  }
  const username = el("input", { type: "text", autocomplete: "username", spellcheck: false });
  const code = el("input", { type: "password", autocomplete: "off", maxLength: CODE_LENGTH, autocapitalize: "characters" });
  const message = el("p", { className: "small-text gap", role: "status" });
  const fail = (text) => {
    message.textContent = text;
    message.className = "small-text gap warn";
  };
  const form = el("form", { className: "form" },
    el("label", {}, el("span", { className: "muted" }, "Username"), username),
    el("label", {}, el("span", { className: "muted" }, "Code"), code),
    el("button", { type: "submit" }, "Check code"),
    message);
  form.onsubmit = async (event) => {
    event.preventDefault();
    const name = username.value.trim();
    const value = code.value.trim().toUpperCase();
    if (!name || !value) return fail("Enter a username and a code.");
    if (!CODE_PATTERN.test(value)) return fail(`The code is ${CODE_LENGTH} letters, A to Z.`);
    try {
      if (!(await enterCode(name, value))) return fail("That username and code do not match.");
    } catch (error) {
      return fail(`Cannot check the code: ${error.message}`);
    }
    state.dev = name;
    await fillRefs();
    renderSwitch();
    showAbout();
  };
  return [el("h4", {}, "Dev access"), el("p", { className: "muted small-text" }, "Enter the code that you got from the owner."), form];
}

function showAbout() {
  openInspector(
    "About whystack",
    el("p", {}, "Your agent setup: roles, skills, and config, linked to this computer and used in your projects."),
    el("p", { className: "meta" }, `View: ${VIEWS[state.view].name}`),
    ...(local && hasRepo ? devSection() : []),
  );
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
    // The hosted page shows main only, so it has no branch picker and no status bar.
    hideStatusBar();
    return setView("hosted");
  }
  if (!hasRepo) {
    hideStatusBar();
    state.view = "setup";
    return render();
  }
  setupCheck();
  dev.diff = stored("whystack-ui.diff") === "on";
  state.dev = await savedDev();
  // The server lists branches only for a dev.
  if (state.dev) await fillRefs();
  setView(state.dev && stored("whystack-ui.view") === "dev" ? "dev" : "manage");
}

for (const slot of document.querySelectorAll("[data-icon]")) slot.replaceWith(icon(slot.dataset.icon));
refSelect.addEventListener("change", () => load(refSelect.value));
beforeSelect.addEventListener("change", () => {
  dev.before = beforeSelect.value;
  store("whystack-ui.before", dev.before);
  refreshDev();
  render();
});
problemsItem.addEventListener("click", () => showProblems(lintAgain));
document.getElementById("brand").addEventListener("click", showAbout);
document.getElementById("inspector-close").addEventListener("click", closeInspector);
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  if (inspectorOpen()) closeInspector();
  else if (state.crumbs.length > 1) location.hash = state.crumbs[state.crumbs.length - 2].href;
});
window.addEventListener("hashchange", render);
document.body.classList.toggle("marks-off", !dev.marks);
setupResize();
start();
watchPages();
