import { el, icon, badge, getJson, postJson } from "./dom.js";
import { offLists } from "./model.js";
import { editor, ownerSkills, refreshBar, staleRoles, applyBar, whileBusy, message, say } from "./edit.js";
import { openPickMode } from "./pickmode.js";
import { projectHref } from "./projects.js";
import { modesOf, subRolesOf, modeHref, takeMade } from "./modes.js";
import { wizardPanel } from "./wizard.js";

const TABS = [["skills", "Skills"], ["tools", "Tools"], ["projects", "Projects"], ["files", "Files"]];
const plural = (n, one) => `${n} ${n === 1 ? one : `${one}s`}`;
const firstSentence = (text) => (text ?? "").trim().split(/(?<=\.)\s/)[0];

let projects = null;
const readProjects = () => (projects ??= getJson("api/projects").catch((error) => {
  projects = null;
  throw error;
}));
addEventListener("hashchange", () => {
  if (!location.hash.startsWith("#/roles")) projects = null;
});

function useOnProject(model, mode) {
  return el("button", { type: "button", className: "primary", onclick: () => openPickMode(model, null, null, mode.name) }, icon("use"), "Use on a project");
}

function counts(mode) {
  return [
    plural(mode.skills.length, "skill"),
    mode.tools.length ? plural(mode.tools.length, "tool") : null,
    mode.mcp.length ? plural(mode.mcp.length, "server") : null,
    mode.plugins.length ? plural(mode.plugins.length, "outside plugin") : null,
  ].filter(Boolean).join(" · ");
}

function listPage(model, modes) {
  const core = modes.find((m) => m.name === "core");
  const roles = modes.filter((m) => !m.parent && m.name !== "core");
  const marks = new Map();
  const cards = roles.map((mode) => {
    const subs = subRolesOf(modes, mode.name);
    const used = el("span", { className: "muted small-text" });
    const stale = el("span");
    marks.set(mode.name, { used, stale, subs });
    return el("div", { className: "mode-card" },
      el("div", { className: "mode-card-head" },
        el("a", { className: "mode-card-name", href: modeHref(mode.name) }, mode.name),
        stale,
        el("span", { className: "muted small-text mode-card-counts" }, counts(mode))),
      el("p", { className: "muted" }, mode.description || "No description."),
      el("div", { className: "mode-card-foot" },
        el("div", { className: "chips" },
          ...subs.map((s) => el("a", { className: "chip", href: modeHref(s.name) }, s.name)),
          el("a", { className: "chip chip-more", href: `#/roles/new/${encodeURIComponent(mode.name)}` }, icon("plus"), "Sub-role")),
        used));
  });
  readProjects().then((data) => {
    for (const [name, { used, subs }] of marks) {
      const names = [name, ...subs.map((s) => s.name)];
      const n = (data.projects ?? []).filter((p) => names.includes(p.role)).length;
      used.textContent = n ? `Used in ${plural(n, "project")}` : "Not used yet";
    }
  }).catch(() => {});
  if (model.shelf) {
    staleRoles().then((list) => {
      for (const [name, { stale }] of marks) if (list.includes(name)) stale.replaceWith(badge("needs Refresh", "warning"));
    });
  }
  return [
    el("div", { className: "page-head" },
      el("h1", {}, "Roles"),
      el("a", { className: "button primary", href: "#/roles/new" }, icon("plus"), "New mode")),
    el("p", { className: "muted" }, "A mode is a role or a sub-role. Pick one for a project, and its agents get its skills, tools, and MCP servers. Click a mode to change it."),
    core ? el("a", { className: "core-strip", href: modeHref("core") },
      el("strong", {}, "core"),
      el("span", { className: "muted" }, "Every mode gets it."),
      el("span", { className: "muted small-text" }, plural(core.skills.length, "skill")),
      el("span", { className: "core-strip-go", ariaHidden: "true" }, "›")) : null,
    el("div", { className: "mode-list" }, ...cards),
    roles.length ? null : el("p", { className: "muted" }, "The stack has no role yet. Click New mode to make the first one."),
  ];
}

function rail(modes, selected) {
  const row = (mode) => el("a", {
    className: `row${mode.parent ? " sub" : ""}${mode.name === selected ? " active" : ""}`,
    href: modeHref(mode.name),
    ariaCurrent: mode.name === selected ? "page" : null,
  }, el("span", {}, mode.name), mode.name === "core" ? badge("base") : null);
  return el("nav", { className: "rows split-list mode-rail", ariaLabel: "Modes" },
    ...modes.map(row),
    el("a", { className: `row new-row${selected === "new" ? " active" : ""}`, href: "#/roles/new", ariaCurrent: selected === "new" ? "page" : null },
      el("span", {}, icon("plus"), "New mode")));
}

function skillsTab(model, modes, mode, refresh) {
  const owner = `roles/${mode.role.name}`;
  const listed = mode.skills.map((name) => mode.role.skills.find((s) => s.name === name)
    ?? { name, folder: "", description: "Not in skills-registry/ yet.", claude: "call", codex: "call", kind: "task", files: [] });
  const parent = mode.parent ? modes.find((m) => m.name === mode.parent) : null;
  const core = modes.find((m) => m.name === "core");
  const folded = (label, names) => (names.length ? el("details", { className: "more" }, el("summary", {}, label),
    el("div", { className: "chips" }, ...names.map((n) => el("span", { className: "chip static" }, n)))) : null);
  return [
    listed.length ? ownerSkills(listed.map((s) => ({ ...s, owner, ownerName: mode.role.name })), offLists(model)) : [el("p", { className: "muted" }, "This mode lists no skill.")],
    parent ? folded(`${plural(parent.skills.length, "skill")} from ${parent.name}`, parent.skills) : null,
    mode.name === "core" ? null : folded(`${plural(core?.skills.length ?? 0, "skill")} always on, from core`, core?.skills ?? []),
    mode.parent ? null : el("div", { className: "button-row" }, el("a", { className: "button", href: `#/skills/new/${owner}` }, icon("plus"), "New skill in this mode")),
    model.shelf && mode.name !== "core" && !mode.parent ? el("div", { className: "refresh-box" }, ...refreshBar(mode.role, refresh)) : null,
  ].flat();
}

function toolTile(tool, { on, locked, onToggle }) {
  const about = firstSentence(tool.description);
  const control = locked
    ? el("span", { className: "lock-tag", title: `On in ${locked}` }, icon("lock"), `from ${locked}`)
    : el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: tool.name, onclick: onToggle });
  return el("div", { className: `tool-tile${on || locked ? " on" : ""}` },
    el("span", { className: "tool-tile-text" }, el("span", { className: "tool-tile-name" }, tool.name), about ? el("span", { className: "muted small-text" }, about) : null),
    control);
}

function toolsTab(model, modes, mode, refresh) {
  if (!model.tools.length) return [el("p", { className: "muted" }, "The stack has no tools.")];
  const parent = mode.parent ? modes.find((m) => m.name === mode.parent) : null;
  const locked = new Set(parent?.tools ?? []);
  const picked = new Set(mode.tools);
  const status = message();
  const save = el("button", { type: "button" }, "Save");
  const tiles = el("div", { className: "tool-tiles" });
  const changed = () => picked.size !== mode.tools.length || mode.tools.some((t) => !picked.has(t));
  const draw = () => {
    tiles.replaceChildren(...model.tools.map((tool) => toolTile(tool, {
      on: picked.has(tool.name),
      locked: locked.has(tool.name) ? parent.name : null,
      onToggle: () => {
        if (picked.has(tool.name)) picked.delete(tool.name);
        else picked.add(tool.name);
        draw();
        tiles.querySelector(`[aria-label="${CSS.escape(tool.name)}"]`)?.focus();
      },
    })));
    save.classList.toggle("primary", changed());
    say(status, changed() ? "Not saved." : "");
  };
  save.onclick = whileBusy(save, async () => {
    if (!changed()) return;
    say(status, "Saving, then running whystack deps.");
    try {
      await postJson("api/stack/role/tools", { role: mode.role.name, mode: mode.name, tools: model.tools.map((t) => t.name).filter((t) => picked.has(t)) });
      await refresh(`Saved the tools of ${mode.name}.`);
    } catch (error) {
      say(status, error.message, "warn");
    }
  });
  draw();
  const line = (label, names) => (names.length ? el("p", { className: "meta" }, `${label}: ${names.join(", ")}.`) : null);
  return [
    el("p", { className: "muted" }, `${plural(picked.size + locked.size, "tool")} on. A tool brings its skills and MCP servers.`),
    tiles,
    el("div", { className: "button-row" }, save),
    status,
    line("MCP servers of this mode", mode.mcp),
    line("Outside plugins of this mode", mode.plugins),
    el("p", { className: "meta" }, `Save writes inherit in ${mode.config?.path ?? "the config"}, then runs whystack deps.`),
  ];
}

function projectsTab(model, mode) {
  const holder = el("div", {}, el("p", { className: "muted", role: "status" }, "Reading your projects."));
  readProjects().then((data) => {
    const list = (data.projects ?? []).filter((p) => p.role === mode.name);
    holder.replaceChildren(
      list.length
        ? el("div", { className: "rows" }, ...list.map((p) => el("a", { className: "row", href: projectHref(p.dir) },
          el("span", {}, p.name), el("span", { className: "muted small-text" }, p.dir))))
        : el("p", { className: "muted" }, `No project uses ${mode.name} yet.`),
      el("div", { className: "button-row" }, useOnProject(model, mode)));
  }).catch((error) => holder.replaceChildren(el("p", { className: "warn" }, error.message)));
  return [holder];
}

function filesTab(model, mode, refresh) {
  const plugin = `roles/${mode.role.name}/plugin.json`;
  return [
    el("p", { className: "muted" }, mode.parent
      ? `${mode.config.path} overrides ${mode.parent}. Lists replace, except inherit, skills, and mcp, which add up.`
      : "The config file is the mode. Lists in a sub-role file replace these, except inherit, skills, and mcp, which add up."),
    mode.config ? editor(mode.config.path, mode.config.text, refresh) : null,
    !mode.parent && model.text.has(plugin) ? editor(plugin, model.text.get(plugin), refresh) : null,
    applyBar(),
  ];
}

function modePanel(model, modes, mode, tab, refresh) {
  const core = mode.name === "core";
  const tabs = core ? TABS.filter(([id]) => id === "skills" || id === "files") : TABS;
  const open = tabs.some(([id]) => id === tab) ? tab : "skills";
  const subs = subRolesOf(modes, mode.name);
  const kind = core ? "base of every mode" : mode.parent ? `sub-role of ${mode.parent}` : "role";
  const body = {
    skills: () => skillsTab(model, modes, mode, refresh),
    tools: () => toolsTab(model, modes, mode, refresh),
    projects: () => projectsTab(model, mode),
    files: () => filesTab(model, mode, refresh),
  }[open]();
  const note = takeMade(mode.name) ? el("div", { className: "made-note", role: "status" }, icon("check"), `Made ${mode.name}.`, useOnProject(model, mode)) : null;
  return el("div", { className: "split-detail mode-panel" },
    note,
    el("div", { className: "mode-head" },
      el("div", { className: "mode-head-text" },
        el("div", { className: "product-head" }, el("h2", {}, mode.name), badge(kind, "type")),
        el("p", { className: "muted" }, mode.description || "No description."),
        core ? null : el("div", { className: "chips" },
          mode.parent ? el("a", { className: "chip", href: modeHref(mode.parent) }, `‹ ${mode.parent}`) : null,
          ...subs.map((s) => el("a", { className: "chip", href: modeHref(s.name) }, s.name)),
          mode.parent ? null : el("a", { className: "chip chip-more", href: `#/roles/new/${encodeURIComponent(mode.name)}` }, icon("plus"), "Sub-role"))),
      core ? null : useOnProject(model, mode)),
    el("nav", { className: "tabs", ariaLabel: `Parts of ${mode.name}` }, ...tabs.map(([id, label]) => el("a", {
      className: `tab${id === open ? " active" : ""}`, href: modeHref(mode.name, id), ariaCurrent: id === open ? "page" : null,
    }, label))),
    ...body.filter(Boolean));
}

function splitPage(modes, selected, panel) {
  return [
    el("div", { className: "page-head roles-head" },
      el("a", { className: "roles-back", href: "#/roles" }, "‹ Roles"),
      el("h1", {}, "Roles"),
      selected === "new" ? null : el("a", { className: "button", href: "#/roles/new" }, icon("plus"), "New mode")),
    el("div", { className: "split gap roles-split" }, rail(modes, selected), panel),
  ];
}

export function rolesArea(model, refresh, selected = null, tab = null) {
  const modes = modesOf(model);
  if (selected === "new") return splitPage(modes, "new", wizardPanel(model, modes, refresh, tab));
  if (!selected) return listPage(model, modes);
  const mode = modes.find((m) => m.name === selected);
  const panel = mode
    ? modePanel(model, modes, mode, tab, refresh)
    : el("div", { className: "split-detail" }, el("h2", {}, selected), el("p", { className: "muted" }, "The stack has no mode with this name."));
  return splitPage(modes, selected, panel);
}
