import { el, icon, getJson, postJson, openInspector, roleMenu } from "./dom.js";

const FIRST_ROWS = 2;
const nameOf = (data, a) => data.agents[a]?.name ?? a;
const reads = new Map();

export function readPlugins(dir = "~", fresh = false) {
  if (fresh || !reads.has(dir)) {
    const read = getJson(`api/plugins?dir=${encodeURIComponent(dir)}`);
    reads.set(dir, read);
    read.catch(() => reads.get(dir) === read && reads.delete(dir));
  }
  return reads.get(dir);
}

export async function change(body) {
  try {
    await postJson("api/plugins/set", body);
  } finally {
    reads.clear();
  }
}

const failed = (title, error) => openInspector(title, el("p", { className: "warn" }, error.message));

function agentNotes(data, agents, row) {
  const notes = [];
  for (const [a, info] of Object.entries(data.agents)) {
    if (!info.found) notes.push(`${nameOf(data, a)} is not on this computer.`);
    else if (info.market === "missing") notes.push(`${nameOf(data, a)} does not have the ${data.marketplace} marketplace yet. The first change adds it.`);
    else if (info.market === "unknown") notes.push(`whystack cannot read the plugins of ${nameOf(data, a)}.`);
    if (info.unreadable.length && !info.homeNote) notes.push(`whystack skipped ${info.unreadable.length} plugin ${info.unreadable.length > 1 ? "entries" : "entry"} of ${nameOf(data, a)} that it cannot read: ${info.unreadable.map((n) => n || "no name").join(", ")}.`);
    if (info.found && info.homeNote) notes.push(info.homeNote);
  }
  const copies = agents.filter((a) => data.agents[a].copies && row[a]?.added).map((a) => nameOf(data, a));
  if (copies.length) notes.push(`After you change a tool, set ${copies.join(", ")} to Off and back, because ${copies.length > 1 ? "they keep their own copy" : "it keeps its own copy"}.`);
  return notes.map((n) => el("p", { className: "meta" }, n));
}

const STATES = [
  ["off", "Off", "The agent does not have it."],
  ["project", "Per project", "The agent has it. Each project turns it on."],
  ["every", "Everywhere", "On in every project, unless a project turns it off."],
];
const stateOf = (data, a, row) => {
  if (row[a].added && row[a].every) return "every";
  return row[a].added && data.agents[a].eachProject ? "project" : "off";
};
function steps(from, to, project = true) {
  if (to === "off") return [...(from === "every" && project ? [["every", false]] : []), ["mac", false]];
  if (to === "project") return from === "off" ? [["mac", true]] : [["every", false]];
  return from === "off" ? [["mac", true], ["every", true]] : [["every", true]];
}
const blocked = (data, a, row, value) => (row[a].unreadable ? `whystack cannot read if ${nameOf(data, a)} has this plugin` : data.agents[a].market === "other" ? `${nameOf(data, a)} has a marketplace named ${data.marketplace} from another folder` : value === "project" && !data.agents[a].eachProject ? data.agents[a].projectNote : null);

export function pluginSwitches(tool, onChange = null) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the agents."));
  const status = el("p", { className: "visually-hidden", role: "status" });
  const head = el("div", { className: "section-head turn-on-head" }, el("h2", {}, "Agent harness"));
  let more = false;
  let data = null;

  const run = async (group, label, jobs, focus) => {
    if (group.ariaBusy === "true" || !jobs.length) return;
    group.ariaBusy = "true";
    status.textContent = `Setting ${tool} to ${label}. This can take a while.`;
    try {
      for (const [agent, from, to] of jobs) for (const [what, on] of steps(from, to, data.agents[agent].eachProject)) await change({ dir: "~", agent, tool, what, on });
      status.textContent = `${tool}: ${label}.`;
    } catch (error) {
      status.textContent = "";
      failed("Turn on", error);
    }
    await load(true);
    holder.parentNode?.querySelector(`[data-focus-key="${focus}"]`)?.focus();
    onChange?.();
  };

  const segment = (label, now, key, pick, why = () => null) => {
    const group = el("div", { className: "seg", role: "radiogroup", ariaLabel: label });
    group.append(...STATES.map(([value, text, hint]) => {
      const reason = why(value);
      const button = el("button", { type: "button", role: "radio", title: reason ? "" : hint, ariaChecked: String(value === now), ariaDisabled: reason ? "true" : null, className: `${value === now ? "on" : ""}${reason ? " no" : ""}` }, text);
      if (reason) button.dataset.tip = reason;
      button.dataset.focusKey = `${key}:${value}`;
      button.onclick = () => !reason && value !== now && pick(value, text, group);
      return button;
    }));
    return group;
  };

  const agentRow = (a, row) => {
    const locked = data.agents[a].market === "other" || row[a].unreadable;
    const name = el("span", { className: locked ? "tip-host" : "" }, nameOf(data, a));
    if (locked) name.dataset.tip = blocked(data, a, row, "off");
    const now = stateOf(data, a, row);
    return el("div", { className: `plain-row${locked ? " grey" : ""}` }, name,
      segment(`${tool} in ${nameOf(data, a)}`, locked ? null : now, a, (to, label, group) => run(group, `${label} in ${nameOf(data, a)}`, [[a, now, to]], `${a}:${to}`), (v) => blocked(data, a, row, v)));
  };

  const setAll = (row, usable) => {
    const button = el("button", { type: "button", className: "small set-all", ariaHasPopup: "menu", ariaExpanded: "false" }, "Set all", icon("chevron"));
    button.dataset.focusKey = "all";
    const menu = el("div", { className: "role-menu", popover: "auto", role: "menu", ariaLabel: `Set ${tool} in every agent` },
      ...STATES.map(([value, text]) => {
        const item = el("button", { type: "button", className: "role-menu-item", role: "menuitem" }, text);
        item.onclick = () => {
          menu.hidePopover();
          run(button, `${text} in every agent`, usable.filter((a) => !blocked(data, a, row, value) && stateOf(data, a, row) !== value).map((a) => [a, stateOf(data, a, row), value]), "all");
        };
        return item;
      }));
    return roleMenu(button, menu, 160);
  };

  const draw = () => {
    const row = data.tools.find((t) => t.name === tool);
    if (!row) {
      holder.replaceChildren(el("p", { className: "warn" }, "The marketplace has no plugin for this tool."));
      return;
    }
    const agents = Object.keys(data.agents).filter((a) => data.agents[a].found && !data.agents[a].homeNote);
    const usable = agents.filter((a) => data.agents[a].market !== "other");
    head.replaceChildren(el("h2", {}, "Agent harness"), ...(agents.length > 1 ? setAll(row, usable) : []));
    const shown = agents.slice(0, FIRST_ROWS);
    const folded = agents.slice(FIRST_ROWS);
    const toggle = el("button", { type: "button", className: "more-agents", ariaExpanded: String(more) }, more ? "Show fewer" : `Show ${folded.length} more agent${folded.length > 1 ? "s" : ""}`, icon("chevron"));
    toggle.onclick = () => {
      more = !more;
      draw();
      holder.querySelector(".more-agents")?.focus();
    };
    holder.replaceChildren(
      el("div", { className: "plain-rows" }, ...shown.map((a) => agentRow(a, row)), ...(more ? folded.map((a) => agentRow(a, row)) : [])),
      ...(folded.length ? [el("div", { className: "more-row" }, toggle)] : []),
      ...agentNotes(data, agents, row));
  };

  const load = async (fresh = false) => {
    try {
      data = await readPlugins("~", fresh);
      draw();
    } catch (error) {
      holder.replaceChildren(el("p", { className: "warn" }, `Cannot read the plugins: ${error.message}`));
    }
  };
  load();
  return [head, status, holder];
}

export function projectTools(dir, { only, collect }) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading plugins."));

  const choice = (data, row, agent) => {
    const info = row[agent];
    const follow = info.added && info.every ? "on" : "off";
    let value = info.project === true ? "on" : info.project === false ? "off" : "follow";
    const select = el("select", { ariaLabel: `${row.name} in ${nameOf(data, agent)}` },
      el("option", { value: "follow", selected: value === "follow" }, `Follow: ${follow}`),
      el("option", { value: "on", selected: value === "on", disabled: !info.canEnable && value !== "on" }, info.canEnable ? "On" : info.added ? "On (it is off on this computer)" : "On (add it first)"),
      el("option", { value: "off", selected: value === "off" }, "Off"));
    if (agent === "codex" && !data.agents.codex.trusted) {
      for (const option of select.options) if (option.value !== "follow" && option.value !== value) option.disabled = true;
      select.title = "Trust this project in Codex first.";
    }
    select.onchange = () => {
      const next = select.value;
      collect(row.name, next === value ? null : {
        label: `Plugin ${row.name}: ${next}`,
        file: data.agents[agent].projectFile,
        save: async () => {
          await change({ dir, agent, tool: row.name, what: "project", on: next === "follow" ? null : next === "on" });
          value = next;
        },
      });
    };
    return select;
  };

  const draw = (data) => {
    const { found, project, projectNote } = data.agents[only] ?? {};
    const agents = found && project ? [only] : [];
    const tracked = agents.includes("codex") && data.agents.codex.tracked;
    holder.replaceChildren(
      data.tools.length && agents.length
        ? el("div", { className: "rows", role: "table", ariaLabel: "Tools in this project", style: `--agents:${agents.length}` },
          el("div", { className: "row mcp-row head", role: "row" },
            el("span", { role: "columnheader" }, "Tool"),
            ...agents.map((a) => el("span", { role: "columnheader" }, nameOf(data, a)))),
          ...data.tools.map((row) => el("div", { className: "row mcp-row", role: "row" },
            el("span", { role: "rowheader" }, el("a", { href: `#/plugins/${encodeURIComponent(row.name)}` }, row.name)),
            ...agents.map((a) => {
              const node = el("span", { role: "cell", className: "mcp-cell" }, choice(data, row, a));
              node.dataset.agent = nameOf(data, a);
              return node;
            }))))
        : el("p", { className: "muted" }, agents.length ? "The stack has no tool plugins." : projectNote ?? "No project plugins available."),
      ...(agents.length && projectNote ? [el("p", { className: "meta" }, projectNote)] : []),
      ...(tracked ? [el("p", { className: "meta" }, "The repo tracks .codex/config.toml. A Codex change here shows in git, and you decide whether to commit it.")] : []));
  };

  const load = async () => {
    try {
      draw(await readPlugins(dir, true));
    } catch (error) {
      holder.replaceChildren(el("p", { className: "warn" }, `Cannot read the tools: ${error.message}`));
    }
  };
  load();
  return [holder];
}
