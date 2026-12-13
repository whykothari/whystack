import { el, icon } from "./dom.js";
import { openCheck } from "./check.js";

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
  const skills = model.shelf ? [...model.shelfSkills, ...model.tools.flatMap((t) => t.skills)] : [...model.roles, ...model.tools].flatMap((r) => r.skills);
  const auto = skills.filter((s) => s.claude === "auto" && s.codex === "auto").length;
  const stats = [
    [model.roles.length, "roles"],
    [model.tools.length, model.tools.length === 1 ? "tool" : "tools"],
    [model.skillCount, `skills, ${auto} load by themselves`],
    [model.styles.length, model.styles.length === 1 ? "style" : "styles"],
  ];
  return [el("div", { className: "stats" }, ...stats.map(([n, label]) => el("div", { className: "stat" }, el("b", {}, String(n)), el("span", { className: "muted" }, label))))];
}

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

function fullest(entries) {
  const windows = entries.flatMap((p) => (p.windows ?? []).map((w) => ({ ...w, provider: p })));
  const active = windows.filter((w) => w.active !== false);
  return (active.length ? active : windows).reduce((best, w) => (!best || w.percent > best.percent ? w : best), null);
}

const afterName = (label) => label.replace(/^(Weekly|Monthly)\b/, (m) => m.toLowerCase());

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

function limitRows(L) {
  return L.limitList().map((p) => fullest([p])).filter(Boolean)
    .sort((a, b) => b.percent - a.percent).slice(0, 2)
    .map((w) => ({ name: `${w.provider.name} ${afterName(w.label)}`, percent: Math.round(w.percent), reset: L.resetText(w.resetsAt) }));
}

const HEADS = [
  { icon: "bolt", name: "Tokens", chip: "7d", spoken: "Tokens, 7 days" },
  { icon: "coin", name: "Cost", chip: "7d", spoken: "Cost, 7 days" },
  { icon: "gauge", name: "Plan limits", chip: "used", spoken: "Plan limits used" },
  { icon: "message", name: "Top models", chip: "7d", spoken: "Top models, 7 days" },
];

const share = (part, whole) => {
  const p = (part / whole) * 100;
  return p > 0 && p < 1 ? "<1%" : `${Math.round(p)}%`;
};

function change(now, before, weeks) {
  if (!(before > 0)) return null;
  const pct = Math.round(((now - before) / before) * 100);
  const against = weeks > 1 ? `the ${weeks}-week average` : "the 7 days before";
  return { pct: Math.abs(pct), dir: pct > 0 ? "up" : pct < 0 ? "down" : "same", against };
}

function split(a, b, [nameA, nameB]) {
  const total = a + b;
  return total > 0 ? [{ name: nameA, value: share(a, total), percent: (a / total) * 100 }, { name: nameB, value: share(b, total), percent: (b / total) * 100 }] : null;
}

function weekParts(L, s, of, parts) {
  if (s.id === "all") return { change: change(of(s.week.total), s.week.before?.[of === L.tokensOf ? "tokens" : "cost"], s.week.before?.weeks), days: s.week.days?.map((d) => ({ at: d.at, value: of === L.tokensOf ? d.tokens : d.cost })) };
  return { split: parts(s.week.total) };
}

const TILES = [
  (L, s) => s.week && L.tokensOf(s.week.total) > 0 ? {
    value: L.tokensText(L.tokensOf(s.week.total)),
    ...weekParts(L, s, L.tokensOf, (t) => split(t.cached, t.uncached + t.write + t.output, ["Cached", "New"])),
  } : null,
  (L, s) => s.week && L.tokensOf(s.week.total) > 0 && !L.noPrice(s.week.total) ? {
    value: L.costAmount(s.week.total),
    tip: s.week.total.unpriced ? "Some usage has no price yet, so the real cost may be higher." : null,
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
  const buttons = ["tile-tokens", "tile-cost", "tile-limit", "tile-model"].map((kind) => {
    const head = HEADS[["tile-tokens", "tile-cost", "tile-limit", "tile-model"].indexOf(kind)];
    const parts = { chip: el("span", { className: "tile-chip" }), value: el("span", { className: "tile-value" }), extra: el("span", { className: "tile-extra" }), rows: el("span", { className: "tile-rows" }), line: el("span", { className: "tile-line" }) };
    const label = el("span", { className: "tile-head" }, icon(head.icon), el("span", { className: "tile-name" }, head.name), parts.chip);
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
      parts.chip.textContent = `${scope.id === "all" ? "All" : scope.name} \u00b7 ${HEADS[i].chip}`;
      if (tile.rows) {
        parts.rows.replaceChildren(...tile.rows.map((r) => el("span", { className: "tile-row" },
          el("span", { className: "tile-row-head" }, el("span", { className: "tile-row-name" }, r.name), el("span", { className: "tile-row-value" }, r.value ?? `${r.percent}%`)),
          el("span", { className: "tile-bar", ariaHidden: "true" },
            el("span", { className: tile.bars === "limit" && r.percent > 60 ? "warn" : "", style: `width: ${Math.min(100, Math.max(0, r.percent))}%` })),
          r.reset ? el("span", { className: "tile-line" }, show(r.reset)) : null)));
        const spoken = tile.rows.map((r) => tile.bars === "limit" ? `${r.name}, ${r.percent}% used${r.reset ? `, ${r.reset}` : ""}` : `${r.name}, ${r.value} of tokens`).join("; ");
        button.ariaLabel = `${label}: ${spoken}. ${scope.name}.${nextText}`;
        return;
      }
      parts.value.textContent = tile.value;
      parts.value.title = tile.tip ?? "";
      parts.line.textContent = show(tile.line);
      const said = [];
      parts.extra.replaceChildren();
      if (tile.change) {
        const { pct, dir, against } = tile.change;
        parts.extra.append(dir === "same" ? el("span", { className: "tile-change" }, `Same as ${against}`)
          : el("span", { className: "tile-change" }, el("span", { ariaHidden: "true" }, dir === "up" ? "\u25B2 " : "\u25BC "), `${pct}% vs ${against}`));
        said.push(dir === "same" ? `the same as ${against}` : `${dir} ${pct}% from ${against}`);
      }
      if (tile.days?.length) {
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
      button.ariaLabel = `${label}: ${tile.value}${tile.tip ? `. ${tile.tip}` : ""}${said.length ? `, ${said.join(", ")}` : ""}${tile.line ? `, ${tile.line}` : ""}. ${scope.name}.${nextText}`;
    });
    holder.hidden = buttons.every((b) => b.button.hidden);
  };
  const step = (from) => {
    const list = scopes(L);
    const at = Math.max(0, list.findIndex((s) => s.id === scopeId));
    scopeId = list[(at + 1) % list.length].id;
    draw();
    if (from.hidden) buttons.find((b) => !b.button.hidden)?.button.focus();
  };
  buttons.forEach(({ button }) => (button.onclick = () => step(button)));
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

function quickLinks(model) {
  const roles = model ? model.roles.filter((r) => r.name !== "core") : [];
  const row = (tag, props, name, text) => el("li", {},
    el(tag, { className: "quick-link", ...props },
      icon(name), el("span", {}, text),
      el("span", { className: "quick-arrow", ariaHidden: "true" }, "\u2192")));
  return el("section", { className: "quick" },
    el("h2", {}, "Quick links"),
    el("ul", { className: "quick-list" },
      row("button", { type: "button", onclick: () => openCheck(true) }, "check", "Check stack"),
      row("a", { href: "#/projects" }, "folder", "Add a workspace"),
      row("a", { href: "#/providers" }, "plug", "Add a provider"),
      roles.length ? row("button", { type: "button", onclick: () => import("./pickmode.js").then((m) => m.openPickMode(model)) }, "stack", "Pick a mode") : null));
}

const hiddenText = (text) => el("span", { className: "visually-hidden" }, text);

const roleHref = (name) => `#/roles/${encodeURIComponent(name)}`;
const laneLink = (className, text, href, kind, note) => el("a", { className: `lane-link ${className}`, href },
  el("span", { className: "lane-name" }, text), hiddenText(note ? `${kind}, ` : kind), note ? el("span", { className: "lane-note" }, note) : null);
const coreLink = (roleCount, shown) => laneLink("chip-core", roleCount > shown ? `core \u00b7 ${roleCount} roles` : "core", roleHref("core"), ", the shared role");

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

function pills(model, core, L) {
  const items = [
    ...model.tools.map((t) => ({ name: t.name, kind: "tool" })),
    ...(core?.skills ?? []).map((s) => ({ name: s.name, kind: "skill" })),
  ];
  const list = el("ul", { className: "pills" });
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
        el("p", { className: "muted" }, "Manage Agentic Stack across Providers")),
      tiles,
      el("div", { className: "home-cols" }, quickLinks(model), graph)),
  ];
}

export function welcome(model, view) {
  return view === "manage" ? manageWelcome(model) : hostedWelcome(model);
}
