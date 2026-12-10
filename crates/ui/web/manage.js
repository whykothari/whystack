import { el, icon, badge, pre, field, getJson, postJson, openInspector, closeInspector, focusLost, toast, keepFocus, announce, shortVersion } from "./dom.js";
import { explorer, saveWorkspaces, approvalFiles, folderPicker } from "./projects.js";
import { enqueue, resumeRun, onRun, afterCheck, updatedSoFar } from "./updaterun.js";
import { updateControl, via, commandTip, chip, change, kind, changelogLink, sort, fullName, unreadVersion } from "./updaterows.js";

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

function cached(url) {
  let promise = null;
  return {
    get: () => (promise ??= getJson(url)),
    forget: () => (promise = null),
    refresh: () => keepOnFail(getJson(url), (next) => (promise = next)),
  };
}

function keepOnFail(next, keep) {
  return next.then((data) => {
    keep(next);
    return data;
  });
}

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

function freshAfterSaved(data, source, rerender) {
  if (!data.cached) return;
  const read = (tries) => source.refresh().then(rerender, (error) => {
    if (tries > 1) setTimeout(() => read(tries - 1), RETRY_WAIT);
    else toast(`Could not read again: ${sentence(error.message)} The page shows the saved copy.`);
  });
  read(2);
}

const RETRY_WAIT = 3000;

const sentence = (text) => `${text}`.replace(/\.?$/, ".");

const mac = cached("api/mac");
const projects = cached("api/projects");
const usage = savedFirst("api/usage");
const providers = savedFirst("api/providers");

function asyncArea(source, title, line, build, rerender) {
  const h1 = el("h1");
  const head = (data) => {
    h1.textContent = typeof title === "function" ? title(data) : title;
    return [title ? h1 : null, line ? el("p", { className: "muted" }, line) : null];
  };
  const status = el("p", { className: "muted", role: "status" }, "Reading this computer.");
  const holder = el("div", {}, ...head(null), status);
  const fill = (...nodes) => {
    keepFocus(holder, () => holder.replaceChildren(...nodes.filter(Boolean)));
    focusLost();
  };
  const redraw = () => holder.isConnected && rerender();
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

function again(source, rerender, label = "Read again", className = "") {
  const button = el("button", { type: "button", className }, icon("sync"), label);
  button.dataset.again = label;
  button.onclick = async () => {
    if (button.ariaDisabled === "true") return;
    button.ariaDisabled = "true";
    button.lastChild.textContent = "Reading…";
    announce("Reading again.");
    const error = await source.refresh().then(() => null, (e) => e);
    if (!error) announce("The read is done. The page shows the new data.");
    else toast(`Could not read again: ${sentence(error.message)} The page shows the last copy.`);
    button.ariaDisabled = "false";
    button.lastChild.textContent = label;
    if (!button.isConnected) return;
    const kept = document.activeElement === button || document.activeElement === document.body;
    rerender();
    if (kept) setTimeout(() => document.querySelector(`button[data-again="${label}"]`)?.focus());
  };
  return button;
}

const COMMANDS = [
  { id: "status", title: "Status", line: "Count the files that changed in the whystack repo on this computer." },
  { id: "log", title: "Changelog", line: "Show what whystack changed on this computer." },
  {
    id: "link",
    title: "Link again",
    line: "Link the agent files and the core skills again, and copy the skills off, the plugins, and the hooks of agents/stack.toml into the Claude and Codex settings. A role is never linked to this computer.",
    confirm: "This changes files in ~/.agents, ~/.claude, and ~/.codex. A real file in the way moves to the whystack backup folder.",
  },
];

async function runCommand(command, onDone) {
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

function commandList(onDone, ask = {}) {
  return el("div", { className: "actions" }, ...COMMANDS.map((command) => {
    const button = el("button", { type: "button", className: "action", onclick: () => (ask[command.id] ?? (() => askCommand(command, onDone)))() },
      icon(command.confirm ? "play" : "terminal"), command.title,
      el("span", { className: "muted small-text inline" }, command.line));
    button.dataset.focusKey = `command:${command.id}`;
    return button;
  }));
}

function nowText(row) {
  if (row.now) return row.now;
  return row.state === "file" ? "a real file, not a link" : "no link";
}

function moveText(row) {
  if (row.role === "") return "removed, because its target is gone";
  if (row.state === "broken" && row.now === row.target) return "left as is, because the file is gone from the repo";
  if (row.state === "file") return `moved to the backup folder, then linked to ${row.target}`;
  return row.target;
}

function linkRows(rows) {
  return el("div", { className: "rows" }, ...rows.map((row) => {
    const ok = row.state === "ok";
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
      stat(data.changed, data.branch ? `changed files on ${data.branch}` : "changed files in the repo"));
    const repoLine = el("p", { className: "meta wrap-any" }, `Repo: ${data.repo}`);
    const fix = el("button", { type: "button", onclick: () => confirmLink(bad, reload) }, icon("link"), "Fix with whystack link");
    fix.dataset.focusKey = "fix-link";
    fix.dataset.fallback = "#needs-fix";
    const needs = [
      el("h2", { id: "needs-fix", tabIndex: -1 }, "Needs a fix"),
      bad.length ? linkRows(bad) : el("p", {}, "Every link points to the repo."),
      bad.length ? el("div", { className: "button-row gap" }, fix) : null,
    ];
    return [
      ...(bad.length ? [...needs, stats, repoLine] : [stats, repoLine, ...needs]),
      el("h2", {}, "Agent files"),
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
      commandList(reload, { link: () => confirmLink(bad, reload) }),
      el("div", { className: "button-row gap" }, again(mac, rerender)),
    ];
  }, rerender);
}

function projectCard(project, index) {
  return el("a", { className: "card", href: `#/projects/${index}` },
    el("h3", {}, project.name || project.dir),
    el("p", { className: "muted clamp" }, project.dir),
    el("div", { className: "badges" }, badge(project.role), project.worktree ? badge(`worktree of ${project.worktree}`) : null,
      project.exists ? null : badge("not on this computer", "warning")));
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
  const trustBox = el("input", { type: "checkbox" });
  run.onclick = async () => {
    openInspector("Change mode", el("p", { className: "muted" }, `Running whystack mode ${role}.`));
    try {
      const result = await postJson("api/use", { dir: project.dir, role, yes: Boolean(yes), trustCodex: trustBox.checked });
      const output = result.output || "";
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
      ? "This removes what whystack mode wrote: the Claude plugins, the MCP servers, and the Codex config of the project."
      : "This writes the pick in .whystack/config.toml, writes .claude/settings.local.json and .codex/config.toml in the project, and adds MCP servers to Claude."),
    yes ? el("p", { className: "warn" }, [
      "With --yes, whystack applies the file that the repo has.",
      Array.isArray(yes) && yes.some((f) => f.endsWith(".whystack/config.toml")) ? `It applies every key in ${yes.filter((f) => f.endsWith(".whystack/config.toml")).join(" and ")}.` : "",
      Array.isArray(yes) && yes.some((f) => f.endsWith(".codex/config.toml")) ? `It trusts the repo in Codex, so Codex reads every key in ${yes.filter((f) => f.endsWith(".codex/config.toml")).join(" and ")}.` : "",
    ].filter(Boolean).join(" ")) : null,
    role === "none" ? null : el("label", { className: "small-text" }, trustBox, " Trust this project in Codex. Codex then reads its .codex files and runs their hooks and MCP servers."),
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
      el("div", { className: "badges" }, badge(project.role), project.exists ? null : badge("not on this computer", "warning")),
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

function updateSlot(p, onDone, badges) {
  const slot = el("span", { className: "update-slot" });
  updates.get().then((data) => {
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

const ACP_NAME = "ACP registry";

const acp = savedFirst("api/acp");

let acpQuery = "";

function acpDetail(products, rerender) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the ACP registry."));
  const status = el("p", { role: "status" });
  const warn = (text) => { status.className = "warn"; status.textContent = text; };
  const here = new Set(products.filter(found).map((p) => p.id));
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
      else if (count.textContent) count.textContent = `All ${data.agents.length} agents shown.`;
    };
    search.oninput = () => {
      acpQuery = search.value;
      show();
    };
    show();
    holder.replaceChildren(...[
      el("p", { className: "muted" }, `${data.agents.length} agents that speak the Agent Client Protocol, from the public registry, read at ${new Date(data.fetchedAt * 1000).toLocaleString()}. The page installs none of them.`),
      el("div", { className: "button-row" }, search, again(acp, rerender, "Read the registry again", "small")),
      count,
      list,
    ]);
    focusLost();
    if (data.error) warn(`The registry did not answer, so this is the saved copy: ${data.error}`);
  };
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
    agents.length ? el("p", { className: "muted" }, "The MCP servers of your user, with their switches and sign-in, are on each tool page under ", el("a", { href: "#/plugins/type/tool" }, "Plugins"), ".") : null);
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

function serverName(name) {
  if (name.startsWith("claude.ai ")) return [el("span", { className: "prefix" }, "claude.ai "), name.slice(10)];
  const plugin = name.match(/^plugin:([^:]+):(.+)$/);
  if (plugin) return [el("span", { className: "prefix" }, `plugin ${plugin[1] === plugin[2] ? "" : `${plugin[1]} `}`), plugin[2]];
  return [name];
}

const SIGN_IN_ELSEWHERE = { claude: "Sign in with /mcp in Claude.", codex: "Run codex mcp login.", opencode: "Run opencode mcp auth." };

const MCP_RANK = { needs_login: 0, failed: 0, pending: 1 };
const mcpRank = (server, agents) => Math.min(...agents.map((a) => MCP_RANK[server[a]?.state] ?? 2));

const AGENT_NAMES = { claude: "Claude", codex: "Codex", opencode: "OpenCode", antigravity: "Antigravity", cursor: "Cursor", vscode: "VS Code", copilot: "Copilot" };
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

const mcpLast = new Map();
const mcpPending = new Map();

export function mcpSection(project, line = "The servers of this project, with the servers of your user.", only = null, options = {}) {
  const { pick = null, layout = "table", title = "MCP servers", auto = false, onData = null, empty = null } = options;
  const key = options.key ?? `${project.dir}|${only ?? ""}`;
  const holder = el("div", {}, el("div", { className: "rows" }, el("div", { className: "row empty" }, el("span", { className: "muted" }, "Not checked yet."))));
  const check = el("button", { type: "button" }, icon("sync"), "Check servers");
  const status = el("p", { className: "visually-hidden", role: "status" });
  let timer = null;
  let drawn = false;

  const load = async (fresh = true) => {
    clearTimeout(timer);
    check.ariaDisabled = "true";
    if (drawn) holder.ariaBusy = "true";
    else holder.replaceChildren(el("p", { className: "muted" }, "Asking each agent. This can take a while."));
    status.textContent = "Asking each agent. This can take a while.";
    try {
      if (!mcpPending.has(key)) mcpPending.set(key, getJson(`api/mcp?dir=${encodeURIComponent(project.dir)}${fresh ? "&fresh=1" : ""}`).finally(() => mcpPending.delete(key)));
      const data = await mcpPending.get(key);
      const at = data.checkedAt ? new Date(data.checkedAt * 1000) : new Date();
      mcpLast.set(key, { data, at });
      holder.ariaBusy = null;
      show(data, at);
      if (data.cached) return load();
    } catch (error) {
      const note = el("p", { className: "warn" }, `The check failed: ${sentence(error.message)}${drawn ? " The page shows the last check." : ""}`);
      holder.ariaBusy = null;
      if (drawn) {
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
      await mcpPending.get(key)?.catch(() => {});
      const result = await postJson(`api/mcp/${kind}`, { dir: project.dir, agent, name });
      if (kind === "logout") {
        closeInspector();
        if (!result.ok) openInspector("Log out", el("p", { className: "warn" }, `${agent} mcp logout ${name} failed.`));
        await load();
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
      const done = `${on ? "Removed" : "Added"} ${name} ${on ? "from" : "to"} ${AGENT_NAMES[agent]}.`;
      on = !on;
      button.ariaChecked = String(on);
      button.title = on ? `Remove from ${AGENT_NAMES[agent]}` : `Add to ${AGENT_NAMES[agent]}`;
      button.ariaDisabled = null;
      status.textContent = done;
      const failed = await load();
      status.textContent = failed ? `${done} The check after it failed: ${failed} Use Check servers to try again.` : done;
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
    const focusKey = `${agent}:${server.name}`;
    const parts = [];
    if (info.switch) parts.push(switchFor(agent, server.name, info.on));
    parts.push(badge(text, tone));
    if (info.plugin) parts.push(el("span", { className: "muted small-text mcp-detail" }, "from the plugin"));
    if (info.why) parts.push(el("span", { className: "muted small-text mcp-detail" }, `Cannot turn on: ${info.why}`));
    if (info.detail && !job) parts.push(el("span", { className: "muted small-text mcp-detail" }, info.detail));
    const waiting = job?.state === "waiting";
    if (info.remote && !waiting && info.state === "needs_login") {
      parts.push(el("button", { type: "button", className: "small", ariaLabel: `Sign in to ${server.name} in ${AGENT_NAMES[agent]}`, onclick: () => act("login", agent, server.name) }, "Sign in"));
    } else if (info.remote && !job && info.state === "ok" && info.auth !== "token" && info.auth !== "none") {
      parts.push(el("button", { type: "button", className: "small quiet", ariaLabel: `Log out of ${server.name} in ${AGENT_NAMES[agent]}`, onclick: () => askLogout(agent, server.name) }, "Log out"));
    } else if (!waiting && info.state === "needs_login") {
      parts.push(el("span", { className: "muted small-text" }, SIGN_IN_ELSEWHERE[agent] ?? `Sign in from ${AGENT_NAMES[agent] ?? agent}.`));
    }
    for (const node of parts) if (node.tagName === "BUTTON") node.dataset.focusKey = node.classList.contains("switch") ? `${focusKey}:switch` : focusKey;
    return el("span", { className: "mcp-cell" }, ...parts);
  };

  const agentRows = (data) => data.servers.filter((server) => data.agents.some((a) => server[a] && server[a].copy !== false)).map((server) => el("div", { className: "tool-server" },
    data.servers.length > 1 || options.named ? el("h3", {}, ...serverName(server.name)) : null,
    el("div", { className: "rows", role: "list", ariaLabel: `${server.name} in each agent` },
      ...data.agents.filter((a) => server[a]?.copy !== false).map((a) => el("div", { className: "row agent-row", role: "listitem" },
        el("span", {}, AGENT_NAMES[a] ?? a), cell(a, server, data.jobs, data.errors?.[a]))))));

  const show = (all, at) => {
    drawn = true;
    onData?.(all, at);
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
        ? el("div", { className: "rows", role: "table", ariaLabel: "MCP servers", style: `--agents:${data.agents.length}` },
          el("div", { className: "row mcp-row head", role: "row" }, el("span", { role: "columnheader" }, "Server"),
            ...data.agents.map((a) => el("span", { role: "columnheader" }, AGENT_NAMES[a] ?? a))),
          ...[...data.servers].sort((x, y) => mcpRank(x, data.agents) - mcpRank(y, data.agents)).map((server) => el("div", { className: "row mcp-row", role: "row" },
            el("span", { role: "rowheader" }, ...serverName(server.name), server.stack ? el("span", { className: "prefix", title: `In the stack, in ${server.stack}` }, " · stack") : null),
            ...data.agents.map((a) => {
              const node = cell(a, server, data.jobs, data.errors?.[a]);
              node.role = "cell";
              node.dataset.agent = AGENT_NAMES[a] ?? a;
              return node;
            }))))
        : el("p", {}, only ? "These agents list no MCP server." : "No agent lists an MCP server in this project.")));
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

  check.onclick = () => check.ariaDisabled === "true" || load();
  const last = mcpLast.get(key);
  if (last) {
    show(last.data, last.at);
    if (last.data.cached) load();
  } else if (auto) load(false);
  const how = layout === "agents" ? line : `${line} ${mcpHow(only)}${project.dir === "~" ? " A switch adds a server to Claude or Codex, or removes it, through its CLI. The page keeps a copy, so an off server stays here." : ""}`;
  return [el("div", { className: "section-head" }, el("h2", {}, title), check), el("p", { className: "muted" }, how), status, holder];
}

export function lastToolCheck() {
  return mcpLast.get(TOOLS_KEY)?.data ?? null;
}
export const TOOLS_KEY = "~|tools";

const TONES = [
  "var(--text)",
  "repeating-linear-gradient(135deg, var(--text) 0 2px, transparent 2px 4px)",
  "radial-gradient(circle, var(--muted) 1px, transparent 1.3px) 0 0 / 3px 3px",
  "repeating-linear-gradient(90deg, var(--muted) 0 2px, transparent 2px 4px)",
];

function readers(data) {
  return data.providers.filter((p) => p.logs).map((p, i) => ({ ...p, tone: TONES[i % TONES.length] }));
}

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

const updates = cached("api/updates");

function askUpdate(item, onDone) {
  const yes = el("button", { type: "button", className: "primary" }, icon("download"), `Update ${item.name}`);
  yes.onclick = () => {
    closeInspector();
    enqueue([item], onDone);
    if (location.hash !== "#/updates") toast(`The update for ${item.name} is queued. Check its progress with the update button at the bottom of the sidebar.`);
  };
  openInspector(`Update ${item.name}`,
    el("p", {}, `${shortVersion(item.installed) ?? "?"} to ${shortVersion(item.latest) ?? "the newest version"}, through ${item.source}.`),
    el("p", {}, el("code", {}, item.command)),
    el("p", { className: "warn" }, "This changes programs on this computer. Close the agent sessions that use it first."),
    el("p", { className: "muted" }, "Updates run one at a time for Homebrew and for each npm prefix. Updates with different installers or npm prefixes can run at the same time."),
    yes);
}

let pageRerender = null;
let refreshTimer = null;
const refreshUpdates = () => {
  clearTimeout(refreshTimer);
  refreshTimer = setTimeout(() => {
    if (location.hash.startsWith("#/updates")) pageRerender?.();
  }, 300);
};
afterCheck(refreshUpdates);
let updatedSeen = 0;
onRun(() => {
  if (updatedSoFar() === updatedSeen) return;
  updatedSeen = updatedSoFar();
  refreshUpdates();
});

function updateRow(item, unread = false) {
  const version = item.outdated ? change(item) : unread ? unreadVersion(item)
    : el("span", { className: "mono muted" }, item.installed ? shortVersion(item.installed) : "version unknown");
  return el("div", { className: "row update-row" },
    el("div", { className: "update-who" },
      el("div", { className: "product-head" }, el("strong", {}, item.name), chip(kind(item))),
      el("span", { className: "update-how small-text" }, el("span", { className: "muted" }, via(item)), item.command ? commandTip(item.command, `page-${item.id}`) : "")),
    el("div", { className: "update-version" }, version, item.outdated ? "" : changelogLink(fullName(item.name, kind(item)), item.changelog, item.id)),
    item.outdated ? el("div", { className: "update-act" }, item.command ? updateControl(item, () => enqueue([item], refreshUpdates)) : badge("Update manually"),
      changelogLink(fullName(item.name, kind(item)), item.changelog, item.id, true)) : null);
}

export function updatesArea(rerender) {
  pageRerender = rerender;
  resumeRun(refreshUpdates);
  return asyncArea(updates, "Updates", "Agent CLIs and apps. whystack updates each one with its installer.", (data) => {
    const parts = sort(data);
    const outdated = [...parts.ready, ...parts.byHand];
    const groups = [["Ready to update", outdated], ["Not checked", parts.unknown], ["Up to date", parts.current], ["Update themselves", parts.self]].filter(([, list]) => list.length);
    return [
      el("div", { className: "section-head" }, el("h2", {}, groups[0]?.[0] ?? "Up to date"), again(updates, rerender, "Check again")),
      outdated.length || parts.unknown.length ? null : el("p", {}, "Everything that the page can check is up to date."),
      ...groups.flatMap(([name, list], n) => [n ? el("h2", {}, name) : null, el("div", { className: "rows" }, ...list.map((i) => updateRow(i, list === parts.unknown)))]),
    ];
  }, rerender);
}

export function readUpdates(fresh = false) {
  if (fresh) updates.forget();
  return updates.get();
}

const limitEntries = new Map();
const limitAsking = new Set();
let limitHolder = null;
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

export const limitList = () => [...limitEntries.values()];

export const readUsage = () => usage.get();
export const readUsageAgain = () => usage.refresh();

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

const resetStatus = new Map();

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

let confirming = null;

function askReset(p, choice) {
  confirming = { id: p.id, credit: choice.credit ?? "next" };
  drawLimits();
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
    sayLimits(`${p.name}: ${message}`);
    if (failed) toast(`${p.name}: ${message}`);
  }
}

function confirmBox(p, choice) {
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
    event.preventDefault();
    event.stopPropagation();
    cancelReset(p, choice);
  });
  return box;
}

function resetSection(p) {
  const status = resetStatus.get(p.id);
  const message = status ? el("p", { className: "small-text reset-message", tabIndex: -1 }, status) : null;
  if (p.resets?.error) return el("div", { className: "resets" }, el("p", { className: "small-text muted" }, p.resets.error), message);
  if (!p.resets?.count) return message;
  const busy = status === "Using…";
  const items = (p.resets.items ?? []).map((item) =>
    el("li", {}, `${item.label}${item.count > 1 ? `, ${item.count} left` : ""}, ${until(item.expiresAt)}`));
  return el("div", { className: "resets" },
    el("h4", {}, "Resets"),
    items.length ? el("ul", { className: "small-text" }, ...items) : null,
    ...resetChoices(p).map((choice) => {
      const button = el("button", { type: "button", disabled: busy, ariaLabel: choice.credit ? null : `${busy ? "Using" : choice.action} ${choice.label}` }, busy ? "Using…" : choice.action);
      button.dataset.choice = choice.credit ?? "next";
      button.onclick = () => askReset(p, choice);
      const asked = confirming?.id === p.id && confirming.credit === (choice.credit ?? "next");
      return asked ? confirmBox(p, choice) : el("div", { className: "button-row" }, button, el("span", { className: "muted small-text" }, choice.summary));
    }),
    message);
}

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

export function limitsSection() {
  confirming = null;
  limitHolder = el("div", { className: "grid pair" });
  limitStatus = el("p", { className: "visually-hidden", role: "status" });
  drawLimits();
  askLimits(false);
  const button = el("button", { type: "button" }, icon("sync"), "Refresh limits");
  button.onclick = () => askLimits(true);
  return [el("div", { className: "section-head" }, el("h2", {}, "Plan limits"), button), limitStatus, limitHolder];
}

const KINDS = [
  { id: "default", label: "Yes, use the default stack", line: "The app clones whystack-default from GitHub into ~/.whystack/stack. The stack has engineering, design, and marketing roles with their skills and tools. You can change your copy." },
  { id: "empty", label: "No, start empty", line: "The app clones the empty stack from GitHub into ~/.whystack/stack. It has roles/core for the skills every mode gets. It also has tools/, agents/, and both marketplaces." },
  { id: "own", label: "No, use my own stack", line: "Clone your stack from its git URL into ~/.whystack/stack, or link ~/.whystack/stack to a stack folder on this computer.", wait: "A git URL gets a clone, which can take a minute." },
];

function setupAgents() {
  const boxes = [];
  const list = el("div", { className: "setup-agents" }, el("p", { className: "muted small-text" }, "Looking for agents on this computer."));
  const node = el("fieldset", { className: "kinds" },
    el("legend", {}, "Agents found on this computer"),
    el("p", { className: "muted small-text" }, "whystack uses only the agents that you connect. It asks before it uses a new one."),
    list);
  getJson("api/providers?fresh=1").then((data) => {
    const rows = data.companies.flatMap((c) => c.products).filter((p) => p.found);
    if (!rows.length) {
      list.replaceChildren(el("p", { className: "muted small-text" }, "No agent found. You can connect one later on the Providers page."));
      return;
    }
    list.replaceChildren(...rows.map((p) => {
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
  const folders = folderPicker();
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
    el("fieldset", { className: "kinds" },
      el("legend", {}, "Folders with projects"),
      el("p", { className: "muted small-text" }, "Pick each folder that holds your projects. whystack lists the projects inside it."),
      folders.node),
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
      await postJson("api/connections/setup", { ids: agents.chosen() }).catch(() => null);
      const failed = await saveWorkspaces(folders.paths().join("\n"));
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
