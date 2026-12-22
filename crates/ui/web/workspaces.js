import { el, icon, badge, getJson, postJson, toast } from "./dom.js";
import { askModal } from "./edit.js";
import { projectList, readFacts } from "./projectlist.js";

let workspaces = null;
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
export function workspaceAdder({ picker, hint, onAdded }) {
  const status = el("p", { className: "small-text", role: "status" });
  const fail = (error) => { status.className = "small-text warn"; status.textContent = error.message; };
  if (picker) {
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
  const input = el("input", { type: "text", placeholder: "~/workspace", spellcheck: false, autocomplete: "off", required: true });
  const form = el("form", { className: "form workspace-adder" },
    el("label", {}, el("span", { className: "muted small-text" }, hint), input),
    el("button", { type: "submit" }, "Add workspace"),
    status);
  form.onsubmit = async (event) => {
    event.preventDefault();
    try {
      const result = await postJson("api/workspaces/add", { path: input.value });
      workspaces = Promise.resolve(result);
      await onAdded(result);
    } catch (error) {
      fail(error);
    }
  };
  return form;
}
async function foldersModal(folders, onRemoved) {
  const status = el("p", { className: "warn", role: "status" });
  const list = el("ul", { className: "ask-list" });
  const remove = async (folder) => {
    const sure = await askModal(`Remove ${folder.path}?`, [el("p", {}, "It goes away from this page. The folder and its files stay on your computer.")],
      [{ label: "Keep it", value: false }, { label: "Remove", value: true, tone: "danger" }]);
    if (!sure) return;
    try {
      workspaces = Promise.resolve(await postJson(folder.url, { path: folder.path }));
    } catch (error) {
      status.textContent = `The page could not remove ${folder.path}: ${error.message}`;
      return;
    }
    status.textContent = "";
    folders.splice(folders.indexOf(folder), 1);
    fill();
    toast(`Removed ${folder.path} from this page.`);
    onRemoved();
  };
  const fill = () => list.replaceChildren(...(folders.length ? folders.map((folder) => el("li", {},
    el("span", {}, el("strong", {}, folder.path), " ", folder.exists ? null : badge("missing", "warning"),
      el("span", { className: "muted" }, folder.about)),
    el("button", { type: "button", className: "icon-button danger-icon", ariaLabel: `Remove ${folder.path}`, title: "Remove from this page", onclick: () => remove(folder) }, icon("trash"))))
    : [el("li", { className: "muted" }, "No folders on this page.")]));
  fill();
  await askModal("Folders on this page", [list, status], [{ label: "Done", value: null }]);
}
function folderButton(picker, report, onAdded) {
  const button = el("button", { type: "button" }, "+ Add folder");
  const ready = () => picker && postJson("api/workspaces/ready").catch(() => {});
  const ask = async () => {
    if (picker) {
      report("Pick a folder in the dialog on your Mac.", "muted");
      return postJson("api/folders/choose");
    }
    const input = el("input", { type: "text", placeholder: "~/workspace", spellcheck: false, autocomplete: "off", ariaLabel: "Folder path" });
    const go = await askModal("Add a folder", [el("p", {}, "Type the path of a project, or of a folder that holds projects."), input],
      [{ label: "Cancel", value: false }, { label: "Add", value: true, tone: "primary" }]);
    return go && input.value.trim() ? postJson("api/folders/add", { path: input.value }) : { cancelled: true };
  };
  ready();
  button.onclick = async () => {
    button.disabled = true;
    try {
      const found = await ask();
      report("");
      if (found.cancelled) return;
      toast(found.known ? `${found.path} is already on this page.`
        : found.workspace ? `Added ${found.path} with ${found.projects} ${found.projects === 1 ? "project" : "projects"}.` : `Added the project ${found.path}.`);
      if (!found.known) onAdded();
    } catch (error) {
      report(error.message);
    } finally {
      button.disabled = false;
      ready();
    }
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

export function workspacesSection(rerender) {
  const search = el("input", { type: "search", className: "search", placeholder: "Find a project", ariaLabel: "Find a project" });
  const status = el("p", { className: "warn", role: "status" });
  const report = (message, tone = "warn") => {
    status.className = tone;
    status.textContent = message;
  };
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the projects."));
  const actions = el("div", { className: "button-row projects-find" }, search);
  getJson("api/projects/grid").then(({ workspaces, other, picker }) => {
    const redraw = () => {
      forgetWorkspaces();
      if (holder.isConnected) rerender();
    };
    const folders = [
      ...workspaces.map((w) => ({ path: w.path, exists: w.exists, about: `${w.projects.length} ${w.projects.length === 1 ? "project" : "projects"}`, url: "api/workspaces/remove" })),
      ...other.filter((p) => p.added).map((p) => ({ path: p.dir, exists: p.exists, about: "one project", url: "api/workspaces/remove-project" })),
    ];
    if (folders.length) actions.append(el("button", { type: "button", onclick: () => foldersModal(folders, redraw) }, "Folders"));
    actions.append(folderButton(picker, report, redraw));
    const all = [...new Map([...workspaces.flatMap((w) => w.projects), ...other].map((p) => [p.dir, p])).values()];
    let list = null;
    const draw = () => {
      const query = search.value.trim().toLowerCase();
      const rows = all.filter((p) => [p.name, p.dir].some((text) => text.toLowerCase().includes(query)));
      list = rows.length ? projectList(rows, projectHref) : null;
      holder.replaceChildren(list ? list.node : el("p", { className: "muted" }, query ? "No projects match your search."
        : folders.length ? "No projects in your folders." : "Add a folder that holds your projects, such as ~/workspace, or one project folder."));
    };
    search.oninput = draw;
    draw();
    readFacts(all, () => holder.isConnected, (dir) => list?.update(dir), () => list?.draw());
  }).catch((error) => { holder.replaceChildren(); report(error.message); });
  return [el("div", { className: "skill-head" }, el("h1", {}, "Projects"), actions), status, holder];
}
