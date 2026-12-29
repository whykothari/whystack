import { el } from "./dom.js";
import { limitList } from "./usage.js";
import { summary } from "./usagechart.js";
import { costOf, data, PROVIDERS, readError, tokensOf, tokensText, usd } from "./usagedata.js";

const PAST = 6;
const AHEAD = 4;
const COLS = PAST + 1 + AHEAD;
const DAY = 86_400_000;
const LABEL_COLS = 1.7;

const midnight = (at) => new Date(at.getFullYear(), at.getMonth(), at.getDate());
const daysFrom = (now, at) => Math.round((midnight(at) - midnight(now)) / DAY);
const column = (now, at) => PAST + daysFrom(now, at) + (at - midnight(at)) / DAY;
const part = (cols) => `${((cols / COLS) * 100).toFixed(1)}%`;

const dollars = new Intl.NumberFormat(undefined, { style: "currency", currency: "USD", maximumFractionDigits: 0 });
const short = new Intl.NumberFormat(undefined, { style: "currency", currency: "USD", notation: "compact", maximumFractionDigits: 1 });
const money = (n) => (n > 0 && n < 1 ? usd(n) : dollars.format(n));
const barTokens = new Intl.NumberFormat(undefined, { notation: "compact", maximumSignificantDigits: 2 });
const barMoney = (n) => (n >= 1000 ? short.format(n) : money(n));

function resetDate(at) {
  if (!at) return null;
  const when = new Date(typeof at === "number" ? at * 1000 : at);
  if (Number.isNaN(when.getTime())) return null;
  return new Date(Math.round(when.getTime() / 60_000) * 60_000);
}

function whenText(now, at) {
  const days = daysFrom(now, at);
  const time = at.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  if (days === 0) return { bar: `at ${time}`, line: `today at ${time}` };
  if (days === 1) return { bar: "tomorrow", line: `tomorrow at ${time}` };
  if (days < 7) {
    const name = at.toLocaleDateString(undefined, { weekday: "long" });
    return { bar: name, line: `on ${name}` };
  }
  const date = at.toLocaleDateString(undefined, { day: "numeric", month: "long" });
  return { bar: date, line: `on ${date}` };
}

const weekUsage = () => data && summary({ days: PAST + 1, provider: "all" });
const tightest = (windows) => windows.filter((w) => w.active).reduce((most, w) => (!most || w.percent > most.percent ? w : most), null);

function agentRows(now) {
  const agents = weekUsage()?.byProvider ?? new Map();
  const tokens = (id) => (agents.has(id) ? tokensOf(agents.get(id)) : 0);
  const limits = limitList();
  const known = new Set(limits.map((p) => p.id));
  const rows = limits.map((p) => {
    const base = { id: p.id, name: p.name, tokens: tokens(p.id) };
    const limit = tightest(p.windows ?? []);
    if (!limit) return { ...base, failed: p.error, reading: p.pending || (!p.windows && !p.error) };
    const back = resetDate(limit.resetsAt);
    return { ...base, limit: limit.label, used: Math.round(Math.max(0, Math.min(100, limit.percent))), back: back > now ? back : null };
  });
  const others = [...agents.keys()].filter((id) => !known.has(id)).map((id) => ({ id, name: PROVIDERS[id] ?? id, tokens: tokens(id) }));
  return [...rows, ...others].filter((r) => r.limit || r.reading || r.failed || r.tokens);
}

function track(row, now) {
  if (!row.limit) {
    const note = row.reading ? "Reading the limit" : row.failed ? "Cannot read its limit" : "It does not give its limit";
    return el("span", { className: "week-track" }, el("i", { className: "week-plain", title: row.failed ?? "" }, note));
  }
  const here = column(now, now);
  const spent = el("i", { className: "week-spent" }, el("u"), el("span", {}, `${row.limit}: ${row.used}% used`));
  spent.style.width = part(here);
  spent.firstChild.style.width = `${row.used}%`;
  const full = row.back ? column(now, row.back) : here;
  const end = Math.min(COLS, full);
  const text = row.back ? `Full ${whenText(now, row.back).bar}` : row.used ? "Room to use" : "Full now";
  const labelLast = COLS - end >= LABEL_COLS;
  const until = row.back ? el("i", { className: row.used < 100 ? "week-until" : "week-until empty" }, labelLast ? null : el("span", {}, text)) : null;
  if (until) until.style.width = part(end - here);
  const again = end < COLS ? el("i", { className: "week-again" }, labelLast ? el("span", {}, text) : null) : null;
  return el("span", { className: "week-track" }, spent, until, again);
}

function agentRow(row, now) {
  const left = row.limit ? `${100 - row.used}% left` : row.reading ? "" : `${tokensText(row.tokens)} tokens`;
  const full = row.back ? `, full ${whenText(now, row.back).bar}` : "";
  const said = row.limit ? `${row.name}, ${row.limit}, ${left}${row.back ? `, full again ${whenText(now, row.back).line}` : ""}` : `${row.name}, ${row.failed ? "cannot read its limit" : row.reading ? "reading the limit" : left}`;
  return el("a", { className: "week-row", href: row.limit || row.reading || row.failed ? "#/usage/limits" : "#/usage/tokens", ariaLabel: said },
    el("span", { className: "week-name" }, el("b", {}, row.name), el("small", {}, left, full ? el("em", {}, full) : null)),
    track(row, now));
}

function weekTotals() {
  const week = weekUsage();
  if (!week) return null;
  const cost = costOf(week.total);
  return { cost, tokens: tokensOf(week.total), days: week.byBucket.map((b) => (cost > 0 ? costOf(b.totals) : tokensOf(b.totals))) };
}

function dayBars(now, limited) {
  const totals = weekTotals();
  const say = totals?.cost > 0 ? barMoney : barTokens.format;
  const values = totals?.days ?? [];
  const most = Math.max(...values, 0);
  const dayOf = (i) => new Date(now.getFullYear(), now.getMonth(), now.getDate() + i - PAST);
  const spoken = values.map((v, i) => `${dayOf(i).toLocaleDateString(undefined, { weekday: "long" })} ${say(v)}`).join(", ");
  const bars = Array.from({ length: COLS }, (_, i) => {
    const name = i === PAST ? "Today" : dayOf(i).toLocaleDateString(undefined, { weekday: "short" });
    const bar = values[i] > 0 ? el("i") : null;
    if (bar) bar.style.height = `calc((100% - 46px) * ${(values[i] / most).toFixed(3)})`;
    return el("div", { className: i === PAST ? "today" : "" }, bar ? el("b", {}, say(values[i])) : null, bar,
      el("small", {}, name[0], el("q", {}, name.slice(1))));
  });
  const priced = totals?.cost > 0 || !totals?.tokens;
  const sum = !totals?.tokens ? "Each day" : `${priced ? money(totals.cost) : tokensText(totals.tokens)} this week`;
  return el("div", { className: "week-row week-days" },
    el("span", { className: "week-name" }, el("b", {}, priced ? "Cost" : "Tokens"), el("small", {}, sum)),
    el("div", { className: most ? "week-bars" : "week-bars none", role: "img", ariaLabel: spoken || "No numbers yet" }, ...bars,
      limited ? el("p", { className: "week-key" }, el("span", {}, el("i"), "Room until then"), el("span", {}, el("i"), "Full again")) : null));
}

function streakTitle(count, more) {
  if (count > 1) return `${count}${more ? "+" : ""} days in a row`;
  return count ? "Day 1 done" : "Start a new streak";
}

export function streak() {
  if (!data) return { title: "Your week", line: readError ? `Cannot read the session logs: ${readError}` : "Reading the session logs", days: [] };
  const used = summary({ days: data.days, provider: "all" }).byBucket.map((b) => tokensOf(b.totals) > 0).reverse();
  if (!used.includes(true)) return { title: "Your week", line: "Start an agent and its days show here", days: [] };
  const from = used[0] ? 0 : 1;
  const missed = used.indexOf(false, from);
  const count = (missed < 0 ? used.length : missed) - from;
  const now = new Date();
  const days = used.slice(0, PAST + 1).map((done, back) => {
    const at = new Date(now.getFullYear(), now.getMonth(), now.getDate() - back);
    return { done, today: !back, name: back ? at.toLocaleDateString(undefined, { weekday: "short" }) : "Today" };
  });
  return { title: streakTitle(count, missed < 0), line: count ? "" : "Use an agent today to begin", days: days.reverse() };
}

export function weekCard() {
  const now = new Date();
  const rows = agentRows(now);
  return [dayBars(now, rows.some((r) => r.limit)), ...rows.map((row) => agentRow(row, now))];
}
