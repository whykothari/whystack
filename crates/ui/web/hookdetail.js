import { el, badge, postJson } from "./dom.js";
import { modal } from "./serveradd.js";
import { coloredText } from "./highlight.js";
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

function overview(context, h, external) {
  const facts = h.entries.flatMap((e) => [
    ["Event", e.event], ["Matcher", e.matcher || "every tool"], ["Command", e.command ?? e.type],
    ["Timeout", e.timeout == null ? "default" : e.timeout + " s"], ["On failure", e.onFailure || "none"],
  ]);
  if (h.modules) facts.push(["Modules", h.modules.join(", ")]);
  facts.push(["Source file", h.where], ["Agents", context.cell()]);
  const states = Object.values(h.agents);
  const off = states.includes("off");
  const toggle = (on) => el("button", { type: "button", onclick: () => switchHook(context, h, on) }, on ? "Turn on…" : "Turn off…");
  return [
    el("dl", { className: "plugin-facts" }, ...facts.flatMap(([key, value]) => [el("dt", {}, key), el("dd", {}, value)])),
    el("p", { className: "meta" }, "Exit code 2 blocks the action. Other non-zero exit codes only show a warning."),
    external ? el("a", { href: "#/plugins/" + encodeURIComponent(h.name) }, `Open ${h.name} on the Plugins page`)
      : el("div", { className: "button-row" }, !off || states.some((s) => ["runs", "not trusted"].includes(s)) ? toggle(false) : null, off ? toggle(true) : null),
  ];
}

function checks(context, h) {
  const trust = () => confirmChange(context, "Trust", "Trust this hook in Codex? whystack writes to ~/.codex/config.toml.", [],
    () => postJson("api/hooks/trust", { id: h.id, agent: "codex" }));
  return el("div", { className: "plain-rows" }, ...h.problems.map((p) =>
    el("div", { className: "plain-row" },
      el("span", { className: p.ok ? "" : "warn" }, el("span", { ariaHidden: "true" }, p.ok ? "✓ " : "⚠ "),
        el("span", { className: "visually-hidden" }, p.ok ? "Passed. " : "Warning. "), p.text),
      !p.ok && p.check === "trust" ? el("button", { type: "button", onclick: trust }, "Trust") : null)));
}

const preview = (path, text) => coloredText(text, path, { className: "explorer-text hook-preview", tabIndex: 0, ariaLabel: path });

function files(context, h) {
  const box = el("div", {});
  const project = h.project ? el("a", { href: "vscode://file" + h.file.split("/").map(encodeURIComponent).join("/") }, "Open project file") : null;
  const edit = el("button", { type: "button", onclick: () => {
    box.replaceChildren(hookEditor(context, h, () => {
      show();
      edit.focus();
    }));
    box.querySelector("input, button")?.focus();
  } }, "Edit");
  function show() {
    const text = h.kind === "plugin" ? h.files.json : entryJson(h);
    box.replaceChildren(el("div", { className: "editor-head" }, el("code", {}, h.kind === "plugin" ? "hooks.json" : h.where), project || edit),
      text == null ? el("p", { className: "warn" }, "Cannot read hooks.json.") : preview("hooks.json", text));
  }
  show();
  return box;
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
  const external = ["plugin", "mod"].includes(h.source);
  const pages = { Overview: () => overview(context, h, external) };
  if (!external) {
    pages.Checks = () => [checks(context, h)];
    if (h.kind === "plugin" && h.script) {
      const root = h.file.split("/hooks/" + h.name + "/")[0];
      const path = h.script.slice(root.length + 1);
      const text = context.model.text.get(path);
      pages.Script = () => [el("code", {}, h.script), text == null ? el("p", { className: "warn" }, "Script text is unavailable.") : preview(path, text)];
    }
    pages.Files = () => [files(context, h)];
  }
  const labels = Object.keys(pages);
  const open = labels.find((label) => label.toLowerCase() === tab) || "Overview";
  const tabs = labels.map((label) => el("a", {
    className: "tab" + (label === open ? " active" : ""), ariaCurrent: label === open ? "page" : null,
    href: "#/hooks/" + h.id + (label === "Overview" ? "" : "/" + label.toLowerCase()), dataset: { label },
  }, label));
  panel.append(el("div", { className: "detail-top" },
    el("div", { className: "mode-head" }, el("div", { className: "mode-head-text" },
      el("div", { className: "mode-title" }, title(h.name), badge(h.source, "type")),
      el("p", { className: "muted" }, h.folder || h.plugin || h.where))),
    el("nav", { className: "tabs", ariaLabel: "Hook details" }, ...tabs)), ...pages[open]());
  return panel;
}
