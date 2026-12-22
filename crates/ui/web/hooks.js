import { el, icon, badge, getJson, toast, keepFocus } from "./dom.js";
import { findAll } from "./search.js";
import { sortHeads, sortBy } from "./sortcol.js";
import { hookDetail, matcherText } from "./hookdetail.js";

const state = { query: "", rail: "", folded: false, failed: false };
const sort = { key: "name", dir: 1 };
const columns = [
  { key: "name", label: "Hook", value: (h) => h.name },
  { key: "source", label: "Source", value: (h) => h.source },
  { key: "agents", label: "Agents", value: (h) => h.count },
];
const href = (id) => `#/hooks/${id}`;
const label = () => [icon("plus"), "New hook"];
const add = (className, ...parts) => el("a", { className, href: href("new") }, ...parts);
const fields = (h) => ({ name: h.name, text: [h.source, h.file, h.plugin, h.failure, ...h.entries.flatMap((e) => [e.event, e.matcher, e.command])].join(" ") });

function prepare(h, agents) {
  const failures = h.problems.filter((p) => !p.ok && p.check !== "trust");
  const set = (id) => ["runs", "off", "not trusted"].includes(h.agents[id]);
  const needs = agents.filter(({ id, supported }) => supported && failures.some((p) =>
    ["matcher", "script", "permission"].includes(p.check) ? set(id) : p.text.toLowerCase().startsWith(id + " ")));
  const count = agents.filter(({ id }) => set(id)).length;
  const first = h.entries[0];
  const folder = h.project?.split("/").at(-1);
  const about = [first?.event, first && matcherText(first), folder].filter(Boolean).join(" · ");
  const summary = `${count} of ${agents.length} agents${needs.length ? " · " + needs.length + " needs you" : ""}`;
  const on = agents.filter(({ id }) => set(id)).map((a) => a.name).join(", ");
  return { ...h, on, count, summary, folder, about, failure: failures[0]?.text };
}

document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  const cards = document.querySelectorAll(".hook-card:not([hidden])");
  if (cards.length) event.preventDefault();
  for (const card of cards) card.hidden = true;
}, true);

function prepareAll({ hooks, agents }) {
  const items = hooks.map((h) => prepare(h, agents));
  const names = Map.groupBy(items, (h) => h.name);
  return items.map((h) => ({ ...h, twin: names.get(h.name).length > 1 ? h.on : "" }));
}

function agentCell(h, agents, trust = false) {
  const id = "states-" + h.id;
  const broken = h.problems.some((p) => !p.ok && ["script", "permission"].includes(p.check));
  function stateText(id) {
    const state = h.agents[id];
    if (broken && ["runs", "not trusted"].includes(state)) return "may not run";
    return state === "not trusted" && !trust ? "on" : state;
  }
  const card = el("span", { className: "hook-card", id, role: "tooltip", hidden: true },
    ...agents.map((a) => el("span", {}, a.name, el("span", {}, stateText(a.id)))),
    agents.length ? null : "No agents connected.");
  const button = el("button", { type: "button", className: "hook-count" }, h.summary);
  button.setAttribute("aria-describedby", id);
  const box = el("span", { className: "hook-agents" }, button, card);
  function close() {
    card.hidden = true;
  }
  function open() {
    card.hidden = false;
    card.classList.toggle("above", button.getBoundingClientRect().bottom + card.offsetHeight > innerHeight);
  }
  box.onmouseenter = button.onfocus = button.onclick = open;
  box.onmouseleave = () => { if (document.activeElement !== button) close(); };
  button.onblur = close;
  return box;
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

function list(items, agents, count) {
  if (!count) state.failed = false;
  const rows = el("div", { className: "role-family", role: "list", ariaLabel: "Hooks" });
  const head = el("div", { className: "role-row role-head" });
  const toggle = el("button", { type: "button", onclick: () => {
    state.failed = !state.failed;
    fill();
  } });
  function row(h) {
    const link = el("a", { className: "role-open", href: href(h.id) }, el("span", { className: "role-leaf" }, h.name));
    return el("div", { className: "role-row", role: "listitem", onclick: (e) => {
      if (!e.target.closest("a, button, .hook-agents")) location.hash = link.hash;
    } }, el("span", { className: "role-name" },
      el("span", { className: "role-line" }, link, h.twin ? el("span", { className: "hook-twin" }, h.twin) : null, h.failure ? el("span", { className: "hook-problem" }, h.failure) : null),
      el("span", { className: "role-about" }, h.about)),
    el("span", { className: "plugin-type" }, badge(h.source, "type")), agentCell(h, agents));
  }
  function fill() {
    toggle.textContent = state.failed ? "Show all" : "Show them";
    const found = findAll(items.filter((h) => !state.failed || h.failure), state.query, fields);
    head.replaceChildren(...sortHeads(columns, sort, fill));
    rows.replaceChildren(...sortBy(found, sort, columns).map(row));
    if (!found.length) rows.append(el("p", { className: "muted", role: "status" }, "No hooks found."));
  }
  fill();
  return [
    el("div", { className: "plugin-bar" }, searchBox("query", fill), add("button plugin-add", ...label())),
    count ? el("div", { className: "hook-warning warn" }, `${count} hook${count === 1 ? "" : "s"} may not run · `, toggle) : null,
    el("div", { className: "role-list hook-list" }, head, rows, add("role-add", ...label())),
  ];
}

function split(items, selected, panel) {
  const rows = el("nav", { className: "rows split-list mode-rail plugin-rail", ariaLabel: "Hooks" });
  function fill() {
    const found = sortBy(findAll(items, state.rail, fields), { key: "name", dir: 1 }, columns);
    rows.replaceChildren(...found.map((h) => el("a", {
      className: "row" + (selected === h.id ? " active" : ""), href: href(h.id), ariaCurrent: selected === h.id ? "page" : null,
    }, el("span", {}, h.name), el("span", { className: "rail-type" }, h.twin || h.folder || h.source))));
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
    const context = { model, refresh, agents: data.agents, done, cell: () => agentCell(hook, data.agents, true) };
    const page = selected ? [split(items, selected, hookDetail(context, hook, selected, tab))] : list(items, data.agents, data.counts.mayNotRun);
    holder.replaceChildren(...data.errors.map((e) => el("p", { className: "warn" }, e)), ...page);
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
      if (result.name) {
        const target = data.hooks.find((h) => h.kind === "plugin" && h.name === result.name);
        if (!target) throw new Error("Cannot find the saved hook.");
        if (target.id !== selected) location.hash = href(target.id);
      }
      await refresh(note);
    } catch (error) {
      toast(note + " " + error.message);
      await load(true);
    }
  }
  load(false);
  return [el("h1", { className: selected ? "visually-hidden" : "" }, "Hooks"), holder];
}
