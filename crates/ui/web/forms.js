import { el, icon, pre, postJson } from "./dom.js";

export function allSkills(model) {
  return [
    ...model.roles.flatMap((role) => role.skills.map((s) => ({ ...s, owner: `roles/${role.name}`, ownerName: role.name }))),
    ...model.tools.flatMap((tool) => tool.skills.map((s) => ({ ...s, owner: `tools/${tool.name}`, ownerName: tool.name }))),
  ];
}
export function skillHref(skill) {
  return `#/skills/${skill.owner}/${skill.name}`;
}
export function message() {
  return el("p", { className: "small-text", role: "status" });
}
export function say(node, text, tone = "muted") {
  node.className = `small-text ${tone}`;
  node.textContent = text;
}
export function whileBusy(button, run) {
  return async () => {
    if (button.ariaDisabled === "true") return;
    button.ariaDisabled = "true";
    await run();
    button.ariaDisabled = null;
  };
}
export function saveTextOnClick(save, area, status, write, done) {
  save.onclick = whileBusy(save, async () => {
    say(status, "Saving.");
    try {
      const sent = toDisk(area);
      await write(sent);
      say(status, "");
      savedAs(area, sent);
      await done();
    } catch (error) {
      say(status, error.message, "warn");
    }
  });
}
export function applyBar() {
  const out = el("div");
  const status = message();
  const button = el("button", { type: "button" }, icon("link"), "Apply with whystack link");
  button.onclick = whileBusy(button, async () => {
    say(status, "Running whystack link.");
    out.replaceChildren();
    try {
      const result = await postJson("api/run", { command: "link" });
      say(status, result.ok ? "Linked." : "whystack link failed.", result.ok ? "muted" : "warn");
      out.replaceChildren(pre(result.output || "(no output)"));
    } catch (error) {
      say(status, error.message, "warn");
    }
  });
  return el("div", { className: "apply" }, el("div", { className: "button-row" }, button), status, out);
}
export function saveKey(area, save) {
  area.addEventListener("keydown", (event) => {
    if (event.key.toLowerCase() === "s" && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      if (save.ariaDisabled !== "true") save.click();
    }
  });
}
export const drafts = new Map();
export function hasDrafts() {
  return drafts.size > 0;
}
export function dropDraft(key) {
  drafts.delete(key);
}
export function saveWhenChanged(area, save) {
  const mark = () => save.classList.toggle("primary", area.value !== area.saved);
  area.addEventListener("input", mark);
  mark();
}
export function savedAs(area, sent) {
  area.saved = lf(sent);
  area.dispatchEvent(new Event("input"));
}
const lf = (text) => text.replace(/\r\n/g, "\n");
export function toDisk(area) {
  return area.crlf ? area.value.replace(/\n/g, "\r\n") : area.value;
}
export function draftArea(key, text, label, rows, status) {
  const draft = drafts.get(key);
  const area = el("textarea", { className: "code-edit", ariaLabel: label, value: draft ?? text ?? "", spellcheck: false, rows });
  area.dataset.key = `text:${key}`;
  area.saved = lf(text ?? "");
  area.crlf = (text ?? "").includes("\r\n");
  if (draft !== undefined && draft !== area.saved) say(status, "Not saved.");
  area.oninput = () => {
    if (area.value === area.saved) {
      drafts.delete(key);
      say(status, "");
      return;
    }
    drafts.set(key, area.value);
    say(status, "Not saved.");
  };
  return area;
}
export function editor(path, text, refresh, label = path, close = () => {}) {
  const status = message();
  const area = draftArea(path, text, `Text of ${path}`, Math.min(32, Math.max(8, (text ?? "").split("\n").length + 1)), status);
  const save = el("button", { type: "button", className: "icon-button", ariaLabel: "Save", title: "Save (⌘S)" }, icon("save"));
  save.dataset.key = `save:${path}`;
  saveWhenChanged(area, save);
  saveTextOnClick(save, area, status, (sent) => postJson("api/stack/write", { path, text: sent }), () => refresh(`Saved ${path}.`));
  saveKey(area, save);
  const discard = el("button", { type: "button", className: "icon-button", ariaLabel: "Discard changes and close", title: "Discard changes and close" }, icon("undo"));
  discard.onclick = () => {
    area.value = area.saved;
    area.dispatchEvent(new Event("input"));
    close();
  };
  return el("div", { className: "editor" }, el("div", { className: "editor-head" }, el("code", { title: path }, label), el("div", { className: "button-row" }, save, discard)), area, status);
}
export const plural = (n, one) => `${n} ${n === 1 ? one : `${one}s`}`;
export function section(title, ...nodes) {
  return [el("h2", {}, title), ...nodes];
}
export function nameField(sample, input = {}) {
  const hint = `name-hint-${sample}`;
  const name = el("input", { type: "text", placeholder: sample, autocomplete: "off", spellcheck: false, required: true, ariaRequired: "true", ...input });
  name.setAttribute("aria-describedby", hint);
  const box = el("div", { className: "name-field" },
    el("label", {}, el("span", { className: "muted" }, "Name, required"), name),
    el("p", { className: "meta", id: hint }, "Lowercase letters, digits, and dashes"));
  const note = box.querySelector(`#${hint}`);
  name.addEventListener("input", () => {
    name.removeAttribute("aria-invalid");
    note.className = "meta";
    note.textContent = "Lowercase letters, digits, and dashes";
  });
  name.check = () => {
    if (/^[a-z0-9][a-z0-9-]*$/.test(name.value.trim())) return true;
    name.ariaInvalid = "true";
    note.className = "meta warn";
    note.textContent = name.value.trim() ? "Use lowercase letters, digits, and dashes only, and start with a letter or digit." : "Type a name: lowercase letters, digits, and dashes.";
    name.focus();
    return false;
  };
  return [name, box];
}
export function makeForm({ what, placeholder, button, post, done, refresh }) {
  const [name, nameBox] = nameField(`my-${what}`, { pattern: "[a-z0-9][a-z0-9\\-]*" });
  const description = el("input", { type: "text", placeholder, required: true, ariaRequired: "true", autocomplete: "off" });
  const status = message();
  const submit = el("button", { type: "submit", className: "primary" }, button);
  const form = el("form", { className: "form", noValidate: true },
    nameBox,
    el("label", {}, el("span", { className: "muted" }, "Description, one line, required"), description),
    submit,
    status);
  description.oninput = () => {
    if (description.ariaInvalid !== "true" || !description.value.trim()) return;
    description.removeAttribute("aria-invalid");
    say(status, "");
  };
  form.onsubmit = async (event) => {
    event.preventDefault();
    if (!name.check()) return;
    if (!description.value.trim()) {
      say(status, "Type a one-line description.", "warn");
      description.ariaInvalid = "true";
      description.focus();
      return;
    }
    if (submit.ariaDisabled === "true") return;
    submit.ariaDisabled = "true";
    say(status, `Making the ${what}.`);
    try {
      const [path, body] = post(name.value.trim(), description.value);
      await postJson(path, body);
      const [note, href] = done(name.value.trim());
      await refresh(note);
      if (href) location.hash = href;
    } catch (error) {
      say(status, error.message, "warn");
    }
    submit.ariaDisabled = null;
  };
  return form;
}
