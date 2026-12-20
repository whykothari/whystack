import { openIn } from "./openin.js";
import { agentPage, instructionsWarning } from "./agentsetup.js";
import { el, icon, badge, getJson, postJson, pre, openInspector, field } from "./dom.js";
import { projectTools } from "./toolswitch.js";
import { forgetWorkspaces, projectHref, projectModeHref, workspacesSection } from "./workspaces.js";
import { explorer } from "./explorer.js";
import { projects } from "./sources.js";
export { projectHref, saveWorkspaces, workspaceAdder } from "./workspaces.js";
export { folderPicker } from "./folderpicker.js";

export const approvalSum = (output) => output.match(/^whystack: approval: ([0-9a-f]+)$/m)?.[1] ?? null;
async function approvalFor(dir, role) {
  const check = await postJson("api/use", { dir, role, check: true });
  const sum = approvalSum(check.output || "");
  if (!sum) throw new Error(`whystack gave no approval sum. ${check.output || ""}`.trim());
  return sum;
}
export function approvalFiles(output) {
  return [...new Set(output.split("\n").map((line) => line.match(/^whystack: approve: (.+)$/)?.[1].trim()).filter(Boolean))];
}
function modeFiles(agents = []) {
  const files = new Set(agents.filter((a) => a.writer).flatMap((a) => a.files.map((f) => f.path)));
  return files.size ? [...files].join(", ") : "none, because no connected agent takes a mode";
}
function changeRole(project, role, rerender, asked = null) {
  const yes = asked?.files ?? false;
  const run = el("button", { type: "button", className: "primary" }, `Run whystack mode ${role}${yes ? " --yes" : ""}`);
  const trustBox = el("input", { type: "checkbox", checked: Boolean(asked?.trust) });
  const codexFiles = Array.isArray(yes) ? yes.filter((f) => f.endsWith(".codex/config.toml")) : [];
  const trustNote = codexFiles.length
    ? el("p", { className: "warn", hidden: !trustBox.checked }, `It trusts the repo in Codex, so Codex reads every key in ${codexFiles.join(" and ")}.`)
    : null;
  trustBox.onchange = () => trustNote && (trustNote.hidden = !trustBox.checked);
  run.onclick = async () => {
    openInspector("Change mode", el("p", { className: "muted" }, `Running whystack mode ${role}.`));
    try {
      const result = await postJson("api/use", { dir: project.dir, role, trustCodex: trustBox.checked, ...(asked ? { yesFor: asked.sum } : {}) });
      const output = result.output || "";
      const files = approvalFiles(output);
      const asks = !result.ok && !yes && (files.length > 0 || /--yes/.test(output));
      const sum = asks ? await approvalFor(project.dir, role) : null;
      const again = el("button", { type: "button" }, `I read ${files.join(" and ") || "the files"}. Apply it`);
      again.onclick = () => changeRole(project, role, rerender, { files, sum, trust: trustBox.checked });
      openInspector("Change mode",
        el("p", { className: result.ok ? "" : "warn" }, result.ok ? "Done. Start a new agent session in the project."
          : asks ? `The repo has ${files.join(" and ") || "a file that whystack names below"}, so it can come from someone else. Read it in the project first.` : "whystack mode failed."),
        pre(result.output || "(no output)"),
        asks ? again : null);
      projects.forget();
      forgetWorkspaces();
      if (!asks) rerender();
    } catch (error) {
      openInspector("Change mode", el("p", { className: "warn" }, error.message));
      projects.forget();
      forgetWorkspaces();
      rerender();
    }
  };
  openInspector(
    "Change mode",
    field("Project", project.dir),
    field("Now", project.role),
    field("New", role),
    el("p", { className: "warn" }, role === "none"
      ? "This removes what whystack mode wrote: the Claude plugins, the MCP servers, and the Codex config of the project."
      : `This writes the pick in .whystack/config.toml and the agent files in the project: ${modeFiles(project.agents)}.`),
    yes ? el("p", { className: "warn" }, [
      "With --yes, whystack applies the file that the repo has.",
      Array.isArray(yes) && yes.some((f) => f.endsWith(".whystack/config.toml")) ? `It applies every key in ${yes.filter((f) => f.endsWith(".whystack/config.toml")).join(" and ")}.` : "",
    ].filter(Boolean).join(" ")) : null,
    trustNote,
    role === "none" ? null : el("label", { className: "small-text" }, trustBox, " Trust this project in Codex. Codex then reads its .codex files and runs their hooks and MCP servers."),
    run,
  );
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
  const href = `${projectHref(dir)}/files/preview`;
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
function changesSection(dir, preview = false) {
  const heading = el("h2", { id: "changes", tabIndex: -1 }, preview ? "Preview of whystack mode" : "Changes from whystack mode");
  const holder = el("section", { className: "changes" }, heading, el("p", { className: "muted" }, "Reading the changes."));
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
      holder.replaceChildren(heading, el("p", { className: "warn" }, `Cannot read the changes: ${error.message}`), ...(notice ? [notice] : []));
    })
    .finally(() => {
      if (preview && holder.isConnected) {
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

function modePicker({ dir, mode, picked, agents }, refresh) {
  const role = mode || "none";
  const controls = el("div", { className: "button-row" }, "Reading the modes.");
  projects.get().then(({ roles }) => {
    const names = new Set(["none", ...roles, role]);
    const select = el("select", { ariaLabel: "Mode" }, ...Array.from(names, (name) =>
      el("option", { value: name, selected: name === role }, name)));
    const apply = el("button", { type: "button", className: "primary", disabled: true,
      onclick: () => changeRole({ dir, role, agents }, select.value, refresh) }, "Change mode");
    select.onchange = () => { apply.disabled = select.value === role; };
    controls.replaceChildren(select, apply);
  }).catch((error) => {
    projects.forget();
    controls.replaceChildren(el("p", { className: "warn" }, error.message));
  });
  return el("section", {}, el("h2", {}, "Mode"), controls,
    picked && picked !== role ? el("p", { className: "warn" },
      `.whystack/config.toml picks ${picked}, but the project uses ${role}. Pick ${picked} and click Change mode to apply it.`) : null);
}

function agentRow(agent, base) {
  const href = `${base}/setup/${encodeURIComponent(agent.id)}`;
  const files = agent.files.filter((f) => f.exists).map((f) => f.path).join(", ");
  const set = agent.state === "set";
  const action = !agent.writer ? "View" : set ? "Open" : "Set up";
  const state = set ? badge("set up", "on") : agent.state === "partly" ? badge("partly set up", "warning") : badge("not set up");
  const row = el("div", { className: "role-row" },
    el("span", { className: "role-name" }, el("span", { className: "role-line" }, el("a", { className: "role-open", href }, agent.name)),
      el("span", { className: "role-about" }, files || "No agent files in this project")),
    el("span", {}, state),
    el("a", { href, className: action === "Set up" ? "button primary" : "button quiet", ariaLabel: `${action} ${agent.name}` }, action));
  row.onclick = (event) => { if (!event.target.closest("a")) location.hash = href; };
  return row;
}

function tabBody(project, base, tab, model, refresh) {
  const { dir, name, mode, worktrees, instructions, agents } = project;
  const note = (text) => el("p", { className: "muted small-text" }, text);
  switch (tab) {
    case "worktrees":
      return [note(`Git worktrees of ${name}. Each worktree has its own agent setup and can have its own mode.`),
        el("div", { className: "rows" }, ...worktrees.map((tree) =>
          el("a", { className: "row", href: `${base}/worktrees/${encodeURIComponent(tree.name)}` },
            el("div", { className: "role-name" }, tree.name, note(tree.dir)))))];
    case "plugins":
      return projectTools(dir);
    case "skills": {
      if (!mode) return [note("This project has no mode.")];
      if (!model) return [note("Reading the repo.")];
      const role = model.roles.find((r) => r.configs.some((c) => c.name === mode));
      if (!role) return [note(`No role found for ${mode}.`)];
      return [el("h2", {}, `Skills of ${role.name} (${role.skills.length})`),
        el("div", { className: "chips" }, ...role.skills.map((s) => el("span", { className: "chip static" }, s.name)))];
    }
    case "files":
      return [note("Only the files that set up agents. Edit, make, or delete them here."), explorer(dir), changesSection(dir)];
    default:
      return [modePicker(project, refresh), instructionsWarning(dir, instructions, refresh), el("h2", {}, "Agents"),
        note(agents.length ? "Agents connected on the Providers page. Open one to set it up in this project." : "No agents connected on the Providers page."),
        agents.length ? el("div", { className: "role-list agent-rows" }, el("div", { className: "role-family" }, ...agents.map((agent) => agentRow(agent, base)))) : null];
  }
}

function projectPage(project, base, parent, tab, detail, model, refresh) {
  if (tab === "setup" && detail) return agentPage(project, detail, base, refresh);
  const tabs = [["setup", "Setup"], ["plugins", "Plugins"], ["skills", "Skills"], ["files", "Files"]];
  const count = project.worktrees.length;
  if (!parent && count) tabs.splice(1, 0, ["worktrees", `Worktrees (${count})`]);
  if (!tabs.some(([id]) => id === tab)) tab = "setup";
  const nav = el("nav", { className: "tabs", ariaLabel: "Project" }, ...tabs.map(([id, label]) =>
    el("a", { href: `${base}/${id}`, className: tab === id ? "tab active" : "tab", ariaCurrent: tab === id ? "page" : null }, label)));
  nav.style.flexWrap = "wrap";
  const { controls, error } = openIn(project.dir);
  return [el("div", { className: "skill-head" },
    el("div", { className: "mode-title" }, el("h1", {}, project.name), parent ? badge(`worktree of ${parent}`) : null,
      project.mode ? badge(project.mode, "type") : badge("no mode")),
    controls), error,
    el("p", { className: "muted" }, project.dir), nav, ...tabBody(project, base, tab, model, refresh)];
}

export function projectRoute(parts, trail, model, rerender) {
  if (!parts[1]) return { crumbs: trail, nodes: workspacesSection(rerender) };
  if (["at", "mode"].includes(parts[1]) && parts[2]) {
    const dir = decodeURIComponent(parts[2]);
    const suffix = { changes: "/files", preview: "/files/preview" }[parts[3]];
    location.replace(suffix ? projectHref(dir) + suffix : projectModeHref(dir));
    return { crumbs: trail, nodes: [] };
  }
  const dir = decodeURIComponent(parts[1]);
  const root = projectHref(dir);
  const name = dir.split("/").filter(Boolean).at(-1) ?? dir;
  const crumbs = [...trail, { label: name, href: root }];
  const tree = parts[2] === "worktrees" && parts[3] ? decodeURIComponent(parts[3]) : null;
  const base = tree ? `${root}/worktrees/${encodeURIComponent(tree)}` : root;
  if (tree) crumbs.push({ label: "Worktrees", href: root + "/worktrees" }, { label: tree, href: base });
  const [tab, detail] = parts.slice(tree ? 4 : 2).map(decodeURIComponent);
  if (tab === "files" && detail === "preview" && !tree) {
    crumbs.push({ label: "Preview", href: location.hash });
    return { crumbs, nodes: [el("h1", {}, name), el("p", { className: "muted" }, dir), changesSection(dir, true)] };
  }
  if (tab === "setup" && detail) crumbs.push({ label: "Setup", href: base + "/setup" }, { label: detail, href: location.hash });
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the project."));
  const read = (path) => getJson(`api/project/setup?dir=${encodeURIComponent(path)}`);
  const refresh = async () => {
    try {
      const main = await read(dir);
      const target = tree && main.worktrees.find((item) => item.name === tree);
      if (tree && !target) throw new Error("No such worktree.");
      const project = target ? await read(target.dir) : main;
      holder.replaceChildren(...projectPage(project, base, tree ? main.name : null, tab, detail, model, refresh).filter(Boolean));
    } catch (error) {
      holder.replaceChildren(el("p", { className: "warn" }, error.message));
    }
  };
  refresh();
  return { crumbs, nodes: [holder] };
}
