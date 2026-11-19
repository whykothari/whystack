import { el, badge, loadBadge, pre, field, openInspector } from "./dom.js";
import { headings, lineCount, skillLoad } from "./model.js";
import { changeBadge } from "./dev.js";

// The dev view passes what changed since the Before branch, and links to the file and diff pages.
// Other views pass nothing, and the screens show no change marks.
const NO_CHANGES = { folder: () => null, file: () => null, before: null, dev: false };
let changes = NO_CHANGES;

export function setChanges(diff) {
  changes = diff ?? NO_CHANGES;
}

const KINDS = [
  ["role", "Role skill", "Loads by itself and routes to its sub-roles."],
  ["sub-role", "Sub-roles", "Load when you call them or when the role reads them."],
  ["task", "Task skills", "One job each."],
  ["tool", "Tool skills", "How to use one outside program or service."],
];

function plural(n, word) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

function loadSummary(skills) {
  const auto = skills.filter((s) => skillLoad(s) === "auto").length;
  return `${plural(skills.length, "skill")}, ${auto} auto, ${skills.length - auto} on call`;
}

function card(props, title, ...rest) {
  const tag = props.href ? "a" : "button";
  return el(tag, { className: "card", ...(tag === "button" ? { type: "button" } : {}), ...props }, el("h3", {}, title), ...rest);
}

function meta(text) {
  return el("p", { className: "meta" }, text);
}

function preview(value) {
  if (Array.isArray(value)) return `[${plural(value.length, "item")}]`;
  if (value && typeof value === "object") return `{${plural(Object.keys(value).length, "key")}}`;
  return JSON.stringify(value);
}

function showDoc(path, text) {
  const outline = headings(text);
  openInspector(
    path.split("/").pop(),
    field("Path", path),
    field("Lines", String(lineCount(text))),
    outline.length ? el("h4", {}, "Outline") : el("h4", {}, "Start of the file"),
    outline.length
      ? el("ul", { className: "outline" }, ...outline.map((h) => el("li", { className: `h${h.indexOf(" ")}` }, h.replace(/^#+ /, ""))))
      : pre(text.split("\n").slice(0, 12).join("\n")),
    changes.dev ? fileButtons(path) : null,
  );
}

export function showSkill(skill) {
  openInspector(
    skill.name,
    el("div", { className: "badges" }, badge(skill.kind), loadBadge(skillLoad(skill))),
    el("p", {}, skill.description || "No description."),
    field("Claude", skill.claude === "auto" ? "loads by itself" : "loads on call"),
    field("Codex", skill.codex === "auto" ? "loads by itself" : "loads on call"),
    skill.claude !== skill.codex ? el("p", { className: "warn" }, "Claude and Codex load it differently. whystack check flags this.") : null,
    field("Path", skill.folder),
    field("SKILL.md", plural(skill.lines, "line")),
    changes.dev ? fileButtons(`${skill.folder}SKILL.md`) : null,
    skill.config ? el("h4", {}, `Config: ${skill.config.name}.toml`) : null,
    skill.config ? pre(skill.config.text || "(empty)") : null,
    el("h4", {}, `Files (${skill.files.length})`),
    el("ul", { className: "files" }, ...skill.files.map((file) => el("li", {}, file))),
  );
}

function fileButtons(path) {
  const status = changes.file(path);
  return el("div", { className: "button-row gap" },
    el("a", { className: "button", href: `#/file/${path}` }, "Open file"),
    status ? el("a", { className: "button", href: `#/diff/${path}` }, "Show diff") : null);
}

function showConfigs(role) {
  openInspector(
    `${role.name} config`,
    el("p", { className: "muted" }, "whystack use merges the role file with one sub-role file. Keys in the sub-role file win. Lists replace."),
    ...role.configs.flatMap((config) => [el("h4", {}, `${config.name}.toml`), pre(config.text || "(empty)")]),
  );
}

function showJsonFile(title, file, extra) {
  openInspector(
    title,
    ...(extra ?? []),
    file?.error ? el("p", { className: "warn" }, `Not valid JSON: ${file.error}`) : null,
    file?.value ? pre(JSON.stringify(file.value, null, 2)) : null,
  );
}

function overview(model) {
  const { roles, tools, claude, codex, stack, docs, styles } = model;
  return [
    el("h1", {}, "Stack"),
    el("p", { className: "muted" }, "Roles, tools, skills, and agent config. Click one for detail."),
    el("h2", {}, "Roles"),
    el("div", { className: "grid" }, ...roles.map((role) => {
      const subRoles = role.skills.filter((s) => s.kind === "sub-role").length;
      return card(
        { href: `#/stack/role/${encodeURIComponent(role.name)}` },
        el("span", { className: "title-row" }, role.name, changeBadge(changes.folder(`roles/${role.name}/`))),
        el("p", { className: "clamp" }, role.description || "No description."),
        meta(loadSummary(role.skills)),
        subRoles ? meta(plural(subRoles, "sub-role")) : meta("Shared by every role"),
      );
    }), ...removedRoles(model).map((role) => el("div", { className: "card removed" }, el("h3", {}, el("span", { className: "title-row" }, role.name, changeBadge("D")))))),
    el("h2", {}, "Tools"),
    el("p", { className: "muted small-text" }, "Skills and MCP servers for one outside program each. A role uses a tool when it lists it as a dependency."),
    tools.length
      ? el("div", { className: "grid" }, ...tools.map((tool) => card(
        { href: `#/stack/tool/${encodeURIComponent(tool.name)}` },
        el("span", { className: "title-row" }, tool.name, changeBadge(changes.folder(`tools/${tool.name}/`))),
        el("p", { className: "clamp" }, tool.description || "No description."),
        meta(loadSummary(tool.skills)),
        meta(tool.usedBy.length ? `Used by ${tool.usedBy.join(", ")}` : "No role uses it"),
      )))
      : el("p", { className: "muted" }, "This branch has no tools."),
    el("h2", {}, "Agent config"),
    el("div", { className: "grid" },
      stack ? card({ href: "#/stack/agents" }, el("span", { className: "title-row" }, "Agent stack", changeBadge(changes.file(stack.path))), el("p", { className: "clamp" }, "One config for Claude and Codex. whystack link unpacks it."), meta(`${stack.generic.length} shared sections, ${stack.harness.length} harness sections`)) : null,
      claude ? card({ href: "#/stack/claude" }, el("span", { className: "title-row" }, "Claude settings", changeBadge(changes.file(claude.path))), meta(claude.error ? "Not valid JSON" : plural(Object.keys(claude.value).length, "key"))) : null,
      codex ? card({ href: "#/stack/codex" }, el("span", { className: "title-row" }, "Codex config", changeBadge(changes.file(codex.path))), meta(`${codex.sections.length} keys and tables`)) : null,
      ...docs.map((doc) => card({ onclick: () => showDoc(doc.path, doc.text) }, el("span", { className: "title-row" }, doc.path.replace(/^agents\//, ""), changeBadge(changes.file(doc.path))), meta(plural(lineCount(doc.text), "line"))))),
    el("h2", {}, "Styles"),
    el("div", { className: "grid" }, ...styles.map((style) =>
      card({ onclick: () => showDoc(style.path, style.text) }, el("span", { className: "title-row" }, style.name, changeBadge(changes.file(style.path))), el("p", { className: "clamp" }, style.description)))),
  ];
}

function pluginCards(owner) {
  const servers = owner.mcpServers.length;
  return [
    owner.plugin ? card({ onclick: () => showJsonFile("plugin.json", owner.plugin) }, "plugin.json", meta(owner.plugin.value ? `${owner.plugin.value.name} ${owner.plugin.value.version ?? ""}` : "Not valid JSON")) : null,
    owner.mcp ? card({ onclick: () => showJsonFile("mcp.json", owner.mcp, [el("p", {}, servers ? `MCP servers: ${owner.mcpServers.join(", ")}` : "No MCP servers.")]) }, "MCP servers", meta(String(servers))) : null,
  ];
}

function skillSections(owner) {
  return KINDS.flatMap(([kind, title, line]) => {
    const skills = owner.skills.filter((s) => s.kind === kind);
    if (!skills.length) return [];
    return [
      el("h2", {}, title),
      el("p", { className: "muted small-text" }, line),
      el("div", { className: "chips" }, ...skills.map((skill) =>
        el("button", { type: "button", className: "chip", onclick: () => showSkill(skill) }, skill.name, loadBadge(skillLoad(skill)), changeBadge(changes.folder(skill.folder))))),
    ];
  });
}

function toolLinks(names) {
  return el("div", { className: "chips" }, ...names.map((name) =>
    el("a", { className: "chip", href: `#/stack/tool/${encodeURIComponent(name)}` }, name)));
}

function toolPage(tool) {
  return [
    el("h1", {}, tool.name),
    el("p", { className: "muted" }, tool.description || "No description."),
    el("div", { className: "grid small" }, ...pluginCards(tool)),
    meta(loadSummary(tool.skills)),
    ...skillSections(tool),
    el("h2", {}, "Used by"),
    tool.usedBy.length
      ? el("div", { className: "chips" }, ...tool.usedBy.map((name) => el("a", { className: "chip", href: `#/stack/role/${encodeURIComponent(name)}` }, name)))
      : el("p", { className: "muted" }, "No role lists this tool in its dependencies."),
  ];
}

function rolePage(role) {
  return [
    el("h1", {}, role.name),
    el("p", { className: "muted" }, role.description || "No description."),
    el("div", { className: "grid small" },
      role.configs.length ? card({ onclick: () => showConfigs(role) }, "Config", meta(plural(role.configs.length, "file"))) : null,
      ...pluginCards(role)),
    meta(loadSummary(role.skills)),
    ...skillSections(role),
    ...(role.tools.length ? [el("h2", {}, "Tools"), el("p", { className: "muted small-text" }, "Installed with this role. Click one for its skills."), toolLinks(role.tools)] : []),
    ...removedSection(role),
  ];
}

function removedRoles(model) {
  if (!changes.before) return [];
  return changes.before.roles.filter((r) => !model.roles.some((n) => n.name === r.name));
}

function removedSection(role) {
  const before = changes.before?.roles.find((r) => r.name === role.name);
  const names = before ? before.skills.filter((s) => !role.skills.some((n) => n.name === s.name)).map((s) => s.name) : [];
  if (!names.length) return [];
  return [
    el("h2", {}, "Removed"),
    el("div", { className: "chips" }, ...names.map((name) => el("span", { className: "chip static removed" }, name, changeBadge("D")))),
  ];
}

function claudePage(claude) {
  if (claude.error) return [el("h1", {}, "Claude settings"), el("p", { className: "warn" }, `Not valid JSON: ${claude.error}`)];
  return [
    el("h1", {}, "Claude settings"),
    el("p", { className: "muted" }, `${claude.path}: only the keys you chose. Click a key for its full value.`),
    el("div", { className: "rows" }, ...Object.entries(claude.value).map(([key, value]) =>
      el("button", { type: "button", className: "row", onclick: () => openInspector(key, pre(JSON.stringify(value, null, 2))) },
        el("span", {}, key), el("span", { className: "muted" }, preview(value))))),
  ];
}

const HARNESS_NAMES = { claude: "Claude", codex: "Codex" };

function targetBadges(targets) {
  const names = Object.keys(targets);
  const badges = names.length ? names.map((h) => badge(HARNESS_NAMES[h])) : [badge("not unpacked", "warning")];
  return el("span", { className: "badges inline-badges" }, ...badges);
}

function showStackKey(section, key) {
  openInspector(
    `${section}.${key.name}`,
    pre(key.value),
    el("h4", {}, "whystack link sets"),
    ...Object.keys(HARNESS_NAMES).map((h) => field(HARNESS_NAMES[h], key.targets[h] ?? "nothing")),
  );
}

function agentStackPage(stack) {
  return [
    el("h1", {}, "Agent stack"),
    el("p", { className: "muted" }, `${stack.path}: one config for every agent harness. whystack link unpacks it into ~/.claude/settings.json and ~/.codex/config.toml, and sets only these keys.`),
    ...stack.generic.flatMap((section) => [
      el("h2", {}, section.name),
      el("div", { className: "rows" }, ...section.keys.map((key) =>
        el("button", { type: "button", className: "row stack-row", onclick: () => showStackKey(section.name, key) },
          el("span", {}, key.name), el("span", { className: "muted" }, key.value), targetBadges(key.targets)))),
    ]),
    el("h2", {}, "Keys of one harness"),
    el("p", { className: "muted small-text" }, "Native keys that only one harness has, such as plugins, hooks, and desktop settings. whystack link copies them as they are."),
    el("div", { className: "grid small" }, ...stack.harness.map((section) =>
      card({ onclick: () => openInspector(`[${section.name}]`, pre(section.text)) }, HARNESS_NAMES[section.name] ?? section.name, meta(plural(lineCount(section.text), "line"))))),
  ];
}

function codexPage(codex) {
  return [
    el("h1", {}, "Codex config"),
    el("p", { className: "muted" }, `${codex.path}: only the keys you chose. Click a row for its text.`),
    el("div", { className: "rows" }, ...codex.sections.map((section) =>
      el("button", { type: "button", className: "row", onclick: () => openInspector(section.name, pre(section.text)) },
        el("span", {}, section.name),
        el("span", { className: "muted" }, section.kind === "table" ? `table, ${plural(lineCount(section.text), "line")}` : section.text.split("=").slice(1).join("=").trim())))),
  ];
}

// Each screen gives its breadcrumb trail. Esc goes to the second-last entry.
export function stackRoute(parts, model) {
  const base = [{ label: "Welcome", href: "#/" }, { label: "Stack", href: "#/stack" }];
  const [, page, name] = parts;
  if (!page) return { crumbs: base, nodes: overview(model) };
  if (page === "role") {
    const role = model.roles.find((r) => r.name === decodeURIComponent(name ?? ""));
    if (role) return { crumbs: [...base, { label: role.name, href: `#/stack/role/${name}` }], nodes: rolePage(role) };
  }
  if (page === "tool") {
    const tool = model.tools.find((t) => t.name === decodeURIComponent(name ?? ""));
    if (tool) return { crumbs: [...base, { label: tool.name, href: `#/stack/tool/${name}` }], nodes: toolPage(tool) };
  }
  if (page === "agents" && model.stack) return { crumbs: [...base, { label: "Agent stack", href: "#/stack/agents" }], nodes: agentStackPage(model.stack) };
  if (page === "claude" && model.claude) return { crumbs: [...base, { label: "Claude settings", href: "#/stack/claude" }], nodes: claudePage(model.claude) };
  if (page === "codex" && model.codex) return { crumbs: [...base, { label: "Codex config", href: "#/stack/codex" }], nodes: codexPage(model.codex) };
  return { crumbs: base, nodes: [el("h1", {}, "Not in this branch"), el("p", { className: "muted" }, "This branch has no such item."), el("a", { href: "#/stack" }, "Back to Stack")] };
}
