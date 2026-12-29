import { el, icon } from "./dom.js";

const EXPLORE = [
  { icon: "stack", title: "Browse the stack", href: "#/stack" },
  { icon: "download", title: "Install whystack", href: "#/install" },
  { icon: "history", title: "See what changed", href: "#/changes" },
  { icon: "message", title: "Send feedback", href: "#/feedback" },
];

const FLOW = [
  ["Repo", "Roles, skills, and agent config"],
  ["whystack link", null],
  ["This computer", "~/.agents, and the home folder of each agent"],
  ["whystack mode", null],
  ["Projects", ".whystack/config.toml and the agent files, which you commit or not"],
];

function glance(model) {
  if (!model) return [el("p", { className: "muted" }, "Reading the repo.")];
  const skills = [...model.shelfSkills, ...model.tools.flatMap((t) => t.skills)];
  const auto = skills.filter((s) => s.claude === "auto" && s.codex === "auto").length;
  const stats = [
    [model.roles.length, "roles"],
    [model.tools.length, model.tools.length === 1 ? "tool" : "tools"],
    [model.skillCount, `skills, ${auto} load by themselves`],
    [model.styles.length, model.styles.length === 1 ? "style" : "styles"],
  ];
  return [el("div", { className: "stats" }, ...stats.map(([n, label]) => el("div", { className: "stat" }, el("b", {}, String(n)), el("span", { className: "muted" }, label))))];
}

export function welcome(model) {
  return [
    el("div", { className: "welcome" },
      el("h1", { className: "hero" }, "whystack"),
      el("p", { className: "muted lead" }, "Your agent setup: roles, skills, and config, linked to this computer and used in your projects."),
      ...glance(model),
      el("div", { className: "welcome-cols" },
        el("section", {},
          el("h2", {}, "Explore"),
          el("div", { className: "actions" }, ...EXPLORE.map((item) =>
            el("a", { className: "action", href: item.href }, icon(item.icon), item.title)))),
        el("section", {},
          el("h2", {}, "How it fits"),
          el("ol", { className: "fit" }, ...FLOW.map(([title, line]) =>
            line ? el("li", {}, el("b", {}, title), el("span", { className: "muted" }, line)) : el("li", { className: "step" }, title)))))),
  ];
}
