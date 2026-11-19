// The manage view: the links of this computer and tools, the projects that use a role, skill usage, commands, and the first-run setup.

import { el, icon, badge, pre, field, getJson, postJson, openInspector, closeInspector } from "./dom.js";

const STATE = {
  ok: ["ok", "muted"],
  missing: ["missing", "warning"],
  broken: ["broken", "warning"],
  file: ["real file", "warning"],
  other: ["links elsewhere", "warning"],
};

function stateBadge(state) {
  const [text, tone] = STATE[state] ?? [state, "muted"];
  return badge(text, tone);
}

function plural(n, word) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

function stat(value, label) {
  return el("div", { className: "stat" }, el("b", {}, String(value)), el("span", { className: "muted" }, label));
}

// Each area reads its data once. A button on the page reads it again.
function cached(url) {
  let promise = null;
  return {
    get: () => (promise ??= getJson(url)),
    forget: () => (promise = null),
  };
}

const mac = cached("api/mac");
const projects = cached("api/projects");
const usage = cached("api/usage");
const providers = cached("api/providers");

// The title can come from the data, as for a project page.
function asyncArea(source, title, line, build, rerender) {
  const head = (data) => [el("h1", {}, typeof title === "function" ? title(data) : title), line ? el("p", { className: "muted" }, line) : null];
  const holder = el("div", {}, ...head(null), el("p", { className: "muted" }, "Reading this computer."));
  const fill = (...nodes) => holder.replaceChildren(...nodes.filter(Boolean));
  source.get()
    .then((data) => fill(...head(data), ...build(data, rerender)))
    .catch((error) => fill(...head(null), el("p", { className: "warn" }, error.message)));
  return [holder];
}

function again(source, rerender, label = "Read again") {
  const button = el("button", { type: "button" }, icon("sync"), label);
  button.onclick = () => {
    source.forget();
    rerender();
  };
  return button;
}

// --- Commands -------------------------------------------------------------

const COMMANDS = [
  { id: "status", title: "Status", line: "Count the files that changed in the whystack repo on this computer." },
  { id: "log", title: "Changelog", line: "Show what whystack changed on this computer." },
  {
    id: "link",
    title: "Link again",
    line: "Link the agent files and the skills of the linked roles again, and unpack agents/stack.toml into the Claude and Codex settings.",
    confirm: "This changes files in ~/.agents, ~/.claude, and ~/.codex. A real file in the way moves to the whystack backup folder.",
  },
];

async function runCommand(command, onDone) {
  openInspector(command.title, el("p", { className: "muted" }, `Running whystack ${command.id}.`));
  try {
    const result = await postJson("api/run", { command: command.id });
    openInspector(
      command.title,
      el("p", { className: result.ok ? "" : "warn" }, result.ok ? "Done." : "The command failed."),
      pre(result.output || "(no output)"),
    );
  } catch (error) {
    openInspector(command.title, el("p", { className: "warn" }, error.message));
  }
  onDone?.();
}

function askCommand(command, onDone) {
  if (!command.confirm) return runCommand(command, onDone);
  const yes = el("button", { type: "button", className: "primary" }, `Run whystack ${command.id}`);
  yes.onclick = () => runCommand(command, onDone);
  openInspector(command.title, el("p", {}, command.line), el("p", { className: "warn" }, command.confirm), yes);
}

function commandList(onDone) {
  return el("div", { className: "actions" }, ...COMMANDS.map((command) =>
    el("button", { type: "button", className: "action", onclick: () => askCommand(command, onDone) },
      icon(command.confirm ? "play" : "terminal"), command.title,
      el("span", { className: "muted small-text inline" }, command.line))));
}

// --- This computer -------------------------------------------------------------

function linkRows(rows) {
  return el("div", { className: "rows" }, ...rows.map((row) =>
    el("button", {
      type: "button",
      className: "row",
      onclick: () => openInspector(row.place.split("/").pop(), field("On this computer", row.place), field("Points to", row.target), field("State", stateBadge(row.state)), row.state === "ok" ? null : el("p", { className: "warn" }, "Link again from Commands to fix it.")),
    }, el("span", {}, row.place), stateBadge(row.state))));
}

export function macArea(rerender) {
  return asyncArea(mac, "This computer", "The links that whystack link made, the tools it needs, and the repo on this computer.", (data) => {
    const bad = [...data.links, ...data.skills].filter((row) => row.state !== "ok");
    const skillsOk = data.skills.filter((row) => row.state === "ok").length;
    const missingTools = data.tools.filter((tool) => !tool.found).map((tool) => tool.name);
    return [
      el("div", { className: "stats wide" },
        stat(data.roles.length, data.roles.length ? `linked roles: ${data.roles.join(", ")}` : "linked roles"),
        stat(bad.length, bad.length === 1 ? "link needs a fix" : "links need a fix"),
        stat(`${skillsOk}/${data.skills.length}`, "skill links ok"),
        stat(data.changed, `changed files in ${data.repo} (${data.branch})`)),
      el("h2", {}, "Needs a fix"),
      bad.length ? linkRows(bad) : el("p", {}, "Every link points to the repo."),
      el("h2", {}, "Agent files"),
      linkRows(data.links),
      el("h2", {}, "Tools"),
      el("div", { className: "chips" }, ...data.tools.map((tool) => el("span", { className: "chip static" }, tool.name, badge(tool.found ? "found" : "missing", tool.found ? "muted" : "warning")))),
      missingTools.length ? el("p", { className: "meta" }, `Install ${missingTools.join(", ")} to use every whystack command.`) : null,
      el("h2", {}, "Commands"),
      commandList(() => {
        mac.forget();
        rerender();
      }),
      el("p", { className: "meta" }, "whystack sync asks questions, so it runs in a terminal only."),
      el("div", { className: "button-row gap" }, again(mac, rerender)),
    ];
  }, rerender);
}

// --- Projects -------------------------------------------------------------

function projectCard(project, index) {
  return el("a", { className: "card", href: `#/projects/${index}` },
    el("h3", {}, project.name || project.dir),
    el("p", { className: "muted clamp" }, project.dir),
    el("div", { className: "badges" }, badge(project.role, "accent"),
      project.exists ? null : badge("not on this computer", "warning"),
      project.guessed ? badge("path guessed", "warning") : null));
}

export function projectsArea(rerender) {
  return asyncArea(projects, "Projects", "Repos that use a role through whystack use. Click one to see what it loads and to change its role.", (data) => [
    data.projects.length
      ? el("div", { className: "grid" }, ...data.projects.map(projectCard))
      : el("p", {}, "No project uses a role yet. Run whystack use <role> in a git repo, then read again."),
    el("div", { className: "button-row gap" }, again(projects, rerender)),
  ], rerender);
}

function roleOf(model, name) {
  if (!model) return null;
  return model.roles.find((role) => role.configs.some((c) => c.name === name)) ?? null;
}

function changeRole(project, role, rerender) {
  const run = el("button", { type: "button", className: "primary" }, `Run whystack use ${role}`);
  run.onclick = async () => {
    openInspector("Change role", el("p", { className: "muted" }, `Running whystack use ${role}.`));
    try {
      const result = await postJson("api/use", { dir: project.dir, role });
      openInspector("Change role", el("p", { className: result.ok ? "" : "warn" }, result.ok ? "Done. Start a new agent session in the project." : "whystack use failed."), pre(result.output || "(no output)"));
    } catch (error) {
      openInspector("Change role", el("p", { className: "warn" }, error.message));
    }
    projects.forget();
    rerender();
  };
  openInspector(
    "Change role",
    field("Project", project.dir),
    field("Now", project.role),
    field("New", role),
    el("p", { className: "warn" }, role === "none"
      ? "This removes what whystack use wrote: the Claude keys, the MCP servers, and the Codex config of the project."
      : "This writes .claude/settings.local.json and .codex/config.toml in the project, and adds MCP servers to Claude."),
    run,
  );
}

export function projectPage(index, model, rerender) {
  const find = (data) => data?.projects[Number(index)] ?? null;
  return asyncArea(projects, (data) => find(data)?.name || "Project", "", (data) => {
    const project = find(data);
    if (!project) return [el("p", {}, "No such project."), el("a", { href: "#/projects" }, "Back to Projects")];
    const role = roleOf(model, project.role);
    const configs = role ? role.configs.filter((c) => c.name === role.name || c.name === project.role) : [];
    const select = el("select", { ariaLabel: "Role" }, ...["none", ...data.roles].map((name) => el("option", { value: name, selected: name === project.role }, name)));
    const apply = el("button", { type: "button" }, "Change role");
    apply.onclick = () => (select.value === project.role ? null : changeRole(project, select.value, rerender));
    return [
      el("p", { className: "muted" }, project.dir),
      el("div", { className: "badges" }, badge(project.role, "accent"), project.exists ? null : badge("not on this computer", "warning"), project.guessed ? badge("path guessed", "warning") : null),
      el("h2", {}, "Role"),
      el("div", { className: "button-row" }, select, apply),
      el("p", { className: "meta" }, "The page changes a role only through whystack use, as the Terminal does."),
      el("h2", {}, "What whystack use wrote"),
      field("Claude keys", project.claudeKeys.length ? project.claudeKeys.join(", ") : "none"),
      field("MCP servers", project.mcp.length ? project.mcp.join(", ") : "none"),
      field("Codex config", project.codex ? ".codex/config.toml" : "none"),
      ...(project.exists ? mcpSection(project) : []),
      role ? el("h2", {}, `Skills of ${role.name} (${role.skills.length})`) : null,
      role ? el("div", { className: "chips" }, ...role.skills.map((s) => el("span", { className: "chip static" }, s.name))) : null,
      ...configs.flatMap((c) => [el("h2", {}, `${c.name}.toml`), pre(c.text || "(empty)")]),
    ];
  }, rerender);
}

// --- Providers ------------------------------------------------------------

const AUTH = {
  signed_in: ["signed in", "accent"],
  signed_out: ["signed out", "warning"],
  unknown: ["sign-in unknown", "muted"],
};

const found = (p) => Boolean(p.path || p.app);

// A company counts as signed in when one of its products is.
function companyState(company) {
  const states = company.products.map((p) => p.auth?.state);
  if (states.includes("signed_in")) return "signed_in";
  if (states.includes("signed_out")) return "signed_out";
  return company.products.some(found) ? "unknown" : "missing";
}

const COMPANY_STATE = { ...AUTH, missing: ["not installed", "muted"] };

function companyBadge(state) {
  const [text, tone] = COMPANY_STATE[state];
  return badge(text, tone);
}

function productKind(p) {
  if (p.path && p.app) return "CLI and app";
  if (p.path) return "CLI";
  if (p.app) return "App";
  return "Not installed";
}

function productBlock(p) {
  const [authText, authTone] = p.auth ? AUTH[p.auth.state] ?? AUTH.unknown : [null];
  return el("div", { className: found(p) ? "product" : "product missing" },
    el("div", { className: "product-head" },
      el("h3", {}, p.name),
      el("div", { className: "badges" },
        badge(productKind(p)),
        authText ? badge(authText, authTone) : null,
        p.mcp && p.path ? badge("MCP sign-in") : null)),
    ...(found(p) ? [
      p.version ? field("Version", p.version) : null,
      p.auth?.detail ? field("Signed in with", p.auth.detail) : null,
      field("CLI", p.path ?? (p.bin ? `no ${p.bin} on PATH` : "none")),
      field("App", p.app ?? "none"),
      field("Config", p.config ?? "none"),
      p.usage ? el("div", { className: "button-row" }, el("a", { className: "button", href: `#/usage/analytics/${p.id}` }, icon("chart"), "Usage")) : null,
    ] : [el("p", { className: "muted" }, p.bin ? `No ${p.bin} on PATH and no app.` : "No app.")]));
}

function companyDetail(company) {
  const agents = company.products.filter((p) => p.mcp && p.path).map((p) => p.id);
  return el("div", { className: "split-detail" },
    el("div", { className: "product-head" }, el("h2", {}, company.name), companyBadge(companyState(company))),
    ...company.products.map(productBlock),
    ...(agents.length ? mcpSection({ dir: "~" }, "The servers of your user and your plugins, outside any project.", agents) : []));
}

export function providersArea(rerender, selected) {
  return asyncArea(providers, "Providers", "The agent CLIs and apps on this computer, by company. MCP sign-in works through the CLIs marked MCP sign-in.", (data) => {
    const companies = data.companies;
    const order = ["signed_in", "signed_out", "unknown", "missing"];
    const sorted = [...companies].sort((a, b) => order.indexOf(companyState(a)) - order.indexOf(companyState(b)));
    const current = companies.find((c) => c.name === selected) ?? sorted[0];
    const products = companies.flatMap((c) => c.products);
    return [
      el("div", { className: "stats" }, stat(products.filter(found).length, "products found"), stat(companies.filter((c) => companyState(c) === "signed_in").length, "companies signed in")),
      el("div", { className: "split gap" },
        el("nav", { className: "rows split-list", ariaLabel: "Companies" }, ...sorted.map((c) =>
          el("a", { className: c === current ? "row active" : "row", href: `#/providers/${encodeURIComponent(c.name)}` },
            el("span", {}, c.name), companyBadge(companyState(c))))),
        current ? companyDetail(current) : el("p", {}, "No providers known.")),
      el("div", { className: "button-row gap" }, again(providers, rerender)),
    ];
  }, rerender);
}

// --- MCP sign-in ------------------------------------------------------------

const MCP_STATE = {
  ok: ["ok", "muted"],
  needs_login: ["sign-in needed", "warning"],
  pending: ["not approved", "warning"],
  failed: ["failed", "warning"],
  token: ["API token", "muted"],
  no_login: ["no sign-in", "muted"],
  disabled: ["off", "muted"],
  unknown: ["unknown", "muted"],
  waiting: ["waiting for browser", "warning"],
  done: ["signed in, check again", "muted"],
  timed_out: ["sign-in timed out", "warning"],
};

const AGENT_NAMES = { claude: "Claude", codex: "Codex" };

function mcpSection(project, line = "The servers of this project, with the servers of your user.", only = null) {
  const lists = (only || ["claude", "codex"]).map((a) => `${a} mcp list`).join(" and ");
  const holder = el("div", {}, el("p", { className: "muted" }, `Each agent keeps its own sign-in. The check runs ${lists}. Claude connects to each server, so it can take a while.`));
  const check = el("button", { type: "button" }, icon("sync"), "Check sign-in");
  let timer = null;

  const load = async () => {
    clearTimeout(timer);
    check.disabled = true;
    holder.replaceChildren(el("p", { className: "muted" }, "Asking each agent."));
    try {
      show(await getJson(`api/mcp?dir=${encodeURIComponent(project.dir)}`));
    } catch (error) {
      holder.replaceChildren(el("p", { className: "warn" }, error.message));
    }
    check.disabled = false;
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
      const result = await postJson(`api/mcp/${kind}`, { dir: project.dir, agent, name });
      if (kind === "logout") {
        closeInspector();
        if (!result.ok) openInspector("Log out", el("p", { className: "warn" }, `${agent} mcp logout ${name} failed.`));
        return load();
      }
      openInspector("Sign in", el("p", {}, `${AGENT_NAMES[agent]} opened the sign-in page for ${name} in your browser.`), el("p", { className: "muted" }, "Finish it there. This page checks again when it is done."));
      load();
      timer = setTimeout(poll, 2000);
    } catch (error) {
      openInspector(kind === "login" ? "Sign in" : "Log out", el("p", { className: "warn" }, error.message));
    }
  };

  const askLogout = (agent, name) => {
    const yes = el("button", { type: "button", className: "primary" }, `Log out of ${name}`);
    yes.onclick = () => act("logout", agent, name);
    openInspector("Log out", field("Server", name), field("Agent", AGENT_NAMES[agent]),
      el("p", { className: "warn" }, `This deletes the sign-in that ${AGENT_NAMES[agent]} keeps for ${name}. You can sign in again later.`), yes);
  };

  const cell = (agent, server, jobs, error) => {
    const info = server[agent];
    if (!info) return el("span", { className: "muted" }, error ? "cannot read" : "not set up");
    const job = jobs.find((j) => j.agent === agent && j.name === server.name && j.state !== "done");
    const [text, tone] = MCP_STATE[job?.state ?? info.state] ?? [info.state, "muted"];
    const parts = [badge(text, tone)];
    if (info.remote && !job && info.state === "needs_login") {
      parts.push(el("button", { type: "button", className: "small", onclick: () => act("login", agent, server.name) }, "Sign in"));
    } else if (info.remote && !job && info.state === "ok") {
      parts.push(el("button", { type: "button", className: "small", onclick: () => askLogout(agent, server.name) }, "Log out"));
    }
    return el("span", { className: "mcp-cell" }, ...parts);
  };

  const show = (all) => {
    // A company page shows only the columns of its own agents, and only the servers that they list.
    const agents = only ? all.agents.filter((a) => only.includes(a)) : all.agents;
    const data = { ...all, agents, servers: all.servers.filter((server) => agents.some((a) => server[a])) };
    const errors = Object.entries(data.errors ?? {}).map(([agent, e]) => el("p", { className: "warn" }, `${AGENT_NAMES[agent] ?? agent}: ${e}`));
    holder.replaceChildren(
      ...errors,
      data.servers.length
        ? el("div", { className: data.agents.length === 1 ? "rows mcp-one" : "rows" },
          el("div", { className: "row mcp-row head" }, el("span", {}, "Server"), ...data.agents.map((a) => el("span", {}, AGENT_NAMES[a] ?? a))),
          ...data.servers.map((server) => el("div", { className: "row mcp-row" },
            el("span", {}, server.name),
            ...data.agents.map((a) => cell(a, server, data.jobs, data.errors?.[a])))))
        : el("p", {}, "No agent lists an MCP server in this project."));
    if (data.jobs.some((j) => j.state === "waiting")) timer = setTimeout(poll, 2000);
  };

  check.onclick = load;
  return [el("h2", {}, "MCP sign-in"), el("p", { className: "muted" }, line), el("div", { className: "button-row" }, check), holder];
}

// --- Usage ----------------------------------------------------------------

// One tone per provider whose logs the page reads, in the order of the providers list.
const TONES = ["var(--text)", "var(--muted)", "var(--faint)", "var(--warn)"];

function readers(data) {
  return data.providers.filter((p) => p.logs).map((p, i) => ({ ...p, tone: TONES[i % TONES.length] }));
}

function usageTabs(active, provider) {
  const tab = (id, label, href) => el("a", { className: `tab${active === id ? " active" : ""}`, href }, label);
  return el("div", { className: "tabs" },
    tab("providers", "By provider", "#/usage"),
    tab("analytics", "Skills and tools", provider ? `#/usage/analytics/${provider}` : "#/usage/analytics"));
}

// A bar with one part per provider, or one part for the chosen provider.
function bar(by, from, provider, max) {
  const shown = provider ? from.filter((p) => p.id === provider) : from;
  const parts = shown.filter((p) => by[p.id]).map((p) =>
    el("span", { style: `width:${(by[p.id] / max) * 100}%;background:${p.tone}`, title: `${p.name}: ${by[p.id]}` }));
  return el("span", { className: "bar" }, ...parts);
}

function legend(from) {
  return el("p", { className: "muted small-text legend" }, ...from.flatMap((p) => [el("span", { className: "key", style: `background:${p.tone}` }), `${p.name} `]));
}

function usageRows(rows, label, detail, from, provider, count) {
  const max = Math.max(1, ...rows.map(count));
  return el("div", { className: "rows" }, ...rows.map((r) => el("div", { className: "row usage-row" },
    el("span", { className: "usage-name" }, label(r)), el("span", { className: "muted" }, detail(r)), bar(r.by, from, provider, max), el("span", {}, String(count(r))))));
}

function providerUsageCard(p, data) {
  const top = data.skills.filter((s) => s.by[p.id]).sort((a, b) => b.by[p.id] - a.by[p.id]).slice(0, 5);
  return el("div", { className: "card" },
    el("h3", {}, p.name),
    field("Sessions read", String(p.sessions)),
    field("Skill loads", String(p.skill_loads)),
    field("MCP calls", String(p.mcp_calls)),
    top.length
      ? el("div", { className: "chips" }, ...top.map((s) => el("span", { className: "chip static" }, `${s.name} ${s.by[p.id]}`)))
      : el("p", { className: "muted" }, `No skill loads in the last ${data.days} days.`),
    el("div", { className: "button-row" }, el("a", { className: "button", href: `#/usage/analytics/${p.id}` }, icon("chart"), "Skills and tools")));
}

function byProvider(data) {
  const from = readers(data);
  const others = data.providers.filter((p) => !p.logs).map((p) => p.name);
  const total = (key) => from.reduce((sum, p) => sum + p[key], 0);
  return [
    el("div", { className: "stats wide" },
      stat(total("skill_loads"), "skill loads"),
      stat(total("mcp_calls"), "MCP calls"),
      stat(total("sessions"), "sessions read"),
      stat(from.length, "providers with logs")),
    el("div", { className: "grid" }, ...from.map((p) => providerUsageCard(p, data))),
    others.length ? el("p", { className: "meta" }, `No session logs that the page can read: ${others.join(", ")}.`) : null,
  ];
}

function analytics(data, provider) {
  const from = readers(data);
  const chosen = from.find((p) => p.id === provider);
  const count = (r) => (chosen ? r.by[chosen.id] ?? 0 : r.total);
  const filter = el("div", { className: "chips filter" },
    el("a", { className: `chip${chosen ? "" : " active"}`, href: "#/usage/analytics" }, "All providers"),
    ...from.map((p) => el("a", { className: `chip${chosen?.id === p.id ? " active" : ""}`, href: `#/usage/analytics/${p.id}` }, p.name)));
  const used = data.skills.filter((s) => count(s) > 0).sort((a, b) => count(b) - count(a));
  const unused = data.skills.filter((s) => count(s) === 0);
  const servers = data.mcp.filter((m) => count(m) > 0).sort((a, b) => count(b) - count(a));
  const tools = [...data.tools].sort((a, b) => count(b) - count(a));
  const byOwner = new Map();
  for (const s of unused) byOwner.set(s.owner, [...(byOwner.get(s.owner) ?? []), s.name]);
  const sum = (rows) => rows.reduce((n, r) => n + count(r), 0);
  const where = chosen ? `in ${chosen.name}` : "in all providers";
  return [
    filter,
    el("div", { className: "stats wide" },
      stat(sum(used), "skill loads"),
      stat(`${used.length}/${data.skills.length}`, "skills used"),
      stat(sum(tools), "tool uses"),
      stat(sum(servers), "MCP calls")),
    chosen ? null : legend(from),
    el("h2", {}, "Skills"),
    used.length
      ? usageRows(used, (s) => s.name, (s) => s.owner, from, chosen?.id, count)
      : el("p", {}, `No skill loads ${where} in the last ${data.days} days.`),
    el("h2", {}, "Tools"),
    tools.length
      ? usageRows(tools, (t) => t.name, (t) => plural(t.skills.length + t.servers.length, "part"), from, chosen?.id, count)
      : el("p", {}, "The stack has no tools."),
    el("h2", {}, "MCP servers"),
    servers.length
      ? usageRows(servers, (m) => m.server, (m) => m.tool ?? "not in the stack", from, chosen?.id, count)
      : el("p", {}, `No MCP calls ${where} in the last ${data.days} days.`),
    el("h2", {}, `Unused skills (${unused.length})`),
    unused.length
      ? el("div", {}, ...[...byOwner].flatMap(([owner, names]) => [el("h4", {}, owner), el("div", { className: "chips" }, ...names.map((n) => el("span", { className: "chip static" }, n)))]))
      : el("p", {}, "Every skill loaded at least once."),
    el("p", { className: "meta" }, "A skill load is a Skill tool call or a /name command in Claude, and a read of SKILL.md in Codex and Copilot. A tool use is a load of its skills or a call to the MCP servers in its mcp.json. The logs stay on this computer."),
  ];
}

export function usageArea(rerender, tab, provider) {
  const active = tab === "analytics" ? "analytics" : "providers";
  const line = (data) => `The last ${data?.days ?? 30} days, from the session logs on this computer.`;
  return asyncArea(usage, "Usage", null, (data) => [
    el("p", { className: "muted" }, line(data)),
    usageTabs(active, provider),
    ...(active === "analytics" ? analytics(data, provider) : byProvider(data)),
    el("div", { className: "button-row gap" }, again(usage, rerender, "Count again")),
  ], rerender);
}

// --- First run --------------------------------------------------------------

export function setupPage() {
  const input = el("input", { type: "text", value: "~/.whystack", spellcheck: false, autocomplete: "off" });
  const message = el("p", { className: "small-text gap", role: "status" });
  const form = el("form", { className: "form setup" },
    el("label", {}, el("span", { className: "muted" }, "Folder for the whystack repo"), input),
    el("button", { type: "submit", className: "primary" }, "Use this folder"),
    message);
  form.onsubmit = async (event) => {
    event.preventDefault();
    message.className = "small-text gap muted";
    message.textContent = "Setting up. A new folder gets a clone of the repo, which can take a minute.";
    try {
      await postJson("api/setup", { path: input.value });
      location.reload();
    } catch (error) {
      message.className = "small-text gap warn";
      message.textContent = error.message;
    }
  };
  return [
    el("div", { className: "welcome" },
      el("h1", { className: "hero" }, "Set up whystack"),
      el("p", { className: "lead muted" }, "Pick a folder for the whystack repo. A new folder gets a clone. A folder with a whystack clone is used as it is."),
      form,
      el("p", { className: "meta" }, "The path goes to ~/.config/whystack/repo, where the whystack command reads it too.")),
  ];
}
