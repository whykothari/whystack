import { el, icon, badge, getJson, postJson, toast, keepFocus, returnTo } from "./dom.js";
import { readUsage } from "./manage.js";
import { readPlugins } from "./toolswitch.js";
import { outsideServers } from "./edit.js";
import { shelfSkills, shelfServers, costs, costText, readSizes, tokenChip, lineDiff, subRolesOf, modeHref, showMade } from "./modes.js";

const STEPS = ["Name", "Tools", "Servers", "Skills", "Preview"];
const MAX_DESCRIPTION = 120;
const SUGGEST = 6;
const STOP = new Set(["the", "and", "for", "with", "that", "this", "from", "into", "your", "you", "are", "its", "role", "mode", "work", "what", "when", "how", "use", "uses", "who", "all", "can", "does", "each", "one"]);
const plural = (n, one) => `${n} ${n === 1 ? one : `${one}s`}`;
const firstSentence = (text) => (text ?? "").trim().split(/(?<=\.)\s/)[0];
const words = (text) => new Set((text ?? "").toLowerCase().split(/[^a-z0-9]+/).filter((w) => w.length > 2 && !STOP.has(w)));
const overlap = (a, text) => [...words(text)].filter((w) => a.has(w)).length;

let state = null;

function fresh(parent) {
  return {
    step: 0, reached: 0, name: "", description: "", parent: parent ?? "", template: "",
    tools: new Set(), plugins: null, mcp: new Set(), servers: [], skills: new Set(),
    toolQuery: "", skillQuery: "", preview: null,
  };
}

function marketNames(model) {
  try {
    return JSON.parse(model.text.get(".claude-plugin/marketplace.json") ?? "{}").plugins?.map((p) => p.name) ?? [];
  } catch {
    return [];
  }
}

function nameCheck(model, modes, shelf) {
  const taken = new Set(["none", ...modes.map((m) => m.name), ...marketNames(model), ...model.tools.map((t) => t.name)]);
  const skills = new Set(shelf.map((s) => s.name));
  const used = (v) => taken.has(v) || (!state.parent && skills.has(v));
  const problem = (v) => {
    if (!v) return "Type a name.";
    if (v.length > 64) return "Use 64 characters or fewer.";
    if (!/^[a-z0-9][a-z0-9-]*$/.test(v)) return "Use lowercase letters, digits, and dashes. Start with a letter or a digit.";
    if (taken.has(v)) return `${v} is taken.`;
    if (used(v)) return `skills-registry/ has a skill named ${v}. A role needs a new skill of its own name.`;
    return null;
  };
  return { problem };
}

function info(text) {
  const button = el("button", { type: "button", className: "icon-button info-button", ariaLabel: text }, icon("info"));
  return el("span", { className: "reason-tip" }, button, el("span", { className: "reason-tip-text", role: "tooltip" }, text));
}

function sw(label, on, onclick) {
  const node = el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: label, onclick });
  node.dataset.focusKey = `switch:${label}`;
  return node;
}

function lock(text) {
  return el("span", { className: "lock-tag" }, icon("lock"), text);
}

function pickRow(name, about, cost, control, extra = null) {
  return el("div", { className: "pick-row" },
    el("span", { className: "pick-text" }, el("span", { className: "pick-name" }, name), about ? el("span", { className: "muted small-text" }, about) : null, extra),
    cost ? el("span", { className: "pick-cost" }, cost) : null,
    control);
}

function group(title, note, rows) {
  if (!rows.length) return null;
  return el("section", { className: "pick-group" },
    el("h3", {}, title, note ? el("span", { className: "muted small-text" }, ` · ${note}`) : null),
    el("div", { className: "rows" }, ...rows));
}

function letter(name) {
  return el("span", { className: "server-icon letter", ariaHidden: "true" }, (name.match(/[a-z0-9]/i)?.[0] ?? "?").toUpperCase());
}

function serverIcon(server) {
  if (!server.icon) return letter(server.name);
  const img = el("img", { src: server.icon, alt: "", width: 24, height: 24 });
  const frame = el("span", { className: "server-icon", ariaHidden: "true" }, img);
  img.onerror = () => frame.replaceWith(letter(server.name));
  return frame;
}

function definitionOf(text) {
  const value = JSON.parse(text);
  const servers = value.mcpServers ?? value;
  if (servers.command || servers.url) return [[null, servers]];
  return Object.entries(servers).filter(([, d]) => d && typeof d === "object" && (d.command || d.url));
}

export function addServers(ctx) {
  const { name, taken, onAdd, shelf = [], inputs = false } = ctx;
  const picks = new Map();
  let side = shelf.length ? "stack" : "installed";
  let asking = false;
  let installed = null;
  let publicList = null;
  let publicError = null;
  let timer = null;
  let custom = null;
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close (Esc)" }, icon("close"));
  const sideButtons = el("div", { className: "pill-pair", role: "group", ariaLabel: "Where to look" });
  const search = el("input", { type: "search", className: "search", spellcheck: false, autocomplete: "off" });
  const menu = el("details", { className: "custom-menu" }, el("summary", { className: "button" }, "Custom", el("span", { ariaHidden: "true" }, " ⌄")),
    el("div", { className: "custom-menu-list" },
      ...[["url", "Server URL"], ["command", "Command"], ["json", "Paste JSON"]].map(([id, label]) => el("button", { type: "button", onclick: () => {
        custom = id;
        menu.open = false;
        draw();
        list.querySelector("input, textarea")?.focus();
      } }, label))));
  const list = el("div", { className: "modal-body server-pick-list" });
  const count = el("p", { className: "muted", role: "status" });
  const addButton = el("button", { type: "button", className: "primary" });
  const tools = el("div", { className: "server-modal-tools" }, sideButtons, search, menu);
  const cancel = el("button", { type: "button" });
  const dialog = el("dialog", { className: "app-modal server-modal", ariaLabel: `Add servers to ${name}` },
    el("header", { className: "modal-head" }, el("h2", {}, `Add servers to ${name}`), close),
    tools,
    list,
    el("footer", { className: "modal-foot" }, count, cancel, addButton));
  const inputRows = () => [
    el("p", { className: "muted" }, "Type the values that these servers need. A token goes to the macOS Keychain, and the stack file holds only ${NAME}."),
    ...[...picks.values()].filter((pick) => pick.inputs?.length).map((pick) => el("div", { className: "custom-form" },
      el("h3", {}, pick.title ?? pick.name),
      ...pick.inputs.map((input) => {
        const field = el("input", { type: input.secret ? "password" : "text", autocomplete: "off", spellcheck: false, value: pick.secrets?.[input.name] ?? "", placeholder: input.name, ariaLabel: `${input.name} for ${pick.name}` });
        field.dataset.focusKey = `input:${pick.name}:${input.name}`;
        field.oninput = () => {
          pick.secrets = { ...(pick.secrets ?? {}), [input.name]: field.value };
        };
        return el("label", {}, el("span", { className: "muted" }, input.name, input.secret ? " · goes to the Keychain" : ""), field);
      }))),
  ];
  const unique = (base) => {
    let n = base;
    for (let i = 2; taken(n) || [...picks.values()].some((p) => p.name === n); i++) n = `${base}-${i}`;
    return n;
  };
  const toggle = (key, make) => {
    if (picks.has(key)) picks.delete(key);
    else picks.set(key, make());
    draw();
  };
  const addRow = (key, server, sub, tags, make) => {
    const on = picks.has(key);
    const button = el("button", { type: "button", className: on ? "added" : "", ariaPressed: String(on), onclick: () => toggle(key, make) },
      ...(on ? [icon("check"), "Added"] : [icon("plus"), el("span", { className: "visually-hidden" }, `Add ${server.title ?? server.name}`)]));
    button.dataset.focusKey = `add:${key}`;
    return el("div", { className: "row server-pick" },
      serverIcon(server),
      el("span", { className: "pick-text" },
        el("span", { className: "pick-name" }, server.title ?? server.name, ...tags.map((t) => badge(t, t === "token" ? "warning" : "muted"))),
        sub ? el("span", { className: "muted small-text clamp" }, sub) : null),
      button);
  };
  const customForm = () => {
    const status = el("p", { className: "small-text warn", role: "status" });
    const nameInput = el("input", { type: "text", placeholder: "name", spellcheck: false, autocomplete: "off", ariaLabel: "Server name" });
    const fields = {
      url: el("input", { type: "url", placeholder: "https://example.com/mcp", ariaLabel: "Server URL", spellcheck: false }),
      command: el("input", { type: "text", placeholder: "npx -y some-mcp-server", ariaLabel: "Command", spellcheck: false }),
      json: el("textarea", { className: "code-edit", rows: 8, ariaLabel: "Server JSON", spellcheck: false, placeholder: '{ "mcpServers": { "name": { "command": "..." } } }' }),
    };
    const done = () => {
      try {
        let made = [];
        if (custom === "url") {
          const url = fields.url.value.trim();
          if (!/^https:\/\/\S+$/.test(url)) throw new Error("Type an https:// address.");
          made = [[nameInput.value.trim(), { type: "streamable-http", url }]];
        } else if (custom === "command") {
          const parts = fields.command.value.trim().split(/\s+/).filter(Boolean);
          if (!parts.length) throw new Error("Type a command.");
          made = [[nameInput.value.trim(), { type: "stdio", command: parts[0], args: parts.slice(1) }]];
        } else {
          made = definitionOf(fields.json.value).map(([n, d]) => [n ?? nameInput.value.trim(), d]);
          if (!made.length) throw new Error("The JSON has no server with a command or a url.");
        }
        for (const [raw, definition] of made) {
          const base = (raw || "").toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "");
          if (!base) throw new Error("Type a name for the server.");
          const key = `custom:${base}:${picks.size}`;
          picks.set(key, { name: unique(base), source: "custom", definition, inputs: [] });
        }
        custom = null;
        draw();
      } catch (error) {
        status.textContent = error instanceof SyntaxError ? "The JSON is not valid." : error.message;
      }
    };
    return el("div", { className: "custom-form" },
      el("h3", {}, { url: "Server URL", command: "Command", json: "Paste JSON" }[custom]),
      custom === "json" ? null : el("label", {}, el("span", { className: "muted" }, "Name"), nameInput),
      el("label", {}, el("span", { className: "muted" }, { url: "Address", command: "Command and arguments", json: "JSON" }[custom]), fields[custom]),
      custom === "json" ? el("p", { className: "meta" }, "Do not paste a token. Write ${NAME} in its place, and type the token on the Servers step.") : null,
      el("div", { className: "button-row" }, el("button", { type: "button", className: "primary", onclick: done }, "Select"), el("button", { type: "button", onclick: () => { custom = null; draw(); } }, "Back")),
      status);
  };
  const draw = () => keepFocus(dialog, () => {
    sideButtons.replaceChildren(...[
      shelf.length ? el("button", { type: "button", ariaPressed: String(side === "stack"), onclick: () => { side = "stack"; draw(); } }, `Stack · ${shelf.length}`) : null,
      el("button", { type: "button", ariaPressed: String(side === "installed"), onclick: () => { side = "installed"; draw(); } }, `Installed · ${installed?.length ?? "…"}`),
      el("button", { type: "button", ariaPressed: String(side === "public"), onclick: () => { side = "public"; draw(); if (!publicList) find(); } }, "Public"),
    ].filter(Boolean));
    search.placeholder = { stack: "Search the servers of the stack", installed: "Search installed servers", public: "Search the public MCP registry" }[side];
    search.ariaLabel = search.placeholder;
    tools.hidden = asking;
    cancel.textContent = asking ? "Back" : "Cancel";
    const q = search.value.trim().toLowerCase();
    let rows;
    if (asking) {
      rows = inputRows();
    } else if (custom) {
      rows = [customForm()];
    } else if (side === "stack") {
      const shown = shelf.filter((s) => !q || s.includes(q));
      rows = shown.length ? shown.map((s) => addRow(`stack:${s}`, { name: s }, "In mcp-registry/ of the stack", [], () => ({ name: s, source: "stack", inputs: [] })))
        : [el("p", { className: "muted" }, "No server of the stack matches.")];
    } else if (side === "installed") {
      const shown = (installed ?? []).filter((s) => !q || s.name.toLowerCase().includes(q));
      rows = installed === null ? [el("p", { className: "muted" }, "Reading the servers on this Mac.")]
        : shown.length ? shown.map((s) => addRow(`mac:${s.name}`, s, s.agents, [], () => ({ name: unique(s.name.toLowerCase().replace(/[^a-z0-9-]+/g, "-")), source: "mac", installed: true, from: s.name, inputs: [] })))
          : [el("p", { className: "muted" }, installed.length ? "No installed server matches." : "No server on this Mac is outside the stack.")];
    } else {
      rows = publicError ? [el("p", { className: "warn" }, publicError)]
        : publicList === null ? [el("p", { className: "muted" }, "Searching the public MCP registry.")]
          : publicList.length ? publicList.map((s) => addRow(`reg:${s.id}`, s, s.description, [s.inputs.some((i) => i.secret) ? "token" : null, s.remote ? "remote" : "local"].filter(Boolean),
            () => ({ name: unique(s.name), source: "registry", definition: s.definition, inputs: s.inputs, icon: s.icon, title: s.title })))
            : [el("p", { className: "muted" }, "No server in the registry matches.")];
    }
    list.replaceChildren(...rows);
    count.textContent = `${picks.size} selected`;
    addButton.textContent = asking ? `Add to ${name}` : `Add to ${name} (${picks.size})`;
    addButton.disabled = picks.size === 0;
  });
  const find = () => {
    publicError = null;
    const q = search.value.trim();
    getJson(`api/mcp/registry?q=${encodeURIComponent(q)}`).then((data) => {
      if (search.value.trim() !== q || side !== "public") return;
      publicList = data.servers ?? [];
      publicError = data.error && !publicList.length ? data.error : null;
      draw();
    }).catch((error) => {
      publicError = error.message;
      draw();
    });
  };
  search.oninput = () => {
    if (side === "public") {
      clearTimeout(timer);
      timer = setTimeout(find, 350);
    } else {
      draw();
    }
  };
  addButton.onclick = () => {
    if (inputs && !asking && [...picks.values()].some((pick) => pick.inputs?.length)) {
      asking = true;
      draw();
      list.querySelector("input")?.focus();
      return;
    }
    onAdd([...picks.values()]);
    dialog.close();
  };
  cancel.onclick = () => {
    if (!asking) return dialog.close();
    asking = false;
    draw();
  };
  close.onclick = () => dialog.close();
  const back = returnTo(document.activeElement);
  dialog.addEventListener("close", () => {
    clearTimeout(timer);
    dialog.remove();
    setTimeout(back);
  });
  let down = false;
  dialog.addEventListener("pointerdown", (event) => (down = event.target === dialog));
  dialog.addEventListener("click", (event) => {
    if (down && event.target === dialog) dialog.close();
    down = false;
  });
  getJson("api/mcp?dir=~").then((data) => {
    installed = outsideServers(data).filter((s) => !s.name.startsWith("plugin:") && !s.name.includes(" ")).map((s) => ({
      name: s.name, agents: ["claude", "codex"].filter((a) => s[a]).map((a) => (a === "claude" ? "Claude" : "Codex")).join(" · "),
    }));
    draw();
  }).catch(() => {
    installed = [];
    draw();
  });
  draw();
  document.body.append(dialog);
  dialog.showModal();
  search.focus();
}

export function wizardPanel(model, modes, refresh, parentPreset) {
  if (!state) state = fresh(parentPreset);
  if (parentPreset && parentPreset !== state.parent) {
    state = fresh(parentPreset);
  }
  const panel = el("div", { className: "split-detail wizard" });
  const roles = modes.filter((m) => !m.parent && m.name !== "core");
  const core = modes.find((m) => m.name === "core");
  const shelf = shelfSkills(model);
  const check = nameCheck(model, modes, shelf);
  const registry = shelfServers(model);
  const parent = () => roles.find((m) => m.name === state.parent) ?? null;
  const templates = () => (state.parent ? subRolesOf(modes, state.parent) : roles);
  let sizes = {};
  let usage = null;
  let outside = null;
  const cost = () => costs(model, sizes);
  const chips = {};

  const items = (withPicks) => {
    const c = cost();
    const p = parent();
    const parts = {};
    if (p) {
      for (const t of p.tools) Object.assign(parts, c.tool(t));
      for (const s of p.skills) Object.assign(parts, c.skill(s));
      for (const s of p.mcp) Object.assign(parts, c.server(s));
    }
    if (!withPicks) return parts;
    Object.assign(parts, c.skill(state.name || "new-mode", state.description));
    for (const t of state.tools) Object.assign(parts, c.tool(t));
    for (const s of state.mcp) Object.assign(parts, c.server(s));
    for (const s of state.servers) Object.assign(parts, c.server(s.name));
    for (const s of state.skills) Object.assign(parts, c.skill(s));
    return parts;
  };
  const chip = (id) => {
    chips[id] ??= tokenChip(id);
    chips[id].fill(items(false), items(true));
    return chips[id];
  };

  const valid = () => !check.problem(state.name) && state.description.trim() && state.description.length <= MAX_DESCRIPTION;
  const go = (n) => {
    state.step = n;
    state.reached = Math.max(state.reached, n);
    if (n === 4) state.preview = null;
    draw();
    panel.querySelector(".wizard-title")?.focus();
  };

  const useTemplate = (name) => {
    state.template = name;
    const t = modes.find((m) => m.name === name);
    state.tools = new Set(t ? t.tools : []);
    state.mcp = new Set(t ? t.mcp.filter((s) => registry.includes(s)) : []);
    state.skills = new Set(t ? t.skills.filter((s) => s !== t.name && shelf.some((x) => x.name === s)) : []);
    state.plugins = t && t.plugins.length ? new Set(t.plugins) : null;
  };

  function nameStep() {
    const name = el("input", { type: "text", value: state.name, placeholder: state.parent ? `${state.parent}-lead` : "sales", spellcheck: false, autocomplete: "off", required: true, ariaRequired: "true", id: "wizard-name" });
    name.setAttribute("aria-describedby", "wizard-name-check");
    name.oninput = () => {
      state.name = name.value.trim();
      drawCheck();
    };
    const checkLine = el("p", { className: "name-check", id: "wizard-name-check", role: "status" });
    const drawCheck = () => {
      const p = check.problem(state.name);
      name.ariaInvalid = state.name && p ? "true" : null;
      checkLine.className = `name-check field-hint${state.name && p ? " warn" : ""}`;
      checkLine.replaceChildren(...[
        el("span", {}, state.name && p ? p : "Lowercase letters, digits, and dashes."),
      ]);
      next.disabled = !valid();
    };
    const description = el("input", { type: "text", value: state.description, maxLength: MAX_DESCRIPTION, placeholder: "The kind of work, in one line", autocomplete: "off", id: "wizard-description" });
    description.required = true;
    description.setAttribute("aria-describedby", "wizard-description-count");
    const counter = el("span", { className: "field-count", id: "wizard-description-count" });
    description.oninput = () => {
      state.description = description.value;
      counter.textContent = `${description.value.length}/${MAX_DESCRIPTION}`;
      next.disabled = !valid();
    };
    counter.textContent = `${state.description.length}/${MAX_DESCRIPTION}`;
    const parentSelect = el("select", { id: "wizard-parent" },
      el("option", { value: "", selected: !state.parent }, "Select a parent role"),
      ...roles.map((r) => el("option", { value: r.name, selected: r.name === state.parent }, r.name)));
    parentSelect.onchange = () => {
      state.parent = parentSelect.value;
      useTemplate("");
      draw();
    };
    const templateSelect = el("select", { id: "wizard-template" },
      el("option", { value: "", selected: !state.template }, "Empty"),
      ...templates().map((m) => el("option", { value: m.name, selected: m.name === state.template }, m.name)));
    templateSelect.onchange = () => {
      useTemplate(templateSelect.value);
      draw();
    };
    const next = el("button", { type: "button", className: "primary", onclick: () => valid() && go(1) }, "Next");
    const field = (id, label, control, { optional = false, extra = [], hint = null } = {}) => el("div", { className: "form-field" },
      el("div", { className: "field-head" },
        el("label", { htmlFor: id }, label, optional ? el("span", { className: "field-optional" }, " (Optional)") : el("span", { className: "field-star", ariaHidden: "true" }, " *")), ...extra),
      control, hint);
    const node = el("div", { className: "form wizard-form" },
      field("wizard-name", "Name", name, { hint: checkLine, extra: [el("span", { className: "field-count", ariaHidden: "true" }, el("span", { className: "field-star" }, "* "), "Required")] }),
      field("wizard-description", "Description", description, { extra: [info("Shows in the roles list and the mode picker. Agents do not read it."), counter] }),
      field("wizard-parent", "Parent Role", parentSelect, { optional: true }),
      field("wizard-template", "Template", templateSelect, { optional: true }),
      el("div", { className: "journey-foot" }, next));
    drawCheck();
    return node;
  }

  function toolsStep() {
    const p = parent();
    const c = cost();
    const locked = new Set(p?.tools ?? []);
    const toggle = (name) => {
      if (state.tools.has(name)) state.tools.delete(name);
      else state.tools.add(name);
      draw();
    };
    const row = (tool, note = null) => pickRow(tool.name, firstSentence(tool.description), costText(c.tool(tool.name)),
      locked.has(tool.name) ? lock(`copied from ${p.name}`) : sw(tool.name, state.tools.has(tool.name), () => toggle(tool.name)),
      note ? el("span", { className: "pick-note small-text" }, note) : null);
    const q = state.toolQuery.trim().toLowerCase();
    const search = el("input", { type: "search", className: "search", placeholder: "Search all tools", ariaLabel: "Search all tools", value: state.toolQuery, spellcheck: false, dataset: { focusKey: "tool-search" } });
    search.oninput = () => {
      state.toolQuery = search.value;
      draw();
    };
    const on = model.tools.filter((t) => locked.has(t.name) || state.tools.has(t.name));
    const rest = model.tools.filter((t) => !on.includes(t));
    const own = words(`${state.name.replace(/-/g, " ")} ${state.description}`);
    const matched = rest.map((t) => [t, overlap(own, `${t.name.replace(/-/g, " ")} ${t.description}`)]).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]).map(([t]) => t);
    const used = (t) => roles.filter((r) => r.tools.includes(t.name)).length;
    const popular = rest.filter((t) => !matched.includes(t) && used(t) > 0).sort((a, b) => used(b) - used(a));
    const suggested = [...matched.slice(0, SUGGEST), ...popular.slice(0, Math.max(0, SUGGEST - matched.length))];
    const others = rest.filter((t) => !suggested.includes(t));
    const plugins = p ? p.plugins.map((id) => ({ id, claude: true })) : outside ?? [];
    const pluginOn = (id) => (p ? !state.plugins || state.plugins.has(id) : state.plugins?.has(id) ?? false);
    const flip = (id) => {
      const now = new Set(p ? state.plugins ?? p.plugins : state.plugins ?? []);
      if (now.has(id)) now.delete(id);
      else now.add(id);
      state.plugins = now.size || p ? now : null;
      draw();
    };
    const tags = (x) => [x.claude ? badge("Claude") : null, x.codex ? badge("Codex") : null].filter(Boolean);
    const pluginRow = (x) => pickRow(x.id, null, null, sw(x.id, pluginOn(x.id), () => flip(x.id)), el("span", { className: "inline-badges" }, ...tags(x)));
    const sorted = [...plugins].sort((a, b) => pluginOn(b.id) - pluginOn(a.id) || Boolean(b.claude && b.codex) - Boolean(a.claude && a.codex) || a.id.localeCompare(b.id));
    const first = sorted.filter((x, i) => pluginOn(x.id) || i < SUGGEST);
    const more = sorted.filter((x) => !first.includes(x));
    const pluginRows = first.map(pluginRow);
    return el("div", {},
      search,
      q ? group("Search", `${plural(model.tools.filter((t) => `${t.name} ${t.description}`.toLowerCase().includes(q)).length, "tool")}`,
        model.tools.filter((t) => `${t.name} ${t.description}`.toLowerCase().includes(q)).map((t) => row(t))) ?? el("p", { className: "muted" }, "No tool matches.")
        : el("div", {},
          group("On", null, on.map((t) => row(t))) ?? el("section", { className: "pick-group" }, el("h3", {}, "On"), el("p", { className: "muted small-text" }, "No tool is on yet.")),
          group("Suggested", null, [
            ...matched.slice(0, SUGGEST).map((t) => row(t, "based on name and description")),
            ...suggested.filter((t) => !matched.includes(t)).map((t) => row(t, `used in ${plural(used(t), "role")}`)),
          ]),
          others.length ? el("details", { className: "more" }, el("summary", {}, `Show all tools (${others.length} more)`), el("div", { className: "rows" }, ...others.map((t) => row(t)))) : null),
      el("section", { className: "pick-group" },
        el("h3", {}, p ? `Outside plugins of ${p.name}` : "Outside plugins on this Mac"),
        el("p", { className: "meta" }, p ? "The sub-role gets a copy of them. Turn off each one that it does not need." : "Plugins from other marketplaces. The mode turns them on in each project."),
        outside === null && !p ? el("p", { className: "muted small-text" }, "Reading Claude and Codex.")
          : pluginRows.length ? el("div", { className: "rows" }, ...pluginRows) : el("p", { className: "muted small-text" }, "None."),
        more.length ? el("details", { className: "more" }, el("summary", {}, `Show all outside plugins (${more.length} more)`), el("div", { className: "rows" }, ...more.map(pluginRow))) : null),
      el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(0) }, "Back"), el("button", { type: "button", className: "primary", onclick: () => go(2) }, "Next")));
  }

  function serversStep() {
    const p = parent();
    const c = cost();
    const lockedRows = [];
    const seen = new Set();
    const lockRow = (name, from) => {
      if (seen.has(name)) return;
      seen.add(name);
      lockedRows.push(pickRow(name, null, costText(c.server(name)), lock(from)));
    };
    for (const t of [...(p?.tools ?? []), ...state.tools]) for (const s of model.tools.find((x) => x.name === t)?.mcpServers ?? []) lockRow(s, `from tool ${t}`);
    for (const s of p?.mcp ?? []) lockRow(s, `copied from ${p.name}`);
    const toggle = (name) => {
      if (state.mcp.has(name)) state.mcp.delete(name);
      else state.mcp.add(name);
      draw();
    };
    const shelfRows = registry.filter((s) => !seen.has(s)).map((s) => pickRow(s, "only this role · in mcp-registry/", costText(c.server(s)), sw(s, state.mcp.has(s), () => toggle(s))));
    const newRows = state.servers.map((s) => {
      const fields = (s.inputs ?? []).map((input) => {
        const field = el("input", { type: input.secret ? "password" : "text", autocomplete: "off", spellcheck: false, value: s.secrets?.[input.name] ?? "", placeholder: input.name, ariaLabel: `${input.name} for ${s.name}` });
        field.dataset.focusKey = `input:${s.name}:${input.name}`;
        field.oninput = () => {
          s.secrets = { ...(s.secrets ?? {}), [input.name]: field.value };
        };
        return el("label", { className: "token-field" }, el("span", { className: "muted small-text" }, input.name, input.secret ? " · goes to the Keychain at Apply" : ""), field);
      });
      const remove = sw(s.name, true, () => {
        state.servers = state.servers.filter((x) => x !== s);
        draw();
      });
      return pickRow(s.name, `Only this role · ${s.source === "mac" ? "from this Mac" : s.source === "registry" ? "from the registry" : "custom"}`, costText(c.server(s.name)), remove,
        fields.length ? el("span", { className: "token-fields" }, ...fields) : null);
    });
    const taken = (n) => registry.includes(n) || state.servers.some((s) => s.name === n) || seen.has(n);
    const add = el("button", { type: "button", className: "quiet add-server" }, icon("plus"), "Add a server");
    add.onclick = () => addServers({
      name: state.name, taken,
      onAdd: (picked) => {
        state.servers.push(...picked);
        draw();
        toast(`${plural(picked.length, "server")} added`);
      },
    });
    const rows = [...lockedRows, ...newRows, ...shelfRows];
    return el("div", {},
      el("p", { className: "muted" }, "The MCP servers of this mode. Tools bring their own servers. Add others for this mode only."),
      rows.length ? el("div", { className: "rows server-list" }, ...rows) : el("p", { className: "muted small-text" }, "No server yet."),
      add,
      el("p", { className: "meta" }, "Nothing is written before Apply. A token goes to the macOS Keychain at Apply, and the stack file holds only ${NAME}."),
      el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(1) }, "Back"), el("button", { type: "button", className: "primary", onclick: () => go(3) }, "Next")));
  }

  function skillsStep() {
    const p = parent();
    const c = cost();
    const coreSkills = new Set(core?.skills ?? []);
    const from = new Set(p?.skills ?? []);
    const candidates = shelf.filter((s) => !coreSkills.has(s.name) && !from.has(s.name) && s.name !== state.name && !modes.some((m) => m.name === s.name));
    const toggle = (name) => {
      if (state.skills.has(name)) state.skills.delete(name);
      else state.skills.add(name);
      draw();
    };
    const row = (s) => pickRow(s.name, firstSentence(s.description), costText(c.skill(s.name)), sw(s.name, state.skills.has(s.name), () => toggle(s.name)));
    const q = state.skillQuery.trim().toLowerCase();
    const search = el("input", { type: "search", className: "search", placeholder: "Search all skills", ariaLabel: "Search all skills", value: state.skillQuery, spellcheck: false, dataset: { focusKey: "skill-search" } });
    search.oninput = () => {
      state.skillQuery = search.value;
      draw();
    };
    const on = candidates.filter((s) => state.skills.has(s.name));
    const rest = candidates.filter((s) => !state.skills.has(s.name));
    const own = words(`${state.name.replace(/-/g, " ")} ${state.description}`);
    const fits = rest.map((s) => [s, overlap(own, `${s.name.replace(/-/g, " ")} ${s.description}`)]).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]).map(([s]) => s);
    const loads = new Map((usage?.skills ?? []).map((s) => [s.name, s.total ?? 0]));
    const often = rest.filter((s) => !fits.includes(s) && (loads.get(s.name) ?? 0) > 0).sort((a, b) => loads.get(b.name) - loads.get(a.name));
    const shownFits = fits.slice(0, SUGGEST);
    const shownOften = often.slice(0, SUGGEST);
    const others = rest.filter((s) => !shownFits.includes(s) && !shownOften.includes(s));
    const folded = (label, names) => (names.length ? el("details", { className: "more" }, el("summary", {}, label),
      el("div", { className: "chips" }, ...names.map((n) => el("span", { className: "chip static" }, n)))) : null);
    return el("div", {},
      el("p", { className: "muted" }, `Pick skills from skills-registry/. The mode names each one in its config. ${state.name || "The mode"} gets a skill of its own name too.`),
      search,
      q ? group("Search", null, candidates.filter((s) => `${s.name} ${s.description}`.toLowerCase().includes(q)).map(row)) ?? el("p", { className: "muted" }, "No skill matches.")
        : el("div", {},
          group("On", null, on.map(row)),
          group(`Fits ${state.name || "this mode"}`, "based on name and description", shownFits.map(row)),
          group("You use often", usage ? "from your agent logs" : "reading the logs", shownOften.map(row)),
          others.length ? el("details", { className: "more" }, el("summary", {}, `Show more (${others.length})`), el("div", { className: "rows" }, ...others.map(row))) : null),
      folded(`${plural(coreSkills.size, "skill")} always on, from core`, [...coreSkills]),
      p ? folded(`${plural(from.size, "skill")} from ${p.name}`, [...from]) : null,
      el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(2) }, "Back"), el("button", { type: "button", className: "primary", onclick: () => go(4) }, "Next")));
  }

  const pluginList = () => {
    const p = parent();
    if (!p) return [...(state.plugins ?? [])];
    return p.plugins.filter((id) => !state.plugins || state.plugins.has(id));
  };
  const body = (dry) => ({
    dry,
    name: state.name,
    description: state.description.trim(),
    parent: state.parent,
    inherit: [...state.tools],
    plugins: pluginList(),
    mcp: [...state.mcp],
    skills: [...state.skills],
    servers: state.servers.map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: dry ? {} : s.secrets ?? {} })),
  });

  function previewStep() {
    const line = (n, label, text) => el("div", { className: "preview-line" },
      el("span", { className: "preview-label" }, label), el("span", { className: "preview-text" }, text),
      el("button", { type: "button", className: "link-button", onclick: () => go(n) }, "Edit", el("span", { className: "visually-hidden" }, ` ${label}`)));
    const list = (names, none = "none") => (names.length ? names.join(", ") : none);
    const holder = el("div", { className: "preview-files" }, el("p", { className: "muted", role: "status" }, "Reading what Apply writes."));
    const status = el("p", { className: "small-text", role: "status" });
    const apply = el("button", { type: "button", className: "primary" }, "Apply");
    const missing = state.servers.flatMap((s) => (s.inputs ?? []).filter((i) => i.secret && !s.secrets?.[i.name]).map((i) => `${s.name} ${i.name}`));
    const drawFiles = (files) => {
      holder.replaceChildren(
        el("p", { className: "muted small-text" }, `${plural(files.length, "file")} that Apply writes · ${files.filter((f) => f.new).length} new`),
        el("div", { className: "preview-diffs" }, ...files.map((f) => el("details", { className: "diff-file" },
          el("summary", {}, icon("chevron"), el("span", { className: "diff-path" }, f.path), el("span", { className: "diff-count muted" }, f.new ? "new" : "changed")),
          el("div", { className: "diff" }, ...lineDiff(f.before, f.after).map((l) => (l.kind === "hunk"
            ? el("div", { className: "diff-row diff-hunk" }, el("span", { className: "diff-hunk-text" }, l.text))
            : el("div", { className: `diff-row${l.kind === "same" ? "" : ` diff-${l.kind}`}` },
              el("span", { className: "diff-sign" }, l.kind === "add" ? "+" : l.kind === "del" ? "−" : " "),
              el("span", { className: "diff-text" }, l.text)))))))));
    };
    if (state.preview?.files) drawFiles(state.preview.files);
    else if (state.preview?.error) holder.replaceChildren(el("p", { className: "warn" }, state.preview.error));
    else {
      postJson("api/stack/mode", body(true)).then((data) => {
        state.preview = { files: data.files };
        if (state.step === 4) drawFiles(data.files);
      }).catch((error) => {
        state.preview = { error: error.message };
        if (state.step === 4) {
          holder.replaceChildren(el("p", { className: "warn" }, error.message));
          apply.disabled = true;
        }
      });
    }
    apply.disabled = Boolean(state.preview?.error);
    apply.onclick = async () => {
      if (apply.ariaDisabled === "true") return;
      apply.ariaDisabled = "true";
      status.className = "small-text muted";
      status.textContent = "Writing the files, then running whystack.";
      try {
        const result = await postJson("api/stack/mode", body(false));
        const name = state.name;
        state = null;
        showMade(name);
        await refresh(`Made ${name}.${result.warnings?.length ? ` ${result.warnings.join(" ")}` : ""}`);
        location.hash = modeHref(name);
      } catch (error) {
        status.className = "small-text warn";
        status.textContent = error.message;
        apply.ariaDisabled = null;
      }
    };
    const p = parent();
    return el("div", {},
      el("div", { className: "preview-lines" },
        line(0, "Name", `${state.name} · ${p ? `sub-role of ${p.name}` : "role"}${state.template ? ` · from ${state.template}` : ""} · ${state.description.trim()}`),
        line(1, "Tools", `${list([...state.tools])}${pluginList().length ? ` · plugins: ${pluginList().join(", ")}` : ""}`),
        line(2, "Servers", list([...state.mcp, ...state.servers.map((s) => s.name)])),
        line(3, "Skills", list([state.name, ...state.skills]))),
      missing.length ? el("p", { className: "small-text warn" }, `No token typed for ${missing.join(", ")}. The server cannot sign in until you add it.`) : null,
      el("h3", {}, "Full diff"),
      holder,
      el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(3) }, "Back"), apply),
      status);
  }

  function bar() {
    return el("ol", { className: "journey-bar five", ariaLabel: "Steps" }, ...STEPS.map((label, i) => {
      const done = i < state.step;
      const current = i === state.step;
      const reach = i <= state.reached && (i === 0 || valid());
      const parts = [
        el("span", { className: "journey-bar-dot", ariaHidden: "true" }, done ? icon("check") : el("span", {}, String(i + 1))),
        el("span", { className: "visually-hidden" }, `Step ${i + 1} of ${STEPS.length}, `),
        el("span", { className: "journey-bar-text" }, label),
        el("span", { className: "visually-hidden" }, current ? ", now" : done ? ", done" : ""),
      ];
      const className = `journey-bar-item${done ? " done" : ""}${current ? " current" : ""}`;
      return el("li", { ariaCurrent: current ? "step" : null }, reach && !current
        ? el("button", { type: "button", className, onclick: () => go(i) }, ...parts)
        : el("span", { className }, ...parts));
    }));
  }

  function draw() {
    const step = [nameStep, toolsStep, serversStep, skillsStep, previewStep][state.step]();
    const title = state.parent ? `New sub-role of ${state.parent}` : "New role";
    keepFocus(panel, () => panel.replaceChildren(
      el("div", { className: "mode-head" },
        el("div", { className: "mode-head-text" }, el("h2", { className: "wizard-title", tabIndex: -1 }, title)),
        state.step > 0 && state.step < 4 ? chip(STEPS[state.step].toLowerCase()) : null),
      bar(),
      el("section", { className: "wizard-step", ariaLabel: STEPS[state.step] }, step)));
  }

  readSizes().then((data) => {
    sizes = data ?? {};
    if (state && panel.isConnected) draw();
  });
  readPlugins("~").then((data) => {
    outside = data.outside ?? [];
    if (state && panel.isConnected && state.step === 1) draw();
  }).catch(() => {
    outside = [];
  });
  Promise.resolve(readUsage()).then((data) => {
    usage = data;
    if (state && panel.isConnected && state.step === 3) draw();
  }).catch(() => {});
  draw();
  return panel;
}
