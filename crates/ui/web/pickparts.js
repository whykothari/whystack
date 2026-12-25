import { el, icon, getJson, pre } from "./dom.js";
import { feedbackHref } from "./hosted.js";
import { AGENT_LABELS, changeList, FILE_NOTES, inToolsFold, mcpList, serverKey } from "./pickfolds.js";

export const SEARCH_FROM = 6;
function firstSentence(text) {
  const sentence = (text || "").trim().split(/(?<=\.)\s/)[0];
  return sentence.length > 90 ? `${sentence.slice(0, 88).trimEnd()}…` : sentence;
}
export const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;
export function modeList(model, names) {
  const known = new Set(names);
  const list = [];
  for (const role of model?.roles ?? []) {
    if (role.name === "core" || !known.has(role.name)) continue;
    const skills = role.skills.filter((s) => s.kind !== "sub-role").length;
    const tools = role.tools?.length ?? 0;
    list.push({
      name: role.name,
      about: firstSentence(role.description),
      meta: [plural(skills, "skill"), tools ? plural(tools, "tool") : null].filter(Boolean).join(" · "),
      role,
    });
    for (const sub of role.skills.filter((s) => s.kind === "sub-role" && known.has(s.name))) {
      list.push({ name: sub.name, of: role.name, about: firstSentence(sub.description), meta: `sub-role of ${role.name}`, role, sub });
    }
  }
  const listed = new Set(list.map((m) => m.name));
  return [...list, ...names.filter((n) => n !== "none" && !listed.has(n)).map((name) => ({ name, about: "", meta: "" }))];
}
export function projectGroups(projects, spaces) {
  const roleOf = new Map(projects.projects.filter((p) => p.exists).map((p) => [p.dir, p.role]));
  const seen = new Set();
  const groups = [];
  const tree = (t, main) => ({ dir: t.dir, name: t.name, role: roleOf.get(t.dir) ?? null, worktree: true, main: main.name, picked: t.picked || null });
  for (const w of [...spaces.workspaces, ...(spaces.added ?? [])]) {
    const items = w.projects
      .filter((p) => !seen.has(p.dir) && seen.add(p.dir))
      .map((p) => {
        const item = { dir: p.dir, name: p.name, role: roleOf.get(p.dir) ?? null };
        item.worktrees = (p.worktrees ?? []).filter((t) => !seen.has(t.dir) && seen.add(t.dir)).map((t) => tree(t, item));
        return item;
      });
    if (items.length) groups.push({ name: w.path, items });
  }
  const other = projects.projects
    .filter((p) => p.exists && !seen.has(p.dir))
    .map((p) => ({ dir: p.dir, name: p.name, role: p.role, worktree: Boolean(p.worktree), main: p.worktree ?? null, worktrees: [] }));
  if (other.length) groups.push({ name: "Other projects", items: other });
  for (const g of groups) g.items.sort((a, b) => a.name.localeCompare(b.name));
  return groups;
}
export const hasMode = (project) => Boolean(project.role && project.role !== "none");
export function projectTag(p) {
  if (hasMode(p)) return el("span", { className: "journey-tag mode" }, p.role);
  if (p.worktree && p.picked) return el("span", { className: "journey-tag muted", title: `A copy of the mode of ${p.main}. Pick a mode to give this worktree its own.` }, `${p.picked}, a copy`);
  return el("span", { className: "journey-tag muted" }, "no mode");
}
export const worktreeTag = (p) => (p.worktree ? el("span", { className: "journey-tag" }, "worktree") : null);
export function warnings(output) {
  return output.split("\n")
    .map((line) => line.match(/^whystack: warning: (.+)$/)?.[1])
    .filter(Boolean)
    .map((text) => (/^whystack\b/.test(text) ? text : text.charAt(0).toUpperCase() + text.slice(1)) + ".");
}
export function projectSettings(output) {
  return output.split("\n").map((line) => line.match(/^whystack: setting: (.+?) = (.+)$/)).filter(Boolean).map(([, key, raw]) => {
    try {
      return { key, value: JSON.parse(raw) };
    } catch {
      return { key, value: raw };
    }
  });
}
export function broke({ steps, output, buttons }) {
  return [
    el("h3", { className: "journey-title", tabIndex: -1 }, "Something broke"),
    el("p", {}, "Try again later. If it keeps happening, send feedback, so we can fix it."),
    output ? el("details", { className: "journey-details" }, el("summary", {}, "Details"), pre(output)) : null,
    el("div", { className: "journey-foot sticky" }, ...buttons,
      el("a", { className: "button", href: feedbackHref({ title: "Pick a mode: something broke", what: `${steps.map((s, i) => `${i + 1}. ${s}`).join("\n")}\n\nI saw: Something broke.`, where: "Pick a mode in whystack-ui" }), target: "_blank", rel: "noopener" }, icon("message"), "Send feedback")),
  ];
}
export async function twice(call) {
  try {
    return await call();
  } catch {
    await new Promise((resolve) => setTimeout(resolve, 800));
    return call();
  }
}
const settingValues = (v) => (Array.isArray(v) ? v : [v]).map((x) => (typeof x === "string" ? x : JSON.stringify(x)));
export const wordTag = (tag) => (tag ? el("span", { className: `journey-tag-word ${tag}` }, el("span", { className: "visually-hidden" }, ", "), tag) : null);
const unique = (items) => items.filter((n, i) => items.findIndex((m) => m.name === n.name) === i);
function modeOf(model, name) {
  for (const role of model?.roles ?? []) {
    if (role.name === name) return { role, sub: null };
    const sub = role.skills.find((s) => s.kind === "sub-role" && s.name === name);
    if (sub) return { role, sub };
  }
  return null;
}
const roleSkills = (m) => (m?.role ? [...m.role.skills.filter((s) => s.kind !== "sub-role").map((s) => s.name), ...(m.sub ? [m.sub.name] : [])] : []);
function modeParts(mode, model, settings) {
  const role = mode?.role;
  const find = (key) => settings.find((s) => s.key === key);
  const inherit = settingValues(find("inherit")?.value ?? []);
  const modes = inherit.map((name) => modeOf(model, name)).filter(Boolean);
  const skills = roleSkills(mode);
  const configSkills = [...new Set(modes.flatMap(roleSkills))].filter((n) => !skills.includes(n));
  const roleTools = role?.tools ?? [];
  const configTools = [...new Set([...inherit.filter((n) => !modeOf(model, n)), ...modes.flatMap((m) => m.role.tools ?? [])])]
    .filter((t) => !roleTools.includes(t));
  const tools = [...roleTools, ...configTools];
  const off = settingValues(find("mcp_off")?.value ?? []);
  const own = role?.mcpServers ?? [];
  const servers = unique([
    ...(model?.tools ?? []).filter((t) => tools.includes(t.name))
      .flatMap((t) => (t.mcpServers ?? []).map((name) => ({ name, from: t.name, tool: t.name, config: configTools.includes(t.name) }))),
    ...own.map((name) => ({ name })),
    ...modes.flatMap((m) => (m.role.mcpServers ?? []).map((name) => ({ name, from: m.role.name, config: true }))),
  ]).filter((s) => !off.includes(s.name));
  const models = settings.filter((s) => s.key.split(".").pop() === "model").flatMap((s) => settingValues(s.value)
    .map((v) => (AGENT_LABELS[s.key.split(".")[0]] ? `${v} · ${AGENT_LABELS[s.key.split(".")[0]]}` : v)));
  const other = settings.filter((s) => !["inherit", "mcp_off"].includes(s.key) && s.key.split(".").pop() !== "model");
  return { role, skills: [...skills, ...configSkills], configSkills, tools, configTools, off, own, servers, models, other };
}
const utf8 = new TextEncoder();
function modeItems(model, parts, sizes) {
  const items = { skills: new Map(), tools: new Map(), servers: new Map(), toolLists: new Map(), lists: new Map() };
  const missing = { tools: [], servers: [] };
  if (!parts?.role) return { items, missing };
  const bytes = (s) => utf8.encode(`- ${s.name}: ${s.description}\n`).length;
  for (const role of model?.roles ?? []) {
    if (role.name === "core") continue;
    for (const s of role.skills) if (s.claude === "auto" && parts.skills.includes(s.name)) items.skills.set(s.folder, bytes(s));
  }
  for (const tool of model?.tools ?? []) {
    if (parts.tools.includes(tool.name)) for (const s of tool.skills) if (s.claude === "auto") items.tools.set(s.folder, bytes(s));
  }
  const known = new Map(Object.entries(sizes ?? {}).map(([name, size]) => [serverKey(name), size]));
  for (const server of parts.servers) {
    const key = serverKey(server.name);
    const size = known.get(key);
    if (!size) {
      missing[server.tool ? "tools" : "servers"].push(key);
      continue;
    }
    items[server.tool ? "tools" : "servers"].set(`mcp:${key}`, size.names);
    items[server.tool ? "toolLists" : "lists"].set(key, size.bytes);
  }
  return { items, missing };
}
function tokenDiff(was, now) {
  const sum = (from, not) => [...from].reduce((n, [k, b]) => n + (not.has(k) ? 0 : b), 0);
  return { added: Math.round(sum(now, was) / 4), removed: Math.round(sum(was, now) / 4) };
}
function sizesOf(ctx) {
  ctx.sizes ??= getJson("api/mcp/sizes").catch(() => ({}));
  return ctx.sizes;
}
const DIFF_PARTS = { mode: "per new session", skills: "from skills", tools: "from tool skills and MCP tool names", servers: "from MCP tool names" };
function tokenDiffs(ctx, model, was, now) {
  const fmt = (n) => (Math.round(n / 10) * 10).toLocaleString();
  const mark = (kind) => {
    const numbers = el("span", { className: "token-numbers" });
    const squares = el("span", { className: "token-squares", ariaHidden: "true" });
    const button = el("button", { type: "button", className: "token-diff" }, numbers, squares);
    const id = `token-tip-${kind}`;
    button.setAttribute("aria-describedby", id);
    const tip = el("span", { className: "reason-tip-text token-tip", role: "tooltip", id });
    const later = el("span", { className: "token-later muted", hidden: true });
    const node = el("span", { className: "reason-tip token-diff-tip" }, button, tip);
    node.later = later;
    node.fill = ({ added, removed }, extra = "", lists = null) => {
      numbers.replaceChildren(...[
        added ? el("span", { className: "token-add" }, `+${fmt(added)}`) : null,
        removed ? el("span", { className: "token-del" }, `−${fmt(removed)}`) : null,
        added || removed ? null : el("span", { className: "muted" }, "±0"),
      ].filter(Boolean));
      const total = added + removed;
      const green = total ? Math.round((5 * added) / total) : 0;
      const red = total ? 5 - green : 0;
      squares.replaceChildren(...Array.from({ length: 5 }, (_, n) =>
        el("span", { className: n < green ? "add" : n < green + red ? "del" : "" })));
      button.ariaLabel = `Tokens: about ${fmt(added)} added, ${fmt(removed)} removed`;
      const nums = [added ? `+${fmt(added)}` : "", removed ? `−${fmt(removed)}` : ""].filter(Boolean).join(" ");
      const full = lists ? [lists.added ? `+${fmt(lists.added)}` : "", lists.removed ? `−${fmt(lists.removed)}` : ""].filter(Boolean).join(" ") : "";
      later.hidden = !full;
      later.replaceChildren(...(lists ? [
        lists.added ? el("span", { className: "token-add" }, `+${fmt(lists.added)}`) : null,
        lists.added && lists.removed ? " " : null,
        lists.removed ? el("span", { className: "token-del" }, `−${fmt(lists.removed)}`) : null,
        full ? " on use" : null,
      ] : []).filter(Boolean));
      tip.replaceChildren(...[
        el("strong", {}, nums ? `${nums} tokens ${DIFF_PARTS[kind]}` : "No token change"),
        full ? el("span", {}, `Full tool lists (${full}) load only when used. Gemini CLI and OpenCode load them at start.`) : null,
        el("span", { className: "muted" }, [`Rough estimate (bytes ÷ 4). Varies by model.`, extra].filter(Boolean).join(" ")),
      ].filter(Boolean));
    };
    return node;
  };
  const marks = { mode: mark("mode"), skills: mark("skills"), tools: mark("tools"), servers: mark("servers") };
  const note = el("p", { className: "muted small-text journey-context-note", hidden: true });
  const draw = (sizes) => {
    const a = modeItems(model, was, sizes);
    const b = modeItems(model, now, sizes);
    const parts = ["skills", "tools", "servers"].map((k) => [k, tokenDiff(a.items[k], b.items[k])]);
    const servers = (n) => (n === 1 ? "1 server" : `${n} servers`);
    const gapOf = (n) => (n ? `${servers(n)} not counted.` : "");
    const count = (k) => new Set([...(a.missing[k] ?? []), ...(b.missing[k] ?? [])]).size;
    const missing = count("tools") + count("servers");
    const lists = { tools: tokenDiff(a.items.toolLists, b.items.toolLists), servers: tokenDiff(a.items.lists, b.items.lists) };
    for (const [k, d] of parts) marks[k].fill(d, gapOf(count(k)), lists[k] ?? null);
    const sum = (ds) => ds.reduce((t, d) => ({ added: t.added + d.added, removed: t.removed + d.removed }), { added: 0, removed: 0 });
    marks.mode.fill(sum(parts.map(([, d]) => d)), gapOf(missing), sum([lists.tools, lists.servers]));
    note.hidden = !missing;
    note.textContent = `Not counted yet: ${servers(missing)}. A status check with Codex counts them.`;
  };
  draw({});
  const load = () => sizesOf(ctx).then(draw);
  load();
  return { marks, note, refresh: () => { ctx.sizes = null; load(); } };
}
function termOf(text) {
  const m = /^(.*) \((\d+)\)$/.exec(text);
  return m ? [m[1], el("span", { className: "journey-count" }, m[2])] : [text];
}
export function pickSummary(ctx, p, mode, model, { choice = null, settings = [], oldMode = null, fromMode = null, body = null } = {}) {
  const merged = choice === "keep";
  const now = modeParts(mode, model, merged ? settings : []);
  const before = choice ? modeParts(oldMode, model, settings) : null;
  const was = before ?? (fromMode ? modeParts(fromMode, model, []) : null);
  const tagged = (names, config, old) => [
    ...names.map((name) => ({ name, tag: config.includes(name) ? "config" : old && !old.includes(name) ? "new" : null })),
    ...(old ?? []).filter((name) => !names.includes(name)).map((name) => ({ name, tag: "gone" })),
  ];
  const list = (items, none, kind = "") => items.length
    ? el("ul", { className: `journey-names ${kind}`.trim() }, ...items.map((n) => el("li", { className: n.tag === "gone" ? "gone" : "" }, n.name, wordTag(n.tag))))
    : el("span", { className: "muted" }, none);
  const count = (items) => items.filter((n) => n.tag !== "gone").length;
  const row = (term, ...value) => [el("dt", {}, ...termOf(term)), el("dd", {}, ...value)];
  const diffRow = (dt, mark, value, ...below) => [dt, el("dd", { className: "journey-diff-row" }, el("div", { className: "journey-diff-main" }, value), mark,
    mark.later ?? null, ...below.filter(Boolean).map((node) => {
      node.classList.add("journey-diff-below");
      return node;
    }))];
  const withCheck = (mark, button) => (button ? Object.assign(el("div", { className: "journey-diff-end" }, mark, button), { later: mark.later }) : mark);
  const about = mode?.sub?.description || now.role?.description || "";
  const changes = changeList(ctx, p, now.servers.length > 0, body);
  const tokens = tokenDiffs(ctx, model, was, now);
  const skills = tagged(now.skills, now.configSkills, before?.skills);
  const toolOf = (name) => (model?.tools ?? []).find((t) => t.name === name);
  const tools = tagged(now.tools, now.configTools, before?.tools).map((t) => {
    const tool = toolOf(t.name);
    const own = t.tag === "gone" ? [] : tool?.mcpServers ?? [];
    return { ...t, servers: own.filter((n) => !now.off.includes(n)), off: own.length > 0 && own.every((n) => now.off.includes(n)),
      skills: t.tag === "gone" ? [] : tool?.skills ?? [] };
  });
  const toolServers = new Set(tools.flatMap((t) => (t.tag === "gone" ? [] : toolOf(t.name)?.mcpServers ?? [])));
  const toolSkills = tools.flatMap((t) => t.skills.map((s) => ({ name: s.name, from: t.name })));
  const beforeServers = before ? before.servers.filter((s) => !s.tool).map((s) => s.name) : null;
  const servers = now.servers.filter((s) => !s.tool)
    .map((s) => ({ ...s, tag: s.config ? "config" : beforeServers && !beforeServers.includes(s.name) ? "new" : null }));
  const names = now.servers.map((s) => s.name);
  const extra = [
    ...now.off.filter((name) => !toolServers.has(name)).map((name) => ({ name, off: true, tag: "config" })),
    ...(beforeServers ?? []).filter((n) => !names.includes(n) && !now.off.includes(n)).map((name) => ({ name, tag: "gone" })),
  ];
  const models = tagged(now.models, now.models, before?.models);
  const keys = [...new Set([...now.other, ...(before?.other ?? [])].map((s) => s.key))];
  const values = (list_, key) => settingValues(list_.find((s) => s.key === key)?.value ?? []);
  const serverCount = servers.length + extra.filter((x) => x.off).length;
  const mcp = mcpList(ctx, p, servers, () => changes.redraw(), { extra, choice, onChecked: tokens.refresh, tools });
  const checkOnTools = tools.some((t) => t.servers.length);
  const otherRow = ([dt, dd]) => {
    const show = (on) => { dt.hidden = !on; dd.hidden = !on; };
    show(servers.length > 0 || extra.length > 0 || !checkOnTools);
    mcp.onShow = () => show(true);
    return [dt, dd];
  };
  const meta = [mode?.name, plural(count(skills), "skill"), plural(count(tools), "tool"), serverCount ? plural(serverCount, "other MCP server") : null,
    choice === "keep" ? "merged" : choice === "only" ? "overridden" : null].filter(Boolean).join(" · ");
  return el("details", { className: "journey-config", open: summaryOpen, ontoggle: (e) => { summaryOpen = e.target.open; } },
    el("summary", {},
      el("span", { className: "journey-config-head" }, el("span", { className: "journey-config-title" }, "Mode config"), el("span", { className: "muted small-text" }, meta)),
      icon("chevron")),
    el("dl", { className: "journey-summary" },
      ...row("Project", el("span", { className: "journey-choice-name" }, p.name), el("span", { className: "muted small-text" }, p.dir)),
      ...diffRow(el("dt", {}, "Mode"), tokens.marks.mode,
        el("span", { className: "journey-mode-change" }, el("span", { className: "muted" }, hasMode(p) ? p.role : "No mode"), " → ", el("strong", {}, mode?.name ?? ""))),
      ...(choice ? row("Existing config", merged ? "Merged." : "Overridden on this computer.") : []),
      ...(about ? row("About", about) : []),
      ...diffRow(el("dt", {}, ...termOf(`Skills (${count(skills)})`)), tokens.marks.skills,
        list(skills, toolSkills.length ? "No skills but the ones in tools" : "No skills", "skill"),
        inToolsFold(toolSkills.length, () => el("ul", { className: "journey-names skill in-tools" },
          ...toolSkills.map((s) => el("li", {}, s.name, s.from === s.name ? null : el("span", { className: "muted" }, ` · ${s.from}`)))))),
      ...diffRow(el("dt", {}, ...termOf(`Tools (${count(tools)})`)), withCheck(tokens.marks.tools, checkOnTools ? mcp.check : null), mcp.tools,
        checkOnTools ? tokens.note : null),
      ...otherRow(diffRow(el("dt", {}, ...termOf(`Other MCP servers (${serverCount})`)), withCheck(tokens.marks.servers, checkOnTools ? null : mcp.check), mcp,
        checkOnTools ? null : tokens.note)),
      ...(models.length ? row(`Models (${count(models)})`, list(models, "")) : []),
      ...keys.flatMap((key) => {
        const items = tagged(values(now.other, key), values(now.other, key), before ? values(before.other, key) : null);
        return row(`${key} (${count(items)})`, list(items, ""));
      }),
      ...row("Changes", changes)));
}
let summaryOpen = true;

export function configFold(state, model, mode) {
  const { settings, codex } = state.check;
  const pills = (items) => el("ul", { className: "journey-names" }, ...items.map((item) => el("li", {}, item)));
  const row = (term, ...value) => [el("dt", {}, ...termOf(term)), el("dd", {}, ...value)];
  const list = (term, items) => (items.length ? row(`${term} (${items.length})`, pills(items)) : []);
  const label = (key) => key.replace(/[._]/g, " ").replace(/^./, (c) => c.toUpperCase());
  const provider = (key) => AGENT_LABELS[key.split(".")[0]];
  const models = settings.filter((s) => s.key.split(".").pop() === "model");
  const other = settings.filter((s) => !["inherit", "mcp_off"].includes(s.key) && !models.includes(s));
  const parts = modeParts(mode, model, settings);
  const { skills, tools, off: offList } = parts;
  const servers = parts.servers.map((s) => s.name);
  const providers = [...new Set(settings.map((s) => provider(s.key)).filter(Boolean))];
  const about = mode?.sub?.description || mode?.role?.description || "";
  return el("details", { className: "journey-config", open: state.configOpen, ontoggle: (e) => { state.configOpen = e.target.open; } },
    el("summary", {},
      el("span", { className: "journey-config-head" }, el("span", { className: "journey-config-title" }, "Existing config"),
        el("span", { className: "muted small-text" }, [mode?.name, skills.length && plural(skills.length, "skill"), tools.length && plural(tools.length, "tool"),
          (servers.length + offList.length) && plural(servers.length + offList.length, "MCP server")].filter(Boolean).join(" · ") || plural(settings.length, "setting"))),
      icon("chevron")),
    el("dl", { className: "journey-summary" },
    ...(mode ? row("Mode", el("strong", {}, mode.name)) : []),
    ...(about ? row("About", about) : []),
    ...list("Skills", skills),
    ...list("Tools", tools),
    ...(servers.length || offList.length ? row(`MCP servers (${servers.length + offList.length})`, el("ul", { className: "journey-names" },
      ...servers.map((name) => el("li", {}, name)),
      ...offList.map((name) => el("li", { className: "journey-mcp" }, el("span", { className: "journey-dot t-muted", ariaHidden: "true" }),
        name, el("span", { className: "journey-dot-word muted" }, " · off"))))) : []),
    ...list("Providers", providers),
    ...list("Models", models.flatMap((s) => settingValues(s.value).map((v) => (provider(s.key) ? `${v} · ${provider(s.key)}` : v)))),
    ...other.flatMap((s) => (Array.isArray(s.value) ? list(label(s.key), settingValues(s.value)) : row(label(s.key), settingValues(s.value)[0]))),
    ...(codex.length ? row(`Files (${codex.length})`, el("div", { className: "journey-changes" }, el("ul", { ariaLabel: "Files in the existing config" },
      ...codex.map((path) => {
        const slash = path.lastIndexOf("/") + 1;
        return el("li", { title: FILE_NOTES[path] ?? "" }, el("code", {}, el("span", { className: "muted" }, path.slice(0, slash)), path.slice(slash)));
      })))) : [])));
}

export function barItem(s, n, { done, label, current, onclick }) {
  const said = el("span", { className: "visually-hidden" }, label === s.step ? `Step ${n} of 4, ` : `Step ${n} of 4, ${s.step}: `);
  const state = el("span", { className: "visually-hidden" }, s.half ? ", now, one question first" : current ? ", now" : done ? ", done" : "");
  const parts = [
    el("span", { className: "journey-bar-dot", ariaHidden: "true" }, done ? icon("check") : el("span", {}, String(n))),
    said, el("span", { className: "journey-bar-text" }, label), state,
  ];
  const className = `journey-bar-item${done ? " done" : ""}${current ? " current" : ""}${s.half ? " half" : ""}`;
  const inner = onclick && !current
    ? el("button", { type: "button", className, onclick, title: `Open the ${s.step.toLowerCase()} step` },
      ...parts, el("span", { className: "visually-hidden" }, `. Open the ${s.step.toLowerCase()} step`))
    : el("span", { className }, ...parts);
  return el("li", { ariaCurrent: current ? "step" : null }, inner);
}
