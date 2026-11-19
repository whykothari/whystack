// The dev view: problems at the shown branch, a file view with marks, the diff of two branches, and the load preview.

import { el, icon, badge, getJson, openInspector } from "./dom.js";
import { buildModel, skillLoad } from "./model.js";

const marksKey = "whystack-ui.marks";

export const dev = {
  diff: false,
  before: null,
  changes: null,
  beforeModel: null,
  diffError: null,
  diffKey: null,
  problems: null,
  problemsRef: null,
  problemsError: null,
  marks: readMarks(),
  // A click in the problem list opens a file. The list stays open, so the next problem is one click away.
  keepInspector: false,
  focusLine: 0,
};

function readMarks() {
  try {
    return localStorage.getItem(marksKey) !== "off";
  } catch {
    return true;
  }
}

function setMarks(on) {
  dev.marks = on;
  document.body.classList.toggle("marks-off", !on);
  try {
    localStorage.setItem(marksKey, on ? "on" : "off");
  } catch {
    // Storage can be off, as in a private window. The marks then show again after a reload.
  }
}

const STATUS = { A: ["new", "accent"], D: ["removed", "muted"], M: ["changed", "warning"] };

export function changeBadge(status) {
  if (!status) return null;
  const [text, tone] = STATUS[status] ?? STATUS.M;
  return badge(text, tone);
}

// The change of a folder: new when the before branch has none of it, changed when a file in it changed.
export function folderChange(prefix) {
  if (!dev.diff || !dev.changes) return null;
  let any = false;
  let allNew = true;
  let allRemoved = true;
  for (const [path, status] of dev.changes) {
    if (!path.startsWith(prefix)) continue;
    any = true;
    allNew &&= status === "A";
    allRemoved &&= status === "D";
  }
  if (!any) return null;
  return allNew ? "A" : allRemoved ? "D" : "M";
}

export function fileChange(path) {
  return dev.diff && dev.changes ? dev.changes.get(path) ?? null : null;
}

// --- Problems -------------------------------------------------------------

const problemsItem = () => document.getElementById("problems");

function setProblemsStatus(text, tone = "") {
  const item = problemsItem();
  item.className = `status-item end ${tone}`.trim();
  item.replaceChildren(icon(tone === "warning" ? "warn" : tone === "busy" ? "sync" : "check"), text);
}

export async function loadProblems(reference, onDone) {
  dev.problemsRef = reference;
  dev.problems = null;
  dev.problemsError = null;
  setProblemsStatus("Linting", "busy");
  try {
    const { problems } = await getJson(`api/lint?ref=${encodeURIComponent(reference)}`);
    if (dev.problemsRef !== reference) return;
    dev.problems = problems;
    const n = problems.length;
    setProblemsStatus(n === 0 ? "No problems" : n === 1 ? "1 problem" : `${n} problems`, n ? "warning" : "");
  } catch (error) {
    if (dev.problemsRef !== reference) return;
    dev.problemsError = error.message;
    setProblemsStatus("Lint did not run", "warning");
  }
  onDone();
}

function openFile(path, line) {
  dev.keepInspector = true;
  dev.focusLine = line;
  const target = `#/file/${path}`;
  if (location.hash === target) window.dispatchEvent(new HashChangeEvent("hashchange"));
  else location.hash = target;
}

export function showProblems(onAgain) {
  const title = "Problems";
  if (dev.problemsError) return openInspector(title, el("p", { className: "warn" }, `Lint did not run: ${dev.problemsError}`));
  if (!dev.problems) return openInspector(title, el("p", { className: "muted" }, "Linting the files."));
  const toggle = el("button", { type: "button" }, dev.marks ? "Hide marks" : "Show marks");
  toggle.onclick = () => {
    setMarks(!dev.marks);
    toggle.textContent = dev.marks ? "Hide marks" : "Show marks";
  };
  const groups = new Map();
  for (const problem of dev.problems) {
    const key = problem.path || "";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(problem);
  }
  const list = [...groups].map(([path, problems]) =>
    el("section", { className: "problem-file" },
      path && !path.startsWith("~")
        ? el("button", { type: "button", className: "file-link", onclick: () => openFile(path, problems[0].line) }, icon("file"), path)
        : el("h4", {}, path || "General"),
      el("ul", { className: "problems" }, ...problems.map((p) => {
        const text = el("span", {}, p.message);
        const where = p.line ? `Line ${p.line}` : p.source === "check" ? "whystack check" : "";
        const item = el("li", {}, el("code", {}, where), text);
        if (path && p.line) {
          item.classList.add("clickable");
          item.onclick = () => openFile(path, p.line);
        }
        return item;
      }))));
  const again = el("button", { type: "button" }, icon("sync"), "Lint again");
  again.onclick = onAgain;
  openInspector(
    title,
    el("div", { className: "button-row" }, toggle, again),
    el("p", { className: "muted small-text gap" }, `Branch: ${dev.problemsRef === "worktree" ? "working tree" : dev.problemsRef}. JSON, TOML, YAML, and skill rules${dev.problemsRef === "worktree" ? ", plus whystack check" : ""}.`),
    ...(dev.problems.length ? list : [el("p", {}, "No problems in this branch.")]),
  );
}

// --- File view ----------------------------------------------------------

const fileCache = new Map();

export function fileArea(path, reference) {
  const holder = el("div", {}, el("h1", {}, path.split("/").pop()), el("p", { className: "muted" }, "Reading the file."));
  const key = `${reference}\n${path}`;
  const show = (file) => holder.replaceChildren(...fileNodes(path, reference, file).filter(Boolean));
  if (fileCache.has(key)) show(fileCache.get(key));
  else {
    getJson(`api/file?ref=${encodeURIComponent(reference)}&path=${encodeURIComponent(path)}`)
      .then((file) => {
        fileCache.set(key, file);
        show(file);
      })
      .catch((error) => holder.replaceChildren(el("h1", {}, path.split("/").pop()), el("p", { className: "warn" }, error.message)));
  }
  return [holder];
}

export function forgetFiles() {
  fileCache.clear();
}

function fileNodes(path, reference, file) {
  const head = [
    el("h1", {}, path.split("/").pop()),
    el("p", { className: "muted" }, `${path} at ${reference === "worktree" ? "the working tree" : reference}`),
  ];
  if (file.text === null) return [...head, el("p", { className: "warn" }, "This file is binary or larger than 256 KB, so the page does not show it.")];
  const marks = new Map();
  if (dev.problemsRef === reference) {
    for (const p of dev.problems ?? []) {
      if (p.path !== path || !p.line) continue;
      if (!marks.has(p.line)) marks.set(p.line, []);
      marks.get(p.line).push(p.message);
    }
  }
  const lines = file.text.split("\n");
  if (lines.at(-1) === "") lines.pop();
  const rows = lines.flatMap((text, i) => {
    const n = i + 1;
    const marked = marks.get(n);
    const row = el("div", { className: marked ? "code-line marked" : "code-line", id: `L${n}` }, el("span", { className: "ln" }, String(n)), el("span", {}, text || " "));
    return marked ? [row, ...marked.map((m) => el("div", { className: "code-note" }, icon("warn"), m))] : [row];
  });
  const code = el("div", { className: "code" }, ...rows);
  const line = dev.focusLine;
  dev.focusLine = 0;
  if (line) requestAnimationFrame(() => document.getElementById(`L${line}`)?.scrollIntoView({ block: "center" }));
  return [
    ...head,
    marks.size ? el("p", { className: "meta" }, `${marks.size} marked ${marks.size === 1 ? "line" : "lines"}. Hide marks in the problem list.`) : null,
    code,
  ];
}

// --- Diff of two branches -------------------------------------------------

export async function loadDiff(after, onDone) {
  const before = dev.before;
  dev.diffKey = `${before}\n${after}`;
  dev.changes = null;
  dev.beforeModel = null;
  dev.diffError = null;
  try {
    const [diff, files] = await Promise.all([
      getJson(`api/diff?from=${encodeURIComponent(before)}&to=${encodeURIComponent(after)}`),
      getJson(`api/files?ref=${encodeURIComponent(before)}`),
    ]);
    if (dev.diffKey !== `${before}\n${after}`) return;
    dev.changes = new Map(diff.files.map((f) => [f.path, f.status]));
    dev.beforeModel = buildModel(files.files);
  } catch (error) {
    dev.diffError = error.message;
  }
  onDone();
}

const refName = (reference) => (reference === "worktree" ? "Working tree" : reference);

export function changesArea(after) {
  const head = [el("h1", {}, "Changes"), el("p", { className: "muted" }, `${refName(dev.before)} to ${refName(after)}. Pick the two branches in the status bar.`)];
  if (dev.diffError) return [...head, el("p", { className: "warn" }, dev.diffError)];
  if (!dev.changes) return [...head, el("p", { className: "muted" }, "Comparing the branches.")];
  if (!dev.changes.size) return [...head, el("p", {}, "The two branches have the same files.")];
  const groups = new Map();
  for (const [path, status] of dev.changes) {
    const top = path.includes("/") ? path.split("/")[0] : "(repo root)";
    if (!groups.has(top)) groups.set(top, []);
    groups.get(top).push([path, status]);
  }
  return [
    ...head,
    el("p", { className: "meta" }, `${dev.changes.size} ${dev.changes.size === 1 ? "file" : "files"} changed`),
    ...[...groups].flatMap(([top, files]) => [
      el("h2", { className: "path-head" }, top),
      el("div", { className: "rows" }, ...files.map(([path, status]) =>
        el("a", { className: "row", href: `#/diff/${path}` }, el("span", {}, path), changeBadge(status)))),
    ]),
  ];
}

const diffCache = new Map();

export function forgetDiffs() {
  diffCache.clear();
}

export function diffPage(path, after) {
  const holder = el("div", {}, el("h1", {}, path.split("/").pop()), el("p", { className: "muted" }, "Reading the diff."));
  const key = `${dev.before}\n${after}\n${path}`;
  const show = (result) => holder.replaceChildren(...diffNodes(path, after, result).filter(Boolean));
  if (diffCache.has(key)) show(diffCache.get(key));
  else {
    getJson(`api/diff?from=${encodeURIComponent(dev.before)}&to=${encodeURIComponent(after)}&path=${encodeURIComponent(path)}`)
      .then((result) => {
        diffCache.set(key, result);
        show(result);
      })
      .catch((error) => holder.replaceChildren(el("h1", {}, path.split("/").pop()), el("p", { className: "warn" }, error.message)));
  }
  return [holder];
}

function diffNodes(path, after, result) {
  const lines = result.diff.split("\n");
  // The header lines before the first hunk name the files and modes, which the title already shows.
  const start = lines.findIndex((line) => line.startsWith("@@"));
  const body = start < 0 ? [] : lines.slice(start);
  if (body.at(-1) === "") body.pop();
  const rows = body.map((line) => {
    const kind = line.startsWith("@@") ? "hunk" : line.startsWith("+") ? "add" : line.startsWith("-") ? "del" : line.startsWith("\\") ? "hunk" : "";
    return el("div", { className: `code-line ${kind}`.trim() }, el("span", { className: "ln" }, kind === "add" ? "+" : kind === "del" ? "-" : ""), el("span", {}, line.slice(kind === "hunk" ? 0 : 1) || " "));
  });
  return [
    el("h1", {}, path.split("/").pop()),
    el("p", { className: "muted" }, `${path}: ${refName(dev.before)} to ${refName(after)}`),
    el("div", { className: "badges" }, changeBadge(result.status)),
    rows.length ? el("div", { className: "code" }, ...rows) : el("p", {}, "Only the file mode changed, or the file is binary."),
  ];
}

// --- Load preview ---------------------------------------------------------

const LOADS = [
  ["auto", "Load by themselves", "The agent reads the description and loads the skill when a task fits."],
  ["call", "Load on call", "Only /name, $name, or a role skill loads it."],
  ["mixed", "Claude and Codex differ", "whystack check flags these."],
];

function loadChange(skill, before) {
  if (!dev.diff || !before) return null;
  const was = before.skills.find((s) => s.name === skill.name);
  if (!was) return badge("new", "accent");
  const load = skillLoad(was);
  if (load === skillLoad(skill)) return null;
  return badge(load === "auto" ? "was auto" : load === "call" ? "was on call" : "was mixed", "warning");
}

export function loadArea(model, onSkill) {
  const head = [el("h1", {}, "Load preview"), el("p", { className: "muted" }, "Which skills load by themselves and which load on call, per role and per tool. Every role also gets core.")];
  if (!model) return [...head, el("p", { className: "muted" }, "Reading the repo.")];
  return [
    ...head,
    ...[...model.roles.map((role) => ["roles", role]), ...model.tools.map((tool) => ["tools", tool])].flatMap(([group, role]) => {
      const before = dev.beforeModel?.[group]?.find((r) => r.name === role.name) ?? null;
      const subRoles = role.skills.filter((s) => s.kind === "sub-role").map((s) => s.name);
      const removed = dev.diff && before ? before.skills.filter((s) => !role.skills.some((n) => n.name === s.name)) : [];
      return [
        el("h2", {}, group === "tools" ? `${role.name} (tool)` : role.name),
        subRoles.length ? el("p", { className: "meta" }, `Sub-roles: ${subRoles.join(", ")}. whystack use <sub-role> sets their config; the skills stay the same.`) : null,
        el("div", { className: "load-cols" }, ...LOADS.map(([load, title, line]) => {
          const skills = role.skills.filter((s) => skillLoad(s) === load);
          if (!skills.length && load === "mixed") return null;
          return el("section", { className: "card panel" },
            el("h3", {}, `${title} (${skills.length})`),
            el("p", { className: "muted small-text" }, line),
            el("div", { className: "chips" }, ...skills.map((skill) =>
              el("button", { type: "button", className: "chip", onclick: () => onSkill(skill) }, skill.name, badge(skill.kind), loadChange(skill, before)))));
        })),
        removed.length ? el("p", { className: "meta" }, `Removed since ${refName(dev.before)}: ${removed.map((s) => s.name).join(", ")}`) : null,
      ];
    }),
  ];
}
