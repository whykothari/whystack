import { el, badge, postJson, openInspector, closeInspector } from "./dom.js";
import { projectTools, readPlugins } from "./toolswitch.js";
import { mcpSection } from "./mcpsection.js";

const rename = (dir) => postJson("api/project/instructions/rename", { dir });
const both = "Both CLAUDE.md and AGENTS.md exist here. Claude Code reads only CLAUDE.md.";
const note = (...parts) => el("p", { className: "muted small-text" }, ...parts);
const box = (title, ...parts) => el("section", { className: "card" }, el("h2", {}, title), ...parts);

export function instructionsWarning(dir, { claude_md, agents_md }, refresh) {
  if (!claude_md) return null;
  const button = el("button", { type: "button" }, "Rename to AGENTS.md");
  button.onclick = () => {
    const yes = el("button", { type: "button", className: "primary" }, "Rename to AGENTS.md");
    const error = el("p", { className: "warn", role: "alert" });
    yes.onclick = async () => {
      yes.disabled = true;
      try {
        await rename(dir);
        closeInspector();
        await refresh();
      } catch (e) {
        error.textContent = e.message;
        yes.disabled = false;
      }
    };
    openInspector("Rename CLAUDE.md to AGENTS.md?", el("p", {}, dir), error,
      el("div", { className: "button-row" }, el("button", { type: "button", onclick: closeInspector }, "Cancel"), yes));
  };
  return el("div", { className: "journey-warn button-row instructions-warning", role: "note" },
    agents_md ? both : "Claude Code reads CLAUDE.md here and skips AGENTS.md.", agents_md ? null : button);
}

function changes(dir, codex, canRename, href, refresh) {
  const plugins = new Map();
  const servers = new Map();
  const file = codex ? ".codex/config.toml" : ".claude/settings.local.json";
  const list = el("div", { role: "status" });
  const error = el("p", { className: "warn", role: "alert" });
  const apply = el("button", { type: "button", className: "primary", disabled: true }, "Apply");
  const check = el("input", { type: "checkbox", checked: canRename });
  const label = "Rename CLAUDE.md to AGENTS.md";
  const pending = () => [
    ...plugins.values(), ...servers.values(),
    ...(check.checked ? [{ label, file: "CLAUDE.md, AGENTS.md", save: () => rename(dir) }] : []),
  ];
  const draw = () => {
    const items = pending();
    apply.disabled = !items.length;
    list.replaceChildren(...items.map((item) => el("div", {}, item.label, " · ", el("code", {}, item.file))));
  };
  const collect = (group, path) => (key, item) => {
    if (item) group.set(key, { ...item, file: item.plugin ? file : path, group, key });
    else group.delete(key);
    draw();
  };
  check.onchange = draw;
  draw();
  apply.onclick = async () => {
    const page = apply.closest(".agent-setup");
    page.inert = true;
    error.textContent = "";
    try {
      for (const item of pending()) {
        await item.save();
        item.group?.delete(item.key);
      }
      await refresh();
    } catch (e) {
      draw();
      error.textContent = e.message;
    } finally {
      page.inert = false;
    }
  };
  return {
    plugins: collect(plugins, file),
    servers: collect(servers, codex ? file : "~/.claude.json"),
    renameOption: canRename ? el("label", {}, check, " ", label) : null,
    footer: box("Apply", list, error,
      el("div", { className: "button-row" }, el("a", { href }, "Cancel"), apply)),
  };
}

export function agentPage(project, id, base, refresh) {
  const agent = project.agents.find((a) => a.id === id);
  const href = base + "/agents";
  const back = el("a", { href }, "Back");
  if (!agent) return [back, el("p", { className: "warn" }, "No such agent.")];
  const { dir, instructions, mode } = project;
  const { name, files, writer } = agent;
  const title = el("div", { className: "mode-title" }, el("h1", {}, writer ? `Set up ${name}` : name), badge(project.name));
  if (!writer) return [title, el("p", {}, `whystack cannot set up ${name} yet. This is what it finds in the project:`),
    files.length ? el("div", { className: "rows" }, ...files.map((file) =>
      el("div", { className: "row" }, el("code", {}, file.path), file.exists ? badge("found", "on") : badge("missing"))))
      : note("No agent files in this project"), back];

  const codex = id === "codex";
  const { agents_md, claude_md } = instructions;
  const modeBox = box("Mode", note(mode || "No mode", ". ", el("a", { href: base + "/setup" }, "Change mode")));
  if (agent.servers) {
    const rows = agent.servers.map(({ name, vars, skipped, existing }) => {
      const references = vars.map((key) => "uses $" + key).join(", ");
      const detail = skipped ? "Skipped. Requires " + vars.map((key) => "$" + key).join(", ") + "."
        : existing ? "Kept the existing project server." : references;
      return el("div", { className: "row" }, el("code", {}, name), note(detail));
    });
    const { skills = [], off = [], skippedOff = [], note: warning } = agent;
    rows.push(...off.map((key) => el("div", { className: "row" }, el("code", {}, key), note("Turned off by the mode."))),
      ...skippedOff.map((key) => el("div", { className: "row" }, el("code", {}, key), note(`Still on. ${name} cannot turn it off for one project.`))));
    return [el("div", { className: "agent-setup" }, title,
      modeBox,
      warning ? el("p", { className: "warn" }, `${warning}.`) : null,
      box("Instructions", note(agents_md ? "AGENTS.md exists." : "AGENTS.md is missing.")),
      box("Skills", skills.length ? el("div", { className: "rows" }, ...skills.map((skill) => el("div", { className: "row" }, el("code", {}, skill)))) : note("No mode skills recorded for this agent.")),
      box("MCP servers", rows.length ? el("div", { className: "rows" }, ...rows) : note("No mode servers recorded for this agent.")),
      box("Apply", note("This list is read-only. Apply the mode in Overview."),
        el("div", { className: "button-row" }, back, el("button", { type: "button", disabled: true }, "Apply"))))];
  }
  const edits = changes(dir, codex, id === "claude" && claude_md && !agents_md, href, refresh);
  const plugins = projectTools(dir, { only: id, collect: edits.plugins });
  const servers = el("fieldset", { disabled: codex, style: "border:0;padding:0;margin:0;min-width:0" },
    ...mcpSection(project, null, [id], { collect: edits.servers }));
  const trust = note("Checking project trust.");
  if (codex) readPlugins(dir).then((data) => {
    const trusted = data.agents.codex.trusted;
    servers.disabled = !trusted;
    trust.textContent = trusted ? "Codex trusts this project." : "Codex does not trust this project. Trust it in the Agents tab.";
  }).catch((e) => { trust.textContent = `Cannot check trust. ${e.message}`; });
  return [el("div", { className: "agent-setup" }, title,
    modeBox,
    box("Instructions", agents_md && claude_md ? el("p", { className: "warn" }, both)
      : note(agents_md ? "AGENTS.md exists." : "AGENTS.md is missing."),
      edits.renameOption),
    box("Plugins", note("Follow uses the setting of this computer."), ...plugins),
    box("MCP servers", servers),
    codex ? box("Trust", trust) : null,
    edits.footer)];
}
