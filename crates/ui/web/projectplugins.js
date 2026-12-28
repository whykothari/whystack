import { badge, el, keepFocus } from "./dom.js";
import { COST_LABEL } from "./forms.js";
import { warnSign } from "./hookdetail.js";
import { COLUMNS, hrefOf, listRow, pluginList, typeTag } from "./plugins.js";
import { pluginAdder } from "./projectadd.js";
import { agentText, costCell, costOf, entryAgents, entryLock, finder, note, pluginEntries, problem, readServers, readTools, seen, servers, setEntry, setPlugin, skippedPlugins, skippedText, start, tools, viewOf } from "./projectskills.js";
import { sortBy, sortHeads } from "./sortcol.js";
import { locked } from "./projectskilllist.js";
import { firstSentence, sw } from "./wizardparts.js";

const OUTSIDE = { type: "outside", name: "Outside" };
const COST = { key: "cost", label: COST_LABEL, num: true, first: -1, value: (row) => row.cost?.always ?? -1 };

function outsideAbout(entry) {
  if (entry.id) return "Plugin from outside the stack.";
  return entry.key.startsWith("claude.ai ") ? "MCP server from your claude.ai account." : "MCP server on this computer, not in the stack.";
}

export function projectPlugins(project, model, refreshModel) {
  const { dir } = project;
  const view = viewOf(dir);
  const kept = new Map();
  const heads = [...COLUMNS, COST];
  const stack = new Map(pluginList(model).map((plugin) => [plugin.name, plugin]));
  const rows = el("div", { className: "project-skills" });
  const turnOn = (entry) => setEntry(dir, entry, kept.get(entry.key)?.on ?? entry.agents, true, draw);
  const adder = pluginAdder(project, model, refreshModel, {
    turnOn,
    added: (id, agents) => setPlugin(dir, id, agents, true, draw),
    failed: (error) => {
      view.error = error.message;
      draw();
    },
  });
  const search = finder(view.pluginQuery, "Find a plugin", (value) => {
    view.pluginQuery = value;
    draw();
  });

  const rowOf = (entry) => {
    const plugin = stack.get(entry.name);
    return {
      entry, plugin, name: entry.name, kind: plugin?.kind ?? OUTSIDE,
      about: firstSentence(plugin?.description) || outsideAbout(entry),
      skills: entry.count, mcp: plugin?.mcp.length ? plugin.mcp : [entry.server].filter(Boolean), hooks: plugin?.hooks ?? [], cost: costOf(entry.skills),
    };
  };

  const pluginRow = ({ entry, plugin, name, about, skills, mcp, hooks, cost }) => {
    const back = entry.off && entry.id && (model.roles ?? []).some((role) => role.name === project.mode && role.tools?.includes(name));
    const lock = entryLock(dir, entry);
    const on = entryAgents(dir, entry, entry.on).length > 0;
    const left = !on && !lock && !entry.off && !entry.skipped;
    const text = left ? `Still on in ${agentText(entry.on)}.` : entry.off ? `Removed from this project.${back ? ` It comes back if you apply the ${project.mode} mode again.` : ""}` : about;
    const toggle = () => {
      if (!on) return turnOn(entry);
      kept.set(entry.key, entry);
      return setEntry(dir, entry, entry.on, false, draw);
    };
    const row = listRow(name, text, plugin ? hrefOf(plugin) : null, plugin ? typeTag(plugin) : badge("outside", "type"),
      { skills, mcp: mcp.length, hooks: plugin || !entry.id ? hooks.length : null }, plugin?.logo,
      [costCell(cost), entry.skipped ? el("span") : lock ? locked(lock) : sw(`${name} in this project`, on, toggle)]);
    row.classList.toggle("is-off", entry.off);
    const skipped = skippedText(project, entry.id);
    if (skipped) row.querySelector(".role-line").append(warnSign(skipped));
    return row;
  };

  const draw = () => {
    if (!seen.has(dir)) return;
    const query = view.pluginQuery.trim().toLowerCase();
    const found = pluginEntries(dir);
    const gone = [...kept.values()].filter((old) => !found.some((entry) => entry.key === old.key)).map((old) => ({ ...old, on: [], off: true }));
    const entries = [...found, ...gone];
    adder.setOff(entries, tools.get(dir));
    const shown = entries.filter((entry) => !entry.off || kept.has(entry.key));
    const skipped = skippedPlugins(project, model).filter(({ id }) => !shown.some((entry) => entry.id === id))
      .map(({ id, name, skills }) => ({ key: id, id, name, count: skills.length, skills: [], agents: [], on: [], off: false, skipped: true }));
    const here = [...shown, ...skipped].map(rowOf)
      .filter((row) => `${row.name} ${row.about}`.toLowerCase().includes(query));
    keepFocus(rows, () => rows.replaceChildren(...[
      servers.has(dir) ? null : note("Reading the MCP servers."),
      problem(view),
      el("div", { className: "role-list plugin-list" },
        el("div", { className: "role-row role-head" }, ...sortHeads(heads, view.pluginSort, draw)),
        here.length ? el("div", { className: "role-family", role: "list", ariaLabel: "Plugins" }, ...sortBy(here, view.pluginSort, heads).map(pluginRow))
          : note(query ? "No plugin matches." : "This project has no plugin or MCP server.")),
    ].filter(Boolean)));
  };

  const holder = el("div", { className: "project-skills" }, el("div", { className: "plugin-bar" }, search, ...adder.nodes), rows);
  const failed = (what) => (error) => holder.after(note(`Cannot read the ${what}: ${error.message}`, "warn"));
  start(dir, rows, draw);
  readServers(dir).then(draw).catch(failed("MCP servers"));
  readTools(dir).then(draw).catch(failed("plugins"));
  return holder;
}
