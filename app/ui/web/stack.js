import { el, icon, badge, loadBadge, pre, field, openInspector } from "./dom.js";
import { headings, lineCount, skillLoad } from "./model.js";
import { offLists } from "./edit.js";

const KINDS = [
  ["role", "Role skill", "Loads by itself and routes to its sub-roles."],
  ["sub-role", "Sub-roles", "Load when you call them or when the role reads them."],
  ["task", "Task skills", "One job each."],
  ["tool", "Tool skills", "How to use one outside program or service."],
];

function plural(n, word) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

// Skills that stack.toml turns off in every harness.
let offSkills = [];

function loadSummary(skills) {
  const on = skills.filter((s) => !offSkills.includes(s.name));
  const auto = on.filter((s) => skillLoad(s) === "auto").length;
  const off = skills.length - on.length;
  return `${plural(skills.length, "skill")}, ${auto} auto, ${on.length - auto} on call${off ? `, ${off} off` : ""}`;
}

function card(props, title, ...rest) {
  const tag = props.href ? "a" : "button";
  // The chevron shows that the card opens something. A plain surface alone looks like a stat.
  return el(tag, { className: "card", ...(tag === "button" ? { type: "button" } : {}), ...props }, el("h3", { className: "card-title" }, title, icon("chevron")), ...rest);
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
  );
}

function showSkill(skill) {
  openInspector(
    skill.name,
    el("div", { className: "badges" }, badge(skill.kind), loadBadge(skillLoad(skill))),
    el("p", {}, skill.description || "No description."),
    field("Claude", skill.claude === "auto" ? "loads by itself" : "loads on call"),
    field("Codex", skill.codex === "auto" ? "loads by itself" : "loads on call"),
    skill.claude !== skill.codex ? el("p", { className: "warn" }, "Claude and Codex load it differently. whystack check flags this.") : null,
    field("Path", skill.folder),
    field("SKILL.md", plural(skill.lines, "line")),
    skill.config ? el("h4", {}, `Config: ${skill.config.name}.toml`) : null,
    skill.config ? pre(skill.config.text || "(empty)") : null,
    el("h4", {}, `Files (${skill.files.length})`),
    el("ul", { className: "files" }, ...skill.files.map((file) => el("li", {}, file))),
  );
}

function showConfigs(role) {
  openInspector(
    `${role.name} config`,
    el("p", { className: "muted" }, "whystack mode merges the role file, one sub-role file, and the project's .whystack/config.toml. The later file wins. Lists replace, except inherit, which adds up."),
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
        role.name,
        el("p", { className: "clamp" }, role.description || "No description."),
        meta(loadSummary(role.skills)),
        subRoles ? meta(plural(subRoles, "sub-role")) : meta("Shared by every role"),
      );
    })),
    el("h2", {}, "Tools"),
    el("p", { className: "muted small-text" }, "Skills and MCP servers for one outside program each. A role uses a tool when it lists it as a dependency."),
    tools.length
      ? el("div", { className: "grid" }, ...tools.map((tool) => card(
        { href: `#/stack/tool/${encodeURIComponent(tool.name)}` },
        tool.name,
        el("p", { className: "clamp" }, tool.description || "No description."),
        meta(loadSummary(tool.skills)),
        meta(tool.usedBy.length ? `Used by ${tool.usedBy.join(", ")}` : "No role uses it"),
      )))
      : el("p", { className: "muted" }, "The stack has no tools."),
    el("h2", {}, "Agent config"),
    el("div", { className: "grid" },
      stack ? card({ href: "#/stack/agents" }, "Agent stack", el("p", { className: "clamp" }, "One config for Claude and Codex. whystack link unpacks it."), meta(`${stack.generic.length} shared sections, ${stack.harness.length} harness sections`)) : null,
      claude ? card({ href: "#/stack/claude" }, "Claude settings", meta(claude.error ? "Not valid JSON" : plural(Object.keys(claude.value).length, "key"))) : null,
      codex ? card({ href: "#/stack/codex" }, "Codex config", meta(`${codex.sections.length} keys and tables`)) : null,
      ...docs.map((doc) => card({ onclick: () => showDoc(doc.path, doc.text) }, doc.path.replace(/^agents\//, ""), meta(plural(lineCount(doc.text), "line"))))),
    el("h2", {}, "Styles"),
    el("div", { className: "grid" }, ...styles.map((style) =>
      card({ onclick: () => showDoc(style.path, style.text) }, style.name, el("p", { className: "clamp" }, style.description)))),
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
    // The load of most chips goes in the line once, and a chip shows its load only when it differs. A group of one or two keeps its badges.
    // A skill that the stack turns off shows as off.
    const loadOf = (s) => (offSkills.includes(s.name) ? "off" : skillLoad(s));
    const loads = skills.map(loadOf);
    const usual = skills.length > 2 ? [...new Set(loads)].sort((a, b) => loads.filter((l) => l === b).length - loads.filter((l) => l === a).length)[0] : null;
    const usualText = { auto: "Each loads by itself unless marked.", call: "Each is on call unless marked." }[usual];
    return [
      el("h2", {}, title),
      el("p", { className: "muted small-text" }, usualText ? `${line} ${usualText}` : line),
      el("div", { className: "chips" }, ...skills.map((skill) =>
        el("button", { type: "button", className: "chip", onclick: () => showSkill(skill) }, skill.name, loadOf(skill) === usual ? null : loadBadge(loadOf(skill))))),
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
  offSkills = offLists(model).skills;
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
  return { crumbs: base, nodes: [el("h1", {}, "Not in the stack"), el("p", { className: "muted" }, "The stack has no such item."), el("a", { href: "#/stack" }, "Back to Stack")] };
}
