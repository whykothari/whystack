import { el, badge, getJson, keepFocus } from "./dom.js";
import { allSkills, plural, skillHref } from "./forms.js";

const last = new Map();
const TITLES = { core: "core", project: "This project", computer: "This computer", account: "claude.ai account", "built-in": "Built in" };
const note = (text, className = "muted small-text") => el("p", { className }, text);

export const loads = (server) => Object.values(server).some((agent) => agent?.state && !["disabled", "off"].includes(agent.state));

function group({ kind, plugin, agents, skills }, names, links) {
  const title = plugin ? plugin.split("@")[0] : TITLES[kind];
  return el("section", {},
    el("div", { className: "mode-line" },
      el("h2", { title: plugin ?? "" }, `${title} (${skills.length})`),
      plugin ? badge("plugin") : kind === "core" ? badge("every project") : null,
      ...agents.map((id) => badge(names[id].name))),
    el("div", { className: "chips" }, ...skills.map((name) => {
      const href = kind === "core" && links.get(name);
      return href ? el("a", { className: "chip", href }, name) : el("span", { className: "chip static" }, name);
    })));
}

export function projectSkills(dir, model) {
  const links = new Map(model ? allSkills(model).map((skill) => [skill.name, skillHref(skill)]) : []);
  const holder = el("div", { className: "project-skills" });
  const draw = ({ agents, groups }) => {
    const read = Object.values(agents);
    const counts = read.filter((agent) => !agent.error).map((agent) => `${agent.name} loads ${plural(agent.count, "skill")}.`);
    keepFocus(holder, () => holder.replaceChildren(
      note(read.length ? counts.join(" ") : "Neither Claude Code nor Codex is connected."),
      ...read.filter((agent) => agent.error).map((agent) => note(`Cannot read the skills of ${agent.name}: ${agent.error}`, "warn")),
      ...groups.map((item) => group(item, agents, links))));
  };
  if (last.has(dir)) draw(last.get(dir));
  else holder.append(note("Asking each agent for its skills."));
  getJson(`api/project/skills?dir=${encodeURIComponent(dir)}`).then((data) => {
    const same = JSON.stringify(data) === JSON.stringify(last.get(dir));
    last.set(dir, data);
    if (!same) draw(data);
  }).catch((error) => holder.replaceChildren(note(`Cannot read the skills: ${error.message}`, "warn")));
  return holder;
}
