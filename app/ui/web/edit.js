import { el, icon, badge, loadBadge, field, pre, getJson, postJson, focusLost } from "./dom.js";
import { skillLoad, OFF_TABLES, offLists } from "./model.js";
import { mcpSection, TOOLS_KEY } from "./manage.js";
import { pluginSwitches } from "./toolswitch.js";

function allSkills(model) {
  return [
    ...model.roles.flatMap((role) => role.skills.map((s) => ({ ...s, owner: `roles/${role.name}`, ownerName: role.name }))),
    ...model.tools.flatMap((tool) => tool.skills.map((s) => ({ ...s, owner: `tools/${tool.name}`, ownerName: tool.name }))),
  ];
}

function skillHref(skill) {
  return `#/skills/${skill.owner}/${skill.name}`;
}

export function message() {
  return el("p", { className: "small-text", role: "status" });
}

export function say(node, text, tone = "muted") {
  node.className = `small-text ${tone}`;
  node.textContent = text;
}

function whileBusy(button, run) {
  return async () => {
    if (button.ariaDisabled === "true") return;
    button.ariaDisabled = "true";
    await run();
    button.ariaDisabled = null;
  };
}

function saveTextOnClick(save, area, status, write, done) {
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

function applyBar() {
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

const drafts = new Map();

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

function editor(path, text, refresh) {
  const status = message();
  const area = draftArea(path, text, `Text of ${path}`, Math.min(32, Math.max(8, (text ?? "").split("\n").length + 1)), status);
  const save = el("button", { type: "button" }, "Save");
  save.dataset.key = `save:${path}`;
  saveWhenChanged(area, save);
  saveTextOnClick(save, area, status, (sent) => postJson("api/stack/write", { path, text: sent }), () => refresh(`Saved ${path}.`));
  saveKey(area, save);
  return el("div", { className: "editor" }, el("div", { className: "editor-head" }, el("code", {}, path), save), area, status);
}

const plural = (n, one) => `${n} ${n === 1 ? one : `${one}s`}`;

function section(title, ...nodes) {
  return [el("h2", {}, title), ...nodes];
}

function nameField(sample, input = {}) {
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

function makeForm({ what, placeholder, button, post, done, refresh }) {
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

export function rolesArea(model, refresh) {
  const form = makeForm({
    what: "role",
    placeholder: "The kind of work, and the skills that it groups",
    button: "Make the role",
    post: (name, description) => ["api/stack/role", { name, description }],
    done: (name) => [`Made the role ${name}.`, `#/roles/${name}`],
    refresh,
  });
  const cards = model.roles.map((role) => {
    const badges = el("div", { className: "badges" },
      badge(plural(role.skills.length, "skill")),
      role.name === "core" ? badge("base of every role") : badge(plural(role.configs.length, "config")),
      role.tools.length ? badge(plural(role.tools.length, "tool")) : null);
    badges.dataset.role = role.name;
    return el("a", { className: "card", href: `#/roles/${role.name}` },
      el("h2", { className: "card-name" }, role.name),
      el("p", { className: "muted" }, role.description || "No description."),
      badges);
  });
  if (model.shelf) {
    staleRoles().then((stale) => {
      for (const card of cards) {
        const badges = card.querySelector(".badges");
        if (stale.includes(badges.dataset.role)) badges.append(badge("needs Refresh", "warning"));
      }
    });
  }
  return [
    el("h1", {}, "Roles"),
    el("p", { className: "muted" }, "A role groups skills of one type, and its config is a mode. core holds the skills that every mode gets. Click a role to change it."),
    el("div", { className: "grid" }, ...cards),
    el("h2", {}, "New role"),
    form,
    el("p", { className: "meta" }, model.shelf
      ? "A new role gets plugin.json, config/<role>.toml, a skill of the same name in skills-registry/, and an entry in both marketplaces."
      : "A new role gets a skill and config/<role>.toml of the same name, plugin.json, an empty mcp.json, and an entry in both marketplaces."),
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

const staleRoles = () => getJson("api/stack/refresh").then((data) => data.stale ?? []).catch(() => []);

function refreshBar(role, refresh) {
  const out = el("div");
  const status = message();
  const button = el("button", { type: "button" }, icon("sync"), "Refresh");
  staleRoles().then((stale) => {
    if (!stale.includes(role.name)) return;
    say(status, "Needs Refresh: the copies differ from skills-registry/.", "warn");
    button.classList.add("primary");
  });
  button.onclick = whileBusy(button, async () => {
    say(status, "Running whystack refresh.");
    out.replaceChildren();
    try {
      const result = await postJson("api/stack/refresh", { role: role.name });
      if (!result.ok) {
        say(status, "whystack refresh failed.", "warn");
        out.replaceChildren(pre(result.output || "(no output)"));
        return;
      }
      await refresh(`Refreshed ${role.name}. Claude uses the copies at the next chat. Codex uses them when you pick the mode again.`);
    } catch (error) {
      say(status, error.message, "warn");
    }
  });
  return [
    el("p", { className: "muted" }, `The ${role.name} plugin holds copies of the skills that its config files list. Refresh copies them again from skills-registry/.`),
    el("div", { className: "button-row" }, button),
    status,
    out,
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
    ...(model.shelf && role.name !== "core" ? section("Refresh", ...refreshBar(role, refresh)) : []),
    ...section("Tools", ...toolPicker(role, model, refresh)),
    ...(role.name === "core"
      ? section("Mode", el("p", {}, "core is not a mode of its own. Every mode gets its skills and MCP servers."))
      : section("Mode and profiles",
        el("p", { className: "muted" }, model.shelf
          ? `config/${role.name}.toml is the mode. A profile in config/<profile>.toml overrides it. Lists replace, except inherit, skills, and mcp, which add up. A profile can add skills and MCP servers by name, and add tools through inherit.`
          : `config/${role.name}.toml is the mode. A profile in config/<profile>.toml overrides it, and lists replace. A profile can pick MCP servers and plugins by name, and add tools through inherit.`),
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

const LOAD_WORDS = { auto: "loads by itself", call: "on call" };

function groupFacts(group) {
  const sameKind = group.length > 0 && group.every((s) => s.kind === group[0].kind);
  const loads = group.map((s) => skillLoad(s));
  const usualLoad = group.length > 2 ? [...new Set(loads)].sort((a, b) => loads.filter((l) => l === b).length - loads.filter((l) => l === a).length)[0] : null;
  const n = `${group.length} ${sameKind ? `${group[0].kind} ` : ""}${group.length === 1 ? "skill" : "skills"}`;
  return { sameKind, usualLoad, summary: `${n}${usualLoad ? `, ${LOAD_WORDS[usualLoad] ?? usualLoad} unless marked` : ""}` };
}

function ownerSkills(skills, lists) {
  const { sameKind, usualLoad, summary } = groupFacts(skills);
  return [
    el("p", { className: "muted small-text" }, `${summary[0].toUpperCase()}${summary.slice(1)}.`),
    el("div", { className: "rows" }, ...skills.map((s) => skillRow(s, lists, { kindInHeading: sameKind, usualLoad }))),
  ];
}

function offBadges(skill, lists) {
  return OFF_TABLES.filter(([table]) => lists[table].includes(skill.name))
    .map(([table]) => badge(table === "skills" ? "off" : `off in ${table.split(".")[0]}`, "warning"));
}

const firstSentence = (text) => (text ?? "").trim().split(/(?<=\.)\s/)[0];

function skillRow(skill, lists, { kindInHeading = false, usualLoad = null } = {}) {
  const load = skillLoad(skill);
  const about = firstSentence(skill.description);
  return el("a", { className: "row skill-row", href: skillHref(skill), title: about },
    el("span", { className: "skill-text" },
      el("span", { className: "usage-name" }, skill.name),
      about ? el("span", { className: "skill-about" }, about) : null),
    el("span", { className: "badges" }, kindInHeading ? null : badge(skill.kind), load === usualLoad ? null : loadBadge(load), ...offBadges(skill, lists)));
}

let skillQuery = "";

export function skillsArea(model) {
  const skills = allSkills(model);
  const lists = offLists(model);
  const search = el("input", { type: "search", value: skillQuery, placeholder: "Find a skill", ariaLabel: "Find a skill", className: "search", spellcheck: false });
  const rows = el("div", { className: "skill-groups" });
  const count = el("p", { className: "meta search-count", role: "status" });
  const fill = () => {
    const q = search.value.trim().toLowerCase();
    const shown = skills.filter((s) => !q || `${s.name} ${s.ownerName} ${s.description}`.toLowerCase().includes(q));
    const owners = [...new Set(shown.map((s) => s.owner))];
    rows.replaceChildren(...(owners.length
      ? owners.map((owner) => {
        const group = shown.filter((s) => s.owner === owner);
        const [kind, name] = owner.split("/");
        const one = kind === "roles" ? "role" : "tool";
        const { sameKind, usualLoad, summary } = groupFacts(group);
        return el("section", { className: "skill-group", ariaLabelledby: `group-${kind}-${name}` },
          el("div", { className: "group-head" },
            el("h2", { id: `group-${kind}-${name}` }, name),
            el("span", { className: "muted small-text" }, `${one} · ${summary}`),
            el("a", { className: "group-link", href: `#/${owner}` }, `Open ${one}`, el("span", { className: "visually-hidden" }, ` ${name}`), el("span", { ariaHidden: "true" }, "\u00a0›"))),
          el("div", { className: "rows" }, ...group.map((s) => skillRow(s, lists, { kindInHeading: sameKind, usualLoad }))));
      })
      : [el("p", { className: "muted" }, "No skill matches.")]));
    count.textContent = q ? `${shown.length} of ${skills.length} skills shown.` : count.textContent && `All ${skills.length} skills shown.`;
  };
  search.oninput = () => {
    skillQuery = search.value;
    fill();
  };
  fill();
  const offOther = Object.values(lists).flat().filter((name) => !skills.some((s) => s.name === name));
  return [
    el("h1", {}, "Skills"),
    el("p", { className: "muted" }, `${skills.length} skills in roles and tools. Click one to edit its files, turn it off, or delete it.`),
    el("div", { className: "button-row" }, search, el("a", { className: "button", href: "#/skills/new" }, "New skill")),
    count,
    rows,
    offOther.length ? el("h2", {}, "Off, from other plugins") : null,
    offOther.length ? el("div", { className: "chips" }, ...[...new Set(offOther)].map((n) => el("span", { className: "chip static" }, n))) : null,
    offOther.length ? el("p", { className: "meta" }, "stack.toml turns these off too. Edit them in agents/stack.toml.") : null,
  ];
}

export function newSkillPage(model, refresh, preset) {
  const owners = [...model.roles.map((r) => `roles/${r.name}`), ...model.tools.map((t) => `tools/${t.name}`)];
  const owner = el("select", {}, ...owners.map((o) => el("option", { value: o, selected: o === preset }, o)));
  const [name, nameBox] = nameField("my-skill");
  const description = el("input", { type: "text", placeholder: "What it does, and when to use it", autocomplete: "off", required: true, ariaRequired: "true" });
  const callOnly = el("input", { type: "checkbox", checked: true });
  const status = message();
  const form = el("form", { className: "form", noValidate: true },
    el("label", {}, el("span", { className: "muted" }, "Role or tool"), owner),
    nameBox,
    el("label", {}, el("span", { className: "muted" }, "Description, required"), description),
    el("label", { className: "inline" }, callOnly, " Loads only when called. Role skills load by themselves."),
    el("button", { type: "submit", className: "primary" }, "Make the skill"),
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
      say(status, "Type what the skill does, and when to use it.", "warn");
      description.ariaInvalid = "true";
      description.focus();
      return;
    }
    description.removeAttribute("aria-invalid");
    say(status, "Making the skill.");
    try {
      await postJson("api/stack/skill", { owner: owner.value, name: name.value.trim(), description: description.value, call_only: callOnly.checked });
      await refresh(`Made the skill ${name.value.trim()}.`);
      location.hash = `#/skills/${owner.value}/${name.value.trim()}`;
    } catch (error) {
      say(status, error.message, "warn");
    }
  };
  return [el("h1", {}, "New skill"), el("p", { className: "muted" }, "It gets a folder with a SKILL.md in the Agent Skills format."), form];
}

function offToggles(skill, model, refresh) {
  const lists = offLists(model);
  const status = message();
  const boxes = OFF_TABLES.map(([table, label]) => {
    const box = el("input", { type: "checkbox", checked: lists[table].includes(skill.name) });
    box.dataset.key = `off:${table}`;
    box.onchange = async () => {
      say(status, "Saving.");
      try {
        await postJson("api/stack/skill/off", { name: skill.name, table, off: box.checked });
        say(status, "");
        await refresh("Saved in agents/stack.toml. Apply it with whystack link.");
      } catch (error) {
        box.checked = !box.checked;
        say(status, error.message, "warn");
      }
    };
    return el("label", {}, box, ` ${table === "skills" ? `${label} (wins over the other two)` : label}`);
  });
  return [el("div", { className: "checks", role: "group", ariaLabel: `Turn ${skill.name} off` }, ...boxes), status];
}

function deleteSkill(skill, shelfOn, refresh) {
  const status = message();
  const warning = el("p", {}, `Delete ${skill.name}? This deletes the folder ${skill.folder} with all its files.`);
  const confirm = el("div", { className: "confirm", hidden: true }, warning);
  const yes = el("button", { type: "button", className: "danger" }, `Delete ${skill.name}`);
  const no = el("button", { type: "button" }, "Keep it");
  const ask = el("button", { type: "button" }, "Delete skill");
  confirm.append(el("div", { className: "button-row" }, yes, no));
  ask.onclick = async () => {
    const copy = await getJson(`api/stack/skill/copy?owner=${encodeURIComponent(skill.owner)}&name=${encodeURIComponent(skill.name)}`)
      .then((data) => data.committed).catch(() => false);
    const shelf = skill.owner.startsWith("roles/") && shelfOn;
    const what = shelf
      ? `This takes it off the lists of ${skill.ownerName ?? skill.owner}, and deletes skills-registry/${skill.name}/ when no other role lists it.`
      : `This deletes the folder ${skill.folder} with all its files.`;
    warning.textContent = `Delete ${skill.name}? ${what} ${copy
      ? "git keeps the last committed copy. Changes since that commit are lost."
      : "No copy of it is kept, so this cannot be undone."}`;
    confirm.hidden = false;
    no.focus();
  };
  no.onclick = () => {
    confirm.hidden = true;
    ask.focus();
  };
  yes.onclick = async () => {
    try {
      await postJson("api/stack/skill/delete", { owner: skill.owner, name: skill.name });
      await refresh(`Deleted ${skill.name}.`);
      location.hash = "#/skills";
    } catch (error) {
      say(status, error.message, "warn");
    }
  };
  return [el("div", { className: "button-row" }, ask), confirm, status];
}

export function skillPage(owner, name, file, model, refresh) {
  const skill = allSkills(model).find((s) => s.owner === owner && s.name === name);
  if (!skill) return [el("h1", {}, name), el("p", {}, "No such skill."), el("a", { href: "#/skills" }, "Back to Skills")];
  const current = file && skill.files.includes(file) ? file : "SKILL.md";
  const path = `${skill.folder}${current}`;
  const text = model.text.get(path);
  return [
    el("h1", {}, skill.name),
    el("div", { className: "badges" }, badge(skill.kind), loadBadge(skillLoad(skill)), ...offBadges(skill, offLists(model))),
    el("p", {}, skill.description || "No description."),
    field("In", el("a", { href: `#/${skill.owner}` }, skill.owner)),
    field("Claude", skill.claude === "auto" ? "loads by itself" : "loads on call"),
    field("Codex", skill.codex === "auto" ? "loads by itself" : "loads on call"),
    ...section("On or off", ...offToggles(skill, model, refresh)),
    ...section("Files",
      el("div", { className: "chips" }, ...skill.files.map((f) =>
        el("a", { className: `chip${f === current ? " active" : ""}`, href: `${skillHref(skill)}/${f}`, ariaCurrent: f === current ? "page" : null }, f))),
      text === undefined || text === null
        ? el("p", { className: "muted" }, "The page cannot show this file. It is binary or too large.")
        : editor(path, text, refresh)),
    el("p", { className: "meta" }, "disable-model-invocation in SKILL.md and allow_implicit_invocation in agents/openai.yaml set how each harness loads it. whystack check needs both to agree."),
    ...section("Delete", ...deleteSkill(skill, model.shelf, refresh)),
    applyBar(),
  ];
}

function toolServers(tool, model) {
  let value = {};
  try {
    value = JSON.parse(model.text.get(`tools/${tool.name}/mcp.json`) ?? "{}");
  } catch {
    return [];
  }
  return Object.entries(value?.mcpServers ?? {}).map(([name, s]) => ({
    name,
    kind: s?.type === "stdio" ? "command" : s?.url ? "URL" : "other",
    runs: s?.type === "stdio" ? [s.command, ...(s.args ?? [])].join(" ") : s?.url ?? "",
  }));
}

const toolKind = (servers) => [...new Set(servers.map((s) => s.kind))].join(", ") || "skills only";

const SWITCH_LINE = "A switch adds the server to Claude or Codex, or removes it, through the agent's own CLI.";
const SERVER_LINE = "The server of the tool in each agent, with its sign-in. The plugin brings it. An older copy in an agent's own settings has a switch, so you can remove it.";

function toolDetail(tool, model, refresh, head, onData) {
  const servers = toolServers(tool, model);
  const base = `tools/${tool.name}`;
  const serverNodes = servers.length
    ? mcpSection({ dir: "~" }, SERVER_LINE, ["claude", "codex"], { key: TOOLS_KEY, pick: (s) => s.stack === base, layout: "agents", title: "MCP servers", auto: true, onData, named: true, empty: "No agent loads its server now." })
    : [el("h2", {}, "MCP servers"), el("p", { className: "muted" }, "This tool has no MCP server, so agents get only its skills.")];
  const plugin = pluginSwitches(tool.name, () => serverNodes[0].querySelector?.("button")?.click());
  return el("div", { className: "split-detail plugin-detail" },
    el("div", { className: "product-head" }, el("h2", {}, tool.name), ...head, badge(toolKind(servers))),
    el("p", { className: "muted" }, tool.description || "No description."),
    ...servers.map((s) => field(servers.length > 1 ? `Runs, ${s.name}` : "Runs", el("code", {}, s.runs))),
    field("Roles that list it", tool.usedBy.length ? el("span", {}, ...tool.usedBy.flatMap((r, i) => [i ? ", " : "", el("a", { href: `#/roles/${r}` }, r)])) : "no role yet"),
    ...plugin,
    ...serverNodes,
    ...section("Skills",
      ...(tool.skills.length ? ownerSkills(tool.skills.map((s) => ({ ...s, owner: base, ownerName: tool.name })), offLists(model)) : [el("p", { className: "muted" }, "No skill yet.")]),
      el("div", { className: "button-row" }, el("a", { className: "button", href: `#/skills/new/${base}` }, "New skill in this tool"))),
    el("details", { className: "more raw-json" },
      el("summary", {}, "Raw JSON"),
      el("p", { className: "muted small-text" }, "Use type stdio with a command from PATH, or type streamable-http with a URL. Put no secrets in it."),
      editor(`${base}/mcp.json`, model.text.get(`${base}/mcp.json`) ?? "", refresh),
      editor(`${base}/plugin.json`, model.text.get(`${base}/plugin.json`) ?? "", refresh),
      applyBar()));
}

function outsideDetail(name, onData) {
  return el("div", { className: "split-detail plugin-detail" },
    el("div", { className: "product-head" }, el("h2", {}, name), badge("not in the stack", "warning")),
    el("p", { className: "muted" }, "Claude or Codex on this computer has this server, but no stack tool holds it."),
    ...mcpSection({ dir: "~" }, SWITCH_LINE, ["claude", "codex"], { key: TOOLS_KEY, pick: (s) => s.name === name, layout: "agents", title: "On this computer", auto: true, onData, empty: "No agent lists this server now." }));
}

export function toolPage(model, refresh, name, head = [], onData = null) {
  if (name.startsWith("@")) return outsideDetail(name.slice(1), onData);
  const tool = model.tools.find((t) => t.name === name);
  return tool ? toolDetail(tool, model, refresh, head, onData) : null;
}

export const outsideServers = (data) => (data?.servers ?? []).filter((s) => !s.stack && (s.claude || s.codex));

export function newToolForm(refresh) {
  const [name, nameBox] = nameField("my-tool");
  const description = el("input", { type: "text", placeholder: "The outside program or service, and what agents do with it", autocomplete: "off", required: true, ariaRequired: "true" });
  const status = message();
  const form = el("form", { className: "form", noValidate: true },
    nameBox,
    el("label", {}, el("span", { className: "muted" }, "Description, required"), description),
    el("button", { type: "submit", className: "primary" }, "Make the tool"),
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
      say(status, "Type the outside program or service, and what agents do with it.", "warn");
      description.ariaInvalid = "true";
      description.focus();
      return;
    }
    say(status, "Making the tool.");
    try {
      await postJson("api/stack/tool", { name: name.value.trim(), description: description.value });
      await refresh(`Made the tool ${name.value.trim()}.`);
      location.hash = `#/plugins/${name.value.trim()}`;
    } catch (error) {
      say(status, error.message, "warn");
    }
  };
  return {
    focus: () => name.focus({ preventScroll: true }),
    nodes: [
      el("h2", { id: "new-tool" }, "New tool"),
      form,
      el("p", { className: "meta" }, "A new tool gets plugin.json with plugin-type tool, an empty mcp.json, one skill, and an entry in both marketplaces."),
    ],
  };
}

function tomlValue(line, key) {
  const m = new RegExp(`^\\s*${key}\\s*=\\s*("(?:[^"\\\\]|\\\\.)*"|'[^']*')`).exec(line);
  if (!m) return null;
  if (m[1].startsWith("'")) return m[1].slice(1, -1);
  try {
    return JSON.parse(m[1]);
  } catch {
    return m[1].slice(1, -1);
  }
}

function hookRows(text) {
  const rows = [];
  let event = null;
  let matcher = "";
  for (const line of text.split("\n")) {
    const head = /^\s*\[\[[a-z]+\.hooks\.([A-Za-z]+)\]\]/.exec(line);
    if (head) {
      event = head[1];
      matcher = "";
    }
    const m = tomlValue(line, "matcher");
    if (m !== null) matcher = m;
    const c = tomlValue(line, "command");
    if (c !== null && event) rows.push({ event, matcher, command: c });
  }
  return rows;
}

function breakAfterBars(text) {
  return text.split("|").flatMap((part, i, all) => (i < all.length - 1 ? [`${part}|`, el("wbr")] : [part]));
}

function hookCell(label, props, child) {
  const cell = el("span", { role: "cell", ...props }, child);
  cell.dataset.label = label;
  return cell;
}

function hookBlock(block, harness, text, refresh) {
  const status = message();
  const area = draftArea(`hooks:${block}`, text, `${harness} hooks in agents/stack.toml`, Math.min(28, Math.max(8, text.split("\n").length + 2)), status);
  const save = el("button", { type: "button" }, "Save");
  save.dataset.key = `save:hooks:${block}`;
  saveWhenChanged(area, save);
  saveTextOnClick(save, area, status, (sent) => postJson("api/stack/hooks", { block, text: sent }), () => refresh(`Saved the ${harness} hooks in agents/stack.toml. Apply them with whystack link.`));
  saveKey(area, save);
  const rows = hookRows(text);
  const editorBox = el("div", { className: "editor" }, el("div", { className: "editor-head" }, el("code", {}, `[${block}] in agents/stack.toml`), save), area, status);
  const empty = !rows.length && !(text ?? "").trim() && !drafts.has(`hooks:${block}`);
  const add = el("button", { type: "button" }, icon("plus"), `Add a ${harness} hook`);
  add.onclick = () => {
    add.replaceWith(editorBox);
    area.focus();
  };
  return [
    el("h2", {}, `${harness} hooks`),
    rows.length
      ? el("div", { className: "rows", role: "table", ariaLabel: `${harness} hooks` },
        el("div", { className: "row hook-row head", role: "row" }, ...["Event", "Matcher", "Command"].map((h) => el("span", { role: "columnheader" }, h))),
        ...rows.map((r) => el("div", { className: "row hook-row", role: "row" },
          hookCell("Event", {}, r.event),
          hookCell("Matcher", { className: "muted" }, r.matcher ? el("code", {}, ...breakAfterBars(r.matcher)) : "every tool"),
          hookCell("Command", {}, el("code", {}, r.command)))))
      : el("div", { className: "rows" }, el("div", { className: "row empty" }, el("span", { className: "muted" }, `No ${harness} hooks yet.`))),
    empty ? el("div", { className: "button-row" }, add) : editorBox,
  ];
}

export function hooksArea(model, refresh) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the hooks."));
  const status = el("p", { className: "visually-hidden", role: "status" });
  const read = () => getJson("api/stack/hooks")
    .then((data) => {
      holder.replaceChildren(
        ...hookBlock("claude.hooks", "Claude", data["claude.hooks"], refresh),
        ...hookBlock("codex.hooks", "Codex", data["codex.hooks"], refresh));
      focusLost();
    })
    .then(() => {
      if (retrying) {
        status.textContent = "Read the hooks.";
        const heading = holder.querySelector("h2");
        if (heading && document.activeElement === document.body) {
          heading.tabIndex = -1;
          heading.focus();
        }
      }
      retrying = false;
    }, (error) => {
      retrying = false;
      const retry = el("button", { type: "button" }, icon("sync"), "Try again");
      retry.onclick = () => {
        if (retry.ariaDisabled === "true") return;
        retry.ariaDisabled = "true";
        retry.lastChild.textContent = "Reading…";
        status.textContent = "Reading the hooks again.";
        retrying = true;
        read();
      };
      const focused = holder.querySelector("button") === document.activeElement;
      holder.replaceChildren(el("p", { className: "warn" }, `Cannot read the hooks: ${error.message}`), el("div", { className: "button-row" }, retry));
      status.textContent = `Cannot read the hooks: ${error.message}`;
      if (focused) retry.focus();
    });
  let retrying = false;
  read();
  const scripts = model.docs.filter((d) => /^agents\/[a-z]+\/hooks\/[^/]+$/.test(d.path));
  return [
    el("h1", {}, "Hooks"),
    status,
    el("p", { className: "muted" }, "Hooks run a command at an agent event, such as before a tool call. They live in agents/stack.toml, and whystack link writes them into each harness."),
    holder,
    el("h2", {}, "Hook scripts"),
    scripts.length
      ? el("div", {}, ...scripts.map((s) => editor(s.path, s.text, refresh)))
      : el("p", { className: "muted" }, "No scripts in agents/<harness>/hooks/."),
    el("p", { className: "meta" }, "A hook that names a missing script can block every tool call. Save the script first, then the hook."),
    applyBar(),
  ];
}
