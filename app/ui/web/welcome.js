import { el, icon, pre, openInspector } from "./dom.js";
import { openCheck, checkResult, checkRunning } from "./check.js";

// The descriptions follow the usage text in bin/whystack.
// Each action works on this computer, so only the manage view has them.
function actions(model) {
  const roles = model ? model.roles.map((r) => r.name).join(" ") : "<roles>";
  return [
    { icon: "check", title: "Run check", run: () => openCheck(true) },
    { icon: "link", title: "Link roles to this computer", line: "Link the agent files and the skills of these roles.", command: `whystack link --roles "${roles}"` },
    { icon: "use", title: "Use a role in a project", line: "Apply a role or sub-role config to a git repo. \"none\" removes it.", command: "whystack use <role> <dir>" },
    { icon: "sync", title: "Sync this computer", line: "Find whystack changes on this computer, commit them, pull, push, and link again.", command: "whystack sync", warning: "This commits and pushes." },
  ];
}

const EXPLORE = [
  { icon: "stack", title: "Browse the stack", href: "#/stack", views: ["hosted"] },
  { icon: "stack", title: "Manage roles", href: "#/roles", views: ["manage"] },
  { icon: "bolt", title: "Manage skills", href: "#/skills", views: ["manage"] },
  { icon: "terminal", title: "Manage tools", href: "#/tools", views: ["manage"] },
  { icon: "branch", title: "Manage hooks", href: "#/hooks", views: ["manage"] },
  { icon: "mac", title: "See this computer", href: "#/mac", views: ["manage"] },
  { icon: "folder", title: "See projects", href: "#/projects", views: ["manage"] },
  { icon: "chart", title: "See usage", href: "#/usage", views: ["manage"] },
  { icon: "download", title: "Install whystack", href: "#/install", views: ["hosted"] },
  { icon: "history", title: "See what changed", href: "#/changes", views: ["hosted"] },
  { icon: "message", title: "Send feedback", href: "#/feedback", views: ["hosted"] },
];

const FLOW = [
  ["Repo", "Roles, skills, and agent config"],
  ["whystack link", null],
  ["This computer", "~/.agents, ~/.claude, ~/.codex"],
  ["whystack use", null],
  ["Projects", "Local config that git never sees"],
];

function showAction(action) {
  const copy = el("button", { type: "button" }, "Copy command");
  copy.onclick = () => navigator.clipboard.writeText(action.command).then(() => (copy.textContent = "Copied"));
  openInspector(
    action.title,
    el("p", {}, action.line),
    action.warning ? el("p", { className: "warn" }, action.warning) : null,
    pre(action.command),
    copy,
    el("p", { className: "muted small-text gap" }, "Copy this command and run it in a terminal."),
  );
}

function glance(model) {
  if (!model) return [el("p", { className: "muted" }, "Reading the repo.")];
  const auto = [...model.roles, ...model.tools].flatMap((r) => r.skills).filter((s) => s.claude === "auto" && s.codex === "auto").length;
  const stats = [
    [model.roles.length, "roles"],
    [model.tools.length, model.tools.length === 1 ? "tool" : "tools"],
    [model.skillCount, `skills, ${auto} load by themselves`],
    [model.styles.length, model.styles.length === 1 ? "style" : "styles"],
  ];
  return [el("div", { className: "stats" }, ...stats.map(([n, label]) => el("div", { className: "stat" }, el("b", {}, String(n)), el("span", { className: "muted" }, label))))];
}

// "Run check" is the primary button only when the check failed or did not run. A passed check needs no action.
function runCheckButton(action) {
  const button = el("button", { type: "button", className: "action" }, icon(action.icon), action.title);
  const result = el("span", { className: "muted small-text" });
  const update = () => {
    if (checkRunning()) result.textContent = "Checking.";
    return checkResult().then((last) => {
    button.className = last?.ok ? "action" : "primary";
      result.textContent = !last ? "" : last.ok ? "Last check passed." : last.error ? "The last check did not run." : "The last check found problems.";
    });
  };
  button.onclick = action.run;
  // A check can start here, in the status bar, or in the inspector. Each start and end draws the line again.
  const onCheck = () => {
    if (!button.isConnected) return document.removeEventListener("whystack-check", onCheck);
    update();
  };
  document.addEventListener("whystack-check", onCheck);
  update();
  return [button, result];
}

export function welcome(model, view) {
  const start = view === "manage" ? actions(model) : [];
  // The manage sidebar already lists each area, so Explore shows only in the hosted view.
  const explore = view === "manage" ? [] : EXPLORE.filter((item) => item.views.includes(view));
  return [
    el("div", { className: "welcome" },
      el("h1", { className: "hero" }, "whystack"),
      el("p", { className: "muted lead" }, "Your agent setup: roles, skills, and config, linked to this computer and used in your projects."),
      ...glance(model),
      el("div", { className: "welcome-cols" },
        el("section", {},
          ...(start.length ? [
            el("h2", {}, "Start"),
            el("div", { className: "button-row check-row" }, ...runCheckButton(start[0])),
            el("div", { className: "actions" }, ...start.slice(1).map((action) =>
              el("button", { type: "button", className: "action", onclick: action.run ?? (() => showAction(action)) }, icon(action.icon), action.title))),
          ] : []),
          ...(explore.length ? [
            el("h2", {}, "Explore"),
            el("div", { className: "actions" }, ...explore.map((item) =>
              el("a", { className: "action", href: item.href }, icon(item.icon), item.title))),
          ] : [])),
        el("section", {},
          el("h2", {}, "How it fits"),
          el("ol", { className: "fit" }, ...FLOW.map(([title, line]) =>
            line ? el("li", {}, el("b", {}, title), el("span", { className: "muted" }, line)) : el("li", { className: "step" }, title)))))),
  ];
}
