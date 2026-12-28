import { el, icon, badge, getJson } from "./dom.js";

const REPO = "https://github.com/whykothari/whystack";

export function commandRow(command, className = "journey-command") {
  const say = el("span", { className: "visually-hidden", ariaLive: "polite" });
  const copy = el("button", { type: "button", className: "icon-button", ariaLabel: `Copy ${command}`, title: "Copy" }, icon("copy"));
  const back = (ms) => setTimeout(() => {
    copy.replaceChildren(icon("copy"));
    say.textContent = "";
  }, ms);
  const code = el("code", {}, command);
  const select = () => {
    const range = document.createRange();
    range.selectNodeContents(code);
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    say.textContent = "The command is selected. Copy it with the keyboard.";
    back(4000);
  };
  copy.onclick = () => (navigator.clipboard ? navigator.clipboard.writeText(command) : Promise.reject(new Error("no clipboard"))).then(
    () => { copy.replaceChildren(icon("check")); say.textContent = "Copied"; back(2000); }, select);
  return el("div", { className }, code, copy, say);
}

const INSTALLERS = [
  ["curl", "curl -fsSL https://tools.whykothari.com/whystack/install.sh | bash"],
  ["npm", "npm install --global whystack"],
];

const STEPS = [
  ["Install the app", "Pick one. curl adds the whystack-ui and whystack commands. It works on macOS and Linux, on Arm and Intel chips. To use a stack of your own, add -s -- --stack <git URL> after bash."],
  ["Open the local app", "Run whystack ui. It opens a page on this computer, at 127.0.0.1:4747."],
  ["Pick a stack", "The app asks \"Use the default stack?\" Choose \"Yes, use the default stack\" to clone it from GitHub into ~/.whystack/stack. You can also choose \"No, start empty\" or \"No, use my own stack\"."],
  ["Pick a mode per project", "Run whystack link once to give this computer the core skills. Then pick a mode in each project: whystack mode engineering ~/my-project."],
];

export function installArea() {
  return [
    el("h1", {}, "Install"),
    el("p", { className: "muted" }, "Four steps, about two minutes. You need macOS or Linux, with git."),
    el("ol", { className: "steps" }, ...STEPS.map(([title, line], i) =>
      el("li", {},
        el("h3", {}, title),
        el("p", { className: "muted" }, line),
        i === 0 ? el("div", { className: "installers" }, ...INSTALLERS.map(([name, command]) => el("div", {}, el("h4", {}, name), commandRow(command, "command")))) : null,
        i === 1 ? commandRow("whystack ui", "command") : null,
        i === 3 ? commandRow("whystack link && whystack mode engineering ~/my-project", "command") : null))),
  ];
}

export function changesArea() {
  const holder = el("div", {}, el("h1", {}, "What changed"), el("p", { className: "muted" }, "Reading the history of main."));
  getJson("changes.json")
    .then(({ commits }) => holder.replaceChildren(
      el("h1", {}, "What changed"),
      el("p", { className: "muted" }, "The latest changes to roles, skills, and agent config on main."),
      el("div", { className: "rows" }, ...commits.map((c) =>
        el("a", { className: "row change-row", href: `${REPO}/commit/${c.hash}`, target: "_blank", rel: "noopener" },
          el("span", { className: "muted" }, c.date),
          el("span", {}, c.subject, el("span", { className: "chips inline" }, ...c.parts.slice(0, 4).map((p) => badge(p)), c.parts.length > 4 ? badge(`+${c.parts.length - 4}`) : null))))),
    ))
    .catch((error) => holder.replaceChildren(el("h1", {}, "What changed"), el("p", { className: "warn" }, `Cannot read the history: ${error.message}`)));
  return [holder];
}

export function feedbackHref({ title, what, where }) {
  const query = new URLSearchParams({ template: "bug.yml", title, what, where });
  return `${REPO}/issues/new?${query}`;
}

const FORMS = [
  { title: "Report a bug", line: "Something in whystack or the app does not work as it should.", template: "bug.yml", icon: "warn" },
  { title: "Ask for a skill", line: "A job that a new skill, or a change to a skill, could do.", template: "skill-request.yml", icon: "message" },
];

export function feedbackArea() {
  return [
    el("h1", {}, "Feedback"),
    el("p", { className: "muted" }, "Feedback goes to GitHub issues. You need a GitHub account."),
    el("div", { className: "grid" }, ...FORMS.map((form) =>
      el("a", { className: "card", href: `${REPO}/issues/new?template=${form.template}`, target: "_blank", rel: "noopener" },
        el("h3", {}, icon(form.icon), " ", form.title),
        el("p", { className: "muted" }, form.line)))),
    el("p", { className: "meta" }, el("a", { href: `${REPO}/issues`, target: "_blank", rel: "noopener" }, "See all open issues")),
  ];
}
