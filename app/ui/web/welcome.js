import { el, icon } from "./dom.js";
import { openCheck } from "./check.js";

// The tiles and the pills read data that only the local app has. The hosted page does not load
// manage.js or usagemodal.js, so the manage view imports them when it draws.
let localParts = null;
const loadLocal = () => (localParts ??= Promise.all([import("./manage.js"), import("./usagemodal.js")])
  .then(([manage, usage]) => ({ ...manage, ...usage })));

const EXPLORE = [
  { icon: "stack", title: "Browse the stack", href: "#/stack" },
  { icon: "download", title: "Install whystack", href: "#/install" },
  { icon: "history", title: "See what changed", href: "#/changes" },
  { icon: "message", title: "Send feedback", href: "#/feedback" },
];

const FLOW = [
  ["Repo", "Roles, skills, and agent config"],
  ["whystack link", null],
  ["This computer", "~/.agents, ~/.claude, ~/.codex"],
  ["whystack mode", null],
  ["Projects", ".whystack/config.toml and the agent files, which you commit or not"],
];

function glance(model) {
  if (!model) return [el("p", { className: "muted" }, "Reading the repo.")];
  const auto = [...model.roles, ...model.tools].flatMap((r) => r.skills).filter((s) => s.claude === "auto" && s.codex === "auto").length;
  const stats = [
    [model.roles.length, "roles"],
    [model.tools.length, model.tools.length === 1 ? "tool" : "tools"],
    [model.skillCount, `skills, ${auto} load by themselves`],
    [model.styles.length, model.styles.length === 1 ? "style" : "styles"],
  ];
  return [el("div", { className: "stats" }, ...stats.map(([n, label]) => el("div", { className: "stat" }, el("b", {}, String(n)), el("span", { className: "muted" }, label))))];
}

// --- Hosted view ----------------------------------------------------------------

function hostedWelcome(model) {
  return [
    el("div", { className: "welcome" },
      el("h1", { className: "hero" }, "whystack"),
      el("p", { className: "muted lead" }, "Your agent setup: roles, skills, and config, linked to this computer and used in your projects."),
      ...glance(model),
      el("div", { className: "welcome-cols" },
        el("section", {},
          el("h2", {}, "Explore"),
          el("div", { className: "actions" }, ...EXPLORE.map((item) =>
            el("a", { className: "action", href: item.href }, icon(item.icon), item.title)))),
        el("section", {},
          el("h2", {}, "How it fits"),
          el("ol", { className: "fit" }, ...FLOW.map(([title, line]) =>
            line ? el("li", {}, el("b", {}, title), el("span", { className: "muted" }, line)) : el("li", { className: "step" }, title)))))),
  ];
}

// --- Manage view: usage tiles -------------------------------------------------------

// The fullest window of a set of limit entries: the highest percent, with its provider.
// A window that is not active, such as a model limit with no use, counts only when no window is active.
function fullest(entries) {
  const windows = entries.flatMap((p) => (p.windows ?? []).map((w) => ({ ...w, provider: p })));
  const active = windows.filter((w) => w.active !== false);
  return (active.length ? active : windows).reduce((best, w) => (!best || w.percent > best.percent ? w : best), null);
}

// "Weekly" reads as "weekly" after a provider name. A model name, as in "Fable weekly", keeps its case.
const afterName = (label) => label.replace(/^(Weekly|Monthly)\b/, (m) => m.toLowerCase());

// The scopes that the tiles go through: all providers, then each provider with tokens or a plan limit.
function scopes(L) {
  const week = L.weekUsage();
  const limits = L.limitList().filter((p) => p.windows?.length);
  const ids = [...new Set([...(week ? [...week.keys()].filter((id) => id !== "all") : []), ...limits.map((p) => p.id)])];
  const names = (id) => L.PROVIDERS[id] ?? limits.find((p) => p.id === id)?.name ?? id;
  const make = (id) => ({
    id,
    name: id === "all" ? "All providers" : names(id),
    week: week?.get(id) ?? null,
    limit: fullest(id === "all" ? limits : limits.filter((p) => p.id === id)),
  });
  return [make("all"), ...ids.map(make)];
}

// The limit rows of the "All providers" step: the fullest window of each provider, the least left first, at most two.
function limitRows(L) {
  return L.limitList().map((p) => fullest([p])).filter(Boolean)
    .sort((a, b) => b.percent - a.percent).slice(0, 2)
    .map((w) => ({ name: `${w.provider.name} ${afterName(w.label)}`, percent: Math.round(w.percent), reset: L.resetText(w.resetsAt) }));
}

// Each tile gives its label, value, and an optional line for one scope, or null when the scope has no data for it.
// The limit tile of the "All providers" step gives rows instead, one for each provider. Each row names its
// provider, so that tile has no scope line.
const TILES = [
  (L, s) => s.week && L.tokensOf(s.week.total) > 0 ? { label: "Tokens, 7 days", value: L.tokensText(L.tokensOf(s.week.total)) } : null,
  (L, s) => s.week && L.tokensOf(s.week.total) > 0 && !L.noPrice(s.week.total) ? { label: "Cost, 7 days", value: L.costText(s.week.total) } : null,
  (L, s) => s.id === "all" && s.limit ? { label: "Plan limits used", rows: limitRows(L) } : s.limit ? {
    label: `${s.id === "all" ? `${s.limit.provider.name} ${afterName(s.limit.label)}` : s.limit.label} limit`,
    value: `${Math.round(s.limit.percent)}%`,
    spoken: `${Math.round(s.limit.percent)}% used`,
    line: L.resetText(s.limit.resetsAt),
  } : null,
  (L, s) => s.week?.top ? { label: "Top model, 7 days", value: s.week.top.model } : null,
];

let scopeId = "all";

function usageTiles(L) {
  const buttons = TILES.map(() => {
    const parts = { label: el("span", { className: "tile-label" }), value: el("span", { className: "tile-value" }), rows: el("span", { className: "tile-rows" }), line: el("span", { className: "tile-line" }), scope: el("span", { className: "tile-line" }) };
    const button = el("button", { type: "button", className: "tile", hidden: true }, parts.label, parts.value, parts.rows, parts.line, parts.scope);
    return { button, parts };
  });
  const holder = el("div", { className: "tiles" }, ...buttons.map((b) => b.button));
  const draw = () => {
    const list = scopes(L);
    let at = list.findIndex((s) => s.id === scopeId);
    if (at < 0) {
      at = 0;
      scopeId = "all";
    }
    const scope = list[at];
    const next = list[(at + 1) % list.length];
    buttons.forEach(({ button, parts }, i) => {
      const tile = TILES[i](L, scope);
      button.hidden = !tile;
      if (!tile) return;
      const show = (text) => (text ? text[0].toUpperCase() + text.slice(1) : "");
      const nextText = list.length > 1 ? ` Show ${next.name}.` : "";
      parts.label.textContent = tile.label;
      parts.value.hidden = parts.scope.hidden = !!tile.rows;
      parts.rows.hidden = !tile.rows;
      parts.line.hidden = !tile.line;
      // The name starts with the text on the tile, so a voice command that reads the tile finds it (WCAG 2.5.3).
      if (tile.rows) {
        // Each row: the name and the percent on one line, a bar filled to the percent, and the reset time.
        // The percent text stays, so the bar is not the only cue (WCAG 1.4.1).
        parts.rows.replaceChildren(...tile.rows.map((r) => el("span", { className: "tile-row" },
          el("span", { className: "tile-row-head" }, el("span", { className: "tile-row-name" }, r.name), el("span", { className: "tile-row-value" }, `${r.percent}%`)),
          el("span", { className: "tile-bar", ariaHidden: "true" }, el("span", { style: `width: ${Math.min(100, Math.max(0, r.percent))}%` })),
          r.reset ? el("span", { className: "tile-line" }, show(r.reset)) : null)));
        button.ariaLabel = `${tile.label}: ${tile.rows.map((r) => `${r.name}, ${r.percent}% used${r.reset ? `, ${r.reset}` : ""}`).join("; ")}.${nextText}`;
        return;
      }
      parts.value.textContent = tile.value;
      parts.line.textContent = show(tile.line);
      parts.scope.textContent = scope.name;
      button.ariaLabel = `${tile.label}: ${tile.spoken ?? tile.value}${tile.line ? `, ${tile.line}` : ""}. ${scope.name}.${nextText}`;
    });
    holder.hidden = buttons.every((b) => b.button.hidden);
  };
  const step = (from) => {
    const list = scopes(L);
    const at = Math.max(0, list.findIndex((s) => s.id === scopeId));
    scopeId = list[(at + 1) % list.length].id;
    draw();
    // A tile with no data for the new scope hides. The focus then moves to the first tile that shows.
    if (from.hidden) buttons.find((b) => !b.button.hidden)?.button.focus();
  };
  buttons.forEach(({ button }) => (button.onclick = () => step(button)));
  // The tokens and the limits come in after the page draws. Each answer draws the tiles again.
  const onData = () => {
    if (!holder.isConnected) {
      document.removeEventListener("whystack-tokens", onData);
      document.removeEventListener("whystack-limits", onData);
      return;
    }
    draw();
  };
  document.addEventListener("whystack-tokens", onData);
  document.addEventListener("whystack-limits", onData);
  draw();
  return holder;
}

// --- Manage view: quick links -------------------------------------------------------

function quickLinks(model) {
  const roles = model ? model.roles.filter((r) => r.name !== "core") : [];
  // A plain list: an icon, the link, and a muted note only where the link text alone does not say enough.
  // The icons are the sidebar icons of the page that each link opens.
  const item = (name, control, note) => el("li", {},
    icon(name), control, note ? el("span", { className: "quick-note" }, note) : null);
  return el("section", { className: "quick" },
    el("h2", {}, "Quick links"),
    el("ul", { className: "quick-list" },
      item("check", el("button", { type: "button", className: "quick-link", onclick: () => openCheck(true) }, "Check stack")),
      item("folder", el("a", { className: "quick-link", href: "#/projects" }, "Add a project workspace")),
      item("plug", el("a", { className: "quick-link", href: "#/providers" }, "Add a provider")),
      roles.length ? item("stack", el("a", { className: "quick-link", href: "#/projects" }, "Pick a mode"), "for one git repo") : null));
}

// --- Manage view: the stack graph ---------------------------------------------------

const hiddenText = (text) => el("span", { className: "visually-hidden" }, text);

// Each part of the stack is a link to its page, in one chip style for core, roles, and sub-roles.
// Hidden text says what the part is, so a screen reader hears "marketing role" or "cmo sub-role of marketing".
// The name starts with the text on the chip (WCAG 2.5.3).
const roleHref = (name) => `#/roles/${encodeURIComponent(name)}`;
const laneLink = (className, text, href, kind, note) => el("a", { className: `lane-link ${className}`, href },
  el("span", { className: "lane-name" }, text), hiddenText(note ? `${kind}, ` : kind), note ? el("span", { className: "lane-note" }, note) : null);
const coreLink = () => laneLink("chip-core", "core", roleHref("core"), " role", "in every mode");

// State 1: core, role, and sub-role lanes. State 2: core, role, and the skill and tool counts of each role.
// A table, so a screen reader reads each role with its core and its sub-roles. The cells keep their table
// roles in the markup, because the narrow layout shows the cells as blocks, and blocks lose the roles.
function laneTable(roles, withSubRoles) {
  const subRoles = (role) => role.skills.filter((s) => s.kind === "sub-role").map((s) => s.name);
  const rows = roles.flatMap((role) => {
    const subs = withSubRoles ? subRoles(role) : [];
    const span = Math.max(1, subs.length);
    return Array.from({ length: span }, (_, i) => ({ owner: role, role: i === 0 ? role : null, span, sub: subs[i] ?? null }));
  });
  const head = withSubRoles ? ["core", "role", "sub-role"] : ["core", "role", "skills", "tools"];
  const cell = (className, ...children) => el("td", { className, role: "cell" }, ...children);
  return el("table", { className: `lanes${withSubRoles ? "" : " counts"}`, role: "table" },
    el("caption", { className: "visually-hidden" }, withSubRoles ? "Core, the roles, and their sub-roles" : "Core, the roles, and the skills and tools of each role"),
    el("thead", { role: "rowgroup" }, el("tr", { role: "row" }, ...head.map((h) => el("th", { scope: "col", role: "columnheader" }, h)))),
    el("tbody", { role: "rowgroup" }, ...rows.map((row, i) => el("tr", { role: "row" },
      i === 0 ? el("td", { className: "lane-core", role: "cell", rowSpan: rows.length, ariaRowSpan: String(rows.length) }, coreLink()) : null,
      row.role ? el("th", { scope: "rowgroup", role: "rowheader", className: "lane-role", rowSpan: row.span, ariaRowSpan: String(row.span) },
        laneLink("chip-role", row.role.name, roleHref(row.role.name), " role", row.span > 1 ? `${row.span} sub-roles` : null)) : null,
      ...(withSubRoles
        ? [row.sub
          ? cell("lane-sub", laneLink("chip-sub", row.sub, `#/skills/roles/${encodeURIComponent(row.owner.name)}/${encodeURIComponent(row.sub)}`, ` sub-role of ${row.owner.name}`))
          : cell("lane-empty", el("span", { className: "muted" }, "none"))]
        : [cell("lane-count", String(row.role.skills.length)), cell("lane-count", String(row.role.tools.length))])))));
}

// State 3: core with one set of pills. Dark pills are tools, light pills are skills. The most used come first.
function pills(model, core, L) {
  const items = [
    ...model.tools.map((t) => ({ name: t.name, kind: "tool" })),
    ...(core?.skills ?? []).map((s) => ({ name: s.name, kind: "skill" })),
  ];
  const list = el("ul", { className: "pills" });
  // Show only the pills that fit the space. The rest hide from the first that does not fit, so the order stays.
  const fit = () => {
    const pillsNow = [...list.children];
    pillsNow.forEach((p) => (p.hidden = false));
    const bottom = list.getBoundingClientRect().bottom;
    const cut = pillsNow.findIndex((p) => p.getBoundingClientRect().bottom > bottom + 0.5);
    if (cut >= 0) pillsNow.slice(cut).forEach((p) => (p.hidden = true));
  };
  const draw = (counts) => {
    const used = (item) => counts.get(`${item.kind}:${item.name}`) ?? 0;
    const sorted = [...items].sort((a, b) => used(b) - used(a) || a.name.localeCompare(b.name));
    list.replaceChildren(...sorted.map((item) => el("li", { className: `pill ${item.kind}` }, item.name, hiddenText(item.kind === "tool" ? ", tool" : ", skill"))));
    fit();
  };
  draw(new Map());
  L.readUsage().then((data) => {
    const counts = new Map([
      ...data.tools.map((t) => [`tool:${t.name}`, t.total]),
      ...data.skills.filter((s) => s.kind === "role" && s.owner === core?.name).map((s) => [`skill:${s.name}`, s.total]),
    ]);
    if (list.isConnected) draw(counts);
  }, () => {});
  // The observer also fires when the page leaves Welcome, as the list then has no size. It stops there.
  const observer = new ResizeObserver(() => (list.isConnected ? fit() : observer.disconnect()));
  observer.observe(list);
  return el("div", { className: "core-pills" },
    el("div", { className: "lane-core" }, coreLink()),
    el("div", { className: "pill-area" },
      list,
      el("p", { className: "pill-key muted" },
        el("span", {}, el("span", { className: "swatch tool", ariaHidden: "true" }), "Tool"),
        el("span", {}, el("span", { className: "swatch skill", ariaHidden: "true" }), "Skill"))));
}

function stackGraph(model, L) {
  const body = () => {
    if (!model) return el("p", { className: "muted" }, "Reading the stack.");
    const core = model.roles.find((r) => r.name === "core");
    const roles = model.roles.filter((r) => r.name !== "core");
    if (!roles.length) return pills(model, core, L);
    return laneTable(roles, roles.some((r) => r.skills.some((s) => s.kind === "sub-role")));
  };
  return el("section", { className: "stack" },
    el("h2", {}, "Your stack"),
    body());
}

function manageWelcome(model) {
  // The tiles and the graph draw when the local modules load. In the local app app.js has loaded them already.
  const tiles = el("div");
  const graph = el("section", { className: "stack" }, el("h2", {}, "Your stack"));
  loadLocal().then((L) => {
    tiles.replaceWith(usageTiles(L));
    graph.replaceWith(stackGraph(model, L));
  });
  return [
    el("div", { className: "welcome home" },
      el("div", { className: "home-head" },
        el("span", { className: "home-mark", ariaHidden: "true" }),
        el("h1", {}, "whystack"),
        el("p", { className: "muted" }, "One stack of roles, skills, and tools for Claude Code, Codex, and your other agents. Set it up once, and pick a mode for each project.")),
      tiles,
      el("div", { className: "home-cols" }, quickLinks(model), graph)),
  ];
}

export function welcome(model, view) {
  return view === "manage" ? manageWelcome(model) : hostedWelcome(model);
}
