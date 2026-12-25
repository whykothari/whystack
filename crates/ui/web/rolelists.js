import { badge, el, icon, postJson } from "./dom.js";
import { message, say, askModal } from "./edit.js";
import { subRolesOf } from "./modes.js";
import { addServers } from "./serveradd.js";
import { firstSentence, plural, takenNames } from "./wizardparts.js";
import { registryChoices, copyEntry } from "./registries.js";
import { findAll } from "./search.js";
import { askPluginOff } from "./skillrows.js";

export const without = (list, gone) => list.filter((n) => !gone.includes(n));
export const withAll = (list, more) => [...list, ...more.filter((n) => !list.includes(n))];

async function pickSubRoles(subs, what) {
  if (!subs.length) return [];
  const checks = subs.map((sub) => el("input", { type: "checkbox", checked: true, value: sub.name, ariaLabel: `Also change ${sub.name}` }));
  const go = await askModal("Also change the sub-roles?", [
    el("p", {}, what),
    el("p", { className: "meta" }, "A sub-role inherits nothing from its role. Tick each sub-role that gets the same change."),
    el("ul", { className: "ask-list" }, ...subs.map((sub, i) => el("li", {}, el("label", { className: "ask-pick" }, checks[i], el("span", { className: "ask-name" }, sub.name))))),
  ], [{ label: "Cancel", value: false }, { label: "Save", value: true, tone: "primary" }]);
  return go ? subs.filter((sub, i) => checks[i].checked) : null;
}

let tips = 0;

export function lockTip(name, reason) {
  const tip = el("span", { className: "lock-tip", role: "tooltip", id: `lock-tip-${++tips}`, popover: "manual" }, reason);
  const button = el("button", { type: "button", className: "role-lock", ariaLabel: `${name} is locked` }, icon("lock"));
  button.setAttribute("aria-describedby", tip.id);
  let timer = 0;
  const open = () => tip.matches(":popover-open");
  const show = () => {
    clearTimeout(timer);
    if (!tip.isConnected) return;
    if (!open()) tip.showPopover();
    const box = button.getBoundingClientRect();
    const below = box.bottom + 6 + tip.offsetHeight < window.innerHeight - 8;
    tip.style.setProperty("top", `${Math.round(below ? box.bottom + 6 : box.top - 6 - tip.offsetHeight)}px`);
    tip.style.setProperty("left", `${Math.round(Math.max(8, Math.min(box.left - 4, window.innerWidth - tip.offsetWidth - 8)))}px`);
  };
  const hide = () => {
    clearTimeout(timer);
    timer = setTimeout(() => open() && tip.hidePopover(), 120);
  };
  button.onmouseenter = show;
  button.onfocus = show;
  button.onclick = show;
  button.onmouseleave = hide;
  button.onblur = hide;
  tip.onmouseenter = show;
  tip.onmouseleave = hide;
  button.onkeydown = (event) => {
    if (event.key !== "Escape" || !open()) return;
    event.preventDefault();
    event.stopPropagation();
    tip.hidePopover();
  };
  return el("span", { className: "role-pick-hit" }, button, tip);
}

export function addMenu(label, options, onPick, create = null, more = null, anchor = null) {
  const opener = el("button", { type: "button", className: "quiet", ariaLabel: label, title: label, ariaExpanded: "false" }, icon("plus"), "Add");
  const search = el("input", { type: "search", className: "search", placeholder: "Search", ariaLabel: `Search. ${label}`, autocomplete: "off", spellcheck: false });
  const list = el("div", { className: "add-list" });
  const tops = [create].flat().filter(Boolean).map((c) => el(c.href ? "a" : "button", { className: "role-menu-item add-item add-create", ...(c.href ? { href: c.href } : { type: "button", ariaHasPopup: "dialog" }), onclick: () => {
    menu.hidePopover();
    c.onclick?.();
  } }, el("span", { className: "add-name" }, icon("plus"), c.label)));
  const menu = el("div", { className: "role-menu add-menu", popover: "auto", role: "dialog", ariaLabel: label }, search, ...tops, list);
  let outside = [];
  let note = "";
  let below = true;
  const place = () => {
    const box = (anchor ?? opener).getBoundingClientRect();
    if (box.bottom < 0 || box.top > window.innerHeight) return menu.hidePopover();
    menu.style.setProperty("top", below ? `${Math.round(box.bottom + 4)}px` : "auto");
    menu.style.setProperty("bottom", below ? "auto" : `${Math.round(window.innerHeight - box.top + 4)}px`);
    menu.style.setProperty("left", `${Math.round(Math.max(8, Math.min(box.left, window.innerWidth - 288)))}px`);
  };
  const draw = () => {
    const q = search.value.trim().toLowerCase();
    const known = [...options, ...outside];
    const hits = findAll(known, q, (o) => ({ name: o.name, text: [o.about ?? "", o.registry ?? "", o.from ?? ""].join(" ") }));
    const tag = (o) => el("span", { className: "add-from" }, o.from ? `${o.registry} registry, in the plugin ${o.from}` : `${o.registry} registry`);
    list.replaceChildren(...(hits.length
      ? hits.map((o) => el("button", { type: "button", className: "role-menu-item add-item", onclick: () => {
        menu.hidePopover();
        onPick(o.name, o);
      } }, el("span", { className: "add-name" }, o.name, o.registry ? " " : null, o.registry ? tag(o) : null), o.about ? el("span", { className: "add-about" }, o.about) : null))
      : [el("p", { className: "muted add-none" }, known.length ? "No match." : "Nothing left to add.")]),
      note ? el("p", { className: "muted add-none" }, note) : "");
  };
  search.oninput = draw;
  menu.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    search.value = "";
    draw();
    more?.().then((found) => {
      outside = found;
      note = "";
    }).catch((error) => (note = `Cannot read the registries: ${error.message}`)).then(() => menu.matches(":popover-open") && draw());
    below = window.innerHeight - (anchor ?? opener).getBoundingClientRect().bottom > 320;
    place();
  });
  menu.addEventListener("toggle", (event) => {
    const open = event.newState === "open";
    opener.ariaExpanded = String(open);
    document[open ? "addEventListener" : "removeEventListener"]("scroll", place, true);
    if (open) search.focus();
  });
  menu.addEventListener("keydown", (event) => {
    const items = [search, ...menu.querySelectorAll(".add-item")];
    const at = items.indexOf(document.activeElement);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      menu.hidePopover();
      opener.focus();
    }
  });
  opener.popoverTargetElement = menu;
  return [opener, menu];
}

export function modeLists(model, modes, mode, refresh, title) {
  const core = mode.name === "core";
  const subs = core || mode.parent ? [] : subRolesOf(modes, mode.name);
  const base = core ? null : modes.find((m) => m.name === "core");
  const status = message();
  const box = el("div", { className: "role-lists" }, status);
  const run = async (text, work, done) => {
    const buttons = [...box.querySelectorAll("button:enabled")];
    for (const b of buttons) b.disabled = true;
    box.ariaBusy = "true";
    say(status, text);
    try {
      if (await work() === false) return say(status, "");
      title.focus({ preventScroll: true });
      await refresh(typeof done === "function" ? done() : done);
    } catch (error) {
      if (error.saved) {
        title.focus({ preventScroll: true });
        await refresh(`Saved, but whystack refresh failed: ${error.message}`);
        return;
      }
      say(status, error.message, "warn");
    } finally {
      for (const b of buttons) b.disabled = false;
      box.ariaBusy = "false";
    }
  };
  const saving = core ? "Saving." : "Saving, then running whystack refresh.";
  const applied = (done) => (core ? `${done} Apply with whystack link.` : done);
  const copySkills = async (also = []) => {
    if (core) return;
    const result = await postJson("api/stack/refresh", { modes: [mode.name, ...also.map((sub) => sub.name)] }).catch((error) => ({ ok: false, output: error.message }));
    if (result.ok === false) throw Object.assign(new Error(result.output || "no output"), { saved: true });
  };
  const change = (key, next) => {
    const gone = without(mode[key], next);
    const added = without(next, mode[key]);
    return (list) => withAll(without(list, gone), added);
  };
  const differs = (a, b) => a.length !== b.length || a.some((n, i) => n !== b[i]);
  const alsoFor = async (key, apply, done) => {
    const touched = subs.filter((sub) => differs(apply(sub[key]), sub[key]));
    return pickSubRoles(touched, done);
  };
  const also = (picked, key, field, apply) => picked.map((sub) => ({ mode: sub.name, [field]: apply(sub[key]) }));
  const bring = async (entry) => {
    if (!entry?.registry || entry.copied) return true;
    entry.copied = await copyEntry(entry);
    return entry.copied;
  };
  const setList = async (key, names, done, entry = null) => {
    const apply = change(key, names);
    const picked = await alsoFor(key, apply, done);
    if (!picked) return;
    run(saving, async () => {
      if (!await bring(entry)) return false;
      await postJson("api/stack/role/list", { role: mode.role.name, mode: mode.name, key, names, also: also(picked, key, "names", apply) });
      await copySkills(picked);
    }, applied(done));
  };
  const addNew = async (picked) => {
    const names = picked.map((s) => s.name);
    const done = `Added ${picked.length > 3 ? plural(picked.length, "MCP server") : names.join(", ")} to ${mode.name}.`;
    const apply = (list) => withAll(list, names);
    const subsPicked = await alsoFor("tools", apply, done);
    if (!subsPicked) return;
    let warnings = [];
    run("Making a plugin of each server, then running whystack deps.", async () => {
      const result = await postJson("api/stack/role/servers", {
        role: mode.role.name, mode: mode.name,
        servers: picked.map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: s.secrets ?? {} })),
      });
      warnings = result.warnings ?? [];
      const [first, ...rest] = also(subsPicked, "tools", "tools", apply);
      if (first) await postJson("api/stack/role/tools", { role: mode.role.name, ...first, also: rest });
    }, () => [done, ...warnings].join(" "));
  };
  const setTools = async (tools, done, entry = null) => {
    const known = tools.filter((t) => t === entry?.name || model.tools.some((k) => k.name === t));
    const apply = change("tools", known);
    const picked = await alsoFor("tools", apply, done);
    if (!picked) return;
    return run("Saving, then running whystack deps.", async () => {
      if (!await bring(entry)) return false;
      await postJson("api/stack/role/tools", {
        role: mode.role.name, mode: mode.name, tools: known, also: also(picked, "tools", "tools", apply),
      });
    }, done);
  };
  const addPlugin = (name, entry) => {
    const done = `Added ${name} to ${mode.name}.`;
    if (entry?.marketplace) return setList("plugins", [...mode.plugins, `${name}@${entry.registry}`], done);
    return setTools([...mode.tools, name], done, entry);
  };
  const newPlugin = (e) => e.marketplace ? !mode.plugins.includes(`${e.from ?? e.name}@${e.registry}`) : !mode.tools.includes(e.from ?? e.name);
  const item = (name, about, href, pick = false, source = mode.name) => el("div", { className: "row role-item", role: "listitem" },
    pick === true ? el("label", { className: "role-pick-hit" }, el("input", { type: "checkbox", className: "role-pick", value: name, ariaLabel: `Select ${name}` }))
      : pick ? lockTip(name, pick) : null,
    href
      ? el("a", { className: "role-item-main", href }, el("span", { className: "role-item-name" }, name), about ? el("span", { className: "role-item-about" }, about) : null)
      : el("span", { className: "role-item-main" }, el("span", { className: "role-item-name" }, name), about ? el("span", { className: "role-item-about" }, about) : null),
    el("span", { className: "role-item-source" }, el("span", { className: "visually-hidden" }, "Source: "), source),
    href ? el("span", { className: "role-item-go" }, icon("chevron")) : null);
  const rank = (row) => (row.dataset.self ? 0 : row.querySelector(".role-lock") ? 2 : 1);
  const list = (items, empty) => (items.length
    ? el("div", { className: "rows role-items" },
      el("div", { className: "role-cols" }, el("span", { ariaHidden: "true" }, "Name"), el("span", { ariaHidden: "true" }, "Source")),
      el("div", { className: "role-rows", role: "list" }, ...items.sort((a, b) => rank(a) - rank(b))))
    : el("p", { className: "muted" }, empty));
  const from = (name, noun) => `This ${noun} comes from ${name}`;
  const removed = (names, noun) => `Removed ${names.length > 3 ? plural(names.length, noun) : names.join(", ")} from ${mode.name}.`;
  const picker = (rows, noun, remove) => {
    const checks = [...rows.querySelectorAll("input.role-pick")];
    const picked = () => checks.filter((check) => check.checked).map((check) => check.value);
    const all = el("input", { type: "checkbox", className: "role-pick-all", disabled: !checks.length, ariaLabel: `Select each ${noun} that you can remove` });
    if (rows.querySelector("input.role-pick, .role-lock")) {
      rows.classList.add("picks");
      rows.querySelector(".role-cols").prepend(el("label", { className: "role-pick-hit", title: "Select all" }, all));
    }
    const label = el("span", {}, "Remove");
    const button = el("button", { type: "button", className: "quiet", disabled: true, title: `Remove the selected rows from ${mode.name}` }, icon("trash"), label);
    const sync = () => {
      const names = picked();
      all.checked = names.length > 0 && names.length === checks.length;
      all.indeterminate = names.length > 0 && names.length < checks.length;
      label.textContent = names.length ? `Remove ${names.length}` : "Remove";
      button.disabled = !names.length;
      for (const check of checks) check.closest(".row").classList.toggle("picked", check.checked);
    };
    rows.addEventListener("change", sync);
    all.onchange = () => {
      for (const check of checks) check.checked = all.checked;
      sync();
    };
    button.onclick = () => remove(picked());
    return { button };
  };
  const head = (buttons) => el("div", { className: "role-list-head" }, el("div", { className: "button-row" }, ...buttons.filter(Boolean)));
  const about = (text) => firstSentence(text ?? "");
  const fill = (...nodes) => {
    box.append(...nodes.filter(Boolean));
    return [box];
  };
  const toolOf = (name) => model.tools.find((t) => t.name === name);
  const skillOf = (name) => model.shelfSkills.find((s) => s.name === name);
  const skillItem = (name, pick, source) => {
    const row = item(name, about(skillOf(name)?.description), model.shelf ? `#/skills/${name}` : null, model.shelf && pick, source);
    if (name === mode.name) row.dataset.self = "true";
    return row;
  };
  const serverOnly = (tool) => tool?.mcpServers.length === 1 && !tool.skills.length;
  const toolItem = (name, pick, source) => {
    const row = item(name, about(toolOf(name)?.description), `#/plugins/${encodeURIComponent(name)}`, pick, source);
    if (serverOnly(toolOf(name))) row.querySelector(".role-item-name").append(" ", badge("MCP"));
    return row;
  };

  return {
    tools: () => {
      const rows = list([
        ...mode.tools.map((name) => toolItem(name, true)),
        ...mode.plugins.map((name) => item(name, "Outside plugin", null, "This is not managed by the stack")),
      ], "This mode turns on no plugin or MCP server of its own.");
      const pick = picker(rows, "plugin or MCP server", (names) => setTools(mode.tools.filter((t) => !names.includes(t)), removed(names, "plugin")));
      const names = takenNames(model, modes);
      const create = () => addServers({ name: mode.name, refresh, onAdd: addNew, onPlugin: (name) => addPlugin(name), taken: (n) => names.has(n) });
      const pickEntry = (name, entry) => (entry?.from ? addPlugin(entry.from, { ...entry, kind: "plugin", name: entry.from }) : addPlugin(name, entry));
      const outside = async () => {
        const [plugins, servers] = await Promise.all([registryChoices("plugin"), registryChoices("mcp")]);
        return [...plugins, ...servers].filter(newPlugin);
      };
      return fill(
        head([
          pick.button,
          ...addMenu(`Add a plugin or MCP server to ${mode.name}`,
            model.tools.filter((t) => !mode.tools.includes(t.name)).map((t) => ({ name: t.name, about: about(t.description) })), pickEntry,
            [{ label: "Create a new plugin", href: "#/plugins/new" }, { label: "Add a new MCP server", onclick: create }], outside),
        ]),
        rows);
    },
    skills: () => {
      const taken = new Set([...mode.skills, ...(base?.skills ?? [])]);
      const rows = list([
        ...mode.skills.map((name) => skillItem(name, name !== mode.name || (mode.parent ? "This is the sub-role skill" : "This is the role skill"))),
        ...mode.tools.flatMap((tool) => (toolOf(tool)?.skills ?? []).map((skill) => {
          const row = item(skill.name, about(skill.description), `#/skills/plugins/${tool}/${skill.name}`, true, tool);
          row.querySelector("input.role-pick").value = `${tool}:${skill.name}`;
          return row;
        })),
        ...(base?.skills ?? []).map((name) => skillItem(name, from("core", "skill"), "core")),
      ], "This mode lists no skill.");
      const removeSkills = async (names) => {
        const own = names.filter((name) => mode.skills.includes(name));
        const tools = [...new Set(names.filter((name) => !own.includes(name)).map((name) => name.split(":")[0]))];
        for (const tool of tools) {
          const skills = toolOf(tool).skills;
          const name = names.find((item) => item.startsWith(`${tool}:`)).split(":")[1];
          if (!await askPluginOff({ name, kind: "skill", plugin: tool, place: `from ${mode.name}`, others: skills.length - 1, href: `#/plugins/${encodeURIComponent(tool)}`, verb: "Remove" })) return;
        }
        if (tools.length) await setTools(without(mode.tools, tools), removed(tools, "plugin"));
        if (own.length) setList("skills", without(mode.skills, own), removed(own, "skill"));
      };
      const newSkill = mode.parent ? null : { label: "Create a new skill", href: `#/skills/new/roles/${mode.role.name}` };
      const pick = model.shelf ? picker(rows, "skill", removeSkills) : {};
      return fill(
        head([
          pick.button,
          ...(model.shelf ? addMenu(`Add a skill to ${mode.name}`, model.shelfSkills.filter((s) => !taken.has(s.name) && !modes.some((m) => m.name === s.name)).map((s) => ({ name: s.name, about: about(s.description) })),
            (name, entry) => setList("skills", [...mode.skills, name], `Added ${name} to ${mode.name}.`, entry), newSkill,
            async () => (await registryChoices("skill")).filter((e) => !taken.has(e.name) && !modes.some((m) => m.name === e.name))) : [newSkill && el("a", { className: "button quiet", href: newSkill.href }, icon("plus"), newSkill.label)]),
        ]),
        rows);
    },
  };
}
