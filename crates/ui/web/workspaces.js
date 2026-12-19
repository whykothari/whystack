import { el, badge, getJson, postJson } from "./dom.js";

let workspaces = null;
let removedAt = null;
export function readWorkspaces() {
  return (workspaces ??= getJson("api/workspaces"));
}
export function forgetWorkspaces() {
  workspaces = null;
}
export function projectHref(dir) {
  return `#/projects/at/${encodeURIComponent(dir)}`;
}
export function projectModeHref(dir) {
  return `#/projects/mode/${encodeURIComponent(dir)}`;
}
function projectCard(project) {
  const mode = project.worktree ? (project.mode ? badge(project.mode) : project.picked ? badge(`${project.picked}, a copy of ${project.main}`) : badge("no mode")) : null;
  return el("a", { className: "card", href: projectHref(project.dir) },
    el("h3", {}, project.name),
    el("p", { className: "muted small-text" }, project.dir),
    el("div", { className: "badges" },
      project.worktree ? badge("worktree") : null, mode,
      ...(project.setup.length ? project.setup.map((m) => badge(m)) : [badge("no agent setup")]),
      project.git ? null : badge("no git")));
}
function projectGrid(projects) {
  if (!projects.length) return [];
  return [
    el("div", { className: "grid" }, ...projects.map(projectCard)),
    ...projects.filter((p) => p.worktrees?.length).map((p) => el("details", { className: "more" },
      el("summary", {}, `${p.worktrees.length} ${p.worktrees.length === 1 ? "worktree" : "worktrees"} of ${p.name}`),
      el("div", { className: "grid" }, ...p.worktrees.map(projectCard)))),
  ];
}
const LISTS = {
  workspace: { label: "A folder that holds projects", button: "Add workspace", placeholder: "~/workspace", add: "api/workspaces/add", remove: "api/workspaces/remove" },
  project: { label: "One project folder, with git or without", button: "Add project", placeholder: "~/notes", add: "api/workspaces/add-project", remove: "api/workspaces/remove-project" },
};
export function workspaceAdder({ picker, kind = "workspace", hint = LISTS[kind].label, onAdded }) {
  const list = LISTS[kind];
  const status = el("p", { className: "small-text", role: "status" });
  const fail = (error) => { status.className = "small-text warn"; status.textContent = error.message; };
  if (picker && kind === "workspace") {
    const ready = () => postJson("api/workspaces/ready").catch(() => {});
    ready();
    const button = el("button", { type: "button" }, "Choose folder");
    button.onclick = async () => {
      status.className = "small-text";
      status.textContent = "Pick a folder in the dialog on your Mac.";
      button.disabled = true;
      try {
        const result = await postJson("api/workspaces/choose");
        status.textContent = "";
        if (!result.cancelled) {
          workspaces = Promise.resolve(result);
          await onAdded(result);
        }
      } catch (error) {
        fail(error);
      } finally {
        button.disabled = false;
        ready();
      }
    };
    return el("div", { className: "form workspace-adder" }, el("span", { className: "muted small-text" }, hint), button, status);
  }
  const input = el("input", { type: "text", placeholder: list.placeholder, spellcheck: false, autocomplete: "off", required: true });
  const form = el("form", { className: "form workspace-adder" },
    el("label", {}, el("span", { className: "muted small-text" }, hint), input),
    el("button", { type: "submit" }, list.button),
    status);
  form.onsubmit = async (event) => {
    event.preventDefault();
    try {
      const result = await postJson(list.add, { path: input.value });
      workspaces = Promise.resolve(result);
      await onAdded(result);
    } catch (error) {
      fail(error);
    }
  };
  return form;
}
function removeButton(path, rerender, report, kind = "workspace") {
  const button = el("button", { type: "button", className: "small", ariaLabel: `Remove the ${kind} ${path} from the list` }, "Remove");
  button.onclick = async () => {
    const at = [...document.querySelectorAll(".workspace-head button")].indexOf(button);
    try {
      workspaces = Promise.resolve(await postJson(LISTS[kind].remove, { path }));
    } catch (error) {
      report(`The page could not remove ${path}: ${error.message}`);
      return;
    }
    if (document.activeElement === button) removedAt = at;
    rerender();
  };
  return button;
}
export function workspacesSection(rerender) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the workspaces."));
  const status = el("p", { role: "status" });
  const report = (text) => { status.className = "warn"; status.textContent = text; };
  readWorkspaces()
    .then((data) => {
      const list = data.workspaces;
      const added = data.added ?? [];
      const count = (n) => badge(`${n} ${n === 1 ? "project" : "projects"}`);
      holder.replaceChildren(...[
        list.length ? null : el("p", {}, "Add the folders that hold your projects, such as ~/workspace. The page then lists each project in them."),
        ...list.flatMap((w) => [
          el("div", { className: "workspace-head" },
            el("h3", {}, w.path), count(w.projects.length), w.exists ? null : badge("missing", "warning"), removeButton(w.path, rerender, report)),
          ...(w.projects.length ? projectGrid(w.projects) : [el("p", { className: "muted" }, "No folders in this workspace.")]),
        ]),
        workspaceAdder({ picker: data.picker, onAdded: rerender }),
        el("h3", {}, "Projects you added"),
        added.length ? null : el("p", { className: "muted" }, "Add one project folder that is in no workspace, with git or without."),
        ...added.flatMap((p) => [
          el("div", { className: "workspace-head" },
            el("h3", {}, p.path), p.projects.length > 1 ? count(p.projects.length) : null, p.exists ? null : badge("missing", "warning"), removeButton(p.path, rerender, report, "project")),
          ...projectGrid(p.projects),
        ]),
        workspaceAdder({ kind: "project", onAdded: rerender })].filter(Boolean));
      if (removedAt !== null) {
        const removes = holder.querySelectorAll(".workspace-head button");
        (removes[Math.min(removedAt, removes.length - 1)] ?? holder.querySelector("input"))?.focus();
        removedAt = null;
      }
    })
    .catch((error) => { holder.replaceChildren(); report(error.message); });
  return [el("h2", {}, "Workspaces"), status, holder];
}
export async function saveWorkspaces(text) {
  const failed = [];
  for (const path of text.split("\n").map((l) => l.trim()).filter(Boolean)) {
    try {
      await postJson("api/workspaces/add", { path });
    } catch (error) {
      failed.push(error.message);
    }
  }
  forgetWorkspaces();
  return failed;
}
