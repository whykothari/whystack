import { el, getJson, icon, keepFocus } from "./dom.js";
import { prefetchUsage, readUsage } from "./usage.js";
import { prefetchTokens } from "./usagemodal.js";
import { PROVIDERS } from "./usagedata.js";
import { folderButton, projectHref, readyPicker } from "./workspaces.js";
import { keepFacts, readFacts, updatedAt, withHolders } from "./projectlist.js";
import { streak, weekCard } from "./homeweek.js";
import { thumb } from "./sky.js";

const SHOWN = 3;
const STALE = 5 * 60 * 1000;

const title = el("h1");
const line = el("p");
const days = el("ol", { className: "home-streak", ariaLabel: "The last 7 days" });
const steps = el("section", { className: "home-steps", ariaLabel: "Set up", hidden: true });
const week = el("section", { className: "home-week", ariaLabel: "Your week" });
const recent = el("section", { className: "home-part", hidden: true });
const skills = el("section", { className: "home-part", hidden: true });
const page = el("div", { className: "home" },
  el("header", { className: "home-title" }, title, line, days),
  steps,
  el("div", { className: "home-cols" }, week, el("div", { className: "home-side" }, recent, skills)));

let read = null;
let asked = Date.now();
let recentKey = null;

const ago = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
function agoText(seconds) {
  const minutes = (Date.now() / 1000 - seconds) / 60;
  const [n, unit] = minutes < 60 ? [minutes, "minute"] : minutes < 1440 ? [minutes / 60, "hour"] : minutes < 10_080 ? [minutes / 1440, "day"] : minutes < 43_200 ? [minutes / 10_080, "week"] : [minutes / 43_200, "month"];
  const text = minutes < 1 ? "just now" : ago.format(-Math.round(n), unit);
  return text[0].toUpperCase() + text.slice(1);
}

function drawWeek() {
  const now = streak();
  title.textContent = now.title;
  line.textContent = now.line;
  days.replaceChildren(...now.days.map((d) => el("li", { className: `${d.done ? "done" : ""}${d.today ? " today" : ""}` },
    el("i", { role: "img", ariaLabel: d.done ? "Used" : d.today ? "Not used yet" : "Not used" }, d.done ? icon("check") : null), d.name)));
  const next = el("section", {}, ...weekCard());
  if (next.innerHTML !== week.innerHTML) keepFocus(week, () => week.replaceChildren(...next.childNodes));
}

function latest(projects) {
  const parents = new Set(projects.filter((p) => p.holder).map((p) => p.box));
  return projects.filter((p) => p.exists && !(p.head && parents.has(p.dir)))
    .sort((a, b) => (updatedAt(b.dir) ?? 0) - (updatedAt(a.dir) ?? 0));
}

function drawRecent(projects) {
  const list = latest(projects).slice(0, SHOWN);
  const key = JSON.stringify(list.map((p) => [p.dir, agoText(updatedAt(p.dir) ?? 0)]));
  recent.hidden = !list.length;
  if (key === recentKey) return;
  recentKey = key;
  keepFocus(recent, () => recent.replaceChildren(el("h2", {}, "Go back to"),
    el("ul", {}, ...list.map((p, i) => el("li", {}, el("a", { className: "home-project", href: projectHref(p.dir) },
      thumb(i),
      el("b", {}, p.leaf),
      updatedAt(p.dir) ? el("small", {}, agoText(updatedAt(p.dir))) : null))))));
}

const skillHref = (s) => `#/skills/${s.kind === "role" ? "roles" : "plugins"}/${encodeURIComponent(s.owner)}/${encodeURIComponent(s.name)}`;

function drawSkills(usage) {
  const list = usage.skills.filter((s) => s.total > 0).slice(0, SHOWN);
  skills.hidden = !list.length;
  if (!list.length) return;
  keepFocus(skills, () => skills.replaceChildren(el("h2", {}, "Most used skills", el("small", {}, `Last ${usage.days} days`)),
    el("ul", {}, ...list.map((s) => {
      const bar = el("i");
      bar.style.width = `${(s.total / list[0].total) * 100}%`;
      return el("li", {}, el("a", { className: "home-skill", href: skillHref(s) },
        el("b", {}, s.name), el("span", { ariaHidden: "true" }, bar), el("small", {}, `${s.total.toLocaleString()} ${s.total === 1 ? "time" : "times"}`)));
    }))));
}

function drawSteps({ agents, projects, roles, picker }) {
  const names = agents.map((id) => PROVIDERS[id]).filter(Boolean).slice(0, 4).join(", ");
  const newest = latest(projects)[0];
  const ask = "Pick a folder on this Mac";
  const note = el("small", { role: "status" }, projects.length ? latest(projects).slice(0, SHOWN).map((p) => p.leaf).join(", ") : ask);
  const add = folderButton(el("button", { type: "button" }, "Add"), () => picker, (text) => (note.textContent = text || ask), () => Promise.resolve(read).then(refresh));
  const list = [
    { done: agents.length > 0, name: agents.length ? "Agents found" : "Connect an agent", note: el("small", {}, names || "Claude Code, Codex, or one more"), act: el("a", { className: "button", href: "#/providers" }, "Connect") },
    { done: projects.length > 0, name: projects.length ? "Project added" : "Add a project", note, act: add },
    { done: roles.length > 0, name: "Choose a role", note: el("small", {}, newest ? `What your agent must be good at in ${newest.leaf}` : "What your agent must be good at"), act: newest ? el("a", { className: "button", href: projectHref(newest.dir) }, "Choose") : null },
  ];
  const now = list.findIndex((s) => !s.done);
  steps.hidden = now < 0;
  if (now < 0) return;
  if (picker && now === 1) readyPicker();
  keepFocus(steps, () => steps.replaceChildren(el("ol", {}, ...list.map((s, i) => el("li", { className: s.done ? "done" : i === now ? "now" : "", ariaCurrent: i === now ? "step" : null },
    el("i", {}, s.done ? icon("check") : String(i + 1)),
    el("span", {}, el("b", {}, s.name), s.note),
    i === now ? s.act : null)))));
}

async function readPage() {
  const [grid, modes, connections] = await Promise.all([getJson("api/projects/grid"), getJson("api/projects"), getJson("api/connections")]);
  const projects = withHolders([...new Map([...grid.workspaces.flatMap((w) => w.projects), ...grid.other].map((p) => [p.dir, p])).values()]);
  keepFacts(projects);
  drawSteps({ agents: connections.connected, projects, roles: modes.projects, picker: grid.picker });
  drawRecent(projects);
  await readFacts(projects, () => {}, () => {});
  drawRecent(projects);
}

function refresh() {
  drawWeek();
  readUsage().then(drawSkills, () => {});
  read ??= readPage().catch(() => {}).finally(() => (read = null));
  if (Date.now() - asked < STALE) return;
  asked = Date.now();
  prefetchUsage();
  prefetchTokens();
}

const atHome = () => document.documentElement.classList.contains("at-home");

export function homeArea() {
  refresh();
  return [page];
}

for (const news of ["whystack-tokens", "whystack-limits"]) document.addEventListener(news, () => atHome() && drawWeek());
addEventListener("focus", () => atHome() && refresh());
