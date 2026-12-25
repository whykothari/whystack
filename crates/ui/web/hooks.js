import { el, icon, badge, getJson, toast, keepFocus } from "./dom.js";
import { findAll } from "./search.js";
import { sortHeads, sortBy } from "./sortcol.js";
import { withMark } from "./marks.js";
import { hookDetail, toggleHook, warnSign } from "./hookdetail.js";

const state = { query: "", rail: "", folded: false };
const sort = { key: "name", dir: 1 };
const columns = [
  { key: "name", label: "Hook", value: (h) => h.name },
  { key: "source", label: "Source", value: (h) => h.from },
  { key: "state", label: "On", value: (h) => h.state },
];
const href = (id) => `#/hooks/${id}`;
const label = () => [icon("plus"), "New hook"];
const add = (className, ...parts) => el("a", { className, href: href("new") }, ...parts);
const fields = (h) => ({ name: h.name, text: [h.source, h.from, h.file, h.plugin, ...h.entries.flatMap((e) => [e.event, e.matcher, e.command])].join(" ") });

const COMMAND_MAX = 24;

function shortCommand(text) {
  const script = text.match(/[^\s"']*\/[^\s"']+/g)?.filter((path) => !/^(\/bin|\/usr\/bin|\d?>?\/dev)\//.test(path)).at(-1);
  const short = script ? script.split("/").at(-1) : text.replace(/^\/bin\/\w+ -c ["']/, "");
  return short.length > COMMAND_MAX ? short.slice(0, COMMAND_MAX - 1).trimEnd() + "…" : short;
}

function prepare(h, agents) {
  const failures = h.problems.filter((p) => !p.ok && !["trust", "off"].includes(p.check));
  const has = agents.filter(({ id }) => ["runs", "not trusted", "off"].includes(h.agents[id]));
  const waits = agents.filter(({ id }) => h.agents[id] === "not trusted");
  const folder = h.project?.split("/").at(-1);
  const events = [...new Set(h.entries.map((e) => e.event))].join(", ");
  const need = failures[0]?.text
    ?? (h.twice.length ? `Same script as ${h.copyOf.name}, so it runs twice in ${h.twice.join(" and ")}` : null)
    ?? (waits.length ? `Trust this hook in ${waits.map((a) => a.name).join(" and ")}` : null);
  return { ...h, need, folder, about: events, command: [...new Set(h.entries.map((e) => e.command ?? `${e.raw.server}: ${e.raw.tool}`))].join(" · "), state: has.every(({ id }) => h.agents[id] === "off") ? "off" : "on", on: has.map((a) => a.name).join(", ") };
}

export function prepareAll({ hooks, agents }) {
  const items = hooks.map((h) => prepare(h, agents));
  const names = Map.groupBy(items, (h) => h.name);
  return items.map((h) => ({ ...h, twin: names.get(h.name).length > 1 ? h.on : "" }));
}

function searchBox(key, fill) {
  const input = el("input", { type: "search", className: key === "rail" ? "search rail-search" : "search",
    value: state[key], placeholder: "Find a hook", ariaLabel: "Find a hook", dataset: { focusKey: "hooks-" + key } });
  input.oninput = () => {
    state[key] = input.value;
    fill();
  };
  return input;
}

function list(items, context) {
  const onOff = (h) => el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(h.state === "on"), ariaLabel: h.name,
    dataset: { focusKey: "hook-on-" + h.id }, onclick: () => Promise.resolve(toggleHook(context, h)).catch((error) => toast(error.message)) });
  const box = el("div", {});
  const head = el("div", { className: "role-row role-head" });
  function row(h) {
    const link = el("a", { className: "role-open", href: href(h.id) }, el("span", { className: "role-leaf" }, h.name));
    return el("div", { className: "role-row", role: "listitem", onclick: (e) => {
      if (!e.target.closest("a, button")) location.hash = link.hash;
    } }, withMark(el("span", { className: "role-name" },
      el("span", { className: "role-line" }, link, h.need ? warnSign(h.need) : null, h.twin ? el("span", { className: "hook-twin" }, h.twin) : null),
      el("span", { className: "role-about" }, h.about + " · ", el("code", { className: "hook-command", title: h.command }, shortCommand(h.command)))), h.name, null, 28),
    el("span", { className: "hook-source" }, badge(h.from, "type")), onOff(h));
  }
  function fill() {
    const found = sortBy(findAll(items, state.query, fields), sort, columns);
    head.replaceChildren(...sortHeads(columns, sort, fill));
    box.replaceChildren(found.length ? el("div", { className: "role-family", role: "list", ariaLabel: "Hooks" }, ...found.map(row))
      : el("p", { className: "muted", role: "status" }, "No hooks found."));
  }
  fill();
  return [
    el("div", { className: "plugin-bar" }, searchBox("query", fill), add("button plugin-add", ...label())),
    el("div", { className: "role-list hook-list" }, head, box, add("role-add", ...label())),
  ];
}

function split(items, selected, panel) {
  const rows = el("nav", { className: "rows split-list mode-rail plugin-rail", ariaLabel: "Hooks" });
  function fill() {
    const found = sortBy(findAll(items, state.rail, fields), { key: "name", dir: 1 }, columns);
    rows.replaceChildren(...found.map((h) => el("a", {
      className: "row" + (selected === h.id ? " active" : ""), href: href(h.id), ariaCurrent: selected === h.id ? "page" : null,
    }, withMark(el("span", {}, h.name), h.name, null, 20), el("span", { className: "rail-type" }, h.twin || h.folder || ""))));
    if (!found.length) rows.append(el("p", { className: "muted rail-none" }, "No hooks found."));
    const create = add("row new-row", el("span", {}, ...label()));
    if (selected === "new") create.ariaCurrent = "page";
    rows.append(create);
  }
  fill();
  const fold = el("button", { type: "button", className: "icon-button rail-fold" }, icon("panel"));
  fold.setAttribute("aria-controls", "hook-rail");
  const root = el("div", { className: "split roles-split hook-split" },
    el("div", { className: "rail-col" }, el("div", { className: "rail-head" },
      el("span", {}, el("a", { href: "#/hooks" }, "Hooks")), fold),
    el("div", { className: "plugin-rail-body", id: "hook-rail" }, searchBox("rail", fill), rows)), panel);
  function draw() {
    root.classList.toggle("folded", state.folded);
    fold.ariaExpanded = String(!state.folded);
    fold.ariaLabel = fold.title = state.folded ? "Show hooks" : "Hide hooks";
  }
  fold.onclick = () => {
    state.folded = !state.folded;
    draw();
  };
  draw();
  return root;
}

let latest = null;

async function fetchHooks() {
  latest = await getJson("api/hooks");
  return latest;
}

export function hooksArea(model, refresh, selected, tab) {
  const holder = el("div", { className: "hooks-page" }, "Reading hooks.");
  const busy = () => selected === "new" || holder.querySelector(".hook-editor") || document.querySelector(".hook-modal");
  function draw(data) {
    const items = prepareAll(data);
    const hook = items.find((h) => h.id === selected);
    const context = { model, refresh, agents: data.agents, done, hook };
    if (hook) queueMicrotask(() => {
      const last = document.querySelector("#crumbs > span:last-of-type");
      if (last) last.textContent = hook.name;
      document.title = `${hook.name} · whystack`;
    });
    const page = selected ? [split(items, selected, hookDetail(context, hook, selected, tab))] : list(items, context);
    const top = data.errors.map((e) => el("p", { className: "warn" }, e));
    holder.replaceChildren(...top, ...page);
  }
  async function load(focus) {
    const shown = latest;
    if (shown) draw(shown);
    try {
      const data = await fetchHooks();
      if (!shown) draw(data);
      else if (holder.isConnected && !busy() && JSON.stringify(data) !== JSON.stringify(shown)) keepFocus(holder, () => draw(data));
      if (focus) holder.querySelector(".split-detail h2")?.focus();
    } catch (error) {
      latest = null;
      if (busy()) return toast(error.message);
      holder.replaceChildren(el("p", { className: "warn" }, error.message), el("button", { onclick: () => load(true) }, "Try again"));
    }
  }
  async function done(result) {
    const note = result.next || "Saved hook changes.";
    try {
      const data = await fetchHooks();
      if (result.gone && selected) location.hash = "#/hooks";
      const target = result.id ?? data.hooks.find((h) => h.kind === "plugin" && h.name === result.name)?.id;
      if (target && target !== selected) location.hash = href(target) + (result.id ? "/files" : "");
      await refresh(note);
    } catch (error) {
      toast(note + " " + error.message);
      await load(true);
    }
  }
  load(false);
  return [el("h1", { className: selected ? "visually-hidden" : "" }, "Hooks"), holder];
}
