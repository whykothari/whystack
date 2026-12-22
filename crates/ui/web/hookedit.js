import { el, getJson, postJson } from "./dom.js";
import { codeArea } from "./codearea.js";
import { saveKey } from "./forms.js";
import { modesOf } from "./modes.js";
import { nameCheck, MAX_DESCRIPTION } from "./wizardparts.js";

const events = [
  "PreToolUse", "PermissionRequest", "PostToolUse", "PostToolUseFailure", "PostToolBatch", "PermissionDenied",
  "Setup", "SessionStart", "SessionEnd", "InstructionsLoaded", "UserPromptSubmit", "UserPromptExpansion", "PreSkillShellCommand",
  "MessageDisplay", "Notification", "SubagentStart", "SubagentStop", "TaskCreated", "TaskCompleted", "Stop", "StopFailure",
  "TeammateIdle", "ConfigChange", "CwdChanged", "DirectoryAdded", "FileChanged", "WorktreeCreate", "WorktreeRemove",
  "PreCompact", "PostCompact", "PreModelSwitch", "PostModelSwitch", "PreModelRequest", "PostModelRequest",
  "Elicitation", "ElicitationResult", "Interrupt",
];
const pretty = (doc) => JSON.stringify(doc, null, 2) + "\n";
const field = (label, control) => el("label", { className: "form-field" }, label, control);
const input = (value = "") => el("input", { type: "text", value, spellcheck: false });
const select = (values, value) => el("select", {}, ...[...new Set([...values, value])].map((v) => el("option", { value: v, selected: v === value }, v)));
const button = (label, onclick) => el("button", { type: "button", onclick }, label);

export function agentChoices(agents, enabled) {
  const choices = agents.filter((a) => a.supported).map((a) => ({
    name: a.name, control: el("input", { type: "checkbox", value: a.id, checked: enabled(a.id) }),
  }));
  const box = el("fieldset", { className: "hook-choices" }, el("legend", {}, "Agents"),
    ...choices.map(({ name, control }) => el("label", {}, control, " ", name)),
    choices.length ? null : "No connected agent supports hooks.");
  return { box, selected: () => choices.filter((a) => a.control.checked).map((a) => a.control.value) };
}

export function entryJson(h) {
  const entry = h?.entries[0];
  const group = { hooks: [entry?.raw ?? { type: "command", command: "" }] };
  if (entry?.matcher != null) group.matcher = entry.matcher;
  return pretty({ hooks: { [entry?.event ?? events[0]]: [group] } });
}

function handlerField(raw) {
  switch (raw?.type) {
    case undefined:
    case "command": return "command";
    case "prompt":
    case "agent": return "prompt";
    case "http": return "url";
    case "mcp_tool": return "tool";
    default: throw new Error("Unknown hook type.");
  }
}

function* handlers(doc) {
  if (!doc?.hooks || Array.isArray(doc.hooks) || typeof doc.hooks !== "object" || !Object.keys(doc.hooks).length) {
    throw new Error("Add a nonempty hooks object.");
  }
  for (const [event, groups] of Object.entries(doc.hooks)) {
    if (!event.trim() || ["state", "modules"].includes(event)) throw new Error("Enter a valid event.");
    if (!Array.isArray(groups) || !groups.length) throw new Error("Add a group for " + event + ".");
    for (const group of groups) {
      if (!Array.isArray(group?.hooks) || !group.hooks.length) throw new Error("Add a handler for " + event + ".");
      if ("matcher" in group && typeof group.matcher !== "string") throw new Error("Use text for the matcher.");
      for (const raw of group.hooks) {
        if (!raw || typeof raw !== "object" || Array.isArray(raw)) throw new Error("Use an object for each handler.");
        if ("timeout" in raw && (!Number.isSafeInteger(raw.timeout) || raw.timeout < 0)) throw new Error("Use whole seconds for the timeout.");
        if ("onFailure" in raw && typeof raw.onFailure !== "string") throw new Error("Use text for onFailure.");
        yield { event, group, raw };
      }
    }
  }
}

function validate(doc) {
  for (const { raw } of handlers(doc)) {
    const key = handlerField(raw);
    if (typeof raw[key] !== "string" || !raw[key].trim()) throw new Error("Enter a value for " + key + ".");
  }
}

function entryForm(doc) {
  const blocks = el("div", { className: "hook-blocks" });
  const entries = [];
  function add(event, group, raw) {
    const eventName = select(events, event);
    const matcher = input(group.matcher ?? "");
    const key = handlerField(raw);
    const command = el("textarea", { rows: 2, value: raw[key] ?? "", spellcheck: false });
    const timeout = el("input", { type: "number", min: "0", step: "1", value: raw.timeout ?? "" });
    const failure = select(["none", "block"], raw.onFailure ?? "none");
    const remove = button("Remove", () => {
      entries.splice(entries.indexOf(item), 1);
      block.remove();
      renumber();
      append.focus();
    });
    const legend = el("legend", {});
    const block = el("fieldset", { className: "hook-entry" }, legend,
      field("Event", eventName), field("Matcher", matcher), field(key === "command" ? "Command" : raw.type, command),
      field("Timeout (seconds)", timeout), field("On failure", failure), remove);
    const item = { legend, remove, group, read() {
      if (!timeout.reportValidity()) throw new Error("Use whole seconds for the timeout.");
      const value = { ...raw, [key]: command.value };
      if (timeout.value) value.timeout = Number(timeout.value);
      else delete value.timeout;
      if (failure.value === "none" && raw.onFailure !== "none") delete value.onFailure;
      else value.onFailure = failure.value;
      return { event: eventName.value, matcher: matcher.value, value };
    } };
    entries.push(item);
    blocks.append(block);
    renumber();
    return eventName;
  }
  function renumber() {
    entries.forEach(({ legend, remove }, i) => {
      legend.textContent = "Entry " + (i + 1);
      remove.disabled = entries.length === 1;
    });
  }
  const append = button("Add entry", () => add(events[0], {}, { type: "command" }).focus());
  for (const { event, group, raw } of handlers(doc)) add(event, group, raw);
  function read() {
    const hooks = Object.create(null);
    let previous;
    for (const { group, read } of entries) {
      const { event, matcher, value } = read();
      const groups = hooks[event] ??= [];
      if (previous !== group || (groups.at(-1)?.matcher ?? "") !== matcher || !groups.length) {
        const next = { ...group, hooks: [] };
        if (matcher || group.matcher === "") next.matcher = matcher;
        else delete next.matcher;
        groups.push(next);
      }
      groups.at(-1).hooks.push(value);
      previous = group;
    }
    return pretty({ ...doc, hooks });
  }
  return { node: el("div", {}, blocks, append), read };
}

export function hookEditor(context, h, cancel) {
  const moving = h?.kind === "block" || h?.source === "outside";
  const enabled = (id) => !h || ["runs", "not trusted"].includes(h.agents[id]) ||
    (h.agents[id] === "not set" && h.problems.some((p) => p.text === id + " has no linked hook"));
  const choices = agentChoices(context.agents, enabled);
  const name = input();
  const description = input();
  description.maxLength = MAX_DESCRIPTION;
  const editor = el("div", { className: "hook-editor" });
  const status = el("p", { className: "warn", role: "alert" });
  const body = el("div", { className: "editor" });
  const save = button("Save", submit);
  save.className = "primary";
  const form = button("Form", () => show(false));
  const json = button("JSON", () => show(true));
  let current;
  let rawMode;
  let moved;
  let saved;
  const applied = new Set(context.agents.filter((a) => enabled(a.id)).map((a) => a.id));
  let text = h?.files?.json ?? entryJson(h);
  if (!h) {
    const check = nameCheck(context.model, modesOf(context.model), [], () => "plugin");
    const hint = el("span", { className: "field-hint", id: "hook-name-check", role: "status" });
    name.required = true;
    name.setAttribute("aria-describedby", hint.id);
    name.oninput = () => {
      const issue = name.value.trim() && check.problem(name.value.trim());
      name.ariaInvalid = String(Boolean(issue));
      hint.classList.toggle("warn", Boolean(issue));
      hint.textContent = issue || "Lowercase letters, digits, and dashes.";
      save.disabled = Boolean(check.problem(name.value.trim()));
    };
    name.oninput();
    editor.append(field("Name", name), hint, field("Description", description));
  }
  const warning = el("p", { className: "warn" });
  if (moving) {
    warning.textContent = `Save moves this hook into the stack as a hook plugin and removes it from ${h.where}. A backup goes to ~/.whystack/trash.`;
    editor.append(warning);
  }
  editor.append(choices.box, el("div", { className: "seg" }, form, json), body, status,
    el("div", { className: "button-row" }, save, button("Cancel", cancel)));

  function show(raw) {
    if (raw === rawMode) return;
    try {
      if (current) text = current.read();
      if (raw) {
        const area = el("textarea", { className: "code-edit", value: text, ariaLabel: "hooks.json", rows: 16, spellcheck: false });
        saveKey(area, save);
        current = { node: codeArea(area, "hooks.json"), read: () => area.value };
      } else current = entryForm(JSON.parse(text));
      body.replaceChildren(current.node);
      rawMode = raw;
      for (const control of [form, json]) {
        const active = (control === json) === raw;
        control.classList.toggle("on", active);
        control.ariaPressed = String(active);
      }
      status.textContent = "";
    } catch (error) {
      if (!current) show(true);
      status.textContent = error.message;
    }
  }

  async function submit() {
    save.disabled = true;
    try {
      const agents = choices.selected();
      const data = current.read();
      validate(JSON.parse(data));
      editor.inert = true;
      if (moving && !moved) {
        moved = await postJson("api/hooks/move", { id: h.id });
        warning.textContent = "Moved to " + moved.name + ". " + (moved.next || "");
      }
      const result = await postJson("api/hooks/save", {
        name: moved?.name ?? h?.name ?? name.value.trim(), description: description.value.trim() || undefined,
        new: !h, agents, json: data,
      });
      saved = result;
      if (h) {
        for (const on of [false, true]) {
          const changed = context.agents.filter((a) => a.supported && agents.includes(a.id) === on && applied.has(a.id) !== on).map((a) => a.id);
          if (!changed.length) continue;
          const target = moved ? (await getJson("api/hooks")).hooks.find((item) => item.kind === "plugin" && item.name === moved.name) : h;
          if (!target) throw new Error("Cannot find the moved hook.");
          const update = await postJson("api/hooks/off", { id: target.id, on, agents: changed });
          for (const id of changed) {
            if (on) applied.add(id);
            else applied.delete(id);
          }
          result.next ||= update.next;
        }
      }
      await context.done(result);
    } catch (error) {
      status.textContent = (saved ? "Hook saved. Check agent settings. " : "") + error.message;
      editor.inert = false;
      save.disabled = false;
    }
  }
  show(false);
  return editor;
}
