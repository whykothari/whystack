import { el, getJson } from "./dom.js";
import { frontmatter } from "./model.js";

export function listIn(text, key) {
  const top = (text ?? "").split(/^\s*\[/m)[0];
  const match = new RegExp(`^\\s*${key}\\s*=\\s*\\[([^\\]]*)\\]`, "m").exec(top);
  if (!match) return [];
  return [...match[1].replace(/#.*$/gm, "").matchAll(/"([^"]*)"|'([^']*)'/g)].map((m) => m[1] ?? m[2]);
}

const SHELF = /^skills-registry\/([^/]+)\/SKILL\.md$/;
const SERVER = /^mcp-registry\/([^/]+)\.json$/;

export function shelfSkills(model) {
  return [...model.text.keys()].map((p) => SHELF.exec(p)?.[1]).filter(Boolean).sort().map((name) => {
    const meta = frontmatter(model.text.get(`skills-registry/${name}/SKILL.md`));
    return { name, description: meta.description ?? "", auto: meta["disable-model-invocation"] !== "true" };
  });
}

export function shelfServers(model) {
  return [...model.text.keys()].map((p) => SERVER.exec(p)?.[1]).filter(Boolean).sort();
}

function skillAbout(model, name) {
  const meta = frontmatter(model.text.get(`skills-registry/${name}/SKILL.md`) ?? "");
  if (meta.description) return meta.description;
  for (const role of model.roles) {
    const skill = role.skills.find((s) => s.name === name);
    if (skill) return skill.description;
  }
  return "";
}

export function modesOf(model) {
  const toolNames = new Set(model.tools.map((t) => t.name));
  const make = (role, config, parent) => {
    const text = config?.text ?? "";
    const inherit = listIn(text, "inherit");
    return {
      name: config?.name ?? role.name,
      role,
      parent,
      config,
      description: parent ? skillAbout(model, config.name) : role.description,
      inherit,
      tools: inherit.filter((n) => toolNames.has(n)),
      skills: listIn(text, "skills"),
      mcp: listIn(text, "mcp"),
      plugins: listIn(text, "plugins"),
    };
  };
  const out = [];
  for (const role of model.roles) {
    const own = role.configs.find((c) => c.name === role.name) ?? null;
    out.push(make(role, own, null));
    for (const config of role.configs.filter((c) => c !== own)) out.push(make(role, config, role.name));
  }
  return out;
}

export const modeHref = (name, tab = null) => `#/roles/${encodeURIComponent(name)}${tab && tab !== "skills" ? `/${tab}` : ""}`;

let made = null;
export function showMade(name) {
  made = name;
}

export function takeMade(name) {
  const hit = made === name;
  made = null;
  return hit;
}

export const subRolesOf = (modes, name) => modes.filter((m) => m.parent === name);

const utf8 = new TextEncoder();
const lineBytes = (name, description) => utf8.encode(`- ${name}: ${description}\n`).length;
export const serverKey = (name) => name.replace(/^plugin:[^:]+:/, "").replace(/^claude\.ai /, "").toLowerCase();

let sizes = null;
export function readSizes() {
  sizes ??= getJson("api/mcp/sizes").catch(() => ({}));
  return sizes;
}

export function costs(model, sizeMap) {
  const known = new Map(Object.entries(sizeMap ?? {}).map(([name, size]) => [serverKey(name), size]));
  const shelf = new Map(shelfSkills(model).map((s) => [s.name, s]));
  const server = (name) => {
    const size = known.get(serverKey(name));
    return { [`mcp:${serverKey(name)}`]: { start: size?.names ?? 0, lazy: size?.bytes ?? 0, missing: !size } };
  };
  const skill = (name, description = null) => {
    const s = shelf.get(name);
    const auto = s ? s.auto : true;
    return { [`skill:${name}`]: { start: auto ? lineBytes(name, description ?? s?.description ?? "") : 0, lazy: 0 } };
  };
  const tool = (name) => {
    const t = model.tools.find((x) => x.name === name);
    if (!t) return {};
    const parts = {};
    for (const s of t.skills) if (s.claude === "auto") parts[`tool-skill:${s.folder}`] = { start: lineBytes(s.name, s.description), lazy: 0 };
    for (const n of t.mcpServers) Object.assign(parts, server(n));
    return parts;
  };
  return { skill, tool, server };
}

const tokens = (bytes) => Math.round(bytes / 4);
const fmt = (n) => (Math.round(n / 10) * 10).toLocaleString();

export function sumOf(parts) {
  return Object.values(parts).reduce((t, p) => ({ start: t.start + p.start, lazy: t.lazy + p.lazy }), { start: 0, lazy: 0 });
}

function diff(was, now) {
  const add = { start: 0, lazy: 0 };
  const del = { start: 0, lazy: 0 };
  for (const [k, v] of Object.entries(now)) if (!(k in was)) { add.start += v.start; add.lazy += v.lazy; }
  for (const [k, v] of Object.entries(was)) if (!(k in now)) { del.start += v.start; del.lazy += v.lazy; }
  return { add, del };
}

export function costText(part) {
  const t = sumOf(part);
  const start = tokens(t.start);
  const lazy = tokens(t.lazy);
  if (!start && !lazy) return Object.values(part).some((p) => p.missing) ? "not counted yet" : "";
  return [start ? `+${fmt(start)}` : null, lazy ? `+${fmt(lazy)} lazy` : null].filter(Boolean).join(" · ");
}

export function tokenChip(id) {
  const numbers = el("span", { className: "token-numbers" });
  const squares = el("span", { className: "token-squares", ariaHidden: "true" });
  const button = el("button", { type: "button", className: "token-diff" }, numbers, squares);
  const tip = el("span", { className: "reason-tip-text token-tip", role: "tooltip", id: `token-chip-${id}` });
  button.setAttribute("aria-describedby", tip.id);
  const node = el("span", { className: "reason-tip token-diff-tip token-chip" }, button, tip);
  node.fill = (was, now) => {
    const { add, del } = diff(was, now);
    const a = tokens(add.start);
    const d = tokens(del.start);
    const la = tokens(add.lazy);
    const ld = tokens(del.lazy);
    const sign = (plus, minus) => [plus ? `+${fmt(plus)}` : "", minus ? `−${fmt(minus)}` : ""].filter(Boolean).join(" ");
    numbers.replaceChildren(...[
      a ? el("span", { className: "token-add" }, `+${fmt(a)}`) : null,
      d ? el("span", { className: "token-del" }, `−${fmt(d)}`) : null,
      a || d ? null : el("span", { className: "muted" }, "±0"),
      la || ld ? el("span", { className: "muted" }, "·") : null,
      la || ld ? el("span", { className: la ? "token-add" : "token-del" }, `${sign(la, ld)} lazy`) : null,
    ].filter(Boolean));
    const green = a + d ? Math.round((5 * a) / (a + d)) : 0;
    const red = a + d ? 5 - green : 0;
    squares.replaceChildren(...Array.from({ length: 5 }, (_, n) => el("span", { className: n < green ? "add" : n < green + red ? "del" : "" })));
    const w = sumOf(was);
    const n = sumOf(now);
    const missing = Object.values(now).filter((p) => p.missing).length;
    button.ariaLabel = `Tokens at start: about ${fmt(tokens(n.start))}. Lazy: about ${fmt(tokens(n.lazy))}.`;
    tip.replaceChildren(
      el("span", {}, `Start ${fmt(tokens(w.start))} → ${fmt(tokens(n.start))} ${sign(a, d) || "±0"}`),
      el("span", {}, `Lazy ${fmt(tokens(w.lazy))} → ${fmt(tokens(n.lazy))} ${sign(la, ld) || "±0"}`),
      missing ? el("span", { className: "muted" }, `${missing === 1 ? "1 server is" : `${missing} servers are`} not counted yet. A status check with Codex counts them.`) : null,
      el("span", { className: "muted" }, "This is an estimate based on bytes ÷ 4. Real token use varies by model."));
  };
  return node;
}

export function lineDiff(before, after) {
  const a = before ? before.replace(/\n$/, "").split("\n") : [];
  const b = after.replace(/\n$/, "").split("\n");
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) { endA--; endB--; }
  const context = 3;
  const lines = [];
  if (start > context) lines.push({ kind: "hunk", text: `… ${start - context} lines` });
  for (let i = Math.max(0, start - context); i < start; i++) lines.push({ kind: "same", text: a[i] });
  for (let i = start; i < endA; i++) lines.push({ kind: "del", text: a[i] });
  for (let i = start; i < endB; i++) lines.push({ kind: "add", text: b[i] });
  for (let i = endB; i < Math.min(b.length, endB + context); i++) lines.push({ kind: "same", text: b[i] });
  if (b.length - endB > context) lines.push({ kind: "hunk", text: `… ${b.length - endB - context} lines` });
  return lines;
}
