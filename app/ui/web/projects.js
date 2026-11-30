// Workspaces: folders that hold projects. A project page has an explorer, as in VS Code, with only the agent setup files.

import { el, icon, badge, getJson, postJson, toast, pre } from "./dom.js";
import { projectTools } from "./toolswitch.js";
import { message, say, saveKey, draftArea, dropDraft, saveWhenChanged, savedAs, toDisk } from "./edit.js";

let workspaces = null;
// The place of a removed workspace in the list. The next draw puts the focus on the Remove button there.
let removedAt = null;

function readWorkspaces() {
  return (workspaces ??= getJson("api/workspaces"));
}

export function forgetWorkspaces() {
  workspaces = null;
}

export function projectHref(dir) {
  return `#/projects/at/${encodeURIComponent(dir)}`;
}

function projectCard(project) {
  return el("a", { className: "card", href: projectHref(project.dir) },
    el("h3", {}, project.name),
    el("p", { className: "muted small-text" }, project.dir),
    el("div", { className: "badges" },
      ...(project.setup.length ? project.setup.map((m) => badge(m)) : [badge("no agent setup")]),
      project.git ? null : badge("no git")));
}

// The two lists that the page keeps: workspaces, which hold projects, and projects that you add one by one.
const LISTS = {
  workspace: { label: "A folder that holds projects", button: "Add workspace", placeholder: "~/workspace", add: "api/workspaces/add", remove: "api/workspaces/remove" },
  project: { label: "One project folder, with git or without", button: "Add project", placeholder: "~/notes", add: "api/workspaces/add-project", remove: "api/workspaces/remove-project" },
};

// The control that adds a workspace. On a Mac it is one button that opens the Mac folder dialog, and the folder
// that the person picks is added. Elsewhere, and for one project, it is a text box for the path. onAdded gets the new workspaces list.
export function workspaceAdder({ picker, kind = "workspace", hint = LISTS[kind].label, onAdded }) {
  const list = LISTS[kind];
  const status = el("p", { className: "small-text", role: "status" });
  const fail = (error) => { status.className = "small-text warn"; status.textContent = error.message; };
  // The Mac folder dialog adds a workspace only. A project folder is typed.
  if (picker && kind === "workspace") {
    // The server starts the slow part of the dialog now, so the click shows it at once.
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
    // The focus moves only if it is still on this button, so a user who moved on keeps their place.
    if (document.activeElement === button) removedAt = at;
    rerender();
  };
  return button;
}

// The Workspaces part of the Projects page.
export function workspacesSection(rerender) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the workspaces."));
  // The status line stays in the page, so a screen reader hears a read error when it comes (WCAG 4.1.3).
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
          w.projects.length ? el("div", { className: "grid" }, ...w.projects.map(projectCard)) : el("p", { className: "muted" }, "No folders in this workspace."),
        ]),
        workspaceAdder({ picker: data.picker, onAdded: rerender }),
        el("h3", {}, "Projects you added"),
        added.length ? null : el("p", { className: "muted" }, "Add one project folder that is in no workspace, with git or without."),
        // Each added project shows with its sub-projects: the git repos right inside it, when it is no git repo.
        ...added.flatMap((p) => [
          el("div", { className: "workspace-head" },
            el("h3", {}, p.path), p.projects.length > 1 ? count(p.projects.length) : null, p.exists ? null : badge("missing", "warning"), removeButton(p.path, rerender, report, "project")),
          p.projects.length ? el("div", { className: "grid" }, ...p.projects.map(projectCard)) : null,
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

// --- Explorer ---------------------------------------------------------------

// A tree of folders from the list of paths: { dirs: Map, files: [] }.
function buildTree(paths) {
  const root = { dirs: new Map(), files: [] };
  for (const path of paths) {
    const parts = path.split("/");
    let node = root;
    for (const part of parts.slice(0, -1)) {
      if (!node.dirs.has(part)) node.dirs.set(part, { dirs: new Map(), files: [] });
      node = node.dirs.get(part);
    }
    node.files.push({ name: parts.at(-1), path });
  }
  return root;
}

// An icon with one more class. The chevron turns when its folder opens, so a closed folder looks closed.
function tag(svg, name) {
  svg.classList.add(name);
  return svg;
}

// opened holds the folder paths that were open before a reload, so a reload keeps them as they were.
function treeNodes(node, depth, open, opened = null, base = "") {
  const pad = `padding-left:${8 + depth * 14}px`;
  // A file row starts after the folder chevron, so a file lines up with the folder names at its depth.
  const filePad = `padding-left:${8 + depth * 14 + 18}px`;
  return [
    ...[...node.dirs].sort(([a], [b]) => a.localeCompare(b)).map(([name, child]) => {
      const path = base + name;
      const details = el("details", { open: opened ? opened.has(path) : depth < 1 },
        el("summary", { className: "tree-item", style: pad }, tag(icon("chevron"), "tree-chevron"), icon("folder"), name),
        ...treeNodes(child, depth + 1, open, opened, `${path}/`));
      details.dataset.path = path;
      return details;
    }),
    ...node.files.sort((a, b) => a.name.localeCompare(b.name)).map((file) => {
      // Many folders hold an AGENTS.md, so the name is the full path. It still holds the visible file name (WCAG 2.5.3).
      const button = el("button", { type: "button", className: "tree-item", style: filePad, title: file.path, ariaLabel: file.path }, icon("file"), file.name);
      button.dataset.path = file.path;
      // A key press opens the file and moves the focus into it, as Enter on a link does. A mouse click keeps
      // the focus in the list, so the next click is near. event.detail is 0 for a key press.
      button.onclick = (event) => open(file.path, event.detail === 0);
      return button;
    }),
  ];
}

// whystack mode writes these files, so it can overwrite an edit.
const USE_FILES = [".claude/settings.local.json", ".codex/config.toml"];

// The new files that the page offers, with their first text.
const TEMPLATES = [
  { path: "AGENTS.md", label: "AGENTS.md: rules for every agent", text: "# Agent rules\n\nWrite the rules for agents in this project here.\n" },
  { path: "CLAUDE.md", label: "CLAUDE.md: Claude reads AGENTS.md", text: "@AGENTS.md\n" },
  { path: ".mcp.json", label: ".mcp.json: MCP servers for the project", text: "{\n  \"mcpServers\": {}\n}\n" },
  { path: ".claude/settings.json", label: ".claude/settings.json: Claude settings to commit", text: "{}\n" },
  { path: "", label: "Another file", text: "" },
];

// A delete asks first. The note says if git can bring the file back.
function deleteControls(dir, file, done) {
  const status = message();
  const what = file.link ? `the link ${file.path}. The file that it points to stays` : file.path;
  const confirm = el("div", { className: "confirm", hidden: true },
    el("p", {}, `Delete ${what}? ${file.tracked ? "git keeps the last committed copy." : "git does not track it, so it cannot come back."}`));
  const yes = el("button", { type: "button", className: "danger" }, "Delete");
  const no = el("button", { type: "button" }, "Keep it");
  const ask = el("button", { type: "button" }, "Delete");
  confirm.append(el("div", { className: "button-row" }, yes, no));
  ask.onclick = () => {
    confirm.hidden = false;
    no.focus();
  };
  no.onclick = () => {
    confirm.hidden = true;
    ask.focus();
  };
  yes.onclick = async () => {
    yes.disabled = true;
    try {
      await postJson("api/project/delete", { dir, path: file.path });
      dropDraft(`project:${dir}:${file.path}`);
      toast(`Deleted ${file.path}.`);
      done();
    } catch (error) {
      say(status, error.message, "warn");
      yes.disabled = false;
    }
  };
  return [ask, confirm, status];
}

// The text of a file in an editor, with Save and Delete.
function fileEditor(dir, file, reload) {
  const key = `project:${dir}:${file.path}`;
  const status = message();
  const area = draftArea(key, file.text, `Text of ${file.path}`, 20, status);
  area.classList.add("explorer-edit");
  const save = el("button", { type: "button" }, "Save");
  saveWhenChanged(area, save);
  save.onclick = async () => {
    if (save.ariaDisabled === "true") return;
    // aria-disabled, not disabled, so the button keeps the keyboard focus during the save.
    save.ariaDisabled = "true";
    say(status, "Saving.");
    try {
      const sent = toDisk(area);
      await postJson("api/project/write", { dir, path: file.path, text: sent });
      savedAs(area, sent);
      // Text typed during the save keeps its "Not saved." note.
      if (area.value === area.saved) say(status, "Saved.");
      toast(`Saved ${file.path}.`);
    } catch (error) {
      say(status, error.message, "warn");
    }
    save.ariaDisabled = null;
  };
  saveKey(area, save);
  const [ask, confirm, deleteStatus] = deleteControls(dir, file, () => reload(null));
  return [
    el("div", { className: "explorer-path" }, el("span", {}, file.path), el("span", { className: "button-row" }, save, ask)),
    USE_FILES.includes(file.path) ? el("p", { className: "warn small-text explorer-note" }, "whystack mode writes this file. Change .whystack/config.toml instead, or the next whystack mode overwrites the edit.") : null,
    confirm, deleteStatus, area, status,
  ].filter(Boolean);
}

// A form that makes a new setup file from a template.
function newFileForm(dir, reload, cancel) {
  const select = el("select", { ariaLabel: "Kind of file" }, ...TEMPLATES.map((t, i) => el("option", { value: String(i) }, t.label)));
  const path = el("input", { type: "text", value: TEMPLATES[0].path, required: true, spellcheck: false, autocomplete: "off", placeholder: ".claude/commands/review.md" });
  const status = message();
  select.onchange = () => {
    path.value = TEMPLATES[Number(select.value)].path;
  };
  const back = el("button", { type: "button" }, "Cancel");
  back.onclick = cancel;
  const form = el("form", { className: "form explorer-new" },
    el("h3", {}, "New file"),
    el("label", {}, el("span", { className: "muted" }, "Kind"), select),
    el("label", {}, el("span", { className: "muted" }, "Path in the project"), path),
    el("div", { className: "button-row" }, el("button", { type: "submit", className: "primary" }, "Make the file"), back),
    status,
    el("p", { className: "meta" }, "The page makes only agent setup files: a top file such as AGENTS.md, or a text file in .claude, .codex, .agents, or another setup folder."));
  form.onsubmit = async (event) => {
    event.preventDefault();
    const wanted = path.value.trim();
    // The template text fits only its own kind of file. Another kind starts empty, and JSON starts as an
    // empty object, because an empty file is not valid JSON.
    const template = TEMPLATES[Number(select.value)];
    const kind = (p) => p.split("/").at(-1).split(".").slice(1).at(-1) ?? "";
    const text = template.text && kind(template.path) === kind(wanted) ? template.text : kind(wanted) === "json" ? "{}\n" : "";
    try {
      await postJson("api/project/write", { dir, path: wanted, text, new: true });
      toast(`Made ${wanted}.`);
      reload(wanted);
    } catch (error) {
      say(status, error.message, "warn");
    }
  };
  return form;
}

// An explorer of the agent setup files of one project: a tree on the left, the file on the right.
// It reads, edits, makes, and deletes only agent setup files.
export function explorer(dir) {
  const tree = el("nav", { className: "explorer-tree", ariaLabel: "Agent setup files" });
  const viewer = el("section", { className: "explorer-view", ariaLabel: "File", tabIndex: 0 }, el("p", { className: "muted" }, "Pick a file."));
  // A read slower than half a second shows "Reading." and says it on this line, which stays (WCAG 4.1.3).
  // A fast read shows and says nothing, so the eye and the ear get the same news.
  const reading = el("p", { className: "visually-hidden", role: "status" });
  let current = null;
  // Each open or New file gets a number. A late reply for an older one is dropped.
  let ticket = 0;
  // The list is one Tab stop, as a file tree is in an editor: Tab from the list goes to the file, and
  // Shift+Tab from the file comes back to the row that was last used. The arrow keys move in the list.
  const rows = () => [...tree.querySelectorAll(".tree-item")].filter((row) => {
    const from = row.tagName === "SUMMARY" ? row.parentElement.parentElement : row.parentElement;
    for (let up = from?.closest("details"); up && tree.contains(up); up = up.parentElement.closest("details")) if (!up.open) return false;
    return true;
  });
  const rove = (target) => {
    for (const row of tree.querySelectorAll(".tree-item")) row.tabIndex = row === target ? 0 : -1;
  };
  tree.addEventListener("focusin", (event) => {
    if (event.target.classList.contains("tree-item")) rove(event.target);
  });
  tree.addEventListener("keydown", (event) => {
    const row = event.target.closest(".tree-item");
    if (!row || event.altKey || event.ctrlKey || event.metaKey) return;
    const list = rows();
    const at = list.indexOf(row);
    const folder = row.tagName === "SUMMARY" ? row.parentElement : null;
    const parent = (folder ? folder.parentElement : row.parentElement).closest("details");
    let next = null;
    if (event.key === "ArrowDown") next = list[at + 1];
    else if (event.key === "ArrowUp") next = list[at - 1];
    else if (event.key === "Home") next = list[0];
    else if (event.key === "End") next = list.at(-1);
    else if (event.key === "ArrowRight" && folder) {
      if (folder.open) next = list[at + 1];
      else folder.open = true;
    } else if (event.key === "ArrowLeft") {
      if (folder?.open) folder.open = false;
      else if (parent && tree.contains(parent)) next = parent.querySelector(":scope > summary");
    } else return;
    event.preventDefault();
    next?.focus();
  });
  const mark = (path) => {
    for (const item of tree.querySelectorAll("button.tree-item")) {
      item.classList.toggle("active", item.dataset.path === path);
      item.ariaCurrent = item.dataset.path === path ? "true" : null;
      // The folders above the open file open too, so its marked row is in view.
      if (item.dataset.path === path) for (let up = item.closest("details"); up; up = up.parentElement.closest("details")) up.open = true;
    }
    rove(tree.querySelector("button.tree-item.active") ?? tree.querySelector(".tree-new"));
  };
  // focus is true after a new file is made, or for a file opened with a key: the file then takes the focus.
  // It moves only from the list or from nowhere, so a user who moved on during the read keeps their place.
  const open = async (path, focus = false) => {
    current = path;
    const mine = ++ticket;
    mark(path);
    viewer.replaceChildren(el("div", { className: "explorer-path" }, path));
    viewer.ariaBusy = "true";
    // The status line is not cleared here, so a tree count said just before stays to be read.
    let said = false;
    const slow = setTimeout(() => {
      if (mine !== ticket) return;
      said = true;
      viewer.append(el("p", { className: "muted explorer-note" }, "Reading."));
      reading.textContent = `Reading ${path}.`;
    }, 500);
    const take = () => focus && (document.activeElement === document.body || tree.contains(document.activeElement));
    try {
      const file = await getJson(`api/project/file?dir=${encodeURIComponent(dir)}&path=${encodeURIComponent(path)}`);
      if (mine !== ticket) return;
      clearTimeout(slow);
      if (said) reading.textContent = `Opened ${path}.`;
      viewer.ariaBusy = "false";
      if (file.text !== undefined && file.editable) {
        viewer.replaceChildren(...fileEditor(dir, file, load));
        if (take()) viewer.querySelector("textarea")?.focus();
        return;
      }
      const [ask, confirm, status] = deleteControls(dir, file, () => load(null));
      const body = file.text !== undefined
        ? el("pre", { className: "explorer-text" }, file.text || "(empty)")
        : el("p", { className: "muted explorer-note" }, file.link ? `A link to ${file.link}. The page does not change a file through a link.` : file.note);
      viewer.replaceChildren(el("div", { className: "explorer-path" }, el("span", {}, path), ask), confirm, status, body);
      if (take()) viewer.focus();
    } catch (error) {
      if (mine !== ticket) return;
      clearTimeout(slow);
      viewer.ariaBusy = "false";
      reading.textContent = `Cannot read ${path}: ${error.message}`;
      viewer.replaceChildren(el("p", { className: "warn explorer-note" }, error.message));
    }
  };
  // focus is true only after a click on New file. A project with no files opens the form without moving the focus.
  const showNew = (focus = true) => {
    ticket++;
    mark(null);
    viewer.ariaBusy = "false";
    // A click on New file ends a read, so its "Reading" status goes. An empty tree keeps its count status.
    if (focus) reading.textContent = "";
    // Cancel removes the form and its focus, so the focus goes back to New file (WCAG 2.4.3).
    const cancel = () => {
      if (current) open(current);
      else viewer.replaceChildren(el("p", { className: "muted explorer-note" }, "Choose New file to add a setup file."));
      tree.querySelector(".tree-new")?.focus();
    };
    viewer.replaceChildren(newFileForm(dir, load, cancel));
    if (focus) viewer.querySelector("select").focus();
  };
  const newButton = () => {
    const button = el("button", { type: "button", className: "tree-item tree-new" }, icon("plus"), "New file");
    button.onclick = () => showNew();
    return button;
  };
  // Reads the tree again, then opens a file: the given one, else AGENTS.md or CLAUDE.md, else the first.
  function load(openPath) {
    let said = false;
    // The visible line and the status come together, only for a slow read, as for a file.
    const slow = setTimeout(() => {
      said = true;
      // A tree that shows stays usable during the reload, and a line under New file says that a read runs.
      if (!tree.querySelector("button")) tree.replaceChildren(el("p", { className: "muted small-text" }, "Reading the agent setup."));
      else tree.querySelector(".tree-new")?.after(el("p", { className: "meta tree-reading" }, "Reading the agent setup."));
      reading.textContent = "Reading the agent setup.";
    }, 500);
    getJson(`api/project/tree?dir=${encodeURIComponent(dir)}`)
      .then((data) => {
        clearTimeout(slow);
        // An empty project shows a note and a form, not a file, so its result is said at any speed (WCAG 4.1.3).
        if (said || !data.files.length) reading.textContent = data.files.length ? `${data.files.length} agent setup ${data.files.length === 1 ? "file" : "files"}.` : "This project has no agent setup files.";
        if (!data.files.length) {
          current = null;
          tree.replaceChildren(newButton(), el("p", { className: "muted small-text explorer-note" }, "This project has no agent setup files."));
          showNew(false);
          if (document.activeElement === document.body) tree.querySelector(".tree-new")?.focus();
          return;
        }
        const opened = tree.querySelector("details") ? new Set([...tree.querySelectorAll("details[open]")].map((d) => d.dataset.path)) : null;
        tree.replaceChildren(newButton(), ...treeNodes(buildTree(data.files), 0, open, opened), ...(data.full ? [el("p", { className: "meta" }, "The list stops at 400 files.")] : []));
        // After a delete, a file in an open folder comes first, so a closed folder stays closed.
        const shown = (p) => !opened || p.split("/").slice(0, -1).every((_, i, parts) => opened.has(parts.slice(0, i + 1).join("/")));
        const pick = (list) => list.find((p) => /(^|\/)(AGENTS|CLAUDE)\.md$/.test(p)) ?? list[0];
        const first = (openPath && data.files.includes(openPath) ? openPath : null)
          ?? pick(data.files.filter(shown)) ?? pick(data.files);
        open(first, first === openPath);
        // A delete removes the focused control with the old tree, so the focus goes to the open file's row (WCAG 2.4.3).
        // After a new file, openPath is set and the editor takes the focus instead.
        if (!openPath && document.activeElement === document.body) (tree.querySelector("button.tree-item.active") ?? tree.querySelector(".tree-new"))?.focus();
      })
      .catch((error) => {
        clearTimeout(slow);
        reading.textContent = `Cannot read the agent setup: ${error.message}`;
        tree.replaceChildren(el("p", { className: "warn small-text" }, error.message));
      });
  }
  load(null);
  return el("div", { className: "explorer" }, tree, viewer, reading);
}

// The files that whystack mode needs a yes for. whystack prints "whystack: approve: <path>" for each one. An older
// whystack names them only in its text: "git tracks this file" after the .whystack/config.toml line, and
// "git tracks <each .codex/config.toml>, so" for Codex.
export function approvalFiles(output) {
  const listed = output.split("\n").map((line) => line.match(/^whystack: approve: (.+)$/)?.[1].trim()).filter(Boolean);
  if (listed.length) return [...new Set(listed)];
  return [/git tracks this file/.test(output) ? ".whystack/config.toml" : null,
    ...[...output.matchAll(/git tracks ((?:\S*\.codex\/config\.toml ?)+), so/g)].flatMap((m) => m[1].trim().split(/\s+/))].filter(Boolean);
}

// The mode of a workspace project. A project with a mode links to its project page, where the mode changes.
// A project with no mode yet, with git or without, gets a picker, which runs whystack mode through the same api/use as that page.
function modeSection(dir) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the mode."));
  const status = el("p", { role: "status" });
  const show = (...nodes) => holder.replaceChildren(...nodes, status);
  const run = async (role, yes) => {
    status.textContent = `Running whystack mode ${role}.`;
    try {
      const result = await postJson("api/use", { dir, role, yes });
      // whystack stops when the project has a file that can come from someone else, and names each one.
      const output = result.output || "";
      const files = approvalFiles(output);
      const asks = !result.ok && !yes && (files.length > 0 || /--yes/.test(output));
      const named = files.join(" and ") || "the files that whystack names below";
      const again = el("button", { type: "button" }, `I read ${named}. Apply it`);
      again.onclick = () => run(role, true);
      status.textContent = result.ok ? `Done: the project uses ${role}. Start a new agent session in it.` : asks
        ? `The project has ${named}, so it can come from someone else. Read it in the project first.`
        : "whystack mode failed.";
      show(pre(result.output || "(no output)"), asks ? again : el("a", { href: "#/projects" }, "Back to Projects"));
    } catch (error) {
      status.textContent = error.message;
    }
  };
  getJson("api/projects")
    .then((data) => {
      const index = data.projects.findIndex((p) => p.dir === dir);
      if (index >= 0) {
        const project = data.projects[index];
        return show(el("p", {}, `This project uses the mode ${project.role}. `, el("a", { href: `#/projects/${index}` }, "Change it on its project page")));
      }
      const modes = data.roles.filter((r) => r !== "none");
      const select = el("select", { ariaLabel: "Mode" }, ...modes.map((m) => el("option", { value: m }, m)));
      const apply = el("button", { type: "button", className: "primary" }, "Set mode");
      apply.onclick = () => run(select.value, false);
      show(
        el("p", { className: "muted" }, "This project has no mode yet. Pick one: whystack mode writes the pick in .whystack/config.toml, writes .claude/settings.local.json and .codex/config.toml in the project, and adds MCP servers to Claude."),
        el("div", { className: "button-row" }, select, apply),
      );
    })
    .catch((error) => show(el("p", { className: "warn" }, `Cannot read the mode: ${error.message}`)));
  return [el("h2", {}, "Mode"), holder];
}

// Five small boxes that show the share of lines put in (green) and taken out (red), as GitHub shows a diff stat.
function diffStat(added, removed) {
  const total = added + removed;
  const green = total ? Math.round((added / total) * 5) : 0;
  const red = total ? Math.min(5 - green, Math.max(removed ? 1 : 0, Math.round((removed / total) * 5))) : 0;
  return el("span", { className: "diff-stat", ariaHidden: "true" },
    ...Array.from({ length: 5 }, (_, i) => el("span", { className: i < green ? "add" : i < green + red ? "del" : "" })));
}

// The rows of one diff, each as a function that makes the row, so a long diff makes only the rows that show. The
// --- and +++ lines go, because the header names the file. Each hunk gets a band with
// the line range, and each line gets its old and new line numbers, a sign, and its text.
function diffRows(text) {
  let old = 0;
  let now = 0;
  const rows = [];
  for (const line of text.replace(/\n$/, "").split("\n")) {
    if (/^(---|\+\+\+) /.test(line)) continue;
    const hunk = line.match(/^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@(.*)/);
    if (hunk) {
      old = Number(hunk[1]);
      now = Number(hunk[3]);
      const count = Number(hunk[4] ?? 1);
      const range = count ? `Lines ${now} to ${now + count - 1}` : "No lines";
      rows.push(() => el("div", { className: "diff-row diff-hunk" }, el("span", { className: "diff-hunk-text" }, range, el("span", { className: "diff-hunk-raw" }, line.split(" @@")[0] + " @@"))));
      if (old === 0) old = 1;
      if (now === 0) now = 1;
      continue;
    }
    const kind = line[0] === "+" ? "add" : line[0] === "-" ? "del" : "same";
    const num = (n) => el("span", { className: "diff-num", ariaHidden: "true" }, n ? String(n) : "");
    const said = kind === "add" ? "Added: " : kind === "del" ? "Removed: " : "";
    const [a, b] = [kind === "add" ? 0 : old, kind === "del" ? 0 : now];
    rows.push(() => el("div", { className: `diff-row diff-${kind}` },
      num(a), num(b),
      el("span", { className: "diff-sign", ariaHidden: "true" }, kind === "add" ? "+" : kind === "del" ? "\u2212" : ""),
      el("span", { className: "diff-text" }, said ? el("span", { className: "visually-hidden" }, said) : null, line.slice(1) || " ")));
    if (kind !== "add") old += 1;
    if (kind !== "del") now += 1;
  }
  // The width of the widest line number, so each number column fits it.
  rows.digits = String(Math.max(old, now)).length;
  return rows;
}

// A long diff shows its first rows only, so the page stays fast. A button adds the rest on request.
const DIFF_ROWS = 400;

// One file of a diff: a header with the path, its status, and the count of lines, then the rows.
function diffFile(change, index) {
  const rows = diffRows(change.diff);
  const body = el("div", { className: "diff", role: "region", ariaLabel: `Diff of ${change.path}`, tabIndex: 0, style: `--digits: ${rows.digits}ch` }, ...rows.slice(0, DIFF_ROWS).map((row) => row()));
  const more = rows.length > DIFF_ROWS
    ? el("button", { type: "button", className: "small diff-more", onclick: () => {
      body.append(...rows.slice(DIFF_ROWS).map((row) => row()));
      more.remove();
    } }, `Show ${rows.length - DIFF_ROWS} more lines`)
    : null;
  return el("details", { className: "diff-file", open: true, id: `diff-${index}` },
    el("summary", {},
      icon("chevron"),
      el("span", { className: "diff-path" }, change.path),
      badge(change.status),
      el("span", { className: "diff-count" },
        el("span", { className: "diff-plus" }, `+${change.added}`), " ",
        el("span", { className: "diff-minus" }, `\u2212${change.removed}`),
        el("span", { className: "visually-hidden" }, ` lines: ${change.added} in, ${change.removed} out`),
        diffStat(change.added, change.removed))),
    body, more);
}

// The list of changed files above the diff, as GitHub shows it. A click on a file opens its diff and goes to it.
function diffIndex(changes) {
  return el("ul", { className: "diff-index" }, ...changes.map((c, i) => el("li", {},
    el("a", { href: `#diff-${i}`, onclick: (event) => {
      event.preventDefault();
      const file = document.getElementById(`diff-${i}`);
      if (!file) return;
      file.open = true;
      file.scrollIntoView({ block: "start" });
      file.querySelector("summary").focus();
    } }, el("span", { className: `diff-index-mark ${c.status === "new" ? "add" : c.status === "deleted" ? "del" : "mod"}`, ariaHidden: "true" }, c.status === "new" ? "+" : c.status === "deleted" ? "\u2212" : "\u00b1"), el("code", {}, c.path)),
    el("span", { className: "diff-count" }, el("span", { className: "diff-plus" }, `+${c.added}`), " ", el("span", { className: "diff-minus" }, `\u2212${c.removed}`),
      diffStat(c.added, c.removed)))));
}

// The Apply page of Pick a mode keeps the body of its Apply here, by project, so the preview page runs the same mode.
const previews = new Map();
// The link to the preview of Apply in a project. With a body, it keeps the body for the page first, and back, which
// opens the Apply page again.
export function previewHref(dir, body, back) {
  const href = `${projectHref(dir)}/preview`;
  if (body) {
    previews.set(dir, { body, back });
    // A link to the page that is open now changes no hash, so the page draws again here, with a new dry run.
    if (location.hash === href) setTimeout(() => window.dispatchEvent(new Event("redraw")));
  }
  return href;
}

// The stamp of the last preview in a project when it had this body. Apply sends it, and stops when its change is not
// the change of the preview.
export function previewStamp(dir, body) {
  const seen = previews.get(dir);
  return seen?.stamp && seen.shown === JSON.stringify(body) ? seen.stamp : null;
}

// After Apply, the preview shows an old change, so the next Apply sends no stamp of it.
export function forgetPreview(dir) {
  const seen = previews.get(dir);
  if (seen) delete seen.stamp;
}

// The last diff of whystack mode in this project. The app keeps it in memory, from the run until the app stops.
// With focus, the section shows even with no diff, and takes the focus, because the page opened for it.
// With preview, it shows the diff that Apply will make, from a dry run that changes nothing.
function changesSection(dir, focus, preview = false) {
  const heading = el("h2", { id: "changes", tabIndex: -1 }, preview ? "Preview of whystack mode" : "Changes from whystack mode");
  const holder = el("section", { className: "changes", hidden: !focus }, heading, el("p", { className: "muted" }, "Reading the changes."));
  const { body, back } = previews.get(dir) ?? {};
  const read = !preview
    ? getJson(`api/project/changes?dir=${encodeURIComponent(dir)}`)
    : body
      ? postJson("api/use/preview", body)
      : Promise.reject(new Error("The page has no mode to preview. Open Pick a mode, then press Full diff again."));
  // A preview says first, in its own box, that nothing changed yet.
  const notice = preview
    ? el("p", { className: "journey-warn", role: "note" }, el("strong", {}, "Nothing has changed yet. "),
      `This is what Apply will change when it runs ${body?.role ?? "the mode"}${body?.yesFor ? " with Merge" : body?.onlyMode ? " with Override" : ""}. `,
      back ? el("button", { type: "button", className: "small", onclick: back }, "Back to Apply") : null)
    : null;
  read
    .then((data) => {
      const notes = preview ? dryNotes(data.output || "") : [];
      const seen = preview && previews.get(dir);
      if (seen && data.stamp) Object.assign(seen, { stamp: data.stamp, shown: JSON.stringify(body) });
      if (!data.changes.length) {
        holder.replaceChildren(heading, ...(notice ? [notice] : []), ...notes, el("p", { className: "muted" }, preview ? "Apply changes no file here." : "whystack mode changed no file here since the app started."));
        return;
      }
      const when = preview ? "" : new Date(data.at * 1000).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
      const added = data.changes.reduce((n, c) => n + c.added, 0);
      const removed = data.changes.reduce((n, c) => n + c.removed, 0);
      holder.hidden = false;
      const files = data.changes.map(diffFile);
      const toggle = el("button", { type: "button", className: "small", onclick: () => {
        const open = files.some((f) => !f.open);
        for (const f of files) f.open = open;
        toggle.textContent = open ? "Close all" : "Open all";
      } }, "Close all");
      const fileCount = `${data.changes.length} ${data.changes.length === 1 ? "file" : "files"}`;
      holder.replaceChildren(heading, ...(notice ? [notice] : []), ...notes,
        el("div", { className: "diff-head" },
          el("p", { className: "muted small-text" }, preview ? `Apply will change ${fileCount}: ` : `The last run at ${when} changed ${fileCount}: `,
            el("span", { className: "diff-plus" }, `${added} lines in`), ", ", el("span", { className: "diff-minus" }, `${removed} out`),
            ". The diff hides each env and header value of an MCP server."),
          toggle),
        diffIndex(data.changes),
        ...files);
    })
    .catch((error) => {
      holder.hidden = false;
      holder.replaceChildren(heading, el("p", { className: "warn" }, `Cannot read the changes: ${error.message}`), ...(notice ? [notice] : []));
    })
    .finally(() => {
      if (focus && holder.isConnected) {
        heading.scrollIntoView({ block: "start" });
        heading.focus({ preventScroll: true });
      }
    });
  return holder;
}

// What the dry run says beside the diff: the plugins that Apply installs, which no file diff shows, and each warning,
// such as an MCP server that Claude refuses. A real run says the same.
function dryNotes(output) {
  const lines = output.split("\n").map((line) => line.replace(/^whystack: /, ""));
  const plugins = lines.map((line) => line.match(/^would install the plugins of this mode[^:]*:\s*(.+)$/)?.[1]).filter(Boolean);
  const warned = lines.filter((line) => /^warning: |^Claude did not /.test(line)).map((line) => line.replace(/^warning: /, ""));
  return [
    ...plugins.map((names) => el("p", { className: "journey-warn" }, el("strong", {}, "Apply also installs plugins: "),
      `${names.trim().split(/\s+/).join(", ")}, in Claude and Codex, turned off outside this project. The diff shows only their settings.`)),
    ...warned.map((text) => el("p", { className: "journey-warn" }, el("strong", {}, "Warning: "), `${text.charAt(0).toUpperCase()}${text.slice(1)}.`)),
  ];
}

export function projectAtPage(dir, { changes = false, preview = false } = {}) {
  const name = dir.split("/").filter(Boolean).at(-1) ?? dir;
  return [
    el("h1", {}, name),
    el("p", { className: "muted" }, dir),
    ...modeSection(dir),
    changesSection(dir, changes || preview, preview),
    ...projectTools(dir),
    el("h2", {}, "Agent setup"),
    el("p", { className: "muted small-text" }, "Only the files that set up agents: AGENTS.md, CLAUDE.md, .mcp.json, and the .claude, .codex, .agents, .cursor, and .gemini folders. Edit, make, or delete them here. The page never shows a file that looks like a secret. In the list, the arrow keys move between files and open or close folders."),
    explorer(dir),
  ];
}

// First run: save each workspace folder. A folder that does not exist yet stops nothing.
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
