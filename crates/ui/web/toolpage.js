import { el, icon, badge, postJson } from "./dom.js";
import { offLists } from "./model.js";
import { mcpSection, TOOLS_KEY } from "./manage.js";
import { pluginSwitches } from "./toolswitch.js";
import { applyBar } from "./forms.js";
import { ownerSkills } from "./skillrows.js";
import { readProjects } from "./rolefiles.js";
import { modeHref, modesOf } from "./modes.js";
import { addMenu } from "./rolelists.js";
import { addServers } from "./serveradd.js";
import { mark } from "./marks.js";
import { projectHref, readWorkspaces } from "./workspaces.js";

function definitions(model, name) {
  try {
    return Object.entries(JSON.parse(model.text.get(`plugins/${name}/mcp.json`) ?? "{}")?.mcpServers ?? {});
  } catch {
    return [];
  }
}
function toolServers(tool, model) {
  return definitions(model, tool.name).map(([name, s]) => ({
    name,
    kind: s?.type === "stdio" ? "command" : s?.url ? "URL" : "other",
    runs: s?.type === "stdio" ? [s.command, ...(s.args ?? [])].join(" ") : s?.url ?? "",
  }));
}
const toolKind = (servers) => [...new Set(servers.map((s) => s.kind))].join(", ") || "skills only";
const SWITCH_LINE = "A switch adds the server to Claude or Codex, or removes it, through the agent's own CLI.";
const openRow = (href, name, note = null, sub = false) => el("a", { className: `plain-row used-row${sub ? " sub" : ""}`, href, ariaLabel: `Open ${name}` }, el("span", {}, name, note ? el("span", { className: "muted" }, ` ${note}`) : null), icon("chevron"));
function addServer(tool, model, refresh, servers) {
  const taken = new Set(servers.map((s) => s.name));
  const send = async (picked) => {
    const names = picked.map((s) => s.name).join(", ");
    try {
      const result = await postJson("api/stack/tool/servers", { tool: tool.name, servers: picked });
      await refresh([`Added ${names} to ${tool.name}. Apply it with whystack link.`, ...(result.warnings ?? [])].join(" "));
    } catch (error) {
      await refresh(`Cannot add ${names} to ${tool.name}: ${error.message}`);
    }
  };
  const stackServers = model.tools.filter((t) => t.name !== tool.name).flatMap((t) => definitions(model, t.name).map(([name, definition]) => ({ name, about: `In the tool ${t.name}`, definition })))
    .filter((s) => !taken.has(s.name));
  const create = () => addServers({ name: tool.name, refresh, taken: (n) => taken.has(n),
    onAdd: (picked) => send(picked.map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: s.secrets ?? {} }))) });
  return addMenu(`Add an MCP server to ${tool.name}`, stackServers, (name, entry) => send([{ name, definition: entry.definition }]), { label: "Add a new MCP server", onclick: create });
}
function addToRole(tool, model, refresh) {
  const modes = modesOf(model).filter((m) => !m.tools.includes(tool.name));
  return addMenu(`Add ${tool.name} to a role`, modes.map((m) => ({ name: m.name, about: m.parent ? `Sub-role of ${m.parent}` : "Role" })), async (name) => {
    const mode = modes.find((m) => m.name === name);
    try {
      await postJson("api/stack/role/tools", { role: mode.role.name, mode: mode.name, tools: [...mode.tools, tool.name], also: [] });
      await refresh(`Added ${tool.name} to ${name}.`);
    } catch (error) {
      await refresh(`Cannot add ${tool.name} to ${name}: ${error.message}`);
    }
  });
}
function addToProject(tool) {
  return addMenu(`Add ${tool.name} to a project`, [], (_, project) => {
    location.hash = projectHref(project.dir);
  }, null, async () => {
    const data = await readWorkspaces();
    const all = [...(data.workspaces ?? []).flatMap((w) => w.projects ?? []), ...(data.added ?? []).flatMap((a) => a.projects ?? [])];
    return all.filter((p) => p.dir).map((p) => ({ name: p.name, about: p.dir, dir: p.dir }));
  });
}
const base64 = (text) => btoa(Array.from(new TextEncoder().encode(text), (b) => String.fromCharCode(b)).join(""));
function addSkill(tool, model, base, refresh) {
  const have = new Set(tool.skills.map((s) => s.name));
  const skills = model.shelfSkills.filter((s) => !have.has(s.name));
  return addMenu(`Add a skill to ${tool.name}`, skills.map((s) => ({ name: s.name, about: s.description?.split(". ")[0] ?? "" })), async (name) => {
    const folder = `skills/${name}/`;
    const files = [...model.text.entries()].filter(([path]) => path.startsWith(folder)).map(([path, text]) => ({ path: path.slice(folder.length), data: base64(text) }));
    try {
      await postJson("api/stack/skill/add", { owner: base, way: "files", name, files });
      await refresh(`Copied ${name} into ${tool.name}. The copy in skills/ stays.`);
    } catch (error) {
      await refresh(`Cannot copy ${name} into ${tool.name}: ${error.message}`);
    }
  }, { label: "Create a new skill", href: `#/skills/new/${base}` });
}
function usedBy(tool, model, refresh) {
  const subs = (name) => (model.roles.find((r) => r.name === name)?.configs ?? []).map((c) => c.name).filter((n) => n !== name && tool.usedBy.includes(n));
  const placed = new Set(tool.usedBy.flatMap(subs));
  const roles = tool.usedBy.filter((name) => !placed.has(name)).flatMap((name) => [[name, false], ...subs(name).map((n) => [n, true])]);
  const names = new Set(roles.map(([name]) => name));
  const projects = el("div", {}, el("p", { className: "muted" }, "Reading your projects."));
  readProjects().then((data) => {
    const list = (data.projects ?? []).filter((p) => names.has(p.role));
    projects.replaceChildren(list.length ? el("div", { className: "plain-rows" }, ...list.map((p) => openRow(projectHref(p.dir), p.name, p.role))) : el("p", { className: "muted" }, "No project uses these roles."));
  }).catch((error) => projects.replaceChildren(el("p", { className: "warn" }, error.message)));
  const column = (title, add, ...body) => el("div", {}, el("div", { className: "section-head" }, el("h2", {}, title), ...add), ...body);
  return [el("div", { className: "used-cols" },
    column("Roles", addToRole(tool, model, refresh), roles.length ? el("div", { className: "plain-rows" }, ...roles.map(([name, sub]) => openRow(modeHref(name), name, null, sub))) : el("p", { className: "muted" }, "No role lists it.")),
    column("Projects", addToProject(tool), projects))];
}
export function toolParts(tool, model, onData, refresh) {
  const servers = toolServers(tool, model);
  const base = `plugins/${tool.name}`;
  return {
    servers,
    kind: toolKind(servers),
    turnOn: () => pluginSwitches(tool.name),
    mcp: () => mcpSection({ dir: "~" }, null, null, { key: TOOLS_KEY, pick: (s) => s.stack === base, layout: "agents", title: "MCP servers", auto: true, onData, named: true, changed: refresh, actions: addServer(tool, model, refresh, servers),
      empty: servers.length ? "No agent loads its server now." : "This tool has no MCP server yet." }),
    skills: () => [
      el("div", { className: "section-head" }, el("h2", {}, "Skills"), ...addSkill(tool, model, base, refresh)),
      ...(tool.skills.length ? ownerSkills(tool.skills.map((s) => ({ ...s, owner: base, ownerName: tool.name })), offLists(model)) : [el("p", { className: "muted" }, "None yet.")])],
    usedBy: () => usedBy(tool, model, refresh),
    applyNote: () => [
      el("p", { className: "muted small-text" }, "In mcp.json, use type stdio with a command from PATH, or type streamable-http with a URL. Put no secrets in it."),
      applyBar()],
  };
}
export function outsideDetail(name, onData) {
  return el("div", { className: "split-detail plugin-detail" },
    el("div", { className: "product-head" }, mark(name, null, 40), el("h2", {}, name), badge("not in the stack", "warning")),
    el("p", { className: "muted" }, "Claude or Codex on this computer has this server, but no stack tool holds it."),
    ...mcpSection({ dir: "~" }, SWITCH_LINE, null, { key: TOOLS_KEY, pick: (s) => s.name === name, layout: "agents", title: "On this computer", auto: true, onData, empty: "No agent lists this server now." }));
}
export const outsideServers = (data) => (data?.servers ?? []).filter((s) => !s.stack && (s.claude || s.codex));
