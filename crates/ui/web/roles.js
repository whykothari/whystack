import { el, icon, badge, getJson, postJson } from "./dom.js";
import { editor, staleRoles, whileBusy, message, say, askModal } from "./edit.js";
import { openPickMode } from "./pickmode.js";
import { projectHref, buildTree, treeNodes, treeKeys } from "./projects.js";
import { modesOf, subRolesOf, modeHref, takeMade, costs, readSizes, tokenTotals, shelfServers } from "./modes.js";
import { wizardPanel, addServers } from "./wizard.js";
import { markdown, withoutFrontmatter } from "./md.js";
import { coloredText } from "./highlight.js";

const TABS = [["tools", "Plugins"], ["mcp", "MCPs"], ["skills", "Skills"], ["projects", "Projects"], ["files", "Files"]];
const plural = (n, one) => `${n} ${n === 1 ? one : `${one}s`}`;
const skillTotal = (modes, mode) => new Set([...(modes.find((m) => m.name === "core")?.skills ?? []), ...mode.skills]).size;
const pluginTotal = (mode) => new Set([...mode.tools, ...mode.plugins]).size;
const mcpTotal = (model, mode) => {
  const fromTools = mode.tools.flatMap((name) => model.tools.find((t) => t.name === name)?.mcpServers ?? []);
  return new Set([...fromTools, ...mode.mcp]).size;
};
const without = (list, gone) => list.filter((n) => !gone.includes(n));
const withAll = (list, more) => [...list, ...more.filter((n) => !list.includes(n))];
const firstSentence = (text) => (text ?? "").trim().split(/(?<=\.)\s/)[0];
const aboutOf = (mode) => {
  const text = firstSentence(mode.description).replace(/^The [\w-]+ role:\s*/i, "");
  return text.charAt(0).toUpperCase() + text.slice(1);
};

let projects = null;
const readProjects = () => (projects ??= getJson("api/projects").catch((error) => {
  projects = null;
  throw error;
}));
addEventListener("hashchange", () => {
  if (!location.hash.startsWith("#/roles")) projects = null;
});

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

async function pickSubRoles(subs, what) {
  if (!subs.length) return [];
  const checks = subs.map((sub) => el("input", { type: "checkbox", checked: true, value: sub.name, ariaLabel: `Also change ${sub.name}` }));
  const go = await askModal("Also change the sub-roles?", [
    el("p", {}, what),
    el("p", { className: "meta" }, "A sub-role inherits nothing from its role. Tick each sub-role that gets the same change."),
    el("ul", { className: "ask-list" }, ...subs.map((sub, i) => el("li", {}, el("label", { className: "ask-pick" }, checks[i], el("span", { className: "ask-name" }, sub.name))))),
  ], [{ label: "Cancel", value: false }, { label: "Save", value: true, tone: "primary" }]);
  return go ? subs.filter((sub, i) => checks[i].checked) : null;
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

function projectsTab(model, mode) {
  const holder = el("div", {}, el("p", { className: "muted", role: "status" }, "Reading your projects."));
  readProjects().then((data) => {
    const list = (data.projects ?? []).filter((p) => p.role === mode.name);
    holder.replaceChildren(
      list.length
        ? el("div", { className: "rows" }, ...list.map((p) => el("a", { className: "row", href: projectHref(p.dir) },
          el("span", {}, p.name), el("span", { className: "muted small-text" }, p.dir))))
        : el("p", { className: "muted" }, `No project uses ${mode.name} yet.`));
  }).catch((error) => holder.replaceChildren(el("p", { className: "warn" }, error.message)));
  return [holder];
}

const TEXT_TYPES = ["md", "toml", "json", "yaml", "yml", "py", "sh", "txt"];

function addPreview(row, shown, text) {
  const page = el("div", { className: "md editor-preview", hidden: true });
  const button = el("button", { type: "button", className: "icon-button", ariaLabel: "Preview", title: "Preview: show the file as a page", ariaPressed: "false" }, icon("eye"));
  button.onclick = () => {
    const on = button.ariaPressed !== "true";
    button.ariaPressed = String(on);
    button.replaceChildren(icon(on ? "eyeOff" : "eye"));
    if (on) page.replaceChildren(...markdown(withoutFrontmatter(text())));
    page.hidden = !on;
    shown.hidden = on;
  };
  row.prepend(button);
  (shown.closest(".code-box") ?? shown).after(page);
}
const openFile = new Map();
let treeFolded = false;

function filesTab(model, mode, refresh) {
  const base = `roles/${mode.role.name}/${mode.name}/`;
  const paths = [...model.text.keys()].filter((path) => path.startsWith(base)).map((path) => path.slice(base.length));
  const tree = el("nav", { className: "explorer-tree", id: "role-file-tree", ariaLabel: `Files of ${mode.name}` });
  const fold = el("button", { type: "button", className: "icon-button tree-fold" }, icon("panel"));
  fold.setAttribute("aria-controls", tree.id);
  const explorer = el("div", { className: "explorer role-files" });
  const picked = el("span", { className: "tree-pick-name" });
  const pick = el("button", { type: "button", className: "tree-pick", ariaLabel: "Pick a file", ariaExpanded: "false" }, icon("file"), picked, icon("chevron"));
  pick.setAttribute("aria-controls", tree.id);
  const outside = (event) => {
    if (!explorer.contains(event.target)) setPicking(false);
  };
  const setPicking = (on, focus = false) => {
    explorer.classList.toggle("picking", on);
    pick.ariaExpanded = String(on);
    document.removeEventListener("pointerdown", outside, true);
    if (on) document.addEventListener("pointerdown", outside, true);
    if (on) (tree.querySelector("button.tree-item.active") ?? tree.querySelector(".tree-item"))?.focus();
    else if (focus) pick.focus();
  };
  pick.onclick = () => setPicking(!explorer.classList.contains("picking"));
  explorer.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !explorer.classList.contains("picking")) return;
    event.preventDefault();
    setPicking(false, true);
  });
  const setFold = () => {
    explorer.classList.toggle("folded", treeFolded);
    fold.ariaExpanded = String(!treeFolded);
    fold.ariaLabel = treeFolded ? "Show the file list" : "Hide the file list";
    fold.title = fold.ariaLabel;
  };
  fold.onclick = () => {
    treeFolded = !treeFolded;
    setFold();
  };
  const viewer = el("section", { className: "explorer-view", ariaLabel: "File", tabIndex: 0 });
  const rove = treeKeys(tree);
  const show = (rel, focus = false) => {
    openFile.set(mode.name, rel);
    picked.textContent = rel;
    if (explorer.classList.contains("picking")) setPicking(false);
    for (const item of tree.querySelectorAll("button.tree-item")) {
      const on = item.dataset.path === rel;
      item.classList.toggle("active", on);
      item.ariaCurrent = on ? "true" : null;
      if (on) for (let up = item.closest("details"); up; up = up.parentElement.closest("details")) up.open = true;
    }
    rove(tree.querySelector("button.tree-item.active") ?? tree.querySelector(".tree-item"));
    const path = base + rel;
    const text = model.text.get(path) ?? "";
    const [, name, ...rest] = rel.split("/");
    const source = model.shelf && rel.startsWith("skills/") ? model.shelfSkills.find((s) => s.name === name) : null;
    const kind = rel.split("/").at(-1).includes(".") ? rel.split(".").at(-1) : "";
    if (!source && TEXT_TYPES.includes(kind)) {
      const edit = editor(path, text, refresh);
      viewer.replaceChildren(edit);
      const area = edit.querySelector("textarea");
      if (kind === "md") addPreview(edit.querySelector(".editor-head .button-row"), area, () => area.value);
      if (focus) viewer.querySelector("textarea")?.focus();
      return;
    }
    const file = rest.join("/");
    const shown = coloredText(text || "(empty)", text ? rel : "", { className: "explorer-text" });
    const tools = el("div", { className: "explorer-tools" }, ...(source ? [el("a", { className: "button", href: file === "SKILL.md" ? `#/skills/${name}` : `#/skills/${name}/${file}`, title: `Edit skills-registry/${name}/${file}` }, icon("pencil"), "Edit in Skills")] : []));
    viewer.replaceChildren(...[
      el("div", { className: "explorer-path" }, el("span", {}, path), tools),
      source ? el("p", { className: "muted explorer-note" }, `A copy of skills-registry/${name}/${file}. Refresh writes it again.`) : null,
      shown,
    ].filter(Boolean));
    if (kind === "md" && text) addPreview(tools, shown, () => text);
    if (focus) viewer.focus();
  };
  tree.append(...treeNodes(buildTree(paths), 0, show));
  explorer.append(el("div", { className: "explorer-bar" }, fold, el("span", { className: "explorer-root" }, base.slice(0, -1)), pick), tree, viewer);
  setFold();
  const first = mode.config?.path.slice(base.length);
  const start = [openFile.get(mode.name), first, paths[0]].find((rel) => paths.includes(rel));
  if (start) show(start);
  else viewer.append(el("p", { className: "muted explorer-note" }, "This role has no file."));
  return [el("div", { className: "role-files-box" }, explorer)];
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

function rowMenu(model, mode) {
  const opener = el("button", { type: "button", className: "icon-button role-more", ariaLabel: `More for ${mode.name}`, title: "More", ariaHaspopup: "menu", ariaExpanded: "false" }, icon("more"));
  const item = (label, action) => {
    const node = typeof action === "string"
      ? el("a", { className: "role-menu-item", role: "menuitem", href: action }, label)
      : el("button", { type: "button", className: "role-menu-item", role: "menuitem", onclick: action }, label);
    return node;
  };
  const menu = el("div", { className: "role-menu", popover: "auto", role: "menu", ariaLabel: `Actions for ${mode.name}` },
    item("Open", modeHref(mode.name)),
    mode.parent ? null : item("New sub-role", `#/roles/new/${encodeURIComponent(mode.name)}`),
    item("Edit file", modeHref(mode.name, "files")),
    item("Use on a project", () => {
      menu.hidePopover();
      openPickMode(model, null, null, mode.name);
    }));
  menu.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    const box = opener.getBoundingClientRect();
    menu.style.setProperty("top", `${Math.round(box.bottom + 4)}px`);
    menu.style.setProperty("left", `${Math.round(box.right - 180)}px`);
  });
  menu.addEventListener("toggle", (event) => {
    opener.ariaExpanded = String(event.newState === "open");
    if (event.newState === "open") menu.querySelector(".role-menu-item")?.focus();
  });
  menu.addEventListener("click", (event) => event.target.closest("a") && menu.hidePopover());
  menu.addEventListener("keydown", (event) => {
    const items = [...menu.querySelectorAll(".role-menu-item")];
    const at = items.indexOf(document.activeElement);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      menu.hidePopover();
      opener.focus();
    }
  });
  opener.popoverTargetElement = menu;
  return [opener, menu];
}

let tips = 0;

function lockTip(name, reason) {
  const tip = el("span", { className: "lock-tip", role: "tooltip", id: `lock-tip-${++tips}`, popover: "manual" }, reason);
  const button = el("button", { type: "button", className: "role-lock", ariaLabel: `${name} is locked` }, icon("lock"));
  button.setAttribute("aria-describedby", tip.id);
  let timer = 0;
  const open = () => tip.matches(":popover-open");
  const show = () => {
    clearTimeout(timer);
    if (!tip.isConnected) return;
    if (!open()) tip.showPopover();
    const box = button.getBoundingClientRect();
    const below = box.bottom + 6 + tip.offsetHeight < window.innerHeight - 8;
    tip.style.setProperty("top", `${Math.round(below ? box.bottom + 6 : box.top - 6 - tip.offsetHeight)}px`);
    tip.style.setProperty("left", `${Math.round(Math.max(8, Math.min(box.left - 4, window.innerWidth - tip.offsetWidth - 8)))}px`);
  };
  const hide = () => {
    clearTimeout(timer);
    timer = setTimeout(() => open() && tip.hidePopover(), 120);
  };
  button.onmouseenter = show;
  button.onfocus = show;
  button.onclick = show;
  button.onmouseleave = hide;
  button.onblur = hide;
  tip.onmouseenter = show;
  tip.onmouseleave = hide;
  button.onkeydown = (event) => {
    if (event.key !== "Escape" || !open()) return;
    event.preventDefault();
    event.stopPropagation();
    tip.hidePopover();
  };
  return el("span", { className: "role-pick-hit" }, button, tip);
}

function addMenu(label, options, onPick, create = null) {
  const opener = el("button", { type: "button", className: "quiet", ariaLabel: label, title: label, ariaExpanded: "false" }, icon("plus"), "Add");
  const search = el("input", { type: "search", className: "search", placeholder: "Search", ariaLabel: `Search. ${label}`, autocomplete: "off", spellcheck: false });
  const list = el("div", { className: "add-list" });
  const top = create ? el(create.href ? "a" : "button", { className: "role-menu-item add-item add-create", ...(create.href ? { href: create.href } : { type: "button", ariaHasPopup: "dialog" }), onclick: () => {
    menu.hidePopover();
    create.onclick?.();
  } }, el("span", { className: "add-name" }, icon("plus"), create.label)) : null;
  const menu = el("div", { className: "role-menu add-menu", popover: "auto", role: "dialog", ariaLabel: label }, ...[search, top, list].filter(Boolean));
  const draw = () => {
    const q = search.value.trim().toLowerCase();
    const hits = options.filter((o) => !q || o.name.includes(q) || o.about.toLowerCase().includes(q));
    list.replaceChildren(...(hits.length
      ? hits.map((o) => el("button", { type: "button", className: "role-menu-item add-item", onclick: () => {
        menu.hidePopover();
        onPick(o.name);
      } }, el("span", { className: "add-name" }, o.name), o.about ? el("span", { className: "add-about" }, o.about) : null))
      : [el("p", { className: "muted add-none" }, options.length ? "No match." : "Nothing left to add.")]));
  };
  search.oninput = draw;
  menu.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    search.value = "";
    draw();
    const box = opener.getBoundingClientRect();
    const below = window.innerHeight - box.bottom > 320;
    menu.style.setProperty("top", below ? `${Math.round(box.bottom + 4)}px` : "auto");
    menu.style.setProperty("bottom", below ? "auto" : `${Math.round(window.innerHeight - box.top + 4)}px`);
    menu.style.setProperty("left", `${Math.round(Math.max(8, Math.min(box.left, window.innerWidth - 288)))}px`);
  });
  menu.addEventListener("toggle", (event) => {
    opener.ariaExpanded = String(event.newState === "open");
    if (event.newState === "open") search.focus();
  });
  menu.addEventListener("keydown", (event) => {
    const items = [search, ...menu.querySelectorAll(".add-item")];
    const at = items.indexOf(document.activeElement);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      menu.hidePopover();
      opener.focus();
    }
  });
  opener.popoverTargetElement = menu;
  return [opener, menu];
}

function modeLists(model, modes, mode, refresh, title) {
  const core = mode.name === "core";
  const subs = core || mode.parent ? [] : subRolesOf(modes, mode.name);
  const base = core ? null : modes.find((m) => m.name === "core");
  const status = message();
  const box = el("div", { className: "role-lists" }, status);
  const run = async (text, work, done) => {
    const buttons = [...box.querySelectorAll("button:enabled")];
    for (const b of buttons) b.disabled = true;
    box.ariaBusy = "true";
    say(status, text);
    try {
      await work();
      title.focus({ preventScroll: true });
      await refresh(typeof done === "function" ? done() : done);
    } catch (error) {
      if (error.saved) {
        title.focus({ preventScroll: true });
        await refresh(`Saved, but whystack refresh failed: ${error.message}`);
        return;
      }
      for (const b of buttons) b.disabled = false;
      box.ariaBusy = "false";
      say(status, error.message, "warn");
    }
  };
  const saving = core ? "Saving." : "Saving, then running whystack refresh.";
  const applied = (done) => (core ? `${done} Apply with whystack link.` : done);
  const copySkills = async (also = []) => {
    if (core) return;
    const result = await postJson("api/stack/refresh", { modes: [mode.name, ...also.map((sub) => sub.name)] }).catch((error) => ({ ok: false, output: error.message }));
    if (result.ok === false) throw Object.assign(new Error(result.output || "no output"), { saved: true });
  };
  const change = (key, next) => {
    const gone = without(mode[key], next);
    const added = without(next, mode[key]);
    return (list) => withAll(without(list, gone), added);
  };
  const differs = (a, b) => a.length !== b.length || a.some((n, i) => n !== b[i]);
  const alsoFor = async (key, apply, done) => {
    const touched = subs.filter((sub) => differs(apply(sub[key]), sub[key]));
    return pickSubRoles(touched, done);
  };
  const also = (picked, key, field, apply) => picked.map((sub) => ({ mode: sub.name, [field]: apply(sub[key]) }));
  const setList = async (key, names, done) => {
    const apply = change(key, names);
    const picked = await alsoFor(key, apply, done);
    if (!picked) return;
    run(saving, async () => {
      await postJson("api/stack/role/list", { role: mode.role.name, mode: mode.name, key, names, also: also(picked, key, "names", apply) });
      await copySkills(picked);
    }, applied(done));
  };
  const addPicked = async (picked) => {
    const names = picked.map((s) => s.name);
    const done = `Added ${picked.length > 3 ? plural(picked.length, "MCP server") : names.join(", ")} to ${mode.name}.`;
    const apply = (list) => withAll(list, names);
    const subsPicked = await alsoFor("mcp", apply, done);
    if (!subsPicked) return;
    let warnings = [];
    run(saving, async () => {
      const result = await postJson("api/stack/role/servers", {
        role: mode.role.name, mode: mode.name,
        names: picked.filter((s) => s.source === "stack").map((s) => s.name),
        servers: picked.filter((s) => s.source !== "stack").map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: s.secrets ?? {} })),
      });
      warnings = result.warnings ?? [];
      const [first, ...rest] = also(subsPicked, "mcp", "names", apply);
      if (first) await postJson("api/stack/role/list", { role: mode.role.name, key: "mcp", ...first, also: rest });
      await copySkills(subsPicked);
    }, () => applied([done, ...warnings].join(" ")));
  };
  const setTools = async (tools, done) => {
    const known = tools.filter((t) => model.tools.some((k) => k.name === t));
    const apply = change("tools", known);
    const picked = await alsoFor("tools", apply, done);
    if (!picked) return;
    run("Saving, then running whystack deps.", () => postJson("api/stack/role/tools", {
      role: mode.role.name, mode: mode.name, tools: known, also: also(picked, "tools", "tools", apply),
    }), done);
  };
  const item = (name, about, href, pick = false, source = mode.name) => el("div", { className: "row role-item", role: "listitem" },
    pick === true ? el("label", { className: "role-pick-hit" }, el("input", { type: "checkbox", className: "role-pick", value: name, ariaLabel: `Select ${name}` }))
      : pick ? lockTip(name, pick) : null,
    href
      ? el("a", { className: "role-item-main", href }, el("span", { className: "role-item-name" }, name), about ? el("span", { className: "role-item-about" }, about) : null)
      : el("span", { className: "role-item-main" }, el("span", { className: "role-item-name" }, name), about ? el("span", { className: "role-item-about" }, about) : null),
    el("span", { className: "role-item-source" }, el("span", { className: "visually-hidden" }, "Source: "), source),
    href ? el("span", { className: "role-item-go" }, icon("chevron")) : null);
  const list = (items, empty) => (items.length
    ? el("div", { className: "rows role-items" },
      el("div", { className: "role-cols" }, el("span", { ariaHidden: "true" }, "Name"), el("span", { ariaHidden: "true" }, "Source")),
      el("div", { className: "role-rows", role: "list" }, ...items))
    : el("p", { className: "muted" }, empty));
  const from = (name, noun) => `This ${noun} comes from ${name}`;
  const removed = (names, noun) => `Removed ${names.length > 3 ? plural(names.length, noun) : names.join(", ")} from ${mode.name}.`;
  const picker = (rows, noun, remove) => {
    const checks = [...rows.querySelectorAll("input.role-pick")];
    const picked = () => checks.filter((check) => check.checked).map((check) => check.value);
    const all = el("input", { type: "checkbox", className: "role-pick-all", disabled: !checks.length, ariaLabel: `Select each ${noun} that you can remove` });
    if (rows.querySelector("input.role-pick, .role-lock")) {
      rows.classList.add("picks");
      rows.querySelector(".role-cols").prepend(el("label", { className: "role-pick-hit", title: "Select all" }, all));
    }
    const label = el("span", {}, "Remove");
    const button = el("button", { type: "button", className: "quiet", disabled: true, title: `Remove the selected rows from ${mode.name}` }, icon("trash"), label);
    const sync = () => {
      const names = picked();
      all.checked = names.length > 0 && names.length === checks.length;
      all.indeterminate = names.length > 0 && names.length < checks.length;
      label.textContent = names.length ? `Remove ${names.length}` : "Remove";
      button.disabled = !names.length;
      for (const check of checks) check.closest(".row").classList.toggle("picked", check.checked);
    };
    rows.addEventListener("change", sync);
    all.onchange = () => {
      for (const check of checks) check.checked = all.checked;
      sync();
    };
    button.onclick = () => remove(picked());
    return { button };
  };
  const head = (buttons) => el("div", { className: "role-list-head" }, el("div", { className: "button-row" }, ...buttons.filter(Boolean)));
  const about = (text) => firstSentence(text ?? "");
  const fill = (...nodes) => {
    box.append(...nodes.filter(Boolean));
    return [box];
  };
  const toolOf = (name) => model.tools.find((t) => t.name === name);
  const skillOf = (name) => model.shelfSkills.find((s) => s.name === name);
  const skillItem = (name, pick, source) => item(name, about(skillOf(name)?.description), model.shelf ? `#/skills/${name}` : null, model.shelf && pick, source);
  const toolItem = (name, pick, source) => item(name, about(toolOf(name)?.description), `#/plugins/${encodeURIComponent(name)}`, pick, source);
  const serverItems = (tools) => tools.flatMap((t) => (toolOf(t)?.mcpServers ?? []).map((server) => item(server, "", `#/plugins/${encodeURIComponent(t)}`,
    `This is part of the ${t} plugin`, `${t} plugin`)));

  return {
    tools: () => {
      const rows = list([
        ...mode.tools.map((name) => toolItem(name, true)),
        ...mode.plugins.map((name) => item(name, "Outside plugin", null, "This is not managed by the stack")),
      ], "This mode turns on no plugin of its own.");
      const pick = picker(rows, "plugin", (names) => setTools(mode.tools.filter((t) => !names.includes(t)), removed(names, "plugin")));
      return fill(
        head([
          pick.button,
          ...addMenu(`Add a plugin to ${mode.name}`, model.tools.filter((t) => !mode.tools.includes(t.name)).map((t) => ({ name: t.name, about: about(t.description) })),
            (name) => setTools([...mode.tools, name], `Added ${name} to ${mode.name}.`), { label: "Create a new plugin", href: "#/plugins/new" }),
        ]),
        rows);
    },
    mcp: () => {
      const registry = shelfServers(model).filter((name) => !mode.mcp.includes(name));
      const rows = list([
        ...mode.mcp.map((name) => item(name, "In mcp-registry/", null, true)),
        ...serverItems(mode.tools),
      ], "This mode has no MCP server of its own. A plugin can bring one.");
      const pick = picker(rows, "MCP server", (names) => setList("mcp", mode.mcp.filter((n) => !names.includes(n)), removed(names, "MCP server")));
      const brought = new Set(mode.tools.flatMap((t) => toolOf(t)?.mcpServers ?? []));
      const serverAbout = (name) => {
        try {
          return about(JSON.parse(model.text.get(`mcp-registry/${name}.json`) ?? "{}").description ?? "");
        } catch {
          return "";
        }
      };
      const create = () => addServers({ name: mode.name, inputs: true, onAdd: addPicked, taken: (n) => shelfServers(model).includes(n) || brought.has(n) });
      return fill(
        head([
          pick.button,
          ...addMenu(`Add an MCP server to ${mode.name}`, registry.map((name) => ({ name, about: serverAbout(name) })),
            (name) => addPicked([{ name, source: "stack" }]), { label: "Add a new MCP server", onclick: create }),
        ]),
        rows);
    },
    skills: () => {
      const taken = new Set([...mode.skills, ...(base?.skills ?? [])]);
      const rows = list([
        ...mode.skills.map((name) => skillItem(name, name !== mode.name || (mode.parent ? "This is the sub-role skill" : "This is the role skill"))),
        ...(base?.skills ?? []).map((name) => skillItem(name, from("core", "skill"), "core")),
      ], "This mode lists no skill.");
      const newSkill = mode.parent ? null : { label: "Create a new skill", href: `#/skills/new/roles/${mode.role.name}` };
      const pick = model.shelf ? picker(rows, "skill", (names) => setList("skills", mode.skills.filter((n) => !names.includes(n)), removed(names, "skill"))) : {};
      return fill(
        head([
          pick.button,
          ...(model.shelf ? addMenu(`Add a skill to ${mode.name}`, model.shelfSkills.filter((s) => !taken.has(s.name) && !modes.some((m) => m.name === s.name)).map((s) => ({ name: s.name, about: about(s.description) })),
            (name) => setList("skills", [...mode.skills, name], `Added ${name} to ${mode.name}.`), newSkill) : [newSkill && el("a", { className: "button quiet", href: newSkill.href }, icon("plus"), newSkill.label)]),
        ]),
        rows);
    },
  };
}

function roleList(model, modes) {
  const core = modes.find((m) => m.name === "core");
  const roles = modes.filter((m) => !m.parent && m.name !== "core");
  const used = new Map();
  const num = (label, text) => {
    const none = text === "–";
    return el("span", { className: `role-num${text === "0" || none ? " zero" : ""}` },
      el("span", { className: "visually-hidden" }, `${label}: ${none ? "none" : ""}`),
      el("span", { className: "role-value", ariaHidden: none ? "true" : null }, text));
  };
  const row = (mode, kind) => {
    const isCore = mode.name === "core";
    const projects = num("Projects", isCore ? "all" : "…");
    const mark = el("span", { className: "role-mark" });
    if (!isCore) used.set(mode.name, projects);
    const item = el("div", { className: `role-row ${kind}`, role: "listitem" },
      el("span", { className: "role-name" },
        el("span", { className: "role-line" },
          el("a", { className: "role-open", href: modeHref(mode.name) },
            ...(mode.parent ? [el("span", { className: "role-parent" }, mode.parent), el("span", { className: "role-slash" }, "/")] : []), el("span", { className: "role-leaf" }, mode.name)),
          mark),
        el("span", { className: "role-about" }, aboutOf(mode))),
      projects,
      num("Plugins", isCore ? "–" : String(pluginTotal(mode))),
      num("Skills", String(isCore ? mode.skills.length : skillTotal(modes, mode))),
      num("MCP servers", String(mcpTotal(model, mode))),
      el("span", { className: "role-act" }, ...(isCore ? [] : rowMenu(model, mode))));
    item.dataset.mode = mode.name;
    item.onclick = (event) => {
      if (!event.target.closest("a, button, [popover]")) location.hash = modeHref(mode.name);
    };
    return item;
  };
  const families = [];
  if (core) families.push([row(core, "core")]);
  for (const mode of roles) families.push([row(mode, "role"), ...subRolesOf(modes, mode.name).map((sub) => row(sub, "sub"))]);
  readProjects().then((data) => {
    for (const [name, cell] of used) {
      const n = (data.projects ?? []).filter((p) => p.role === name).length;
      cell.querySelector(".role-value").textContent = String(n);
      cell.classList.toggle("zero", !n);
    }
  }).catch(() => {
    for (const cell of used.values()) cell.querySelector(".role-value").textContent = "?";
  });
  if (model.shelf) {
    staleRoles().then((list) => {
      for (const item of families.flat()) if (list.includes(item.dataset.mode)) item.querySelector(".role-mark").replaceWith(badge("needs Refresh", "warning"));
    });
  }
  return el("div", { className: "role-list" },
    el("div", { className: "role-row role-head", ariaHidden: "true" },
      el("span", {}, "Mode"), el("span", { className: "role-num" }, "Projects"), el("span", { className: "role-num" }, "Plugins"), el("span", { className: "role-num" }, "Skills"), el("span", { className: "role-num" }, "MCPs"), el("span")),
    el("div", { role: "list", ariaLabel: "Roles and sub-roles" },
      ...families.map((rows) => el("div", { className: "role-family", role: "none" }, ...rows))),
    el("div", { className: "button-row role-add" }, el("a", { className: "button quiet", href: "#/roles/new" }, icon("plus"), "New role")));
}

function listPage(model, modes) {
  return [
    el("div", { className: "skill-head" },
      el("h1", {}, "Roles"),
      el("div", { className: "button-row" }, el("a", { className: "icon-button role-new", href: "#/roles/new", ariaLabel: "New role", title: "New role" }, icon("plus")))),
    el("p", { className: "muted role-intro" }, "Manage roles, sub-roles, and the skills, tools, and MCP servers they give an agent."),
    modes.length ? roleList(model, modes) : el("p", { className: "muted" }, "The stack has no role yet. Click New role to make the first one."),
  ];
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
