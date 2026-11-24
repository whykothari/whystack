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

// Each tile head has an icon, a short name, and a chip for the time range. The spoken label says the range in
// full words. These icons are the closest in the app's own set: it has no coin or gauge icon.
const HEADS = [
  { icon: "bolt", name: "Tokens", chip: "7d", spoken: "Tokens, 7 days" },
  { icon: "chart", name: "Cost", chip: "7d", spoken: "Cost, 7 days" },
  { icon: "history", name: "Plan limits", chip: "used", spoken: "Plan limits used" },
  { icon: "message", name: "Top models", chip: "7d", spoken: "Top models, 7 days" },
];

// A share of the tokens as a percent. A share under 1% does not read as 0%.
const share = (part, whole) => {
  const p = (part / whole) * 100;
  return p > 0 && p < 1 ? "<1%" : `${Math.round(p)}%`;
};

// The change against the weekly average of the weeks before, or null when those weeks have no use. With one week,
// the average is that week, so the text names it as the 7 days before.
function change(now, before, weeks) {
  if (!(before > 0)) return null;
  const pct = Math.round(((now - before) / before) * 100);
  const against = weeks > 1 ? `the ${weeks}-week average` : "the 7 days before";
  return { pct: Math.abs(pct), dir: pct > 0 ? "up" : pct < 0 ? "down" : "same", against };
}

// Two parts of a total, each with its share, for a split bar. Null when the total is 0.
function split(a, b, [nameA, nameB]) {
  const total = a + b;
  return total > 0 ? [{ name: nameA, value: share(a, total), percent: (a / total) * 100 }, { name: nameB, value: share(b, total), percent: (b / total) * 100 }] : null;
}

// The All providers step shows the change against the 3-week average and a bar for each day. A provider step shows
// what the total is made of: cached and new tokens, or the cost of output and of input.
function weekParts(L, s, of, parts) {
  if (s.id === "all") return { change: change(of(s.week.total), s.week.before?.[of === L.tokensOf ? "tokens" : "cost"], s.week.before?.weeks), days: s.week.days?.map((d) => ({ at: d.at, value: of === L.tokensOf ? d.tokens : d.cost })) };
  return { split: parts(s.week.total) };
}

// Each tile gives its value and optional extras for one scope, or null when the scope has no data for it.
// The limit tile and the top models tile give rows instead, each with a bar. The head chip names the scope.
const TILES = [
  (L, s) => s.week && L.tokensOf(s.week.total) > 0 ? {
    value: L.tokensText(L.tokensOf(s.week.total)),
    ...weekParts(L, s, L.tokensOf, (t) => split(t.cached, t.uncached + t.write + t.output, ["Cached", "New"])),
  } : null,
  // Cost shows only the amount. The Usage page says when some use has no price.
  (L, s) => s.week && L.tokensOf(s.week.total) > 0 && !L.noPrice(s.week.total) ? {
    value: L.costAmount(s.week.total),
    ...weekParts(L, s, L.costValue, (t) => split(t.cost[3], t.cost[0] + t.cost[1] + t.cost[2], ["Output", "Input"])),
  } : null,
  (L, s) => !s.limit ? null : s.id === "all" ? { rows: limitRows(L), bars: "limit" } : {
    rows: [{ name: s.limit.label, percent: Math.round(s.limit.percent), reset: L.resetText(s.limit.resetsAt) }], bars: "limit",
  },
  (L, s) => {
    const models = s.week?.models ?? [];
    const total = L.tokensOf(s.week?.total ?? { uncached: 0, cached: 0, write: 0, output: 0 });
    return models.length && total > 0
      ? { rows: models.slice(0, 2).map((m) => ({ name: m.model, value: share(m.tokens, total), percent: (m.tokens / total) * 100 })), bars: "share" }
      : null;
  },
];

let scopeId = "all";

function usageTiles(L) {
  // The class names let the page hide Top model, then Cost, so the tiles stay in one row on a narrow page.
  const buttons = ["tile-tokens", "tile-cost", "tile-limit", "tile-model"].map((kind) => {
    const head = HEADS[["tile-tokens", "tile-cost", "tile-limit", "tile-model"].indexOf(kind)];
    const parts = { chip: el("span", { className: "tile-chip" }), value: el("span", { className: "tile-value" }), extra: el("span", { className: "tile-extra" }), rows: el("span", { className: "tile-rows" }), line: el("span", { className: "tile-line" }) };
    const label = el("span", { className: "tile-head" }, icon(head.icon), el("span", { className: "tile-name" }, head.name), parts.chip);
    // The head stays at the top. The body under it centres up and down, so the tiles in a row line up.
    const button = el("button", { type: "button", className: `tile ${kind}`, hidden: true }, label,
      el("span", { className: "tile-body" }, parts.value, parts.extra, parts.rows, parts.line));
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
      const label = HEADS[i].spoken;
      parts.value.hidden = !!tile.rows;
      parts.extra.hidden = !(tile.change || tile.days || tile.split);
      parts.rows.hidden = !tile.rows;
      parts.line.hidden = !tile.line;
      // The chip names the step of the cycle and the time range, such as "All · 7d" or "Codex · 7d".
      parts.chip.textContent = `${scope.id === "all" ? "All" : scope.name} \u00b7 ${HEADS[i].chip}`;
      // The name starts with the text on the tile, so a voice command that reads the tile finds it (WCAG 2.5.3).
      if (tile.rows) {
        // Each row: the name and the value on one line, then a bar filled to the percent. A limit row adds the
        // reset time. The percent text stays, so the bar is not the only cue (WCAG 1.4.1).
        parts.rows.replaceChildren(...tile.rows.map((r) => el("span", { className: "tile-row" },
          el("span", { className: "tile-row-head" }, el("span", { className: "tile-row-name" }, r.name), el("span", { className: "tile-row-value" }, r.value ?? `${r.percent}%`)),
          // Amber only for a limit that is more than 60% used. A share bar stays neutral.
          el("span", { className: "tile-bar", ariaHidden: "true" },
            el("span", { className: tile.bars === "limit" && r.percent > 60 ? "warn" : "", style: `width: ${Math.min(100, Math.max(0, r.percent))}%` })),
          r.reset ? el("span", { className: "tile-line" }, show(r.reset)) : null)));
        const spoken = tile.rows.map((r) => tile.bars === "limit" ? `${r.name}, ${r.percent}% used${r.reset ? `, ${r.reset}` : ""}` : `${r.name}, ${r.value} of tokens`).join("; ");
        button.ariaLabel = `${label}: ${spoken}. ${scope.name}.${nextText}`;
        return;
      }
      parts.value.textContent = tile.value;
      parts.line.textContent = show(tile.line);
      const said = [];
      parts.extra.replaceChildren();
      if (tile.change) {
        // The arrow is a picture of the words next to it, so the words carry the meaning (WCAG 1.4.1).
        const { pct, dir, against } = tile.change;
        parts.extra.append(dir === "same" ? el("span", { className: "tile-change" }, `Same as ${against}`)
          : el("span", { className: "tile-change" }, el("span", { ariaHidden: "true" }, dir === "up" ? "\u25B2 " : "\u25BC "), `${pct}% vs ${against}`));
        said.push(dir === "same" ? `the same as ${against}` : `${dir} ${pct}% from ${against}`);
      }
      if (tile.days?.length) {
        // One bar for each day, the oldest first. Today is the last bar and the darkest.
        const top = Math.max(...tile.days.map((d) => d.value));
        parts.extra.append(el("span", { className: "tile-spark", ariaHidden: "true" },
          ...tile.days.map((d) => el("span", { style: `height: ${top > 0 ? Math.max(4, (d.value / top) * 100) : 4}%` }))));
        const most = tile.days.reduce((a, d) => (d.value > a.value ? d : a));
        if (most.value > 0) said.push(`most on ${most.at.toLocaleDateString(undefined, { weekday: "long" })}`);
      }
      if (tile.split) {
        parts.extra.append(
          el("span", { className: "tile-split", ariaHidden: "true" }, ...tile.split.map((p) => el("span", { style: `width: ${p.percent}%` }))),
          el("span", { className: "tile-split-key" }, ...tile.split.map((p) => el("span", {}, `${p.name} ${p.value}`))));
        said.push(tile.split.map((p) => `${p.name.toLowerCase()} ${p.value}`).join(", "));
      }
      button.ariaLabel = `${label}: ${tile.value}${said.length ? `, ${said.join(", ")}` : ""}${tile.line ? `, ${tile.line}` : ""}. ${scope.name}.${nextText}`;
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

// A plain list. The whole row is the link: an icon, the text, a muted note only where the text alone does not
// say enough, and an arrow that shows on hover and focus. The icons are the sidebar icons of each page.
// "See the stack" shows only when the page has no room for Stack.
function quickLinks(model) {
  const roles = model ? model.roles.filter((r) => r.name !== "core") : [];
  const row = (tag, props, name, text, note, className) => el("li", className ? { className } : {},
    el(tag, { className: "quick-link", ...props },
      icon(name), el("span", {}, text), note ? el("span", { className: "quick-note" }, note) : null,
      el("span", { className: "quick-arrow", ariaHidden: "true" }, "\u2192")));
  return el("section", { className: "quick" },
    el("h2", {}, "Quick links"),
    el("ul", { className: "quick-list" },
      row("button", { type: "button", onclick: () => openCheck(true) }, "check", "Check stack"),
      row("a", { href: "#/projects" }, "folder", "Add a workspace"),
      row("a", { href: "#/providers" }, "plug", "Add a provider"),
      roles.length ? row("a", { href: "#/projects" }, "stack", "Pick a mode", "for one git repo") : null,
      model ? row("a", { href: "#/roles" }, "stack", "See the stack", null, "quick-see") : null));
}

// --- Manage view: the stack graph ---------------------------------------------------

const hiddenText = (text) => el("span", { className: "visually-hidden" }, text);

// Each part of the stack is a link to its page. Hidden text says what the part is, so a screen reader hears
// "marketing role" or "cmo sub-role of marketing". The name starts with the text on the pill (WCAG 2.5.3).
const roleHref = (name) => `#/roles/${encodeURIComponent(name)}`;
const laneLink = (className, text, href, kind, note) => el("a", { className: `lane-link ${className}`, href },
  el("span", { className: "lane-name" }, text), hiddenText(note ? `${kind}, ` : kind), note ? el("span", { className: "lane-note" }, note) : null);
// Core opens the Roles page. With more roles than show, the core pill gives the total.
const coreLink = (roleCount, shown) => laneLink("chip-core", roleCount > shown ? `core \u00b7 ${roleCount} roles` : "core", "#/roles", ", the shared role. See all roles");

// At most 5 roles show, and at most 10 lane rows. When the sub-roles do not fit in 10 rows, each role shows the
// same number of sub-roles, at least one, and a "+N more" pill for the rest opens the role page.
const MAX_ROLES = 5;
const MAX_ROWS = 10;
function subRoleCap(lists) {
  const rowsAt = (cap) => lists.reduce((sum, subs) => sum + Math.max(1, Math.min(subs.length, cap) + (subs.length > cap ? 1 : 0)), 0);
  const most = Math.max(0, ...lists.map((subs) => subs.length));
  if (rowsAt(most) <= MAX_ROWS) return most;
  let cap = most - 1;
  while (cap > 1 && rowsAt(cap) > MAX_ROWS) cap -= 1;
  return cap;
}

// State 1: core, role, and sub-role lanes. State 2: core, role, and the skill and tool counts of each role.
// A table, so a screen reader reads each role with its core and its sub-roles. The cells keep their table
// roles in the markup as well.
function laneTable(allRoles, withSubRoles) {
  const roles = allRoles.slice(0, MAX_ROLES);
  const subRoles = (role) => withSubRoles ? role.skills.filter((s) => s.kind === "sub-role").map((s) => s.name) : [];
  const cap = subRoleCap(roles.map(subRoles));
  const rows = roles.flatMap((role) => {
    const subs = subRoles(role);
    const cells = subs.slice(0, cap).map((name) => ({ name }));
    if (subs.length > cap) cells.push({ more: subs.length - cap });
    const span = Math.max(1, cells.length);
    return Array.from({ length: span }, (_, i) => ({ owner: role, role: i === 0 ? role : null, span, count: subs.length, cell: cells[i] ?? null }));
  });
  const head = withSubRoles ? ["core", "role", "sub-role"] : ["core", "role", "skills", "tools"];
  const cell = (className, ...children) => el("td", { className, role: "cell" }, ...children);
  const subCell = (row) => {
    if (!row.cell) return cell("lane-empty", el("span", { className: "muted" }, "none"));
    const owner = row.owner.name;
    if (row.cell.more) return cell("lane-sub", laneLink("chip-sub chip-more", `+${row.cell.more} more`, roleHref(owner), ` sub-roles of ${owner}`));
    return cell("lane-sub", laneLink("chip-sub", row.cell.name, `#/skills/roles/${encodeURIComponent(owner)}/${encodeURIComponent(row.cell.name)}`, ` sub-role of ${owner}`));
  };
  return el("table", { className: `lanes${withSubRoles ? "" : " counts"}`, role: "table", ariaLabel: "Stack" },
    el("caption", { className: "visually-hidden" }, withSubRoles ? "Core, the roles, and their sub-roles" : "Core, the roles, and the skills and tools of each role"),
    el("thead", { role: "rowgroup" }, el("tr", { role: "row" }, ...head.map((h) => el("th", { scope: "col", role: "columnheader" }, h)))),
    el("tbody", { role: "rowgroup" }, ...rows.map((row, i) => el("tr", { role: "row" },
      i === 0 ? el("td", { className: "lane-core", role: "cell", rowSpan: rows.length, ariaRowSpan: String(rows.length) }, coreLink(allRoles.length, roles.length)) : null,
      row.role ? el("th", { scope: "rowgroup", role: "rowheader", className: "lane-role", rowSpan: row.span, ariaRowSpan: String(row.span) },
        laneLink("chip-role", row.role.name, roleHref(row.role.name), " role", row.count > 1 ? `${row.count} sub-roles` : null)) : null,
      ...(withSubRoles
        ? [subCell(row)]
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
    el("div", { className: "lane-core" }, coreLink(0, 0)),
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
    el("h2", {}, "Stack"),
    body());
}

function manageWelcome(model) {
  // The tiles and the graph draw when the local modules load. In the local app app.js has loaded them already.
  const tiles = el("div");
  const graph = el("section", { className: "stack" }, el("h2", {}, "Stack"));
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
