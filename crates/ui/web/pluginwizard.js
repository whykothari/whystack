import { el, icon, keepFocus, postJson } from "./dom.js";
import { readUsage } from "./manage.js";
import { shelfSkills, costs, readSizes, modesOf } from "./modes.js";
import { addServers } from "./serveradd.js";
import { journeyBar } from "./wizard.js";
import { MAX_DESCRIPTION, nameCheck, nameStep, pickRow, plural, sw } from "./wizardparts.js";
import { drawDiffs, skillsStep } from "./wizardsteps.js";

const STEPS = ["Name", "MCP servers", "Skills", "Preview"];
let state = null;

const fresh = () => ({ step: 0, reached: 0, name: "", description: "", servers: [], copied: new Map(), skills: new Set(), skillQuery: "", serverQuery: "", preview: null });

function stackServers(model) {
  return model.tools.flatMap((tool) => {
    try {
      return Object.entries(JSON.parse(model.text.get(`plugin-registry/${tool.name}/mcp.json`) ?? "{}")?.mcpServers ?? {})
        .map(([name, definition]) => ({ name, tool: tool.name, definition }));
    } catch {
      return [];
    }
  });
}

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
    const fields = (s.inputs ?? []).map((input) => {
      const field = el("input", { type: input.secret ? "password" : "text", autocomplete: "off", spellcheck: false, value: s.secrets?.[input.name] ?? "", placeholder: input.name, ariaLabel: `${input.name} for ${s.name}` });
      field.dataset.focusKey = `input:${s.name}:${input.name}`;
      field.oninput = () => {
        s.secrets = { ...(s.secrets ?? {}), [input.name]: field.value };
      };
      return el("label", { className: "token-field" }, el("span", { className: "muted small-text" }, input.name, input.secret ? " · goes to the Keychain" : ""), field);
    });
    const remove = sw(s.name, true, () => {
      state.servers = state.servers.filter((x) => x !== s);
      changed();
    });
    return pickRow(s.name, s.source === "mac" ? "From this Mac" : s.source === "registry" ? "From the registry" : "Custom", null, remove,
      fields.length ? el("span", { className: "token-fields" }, ...fields) : null);
  });
  const taken = (n) => state.copied.has(n) || state.servers.some((s) => s.name === n);
  const add = el("button", { type: "button", className: "quiet add-server" }, icon("plus"), "Add a new MCP server");
  add.onclick = () => addServers({ name: state.name, inputs: true, taken, onAdd: (list) => {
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
  const { refresh, go } = w;
  const line = (n, label, text) => el("div", { className: "preview-line" },
    el("span", { className: "preview-label" }, label), el("span", { className: "preview-text" }, text),
    el("button", { type: "button", className: "link-button", onclick: () => go(n) }, "Edit", el("span", { className: "visually-hidden" }, ` ${label}`)));
  const list = (names) => (names.length ? names.join(", ") : "none");
  const holder = el("div", { className: "preview-files" }, el("p", { className: "muted", role: "status" }, "Reading what Make the plugin writes."));
  const sums = el("span", { className: "diff-sums" });
  const status = el("p", { className: "small-text", role: "status" });
  const make = el("button", { type: "button", className: "primary" }, "Make the plugin");
  const missing = state.servers.flatMap((s) => (s.inputs ?? []).filter((i) => i.secret && !s.secrets?.[i.name]).map((i) => `${s.name} ${i.name}`));
  const fail = (message) => {
    holder.replaceChildren(el("p", { className: "warn" }, message));
    make.disabled = true;
  };
  if (state.preview?.files) drawDiffs(holder, sums, state.preview.files, "Make the plugin");
  else if (state.preview?.error) fail(state.preview.error);
  else {
    postJson("api/stack/plugin", body(true)).then((data) => {
      state.preview = { files: data.files };
      if (state.step === 3) drawDiffs(holder, sums, data.files, "Make the plugin");
    }).catch((error) => {
      state.preview = { error: error.message };
      if (state.step === 3) fail(error.message);
    });
  }
  make.onclick = async () => {
    if (make.ariaDisabled === "true") return;
    make.ariaDisabled = "true";
    status.className = "small-text muted";
    status.textContent = "Writing the files.";
    try {
      const result = await postJson("api/stack/plugin", body(false));
      const name = state.name;
      state = null;
      location.hash = `#/plugins/${encodeURIComponent(name)}`;
      await refresh([`Made ${name}. Add it to a role, then run whystack link.`, ...(result.warnings ?? [])].join(" "));
    } catch (error) {
      status.className = "small-text warn";
      status.textContent = error.message;
      make.ariaDisabled = null;
    }
  };
  return el("div", {},
    el("div", { className: "preview-lines" },
      line(0, "Name", `${state.name} · tool · ${state.description.trim()}`),
      line(1, "MCP servers", list([...state.copied.keys(), ...state.servers.map((s) => s.name)])),
      line(2, "Skills", list([state.name, ...state.skills]))),
    missing.length ? el("p", { className: "small-text warn" }, `No token typed for ${missing.join(", ")}. The server cannot sign in until you add it.`) : null,
    el("div", { className: "preview-head" }, el("h3", {}, "Full diff"), sums),
    holder,
    el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(2) }, "Back"), make),
    status);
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
    w.skillNote = `Pick skills from skill-registry/. ${state.name || "The plugin"} gets a copy of each one, and a skill of its own name.`;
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
