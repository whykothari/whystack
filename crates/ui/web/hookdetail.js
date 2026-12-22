import { el, badge, postJson } from "./dom.js";
import { modal } from "./serveradd.js";
import { coloredText } from "./highlight.js";
import { fileBox } from "./rolefiles.js";
import { hookEditor, agentChoices, entryJson } from "./hookedit.js";

function confirmChange(context, title, text, parts, send) {
  const status = el("p", { className: "warn", role: "alert" });
  const confirm = el("button", { type: "button", className: "primary" }, title);
  const cancel = el("button", { type: "button", onclick: () => dialog.close() }, "Cancel");
  const dialog = modal(title, "custom-modal hook-modal",
    el("div", { className: "modal-body" }, el("p", {}, text), ...parts, status),
    el("footer", { className: "modal-foot" }, cancel, confirm));
  (dialog.querySelector("input") || cancel).focus();
  confirm.onclick = async () => {
    confirm.disabled = true;
    try {
      const result = await send();
      dialog.close();
      await context.done(result);
    } catch (error) {
      status.textContent = error.message;
      confirm.disabled = false;
    }
  };
}

function switchHook(context, h, on) {
  const title = on ? "Turn on" : "Turn off";
  const choices = agentChoices(context.agents, () => false);
  const all = el("input", { type: "radio", name: "scope", checked: true });
  const some = el("input", { type: "radio", name: "scope" });
  choices.box.disabled = true;
  all.onchange = some.onchange = () => { choices.box.disabled = all.checked; };
  const parts = [el("label", {}, all, " All agents"), el("label", {}, some, " Chosen agents"), choices.box];
  const text = h.project ? `${on ? "On" : "Off"} in ${h.folder} only. whystack ${on ? "restores the copy from" : "keeps a copy in"} .whystack/config.toml.`
    : h.kind === "block" ? "whystack moves this block into a hook plugin and removes the block from agents/stack.toml."
    : h.source === "outside" ? `whystack moves this hook into the stack as a hook plugin and removes it from ${h.where}. A backup goes to ~/.whystack/trash.`
    : `whystack turns this hook ${on ? "on" : "off"} in agents/stack.toml.`;
  confirmChange(context, title, text, parts, () => {
    const agents = all.checked ? "all" : choices.selected();
    if (!agents.length) throw new Error("Choose at least one agent.");
    return postJson("api/hooks/off", { id: h.id, agents, on });
  });
}

const HINTS = {
  trust: "To trust it, start Codex and accept the hook review, or run /hooks.",
  permission: "To fix it, run chmod +x on this file.",
};
const TOOL_EVENTS = ["PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest", "PermissionDenied"];
const BLOCKING = [
  "PreToolUse", "UserPromptSubmit", "UserPromptExpansion", "PreSkillShellCommand", "Stop", "SubagentStop", "TeammateIdle",
  "TaskCreated", "TaskCompleted", "ConfigChange", "PostToolBatch", "PreCompact", "PreModelSwitch", "Elicitation",
  "ElicitationResult", "WorktreeCreate", "WorktreeRemove",
];

export const matcherText = (e) => e.matcher || (TOOL_EVENTS.includes(e.event) ? "every tool" : null);

function exitText(h) {
  const events = [...new Set(h.entries.map((e) => e.event))];
  const blocks = events.filter((e) => BLOCKING.includes(e));
  if (!blocks.length) return "In Claude Code, exit code 2 does not block this event.";
  return `In Claude Code, exit code 2 blocks the action${blocks.length < events.length ? " for " + blocks.join(", ") : ""}.`;
}

function overview(context, h, external) {
  const facts = h.entries.flatMap((e) => [
    ["Event", e.event], ["Matcher", matcherText(e) ?? "none"], ["Command", e.command ?? e.type],
    ["Timeout", e.timeout == null ? "default" : e.timeout + " s"], ["On failure", e.onFailure || "none"],
  ]);
  facts.push(["Source file", h.where], ["Agents", context.cell()]);
  const states = Object.values(h.agents);
  const off = states.includes("off");
  const toggle = (on) => el("button", { type: "button", onclick: () => switchHook(context, h, on) }, on ? "Turn on…" : "Turn off…");
  return [
    states.includes("not trusted") ? el("p", { className: "hook-warning warn" }, "Codex does not trust this hook yet, so Codex does not run it. " + HINTS.trust) : null,
    el("dl", { className: "plugin-facts" }, ...facts.flatMap(([key, value]) => [el("dt", {}, key), el("dd", {}, value)])),
    el("p", { className: "meta" }, exitText(h)),
    external ? el("a", { href: "#/plugins/" + encodeURIComponent(h.name) }, `Open ${h.name} on the Plugins page`)
      : el("div", { className: "button-row" }, !off || states.some((s) => ["runs", "not trusted"].includes(s)) ? toggle(false) : null, off ? toggle(true) : null),
  ];
}

function checks(context, h) {
  return el("div", { className: "plain-rows" }, ...h.problems.map((p) =>
    el("div", { className: "plain-row" },
      el("span", { className: p.ok ? "" : "warn" }, el("span", { ariaHidden: "true" }, p.ok ? "✓ " : "⚠ "),
        el("span", { className: "visually-hidden" }, p.ok ? "Passed. " : "Warning. "), p.text),
      !p.ok && HINTS[p.check] ? el("span", { className: "meta" }, HINTS[p.check]) : null)));
}

const head = (path, ...actions) => el("div", { className: "editor-head" }, el("code", {}, path), el("div", { className: "button-row" }, ...actions));
const preview = (path, text) => coloredText(text, path, { className: "explorer-text", tabIndex: 0, ariaLabel: path });
const openLink = (path) => el("a", { className: "button", title: "Open in VS Code", href: "vscode://file" + path.split("/").map(encodeURIComponent).join("/") }, "Open");

function scriptView(s) {
  const problem = s.exists ? "whystack cannot show this script. It is too large or is not text." : "This script is missing, so the hook cannot run.";
  return el("div", {}, head(s.where, ...(s.exists ? [openLink(s.path)] : [])),
    s.text == null ? el("p", { className: "warn explorer-note" }, problem) : preview(s.path, s.text));
}

function settingsView(context, h, file) {
  const box = el("div", {});
  const edit = el("button", { type: "button", onclick: () => {
    box.replaceChildren(hookEditor(context, h, () => {
      show();
      edit.focus();
    }));
    box.querySelector("input, button")?.focus();
  } }, "Edit");
  function show() {
    const text = h.kind === "plugin" ? h.files.json : entryJson(h);
    box.replaceChildren(head(file.where, h.project ? openLink(file.path) : edit),
      text == null ? el("p", { className: "warn explorer-note" }, "Cannot read hooks.json.") : preview("hooks.json", text));
  }
  show();
  return box;
}

function files(context, h) {
  const key = h.kind === "plugin" ? [...context.model.text.keys()].find((path) => h.file.endsWith("/" + path)) : null;
  const base = key ? key.slice(0, -"hooks/hooks.json".length) : `hook:${h.id}/`;
  const folder = key ? h.file.slice(0, -"hooks/hooks.json".length) : h.project ? h.project + "/" : null;
  const relative = (file) => folder && file.path.startsWith(folder) ? file.path.slice(folder.length) : file.where.replace(/^~?\//, "");
  const settings = new Map(h.settings.map((file) => [relative(file), file]));
  const scripts = new Map(h.scripts.map((file) => [relative(file), file]));
  return fileBox(context.model, base, h.name, context.refresh, {
    start: [...settings.keys()][0], root: key ? base.slice(0, -1) : h.folder || "~", more: [...settings.keys(), ...scripts.keys()],
    view: (path) => {
      if (settings.has(path)) return settingsView(context, h, settings.get(path));
      return scripts.has(path) && !context.model.text.has(base + path) ? scriptView(scripts.get(path)) : null;
    },
  });
}

export function hookDetail(context, h, selected, tab) {
  const panel = el("div", { className: "split-detail plugin-detail mode-panel" });
  const title = (text) => el("h2", { tabIndex: -1 }, text);
  if (selected === "new") {
    panel.append(title("New hook"), hookEditor(context, null, () => { location.hash = "#/hooks"; }));
    return panel;
  }
  if (!h) {
    panel.append(title("Hook not found"), el("a", { href: "#/hooks" }, "Show hooks"));
    return panel;
  }
  const external = h.source === "plugin";
  const pages = { Overview: () => overview(context, h, external) };
  if (!external) {
    pages.Checks = () => [checks(context, h)];
    pages.Files = () => files(context, h);
  }
  const labels = Object.keys(pages);
  const open = labels.find((label) => label.toLowerCase() === tab) || "Overview";
  const tabs = labels.map((label) => el("a", {
    className: "tab" + (label === open ? " active" : ""), ariaCurrent: label === open ? "page" : null,
    href: "#/hooks/" + h.id + (label === "Overview" ? "" : "/" + label.toLowerCase()), dataset: { label },
  }, label));
  panel.append(el("div", { className: "detail-top" },
    el("div", { className: "mode-head" }, el("div", { className: "mode-head-text" },
      el("div", { className: "mode-title" }, title(h.name), h.twin ? el("span", { className: "hook-twin" }, h.twin) : null, badge(h.source, "type")),
      el("p", { className: "muted" }, h.folder || h.plugin || h.where))),
    el("nav", { className: "tabs", ariaLabel: "Hook details" }, ...tabs)), ...pages[open]().filter(Boolean));
  return panel;
}
