import { el, icon, badge, getJson, postJson, pre } from "./dom.js";
import { projectTools } from "./toolswitch.js";
import { forgetWorkspaces, projectHref, projectModeHref } from "./workspaces.js";
import { explorer } from "./explorer.js";
import { projects } from "./sources.js";
export { forgetWorkspaces, projectHref, projectModeHref, saveWorkspaces, workspaceAdder, workspacesSection } from "./workspaces.js";
export { explorer } from "./explorer.js";
export { folderPicker } from "./folderpicker.js";

export const approvalSum = (output) => output.match(/^whystack: approval: ([0-9a-f]+)$/m)?.[1] ?? null;
export async function approvalFor(dir, role) {
  const check = await postJson("api/use", { dir, role, check: true });
  const sum = approvalSum(check.output || "");
  if (!sum) throw new Error(`whystack gave no approval sum. ${check.output || ""}`.trim());
  return sum;
}
export function approvalFiles(output) {
  return [...new Set(output.split("\n").map((line) => line.match(/^whystack: approve: (.+)$/)?.[1].trim()).filter(Boolean))];
}
function modeSection(dir) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the mode."));
  const status = el("p", { role: "status" });
  const trustBox = el("input", { type: "checkbox" });
  const show = (...nodes) => holder.replaceChildren(...nodes, status);
  const run = async (role, yesFor = null) => {
    status.textContent = `Running whystack mode ${role}.`;
    try {
      const result = await postJson("api/use", { dir, role, trustCodex: trustBox.checked, ...(yesFor ? { yesFor } : {}) });
      if (result.ok) {
        projects.forget();
        forgetWorkspaces();
      }
      const output = result.output || "";
      const files = approvalFiles(output);
      const asks = !result.ok && !yesFor && (files.length > 0 || /--yes/.test(output));
      const named = files.join(" and ") || "the files that whystack names below";
      const sum = asks ? await approvalFor(dir, role) : null;
      const again = el("button", { type: "button" }, `I read ${named}. Apply it`);
      again.onclick = () => run(role, sum);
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
      const project = data.projects.find((p) => p.dir === dir);
      if (project) {
        return show(el("p", {}, `This project uses the mode ${project.role}. `, el("a", { href: projectModeHref(dir) }, "Change it on its project page")));
      }
      const modes = data.roles.filter((r) => r !== "none");
      const select = el("select", { ariaLabel: "Mode" }, el("option", { value: "", selected: true, disabled: true }, "Pick a mode"), ...modes.map((m) => el("option", { value: m }, m)));
      const apply = el("button", { type: "button", className: "primary", disabled: true }, "Set mode");
      select.onchange = () => { apply.disabled = !select.value; };
      apply.onclick = () => run(select.value);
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
