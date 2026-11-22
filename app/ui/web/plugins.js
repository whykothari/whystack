import { el, badge } from "./dom.js";

// Plugins: what Claude and Codex install. Each one comes from the marketplace, and its folder says what it holds.

const CLAUDE = ".claude-plugin/marketplace.json";
const CODEX = ".agents/plugins/marketplace.json";
const KINDS = [
  { folder: "roles", name: "Roles", one: "role", page: "roles" },
  { folder: "tools", name: "Tools", one: "tool", page: "tools" },
  { folder: "mods", name: "Mods", one: "mod", page: null },
];

function json(text) {
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

// A mod hooks file names modules. A standard hooks file names events.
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
    const kind = KINDS.find((k) => k.folder === base) ?? { name: "Other", one: "plugin", page: null };
    const owner = base === "roles" ? model.roles.find((r) => r.name === name) : base === "tools" ? model.tools.find((t) => t.name === name) : null;
    const manifest = json(model.text.get(`${folder}/.claude-plugin/plugin.json`) ?? model.text.get(`${folder}/plugin.json`));
    return {
      name: entry.name,
      folder: name,
      kind,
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
  return plugin.kind.page ? `#/${plugin.kind.page}/${plugin.folder}` : null;
}

function nameLinks(names, list) {
  return el("span", {}, ...names.flatMap((n, i) => {
    const target = list.find((p) => p.name === n);
    const href = target && hrefOf(target);
    return [i ? ", " : "", href ? el("a", { href }, n) : n];
  }));
}

// A short list shows in a line. A long one shows its count, and the names open on a click, so the cards stay easy to scan.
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
  // A filled badge asks for an action, so it shows only when a needed plugin is not in the marketplace.
  const missing = plugin.needs.filter((n) => !list.some((p) => p.name === n));
  if (missing.length) parts.push(badge(`${count(missing.length, "needed plugin")} missing`, "accent"));
  const href = hrefOf(plugin);
  // The card is not one link: it holds links to other plugins, and a link in a link breaks keyboard and screen reader use.
  return el("div", { className: "card plugin-card" },
    el("h3", {}, href ? el("a", { href }, plugin.name) : plugin.name),
    el("p", { className: "muted" }, plugin.description || "No description."),
    el("div", { className: "badges" }, ...(parts.length ? parts : [badge("no parts yet")])),
    linkLine("Needs", plugin.needs, list),
    linkLine("Needed by", plugin.neededBy, list),
    sameHarness ? null : el("p", { className: "meta" }, harness(plugin)));
}

// The parts that a plugin can hold, and the one part that it cannot. It is closed at first, so the plugins come first.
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

export function pluginsArea(model) {
  const list = pluginList(model);
  // When every plugin works in the same agents, one line says so, not each card.
  const sameHarness = list.length > 0 && list.every((p) => p.codex === list[0].codex);
  const groups = KINDS.map((kind) => ({ kind, plugins: list.filter((p) => p.kind === kind) })).filter((g) => g.plugins.length);
  return [
    el("h1", {}, "Plugins"),
    el("p", { className: "muted" }, "What Claude or Codex installs. A tool plugin holds the skills and MCP servers for one outside program."),
    sameHarness ? el("p", { className: "meta" }, list[0].codex ? "All plugins work in Claude and Codex." : "All plugins work in Claude only.") : null,
    ...(list.length
      ? groups.flatMap(({ kind, plugins }) => [
        el("h2", {}, `${kind.name} (${plugins.length})`),
        el("div", { className: "grid plugins" }, ...plugins.map((p) => pluginCard(p, list, sameHarness))),
      ])
      : [el("p", {}, "The marketplace lists no plugins.")]),
    el("h2", {}, "About plugins"),
    anatomy(),
    el("p", { className: "meta" }, "From .claude-plugin/marketplace.json. Codex plugins have no dependencies, so in Codex you turn on each needed plugin yourself."),
  ];
}
