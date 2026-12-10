import { el, icon, getJson, postJson, pre, openInspector, closeInspector } from "./dom.js";
import { approvalFiles, forgetPreview, previewHref, previewStamp, projectHref, workspaceAdder } from "./projects.js";
import { feedbackHref } from "./hosted.js";

const SEARCH_FROM = 6;

function firstSentence(text) {
  const sentence = (text || "").trim().split(/(?<=\.)\s/)[0];
  return sentence.length > 90 ? `${sentence.slice(0, 88).trimEnd()}…` : sentence;
}

const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;

function modeList(model, names) {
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

function projectGroups(projects, spaces) {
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

const hasMode = (project) => Boolean(project.role && project.role !== "none");

function projectTag(p) {
  if (hasMode(p)) return el("span", { className: "journey-tag mode" }, p.role);
  if (p.worktree && p.picked) return el("span", { className: "journey-tag muted", title: `A copy of the mode of ${p.main}. Pick a mode to give this worktree its own.` }, `${p.picked}, a copy`);
  return el("span", { className: "journey-tag muted" }, "no mode");
}

const worktreeTag = (p) => (p.worktree ? el("span", { className: "journey-tag" }, "worktree") : null);

function warnings(output) {
  return output.split("\n")
    .map((line) => line.match(/^whystack: warning: (.+)$/)?.[1])
    .filter(Boolean)
    .map((text) => (/^whystack\b/.test(text) ? text : text.charAt(0).toUpperCase() + text.slice(1)) + ".");
}

function projectSettings(output) {
  return output.split("\n").map((line) => line.match(/^whystack: setting: (.+?) = (.+)$/)).filter(Boolean).map(([, key, raw]) => {
    try {
      return { key, value: JSON.parse(raw) };
    } catch {
      return { key, value: raw };
    }
  });
}

const approvalSum = (output) => output.match(/^whystack: approval: ([0-9a-f]+)$/m)?.[1] ?? null;

function broke({ steps, output, buttons }) {
  return [
    el("h3", { className: "journey-title", tabIndex: -1 }, "Something broke"),
    el("p", {}, "Try again later. If it keeps happening, send feedback, so we can fix it."),
    output ? el("details", { className: "journey-details" }, el("summary", {}, "Details"), pre(output)) : null,
    el("div", { className: "journey-foot sticky" }, ...buttons,
      el("a", { className: "button", href: feedbackHref({ title: "Pick a mode: something broke", what: `${steps.map((s, i) => `${i + 1}. ${s}`).join("\n")}\n\nI saw: Something broke.`, where: "Pick a mode in whystack-ui" }), target: "_blank", rel: "noopener" }, icon("message"), "Send feedback")),
  ];
}

async function twice(call) {
  try {
    return await call();
  } catch {
    await new Promise((resolve) => setTimeout(resolve, 800));
    return call();
  }
}

const settingValues = (v) => (Array.isArray(v) ? v : [v]).map((x) => (typeof x === "string" ? x : JSON.stringify(x)));
const wordTag = (tag) => (tag ? el("span", { className: `journey-tag-word ${tag}` }, el("span", { className: "visually-hidden" }, ", "), tag) : null);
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

function pickSummary(ctx, p, mode, model, { choice = null, settings = [], oldMode = null, fromMode = null, body = null } = {}) {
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

const SHOWN_TOOLS = 6;
let toolsOpen = false;
function toolPills(chips) {
  const list = el("ul", { className: "journey-names tool" }, ...chips);
  const rest = chips.slice(SHOWN_TOOLS);
  if (!rest.length) return list;
  const button = el("button", { type: "button", className: "journey-more" });
  const draw = () => {
    for (const chip of rest) chip.hidden = !toolsOpen;
    button.ariaExpanded = String(toolsOpen);
    button.textContent = toolsOpen ? "Show less" : `+${rest.length} more`;
  };
  button.onclick = () => {
    toolsOpen = !toolsOpen;
    draw();
  };
  list.append(el("li", { className: "journey-more-item" }, button));
  draw();
  return list;
}

const SESSION_AGENTS = ["claude", "codex"];

function nextSession(p, from) {
  return el("section", { className: "journey-next", ariaLabel: "Next step" },
    el("p", { className: "journey-next-head" }, "Start a new agent session"),
    el("p", { className: "muted small-text" }, from ? `A session that is open now keeps ${from}.` : "A session that is open now keeps its old setup."),
    ...SESSION_AGENTS.map((agent) => commandRow(`cd ${shellDir(p.dir)} && ${agent}`)));
}

function shellDir(dir) {
  if (/^[\w./~+-]+$/.test(dir)) return dir;
  const [lead, rest] = dir.startsWith("~/") ? ["~/", dir.slice(2)] : ["", dir];
  return `${lead}'${rest.replace(/'/g, "'\\''")}'`;
}

function commandRow(command) {
  const say = el("span", { className: "visually-hidden", ariaLive: "polite" });
  const copy = el("button", { type: "button", className: "icon-button", ariaLabel: `Copy ${command}`, title: "Copy" }, icon("copy"));
  const back = (ms) => setTimeout(() => {
    copy.replaceChildren(icon("copy"));
    say.textContent = "";
  }, ms);
  const code = el("code", {}, command);
  const select = () => {
    const range = document.createRange();
    range.selectNodeContents(code);
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    say.textContent = "The command is selected. Copy it with the keyboard.";
    back(4000);
  };
  copy.onclick = () => (navigator.clipboard ? navigator.clipboard.writeText(command) : Promise.reject(new Error("no clipboard"))).then(
    () => { copy.replaceChildren(icon("check")); say.textContent = "Copied"; back(2000); }, select);
  return el("div", { className: "journey-command" }, code, copy, say);
}

let changesOpen = false;

function changedFold(dir, n, link) {
  const data = getJson(`api/project/changes?dir=${encodeURIComponent(dir)}`);
  const lines = (added, removed) => [el("span", { className: "token-add" }, `+${added}`), " ", el("span", { className: "token-del" }, `\u2212${removed}`)];
  const counts = el("span", { className: "journey-changed-sum" });
  data.then((d) => counts.replaceChildren(...lines(d.changes.reduce((s, c) => s + c.added, 0), d.changes.reduce((s, c) => s + c.removed, 0))), () => {});
  const holder = el("div", { className: "journey-changed" });
  const button = el("button", { type: "button", className: "link-button journey-fold" }, icon("chevron"), `${plural(n, "file")} changed`, counts);
  let list = null;
  const draw = () => {
    button.ariaExpanded = String(changesOpen);
    if (changesOpen && !list) {
      holder.append((list = el("ul", { className: "journey-changed-list" }, el("li", { className: "muted" }, "Reading the changes."))));
      data.then(
        (d) => list.replaceChildren(...d.changes.map((c) => el("li", {}, el("code", {}, c.path), el("span", {}, ...lines(c.added, c.removed))))),
        (error) => list.replaceChildren(el("li", { className: "warn" }, `Cannot read the changes: ${error.message}`)));
    }
    if (list) list.hidden = !changesOpen;
  };
  button.onclick = () => {
    changesOpen = !changesOpen;
    draw();
  };
  holder.append(el("div", { className: "journey-changed-head" }, button, link));
  draw();
  return holder;
}

let skillsFoldOpen = false;
function inToolsFold(n, body) {
  if (!n) return null;
  let made = null;
  const holder = el("div", { className: "journey-in-tools" });
  const button = el("button", { type: "button", className: "link-button journey-fold" });
  const draw = () => {
    const open = skillsFoldOpen;
    if (open && !made) holder.append((made = body()));
    if (made) made.hidden = !open;
    button.ariaExpanded = String(open);
    button.replaceChildren(icon("chevron"), `${open ? "Hide" : "Show"} ${plural(n, "skill")} in tools`);
  };
  button.onclick = () => {
    skillsFoldOpen = !skillsFoldOpen;
    draw();
  };
  holder.prepend(button);
  draw();
  return holder;
}

const MCP_STATES = {
  ok: [0, "ok", "connected"],
  listed: [1, "muted", "set up"],
  disabled: [2, "muted", "off"],
  off: [2, "muted", "off"],
  unknown: [3, "muted", "unknown"],
  absent: [4, "muted", "not on yet"],
  pending: [5, "warn", "not approved"],
  needs_login: [6, "warn", "sign in"],
  failed: [7, "fail", "failed"],
};
const AGENT_LABELS = { claude: "Claude", codex: "Codex", opencode: "OpenCode", antigravity: "Antigravity", cursor: "Cursor", vscode: "VS Code", copilot: "Copilot" };

const serverKey = (name) => name.replace(/^plugin:[^:]+:/, "").replace(/^claude\.ai /, "").toLowerCase();

const newChecks = () => ({ files: new Map(), mcp: new Map(), off: null });

function filesOf(ctx, dir) {
  if (!ctx.files.has(dir)) {
    const check = getJson(`api/use/files?dir=${encodeURIComponent(dir)}`);
    check.catch(() => ctx.files.delete(dir));
    ctx.files.set(dir, check);
  }
  return ctx.files.get(dir);
}

function offPick(ctx, dir, choice) {
  return filesOf(ctx, dir).catch(() => ({})).then((files) => {
    if (!ctx.off || ctx.off.dir !== dir || ctx.off.choice !== choice) {
      const start = new Set(choice === "only" ? [] : files.mcpOff ?? []);
      ctx.off = { dir, choice, start, now: new Set(start) };
    }
    return ctx.off;
  });
}
function offChange(ctx) {
  const pick = ctx.off;
  if (!pick) return null;
  const same = pick.start.size === pick.now.size && [...pick.now].every((n) => pick.start.has(n));
  return same ? null : [...pick.now];
}

function mcpList(ctx, p, servers, onOff, { extra = [], choice = null, onChecked = null, tools = [] } = {}) {
  const probe = (chip, names, dot, word) => ({ chip, names, dot, word });
  const serverChip = (server) => {
    const dot = el("span", { className: "journey-dot t-muted", ariaHidden: "true" });
    const word = el("span", { className: "journey-dot-word muted" });
    const chip = el("li", { className: "journey-mcp" }, dot, server.name,
      server.from && server.from !== server.name ? el("span", { className: "muted" }, ` from ${server.from}`) : null, word,
      wordTag(server.tag));
    return probe(chip, [server.name], dot, word);
  };
  const chips = servers.map(serverChip);
  const toolChips = tools.map((t) => {
    const hasDot = t.servers.length > 0 || t.off;
    const dot = hasDot ? el("span", { className: "journey-dot t-muted", ariaHidden: "true" }) : null;
    const word = el("span", { className: "journey-dot-word muted" }, t.off ? " · off" : "");
    const skills = t.skills.length ? el("span", { className: "muted" }, ` · ${plural(t.skills.length, "skill")}`) : null;
    const chip = el("li", { className: `journey-tool${t.tag === "gone" ? " gone" : ""}` }, dot, t.name, skills, word, wordTag(t.tag));
    return probe(chip, t.servers, dot, word);
  }).map((c) => ({ ...c, probes: c.names.length > 0 }));
  const probes = [...chips, ...toolChips.filter((c) => c.probes)];
  const others = el("div", { className: "journey-mcp-others", hidden: true });
  const checkButton = el("button", { type: "button", className: "icon-button", ariaLabel: "Check the status of each MCP server",
    title: "Check status: starts each server in each agent" }, icon("sync"));
  const holder = el("div", {},
    servers.length || extra.length
      ? el("ul", { className: "journey-names" }, ...chips.map((c) => c.chip), ...extra.map((x) => el("li", { className: `journey-mcp${x.tag === "gone" ? " gone" : ""}` },
        el("span", { className: "journey-dot t-muted", ariaHidden: "true" }), x.name, x.off ? el("span", { className: "journey-dot-word muted" }, " · off") : null, wordTag(x.tag))))
      : el("span", { className: "muted" }, "None from this mode"),
    others);
  const changed = (i) => (tools[i].tag ? 0 : 1);
  const ordered = toolChips.map((c, i) => [c.chip, changed(i)]).sort((x, y) => x[1] - y[1]).map(([chip]) => chip);
  holder.tools = tools.length ? toolPills(ordered) : el("span", { className: "muted" }, "No tools");
  holder.check = checkButton;
  const pickReady = offPick(ctx, p.dir, choice);
  const run = () => {
    checkButton.hidden = true;
    for (const { dot, word } of probes) {
      dot.className = "journey-dot checking";
      word.textContent = " · checking";
    }
    const fresh = !ctx.mcp.has(p.dir);
    if (fresh) {
      const check = getJson(`api/mcp?dir=${encodeURIComponent(p.dir)}`);
      check.catch(() => ctx.mcp.delete(p.dir));
      ctx.mcp.set(p.dir, check);
    }
    Promise.all([ctx.mcp.get(p.dir), pickReady]).then(([data, pick]) => {
      if (fresh) onChecked?.();
      const agents = data.agents ?? [];
      const found = new Set();
      const worstOf = (states) => states.reduce((w, st) => (MCP_STATES[st][0] > MCP_STATES[w][0] ? st : w), states[0] ?? "absent");
      for (const { names, chip, dot, word } of probes) {
        const rows = names.map((name) => (data.servers ?? []).find((s) => serverKey(s.name) === serverKey(name)));
        for (const row of rows) if (row) found.add(row.name);
        const each = agents.map((a) => [a, worstOf(rows.map((row) => row?.[a]?.state ?? "absent").filter((st) => MCP_STATES[st]))])
          .filter(([, st]) => MCP_STATES[st]);
        const worst = each.reduce((w, [, st]) => (MCP_STATES[st][0] > MCP_STATES[w][0] ? st : w), each.length ? each[0][1] : "absent");
        const [, tone, label] = MCP_STATES[worst];
        dot.className = `journey-dot t-${tone}`;
        word.className = worst === "ok" ? "visually-hidden" : `journey-dot-word ${tone === "muted" ? "muted" : `t-${tone}`}`;
        word.textContent = worst === "ok" ? ", connected" : ` · ${label}`;
        chip.title = each.length ? each.map(([a, st]) => `${AGENT_LABELS[a] ?? a}: ${MCP_STATES[st][2]}`).join(", ") : "No agent checked";
      }
      const listed = (name) => extra.some((x) => serverKey(x.name) === serverKey(name));
      const names = [...new Set([
        ...(data.servers ?? []).filter((s) => !found.has(s.name) && agents.some((a) => s[a]?.state === "ok")).map((s) => s.name),
        ...pick.now,
      ])].filter((name) => !listed(name));
      if (!names.length) return;
      const pill = (name) => {
        const said = el("span", { className: "visually-hidden" });
        const button = el("button", { type: "button", className: "journey-pill" },
          el("span", { className: "journey-dot", ariaHidden: "true" }), el("span", { className: "journey-pill-name" }, serverKey(name)), said);
        const draw = () => {
          const off = pick.now.has(name);
          button.classList.toggle("off", off);
          button.ariaPressed = String(!off);
          said.textContent = off ? ", off in this project" : ", on";
          button.title = off ? `Turn ${name} on again in this project` : `Leave ${name} off in this project`;
        };
        button.onclick = () => {
          if (pick.now.has(name)) pick.now.delete(name);
          else pick.now.add(name);
          draw();
          onOff?.();
        };
        draw();
        return el("li", {}, button);
      };
      others.hidden = false;
      holder.onShow?.();
      others.replaceChildren(
        el("p", { className: "muted small-text" }, "Also on in every mode. Click one to turn it off here."),
        el("ul", { className: "journey-names" }, ...names.map(pill)));
    }).catch((error) => {
      for (const { dot, word } of probes) {
        dot.className = "journey-dot t-muted";
        word.className = "journey-dot-word muted";
        word.textContent = " · not checked";
      }
      others.hidden = false;
      holder.onShow?.();
      others.replaceChildren(el("p", { className: "muted small-text" }, `Cannot check the servers: ${error.message}`));
    });
  };
  checkButton.onclick = run;
  if (ctx.mcp.has(p.dir)) run();
  return holder;
}

function useBody(ctx, dir, role, choice, check) {
  const off = offChange(ctx);
  const merge = choice === "keep" && check?.approval;
  return { dir, role, ...(merge ? { yesFor: check.approval } : {}), onlyMode: choice === "only", ...(off ? { mcpOff: off } : {}), trustCodex: Boolean(ctx.trust) };
}

const FILE_NOTES = {
  ".whystack/config.toml": "the mode pick",
  ".claude/settings.local.json": "plugins for Claude",
  ".codex/config.toml": "plugins and MCP servers for Codex",
  "~/.codex/config.toml": "Codex trust for this project",
  "~/.claude.json": "MCP servers for this project, and the ones it leaves off",
};

function changeList(ctx, p, mcp, body) {
  const holder = el("div", { className: "journey-changes" }, el("p", { className: "muted small-text" }, "Checking the files…"));
  let files = null;
  const draw = () => {
    const shown = files.filter((f) => (!f.mcp || mcp || offChange(ctx)) && (f.path !== "~/.codex/config.toml" || ctx.trust));
    const asksTrust = files.some((f) => f.path === "~/.codex/config.toml");
    const trustBox = el("input", { type: "checkbox", checked: Boolean(ctx.trust) });
    trustBox.onchange = () => {
      ctx.trust = trustBox.checked;
      draw();
    };
    const made = shown.filter((f) => !f.exists).length;
    const full = el("a", { className: "diff-link", href: previewHref(p.dir), onclick: () => previewHref(p.dir, body(), reopen),
      title: "See each line that Apply will change. Nothing changes yet." }, icon("diff"), "Full diff", icon("chevron"));
    holder.replaceChildren(
      el("div", { className: "journey-changes-head" },
        el("p", { className: "muted small-text" }, `${plural(shown.length, "file")} that Apply writes · ${made} new, ${shown.length - made} existing`), full),
      el("ul", { ariaLabel: "Files that Apply writes" }, ...shown.map((f) => {
        const slash = f.path.lastIndexOf("/") + 1;
        return el("li", { title: FILE_NOTES[f.path] ?? "" },
          el("code", {}, el("span", { className: "muted" }, f.path.slice(0, slash)), f.path.slice(slash)),
          el("span", { className: `journey-change-mark ${f.exists ? "mod" : "add"}`, title: f.exists ? "Existing file" : "New file" },
            icon(f.exists ? "square-dot" : "square-plus"), el("span", { className: "visually-hidden" }, f.exists ? ", existing" : ", new")));
      })),
      ...(asksTrust ? [el("label", { className: "small-text" }, trustBox, " Trust this project in Codex. Codex then reads its .codex files and runs their hooks and MCP servers.")] : []));
  };
  holder.redraw = () => files && draw();
  filesOf(ctx, p.dir).then((data) => {
    files = data.files;
    draw();
  }).catch((error) => holder.replaceChildren(el("p", { className: "muted small-text" }, error.message)));
  return holder;
}

let reopen = null;

export function openPickMode(model, kept = null, keptChecks = null) {
  const state = kept ?? { groups: null, modes: [], project: null, mode: null, run: null, check: null, choice: null, configOpen: false, step: 0, query: "", picker: false, error: null };
  const ctx = keptChecks ?? newChecks();
  const body = el("div", { className: "journey" });
  const bar = el("ol", { className: "journey-bar", ariaLabel: "Steps" });
  reopen = () => openPickMode(model, state, ctx);
  const steps = { project: el("section", { className: "journey-step" }), mode: el("section", { className: "journey-step" }), settings: el("section", { className: "journey-step" }), apply: el("section", { className: "journey-step" }) };

  const heading = (n, text) => el("h3", { className: "journey-title", tabIndex: -1 }, text);
  const show = (section, ...nodes) => {
    section.replaceChildren(...nodes.filter(Boolean));
    section.hidden = nodes.filter(Boolean).length === 0;
  };
  const focus = (section) => section.querySelector(".journey-title")?.focus();
  const button = (text, onclick, primary) => el("button", { type: "button", className: primary ? "primary" : "", onclick }, text);
  const retryButton = (onclick, primary) => el("button", { type: "button", className: primary ? "primary" : "", onclick }, icon("sync"), "Try again");
  const applied = () => Boolean(state.run?.result?.ok);
  const running = () => Boolean(state.run?.busy);
  const allProjects = () => state.groups.flatMap((g) => g.items.flatMap((p) => [p, ...(p.worktrees ?? [])]));

  const sections = [steps.project, steps.mode, steps.settings, steps.apply];
  const checked = () => Boolean(state.check && !state.check.busy && !state.check.broke);
  const hasSettings = () => checked() && (state.check.settings.length > 0 || state.check.codex.length > 0);
  const newMode = () => Boolean(state.project && state.mode && state.mode !== state.project.role);
  const reach = (n) => n === 0 || (n === 1 && Boolean(state.project))
    || (n === 2 && newMode() && hasSettings())
    || (n === 3 && newMode() && checked() && (!hasSettings() || Boolean(state.choice)));
  function go(n) {
    if (state.run && !applied()) state.run = null;
    state.step = n;
    drawAll();
    focus(sections[n]);
  }
  function forget() {
    state.check = state.choice = ctx.off = null;
  }
  async function next() {
    const token = { busy: true };
    state.check = token;
    state.choice = null;
    drawAll();
    const p = state.project;
    let check;
    try {
      const result = await twice(() => postJson("api/use", { dir: p.dir, role: state.mode, check: true }));
      const output = result.output || "";
      check = result.ok
        ? { settings: projectSettings(output), codex: approvalFiles(output).filter((f) => f !== ".whystack/config.toml"), approval: approvalSum(output) }
        : { broke: true, output };
    } catch (error) {
      check = { broke: true, output: error.message };
    }
    if (state.check !== token) return;
    state.check = check;
    go(hasSettings() ? 2 : 3);
  }
  function backToProject() {
    state.project = state.mode = state.run = null;
    forget();
    go(0);
  }
  function backToMode() {
    state.run = null;
    forget();
    go(1);
  }

  function drawBar() {
    const open = applied() ? 4 : state.step === 2 ? 3 : state.step;
    const applyAt = hasSettings() && !state.choice ? 2 : 3;
    const list = [
      { at: 0, step: "Project", label: state.project?.name, to: applied() ? backToProject : null },
      { at: 1, step: "Mode", label: state.mode, to: applied() ? backToMode : null },
      { at: 3, go: applyAt, step: "Apply", done: applied(), half: state.step === 2 && !applied() },
      { at: 4, step: "Done", done: applied() },
    ];
    bar.replaceChildren(...list.map((s, i) => {
      const n = i + 1;
      const done = s.done ?? Boolean(s.label);
      const label = s.label ?? s.step;
      const current = s.at === open;
      const target = s.go ?? s.at;
      const onclick = s.at === 4 || running() ? null : applied() ? s.to ?? null : reach(target) ? () => go(target) : null;
      const said = el("span", { className: "visually-hidden" }, label === s.step ? `Step ${n} of 4, ` : `Step ${n} of 4, ${s.step}: `);
      const state_ = el("span", { className: "visually-hidden" }, s.half ? ", now, the config first" : current ? ", now" : done ? ", done" : "");
      const parts = [
        el("span", { className: "journey-bar-dot", ariaHidden: "true" }, done ? icon("check") : el("span", {}, String(n))),
        said, el("span", { className: "journey-bar-text" }, label), state_,
      ];
      const className = `journey-bar-item${done ? " done" : ""}${current ? " current" : ""}${s.half ? " half" : ""}`;
      const inner = onclick && !current
        ? el("button", { type: "button", className, onclick, title: `Open the ${s.step.toLowerCase()} step` },
          ...parts, el("span", { className: "visually-hidden" }, `. Open the ${s.step.toLowerCase()} step`))
        : el("span", { className }, ...parts);
      return el("li", { ariaCurrent: current ? "step" : null }, inner);
    }));
  }

  function choice(p) {
    return el("button", {
      type: "button", className: "journey-choice", onclick: () => pickProject(p), ariaPressed: p.dir === state.project?.dir ? "true" : null,
    }, el("span", { className: "journey-choice-text" }, el("span", { className: "journey-choice-name" }, p.name), el("span", { className: "muted small-text" }, p.dir)),
    worktreeTag(p), projectTag(p));
  }

  function choiceList(items, open = false) {
    return el("div", { className: "journey-choices", role: "group" }, ...items.flatMap((p) => {
      const trees = p.worktrees ?? [];
      if (!trees.length) return [choice(p)];
      const shown = open || trees.some((t) => t.dir === state.project?.dir);
      return [choice(p), el("details", { className: "more journey-worktrees", open: shown },
        el("summary", {}, `${trees.length} ${trees.length === 1 ? "worktree" : "worktrees"} of ${p.name}`),
        el("div", { className: "journey-choices" }, ...trees.map(choice)))];
    }));
  }

  function projectList() {
    const q = state.query.trim().toLowerCase();
    const has = (text) => text.toLowerCase().includes(q);
    const match = (p) => {
      if (has(p.name)) return p;
      const trees = (p.worktrees ?? []).filter((t) => has(t.name));
      return trees.length ? { ...p, worktrees: trees } : null;
    };
    const groups = state.groups
      .map((g) => (!q || has(g.name) ? g : { ...g, items: g.items.map(match).filter(Boolean) }))
      .filter((g) => g.items.length);
    if (!groups.length) return el("p", { className: "muted" }, `No project matches “${state.query.trim()}”.`);
    return el("div", { className: "journey-groups" }, ...groups.map((g) => el("div", { className: "journey-group", role: "group", ariaLabel: g.name },
      el("h4", { className: "journey-group-name" }, g.name), choiceList(g.items, Boolean(q)))));
  }

  function drawProject() {
    if (state.step !== 0 || applied()) return show(steps.project);
    const count = allProjects().length;
    const list = el("div", {}, projectList());
    const found = el("p", { className: "visually-hidden", role: "status" });
    const search = count > SEARCH_FROM
      ? el("input", { type: "search", className: "search journey-search", placeholder: "Find a project or workspace", ariaLabel: "Find a project or workspace", value: state.query, spellcheck: false, autocomplete: "off" })
      : null;
    if (search) {
      search.oninput = () => {
        state.query = search.value;
        list.replaceChildren(projectList());
        const shown = list.querySelectorAll(".journey-choice").length;
        found.textContent = state.query.trim() ? `${plural(shown, "project")} found.` : "";
      };
    }
    show(steps.project,
      heading(1, "Pick a project"),
      count ? null : el("p", { className: "muted" }, "No project is in your workspaces yet. Add the folder that holds your projects."),
      search,
      search ? found : null,
      count ? list : null,
      addWorkspace(),
      state.project ? el("div", { className: "journey-foot sticky" }, button("Next", () => go(1), true)) : null);
  }

  function addWorkspace() {
    return workspaceAdder({
      picker: state.picker,
      hint: allProjects().length ? "Project not here? Add the folder that holds it." : "Add the folder that holds your projects.",
      onAdded: async () => {
        const before = new Set(allProjects().map((p) => p.dir));
        await load();
        const added = allProjects().filter((p) => !before.has(p.dir)).length;
        drawAll();
        const adder = steps.project.querySelector(".workspace-adder");
        adder.querySelector("[role=status]").textContent = added ? `Added ${plural(added, "project")}.` : "The workspace has no new project.";
        adder.querySelector("button, input")?.focus();
      },
    });
  }

  function drawMode() {
    const p = state.project;
    if (!p || state.step !== 1 || applied()) return show(steps.mode);
    const picked = state.modes.find((m) => m.name === state.mode);
    const open = picked?.of ?? picked?.name;
    const subsOf = (role) => state.modes.filter((m) => m.of === role);
    const shown = state.modes.filter((m) => !m.of || m.of === open);
    const choices = el("fieldset", { className: "journey-choices" },
      el("legend", { className: "visually-hidden" }, `Mode for ${p.name}`),
      ...shown.map((m) => {
        const input = el("input", { type: "radio", name: "pick-mode", value: m.name, checked: m.name === state.mode });
        input.onchange = () => {
          const before = open;
          state.mode = m.name;
          forget();
          drawBar();
          if ((m.of ?? m.name) !== before) {
            drawMode();
            steps.mode.querySelector(`input[value="${CSS.escape(m.name)}"]`)?.focus();
          }
          drawApply();
        };
        const subs = m.of ? 0 : subsOf(m.name).length;
        return el("label", { className: `journey-choice${m.of ? " sub" : ""}` }, input,
          el("span", { className: "journey-choice-text" },
            el("span", { className: "journey-choice-name" }, m.name),
            m.about ? el("span", { className: "small-text" }, m.about) : null,
            m.of ? null : el("span", { className: "muted small-text" }, [m.meta, subs ? plural(subs, "sub-role") : "no sub-roles"].filter(Boolean).join(" · "))),
          m.name === p.role ? el("span", { className: "journey-tag mode" }, "now") : null);
      }));
    show(steps.mode, heading(2, `Pick a mode for ${p.name}`),
      el("p", { className: "muted" }, "The mode decides the skills and tools that agents get in this project."),
      choices);
  }

  function drawSettings() {
    const p = state.project;
    if (state.step !== 2 || applied() || !hasSettings()) return show(steps.settings);
    const { settings, codex } = state.check;
    const pills = (items) => el("ul", { className: "journey-names" }, ...items.map((item) => el("li", {}, item)));
    const values = settingValues;
    const row = (term, ...value) => [el("dt", {}, ...termOf(term)), el("dd", {}, ...value)];
    const list = (term, items) => (items.length ? row(`${term} (${items.length})`, pills(items)) : []);
    const label = (key) => key.replace(/[._]/g, " ").replace(/^./, (c) => c.toUpperCase());
    const provider = (key) => AGENT_LABELS[key.split(".")[0]];
    const models = settings.filter((s) => s.key.split(".").pop() === "model");
    const other = settings.filter((s) => !["inherit", "mcp_off"].includes(s.key) && !models.includes(s));
    const mode = hasMode(p) ? state.modes.find((m) => m.name === p.role) : null;
    const parts = modeParts(mode, model, settings);
    const { skills, tools, off: offList } = parts;
    const servers = parts.servers.map((s) => s.name);
    const providers = [...new Set(settings.map((s) => provider(s.key)).filter(Boolean))];
    const about = mode?.sub?.description || mode?.role?.description || "";
    const option = (text, line, onclick, primary) => el("button", { type: "button", className: primary ? "primary" : "", onclick },
      el("span", {}, text), line ? el("span", { className: "small-text" }, line) : null);
    const pickChoice = (choice) => () => {
      if (state.choice !== choice) ctx.off = null;
      state.choice = choice;
      go(3);
    };
    show(steps.settings, heading(3, "Unknown config already exists"),
      el("p", { className: "muted" }, ".whystack/config.toml"),
      el("details", { className: "journey-config", open: state.configOpen, ontoggle: (e) => { state.configOpen = e.target.open; } },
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
        ...list("Models", models.flatMap((s) => values(s.value).map((v) => (provider(s.key) ? `${v} · ${provider(s.key)}` : v)))),
        ...other.flatMap((s) => (Array.isArray(s.value) ? list(label(s.key), values(s.value)) : row(label(s.key), values(s.value)[0]))),
        ...(codex.length ? row(`Files (${codex.length})`, el("div", { className: "journey-changes" }, el("ul", { ariaLabel: "Files in the existing config" },
          ...codex.map((path) => {
            const slash = path.lastIndexOf("/") + 1;
            return el("li", { title: FILE_NOTES[path] ?? "" }, el("code", {}, el("span", { className: "muted" }, path.slice(0, slash)), path.slice(slash)));
          })))) : []))),
      el("div", { className: "journey-options" },
        option("Cancel", "Change nothing.", () => go(1)),
        option("Merge", "Mode config + existing config.", pickChoice("keep"), true),
        option("Override", "Mode config only.", pickChoice("only"))));
  }

  function drawApply() {
    const p = state.project;
    steps.apply.classList.toggle("bare", state.step !== 3);
    if (!p || !state.mode || state.step === 0 || state.step === 2) return show(steps.apply);
    if (!state.run && state.mode === p.role) {
      return show(steps.apply, el("p", { className: "muted" }, `${p.name} uses ${state.mode} now. Pick another mode to change it.`));
    }
    const steps_ = ["Open Pick a mode.", "Pick a project.", `Pick the mode ${state.mode}.`, "Press Next."];
    if (state.step === 1) {
      return show(steps.apply, el("div", { className: "journey-foot sticky" }, button("Back", () => go(0)), state.check?.busy
        ? el("button", { type: "button", className: "primary", ariaDisabled: "true" }, "Checking…")
        : button("Next", next, true)));
    }
    if (state.check?.broke) {
      return show(steps.apply, ...broke({ steps: steps_, output: state.check.output, buttons: [button("Back", () => go(1)), retryButton(next, true)] }));
    }
    const back = () => go(hasSettings() ? 2 : 1);
    if (!state.run) {
      return show(steps.apply, heading(3, `Apply ${state.mode} mode to ${p.name} project`),
        pickSummary(ctx, p, state.modes.find((m) => m.name === state.mode), model, {
          fromMode: hasMode(p) ? state.modes.find((m) => m.name === p.role) : null,
          ...(hasSettings() ? { choice: state.choice, settings: state.check.settings, oldMode: hasMode(p) ? state.modes.find((m) => m.name === p.role) : null } : {}),
          body: () => useBody(ctx, p.dir, state.mode, state.choice, state.check),
        }),
        el("p", { className: "journey-note muted small-text" }, el("strong", {}, "Note: "),
          "Nothing changes until you press Apply. Full diff shows each line that Apply will change. After Full diff, Apply stops if that change is no longer the same."),
        el("div", { className: "journey-foot sticky" }, button("Back", back), button("Apply", apply, true)));
    }
    const { result, busy } = state.run;
    if (busy) {
      return show(steps.apply, heading(3, `Apply ${state.mode} mode to ${p.name} project`), el("p", { role: "status" }, `Running whystack mode ${state.mode}.`));
    }
    if (result.ok) {
      const changed = result.changed ?? 0;
      return show(steps.apply,
        el("h3", { className: "journey-title journey-done", tabIndex: -1 }, el("span", { className: "journey-done-mark" }, icon("check")),
          el("span", {}, el("span", { className: "visually-hidden" }, "Done: "), `${p.name} uses ${state.mode}`)),
        ...warnings(result.output || "").map((text) => el("div", { className: "journey-warn" },
          el("p", { className: "warn" }, el("strong", {}, "Needed: "), text))),
        result.differs ? el("div", { className: "journey-warn" }, el("p", { className: "warn" }, el("strong", {}, "Not the change of the preview: "),
          "another program changed a file while Apply ran. Check the full diff.")) : null,
        nextSession(p, state.run.from),
        changed ? changedFold(p.dir, changed, el("a", { className: "journey-full-diff", href: `${projectHref(p.dir)}/changes`, onclick: () => closeInspector() }, "Full diff")) : null,
        el("div", { className: "journey-foot" },
          changed ? null : el("a", { className: "button primary", href: projectHref(p.dir), onclick: () => closeInspector() }, "Open the project"),
          button("Pick another project", backToProject)));
    }
    if (result.stale) {
      const full = el("a", { className: "button primary", href: previewHref(p.dir), onclick: () => {
        state.run = null;
        previewHref(p.dir, useBody(ctx, p.dir, state.mode, state.choice, state.check), reopen);
      } }, "Full diff");
      return show(steps.apply,
        el("h3", { className: "journey-title", tabIndex: -1 }, "The files changed after the preview"),
        el("p", {}, "Apply stopped and changed nothing. A project file, a home file, or the stack changed after Full diff, so Apply would now make a different change. Open Full diff again to see the new change, then press Apply."),
        el("div", { className: "journey-foot sticky" }, button("Back", back), full));
    }
    show(steps.apply, ...broke({ steps: [...steps_.slice(0, 3), "Press Next, then Apply."], output: result.output || "", buttons: [button("Back", back), retryButton(() => go(3), true)] }));
  }

  function drawAll() {
    if (state.error) {
      return body.replaceChildren(...broke({ steps: ["Open Pick a mode."], output: state.error, buttons: [retryButton(start, true)] }).filter(Boolean));
    }
    if (!state.groups) return body.replaceChildren(el("p", { className: "muted" }, "Reading your projects."));
    if (!bar.isConnected) body.replaceChildren(bar, steps.project, steps.mode, steps.settings, steps.apply);
    drawBar();
    drawProject();
    drawMode();
    drawSettings();
    drawApply();
  }

  function pickProject(p) {
    if (p.dir !== state.project?.dir) {
      state.project = p;
      state.run = null;
      forget();
      state.mode = hasMode(p) && state.modes.some((m) => m.name === p.role) ? p.role : null;
    }
    go(1);
  }

  async function apply() {
    const p = state.project;
    const from = hasMode(p) ? p.role : null;
    const body = useBody(ctx, p.dir, state.mode, state.choice, state.check);
    const stamp = previewStamp(p.dir, body);
    if (stamp) body.stamp = stamp;
    state.run = { busy: true };
    drawAll();
    let result;
    try {
      result = await twice(() => postJson("api/use", body));
    } catch (error) {
      result = { ok: false, output: error.message };
    }
    if (result.ok) {
      forgetPreview(p.dir);
      p.role = state.mode;
      ctx.off = null;
      ctx.files.delete(p.dir);
      ctx.mcp.delete(p.dir);
    } else if (!body.onlyMode && approvalFiles(result.output || "").length) {
      state.run = null;
      return next();
    }
    state.run = { result, from };
    drawAll();
    focus(steps.apply);
  }

  async function load() {
    const [projects, spaces] = await twice(() => Promise.all([getJson("api/projects"), getJson("api/workspaces")]));
    state.groups = projectGroups(projects, spaces);
    state.modes = modeList(model, projects.roles);
    state.picker = Boolean(spaces.picker);
  }

  function start() {
    state.error = null;
    state.groups = null;
    drawAll();
    load()
      .catch((error) => (state.error = error.message))
      .finally(() => body.isConnected && drawAll());
  }

  openInspector("Pick a mode", body);
  start();
}
