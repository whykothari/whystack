// Pick a mode, on one screen in the right panel: pick one local project, then its mode, then apply it. Each step shows
// when the step before it is done. The apply runs whystack mode through api/use, the same call as a project page.

import { el, getJson, postJson, pre, openInspector, closeInspector } from "./dom.js";
import { approvalFiles, forgetWorkspaces, projectHref } from "./projects.js";

// The modes in stack order: each role, then its sub-roles. A name that the stack model does not show comes last.
function modeList(model, names) {
  const known = new Set(names);
  const list = [];
  for (const role of model?.roles ?? []) {
    if (role.name === "core" || !known.has(role.name)) continue;
    list.push({ name: role.name });
    for (const sub of role.skills.filter((s) => s.kind === "sub-role" && known.has(s.name))) list.push({ name: sub.name, of: role.name });
  }
  const listed = new Set(list.map((m) => m.name));
  return [...list, ...names.filter((n) => n !== "none" && !listed.has(n)).map((name) => ({ name }))];
}

// Each project in a workspace, and each project that whystack knows, once, with its mode.
function projectList(projects, spaces) {
  const roleOf = new Map(projects.projects.filter((p) => p.exists).map((p) => [p.dir, p.role]));
  const list = new Map();
  for (const w of spaces.workspaces) {
    for (const p of w.projects) list.set(p.dir, { dir: p.dir, name: p.name, git: p.git, role: roleOf.get(p.dir) ?? null });
  }
  for (const p of projects.projects.filter((p) => p.exists && !list.has(p.dir))) list.set(p.dir, { dir: p.dir, name: p.name, git: true, role: p.role });
  return [...list.values()].sort((a, b) => a.name.localeCompare(b.name));
}

const hasMode = (project) => Boolean(project.role && project.role !== "none");

export function openPickMode(model) {
  const state = { projects: null, modes: [], project: null, mode: null, run: null };
  const body = el("div", { className: "journey" });
  const steps = { project: el("section", { className: "journey-step" }), mode: el("section", { className: "journey-step" }), apply: el("section", { className: "journey-step" }) };

  // A step heading has a number, or a check mark when the step is done. The focus goes to a heading only when its step
  // opens after a button press, so the arrow keys in a list of choices keep working.
  const heading = (n, text, done) => el("h3", { className: "journey-title", tabIndex: -1 },
    el("span", { className: `journey-mark${done ? " done" : ""}`, ariaHidden: "true" }, done ? "✓" : String(n)),
    el("span", {}, text));
  const show = (section, ...nodes) => {
    section.replaceChildren(...nodes.filter(Boolean));
    section.hidden = nodes.length === 0;
  };
  const focus = (section) => section.querySelector(".journey-title")?.focus();
  const button = (text, onclick, primary) => el("button", { type: "button", className: primary ? "primary" : "", onclick }, text);

  function drawProject() {
    if (!state.project) {
      const pick = state.projects.map((p) => el("button", {
        type: "button", className: "journey-choice", onclick: () => pickProject(p),
      }, el("span", { className: "journey-choice-text" }, el("span", { className: "journey-choice-name" }, p.name), el("span", { className: "muted small-text" }, p.dir)),
      el("span", { className: "journey-tag" }, !p.git ? "not a git repo" : hasMode(p) ? p.role : "no mode")));
      show(steps.project,
        heading(1, "Pick a project"),
        state.projects.length
          ? el("p", { className: "muted" }, "Each project has its own mode.")
          : el("p", { className: "muted" }, "No project is in your workspaces yet. Add the folder that holds your projects."),
        pick.length ? el("div", { className: "journey-choices", role: "group", ariaLabel: "Projects" }, ...pick) : null,
        addWorkspace());
      return;
    }
    show(steps.project,
      heading(1, "Project", true),
      el("div", { className: "journey-picked" },
        el("span", { className: "journey-choice-text" }, el("span", { className: "journey-choice-name" }, state.project.name), el("span", { className: "muted small-text" }, state.project.dir)),
        button("Change", () => { state.project = state.mode = state.run = null; drawAll(); focus(steps.project); })));
  }

  // The text box for a workspace path. After the add, the list shows the projects in the new workspace.
  function addWorkspace() {
    const input = el("input", { type: "text", placeholder: "~/workspace", spellcheck: false, autocomplete: "off", required: true });
    const status = el("p", { className: "small-text", role: "status" });
    const form = el("form", { className: "form journey-add" },
      el("label", {}, el("span", { className: "muted small-text" }, state.projects.length ? "Project not here? Add the folder that holds it." : "Workspace folder"), input),
      el("button", { type: "submit" }, "Add workspace"),
      status);
    form.onsubmit = async (event) => {
      event.preventDefault();
      status.className = "small-text";
      status.textContent = "Adding the workspace.";
      try {
        const before = new Set(state.projects.map((p) => p.dir));
        await postJson("api/workspaces/add", { path: input.value });
        forgetWorkspaces();
        await load();
        const added = state.projects.filter((p) => !before.has(p.dir)).length;
        drawAll();
        const now = steps.project.querySelector(".journey-add [role=status]");
        now.textContent = added ? `Added ${added} project${added === 1 ? "" : "s"}.` : "The workspace has no new project.";
        steps.project.querySelector(".journey-add input")?.focus();
      } catch (error) {
        status.className = "small-text warn";
        status.textContent = error.message;
      }
    };
    return form;
  }

  function drawMode() {
    const p = state.project;
    if (!p) return show(steps.mode);
    if (!p.git) {
      return show(steps.mode, heading(2, "Pick a mode"),
        el("p", { className: "warn" }, `${p.name} is not a git repo, so whystack mode cannot set it up. Run git init in it, then pick it again.`));
    }
    // After a good run, the step shows only the applied mode, as the project step shows only the project.
    if (state.run?.result.ok) {
      const mode = state.modes.find((m) => m.name === state.mode);
      return show(steps.mode, heading(2, "Mode", true),
        el("div", { className: "journey-picked" },
          el("span", { className: "journey-choice-text" }, el("span", { className: "journey-choice-name" }, state.mode), el("span", { className: "muted small-text" }, mode?.of ? `sub-role of ${mode.of}` : "role")),
          button("Change", () => { state.run = null; drawMode(); drawApply(); focus(steps.mode); })));
    }
    const choices = el("fieldset", { className: "journey-choices" },
      el("legend", { className: "visually-hidden" }, `Mode for ${p.name}`),
      ...state.modes.map((m) => {
        const input = el("input", { type: "radio", name: "pick-mode", value: m.name, checked: m.name === state.mode });
        input.onchange = () => { state.mode = m.name; drawApply(); };
        return el("label", { className: `journey-choice${m.of ? " sub" : ""}` }, input,
          el("span", { className: "journey-choice-text" }, el("span", { className: "journey-choice-name" }, m.name), el("span", { className: "muted small-text" }, m.of ? `sub-role of ${m.of}` : "role")),
          m.name === p.role ? el("span", { className: "journey-tag" }, "now") : null);
      }));
    show(steps.mode, heading(2, `Pick a mode for ${p.name}`),
      el("p", { className: "muted" }, "A mode is a role or a sub-role. It decides the skills and tools that agents get in this project."),
      choices);
  }

  function drawApply() {
    const p = state.project;
    if (!p || !p.git || !state.mode) return show(steps.apply);
    if (!state.run && state.mode === p.role) {
      return show(steps.apply, heading(3, "Apply"), el("p", { className: "muted" }, `${p.name} uses ${state.mode} now. Pick another mode to change it.`));
    }
    const status = el("p", { role: "status", className: "journey-status" });
    if (!state.run) {
      return show(steps.apply, heading(3, `Apply ${state.mode}`),
        el("p", {}, "whystack mode writes the pick in .whystack/config.toml, writes .claude/settings.local.json and .codex/config.toml in the project, and adds MCP servers to Claude."),
        status,
        el("div", { className: "journey-foot" }, button(`Apply ${state.mode}`, () => apply(false, status), true)));
    }
    const { result, files, asks } = state.run;
    if (result.ok) {
      return show(steps.apply, heading(3, "Applied", true),
        el("p", { className: "journey-done" }, `Done: ${p.name} uses ${state.mode}.`),
        el("p", {}, "Start a new agent session in the project, so the agent loads the mode."),
        el("details", {}, el("summary", {}, "What whystack did"), pre(result.output || "(no output)")),
        el("div", { className: "journey-foot" },
          el("a", { className: "button", href: projectHref(p.dir), onclick: () => closeInspector() }, "Open the project"),
          button("Pick another project", () => { state.project = state.mode = state.run = null; drawAll(); focus(steps.project); }, true)));
    }
    const named = files.join(" and ") || "the files that whystack names below";
    show(steps.apply, heading(3, `Apply ${state.mode}`),
      el("p", { className: "warn" }, asks ? `The project has ${named}, so it can come from someone else. Read it in the project first.` : "whystack mode failed."),
      pre(result.output || "(no output)"),
      status,
      asks ? el("div", { className: "journey-foot" }, button(`I read ${named}. Apply it`, () => apply(true, status), true)) : null);
  }

  function drawAll() {
    if (state.error) return body.replaceChildren(el("p", { className: "warn" }, `Cannot read the projects: ${state.error}`));
    if (!state.projects) return body.replaceChildren(el("p", { className: "muted" }, "Reading your projects."));
    if (!steps.project.isConnected) body.replaceChildren(steps.project, steps.mode, steps.apply);
    drawProject();
    drawMode();
    drawApply();
  }

  function pickProject(p) {
    state.project = p;
    state.mode = null;
    state.run = null;
    drawAll();
    focus(steps.mode);
  }

  async function apply(yes, status) {
    status.textContent = `Running whystack mode ${state.mode}.`;
    try {
      const result = await postJson("api/use", { dir: state.project.dir, role: state.mode, yes });
      // whystack stops when the project has a file that can come from someone else, and names each one.
      const output = result.output || "";
      const files = approvalFiles(output);
      const asks = !result.ok && !yes && (files.length > 0 || /--yes/.test(output));
      if (result.ok) state.project.role = state.mode;
      state.run = { result, files, asks };
      drawMode();
      drawApply();
      focus(steps.apply);
    } catch (error) {
      status.textContent = error.message;
    }
  }

  async function load() {
    const [projects, spaces] = await Promise.all([getJson("api/projects"), getJson("api/workspaces")]);
    state.projects = projectList(projects, spaces);
    state.modes = modeList(model, projects.roles);
  }

  openInspector("Pick a mode", body);
  drawAll();
  load()
    .catch((error) => (state.error = error.message))
    .finally(() => body.isConnected && drawAll());
}
