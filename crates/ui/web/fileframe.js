import { el, icon } from "./dom.js";
import { treeKeys } from "./explorer.js";
import { markdown, withoutFrontmatter } from "./md.js";

let treeFolded = false;

export function addPreview(row, shown, text) {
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

export function fileFrame(name, root, actions = []) {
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
  const pickFile = (rel) => {
    picked.textContent = rel ?? "New file";
    if (explorer.classList.contains("picking")) setPicking(false);
    for (const item of tree.querySelectorAll("button.tree-item")) {
      const on = item.dataset.path === rel;
      item.classList.toggle("active", on);
      item.ariaCurrent = on ? "true" : null;
      if (on) for (let up = item.closest("details"); up; up = up.parentElement.closest("details")) up.open = true;
    }
    rove(tree.querySelector("button.tree-item.active") ?? tree.querySelector(".tree-item"));
    viewer.scrollTop = 0;
  };
  explorer.append(el("div", { className: "explorer-bar" }, fold, el("span", { className: "explorer-root" }, root), pick, ...actions), tree, viewer);
  setFold();
  return { box: el("div", { className: "role-files-box" }, explorer), tree, viewer, pickFile };
}
