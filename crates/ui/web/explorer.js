import { el, icon, getJson, postJson, toast } from "./dom.js";
import { message, say, saveKey, draftArea, dropDraft, saveWhenChanged, savedAs, toDisk } from "./edit.js";

export function buildTree(paths) {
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
export function treeNodes(node, depth, open, opened = null, base = "") {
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
export function treeKeys(tree) {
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
  return rove;
}
export function explorer(dir) {
  const tree = el("nav", { className: "explorer-tree", ariaLabel: "Agent setup files" });
  const viewer = el("section", { className: "explorer-view", ariaLabel: "File", tabIndex: 0 }, el("p", { className: "muted" }, "Pick a file."));
  const reading = el("p", { className: "visually-hidden", role: "status" });
  let current = null;
  let ticket = 0;
  const rove = treeKeys(tree);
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
