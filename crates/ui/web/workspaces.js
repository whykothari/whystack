import { el, badge, getJson, postJson, openInspector, closeInspector } from "./dom.js";

let workspaces = null;
let removedAt = null;
export function readWorkspaces() {
  return (workspaces ??= getJson("api/workspaces"));
}
export function forgetWorkspaces() {
  workspaces = null;
}
export function projectHref(dir) {
  return `#/projects/${encodeURIComponent(dir)}`;
}
export function projectModeHref(dir) {
  return `${projectHref(dir)}/setup`;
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
    if (kind === "workspace" && document.activeElement === button) removedAt = at;
    rerender();
  };
  return button;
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

const MARKS = { "agents-md": "AGENTS.md", vscode: "VS Code", opencode: "OpenCode", "grok-bot": "Grok Bot", copilot: "Copilot" };
function projectCard(project) {
  const marks = project.marks.map((id) => badge(MARKS[id] ?? id[0].toUpperCase() + id.slice(1), "on"));
  return el("a", { className: "card", href: projectHref(project.dir) },
    el("h3", { className: "card-title" }, project.name, project.differs ? badge("setup differs", "warning") : null),
    el("p", { className: "muted small-text" }, project.dir),
    el("div", { className: "badges" }, ...(marks.length ? marks : [badge("none")])));
}

export function workspacesSection(rerender) {
  const search = el("input", { type: "search", className: "search", placeholder: "Find a project", ariaLabel: "Find a project" });
  const status = el("p", { className: "warn", role: "status" });
  const report = (message) => { status.textContent = message; };
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the workspaces."));
  const actions = el("div", { className: "button-row" }, search);
  getJson("api/projects/grid").then(({ workspaces, other, picker }) => {
    const adder = (kind) => workspaceAdder({ picker, kind, onAdded: () => {
      closeInspector();
      rerender();
    } });
    const openAdder = (kind) => {
      if (kind === "workspace") return openInspector(LISTS.workspace.button, adder(kind));
      const added = el("div");
      const error = el("p", { className: "warn", role: "status" });
      openInspector(kind ? LISTS.project.button : "Add workspace or project",
        kind ? null : adder("workspace"), adder("project"), added, error);
      readWorkspaces().then((data) => {
        if (!data.added?.length) return;
        added.append(el("h3", {}, "Projects you added"), ...data.added.map(({ path }) =>
          el("div", { className: "workspace-head" }, el("h3", {}, path),
            removeButton(path, rerender, (message) => { error.textContent = message; }, "project"))));
      }).catch((cause) => { error.textContent = cause.message; });
    };
    for (const kind of ["workspace", "project"]) {
      const title = LISTS[kind].button;
      actions.append(el("button", { type: "button", className: "quiet", onclick: () => openAdder(kind) }, "+ " + title));
    }
    const draw = () => {
      const query = search.value.trim().toLowerCase();
      const groups = [];
      if (!workspaces.length && !query) groups.push(el("p", {}, "Add the folders that hold your projects, such as ~/workspace. The page then lists each project in them."));
      for (const group of [...workspaces, { projects: other }]) {
        const rows = group.projects.filter((p) => [p.name, p.dir].some((text) => text.toLowerCase().includes(query)));
        if (!rows.length && (query || !group.path)) continue;
        const grid = el("div", { className: "grid" }, ...rows.map(projectCard));
        if (group.path) {
          const add = el("button", { type: "button", className: "card muted",
            onclick: () => openAdder() }, "+ Add workspace or project");
          Object.assign(add.style, { borderStyle: "dashed", display: "grid", placeItems: "center" });
          grid.append(add);
        }
        groups.push(el("div", { className: "workspace-head" },
          el("h3", {}, group.path ?? "Other projects"), badge(String(rows.length)),
          group.exists === false ? badge("missing", "warning") : null,
          group.path ? removeButton(group.path, rerender, report) : null), grid);
      }
      if (!other.length && !query) groups.push(el("h3", {}, "Other projects"),
        el("p", { className: "muted" }, "Add one project folder that is in no workspace, with git or without."));
      holder.replaceChildren(...(groups.length ? groups : [el("p", { className: "muted" }, "No projects match your search.")]));
    };
    search.oninput = draw;
    draw();
    if (removedAt !== null && holder.isConnected) {
      const removes = holder.querySelectorAll(".workspace-head button");
      (removes[Math.min(removedAt, removes.length - 1)] ?? search).focus();
      removedAt = null;
    }
  }).catch((error) => { holder.replaceChildren(); report(error.message); });
  return [el("div", { className: "skill-head" }, el("h1", {}, "Projects"), actions), status, holder];
}
