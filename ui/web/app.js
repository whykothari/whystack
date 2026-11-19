import { el, icon, openInspector, closeInspector, inspectorOpen } from "./dom.js";
import { buildModel } from "./model.js";
import { setupResize } from "./resize.js";
import { setupCheck } from "./check.js";
import { local, watchStamp } from "./mode.js";
import { CODE_LENGTH, CODE_PATTERN, savedDev, enterCode, forgetCode } from "./devaccess.js";
import { stackRoute } from "./stack.js";
import { welcome } from "./welcome.js";

const AREAS = {
  welcome: { name: "Welcome", icon: "home" },
  stack: { name: "Stack", icon: "stack" },
  mac: { name: "This Mac", icon: "mac", line: "The links that whystack link made, and their health.", panels: ["Links", "Check", "Settings that differ"] },
  projects: { name: "Projects", icon: "folder", line: "Repos that use a role through whystack use.", panels: ["Projects"] },
  usage: { name: "Usage", icon: "chart", line: "Skill loads in the last 30 days, from Claude and Codex together.", panels: ["Per skill", "Unused skills"] },
  load: { name: "Load preview", icon: "bolt", line: "Which skills load by themselves and which load on call, per role and sub-role.", panels: ["Roles", "Sub-roles"] },
  install: { name: "Install", icon: "download", line: "Install whystack with curl, npm, or brew, then finish the setup in the local app.", panels: ["curl", "npm", "brew"] },
  changes: { name: "What changed", icon: "history", line: "Changes to the stack on main, by role and skill.", panels: ["Latest changes"] },
  feedback: { name: "Feedback", icon: "message", line: "Report a bug or ask for a skill on GitHub.", panels: ["Bug report", "Skill request"] },
};

// Hosted: the public page of main. Manage: every local user. Dev: devs with a code, for work on the stack itself.
const VIEWS = {
  hosted: { name: "Hosted", areas: ["welcome", "stack", "install", "changes", "feedback"], ref: "main" },
  manage: { name: "Manage", areas: ["welcome", "stack", "mac", "projects", "usage"], ref: "worktree" },
  dev: { name: "Dev", areas: ["stack", "load"] },
};

const view = document.getElementById("view");
const crumbs = document.getElementById("crumbs");
const nav = document.getElementById("nav");
const refSelect = document.getElementById("ref");
const refItem = refSelect.closest(".status-item");
const viewSwitch = document.getElementById("view-switch");
const state = { view: local ? "manage" : "hosted", dev: null, model: null, ref: null, error: null, crumbs: [] };

const viewKey = "whystack-ui.view";

function savedView() {
  try {
    return localStorage.getItem(viewKey);
  } catch {
    return null;
  }
}

function saveView(name) {
  try {
    localStorage.setItem(viewKey, name);
  } catch {
    // Storage can be off, as in a private window. The view then starts as Manage after a reload.
  }
}

const areasOf = () => VIEWS[state.view].areas;
const home = () => areasOf()[0];
const hrefOf = (area) => (area === "welcome" ? "#/" : `#/${area}`);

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

// An area that this view does not have opens the view's first area, so an old link never shows a page that does not fit.
function areaFor(parts) {
  return areasOf().includes(parts[0]) ? parts[0] : home();
}

function route(parts, area) {
  const homeCrumb = { label: AREAS[home()].name, href: hrefOf(home()) };
  if (area === "welcome") return { crumbs: [homeCrumb], nodes: welcome(state.model, state.view) };
  const areaCrumbs = area === home() ? [homeCrumb] : [homeCrumb, { label: AREAS[area].name, href: hrefOf(area) }];
  if (area !== "stack") return { crumbs: areaCrumbs, nodes: placeholderArea(area) };
  if (state.error) return { crumbs: areaCrumbs, nodes: [el("h1", {}, "Stack"), el("p", { className: "warn" }, state.error)] };
  if (!state.model) return { crumbs: areaCrumbs, nodes: [el("p", { className: "muted" }, "Reading the repo.")] };
  const result = stackRoute(parts, state.model);
  // stackRoute starts its trail at Welcome. The dev view has no Welcome, so its trail starts at Stack.
  return area === home() ? { ...result, crumbs: result.crumbs.slice(1) } : result;
}

function renderNav(active) {
  nav.replaceChildren(...areasOf().map((id) =>
    el("a", { href: hrefOf(id), className: id === active ? "nav-item active" : "nav-item" }, icon(AREAS[id].icon), AREAS[id].name)));
}

function render() {
  const parts = location.hash.replace(/^#\/?/, "").split("/").filter(Boolean);
  const area = areaFor(parts);
  const { crumbs: trail, nodes } = route(parts, area);
  state.crumbs = trail;
  closeInspector();
  renderNav(area);
  view.replaceChildren(...nodes);
  // The sidebar already names the area, so the trail shows only below an area's own page, and starts at the area.
  const areaAt = area === home() ? 0 : 1;
  const shown = trail.length > areaAt + 1 ? trail.slice(areaAt) : [];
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
  if (state.ref === reference && (state.model || state.error)) return render();
  state.ref = reference;
  state.model = null;
  state.error = null;
  render();
  try {
    const { files } = await getJson(`/api/files?ref=${encodeURIComponent(reference)}`);
    if (state.ref === reference) state.model = buildModel(files);
  } catch (error) {
    if (state.ref === reference) state.error = `Cannot read the repo: ${error.message}`;
  }
  render();
}

function renderSwitch() {
  viewSwitch.hidden = !state.dev;
  viewSwitch.replaceChildren(...["manage", "dev"].map((name) =>
    el("button", { type: "button", className: name === state.view ? "active" : "", ariaPressed: String(name === state.view), onclick: () => setView(name) }, VIEWS[name].name)));
}

function setView(name) {
  state.view = name;
  if (local) saveView(name);
  // Only the dev view picks a branch. Manage shows the working tree, which is what this Mac uses.
  refItem.hidden = name !== "dev";
  renderSwitch();
  load(VIEWS[name].ref ?? refSelect.value);
}

async function fillRefs() {
  try {
    const { current, branches } = await getJson("/api/refs");
    refSelect.replaceChildren(
      el("option", { value: "worktree" }, "Working tree"),
      ...branches.map((b) => el("option", { value: b }, b === current ? `${b} (checked out)` : b)));
  } catch (error) {
    state.error = `Cannot list branches: ${error.message}`;
  }
}

function devSection() {
  if (state.dev) {
    const forget = el("button", { type: "button" }, "Forget code");
    forget.onclick = async () => {
      await forgetCode();
      state.dev = null;
      setView("manage");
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
      return fail(`The code matches, but the Keychain did not save it: ${error.message}`);
    }
    state.dev = name;
    renderSwitch();
    showAbout();
  };
  return [el("h4", {}, "Dev access"), el("p", { className: "muted small-text" }, "Enter the code that you got from the owner."), form];
}

function showAbout() {
  openInspector(
    "About whystack",
    el("p", {}, "Your agent setup: roles, skills, and config, linked to this Mac and used in your projects."),
    el("p", { className: "meta" }, `View: ${VIEWS[state.view].name}`),
    ...(local ? devSection() : []),
  );
}

// Watch mode only: reload when a file in ui/web changes, or when the server comes back after a restart.
function watchPages() {
  if (!watchStamp) return;
  let lost = false;
  setInterval(async () => {
    const now = await getJson("/api/mode").catch(() => null);
    if (!now) lost = true;
    else if (lost || now.watch !== watchStamp) location.reload();
  }, 1000);
}

async function start() {
  if (!local) {
    // The hosted page shows main only, so it has no branch picker and no status bar.
    document.querySelector(".statusbar").hidden = true;
    document.documentElement.style.setProperty("--status-height", "0px");
    return setView("hosted");
  }
  setupCheck();
  await fillRefs();
  state.dev = await savedDev();
  setView(state.dev && savedView() === "dev" ? "dev" : "manage");
}

for (const slot of document.querySelectorAll("[data-icon]")) slot.replaceWith(icon(slot.dataset.icon));
refSelect.addEventListener("change", () => load(refSelect.value));
document.getElementById("brand").addEventListener("click", showAbout);
document.getElementById("inspector-close").addEventListener("click", closeInspector);
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  if (inspectorOpen()) closeInspector();
  else if (state.crumbs.length > 1) location.hash = state.crumbs[state.crumbs.length - 2].href;
});
window.addEventListener("hashchange", render);
setupResize();
start();
watchPages();
