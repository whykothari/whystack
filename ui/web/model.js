// Turn the files from /api/files into the parts that the screens show.

export function frontmatter(text) {
  const out = {};
  if (!text || !text.startsWith("---\n")) return out;
  const end = text.indexOf("\n---", 3);
  for (const line of text.slice(4, end < 0 ? undefined : end).split("\n")) {
    const match = /^([A-Za-z0-9_-]+):\s*(.*)$/.exec(line);
    if (match && match[2] !== "") out[match[1]] = unquote(match[2]);
  }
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

export function skillLoad(skill) {
  return skill.claude === skill.codex ? skill.claude : "mixed";
}

function buildRole(name, paths, text) {
  const prefix = `roles/${name}/`;
  const configs = paths
    .map((path) => new RegExp(`^${prefix}config/([^/]+)\\.toml$`).exec(path))
    .filter(Boolean)
    .map(([path, config]) => ({ name: config, path, text: text.get(path) ?? "" }));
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
      kind: skill === name ? "role" : config ? "sub-role" : "task",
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
  const roles = [...new Set(paths.filter((p) => p.startsWith("roles/")).map((p) => p.split("/")[1]))]
    .map((name) => buildRole(name, paths, text))
    // The shared role has no config of its own, so it goes first as the base of every other role.
    .sort((a, b) => (a.configs.length > 0) - (b.configs.length > 0) || a.name.localeCompare(b.name));

  const claudePath = "agents/claude/settings.json";
  const codexPath = "agents/codex/config.toml";
  const styles = paths
    .filter((path) => /^agents\/styles\/[^/]+\.md$/.test(path))
    .map((path) => {
      const meta = frontmatter(text.get(path));
      return { path, name: meta.name ?? path, description: meta.description ?? "", text: text.get(path) ?? "" };
    });
  const docs = paths
    .filter((path) => path.startsWith("agents/") && path !== claudePath && path !== codexPath && !path.startsWith("agents/styles/"))
    .map((path) => ({ path, text: text.get(path) ?? "" }));

  return {
    roles,
    claude: text.has(claudePath) ? { path: claudePath, ...parseJson(text.get(claudePath)) } : null,
    codex: text.has(codexPath) ? { path: codexPath, sections: tomlSections(text.get(codexPath)) } : null,
    docs,
    styles,
    skillCount: roles.reduce((sum, role) => sum + role.skills.length, 0),
  };
}
