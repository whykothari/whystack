import { el, icon, badge, loadBadge, field, pre, getJson, postJson, focusLost, keepFocus, announce } from "./dom.js";
import { findAll } from "./search.js";
import { markdown, withoutFrontmatter } from "./md.js";
import { skillLoad, OFF_TABLES, offLists } from "./model.js";
import { mcpSection, TOOLS_KEY, readUsage, readUsageAgain } from "./manage.js";
import { pluginSwitches } from "./toolswitch.js";

const SHELF = "skills-registry";

function usedText(skill) {
  if (!skill.usedBy.length) return "no mode";
  return [...new Set(skill.usedBy.map((u) => (u.role === "core" ? "core, every mode" : u.mode)))].join(", ");
}

function allSkills(model) {
  if (model.shelf) {
    return [
      ...model.shelfSkills.map((s) => ({ ...s, owner: SHELF, ownerName: usedText(s) })),
      ...model.tools.flatMap((tool) => tool.skills.map((s) => ({ ...s, owner: `tools/${tool.name}`, ownerName: tool.name }))),
    ];
  }
  return [
    ...model.roles.flatMap((role) => role.skills.map((s) => ({ ...s, owner: `roles/${role.name}`, ownerName: role.name }))),
    ...model.tools.flatMap((tool) => tool.skills.map((s) => ({ ...s, owner: `tools/${tool.name}`, ownerName: tool.name }))),
  ];
}

function skillHref(skill) {
  return skill.owner === SHELF ? `#/skills/${skill.name}` : `#/skills/${skill.owner}/${skill.name}`;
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

function editor(path, text, refresh, label = path, close = () => {}) {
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
let skillSort = null;
let panelKey = null;
let reopenKey = null;
let panelTree = null;
const treeRow = () => el("tr", { className: "tree-tr" }, el("td", {}, panelTree));
const openFolders = new Set();
let checkBefore = null;
let skillChanges = { added: new Set(), changed: new Set() };

function skillPrints(model) {
  return new Map(allSkills(model).map((s) => [skillKey(s), [...s.files, ...s.files.map((f) => model.text.get(`${s.folder}${f}`) ?? "")].join("\0")]));
}

function changeSummary(before, after) {
  const added = new Set([...after.keys()].filter((key) => !before.has(key)));
  const changed = new Set([...after.keys()].filter((key) => before.has(key) && before.get(key) !== after.get(key)));
  const removed = [...before.keys()].filter((key) => !after.has(key)).length;
  const parts = [added.size ? `${added.size} new` : "", changed.size ? `${changed.size} changed` : "", removed ? `${removed} removed` : ""].filter(Boolean);
  return { added, changed, quiet: !parts.length, text: parts.length ? `${plural(added.size + changed.size + removed, "skill")}: ${parts.join(", ")}.` : "No skill changes." };
}
const picked = new Set();

const skillKey = (skill) => `${skill.owner}/${skill.name}`;
const LOAD_TEXT = { auto: "Auto", call: "Manual", mixed: "Mixed" };
const LOAD_LONG = { auto: "Auto, starts by itself", call: "Manual, starts when you call it" };

let usageCounts = null;
let usageFailed = false;

function countsOf(data) {
  const counts = new Map(data.skills.map((s) => [`${s.kind}s/${s.owner}/${s.name}`, s]));
  for (const s of data.skills) if (s.kind === "role") counts.set(`${SHELF}/${s.name}`, s);
  return counts;
}

function readCounts(redraw) {
  if (usageCounts || usageFailed) return;
  readUsage().then((data) => {
    usageCounts = countsOf(data);
    redraw();
  }, () => {
    usageFailed = true;
    redraw();
  });
}

const usesOf = (skill) => usageCounts?.get(skillKey(skill))?.total ?? (usageCounts ? 0 : null);
const usesBy = (skill) => usageCounts?.get(skillKey(skill))?.by ?? {};
const tokens = (text) => Math.round((text ?? "").length / 4);
const tokenText = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e4 ? `${Math.round(n / 1e3)}k` : n.toLocaleString());
const ROUGH = "Rough estimate (bytes ÷ 4). Varies by model.";

const usesText = (skill) => (usageCounts ? String(usesOf(skill) ?? 0) : "–");

const SORTS = {
  name: { label: "Name", value: (s) => s.name, first: 1 },
  load: { label: "Starts", value: (s) => LOAD_TEXT[skillLoad(s)] ?? "", first: 1 },
  uses: { label: "Uses", value: (s) => usesOf(s) ?? -1, first: -1 },
};

function sortSkills(list) {
  const sort = skillSort ?? (usageCounts ? { key: "uses", dir: -1 } : { key: "name", dir: 1 });
  const { value } = SORTS[sort.key];
  return [...list].sort((a, b) => {
    const [x, y] = [value(a), value(b)];
    const order = typeof x === "number" ? x - y : x.localeCompare(y);
    return order * sort.dir || a.name.localeCompare(b.name);
  });
}

function askModal(title, body, buttons) {
  return new Promise((resolve) => {
    let answer = null;
    const dialog = el("dialog", { className: "app-modal ask-modal", ariaLabelledby: "ask-title" },
      el("h2", { id: "ask-title" }, title),
      ...body,
      el("div", { className: "button-row" }, ...buttons.map((b) => {
        const button = el("button", { type: "button", className: b.tone ?? "" }, b.label);
        button.onclick = () => {
          answer = b.value;
          dialog.close();
        };
        return button;
      })));
    dialog.addEventListener("close", () => {
      dialog.remove();
      resolve(answer);
    });
    dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
    document.body.append(dialog);
    dialog.showModal();
    dialog.querySelector("button").focus();
  });
}

function pluginGroups(skills) {
  const groups = new Map();
  for (const skill of skills) {
    const source = skill.sources.find((s) => s.state === "on") ?? skill.sources.find((s) => s.state === "off") ?? skill.sources[0];
    const key = !source ? "Not found" : source.plugin ? source.plugin.split("@")[0] : `${source.agent} skill folder`;
    if (!groups.has(key)) groups.set(key, { name: key, where: source ? [source.agent, source.state].join(" · ") : "", skills: [] });
    groups.get(key).skills.push(skill.name);
  }
  return [...groups.values()].sort((a, b) => (a.name === "Not found") - (b.name === "Not found") || b.skills.length - a.skills.length);
}

async function showSources(names, opener) {
  const list = el("div", { className: "plugin-groups" }, el("p", { className: "meta" }, "Reading the plugin folders."));
  const asked = askModal("Other plugins", [
    el("p", {}, "Manage these plugins in Codex or Claude. agents/stack.toml keeps their skills off."), list],
  [{ label: "Close", value: null }]);
  try {
    const data = await getJson(`api/skills/sources?names=${encodeURIComponent(names.join(","))}`);
    list.replaceChildren(...pluginGroups(data.skills).map((group) => el("details", { className: "plugin-group" },
      el("summary", {}, icon("chevron"), el("span", { className: "ask-name" }, group.name),
        el("span", { className: "ask-meta" }, [plural(group.skills.length, "skill"), group.where].filter(Boolean).join(" · "))),
      el("p", { className: "meta mono-list" }, group.skills.join(", ")))));
  } catch (error) {
    list.replaceChildren(el("p", { className: "meta" }, `Cannot read the plugins: ${error.message}`));
  }
  await asked;
  opener?.focus();
}

function deleteSkills(skills, refresh, status, done) {
  return async (opener) => {
    const one = skills.length === 1;
    const sure = await askModal(one ? `Delete ${skills[0].name}?` : `Delete ${plural(skills.length, "skill")}?`,
      [el("p", {}, one ? "Are you sure you want to delete this skill?" : "Are you sure you want to delete these skills?"),
        skills.some((s) => s.owner === SHELF) ? el("p", { className: "meta" }, "Each mode that lists it loses it too.") : null,
        el("ul", { className: "ask-list" }, ...sortSkills(skills).map((s) => el("li", {}, el("span", { className: "ask-name" }, s.name),
          el("span", { className: "ask-meta" }, usageCounts ? `${s.ownerName} · ${plural(usesOf(s) ?? 0, "use")}` : s.ownerName))))],
      [{ label: "Cancel", value: false }, { label: "Delete", value: true, tone: "danger" }]);
    if (!sure) {
      opener?.focus();
      return;
    }
    try {
      for (const s of skills) {
        await postJson("api/stack/skill/delete", { owner: s.owner, name: s.name });
        picked.delete(skillKey(s));
      }
      done?.();
      await refresh(`Deleted ${one ? skills[0].name : plural(skills.length, "skill")}.`);
    } catch (error) {
      say(status, error.message, "warn");
    }
  };
}

function filePreview(skill, file, model) {
  const text = model.text.get(`${skill.folder}${file}`);
  if (text === undefined || text === null) return el("p", { className: "muted small-text" }, "This file has no preview. Open the full page to see it.");
  if (!/\.md$/i.test(file)) return el("pre", { className: "md-file" }, text);
  const nodes = markdown(file === "SKILL.md" ? withoutFrontmatter(text) : text);
  const plain = (t) => t.toLowerCase().replace(/[^a-z0-9]/g, "");
  const first = nodes[0];
  if (file === "SKILL.md" && /^H[1-3]$/.test(first?.tagName) && plain(first.textContent) === plain(skill.name)) nodes.shift();
  return el("div", { className: "md" }, ...nodes);
}

function skillFacts(skill, model, text = model.text.get(`${skill.folder}SKILL.md`)) {
  const lazy = tokens(withoutFrontmatter(text));
  const auto = skill.claude === "auto" || skill.codex === "auto";
  const active = auto ? tokens(`${skill.name} ${skill.description}`) : 0;
  const uses = usesOf(skill);
  const by = Object.entries(usesBy(skill)).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]);
  const agent = (id) => id[0].toUpperCase() + id.slice(1);
  const loads = skill.claude === skill.codex
    ? LOAD_TEXT[skill.claude] ?? skill.claude
    : [["Claude", skill.claude], ["Codex", skill.codex]].map(([name, load]) => `${LOAD_TEXT[load] ?? load} in ${name}`).join(", ");
  const whole = active + lazy || 1;
  return el("div", { className: "skill-facts" },
    el("div", { className: "cost-block", title: ROUGH },
      el("div", { className: "cost-head" }, el("span", {}, "Context cost"), el("span", { className: "cost-load", title: "Loads" }, loads)),
      el("div", { className: "cost-bar", ariaHidden: "true" },
        el("span", { className: "cost-on", style: `width: ${(active / whole) * 100}%` }),
        el("span", { className: "cost-use", style: `width: ${(lazy / whole) * 100}%` })),
      el("div", { className: "cost-legend" },
        el("span", {}, el("i", { className: "cost-on", ariaHidden: "true" }), `Always on ${tokenText(active)}`),
        el("span", {}, el("i", { className: "cost-use", ariaHidden: "true" }), `Per use ${tokenText(lazy)}`))),
    el("p", { className: "skill-facts-head" }, "Usage, 30 days"),
    usageTiles(uses, by, lazy, agent));
}

function usageTiles(uses, by, lazy, agent) {
  const tile = (value, label, title) => el("div", { className: "usage-tile", ...(title ? { title } : {}) }, el("strong", {}, value), el("span", {}, label));
  const tiles = el("div", { className: "usage-tiles" },
    tile(uses === null ? "…" : uses.toLocaleString(), uses === 1 ? "use" : "uses"),
    tile(uses === null ? "…" : tokenText(uses * lazy), "tokens", ROUGH));
  if (!uses) return el("div", { className: "usage-block" }, tiles, uses === null ? el("p", { className: "usage-none" }, "Counting.") : null);
  const share = (n) => `${(n / uses) * 100}%`;
  return el("div", { className: "usage-block" }, tiles,
    el("div", { className: "usage-split", ariaHidden: "true" }, ...by.map(([, n], i) => el("span", { className: `seg-${Math.min(i, 3)}`, style: `width: ${share(n)}` }))),
    el("ul", { className: "usage-legend", ariaLabel: "Uses by agent" }, ...by.map(([id, n], i) => el("li", {}, el("span", { className: `seg-${Math.min(i, 3)}`, ariaHidden: "true" }), `${agent(id)} ${n.toLocaleString()}`))));
}

function frontmatter(text) {
  const block = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text ?? "");
  const fields = {};
  let parent = null;
  for (const line of block ? block[1].split(/\r?\n/) : []) {
    const match = /^(\s*)([\w-]+):\s*(.*)$/.exec(line);
    if (!match) continue;
    const value = match[3].replace(/^["']|["']$/g, "");
    if (!match[1]) {
      parent = value ? null : match[2];
      fields[match[2]] = value || {};
    } else if (parent) fields[parent][match[2]] = value;
  }
  return fields;
}

function skillDetails(skill, model) {
  const fm = frontmatter(model.text.get(`${skill.folder}SKILL.md`));
  const meta = typeof fm.metadata === "object" ? fm.metadata : {};
  const licenseFile = skill.files.find((f) => /^LICEN[CS]E(\.|$)/i.test(f));
  const licenseText = licenseFile ? model.text.get(`${skill.folder}${licenseFile}`) ?? "" : "";
  const holder = /copyright\s+(?:\(c\)|©)?\s*(?:\d{4}(?:\s*[-–]\s*\d{4})?,?\s*)?(.+)/i.exec(licenseText)?.[1]?.trim();
  const text = (v) => (typeof v === "string" && v ? v : null);
  const updated = Math.max(0, ...skill.files.map((f) => model.times?.[`${skill.folder}${f}`] ?? 0));
  const rows = [
    ["Version", text(fm.version) ?? text(meta.version)],
    ["Author", text(fm.author) ?? text(meta.author) ?? holder],
    ["License", text(fm.license) ?? (licenseText.split("\n")[0].replace(/\s+license$/i, "").trim() || null)],
    ["Compatibility", text(fm.compatibility)],
    ["Allowed tools", text(fm["allowed-tools"])],
    ["Updated", updated ? new Date(updated * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }) : null],
    ["Model", text(fm.model)],
    ["Arguments", text(fm["argument-hint"])],
    skill.owner === SHELF ? ["Used by", usedText(skill)] : ["Source", skill.owner],
  ].filter(([, v]) => v);
  return el("dl", { className: "overview-source" }, ...rows.map(([k, v]) => el("div", {}, el("dt", {}, k), el("dd", {}, v))));
}

function skillOverview(skill, model, lists) {
  const off = offBadges(skill, lists);
  return el("div", { className: "skill-overview" },
    el("div", { className: "overview-main" },
      el("p", { className: "skill-panel-about" }, skill.description || "No description.")),
    el("div", { className: "overview-side" },
      off.length ? el("div", { className: "badges" }, ...off) : null,
      skillFacts(skill, model),
      skillDetails(skill, model)));
}

function skillPanel(skill, model, refresh, hide) {
  const lists = offLists(model);
  const status = message();
  const body = el("div", { className: "skill-preview" });
  const tree = el("nav", { className: "panel-tree", ariaLabel: `Files in ${skill.name}` });
  const filePick = el("button", { type: "button", className: "skill-file-pick", ariaHaspopup: "true", ariaExpanded: "false" });
  const menuHolder = el("div", { className: "file-menu-holder" });
  const showFile = (file) => {
    body.classList.toggle("on-file", Boolean(file));
    body.replaceChildren(file ? filePreview(skill, file, model) : skillOverview(skill, model, lists));
    tree.replaceChildren(fileTree(skill, file ?? "", 1, showFile, true));
    tree.closest(".tree-tr")?.previousElementSibling?.classList.toggle("on-file", Boolean(file));
    const fromMenu = menuHolder.contains(document.activeElement);
    menuHolder.replaceChildren(fileMenu(skill, file ?? "", filePick, showFile));
    filePick.ariaLabel = `${file ? `File: ${file}` : "Overview"}. Choose a file`;
    filePick.replaceChildren(icon(file ? "file" : "info"), el("span", {}, file ?? "Overview"), icon("chevron"));
    filePick.ariaExpanded = "false";
    if (fromMenu) filePick.focus();
  };
  showFile(null);
  const del = deleteSkills([skill], refresh, status, hide);
  const edit = el("a", { className: "icon-button", href: skillHref(skill), ariaLabel: `Edit ${skill.name}`, title: "Edit" }, icon("pencil"));
  const remove = el("button", { type: "button", className: "icon-button danger-icon", ariaLabel: `Delete ${skill.name}`, title: "Delete" }, icon("trash"));
  remove.onclick = () => del(remove);
  return {
    tools: [edit, remove],
    body: [status, filePick, menuHolder, body],
    tree,
  };
}

function skillTable(list, show, redraw, label, offTags = () => []) {
  const most = Math.max(1, ...list.map((s) => usesOf(s) ?? 0));
  const head = (key) => {
    const on = skillSort?.key === key;
    const button = el("button", { type: "button", className: "sort" }, SORTS[key].label, icon(on ? (skillSort.dir > 0 ? "sortUp" : "sortDown") : "sortBoth"));
    button.title = `Sort by ${SORTS[key].label.toLowerCase()}`;
    button.onclick = () => {
      skillSort = on ? { key, dir: -skillSort.dir } : { key, dir: SORTS[key].first };
      redraw();
    };
    return el("th", { scope: "col", className: `col-${key}`, ariaSort: on ? (skillSort.dir > 0 ? "ascending" : "descending") : null }, button);
  };
  const all = el("input", { type: "checkbox", ariaLabel: `Pick all ${label}` });
  all.checked = list.length > 0 && list.every((s) => picked.has(skillKey(s)));
  all.onchange = () => {
    list.forEach((s) => (all.checked ? picked.add(skillKey(s)) : picked.delete(skillKey(s))));
    redraw();
  };
  return el("table", { className: "skill-table" },
    el("caption", { className: "visually-hidden" }, label),
    el("thead", {}, el("tr", {}, el("th", { scope: "col", className: "col-pick" }, el("label", { className: "pick-hit" }, all)), head("name"), head("load"), head("uses"))),
    el("tbody", {}, ...list.map((skill) => {
      const key = skillKey(skill);
      const box = el("input", { type: "checkbox", checked: picked.has(key), ariaLabel: `Pick ${skill.name}` });
      box.onchange = () => {
        if (box.checked) picked.add(key);
        else picked.delete(key);
        redraw();
      };
      const open = el("button", { type: "button", className: "skill-open", ariaExpanded: String(panelKey === key), ariaControls: "skill-detail" }, icon("chevron"), skill.name);
      open.dataset.focusKey = `skill:${key}`;
      open.onclick = () => show(skill);
      const row = el("tr", { className: panelKey === key ? "open" : "" },
        el("td", { className: "col-pick" }, el("label", { className: "pick-hit" }, box)),
        el("td", { className: "col-name" }, open, ...offTags(skill), el("span", { className: "skill-about" }, firstSentence(skill.description))),
        el("td", { className: "col-load" }, LOAD_TEXT[skillLoad(skill)] ?? skillLoad(skill)),
        el("td", { className: "col-uses" }, el("span", { className: "use-bar", ariaHidden: "true", style: `--share: ${((usesOf(skill) ?? 0) / most) * 100}%` }), usesText(skill)));
      row.dataset.key = key;
      row.onclick = (event) => {
        if (!event.target.closest("input, button, a, label")) open.click();
      };
      return panelKey === key && panelTree ? [row, treeRow()] : row;
    }).flat()));
}

export function skillsArea(model, refresh) {
  const skills = allSkills(model);
  const lists = offLists(model);
  const known = new Set(skills.map(skillKey));
  [...picked].forEach((key) => known.has(key) || picked.delete(key));
  const search = el("input", { type: "search", value: skillQuery, placeholder: "Find by name or description", ariaLabel: "Find a skill", className: "search", spellcheck: false });
  const holder = el("div", { className: "skill-list" });
  const offTags = (skill) => [
    ...(skillChanges.added.has(skillKey(skill)) ? [badge("new", "on")] : skillChanges.changed.has(skillKey(skill)) ? [badge("changed", "on")] : []),
    ...offBadges(skill, lists)];
  const checked = checkBefore && changeSummary(checkBefore, skillPrints(model));
  if (checked) {
    skillChanges = checked;
    checkBefore = null;
  }
  const add = el("button", { type: "button", className: "skill-add", title: "Add a skill" }, icon("plus"), "Add");
  add.onclick = () => addSkillModal(model, refresh, add);
  const check = el("button", { type: "button", className: "icon-button skill-check", ariaLabel: "Check for skill changes", title: "Check for skill changes" }, icon("sync"));
  check.onclick = async () => {
    check.classList.add("busy");
    check.disabled = true;
    checkBefore = skillPrints(model);
    await readUsageAgain().then((data) => {
      usageCounts = countsOf(data);
    }, () => {});
    try {
      await refresh();
    } catch (error) {
      checkBefore = null;
      check.classList.remove("busy");
      check.disabled = false;
      say(status, `Cannot read the skills again: ${error.message}`, "warn");
    }
  };
  const offOther = [...new Set(Object.values(lists).flat())]
    .filter((name) => !skills.some((s) => s.name === name))
    .map((name) => [name, lists.skills.includes(name) ? "" : `off in ${OFF_TABLES.filter(([t]) => lists[t].includes(name)).map(([t]) => t[0].toUpperCase() + t.slice(1).split(".")[0]).join(", ")}`]);
  const count = el("p", { className: "visually-hidden", role: "status" });
  const status = message();
  const detail = el("section", { id: "skill-detail", className: "skill-detail", hidden: true, ariaLabelledby: "skill-detail-title" });
  const split = el("div", { className: "skill-split" }, el("div", { className: "skill-list-col" }, count, holder), detail);
  const hide = () => {
    const key = panelKey;
    panelKey = null;
    panelTree = null;
    holder.querySelectorAll(".tree-tr").forEach((tr) => tr.remove());
    holder.querySelectorAll("tr.on-file").forEach((tr) => tr.classList.remove("on-file"));
    detail.hidden = true;
    split.classList.remove("open");
    holder.querySelectorAll("tr.open").forEach((tr) => tr.classList.remove("open"));
    holder.querySelectorAll(".skill-open").forEach((b) => b.setAttribute("aria-expanded", "false"));
    const back = key && holder.querySelector(`[data-focus-key="${CSS.escape(`skill:${key}`)}"]`);
    (back ?? search).focus();
  };
  const show = (skill, focus = true) => {
    panelKey = skillKey(skill);
    const title = el("h2", { id: "skill-detail-title", tabIndex: -1 }, el("span", { className: "skill-crumb", ariaHidden: "true" }, "/ "), skill.name);
    const back = el("button", { type: "button", className: "skill-back", title: "Back to Skills" }, icon("chevronLeft"), el("span", {}, "Skills"));
    const close = el("button", { type: "button", className: "icon-button skill-close", ariaLabel: `Close ${skill.name}`, title: "Close (Esc)" }, icon("close"));
    back.onclick = hide;
    close.onclick = hide;
    const panel = skillPanel(skill, model, refresh, hide);
    detail.replaceChildren(el("div", { className: "skill-detail-head" }, el("div", { className: "skill-title" }, back, title), el("div", { className: "skill-tools" }, ...panel.tools, close)), ...panel.body.filter(Boolean));
    panelTree = panel.tree;
    holder.querySelectorAll(".tree-tr").forEach((tr) => tr.remove());
    holder.querySelectorAll("tr.on-file").forEach((tr) => tr.classList.remove("on-file"));
    if (panelTree) holder.querySelector(`tr[data-key="${CSS.escape(panelKey)}"]`)?.after(treeRow());
    detail.onkeydown = (event) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        hide();
      }
    };
    detail.hidden = false;
    split.classList.add("open");
    holder.querySelectorAll("tr[data-key]").forEach((tr) => {
      tr.classList.toggle("open", tr.dataset.key === panelKey);
      tr.querySelector(".skill-open")?.setAttribute("aria-expanded", String(tr.dataset.key === panelKey));
    });
    detail.scrollTop = 0;
    if (focus) title.focus({ preventScroll: true });
  };
  const fill = () => {
    const q = skillQuery.trim();
    const found = findAll(skills, q, (s) => ({ name: s.name, text: `${s.ownerName} ${s.description}` }));
    const sorted = q && !skillSort ? found : sortSkills(found);
    const chosen = skills.filter((s) => picked.has(skillKey(s)));
    const del = deleteSkills(chosen, refresh, status);
    const delButton = el("button", { type: "button", className: "danger" }, "Delete");
    delButton.onclick = () => del(delButton);
    const clear = el("button", { type: "button", className: "link-button" }, "Clear");
    clear.onclick = () => {
      picked.clear();
      fill();
    };
    const sources = el("button", { type: "button", className: "link-button", ariaHaspopup: "dialog", title: "See the plugins" }, `${plural(offOther.length, "skill")} from other plugins ${offOther.length === 1 ? "is" : "are"} off.`, icon("chevron"));
    sources.onclick = () => showSources(offOther.map(([name]) => name), sources);
    const external = el("p", { className: "meta skill-external" },
      q ? `${found.length} of ${plural(skills.length, "skill")} shown.` : `${plural(skills.length, "skill")} in the stack.`,
      offOther.length ? " " : null,
      offOther.length ? sources : null);
    keepFocus(holder, () => holder.replaceChildren(...[
      chosen.length ? el("div", { className: "bulk-bar", role: "region", ariaLabel: "Picked skills" },
        el("span", {}, `${plural(chosen.length, "skill")} picked`), delButton, clear) : null,
      status,
      sorted.length ? skillTable(sorted, show, fill, "Skills", offTags) : el("p", { className: "muted" }, q ? "No skill matches." : "No skills yet."),
      external].filter(Boolean)));
    count.textContent = q ? `${found.length} of ${skills.length} skills shown.` : count.textContent && `All ${skills.length} skills shown.`;
  };
  search.oninput = () => {
    skillQuery = search.value;
    fill();
  };
  panelKey = null;
  fill();
  if (checked?.quiet) announce(checked.text);
  else if (checked) say(status, checked.text);
  readCounts(() => holder.isConnected && fill());
  const reopen = reopenKey && skills.find((s) => skillKey(s) === reopenKey);
  reopenKey = null;
  if (reopen) show(reopen);
  return [
    el("div", { className: "skill-head" },
      el("h1", {}, "Skills"),
      el("div", { className: "button-row" }, search, check, add)),
    split,
  ];
}

const ADD_WAYS = [
  ["git", "Command"],
  ["files", "Folder"],
  ["text", "Write"],
];
const SKILL_TEMPLATE = "---\nname: my-skill\ndescription: What it does, and when to use it.\n---\n\n# my-skill\n\nWrite the steps of the skill here.\n";

const MAX_SKILL_FILES = 200;
const SKIPPED_FOLDERS = new Set(["node_modules"]);

async function readFolder(dir, prefix = "", out = []) {
  for await (const [name, handle] of dir.entries()) {
    if (out.length > MAX_SKILL_FILES) break;
    if (name.startsWith(".") || SKIPPED_FOLDERS.has(name)) continue;
    if (handle.kind === "directory") await readFolder(handle, `${prefix}${name}/`, out);
    else out.push({ file: await handle.getFile(), path: `${prefix}${name}` });
  }
  return out;
}

const asBase64 = (file) => new Promise((resolve, reject) => {
  const reader = new FileReader();
  reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
  reader.onerror = () => reject(reader.error);
  reader.readAsDataURL(file);
});

function addSkillModal(model, refresh, opener) {
  let way = "git";
  let chosen = [];
  const source = el("input", { type: "text", placeholder: "npx skills add owner/repo --skill name", autocomplete: "off", spellcheck: false, ariaLabel: "Command, owner/repo, or GitHub link" });
  const pick = el("select", { ariaLabel: "Skill in the repo", hidden: true });
  const folderInput = el("input", { type: "file", multiple: true, hidden: true });
  folderInput.webkitdirectory = true;
  const folderButton = el("button", { type: "button" }, icon("folder"), "Choose a skill folder");
  const picked = el("p", { className: "meta", role: "status" }, "Choose the folder that holds SKILL.md.");
  const text = el("textarea", { rows: 10, spellcheck: false, ariaLabel: "Text of SKILL.md" });
  text.value = SKILL_TEMPLATE;
  const status = message();
  const panels = {
    git: el("div", { className: "add-panel" }, source, pick, el("p", { className: "meta" }, "whystack reads the repo with git. It does not run npx.")),
    files: el("div", { className: "add-panel" }, el("div", { className: "button-row" }, folderButton), folderInput, picked),
    text: el("div", { className: "add-panel" }, text, el("p", { className: "meta" }, "Only SKILL.md. Add more files later in the file tree.")),
  };
  const take = (files, folder) => {
    chosen = files;
    if (chosen.length > MAX_SKILL_FILES) say(picked, `${folder} has more than ${MAX_SKILL_FILES} files. Choose the skill folder itself.`, "warn");
    else if (!chosen.length) say(picked, `${folder} has no files.`, "warn");
    else if (!chosen.some((c) => c.path === "SKILL.md")) say(picked, `${folder}: ${plural(chosen.length, "file")}, but no SKILL.md at the top.`, "warn");
    else say(picked, `${folder}: ${plural(chosen.length, "file")} chosen.`);
  };
  folderButton.onclick = async () => {
    if (!window.showDirectoryPicker) return folderInput.click();
    let dir;
    try {
      dir = await window.showDirectoryPicker({ id: "add-skill" });
    } catch {
      return;
    }
    say(picked, `Reading ${dir.name}.`);
    take(await readFolder(dir), dir.name);
  };
  folderInput.onchange = () => {
    const files = [...folderInput.files];
    const folder = files[0]?.webkitRelativePath.split("/")[0] ?? "The folder";
    take(files
      .map((file) => ({ file, path: file.webkitRelativePath.split("/").slice(1).join("/") }))
      .filter(({ path }) => path && !path.split("/").some((part) => part.startsWith(".") || SKIPPED_FOLDERS.has(part))), folder);
  };
  const tabs = el("div", { className: "add-ways", role: "radiogroup", ariaLabel: "How to add the skill" }, ...ADD_WAYS.map(([id, label]) => {
    const input = el("input", { type: "radio", name: "add-way", value: id, checked: id === way });
    input.onchange = () => {
      way = id;
      Object.entries(panels).forEach(([key, panel]) => (panel.hidden = key !== id));
      say(status, "");
    };
    return el("label", {}, input, label);
  }));
  Object.entries(panels).forEach(([key, panel]) => (panel.hidden = key !== way));
  const where = el("select", {},
    ...model.roles.map((role) => el("option", { value: `roles/${role.name}` }, role.name === "core" ? "core, every mode" : role.name)),
    el("option", { value: SHELF }, `No mode, only ${SHELF}/`));
  const cancel = el("button", { type: "button" }, "Cancel");
  const submit = el("button", { type: "submit", className: "primary" }, "Add skill");
  const dialog = el("dialog", { className: "app-modal ask-modal add-modal", ariaLabelledby: "add-title" },
    el("form", { method: "dialog", noValidate: true },
      el("h2", { id: "add-title" }, "Add a skill"),
      model.shelf
        ? el("label", { className: "add-where" }, el("span", { className: "muted" }, "List it in"), where)
        : el("p", { className: "meta add-where" }, "It goes to roles/core."),
      tabs, ...Object.values(panels), status,
      el("div", { className: "button-row add-foot" }, cancel, submit)));
  const form = dialog.querySelector("form");
  cancel.onclick = () => dialog.close();
  form.onsubmit = async (event) => {
    event.preventDefault();
    let body = { owner: model.shelf ? where.value : "roles/core", way };
    if (way === "git") {
      if (!source.value.trim()) return say(status, "Paste a command, owner/repo, or a GitHub link.", "warn");
      body = { ...body, source: source.value.trim(), skill: pick.hidden ? "" : pick.value };
    } else if (way === "files") {
      if (chosen.length > MAX_SKILL_FILES || !chosen.some((c) => c.path === "SKILL.md")) return say(status, "Choose a skill folder with SKILL.md at the top.", "warn");
      body.files = await Promise.all(chosen.map(async ({ file, path }) => ({ path, data: await asBase64(file) })));
    } else {
      body.text = text.value;
    }
    submit.disabled = true;
    say(status, way === "git" ? "Reading the repo." : "Adding the skill.");
    try {
      const result = await postJson("api/stack/skill/add", body);
      if (result.choices) {
        pick.replaceChildren(...result.choices.map((name) => el("option", { value: name }, name)));
        pick.hidden = false;
        say(status, `The repo has ${plural(result.choices.length, "skill")}. Pick one, then add it.`);
        pick.focus();
        return;
      }
      dialog.close();
      await refresh(`Added the skill ${result.name}.`);
      location.hash = skillHref(result);
    } catch (error) {
      say(status, error.message, "warn");
    } finally {
      submit.disabled = false;
    }
  };
  dialog.addEventListener("close", () => {
    dialog.remove();
    opener?.focus();
  });
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  document.body.append(dialog);
  dialog.showModal();
  source.focus();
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

const frontDescription = (text) => /^---\r?\n[\s\S]*?^description:\s*(.*)$/m.exec(text ?? "")?.[1]?.trim().replace(/^["']|["']$/g, "") ?? "";

function skillPreview(skill, file, text, model) {
  if (!/\.md$/i.test(file)) return [el("pre", { className: "md-file" }, text)];
  if (file !== "SKILL.md") return [el("div", { className: "md" }, ...markdown(text))];
  return [
    el("p", { className: "skill-panel-about" }, frontDescription(text) || "No description."),
    skillFacts(skill, model, text),
    el("div", { className: "md" }, ...markdown(withoutFrontmatter(text))),
  ];
}

function guardLeave(area, path, refresh) {
  const leave = async (event) => {
    if (!area.isConnected) {
      document.removeEventListener("click", leave, true);
      return;
    }
    const link = event.target.closest("a[href^='#']");
    if (!link || area.value === area.saved || link.getAttribute("href") === location.hash) return;
    event.preventDefault();
    event.stopPropagation();
    const choice = await askModal(`Save changes to ${path.split("/").at(-1)}?`, [el("p", {}, "This file has changes that are not saved.")],
      [{ label: "Cancel", value: null }, { label: "Discard", value: "discard" }, { label: "Save", value: "save", tone: "primary" }]);
    if (!choice) return;
    if (choice === "save") {
      try {
        const sent = toDisk(area);
        await postJson("api/stack/write", { path, text: sent });
        savedAs(area, sent);
        await refresh(`Saved ${path}.`);
      } catch (error) {
        say(area.parentElement.querySelector("[role=status]"), error.message, "warn");
        return;
      }
    }
    dropDraft(path);
    area.value = area.saved;
    location.hash = link.getAttribute("href");
  };
  document.addEventListener("click", leave, true);
}

function fileMenu(skill, current, opener, pick = null) {
  const overview = pick ? el("button", { type: "button", className: `tree-row tree-file${current ? "" : " active"}`, ariaCurrent: current ? null : "true", style: "--depth: 0" }, icon("info"), "Overview") : null;
  if (overview) overview.onclick = () => pick(null);
  const menu = el("nav", { className: "file-menu", popover: "auto", ariaLabel: `Files in ${skill.name}` },
    overview,
    fileTree(skill, current, 0, pick, true));
  const place = () => {
    const box = opener.getBoundingClientRect();
    const row = (opener.parentElement || opener).getBoundingClientRect();
    const top = Math.round(box.bottom + 4);
    menu.style.setProperty("top", `${top}px`);
    menu.style.setProperty("left", `${Math.round(row.left)}px`);
    menu.style.setProperty("width", `${Math.round(row.width)}px`);
    menu.style.setProperty("max-height", `calc(100dvh - ${top + 12}px)`);
  };
  menu.addEventListener("beforetoggle", (event) => event.newState === "open" && place());
  menu.addEventListener("toggle", (event) => {
    opener.ariaExpanded = String(event.newState === "open");
    if (event.newState === "open") menu.querySelector(".active")?.focus();
  });
  menu.addEventListener("click", (event) => event.target.closest("a, .tree-file") && menu.hidePopover());
  menu.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    event.preventDefault();
    menu.hidePopover();
    opener.focus();
  });
  opener.popoverTargetElement = menu;
  return menu;
}

function fileRow(skill, file, current, depth, pick, label = file) {
  const attrs = { className: `tree-row tree-file${file === current ? " active" : ""}`, ariaCurrent: file === current ? (pick ? "true" : "page") : null, style: `--depth: ${depth}` };
  if (!pick) return el("a", { ...attrs, href: file === "SKILL.md" ? skillHref(skill) : `${skillHref(skill)}/${file}` }, icon("file"), label);
  const row = el("button", { ...attrs, type: "button" }, icon("file"), label);
  row.onclick = () => pick(file);
  return row;
}

function fileTree(skill, current, top = 1, pick = null, withSkill = false) {
  const root = { dirs: new Map(), files: [] };
  for (const file of skill.files.filter((f) => withSkill || f !== "SKILL.md")) {
    const parts = file.split("/");
    let node = root;
    for (const dir of parts.slice(0, -1)) {
      if (!node.dirs.has(dir)) node.dirs.set(dir, { dirs: new Map(), files: [] });
      node = node.dirs.get(dir);
    }
    node.files.push(file);
  }
  const draw = (node, prefix, depth) => el("ul", { className: "tree", role: "group" },
    ...[...node.dirs].sort(([a], [b]) => a.localeCompare(b)).map(([dir, child]) => {
      const key = `${skill.folder}${prefix}${dir}`;
      const open = openFolders.has(key) || current.startsWith(`${prefix}${dir}/`);
      const kids = draw(child, `${prefix}${dir}/`, depth + 1);
      const row = el("button", { type: "button", className: `tree-row tree-folder${open ? " open" : ""}`, ariaExpanded: String(open), style: `--depth: ${depth}` }, icon("chevron"), dir);
      kids.hidden = !open;
      row.onclick = () => {
        const now = kids.hidden;
        kids.hidden = !now;
        row.classList.toggle("open", now);
        row.ariaExpanded = String(now);
        if (now) openFolders.add(key);
        else openFolders.delete(key);
      };
      return el("li", {}, row, kids);
    }),
    ...node.files.sort((a, b) => a.localeCompare(b)).map((file) => el("li", {}, fileRow(skill, file, current, depth, pick, file.split("/").pop()))));
  return draw(root, "", top);
}

export function skillPage(owner, name, file, model, refresh) {
  const skills = allSkills(model).sort((a, b) => a.name.localeCompare(b.name));
  const skill = skills.find((s) => s.owner === owner && s.name === name);
  if (!skill) return [el("h1", {}, name), el("p", {}, "No such skill."), el("a", { href: "#/skills" }, "Back to Skills")];
  const current = file && skill.files.includes(file) ? file : "SKILL.md";
  const path = `${skill.folder}${current}`;
  const text = model.text.get(path);
  const status = message();
  const names = el("nav", { className: "skill-names", ariaLabel: "Skills" }, ...skills.map((s) => s === skill
    ? el("div", { className: "tree-skill" },
      el("a", { href: skillHref(s), className: `tree-row open${current === "SKILL.md" ? " active" : ""}`, ariaCurrent: current === "SKILL.md" ? "page" : null }, icon("chevron"), s.name),
      fileTree(skill, current))
    : el("a", { href: skillHref(s), className: "tree-row" }, icon("chevron"), s.name)));
  const filePick = el("button", { type: "button", className: "skill-file-pick", ariaHaspopup: "true", ariaExpanded: "false", ariaLabel: `File: ${current}. Choose another file` }, icon("file"), el("span", {}, current), icon("chevron"));
  const fileList = fileMenu(skill, current, filePick);
  const box = el("div", { className: "skill-edit-body" });
  const tools = [];
  if (text === undefined || text === null) box.append(el("p", { className: "muted" }, "The page cannot show this file. It is binary or too large."));
  else {
    const edit = editor(path, text, refresh, `${skill.name}/${current}`, () => {
      reopenKey = skillKey(skill);
      location.hash = "#/skills";
    });
    const area = edit.querySelector("textarea");
    guardLeave(area, path, refresh);
    const view = el("div", { className: "skill-edit-preview", hidden: true });
    const preview = el("button", { type: "button", className: "icon-button", ariaPressed: "false" });
    const draw = () => view.replaceChildren(...skillPreview(skill, current, area.value, model));
    const mark = (on) => {
      preview.ariaPressed = String(on);
      preview.ariaLabel = on ? "Stop preview" : "Preview";
      preview.title = on ? "Stop preview and edit again" : "Preview: see the skill as it will look";
      preview.replaceChildren(icon(on ? "eyeOff" : "eye"));
    };
    mark(false);
    preview.onclick = () => {
      const on = preview.ariaPressed !== "true";
      mark(on);
      if (on) draw();
      view.hidden = !on;
      area.hidden = on;
    };
    edit.querySelector(".editor-head")?.prepend(filePick);
    readCounts(() => view.isConnected && !view.hidden && draw());
    if (current === "SKILL.md") tools.push(preview);
    box.append(edit, view);
  }
  const remove = el("button", { type: "button", className: "icon-button danger-icon", ariaLabel: `Delete ${skill.name}`, title: "Delete" }, icon("trash"));
  const del = deleteSkills([skill], refresh, status, () => (location.hash = "#/skills"));
  remove.onclick = () => del(remove);
  requestAnimationFrame(() => {
    const active = names.querySelector(".active");
    if (active) names.parentElement.scrollTop = active.offsetTop - names.parentElement.clientHeight / 2;
  });
  return [
    el("div", { className: "skill-split open skill-edit" },
      el("div", { className: "skill-list-col" }, names),
      el("section", { className: "skill-edit-main", ariaLabelledby: "skill-edit-title" },
        el("div", { className: "skill-detail-head" }, el("div", { className: "skill-title" }, el("a", { href: "#/skills", className: "skill-back", title: "Back to Skills" }, icon("chevronLeft"), el("span", {}, "Skills")), el("h1", { id: "skill-edit-title" }, el("span", { className: "skill-crumb", ariaHidden: "true" }, "/ "), skill.name, current === "SKILL.md" ? null : el("span", { className: "skill-file" }, ` / ${current}`))), el("div", { className: "skill-tools" }, ...tools, current === "SKILL.md" ? remove : null)),
        status, filePick.parentElement ? null : filePick, box)),
    fileList,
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
