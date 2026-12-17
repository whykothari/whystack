import { el, icon, badge } from "./dom.js";
import { costText } from "./modes.js";

export const STEPS = ["Name", "Plugins", "Skills", "Preview"];
export const MAX_DESCRIPTION = 120;
export const SUGGEST = 6;
const STOP = new Set(["the", "and", "for", "with", "that", "this", "from", "into", "your", "you", "are", "its", "role", "mode", "work", "what", "when", "how", "use", "uses", "who", "all", "can", "does", "each", "one"]);
export const plural = (n, one) => `${n} ${n === 1 ? one : `${one}s`}`;
export const firstSentence = (text) => (text ?? "").trim().split(/(?<=\.)\s/)[0];
export const words = (text) => new Set((text ?? "").toLowerCase().split(/[^a-z0-9]+/).filter((w) => w.length > 2 && !STOP.has(w)));
export const overlap = (a, text) => [...words(text)].filter((w) => a.has(w)).length;

export function fresh(parent) {
  return {
    step: 0, reached: 0, name: "", description: "", parent: parent ?? "", template: "",
    tools: new Set(), plugins: null, servers: [], skills: new Set(),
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

export const takenNames = (model, modes) => new Set(["none", ...modes.map((m) => m.name), ...marketNames(model), ...model.tools.map((t) => t.name)]);

export function nameCheck(model, modes, shelf, parentOf) {
  const taken = takenNames(model, modes);
  const skills = new Set(shelf.map((s) => s.name));
  const used = (v) => taken.has(v) || (!parentOf() && skills.has(v));
  const problem = (v) => {
    if (!v) return "Type a name.";
    if (v.length > 64) return "Use 64 characters or fewer.";
    if (!/^[a-z0-9][a-z0-9-]*$/.test(v)) return "Use lowercase letters, digits, and dashes. Start with a letter or a digit.";
    if (taken.has(v)) return `${v} is taken.`;
    if (used(v)) return `skill-registry/ has a skill named ${v}. A role needs a new skill of its own name.`;
    return null;
  };
  return { problem };
}

export function info(text) {
  const button = el("button", { type: "button", className: "icon-button info-button", ariaLabel: text }, icon("info"));
  return el("span", { className: "reason-tip" }, button, el("span", { className: "reason-tip-text", role: "tooltip" }, text));
}

export function sw(label, on, onclick) {
  const node = el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: label, onclick });
  node.dataset.focusKey = `switch:${label}`;
  return node;
}

export function lock(text) {
  return el("span", { className: "lock-tag" }, icon("lock"), text);
}

export function pickRow(name, about, cost, control, extra = null) {
  return el("div", { className: "pick-row" },
    el("span", { className: "pick-text" }, el("span", { className: "pick-name" }, name), about ? el("span", { className: "muted small-text" }, about) : null, extra),
    cost ? el("span", { className: "pick-cost" }, cost) : null,
    control);
}

export function group(title, note, rows) {
  if (!rows.length) return null;
  return el("section", { className: "pick-group" },
    el("h3", {}, title, note ? el("span", { className: "muted small-text" }, ` · ${note}`) : null),
    el("div", { className: "rows" }, ...rows));
}

export function nameStep(w) {
  const { state, check, valid, roles, templates, useTemplate, draw, go } = w;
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

export function toolsStep(w, servers) {
  const { state, model, roles, outside, parent, cost, draw, go } = w;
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
  const search = el("input", { type: "search", className: "search", placeholder: "Search all plugins", ariaLabel: "Search all plugins", value: state.toolQuery, spellcheck: false, dataset: { focusKey: "tool-search" } });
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
    q ? group("Search", `${plural(model.tools.filter((t) => `${t.name} ${t.description}`.toLowerCase().includes(q)).length, "plugin")}`,
      model.tools.filter((t) => `${t.name} ${t.description}`.toLowerCase().includes(q)).map((t) => row(t))) ?? el("p", { className: "muted" }, "No plugin matches.")
      : el("div", {},
        group("On", null, on.map((t) => row(t))) ?? el("section", { className: "pick-group" }, el("h3", {}, "On"), el("p", { className: "muted small-text" }, "No plugin is on yet.")),
        group("Suggested", null, [
          ...matched.slice(0, SUGGEST).map((t) => row(t, "based on name and description")),
          ...suggested.filter((t) => !matched.includes(t)).map((t) => row(t, `used in ${plural(used(t), "role")}`)),
        ]),
        others.length ? el("details", { className: "more" }, el("summary", {}, `Show all plugins (${others.length} more)`), el("div", { className: "rows" }, ...others.map((t) => row(t)))) : null),
    servers,
    el("section", { className: "pick-group" },
      el("h3", {}, p ? `Outside plugins of ${p.name}` : "Outside plugins on this Mac"),
      el("p", { className: "meta" }, p ? "The sub-role gets a copy of them. Turn off each one that it does not need." : "Plugins from other marketplaces. The mode turns them on in each project."),
      outside === null && !p ? el("p", { className: "muted small-text" }, "Reading Claude and Codex.")
        : pluginRows.length ? el("div", { className: "rows" }, ...pluginRows) : el("p", { className: "muted small-text" }, "None."),
      more.length ? el("details", { className: "more" }, el("summary", {}, `Show all outside plugins (${more.length} more)`), el("div", { className: "rows" }, ...more.map(pluginRow))) : null),
    el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(0) }, "Back"), el("button", { type: "button", className: "primary", onclick: () => go(2) }, "Next")));
}
