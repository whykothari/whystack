import { el, badge, loadBadge, pre, field, openInspector } from "./dom.js";
import { headings, lineCount, skillLoad } from "./model.js";

const KINDS = [
  ["role", "Role skill", "Loads by itself and routes to its sub-roles."],
  ["sub-role", "Sub-roles", "Load when you call them or when the role reads them."],
  ["task", "Task skills", "One job each."],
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
  const { roles, claude, codex, docs, styles } = model;
  return [
    el("h1", {}, "Stack"),
    el("p", { className: "muted" }, "Roles, skills, and agent config. Click one for detail."),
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
    el("h2", {}, "Agent config"),
    el("div", { className: "grid" },
      claude ? card({ href: "#/stack/claude" }, "Claude settings", meta(claude.error ? "Not valid JSON" : plural(Object.keys(claude.value).length, "key"))) : null,
      codex ? card({ href: "#/stack/codex" }, "Codex config", meta(`${codex.sections.length} keys and tables`)) : null,
      ...docs.map((doc) => card({ onclick: () => showDoc(doc.path, doc.text) }, doc.path.replace(/^agents\//, ""), meta(plural(lineCount(doc.text), "line"))))),
    el("h2", {}, "Styles"),
    el("div", { className: "grid" }, ...styles.map((style) =>
      card({ onclick: () => showDoc(style.path, style.text) }, style.name, el("p", { className: "clamp" }, style.description)))),
  ];
}

function rolePage(role) {
  const servers = role.mcpServers.length;
  return [
    el("h1", {}, role.name),
    el("p", { className: "muted" }, role.description || "No description."),
    el("div", { className: "grid small" },
      role.configs.length ? card({ onclick: () => showConfigs(role) }, "Config", meta(plural(role.configs.length, "file"))) : null,
      role.plugin ? card({ onclick: () => showJsonFile("plugin.json", role.plugin) }, "plugin.json", meta(role.plugin.value ? `${role.plugin.value.name} ${role.plugin.value.version ?? ""}` : "Not valid JSON")) : null,
      role.mcp ? card({ onclick: () => showJsonFile("mcp.json", role.mcp, [el("p", {}, servers ? `MCP servers: ${role.mcpServers.join(", ")}` : "No MCP servers.")]) }, "MCP servers", meta(String(servers))) : null),
    meta(loadSummary(role.skills)),
    ...KINDS.flatMap(([kind, title, line]) => {
      const skills = role.skills.filter((s) => s.kind === kind);
      if (!skills.length) return [];
      return [
        el("h2", {}, title),
        el("p", { className: "muted small-text" }, line),
        el("div", { className: "chips" }, ...skills.map((skill) =>
          el("button", { type: "button", className: "chip", onclick: () => showSkill(skill) }, skill.name, loadBadge(skillLoad(skill))))),
      ];
    }),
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
  if (page === "claude" && model.claude) return { crumbs: [...base, { label: "Claude settings", href: "#/stack/claude" }], nodes: claudePage(model.claude) };
  if (page === "codex" && model.codex) return { crumbs: [...base, { label: "Codex config", href: "#/stack/codex" }], nodes: codexPage(model.codex) };
  return { crumbs: base, nodes: [el("h1", {}, "Not in this branch"), el("p", { className: "muted" }, "This branch has no such item."), el("a", { href: "#/stack" }, "Back to Stack")] };
}
