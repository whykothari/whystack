import { el, icon, badge, field, getJson, postJson, openInspector, closeInspector, keepFocus } from "./dom.js";
import { mark, withMark } from "./marks.js";
import { askPluginOff } from "./skillrows.js";
import { sentence } from "./sources.js";
import { change } from "./toolswitch.js";
import { ago, TOOLS_KEY } from "./usage.js";
import { projectHref } from "./workspaces.js";

const MCP_STATE = {
  ok: ["ok", "on"],
  needs_login: ["sign-in needed", "warning"],
  pending: ["not approved", "warning"],
  failed: ["failed", "warning"],
  token: ["API token", "muted"],
  no_login: ["no sign-in", "muted"],
  disabled: ["off", "muted"],
  off: ["off", "muted"],
  listed: ["set up", "muted"],
  unknown: ["unknown", "muted"],
  waiting: ["waiting for browser", "warning"],
  done: ["signed in, check again", "muted"],
  timed_out: ["sign-in timed out", "warning"],
};
function serverName(name) {
  if (name.startsWith("claude.ai ")) return [el("span", { className: "prefix" }, "claude.ai "), name.slice(10)];
  const plugin = name.match(/^plugin:([^:]+):(.+)$/);
  if (plugin) return [el("span", { className: "prefix" }, `plugin ${plugin[1] === plugin[2] ? "" : `${plugin[1]} `}`), plugin[2]];
  return [name];
}
const SIGN_IN_ELSEWHERE = { claude: "Sign in with /mcp in Claude.", codex: "Run codex mcp login.", opencode: "Run opencode mcp auth." };
const MCP_RANK = { needs_login: 0, failed: 0, pending: 1 };
const mcpRank = (server, agents) => Math.min(...agents.map((a) => MCP_RANK[server[a]?.state] ?? 2));
const AGENT_NAMES = { claude: "Claude", codex: "Codex", opencode: "OpenCode", antigravity: "Antigravity", cursor: "Cursor", vscode: "VS Code", copilot: "Copilot" };
const MCP_HEALTH = ["claude", "codex", "opencode"];
const MCP_CONFIG = ["antigravity", "cursor", "vscode", "copilot"];
const names = (ids) => {
  const list = ids.map((a) => AGENT_NAMES[a]);
  return list.length < 3 ? list.join(" and ") : `${list.slice(0, -1).join(", ")}, and ${list.at(-1)}`;
};
function mcpHow(only) {
  const pick = (ids) => (only ? ids.filter((a) => only.includes(a)) : ids);
  const health = pick(MCP_HEALTH);
  const config = pick(MCP_CONFIG);
  return [
    health.length ? `${names(health)} ${health.length === 1 ? "starts" : "start"} each server and ${health.length === 1 ? "says" : "say"} if it answers.` : "",
    config.length ? `${names(config)} ${config.length === 1 ? "has" : "have"} no such check, so "set up" means only that the server is in ${config.length === 1 ? "its" : "their"} settings.` : "",
  ].filter(Boolean).join(" ");
}
const AGAIN = "Asking each agent again.";
const mcpLast = new Map();
const mcpPending = new Map();
export function mcpSection(project, line = "The servers of this project, with the servers of your user.", only = null, options = {}) {
  const { collect, pick = null, layout = "table", title = "MCP servers", auto = false, onData = null, empty = null, actions = [], changed = null } = options;
  const key = options.key ?? `${project.dir}|${only ?? ""}`;
  const holder = el("div", {}, el("div", { className: "rows" }, el("div", { className: "row empty" }, el("span", { className: "muted" }, "Not checked yet."))));
  const check = el("button", { type: "button" }, icon("sync"), "Check servers");
  const status = el("p", { className: "visually-hidden", role: "status" });
  let timer = null;
  let drawn = false;

  const busy = (on) => {
    check.ariaDisabled = on ? "true" : null;
    check.classList.toggle("spinning", on);
    if (on) check.dataset.tip = "Checking the servers now.";
    else delete check.dataset.tip;
  };
  const load = async (fresh = true) => {
    clearTimeout(timer);
    busy(true);
    if (drawn) holder.ariaBusy = "true";
    else holder.replaceChildren(el("p", { className: "muted" }, "Asking each agent. This can take a while."));
    status.textContent = "Asking each agent. This can take a while.";
    try {
      if (!mcpPending.has(key)) mcpPending.set(key, getJson(`api/mcp?dir=${encodeURIComponent(project.dir)}${fresh ? "&fresh=1" : ""}`).finally(() => mcpPending.delete(key)));
      const data = await mcpPending.get(key);
      const at = data.checkedAt ? new Date(data.checkedAt * 1000) : new Date();
      if (!collect) mcpLast.set(key, { data, at });
      holder.ariaBusy = null;
      show(data, at);
      if (data.cached) return load();
    } catch (error) {
      const note = el("p", { className: "warn" }, `The check failed: ${sentence(error.message)}${drawn ? " The page shows the last check." : ""}`);
      holder.ariaBusy = null;
      if (drawn) {
        const line = holder.querySelector(":scope > .read-line");
        if (line) line.textContent = line.textContent.replace(` ${AGAIN}`, "");
        holder.querySelector(":scope > p.warn")?.remove();
        holder.prepend(note);
      } else {
        holder.replaceChildren(note);
      }
      status.textContent = note.textContent;
      busy(false);
      return error.message;
    }
    busy(false);
    return null;
  };

  const poll = async () => {
    try {
      const { jobs } = await getJson(`api/mcp/jobs?dir=${encodeURIComponent(project.dir)}`);
      if (jobs.some((j) => j.state === "waiting")) timer = setTimeout(poll, 2000);
      else load();
    } catch {
      timer = setTimeout(poll, 5000);
    }
  };

  const act = async (kind, agent, name) => {
    try {
      await mcpPending.get(key)?.catch(() => {});
      const result = await postJson(`api/mcp/${kind}`, { dir: project.dir, agent, name });
      if (kind === "logout") {
        closeInspector();
        if (!result.ok) openInspector("Log out", el("p", { className: "warn" }, `${agent} mcp logout ${name} failed.`));
        await load();
        if (result.ok) (holder.querySelector(`[data-focus-key="${CSS.escape(`${agent}:${name}`)}"]`) ?? check).focus();
        return;
      }
      if (result.terminal) {
        openInspector("Sign in", el("p", {}, `whystack opened ${AGENT_NAMES[agent]} in your terminal to sign in to ${name}.`), el("p", { className: "muted" }, "Finish it there. Then check the servers again."));
        return;
      }
      openInspector("Sign in", el("p", {}, `${AGENT_NAMES[agent]} opened the sign-in page for ${name} in your browser.`), el("p", { className: "muted" }, "Finish it there. This page checks again when it is done."));
      load();
      timer = setTimeout(poll, 2000);
    } catch (error) {
      openInspector(kind === "login" ? "Sign in" : "Log out", el("p", { className: "warn" }, error.message));
    }
  };

  const switchFor = (agent, name, on) => {
    const button = el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: `${name} in ${AGENT_NAMES[agent]}`, title: on ? `Remove from ${AGENT_NAMES[agent]}` : `Add to ${AGENT_NAMES[agent]}` });
    button.onclick = async () => {
      if (button.ariaDisabled === "true") return;
      button.ariaDisabled = "true";
      status.textContent = `${on ? "Removing" : "Adding"} ${name} ${on ? "from" : "to"} ${AGENT_NAMES[agent]}.`;
      try {
        await postJson("api/mcp/toggle", { dir: project.dir, agent, name, on: !on });
      } catch (error) {
        button.ariaDisabled = null;
        openInspector(on ? "Turn off" : "Turn on", el("p", { className: "warn" }, error.message));
        return;
      }
      const done = `${on ? "Removed" : "Added"} ${name} ${on ? "from" : "to"} ${AGENT_NAMES[agent]}.`;
      on = !on;
      button.ariaChecked = String(on);
      button.title = on ? `Remove from ${AGENT_NAMES[agent]}` : `Add to ${AGENT_NAMES[agent]}`;
      button.ariaDisabled = null;
      status.textContent = done;
      const failed = await load();
      status.textContent = failed ? `${done} The check after it failed: ${failed} Use Check servers to try again.` : done;
      if (document.activeElement === document.body) holder.querySelector(`[data-focus-key="${CSS.escape(`${agent}:${name}:switch`)}"]`)?.focus();
    };
    return button;
  };

  const pluginSwitch = (agent, server) => {
    const plugin = server.stack.split("/").at(-1);
    return el("button", { type: "button", className: "switch", role: "switch", ariaChecked: "true", ariaLabel: `${server.name} in ${AGENT_NAMES[agent]}`, title: `Turn off the ${plugin} plugin in ${AGENT_NAMES[agent]}`, onclick: async () => {
      if (!await askPluginOff({ name: serverName(server.name).at(-1), kind: "MCP server", plugin, place: `in ${AGENT_NAMES[agent]} on this computer`, hint: "A project that turns it on itself keeps it.", href: `#/plugins/${encodeURIComponent(plugin)}` })) return;
      try {
        await change({ dir: "~", agent, what: "every", tool: plugin, on: false });
      } catch (error) {
        openInspector("Turn off", el("p", { className: "warn" }, error.message));
        return;
      }
      await load();
      changed?.();
    } });
  };
  const pluginOffHere = async (agent, plugin) => {
    const { plugins } = await getJson(`api/project/skills?dir=${encodeURIComponent(project.dir)}`);
    const id = Object.keys(plugins).find((item) => item.split("@")[0] === plugin);
    if (!id) throw new Error(`${AGENT_NAMES[agent]} does not list the ${plugin} plugin.`);
    await postJson("api/project/switch", { dir: project.dir, agents: [agent], plugin: id, on: false });
  };

  const askLogout = (agent, name) => {
    const yes = el("button", { type: "button", className: "primary" }, `Log out of ${name}`);
    yes.onclick = () => act("logout", agent, name);
    openInspector("Log out", field("Server", name), field("Agent", AGENT_NAMES[agent]),
      el("p", { className: "warn" }, `This deletes the sign-in that ${AGENT_NAMES[agent]} keeps for ${name}. You can sign in again later.`), yes);
  };

  const cell = (agent, server, jobs, error) => {
    const info = server[agent];
    if (!info) return el("span", { className: "mcp-cell" }, el("span", { className: "muted" }, error ? "cannot read" : "not set up"));
    if (collect) {
      let saved = !["disabled", "off"].includes(info.state);
      const input = el("input", { type: "checkbox", checked: saved, ariaLabel: `${server.name} in ${AGENT_NAMES[agent]}` });
      const plugin = server.name.match(/^plugin:([^:]+):/)?.[1] ?? (info.plugin ? server.stack.split("/").at(-1) : null);
      input.onchange = async () => {
        const on = input.checked;
        if (plugin && !on && saved) {
          input.checked = await askPluginOff({ name: serverName(server.name).at(-1), kind: "MCP server", plugin, place: "in this project", href: `${projectHref(project.dir)}/plugins` }) !== true;
          if (!input.checked) collect(server.name, { plugin, label: `Plugin ${plugin}: off`, save: () => pluginOffHere(agent, plugin) });
          return;
        }
        collect(server.name, on === saved ? null : {
          label: `MCP server ${server.name}: ${on ? "on" : "off"}`,
          save: async () => {
            await postJson("api/mcp/toggle", { dir: project.dir, agent, name: server.name, on });
            saved = on;
          },
        });
      };
      return el("span", { className: "mcp-cell" }, input);
    }
    const job = jobs.find((j) => j.agent === agent && j.name === server.name && j.state !== "done");
    const state = job?.state ?? info.state;
    const [text, tone] = MCP_STATE[state] ?? [state, "muted"];
    const focusKey = `${agent}:${server.name}`;
    const parts = [];
    if (info.switch) parts.push(switchFor(agent, server.name, info.on));
    else if (info.plugin && project.dir === "~") parts.push(pluginSwitch(agent, server));
    parts.push(badge(text, tone));
    if (info.plugin) parts.push(el("span", { className: "muted small-text mcp-detail" }, "from the plugin"));
    if (info.why) parts.push(el("span", { className: "muted small-text mcp-detail" }, `Cannot turn on: ${info.why}`));
    if (info.detail && !job) parts.push(el("span", { className: "muted small-text mcp-detail" }, info.detail));
    const waiting = job?.state === "waiting";
    if (info.remote && !waiting && info.state === "needs_login") {
      parts.push(el("button", { type: "button", className: "small", ariaLabel: `Sign in to ${server.name} in ${AGENT_NAMES[agent]}`, onclick: () => act("login", agent, server.name) }, "Sign in"));
    } else if (info.remote && !job && info.state === "ok" && info.auth !== "token" && info.auth !== "none") {
      parts.push(el("button", { type: "button", className: "small quiet", ariaLabel: `Log out of ${server.name} in ${AGENT_NAMES[agent]}`, onclick: () => askLogout(agent, server.name) }, "Log out"));
    } else if (!waiting && info.state === "needs_login") {
      parts.push(el("span", { className: "muted small-text" }, SIGN_IN_ELSEWHERE[agent] ?? `Sign in from ${AGENT_NAMES[agent] ?? agent}.`));
    }
    for (const node of parts) if (node.tagName === "BUTTON") node.dataset.focusKey = node.classList.contains("switch") ? `${focusKey}:switch` : focusKey;
    return el("span", { className: "mcp-cell" }, ...parts);
  };

  const dot = (agent, server) => {
    const state = server[agent]?.state;
    const tone = !state ? "off" : state === "ok" ? "ok" : MCP_RANK[state] !== undefined ? "need" : "off";
    return el("i", { className: `mcp-dot ${tone}`, title: `${AGENT_NAMES[agent] ?? agent}: ${state ? (MCP_STATE[state] ?? [state])[0] : "not set up"}` });
  };
  const agentRows = (data) => data.servers.map((server) => {
    const agents = data.agents.filter((a) => server[a]?.copy !== false);
    const fold = el("details", { className: "tool-server mcp-fold", open: data.servers.length === 1 || mcpRank(server, agents) < 2 },
      el("summary", {}, icon("chevron"), mark(server.name, null, 24), el("span", { className: "mcp-fold-name" }, ...serverName(server.name)),
        el("span", { className: "mcp-dots", ariaHidden: "true" }, ...agents.map((a) => dot(a, server)))),
      el("div", { className: "rows", role: "list", ariaLabel: `${server.name} in each agent` },
        ...agents.map((a) => el("div", { className: "row agent-row", role: "listitem" },
          el("span", {}, AGENT_NAMES[a] ?? a), cell(a, server, data.jobs, data.errors?.[a])))));
    fold.dataset.focusKey = `fold:${server.name}`;
    return fold;
  });

  const show = (all, at) => {
    drawn = true;
    onData?.(all, at);
    const agents = only ? all.agents.filter((a) => only.includes(a)) : all.agents;
    const listed = all.servers.filter((server) => agents.some((a) => server[a]));
    const data = { ...all, agents, servers: pick ? listed.filter(pick) : listed };
    const errors = Object.entries(data.errors ?? {}).filter(([agent]) => agents.includes(agent)).map(([agent, e]) => el("p", { className: "warn" }, `${AGENT_NAMES[agent] ?? agent}: ${e}`));
    const focused = holder.contains(document.activeElement);
    const blocks = layout === "agents" ? agentRows(data) : [];
    keepFocus(holder, () => holder.replaceChildren(
      ...errors,
      layout === "agents"
        ? (blocks.length ? el("div", {}, ...blocks) : el("p", { className: "muted" }, empty ?? "No agent on this computer lists this server."))
        : data.servers.length
        ? el("div", { className: "rows", role: "table", ariaLabel: "MCP servers", style: `--agents:${data.agents.length}` },
          el("div", { className: "row mcp-row head", role: "row" }, el("span", { role: "columnheader" }, "Server"),
            ...data.agents.map((a) => el("span", { role: "columnheader" }, collect ? "On" : AGENT_NAMES[a] ?? a))),
          ...[...data.servers].sort((x, y) => mcpRank(x, data.agents) - mcpRank(y, data.agents)).map((server) => el("div", { className: "row mcp-row", role: "row" },
            el("span", { role: "rowheader" }, withMark(el("span", {}, ...serverName(server.name), server.stack ? el("span", { className: "prefix", title: `In the stack, in ${server.stack}` }, " · stack") : null), server.name, null, 24)),
            ...data.agents.map((a) => {
              const node = cell(a, server, data.jobs, data.errors?.[a]);
              node.role = "cell";
              node.dataset.agent = AGENT_NAMES[a] ?? a;
              return node;
            }))))
        : el("p", {}, only ? "These agents list no MCP server." : "No agent lists an MCP server in this project.")));
    if (collect) return;
    if (focused && !holder.contains(document.activeElement)) check.focus();
    const needs = data.servers.filter((server) => mcpRank(server, data.agents) === 0).length;
    const time = all.cached
      ? `Saved check from ${ago(all.checkedAt)}. ${AGAIN}`
      : `Checked at ${at.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}.`;
    const count = layout === "agents"
      ? `${needs ? `${needs} ${needs === 1 ? "server needs" : "servers need"} action. ` : ""}${time}`
      : `${data.servers.length} ${data.servers.length === 1 ? "server" : "servers"} found${needs ? `, ${needs} ${needs === 1 ? "needs" : "need"} action` : ""}. ${time}`;
    if (data.servers.length && layout !== "agents") holder.prepend(el("p", { className: "read-line" }, count));
    status.textContent = errors.length ? `${count} ${errors.length} ${errors.length === 1 ? "agent" : "agents"} could not answer.` : count;
    if (data.jobs.some((j) => j.state === "waiting")) timer = setTimeout(poll, 2000);
  };

  check.onclick = () => check.ariaDisabled === "true" || load();
  if (collect) {
    load();
    return [holder];
  }
  const last = mcpLast.get(key);
  if (last) {
    show(last.data, last.at);
    if (last.data.cached) load();
  } else if (auto) load(false);
  const how = layout === "agents" ? line : `${line} ${mcpHow(only)}${project.dir === "~" ? " A switch adds a server to Claude or Codex, or removes it, through its CLI. The page keeps a copy, so an off server stays here." : ""}`;
  return [el("div", { className: "section-head" }, el("h2", {}, title), el("div", { className: "button-row" }, check, ...actions)), how ? el("p", { className: "muted" }, how) : null, status, holder].filter(Boolean);
}
export function lastToolCheck() {
  return mcpLast.get(TOOLS_KEY)?.data ?? null;
}
