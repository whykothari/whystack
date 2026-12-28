import { el, icon, keepFocus, plural } from "./dom.js";
import { readUsage } from "./usage.js";
import { toolServers } from "./model.js";
import { shelfSkills, costs, readSizes, modesOf } from "./modes.js";
import { addServers } from "./serveradd.js";
import { journeyBar } from "./wizard.js";
import { MAX_DESCRIPTION, nameCheck, nameStep, pickRow, sw } from "./wizardparts.js";
import { previewFrame, skillsStep, tokenFields } from "./wizardsteps.js";

const STEPS = ["Name", "MCP servers", "Skills", "Preview"];
let state = null;

const fresh = () => ({ step: 0, reached: 0, name: "", description: "", servers: [], copied: new Map(), skills: new Set(), skillQuery: "", serverQuery: "", preview: null });

const stackServers = (model) => model.tools.flatMap((tool) => toolServers(tool).map(([name, definition]) => ({ name, tool: tool.name, definition })));

function serversStep(w) {
  const { state, model, draw, go } = w;
  const changed = () => {
    state.preview = null;
    draw();
  };
  const q = state.serverQuery.trim().toLowerCase();
  const search = el("input", { type: "search", className: "search", placeholder: "Search the servers of your tools", ariaLabel: "Search the servers of your tools", value: state.serverQuery, spellcheck: false, dataset: { focusKey: "server-search" } });
  search.oninput = () => {
    state.serverQuery = search.value;
    draw();
  };
  const on = (s) => state.copied.get(s.name)?.tool === s.tool;
  const row = (s) => pickRow(s.name, `In the tool ${s.tool}`, null, sw(`${s.name} from ${s.tool}`, on(s), () => {
    if (on(s)) state.copied.delete(s.name);
    else state.copied.set(s.name, s);
    changed();
  }));
  const all = stackServers(model).filter((s) => !q || `${s.name} ${s.tool}`.toLowerCase().includes(q));
  const picked = all.filter(on);
  const rest = all.filter((s) => !on(s));
  const newRows = state.servers.map((s) => {
    const remove = sw(s.name, true, () => {
      state.servers = state.servers.filter((x) => x !== s);
      changed();
    });
    return pickRow(s.name, s.source === "mac" ? "From this Mac" : s.source === "registry" ? "From the registry" : "Custom", null, remove,
      tokenFields(s, " · goes to the Keychain"));
  });
  const taken = (n) => state.copied.has(n) || state.servers.some((s) => s.name === n);
  const add = el("button", { type: "button", className: "quiet add-server" }, icon("plus"), "Add a new MCP server");
  add.onclick = () => addServers({ name: state.name, taken, onAdd: (list) => {
    state.servers.push(...list);
    changed();
  } });
  return el("div", {},
    el("p", { className: "muted" }, `Every server that you pick goes into the mcp.json of ${state.name || "the plugin"}. You can skip this step.`),
    el("section", { className: "pick-group" },
      el("div", { className: "step-head" }, el("h3", {}, "New MCP servers"), add),
      newRows.length ? el("div", { className: "rows server-list" }, ...newRows) : el("p", { className: "muted small-text" }, "None.")),
    el("section", { className: "pick-group" },
      el("h3", {}, "From your other tools", el("span", { className: "muted small-text" }, " · copies the server")),
      search,
      picked.length ? el("div", { className: "rows" }, ...picked.map(row)) : null,
      rest.length ? el("details", { className: "more", open: Boolean(q) }, el("summary", {}, `Show ${plural(rest.length, "server")}`), el("div", { className: "rows" }, ...rest.map(row)))
        : el("p", { className: "muted small-text" }, q ? "No server matches." : "No other server.")),
    el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(0) }, "Back"), el("button", { type: "button", className: "primary", onclick: () => go(2) }, "Next")));
}

function body(dry) {
  return {
    dry,
    name: state.name,
    description: state.description.trim(),
    skills: [...state.skills],
    servers: [
      ...[...state.copied.values()].map((s) => ({ name: s.name, definition: s.definition })),
      ...state.servers.map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: dry ? {} : s.secrets ?? {} })),
    ],
  };
}

function previewStep(w) {
  return previewFrame(w, {
    url: "api/stack/plugin",
    body,
    button: "Make the plugin",
    writing: "Writing the files.",
    lines: (line, list) => [
      line(0, "Name", `${state.name} · tool · ${state.description.trim()}`),
      line(1, "MCP servers", list([...state.copied.keys(), ...state.servers.map((s) => s.name)])),
      line(2, "Skills", list([state.name, ...state.skills])),
    ],
    done: async (result) => {
      const { name } = state;
      state = null;
      location.hash = `#/plugins/${encodeURIComponent(name)}`;
      await w.refresh([`Made ${name}. Add it to a role, then run whystack link.`, ...(result.warnings ?? [])].join(" "));
    },
  });
}

export function pluginWizard(model, refresh) {
  state ??= fresh();
  const panel = el("div", { className: "split-detail wizard" });
  const modes = modesOf(model);
  const shelf = shelfSkills(model);
  const check = nameCheck(model, modes, shelf, () => "plugin");
  let sizes = {};
  const valid = () => !check.problem(state.name) && state.description.trim() && state.description.length <= MAX_DESCRIPTION;
  const go = (n) => {
    state.step = n;
    state.reached = Math.max(state.reached, n);
    if (n === 3) state.preview = null;
    draw();
    panel.querySelector(".wizard-title")?.focus();
  };
  const w = {
    model, modes, shelf, check, valid, go, refresh, draw, plain: true, core: null, usage: null,
    parent: () => null,
    cost: () => costs(model, sizes),
    get state() {
      return state;
    },
  };
  function draw() {
    w.skillNote = `Pick skills from skills/. ${state.name || "The plugin"} gets a copy of each one, and a skill of its own name.`;
    const step = [nameStep, serversStep, skillsStep, previewStep][state.step](w);
    keepFocus(panel, () => panel.replaceChildren(
      el("div", { className: "mode-head" }, el("div", { className: "mode-head-text" }, el("h2", { className: "wizard-title", tabIndex: -1 }, "New plugin"))),
      journeyBar(STEPS, state, valid, go),
      el("section", { className: "wizard-step", ariaLabel: STEPS[state.step] }, step)));
  }
  readSizes().then((data) => {
    sizes = data ?? {};
    if (state?.step === 2 && panel.isConnected) draw();
  });
  Promise.resolve(readUsage()).then((data) => {
    w.usage = data;
    if (state?.step === 2 && panel.isConnected) draw();
  }).catch(() => {});
  draw();
  return panel;
}
