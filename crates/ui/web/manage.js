import { el, icon, badge, pre, field, getJson, postJson, openInspector } from "./dom.js";
import { saveWorkspaces, folderPicker } from "./projects.js";
import { again, asyncArea, mac, plural, stat, stateBadge } from "./sources.js";
export { readUpdates, updatesArea } from "./updatesarea.js";
export { providersArea } from "./providers.js";
export { lastToolCheck, mcpSection } from "./mcpsection.js";
export { limitList, limitsSection, prefetchUsage, readUsage, readUsageAgain, resetText, skillsUsage, TOOLS_KEY } from "./usage.js";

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
const KINDS = [
  { id: "default", label: "Yes, use the default stack", line: "The app installs core and the starter roles from the whystack registry in ~/.whystack/stack. It includes the skills and plugins they use." },
  { id: "empty", label: "No, start empty", line: "The app makes an empty stack in ~/.whystack/stack. It has roles/core for the skills every mode gets. Add plugins, skills, and MCP servers from the registries later." },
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
      el("p", { className: "meta" }, "This runs whystack init, so the whystack command makes the same stack. Your stack is a git repo on this computer. whystack does not push it.")),
  ];
}
