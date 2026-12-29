export function frontmatter(text) {
  const out = {};
  const clean = (text ?? "").replace(/\r\n/g, "\n");
  if (!clean.startsWith("---\n")) return out;
  const end = clean.indexOf("\n---", 3);
  const lines = clean.slice(4, end < 0 ? undefined : end).split("\n");
  let parent = null;
  lines.forEach((line, i) => {
    const nested = parent && /^\s+([\w-]+):\s*(\S.*)$/.exec(line);
    if (nested) return (out[`${parent}.${nested[1]}`] = unquote(nested[2]));
    const match = /^([\w-]+):\s*(.*)$/.exec(line);
    if (!match) return;
    parent = match[2] ? null : match[1];
    if (parent) return;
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

export const toolServers = (tool) => Object.entries(tool.mcp?.value?.mcpServers ?? {});

function parseJson(text) {
  try {
    return { value: JSON.parse(text) };
  } catch (error) {
    return { error: String(error) };
  }
}

const STACK_FILE = "agents/stack.toml";

export function skillLoad(skill) {
  return skill.claude === skill.codex ? skill.claude : "mixed";
}

function toolUsers(marketplace) {
  const users = new Map();
  for (const plugin of marketplace?.value?.plugins ?? []) {
    const role = /^\.\/(?:stack\/)?roles\/[^/]+\/([^/]+)$/.exec(plugin.source ?? "")?.[1];
    if (!role) continue;
    for (const dep of plugin.dependencies ?? []) {
      const name = typeof dep === "string" ? dep : dep.name;
      users.set(name, [...(users.get(name) ?? []), role]);
    }
  }
  return users;
}

export function buildSkill(folder, name, kind, paths, text) {
  const body = text.get(`${folder}SKILL.md`) ?? "";
  const meta = frontmatter(body);
  const yaml = text.get(`${folder}agents/openai.yaml`) ?? "";
  return {
    name,
    folder,
    description: meta.description ?? "",
    claude: meta["disable-model-invocation"] === "true" ? "call" : "auto",
    codex: /^\s*allow_implicit_invocation:\s*false\s*$/m.test(yaml) ? "call" : "auto",
    kind,
    lines: lineCount(body),
    files: paths.filter((path) => path.startsWith(folder)).map((path) => path.slice(folder.length)),
  };
}

export function listIn(text, key) {
  const top = (text ?? "").split(/^\s*\[/m)[0];
  const match = new RegExp(`^\\s*${key}\\s*=\\s*\\[([^\\]]*)\\]`, "m").exec(top);
  if (!match) return [];
  return [...match[1].replace(/#.*$/gm, "").matchAll(/"([^"]*)"|'([^']*)'/g)].map((m) => m[1] ?? m[2]);
}

function buildShelf(paths, text, roles) {
  const names = paths.map((path) => /^skills\/([^/]+)\/SKILL\.md$/.exec(path)?.[1]).filter(Boolean).sort();
  return names.map((name) => {
    const usedBy = roles.flatMap((role) => role.configs
      .filter((config) => listIn(config.text, "skills").includes(name))
      .map((config) => ({ role: role.name, mode: config.name })));
    const kind = roles.some((r) => r.name === name) ? "role"
      : roles.some((r) => r.configs.some((c) => c.name === name && c.name !== r.name)) ? "sub-role" : "task";
    return { ...buildSkill(`skills/${name}/`, name, kind, paths, text), usedBy };
  });
}

function buildPlugin(base, name, paths, text) {
  const prefix = `${base}/${name}/`;
  const home = base === "roles" ? `${prefix}${name}/` : prefix;
  const configs = base === "roles" ? paths
    .map((path) => new RegExp(`^${prefix}(([^/]+)/\\2\\.toml)$`).exec(path))
    .filter(Boolean)
    .map(([path, , config]) => ({ name: config, path, text: text.get(path) ?? "" }))
    .sort((a, b) => (b.name === name) - (a.name === name) || a.name.localeCompare(b.name)) : [];
  const skillDirs = new Map();
  for (const path of paths) {
    const match = new RegExp(`^(${base === "roles" ? `${prefix}[^/]+/` : prefix}skills/([^/]+)/)SKILL\\.md$`).exec(path);
    if (match && (!skillDirs.has(match[2]) || match[1].startsWith(home))) skillDirs.set(match[2], match[1]);
  }
  const skills = [...skillDirs.keys()].sort().map((skill) => {
    const config = configs.find((c) => c.name === skill) ?? null;
    const kind = base === "plugins" ? "tool" : skill === name ? "role" : config ? "sub-role" : "task";
    return { ...buildSkill(skillDirs.get(skill), skill, kind, paths, text), config };
  });
  const plugin = text.has(`${home}plugin.json`) ? parseJson(text.get(`${home}plugin.json`)) : null;
  const mcp = text.has(`${home}mcp.json`) ? parseJson(text.get(`${home}mcp.json`)) : null;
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
  for (const { path, same } of files) if (same) text.set(path, text.get(same));
  const paths = files.map((file) => file.path);
  const folders = (base) => [...new Set(paths.filter((p) => p.startsWith(`${base}/`) && p.split("/").length > 2).map((p) => p.split("/")[1]))];
  const marketplacePath = ".claude-plugin/marketplace.json";
  const users = toolUsers(text.has(marketplacePath) ? parseJson(text.get(marketplacePath)) : null);
  const tools = folders("plugins")
    .map((name) => ({ ...buildPlugin("plugins", name, paths, text), usedBy: users.get(name) ?? [] }))
    .sort((a, b) => a.name.localeCompare(b.name));
  const roles = folders("roles")
    .map((name) => {
      const role = buildPlugin("roles", name, paths, text);
      return { ...role, tools: tools.filter((tool) => tool.usedBy.includes(name)).map((tool) => tool.name) };
    })
    .sort((a, b) => (b.name === "core") - (a.name === "core") || (a.configs.length > 0) - (b.configs.length > 0) || a.name.localeCompare(b.name));

  const shelfSkills = buildShelf(paths, text, roles);
  const styles = paths
    .filter((path) => /^output-styles\/[^/]+\.md$/.test(path))
    .map((path) => {
      const meta = frontmatter(text.get(path));
      return { path, name: meta.name ?? path, description: meta.description ?? "", text: text.get(path) ?? "" };
    });
  const docs = paths
    .filter((path) => (path.startsWith("agents/") && path !== STACK_FILE) || ["mods/statusline/statusline.sh", "hooks/privacy-guard/privacy-guard.py"].includes(path))
    .map((path) => ({ path, text: text.get(path) ?? "" }));

  return {
    text,
    roles,
    tools,
    docs,
    styles,
    shelfSkills,
    skillCount: shelfSkills.length + tools.reduce((sum, tool) => sum + tool.skills.length, 0),
  };
}

export const OFF_TABLES = [
  ["skills", "Off in every harness"],
  ["claude.skills", "Off in Claude"],
  ["codex.skills", "Off in Codex"],
];

export function offLists(model) {
  const lists = Object.fromEntries(OFF_TABLES.map(([table]) => [table, []]));
  let table = null;
  let inList = false;
  for (const line of (model.text.get(STACK_FILE) ?? "").split("\n")) {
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
