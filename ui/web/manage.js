// The manage view: the links of this computer and tools, the projects that use a role, skill usage, commands, and the first-run setup.

import { el, icon, badge, pre, field, getJson, postJson, openInspector } from "./dom.js";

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
      role ? el("h2", {}, `Skills of ${role.name} (${role.skills.length})`) : null,
      role ? el("div", { className: "chips" }, ...role.skills.map((s) => el("span", { className: "chip static" }, s.name))) : null,
      ...configs.flatMap((c) => [el("h2", {}, `${c.name}.toml`), pre(c.text || "(empty)")]),
    ];
  }, rerender);
}

// --- Usage ----------------------------------------------------------------

function bar(claude, codex, max) {
  const scale = (n) => `${max ? (n / max) * 100 : 0}%`;
  return el("span", { className: "bar", title: `Claude ${claude}, Codex ${codex}` },
    el("span", { className: "bar-claude", style: `width:${scale(claude)}` }),
    el("span", { className: "bar-codex", style: `width:${scale(codex)}` }));
}

export function usageArea(rerender) {
  return asyncArea(usage, "Usage", "Skill loads in the last 30 days, from the Claude and Codex logs on this computer together.", (data) => {
    const used = data.skills.filter((s) => s.total > 0);
    const unused = data.skills.filter((s) => s.total === 0);
    const max = Math.max(1, ...used.map((s) => s.total));
    const total = used.reduce((sum, s) => sum + s.total, 0);
    const byRole = new Map();
    for (const s of unused) byRole.set(s.role, [...(byRole.get(s.role) ?? []), s.name]);
    return [
      el("div", { className: "stats wide" },
        stat(total, "skill loads"),
        stat(`${used.length}/${data.skills.length}`, "skills used"),
        stat(data.sessions.claude, "Claude sessions read"),
        stat(data.sessions.codex, "Codex sessions read")),
      el("h2", {}, "Per skill"),
      el("p", { className: "muted small-text" }, el("span", { className: "key key-claude" }), "Claude ", el("span", { className: "key key-codex" }), "Codex"),
      used.length
        ? el("div", { className: "rows" }, ...used.map((s) => el("div", { className: "row usage-row" },
          el("span", {}, s.name), el("span", { className: "muted" }, s.role), bar(s.claude, s.codex, max), el("span", {}, String(s.total)))))
        : el("p", {}, "No skill loads in the last 30 days."),
      el("h2", {}, `Unused skills (${unused.length})`),
      unused.length
        ? el("div", {}, ...[...byRole].flatMap(([role, names]) => [el("h4", {}, role), el("div", { className: "chips" }, ...names.map((n) => el("span", { className: "chip static" }, n)))]))
        : el("p", {}, "Every skill loaded at least once."),
      el("p", { className: "meta" }, "A load is a Skill tool call or a /name command in Claude, and a read of SKILL.md in Codex. The logs stay on this computer."),
      el("div", { className: "button-row gap" }, again(usage, rerender, "Count again")),
    ];
  }, rerender);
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
