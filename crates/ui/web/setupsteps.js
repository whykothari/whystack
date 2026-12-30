import { el, badge, getJson, plural } from "./dom.js";
import { diffFile } from "./projects.js";

const heading = (text) => el("h3", { tabIndex: -1 }, text);
const note = (...text) => el("p", { className: "muted" }, ...text);

export function agentStep(loaded) {
  const boxes = [];
  let ready = false;
  const list = el("div", { className: "setup-agents" }, note("Looking for agents on this Mac."));
  getJson("api/providers?fresh=1").then((data) => {
    const rows = data.companies.flatMap((c) => c.products).filter((p) => p.found);
    if (!rows.length) return list.replaceChildren(note("No agent found. You can connect one later on the Providers page."));
    list.replaceChildren(...rows.map((p) => {
      const signedIn = p.auth?.state === "signed_in";
      const box = el("input", { type: "checkbox", checked: signedIn, value: p.id, id: `setup-agent-${p.id}` });
      box.dataset.name = p.name;
      boxes.push(box);
      return el("label", { className: "setup-agent", htmlFor: box.id }, box, el("span", {}, p.name), badge(signedIn ? "signed in" : "installed", "on"));
    }));
  }, () => list.replaceChildren(note("The agents could not be read. You can connect them later on the Providers page."))).finally(() => {
    ready = true;
    loaded();
  });
  return {
    ready: () => ready,
    nodes: [heading("Which agents do you use?"), note("whystack changes files only for the agents you connect. You can add more later."), list],
    chosen: () => boxes.filter((b) => b.checked).map((b) => b.value),
    names: () => boxes.filter((b) => b.checked).map((b) => b.dataset.name),
  };
}

const KINDS = [
  { id: "mac", label: "This Mac", line: "Moves the skills, plugins, hooks, and MCP servers you already have into a new stack. They stay on." },
  { id: "default", label: "whystack starter roles", line: "Installs core and the starter roles from the whystack registry, with the skills and plugins they use." },
  { id: "own", label: "My own stack", line: "Clones your stack from a git URL, or links a stack folder on this Mac." },
];

export function stackStep(chosen) {
  let picked = null;
  const from = el("input", { type: "text", placeholder: "https://github.com/you/stack.git or ~/stack", spellcheck: false, autocomplete: "off", id: "setup-from" });
  const fromField = el("label", { className: "setup-from" }, el("span", {}, "Git URL or folder"), from);
  const kind = () => (picked === "mac" && !chosen().length ? null : picked) ?? (chosen().length ? "mac" : "default");
  return {
    kind,
    from: () => (kind() === "own" ? from.value.trim() : ""),
    focus: () => from.focus(),
    problem: () => (kind() === "own" && !from.value.trim() ? "Enter the git URL of your stack, or its folder on this Mac." : null),
    nodes: () => {
      fromField.hidden = kind() !== "own";
      return [
        heading("How should your stack start?"),
        note("Your stack is a git repo in ~/.whystack/stack. whystack does not push it."),
        el("fieldset", { className: "kinds", ariaLabel: "How your stack starts" }, ...KINDS.map((k) => {
          const off = k.id === "mac" && !chosen().length;
          const radio = el("input", { type: "radio", name: "kind", value: k.id, id: `kind-${k.id}`, checked: k.id === kind(), disabled: off });
          radio.onchange = () => {
            picked = k.id;
            fromField.hidden = k.id !== "own";
          };
          return el("label", { className: "kind", htmlFor: radio.id }, radio,
            el("span", {}, el("b", {}, k.label), el("span", { className: "muted" }, off ? "Connect an agent in step 1 to use this." : k.line)));
        })),
        fromField,
      ];
    },
  };
}

const PARTS = [["skills", "skill"], ["plugins", "plugin"], ["hooks", "hook"], ["servers", "MCP server"]];
const STATUS = { add: "new", edit: "changed", move: "moved", remove: "deleted" };

function itemList(items) {
  const rows = PARTS.filter(([key]) => items[key]?.length).map(([key, word]) => el("div", { className: "setup-part" },
    el("dt", {}, plural(items[key].length, word)),
    el("dd", {}, ...items[key].map((item) => el("span", { className: "setup-item", title: item.from ?? "" }, item.name,
      item.renamedFrom ? el("span", { className: "muted" }, ` was ${item.renamedFrom}`) : null)))));
  return rows.length ? el("dl", { className: "setup-parts" }, ...rows) : note("No skills, plugins, hooks, or MCP servers were found. Your stack starts empty.");
}

function fileNode(file, index, open) {
  const lines = file.diff.split("\n").filter((line) => !/^(---|\+\+\+) /.test(line));
  const count = (sign) => lines.filter((line) => line.startsWith(sign)).length;
  if (!file.diff) return el("p", { className: "setup-moved" }, el("span", { className: "diff-path" }, file.to ? `${file.path} → ${file.to}` : file.path), badge(STATUS[file.change] ?? file.change));
  const node = diffFile({ path: file.path, diff: file.diff, status: STATUS[file.change] ?? file.change, added: count("+"), removed: count("-") }, index);
  node.open = open;
  return node;
}

function macReview({ data, error }, retry) {
  if (error) {
    return [el("p", { className: "warn", role: "alert" }, `This Mac could not be read: ${error}`),
      el("div", {}, el("button", { type: "button", onclick: retry }, "Try again"))];
  }
  if (!data) return [el("p", { className: "muted", role: "status" }, "Reading the agent files on this Mac.")];
  return [
    el("h4", {}, "Goes into your stack"),
    itemList(data.items),
    ...(data.left.length ? [el("h4", {}, "Stays where it is"), el("ul", { className: "setup-left" }, ...data.left.map((item) => el("li", {}, el("b", {}, item.name), `: ${item.why}`)))] : []),
    ...(data.files.length ? [el("h4", {}, `${plural(data.files.length, "file")} will change`),
      note("whystack saves a copy first. Restore, in the sidebar, puts your files back with one click."),
      el("div", { className: "setup-files" }, ...data.files.map((file, i) => fileNode(file, i, data.files.length <= 3)))] : []),
  ];
}

export function reviewStep(setup, go, retry, { AGENTS, STACK, FOLDERS }) {
  const kind = KINDS.find((k) => k.id === setup.stack.kind());
  const row = (name, value, step) => el("div", {}, el("dt", {}, name), el("dd", {}, value),
    el("button", { type: "button", className: "small", ariaLabel: `Change ${name.toLowerCase()}`, onclick: () => go(step) }, "Change"));
  return [
    heading("Check before anything changes"),
    el("dl", { className: "setup-answers" },
      row("Agents", setup.agents.chosen().length ? setup.agents.names().join(", ") : "None", AGENTS),
      row("Stack", setup.stack.from() || kind.label, STACK),
      row("Project folders", setup.picker.paths().join(", ") || "None", FOLDERS)),
    ...(kind.id === "mac" ? macReview(setup.preview, retry) : [note(kind.line)]),
  ];
}

export function doneStep({ trust, copied, copyErrors }) {
  return [
    heading("whystack is ready"),
    note("Next, open a project and pick its mode."),
    ...(trust.length ? [el("div", { className: "setup-todo" }, el("h4", {}, "One step in Codex"),
      el("p", {}, `Codex runs a moved hook only after you trust it. Type /hooks in Codex and trust ${trust.join(", ")}.`))] : []),
    ...(copied.length ? [el("h4", {}, "Copied from your projects"),
      note("These are in your stack, turned off. Add one to a role to use it."),
      el("ul", { className: "setup-left" }, ...copied.map((item) => el("li", {}, el("b", {}, item.name), ` ${item.kind} from ${item.project}`)))] : []),
    ...copyErrors.map((text) => el("p", { className: "warn" }, String(text))),
  ];
}
