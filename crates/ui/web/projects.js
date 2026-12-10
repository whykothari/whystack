import { el, icon, badge, getJson, postJson, toast, pre } from "./dom.js";
import { projectTools } from "./toolswitch.js";
import { message, say, saveKey, draftArea, dropDraft, saveWhenChanged, savedAs, toDisk } from "./edit.js";

let workspaces = null;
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

function tag(svg, name) {
  svg.classList.add(name);
  return svg;
}

function treeNodes(node, depth, open, opened = null, base = "") {
  const pad = `padding-left:${8 + depth * 14}px`;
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
      const button = el("button", { type: "button", className: "tree-item", style: filePad, title: file.path, ariaLabel: file.path }, icon("file"), file.name);
      button.dataset.path = file.path;
      button.onclick = (event) => open(file.path, event.detail === 0);
      return button;
    }),
  ];
}

const USE_FILES = [".claude/settings.local.json", ".codex/config.toml"];

const TEMPLATES = [
  { path: "AGENTS.md", label: "AGENTS.md: rules for every agent", text: "# Agent rules\n\nWrite the rules for agents in this project here.\n" },
  { path: "CLAUDE.md", label: "CLAUDE.md: Claude reads AGENTS.md", text: "@AGENTS.md\n" },
  { path: ".mcp.json", label: ".mcp.json: MCP servers for the project", text: "{\n  \"mcpServers\": {}\n}\n" },
  { path: ".claude/settings.json", label: ".claude/settings.json: Claude settings to commit", text: "{}\n" },
  { path: "", label: "Another file", text: "" },
];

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

function fileEditor(dir, file, reload) {
  const key = `project:${dir}:${file.path}`;
  const status = message();
  const area = draftArea(key, file.text, `Text of ${file.path}`, 20, status);
  area.classList.add("explorer-edit");
  const save = el("button", { type: "button" }, "Save");
  saveWhenChanged(area, save);
  save.onclick = async () => {
    if (save.ariaDisabled === "true") return;
    save.ariaDisabled = "true";
    say(status, "Saving.");
    try {
      const sent = toDisk(area);
      await postJson("api/project/write", { dir, path: file.path, text: sent });
      savedAs(area, sent);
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

export function explorer(dir) {
  const tree = el("nav", { className: "explorer-tree", ariaLabel: "Agent setup files" });
  const viewer = el("section", { className: "explorer-view", ariaLabel: "File", tabIndex: 0 }, el("p", { className: "muted" }, "Pick a file."));
  const reading = el("p", { className: "visually-hidden", role: "status" });
  let current = null;
  let ticket = 0;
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
      if (item.dataset.path === path) for (let up = item.closest("details"); up; up = up.parentElement.closest("details")) up.open = true;
    }
    rove(tree.querySelector("button.tree-item.active") ?? tree.querySelector(".tree-new"));
  };
  const open = async (path, focus = false) => {
    current = path;
    const mine = ++ticket;
    mark(path);
    viewer.replaceChildren(el("div", { className: "explorer-path" }, path));
    viewer.ariaBusy = "true";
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
  const showNew = (focus = true) => {
    ticket++;
    mark(null);
    viewer.ariaBusy = "false";
    if (focus) reading.textContent = "";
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
  function load(openPath) {
    let said = false;
    const slow = setTimeout(() => {
      said = true;
      if (!tree.querySelector("button")) tree.replaceChildren(el("p", { className: "muted small-text" }, "Reading the agent setup."));
      else tree.querySelector(".tree-new")?.after(el("p", { className: "meta tree-reading" }, "Reading the agent setup."));
      reading.textContent = "Reading the agent setup.";
    }, 500);
    getJson(`api/project/tree?dir=${encodeURIComponent(dir)}`)
      .then((data) => {
        clearTimeout(slow);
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
        const shown = (p) => !opened || p.split("/").slice(0, -1).every((_, i, parts) => opened.has(parts.slice(0, i + 1).join("/")));
        const pick = (list) => list.find((p) => /(^|\/)(AGENTS|CLAUDE)\.md$/.test(p)) ?? list[0];
        const first = (openPath && data.files.includes(openPath) ? openPath : null)
          ?? pick(data.files.filter(shown)) ?? pick(data.files);
        open(first, first === openPath);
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

export function approvalFiles(output) {
  return [...new Set(output.split("\n").map((line) => line.match(/^whystack: approve: (.+)$/)?.[1].trim()).filter(Boolean))];
}

function modeSection(dir) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the mode."));
  const status = el("p", { role: "status" });
  const trustBox = el("input", { type: "checkbox" });
  const show = (...nodes) => holder.replaceChildren(...nodes, status);
  const run = async (role, yes) => {
    status.textContent = `Running whystack mode ${role}.`;
    try {
      const result = await postJson("api/use", { dir, role, yes, trustCodex: trustBox.checked });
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
        el("label", { className: "small-text" }, trustBox, " Trust this project in Codex. Codex then reads its .codex files and runs their hooks and MCP servers."),
      );
    })
    .catch((error) => show(el("p", { className: "warn" }, `Cannot read the mode: ${error.message}`)));
  return [el("h2", {}, "Mode"), holder];
}

function diffStat(added, removed) {
  const total = added + removed;
  const green = total ? Math.round((added / total) * 5) : 0;
  const red = total ? Math.min(5 - green, Math.max(removed ? 1 : 0, Math.round((removed / total) * 5))) : 0;
  return el("span", { className: "diff-stat", ariaHidden: "true" },
    ...Array.from({ length: 5 }, (_, i) => el("span", { className: i < green ? "add" : i < green + red ? "del" : "" })));
}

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
  rows.digits = String(Math.max(old, now)).length;
  return rows;
}

const DIFF_ROWS = 400;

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

const previews = new Map();
export function previewHref(dir, body, back) {
  const href = `${projectHref(dir)}/preview`;
  if (body) {
    previews.set(dir, { body, back });
    if (location.hash === href) setTimeout(() => window.dispatchEvent(new Event("redraw")));
  }
  return href;
}

export function previewStamp(dir, body) {
  const seen = previews.get(dir);
  return seen?.stamp && seen.shown === JSON.stringify(body) ? seen.stamp : null;
}

export function forgetPreview(dir) {
  const seen = previews.get(dir);
  if (seen) delete seen.stamp;
}

function changesSection(dir, focus, preview = false) {
  const heading = el("h2", { id: "changes", tabIndex: -1 }, preview ? "Preview of whystack mode" : "Changes from whystack mode");
  const holder = el("section", { className: "changes", hidden: !focus }, heading, el("p", { className: "muted" }, "Reading the changes."));
  const { body, back } = previews.get(dir) ?? {};
  const read = !preview
    ? getJson(`api/project/changes?dir=${encodeURIComponent(dir)}`)
    : body
      ? postJson("api/use/preview", body)
      : Promise.reject(new Error("The page has no mode to preview. Open Pick a mode, then press Full diff again."));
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

function plural(n, word) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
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
    };
    list.append(item);
    say("");
    relabel();
  };
  let relabel = () => {};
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
  return { node: el("div", { className: "folder-picker" }, list, controls, status), paths: () => [...paths] };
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
