import { el, icon, postJson } from "./dom.js";
import { message, say, askModal } from "./edit.js";
import { subRolesOf, shelfServers } from "./modes.js";
import { addServers } from "./serveradd.js";
import { firstSentence, plural } from "./wizardparts.js";
import { registryChoices, copyEntry } from "./registries.js";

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

function lockTip(name, reason) {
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

function addMenu(label, options, onPick, create = null, more = null) {
  const opener = el("button", { type: "button", className: "quiet", ariaLabel: label, title: label, ariaExpanded: "false" }, icon("plus"), "Add");
  const search = el("input", { type: "search", className: "search", placeholder: "Search", ariaLabel: `Search. ${label}`, autocomplete: "off", spellcheck: false });
  const list = el("div", { className: "add-list" });
  const top = create ? el(create.href ? "a" : "button", { className: "role-menu-item add-item add-create", ...(create.href ? { href: create.href } : { type: "button", ariaHasPopup: "dialog" }), onclick: () => {
    menu.hidePopover();
    create.onclick?.();
  } }, el("span", { className: "add-name" }, icon("plus"), create.label)) : null;
  const menu = el("div", { className: "role-menu add-menu", popover: "auto", role: "dialog", ariaLabel: label }, ...[search, top, list].filter(Boolean));
  let outside = [];
  let note = "";
  const draw = () => {
    const q = search.value.trim().toLowerCase();
    const known = [...options, ...outside];
    const hits = known.filter((o) => !q || [o.name, o.about, o.registry ?? "", o.from ?? ""].join(" ").toLowerCase().includes(q));
    const tag = (o) => el("span", { className: "add-from" }, o.from ? `${o.registry} registry, in the plugin ${o.from}` : `${o.registry} registry`);
    list.replaceChildren(...(hits.length
      ? hits.map((o) => el("button", { type: "button", className: "role-menu-item add-item", onclick: () => {
        menu.hidePopover();
        onPick(o.name, o);
      } }, el("span", { className: "add-name" }, o.name), o.registry ? tag(o) : null, o.about ? el("span", { className: "add-about" }, o.about) : null))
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
    const box = opener.getBoundingClientRect();
    const below = window.innerHeight - box.bottom > 320;
    menu.style.setProperty("top", below ? `${Math.round(box.bottom + 4)}px` : "auto");
    menu.style.setProperty("bottom", below ? "auto" : `${Math.round(window.innerHeight - box.top + 4)}px`);
    menu.style.setProperty("left", `${Math.round(Math.max(8, Math.min(box.left, window.innerWidth - 288)))}px`);
  });
  menu.addEventListener("toggle", (event) => {
    opener.ariaExpanded = String(event.newState === "open");
    if (event.newState === "open") search.focus();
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
      await work();
      title.focus({ preventScroll: true });
      await refresh(typeof done === "function" ? done() : done);
    } catch (error) {
      if (error.saved) {
        title.focus({ preventScroll: true });
        await refresh(`Saved, but whystack refresh failed: ${error.message}`);
        return;
      }
      for (const b of buttons) b.disabled = false;
      box.ariaBusy = "false";
      say(status, error.message, "warn");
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
    if (!entry?.registry || entry.marketplace || entry.copied) return;
    await copyEntry(entry);
    entry.copied = true;
  };
  const setList = async (key, names, done, entry = null) => {
    const apply = change(key, names);
    const picked = await alsoFor(key, apply, done);
    if (!picked) return;
    run(saving, async () => {
      await bring(entry);
      await postJson("api/stack/role/list", { role: mode.role.name, mode: mode.name, key, names, also: also(picked, key, "names", apply) });
      await copySkills(picked);
    }, applied(done));
  };
  const addPicked = async (picked, entry = null) => {
    const names = picked.map((s) => s.name);
    const done = `Added ${picked.length > 3 ? plural(picked.length, "MCP server") : names.join(", ")} to ${mode.name}.`;
    const apply = (list) => withAll(list, names);
    const subsPicked = await alsoFor("mcp", apply, done);
    if (!subsPicked) return;
    let warnings = [];
    run(saving, async () => {
      await bring(entry);
      const result = await postJson("api/stack/role/servers", {
        role: mode.role.name, mode: mode.name,
        names: picked.filter((s) => s.source === "stack").map((s) => s.name),
        servers: picked.filter((s) => s.source !== "stack").map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: s.secrets ?? {} })),
      });
      warnings = result.warnings ?? [];
      const [first, ...rest] = also(subsPicked, "mcp", "names", apply);
      if (first) await postJson("api/stack/role/list", { role: mode.role.name, key: "mcp", ...first, also: rest });
      await copySkills(subsPicked);
    }, () => applied([done, ...warnings].join(" ")));
  };
  const setTools = async (tools, done, entry = null) => {
    const known = tools.filter((t) => t === entry?.name || model.tools.some((k) => k.name === t));
    const apply = change("tools", known);
    const picked = await alsoFor("tools", apply, done);
    if (!picked) return;
    run("Saving, then running whystack deps.", async () => {
      await bring(entry);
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
  const newPlugin = (e) => !mode.plugins.includes(`${e.from ?? e.name}@${e.registry}`);
  const item = (name, about, href, pick = false, source = mode.name) => el("div", { className: "row role-item", role: "listitem" },
    pick === true ? el("label", { className: "role-pick-hit" }, el("input", { type: "checkbox", className: "role-pick", value: name, ariaLabel: `Select ${name}` }))
      : pick ? lockTip(name, pick) : null,
    href
      ? el("a", { className: "role-item-main", href }, el("span", { className: "role-item-name" }, name), about ? el("span", { className: "role-item-about" }, about) : null)
      : el("span", { className: "role-item-main" }, el("span", { className: "role-item-name" }, name), about ? el("span", { className: "role-item-about" }, about) : null),
    el("span", { className: "role-item-source" }, el("span", { className: "visually-hidden" }, "Source: "), source),
    href ? el("span", { className: "role-item-go" }, icon("chevron")) : null);
  const list = (items, empty) => (items.length
    ? el("div", { className: "rows role-items" },
      el("div", { className: "role-cols" }, el("span", { ariaHidden: "true" }, "Name"), el("span", { ariaHidden: "true" }, "Source")),
      el("div", { className: "role-rows", role: "list" }, ...items))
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
  const skillItem = (name, pick, source) => item(name, about(skillOf(name)?.description), model.shelf ? `#/skills/${name}` : null, model.shelf && pick, source);
  const toolItem = (name, pick, source) => item(name, about(toolOf(name)?.description), `#/plugins/${encodeURIComponent(name)}`, pick, source);
  const serverItems = (tools) => tools.flatMap((t) => (toolOf(t)?.mcpServers ?? []).map((server) => item(server, "", `#/plugins/${encodeURIComponent(t)}`,
    `This is part of the ${t} plugin`, `${t} plugin`)));

  return {
    tools: () => {
      const rows = list([
        ...mode.tools.map((name) => toolItem(name, true)),
        ...mode.plugins.map((name) => item(name, "Outside plugin", null, "This is not managed by the stack")),
      ], "This mode turns on no plugin of its own.");
      const pick = picker(rows, "plugin", (names) => setTools(mode.tools.filter((t) => !names.includes(t)), removed(names, "plugin")));
      return fill(
        head([
          pick.button,
          ...addMenu(`Add a plugin to ${mode.name}`, model.tools.filter((t) => !mode.tools.includes(t.name)).map((t) => ({ name: t.name, about: about(t.description) })),
            addPlugin, { label: "Create a new plugin", href: "#/plugins/new" }, async () => (await registryChoices("plugin")).filter(newPlugin)),
        ]),
        rows);
    },
    mcp: () => {
      const registry = shelfServers(model).filter((name) => !mode.mcp.includes(name));
      const rows = list([
        ...mode.mcp.map((name) => item(name, "In mcp-registry/", null, true)),
        ...serverItems(mode.tools),
      ], "This mode has no MCP server of its own. A plugin can bring one.");
      const pick = picker(rows, "MCP server", (names) => setList("mcp", mode.mcp.filter((n) => !names.includes(n)), removed(names, "MCP server")));
      const brought = new Set(mode.tools.flatMap((t) => toolOf(t)?.mcpServers ?? []));
      const serverAbout = (name) => {
        try {
          return about(JSON.parse(model.text.get(`mcp-registry/${name}.json`) ?? "{}").description ?? "");
        } catch {
          return "";
        }
      };
      const create = () => addServers({ name: mode.name, inputs: true, onAdd: addPicked, stack: registry, taken: (n) => shelfServers(model).includes(n) || brought.has(n) });
      return fill(
        head([
          pick.button,
          ...addMenu(`Add an MCP server to ${mode.name}`, registry.map((name) => ({ name, about: serverAbout(name) })),
            (name, entry) => (entry.from ? addPlugin(entry.from, { ...entry, kind: "plugin", name: entry.from }) : addPicked([{ name, source: "stack" }], entry)),
            { label: "Add a new MCP server", onclick: create }, async () => (await registryChoices("mcp")).filter((e) => !e.from || newPlugin(e))),
        ]),
        rows);
    },
    skills: () => {
      const taken = new Set([...mode.skills, ...(base?.skills ?? [])]);
      const rows = list([
        ...mode.skills.map((name) => skillItem(name, name !== mode.name || (mode.parent ? "This is the sub-role skill" : "This is the role skill"))),
        ...(base?.skills ?? []).map((name) => skillItem(name, from("core", "skill"), "core")),
      ], "This mode lists no skill.");
      const newSkill = mode.parent ? null : { label: "Create a new skill", href: `#/skills/new/roles/${mode.role.name}` };
      const pick = model.shelf ? picker(rows, "skill", (names) => setList("skills", mode.skills.filter((n) => !names.includes(n)), removed(names, "skill"))) : {};
      return fill(
        head([
          pick.button,
          ...(model.shelf ? addMenu(`Add a skill to ${mode.name}`, model.shelfSkills.filter((s) => !taken.has(s.name) && !modes.some((m) => m.name === s.name)).map((s) => ({ name: s.name, about: about(s.description) })),
            (name, entry) => setList("skills", [...mode.skills, name], `Added ${name} to ${mode.name}.`, entry), newSkill,
            async () => (await registryChoices("skill")).filter((e) => !modes.some((m) => m.name === e.name))) : [newSkill && el("a", { className: "button quiet", href: newSkill.href }, icon("plus"), newSkill.label)]),
        ]),
        rows);
    },
  };
}
