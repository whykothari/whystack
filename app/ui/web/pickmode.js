// Pick a mode, on one screen in the right panel: pick one local project, then its mode, then apply it. A bar at the
// top names the three steps. A done step shows its pick there, and a click on it opens that step again. Below the bar
// only the open step shows. The apply runs whystack mode through api/use, the same call as a project page.

import { el, icon, getJson, postJson, pre, openInspector, closeInspector } from "./dom.js";
import { approvalFiles, projectHref, workspaceAdder } from "./projects.js";
import { feedbackHref } from "./hosted.js";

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
  // A workspace and a project that you added each make one group, with the projects in it.
  for (const w of [...spaces.workspaces, ...(spaces.added ?? [])]) {
    const items = w.projects
      .filter((p) => !seen.has(p.dir) && seen.add(p.dir))
      .map((p) => ({ dir: p.dir, name: p.name, role: roleOf.get(p.dir) ?? null }));
    if (items.length) groups.push({ name: w.path, items });
  }
  const other = projects.projects
    .filter((p) => p.exists && !seen.has(p.dir))
    .map((p) => ({ dir: p.dir, name: p.name, role: p.role }));
  if (other.length) groups.push({ name: "Other projects", items: other });
  for (const g of groups) g.items.sort((a, b) => a.name.localeCompare(b.name));
  return groups;
}

const hasMode = (project) => Boolean(project.role && project.role !== "none");

// The tag of a project: its mode as a filled tag, or a muted tag when it has none.
function projectTag(p) {
  if (hasMode(p)) return el("span", { className: "journey-tag mode" }, p.role);
  return el("span", { className: "journey-tag muted" }, "no mode");
}

// whystack prints a problem as a "whystack: warning: ..." line. The Done page shows only those, as the person must act
// on them. A line that only says what whystack did stays out, so the page stays short. A plugin that did not install
// stays out too: the mode is on, and the next whystack mode or whystack link installs it again.
function warnings(output) {
  return output.split("\n")
    .map((line) => line.match(/^whystack: warning: (.+)$/)?.[1])
    .filter((text) => text && !/could not install the plugins/.test(text))
    // The name whystack stays in small letters, as in the CLI.
    .map((text) => (/^whystack\b/.test(text) ? text : text.charAt(0).toUpperCase() + text.slice(1)) + ".");
}

// A failure that the person cannot fix: a call to whystack-ui that did not answer two times, or a run of whystack
// that failed. One message for each, with Try again and a bug report that has the steps and the error in it.
// The project folder becomes <project> in the report, so the report does not show the folder name.
function broke({ steps, output, dir, buttons }) {
  const text = dir ? output.split(dir).join("<project>") : output;
  return [
    el("h3", { className: "journey-title", tabIndex: -1 }, "Something broke"),
    el("p", {}, "Try again later. If it keeps happening, send feedback, so we can fix it."),
    text ? el("details", { className: "journey-details" }, el("summary", {}, "Details"), pre(text)) : null,
    el("div", { className: "journey-foot sticky" }, ...buttons,
      el("a", { className: "button", href: feedbackHref({ title: "Pick a mode: something broke", what: `${steps.map((s, i) => `${i + 1}. ${s}`).join("\n")}\n\nI saw: Something broke.`, where: "Pick a mode in whystack-ui", output: text }), target: "_blank", rel: "noopener" }, icon("message"), "Send feedback")),
  ];
}

// A call to whystack-ui that does not answer runs again once, after a short wait, before the page says it broke.
async function twice(call) {
  try {
    return await call();
  } catch {
    await new Promise((resolve) => setTimeout(resolve, 800));
    return call();
  }
}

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
  const state = { groups: null, modes: [], project: null, mode: null, run: null, check: null, step: 0, query: "", picker: false, error: null };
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

  // The step on screen: 0 Project, 1 Mode, 2 Apply. The picks stay when the step changes, so a click on the bar
  // goes back and forth. They go only when the sidebar closes or after Apply worked.
  const sections = [steps.project, steps.mode, steps.apply];
  // Apply opens only with a new mode: the mode that the project has now has nothing to apply.
  const reach = (n) => n === 0 || (n === 1 && Boolean(state.project)) || (n === 2 && Boolean(state.project && state.mode && state.mode !== state.project.role));
  function go(n) {
    // A run that did not work belongs to the Apply page. A new visit there starts with Apply again, and the check
    // runs again, as a file in the project can change in between.
    if (state.run && !applied()) state.run = null;
    if (n === 2) state.check = null;
    state.step = n;
    drawAll();
    focus(sections[n]);
  }
  // After Apply worked, the flow is complete, so the earlier steps start a new flow.
  function backToProject() {
    state.project = state.mode = state.run = null;
    go(0);
  }
  function backToMode() {
    state.run = null;
    go(1);
  }

  // The bar: Project, Mode, Apply, Done. A step with a pick shows the pick with a check mark. A click on a step that
  // the picks reach opens it. Done lights up once Apply worked, so the bar shows that nothing is left to do.
  function drawBar() {
    const open = applied() ? 3 : state.step;
    // A screen reader hears "Step 1 of 4, project: blog, done" and the button says what a click does.
    const item = (n, step, label, done, onclick) => {
      const current = n - 1 === open;
      const said = el("span", { className: "visually-hidden" }, label === step ? `Step ${n} of 4, ` : `Step ${n} of 4, ${step}: `);
      const state_ = el("span", { className: "visually-hidden" }, current ? ", now" : done ? ", done" : "");
      const parts = [
        el("span", { className: "journey-bar-dot", ariaHidden: "true" }, done ? icon("check") : String(n)),
        said, el("span", { className: "journey-bar-text" }, label), state_,
      ];
      const className = `journey-bar-item${done ? " done" : ""}${current ? " current" : ""}`;
      const inner = onclick && !current
        ? el("button", { type: "button", className, onclick, title: `Open the ${step.toLowerCase()} step` },
          ...parts, el("span", { className: "visually-hidden" }, `. Open the ${step.toLowerCase()} step`))
        : el("span", { className }, ...parts);
      return el("li", { ariaCurrent: current ? "step" : null }, inner);
    };
    const to = (n) => (applied() ? [backToProject, backToMode][n] : reach(n) ? () => go(n) : null);
    bar.replaceChildren(
      item(1, "Project", state.project ? state.project.name : "Project", Boolean(state.project), to(0)),
      item(2, "Mode", state.mode ?? "Mode", Boolean(state.mode), to(1)),
      item(3, "Apply", "Apply", applied(), applied() ? null : to(2)),
      item(4, "Done", "Done", applied(), null));
  }

  function choiceList(items) {
    return el("div", { className: "journey-choices", role: "group" }, ...items.map((p) => el("button", {
      type: "button", className: "journey-choice", onclick: () => pickProject(p), ariaPressed: p.dir === state.project?.dir ? "true" : null,
    }, el("span", { className: "journey-choice-text" }, el("span", { className: "journey-choice-name" }, p.name), el("span", { className: "muted small-text" }, p.dir)),
    projectTag(p))));
  }

  // The project list, under the workspace that holds each project. The search finds a project by its name, or a
  // workspace by its name, which shows all the projects in it.
  function projectList() {
    const q = state.query.trim().toLowerCase();
    const has = (text) => text.toLowerCase().includes(q);
    const groups = state.groups
      .map((g) => (!q || has(g.name) ? g : { ...g, items: g.items.filter((p) => has(p.name)) }))
      .filter((g) => g.items.length);
    if (!groups.length) return el("p", { className: "muted" }, `No project matches “${state.query.trim()}”.`);
    return el("div", { className: "journey-groups" }, ...groups.map((g) => el("div", { className: "journey-group", role: "group", ariaLabel: g.name },
      el("h4", { className: "journey-group-name" }, g.name), choiceList(g.items))));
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
      // Back on this step from the bar, Next keeps the project that is picked.
      state.project ? el("div", { className: "journey-foot sticky" }, button("Next", () => go(1), true)) : null);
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
    steps.apply.classList.toggle("bare", state.step !== 2);
    if (!p || !state.mode || state.step === 0) return show(steps.apply);
    if (!state.run && state.mode === p.role) {
      return show(steps.apply, el("p", { className: "muted" }, `${p.name} uses ${state.mode} now. Pick another mode to change it.`));
    }
    if (state.step !== 2) {
      return show(steps.apply, el("div", { className: "journey-foot sticky" }, button("Next", () => go(2), true)));
    }
    const steps_ = ["Open Pick a mode.", "Pick a project.", `Pick the mode ${state.mode}.`, "Press Next, then Apply."];
    if (!state.run) {
      // The check runs once each time the page opens. It names each file to approve, so the approval comes before
      // Apply, and a run never stops to ask.
      if (!state.check) runCheck();
      const check = state.check;
      if (check.broke) {
        return show(steps.apply, ...broke({ steps: steps_.slice(0, 3).concat("Press Next."), output: check.output, dir: p.dir, buttons: [button("Back", () => go(1)), retryButton(() => go(2), true)] }));
      }
      const named = check.files?.join(" and ");
      const applyButton = check.busy
        ? el("button", { type: "button", className: "primary", ariaDisabled: "true" }, "Checking…")
        : button(named ? "I read it. Apply" : "Apply", () => apply(Boolean(named)), true);
      return show(steps.apply, heading(3, `Apply ${state.mode} to ${p.name}`),
        pickSummary(p, state.modes.find((m) => m.name === state.mode), model),
        named
          ? el("div", { className: "journey-warn" }, el("p", { className: "warn" }, el("strong", {}, "Read first: "),
            `${named} in ${p.name}. It can come from someone else, and Apply uses it as it is.`))
          : el("p", { className: "muted" }, "Nothing changes until you press Apply. Then the button See the full diff shows each line that changed."),
        el("div", { className: "journey-foot sticky" }, button("Back", () => go(1)), applyButton));
    }
    const { result, busy } = state.run;
    if (busy) {
      return show(steps.apply, heading(3, `Apply ${state.mode} to ${p.name}`), el("p", { role: "status" }, `Running whystack mode ${state.mode}.`));
    }
    if (result.ok) {
      const changed = result.changed ?? 0;
      return show(steps.apply,
        el("h3", { className: "journey-title journey-done", tabIndex: -1 }, icon("check"), el("span", {}, `Done: ${p.name} uses ${state.mode}.`)),
        ...warnings(result.output || "").map((text) => el("div", { className: "journey-warn" },
          el("p", { className: "warn" }, el("strong", {}, "Needed: "), text))),
        el("p", {}, `Start a new agent session in ${p.name}, so the agent loads ${state.mode}.`),
        el("div", { className: "journey-foot" },
          changed
            ? el("a", { className: "button primary", href: `${projectHref(p.dir)}/changes`, onclick: () => closeInspector() }, `See the full diff (${plural(changed, "file")})`)
            : el("a", { className: "button primary", href: projectHref(p.dir), onclick: () => closeInspector() }, "Open the project"),
          button("Pick another project", backToProject)));
    }
    show(steps.apply, ...broke({ steps: steps_, output: result.output || "", dir: p.dir, buttons: [button("Back", () => go(1)), retryButton(() => go(2), true)] }));
  }

  async function runCheck() {
    const token = { busy: true };
    state.check = token;
    const p = state.project;
    let check;
    try {
      const result = await twice(() => postJson("api/use", { dir: p.dir, role: state.mode, check: true }));
      check = result.ok ? { files: approvalFiles(result.output || "") } : { broke: true, output: result.output || "" };
    } catch (error) {
      check = { broke: true, output: error.message };
    }
    // A newer check, or another step, wins.
    if (state.check !== token || state.step !== 2) return;
    state.check = check;
    drawApply();
  }

  function drawAll() {
    if (state.error) {
      // A click on Try again shows "Reading your projects."
      return body.replaceChildren(...broke({ steps: ["Open Pick a mode."], output: state.error, buttons: [retryButton(start, true)] }).filter(Boolean));
    }
    if (!state.groups) return body.replaceChildren(el("p", { className: "muted" }, "Reading your projects."));
    if (!bar.isConnected) body.replaceChildren(bar, steps.project, steps.mode, steps.apply);
    drawBar();
    drawProject();
    drawMode();
    drawApply();
  }

  // The same project again keeps its mode pick. Another project starts at the mode that it has now.
  function pickProject(p) {
    if (p.dir !== state.project?.dir) {
      state.project = p;
      state.run = null;
      state.mode = hasMode(p) && state.modes.some((m) => m.name === p.role) ? p.role : null;
    }
    go(1);
  }

  async function apply(yes) {
    const p = state.project;
    state.run = { busy: true };
    drawApply();
    let result;
    try {
      const off = offChange(p.dir);
      result = await twice(() => postJson("api/use", { dir: p.dir, role: state.mode, yes, ...(off ? { mcpOff: off } : {}) }));
    } catch (error) {
      result = { ok: false, output: error.message };
    }
    if (result.ok) {
      p.role = state.mode;
      // The project file holds the list now, so the next check reads it again.
      offPicks.delete(p.dir);
      fileChecks.delete(p.dir);
      mcpChecks.delete(p.dir);
    } else if (!yes && approvalFiles(result.output || "").length) {
      // A file changed after the check, so whystack stopped to ask. The page asks for it, as the check would.
      state.run = null;
      state.check = { files: approvalFiles(result.output || "") };
      drawAll();
      return focus(steps.apply);
    }
    state.run = { result };
    drawAll();
    focus(steps.apply);
  }

  async function load() {
    const [projects, spaces] = await twice(() => Promise.all([getJson("api/projects"), getJson("api/workspaces")]));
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
