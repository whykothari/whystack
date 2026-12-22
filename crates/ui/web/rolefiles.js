import { el, icon, getJson } from "./dom.js";
import { editor } from "./edit.js";
import { projectHref } from "./projects.js";
import { buildTree, treeNodes, treeKeys } from "./explorer.js";
import { markdown, withoutFrontmatter } from "./md.js";
import { coloredText } from "./highlight.js";

let projects = null;
export const readProjects = () => (projects ??= getJson("api/projects").catch((error) => {
  projects = null;
  throw error;
}));
addEventListener("hashchange", () => {
  if (!location.hash.startsWith("#/roles")) projects = null;
});

export function projectsTab(model, mode) {
  const holder = el("div", {}, el("p", { className: "muted", role: "status" }, "Reading your projects."));
  readProjects().then((data) => {
    const list = (data.projects ?? []).filter((p) => p.role === mode.name);
    holder.replaceChildren(
      list.length
        ? el("div", { className: "rows" }, ...list.map((p) => el("a", { className: "row", href: projectHref(p.dir) },
          el("span", {}, p.name), el("span", { className: "muted small-text" }, p.dir))))
        : el("p", { className: "muted" }, `No project uses ${mode.name} yet.`));
  }).catch((error) => holder.replaceChildren(el("p", { className: "warn" }, error.message)));
  return [holder];
}

const TEXT_TYPES = ["md", "toml", "json", "yaml", "yml", "py", "sh", "txt"];

function addPreview(row, shown, text) {
  const page = el("div", { className: "md editor-preview", hidden: true });
  const button = el("button", { type: "button", className: "icon-button", ariaLabel: "Preview", title: "Preview: show the file as a page", ariaPressed: "false" }, icon("eye"));
  button.onclick = () => {
    const on = button.ariaPressed !== "true";
    button.ariaPressed = String(on);
    button.replaceChildren(icon(on ? "eyeOff" : "eye"));
    if (on) page.replaceChildren(...markdown(withoutFrontmatter(text())));
    page.hidden = !on;
    shown.hidden = on;
  };
  row.prepend(button);
  (shown.closest(".code-box") ?? shown).after(page);
}
const openFile = new Map();
let treeFolded = false;

export function filesTab(model, mode, refresh) {
  const base = `roles/${mode.role.name}/${mode.name}/`;
  return fileBox(model, base, mode.name, refresh, { start: mode.config?.path.slice(base.length), shelf: model.shelf, empty: "This role has no file." });
}

export function fileBox(model, base, name, refresh, { start = null, shelf = false, empty = "No file.", root = base.slice(0, -1), more = [], view = null } = {}) {
  const paths = [...new Set([...[...model.text.keys()].filter((path) => path.startsWith(base)).map((path) => path.slice(base.length)), ...more])];
  const tree = el("nav", { className: "explorer-tree", id: "role-file-tree", ariaLabel: `Files of ${name}` });
  const fold = el("button", { type: "button", className: "icon-button tree-fold" }, icon("panel"));
  fold.setAttribute("aria-controls", tree.id);
  const explorer = el("div", { className: "explorer role-files" });
  const picked = el("span", { className: "tree-pick-name" });
  const pick = el("button", { type: "button", className: "tree-pick", ariaLabel: "Pick a file", ariaExpanded: "false" }, icon("file"), picked, icon("chevron"));
  pick.setAttribute("aria-controls", tree.id);
  const outside = (event) => {
    if (!explorer.contains(event.target)) setPicking(false);
  };
  const setPicking = (on, focus = false) => {
    explorer.classList.toggle("picking", on);
    pick.ariaExpanded = String(on);
    document.removeEventListener("pointerdown", outside, true);
    if (on) document.addEventListener("pointerdown", outside, true);
    if (on) (tree.querySelector("button.tree-item.active") ?? tree.querySelector(".tree-item"))?.focus();
    else if (focus) pick.focus();
  };
  pick.onclick = () => setPicking(!explorer.classList.contains("picking"));
  explorer.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !explorer.classList.contains("picking")) return;
    event.preventDefault();
    setPicking(false, true);
  });
  const setFold = () => {
    explorer.classList.toggle("folded", treeFolded);
    fold.ariaExpanded = String(!treeFolded);
    fold.ariaLabel = treeFolded ? "Show the file list" : "Hide the file list";
    fold.title = fold.ariaLabel;
  };
  fold.onclick = () => {
    treeFolded = !treeFolded;
    setFold();
  };
  const viewer = el("section", { className: "explorer-view", ariaLabel: "File", tabIndex: 0 });
  const rove = treeKeys(tree);
  const show = (rel, focus = false) => {
    openFile.set(base, rel);
    picked.textContent = rel;
    if (explorer.classList.contains("picking")) setPicking(false);
    for (const item of tree.querySelectorAll("button.tree-item")) {
      const on = item.dataset.path === rel;
      item.classList.toggle("active", on);
      item.ariaCurrent = on ? "true" : null;
      if (on) for (let up = item.closest("details"); up; up = up.parentElement.closest("details")) up.open = true;
    }
    rove(tree.querySelector("button.tree-item.active") ?? tree.querySelector(".tree-item"));
    viewer.scrollTop = 0;
    const own = view?.(rel);
    if (own) {
      viewer.replaceChildren(own);
      if (focus) viewer.focus();
      return;
    }
    const path = base + rel;
    const text = model.text.get(path) ?? "";
    const [, name, ...rest] = rel.split("/");
    const source = shelf && rel.startsWith("skills/") ? model.shelfSkills.find((s) => s.name === name) : null;
    const kind = rel.split("/").at(-1).includes(".") ? rel.split(".").at(-1) : "";
    if (!source && TEXT_TYPES.includes(kind)) {
      const edit = editor(path, text, refresh);
      viewer.replaceChildren(edit);
      const area = edit.querySelector("textarea");
      if (kind === "md") addPreview(edit.querySelector(".editor-head .button-row"), area, () => area.value);
      if (focus) {
        area.setSelectionRange(0, 0);
        area.focus();
      }
      return;
    }
    const file = rest.join("/");
    const shown = coloredText(text || "(empty)", text ? rel : "", { className: "explorer-text" });
    const tools = el("div", { className: "explorer-tools" }, ...(source ? [el("a", { className: "button", href: file === "SKILL.md" ? `#/skills/${name}` : `#/skills/${name}/${file}`, title: `Edit skills/${name}/${file}` }, icon("pencil"), "Edit in Skills")] : []));
    viewer.replaceChildren(...[
      el("div", { className: "explorer-path" }, el("span", {}, path), tools),
      source ? el("p", { className: "muted explorer-note" }, `A copy of skills/${name}/${file}. Sync writes it again.`) : null,
      shown,
    ].filter(Boolean));
    if (kind === "md" && text) addPreview(tools, shown, () => text);
    if (focus) viewer.focus();
  };
  tree.append(...treeNodes(buildTree(paths), 0, show));
  explorer.append(el("div", { className: "explorer-bar" }, fold, el("span", { className: "explorer-root" }, root), pick), tree, viewer);
  setFold();
  const first = [openFile.get(base), start, paths[0]].find((rel) => paths.includes(rel));
  if (first) show(first);
  else viewer.append(el("p", { className: "muted explorer-note" }, empty));
  return [el("div", { className: "role-files-box" }, explorer)];
}
