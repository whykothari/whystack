import { el, icon, badge, getJson, postJson, focusLost } from "./dom.js";
import { offLists } from "./model.js";
import { mcpSection, TOOLS_KEY } from "./manage.js";
import { pluginSwitches } from "./toolswitch.js";
import { applyBar, draftArea, drafts, editor, message, nameField, saveKey, saveTextOnClick, saveWhenChanged, say } from "./forms.js";
import { ownerSkills } from "./skillrows.js";
import { readProjects } from "./rolefiles.js";
import { modeHref } from "./modes.js";
import { projectHref } from "./workspaces.js";

function toolServers(tool, model) {
  let value = {};
  try {
    value = JSON.parse(model.text.get(`plugin-registry/${tool.name}/mcp.json`) ?? "{}");
  } catch {
    return [];
  }
  return Object.entries(value?.mcpServers ?? {}).map(([name, s]) => ({
    name,
    kind: s?.type === "stdio" ? "command" : s?.url ? "URL" : "other",
    runs: s?.type === "stdio" ? [s.command, ...(s.args ?? [])].join(" ") : s?.url ?? "",
  }));
}
const toolKind = (servers) => [...new Set(servers.map((s) => s.kind))].join(", ") || "skills only";
const SWITCH_LINE = "A switch adds the server to Claude or Codex, or removes it, through the agent's own CLI.";
const openRow = (href, name, note = null, sub = false) => el("a", { className: `plain-row used-row${sub ? " sub" : ""}`, href, ariaLabel: `Open ${name}` }, el("span", {}, name, note ? el("span", { className: "muted" }, ` ${note}`) : null), icon("chevron"));
function usedBy(tool, model) {
  const subs = (name) => (model.roles.find((r) => r.name === name)?.configs ?? []).map((c) => c.name).filter((n) => n !== name && tool.usedBy.includes(n));
  const placed = new Set(tool.usedBy.flatMap(subs));
  const roles = tool.usedBy.filter((name) => !placed.has(name)).flatMap((name) => [[name, false], ...subs(name).map((n) => [n, true])]);
  const names = new Set(roles.map(([name]) => name));
  const projects = el("div", {}, el("p", { className: "muted" }, "Reading your projects."));
  readProjects().then((data) => {
    const list = (data.projects ?? []).filter((p) => names.has(p.role));
    projects.replaceChildren(list.length ? el("div", { className: "plain-rows" }, ...list.map((p) => openRow(projectHref(p.dir), p.name, p.role))) : el("p", { className: "muted" }, "No project uses these roles."));
  }).catch((error) => projects.replaceChildren(el("p", { className: "warn" }, error.message)));
  const column = (title, ...body) => el("div", {}, el("h2", {}, title), ...body);
  return [el("div", { className: "used-cols" },
    column("Roles", roles.length ? el("div", { className: "plain-rows" }, ...roles.map(([name, sub]) => openRow(modeHref(name), name, null, sub))) : el("p", { className: "muted" }, "No role lists it.")),
    column("Projects", projects))];
}
export function toolParts(tool, model, onData) {
  const servers = toolServers(tool, model);
  const base = `plugin-registry/${tool.name}`;
  return {
    servers,
    kind: toolKind(servers),
    turnOn: () => pluginSwitches(tool.name),
    mcp: servers.length
      ? () => mcpSection({ dir: "~" }, null, null, { key: TOOLS_KEY, pick: (s) => s.stack === base, layout: "agents", title: "MCP servers", auto: true, onData, named: true, empty: "No agent loads its server now." })
      : null,
    skills: () => [
      el("div", { className: "section-head" }, el("h2", {}, "Skills"), el("a", { className: "button quiet", href: `#/skills/new/${base}` }, icon("plus"), "New skill")),
      ...(tool.skills.length ? ownerSkills(tool.skills.map((s) => ({ ...s, owner: base, ownerName: tool.name })), offLists(model)) : [el("p", { className: "muted" }, "None yet.")])],
    usedBy: tool.usedBy.length ? () => usedBy(tool, model) : null,
    applyNote: () => [
      el("p", { className: "muted small-text" }, "In mcp.json, use type stdio with a command from PATH, or type streamable-http with a URL. Put no secrets in it."),
      applyBar()],
  };
}
export function outsideDetail(name, onData) {
  return el("div", { className: "split-detail plugin-detail" },
    el("div", { className: "product-head" }, el("h2", {}, name), badge("not in the stack", "warning")),
    el("p", { className: "muted" }, "Claude or Codex on this computer has this server, but no stack tool holds it."),
    ...mcpSection({ dir: "~" }, SWITCH_LINE, null, { key: TOOLS_KEY, pick: (s) => s.name === name, layout: "agents", title: "On this computer", auto: true, onData, empty: "No agent lists this server now." }));
}
export const outsideServers = (data) => (data?.servers ?? []).filter((s) => !s.stack && (s.claude || s.codex));
export function newToolForm(refresh) {
  const [name, nameBox] = nameField("my-tool");
  const description = el("input", { type: "text", placeholder: "The outside program or service, and what agents do with it", autocomplete: "off", required: true, ariaRequired: "true" });
  const status = message();
  const form = el("form", { className: "form", noValidate: true },
    nameBox,
    el("label", {}, el("span", { className: "muted" }, "Description, required"), description),
    el("button", { type: "submit", className: "primary" }, "Make the tool"),
    status);
  description.oninput = () => {
    if (description.ariaInvalid !== "true" || !description.value.trim()) return;
    description.removeAttribute("aria-invalid");
    say(status, "");
  };
  form.onsubmit = async (event) => {
    event.preventDefault();
    if (!name.check()) return;
    if (!description.value.trim()) {
      say(status, "Type the outside program or service, and what agents do with it.", "warn");
      description.ariaInvalid = "true";
      description.focus();
      return;
    }
    say(status, "Making the tool.");
    try {
      await postJson("api/stack/tool", { name: name.value.trim(), description: description.value });
      await refresh(`Made the tool ${name.value.trim()}.`);
      location.hash = `#/plugins/${name.value.trim()}`;
    } catch (error) {
      say(status, error.message, "warn");
    }
  };
  return {
    focus: () => name.focus({ preventScroll: true }),
    nodes: [
      el("h2", { id: "new-tool" }, "New tool"),
      form,
      el("p", { className: "meta" }, "A new tool gets plugin.json with plugin-type tool, an empty mcp.json, one skill, and an entry in both marketplaces."),
    ],
  };
}
function tomlValue(line, key) {
  const m = new RegExp(`^\\s*${key}\\s*=\\s*("(?:[^"\\\\]|\\\\.)*"|'[^']*')`).exec(line);
  if (!m) return null;
  if (m[1].startsWith("'")) return m[1].slice(1, -1);
  try {
    return JSON.parse(m[1]);
  } catch {
    return m[1].slice(1, -1);
  }
}
function hookRows(text) {
  const rows = [];
  let event = null;
  let matcher = "";
  for (const line of text.split("\n")) {
    const head = /^\s*\[\[[a-z]+\.hooks\.([A-Za-z]+)\]\]/.exec(line);
    if (head) {
      event = head[1];
      matcher = "";
    }
    const m = tomlValue(line, "matcher");
    if (m !== null) matcher = m;
    const c = tomlValue(line, "command");
    if (c !== null && event) rows.push({ event, matcher, command: c });
  }
  return rows;
}
function breakAfterBars(text) {
  return text.split("|").flatMap((part, i, all) => (i < all.length - 1 ? [`${part}|`, el("wbr")] : [part]));
}
function hookCell(label, props, child) {
  const cell = el("span", { role: "cell", ...props }, child);
  cell.dataset.label = label;
  return cell;
}
function hookBlock(block, harness, text, refresh) {
  const status = message();
  const area = draftArea(`hooks:${block}`, text, `${harness} hooks in agents/stack.toml`, Math.min(28, Math.max(8, text.split("\n").length + 2)), status);
  const save = el("button", { type: "button" }, "Save");
  save.dataset.key = `save:hooks:${block}`;
  saveWhenChanged(area, save);
  saveTextOnClick(save, area, status, (sent) => postJson("api/stack/hooks", { block, text: sent }), () => refresh(`Saved the ${harness} hooks in agents/stack.toml. Apply them with whystack link.`));
  saveKey(area, save);
  const rows = hookRows(text);
  const editorBox = el("div", { className: "editor" }, el("div", { className: "editor-head" }, el("code", {}, `[${block}] in agents/stack.toml`), save), area, status);
  const empty = !rows.length && !(text ?? "").trim() && !drafts.has(`hooks:${block}`);
  const add = el("button", { type: "button" }, icon("plus"), `Add a ${harness} hook`);
  add.onclick = () => {
    add.replaceWith(editorBox);
    area.focus();
  };
  return [
    el("h2", {}, `${harness} hooks`),
    rows.length
      ? el("div", { className: "rows", role: "table", ariaLabel: `${harness} hooks` },
        el("div", { className: "row hook-row head", role: "row" }, ...["Event", "Matcher", "Command"].map((h) => el("span", { role: "columnheader" }, h))),
        ...rows.map((r) => el("div", { className: "row hook-row", role: "row" },
          hookCell("Event", {}, r.event),
          hookCell("Matcher", { className: "muted" }, r.matcher ? el("code", {}, ...breakAfterBars(r.matcher)) : "every tool"),
          hookCell("Command", {}, el("code", {}, r.command)))))
      : el("div", { className: "rows" }, el("div", { className: "row empty" }, el("span", { className: "muted" }, `No ${harness} hooks yet.`))),
    empty ? el("div", { className: "button-row" }, add) : editorBox,
  ];
}
export function hooksArea(model, refresh) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the hooks."));
  const status = el("p", { className: "visually-hidden", role: "status" });
  const read = () => getJson("api/stack/hooks")
    .then((data) => {
      holder.replaceChildren(
        ...hookBlock("claude.hooks", "Claude", data["claude.hooks"], refresh),
        ...hookBlock("codex.hooks", "Codex", data["codex.hooks"], refresh));
      focusLost();
    })
    .then(() => {
      if (retrying) {
        status.textContent = "Read the hooks.";
        const heading = holder.querySelector("h2");
        if (heading && document.activeElement === document.body) {
          heading.tabIndex = -1;
          heading.focus();
        }
      }
      retrying = false;
    }, (error) => {
      retrying = false;
      const retry = el("button", { type: "button" }, icon("sync"), "Try again");
      retry.onclick = () => {
        if (retry.ariaDisabled === "true") return;
        retry.ariaDisabled = "true";
        retry.lastChild.textContent = "Reading…";
        status.textContent = "Reading the hooks again.";
        retrying = true;
        read();
      };
      const focused = holder.querySelector("button") === document.activeElement;
      holder.replaceChildren(el("p", { className: "warn" }, `Cannot read the hooks: ${error.message}`), el("div", { className: "button-row" }, retry));
      status.textContent = `Cannot read the hooks: ${error.message}`;
      if (focused) retry.focus();
    });
  let retrying = false;
  read();
  const scripts = model.docs.filter((d) => /^agents\/[a-z]+\/hooks\/[^/]+$/.test(d.path));
  return [
    el("h1", {}, "Hooks"),
    status,
    el("p", { className: "muted" }, "Hooks run a command at an agent event, such as before a tool call. They live in agents/stack.toml, and whystack link writes them into each harness."),
    holder,
    el("h2", {}, "Hook scripts"),
    scripts.length
      ? el("div", {}, ...scripts.map((s) => editor(s.path, s.text, refresh)))
      : el("p", { className: "muted" }, "No scripts in agents/<harness>/hooks/."),
    el("p", { className: "meta" }, "A hook that names a missing script can block every tool call. Save the script first, then the hook."),
    applyBar(),
  ];
}
