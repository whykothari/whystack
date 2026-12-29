import { el, icon, getJson, keepFocus, plural, postJson, toast } from "./dom.js";
import { askModal } from "./edit.js";
import { keepFacts, projectList, readFacts, withHolders } from "./projectlist.js";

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
function tellCopied({ copied = [], copyErrors = [] }, lead = "") {
  const names = copied.slice(0, 5).map((item) => `${item.name} (${item.kind})`).join(", ");
  const more = copied.length > 5 ? ` and ${copied.length - 5} more` : "";
  const text = copied.length ? `Copied to your stack, off until you add them to a role: ${names}${more}.` : "";
  if (lead || text) toast(`${lead} ${text}`.trim());
  return copyErrors.join(" ");
}
export function workspaceAdder({ picker, hint, onAdded }) {
  const status = el("p", { className: "small-text", role: "status" });
  const fail = (error) => { status.className = "small-text warn"; status.textContent = error.message; };
  if (picker) {
    readyPicker();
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
          const left = tellCopied(result);
          if (left) fail(new Error(left));
        }
      } catch (error) {
        fail(error);
      } finally {
        button.disabled = false;
        readyPicker();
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
      const left = tellCopied(result);
      if (left) fail(new Error(left));
    } catch (error) {
      fail(error);
    }
  };
  return form;
}
const picked = new Set();
function removeButton(chosen, report, onRemoved) {
  const button = el("button", { type: "button", className: "icon-button danger-icon", disabled: true }, icon("trash"));
  const draw = () => {
    const n = chosen().length;
    button.disabled = !n;
    button.title = n ? `Remove ${plural(n, "project")} from this page` : "Pick projects to remove";
    button.ariaLabel = button.title;
  };
  button.onclick = async () => {
    const shown = chosen();
    const remove = new Set(shown);
    const titleOf = () => (remove.size === 1 ? [...remove][0].name : plural(remove.size, "project"));
    const list = el("ul", { className: "ask-list" }, ...shown.map((p) => {
      const box = el("input", { type: "checkbox", checked: true, ariaLabel: `Remove ${p.name}` });
      box.onchange = () => {
        if (box.checked) remove.add(p);
        else remove.delete(p);
        const dialog = list.closest("dialog");
        dialog.querySelector("h2").textContent = `Remove ${titleOf()}?`;
        dialog.querySelector("button.danger").disabled = !remove.size;
      };
      return el("li", {}, el("label", { className: "ask-pick" }, el("span", { className: "pick-hit" }, box),
        el("span", { className: "ask-name" }, p.name), el("span", { className: "ask-meta ask-path", title: p.dir }, p.dir)));
    }));
    const sure = await askModal(`Remove ${titleOf()}?`, [
      el("p", {}, "This changes the page only. The folders and files stay on your computer. Untick a project to keep it."), list,
    ], [{ label: "Cancel", value: false }, { label: "Remove", value: true, tone: "danger" }]);
    if (!sure) return button.focus();
    try {
      await postJson("api/projects/remove", { paths: [...remove].map((p) => p.dir) });
    } catch (error) {
      return report(`The page could not remove ${titleOf()}: ${error.message}`);
    }
    picked.clear();
    toast(`Removed ${titleOf()} from this page.`);
    onRemoved();
  };
  draw();
  return { button, draw };
}
export const readyPicker = () => postJson("api/workspaces/ready").catch(() => {});
export function folderButton(button, picker, report, onAdded) {
  const ask = async () => {
    if (picker()) {
      report("Pick a folder in the dialog on your Mac.", "muted");
      return postJson("api/folders/choose");
    }
    const input = el("input", { type: "text", placeholder: "~/workspace", spellcheck: false, autocomplete: "off", ariaLabel: "Folder path" });
    const go = await askModal("Add a folder", [el("p", {}, "Type the path of a project, or of a folder that holds projects."), input],
      [{ label: "Cancel", value: false }, { label: "Add", value: true, tone: "primary" }]);
    return go && input.value.trim() ? postJson("api/folders/add", { path: input.value }) : { cancelled: true };
  };
  button.onclick = async () => {
    button.disabled = true;
    try {
      const found = await ask();
      report("");
      if (found.cancelled) return;
      const left = tellCopied(found, found.known ? `${found.path} is already on this page.`
        : found.workspace ? `Added ${found.path} with ${plural(found.projects, "project")}.` : `Added the project ${found.path}.`);
      if (!found.known) onAdded();
      if (left) report(left);
    } catch (error) {
      report(error.message);
    } finally {
      button.disabled = false;
      if (picker()) readyPicker();
    }
  };
  return button;
}

function buildSection() {
  const search = el("input", { type: "search", className: "search", placeholder: "Find a project", ariaLabel: "Find a project" });
  const status = el("p", { className: "warn", role: "status" });
  const report = (message, tone = "warn") => {
    status.className = tone;
    status.textContent = message;
  };
  const holder = el("div");
  let [all, list, shown, picker, failed] = [[], null, "", false, false];
  const draw = () => {
    const query = search.value.trim().toLowerCase();
    const rows = all.filter((p) => [p.name, p.dir].some((text) => text.toLowerCase().includes(query)));
    list = rows.length ? projectList(rows, projectHref, picked, remove.draw) : null;
    keepFocus(holder, () => holder.replaceChildren(list ? list.node : el("p", { className: "muted" }, query ? "No projects match your search."
      : "Add a folder that holds your projects, such as ~/workspace, or one project folder.")));
  };
  const refresh = async () => {
    try {
      const grid = await getJson("api/projects/grid");
      picker = grid.picker;
      if (picker) readyPicker();
      const found = withHolders([...new Map([...grid.workspaces.flatMap((w) => w.projects), ...grid.other].map((p) => [p.dir, p])).values()]);
      keepFacts(found);
      const text = JSON.stringify(found, (key, value) => (key === "facts" ? undefined : value));
      all = found;
      [...picked].forEach((dir) => all.some((p) => p.dir === dir) || picked.delete(dir));
      if (text !== shown) draw();
      else all.forEach((p) => list?.update(p.dir));
      shown = text;
      remove.draw();
      if (failed) report("");
      failed = false;
      readFacts(all, (dir) => list?.update(dir), () => list?.draw());
    } catch (error) {
      failed = true;
      report(error.message);
    }
  };
  const changed = () => {
    forgetWorkspaces();
    return refresh();
  };
  const remove = removeButton(() => all.filter((p) => picked.has(p.dir)), report, changed);
  const plus = el("button", { type: "button", className: "icon-button", ariaLabel: "Add folder", title: "Add folder" }, icon("plus"));
  const actions = el("div", { className: "button-row projects-find" }, search, remove.button, folderButton(plus, () => picker, report, changed));
  search.oninput = draw;
  return { refresh, nodes: [el("div", { className: "skill-head" }, el("h1", {}, "Projects"), actions), status, holder] };
}

let section = null;
export function workspacesSection() {
  section ??= buildSection();
  section.refresh();
  return section.nodes;
}
