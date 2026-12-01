// The manage view: the links of this computer and tools, the projects that use a role, skill usage, commands, and the first-run setup.

import { el, icon, badge, pre, field, getJson, postJson, openInspector, closeInspector, focusLost, toast, keepFocus, announce, shortVersion } from "./dom.js";
import { explorer, saveWorkspaces, approvalFiles } from "./projects.js";
import { enqueue, updateControl, resumeRun, onRun, updatedSoFar, via, commandTip, chip, change, kind, changelogLink, sort, fullName, unreadVersion } from "./updaterun.js";

const STATE = {
  ok: ["ok", "on"],
  missing: ["missing", "warning"],
  broken: ["broken", "warning"],
  file: ["real file", "warning"],
  other: ["links elsewhere", "warning"],
};

function stateBadge(state) {
  const [text, tone] = STATE[state] ?? [state, "muted"];
  return badge(text, tone);
}

function plural(n, word) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}

function stat(value, label) {
  const text = typeof value === "number" ? value.toLocaleString() : String(value);
  return el("div", { className: "stat" }, el("b", {}, text), el("span", { className: "muted" }, label));
}

// Each area reads its data once. A button on the page reads it again.
function cached(url) {
  let promise = null;
  return {
    get: () => (promise ??= getJson(url)),
    forget: () => (promise = null),
    refresh: () => keepOnFail(getJson(url), (next) => (promise = next)),
  };
}

// A read that fails keeps the old data, so the page and its retry button stay.
function keepOnFail(next, keep) {
  return next.then((data) => {
    keep(next);
    return data;
  });
}

// The first read gives the saved copy at once. Each later read asks again.
function savedFirst(url) {
  let promise = null;
  let fresh = false;
  return {
    get: () => (promise ??= getJson(fresh ? `${url}?fresh=1` : url)),
    forget: () => {
      promise = null;
      fresh = true;
    },
    refresh: () => {
      fresh = true;
      return keepOnFail(getJson(`${url}?fresh=1`), (next) => (promise = next));
    },
  };
}

// A saved copy shows at once. The page then asks again and draws the new data.
// A failed fresh read keeps the saved copy on the page, with its time and the Read again button.
function freshAfterSaved(data, source, rerender) {
  if (!data.cached) return;
  const read = (tries) => source.refresh().then(rerender, (error) => {
    // A dev server that restarts after a code change stops the read. One more try a little later covers that.
    if (tries > 1) setTimeout(() => read(tries - 1), RETRY_WAIT);
    else toast(`Could not read again: ${sentence(error.message)} The page shows the saved copy.`);
  });
  read(2);
}

const RETRY_WAIT = 3000;

// An error as one sentence, such as "Failed to fetch.", so the next sentence of a notice starts clean.
const sentence = (text) => `${text}`.replace(/\.?$/, ".");

const mac = cached("api/mac");
const projects = cached("api/projects");
const usage = savedFirst("api/usage");
const providers = savedFirst("api/providers");

// The title can come from the data, as for a project page.
function asyncArea(source, title, line, build, rerender) {
  // One h1 for the life of the page, so the focus stays on it when the data comes in.
  const h1 = el("h1");
  const head = (data) => {
    h1.textContent = typeof title === "function" ? title(data) : title;
    // A page with no title, such as a tab in the Usage modal, has no h1: the tab already names it.
    return [title ? h1 : null, line ? el("p", { className: "muted" }, line) : null];
  };
  // One status line for the life of the page, so a screen reader hears each read and each failure (WCAG 4.1.3).
  const status = el("p", { className: "muted", role: "status" }, "Reading this computer.");
  const holder = el("div", {}, ...head(null), status);
  const fill = (...nodes) => {
    keepFocus(holder, () => holder.replaceChildren(...nodes.filter(Boolean)));
    focusLost();
  };
  // A late answer draws the page again only while this page is still open, so it does not reset another page.
  const redraw = () => holder.isConnected && rerender();
  // A failed read offers a new try in place. forget() drops the failed answer, so the next read asks again.
  const retry = el("button", { type: "button" }, icon("sync"), "Try again");
  const read = () => source.get()
    .then((data) => {
      const onRetry = document.activeElement === retry;
      fill(...head(data), ...build(data, redraw, reload));
      if (onRetry && title) {
        h1.tabIndex = -1;
        h1.focus();
      }
    })
    .catch((error) => {
      status.className = "warn";
      status.textContent = error.message;
      retry.ariaDisabled = null;
      if (!retry.isConnected) fill(...head(null), status, el("div", { className: "button-row" }, retry));
    });
  // A new read in place. It draws only this page, so an open inspector stays open.
  // A failed read keeps the rows that the page shows, and a note says what failed.
  const reload = () => source.refresh().then(
    (data) => fill(...head(data), ...build(data, redraw, reload)),
    (error) => toast(`The page could not read again: ${error.message}`));
  retry.onclick = () => {
    if (retry.ariaDisabled === "true") return;
    retry.ariaDisabled = "true";
    status.className = "muted";
    status.textContent = "Reading again.";
    source.forget();
    read();
  };
  read();
  return [holder];
}

// The old data stays on the page while the new data loads, so the button and the focus stay (WCAG 2.4.3).
function again(source, rerender, label = "Read again", className = "") {
  const button = el("button", { type: "button", className }, icon("sync"), label);
  button.dataset.again = label;
  // aria-disabled, not disabled, so the focus stays on the button during the read.
  button.onclick = async () => {
    if (button.ariaDisabled === "true") return;
    button.ariaDisabled = "true";
    button.lastChild.textContent = "Reading…";
    announce("Reading again.");
    const error = await source.refresh().then(() => null, (e) => e);
    // The button and the new data show the result. Only a failure needs a visible note.
    if (!error) announce("The read is done. The page shows the new data.");
    else toast(`Could not read again: ${sentence(error.message)} The page shows the last copy.`);
    // A page change can keep this button, for example when Usage opens over the page, so it is ready again.
    button.ariaDisabled = "false";
    button.lastChild.textContent = label;
    // A page change removes this button, and a read that ends then does not draw over the new page.
    // Usage opens over the page and keeps it, so the page under Usage gets the new data.
    if (!button.isConnected) return;
    // The focus comes back only when it was still on this button, so a later Tab place is kept.
    const kept = document.activeElement === button || document.activeElement === document.body;
    rerender();
    // The page draws the new data after the read settles, so the focus waits one task.
    if (kept) setTimeout(() => document.querySelector(`button[data-again="${label}"]`)?.focus());
  };
  return button;
}

// --- Commands -------------------------------------------------------------

const COMMANDS = [
  { id: "status", title: "Status", line: "Count the files that changed in the whystack repo on this computer." },
  { id: "log", title: "Changelog", line: "Show what whystack changed on this computer." },
  {
    id: "link",
    title: "Link again",
    line: "Link the agent files and the core skills again, and unpack agents/stack.toml into the Claude and Codex settings. A role is never linked to this computer.",
    confirm: "This changes files in ~/.agents, ~/.claude, and ~/.codex. A real file in the way moves to the whystack backup folder.",
  },
];

async function runCommand(command, onDone) {
  // One status line for the run, so a screen reader hears the result (WCAG 4.1.3). The output goes after it.
  const running = el("p", { className: "muted", role: "status" }, `Running whystack ${command.id}.`);
  const output = el("div");
  openInspector(command.title, running, output);
  let line, tone = "", text = null;
  try {
    const result = await postJson("api/run", { command: command.id });
    line = result.ok ? "Done." : "The command failed.";
    tone = result.ok ? "" : "warn";
    text = result.output || "(no output)";
  } catch (error) {
    line = error.message;
    tone = "warn";
  }
  // The result goes only into this run's own panel. A closed or newer panel stays as it is.
  if (running.isConnected && !running.closest("[hidden]")) {
    running.className = tone;
    running.textContent = line;
    if (text !== null) output.replaceChildren(pre(text));
  }
  onDone?.();
}

function askCommand(command, onDone) {
  if (!command.confirm) return runCommand(command, onDone);
  const yes = el("button", { type: "button", className: "primary" }, `Run whystack ${command.id}`);
  yes.onclick = () => runCommand(command, onDone);
  openInspector(command.title, el("p", {}, command.line), el("p", { className: "warn" }, command.confirm), yes);
}

// ask can hold a command's own confirm step, by its id.
function commandList(onDone, ask = {}) {
  return el("div", { className: "actions" }, ...COMMANDS.map((command) => {
    const button = el("button", { type: "button", className: "action", onclick: () => (ask[command.id] ?? (() => askCommand(command, onDone)))() },
      icon(command.confirm ? "play" : "terminal"), command.title,
      el("span", { className: "muted small-text inline" }, command.line));
    // A stable focus key, so closing the inspector after a refresh brings the focus back to this command.
    button.dataset.focusKey = `command:${command.id}`;
    return button;
  }));
}

// --- This computer -------------------------------------------------------------

// Where a link points today. A row with no link has no now.
function nowText(row) {
  if (row.now) return row.now;
  return row.state === "file" ? "a real file, not a link" : "no link";
}

// What whystack link does to one row. A broken skill link that whystack does not want has an empty role, and link removes it.
function moveText(row) {
  if (row.role === "") return "removed, because its target is gone";
  // whystack link makes no link to a file that the stack does not have.
  if (row.state === "broken" && row.now === row.target) return "left as is, because the file is gone from the repo";
  if (row.state === "file") return `moved to the backup folder, then linked to ${row.target}`;
  return row.target;
}

function linkRows(rows) {
  return el("div", { className: "rows" }, ...rows.map((row) => {
    const ok = row.state === "ok";
    // A row that needs a fix shows where it points now and where whystack link wants it, so you can see what a fix moves.
    const to = ok ? null : el("span", { className: "link-to" },
      el("span", { className: "muted" }, "now"), el("span", {}, nowText(row)),
      el("span", { className: "muted" }, "wants"), el("span", {}, row.role === "" ? "no link" : row.target));
    return el("button", {
      type: "button",
      className: "row link-row",
      onclick: () => openInspector(row.place.split("/").pop(),
        field("On this computer", row.place),
        field(ok ? "Points to" : "Points now to", nowText(row)),
        ok ? null : field("whystack link wants", row.role === "" ? "no link" : row.target),
        field("State", stateBadge(row.state)),
        ok ? null : el("p", { className: "warn" }, "Fix with whystack link to change it. The Fix button lists each change first.")),
    }, el("span", { className: "link-place" }, row.place), stateBadge(row.state), to);
  }));
}

// Fix runs whystack link. First it lists each link that moves, from where to where.
function confirmLink(bad, onDone) {
  const command = COMMANDS.find((c) => c.id === "link");
  const yes = el("button", { type: "button", className: "primary" }, `Run whystack link`);
  yes.onclick = () => runCommand(command, onDone);
  if (!bad.length) return askCommand(command, onDone);
  const moves = el("ul", { className: "moves" }, ...bad.map((row) =>
    el("li", {},
      el("b", {}, row.place),
      el("span", { className: "muted" }, "from"), el("span", {}, nowText(row)),
      el("span", { className: "muted" }, "to"), el("span", {}, moveText(row)))));
  openInspector("Fix with whystack link",
    el("p", {}, `whystack link changes ${plural(bad.length, "link")}:`), moves,
    el("p", { className: "warn" }, command.confirm), yes);
}

export function macArea(rerender) {
  return asyncArea(mac, "This computer", "The links that whystack link made, the tools it needs, and the repo on this computer.", (data, redraw, reload) => {
    const bad = [...data.links, ...data.skills].filter((row) => row.state !== "ok");
    const skillsOk = data.skills.filter((row) => row.state === "ok").length;
    const missingTools = data.tools.filter((tool) => !tool.found).map((tool) => tool.name);
    const stats = el("div", { className: "stats wide" },
      stat(data.roles.includes("core") ? "core" : "none", data.roles.some((r) => r !== "core") ? `on this computer, and old role links: ${data.roles.filter((r) => r !== "core").join(", ")}. Link again to remove them.` : "on this computer. Roles are picked per project."),
      stat(bad.length, bad.length === 1 ? "link needs a fix" : "links need a fix"),
      stat(`${skillsOk}/${data.skills.length}`, "skill links ok"),
      // The repo path is long, so it goes on its own line under the counts. The count names the branch only.
      stat(data.changed, data.branch ? `changed files on ${data.branch}` : "changed files in the repo"));
    const repoLine = el("p", { className: "meta wrap-any" }, `Repo: ${data.repo}`);
    const fix = el("button", { type: "button", onclick: () => confirmLink(bad, reload) }, icon("link"), "Fix with whystack link");
    // After the fix the button can be gone, so closing the inspector puts the focus on the Needs a fix heading.
    fix.dataset.focusKey = "fix-link";
    fix.dataset.fallback = "#needs-fix";
    const needs = [
      el("h2", { id: "needs-fix", tabIndex: -1 }, "Needs a fix"),
      bad.length ? linkRows(bad) : el("p", {}, "Every link points to the repo."),
      bad.length ? el("div", { className: "button-row gap" }, fix) : null,
    ];
    // Work to do comes first. With nothing to fix, the counts lead.
    return [
      ...(bad.length ? [...needs, stats, repoLine] : [stats, repoLine, ...needs]),
      el("h2", {}, "Agent files"),
      // The rows that need a fix show above. The ok rows wait in a closed list, so the page leads with the work.
      (() => {
        const ok = data.links.filter((row) => row.state === "ok");
        return ok.length
          ? el("details", { className: "more" }, el("summary", {}, `${ok.length} ${ok.length === 1 ? "file links" : "files link"} to the repo`), linkRows(ok))
          : el("p", { className: "muted" }, "No agent file links to the repo yet.");
      })(),
      el("h2", {}, `Agent CLIs, ${data.tools.length - missingTools.length} of ${data.tools.length} found`),
      el("div", { className: "chips" }, ...data.tools.map((tool) => el("span", { className: "chip static" }, tool.name, tool.found ? null : badge("missing", "warning")))),
      missingTools.length ? el("p", { className: "meta" }, `Install ${missingTools.join(", ")} to use every whystack command.`) : null,
      el("h2", {}, "Commands"),
      // Link again changes the same links as Fix, so it lists them first too.
      commandList(reload, { link: () => confirmLink(bad, reload) }),
      el("div", { className: "button-row gap" }, again(mac, rerender)),
    ];
  }, rerender);
}

// --- Projects -------------------------------------------------------------

function projectCard(project, index) {
  return el("a", { className: "card", href: `#/projects/${index}` },
    el("h3", {}, project.name || project.dir),
    el("p", { className: "muted clamp" }, project.dir),
    el("div", { className: "badges" }, badge(project.role),
      project.exists ? null : badge("not on this computer", "warning"),
      project.guessed ? badge("path guessed", "warning") : null));
}

export function projectsArea(rerender) {
  return asyncArea(projects, "Projects", "Projects with a mode from whystack mode. Click one to see what it loads and to change its mode.", (data) => [
    data.projects.length
      ? el("div", { className: "grid" }, ...data.projects.map(projectCard))
      : el("p", {}, "No repo has a mode yet. Run whystack mode <name> in one of the workspace projects below, then read again."),
    el("div", { className: "button-row gap" }, again(projects, rerender)),
  ], rerender);
}

function roleOf(model, name) {
  if (!model) return null;
  return model.roles.find((role) => role.configs.some((c) => c.name === name)) ?? null;
}

function changeRole(project, role, rerender, yes = false) {
  const run = el("button", { type: "button", className: "primary" }, `Run whystack mode ${role}${yes ? " --yes" : ""}`);
  run.onclick = async () => {
    openInspector("Change mode", el("p", { className: "muted" }, `Running whystack mode ${role}.`));
    try {
      const result = await postJson("api/use", { dir: project.dir, role, yes: Boolean(yes) });
      // whystack stops when the repo has a file that can come from someone else: .whystack/config.toml with keys
      // other than mode, or .codex/config.toml, which Codex reads once whystack trusts the repo. The person reads it, then applies it.
      const output = result.output || "";
      // whystack prints "whystack: approve: <path>" for each file that needs a yes. Only those files are named.
      const files = approvalFiles(output);
      const asks = !result.ok && !yes && (files.length > 0 || /--yes/.test(output));
      const again = el("button", { type: "button" }, `I read ${files.join(" and ") || "the files"}. Apply it`);
      again.onclick = () => changeRole(project, role, rerender, files);
      openInspector("Change mode",
        el("p", { className: result.ok ? "" : "warn" }, result.ok ? "Done. Start a new agent session in the project."
          : asks ? `The repo has ${files.join(" and ") || "a file that whystack names below"}, so it can come from someone else. Read it in the project first.` : "whystack mode failed."),
        pre(result.output || "(no output)"),
        asks ? again : null);
      projects.forget();
      // A redraw closes the inspector, so while whystack waits for the yes, the approval stays open and nothing redraws.
      if (!asks) rerender();
    } catch (error) {
      openInspector("Change mode", el("p", { className: "warn" }, error.message));
      projects.forget();
      rerender();
    }
  };
  openInspector(
    "Change mode",
    field("Project", project.dir),
    field("Now", project.role),
    field("New", role),
    el("p", { className: "warn" }, role === "none"
      ? "This removes what whystack mode wrote: the Claude keys, the MCP servers, and the Codex config of the project."
      : "This writes the pick in .whystack/config.toml, writes .claude/settings.local.json and .codex/config.toml in the project, and adds MCP servers to Claude."),
    yes ? el("p", { className: "warn" }, [
      "With --yes, whystack applies the file that the repo has.",
      Array.isArray(yes) && yes.some((f) => f.endsWith(".whystack/config.toml")) ? `It applies every key in ${yes.filter((f) => f.endsWith(".whystack/config.toml")).join(" and ")}.` : "",
      Array.isArray(yes) && yes.some((f) => f.endsWith(".codex/config.toml")) ? `It trusts the repo in Codex, so Codex reads every key in ${yes.filter((f) => f.endsWith(".codex/config.toml")).join(" and ")}.` : "",
    ].filter(Boolean).join(" ")) : null,
    run,
  );
}

export function projectPage(index, model, rerender) {
  const find = (data) => data?.projects[Number(index)] ?? null;
  return asyncArea(projects, (data) => find(data)?.name || "Project", "", (data) => {
    const project = find(data);
    if (!project) return [el("p", {}, "No such project."), el("a", { href: "#/projects" }, "Back to Projects")];
    const role = roleOf(model, project.role);
    const configs = role ? role.configs.filter((c) => c.name === role.name || c.name === project.role) : [];
    const select = el("select", { ariaLabel: "Mode" }, ...["none", ...data.roles].map((name) => el("option", { value: name, selected: name === project.role }, name)));
    const apply = el("button", { type: "button" }, "Change mode");
    apply.onclick = () => (select.value === project.role ? null : changeRole(project, select.value, rerender));
    return [
      el("p", { className: "muted" }, project.dir),
      el("div", { className: "badges" }, badge(project.role), project.exists ? null : badge("not on this computer", "warning"), project.guessed ? badge("path guessed", "warning") : null),
      el("h2", {}, "Mode"),
      project.picked && project.picked !== project.role
        ? el("p", { className: "warn" }, `.whystack/config.toml picks ${project.picked}, but the project uses ${project.role}. Pick ${project.picked} and click Change mode to apply it.`)
        : null,
      el("div", { className: "button-row" }, select, apply),
      el("p", { className: "meta" }, "The page changes a mode only through whystack mode, as the Terminal does."),
      el("h2", {}, "What whystack mode wrote"),
      field("Claude keys", project.claudeKeys.length ? project.claudeKeys.join(", ") : "none"),
      field("MCP servers", project.mcp.length ? project.mcp.join(", ") : "none"),
      field("Codex config", project.codex ? ".codex/config.toml" : "none"),
      ...(project.exists ? mcpSection(project) : []),
      ...(project.exists ? [el("h2", {}, "Agent setup"), explorer(project.dir)] : []),
      role ? el("h2", {}, `Skills of ${role.name} (${role.skills.length})`) : null,
      role ? el("div", { className: "chips" }, ...role.skills.map((s) => el("span", { className: "chip static" }, s.name))) : null,
      ...configs.flatMap((c) => [el("h2", {}, `${c.name}.toml`), pre(c.text || "(empty)")]),
    ];
  }, rerender);
}

// --- Providers ------------------------------------------------------------

const AUTH = {
  signed_in: ["signed in", "on"],
  signed_out: ["signed out", "warning"],
  unknown: ["sign-in unknown", "muted"],
};

const found = (p) => Boolean(p.path || p.app);

const STATUS = {
  warning: ["check", "warning"],
  error: ["needs action", "warning"],
};

// A company counts as signed in when one of its products is.
function companyState(company) {
  const states = company.products.map((p) => p.auth?.state);
  if (states.includes("signed_in")) return "signed_in";
  if (states.includes("signed_out")) return "signed_out";
  return company.products.some(found) ? "unknown" : "missing";
}

const COMPANY_STATE = { ...AUTH, missing: ["not installed", "muted"] };

function companyBadge(state) {
  const [text, tone] = COMPANY_STATE[state];
  return badge(text, tone);
}

// A company with a connected product shows how many, unless a sign-out needs you first.
function companyRowBadge(company) {
  const state = companyState(company);
  const connected = company.products.filter((p) => p.connected).length;
  return connected && state !== "signed_out" ? badge(`${connected} connected`, "on") : companyBadge(state);
}

function productKind(p) {
  if (p.path && p.app) return "CLI and app";
  if (p.path) return "CLI";
  if (p.app) return "App";
  return "Not installed";
}

// One row of actions per product, as each one needs: install it, sign in or out, update it, or read its usage.
function productBlock(p, rerender) {
  const [authText, authTone] = p.auth ? AUTH[p.auth.state] ?? AUTH.unknown : [null];
  const status = el("p", { className: "muted small-text", role: "status" });
  const refresh = () => {
    providers.forget();
    updates.forget();
    rerender();
  };
  const signedIn = p.auth?.state === "signed_in";
  const headBadges = el("div", { className: "badges" },
    badge(productKind(p)),
    authText ? badge(authText, authTone) : null,
    STATUS[p.status] ? badge(...STATUS[p.status]) : null,
    p.mcp && p.path ? badge("MCP sign-in") : null);
  const buttons = [
    !found(p) && p.install ? installButton(p, refresh) : null,
    !found(p) && !p.install && p.site ? el("a", { className: "button primary", href: p.site, target: "_blank", rel: "noopener noreferrer" }, icon("download"), `Get ${p.name}`) : null,
    p.usage ? el("a", { className: "button", href: `#/usage/analytics/${p.id}` }, icon("chart"), "Usage") : null,
    found(p) ? updateSlot(p, refresh, headBadges) : null,
    p.path && p.login && !signedIn ? signInButton(p, status, refresh) : null,
    p.path && p.logout && signedIn ? signOutButton(p, status, refresh) : null,
  ].filter(Boolean);
  return el("div", { className: found(p) ? "product" : "product missing" },
    el("div", { className: "product-head" },
      el("h3", {}, p.name),
      headBadges),
    found(p) || p.connected ? connectRow(p, refresh) : null,
    p.message ? el("p", { className: p.status === "error" ? "warn" : "muted" }, p.message) : null,
    ...(found(p) ? [
      p.version ? field("Version", p.version) : null,
      p.auth?.detail ? field("Signed in with", p.auth.detail) : null,
      el("details", { className: "more" }, el("summary", {}, "Where it is installed"),
        field("CLI", p.path ?? (p.bin ? `no ${p.bin} on PATH` : "none")),
        field("App", p.app ?? "none"),
        field("Config", p.config ?? "none"),
        p.acp ? field("ACP registry", p.acp) : null),
    ] : [
      el("p", { className: "muted" }, p.bin ? `No ${p.bin} on PATH and no app.` : "No app."),
      p.install ? field("Install", el("code", {}, p.install)) : null,
    ]),
    buttons.length ? el("div", { className: "button-row" }, ...buttons) : null,
    p.path && p.login && !signedIn ? el("p", { className: "muted small-text gap" }, "Or run ", el("code", {}, p.login), " in a terminal.") : null,
    status);
}

// whystack asks an agent only when you connect it here, and only while it is installed and signed in.
function connectRow(p, refresh) {
  const on = Boolean(p.connected);
  const can = Boolean(p.found);
  const line = on && can ? "whystack uses it for MCP servers, tool plugins, limits, resets, and usage."
    : on ? "whystack waits until it is installed and signed in again."
    : can ? "whystack does not use it."
    : "Sign in first, then connect it.";
  const button = el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: `Connect ${p.name} to whystack` });
  if (!on && !can) button.setAttribute("aria-disabled", "true");
  button.onclick = async () => {
    if (button.getAttribute("aria-disabled") === "true") return;
    button.setAttribute("aria-disabled", "true");
    try {
      await postJson("api/connections/set", { id: p.id, on: !on });
      announce(on ? `${p.name} is disconnected.` : `${p.name} is connected.`);
      window.dispatchEvent(new CustomEvent("whystack:providers"));
      refresh();
    } catch (error) {
      toast(error.message);
      button.removeAttribute("aria-disabled");
    }
  };
  return el("div", { className: "connect-row" }, button,
    el("div", {},
      el("p", { className: "connect-state" }, on ? (can ? "Connected to whystack" : "Connected, paused") : "Not connected"),
      el("p", { className: "muted small-text" }, line)));
}

const JOB_STATE = {
  queued: "Queued. Another install with the same installer goes first.",
  running: "Installing.",
  done: "Installed. Reading the providers again.",
  failed: "The install failed.",
};

// The install asks first, as it runs the maker's installer. The server has the command, not the page.
function installButton(p, onDone) {
  const ask = () => {
    const yes = el("button", { type: "button", className: "primary" }, icon("download"), `Install ${p.name}`);
    const status = el("p", { className: "muted", role: "status" });
    const output = el("div", {});
    const poll = async () => {
      try {
        const job = (await getJson("api/updates/jobs")).jobs.find((j) => j.id === `install:${p.id}`);
        status.textContent = JOB_STATE[job?.state] ?? "";
        if (job?.state === "running" || job?.state === "queued") return setTimeout(poll, 2000);
        if (job?.output) output.replaceChildren(pre(job.output));
        if (job?.state === "done") onDone();
        else yes.disabled = false;
      } catch (error) {
        status.textContent = error.message;
        yes.disabled = false;
      }
    };
    yes.onclick = async () => {
      yes.disabled = true;
      try {
        await postJson("api/providers/install", { id: p.id });
        status.textContent = JOB_STATE.running;
        poll();
      } catch (error) {
        status.textContent = error.message;
        yes.disabled = false;
      }
    };
    openInspector(`Install ${p.name}`,
      el("p", {}, "whystack runs the install command from the maker's docs:"),
      el("p", {}, el("code", {}, p.install)),
      el("p", { className: "warn" }, "This downloads a program and installs it on this computer."),
      p.site ? el("p", { className: "small-text gap" }, siteLink(p)) : null,
      yes, status, output);
  };
  return el("button", { type: "button", className: "primary", onclick: ask }, icon("download"), `Install ${p.name}`);
}

const siteLink = (p) => (p.site ? el("a", { href: p.site, target: "_blank", rel: "noopener noreferrer" }, `${p.name} site`) : null);

const LOGIN_STATE = {
  waiting: "Finish the sign-in in the browser.",
  done: "Signed in. Reading the providers again.",
  failed: "The sign-in stopped. It may need a terminal.",
  timed_out: "The sign-in took more than 5 minutes, so the page stopped it.",
};

// The CLI opens the browser and waits there. The page asks for its state every 2 seconds.
function signInButton(p, status, onDone) {
  const button = el("button", { type: "button", className: "primary" }, icon("play"), `Sign in to ${p.name}`);
  const poll = async () => {
    try {
      const job = (await getJson("api/providers/jobs")).jobs.find((j) => j.id === p.id);
      status.textContent = LOGIN_STATE[job?.state] ?? "";
      if (job?.state === "waiting") return setTimeout(poll, 2000);
      button.disabled = false;
      if (job?.state === "done") setTimeout(onDone, 1000);
    } catch (error) {
      status.textContent = error.message;
      button.disabled = false;
    }
  };
  button.onclick = async () => {
    button.disabled = true;
    try {
      await postJson("api/providers/login", { id: p.id });
      poll();
    } catch (error) {
      status.textContent = error.message;
      button.disabled = false;
    }
  };
  return button;
}

// A sign-out deletes the saved sign-in of the CLI, so the page asks first.
function signOutButton(p, status, onDone) {
  const ask = () => {
    const yes = el("button", { type: "button", className: "primary" }, `Sign out of ${p.name}`);
    const keep = el("button", { type: "button", onclick: closeInspector }, "Stay signed in");
    yes.onclick = async () => {
      yes.disabled = true;
      try {
        const result = await postJson("api/providers/logout", { id: p.id });
        closeInspector();
        status.textContent = result.ok ? "Signed out. Reading the providers again." : `The sign-out of ${p.name} failed.`;
        if (result.ok) onDone();
      } catch (error) {
        closeInspector();
        status.textContent = error.message;
      }
    };
    openInspector(`Sign out of ${p.name}?`,
      el("p", {}, `${p.name} forgets its sign-in on this computer. Agent sessions that use it stop working until you sign in again.`),
      el("div", { className: "button-row" }, keep, yes));
    keep.focus();
  };
  return el("button", { type: "button", onclick: ask }, "Sign out");
}

// The update state comes from the Updates page data. It reads each installer, so it fills in later.
// A state goes with the badges in the head. An update is an action, so it goes with the buttons.
function updateSlot(p, onDone, badges) {
  const slot = el("span", { className: "update-slot" });
  updates.get().then((data) => {
    // A provider can have more than one app, such as Codex and ChatGPT, with ids "-app" and "-app-2".
    const mine = data.items.filter((i) => i.id === p.id || i.id === `${p.id}-app` || i.id.startsWith(`${p.id}-app-`));
    const outdated = mine.filter((i) => i.outdated);
    if (outdated.length) {
      slot.replaceChildren(...outdated.map((item) =>
        el("button", { type: "button", onclick: () => askUpdate(item, onDone) }, icon("download"),
          `Update ${item.kind === "app" ? item.name : "CLI"} to ${shortVersion(item.latest)}`)));
    } else if (mine.some((i) => i.latest)) {
      slot.remove();
      badges.append(badge("up to date"));
    } else {
      slot.replaceChildren(el("a", { className: "button", href: "#/updates" }, icon("download"), "Updates"));
    }
  }).catch(() => slot.replaceChildren());
  return slot;
}

// --- ACP registry -----------------------------------------------------------

const ACP_NAME = "ACP registry";

// The first read may give the saved copy. "Read the registry again" downloads it.
const acp = savedFirst("api/acp");

let acpQuery = "";

function acpDetail(products, rerender) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the ACP registry."));
  // The status line stays in the page, so a screen reader hears a registry error when it comes (WCAG 4.1.3).
  const status = el("p", { role: "status" });
  const warn = (text) => { status.className = "warn"; status.textContent = text; };
  const here = new Set(products.filter(found).map((p) => p.id));
  // The filter text lives outside the page, so a refresh keeps it.
  const search = el("input", { type: "search", value: acpQuery, placeholder: "Filter agents", className: "search", spellcheck: false, autocomplete: "off", ariaLabel: "Filter agents" });
  const agentRow = (a) => el("div", { className: "row acp-row" },
    el("div", {},
      el("div", { className: "product-head" }, el("strong", {}, a.name), el("span", { className: "muted small-text" }, a.version)),
      el("p", { className: "muted small-text" }, a.description),
      el("p", { className: "small-text" }, [a.authors.join(", "), a.license].filter(Boolean).join(" · "))),
    el("div", { className: "badges" },
      a.provider && here.has(a.provider) ? badge("on this computer", "on") : null,
      ...a.distribution.map((d) => badge(d)),
      a.website ? el("a", { href: a.website, target: "_blank", rel: "noopener noreferrer", className: "small-text", ariaLabel: `${a.name} site` }, "site") : null));
  const draw = (data) => {
    const list = el("div", { className: "rows" });
    const count = el("p", { className: "visually-hidden", role: "status" });
    const show = () => {
      const q = search.value.trim().toLowerCase();
      const agents = data.agents.filter((a) => !q || `${a.name} ${a.id} ${a.authors.join(" ")} ${a.description}`.toLowerCase().includes(q));
      list.replaceChildren(...(agents.length ? agents.map(agentRow) : [el("p", { className: "muted" }, "No agents match.")]));
      if (q) count.textContent = agents.length ? `${agents.length} ${agents.length === 1 ? "agent matches" : "agents match"}.` : "No agents match.";
      // A cleared filter says the full count, so the last match count does not stay in the status line.
      else if (count.textContent) count.textContent = `All ${data.agents.length} agents shown.`;
    };
    search.oninput = () => {
      acpQuery = search.value;
      show();
    };
    show();
    holder.replaceChildren(...[
      el("p", { className: "muted" }, `${data.agents.length} agents that speak the Agent Client Protocol, from the public registry, read at ${new Date(data.fetchedAt * 1000).toLocaleString()}. The page installs none of them.`),
      // The read button sits beside the filter, so it is not after 46 rows.
      el("div", { className: "button-row" }, search, again(acp, rerender, "Read the registry again", "small")),
      count,
      list,
    ]);
    // A refresh draws the filter again, so it gets its focus back here.
    focusLost();
    if (data.error) warn(`The registry did not answer, so this is the saved copy: ${data.error}`);
  };
  // A failed first read offers a new try in place. The button keeps the focus during the read,
  // and the filter takes it when the list comes in (WCAG 2.4.3).
  const retry = el("button", { type: "button" }, icon("sync"), "Try again");
  const failed = (error) => {
    warn(error.message);
    retry.ariaDisabled = null;
    if (!retry.isConnected) holder.replaceChildren(el("div", { className: "button-row" }, retry));
  };
  retry.onclick = () => {
    if (retry.ariaDisabled === "true") return;
    retry.ariaDisabled = "true";
    status.className = "muted";
    status.textContent = "Reading the ACP registry again.";
    acp.forget();
    acp.get().then((data) => {
      const had = document.activeElement === retry;
      status.className = "";
      status.textContent = "";
      draw(data);
      if (had) search.focus();
    }, failed);
  };
  acp.get().then(draw, failed);
  return el("div", { className: "split-detail" }, el("div", { className: "product-head" }, el("h2", {}, ACP_NAME)), status, holder);
}


function companyDetail(company, rerender) {
  const agents = company.products.filter((p) => p.mcpCheck && (p.path || p.app || p.config)).map((p) => p.id);
  return el("div", { className: "split-detail" },
    el("h2", { className: "pane-title" }, company.name),
    ...company.products.map((p) => productBlock(p, rerender)),
    agents.length ? el("p", { className: "muted" }, "The MCP servers of your user, with their switches and sign-in, are on the ", el("a", { href: "#/tools" }, "Tools page"), ".") : null);
}

let providersRedraw = null;
window.addEventListener("whystack:connections", () => {
  providers.forget();
  if (location.hash.startsWith("#/providers")) providersRedraw?.();
});

export function providersArea(rerender, selected) {
  providersRedraw = rerender;
  return asyncArea(providers, "Providers", "The agent CLIs and apps on this computer, by company.", (data, redraw) => {
    const companies = data.companies;
    const order = ["signed_in", "signed_out", "unknown", "missing"];
    const sorted = [...companies].sort((a, b) => order.indexOf(companyState(a)) - order.indexOf(companyState(b)));
    const registry = selected === ACP_NAME;
    const current = companies.find((c) => c.name === selected) ?? sorted[0];
    const products = companies.flatMap((c) => c.products);
    freshAfterSaved(data, providers, redraw);
    const when = ago(data.checkedAt);
    return [
      el("div", { className: "read-line" },
        el("p", { className: "muted" }, `${plural(products.filter(found).length, "product")} found, ${companies.filter((c) => companyState(c) === "signed_in").length} of ${companies.length} companies signed in, ${data.connectedCount ?? 0} connected to whystack. ${data.cached ? `Saved list from ${when}. Asking each provider again.` : `Read ${when}.`}`),
        again(providers, rerender, "Read again", "small")),
      data.saveError ? el("p", { className: "warn" }, `The page could not save this list: ${data.saveError}`) : null,
      el("div", { className: "split gap" },
        el("nav", { className: "rows split-list", ariaLabel: "Companies" }, ...sorted.map((c) =>
          el("a", { className: c === current && !registry ? "row active" : "row", href: `#/providers/${encodeURIComponent(c.name)}`, ariaCurrent: c === current && !registry ? "page" : null },
            el("span", {}, c.name), companyRowBadge(c))),
          el("a", { className: registry ? "row active" : "row", href: `#/providers/${encodeURIComponent(ACP_NAME)}`, ariaCurrent: registry ? "page" : null },
            el("span", {}, ACP_NAME), badge("agents"))),
        registry ? acpDetail(products, rerender) : current ? companyDetail(current, rerender) : el("p", {}, "No providers known.")),

    ];
  }, rerender);
}

// --- MCP sign-in ------------------------------------------------------------

const MCP_STATE = {
  ok: ["ok", "on"],
  needs_login: ["sign-in needed", "warning"],
  pending: ["not approved", "warning"],
  failed: ["failed", "warning"],
  token: ["API token", "muted"],
  no_login: ["no sign-in", "muted"],
  disabled: ["off", "muted"],
  off: ["off", "muted"],
  listed: ["set up", "muted"],
  unknown: ["unknown", "muted"],
  waiting: ["waiting for browser", "warning"],
  done: ["signed in, check again", "muted"],
  timed_out: ["sign-in timed out", "warning"],
};

// Claude names its connectors "claude.ai <name>" and plugin servers "plugin:<plugin>:<server>".
// The prefix is quiet, so the names start at one edge.
function serverName(name) {
  if (name.startsWith("claude.ai ")) return [el("span", { className: "prefix" }, "claude.ai "), name.slice(10)];
  const plugin = name.match(/^plugin:([^:]+):(.+)$/);
  if (plugin) return [el("span", { className: "prefix" }, `plugin ${plugin[1] === plugin[2] ? "" : `${plugin[1]} `}`), plugin[2]];
  return [name];
}

const SIGN_IN_ELSEWHERE = { claude: "Sign in with /mcp in Claude.", codex: "Run codex mcp login.", opencode: "Run opencode mcp auth." };

// Rows that need action come first. The order is otherwise the order of the list.
const MCP_RANK = { needs_login: 0, failed: 0, pending: 1 };
const mcpRank = (server, agents) => Math.min(...agents.map((a) => MCP_RANK[server[a]?.state] ?? 2));

const AGENT_NAMES = { claude: "Claude", codex: "Codex", opencode: "OpenCode", antigravity: "Antigravity", cursor: "Cursor", vscode: "VS Code", copilot: "Copilot" };
// How the page reads each agent. Claude, Codex, and OpenCode start each server. The others give no check, so the page reads their settings.
const MCP_HEALTH = ["claude", "codex", "opencode"];
const MCP_CONFIG = ["antigravity", "cursor", "vscode", "copilot"];

const names = (ids) => {
  const list = ids.map((a) => AGENT_NAMES[a]);
  return list.length < 3 ? list.join(" and ") : `${list.slice(0, -1).join(", ")}, and ${list.at(-1)}`;
};

function mcpHow(only) {
  const pick = (ids) => (only ? ids.filter((a) => only.includes(a)) : ids);
  const health = pick(MCP_HEALTH);
  const config = pick(MCP_CONFIG);
  return [
    health.length ? `${names(health)} ${health.length === 1 ? "starts" : "start"} each server and ${health.length === 1 ? "says" : "say"} if it answers.` : "",
    config.length ? `${names(config)} ${config.length === 1 ? "has" : "have"} no such check, so "set up" means only that the server is in ${config.length === 1 ? "its" : "their"} settings.` : "",
  ].filter(Boolean).join(" ");
}

const AGAIN = "Asking each agent again.";

// The last check of each section, so a return to a company or project shows it at once with its time.
const mcpLast = new Map();
const mcpPending = new Map();

// The Tools page uses it too, with options: pick keeps the servers of one tool, layout "agents" gives one row per
// agent instead of a table, key shares one check between tools, auto checks once when there is no last check,
// title names the section, and onData gets each new check, so the tool list can show the servers outside the stack.
export function mcpSection(project, line = "The servers of this project, with the servers of your user.", only = null, options = {}) {
  const { pick = null, layout = "table", title = "MCP servers", auto = false, onData = null, empty = null } = options;
  const key = options.key ?? `${project.dir}|${only ?? ""}`;
  const holder = el("div", {}, el("div", { className: "rows" }, el("div", { className: "row empty" }, el("span", { className: "muted" }, "Not checked yet."))));
  const check = el("button", { type: "button" }, icon("sync"), "Check servers");
  // One status region for the life of the section, so a screen reader hears each result.
  const status = el("p", { className: "visually-hidden", role: "status" });
  let timer = null;
  // True after the first result is on the page, so a new check keeps it there.
  let drawn = false;

  // Gives the error text when the check fails, else null, so a switch can say both its result and the failure.
  // Without fresh, the servers of your user can come from the saved check. The section then asks each agent again.
  const load = async (fresh = true) => {
    clearTimeout(timer);
    check.ariaDisabled = "true";
    // The old result stays during a new check, so the focus and the reading place stay too.
    if (drawn) holder.ariaBusy = "true";
    else holder.replaceChildren(el("p", { className: "muted" }, "Asking each agent. This can take a while."));
    status.textContent = "Asking each agent. This can take a while.";
    try {
      // Sections with one key share a check that is still running, so a click to the next tool starts no second one.
      if (!mcpPending.has(key)) mcpPending.set(key, getJson(`api/mcp?dir=${encodeURIComponent(project.dir)}${fresh ? "&fresh=1" : ""}`).finally(() => mcpPending.delete(key)));
      const data = await mcpPending.get(key);
      const at = data.checkedAt ? new Date(data.checkedAt * 1000) : new Date();
      mcpLast.set(key, { data, at });
      holder.ariaBusy = null;
      show(data, at);
      if (data.cached) return load();
    } catch (error) {
      // A failed new check keeps the last result and its focus, and says that the result is old.
      const note = el("p", { className: "warn" }, `The check failed: ${sentence(error.message)}${drawn ? " The page shows the last check." : ""}`);
      holder.ariaBusy = null;
      if (drawn) {
        // A saved check stays, but no new check runs now.
        const line = holder.querySelector(":scope > .read-line");
        if (line) line.textContent = line.textContent.replace(` ${AGAIN}`, "");
        holder.querySelector(":scope > p.warn")?.remove();
        holder.prepend(note);
      } else {
        holder.replaceChildren(note);
      }
      status.textContent = note.textContent;
      check.ariaDisabled = null;
      return error.message;
    }
    check.ariaDisabled = null;
    return null;
  };

  const poll = async () => {
    try {
      const { jobs } = await getJson(`api/mcp/jobs?dir=${encodeURIComponent(project.dir)}`);
      if (jobs.some((j) => j.state === "waiting")) timer = setTimeout(poll, 2000);
      else load();
    } catch {
      timer = setTimeout(poll, 5000);
    }
  };

  const act = async (kind, agent, name) => {
    try {
      // A sign-in works only for a server of the last check, so a saved result waits for the check that runs now.
      await mcpPending.get(key)?.catch(() => {});
      const result = await postJson(`api/mcp/${kind}`, { dir: project.dir, agent, name });
      if (kind === "logout") {
        closeInspector();
        if (!result.ok) openInspector("Log out", el("p", { className: "warn" }, `${agent} mcp logout ${name} failed.`));
        await load();
        // The new table replaces the Log out button, so the focus goes to the server's new button, or to the check.
        if (result.ok) (holder.querySelector(`[data-focus-key="${CSS.escape(`${agent}:${name}`)}"]`) ?? check).focus();
        return;
      }
      openInspector("Sign in", el("p", {}, `${AGENT_NAMES[agent]} opened the sign-in page for ${name} in your browser.`), el("p", { className: "muted" }, "Finish it there. This page checks again when it is done."));
      load();
      timer = setTimeout(poll, 2000);
    } catch (error) {
      openInspector(kind === "login" ? "Sign in" : "Log out", el("p", { className: "warn" }, error.message));
    }
  };

  // A switch adds the server to the agent, or removes it, through the agent's own CLI.
  const switchFor = (agent, name, on) => {
    const button = el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: `${name} in ${AGENT_NAMES[agent]}`, title: on ? `Remove from ${AGENT_NAMES[agent]}` : `Add to ${AGENT_NAMES[agent]}` });
    button.onclick = async () => {
      if (button.ariaDisabled === "true") return;
      button.ariaDisabled = "true";
      status.textContent = `${on ? "Removing" : "Adding"} ${name} ${on ? "from" : "to"} ${AGENT_NAMES[agent]}.`;
      try {
        await postJson("api/mcp/toggle", { dir: project.dir, agent, name, on: !on });
      } catch (error) {
        button.ariaDisabled = null;
        openInspector(on ? "Turn off" : "Turn on", el("p", { className: "warn" }, error.message));
        return;
      }
      // The change is made, so the switch shows it at once, also if the check after it fails.
      const done = `${on ? "Removed" : "Added"} ${name} ${on ? "from" : "to"} ${AGENT_NAMES[agent]}.`;
      on = !on;
      button.ariaChecked = String(on);
      button.title = on ? `Remove from ${AGENT_NAMES[agent]}` : `Add to ${AGENT_NAMES[agent]}`;
      button.ariaDisabled = null;
      status.textContent = done;
      const failed = await load();
      // The check after the change writes its own status, so the switch result is said again with it.
      status.textContent = failed ? `${done} The check after it failed: ${failed} Use Check servers to try again.` : done;
      // The focus comes back only if the redraw lost it, so a user who moved on keeps their place (WCAG 2.4.3).
      if (document.activeElement === document.body) holder.querySelector(`[data-focus-key="${CSS.escape(`${agent}:${name}:switch`)}"]`)?.focus();
    };
    return button;
  };

  const askLogout = (agent, name) => {
    const yes = el("button", { type: "button", className: "primary" }, `Log out of ${name}`);
    yes.onclick = () => act("logout", agent, name);
    openInspector("Log out", field("Server", name), field("Agent", AGENT_NAMES[agent]),
      el("p", { className: "warn" }, `This deletes the sign-in that ${AGENT_NAMES[agent]} keeps for ${name}. You can sign in again later.`), yes);
  };

  const cell = (agent, server, jobs, error) => {
    const info = server[agent];
    if (!info) return el("span", { className: "mcp-cell" }, el("span", { className: "muted" }, error ? "cannot read" : "not set up"));
    const job = jobs.find((j) => j.agent === agent && j.name === server.name && j.state !== "done");
    const state = job?.state ?? info.state;
    const [text, tone] = MCP_STATE[state] ?? [state, "muted"];
    // The Sign in and Log out buttons of one cell share a focus key, so the focus finds the cell again after a redraw.
    const focusKey = `${agent}:${server.name}`;
    const parts = [];
    if (info.switch) parts.push(switchFor(agent, server.name, info.on));
    parts.push(badge(text, tone));
    if (info.plugin) parts.push(el("span", { className: "muted small-text mcp-detail" }, "from the plugin"));
    // The reason shows as text, so a keyboard user can read it with no hover (WCAG 2.1.1).
    if (info.why) parts.push(el("span", { className: "muted small-text mcp-detail" }, `Cannot turn on: ${info.why}`));
    // The tool count of a server that answers, or the error of one that failed.
    if (info.detail && !job) parts.push(el("span", { className: "muted small-text mcp-detail" }, info.detail));
    // A sign-in that failed or timed out keeps its pill, and the Sign in button comes back for a new try.
    const waiting = job?.state === "waiting";
    if (info.remote && !waiting && info.state === "needs_login") {
      parts.push(el("button", { type: "button", className: "small", ariaLabel: `Sign in to ${server.name} in ${AGENT_NAMES[agent]}`, onclick: () => act("login", agent, server.name) }, "Sign in"));
    } else if (info.remote && !job && info.state === "ok" && info.auth !== "token" && info.auth !== "none") {
      parts.push(el("button", { type: "button", className: "small quiet", ariaLabel: `Log out of ${server.name} in ${AGENT_NAMES[agent]}`, onclick: () => askLogout(agent, server.name) }, "Log out"));
    } else if (!waiting && info.state === "needs_login") {
      // The page cannot start this sign-in, so the row names the next step.
      parts.push(el("span", { className: "muted small-text" }, SIGN_IN_ELSEWHERE[agent] ?? `Sign in from ${AGENT_NAMES[agent] ?? agent}.`));
    }
    // The switch has its own key, so a redraw never moves the focus between the switch and Sign in.
    for (const node of parts) if (node.tagName === "BUTTON") node.dataset.focusKey = node.classList.contains("switch") ? `${focusKey}:switch` : focusKey;
    return el("span", { className: "mcp-cell" }, ...parts);
  };

  // One block per server: its name, then one row per agent with the same cell as the table.
  const agentRows = (data) => data.servers.filter((server) => data.agents.some((a) => server[a] && server[a].copy !== false)).map((server) => el("div", { className: "tool-server" },
    data.servers.length > 1 || options.named ? el("h3", {}, ...serverName(server.name)) : null,
    el("div", { className: "rows", role: "list", ariaLabel: `${server.name} in each agent` },
      // An agent with no copy of the server can do nothing with it, so its row is left out.
      ...data.agents.filter((a) => server[a]?.copy !== false).map((a) => el("div", { className: "row agent-row", role: "listitem" },
        el("span", {}, AGENT_NAMES[a] ?? a), cell(a, server, data.jobs, data.errors?.[a]))))));

  const show = (all, at) => {
    drawn = true;
    onData?.(all, at);
    // A company page shows only the columns of its own agents, and only the servers that they list.
    const agents = only ? all.agents.filter((a) => only.includes(a)) : all.agents;
    const listed = all.servers.filter((server) => agents.some((a) => server[a]));
    const data = { ...all, agents, servers: pick ? listed.filter(pick) : listed };
    const errors = Object.entries(data.errors ?? {}).filter(([agent]) => agents.includes(agent)).map(([agent, e]) => el("p", { className: "warn" }, `${AGENT_NAMES[agent] ?? agent}: ${e}`));
    const focused = holder.contains(document.activeElement);
    const blocks = layout === "agents" ? agentRows(data) : [];
    keepFocus(holder, () => holder.replaceChildren(
      ...errors,
      layout === "agents"
        ? (blocks.length ? el("div", {}, ...blocks) : el("p", { className: "muted" }, empty ?? "No agent on this computer lists this server."))
        : data.servers.length
        // Table roles, so a screen reader names the server and the agent of each cell, not only its place in the grid.
        ? el("div", { className: "rows", role: "table", ariaLabel: "MCP servers", style: `--agents:${data.agents.length}` },
          el("div", { className: "row mcp-row head", role: "row" }, el("span", { role: "columnheader" }, "Server"),
            ...data.agents.map((a) => el("span", { role: "columnheader" }, AGENT_NAMES[a] ?? a))),
          ...[...data.servers].sort((x, y) => mcpRank(x, data.agents) - mcpRank(y, data.agents)).map((server) => el("div", { className: "row mcp-row", role: "row" },
            el("span", { role: "rowheader" }, ...serverName(server.name), server.stack ? el("span", { className: "prefix", title: `In the stack, in ${server.stack}` }, " · stack") : null),
            ...data.agents.map((a) => {
              const node = cell(a, server, data.jobs, data.errors?.[a]);
              node.role = "cell";
              // A narrow window stacks the cells, so each one shows its agent name.
              node.dataset.agent = AGENT_NAMES[a] ?? a;
              return node;
            }))))
        : el("p", {}, only ? "These agents list no MCP server." : "No agent lists an MCP server in this project.")));
    // A focused action that is gone after the check, such as a Sign in that is now done, gives the focus to the check.
    if (focused && !holder.contains(document.activeElement)) check.focus();
    const needs = data.servers.filter((server) => mcpRank(server, data.agents) === 0).length;
    const time = all.cached
      ? `Saved check from ${ago(all.checkedAt)}. ${AGAIN}`
      : `Checked at ${at.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}.`;
    const count = layout === "agents"
      ? `${needs ? `${needs} ${needs === 1 ? "server needs" : "servers need"} action. ` : ""}${time}`
      : `${data.servers.length} ${data.servers.length === 1 ? "server" : "servers"} found${needs ? `, ${needs} ${needs === 1 ? "needs" : "need"} action` : ""}. ${time}`;
    if (data.servers.length) holder.prepend(el("p", { className: "read-line" }, count));
    status.textContent = errors.length ? `${count} ${errors.length} ${errors.length === 1 ? "agent" : "agents"} could not answer.` : count;
    if (data.jobs.some((j) => j.state === "waiting")) timer = setTimeout(poll, 2000);
  };

  // aria-disabled, not disabled, so the focus stays on the button during the check.
  check.onclick = () => check.ariaDisabled === "true" || load();
  const last = mcpLast.get(key);
  if (last) {
    show(last.data, last.at);
    // A saved result on the page means a check runs now, so this section joins it.
    if (last.data.cached) load();
  } else if (auto) load(false);
  const how = layout === "agents" ? line : `${line} ${mcpHow(only)}${project.dir === "~" ? " A switch adds a server to Claude or Codex, or removes it, through its CLI. The page keeps a copy, so an off server stays here." : ""}`;
  return [el("div", { className: "section-head" }, el("h2", {}, title), check), el("p", { className: "muted" }, how), status, holder];
}

// The last check of your user's servers on the Tools page, for the tool list.
export function lastToolCheck() {
  return mcpLast.get(TOOLS_KEY)?.data ?? null;
}
export const TOOLS_KEY = "~|tools";

// --- Usage ----------------------------------------------------------------

// One tone per provider whose logs the page reads, in the order of the providers list.
// The first two providers get the two tones that differ most. Each bar also names its counts for a screen reader.
// Each provider gets a fill and a pattern, so a part reads without colour (WCAG 1.4.1). The amber of a warning is not a series colour.
// The text and muted tones keep 3:1 against the track (WCAG 1.4.11).
const TONES = [
  "var(--text)",
  "repeating-linear-gradient(135deg, var(--text) 0 2px, transparent 2px 4px)",
  "radial-gradient(circle, var(--muted) 1px, transparent 1.3px) 0 0 / 3px 3px",
  "repeating-linear-gradient(90deg, var(--muted) 0 2px, transparent 2px 4px)",
];

function readers(data) {
  return data.providers.filter((p) => p.logs).map((p, i) => ({ ...p, tone: TONES[i % TONES.length] }));
}

function usageTabs(active, provider) {
  const tab = (id, label, href) => el("a", { className: `tab${active === id ? " active" : ""}`, href, ariaCurrent: active === id ? "page" : null }, label);
  return el("nav", { className: "tabs", ariaLabel: "Usage views" },
    tab("providers", "By provider", "#/usage"),
    tab("analytics", "Skills and tools", provider ? `#/usage/analytics/${provider}` : "#/usage/analytics"));
}

// A bar with one part per provider, or one part for the chosen provider.
function bar(by, from, provider, max) {
  const shown = provider ? from.filter((p) => p.id === provider) : from;
  const parts = shown.filter((p) => by[p.id]).map((p) =>
    el("span", { style: `width:${(by[p.id] / max) * 100}%;background:${p.tone}`, title: `${p.name}: ${by[p.id]}` }));
  const said = shown.filter((p) => by[p.id]).map((p) => `${p.name} ${by[p.id]}`).join(", ");
  return el("span", { className: "bar", role: "img", ariaLabel: said || "none" }, ...parts);
}

function legend(from) {
  return el("p", { className: "muted small-text legend" }, ...from.flatMap((p) => [el("span", { className: "key", style: `background:${p.tone}` }), `${p.name} `]));
}

function usageRows(rows, label, detail, from, provider, count) {
  const max = Math.max(1, ...rows.map(count));
  return el("div", { className: "rows" }, ...rows.map((r) => el("div", { className: "row usage-row" },
    el("span", { className: "usage-name" }, label(r)), el("span", { className: "muted" }, detail(r)), bar(r.by, from, provider, max), el("span", {}, String(count(r))))));
}

function providerUsageCard(p, data) {
  const top = data.skills.filter((s) => s.by[p.id]).sort((a, b) => b.by[p.id] - a.by[p.id]).slice(0, 5);
  return el("div", { className: "card" },
    el("h3", {}, p.name),
    field("Sessions read", String(p.sessions)),
    field("Skill loads", String(p.skill_loads)),
    field("MCP calls", String(p.mcp_calls)),
    top.length
      ? el("div", { className: "chips" }, ...top.map((s) => el("span", { className: "chip static" }, `${s.name} ${s.by[p.id]}`)))
      : el("p", { className: "muted" }, `No skill loads in the last ${data.days} days.`),
    el("div", { className: "button-row" }, el("a", { className: "button", href: `#/usage/analytics/${p.id}` }, icon("chart"), "Skills and tools")));
}

function byProvider(data) {
  const from = readers(data);
  const others = data.providers.filter((p) => !p.logs).map((p) => p.name);
  const total = (key) => from.reduce((sum, p) => sum + p[key], 0);
  return [
    el("div", { className: "stats wide" },
      stat(total("skill_loads"), "skill loads"),
      stat(total("mcp_calls"), "MCP calls"),
      stat(total("sessions"), "sessions read"),
      stat(from.length, "providers with logs")),
    el("div", { className: "grid" }, ...from.map((p) => providerUsageCard(p, data))),
    others.length ? el("p", { className: "meta" }, `No session logs that the page can read: ${others.join(", ")}.`) : null,
  ];
}

function analytics(data, provider) {
  const from = readers(data);
  const chosen = from.find((p) => p.id === provider);
  const count = (r) => (chosen ? r.by[chosen.id] ?? 0 : r.total);
  const filter = el("div", { className: "chips filter" },
    el("a", { className: `chip${chosen ? "" : " active"}`, href: "#/usage/analytics", ariaCurrent: chosen ? null : "page" }, "All providers"),
    ...from.map((p) => el("a", { className: `chip${chosen?.id === p.id ? " active" : ""}`, href: `#/usage/analytics/${p.id}`, ariaCurrent: chosen?.id === p.id ? "page" : null }, p.name)));
  const used = data.skills.filter((s) => count(s) > 0).sort((a, b) => count(b) - count(a));
  const unused = data.skills.filter((s) => count(s) === 0);
  const servers = data.mcp.filter((m) => count(m) > 0).sort((a, b) => count(b) - count(a));
  const tools = [...data.tools].sort((a, b) => count(b) - count(a));
  const byOwner = new Map();
  for (const s of unused) byOwner.set(s.owner, [...(byOwner.get(s.owner) ?? []), s.name]);
  const sum = (rows) => rows.reduce((n, r) => n + count(r), 0);
  const where = chosen ? `in ${chosen.name}` : "in all providers";
  return [
    filter,
    el("div", { className: "stats wide" },
      stat(sum(used), "skill loads"),
      stat(`${used.length}/${data.skills.length}`, "skills used"),
      stat(sum(tools), "tool uses"),
      stat(sum(servers), "MCP calls")),
    el("div", { className: "section-head" }, el("h2", {}, "Skills"), chosen ? null : legend(from)),
    used.length
      ? usageRows(used, (s) => s.name, (s) => s.owner, from, chosen?.id, count)
      : el("p", {}, `No skill loads ${where} in the last ${data.days} days.`),
    el("h2", {}, "Tools"),
    tools.length
      ? usageRows(tools, (t) => t.name, (t) => plural(t.skills.length + t.servers.length, "part"), from, chosen?.id, count)
      : el("p", {}, "The stack has no tools."),
    el("h2", {}, "MCP servers"),
    servers.length
      ? usageRows(servers, (m) => m.server, (m) => m.tool ?? "not in the stack", from, chosen?.id, count)
      : el("p", {}, `No MCP calls ${where} in the last ${data.days} days.`),
    el("h2", {}, `Unused skills (${unused.length})`),
    unused.length
      ? el("div", {}, ...[...byOwner].flatMap(([owner, names]) => [el("h4", {}, owner), el("div", { className: "chips" }, ...names.map((n) => el("span", { className: "chip static" }, n)))]))
      : el("p", {}, "Every skill loaded at least once."),
    el("p", { className: "meta" }, "A skill load is a Skill tool call or a /name command in Claude, and a read of SKILL.md in Codex and Copilot. A tool use is a load of its skills or a call to the MCP servers in its mcp.json. The logs stay on this computer."),
  ];
}

export function usageArea(rerender, tab, provider) {
  const active = tab === "analytics" ? "analytics" : "providers";
  const line = (data) => `The last ${data?.days ?? 30} days, from the session logs on this computer.`;
  return asyncArea(usage, "Usage", null, (data, redraw) => {
    freshAfterSaved(data, usage, redraw);
    return [
      usageTabs(active, provider),
      ...(active === "analytics" ? [] : [...limitsSection(), el("h2", {}, "Session logs")]),
      el("p", { className: "muted" }, line(data)),
      data.cached ? el("p", { className: "meta" }, `Saved counts from ${ago(data.readAt)}. Counting again.`) : null,
      ...(active === "analytics" ? analytics(data, provider) : byProvider(data)),
      el("div", { className: "button-row gap" }, again(usage, rerender, "Count again")),
    ];
  }, rerender);
}

// The skill and tool counts, for the Skills tab of the usage modal.
export function skillsUsage(rerender, provider) {
  return asyncArea(usage, null, null, (data, redraw) => {
    freshAfterSaved(data, usage, redraw);
    return [
      el("p", { className: "muted" }, `The last ${data.days} days, from the session logs on this computer.`),
      data.cached ? el("p", { className: "meta" }, `Saved counts from ${ago(data.readAt)}. Counting again.`) : null,
      ...analytics(data, provider),
      el("div", { className: "button-row gap" }, again(usage, rerender, "Count again")),
    ];
  }, rerender);
}

// --- Updates ----------------------------------------------------------------

const updates = cached("api/updates");

// On the Providers page each update asks first, as it changes the computer. The server builds the command, not the page.
// Yes puts the item in the queue of its installer. The row then shows Queued, Updating, and the result.
function askUpdate(item, onDone) {
  const yes = el("button", { type: "button", className: "primary" }, icon("download"), `Update ${item.name}`);
  yes.onclick = () => {
    closeInspector();
    enqueue([item], onDone);
    // The Updates page row shows the state. Other pages say where to follow it.
    if (location.hash !== "#/updates") toast(`The update for ${item.name} is queued. Check its progress with the update button at the bottom of the sidebar.`);
  };
  openInspector(`Update ${item.name}`,
    el("p", {}, `${shortVersion(item.installed) ?? "?"} to ${shortVersion(item.latest) ?? "the newest version"}, through ${item.source}.`),
    el("p", {}, el("code", {}, item.command)),
    el("p", { className: "warn" }, "This changes programs on this computer. Close the agent sessions that use it first."),
    el("p", { className: "muted" }, "Updates run one at a time for Homebrew and for each npm prefix. Updates with different installers or npm prefixes can run at the same time."),
    yes);
}

// One stable callback, so a run reads the list again once when it ends, however often the page redraws.
let pageRerender = null;
// Calls close together, such as the last item and the end of its run, redraw once.
// The sidebar footer reads the list again after each update, and the page shares that read, so the page does not read it again.
let refreshTimer = null;
const refreshUpdates = () => {
  clearTimeout(refreshTimer);
  refreshTimer = setTimeout(() => {
    if (location.hash.startsWith("#/updates")) pageRerender?.();
  }, 300);
};
// Each item that updates makes the page read the list again, so the item moves out of Updates at once.
let updatedSeen = 0;
onRun(() => {
  if (updatedSoFar() === updatedSeen) return;
  updatedSeen = updatedSoFar();
  refreshUpdates();
});

// A row reads like a row of the update dialog: the name and kind, the version, then the installer.
// The command sits in a tip next to the installer, so each row stays two short lines.
// A row that was not checked shows its version as the dialog does, with the copy icon for its command.
function updateRow(item, unread = false) {
  const version = item.outdated ? change(item) : unread ? unreadVersion(item)
    : el("span", { className: "mono muted" }, item.installed ? shortVersion(item.installed) : "version unknown");
  // Three columns, as in the dialog: the name and installer, the version, then the button.
  return el("div", { className: "row update-row" },
    el("div", { className: "update-who" },
      el("div", { className: "product-head" }, el("strong", {}, item.name), chip(kind(item))),
      el("span", { className: "update-how small-text" }, el("span", { className: "muted" }, via(item)), item.command ? commandTip(item.command, `page-${item.id}`) : "")),
    // A row with nothing to do has its changelog under the version, as the dialog has a changelog link on each row.
    el("div", { className: "update-version" }, version, item.outdated ? "" : changelogLink(fullName(item.name, kind(item)), item.changelog, item.id)),
    // A row with nothing to do has no button, so its version sits at the right end.
    // Update starts at once, as it does in the update dialog. What's new sits under the button, as in the dialog.
    item.outdated ? el("div", { className: "update-act" }, item.command ? updateControl(item, () => enqueue([item], refreshUpdates)) : badge("Update manually"),
      changelogLink(fullName(item.name, kind(item)), item.changelog, item.id, true)) : null);
}

export function updatesArea(rerender) {
  // The queue lives on the server, so a reload shows the updates that wait or run.
  pageRerender = rerender;
  resumeRun(refreshUpdates);
  return asyncArea(updates, "Updates", "Agent CLIs and apps. whystack updates each one with its installer.", (data) => {
    // The groups and names are those of the update dialog, so an item that was not read never shows as up to date.
    const parts = sort(data);
    const outdated = [...parts.ready, ...parts.byHand];
    const groups = [["Ready to update", outdated], ["Not checked", parts.unknown], ["Up to date", parts.current], ["Update themselves", parts.self]].filter(([, list]) => list.length);
    return [
      // Check again sits next to the first heading, so you can read the list again without a scroll to the end.
      el("div", { className: "section-head" }, el("h2", {}, groups[0]?.[0] ?? "Up to date"), again(updates, rerender, "Check again")),
      outdated.length || parts.unknown.length ? null : el("p", {}, "Everything that the page can check is up to date."),
      ...groups.flatMap(([name, list], n) => [n ? el("h2", {}, name) : null, el("div", { className: "rows" }, ...list.map((i) => updateRow(i, list === parts.unknown)))]),
    ];
  }, rerender);
}

// The sidebar update button and pill read the same list as the Updates page.
export function readUpdates(fresh = false) {
  if (fresh) updates.forget();
  return updates.get();
}

// --- Plan limits --------------------------------------------------------------

// Each provider has its own card. The saved cards show at once, then each card changes when its
// provider answers, so Codex does not wait for Claude. The server reads again after 5 minutes only.
const limitEntries = new Map();
const limitAsking = new Set();
let limitHolder = null;
// One hidden status line for the limits, so a screen reader hears each read start and end (WCAG 4.1.3).
let limitStatus = null;
const sayLimits = (text) => limitStatus?.isConnected && (limitStatus.textContent = text);
const limitName = (id) => limitEntries.get(id)?.name ?? id;

function drawLimits() {
  if (!limitHolder?.isConnected) return;
  keepFocus(limitHolder, () => limitHolder.replaceChildren(...(limitEntries.size
    ? [...limitEntries.values()].map((p) => limitCard(p, limitAsking.has(p.id)))
    : [el("p", { className: "muted" }, "Reading your plan limits.")])));
}

function askLimit(id, fresh) {
  if (limitAsking.has(id)) return;
  limitAsking.add(id);
  drawLimits();
  sayLimits(`Reading the ${limitName(id)} limits.`);
  getJson(`api/limits?id=${encodeURIComponent(id)}${fresh ? "&fresh=1" : ""}`)
    .then((entry) => {
      limitEntries.set(id, entry);
      sayLimits(`Read the ${limitName(id)} limits.`);
    }, (error) => {
      limitEntries.set(id, { ...limitEntries.get(id), stale: error.message });
      sayLimits(`Could not read the ${limitName(id)} limits: ${error.message}`);
    })
    .finally(() => {
      limitAsking.delete(id);
      drawLimits();
      // Welcome shows the fullest limit too, so it draws again on each answer.
      document.dispatchEvent(new Event("whystack-limits"));
    });
}

function askLimits(fresh) {
  if (limitEntries.size) return limitEntries.forEach((_, id) => askLimit(id, fresh));
  getJson("api/limits").then((data) => {
    for (const p of data.providers) if (!limitEntries.has(p.id)) limitEntries.set(p.id, p);
    data.providers.forEach((p) => askLimit(p.id, fresh));
  }, (error) => {
    limitHolder?.replaceChildren(el("p", { className: "warn" }, error.message));
    sayLimits(`Could not read the plan limits: ${error.message}`);
  });
}

// The limits that the app has read so far, one entry per provider, for Welcome.
export const limitList = () => [...limitEntries.values()];

// The skill loads and MCP calls of the last 30 days, for the most used tools and skills on Welcome.
export const readUsage = () => usage.get();

// The app starts the usage reads when it opens, so the data is often ready when you open Usage.
export function prefetchUsage() {
  usage.get().catch(() => {});
  askLimits(false);
}

function ago(seconds) {
  const minutes = Math.round((Date.now() / 1000 - seconds) / 60);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  return new Date(seconds * 1000).toLocaleString([], { weekday: "short", hour: "numeric", minute: "2-digit" });
}

export function resetText(at) {
  const when = typeof at === "number" ? new Date(at * 1000) : at ? new Date(at) : null;
  return when && !Number.isNaN(when.getTime()) ? `resets ${when.toLocaleString([], { weekday: "short", hour: "numeric", minute: "2-digit" })}` : "";
}

function limitBar(w) {
  const percent = Math.max(0, Math.min(100, w.percent));
  const when = resetText(w.resetsAt);
  return el("div", { className: w.active ? "limit" : "limit muted" },
    el("div", { className: "limit-head" }, el("span", {}, w.label), el("strong", {}, `${Math.round(percent)}% used`)),
    el("span", { className: "bar", role: "img", ariaLabel: `${w.label}: ${Math.round(percent)}% used` },
      el("span", { style: `width:${percent}%;background:${percent >= 90 ? "var(--warn)" : "var(--text)"}` })),
    when ? el("p", { className: "muted small-text when" }, when[0].toUpperCase() + when.slice(1)) : null);
}

// Resets work as in T3 Code: a confirm step, the same outcome words, and new limits after a reset.
const RESET_OUTCOME = {
  reset: "Reset applied. Your windows have cleared.",
  nothingToReset: "Nothing to reset right now.",
  noCredit: "No reset credit left.",
  alreadyRedeemed: "That credit was already redeemed.",
};

function timeOf(at) {
  const when = typeof at === "number" ? new Date(at * 1000) : at ? new Date(at) : null;
  return when && !Number.isNaN(when.getTime()) ? when : null;
}

function expiresIn(at) {
  const when = timeOf(at);
  if (!when) return null;
  const minutes = Math.max(0, Math.round((when.getTime() - Date.now()) / 60000));
  if (minutes < 60) return `${minutes} min`;
  if (minutes < 48 * 60) return `${Math.round(minutes / 60)} h`;
  return `${Math.round(minutes / 1440)} days`;
}

function until(at) {
  const when = timeOf(at);
  return when ? `until ${when.toLocaleString([], { weekday: "short", day: "numeric", month: "short", hour: "numeric", minute: "2-digit" })}` : "no end date";
}

// Claude names each kind of reset. Codex picks the next reset itself.
function resetChoices(p) {
  const r = p.resets;
  if (r?.options?.length) {
    return r.options.map((o) => {
      const expires = expiresIn(o.expiresAt);
      return {
        credit: o.id,
        label: o.label,
        summary: `${o.count} left${expires ? ` · expires in ${expires}` : ""}`,
        action: `Use ${o.label.toLowerCase().replace(/^fable/, "Fable")}`,
        confirm: `${o.label}: ${o.description} This cannot be undone.`,
      };
    });
  }
  const expires = expiresIn(r.nextExpiresAt);
  const banked = `${r.count} reset ${r.count === 1 ? "credit" : "credits"} banked`;
  return [{
    credit: null,
    label: `for ${p.name}`,
    summary: expires ? `${banked} · next expires in ${expires}` : banked,
    action: "Use reset",
    confirm: "This redeems one credit on your account and clears the current rate-limit windows. It cannot be undone.",
  }];
}

// The last reset message of each provider. The cards are drawn again after a reset, so it lives here.
const resetStatus = new Map();

// A redraw replaces the focused button, so the focus goes to the new one, or to the message while it is busy (WCAG 2.4.3).
// The focus moves to the new card only when it was in the old card, so a move to Close or a tab is kept (WCAG 2.4.3).
function drawAndFocus(p, choice) {
  const old = limitHolder?.querySelector(`[data-limit="${p.id}"]`);
  const focused = document.activeElement;
  const inCard = !focused || focused === document.body || Boolean(old?.contains(focused));
  drawLimits();
  if (!inCard) return;
  const card = limitHolder?.querySelector(`[data-limit="${p.id}"]`);
  const button = card?.querySelector(`button[data-choice="${choice.credit ?? "next"}"]:not(:disabled)`);
  (button ?? card?.querySelector(".reset-message"))?.focus();
}

// The reset that waits for a yes. The question shows in the card, not in the inspector, because the Usage
// modal makes everything outside it inert, so an inspector confirm could not be reached (WCAG 2.1.1).
let confirming = null;

function askReset(p, choice) {
  confirming = { id: p.id, credit: choice.credit ?? "next" };
  drawLimits();
  // The redemption cannot be undone, so the focus starts on Cancel. Enter then does no harm.
  limitHolder?.querySelector(`[data-limit="${p.id}"] [data-confirm="no"]`)?.focus();
}

function cancelReset(p, choice) {
  confirming = null;
  drawAndFocus(p, choice);
}

async function useReset(p, choice) {
  {
    confirming = null;
    resetStatus.set(p.id, "Using…");
    drawAndFocus(p, choice);
    let message;
    let failed = false;
    try {
      const result = await postJson("api/limits/reset", choice.credit ? { id: p.id, credit: choice.credit } : { id: p.id });
      if (result.limits) limitEntries.set(p.id, result.limits);
      message = RESET_OUTCOME[result.outcome] ?? result.outcome;
    } catch (error) {
      message = error.message || "Could not use the reset credit.";
      failed = true;
    }
    resetStatus.set(p.id, message);
    drawAndFocus(p, choice);
    // The card shows the result. The status line in the limits tells a screen reader (WCAG 4.1.3).
    sayLimits(`${p.name}: ${message}`);
    if (failed) toast(`${p.name}: ${message}`);
  }
}

function confirmBox(p, choice) {
  // The button reads the warning too, so a screen reader hears "It cannot be undone" with the action.
  const question = el("p", { className: "small-text", id: `reset-question-${p.id}-${choice.credit ?? "next"}` }, choice.confirm);
  const yes = el("button", { type: "button", className: "primary", onclick: () => useReset(p, choice) }, choice.action);
  yes.dataset.confirm = "yes";
  yes.setAttribute("aria-describedby", question.id);
  const no = el("button", { type: "button", onclick: () => cancelReset(p, choice) }, "Cancel");
  no.dataset.confirm = "no";
  const box = el("div", { className: "confirm", role: "group", ariaLabel: "Use a reset credit?" },
    question, el("div", { className: "button-row" }, yes, no));
  box.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    // Esc closes the question only, not the Usage modal around it.
    event.preventDefault();
    event.stopPropagation();
    cancelReset(p, choice);
  });
  return box;
}

// Each reset with until when it is good, then the buttons that use one.
function resetSection(p) {
  const status = resetStatus.get(p.id);
  const message = status ? el("p", { className: "small-text reset-message", tabIndex: -1 }, status) : null;
  if (!p.resets?.count) return message;
  const busy = status === "Using…";
  const items = (p.resets.items ?? []).map((item) =>
    el("li", {}, `${item.label}${item.count > 1 ? `, ${item.count} left` : ""}, ${until(item.expiresAt)}`));
  return el("div", { className: "resets" },
    el("h4", {}, "Resets"),
    items.length ? el("ul", { className: "small-text" }, ...items) : null,
    ...resetChoices(p).map((choice) => {
      // Two Claude buttons both say "Use", so each name also says which reset it uses (WCAG 2.4.6).
      // The Codex button says "Use reset", so its spoken name also says whose reset it uses.
      const button = el("button", { type: "button", disabled: busy, ariaLabel: choice.credit ? null : `${busy ? "Using" : choice.action} ${choice.label}` }, busy ? "Using…" : choice.action);
      button.dataset.choice = choice.credit ?? "next";
      button.onclick = () => askReset(p, choice);
      const asked = confirming?.id === p.id && confirming.credit === (choice.credit ?? "next");
      return asked ? confirmBox(p, choice) : el("div", { className: "button-row" }, button, el("span", { className: "muted small-text" }, choice.summary));
    }),
    message);
}

// The CLIs report the plan as an id, such as "prolite".
const PLAN_NAMES = { free: "Free", plus: "Plus", pro: "Pro", prolite: "Pro Lite", max: "Max", team: "Team", enterprise: "Enterprise" };
const planName = (id) => PLAN_NAMES[id] ?? id.charAt(0).toUpperCase() + id.slice(1);

const LIMIT_SOURCE = { log: "from the newest Codex log", "app-server": "from Codex" };

function limitCard(p, asking) {
  const read = p.readAt ? `Read ${ago(p.readAt)}${LIMIT_SOURCE[p.source] ? ` ${LIMIT_SOURCE[p.source]}` : ""}.` : "";
  const card = el("div", { className: "card limit-card" },
    el("div", { className: "product-head" }, el("h3", {}, p.name), p.plan ? badge(planName(p.plan)) : null),
    ...(p.pending || (!p.windows && !p.error)
      ? [el("p", { className: "muted" }, "Asking for the plan limits.")]
      : p.error
        ? [el("p", { className: "muted" }, p.error)]
        : [
          ...p.windows.map(limitBar),
          p.windows.length ? null : el("p", { className: "muted" }, "No limits reported."),
          resetSection(p),
        ]),
    p.stale ? el("p", { className: "warn small-text" }, `Could not read again: ${p.stale}`) : null,
    el("p", { className: "meta" }, asking && !p.pending ? `${read} Asking again.`.trim() : read));
  card.dataset.limit = p.id;
  return card;
}

// The plan limits come from each CLI, which asks its provider. It sends no prompt.
export function limitsSection() {
  // A fresh section starts with no open question, so a confirm never waits on a page you left.
  confirming = null;
  limitHolder = el("div", { className: "grid pair" });
  limitStatus = el("p", { className: "visually-hidden", role: "status" });
  drawLimits();
  askLimits(false);
  const button = el("button", { type: "button" }, icon("sync"), "Refresh limits");
  button.onclick = () => askLimits(true);
  return [el("div", { className: "section-head" }, el("h2", {}, "Plan limits"), button), limitStatus, limitHolder];
}

// --- First run --------------------------------------------------------------

// First run asks one question: use the default stack? Each kind shows only the fields that it needs.
const KINDS = [
  { id: "default", label: "Yes, use the default stack", line: "The app clones whystack-default from GitHub into ~/.whystack/stack. The stack has engineering, design, and marketing roles with their skills and tools. You can change your copy." },
  { id: "empty", label: "No, start empty", line: "The app makes a bare stack in ~/.whystack/stack. It has roles/core for the skills every mode gets. It also has tools/, agents/, and both marketplaces." },
  { id: "own", label: "No, use my own stack", line: "Clone your stack from its git URL into ~/.whystack/stack, or link ~/.whystack/stack to a stack folder on this computer.", wait: "A git URL gets a clone, which can take a minute." },
];

// The agents that the setup found installed and signed in. whystack uses only the checked ones.
function setupAgents() {
  const boxes = [];
  const list = el("div", { className: "setup-agents" }, el("p", { className: "muted small-text" }, "Looking for agents on this computer."));
  const node = el("fieldset", { className: "kinds" },
    el("legend", {}, "Agents found on this computer"),
    el("p", { className: "muted small-text" }, "whystack uses only the agents that you connect. It asks before it uses a new one."),
    list);
  getJson("api/providers?fresh=1").then((data) => {
    // The server marks an agent found when it is installed, and signed in where it has a sign-in check.
    const rows = data.companies.flatMap((c) => c.products).filter((p) => p.found);
    if (!rows.length) {
      list.replaceChildren(el("p", { className: "muted small-text" }, "No agent found. You can connect one later on the Providers page."));
      return;
    }
    list.replaceChildren(...rows.map((p) => {
      // Only an agent whose sign-in check says signed in starts checked. One with no check starts not used.
      const box = el("input", { type: "checkbox", checked: p.auth?.state === "signed_in", value: p.id, id: `setup-agent-${p.id}` });
      boxes.push(box);
      return el("label", { className: "setup-agent", htmlFor: box.id }, box,
        el("span", {}, p.name),
        badge(p.auth?.state === "signed_in" ? "signed in" : "installed", "on"));
    }));
  }, () => list.replaceChildren(el("p", { className: "muted small-text" }, "The agents could not be read. You can connect them later on the Providers page.")));
  return { node, chosen: () => boxes.filter((b) => b.checked).map((b) => b.value) };
}

export function setupPage() {
  let kind = KINDS[0];
  const agents = setupAgents();
  const from = el("input", { type: "text", placeholder: "https://github.com/you/stack.git or ~/stack", spellcheck: false, autocomplete: "off", id: "setup-from" });
  const fromField = el("label", { hidden: true }, el("span", { className: "muted" }, "Git URL of your stack, or its folder on this computer"), from);
  const folders = el("textarea", { rows: 3, placeholder: "~/workspace", spellcheck: false });
  const message = el("p", { className: "small-text gap", role: "status" });
  const submit = el("button", { type: "submit", className: "primary" }, "Set up");
  const pick = (next) => {
    kind = next;
    fromField.hidden = kind.id !== "own";
    from.required = kind.id === "own";
  };
  const choices = el("fieldset", { className: "kinds" },
    el("legend", {}, "Use the default stack?"),
    ...KINDS.map((k, i) => {
      const radio = el("input", { type: "radio", name: "kind", value: k.id, checked: i === 0, id: `kind-${k.id}` });
      radio.onchange = () => pick(k);
      return el("label", { className: "kind", htmlFor: `kind-${k.id}` }, radio,
        el("span", {}, el("b", {}, k.label), el("span", { className: "muted" }, k.line)));
    }));
  const form = el("form", { className: "form setup" },
    choices,
    fromField,
    el("label", {}, el("span", { className: "muted" }, "Folders that hold your projects, one per line"), folders),
    agents.node,
    submit,
    message);
  form.onsubmit = async (event) => {
    event.preventDefault();
    submit.disabled = true;
    message.className = "small-text gap muted";
    const clones = kind.id === "own" && /^(https:|ssh:|git@)/.test(from.value.trim());
    message.textContent = `Setting up. ${clones ? kind.wait : ""}`.trim();
    try {
      await postJson("api/setup", { kind: kind.id, from: kind.id === "own" ? from.value : "" });
      // The stack exists now, so the connected list goes to its state folder.
      await postJson("api/connections/setup", { ids: agents.chosen() }).catch(() => null);
      const failed = await saveWorkspaces(folders.value);
      if (failed.length) {
        message.className = "small-text gap warn";
        message.textContent = `The stack is set up. Some project folders were not added: ${failed.join(" ")} Add them on the Projects page.`;
        setTimeout(() => location.reload(), 4000);
        return;
      }
      location.reload();
    } catch (error) {
      message.className = "small-text gap warn";
      message.textContent = error.message;
      submit.disabled = false;
    }
  };
  return [
    el("div", { className: "welcome" },
      el("h1", { className: "hero" }, "Set up whystack"),
      el("p", { className: "lead muted" }, "Your stack is the ~/.whystack/stack folder. It holds roles, skills, and agent settings. Each role is a mode you can choose for a project. Choose how to start. Select the folders that hold your projects."),
      form,
      el("p", { className: "meta" }, "This runs whystack init, so the whystack command makes the same stack. A cloned stack is a git repo. To keep it on more computers, push it to a repo of your own.")),
  ];
}
