import { el, icon, badge } from "./dom.js";
import { toolPage, outsideSection, newToolForm } from "./edit.js";

const CLAUDE = ".claude-plugin/marketplace.json";
const CODEX = ".agents/plugins/marketplace.json";
const EXTENSION = "com.whykothari.whystack";
const KINDS = [
  { type: "role", folder: "roles", name: "Role" },
  { type: "tool", folder: "tools", name: "Tool" },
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

const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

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
  const codex = new Set((json(model.text.get(CODEX))?.plugins ?? []).map((p) => p.name));
  const list = (json(model.text.get(CLAUDE))?.plugins ?? []).map((entry) => {
    const folder = String(entry.source ?? "").replace(/^\.\/(stack\/)?/, "");
    const [base, name] = folder.split("/");
    const manifest = json(model.text.get(`${folder}/.claude-plugin/plugin.json`) ?? model.text.get(`${folder}/plugin.json`));
    const typed = KINDS.find((k) => k.type === manifest?.extensions?.[EXTENSION]?.["plugin-type"]);
    const kind = typed ?? KINDS.find((k) => k.folder === base) ?? OTHER;
    const owner = kind.type === "role" ? model.roles.find((r) => r.name === name) : kind.type === "tool" ? model.tools.find((t) => t.name === name) : null;
    return {
      name: entry.name,
      folder: name,
      kind,
      typed: Boolean(typed),
      tool: kind.type === "tool" ? owner : null,
      description: entry.description ?? manifest?.description ?? "",
      skills: owner?.skills.length ?? 0,
      mcp: owner?.mcpServers ?? [],
      hooks: hookParts(model.text.get(`${folder}/hooks/hooks.json`)),
      commands: files(paths, folder, "commands", ".md").length,
      agents: files(paths, folder, "agents", ".md").length,
      needs: (entry.dependencies ?? []).map((d) => (typeof d === "string" ? d : d.name)),
      codex: codex.has(entry.name),
    };
  });
  for (const plugin of list) plugin.neededBy = list.filter((p) => p.needs.includes(plugin.name)).map((p) => p.name);
  return list;
}

function hrefOf(plugin) {
  if (plugin.kind.type === "role") return `#/roles/${encodeURIComponent(plugin.folder)}`;
  if (plugin.tool) return `#/plugins/${encodeURIComponent(plugin.name)}`;
  return null;
}

const typeTag = (plugin) => badge(plugin.kind.type === "other" ? "no type" : plugin.kind.type, "type");


function nameLinks(names, list) {
  return el("span", {}, ...names.flatMap((n, i) => {
    const target = list.find((p) => p.name === n);
    const href = target && hrefOf(target);
    return [i ? ", " : "", href ? el("a", { href }, n) : n];
  }));
}

function linkLine(label, names, list) {
  if (!names.length) return null;
  if (names.length <= 4) return el("p", { className: "meta" }, `${label} `, nameLinks(names, list));
  return el("details", { className: "meta more" }, el("summary", {}, `${label} ${names.length} plugins`), nameLinks(names, list));
}

const harness = (plugin) => (plugin.codex ? "Claude and Codex" : "Claude only");

function pluginCard(plugin, list, sameHarness) {
  const parts = [
    plugin.skills ? badge(count(plugin.skills, "skill")) : null,
    plugin.mcp.length ? badge(count(plugin.mcp.length, "MCP server")) : null,
    plugin.hooks.length ? badge(count(plugin.hooks.length, "hook")) : null,
    plugin.commands ? badge(count(plugin.commands, "command")) : null,
    plugin.agents ? badge(count(plugin.agents, "agent")) : null,
  ].filter(Boolean);
  const missing = plugin.needs.filter((n) => !list.some((p) => p.name === n));
  if (missing.length) parts.push(badge(`${count(missing.length, "needed plugin")} missing`, "accent"));
  const href = hrefOf(plugin);
  return el("div", { className: "card plugin-card" },
    el("div", { className: "plugin-head" }, el("h3", {}, href ? el("a", { href }, plugin.name) : plugin.name), typeTag(plugin)),
    el("p", { className: "muted" }, plugin.description || "No description."),
    el("div", { className: "badges" }, ...(parts.length ? parts : [badge("no parts yet")])),
    linkLine("Needs", plugin.needs, list),
    linkLine("Needed by", plugin.neededBy, list),
    sameHarness ? null : el("p", { className: "meta" }, harness(plugin)));
}

function anatomy() {
  const part = (title, text) => el("div", { className: "part" }, el("strong", {}, title), el("span", { className: "muted" }, text));
  return el("details", { className: "more" }, el("summary", {}, "How a plugin is built"), el("div", { className: "anatomy" },
    el("div", { className: "parts" },
      part("Skills", "SKILL.md folders"),
      part("MCP servers", "mcp.json, often for a tool"),
      part("Hooks", "hooks/hooks.json"),
      part("Commands and agents", "commands/, agents/"),
      part("Other plugins", "dependencies in the marketplace")),
    el("div", { className: "arrow", ariaHidden: "true" }, "→"),
    el("div", { className: "part whole" }, el("strong", {}, "Plugin"), el("span", { className: "muted" }, "one folder and one marketplace entry")),
    el("div", { className: "part outside" }, el("strong", {}, "Not in a plugin: permissions"),
      el("span", { className: "muted" }, "Each computer keeps its own. The stack does not set them."))));
}

function filterChips(list, chosen) {
  const chip = (type, label, n) => {
    const on = (chosen ?? null) === type;
    return el("a", { className: `chip${on ? " active" : ""}`, href: type ? `#/plugins/type/${type}` : "#/plugins", ariaCurrent: on ? "page" : null }, `${label} (${n})`);
  };
  return el("nav", { className: "chips filter", ariaLabel: "Plugin type" },
    chip(null, "All", list.length),
    ...KINDS.map((k) => chip(k.type, k.name, list.filter((p) => p.kind === k).length)));
}

let query = "";

function searchText(plugin) {
  return `${plugin.name} ${plugin.description} ${plugin.kind.type}`.toLowerCase();
}

export function roleHref(model, name) {
  const plugin = pluginList(model).find((p) => p.name === name);
  return plugin?.kind.type === "role" ? hrefOf(plugin) : null;
}

export function pluginsArea(model, refresh, type = null) {
  const list = pluginList(model);
  const chosen = KINDS.some((k) => k.type === type) ? type : null;
  const shown = chosen ? list.filter((p) => p.kind.type === chosen) : list;
  const sameHarness = list.length > 0 && list.every((p) => p.codex === list[0].codex);
  const untyped = list.filter((p) => !p.typed).length;
  const form = chosen === "tool" ? newToolForm(refresh) : null;
  const cards = shown.map((p) => ({ text: searchText(p), node: pluginCard(p, list, sameHarness) }));
  const count = el("p", { className: "meta search-count", role: "status" });
  const search = el("input", { type: "search", value: query, placeholder: "Find a plugin", ariaLabel: "Find a plugin", className: "search", spellcheck: false });
  const filter = () => {
    const q = search.value.trim().toLowerCase();
    let n = 0;
    for (const card of cards) {
      card.node.hidden = Boolean(q) && !card.text.includes(q);
      if (!card.node.hidden) n += 1;
    }
    count.textContent = q ? (n ? `${n} of ${cards.length} plugins shown.` : "No plugin matches.") : "";
  };
  search.oninput = () => {
    query = search.value;
    filter();
  };
  filter();
  return [
    el("div", { className: "section-head page-head" }, el("h1", {}, "Plugins"),
      form ? el("a", { className: "button", href: "#new-tool", onclick: (event) => {
        event.preventDefault();
        document.getElementById("new-tool")?.scrollIntoView({ block: "start" });
        form.focus();
      } }, icon("plus"), "New tool") : null),
    el("p", { className: "muted" }, "What Claude or Codex installs. A role is a mode for a project. A tool holds the skills and MCP servers for one outside program. A mod changes Claude Code itself."),
    sameHarness ? el("p", { className: "meta" }, list[0].codex ? "All plugins work in Claude and Codex." : "All plugins work in Claude only.") : null,
    untyped ? el("p", { className: "meta warn" }, `${untyped === 1 ? "1 plugin has" : `${untyped} plugins have`} no plugin-type in plugin.json, so whystack uses the folder.`) : null,
    filterChips(list, chosen),
    list.length ? search : null,
    count,
    list.length
      ? el("div", { className: "grid plugins" }, ...cards.map((c) => c.node))
      : el("p", {}, "The marketplace lists no plugins."),
    ...(form ? [...outsideSection(), ...form.nodes] : []),
    el("h2", {}, "About plugins"),
    anatomy(),
    el("p", { className: "meta" }, "From .claude-plugin/marketplace.json. The type comes from extensions.\"com.whykothari.whystack\".\"plugin-type\" in each plugin.json. Codex plugins have no dependencies, so in Codex you turn on each needed plugin yourself."),
  ];
}

export function pluginPage(model, refresh, name) {
  const plugin = pluginList(model).find((p) => p.name === name);
  const head = plugin ? [typeTag(plugin)] : [];
  const detail = toolPage(model, refresh, name, head);
  if (detail) return [detail];
  return [
    el("h1", {}, name),
    plugin ? el("div", { className: "badges" }, ...head) : null,
    el("p", { className: "muted" }, plugin ? plugin.description || "No description." : "The marketplace has no plugin with this name."),
    el("p", {}, el("a", { href: "#/plugins" }, "All plugins")),
  ];
}
