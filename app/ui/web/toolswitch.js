import { el, getJson, postJson, openInspector } from "./dom.js";

// The tool plugins in Claude and Codex. Added: the agent has the plugin, but loads it in no project.
// Every project: the agent loads it everywhere. A project can turn a tool on or off for itself, and that wins.

const NAMES = { claude: "Claude", codex: "Codex" };
const AGENTS = ["claude", "codex"];
const reads = new Map();

export function readPlugins(dir = "~", fresh = false) {
  if (fresh || !reads.has(dir)) {
    const read = getJson(`api/plugins?dir=${encodeURIComponent(dir)}`);
    reads.set(dir, read);
    read.catch(() => reads.get(dir) === read && reads.delete(dir));
  }
  return reads.get(dir);
}

// A change in one place can change what every page shows, so the next read of each folder is new.
async function change(body) {
  try {
    await postJson("api/plugins/set", body);
  } finally {
    reads.clear();
  }
}

const failed = (title, error) => openInspector(title, el("p", { className: "warn" }, error.message));

// The notes that say what the page does in each agent beyond the switch itself.
function agentNotes(data, agents) {
  const notes = [];
  for (const a of AGENTS) {
    const info = data.agents[a];
    if (!info?.found) notes.push(`${NAMES[a]} is not on this computer.`);
    else if (info.market === "missing") notes.push(`${NAMES[a]} does not have the ${data.marketplace} marketplace yet. The first Add adds it.`);
    else if (info.market === "other") notes.push(`${NAMES[a]} has a marketplace named ${data.marketplace} from another folder. Remove it there first.`);
  }
  if (agents.includes("codex")) notes.push("Codex keeps its own copy of a plugin. After you change a tool, turn Added off and on again in Codex.");
  return notes.map((n) => el("p", { className: "meta" }, n));
}

// The Tools page: for one tool, a row per agent with the two switches of this computer.
export function pluginSwitches(tool, onChange = null) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading Claude and Codex."));
  const status = el("p", { className: "visually-hidden", role: "status" });

  const toggle = (agent, what, on, label) => {
    const button = el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: label });
    button.dataset.focusKey = `${agent}:${what}`;
    button.onclick = async () => {
      if (button.ariaDisabled === "true") return;
      button.ariaDisabled = "true";
      status.textContent = `${on ? "Turning off" : "Turning on"}: ${label}. This can take a while.`;
      try {
        await change({ dir: "~", agent, tool, what, on: !on });
      } catch (error) {
        button.ariaDisabled = null;
        status.textContent = "";
        failed(on ? "Turn off" : "Turn on", error);
        return;
      }
      status.textContent = `${label}: ${on ? "off" : "on"}.`;
      await load(true);
      holder.querySelector(`[data-focus-key="${agent}:${what}"]`)?.focus();
      onChange?.();
    };
    return button;
  };

  const draw = (data) => {
    const row = data.tools.find((t) => t.name === tool);
    if (!row) {
      holder.replaceChildren(el("p", { className: "warn" }, "The marketplace has no plugin for this tool."));
      return;
    }
    const agents = AGENTS.filter((a) => data.agents[a]?.found && data.agents[a].market !== "other");
    const cell = (...nodes) => el("span", { role: "cell", className: "plugin-cell" }, ...nodes);
    holder.replaceChildren(
      agents.length
        ? el("div", { className: "rows", role: "table", ariaLabel: `${tool} in each agent` },
          el("div", { className: "row plugin-row head", role: "row" },
            el("span", { role: "columnheader" }, "Agent"),
            el("span", { role: "columnheader" }, "Added to this computer"),
            el("span", { role: "columnheader" }, "On in every project")),
          ...agents.map((a) => el("div", { className: "row plugin-row", role: "row" },
            el("span", { role: "rowheader" }, NAMES[a]),
            cell(toggle(a, "mac", row[a].added, `${tool} added to this computer in ${NAMES[a]}`)),
            cell(row[a].added
              ? toggle(a, "every", row[a].every, `${tool} on in every project in ${NAMES[a]}`)
              : el("span", { className: "muted small-text" }, "Add it first")))))
        : null,
      ...agentNotes(data, agents));
  };

  const load = async (fresh = false) => {
    try {
      draw(await readPlugins("~", fresh));
    } catch (error) {
      holder.replaceChildren(el("p", { className: "warn" }, `Cannot read the plugins: ${error.message}`));
    }
  };
  load();
  return [
    el("h2", {}, "Plugin"),
    el("p", { className: "muted" }, "Added: the agent has the tool, but loads it in no project. On in every project: the agent loads it everywhere. A project can turn the tool on or off on its own page, and that wins."),
    status,
    holder,
  ];
}

// A project page: one row per tool, with a choice per agent. Follow uses the setting of this computer.
export function projectTools(dir) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading Claude and Codex."));
  const status = el("p", { className: "visually-hidden", role: "status" });

  const choice = (data, row, agent) => {
    const info = row[agent];
    const follow = info.added && info.every ? "on" : "off";
    const value = info.project === true ? "on" : info.project === false ? "off" : "follow";
    const select = el("select", { ariaLabel: `${row.name} in ${NAMES[agent]}` },
      el("option", { value: "follow", selected: value === "follow" }, `Follow: ${follow}`),
      el("option", { value: "on", selected: value === "on", disabled: !info.added && value !== "on" }, info.added ? "On" : "On (add it first)"),
      el("option", { value: "off", selected: value === "off" }, "Off"));
    select.dataset.focusKey = `${row.name}:${agent}`;
    // Codex ignores the settings of a project that you do not trust. Follow stays open, so you can clear a setting.
    if (agent === "codex" && !data.agents.codex.trusted) {
      for (const option of select.options) if (option.value !== "follow" && option.value !== value) option.disabled = true;
      select.title = "Trust this project in Codex first.";
    }
    select.onchange = async () => {
      const next = select.value;
      select.disabled = true;
      status.textContent = `Setting ${row.name} in ${NAMES[agent]}.`;
      try {
        await change({ dir, agent, tool: row.name, what: "project", on: next === "follow" ? null : next === "on" });
        status.textContent = `${row.name} in ${NAMES[agent]}: ${next === "follow" ? `follows this computer, ${follow}` : next}.`;
      } catch (error) {
        select.value = value;
        status.textContent = "";
        failed("Project setting", error);
      }
      await load(true);
      holder.querySelector(`[data-focus-key="${CSS.escape(`${row.name}:${agent}`)}"]`)?.focus();
    };
    return select;
  };

  const draw = (data) => {
    const agents = AGENTS.filter((a) => data.agents[a]?.found);
    const notes = [];
    let trust = null;
    if (agents.includes("codex")) {
      if (data.agents.codex.tracked) notes.push("The repo tracks .codex/config.toml. A Codex change here shows in git, and you decide whether to commit it.");
      if (!data.agents.codex.trusted) {
        notes.push("Codex reads the settings of a project only when you trust the project. Trust lets the project's Codex settings, hooks, and MCP servers run.");
        trust = el("button", { type: "button" }, "Trust this project in Codex");
        trust.onclick = async () => {
          trust.disabled = true;
          status.textContent = "Trusting the project in Codex.";
          try {
            await change({ dir, agent: "codex", what: "trust" });
            status.textContent = "Codex trusts this project.";
          } catch (error) {
            status.textContent = "";
            failed("Codex trust", error);
          }
          await load(true);
        };
      }
    }
    holder.replaceChildren(
      data.tools.length && agents.length
        ? el("div", { className: "rows", role: "table", ariaLabel: "Tools in this project", style: `--agents:${agents.length}` },
          el("div", { className: "row mcp-row head", role: "row" },
            el("span", { role: "columnheader" }, "Tool"),
            ...agents.map((a) => el("span", { role: "columnheader" }, NAMES[a]))),
          ...data.tools.map((row) => el("div", { className: "row mcp-row", role: "row" },
            el("span", { role: "rowheader" }, el("a", { href: `#/tools/${encodeURIComponent(row.name)}` }, row.name)),
            ...agents.map((a) => {
              const node = el("span", { role: "cell", className: "mcp-cell" }, choice(data, row, a));
              node.dataset.agent = NAMES[a];
              return node;
            }))))
        : el("p", { className: "muted" }, agents.length ? "The stack has no tool plugins." : "Neither Claude nor Codex is on this computer."),
      ...notes.map((n) => el("p", { className: "meta" }, n)),
      ...(trust ? [trust] : []));
  };

  const load = async (fresh = false) => {
    try {
      draw(await readPlugins(dir, fresh));
    } catch (error) {
      holder.replaceChildren(el("p", { className: "warn" }, `Cannot read the tools: ${error.message}`));
    }
  };
  load();
  return [
    el("h2", {}, "Tools"),
    el("p", { className: "muted" }, "Which tools the agents load in this project. Follow uses the setting of this computer, from the Tools page."),
    status,
    holder,
  ];
}
