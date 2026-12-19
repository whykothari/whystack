import { el, icon, getJson, postJson, openInspector, closeInspector } from "./dom.js";
import { approvalFiles, approvalSum, forgetPreview, previewHref, previewStamp, projectHref, workspaceAdder } from "./projects.js";
import { broke, hasMode, modeList, modeParts, pickSummary, plural, projectGroups, projectSettings, projectTag, SEARCH_FROM, settingValues, termOf, twice, warnings, worktreeTag } from "./pickparts.js";
import { AGENT_LABELS, changedFold, FILE_NOTES, keepReopen, newChecks, nextSession, reopen, useBody } from "./pickfolds.js";
import { findAll, byName } from "./search.js";

export function openPickMode(model, kept = null, keptChecks = null, preset = null) {
  const state = kept ?? { groups: null, modes: [], project: null, mode: null, preset, run: null, check: null, choice: null, configOpen: false, step: 0, query: "", picker: false, error: null };
  const ctx = keptChecks ?? newChecks();
  const body = el("div", { className: "journey" });
  const bar = el("ol", { className: "journey-bar", ariaLabel: "Steps" });
  keepReopen(() => openPickMode(model, state, ctx));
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
    state.check = state.choice = ctx.off = ctx.trust = null;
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
    const match = (p) => {
      if (byName([p], q).length) return p;
      const trees = byName(p.worktrees ?? [], q);
      return trees.length ? { ...p, worktrees: trees } : null;
    };
    const groups = state.groups
      .map((g) => (!q || byName([g], q).length ? g : { ...g, items: findAll(g.items.map(match).filter(Boolean), q, (p) => ({ name: p.name, text: (p.worktrees ?? []).map((t) => t.name).join(" ") })) }))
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
      state.mode = [state.preset, hasMode(p) ? p.role : null].find((name) => name && state.modes.some((m) => m.name === name)) ?? null;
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
