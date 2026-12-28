import { el, getJson, plural, postJson } from "./dom.js";
import { hrefOf, pluginList } from "./plugins.js";
import { connected } from "./projectadd.js";
import { askModal } from "./skillrows.js";
import { ROUGH, tokenText } from "./skillsarea.js";
import { projectHref } from "./workspaces.js";

export const seen = new Map();
export const servers = new Map();
const latestRead = new Map();
export const tools = new Map();
const views = new Map();
const TITLES = { core: "Core", project: "This project", computer: "This computer", account: "claude.ai account", "built-in": "Built in" };
export const SINGLE = ["core", "computer", "project"];
const names = { claude: "Claude Code", codex: "Codex" };

export const note = (text, className = "muted small-text") => el("p", { className }, text);
export const agentText = (ids) => [...ids].sort().map((id) => names[id] ?? id).join(", ");
const serverOn = (agent) => agent?.state && !["disabled", "off"].includes(agent.state);
const skillNote = ({ name, skillNote: note, trusted }) => note ?? (trusted ? null : `${name} does not trust this project, so it skips the project settings.`);
export const switchable = (data, skill) => skill.agents.filter((id) => !skillNote(data.agents[id]));
export const lockText = (data, skill) => skill.agents.map((id) => skillNote(data.agents[id])).join(" ");
export const isOff = (data, skill) => skill.off.length > 0 && switchable(data, skill).every((id) => skill.off.includes(id));
export const stillText = (skill) => `Off in ${agentText(skill.off)}. On in ${agentText(skill.agents.filter((id) => !skill.off.includes(id)))}.`;
export const knows = (dir, id) => Boolean(seen.get(dir)?.agents[id]);
const pluginNote = (dir, id) => {
  const agent = tools.get(dir)?.agents[id];
  return agent && !agent.project ? agent.projectNote : null;
};
export const pluginAgents = (dir, ids) => ids.filter((id) => !pluginNote(dir, id));
export const entryAgents = (dir, entry, ids) => (entry.id ? pluginAgents(dir, ids) : ids.filter((id) => entry.server[id]?.switch !== false));
export const entryLock = (dir, entry) => (entry.agents.length && !entryAgents(dir, entry, entry.agents).length
  ? [...new Set(entry.agents.map((id) => (entry.id ? pluginNote(dir, id) : entry.server[id].why)))].join(" ") : null);

const skippers = (project) => {
  const data = tools.get(project.dir);
  return data ? connected(project, data).filter((id) => !data.agents[id].homeNote).map((id) => [id, data.agents[id]]) : [];
};

export function skippedText(project, id) {
  const data = tools.get(project.dir);
  const row = data?.tools.find((tool) => `${tool.name}@${data.marketplace}` === id);
  const agents = row ? skippers(project).filter(([agent]) => row[agent].unreadable).map(([, agent]) => agent.name) : [];
  return agents.length ? `whystack cannot read if ${agents.join(" or ")} has the ${row.name} plugin. Check it there.` : null;
}

export function skippedPlugins(project, model) {
  const data = tools.get(project.dir);
  const names = new Set(skippers(project).flatMap(([, agent]) => agent.unreadable.map((entry) => entry.split("@")[0])));
  return model.tools.filter((tool) => names.has(tool.name)).map((tool) => ({ id: `${tool.name}@${data.marketplace}`, name: tool.name, skills: tool.skills }))
    .filter((plugin) => skippedText(project, plugin.id));
}

export function viewOf(dir) {
  if (!views.has(dir)) views.set(dir, { agentsShut: new Set(), signIns: new Map(), query: "", pluginQuery: "", pluginSort: { key: "name", dir: 1 }, duplicates: false, skill: null, sort: { key: "always", dir: -1 }, error: "", queue: Promise.resolve(), waiting: 0 });
  return views.get(dir);
}

export const logosOf = (model) => new Map(pluginList(model).map((plugin) => [plugin.name, plugin.logo]));

export function flip(set, key) {
  if (!set.delete(key)) set.add(key);
}

export async function read(dir) {
  const data = await getJson(`api/project/skills?dir=${encodeURIComponent(dir)}`);
  const same = JSON.stringify(data) === JSON.stringify(seen.get(dir));
  seen.set(dir, data);
  for (const [id, agent] of Object.entries(data.agents)) names[id] = agent.name;
  return !same;
}

export async function readTools(dir) {
  tools.set(dir, await getJson(`api/plugins?dir=${encodeURIComponent(dir)}`));
}

export async function readServers(dir, fresh = false) {
  const read = Symbol(dir);
  latestRead.set(dir, read);
  const data = await getJson(`api/mcp?dir=${encodeURIComponent(dir)}${fresh ? "&fresh=1" : ""}`);
  if (latestRead.get(dir) === read || !servers.has(dir)) servers.set(dir, data);
}

const SKIP = "skip";
const TRUST = "trust";
export const askTrust = (only = true) => askModal("Trust this project in Codex?", [
  el("p", {}, "Codex reads project settings only when you trust the project. It then also runs the hooks and MCP servers in its .codex folder."),
], [{ label: "Cancel", value: null }, ...(only ? [{ label: "Skip Codex", value: SKIP }] : []), { label: "Trust", value: TRUST, tone: "primary" }]);

async function save(dir, body, draw) {
  const view = viewOf(dir);
  if (body.agents.includes("codex") && tools.get(dir)?.agents.codex?.trusted === false) {
    const chosen = await askTrust();
    const agents = body.agents.filter((agent) => chosen === TRUST || (chosen === SKIP && agent !== "codex"));
    if (!agents.length) {
      await read(dir);
      return draw();
    }
    if (agents.includes("codex")) view.queue = view.queue.then(() => postJson("api/plugins/set", { dir, agent: "codex", what: "trust" }));
    body = { ...body, agents };
  }
  view.error = "";
  view.waiting += 1;
  draw();
  view.queue = view.queue.then(() => postJson("api/project/switch", { dir, ...body })).catch((error) => {
    view.error = error.message;
  }).then(async () => {
    view.waiting -= 1;
    if (view.waiting) return;
    await Promise.all([read(dir), readTools(dir)]).catch((error) => {
      view.error ||= error.message;
    });
    draw();
  });
  return view.queue;
}

export function setSkill(dir, skill, on, draw) {
  const agents = switchable(seen.get(dir), skill).filter((id) => skill.off.includes(id) === on);
  skill.off = on ? skill.off.filter((id) => !agents.includes(id)) : [...skill.off, ...agents];
  return save(dir, { agents, skills: [skill.name], on }, draw);
}

export function setPlugin(dir, id, ids, on, draw) {
  const agents = pluginAgents(dir, ids);
  const data = seen.get(dir);
  data.plugins[id] = { ...data.plugins[id], ...Object.fromEntries(agents.map((agent) => [agent, on])) };
  for (const skill of data.groups.find((group) => group.plugin === id)?.skills ?? []) {
    const rest = skill.off.filter((agent) => !agents.includes(agent));
    skill.off = on ? rest : [...rest, ...agents.filter((agent) => skill.agents.includes(agent))];
  }
  return save(dir, { agents, plugin: id, on }, draw);
}

function setServer(dir, server, agents, on, draw) {
  const view = viewOf(dir);
  const before = agents.map((agent) => server[agent].state);
  for (const agent of agents) server[agent].state = on ? "listed" : "disabled";
  view.error = "";
  draw();
  view.queue = view.queue.then(async () => {
    for (const agent of agents) await postJson("api/mcp/toggle", { dir, agent, name: server.name, on });
    await readServers(dir, true);
  }).catch((error) => {
    agents.forEach((agent, i) => (server[agent].state = before[i]));
    view.error = error.message;
  }).then(draw);
  return view.queue;
}

export function setEntry(dir, entry, agents, on, draw) {
  return entry.id ? setPlugin(dir, entry.id, agents, on, draw) : setServer(dir, entry.server, entryAgents(dir, entry, agents), on, draw);
}

export function costOf(skills, agent = null) {
  const always = (skill) => (!agent || skill.starts[agent] === "auto" ? skill.always : 0);
  return skills.length ? { always: skills.reduce((sum, skill) => sum + always(skill), 0), perUse: skills.reduce((sum, skill) => sum + skill.perUse, 0) } : null;
}

export const costCell = (cost) => (cost
  ? el("span", { className: "token-cost", title: ROUGH }, tokenText(cost.always), el("span", { className: "muted" }, ` / ${tokenText(cost.perUse)}`))
  : el("span", { className: "token-cost muted", title: "whystack counts the tokens of skills only" }, "–"));

export function finder(value, label, onInput) {
  const input = el("input", { type: "search", className: "search", value, placeholder: label, ariaLabel: label, spellcheck: false, autocomplete: "off" });
  input.dataset.focusKey = "source-search";
  input.oninput = () => onInput(input.value);
  return input;
}

export function manageOf(model, dir, id, states = {}) {
  const name = id.split("@")[0];
  const list = pluginList(model);
  const isOn = (plugin) => Object.entries(states).some(([other, agents]) => other.split("@")[0] === plugin.name && Object.values(agents).includes(true));
  const known = list.find((plugin) => plugin.name === name);
  return { href: known ? hrefOf(known) : `${projectHref(dir)}/plugins`, stays: list.filter((plugin) => plugin.needs.includes(name) && isOn(plugin)).map((plugin) => plugin.name) };
}

export const problem = (view) => (view.error ? el("p", { className: "warn", role: "alert" }, view.error) : null);
export const pluginOff = (data, id) => Boolean(data.plugins[id]) && Object.values(data.plugins[id]).every((on) => !on);

export function prepare(data) {
  const groups = data.groups.map((group) => ({
    ...group, id: group.plugin ?? group.kind, title: group.plugin ? group.plugin.split("@")[0] : TITLES[group.kind],
    agents: [...new Set(group.skills.flatMap((skill) => skill.agents))],
  })).sort((a, b) => (a.kind === "plugin" && b.kind === "plugin" ? b.skills.length - a.skills.length : 0));
  const copies = new Map();
  for (const group of groups) for (const skill of group.skills) copies.set(skill.name, [...(copies.get(skill.name) ?? []), { group, skill }]);
  return { ...data, groups, copies };
}

export function start(dir, holder, draw) {
  if (seen.has(dir)) draw();
  else holder.append(note("Asking each agent for its skills."));
  read(dir).then((changed) => changed && draw()).catch((error) => holder.replaceChildren(note(`Cannot read the skills: ${error.message}`, "warn")));
}

export function pluginEntries(dir, only = null) {
  const data = prepare(seen.get(dir));
  const agentIds = only ? [only] : Object.keys(data.agents);
  const listing = servers.get(dir)?.servers ?? [];
  const all = listing.filter((server) => agentIds.some((id) => server[id]?.state));
  const skills = new Map(data.groups.filter((group) => group.kind === "plugin").map((group) => [group.id, group]));
  const inPlugin = new Map(all.filter((server) => server.name.startsWith("plugin:")).map((server) => [server.name.split(":")[1], server]));
  const stateOf = (id) => data.plugins[id] ?? Object.fromEntries(skills.get(id).agents.map((agent) => [agent, true]));
  const ids = [...new Set([...skills.keys(), ...Object.keys(data.plugins)])].filter((id) => agentIds.some((agent) => agent in stateOf(id)));
  const names = new Set(ids.map((id) => id.split("@")[0]));
  const plugins = ids.map((id) => {
    const name = id.split("@")[0];
    const own = (skills.get(id)?.skills ?? []).filter((skill) => skill.agents.some((agent) => agentIds.includes(agent)));
    const count = own.length;
    const agents = agentIds.filter((agent) => agent in stateOf(id));
    const on = agents.filter((agent) => stateOf(id)[agent]);
    return { key: id, id, name, count, skills: own, server: inPlugin.get(name), agents, on, off: !on.length, about: [count ? plural(count, "skill") : "", inPlugin.has(name) ? "MCP server" : ""].filter(Boolean).join(", ") };
  });
  const plain = all.filter((server) => !server.name.startsWith("plugin:") && !(names.has(server.name) && server.codex) && !(server.codex?.plugin && names.has(server.stack.split("/").at(-1)))).map((server) => {
    const on = agentIds.filter((id) => serverOn(server[id]));
    return { key: server.name, count: 0, skills: [], name: server.name.replace(/^claude\.ai /, ""), server, agents: agentIds.filter((id) => server[id]?.state), on, off: !on.length, about: "" };
  });
  return [...plugins, ...plain];
}
