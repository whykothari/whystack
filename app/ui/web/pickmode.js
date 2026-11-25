// Pick a mode, on one screen in the right panel: pick one local project, then its mode, then apply it. A bar at the
// top names the three steps. A done step shows its pick there, and a click on it opens that step again. Below the bar
// only the open step shows. The apply runs whystack mode through api/use, the same call as a project page.

import { el, icon, getJson, postJson, pre, openInspector, closeInspector } from "./dom.js";
import { approvalFiles, projectHref, workspaceAdder } from "./projects.js";

// The search box shows only when the list is longer than this.
const SEARCH_FROM = 6;

// The first sentence of a description, cut to one short line.
function firstSentence(text) {
  const sentence = (text || "").trim().split(/(?<=\.)\s/)[0];
  return sentence.length > 90 ? `${sentence.slice(0, 88).trimEnd()}…` : sentence;
}

const plural = (n, word) => `${n} ${word}${n === 1 ? "" : "s"}`;

// The modes in stack order: each role, then its sub-roles. Each mode has a short line on what it gives.
// A name that the stack model does not show comes last.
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

// Each project once, with its mode, under the workspace that holds it. A known project outside every workspace goes
// in a last group.
function projectGroups(projects, spaces) {
  const roleOf = new Map(projects.projects.filter((p) => p.exists).map((p) => [p.dir, p.role]));
  const seen = new Set();
  const groups = [];
  for (const w of spaces.workspaces) {
    const items = w.projects
      .filter((p) => !seen.has(p.dir) && seen.add(p.dir))
      .map((p) => ({ dir: p.dir, name: p.name, git: p.git, role: roleOf.get(p.dir) ?? null }));
    if (items.length) groups.push({ name: w.path, items });
  }
  const other = projects.projects
    .filter((p) => p.exists && !seen.has(p.dir))
    .map((p) => ({ dir: p.dir, name: p.name, git: true, role: p.role }));
  if (other.length) groups.push({ name: "Other projects", items: other });
  for (const g of groups) g.items.sort((a, b) => a.name.localeCompare(b.name));
  return groups;
}

const hasMode = (project) => Boolean(project.role && project.role !== "none");

// The tag of a project: its mode as a filled tag, or a muted tag when it has none or is not a git repo.
function projectTag(p) {
  if (!p.git) return el("span", { className: "journey-tag muted" }, icon("folder"), "not a git repo");
  if (hasMode(p)) return el("span", { className: "journey-tag mode" }, p.role);
  return el("span", { className: "journey-tag muted" }, "no mode");
}

// whystack prints its notes as "whystack: ..." lines. The done step shows each one that asks for a step, or says
// what changed outside the project, as its own row.
function nextSteps(output) {
  const lines = output.split("\n");
  const steps = [];
  for (const line of lines) {
    const warning = line.match(/^whystack: warning: (.+)$/)?.[1];
    if (warning) steps.push({ tone: "warn", text: warning.charAt(0).toUpperCase() + warning.slice(1) + ".", link: /whystack link/.test(warning) });
  }
  if (/whystack added this to ~\/\.codex\/config\.toml/.test(output)) {
    steps.push({ tone: "info", text: "Codex now trusts this project. whystack added it to ~/.codex/config.toml." });
  }
  if (/holds the pick\. Commit it/.test(output)) {
    steps.push({ tone: "info", text: ".whystack/config.toml holds the pick. Commit it, or leave it out of git: that is your call." });
  }
  steps.push({ tone: "info", text: "Start a new agent session in the project, so the agent loads the mode." });
  return steps;
}

// A button that runs whystack link, with its own status line.
function linkButton() {
  const status = el("span", { className: "small-text", role: "status" });
  const button = el("button", { type: "button" }, icon("link"), "Run whystack link");
  button.onclick = async () => {
    if (button.ariaDisabled === "true") return;
    button.ariaDisabled = "true";
    status.textContent = "Running whystack link.";
    try {
      const result = await postJson("api/run", { command: "link" });
      status.textContent = result.ok ? "Linked." : "whystack link failed. Run it in a terminal to see why.";
      if (result.ok) button.remove();
    } catch (error) {
      status.textContent = error.message;
    }
    button.ariaDisabled = null;
  };
  return el("span", { className: "journey-next-act" }, button, status);
}

// All that the Apply page knows about the pick: the project, the change of mode, and what the mode gives. A sub-role
// builds on its role, so it shows the skills, tools, and MCP servers of that role too. A tool can bring its own MCP
// servers, such as pencil, so the list names the tool after each of those.
function pickSummary(p, mode, model) {
  const role = mode?.role;
  const skills = role ? role.skills.filter((s) => s.kind !== "sub-role").map((s) => s.name) : [];
  if (mode?.sub) skills.push(mode.sub.name);
  const tools = role?.tools ?? [];
  const own = role?.mcpServers ?? [];
  const servers = [
    ...own.map((name) => ({ name })),
    ...(model?.tools ?? []).filter((t) => tools.includes(t.name))
      .flatMap((t) => (t.mcpServers ?? []).map((name) => ({ name, from: t.name }))),
  ];
  const list = (items, none) => items.length
    ? el("ul", { className: "journey-names" }, ...items.map((n) => typeof n === "string"
      ? el("li", {}, n)
      : el("li", {}, n.name, n.from && n.from !== n.name ? el("span", { className: "muted" }, ` from ${n.from}`) : null)))
    : el("span", { className: "muted" }, none);
  const row = (term, ...value) => [el("dt", {}, term), el("dd", {}, ...value)];
  const about = mode?.sub?.description || role?.description || "";
  const changes = changeList(p, own.length > 0);
  return el("dl", { className: "journey-summary" },
    ...row("Project", el("span", { className: "journey-choice-name" }, p.name), el("span", { className: "muted small-text" }, p.dir)),
    ...row("Mode", el("span", {}, hasMode(p) ? `${p.role} → ` : "No mode → ", el("strong", {}, mode?.name ?? ""))),
    ...(about ? row("About", about) : []),
    ...row(`Skills (${skills.length})`, list(skills, "No skills")),
    ...row(`Tools (${tools.length})`, list(tools, "No tools")),
    ...row(`MCP servers (${servers.length})`, mcpList(p, servers, () => changes.redraw())),
    ...row("Changes", changes));
}

// The state of each MCP server in the project, from the same check as the MCP page. A chip shows the worst state over
// all agents: a dot only when each agent connects, and a word for any other state, so the color is never the only sign.
// The check starts each server, so it takes a few seconds, and one check serves the project while this page is open.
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
const mcpChecks = new Map();

// Claude names a plugin server "plugin:<plugin>:<server>" and a connector "claude.ai <name>". Both count as <server>.
const serverKey = (name) => name.replace(/^plugin:[^:]+:/, "").replace(/^claude\.ai /, "").toLowerCase();

// The files check of a project, once while the page is open: which files exist, and the servers it leaves off.
const fileChecks = new Map();
function filesOf(dir) {
  if (!fileChecks.has(dir)) {
    const check = getJson(`api/use/files?dir=${encodeURIComponent(dir)}`);
    check.catch(() => fileChecks.delete(dir));
    fileChecks.set(dir, check);
  }
  return fileChecks.get(dir);
}

// The servers from outside the stack that the person leaves off in a project: the list in the project file (start)
// and the pick on this page (now). Apply sends the pick only when it differs from the file.
const offPicks = new Map();
export function offChange(dir) {
  const pick = offPicks.get(dir);
  if (!pick) return null;
  const same = pick.start.size === pick.now.size && [...pick.now].every((n) => pick.start.has(n));
  return same ? null : [...pick.now];
}

function mcpList(p, servers, onOff) {
  const chips = servers.map((server) => {
    const dot = el("span", { className: "journey-dot checking", ariaHidden: "true" });
    const word = el("span", { className: "journey-dot-word muted" }, " · checking");
    const chip = el("li", { className: "journey-mcp" }, dot, server.name,
      server.from && server.from !== server.name ? el("span", { className: "muted" }, ` from ${server.from}`) : null, word);
    return { server, chip, dot, word };
  });
  const others = el("div", { className: "journey-mcp-others", hidden: true });
  const holder = el("div", {},
    servers.length ? el("ul", { className: "journey-names" }, ...chips.map((c) => c.chip)) : el("span", { className: "muted" }, "None from this mode"),
    others);
  if (!mcpChecks.has(p.dir)) {
    const check = getJson(`api/mcp?dir=${encodeURIComponent(p.dir)}`);
    check.catch(() => mcpChecks.delete(p.dir));
    mcpChecks.set(p.dir, check);
  }
  Promise.all([mcpChecks.get(p.dir), filesOf(p.dir).catch(() => ({}))]).then(([data, files]) => {
    const agents = data.agents ?? [];
    const found = new Set();
    for (const { server, chip, dot, word } of chips) {
      const row = (data.servers ?? []).find((s) => serverKey(s.name) === server.name.toLowerCase());
      if (row) found.add(row.name);
      // Each agent's state, and the worst one for the chip.
      const each = agents.map((a) => [a, row?.[a]?.state ?? "absent"]).filter(([, st]) => MCP_STATES[st]);
      const worst = each.reduce((w, [, st]) => (MCP_STATES[st][0] > MCP_STATES[w][0] ? st : w), each.length ? each[0][1] : "absent");
      const [, tone, label] = MCP_STATES[worst];
      dot.className = `journey-dot t-${tone}`;
      word.className = worst === "ok" ? "visually-hidden" : `journey-dot-word ${tone === "muted" ? "muted" : `t-${tone}`}`;
      word.textContent = worst === "ok" ? ", connected" : ` · ${label}`;
      chip.title = each.length ? each.map(([a, st]) => `${AGENT_LABELS[a] ?? a}: ${MCP_STATES[st][2]}`).join(", ") : "No agent checked";
    }
    // The servers that the stack does not set, such as one that an app adds (Pencil) or a Claude.ai connector, are on
    // in every mode. A click on one leaves it off in this project only, from the next Apply on.
    if (!offPicks.has(p.dir)) {
      const start = new Set(files.mcpOff ?? []);
      offPicks.set(p.dir, { start, now: new Set(start) });
    }
    const pick = offPicks.get(p.dir);
    const names = [...new Set([
      ...(data.servers ?? []).filter((s) => !found.has(s.name) && agents.some((a) => s[a]?.state === "ok")).map((s) => s.name),
      ...pick.now,
    ])];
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
    others.replaceChildren(
      el("p", { className: "muted small-text" }, "Not from this mode, on in every mode. Click one to leave it off in this project:"),
      el("ul", { className: "journey-names" }, ...names.map(pill)),
      el("p", { className: "muted small-text" }, "Claude, Codex, Copilot CLI, and the Cursor CLI leave it off. The Cursor app and Antigravity have no setting for this in a project, so turn it off in their own settings."));
  }).catch((error) => {
    for (const { dot, word } of chips) {
      dot.className = "journey-dot t-muted";
      word.className = "journey-dot-word muted";
      word.textContent = " · not checked";
    }
    others.hidden = false;
    others.replaceChildren(el("p", { className: "muted small-text" }, `Cannot check the servers: ${error.message}`));
  });
  return holder;
}

// What each file holds for the mode, as a short note beside its path.
const FILE_NOTES = {
  ".whystack/config.toml": "the mode pick",
  ".claude/settings.local.json": "plugins for Claude",
  ".codex/config.toml": "settings for Codex",
  ".git/info/exclude": "keeps the local files out of git",
  "~/.codex/config.toml": "Codex trust for this project",
  "~/.claude.json": "MCP servers for this project, and the ones it leaves off",
  ".github/copilot/settings.local.json": "MCP servers that Copilot CLI leaves off",
};

// The files that Apply writes, as GitHub lists changed files: one row per path, with the folder in gray and one small
// mark on the right. A square with a + is a new file, and a square with a dot is a file that changes, so the shape
// tells the state without the color. The note on what the file holds shows on hover. The server says which files
// exist. The Claude file changes only when the role has MCP servers.
function changeList(p, mcp) {
  const holder = el("div", { className: "journey-changes" }, el("p", { className: "muted small-text" }, "Checking the files…"));
  let files = null;
  const draw = () => {
    // The Claude file changes when the role has MCP servers, or when the list of servers to leave off changes.
    const shown = files.filter((f) => (!f.mcp || mcp || offChange(p.dir)) && (!f.off || offChange(p.dir)));
    const made = shown.filter((f) => !f.exists).length;
    holder.replaceChildren(
      el("p", { className: "muted small-text" }, `${plural(shown.length, "file")}: ${made} new, ${shown.length - made} changed`),
      el("ul", { ariaLabel: "Files that Apply writes" }, ...shown.map((f) => {
        const slash = f.path.lastIndexOf("/") + 1;
        return el("li", { title: FILE_NOTES[f.path] ?? (f.path.endsWith("/mcp-disabled.json") ? "MCP servers that the Cursor CLI leaves off" : "") },
          el("code", {}, el("span", { className: "muted" }, f.path.slice(0, slash)), f.path.slice(slash)),
          el("span", { className: `journey-change-mark ${f.exists ? "mod" : "add"}`, ariaHidden: "true" }, f.exists ? el("span") : "+"),
          el("span", { className: "visually-hidden" }, f.exists ? ", changed" : ", new"));
      })));
  };
  holder.redraw = () => files && draw();
  filesOf(p.dir).then((data) => {
    files = data.files;
    draw();
  }).catch((error) => holder.replaceChildren(el("p", { className: "muted small-text" }, error.message)));
  return holder;
}

export function openPickMode(model) {
  const state = { groups: null, modes: [], project: null, mode: null, run: null, review: false, query: "", picker: false, error: null };
  const body = el("div", { className: "journey" });
  const bar = el("ol", { className: "journey-bar", ariaLabel: "Steps" });
  const steps = { project: el("section", { className: "journey-step" }), mode: el("section", { className: "journey-step" }), apply: el("section", { className: "journey-step" }) };

  // The bar shows the step numbers, so a heading has only its text.
  const heading = (n, text) => el("h3", { className: "journey-title", tabIndex: -1 }, text);
  const show = (section, ...nodes) => {
    section.replaceChildren(...nodes.filter(Boolean));
    section.hidden = nodes.filter(Boolean).length === 0;
  };
  // The focus goes to a heading only when its step opens after a button press, so the arrow keys in a list of
  // choices keep working.
  const focus = (section) => section.querySelector(".journey-title")?.focus();
  const button = (text, onclick, primary) => el("button", { type: "button", className: primary ? "primary" : "", onclick }, text);
  // Try again looks the same as on the other pages of the app: the sync icon, then the words.
  const retryButton = (onclick, primary) => el("button", { type: "button", className: primary ? "primary" : "", onclick }, icon("sync"), "Try again");
  const applied = () => Boolean(state.run?.result.ok);
  const allProjects = () => state.groups.flatMap((g) => g.items);

  function backToProject() {
    state.project = state.mode = state.run = null;
    state.review = false;
    drawAll();
    focus(steps.project);
  }
  function backToMode() {
    state.run = null;
    state.review = false;
    drawAll();
    focus(steps.mode);
  }

  // The bar: Project, Mode, Apply. A done step shows its pick with a check mark and opens that step again.
  function drawBar() {
    // The Apply page counts as step 3 from Next on, so the mode is done there and a click on it goes back.
    const open = !state.project ? 0 : state.review || applied() ? 2 : 1;
    // A screen reader hears "Step 1 of 3, project: blog, done" and the button says what a click does.
    const item = (n, step, label, done, onclick) => {
      const current = n - 1 === open && !done;
      const said = el("span", { className: "visually-hidden" }, label === step ? `Step ${n} of 3, ` : `Step ${n} of 3, ${step}: `);
      const state_ = el("span", { className: "visually-hidden" }, done ? ", done" : current ? ", now" : "");
      const text = el("span", { className: "journey-bar-text" }, label === step ? step : label);
      const inner = done && onclick
        ? el("button", { type: "button", className: "journey-bar-item done", onclick, title: `Change the ${step.toLowerCase()}` },
          icon("check"), said, text, state_, el("span", { className: "visually-hidden" }, `. Change the ${step.toLowerCase()}`))
        : el("span", { className: `journey-bar-item${done ? " done" : ""}${current ? " current" : ""}` },
          done ? icon("check") : el("span", { className: "journey-bar-n", ariaHidden: "true" }, String(n)), said, text, state_);
      return el("li", { ariaCurrent: current ? "step" : null }, inner);
    };
    bar.replaceChildren(
      item(1, "Project", state.project ? state.project.name : "Project", Boolean(state.project), backToProject),
      item(2, "Mode", state.review || applied() ? state.mode : "Mode", state.review || applied(), backToMode),
      item(3, "Apply", applied() ? "Applied" : "Apply", applied(), null));
  }

  function choiceList(items) {
    return el("div", { className: "journey-choices", role: "group" }, ...items.map((p) => el("button", {
      type: "button", className: "journey-choice", onclick: () => pickProject(p),
    }, el("span", { className: "journey-choice-text" }, el("span", { className: "journey-choice-name" }, p.name), el("span", { className: "muted small-text" }, p.dir)),
    projectTag(p))));
  }

  // The project list, under the workspace that holds each project. The search filters by name and folder.
  function projectList() {
    const q = state.query.trim().toLowerCase();
    const groups = state.groups
      .map((g) => ({ ...g, items: g.items.filter((p) => !q || `${p.name} ${p.dir}`.toLowerCase().includes(q)) }))
      .filter((g) => g.items.length);
    if (!groups.length) return el("p", { className: "muted" }, `No project matches “${state.query.trim()}”.`);
    return el("div", { className: "journey-groups" }, ...groups.map((g) => el("div", { className: "journey-group", role: "group", ariaLabel: g.name },
      el("h4", { className: "journey-group-name" }, g.name), choiceList(g.items))));
  }

  function drawProject() {
    if (state.project) return show(steps.project);
    const count = allProjects().length;
    const list = el("div", {}, projectList());
    const found = el("p", { className: "visually-hidden", role: "status" });
    const search = count > SEARCH_FROM
      ? el("input", { type: "search", className: "search journey-search", placeholder: "Find a project", ariaLabel: "Find a project", value: state.query, spellcheck: false, autocomplete: "off" })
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
      el("p", { className: "muted" }, count ? "Each project has its own mode." : "No project is in your workspaces yet. Add the folder that holds your projects."),
      search,
      search ? found : null,
      count ? list : null,
      addWorkspace());
  }

  // The control that adds a workspace: the Mac folder dialog, or a text box elsewhere. After the add, the list shows
  // the projects in the new workspace, and the status line says how many are new.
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
    if (!p || state.review || applied()) return show(steps.mode);
    if (!p.git) {
      return show(steps.mode, heading(2, "Pick a mode"),
        el("p", { className: "warn" }, `${p.name} is not a git repo, so whystack mode cannot set it up. Run git init in it, then pick it again.`));
    }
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
          drawBar();
          // Another role closes the sub-roles of the old one and opens its own, so the list draws again with the
          // focus kept on this choice.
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

  function drawApply() {
    const p = state.project;
    // Under the mode list the step is only the Next button. Next changes nothing: it opens the Apply page, and only
    // Apply there runs whystack mode.
    steps.apply.classList.toggle("bare", !state.review);
    if (!p || !p.git || !state.mode) return show(steps.apply);
    if (!state.run && state.mode === p.role) {
      return show(steps.apply, el("p", { className: "muted" }, `${p.name} uses ${state.mode} now. Pick another mode to change it.`));
    }
    const status = el("p", { role: "status", className: "journey-status" });
    if (!state.review) {
      return show(steps.apply,
        el("div", { className: "journey-foot sticky" }, button("Next", () => { state.review = true; drawAll(); focus(steps.apply); }, true)));
    }
    if (!state.run) {
      return show(steps.apply, heading(3, `Apply ${state.mode} to ${p.name}`),
        pickSummary(p, state.modes.find((m) => m.name === state.mode), model),
        el("p", { className: "muted" }, "Nothing changes until you press Apply. Then the button See the full diff shows each line that changed."),
        status,
        el("div", { className: "journey-foot sticky" },
          button("Back", backToMode),
          button("Apply", (event) => apply(false, status, event.currentTarget), true)));
    }
    const { result, files, asks } = state.run;
    if (result.ok) {
      const changed = result.changed ?? 0;
      const all = nextSteps(result.output || "");
      // A step that needs the person comes first. A note that only says what whystack did waits behind a disclosure.
      const todo = all.filter((s) => s.tone === "warn" || /^Start a new agent session/.test(s.text));
      const notes = all.filter((s) => !todo.includes(s));
      return show(steps.apply,
        el("h3", { className: "journey-title journey-done", tabIndex: -1 }, icon("check"), el("span", {}, `Done: ${p.name} uses ${state.mode}.`)),
        el("h4", { className: "journey-sub" }, "Next"),
        el("ol", { className: "journey-next" }, ...todo.map((s) => el("li", { className: s.tone },
          el("span", {}, s.tone === "warn" ? el("strong", {}, "Needed: ") : null, s.text), s.link ? linkButton() : null))),
        notes.length || result.output
          ? el("details", { className: "journey-more" }, el("summary", {}, notes.length ? `${plural(notes.length, "more note")} and the full output` : "The full output"),
            notes.length ? el("ul", { className: "journey-notes" }, ...notes.map((s) => el("li", {}, s.text))) : null,
            pre(result.output || "(no output)"))
          : null,
        el("div", { className: "journey-foot" },
          changed
            ? el("a", { className: "button primary", href: `${projectHref(p.dir)}/changes`, onclick: () => closeInspector() }, `See the full diff (${plural(changed, "file")})`)
            : el("a", { className: "button primary", href: projectHref(p.dir), onclick: () => closeInspector() }, "Open the project"),
          button("Pick another project", backToProject)));
    }
    const named = files.join(" and ") || "the files that whystack names below";
    show(steps.apply, heading(3, `Apply ${state.mode}`),
      el("p", { className: "warn" }, asks ? `The project has ${named}, so it can come from someone else. Read it in the project first.` : "whystack mode failed."),
      pre(result.output || "(no output)"),
      status,
      el("div", { className: "journey-foot sticky" },
        button("Back", backToMode),
        asks
          ? button(`I read ${named}. Apply it`, (event) => apply(true, status, event.currentTarget), true)
          : retryButton((event) => apply(false, status, event.currentTarget), true)));
  }

  function drawAll() {
    if (state.error) {
      // The button sits under the message it answers, as on the other pages. A click shows "Reading your projects."
      return body.replaceChildren(el("p", { className: "warn", role: "alert" }, `Cannot read the projects: ${state.error}`),
        el("div", { className: "button-row" }, retryButton(start)));
    }
    if (!state.groups) return body.replaceChildren(el("p", { className: "muted" }, "Reading your projects."));
    if (!bar.isConnected) body.replaceChildren(bar, steps.project, steps.mode, steps.apply);
    drawBar();
    drawProject();
    drawMode();
    drawApply();
  }

  function pickProject(p) {
    state.project = p;
    state.run = null;
    state.review = false;
    state.mode = hasMode(p) && state.modes.some((m) => m.name === p.role) ? p.role : null;
    drawAll();
    focus(steps.mode);
  }

  async function apply(yes, status, button) {
    // One run at a time: the button says it is busy, and a second click does nothing.
    if (button?.ariaDisabled === "true") return;
    const label = button?.textContent;
    if (button) {
      button.ariaDisabled = "true";
      button.textContent = "Applying…";
    }
    status.classList.remove("warn");
    status.textContent = `Running whystack mode ${state.mode}.`;
    try {
      const off = offChange(state.project.dir);
      const result = await postJson("api/use", { dir: state.project.dir, role: state.mode, yes, ...(off ? { mcpOff: off } : {}) });
      // whystack stops when the project has a file that can come from someone else, and names each one.
      const output = result.output || "";
      const files = approvalFiles(output);
      const asks = !result.ok && !yes && (files.length > 0 || /--yes/.test(output));
      if (result.ok) {
        state.project.role = state.mode;
        // The project file holds the list now, so the next check reads it again.
        offPicks.delete(state.project.dir);
        fileChecks.delete(state.project.dir);
        mcpChecks.delete(state.project.dir);
      }
      state.run = { result, files, asks };
      drawAll();
      focus(steps.apply);
    } catch (error) {
      // The run did not start, or its answer did not come back. Say so where the person looks: next to the button.
      status.classList.add("warn");
      status.textContent = `Apply did not finish: ${error.message}. Check that whystack-ui still runs, then try again.`;
      status.scrollIntoView({ block: "nearest" });
      if (button) {
        button.ariaDisabled = null;
        button.textContent = label;
      }
    }
  }

  async function load() {
    const [projects, spaces] = await Promise.all([getJson("api/projects"), getJson("api/workspaces")]);
    state.groups = projectGroups(projects, spaces);
    state.modes = modeList(model, projects.roles);
    state.picker = Boolean(spaces.picker);
  }

  // Read the projects, and again after Try again.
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
