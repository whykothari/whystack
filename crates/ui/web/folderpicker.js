import { el, icon, badge, getJson, plural, postJson } from "./dom.js";

function folderNode(label, dir, badges, children, kind = "folder") {
  const head = [icon(kind), el("span", { className: "picked-name", title: dir }, label), ...badges];
  if (!children.length) return el("li", { className: "picked-row" }, el("span", { className: "picked-chevron" }), ...head);
  const chevron = icon("chevron");
  chevron.classList.add("picked-chevron");
  return el("li", {}, el("details", {},
    el("summary", { className: "picked-row" }, chevron, ...head),
    el("ul", { className: "picked-list" }, ...children)));
}
function worktreeNodes(worktrees) {
  return worktrees.map((w) => folderNode(w.name, w.dir, [badge("worktree")], [], "branch"));
}
function projectNode(project) {
  const subs = project.subs.map((sub) => folderNode(sub.name, sub.dir, [badge("sub-project")], worktreeNodes(sub.worktrees)));
  const counts = [
    project.subs.length ? plural(project.subs.length, "sub-project") : "",
    project.worktrees.length ? plural(project.worktrees.length, "worktree") : "",
  ].filter(Boolean).join(" · ");
  const extra = [
    project.git ? null : badge("no git"),
    counts ? el("span", { className: "picked-count" }, counts) : null,
  ];
  return folderNode(project.name, project.dir, extra.filter(Boolean), [...subs, ...worktreeNodes(project.worktrees)]);
}
function folderCounts(tree) {
  const subs = tree.projects.reduce((n, p) => n + p.subs.length, 0);
  const worktrees = tree.projects.reduce((n, p) => n + p.worktrees.length + p.subs.reduce((m, s) => m + s.worktrees.length, 0), 0);
  return [plural(tree.projects.length, "project"), subs ? plural(subs, "sub-project") : "", worktrees ? plural(worktrees, "worktree") : ""].filter(Boolean).join(" · ");
}
export function folderPicker() {
  const paths = [];
  const list = el("ul", { className: "picked-folders" });
  const status = el("p", { className: "small-text", role: "status" });
  const controls = el("div", { className: "picked-controls" });
  const say = (text, tone = "") => { status.className = `small-text ${tone}`.trim(); status.textContent = text; };
  const add = (tree) => {
    if (paths.includes(tree.path)) return say(`${tree.path} is already in the list.`);
    paths.push(tree.path);
    const remove = el("button", { type: "button", className: "icon-button", ariaLabel: `Remove ${tree.path} from the list` }, icon("close"));
    const projects = tree.projects.map(projectNode);
    const empty = projects.length ? [] : [el("li", { className: "picked-row muted small-text" }, el("span", { className: "picked-chevron" }), "No projects in this folder.")];
    const item = el("li", { className: "picked-folder" },
      el("details", { open: true },
        el("summary", { className: "picked-row" }, icon("chevron"), icon("folder"),
          el("span", { className: "picked-name picked-path" }, tree.path),
          el("span", { className: "picked-count" }, folderCounts(tree))),
        el("ul", { className: "picked-list" }, ...projects, ...empty)),
      remove);
    item.querySelector("summary > svg").classList.add("picked-chevron");
    remove.onclick = () => {
      paths.splice(paths.indexOf(tree.path), 1);
      item.remove();
      say("");
      relabel();
      changed();
    };
    list.append(item);
    say("");
    relabel();
    changed();
  };
  let relabel = () => {};
  let changed = () => {};
  const typed = () => {
    const input = el("input", { type: "text", placeholder: "~/workspace", spellcheck: false, autocomplete: "off", ariaLabel: "Folder path" });
    const button = el("button", { type: "button" }, "Add folder");
    const submit = async () => {
      if (!input.value.trim()) return;
      try {
        add(await postJson("api/folders/preview", { path: input.value }));
        input.value = "";
      } catch (error) {
        say(error.message, "warn");
      }
    };
    button.onclick = submit;
    input.onkeydown = (event) => { if (event.key === "Enter") { event.preventDefault(); submit(); } };
    return el("div", { className: "picked-typed" }, input, button);
  };
  const native = () => {
    const ready = () => postJson("api/workspaces/ready").catch(() => {});
    ready();
    const label = el("span", {}, "Choose folder");
    const button = el("button", { type: "button", className: "picked-choose" }, icon("plus"), label);
    relabel = () => { label.textContent = paths.length ? "Add another folder" : "Choose folder"; };
    button.onclick = async () => {
      say("Choose a folder in the dialog.");
      label.textContent = "Waiting for the dialog";
      button.disabled = true;
      try {
        const result = await postJson("api/folders/pick");
        if (result.cancelled) say("");
        else add(result);
      } catch (error) {
        say(error.message, "warn");
      } finally {
        button.disabled = false;
        relabel();
        ready();
      }
    };
    return button;
  };
  getJson("api/workspaces").then((data) => controls.replaceChildren(data.picker ? native() : typed()), () => controls.replaceChildren(typed()));
  return { node: el("div", { className: "folder-picker" }, list, controls, status), paths: () => [...paths], onChange: (run) => { changed = run; } };
}
