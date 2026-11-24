// Turn the files from /api/files into the parts that the screens show.

export function frontmatter(text) {
  const out = {};
  if (!text || !text.startsWith("---\n")) return out;
  const end = text.indexOf("\n---", 3);
  const lines = text.slice(4, end < 0 ? undefined : end).split("\n");
  lines.forEach((line, i) => {
    const match = /^([A-Za-z0-9_-]+):\s*(.*)$/.exec(line);
    if (!match || match[2] === "") return;
    // A YAML block value, "description: >" or "|", is in the indented lines under its key.
    const block = /^([>|])[-+]?$/.exec(match[2]);
    if (!block) return (out[match[1]] = unquote(match[2]));
    const body = [];
    for (let j = i + 1; j < lines.length && (/^\s/.test(lines[j]) || lines[j] === ""); j++) body.push(lines[j].trim());
    out[match[1]] = block[1] === ">" ? body.filter(Boolean).join(" ") : body.join("\n").trim();
  });
  return out;
}

function unquote(value) {
  if (/^".*"$/.test(value)) {
    try {
      return JSON.parse(value);
    } catch {
      return value.slice(1, -1);
    }
  }
  if (/^'.*'$/.test(value)) return value.slice(1, -1).replace(/''/g, "'");
  return value;
}

export function lineCount(text) {
  if (!text) return 0;
  return text.split("\n").length - (text.endsWith("\n") ? 1 : 0);
}

export function headings(text) {
  let fenced = false;
  const out = [];
  for (const line of (text || "").split("\n")) {
    if (line.startsWith("```")) fenced = !fenced;
    else if (!fenced && /^#{1,3} /.test(line)) out.push(line);
  }
  return out;
}

function parseJson(text) {
  try {
    return { value: JSON.parse(text) };
  } catch (error) {
    return { error: String(error) };
  }
}

// Enough TOML to list the top-level keys and tables. The inspector shows the raw text of each.
export function tomlSections(text) {
  const sections = [];
  let table = null;
  let last = null;
  for (const line of (text || "").split("\n")) {
    const trimmed = line.trim();
    if (trimmed.startsWith("[")) {
      const name = trimmed.replace(/^\[+|\]+$/g, "").split(".")[0].replace(/"/g, "");
      if (!table || table.name !== name) {
        table = { name, kind: "table", lines: [] };
        sections.push(table);
      }
      table.lines.push(line);
    } else if (table) {
      table.lines.push(line);
    } else if (/^[A-Za-z0-9_."-]+\s*=/.test(trimmed)) {
      last = { name: trimmed.split("=")[0].trim(), kind: "key", lines: [line] };
      sections.push(last);
    } else if (last && trimmed) {
      last.lines.push(line);
    }
  }
  return sections.map(({ name, kind, lines }) => ({ name, kind, text: lines.join("\n").trimEnd() }));
}

// Where `whystack link` puts each generic key of agents/stack.toml. It follows stack_jq in bin/whystack.
const STACK_TARGETS = {
  "ui.theme": { claude: "theme", codex: "desktop.appearanceTheme" },
  "ui.reduced_motion": { claude: "prefersReducedMotion", codex: "desktop.reduced-motion-preference" },
  "ui.turn_duration": { claude: "showTurnDuration" },
  "worktree.base": { claude: "worktree.baseRef" },
  "worktree.keep": { codex: "desktop.worktree-keep-count" },
  "memory.auto": { claude: "autoMemoryEnabled", codex: "features.memories" },
  "usage.auto_continue": { claude: "autoContinueAtUsageLimit" },
  "remote_control.at_startup": { claude: "remoteControlAtStartup" },
  "remote_control.awake_on_power": { codex: "desktop.keepRemoteControlAwakeWhilePluggedIn" },
  "privacy.share": { claude: "env telemetry keys, feedbackDrafts, feedbackSurveyRate", codex: "analytics.enabled, feedback.enabled" },
  "network.allow": { claude: "sandbox.network.allowedDomains", codex: "features.network_proxy.domains" },
  "network.local": { claude: "sandbox.network.allowLocalBinding", codex: "features.network_proxy.allow_local_binding" },
  "network.deny_read": { claude: "sandbox.filesystem.denyRead" },
  "network.require_sandbox": { claude: "sandbox.failIfUnavailable" },
  "network.unsandboxed_retry": { claude: "sandbox.allowUnsandboxedCommands" },
  "network.web_search": { codex: "web_search" },
  "skills.off": { claude: "skillOverrides", codex: "skills.config" },
};

export const HARNESSES = ["claude", "codex"];

// The keys of one TOML table, each with its value text. A value can run over several lines, as an array does.
function tomlKeys(text) {
  const keys = [];
  for (const line of text.split("\n").slice(1)) {
    const match = /^([A-Za-z0-9_-]+)\s*=\s*(.*)$/.exec(line);
    if (match) keys.push({ name: match[1], lines: [match[2]] });
    else if (keys.length && line.trim() && !line.trim().startsWith("#")) keys.at(-1).lines.push(line.trim());
  }
  return keys.map(({ name, lines }) => ({ name, value: lines.join(" ").replace(/\s+#.*$/, "") }));
}

function buildStack(path, text) {
  const sections = tomlSections(text).filter((s) => s.kind === "table");
  return {
    path,
    text,
    generic: sections
      .filter((s) => !HARNESSES.includes(s.name))
      .map((s) => ({
        name: s.name,
        keys: tomlKeys(s.text).map((key) => ({ ...key, targets: STACK_TARGETS[`${s.name}.${key.name}`] ?? {} })),
      })),
    harness: sections.filter((s) => HARNESSES.includes(s.name)),
  };
}

export function skillLoad(skill) {
  return skill.claude === skill.codex ? skill.claude : "mixed";
}

// A role uses a tool when its config lists it in inherit. whystack deps copies that list into the marketplace dependencies, which this reads.
function toolUsers(marketplace) {
  const users = new Map();
  for (const plugin of marketplace?.value?.plugins ?? []) {
    const role = /^\.\/(?:stack\/)?roles\/([^/]+)$/.exec(plugin.source ?? "")?.[1];
    if (!role) continue;
    for (const dep of plugin.dependencies ?? []) {
      const name = typeof dep === "string" ? dep : dep.name;
      users.set(name, [...(users.get(name) ?? []), role]);
    }
  }
  return users;
}

function buildPlugin(base, name, paths, text) {
  const prefix = `${base}/${name}/`;
  const configs = paths
    .map((path) => new RegExp(`^${prefix}config/([^/]+)\\.toml$`).exec(path))
    .filter(Boolean)
    .map(([path, config]) => ({ name: config, path, text: text.get(path) ?? "" }))
    // The mode file of the role comes first, then its profiles.
    .sort((a, b) => (b.name === name) - (a.name === name) || a.name.localeCompare(b.name));
  const skillNames = paths
    .map((path) => new RegExp(`^${prefix}skills/([^/]+)/SKILL\\.md$`).exec(path))
    .filter(Boolean)
    .map((match) => match[1]);
  const skills = skillNames.sort().map((skill) => {
    const folder = `${prefix}skills/${skill}/`;
    const body = text.get(`${folder}SKILL.md`) ?? "";
    const meta = frontmatter(body);
    const yaml = text.get(`${folder}agents/openai.yaml`) ?? "";
    const config = configs.find((c) => c.name === skill) ?? null;
    return {
      name: skill,
      folder,
      description: meta.description ?? "",
      claude: meta["disable-model-invocation"] === "true" ? "call" : "auto",
      codex: /^\s*allow_implicit_invocation:\s*false\s*$/m.test(yaml) ? "call" : "auto",
      kind: base === "tools" ? "tool" : skill === name ? "role" : config ? "sub-role" : "task",
      config,
      lines: lineCount(body),
      files: paths.filter((path) => path.startsWith(folder)).map((path) => path.slice(folder.length)),
    };
  });
  const plugin = text.has(`${prefix}plugin.json`) ? parseJson(text.get(`${prefix}plugin.json`)) : null;
  const mcp = text.has(`${prefix}mcp.json`) ? parseJson(text.get(`${prefix}mcp.json`)) : null;
  return {
    name,
    description: plugin?.value?.description ?? "",
    skills,
    configs,
    plugin,
    mcp,
    mcpServers: Object.keys(mcp?.value?.mcpServers ?? {}),
  };
}

export function buildModel(files) {
  const text = new Map(files.map((file) => [file.path, file.text]));
  const paths = files.map((file) => file.path);
  // A folder holds files. A file at the top, such as tools/.gitkeep in a new stack, is not a role or a tool.
  const folders = (base) => [...new Set(paths.filter((p) => p.startsWith(`${base}/`) && p.split("/").length > 2).map((p) => p.split("/")[1]))];
  const marketplacePath = ".claude-plugin/marketplace.json";
  const users = toolUsers(text.has(marketplacePath) ? parseJson(text.get(marketplacePath)) : null);
  const tools = folders("tools")
    .map((name) => ({ ...buildPlugin("tools", name, paths, text), usedBy: users.get(name) ?? [] }))
    .sort((a, b) => a.name.localeCompare(b.name));
  const roles = folders("roles")
    .map((name) => {
      const role = buildPlugin("roles", name, paths, text);
      return { ...role, tools: tools.filter((tool) => tool.usedBy.includes(name)).map((tool) => tool.name) };
    })
    // The shared role has no config of its own, so it goes first as the base of every other role.
    .sort((a, b) => (a.configs.length > 0) - (b.configs.length > 0) || a.name.localeCompare(b.name));

  // Branches from before agents/stack.toml keep one config file per harness.
  const claudePath = "agents/claude/settings.json";
  const codexPath = "agents/codex/config.toml";
  const stackPath = "agents/stack.toml";
  const styles = paths
    .filter((path) => /^agents\/styles\/[^/]+\.md$/.test(path))
    .map((path) => {
      const meta = frontmatter(text.get(path));
      return { path, name: meta.name ?? path, description: meta.description ?? "", text: text.get(path) ?? "" };
    });
  const docs = paths
    .filter((path) => path.startsWith("agents/") && ![claudePath, codexPath, stackPath].includes(path) && !path.startsWith("agents/styles/"))
    .map((path) => ({ path, text: text.get(path) ?? "" }));

  return {
    text,
    roles,
    tools,
    claude: text.has(claudePath) ? { path: claudePath, ...parseJson(text.get(claudePath)) } : null,
    codex: text.has(codexPath) ? { path: codexPath, sections: tomlSections(text.get(codexPath)) } : null,
    stack: text.has(stackPath) ? buildStack(stackPath, text.get(stackPath) ?? "") : null,
    docs,
    styles,
    skillCount: [...roles, ...tools].reduce((sum, owner) => sum + owner.skills.length, 0),
  };
}

export const OFF_TABLES = [
  ["skills", "Off in every harness"],
  ["claude.skills", "Off in Claude"],
  ["codex.skills", "Off in Codex"],
];

// The off lists of [skills], [claude.skills], and [codex.skills] in stack.toml.
export function offLists(model) {
  const lists = Object.fromEntries(OFF_TABLES.map(([table]) => [table, []]));
  let table = null;
  let inList = false;
  for (const line of (model.stack?.text ?? "").split("\n")) {
    const head = /^\s*\[([^\][]+)\]\s*$/.exec(line);
    if (head) {
      table = head[1].trim();
      inList = false;
      continue;
    }
    if (!(table in lists)) continue;
    const start = /^\s*off\s*=\s*\[(.*)$/.exec(line);
    const part = start ? start[1] : inList ? line : null;
    if (part === null) continue;
    for (const match of part.replace(/#.*$/, "").matchAll(/"([^"]*)"/g)) lists[table].push(match[1]);
    inList = !part.replace(/#.*$/, "").includes("]");
  }
  return lists;
}
