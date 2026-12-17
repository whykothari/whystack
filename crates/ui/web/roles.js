import { el, icon, badge, postJson } from "./dom.js";
import { staleRoles, whileBusy, askModal } from "./edit.js";
import { openPickMode } from "./pickmode.js";
import { modesOf, subRolesOf, modeHref, takeMade, costs, readSizes, tokenTotals } from "./modes.js";
import { wizardPanel } from "./wizard.js";
import { plural } from "./wizardparts.js";
import { filesTab, projectsTab } from "./rolefiles.js";
import { modeLists, without, withAll } from "./rolelists.js";
import { listPage } from "./roletable.js";

const TABS = [["tools", "Plugins"], ["mcp", "MCPs"], ["skills", "Skills"], ["projects", "Projects"], ["files", "Files"]];

function useOnProject(model, mode) {
  return el("button", { type: "button", className: "quiet", ariaLabel: `Use ${mode.name} on a project`, title: "Use on a project", onclick: () => openPickMode(model, null, null, mode.name) }, icon("use"), "Use");
}

function refreshButton(mode, refresh) {
  const button = el("button", { type: "button", className: "icon-button role-refresh", ariaLabel: `Refresh ${mode.name}`, title: "Refresh: copy the skills again from skills-registry/" }, icon("sync"));
  button.dataset.key = "role-refresh";
  button.onclick = whileBusy(button, async () => {
    const result = await postJson("api/stack/refresh", { modes: [mode.name] }).catch((error) => ({ ok: false, output: error.message }));
    await refresh(result.ok === false ? `whystack refresh failed: ${result.output || "no output"}` : `Refreshed ${mode.name}.`);
  });
  return button;
}

const LISTS = [["tools", "Plugins"], ["mcp", "MCP servers"], ["skills", "Skills"], ["plugins", "Outside plugins"]];

function syncButton(model, modes, mode, refresh) {
  const role = modes.find((m) => m.name === mode.parent);
  const button = el("button", { type: "button", className: "quiet", title: `Copy changes from ${mode.parent} to ${mode.name}` }, icon("sync"), "Sync with role");
  button.onclick = whileBusy(button, async () => {
    const changes = LISTS.flatMap(([key, label]) => [
      ...without(role[key], mode[key]).map((name) => ({ key, label, name, add: true })),
      ...without(mode[key], role[key]).filter((name) => name !== mode.name).map((name) => ({ key, label, name, add: false })),
    ]);
    if (!changes.length) {
      await askModal(`${mode.name} matches ${role.name}`, [el("p", {}, `${mode.name} has each plugin, MCP server, and skill of ${role.name}, and no other.`)], [{ label: "Close", value: null, tone: "primary" }]);
      return;
    }
    const checks = changes.map((c) => el("input", { type: "checkbox", checked: c.add, ariaLabel: `${c.add ? "Add" : "Remove"} ${c.name}` }));
    const groups = LISTS.map(([key, label]) => {
      const rows = changes.map((c, i) => [c, checks[i]]).filter(([c]) => c.key === key);
      return rows.length ? [el("h3", { className: "ask-head" }, label), el("ul", { className: "ask-list" }, ...rows.map(([c, check]) => el("li", {},
        el("label", { className: "ask-pick" }, check, el("span", { className: "ask-name" }, c.name)),
        el("span", { className: "ask-meta" }, c.add ? `add, ${role.name} has it` : `remove, only ${mode.name} has it`))))] : [];
    }).flat();
    const go = await askModal(`Sync ${mode.name} with ${role.name}`,
      [el("p", {}, `Tick each change from ${role.name} to apply to ${mode.name}.`), ...groups],
      [{ label: "Cancel", value: false }, { label: "Apply", value: true, tone: "primary" }]);
    const picked = changes.filter((c, i) => checks[i].checked);
    if (!go || !picked.length) return;
    const next = (key) => {
      const mine = picked.filter((c) => c.key === key);
      return withAll(without(mode[key], mine.filter((c) => !c.add).map((c) => c.name)), mine.filter((c) => c.add).map((c) => c.name));
    };
    try {
      for (const key of new Set(picked.map((c) => c.key))) {
        if (key === "tools") await postJson("api/stack/role/tools", { role: mode.role.name, mode: mode.name, tools: next(key) });
        else await postJson("api/stack/role/list", { role: mode.role.name, mode: mode.name, key, names: next(key) });
      }
      const result = await postJson("api/stack/refresh", { modes: [mode.name] }).catch((error) => ({ ok: false, output: error.message }));
      const done = `Synced ${mode.name} with ${role.name}: ${plural(picked.length, "change")}.`;
      await refresh(result.ok === false ? `${done} whystack refresh failed: ${result.output || "no output"}` : done);
    } catch (error) {
      await refresh(`Sync stopped: ${error.message}`);
    }
  });
  return button;
}

function rail(modes, selected) {
  const last = new Set(modes.filter((m) => !m.parent).map((m) => subRolesOf(modes, m.name).at(-1)?.name).filter(Boolean));
  const row = (mode) => el("a", {
    className: `row${mode.parent ? " sub" : ""}${last.has(mode.name) ? " last" : ""}${mode.name === selected ? " active" : ""}`,
    href: modeHref(mode.name),
    ariaCurrent: mode.name === selected ? "page" : null,
  }, el("span", {}, mode.name), mode.name === "core" ? badge("always on") : null);
  return el("nav", { className: "rows split-list mode-rail", ariaLabel: "Roles" },
    ...modes.map(row),
    el("a", { className: `row new-row${selected === "new" ? " active" : ""}`, href: "#/roles/new", ariaCurrent: selected === "new" ? "page" : null },
      el("span", {}, icon("plus"), "New role")));
}

function roleTokens(model, modes, mode) {
  const core = modes.find((m) => m.name === "core");
  const value = el("span", { className: "role-token-value" }, "…");
  const box = el("div", { className: "role-tokens", title: "Tokens that this mode adds to the context at session start." },
    value, el("span", { className: "role-token-label" }, "tokens"));
  readSizes().then((sizes) => {
    const c = costs(model, sizes);
    const parts = {};
    for (const m of [core, mode].filter(Boolean)) {
      for (const t of m.tools) Object.assign(parts, c.tool(t));
      for (const name of m.skills) Object.assign(parts, c.skill(name));
      for (const name of m.mcp) Object.assign(parts, c.server(name));
    }
    const t = tokenTotals(parts);
    value.textContent = `+${t.start}`;
    if (t.missing) box.title += ` ${plural(t.missing, "MCP server")} not counted yet. A status check with Codex counts them.`;
  });
  return box;
}

function modePanel(model, modes, mode, tab, refresh) {
  const core = mode.name === "core";
  const tabs = core ? TABS.filter(([id]) => id === "skills" || id === "files") : TABS;
  const open = tabs.some(([id]) => id === tab) ? tab : tabs[0][0];
  const kind = core ? null : mode.parent
    ? el("span", { className: "badge type", title: `Sub-role of ${mode.parent}` }, el("span", { className: "visually-hidden" }, "Sub-role of "), mode.parent)
    : badge("role", "type");
  const title = el("h2", { tabIndex: -1 }, mode.name);
  title.dataset.key = "role-title";
  const stale = el("span");
  if (model.shelf && !core) {
    staleRoles().then((list) => {
      if (list.includes(mode.name)) stale.replaceWith(badge("needs Refresh", "warning"));
    });
  }
  const body = open === "files" ? filesTab(model, mode, refresh)
    : open === "projects" ? projectsTab(model, mode)
      : modeLists(model, modes, mode, refresh, title)[open]();
  const note = takeMade(mode.name) ? el("div", { className: "made-note", role: "status" }, icon("check"), `Made ${mode.name}.`, useOnProject(model, mode)) : null;
  return el("div", { className: "split-detail mode-panel" },
    note,
    el("div", { className: "mode-head" },
      el("div", { className: "mode-head-text" },
        el("div", { className: "mode-title" }, title, kind, stale, roleTokens(model, modes, mode),
          model.shelf && !core ? refreshButton(mode, refresh) : null, mode.parent ? syncButton(model, modes, mode, refresh) : null, core ? null : useOnProject(model, mode)),
        el("p", { className: "muted" }, mode.description || "No description."))),
    el("nav", { className: "tabs", ariaLabel: `Parts of ${mode.name}` }, ...tabs.map(([id, label]) => el("a", {
      className: `tab${id === open ? " active" : ""}`, href: modeHref(mode.name, id === tabs[0][0] ? null : id), ariaCurrent: id === open ? "page" : null, dataset: { label },
    }, label))),
    ...body.filter(Boolean));
}

let railFolded = false;

function page(modes, selected, panel) {
  const list = rail(modes, selected);
  list.id = "role-rail";
  const fold = el("button", { type: "button", className: "icon-button rail-fold" }, icon("panel"));
  fold.setAttribute("aria-controls", list.id);
  const split = el("div", { className: "split roles-split" },
    el("div", { className: "rail-col" }, el("div", { className: "rail-head" }, el("span", {}, "Roles"), fold), list),
    panel);
  const setFold = () => {
    split.classList.toggle("folded", railFolded);
    fold.ariaExpanded = String(!railFolded);
    fold.ariaLabel = railFolded ? "Show the role list" : "Hide the role list";
    fold.title = fold.ariaLabel;
  };
  fold.onclick = () => {
    railFolded = !railFolded;
    setFold();
  };
  setFold();
  return [
    el("h1", { className: "visually-hidden" }, "Roles"),
    split,
  ];
}

export function rolesArea(model, refresh, selected = null, tab = null) {
  const modes = modesOf(model);
  if (selected === "new") return page(modes, "new", wizardPanel(model, modes, refresh, tab));
  if (!selected) return listPage(model, modes);
  const mode = modes.find((m) => m.name === selected);
  const panel = mode
    ? modePanel(model, modes, mode, tab, refresh)
    : el("div", { className: "split-detail" }, el("h2", {}, selected), el("p", { className: "muted" }, "The stack has no role with this name."));
  return page(modes, selected, panel);
}
