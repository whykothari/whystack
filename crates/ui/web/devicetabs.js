import { el, icon, badge, getJson, plural, postJson, toast } from "./dom.js";
import { allHooks } from "./sources.js";
import { withMark } from "./marks.js";
import { findAll } from "./search.js";
import { sortHeads, sortBy } from "./sortcol.js";
import { addPreview } from "./fileframe.js";
import { fileBox } from "./rolefiles.js";
import { askModal, editor } from "./edit.js";
import { addMenu, lockTip } from "./rolelists.js";
import { modesOf } from "./modes.js";
import { ROUGH, tokenText } from "./skillsarea.js";
import { coloredText } from "./highlight.js";
import { at, isOn, withTwins } from "./deviceitems.js";
import { firstSentence } from "./wizardparts.js";

const ACTIVE = ["runs", "not trusted", "runs through Claude", "runs through Cursor"];
const HOOK_SOURCES = { stack: "stack", plugin: "plugin", outside: "computer" };
const hrefOf = (tab, agent) => `#/devices/${tab}${agent ? `/${agent}` : ""}`;

const hooksHere = () => allHooks.get().then((data) => ({
  agents: data.agents.filter((a) => a.supported).map((a) => a.id),
  hooks: data.hooks.filter((h) => h.source !== "project").map((h) => ({
    id: h.id,
    name: h.name,
    about: [...new Set(h.entries.map((e) => e.event))].join(", "),
    source: h.plugin ?? HOOK_SOURCES[h.source] ?? h.source,
    lock: h.source === "outside" ? null : h.plugin ? `This hook comes from the plugin ${h.plugin}` : "This hook is part of the stack",
    agents: Object.fromEntries(Object.entries(h.agents).filter(([, s]) => s === "off" || ACTIVE.includes(s)).map(([id, s]) => [id, s === "off" ? "off" : "on"])),
  })),
}), (error) => {
  allHooks.forget();
  throw error;
});

async function setPlugin(plugin, agents, on) {
  for (const agent of agents) {
    if (plugin.id) await postJson("api/device/plugin", { agent, id: plugin.id, on });
    else for (const what of ["mac", "every"]) await postJson("api/plugins/set", { dir: "~", agent, tool: plugin.name, what, on });
  }
}

function pluginKind({ data, chosen, model }) {
  const usable = data.agents.filter((a) => a.connected && a.plugins !== null && (!chosen || a.id === chosen)).map((a) => a.id);
  const switches = data.agents.filter((a) => a.switchesPlugins).map((a) => a.id);
  const isOnIn = (p) => usable.filter((a) => p.agents[a] === "on");
  const canTurnOff = (p) => isOnIn(p).filter((a) => switches.includes(a));
  const nameOf = (id) => data.agents.find((a) => a.id === id).name;
  const listed = new Set(data.plugins.map((p) => p.name));
  const more = [
    ...data.plugins.filter((p) => !isOn(p, chosen) && usable.some((a) => p.agents[a])),
    ...(model?.tools ?? []).filter((t) => !listed.has(t.name)).map((t) => ({ name: t.name, agents: Object.fromEntries(usable.map((a) => [a, "off"])) })),
  ];
  const aboutOf = (name) => firstSentence(model?.tools.find((t) => t.name === name)?.description ?? "");
  return {
    one: "plugin",
    items: () => data.plugins.filter((p) => isOn(p, chosen)).map((p) => ({ ...p, key: p.id, about: p.inStack ? aboutOf(p.name) : "" })),
    href: (p) => at("plugins", p.id),
    lock: (p) => (canTurnOff(p).length ? null : isOnIn(p).length ? `whystack can’t turn off a plugin in ${isOnIn(p).map(nameOf).join(" and ")}` : "Connect the agent on the Providers page first"),
    warning: (picked) => {
      const kept = [...new Set(picked.flatMap(isOnIn))].filter((a) => !switches.includes(a)).map(nameOf);
      return `It goes off in every project, unless a project turns it on. It stays installed, so you can add it again.${kept.length ? ` whystack can’t turn it off in ${kept.join(" and ")}, so it stays on there.` : ""}`;
    },
    remove: async (picked) => {
      for (const p of picked) await setPlugin(p, canTurnOff(p), false);
    },
    options: usable.length ? more.map((p) => ({ name: p.name, about: aboutOf(p.name) || (p.source ?? ""), plugin: p })) : [],
    add: async (name, option) => setPlugin(option.plugin, usable.filter((a) => option.plugin.agents[a] === "off"), true),
    create: { label: "Create a new plugin", href: "#/plugins/new" },
  };
}

const LINKS = "whystack saves this in the core role, then runs whystack link. That updates the links in your home folder.";

async function saveCore(core, names) {
  await postJson("api/stack/role/list", { role: core.role.name, mode: core.name, key: "skills", names, also: [] });
  const result = await postJson("api/run", { command: "link" });
  if (!result.ok) throw new Error(`Saved, but whystack link failed: ${result.output || "no output"}`);
}

function skillKind({ data, chosen, model }) {
  const core = model?.shelf ? modesOf(model).find((m) => m.name === "core") : null;
  const inCore = (s) => s.inStack && core?.skills.includes(s.name) && s.name !== core.name;
  const here = new Set(data.skills.map((s) => s.name));
  return {
    one: "skill",
    tokens: true,
    items: () => data.skills.filter((s) => !chosen || s.agents[chosen]).map((s) => ({ ...s, key: s.path, about: firstSentence(s.description) })),
    href: (s) => at("skills", s.path),
    lock: (s) => (s.source === "computer" || inCore(s) ? null : s.inStack ? "This skill comes with a role or a plugin" : s.source === "account" ? "This skill comes from your account" : "This skill comes with the agent"),
    warning: (picked) => [
      picked.some(inCore) ? `A skill from the stack stays in the stack. ${LINKS}` : null,
      picked.some((s) => !s.inStack) ? "A skill of your own goes to ~/.whystack/trash for 7 days." : null,
    ].filter(Boolean).join(" "),
    remove: async (picked) => {
      for (const s of picked.filter((item) => !item.inStack)) await postJson("api/device/skill/remove", { path: s.path });
      const gone = picked.filter(inCore).map((s) => s.name);
      if (gone.length) await saveCore(core, core.skills.filter((name) => !gone.includes(name)));
    },
    options: core ? model.shelfSkills.filter((s) => !here.has(s.name) && !modesOf(model).some((m) => m.name === s.name)).map((s) => ({ name: s.name, about: firstSentence(s.description) })) : [],
    add: async (name) => {
      const go = await askModal(`Add ${name}?`, [el("p", {}, `Every agent on this Mac gets it. ${LINKS}`)], [{ label: "Cancel", value: false }, { label: "Add", value: true, tone: "primary" }]);
      if (go) await saveCore(core, [...new Set([...core.skills, name])]);
      return Boolean(go);
    },
    create: { label: "Create a new skill", href: "#/skills/new" },
    changesStack: true,
  };
}

function hookKind({ chosen }) {
  return {
    one: "hook",
    items: () => hooksHere().then((found) => found.hooks.filter((h) => !chosen || h.agents[chosen]).map((h) => ({ ...h, key: h.id }))),
    href: (h) => at("hooks", h.id),
    lock: (h) => h.lock,
    warning: "A backup goes to ~/.whystack/trash.",
    remove: async (picked) => {
      for (const h of picked) {
        const result = await postJson("api/hooks/remove", { id: h.id });
        if (result.failed) throw new Error(result.next);
      }
    },
    newHref: "#/hooks/new",
  };
}

const KINDS = { plugins: pluginKind, skills: skillKind, hooks: hookKind };
const queries = { plugins: "", skills: "", hooks: "" };
const itemSort = { key: "name", dir: 1 };

export function itemsTab({ data, tab, agent, model, refresh, reload }) {
  const names = new Map(data.agents.map((a) => [a.id, a.name]));
  const chosen = names.has(agent) ? agent : null;
  const kind = KINDS[tab]({ data, chosen, model });
  const columns = [
    { key: "name", label: kind.one[0].toUpperCase() + kind.one.slice(1), value: (i) => i.name },
    ...(kind.tokens ? [
      { key: "active", label: "Active", num: true, first: -1, value: (i) => i.active },
      { key: "lazy", label: "Lazy", num: true, first: -1, value: (i) => i.lazy },
    ] : []),
    { key: "source", label: "Source", value: (i) => i.source },
  ];
  const picked = new Set();
  let items = null;
  let shown = [];
  const head = el("div", { className: "role-row role-head" });
  const body = el("div", {});
  const busy = el("span", { className: "muted device-count", role: "status" });
  const search = el("input", { type: "search", className: "search", value: queries[tab], placeholder: `Find a ${kind.one}`, ariaLabel: `Find a ${kind.one}`, spellcheck: false, dataset: { focusKey: `device-${tab}` } });
  const select = el("select", { ariaLabel: "Agent", dataset: { focusKey: "device-agent" } },
    el("option", { value: "" }, "All agents"),
    ...data.agents.map((a) => el("option", { value: a.id, selected: a.id === chosen }, a.name)));
  select.onchange = () => (location.hash = hrefOf(tab, select.value));

  const removeLabel = el("span", {}, "Remove");
  const removeButton = el("button", { type: "button", className: "quiet", disabled: true }, icon("trash"), removeLabel);
  const all = el("input", { type: "checkbox", ariaLabel: `Select each ${kind.one} that you can remove` });
  const tools = el("div", { className: "button-row" }, removeButton);
  const free = () => shown.filter((i) => !kind.lock(i));
  const sync = () => {
    const seen = free().filter((i) => picked.has(i.key)).length;
    all.checked = seen > 0 && seen === free().length;
    all.indeterminate = seen > 0 && seen < free().length;
    all.disabled = !free().length;
    removeLabel.textContent = picked.size ? `Remove ${picked.size}` : "Remove";
    removeButton.disabled = !picked.size;
    for (const node of body.querySelectorAll(".role-row")) node.classList.toggle("picked", picked.has(node.dataset.key));
  };
  const run = async (text, work, done) => {
    const buttons = [...tools.querySelectorAll("button")];
    for (const b of buttons) b.disabled = true;
    busy.textContent = text;
    try {
      if (await work() !== false) toast(done);
    } catch (error) {
      toast(error.message);
    }
    allHooks.forget();
    await reload();
    if (kind.changesStack) await refresh();
  };
  removeButton.onclick = async () => {
    const gone = items.filter((i) => picked.has(i.key));
    const what = gone.length === 1 ? gone[0].name : plural(gone.length, kind.one);
    const where = chosen ? names.get(chosen) : "this Mac";
    const go = await askModal(`Remove ${what} from ${tab === "plugins" ? where : "this Mac"}?`, [
      el("p", {}, typeof kind.warning === "function" ? kind.warning(gone) : kind.warning),
      el("ul", { className: "ask-list" }, ...gone.map((i) => el("li", {}, el("span", { className: "ask-name" }, i.name), el("span", { className: "ask-meta" }, i.source)))),
    ], [{ label: "Cancel", value: false }, { label: "Remove", value: true, tone: "danger" }]);
    if (go) run(`Removing ${what}…`, () => kind.remove(gone), `Removed ${what}.`);
    else removeButton.focus();
  };
  if (kind.newHref) tools.append(el("a", { className: "button quiet", href: kind.newHref }, icon("plus"), "Add"));
  else tools.append(...addMenu(`Add a ${kind.one}`, kind.options, (name, option) => run(`Adding ${name}…`, () => kind.add(name, option), `Added ${name}.`), kind.create));

  const row = (item) => {
    const lock = kind.lock(item);
    const box = el("input", { type: "checkbox", checked: picked.has(item.key), ariaLabel: `Select ${item.name}` });
    box.onchange = () => {
      picked[box.checked ? "add" : "delete"](item.key);
      sync();
    };
    const node = el("div", { className: "role-row", role: "listitem", dataset: { key: item.key } },
      lock ? lockTip(item.name, lock) : el("label", { className: "role-pick-hit" }, box),
      withMark(el("span", { className: "role-name" },
        el("span", { className: "role-line" }, el("a", { className: "role-open", href: kind.href(item) }, el("span", { className: "role-leaf" }, item.name)), item.twin ? el("span", { className: "hook-twin" }, item.twin) : null, isOn(item, chosen) ? null : badge("off", "warning"))), item.name, null, 28),
      ...(kind.tokens ? [item.active, item.lazy].map((n) => el("span", { className: `role-num${n ? "" : " zero"}`, title: ROUGH }, tokenText(n))) : []),
      el("span", { className: "device-source" }, badge(item.source, "type")));
    node.onclick = (event) => {
      if (!event.target.closest("a, button, label")) location.hash = kind.href(item);
    };
    return node;
  };
  const fill = () => {
    head.replaceChildren(el("label", { className: "role-pick-hit", title: "Select all" }, all), ...sortHeads(columns, itemSort, fill));
    const found = findAll(items, queries[tab], (i) => ({ name: i.name, text: `${i.about} ${i.source}` }));
    shown = queries[tab].trim() && !itemSort.picked ? found : sortBy(found, itemSort, columns);
    head.hidden = !shown.length;
    body.replaceChildren(shown.length
      ? el("div", { className: "role-family", role: "list", ariaLabel: tab }, ...shown.map(row))
      : el("p", { className: "muted" }, items.length ? `No ${tab} match.` : chosen ? `whystack finds no ${tab} for ${names.get(chosen)}.` : `No ${tab} on this Mac.`));
    sync();
  };
  all.onchange = () => {
    for (const item of free()) picked[all.checked ? "add" : "delete"](item.key);
    fill();
  };
  search.oninput = () => {
    queries[tab] = search.value;
    if (items) fill();
  };
  const start = (list) => {
    items = withTwins(list, names);
    fill();
  };
  const list = kind.items();
  if (Array.isArray(list)) start(list);
  else {
    body.append(el("p", { className: "muted", role: "status" }, "Reading hooks."));
    list.then(start, (error) => body.replaceChildren(el("p", { className: "warn" }, error.message)));
  }
  return [
    el("div", { className: "plugin-bar device-bar" }, search, select, busy, tools),
    el("div", { className: `role-list device-items${kind.tokens ? " tokens" : ""}` }, head, body),
  ];
}

const STACK_COPY = /^(roles|plugins)\/.*\/skills\//;

export function filesTab(data, agent, model, refresh) {
  const stack = data.stack ? `${data.stack.replace(/^~\//, "")}/` : null;
  const inStack = (rel) => (stack && rel.startsWith(stack) ? rel.slice(stack.length) : null);
  const files = new Map(data.files.map((f) => [f.id.replace(/^~\//, ""), f]));
  const note = (text, tone = "muted") => el("p", { className: `${tone} explorer-note` }, text);
  const plain = (rel, file, read) => [
    el("div", { className: "explorer-path" }, el("span", {}, file.path)),
    read.text === null || read.masked ? note(read.text === null ? read.note : "You can’t edit this file here, because whystack hides values that could be secret.") : null,
    read.text === null ? null : coloredText(read.text || "(empty)", rel, { className: "explorer-text" }),
  ].filter(Boolean);
  const edit = (rel, file, read) => {
    const own = inStack(rel);
    const node = own ? editor(own, read.text, refresh, file.path)
      : editor(file.path, read.text, refresh, file.link ? `${file.path} → ${file.link}` : file.path, undefined,
        (text) => postJson("api/device/write", { path: file.id, was: read.text, text }));
    const area = node.querySelector("textarea");
    if (rel.endsWith(".md")) addPreview(node.querySelector(".editor-head .button-row"), area, () => area.value);
    return [node];
  };
  const view = (rel) => {
    const file = files.get(rel);
    const holder = el("div", {}, note("Reading."));
    const own = inStack(rel);
    const editable = (read) => read.editable && (!own || (model?.text.get(own) === read.text && !STACK_COPY.test(own)));
    getJson(`api/device/file?path=${encodeURIComponent(file.id)}`).then(
      (read) => holder.replaceChildren(...(editable(read) ? edit : plain)(rel, file, read)),
      (error) => holder.replaceChildren(note(error.message, "warn")));
    return holder;
  };
  return [el("div", { className: "device-files-tab" }, ...fileBox({ text: new Map() }, `device/${agent ?? ""}/`, "this Mac", refresh, {
    root: "~", more: [...files.keys()], start: [...files].find(([, f]) => f.agent === agent)?.[0], view, empty: "No agent file is on this Mac.",
  }))];
}
