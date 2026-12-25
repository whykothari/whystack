import { el, icon, getJson } from "./dom.js";
import { editor } from "./edit.js";
import { projectHref } from "./projects.js";
import { buildTree, treeNodes } from "./explorer.js";
import { addPreview, fileFrame } from "./fileframe.js";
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

const openFile = new Map();

export function filesTab(model, mode, refresh) {
  const base = `roles/${mode.role.name}/${mode.name}/`;
  return fileBox(model, base, mode.name, refresh, { start: mode.config?.path.slice(base.length), shelf: model.shelf, empty: "This role has no file." });
}

export function fileBox(model, base, name, refresh, { start = null, shelf = false, empty = "No file.", root = base.slice(0, -1), more = [], view = null } = {}) {
  const paths = [...new Set([...[...model.text.keys()].filter((path) => path.startsWith(base)).map((path) => path.slice(base.length)), ...more])];
  const { box, tree, viewer, pickFile } = fileFrame(name, root);
  const show = (rel, focus = false) => {
    openFile.set(base, rel);
    pickFile(rel);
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
  const first = [openFile.get(base), start, paths[0]].find((rel) => paths.includes(rel));
  if (first) show(first);
  else viewer.append(el("p", { className: "muted explorer-note" }, empty));
  return [box];
}
