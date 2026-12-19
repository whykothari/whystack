import { el, icon, badge } from "./dom.js";
import { toolPage, outsideServers, newToolForm } from "./edit.js";
import { lastToolCheck } from "./manage.js";

const CLAUDE = ".claude-plugin/marketplace.json";
const CODEX = ".agents/plugins/marketplace.json";
const EXTENSION = "com.whykothari.whystack";
const KINDS = [
  { type: "role", folder: "roles", name: "Role" },
  { type: "tool", folder: "plugins", name: "Tool" },
  { type: "hook", folder: "hooks", name: "Hook" },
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

const hrefOf = (plugin, type = null) => `#/plugins/${type ? `type/${type}/` : ""}${encodeURIComponent(plugin.name)}`;

const typeTag = (plugin) => badge(plugin.kind.type === "other" ? "no type" : plugin.kind.type, "type");

function nameLinks(names, list) {
  return el("span", {}, ...names.flatMap((n, i) => {
    const target = list.find((p) => p.name === n);
    return [i ? ", " : "", target ? el("a", { href: hrefOf(target) }, n) : n];
  }));
}

function linkLine(label, names, list) {
  if (!names.length) return null;
  if (names.length <= 4) return el("p", { className: "meta" }, `${label} `, nameLinks(names, list));
  return el("details", { className: "meta more" }, el("summary", {}, `${label} ${names.length} plugins`), nameLinks(names, list));
}

const harness = (plugin) => (plugin.codex ? "Claude and Codex" : "Claude only");

function pluginDetail(plugin, list, sameHarness) {
  const parts = [
    plugin.skills ? badge(count(plugin.skills, "skill")) : null,
    plugin.mcp.length ? badge(count(plugin.mcp.length, "MCP server")) : null,
    plugin.hooks.length ? badge(count(plugin.hooks.length, "hook")) : null,
    plugin.commands ? badge(count(plugin.commands, "command")) : null,
    plugin.agents ? badge(count(plugin.agents, "agent")) : null,
  ].filter(Boolean);
  const missing = plugin.needs.filter((n) => !list.some((p) => p.name === n));
  if (missing.length) parts.push(badge(`${count(missing.length, "needed plugin")} missing`, "accent"));
  const role = plugin.kind.type === "role";
  return el("div", { className: "split-detail plugin-detail" },
    el("div", { className: "product-head" }, el("h2", {}, plugin.name), typeTag(plugin)),
    el("p", { className: "muted" }, plugin.description || "No description."),
    el("div", { className: "badges" }, ...(parts.length ? parts : [badge("no parts yet")])),
    linkLine("Needs", plugin.needs, list),
    linkLine("Needed by", plugin.neededBy, list),
    sameHarness ? null : el("p", { className: "meta" }, harness(plugin)),
    role ? el("div", { className: "button-row" }, el("a", { className: "button", href: `#/roles/${encodeURIComponent(plugin.folder)}` }, "Open the role")) : null);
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

function chipLinks(list, chosen) {
  const chip = (type, label, n) => {
    const on = (chosen ?? null) === type;
    return el("a", { className: `chip${on ? " active" : ""}`, href: type ? `#/plugins/type/${type}` : "#/plugins", ariaCurrent: on ? "page" : null }, `${label} (${n})`);
  };
  return [chip(null, "All", list.length), ...KINDS.map((k) => chip(k.type, k.name, list.filter((p) => p.kind === k).length))];
}

let query = "";
addEventListener("hashchange", () => {
  if (!location.hash.startsWith("#/plugins")) query = "";
});

function searchText(plugin) {
  return `${plugin.name} ${plugin.description} ${plugin.kind.type}`.toLowerCase();
}

export function pluginsArea(model, refresh, type = null, selected = null) {
  const list = pluginList(model);
  const chosen = KINDS.some((k) => k.type === type) ? type : null;
  const shown = chosen ? list.filter((p) => p.kind.type === chosen) : list;
  const withTools = chosen === null || chosen === "tool";
  const pick = selected ?? shown[0]?.name ?? null;
  const sameHarness = list.length > 0 && list.every((p) => p.codex === list[0].codex);
  const untyped = list.filter((p) => !p.typed).length;
  const form = withTools ? newToolForm(refresh) : null;
  const rows = el("nav", { className: "rows split-list", ariaLabel: "Plugins" });
  const chips = el("nav", { className: "chips filter", ariaLabel: "Plugin type" });
  const count = el("p", { className: "meta search-count", role: "status" });
  const search = el("input", { type: "search", value: query, placeholder: "Find a plugin", ariaLabel: "Find a plugin", className: "search", spellcheck: false, dataset: { focusKey: "plugin-search" } });
  const row = (id, label, tag) => el("a", { className: id === pick ? "row active" : "row", href: hrefOf({ name: id }, chosen), ariaCurrent: id === pick ? "page" : null }, el("span", {}, label), tag);
  const fill = (data = lastToolCheck()) => {
    const q = search.value.trim().toLowerCase();
    const matching = list.filter((p) => !q || searchText(p).includes(q));
    const found = shown.filter((p) => matching.includes(p));
    chips.replaceChildren(...chipLinks(matching, chosen));
    const outside = withTools ? outsideServers(data).filter((s) => !q || s.name.toLowerCase().includes(q)) : [];
    rows.replaceChildren(
      ...found.map((p) => row(p.name, p.name, typeTag(p))),
      ...(outside.length ? [el("div", { className: "row group-head" }, el("span", {}, "Not in the stack")), ...outside.map((s) => row(`@${s.name}`, s.name, null))] : []),
      ...(found.length + outside.length ? [] : [el("div", { className: "row empty" }, el("span", { className: "muted" }, "No plugin matches."))]));
    count.textContent = q ? `${found.length} of ${shown.length} plugins shown.` : "";
  };
  search.oninput = () => {
    query = search.value;
    fill();
  };
  fill();
  const plugin = list.find((p) => p.name === pick);
  const detail = (pick && toolPage(model, refresh, pick, plugin ? [typeTag(plugin)] : [], (data) => fill(data)))
    ?? (plugin ? pluginDetail(plugin, list, sameHarness)
      : el("div", { className: "split-detail" }, el("h2", {}, pick ?? "No plugins"), el("p", { className: "muted" }, pick ? "The marketplace has no plugin with this name." : "The marketplace lists no plugins.")));
  return [
    el("h1", {}, "Plugins"),
    el("p", { className: "muted" }, "What Claude or Codex installs. A role is a mode for a project. A tool holds the skills and MCP servers for one outside program. A hook runs when an agent event occurs. A mod changes Claude Code itself. Pick one to see it."),
    sameHarness ? el("p", { className: "meta" }, list[0].codex ? "All plugins work in Claude and Codex." : "All plugins work in Claude only.") : null,
    untyped ? el("p", { className: "meta warn" }, `${untyped === 1 ? "1 plugin has" : `${untyped} plugins have`} no plugin-type in plugin.json, so whystack uses the folder.`) : null,
    chips,
    el("div", { className: "button-row" }, search, form ? el("button", { type: "button", onclick: () => {
      document.getElementById("new-tool")?.scrollIntoView({ block: "start" });
      form.focus();
    } }, icon("plus"), "New tool") : null),
    count,
    el("div", { className: "split gap" }, rows, detail),
    ...(form ? form.nodes : []),
    el("h2", {}, "About plugins"),
    anatomy(),
    el("p", { className: "meta" }, "From .claude-plugin/marketplace.json. The type comes from extensions.\"com.whykothari.whystack\".\"plugin-type\" in each plugin.json. Codex plugins have no dependencies, so in Codex you turn on each needed plugin yourself."),
  ];
}
