import { el, icon, keepFocus, getJson, plural, postJson } from "./dom.js";
import { COST_LABEL } from "./forms.js";
import { warnSign } from "./hookdetail.js";
import { mark, withMark } from "./marks.js";
import { mcpSection } from "./mcpsection.js";
import { AGENTS, askTrust, costCell, costOf, flip, logosOf, note, pluginEntries, prepare, problem, readServers, readTools, seen, servers, start, tools, viewOf } from "./projectskills.js";

const SERVER_ISSUE = { needs_login: "Needs a sign-in", failed: "Does not start", pending: "Not approved" };
const POLL = 2000;

export function projectAgents(project, { model, base, selected, agentRow, setupPage }) {
  const { dir } = project;
  const view = viewOf(dir);
  const logos = logosOf(model);
  const holder = el("div", { className: "project-skills" });
  const serverPanels = new Map();
  const serverPanel = (id) => {
    if (!serverPanels.has(id)) serverPanels.set(id, el("div", {}, ...mcpSection(project, "A switch changes this project only.", [id], { title: "MCP servers", empty: "This agent lists no MCP server here." })));
    return serverPanels.get(id);
  };
  const button = (label, onclick, name) => el("button", { type: "button", className: "small", ariaLabel: name, onclick }, label);
  const attempt = (work) => async () => {
    view.error = "";
    try {
      await work();
    } catch (error) {
      view.error = error.message;
    }
    draw();
  };

  const trust = attempt(async () => {
    if (!await askTrust(false)) return;
    await postJson("api/plugins/set", { dir, agent: "codex", what: "trust" });
    await readTools(dir);
  });
  const waitForSignIn = (agent, name) => attempt(async () => {
    const key = `${agent}:${name}`;
    if (!holder.isConnected) return void view.signIns.delete(key);
    const { jobs } = await getJson(`api/mcp/jobs?dir=${encodeURIComponent(dir)}`);
    if (jobs.some((job) => job.agent === agent && job.name === name && job.state === "waiting")) return void setTimeout(waitForSignIn(agent, name), POLL);
    await readServers(dir, true);
    const signedIn = servers.get(dir).servers.find((server) => server.name === name)?.[agent]?.state !== "needs_login";
    if (signedIn) view.signIns.delete(key);
    else view.signIns.set(key, "failed");
  });
  const signIn = (agent, server) => attempt(async () => {
    const { terminal } = await postJson("api/mcp/login", { dir, agent, name: server.name });
    view.signIns.set(`${agent}:${server.name}`, terminal ? "terminal" : "waiting");
    if (terminal) return;
    setTimeout(waitForSignIn(agent, server.name), POLL);
  });

  const agentIssue = (agent) => {
    if (agent.id === "codex" && tools.get(dir)?.agents.codex?.trusted === false) return ["Codex does not trust this project, so it skips the project settings", button("Trust", trust, "Trust this project in Codex")];
    if (agent.state !== "set") return [`${agent.name} is not set up in this project`, el("a", { className: "button small", href: `${base}/agents/${agent.id}/setup` }, "Set up")];
    return [];
  };

  const right = (reason, action) => el("span", { className: "agent-row-end" }, action ?? "", reason ? warnSign(reason) : "");

  const row = ({ name, logo = null, about, cost, end }) => el("div", { className: "agent-line" },
    el("div", { className: "agent-line-name" }, mark(name, logo, 24), el("span", { className: "role-name" }, name), about ? el("span", { className: "muted small-text" }, about) : null),
    costCell(cost), end);

  const section = (id, title, lines) => {
    const key = `${id}:${title}`;
    const open = !view.agentsShut.has(key);
    const head = el("button", { type: "button", className: "agent-line agent-section", ariaExpanded: String(open), onclick: () => {
      flip(view.agentsShut, key);
      draw();
    } },
    el("span", { className: "agent-line-name" }, icon("chevron"), el("span", { className: "role-name" }, title), el("span", { className: "muted small-text" }, String(lines.length))),
    el("span", { className: "token-cost muted" }, COST_LABEL));
    head.dataset.focusKey = `section:${key}`;
    return [head, ...(open ? lines : [])];
  };

  const pluginsOf = (id) => pluginEntries(dir, id).filter((entry) => !entry.off).map((entry) => {
    const state = entry.server?.[id];
    return { entry, state, reason: SERVER_ISSUE[state?.state] };
  }).sort((a, b) => Boolean(b.reason) - Boolean(a.reason) || a.entry.name.localeCompare(b.entry.name));

  const pluginAction = (id, entry, state) => {
    if (state?.state === "needs_login" && state.remote) {
      const progress = view.signIns.get(`${id}:${entry.server.name}`);
      if (progress === "waiting") return el("span", { className: "muted small-text", role: "status" }, "Finish the sign-in in your browser");
      if (progress === "terminal") return el("span", { className: "agent-row-end" }, el("span", { className: "muted small-text", role: "status" }, "Finish the sign-in in your terminal"), button("Check", waitForSignIn(id, entry.server.name), `Check ${entry.name} again`));
      const again = button(progress ? "Try again" : "Sign in", signIn(id, entry.server), `Sign in to ${entry.name}`);
      return progress ? el("span", { className: "agent-row-end" }, el("span", { className: "small-text warn", role: "status" }, "Sign-in did not finish"), again) : again;
    }
    return ["needs_login", "failed", "pending"].includes(state?.state) ? button("Check again", attempt(() => readServers(dir, true)), `Check ${entry.name} again`) : null;
  };

  const pluginLine = (id) => ({ entry, state, reason }) => row({
    name: entry.name, logo: logos.get(entry.name), about: entry.about, cost: costOf(entry.skills, id), end: right(reason, pluginAction(id, entry, state)),
  });

  const skillsOf = (id, data) => data.groups.flatMap((group) => group.skills.filter((skill) => skill.agents.includes(id) && !skill.off.includes(id)).map((skill) => {
    const others = data.copies.get(skill.name).filter((copy) => copy.skill !== skill && copy.skill.agents.includes(id) && !copy.skill.off.includes(id));
    return { group, skill, reason: others.length ? `Also loads from ${others.map((copy) => copy.group.title).join(", ")}` : null };
  })).sort((a, b) => Boolean(b.reason) - Boolean(a.reason) || a.skill.name.localeCompare(b.skill.name));

  const skillLine = (id) => ({ group, skill, reason }) => row({
    name: skill.name, about: group.title, cost: costOf([skill], id), end: right(reason),
  });

  const factsOf = (agent, data) => {
    const { id } = agent;
    const plugins = pluginsOf(id);
    const skills = skillsOf(id, data);
    const waits = plugins.filter((plugin) => plugin.reason).length;
    const twice = skills.filter((skill) => skill.reason).length;
    const reasons = [agentIssue(agent)[0], waits ? `${plural(waits, "plugin")} ${waits === 1 ? "needs" : "need"} action` : "",
      twice ? `${plural(twice, "skill")} also load from another place` : "", data.agents[id]?.error, servers.get(dir)?.errors?.[id]].filter(Boolean);
    return { plugins, skills, warning: reasons.length ? warnSign(reasons.join(". ")) : "", cost: costOf(skills.map(({ skill }) => skill), id) };
  };

  const hrefOf = (id) => `${base}/agents/${encodeURIComponent(id)}`;
  const select = (id) => {
    selected = id;
    history.pushState(null, "", hrefOf(id));
    draw();
  };
  const link = (id, props, ...nodes) => {
    const node = el("a", { ...props, href: hrefOf(id), onclick: (event) => {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      event.stopPropagation();
      select(id);
    } }, ...nodes);
    node.dataset.focusKey = `agent:${id}`;
    return node;
  };

  const listRow = (agent, data) => {
    const { plugins, skills, warning, cost } = factsOf(agent, data);
    return el("div", { className: "agent-line agent-open", onclick: () => select(agent.id) },
      el("span", { className: "agent-line-name" }, mark(agent.name, null, 24), link(agent.id, { className: "agent-link" }, agent.name),
        el("span", { className: "muted small-text" }, `${plural(plugins.length, "plugin")}, ${plural(skills.length, "skill")}`)),
      costCell(cost), el("span", { className: "agent-row-end" }, warning, icon("chevron")));
  };

  const rail = (data) => el("nav", { className: "rows split-list mode-rail", ariaLabel: "Agents" }, ...project.agents.map((agent) =>
    link(agent.id, { className: `row agent-rail-row${agent.id === selected ? " active" : ""}`, ariaCurrent: agent.id === selected ? "page" : null },
      withMark(el("span", {}, agent.name), agent.name, null, 20), AGENTS[agent.id] ? factsOf(agent, data).warning : "")));

  const panel = (agent, data) => {
    if (!agent) return el("div", { className: "split-detail" }, note("No such agent.", "warn"));
    const { id, name } = agent;
    if (!AGENTS[id]) return el("div", { className: "split-detail" }, ...setupPage(id), serverPanel(id));
    const { plugins, skills, cost } = factsOf(agent, data);
    const [reason, action] = agentIssue(agent);
    const errors = [data.agents[id]?.error, servers.get(dir)?.errors?.[id]].filter(Boolean);
    return el("div", { className: "split-detail agent-panel" },
      el("div", { className: "agent-line agent-head" }, el("div", { className: "agent-line-name" }, mark(name, null, 32), el("h2", {}, name)), costCell(cost)),
      reason ? el("div", { className: "journey-warn button-row", role: "note" }, reason, action) : "",
      ...errors.map((error) => note(error, "warn")),
      el("div", { className: "agent-lists" }, ...section(id, "Plugins", plugins.map(pluginLine(id)))),
      el("div", { className: "agent-lists" }, ...section(id, "Skills", skills.map(skillLine(id)))));
  };

  const list = (data) => {
    const own = project.agents.filter((agent) => AGENTS[agent.id]);
    const others = project.agents.filter((agent) => !AGENTS[agent.id]);
    return [
      own.length ? el("div", { className: "agent-lists" }, el("div", { className: "agent-line agent-section" }, el("span", { className: "muted" }, "Agent"), el("span", { className: "token-cost muted" }, COST_LABEL)),
        ...own.map((agent) => listRow(agent, data))) : "",
      others.length ? el("div", { className: "role-list agent-rows" }, el("div", { className: "role-family" }, ...others.map((agent) => agentRow(agent, base)))) : "",
    ];
  };

  const draw = () => {
    if (!seen.has(dir)) return;
    const data = prepare(seen.get(dir));
    const agent = project.agents.find(({ id }) => id === selected);
    keepFocus(holder, () => holder.replaceChildren(...[
      servers.has(dir) ? null : note("Reading the MCP servers."),
      problem(view),
      ...(selected ? [el("div", { className: "split roles-split" }, el("div", { className: "rail-col" }, el("div", { className: "rail-head" }, el("span", {}, "Agents")), rail(data)), panel(agent, data))] : list(data)),
    ].filter(Boolean)));
  };

  if (!project.agents.length) return note("No agents connected on the Providers page.");
  const failed = (what) => (error) => holder.after(note(`Cannot read the ${what}: ${error.message}`, "warn"));
  start(dir, holder, draw);
  readServers(dir).then(draw).catch(failed("MCP servers"));
  readTools(dir).then(draw).catch(failed("plugins"));
  return holder;
}
