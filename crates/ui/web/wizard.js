import { el, icon, keepFocus } from "./dom.js";
import { readUsage } from "./manage.js";
import { readPlugins } from "./toolswitch.js";
import { shelfSkills, costs, readSizes, tokenChip, subRolesOf } from "./modes.js";
import { MAX_DESCRIPTION, STEPS, fresh, nameCheck, nameStep } from "./wizardparts.js";
import { pluginsStep, previewStep, skillsStep } from "./wizardsteps.js";

let state = null;

export function wizardPanel(model, modes, refresh, parentPreset) {
  if (!state) state = fresh(parentPreset);
  if (parentPreset && parentPreset !== state.parent) {
    state = fresh(parentPreset);
  }
  const panel = el("div", { className: "split-detail wizard" });
  const roles = modes.filter((m) => !m.parent && m.name !== "core");
  const core = modes.find((m) => m.name === "core");
  const shelf = shelfSkills(model);
  const check = nameCheck(model, modes, shelf, () => state.parent);
  const parent = () => roles.find((m) => m.name === state.parent) ?? null;
  const templates = () => (state.parent ? subRolesOf(modes, state.parent) : roles);
  let sizes = {};
  const cost = () => costs(model, sizes);
  const chips = {};

  const items = (withPicks) => {
    const c = cost();
    const p = parent();
    const parts = {};
    if (p) {
      for (const t of p.tools) Object.assign(parts, c.tool(t));
      for (const s of p.skills) Object.assign(parts, c.skill(s));
    }
    if (!withPicks) return parts;
    Object.assign(parts, c.skill(state.name || "new-mode", state.description));
    for (const t of state.tools) Object.assign(parts, c.tool(t));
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
    if (n === 3) state.preview = null;
    draw();
    panel.querySelector(".wizard-title")?.focus();
  };

  const useTemplate = (name) => {
    state.template = name;
    const t = modes.find((m) => m.name === name);
    state.tools = new Set(t ? t.tools : []);
    state.skills = new Set(t ? t.skills.filter((s) => s !== t.name && shelf.some((x) => x.name === s)) : []);
    state.plugins = t && t.plugins.length ? new Set(t.plugins) : null;
  };

  const w = {
    model, modes, roles, core, shelf, check, parent, templates, cost, go, valid, useTemplate, refresh,
    outside: null, usage: null, draw,
    tokens: () => chip("preview-tokens"),
    reset: () => {
      state = null;
    },
    get state() {
      return state;
    },
  };

  function draw() {
    const step = [nameStep, pluginsStep, skillsStep, previewStep][state.step](w);
    const title = state.parent ? `New sub-role of ${state.parent}` : "New role";
    keepFocus(panel, () => panel.replaceChildren(
      el("div", { className: "mode-head" },
        el("div", { className: "mode-head-text" }, el("h2", { className: "wizard-title", tabIndex: -1 }, title)),
        state.step > 0 ? chip(STEPS[state.step].toLowerCase()) : null),
      journeyBar(STEPS, state, valid, go),
      el("section", { className: "wizard-step", ariaLabel: STEPS[state.step] }, step)));
  }

  readSizes().then((data) => {
    sizes = data ?? {};
    if (state && panel.isConnected) draw();
  });
  readPlugins("~").then((data) => {
    w.outside = data.outside ?? [];
    if (state && panel.isConnected && state.step === 1) draw();
  }).catch(() => {
    w.outside = [];
  });
  Promise.resolve(readUsage()).then((data) => {
    w.usage = data;
    if (state && panel.isConnected && state.step === 2) draw();
  }).catch(() => {});
  draw();
  return panel;
}

export function journeyBar(steps, state, valid, go) {
  return el("ol", { className: "journey-bar", ariaLabel: "Steps" }, ...steps.map((label, i) => {
    const done = i < state.step;
    const current = i === state.step;
    const reach = i <= state.reached && (i === 0 || valid());
    const parts = [
      el("span", { className: "journey-bar-dot", ariaHidden: "true" }, done ? icon("check") : el("span", {}, String(i + 1))),
      el("span", { className: "visually-hidden" }, `Step ${i + 1} of ${steps.length}, `),
      el("span", { className: "journey-bar-text" }, label),
      el("span", { className: "visually-hidden" }, current ? ", now" : done ? ", done" : ""),
    ];
    const className = `journey-bar-item${done ? " done" : ""}${current ? " current" : ""}`;
    return el("li", { ariaCurrent: current ? "step" : null }, reach && !current
      ? el("button", { type: "button", className, onclick: () => go(i) }, ...parts)
      : el("span", { className }, ...parts));
  }));
}
