import { el, icon, getJson, postJson, openInspector, closeInspector } from "./dom.js";
import { approvalFiles, approvalSum, forgetPreview, previewHref, previewStamp, projectHref, workspaceAdder } from "./projects.js";
import { barItem, broke, configFold, hasMode, modeList, pickSummary, plural, projectGroups, projectSettings, projectTag, SEARCH_FROM, twice, warnings, worktreeTag } from "./pickparts.js";
import { changedFold, keepReopen, newChecks, nextSession, reopen, useBody } from "./pickfolds.js";
import { anyDuplicates, duplicatesStep, readDuplicates } from "./pickduplicates.js";
import { findAll, byName } from "./search.js";
import { readPlugins } from "./toolswitch.js";

export function openPickMode(model, kept = null, keptChecks = null, preset = null, page = null) {
  const state = kept ?? { groups: null, modes: [], project: null, mode: null, preset, run: null, check: null, choice: null, configOpen: false, step: 0, query: "", picker: false, error: null };
  const ctx = keptChecks ?? newChecks();
  const body = el("div", { className: "journey" });
  const bar = el("ol", { className: page ? "journey-trail" : "journey-bar", ariaLabel: "Steps" });
  keepReopen(() => (page ? page.reopen(state, ctx) : openPickMode(model, state, ctx)));
  const steps = { project: el("section", { className: "journey-step" }), mode: el("section", { className: "journey-step" }), settings: el("section", { className: "journey-step" }), dupes: el("section", { className: "journey-step" }), apply: el("section", { className: "journey-step" }) };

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

  const DUPES = 3;
  const APPLY = 4;
  const sections = [steps.project, steps.mode, steps.settings, steps.dupes, steps.apply];
  const checked = () => Boolean(state.check && !state.check.busy && !state.check.broke);
  const hasSettings = () => checked() && (state.check.settings.length > 0 || state.check.codex.length > 0);
  const newMode = () => Boolean(state.project && state.mode && (page || state.mode !== state.project.role));
  const reach = (n) => n === 0 || (n === 1 && Boolean(state.project))
    || (n === 2 && newMode() && hasSettings())
    || (n >= DUPES && newMode() && checked() && Boolean(state.dupes) && (n === APPLY || anyDuplicates(state.dupes)));
  function go(n) {
    if (state.run && !applied()) state.run = null;
    state.step = n;
    drawAll();
    focus(sections[n]);
  }
  const leave = () => (page ? page.close() : go(1));
  function forget() {
    state.check = state.choice = state.dupes = ctx.dupes = ctx.off = ctx.trust = null;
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
    if (hasSettings()) return go(2);
    if (check.broke) return go(APPLY);
    await findDuplicates();
  }
  const bodyOf = () => useBody(ctx, state.project.dir, state.mode, state.choice, state.check);
  async function findDuplicates() {
    const { check } = state;
    state.dupes = ctx.dupes = null;
    try {
      const [report, { agents }] = await twice(() => Promise.all([readDuplicates(bodyOf()), readPlugins(state.project.dir, true)]));
      if (state.check !== check) return;
      state.dupes = report;
      ctx.dupes = report.choices;
      if (agents.codex?.trusted) ctx.trust = true;
      go(anyDuplicates(report) ? DUPES : APPLY);
    } catch (error) {
      state.check = { broke: true, output: error.message };
      go(APPLY);
    }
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

  function drawTrail() {
    const line = (text, back) => el("li", {}, icon("check"), el("span", {}, text), back && !running() && !applied() ? el("button", { type: "button", className: "small quiet", onclick: back }, "Change") : null);
    const from = state.run?.result ? state.run.from : hasMode(state.project ?? {}) ? state.project.role : null;
    bar.replaceChildren(...(state.mode ? [line(from && from !== state.mode ? `${from} to ${state.mode}` : state.mode)] : []),
      ...(state.choice && state.step >= DUPES ? [line(state.choice === "keep" ? "Keep the existing config too" : "Mode config only", () => go(2))] : []),
      ...(state.step === APPLY && state.dupes && anyDuplicates(state.dupes) ? [line("Duplicates checked", () => go(DUPES))] : []));
  }

  function drawBar() {
    if (page) return drawTrail();
    const open = applied() ? 4 : Math.min(state.step === 2 ? 3 : state.step, 3);
    const applyAt = hasSettings() && !state.choice ? 2 : APPLY;
    const list = [
      { at: 0, step: "Project", label: state.project?.name, to: applied() ? backToProject : null },
      { at: 1, step: "Mode", label: state.mode, to: applied() ? backToMode : null },
      { at: 3, go: applyAt, step: "Apply", done: applied(), half: (state.step === 2 || state.step === DUPES) && !applied() },
      { at: 4, step: "Done", done: applied() },
    ];
    bar.replaceChildren(...list.map((s, i) => {
      const target = s.go ?? s.at;
      const onclick = s.at === 4 || running() || (page && s.at === 0) ? null : applied() ? s.to ?? null : reach(target) ? () => go(target) : null;
      return barItem(s, i + 1, { done: s.done ?? Boolean(s.label), label: s.label ?? s.step, current: s.at === open, onclick });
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
    if (page || !p || state.step !== 1 || applied()) return show(steps.mode);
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
    const option = (text, line, onclick, primary) => el("button", { type: "button", className: primary ? "primary" : "", onclick },
      el("span", {}, text), line ? el("span", { className: "small-text" }, line) : null);
    const pickChoice = (choice) => () => {
      if (state.choice === choice && state.dupes) return go(anyDuplicates(state.dupes) ? DUPES : APPLY);
      ctx.off = null;
      state.choice = choice;
      return findDuplicates();
    };
    show(steps.settings, heading(3, "Unknown config already exists"),
      el("p", { className: "muted" }, ".whystack/config.toml"),
      configFold(state, model, hasMode(p) ? state.modes.find((m) => m.name === p.role) : null),
      el("div", { className: "journey-options" },
        option("Cancel", "Change nothing.", leave),
        option("Merge", "Mode config + existing config.", pickChoice("keep"), true),
        option("Override", "Mode config only.", pickChoice("only"))));
  }

  function drawDupes() {
    if (state.step !== DUPES || applied()) return show(steps.dupes);
    show(steps.dupes, heading(3, "These come two times"),
      duplicatesStep({
        report: state.dupes, choices: ctx.dupes, tab: state.dupeTab ?? "plugins", model, bodyOf,
        onTab: (tab) => (state.dupeTab = tab), onReport: (report) => (state.dupes = report),
      }),
      el("div", { className: "journey-foot sticky" }, button(hasSettings() || !page ? "Back" : "Cancel", hasSettings() ? () => go(2) : leave), button("Next", () => go(APPLY), true)));
  }

  function drawApply() {
    const p = state.project;
    steps.apply.classList.toggle("bare", state.step !== APPLY);
    if (!p || !state.mode || [0, 2, DUPES].includes(state.step)) return show(steps.apply);
    if (!page && !state.run && state.mode === p.role) {
      return show(steps.apply, el("p", { className: "muted" }, `${p.name} uses ${state.mode} now. Pick another mode to change it.`));
    }
    const steps_ = ["Open Pick a mode.", "Pick a project.", `Pick the mode ${state.mode}.`, "Press Next."];
    if (state.step === 1) {
      return show(steps.apply, page ? el("p", { className: "muted", role: "status" }, "Checking what changes.") : el("div", { className: "journey-foot sticky" }, button("Back", () => go(0)), state.check?.busy
        ? el("button", { type: "button", className: "primary", ariaDisabled: "true" }, "Checking…")
        : button("Next", next, true)));
    }
    if (state.check?.broke) {
      return show(steps.apply, ...broke({ steps: steps_, output: state.check.output, buttons: [button(page ? "Cancel" : "Back", leave), retryButton(next, true)] }));
    }
    const asked = state.dupes && anyDuplicates(state.dupes) ? DUPES : hasSettings() ? 2 : null;
    const back = page || !asked ? leave : () => go(asked);
    if (!state.run) {
      return show(steps.apply, heading(3, `Apply ${state.mode} mode to ${p.name} project`),
        pickSummary(ctx, p, state.modes.find((m) => m.name === state.mode), model, {
          fromMode: hasMode(p) ? state.modes.find((m) => m.name === p.role) : null,
          ...(hasSettings() ? { choice: state.choice, settings: state.check.settings, oldMode: hasMode(p) ? state.modes.find((m) => m.name === p.role) : null } : {}),
          body: bodyOf,
        }),
        el("p", { className: "journey-note muted small-text" }, el("strong", {}, "Note: "),
          "Nothing changes until you press Apply. Full diff shows each line that Apply will change. After Full diff, Apply stops if that change is no longer the same."),
        el("div", { className: "journey-foot sticky" }, button(page ? "Cancel" : "Back", back), button("Apply", apply, true)));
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
        changed ? changedFold(p.dir, changed, el("a", { className: "journey-full-diff", href: `${projectHref(p.dir)}/files`, onclick: () => closeInspector() }, "Full diff")) : null,
        el("div", { className: "journey-foot" },
          changed || page ? null : el("a", { className: "button primary", href: projectHref(p.dir), onclick: () => closeInspector() }, "Open the project"),
          page ? button("Done", page.close, true) : button("Pick another project", backToProject)));
    }
    if (result.stale) {
      const full = el("a", { className: "button primary", href: previewHref(p.dir), onclick: () => {
        state.run = null;
        previewHref(p.dir, bodyOf(), reopen);
      } }, "Full diff");
      return show(steps.apply,
        el("h3", { className: "journey-title", tabIndex: -1 }, "The files changed after the preview"),
        el("p", {}, "Apply stopped and changed nothing. A project file, a home file, or the stack changed after Full diff, so Apply would now make a different change. Open Full diff again to see the new change, then press Apply."),
        el("div", { className: "journey-foot sticky" }, button("Back", back), full));
    }
    show(steps.apply, ...broke({ steps: [...steps_.slice(0, 3), "Press Next, then Apply."], output: result.output || "", buttons: [button("Back", back), retryButton(() => go(APPLY), true)] }));
  }

  function drawAll() {
    if (state.error) {
      return body.replaceChildren(...broke({ steps: ["Open Pick a mode."], output: state.error, buttons: [retryButton(start, true)] }).filter(Boolean));
    }
    if (!state.groups) return body.replaceChildren(el("p", { className: "muted" }, page ? "Reading the modes." : "Reading your projects."));
    if (!bar.isConnected) body.replaceChildren(bar, steps.project, steps.mode, steps.settings, steps.dupes, steps.apply);
    drawBar();
    drawProject();
    drawMode();
    drawSettings();
    drawDupes();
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
    const body = bodyOf();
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
      page?.applied(p.role);
      ctx.off = null;
      for (const seen of [ctx.files, ctx.mcp]) seen.delete(p.dir);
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
    load().then(() => {
      if (!page || state.project) return null;
      pickProject(page.project);
      state.mode = page.mode;
      return next();
    })
      .catch((error) => (state.error = error.message))
      .finally(() => body.isConnected && drawAll());
  }

  if (page) page.holder.replaceChildren(body);
  else openInspector("Pick a mode", body);
  start();
}
