import { el, icon, getJson, postJson, openInspector } from "./dom.js";

const NAMES = { claude: "Claude", codex: "Codex" };
const AGENTS = ["claude", "codex"];
const COPIES = ["codex", "cursor", "antigravity", "grok"];
const nameOf = (data, a) => data.agents[a]?.name ?? NAMES[a] ?? a;
const reads = new Map();

export function readPlugins(dir = "~", fresh = false) {
  if (fresh || !reads.has(dir)) {
    const read = getJson(`api/plugins?dir=${encodeURIComponent(dir)}`);
    reads.set(dir, read);
    read.catch(() => reads.get(dir) === read && reads.delete(dir));
  }
  return reads.get(dir);
}

async function change(body) {
  try {
    await postJson("api/plugins/set", body);
  } finally {
    reads.clear();
  }
}

const failed = (title, error) => openInspector(title, el("p", { className: "warn" }, error.message));

function agentNotes(data, agents, row) {
  const notes = [];
  for (const a of AGENTS) {
    const info = data.agents[a];
    if (!info?.found) notes.push(`${nameOf(data, a)} is not on this computer.`);
    else if (info.market === "missing") notes.push(`${nameOf(data, a)} does not have the ${data.marketplace} marketplace yet. The first change adds it.`);
  }
  const copies = agents.filter((a) => COPIES.includes(a) && row[a]?.added).map((a) => nameOf(data, a));
  if (copies.length) notes.push(`After you change a tool, set ${copies.join(", ")} to Off and back, because ${copies.length > 1 ? "they keep their own copy" : "it keeps its own copy"}.`);
  return notes.map((n) => el("p", { className: "meta" }, n));
}

const STATES = [
  ["off", "Off", "The agent does not have it."],
  ["project", "Per project", "The agent has it. Each project turns it on."],
  ["every", "Everywhere", "On in every project, unless a project turns it off."],
];
const stateOf = (info) => (!info.added ? "off" : info.every ? "every" : "project");
function steps(from, to, project = true) {
  if (to === "off") return [...(from === "every" && project ? [["every", false]] : []), ["mac", false]];
  if (to === "project") return from === "off" ? [["mac", true]] : [["every", false]];
  return from === "off" ? [["mac", true], ["every", true]] : [["every", true]];
}
const blocked = (data, a, value) => (data.agents[a].market === "other" ? `${nameOf(data, a)} has a marketplace named ${data.marketplace} from another folder` : value === "project" && !data.agents[a].project ? data.agents[a].projectNote : null);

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
      for (const [agent, from, to] of jobs) for (const [what, on] of steps(from, to, data.agents[agent].project)) await change({ dir: "~", agent, tool, what, on });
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
    const other = data.agents[a].market === "other";
    const name = el("span", { className: other ? "tip-host" : "" }, nameOf(data, a));
    if (other) name.dataset.tip = blocked(data, a, "off");
    const now = stateOf(row[a]);
    return el("div", { className: `plain-row${other ? " grey" : ""}` }, name,
      segment(`${tool} in ${nameOf(data, a)}`, other ? null : now, a, (to, label, group) => run(group, `${label} in ${nameOf(data, a)}`, [[a, now, to]], `${a}:${to}`), (v) => blocked(data, a, v)));
  };

  const setAll = (row, usable) => {
    const button = el("button", { type: "button", className: "small set-all", ariaHasPopup: "menu", ariaExpanded: "false" }, "Set all", icon("chevron"));
    button.dataset.focusKey = "all";
    const menu = el("div", { className: "role-menu set-all-menu", popover: "auto", role: "menu", ariaLabel: `Set ${tool} in every agent` },
      ...STATES.map(([value, text]) => {
        const item = el("button", { type: "button", className: "role-menu-item", role: "menuitem" }, text);
        item.onclick = () => {
          menu.hidePopover();
          run(button, `${text} in every agent`, usable.filter((a) => !blocked(data, a, value) && stateOf(row[a]) !== value).map((a) => [a, stateOf(row[a]), value]), "all");
        };
        return item;
      }));
    button.popoverTargetElement = menu;
    menu.addEventListener("beforetoggle", (event) => {
      if (event.newState !== "open") return;
      const box = button.getBoundingClientRect();
      menu.style.setProperty("top", `${Math.round(box.bottom + 4)}px`);
      menu.style.setProperty("left", `${Math.round(Math.max(8, box.right - 160))}px`);
    });
    menu.addEventListener("toggle", (event) => {
      button.ariaExpanded = String(event.newState === "open");
      if (event.newState === "open") menu.querySelector(".role-menu-item")?.focus();
    });
    menu.addEventListener("keydown", (event) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      menu.hidePopover();
      button.focus();
    });
    return [button, menu];
  };

  const draw = () => {
    const row = data.tools.find((t) => t.name === tool);
    if (!row) {
      holder.replaceChildren(el("p", { className: "warn" }, "The marketplace has no plugin for this tool."));
      return;
    }
    const agents = Object.keys(data.agents).filter((a) => data.agents[a]?.found);
    const usable = agents.filter((a) => data.agents[a].market !== "other");
    head.replaceChildren(el("h2", {}, "Agent harness"), ...(agents.length > 1 ? setAll(row, usable) : []));
    const shown = agents.filter((a) => AGENTS.includes(a));
    const folded = agents.filter((a) => !AGENTS.includes(a));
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

export function projectTools(dir, { only, collect } = {}) {
  const holder = el("div", {}, el("p", { className: "muted" }, only ? "Reading plugins." : "Reading Claude and Codex."));
  const status = el("p", { className: "visually-hidden", role: "status" });

  const choice = (data, row, agent) => {
    const info = row[agent];
    const follow = info.added && info.every ? "on" : "off";
    let value = info.project === true ? "on" : info.project === false ? "off" : "follow";
    const select = el("select", { ariaLabel: `${row.name} in ${NAMES[agent]}` },
      el("option", { value: "follow", selected: value === "follow" }, `Follow: ${follow}`),
      el("option", { value: "on", selected: value === "on", disabled: !info.added && value !== "on" }, info.added ? "On" : "On (add it first)"),
      el("option", { value: "off", selected: value === "off" }, "Off"));
    select.dataset.focusKey = `${row.name}:${agent}`;
    if (agent === "codex" && !data.agents.codex.trusted) {
      for (const option of select.options) if (option.value !== "follow" && option.value !== value) option.disabled = true;
      select.title = "Trust this project in Codex first.";
    }
    select.onchange = async () => {
      const next = select.value;
      const body = { dir, agent, tool: row.name, what: "project", on: next === "follow" ? null : next === "on" };
      if (collect) {
        collect(row.name, next === value ? null : {
          label: `Plugin ${row.name}: ${next}`,
          save: async () => {
            await change(body);
            value = next;
          },
        });
        return;
      }
      select.disabled = true;
      status.textContent = `Setting ${row.name} in ${NAMES[agent]}.`;
      try {
        await change(body);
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
    const agents = Object.keys(data.agents).filter((a) => (!only || only === a) && data.agents[a]?.found && data.agents[a].project);
    const notes = [];
    let trust = null;
    if (agents.includes("codex")) {
      if (data.agents.codex.tracked) notes.push("The repo tracks .codex/config.toml. A Codex change here shows in git, and you decide whether to commit it.");
      if (!collect && !data.agents.codex.trusted) {
        notes.push("Codex reads the settings of a project only when you trust the project. Trust lets the project's Codex settings, hooks, and MCP servers run.");
        trust = el("button", { type: "button" }, "Trust this project in Codex");
        trust.onclick = async () => {
          if (!window.confirm("Trust this project in Codex? Codex then reads its .codex files and runs their hooks and MCP servers.")) return;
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
            el("span", { role: "rowheader" }, el("a", { href: `#/plugins/${encodeURIComponent(row.name)}` }, row.name)),
            ...agents.map((a) => {
              const node = el("span", { role: "cell", className: "mcp-cell" }, choice(data, row, a));
              node.dataset.agent = NAMES[a];
              return node;
            }))))
        : el("p", { className: "muted" }, agents.length ? "The stack has no tool plugins." : only ? "No project plugins available." : "Neither Claude nor Codex is on this computer."),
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
  load(Boolean(collect));
  if (collect) return [holder];
  return [
    el("h2", {}, "Tools"),
    el("p", { className: "muted" }, "Which tools the agents load in this project. Follow uses the setting of this computer, from the tool page under Plugins."),
    status,
    holder,
  ];
}
