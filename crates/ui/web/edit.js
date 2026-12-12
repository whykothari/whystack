import { el, badge, postJson } from "./dom.js";
import { offLists } from "./model.js";
import { applyBar, drafts, editor, makeForm, message, plural, say, section, whileBusy } from "./forms.js";
import { ownerSkills } from "./skillrows.js";
export { draftArea, dropDraft, hasDrafts, message, savedAs, saveKey, saveWhenChanged, say, toDisk } from "./forms.js";
export { skillsArea } from "./skillsarea.js";
export { newSkillPage, skillPage } from "./skillpage.js";
export { hooksArea, newToolForm, outsideServers, toolPage } from "./toolpage.js";

export function rolesArea(model, refresh) {
  const form = makeForm({
    what: "role",
    placeholder: "The kind of work, and the skills that it groups",
    button: "Make the role",
    post: (name, description) => ["api/stack/role", { name, description }],
    done: (name) => [`Made the role ${name}.`, `#/roles/${name}`],
    refresh,
  });
  return [
    el("h1", {}, "Roles"),
    el("p", { className: "muted" }, "A role groups skills of one type, and its config is a mode. core holds the skills that every mode gets. Click a role to change it."),
    el("div", { className: "grid" }, ...model.roles.map((role) =>
      el("a", { className: "card", href: `#/roles/${role.name}` },
        el("h2", { className: "card-name" }, role.name),
        el("p", { className: "muted" }, role.description || "No description."),
        el("div", { className: "badges" },
          badge(plural(role.skills.length, "skill")),
          role.configs.length ? badge(`${role.configs.length} configs`) : badge("base of every role"),
          role.tools.length ? badge(plural(role.tools.length, "tool")) : null)))),
    el("h2", {}, "New role"),
    form,
    el("p", { className: "meta" }, "A new role gets a skill and config/<role>.toml of the same name, plugin.json, an empty mcp.json, and an entry in both marketplaces."),
  ];
}
function toolPicker(role, model, refresh) {
  const key = `tools:${role.name}`;
  const picked = drafts.get(key) ?? role.tools;
  const boxes = model.tools.map((tool) => el("input", { type: "checkbox", value: tool.name, checked: picked.includes(tool.name) }));
  const status = message();
  const save = el("button", { type: "button" }, "Save tools");
  save.dataset.key = "save:tools";
  const chosen = () => boxes.filter((b) => b.checked).map((b) => b.value);
  const mark = () => {
    const now = chosen();
    const same = now.length === role.tools.length && now.every((t) => role.tools.includes(t));
    if (same) drafts.delete(key);
    else drafts.set(key, now);
    save.classList.toggle("primary", !same);
    say(status, same ? "" : "Not saved.");
  };
  for (const box of boxes) box.onchange = mark;
  if (drafts.has(key)) mark();
  save.onclick = whileBusy(save, async () => {
    say(status, "Saving.");
    try {
      await postJson("api/stack/role/tools", { role: role.name, tools: chosen() });
      drafts.delete(key);
      say(status, "");
      await refresh("Saved the tools in .claude-plugin/marketplace.json.");
    } catch (error) {
      say(status, error.message, "warn");
    }
  });
  if (!model.tools.length) return [el("p", {}, "The stack has no tools.")];
  return [
    el("div", { className: "checks", role: "group", ariaLabel: `Tools of ${role.name}` }, ...boxes.map((box) => el("label", {}, box, ` ${box.value}`))),
    el("div", { className: "button-row" }, save),
    status,
    el("p", { className: "meta" }, "A role uses a tool when inherit in its config/<role>.toml lists it. Save writes the list, then runs whystack deps."),
  ];
}
export function rolePage(name, model, refresh) {
  const role = model.roles.find((r) => r.name === name);
  if (!role) return [el("h1", {}, name), el("p", {}, "No such role."), el("a", { href: "#/roles" }, "Back to Roles")];
  const owner = `roles/${role.name}`;
  return [
    el("h1", {}, role.name),
    el("p", { className: "muted" }, role.description || "No description."),
    ...section("Skills",
      ...ownerSkills(role.skills.map((s) => ({ ...s, owner, ownerName: role.name })), offLists(model)),
      el("div", { className: "button-row" }, el("a", { className: "button", href: `#/skills/new/${owner}` }, "New skill in this role"))),
    ...section("Tools", ...toolPicker(role, model, refresh)),
    ...(role.name === "core"
      ? section("Mode", el("p", {}, "core is not a mode of its own. Every mode gets its skills and MCP servers."))
      : section("Mode and profiles",
        el("p", { className: "muted" }, `config/${role.name}.toml is the mode. A profile in config/<profile>.toml overrides it, and lists replace. A profile can pick MCP servers and plugins by name, and add tools through inherit.`),
        el("div", {}, ...role.configs.map((c) => editor(c.path, c.text, refresh))),
        el("h3", {}, "New profile"),
        makeForm({
          what: "profile",
          placeholder: "When to use this profile",
          button: "Make the profile",
          post: (name, description) => ["api/stack/profile", { role: role.name, name, description }],
          done: (name) => [`Made the profile ${name}. Apply it with whystack mode ${name}.`, null],
          refresh,
        }))),
    applyBar(),
  ];
}
