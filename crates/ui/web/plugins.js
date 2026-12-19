import { el, icon, badge, toast, postJson } from "./dom.js";
import { toolParts, outsideDetail, outsideServers, newToolForm } from "./edit.js";
import { fileBox } from "./rolefiles.js";
import { markdown, withoutFrontmatter } from "./md.js";
import { modePanel } from "./roles.js";
import { modesOf } from "./modes.js";
import { lastToolCheck } from "./manage.js";
import { firstSentence } from "./wizardparts.js";
import { findAll, byName } from "./search.js";
import { sortHeads, sortBy } from "./sortcol.js";
import { addMenu } from "./rolelists.js";
import { registryChoices, copyEntry } from "./registries.js";

const CLAUDE = ".claude-plugin/marketplace.json";
const EXTENSION = "com.whykothari.whystack";
const KINDS = [
  { type: "role", folder: "roles", name: "Role" },
  { type: "tool", folder: "plugin-registry", name: "Tool" },
  { type: "mod", folder: "mods", name: "Mod" },
];
const OTHER = { type: "other", folder: null, name: "Other" };

function json(text) {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

const baseName = (path) => path.split("/").at(-1).replace(/\.md$/, "");

function hookParts(text) {
  const hooks = json(text);
  if (!hooks) return [];
  return hooks.modules ?? Object.keys(hooks.hooks ?? {});
}

function files(paths, folder, sub, ext) {
  return paths.filter((p) => p.startsWith(`${folder}/${sub}/`) && p.endsWith(ext) && p.split("/").length === folder.split("/").length + 2);
}

export function pluginList(model) {
  const paths = [...model.text.keys()];
  const list = (json(model.text.get(CLAUDE))?.plugins ?? []).map((entry) => {
    const folder = String(entry.source ?? "").replace(/^\.\/(stack\/)?/, "");
    const [base, name] = folder.split("/");
    const manifest = json(model.text.get(`${folder}/.claude-plugin/plugin.json`) ?? model.text.get(`${folder}/plugin.json`));
    const typed = KINDS.find((k) => k.type === manifest?.extensions?.[EXTENSION]?.["plugin-type"]);
    const kind = typed ?? KINDS.find((k) => k.folder === base) ?? OTHER;
    const owner = kind.type === "role" ? model.roles.find((r) => r.name === name) : kind.type === "tool" ? model.tools.find((t) => t.name === name) : null;
    const last = folder.split("/").at(-1);
    return {
      name: entry.name,
      label: kind.type === "role" && last !== entry.name ? last : undefined,
      folder: name,
      path: folder,
      manifest: manifest ?? {},
      kind,
      typed: Boolean(typed),
      tool: kind.type === "tool" ? owner : null,
      description: entry.description ?? manifest?.description ?? "",
      skills: owner?.skills.length ?? 0,
      mcp: owner?.mcpServers ?? [],
      hooks: hookParts(model.text.get(`${folder}/hooks/hooks.json`)),
      commands: files(paths, folder, "commands", ".md").map(baseName),
      agents: files(paths, folder, "agents", ".md").map(baseName),
      needs: (entry.dependencies ?? []).map((d) => (typeof d === "string" ? d : d.name)),
    };
  });
  for (const plugin of list) plugin.neededBy = list.filter((p) => p.needs.includes(plugin.name)).map((p) => p.name);
  return list;
}

const hrefOf = (plugin, type = null) => `#/plugins/${type ? `type/${type}/` : ""}${encodeURIComponent(plugin.name)}`;

const typeTag = (plugin) => badge(plugin.kind.type === "other" ? "no type" : plugin.kind.type, "type");


const TABS = [["overview", "Overview"], ["setup", "Setup"], ["mcp", "MCP servers"], ["skills", "Skills"], ["plugins", "Plugins"], ["hooks", "Hooks"], ["agents", "Agents"], ["commands", "Commands"], ["roles-projects", "Roles & projects"], ["files", "Files"]];
const tabHref = (plugin, id) => `${hrefOf(plugin)}${id === "overview" ? "" : `/${id}`}`;
const plainRows = (items) => el("div", { className: "plain-rows" }, ...items.map((item) => el("div", { className: "plain-row" }, ...[item].flat())));
const pluginLink = (name, list) => (list.some((p) => p.name === name) ? el("a", { href: hrefOf({ name }) }, name) : el("span", {}, name, el("span", { className: "muted" }, " not in the stack")));
const rowsPage = (title, items) => (items.length ? () => [el("h2", {}, title), plainRows(items)] : null);

function pictureUrl(folder, src) {
  if (/^[a-z]+:|^\/\//i.test(src)) return null;
  const parts = [];
  for (const part of `${folder}/${src}`.split("/")) {
    if (part === "..") parts.pop();
    else if (part && part !== ".") parts.push(part);
  }
  return `/stack-pictures/${parts.map(encodeURIComponent).join("/")}`;
}

function facts(plugin, servers) {
  const m = plugin.manifest;
  const repo = typeof m.repository === "string" ? m.repository : m.repository?.url;
  const rows = [
    ...servers.map((s) => ["URL", s.runs || s.name]),
    ["Version", [m.version, m.license].filter(Boolean).join(" · ")],
    ["Author", m.author?.name ?? (typeof m.author === "string" ? m.author : "")],
    ["Source", /^https:\/\//.test(repo ?? "") ? el("a", { href: repo, target: "_blank", rel: "noopener noreferrer" }, repo.replace(/^https:\/\/(www\.)?(github\.com\/)?/, "")) : repo],
  ].filter(([, value]) => value);
  return rows.length ? el("dl", { className: "plugin-facts" }, ...rows.flatMap(([label, value]) => [el("dt", {}, label), el("dd", {}, value)])) : null;
}

function overview(plugin, list, model, servers) {
  const readme = model.text.get(`${plugin.path}/README.md`);
  const links = (title, names) => (names.length ? [el("h2", {}, title), plainRows(names.map((n) => pluginLink(n, list)))] : []);
  return [
    facts(plugin, servers),
    ...(plugin.tool?.usedBy.length ? [] : links("Needed by", plugin.neededBy)),
    readme ? el("div", { className: "md" }, ...markdown(withoutFrontmatter(readme).replace(/^\s*# .*\n/, ""), (src) => pictureUrl(plugin.path, src))) : null,
  ];
}

function pluginDetail(plugin, list, model, refresh, tab) {
  const tool = plugin.tool ? toolParts(plugin.tool, model, () => {}, refresh) : null;
  const pages = {
    overview: () => overview(plugin, list, model, tool?.servers ?? []),
    setup: tool?.turnOn,
    mcp: tool?.mcp,
    skills: tool?.skills,
    plugins: rowsPage("Plugins", plugin.needs.map((n) => pluginLink(n, list))),
    hooks: rowsPage("Hooks", plugin.hooks),
    agents: rowsPage("Agents", plugin.agents),
    commands: rowsPage("Commands", plugin.commands.map((c) => `/${plugin.name}:${c}`)),
    "roles-projects": tool?.usedBy,
    files: () => [...fileBox(model, `${plugin.path}/`, plugin.name, refresh, { start: "README.md", empty: "This plugin has no file." }), ...(tool ? tool.applyNote() : [])],
  };
  const tabs = TABS.filter(([id]) => pages[id]);
  const open = tabs.some(([id]) => id === tab) ? tab : "overview";
  return el("div", { className: "split-detail plugin-detail mode-panel" },
    el("div", { className: "detail-top" }, el("div", { className: "mode-head" },
      el("div", { className: "mode-head-text" },
        el("div", { className: "mode-title" }, el("h2", {}, plugin.label ?? plugin.name), typeTag(plugin), tool ? badge(tool.kind) : null),
        el("p", { className: "muted" }, plugin.description || "No description."))),
    el("nav", { className: "tabs", ariaLabel: `Parts of ${plugin.name}` }, ...tabs.map(([id, label]) => el("a", {
      className: `tab${id === open ? " active" : ""}`, href: tabHref(plugin, id), ariaCurrent: id === open ? "page" : null, dataset: { label },
    }, label)))),
    ...pages[open]().filter(Boolean));
}

function chipLinks(list, chosen) {
  const chip = (type, label, n) => {
    const on = (chosen ?? null) === type;
    return el("a", { className: `chip${on ? " active" : ""}`, href: type ? `#/plugins/type/${type}` : "#/plugins", ariaCurrent: on ? "page" : null }, `${label} (${n})`);
  };
  return [chip(null, "All", list.length), ...KINDS.map((k) => chip(k.type, k.name, list.filter((p) => p.kind === k).length))];
}

let query = "";
const rail = { query: "", type: null, folded: false };

addEventListener("hashchange", () => {
  if (location.hash.startsWith("#/plugins")) return;
  query = "";
  rail.query = "";
  rail.type = null;
});

const pluginSort = { key: "name", dir: 1, picked: false };
const COLUMNS = [
  { key: "name", label: "Plugin", value: (p) => p.label ?? p.name },
  { key: "type", label: "Type", value: (p) => p.kind.type },
  { key: "skills", label: "Skills", num: true, first: -1, value: (p) => p.skills },
  { key: "mcp", label: "MCP", num: true, first: -1, value: (p) => p.mcp.length },
  { key: "hooks", label: "Hooks", num: true, first: -1, value: (p) => p.hooks.length },
];
const fields = (plugin) => ({ name: plugin.label ?? plugin.name, text: `${plugin.label ? plugin.name : ""} ${plugin.description} ${plugin.kind.type}`.trim() });

const num = (label, n) => el("span", { className: `role-num${n ? "" : " zero"}` },
  el("span", { className: "visually-hidden" }, `${label}: `),
  el("span", { className: "role-value" }, String(n)));

function listRow(name, about, href, tag, parts) {
  const item = el("div", { className: "role-row", role: "listitem" },
    el("span", { className: "role-name" },
      el("span", { className: "role-line" }, el("a", { className: "role-open", href }, el("span", { className: "role-leaf" }, name))),
      el("span", { className: "role-about" }, about)),
    el("span", { className: "plugin-type" }, tag),
    num("Skills", parts.skills), num("MCP servers", parts.mcp), num("Hooks", parts.hooks));
  item.onclick = (event) => {
    if (!event.target.closest("a, button")) location.hash = href;
  };
  return item;
}

const outsideOf = (s) => ({ name: `@${s.name}`, label: s.name, description: "MCP server in an agent, not in the stack", kind: { type: "outside" }, skills: 0, mcp: [s], hooks: [] });


function roleStep(model, refresh, opener, plugin) {
  const id = `${plugin.name}@${plugin.registry}`;
  const modes = modesOf(model).filter((m) => !m.plugins.includes(id));
  const [, menu] = addMenu(`Add ${plugin.name} to a role`, modes.map((m) => ({ name: m.name, about: m.parent ? `Sub-role of ${m.parent}` : "Role" })), async (name) => {
    const mode = modes.find((m) => m.name === name);
    try {
      await postJson("api/stack/role/list", { role: mode.role.name, mode: mode.name, key: "plugins", names: [...mode.plugins, id], also: [] });
      await refresh(`Added ${plugin.name} to ${name}.`);
    } catch (error) {
      await refresh(`Cannot add ${plugin.name} to ${name}: ${error.message}`);
    }
  });
  menu.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    const box = opener.getBoundingClientRect();
    menu.style.setProperty("top", `${Math.round(box.bottom + 4)}px`);
    menu.style.setProperty("bottom", "auto");
    menu.style.setProperty("left", `${Math.round(Math.max(8, Math.min(box.left, innerWidth - 288)))}px`);
  });
  return menu;
}

function pluginAdd(model, refresh, className, text) {
  const steps = el("div");
  const toStack = async (plugin) => {
    toast(`Adding ${plugin.name} to your stack.`);
    try {
      await copyEntry(plugin);
    } catch (error) {
      toast(`Cannot add ${plugin.name}: ${error.message}`);
      return;
    }
    location.hash = hrefOf(plugin);
    await refresh(`Added ${plugin.name} to your stack.`);
  };
  const pick = (name, entry) => {
    const plugin = entry.from ? { ...entry, kind: "plugin", name: entry.from } : entry;
    if (!plugin.marketplace) return toStack(plugin);
    const menu = roleStep(model, refresh, opener, plugin);
    steps.replaceChildren(menu);
    menu.showPopover();
  };
  const more = async () => {
    const [plugins, servers] = await Promise.all([registryChoices("plugin"), registryChoices("mcp")]);
    return [...plugins, ...servers];
  };
  const [opener, menu] = addMenu("Add a plugin", [], pick,
    [{ label: "Create a new plugin", href: "#/plugins/new" }, { label: "Browse the registries", href: "#/registries" }], more);
  opener.className = className;
  opener.replaceChildren(...text);
  return [opener, menu, steps];
}

function pluginRail(list, selected, add) {
  const all = [...list, ...outsideServers(lastToolCheck()).map(outsideOf)];
  const typeOf = (p) => (p.kind.type === "outside" ? "tool" : p.kind.type);
  const types = [[null, "All"], ...KINDS.map((k) => [k.type, `${k.name}s`])].filter(([t]) => !t || all.some((p) => typeOf(p) === t));
  const chips = el("div", { className: "rail-chips", role: "group", ariaLabel: "Plugin type" });
  const rows = el("nav", { className: "rows split-list mode-rail plugin-rail", ariaLabel: "Plugins" });
  const search = el("input", { type: "search", value: rail.query, placeholder: "Find a plugin", ariaLabel: "Find a plugin", className: "search rail-search", spellcheck: false, dataset: { focusKey: "plugin-rail-search" } });
  const fill = () => {
    chips.replaceChildren(...types.map(([type, label]) => {
      const chip = el("button", { type: "button", className: `chip${rail.type === type ? " active" : ""}`, ariaPressed: String(rail.type === type) }, label);
      chip.onclick = () => {
        rail.type = type;
        fill();
      };
      return chip;
    }));
    const shown = all.filter((p) => !rail.type || typeOf(p) === rail.type);
    const found = rail.query.trim() ? findAll(shown, rail.query.trim(), fields) : sortBy(shown, { key: "name", dir: 1 }, COLUMNS);
    rows.replaceChildren(...found.map((p) => el("a", { className: `row${p.name === selected ? " active" : ""}`, href: hrefOf(p), ariaCurrent: p.name === selected ? "page" : null },
      el("span", {}, p.label ?? p.name), el("span", { className: "rail-type" }, typeOf(p) === "other" ? "" : typeOf(p)))),
    ...(found.length ? [] : [el("p", { className: "muted rail-none" }, "No plugin matches.")]), ...add);
  };
  search.oninput = () => {
    rail.query = search.value;
    fill();
  };
  fill();
  return el("div", { className: "plugin-rail-body", id: "plugin-rail" }, search, chips, rows);
}

function rolePage(model, refresh, plugin, tab, list) {
  if (plugin.kind.type !== "role") return null;
  const modes = modesOf(model);
  const mode = modes.find((m) => m.name === (plugin.label ?? plugin.name));
  return mode ? modePanel(model, modes, mode, tab, refresh, { href: (id) => `${hrefOf(plugin)}${id ? `/${id}` : ""}`, use: false, lead: ["overview", "Overview", () => overview(plugin, list, model, [])] }) : null;
}

function detailPage(model, refresh, list, name, tab) {
  const plugin = list.find((p) => p.name === name);
  const panel = name.startsWith("@") ? outsideDetail(name.slice(1), () => {})
    : plugin ? rolePage(model, refresh, plugin, tab, list) ?? pluginDetail(plugin, list, model, refresh, tab)
      : el("div", { className: "split-detail" }, el("h2", {}, name), el("p", { className: "muted" }, "The marketplace has no plugin with this name."));
  const fold = el("button", { type: "button", className: "icon-button rail-fold" }, icon("panel"));
  fold.setAttribute("aria-controls", "plugin-rail");
  const tail = pluginAdd(model, refresh, "small crumb-tail", [icon("plus"), "Add plugin"]);
  const split = el("div", { className: "split roles-split" },
    el("div", { className: "rail-col" }, el("div", { className: "rail-head" }, el("span", {}, "Plugins"), el("div", { className: "rail-tools" }, fold)), pluginRail(list, name, pluginAdd(model, refresh, "row new-row", [el("span", {}, icon("plus"), "Add plugin")]))),
    panel);
  const setFold = () => {
    split.classList.toggle("folded", rail.folded);
    fold.ariaExpanded = String(!rail.folded);
    fold.ariaLabel = rail.folded ? "Show the plugin list" : "Hide the plugin list";
    fold.title = fold.ariaLabel;
  };
  fold.onclick = () => {
    rail.folded = !rail.folded;
    setFold();
  };
  setFold();
  return [el("h1", { className: "visually-hidden" }, "Plugins"), ...tail, split];
}

export function newToolPage(refresh) {
  const form = newToolForm(refresh);
  return [el("h1", { id: "new-tool" }, "New tool"), ...form.nodes.slice(1)];
}

export function pluginsArea(model, refresh, type = null, selected = null, tab = null) {
  const list = pluginList(model);
  if (selected) return detailPage(model, refresh, list, selected, tab);
  const chosen = KINDS.some((k) => k.type === type) ? type : null;
  const shown = chosen ? list.filter((p) => p.kind.type === chosen) : list;
  const untyped = list.filter((p) => !p.typed).length;
  const rows = el("div", { role: "list", ariaLabel: "Plugins" });
  const head = el("div", { className: "role-row role-head" });
  const chips = el("nav", { className: "chips", ariaLabel: "Plugin type" });
  const count = el("p", { className: "meta search-count", role: "status" });
  const search = el("input", { type: "search", value: query, placeholder: "Find a plugin", ariaLabel: "Find a plugin", className: "search", spellcheck: false, dataset: { focusKey: "plugin-search" } });
  const fill = () => {
    const q = search.value.trim();
    const matching = findAll(list, q, fields);
    const found = findAll(shown, q, fields);
    chips.replaceChildren(...chipLinks(matching, chosen));
    const outside = chosen === null || chosen === "tool" ? byName(outsideServers(lastToolCheck()), q).map(outsideOf) : [];
    const order = (items) => (q && !pluginSort.picked ? items : sortBy(items, pluginSort, COLUMNS));
    const family = (items) => (items.length ? [el("div", { className: "role-family", role: "none" }, ...order(items).map((p) =>
      listRow(p.label ?? p.name, firstSentence(p.description) || "No description.", hrefOf(p, chosen), p.kind.type === "outside" ? badge("outside", "type") : typeTag(p), { skills: p.skills, mcp: p.mcp.length, hooks: p.hooks.length })))] : []);
    head.replaceChildren(...sortHeads(COLUMNS, pluginSort, fill));
    rows.replaceChildren(...family(found), ...family(outside),
      ...(found.length + outside.length ? [] : [el("p", { className: "muted" }, "No plugin matches.")]));
    count.textContent = q ? `${found.length} of ${shown.length} plugins shown.` : "";
  };
  search.oninput = () => {
    query = search.value;
    fill();
  };
  fill();
  return [
    el("h1", {}, "Plugins"),
    untyped ? el("p", { className: "meta warn" }, `${untyped === 1 ? "1 plugin has" : `${untyped} plugins have`} no plugin-type in plugin.json, so whystack uses the folder.`) : null,
    el("div", { className: "plugin-bar" }, chips, search, ...pluginAdd(model, refresh, "plugin-add", [icon("plus"), "Add plugin"])),
    count,
    el("div", { className: "role-list plugin-list" },
      head,
      rows,
      el("a", { className: "role-add", href: "#/plugins/new" }, icon("plus"), "New tool")),
  ];
}
