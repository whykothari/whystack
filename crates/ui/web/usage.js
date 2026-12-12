import { el, icon, badge, getJson, postJson, toast, keepFocus } from "./dom.js";
import { again, asyncArea, freshAfterSaved, plural, stat, usage } from "./sources.js";

export const TOOLS_KEY = "~|tools";
const TONES = [
  "var(--text)",
  "repeating-linear-gradient(135deg, var(--text) 0 2px, transparent 2px 4px)",
  "radial-gradient(circle, var(--muted) 1px, transparent 1.3px) 0 0 / 3px 3px",
  "repeating-linear-gradient(90deg, var(--muted) 0 2px, transparent 2px 4px)",
];
function readers(data) {
  return data.providers.filter((p) => p.logs).map((p, i) => ({ ...p, tone: TONES[i % TONES.length] }));
}
function bar(by, from, provider, max) {
  const shown = provider ? from.filter((p) => p.id === provider) : from;
  const parts = shown.filter((p) => by[p.id]).map((p) =>
    el("span", { style: `width:${(by[p.id] / max) * 100}%;background:${p.tone}`, title: `${p.name}: ${by[p.id]}` }));
  const said = shown.filter((p) => by[p.id]).map((p) => `${p.name} ${by[p.id]}`).join(", ");
  return el("span", { className: "bar", role: "img", ariaLabel: said || "none" }, ...parts);
}
function legend(from) {
  return el("p", { className: "muted small-text legend" }, ...from.flatMap((p) => [el("span", { className: "key", style: `background:${p.tone}` }), `${p.name} `]));
}
function usageRows(rows, label, detail, from, provider, count) {
  const max = Math.max(1, ...rows.map(count));
  return el("div", { className: "rows" }, ...rows.map((r) => el("div", { className: "row usage-row" },
    el("span", { className: "usage-name" }, label(r)), el("span", { className: "muted" }, detail(r)), bar(r.by, from, provider, max), el("span", {}, String(count(r))))));
}
function analytics(data, provider) {
  const from = readers(data);
  const chosen = from.find((p) => p.id === provider);
  const count = (r) => (chosen ? r.by[chosen.id] ?? 0 : r.total);
  const filter = el("div", { className: "chips filter" },
    el("a", { className: `chip${chosen ? "" : " active"}`, href: "#/usage/analytics", ariaCurrent: chosen ? null : "page" }, "All providers"),
    ...from.map((p) => el("a", { className: `chip${chosen?.id === p.id ? " active" : ""}`, href: `#/usage/analytics/${p.id}`, ariaCurrent: chosen?.id === p.id ? "page" : null }, p.name)));
  const used = data.skills.filter((s) => count(s) > 0).sort((a, b) => count(b) - count(a));
  const unused = data.skills.filter((s) => count(s) === 0);
  const servers = data.mcp.filter((m) => count(m) > 0).sort((a, b) => count(b) - count(a));
  const tools = [...data.tools].sort((a, b) => count(b) - count(a));
  const byOwner = new Map();
  for (const s of unused) byOwner.set(s.owner, [...(byOwner.get(s.owner) ?? []), s.name]);
  const sum = (rows) => rows.reduce((n, r) => n + count(r), 0);
  const where = chosen ? `in ${chosen.name}` : "in all providers";
  return [
    filter,
    el("div", { className: "stats wide" },
      stat(sum(used), "skill loads"),
      stat(`${used.length}/${data.skills.length}`, "skills used"),
      stat(sum(tools), "tool uses"),
      stat(sum(servers), "MCP calls")),
    el("div", { className: "section-head" }, el("h2", {}, "Skills"), chosen ? null : legend(from)),
    used.length
      ? usageRows(used, (s) => s.name, (s) => s.owner, from, chosen?.id, count)
      : el("p", {}, `No skill loads ${where} in the last ${data.days} days.`),
    el("h2", {}, "Tools"),
    tools.length
      ? usageRows(tools, (t) => t.name, (t) => plural(t.skills.length + t.servers.length, "part"), from, chosen?.id, count)
      : el("p", {}, "The stack has no tools."),
    el("h2", {}, "MCP servers"),
    servers.length
      ? usageRows(servers, (m) => m.server, (m) => m.tool ?? "not in the stack", from, chosen?.id, count)
      : el("p", {}, `No MCP calls ${where} in the last ${data.days} days.`),
    el("h2", {}, `Unused skills (${unused.length})`),
    unused.length
      ? el("div", {}, ...[...byOwner].flatMap(([owner, names]) => [el("h4", {}, owner), el("div", { className: "chips" }, ...names.map((n) => el("span", { className: "chip static" }, n)))]))
      : el("p", {}, "Every skill loaded at least once."),
    el("p", { className: "meta" }, "A skill load is a Skill tool call or a /name command in Claude, and a read of SKILL.md in Codex and Copilot. A tool use is a load of its skills or a call to the MCP servers in its mcp.json. The logs stay on this computer."),
  ];
}
export function skillsUsage(rerender, provider) {
  return asyncArea(usage, null, null, (data, redraw) => {
    freshAfterSaved(data, usage, redraw);
    return [
      el("p", { className: "muted" }, `The last ${data.days} days, from the session logs on this computer.`),
      data.cached ? el("p", { className: "meta" }, `Saved counts from ${ago(data.readAt)}. Counting again.`) : null,
      ...analytics(data, provider),
      el("div", { className: "button-row gap" }, again(usage, rerender, "Count again")),
    ];
  }, rerender);
}
const limitEntries = new Map();
const limitAsking = new Set();
let limitHolder = null;
let limitStatus = null;
const sayLimits = (text) => limitStatus?.isConnected && (limitStatus.textContent = text);
const limitName = (id) => limitEntries.get(id)?.name ?? id;
function drawLimits() {
  if (!limitHolder?.isConnected) return;
  keepFocus(limitHolder, () => limitHolder.replaceChildren(...(limitEntries.size
    ? [...limitEntries.values()].map((p) => limitCard(p, limitAsking.has(p.id)))
    : [el("p", { className: "muted" }, "Reading your plan limits.")])));
}
function askLimit(id, fresh) {
  if (limitAsking.has(id)) return;
  limitAsking.add(id);
  drawLimits();
  sayLimits(`Reading the ${limitName(id)} limits.`);
  getJson(`api/limits?id=${encodeURIComponent(id)}${fresh ? "&fresh=1" : ""}`)
    .then((entry) => {
      limitEntries.set(id, entry);
      sayLimits(`Read the ${limitName(id)} limits.`);
    }, (error) => {
      limitEntries.set(id, { ...limitEntries.get(id), stale: error.message });
      sayLimits(`Could not read the ${limitName(id)} limits: ${error.message}`);
    })
    .finally(() => {
      limitAsking.delete(id);
      drawLimits();
      document.dispatchEvent(new Event("whystack-limits"));
    });
}
function askLimits(fresh) {
  if (limitEntries.size) return limitEntries.forEach((_, id) => askLimit(id, fresh));
  getJson("api/limits").then((data) => {
    for (const p of data.providers) if (!limitEntries.has(p.id)) limitEntries.set(p.id, p);
    data.providers.forEach((p) => askLimit(p.id, fresh));
  }, (error) => {
    limitHolder?.replaceChildren(el("p", { className: "warn" }, error.message));
    sayLimits(`Could not read the plan limits: ${error.message}`);
  });
}
export const limitList = () => [...limitEntries.values()];
export const readUsage = () => usage.get();
export const readUsageAgain = () => usage.refresh();
export function prefetchUsage() {
  usage.get().catch(() => {});
  askLimits(false);
}
export function ago(seconds) {
  const minutes = Math.round((Date.now() / 1000 - seconds) / 60);
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  return new Date(seconds * 1000).toLocaleString([], { weekday: "short", hour: "numeric", minute: "2-digit" });
}
export function resetText(at) {
  const when = typeof at === "number" ? new Date(at * 1000) : at ? new Date(at) : null;
  return when && !Number.isNaN(when.getTime()) ? `resets ${when.toLocaleString([], { weekday: "short", hour: "numeric", minute: "2-digit" })}` : "";
}
function limitBar(w) {
  const percent = Math.max(0, Math.min(100, w.percent));
  const when = resetText(w.resetsAt);
  return el("div", { className: w.active ? "limit" : "limit muted" },
    el("div", { className: "limit-head" }, el("span", {}, w.label), el("strong", {}, `${Math.round(percent)}% used`)),
    el("span", { className: "bar", role: "img", ariaLabel: `${w.label}: ${Math.round(percent)}% used` },
      el("span", { style: `width:${percent}%;background:${percent >= 90 ? "var(--warn)" : "var(--text)"}` })),
    when ? el("p", { className: "muted small-text when" }, when[0].toUpperCase() + when.slice(1)) : null);
}
const RESET_OUTCOME = {
  reset: "Reset applied. Your windows have cleared.",
  nothingToReset: "Nothing to reset right now.",
  noCredit: "No reset credit left.",
  alreadyRedeemed: "That credit was already redeemed.",
};
function timeOf(at) {
  const when = typeof at === "number" ? new Date(at * 1000) : at ? new Date(at) : null;
  return when && !Number.isNaN(when.getTime()) ? when : null;
}
function expiresIn(at) {
  const when = timeOf(at);
  if (!when) return null;
  const minutes = Math.max(0, Math.round((when.getTime() - Date.now()) / 60000));
  if (minutes < 60) return `${minutes} min`;
  if (minutes < 48 * 60) return `${Math.round(minutes / 60)} h`;
  return `${Math.round(minutes / 1440)} days`;
}
function until(at) {
  const when = timeOf(at);
  return when ? `until ${when.toLocaleString([], { weekday: "short", day: "numeric", month: "short", hour: "numeric", minute: "2-digit" })}` : "no end date";
}
function resetChoices(p) {
  const r = p.resets;
  if (r?.options?.length) {
    return r.options.map((o) => {
      const expires = expiresIn(o.expiresAt);
      return {
        credit: o.id,
        label: o.label,
        summary: `${o.count} left${expires ? ` · expires in ${expires}` : ""}`,
        action: `Use ${o.label.toLowerCase().replace(/^fable/, "Fable")}`,
        confirm: `${o.label}: ${o.description} This cannot be undone.`,
      };
    });
  }
  const expires = expiresIn(r.nextExpiresAt);
  const banked = `${r.count} reset ${r.count === 1 ? "credit" : "credits"} banked`;
  return [{
    credit: null,
    label: `for ${p.name}`,
    summary: expires ? `${banked} · next expires in ${expires}` : banked,
    action: "Use reset",
    confirm: "This redeems one credit on your account and clears the current rate-limit windows. It cannot be undone.",
  }];
}
const resetStatus = new Map();
function drawAndFocus(p, choice) {
  const old = limitHolder?.querySelector(`[data-limit="${p.id}"]`);
  const focused = document.activeElement;
  const inCard = !focused || focused === document.body || Boolean(old?.contains(focused));
  drawLimits();
  if (!inCard) return;
  const card = limitHolder?.querySelector(`[data-limit="${p.id}"]`);
  const button = card?.querySelector(`button[data-choice="${choice.credit ?? "next"}"]:not(:disabled)`);
  (button ?? card?.querySelector(".reset-message"))?.focus();
}
let confirming = null;
function askReset(p, choice) {
  confirming = { id: p.id, credit: choice.credit ?? "next" };
  drawLimits();
  limitHolder?.querySelector(`[data-limit="${p.id}"] [data-confirm="no"]`)?.focus();
}
function cancelReset(p, choice) {
  confirming = null;
  drawAndFocus(p, choice);
}
async function useReset(p, choice) {
  {
    confirming = null;
    resetStatus.set(p.id, "Using…");
    drawAndFocus(p, choice);
    let message;
    let failed = false;
    try {
      const result = await postJson("api/limits/reset", choice.credit ? { id: p.id, credit: choice.credit } : { id: p.id });
      if (result.limits) limitEntries.set(p.id, result.limits);
      message = RESET_OUTCOME[result.outcome] ?? result.outcome;
    } catch (error) {
      message = error.message || "Could not use the reset credit.";
      failed = true;
    }
    resetStatus.set(p.id, message);
    drawAndFocus(p, choice);
    sayLimits(`${p.name}: ${message}`);
    if (failed) toast(`${p.name}: ${message}`);
  }
}
function confirmBox(p, choice) {
  const question = el("p", { className: "small-text", id: `reset-question-${p.id}-${choice.credit ?? "next"}` }, choice.confirm);
  const yes = el("button", { type: "button", className: "primary", onclick: () => useReset(p, choice) }, choice.action);
  yes.dataset.confirm = "yes";
  yes.setAttribute("aria-describedby", question.id);
  const no = el("button", { type: "button", onclick: () => cancelReset(p, choice) }, "Cancel");
  no.dataset.confirm = "no";
  const box = el("div", { className: "confirm", role: "group", ariaLabel: "Use a reset credit?" },
    question, el("div", { className: "button-row" }, yes, no));
  box.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    cancelReset(p, choice);
  });
  return box;
}
function resetSection(p) {
  const status = resetStatus.get(p.id);
  const message = status ? el("p", { className: "small-text reset-message", tabIndex: -1 }, status) : null;
  if (p.resets?.error) return el("div", { className: "resets" }, el("p", { className: "small-text muted" }, p.resets.error), message);
  if (!p.resets?.count) return message;
  const busy = status === "Using…";
  const items = (p.resets.items ?? []).map((item) =>
    el("li", {}, `${item.label}${item.count > 1 ? `, ${item.count} left` : ""}, ${until(item.expiresAt)}`));
  return el("div", { className: "resets" },
    el("h4", {}, "Resets"),
    items.length ? el("ul", { className: "small-text" }, ...items) : null,
    ...resetChoices(p).map((choice) => {
      const button = el("button", { type: "button", disabled: busy, ariaLabel: choice.credit ? null : `${busy ? "Using" : choice.action} ${choice.label}` }, busy ? "Using…" : choice.action);
      button.dataset.choice = choice.credit ?? "next";
      button.onclick = () => askReset(p, choice);
      const asked = confirming?.id === p.id && confirming.credit === (choice.credit ?? "next");
      return asked ? confirmBox(p, choice) : el("div", { className: "button-row" }, button, el("span", { className: "muted small-text" }, choice.summary));
    }),
    message);
}
const PLAN_NAMES = { free: "Free", plus: "Plus", pro: "Pro", prolite: "Pro Lite", max: "Max", team: "Team", enterprise: "Enterprise" };
const planName = (id) => PLAN_NAMES[id] ?? id.charAt(0).toUpperCase() + id.slice(1);
const LIMIT_SOURCE = { log: "from the newest Codex log", "app-server": "from Codex" };
function limitCard(p, asking) {
  const read = p.readAt ? `Read ${ago(p.readAt)}${LIMIT_SOURCE[p.source] ? ` ${LIMIT_SOURCE[p.source]}` : ""}.` : "";
  const card = el("div", { className: "card limit-card" },
    el("div", { className: "product-head" }, el("h3", {}, p.name), p.plan ? badge(planName(p.plan)) : null),
    ...(p.pending || (!p.windows && !p.error)
      ? [el("p", { className: "muted" }, "Asking for the plan limits.")]
      : p.error
        ? [el("p", { className: "muted" }, p.error)]
        : [
          ...p.windows.map(limitBar),
          p.windows.length ? null : el("p", { className: "muted" }, "No limits reported."),
          resetSection(p),
        ]),
    p.stale ? el("p", { className: "warn small-text" }, `Could not read again: ${p.stale}`) : null,
    el("p", { className: "meta" }, asking && !p.pending ? `${read} Asking again.`.trim() : read));
  card.dataset.limit = p.id;
  return card;
}
export function limitsSection() {
  confirming = null;
  limitHolder = el("div", { className: "grid pair" });
  limitStatus = el("p", { className: "visually-hidden", role: "status" });
  drawLimits();
  askLimits(false);
  const button = el("button", { type: "button" }, icon("sync"), "Refresh limits");
  button.onclick = () => askLimits(true);
  return [el("div", { className: "section-head" }, el("h2", {}, "Plan limits"), button), limitStatus, limitHolder];
}
