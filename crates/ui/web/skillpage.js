import { el, icon, postJson } from "./dom.js";
import { mark } from "./marks.js";
import { markdown, withoutFrontmatter } from "./md.js";
import { allSkills, dropDraft, editor, message, nameField, plural, savedAs, say, skillHref, toDisk, SHELF } from "./forms.js";
import { askModal, deleteSkills, skillFacts } from "./skillrows.js";
import { openFolders, readCounts, reopenLater, skillKey } from "./skillsarea.js";

const ADD_WAYS = [
  ["git", "Command"],
  ["files", "Folder"],
  ["text", "Write"],
];
const SKILL_TEMPLATE = "---\nname: my-skill\ndescription: What it does, and when to use it.\n---\n\n# my-skill\n\nWrite the steps of the skill here.\n";
const MAX_SKILL_FILES = 200;
const SKIPPED_FOLDERS = new Set(["node_modules"]);
async function readFolder(dir, prefix = "", out = []) {
  for await (const [name, handle] of dir.entries()) {
    if (out.length > MAX_SKILL_FILES) break;
    if (name.startsWith(".") || SKIPPED_FOLDERS.has(name)) continue;
    if (handle.kind === "directory") await readFolder(handle, `${prefix}${name}/`, out);
    else out.push({ file: await handle.getFile(), path: `${prefix}${name}` });
  }
  return out;
}
const asBase64 = (file) => new Promise((resolve, reject) => {
  const reader = new FileReader();
  reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
  reader.onerror = () => reject(reader.error);
  reader.readAsDataURL(file);
});
export function addSkillModal(model, refresh, opener, added = null) {
  let way = "git";
  let chosen = [];
  const source = el("input", { type: "text", placeholder: "npx skills add owner/repo --skill name", autocomplete: "off", spellcheck: false, ariaLabel: "Command, owner/repo, or GitHub link" });
  const pick = el("select", { ariaLabel: "Skill in the repo", hidden: true });
  const folderInput = el("input", { type: "file", multiple: true, hidden: true });
  folderInput.webkitdirectory = true;
  const folderButton = el("button", { type: "button" }, icon("folder"), "Choose a skill folder");
  const picked = el("p", { className: "meta", role: "status" }, "Choose the folder that holds SKILL.md.");
  const text = el("textarea", { rows: 10, spellcheck: false, ariaLabel: "Text of SKILL.md" });
  text.value = SKILL_TEMPLATE;
  const status = message();
  const panels = {
    git: el("div", { className: "add-panel" }, source, pick, el("p", { className: "meta" }, "whystack reads the repo with git. It does not run npx.")),
    files: el("div", { className: "add-panel" }, el("div", { className: "button-row" }, folderButton), folderInput, picked),
    text: el("div", { className: "add-panel" }, text, el("p", { className: "meta" }, "Only SKILL.md. Add more files later in the file tree.")),
  };
  const take = (files, folder) => {
    chosen = files;
    if (chosen.length > MAX_SKILL_FILES) say(picked, `${folder} has more than ${MAX_SKILL_FILES} files. Choose the skill folder itself.`, "warn");
    else if (!chosen.length) say(picked, `${folder} has no files.`, "warn");
    else if (!chosen.some((c) => c.path === "SKILL.md")) say(picked, `${folder}: ${plural(chosen.length, "file")}, but no SKILL.md at the top.`, "warn");
    else say(picked, `${folder}: ${plural(chosen.length, "file")} chosen.`);
  };
  folderButton.onclick = async () => {
    if (!window.showDirectoryPicker) return folderInput.click();
    let dir;
    try {
      dir = await window.showDirectoryPicker({ id: "add-skill" });
    } catch {
      return;
    }
    say(picked, `Reading ${dir.name}.`);
    take(await readFolder(dir), dir.name);
  };
  folderInput.onchange = () => {
    const files = [...folderInput.files];
    const folder = files[0]?.webkitRelativePath.split("/")[0] ?? "The folder";
    take(files
      .map((file) => ({ file, path: file.webkitRelativePath.split("/").slice(1).join("/") }))
      .filter(({ path }) => path && !path.split("/").some((part) => part.startsWith(".") || SKIPPED_FOLDERS.has(part))), folder);
  };
  const tabs = el("div", { className: "add-ways", role: "radiogroup", ariaLabel: "How to add the skill" }, ...ADD_WAYS.map(([id, label]) => {
    const input = el("input", { type: "radio", name: "add-way", value: id, checked: id === way });
    input.onchange = () => {
      way = id;
      Object.entries(panels).forEach(([key, panel]) => (panel.hidden = key !== id));
      say(status, "");
    };
    return el("label", {}, input, label);
  }));
  Object.entries(panels).forEach(([key, panel]) => (panel.hidden = key !== way));
  const where = el("select", {},
    ...model.roles.map((role) => el("option", { value: `roles/${role.name}` }, role.name === "core" ? "core, every mode" : role.name)),
    el("option", { value: SHELF }, `No mode, only ${SHELF}/`));
  const cancel = el("button", { type: "button" }, "Cancel");
  const submit = el("button", { type: "submit", className: "primary" }, "Add skill");
  const dialog = el("dialog", { className: "app-modal ask-modal add-modal", ariaLabelledby: "add-title" },
    el("form", { method: "dialog", noValidate: true },
      el("h2", { id: "add-title" }, "Add a skill"),
      added ? null : model.shelf
        ? el("label", { className: "add-where" }, el("span", { className: "muted" }, "List it in"), where)
        : el("p", { className: "meta add-where" }, "It goes to roles/core."),
      tabs, ...Object.values(panels), status,
      el("div", { className: "button-row add-foot" }, cancel, submit)));
  const form = dialog.querySelector("form");
  cancel.onclick = () => dialog.close();
  form.onsubmit = async (event) => {
    event.preventDefault();
    let body = { owner: !model.shelf ? "roles/core" : added ? SHELF : where.value, way };
    if (way === "git") {
      if (!source.value.trim()) return say(status, "Paste a command, owner/repo, or a GitHub link.", "warn");
      body = { ...body, source: source.value.trim(), skill: pick.hidden ? "" : pick.value };
    } else if (way === "files") {
      if (chosen.length > MAX_SKILL_FILES || !chosen.some((c) => c.path === "SKILL.md")) return say(status, "Choose a skill folder with SKILL.md at the top.", "warn");
      body.files = await Promise.all(chosen.map(async ({ file, path }) => ({ path, data: await asBase64(file) })));
    } else {
      body.text = text.value;
    }
    submit.disabled = true;
    say(status, way === "git" ? "Reading the repo." : "Adding the skill.");
    try {
      const result = await postJson("api/stack/skill/add", body);
      if (result.choices) {
        pick.replaceChildren(...result.choices.map((name) => el("option", { value: name }, name)));
        pick.hidden = false;
        say(status, `The repo has ${plural(result.choices.length, "skill")}. Pick one, then add it.`);
        pick.focus();
        return;
      }
      dialog.close();
      if (added) return void (await added(result.name));
      await refresh(`Added the skill ${result.name}.`);
      location.hash = skillHref(result);
    } catch (error) {
      say(status, error.message, "warn");
    } finally {
      submit.disabled = false;
    }
  };
  dialog.addEventListener("close", () => {
    dialog.remove();
    opener?.focus();
  });
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  document.body.append(dialog);
  dialog.showModal();
  source.focus();
}
export function newSkillPage(model, refresh, preset) {
  const owners = [...model.roles.map((r) => `roles/${r.name}`), ...model.tools.map((t) => `plugins/${t.name}`)];
  const owner = el("select", {}, ...owners.map((o) => el("option", { value: o, selected: o === preset }, o)));
  const [name, nameBox] = nameField("my-skill");
  const description = el("input", { type: "text", placeholder: "What it does, and when to use it", autocomplete: "off", required: true, ariaRequired: "true" });
  const callOnly = el("input", { type: "checkbox", checked: true });
  const status = message();
  const form = el("form", { className: "form", noValidate: true },
    el("label", {}, el("span", { className: "muted" }, "Role or tool"), owner),
    nameBox,
    el("label", {}, el("span", { className: "muted" }, "Description, required"), description),
    el("label", { className: "inline" }, callOnly, " Loads only when called. Role skills load by themselves."),
    el("button", { type: "submit", className: "primary" }, "Make the skill"),
    status);
  description.oninput = () => {
    if (description.ariaInvalid !== "true" || !description.value.trim()) return;
    description.removeAttribute("aria-invalid");
    say(status, "");
  };
  form.onsubmit = async (event) => {
    event.preventDefault();
    if (!name.check()) return;
    if (!description.value.trim()) {
      say(status, "Type what the skill does, and when to use it.", "warn");
      description.ariaInvalid = "true";
      description.focus();
      return;
    }
    description.removeAttribute("aria-invalid");
    say(status, "Making the skill.");
    try {
      await postJson("api/stack/skill", { owner: owner.value, name: name.value.trim(), description: description.value, call_only: callOnly.checked });
      await refresh(`Made the skill ${name.value.trim()}.`);
      location.hash = `#/skills/${owner.value}/${name.value.trim()}`;
    } catch (error) {
      say(status, error.message, "warn");
    }
  };
  return [el("h1", {}, "New skill"), el("p", { className: "muted" }, "It gets a folder with a SKILL.md in the Agent Skills format."), form];
}
const frontDescription = (text) => /^---\r?\n[\s\S]*?^description:\s*(.*)$/m.exec(text ?? "")?.[1]?.trim().replace(/^["']|["']$/g, "") ?? "";
function skillPreview(skill, file, text, model) {
  if (!/\.md$/i.test(file)) return [el("pre", { className: "md-file" }, text)];
  if (file !== "SKILL.md") return [el("div", { className: "md" }, ...markdown(text))];
  return [
    el("p", { className: "skill-panel-about" }, frontDescription(text) || "No description."),
    skillFacts(skill, model, text),
    el("div", { className: "md" }, ...markdown(withoutFrontmatter(text))),
  ];
}
function guardLeave(area, path, refresh) {
  const leave = async (event) => {
    if (!area.isConnected) {
      document.removeEventListener("click", leave, true);
      return;
    }
    const link = event.target.closest("a[href^='#']");
    if (!link || area.value === area.saved || link.getAttribute("href") === location.hash) return;
    event.preventDefault();
    event.stopPropagation();
    const choice = await askModal(`Save changes to ${path.split("/").at(-1)}?`, [el("p", {}, "This file has changes that are not saved.")],
      [{ label: "Cancel", value: null }, { label: "Discard", value: "discard" }, { label: "Save", value: "save", tone: "primary" }]);
    if (!choice) return;
    if (choice === "save") {
      try {
        const sent = toDisk(area);
        await postJson("api/stack/write", { path, text: sent });
        savedAs(area, sent);
        await refresh(`Saved ${path}.`);
      } catch (error) {
        say(area.parentElement.querySelector("[role=status]"), error.message, "warn");
        return;
      }
    }
    dropDraft(path);
    area.value = area.saved;
    location.hash = link.getAttribute("href");
  };
  document.addEventListener("click", leave, true);
}
export function fileMenu(skill, current, opener, pick = null) {
  const overview = pick ? el("button", { type: "button", className: `tree-row tree-file${current ? "" : " active"}`, ariaCurrent: current ? null : "true", style: "--depth: 0" }, icon("info"), "Overview") : null;
  if (overview) overview.onclick = () => pick(null);
  const menu = el("nav", { className: "file-menu", popover: "auto", ariaLabel: `Files in ${skill.name}` },
    overview,
    fileTree(skill, current, 0, pick, true));
  const place = () => {
    const box = opener.getBoundingClientRect();
    const row = (opener.parentElement || opener).getBoundingClientRect();
    const top = Math.round(box.bottom + 4);
    menu.style.setProperty("top", `${top}px`);
    menu.style.setProperty("left", `${Math.round(row.left)}px`);
    menu.style.setProperty("width", `${Math.round(row.width)}px`);
    menu.style.setProperty("max-height", `calc(100dvh - ${top + 12}px)`);
  };
  menu.addEventListener("beforetoggle", (event) => event.newState === "open" && place());
  menu.addEventListener("toggle", (event) => {
    opener.ariaExpanded = String(event.newState === "open");
    if (event.newState === "open") menu.querySelector(".active")?.focus();
  });
  menu.addEventListener("click", (event) => event.target.closest("a, .tree-file") && menu.hidePopover());
  menu.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    event.preventDefault();
    menu.hidePopover();
    opener.focus();
  });
  opener.popoverTargetElement = menu;
  return menu;
}
function fileRow(skill, file, current, depth, pick, label = file) {
  const attrs = { className: `tree-row tree-file${file === current ? " active" : ""}`, ariaCurrent: file === current ? (pick ? "true" : "page") : null, style: `--depth: ${depth}` };
  if (!pick) return el("a", { ...attrs, href: file === "SKILL.md" ? skillHref(skill) : `${skillHref(skill)}/${file}` }, icon("file"), label);
  const row = el("button", { ...attrs, type: "button" }, icon("file"), label);
  row.onclick = () => pick(file);
  return row;
}
export function fileTree(skill, current, top = 1, pick = null, withSkill = false) {
  const root = { dirs: new Map(), files: [] };
  for (const file of skill.files.filter((f) => withSkill || f !== "SKILL.md")) {
    const parts = file.split("/");
    let node = root;
    for (const dir of parts.slice(0, -1)) {
      if (!node.dirs.has(dir)) node.dirs.set(dir, { dirs: new Map(), files: [] });
      node = node.dirs.get(dir);
    }
    node.files.push(file);
  }
  const draw = (node, prefix, depth) => el("ul", { className: "tree", role: "group" },
    ...[...node.dirs].sort(([a], [b]) => a.localeCompare(b)).map(([dir, child]) => {
      const key = `${skill.folder}${prefix}${dir}`;
      const open = openFolders.has(key) || current.startsWith(`${prefix}${dir}/`);
      const kids = draw(child, `${prefix}${dir}/`, depth + 1);
      const row = el("button", { type: "button", className: `tree-row tree-folder${open ? " open" : ""}`, ariaExpanded: String(open), style: `--depth: ${depth}` }, icon("chevron"), dir);
      kids.hidden = !open;
      row.onclick = () => {
        const now = kids.hidden;
        kids.hidden = !now;
        row.classList.toggle("open", now);
        row.ariaExpanded = String(now);
        if (now) openFolders.add(key);
        else openFolders.delete(key);
      };
      return el("li", {}, row, kids);
    }),
    ...node.files.sort((a, b) => a.localeCompare(b)).map((file) => el("li", {}, fileRow(skill, file, current, depth, pick, file.split("/").pop()))));
  return draw(root, "", top);
}
export function skillPage(owner, name, file, model, refresh) {
  const skills = allSkills(model).sort((a, b) => a.name.localeCompare(b.name));
  const skill = skills.find((s) => s.owner === owner && s.name === name);
  if (!skill) return [el("h1", {}, name), el("p", {}, "No such skill."), el("a", { href: "#/skills" }, "Back to Skills")];
  const current = file && skill.files.includes(file) ? file : "SKILL.md";
  const path = `${skill.folder}${current}`;
  const text = model.text.get(path);
  const status = message();
  const names = el("nav", { className: "skill-names", ariaLabel: "Skills" }, ...skills.map((s) => s === skill
    ? el("div", { className: "tree-skill" },
      el("a", { href: skillHref(s), className: `tree-row open${current === "SKILL.md" ? " active" : ""}`, ariaCurrent: current === "SKILL.md" ? "page" : null }, icon("chevron"), s.name),
      fileTree(skill, current))
    : el("a", { href: skillHref(s), className: "tree-row" }, icon("chevron"), s.name)));
  const filePick = el("button", { type: "button", className: "skill-file-pick", ariaHaspopup: "true", ariaExpanded: "false", ariaLabel: `File: ${current}. Choose another file` }, icon("file"), el("span", {}, current), icon("chevron"));
  const fileList = fileMenu(skill, current, filePick);
  const box = el("div", { className: "skill-edit-body" });
  const tools = [];
  if (text === undefined || text === null) box.append(el("p", { className: "muted" }, "The page cannot show this file. It is binary or too large."));
  else {
    const edit = editor(path, text, refresh, `${skill.name}/${current}`, () => {
      reopenLater(skillKey(skill));
      location.hash = "#/skills";
    });
    const area = edit.querySelector("textarea");
    guardLeave(area, path, refresh);
    const view = el("div", { className: "skill-edit-preview", hidden: true });
    const preview = el("button", { type: "button", className: "icon-button", ariaPressed: "false" });
    const draw = () => view.replaceChildren(...skillPreview(skill, current, area.value, model));
    const mark = (on) => {
      preview.ariaPressed = String(on);
      preview.ariaLabel = on ? "Stop preview" : "Preview";
      preview.title = on ? "Stop preview and edit again" : "Preview: see the skill as it will look";
      preview.replaceChildren(icon(on ? "eyeOff" : "eye"));
    };
    mark(false);
    preview.onclick = () => {
      const on = preview.ariaPressed !== "true";
      mark(on);
      if (on) draw();
      view.hidden = !on;
      area.hidden = on;
    };
    edit.querySelector(".editor-head")?.prepend(filePick);
    readCounts(() => view.isConnected && !view.hidden && draw());
    if (current === "SKILL.md") tools.push(preview);
    box.append(edit, view);
  }
  const remove = el("button", { type: "button", className: "icon-button danger-icon", ariaLabel: `Delete ${skill.name}`, title: "Delete" }, icon("trash"));
  const del = deleteSkills([skill], refresh, status, () => (location.hash = "#/skills"));
  remove.onclick = () => del(remove);
  requestAnimationFrame(() => {
    const active = names.querySelector(".active");
    if (active) names.parentElement.scrollTop = active.offsetTop - names.parentElement.clientHeight / 2;
  });
  return [
    el("div", { className: "skill-split open skill-edit" },
      el("div", { className: "skill-list-col" }, names),
      el("section", { className: "skill-edit-main", ariaLabelledby: "skill-edit-title" },
        el("div", { className: "skill-detail-head" }, el("div", { className: "skill-title" }, el("a", { href: "#/skills", className: "skill-back", title: "Back to Skills" }, icon("chevronLeft"), el("span", {}, "Skills")), el("h1", { id: "skill-edit-title" }, el("span", { className: "skill-crumb", ariaHidden: "true" }, "/ "), mark(skill.name, null, 28), skill.name, current === "SKILL.md" ? null : el("span", { className: "skill-file" }, ` / ${current}`))), el("div", { className: "skill-tools" }, ...tools, current === "SKILL.md" ? remove : null)),
        status, filePick.parentElement ? null : filePick, box)),
    fileList,
  ];
}
