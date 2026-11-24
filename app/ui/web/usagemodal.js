// The Usage modal, laid out as in T3 Code: tokens or cost per provider over 24 hours, 7 days, or
// 30 days, totals, and a breakdown by model or by day. Limits and the skill counts are tabs too.
// The server gives one row per hour, provider, model, and speed. The page groups the hours into
// local days, so a day starts at midnight where you are.

import { el, icon, getJson, keepFocus, returnTo } from "./dom.js";
import { limitsSection, skillsUsage } from "./manage.js";

export const PROVIDERS = { claude: "Claude Code", codex: "Codex" };
// Grey tones only, as in the rest of the page. Each part also has a text label and a title.
// Codex also gets stripes, so the two series differ by more than a grey step (WCAG 1.4.11).
const BAR_FILL = { claude: "var(--text)", codex: "url(#codex-stripes)" };
const SERIES_FILL = { claude: "var(--text)", codex: "repeating-linear-gradient(135deg, var(--muted) 0 2px, transparent 2px 4px)" };
const SERIES_ORDER = ["claude", "codex"];
// Each kind also has its own pattern, the same set as the provider bars, so no two parts differ by grey only.
const KIND_TONES = [
  "var(--text)",
  "repeating-linear-gradient(135deg, var(--text) 0 2px, transparent 2px 4px)",
  "radial-gradient(circle, var(--muted) 1px, transparent 1.3px) 0 0 / 3px 3px",
  "var(--muted)",
];

const METRICS = [["tokens", "Tokens"], ["cost", "Cost"], ["limits", "Limits"], ["skills", "Skills and tools"]];
const PERIODS = [[1, "24h"], [7, "7d"], [30, "30d"]];

const PREFS_KEY = "whystack-ui.usage";

function readPrefs() {
  try {
    return { metric: "tokens", days: 7, breakdown: "model", provider: "all", ...JSON.parse(localStorage.getItem(PREFS_KEY)) };
  } catch {
    return { metric: "tokens", days: 7, breakdown: "model", provider: "all" };
  }
}

function savePrefs(prefs) {
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
  } catch {
    // Storage can be off. The choice then lasts until the page reloads.
  }
}

// --- Numbers ----------------------------------------------------------------

// Three digits, so a part (1.31B of 1.37B) stays apart from the total.
const compact = new Intl.NumberFormat(undefined, { notation: "compact", minimumSignificantDigits: 3, maximumSignificantDigits: 3 });
const whole = new Intl.NumberFormat();
// Under 1,000 the count is whole, so 0 is not 0.00.
export const tokensText = (n) => (Math.abs(n) < 1000 ? whole.format(Math.round(n)) : compact.format(n));
// One cost text for every view: "Unpriced" when no token has a price, and "known" when only some have one.
export function costText(t) {
  if (noPrice(t)) return "Unpriced";
  return t.unpriced ? `${usd(costOf(t))} known` : usd(costOf(t));
}

// Every token has no price. Some models have a real price of 0, so a cost of 0 alone does not say this.
// The cost with no "known" after it, for a place that gives the note on its own line.
export const costAmount = (t) => usd(costOf(t));

export function noPrice(t) {
  return t.unpriced > 0 && t.unpriced >= tokensOf(t);
}

function usd(n) {
  const digits = n !== 0 && Math.abs(n) < 1 ? 2 : n >= 1000 ? 0 : 2;
  return new Intl.NumberFormat(undefined, { style: "currency", currency: "USD", minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
}
// A share under 10% keeps one decimal, also when it is 0 (7.0%), so the small shares read the same way.
const percent = (n) => {
  const digits = n > 0 && n < 0.1 ? 1 : 0;
  return new Intl.NumberFormat(undefined, { style: "percent", minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
};

// --- Data ---------------------------------------------------------------------

let data = null;
let reading = null;
let readError = null;

// The saved counts show at once. Then the server reads the logs again and the modal draws the new counts.
function load(fresh) {
  if (reading) return reading;
  // A new read clears the old error, so the status says this read, not the last one.
  readError = null;
  reading = getJson(fresh ? "api/tokens?fresh=1" : "api/tokens")
    .then((answer) => {
      data = answer;
      readError = null;
    }, (error) => {
      readError = error.message;
    })
    .finally(() => {
      reading = null;
      // The fresh read starts before the redraw, so the redraw shows it as running, not as done.
      if (data?.cached && !fresh) load(true);
      // The modal that started the read can be closed, and a new one open, so the open one draws.
      modal?.draw();
      // Welcome shows the 7-day totals too, so it draws again on each answer.
      document.dispatchEvent(new Event("whystack-tokens"));
    });
  return reading;
}

// The buckets of a period: 24 hours, or local days.
function buckets(days) {
  const now = new Date();
  if (days === 1) {
    const end = new Date(now);
    end.setMinutes(0, 0, 0);
    const start = end.getTime() - 23 * 3_600_000;
    return {
      hourly: true,
      start,
      list: Array.from({ length: 24 }, (_, i) => {
        const at = new Date(start + i * 3_600_000);
        return { at, label: at.toLocaleTimeString(undefined, { hour: "numeric" }), long: at.toLocaleString(undefined, { weekday: "short", hour: "numeric" }) };
      }),
      index: (ms) => Math.floor((ms - start) / 3_600_000),
    };
  }
  const first = new Date(now.getFullYear(), now.getMonth(), now.getDate() - (days - 1));
  return {
    hourly: false,
    start: first.getTime(),
    list: Array.from({ length: days }, (_, i) => {
      const at = new Date(first.getFullYear(), first.getMonth(), first.getDate() + i);
      return { at, label: at.toLocaleDateString(undefined, { month: "short", day: "numeric" }), long: at.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" }) };
    }),
    // Round, because a day with a clock change has 23 or 25 hours.
    index: (ms) => {
      const d = new Date(ms);
      return Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()) - first) / 86_400_000);
    },
  };
}

const emptyTotals = () => ({ uncached: 0, cached: 0, write: 0, output: 0, reasoning: 0, cost: [0, 0, 0, 0], fastCost: 0, savings: 0, unpriced: 0, unpricedCached: 0 });
export const tokensOf = (t) => t.uncached + t.cached + t.write + t.output;
const costOf = (t) => t.cost[0] + t.cost[1] + t.cost[2] + t.cost[3];
// The cost as a number, for a page that compares two costs.
export const costValue = (t) => costOf(t);

function addRow(t, r) {
  const [, , , fast, uncached, cached, write, output, reasoning, cost, savings] = r;
  t.uncached += uncached;
  t.cached += cached;
  t.write += write;
  t.output += output;
  t.reasoning += reasoning;
  if (cost) {
    cost.forEach((c, i) => (t.cost[i] += c));
    if (fast) t.fastCost += cost.reduce((a, b) => a + b, 0);
    t.savings += savings;
  } else {
    t.unpriced += uncached + cached + write + output;
    // Cache savings come from the price of cached input, so cached input with no price has unknown savings.
    t.unpricedCached += cached;
  }
}

// Every sum that the overview needs, for one period and one provider choice.
function summary(prefs) {
  const period = buckets(prefs.days);
  const keep = (p) => prefs.provider === "all" || prefs.provider === p;
  const total = emptyTotals();
  const byProvider = new Map();
  const byModel = new Map();
  const byBucket = period.list.map(() => ({ totals: emptyTotals(), byProvider: new Map() }));
  for (const r of data.rows) {
    const ms = r[0] * 1000;
    const [, provider, model] = r;
    if (ms < period.start || !keep(provider)) continue;
    const i = period.index(ms);
    if (i < 0 || i >= byBucket.length) continue;
    addRow(total, r);
    if (!byProvider.has(provider)) byProvider.set(provider, emptyTotals());
    addRow(byProvider.get(provider), r);
    const key = `${provider}\n${model}`;
    if (!byModel.has(key)) byModel.set(key, { provider, model, totals: emptyTotals() });
    addRow(byModel.get(key).totals, r);
    const bucket = byBucket[i];
    addRow(bucket.totals, r);
    if (!bucket.byProvider.has(provider)) bucket.byProvider.set(provider, emptyTotals());
    addRow(bucket.byProvider.get(provider), r);
  }
  const sessions = data.sessions.filter(([p, hours]) => keep(p) && hours.some((h) => h * 1000 >= period.start));
  return { period, total, byProvider, byModel: [...byModel.values()], byBucket, sessions: sessions.length };
}

// --- Parts --------------------------------------------------------------------

function toggleGroup(label, options, value, onPick) {
  return el("div", { className: "seg", role: "group", ariaLabel: label },
    ...options.map(([id, text]) => el("button", { type: "button", ariaPressed: String(id === value), onclick: () => onPick(id) }, text)));
}

// A bar with one part per kind, and a key under it that names each part and its share.
function shareBar(label, parts) {
  const sum = parts.reduce((n, p) => n + p.value, 0);
  const shown = parts.filter((p) => p.value > 0);
  return el("div", { className: "share" },
    el("div", { className: "share-head" }, el("span", {}, label)),
    el("span", { className: "bar", role: "img", ariaLabel: `${label}: ${shown.map((p) => `${p.label} ${percent(p.value / sum)}`).join(", ") || "none"}` },
      ...shown.map((p) => el("span", { style: `width:${(p.value / sum) * 100}%;background:${p.tone}`, title: `${p.label}: ${p.text} (${percent(p.value / sum)})` }))),
    // The amount is in the legend too, so a keyboard user gets it, not only a hover title (WCAG 2.1.1).
    keyLine(shown.map((p) => ({ tone: p.tone, text: `${p.label} ${percent(p.value / sum)} · ${p.text}` }))));
}

function metricBox(label, value, note) {
  return el("div", { className: "metric" }, el("dt", {}, label), el("dd", {}, value), note ? el("dd", { className: "muted fine" }, note) : null);
}

const svgNs = "http://www.w3.org/2000/svg";
function svg(tag, attrs, ...children) {
  const node = document.createElementNS(svgNs, tag);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
  node.append(...children);
  return node;
}

// The highest round number at or above n, for the top line of the chart.
function niceTop(n) {
  if (n <= 0) return 1;
  const step = 10 ** Math.floor(Math.log10(n));
  return [1, 2, 2.5, 5, 10].map((m) => m * step).find((v) => v >= n);
}

// Stacked bars, one per hour or day, one part per provider. Each bar has a title with its numbers.
// The last width of the chart. The chart draws at its real width, so its 12px labels never scale down.
let chartWidth = 640;

function chart(sum, metric) {
  const value = (t) => (metric === "cost" ? costOf(t) : tokensOf(t));
  const text = (n) => (metric === "cost" ? usd(n) : tokensText(n));
  const n = sum.byBucket.length;
  const max = niceTop(Math.max(0, ...sum.byBucket.map((b) => value(b.totals))));
  const name = `${sum.period.hourly ? "Hourly" : "Daily"} ${metric === "cost" ? "cost" : "processed tokens"}`;
  const peak = sum.byBucket.reduce((best, b, i) => (value(b.totals) > value(sum.byBucket[best].totals) ? i : best), 0);
  // Use is in tokens. A period with tokens but no known price is not "no use".
  const used = sum.byBucket.some((b) => tokensOf(b.totals) > 0);
  // With use and no cost, the cost is unknown (no price) or a real $0.00 (free models). The two read apart.
  const flat = value(sum.byBucket[peak].totals) === 0;
  const partial = metric === "cost" && sum.total.unpriced > 0;
  const flatText = !used ? "No use in this period." : noPrice(sum.total) ? "No known price in this period."
    : partial ? "The known cost in this period is $0.00." : "The cost in this period is $0.00.";
  const peakText = flat ? flatText : `Highest ${partial ? "known cost " : ""}${text(value(sum.byBucket[peak].totals))}, ${sum.period.list[peak].long}.`;
  // On the Cost tab a value with no price says so, and a partial one says it is the known part.
  const cents = new Intl.NumberFormat(undefined, { style: "currency", currency: "USD" });
  const about = (t, exactly) => (metric !== "cost" ? (exactly ? whole.format(tokensOf(t)) : tokensText(tokensOf(t)))
    : noPrice(t) ? "Unpriced" : `${exactly ? cents.format(costOf(t)) : usd(costOf(t))}${t.unpriced ? " known" : ""}`);

  // The plot at one width. Only the plot draws again at a new width, so the focus in the table stays (WCAG 2.4.3).
  function plot(width) {
    const W = Math.max(240, Math.round(width)), H = 220, left = 56, bottom = 26, top = 12;
    const plotH = H - bottom - top, plotW = W - left - 4;
    const slot = plotW / n;
    const barW = Math.max(2, Math.min(28, slot * 0.7));
    const lines = [0, 0.5, 1].map((f) => {
      const y = top + plotH - f * plotH;
      return svg("g", {}, svg("line", { x1: left, x2: W, y1: y, y2: y, class: "grid-line" }), svg("text", { x: left - 6, y: y + 4, "text-anchor": "end", class: "axis" }, text(max * f)));
    });
    // About one date label for each 72px, so the labels never touch.
    const every = Math.ceil(n / Math.max(2, Math.floor(plotW / 72)));
    const bars = sum.byBucket.map((b, i) => {
      const x = left + i * slot + (slot - barW) / 2;
      const providers = SERIES_ORDER.filter((p) => b.byProvider.has(p));
      const heights = providers.map((p) => (value(b.byProvider.get(p)) / max) * plotH);
      let y = top + plotH;
      const parts = providers.map((p, k) => {
        y -= heights[k];
        return svg("rect", { x, y, width: barW, height: Math.max(0, heights[k]), fill: BAR_FILL[p], class: "bar-part" });
      });
      // A part under 2px stays true to scale, and a 3px mark over the bar shows that the provider has use.
      // The exact values are in the table.
      const marks = providers.filter((p, k) => heights[k] > 0 && heights[k] < 2).map((p) => {
        y -= 4;
        return svg("rect", { x, y, width: barW, height: 3, fill: BAR_FILL[p], class: "bar-part bar-mark" });
      });
      const info = sum.period.list[i];
      const said = providers.map((p) => `${PROVIDERS[p]} ${about(b.byProvider.get(p))}`).join(", ");
      return svg("g", { class: "bar-group" },
        svg("title", {}, `${info.long}: ${about(b.totals)}${said ? ` (${said})` : ""}`),
        svg("rect", { x: left + i * slot, y: top, width: slot, height: plotH, fill: "transparent" }),
        ...parts,
        ...marks,
        i % every === 0 ? svg("text", { x: x + barW / 2, y: H - 8, "text-anchor": "middle", class: "axis" }, info.label) : "");
    });
    const node = svg("svg", { viewBox: `0 0 ${W} ${H}`, role: "img", "aria-label": `${name}, ${sum.period.list[0].long} to ${sum.period.list.at(-1).long}.` },
      svg("defs", {}, svg("pattern", { id: "codex-stripes", width: 4, height: 4, patternUnits: "userSpaceOnUse", patternTransform: "rotate(45)" },
        svg("rect", { width: 2, height: 4, class: "stripe-fill" }))),
      ...lines, ...bars);
    node.dataset.width = String(W);
    return node;
  }

  const shown = SERIES_ORDER.filter((p) => sum.byProvider.has(p));
  // The bars have their numbers only in hover titles, so a table gives every number to every user (WCAG 1.1.1).
  const table = el("details", { className: "more chart-numbers" },
    el("summary", {}, "Show the numbers as a table"),
    // A keyboard can scroll a wide table only when the wrapper takes the focus (WCAG 2.1.1).
    el("div", { className: "table-wrap", tabIndex: 0, role: "region", ariaLabel: `${name}, table` },
      el("table", { className: "numbers-table" },
        el("caption", { className: "visually-hidden" }, name),
        el("thead", {}, el("tr", {}, el("th", { scope: "col" }, sum.period.hourly ? "Hour" : "Day"), ...shown.map((p) => el("th", { scope: "col" }, PROVIDERS[p])), el("th", { scope: "col" }, "Total"))),
        el("tbody", {}, ...sum.byBucket.map((b, i) => el("tr", {},
          el("th", { scope: "row" }, sum.period.list[i].long),
          // The table gives exact numbers: whole tokens, and cost to the cent.
          ...shown.map((p) => el("td", {}, b.byProvider.has(p) ? about(b.byProvider.get(p), true) : about(emptyTotals(), true))),
          el("td", {}, about(b.totals, true))))))));
  let current = plot(chartWidth);
  const figure = el("figure", { className: "usage-chart" },
    el("h3", {}, name),
    el("p", { className: "muted fine" }, peakText),
    current,
    keyLine(shown.map((p) => ({ tone: SERIES_FILL[p], text: PROVIDERS[p] }))),
    current.querySelector(".bar-mark") ? el("p", { className: "muted fine" }, "A short mark over a bar is use too small to show at this scale.") : null,
    table);
  // A new width draws the plot again at that width.
  new ResizeObserver(([entry]) => {
    const now = entry.contentRect.width;
    if (!now || Math.abs(now - Number(current.dataset.width)) < 4) return;
    chartWidth = now;
    const next = plot(now);
    current.replaceWith(next);
    current = next;
  }).observe(figure);
  return figure;
}

// A legend. Each swatch and its words stay on one line together.
function keyLine(items) {
  return el("p", { className: "share-key" }, ...items.map((item) => el("span", { className: "key-item" }, el("span", { className: "key", style: `background:${item.tone}` }), item.text)));
}

function overview(sum, metric) {
  const isCost = metric === "cost";
  const total = isCost ? costOf(sum.total) : tokensOf(sum.total);
  const providers = SERIES_ORDER.filter((p) => sum.byProvider.has(p));
  const sessions = `${whole.format(sum.sessions)} ${sum.sessions === 1 ? "session" : "sessions"}`;
  // A cost with unpriced tokens is only the known part, and a cost with no price at all is not $0.00.
  const unpriced = isCost && sum.total.unpriced > 0;
  const figure = isCost ? costText(sum.total).replace(/ known$/, "") : tokensText(total);
  // A share of a partial cost is a share of the known part only.
  const costWord = sum.total.unpriced ? "known cost" : "cost";
  return el("section", { className: "usage-overview" },
    el("div", { className: "usage-side" },
      el("div", {},
        el("p", { className: "usage-figure" }, figure),
        el("p", { className: "muted fine" }, isCost ? `${sessions} · ${unpriced ? "known cost, " : ""}API estimate` : sessions),
        isCost && sum.total.unpriced ? el("p", { className: "muted fine" }, `${tokensText(sum.total.unpriced)} tokens have no known price.`) : null),
      ...providers.map((p) => {
        const t = sum.byProvider.get(p);
        const mine = isCost ? costOf(t) : tokensOf(t);
        const share = total ? mine / total : 0;
        // A cost share needs a known cost on both sides.
        const noShare = isCost && (noPrice(t) || !total);
        return el("div", { className: "provider-share" },
          el("div", { className: "provider-line" },
            el("span", {}, el("span", { className: "key", style: `background:${SERIES_FILL[p]}` }), PROVIDERS[p]),
            el("span", { className: "figure" }, isCost ? costText(t) : tokensText(mine))),
          noShare ? null : el("span", { className: "bar thin", role: "img", ariaLabel: `${percent(share)} of ${isCost ? costWord : "tokens"}` },
            el("span", { style: `width:${share * 100}%;background:${SERIES_FILL[p]}` })),
          el("p", { className: "muted fine" }, isCost
            ? `${noShare ? "" : `${percent(share)} of ${costWord} · `}${tokensText(tokensOf(t))} tokens`
            : `${percent(share)} of tokens · ${costText(t)}`));
      })),
    chart(sum, metric));
}

function totals(sum) {
  const t = sum.total;
  return el("section", { className: "usage-section" },
    el("h3", {}, "Totals"),
    el("dl", { className: "metrics" },
      metricBox("Processed tokens", tokensText(tokensOf(t))),
      metricBox("Cached input", tokensText(t.cached)),
      metricBox("Uncached input", tokensText(t.uncached)),
      metricBox("Output", tokensText(t.output), t.reasoning ? `${tokensText(t.reasoning)} reasoning` : null),
      metricBox(t.unpricedCached && t.unpricedCached < t.cached ? "Known cache savings" : "Cache savings",
        t.cached && t.unpricedCached >= t.cached ? "Unknown" : usd(t.savings))),
    el("div", { className: "shares" },
      shareBar("Tokens by type", kindParts(t, false)),
      costOf(t) ? shareBar(t.unpriced ? "Known cost by type" : "Cost by type", kindParts(t, true)) : null,
      t.fastCost ? shareBar(t.unpriced ? "Known cost by speed" : "Cost by speed", [
        { label: "Standard", value: costOf(t) - t.fastCost, text: usd(costOf(t) - t.fastCost), tone: KIND_TONES[0] },
        { label: "Fast", value: t.fastCost, text: usd(t.fastCost), tone: KIND_TONES[1] },
      ]) : null));
}

function kindParts(t, cost) {
  const names = ["Uncached input", "Cached input", "Cache writes", "Output"];
  const values = cost ? t.cost : [t.uncached, t.cached, t.write, t.output];
  return names.map((label, i) => ({ label, value: values[i], text: cost ? usd(values[i]) : tokensText(values[i]), tone: KIND_TONES[i] }));
}

function breakdown(sum, prefs, setPrefs) {
  // The Cost tab ranks and shares by cost, the Tokens tab by tokens.
  const byCost = prefs.metric === "cost";
  const measure = byCost ? costOf : tokensOf;
  const total = measure(sum.total) || 1;
  const shareWord = byCost ? (sum.total.unpriced ? "known cost" : "cost") : "tokens";
  const head = el("div", { className: "usage-section-head" },
    el("h3", { id: "usage-breakdown", tabIndex: -1 }, "Breakdown"),
    toggleGroup("Usage breakdown", [["model", "Model"], ["time", sum.period.hourly ? "Hour" : "Day"]], prefs.breakdown, (breakdown) => setPrefs({ breakdown })));
  const rows = prefs.breakdown === "time"
    ? sum.byBucket.map((b, i) => ({ name: sum.period.list[i].long, totals: b.totals })).filter((r) => tokensOf(r.totals)).reverse()
    : [...sum.byModel].sort((a, b) => measure(b.totals) - measure(a.totals)).map((m) => ({ ...m, name: m.model }));
  const priced = (t) => (noPrice(t) ? el("span", { className: "muted" }, "Unpriced") : costText(t));
  const body = rows.length
    ? rows.map((r, i) => {
      const share = measure(r.totals) / total;
      // A row with no known price has no cost share, so it shows no share and no bar on the Cost tab.
      // A row with no known price, or a total known cost of 0, has no cost share.
      const hideShare = byCost && (noPrice(r.totals) || !costOf(sum.total));
      const name = r.provider
        ? modelButton(r, sum)
        : el("span", {}, r.name);
      return el("tr", {},
        el("td", { className: "muted" }, String(i + 1)),
        el("td", { className: "name-cell" },
          el("div", { className: "model-line" }, r.provider ? el("span", { className: "key", style: `background:${SERIES_FILL[r.provider]}`, title: PROVIDERS[r.provider] }) : null, name,
            r.provider ? el("span", { className: "muted fine" }, PROVIDERS[r.provider]) : null),
          // The Share column is hidden on a narrow screen, so the share shows under the name there (WCAG 1.4.10).
          hideShare ? null : el("span", { className: "muted fine narrow-only" }, `${percent(share)} of ${shareWord}`),
          hideShare ? null : el("span", { className: "bar thin", ariaHidden: "true" }, el("span", { style: `width:${share * 100}%;background:${r.provider ? SERIES_FILL[r.provider] : "var(--text)"}` }))),
        el("td", {}, priced(r.totals)),
        // The dash has a spoken text, so a screen reader does not say "en dash".
        el("td", { className: "wide-only" }, hideShare ? el("span", { ariaLabel: noPrice(r.totals) ? "No known price" : "No cost share", role: "img" }, "–") : percent(share)),
        el("td", {}, tokensText(tokensOf(r.totals))));
    })
    : [el("tr", {}, el("td", { colSpan: 5, className: "muted empty" }, "No activity in this window."))];
  return el("section", { className: "usage-section" }, head,
    el("div", { className: "table-wrap" },
      el("table", { className: "usage-table", ariaLabel: "Breakdown" },
        el("thead", {}, el("tr", {},
          el("th", { scope: "col" }, "#"),
          el("th", { scope: "col", className: "name-cell" }, prefs.breakdown === "time" ? (sum.period.hourly ? "Hour" : "Day") : "Model"),
          el("th", { scope: "col" }, "Cost"),
          el("th", { scope: "col", className: "wide-only" }, `Share of ${shareWord}`),
          el("th", { scope: "col" }, "Tokens"))),
        el("tbody", {}, ...body))));
}

// A focus key, so a redraw or a modal on top can find the same model button again.
function modelButton(r, sum) {
  const button = el("button", { type: "button", className: "link-button", onclick: () => modelDialog(r, sum) }, r.name);
  button.dataset.focusKey = `model:${r.provider}:${r.name}`;
  return button;
}

// One model in a dialog over the modal, as in T3 Code.
function modelDialog(m, sum) {
  const t = m.totals;
  const tokens = tokensOf(t);
  const cost = costOf(t);
  const unknown = noPrice(t);
  const input = t.uncached + t.cached + t.write;
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close (Esc)" }, icon("close"));
  const dialog = el("dialog", { className: "app-modal model-modal", ariaLabel: m.model },
    el("header", { className: "modal-head" },
      el("div", {},
        el("h2", {}, m.model),
        el("p", { className: "muted fine" }, `${PROVIDERS[m.provider]} · ${percent(tokens / (tokensOf(sum.total) || 1))} of tokens${unknown || !costOf(sum.total) ? "" : ` · ${percent(cost / costOf(sum.total))} of ${sum.total.unpriced ? "known cost" : "cost"}`}`)),
      close),
    el("div", { className: "modal-body" },
      el("dl", { className: "metrics" },
        metricBox(t.unpriced && !unknown ? "Known cost" : "Cost", unknown ? "Unpriced" : usd(cost)),
        metricBox("Tokens", tokensText(tokens)),
        // A rate from a partial cost would be too low, so it shows only when every token has a price.
        t.unpriced || !tokens ? null : metricBox("Per 1M tokens", usd((cost / tokens) * 1e6)),
        input ? metricBox("Cache hit", percent(t.cached / input)) : null),
      el("div", { className: "shares" },
        unknown ? null : shareBar(t.unpriced ? "Known cost by type" : "Cost by type", kindParts(t, true)),
        shareBar("Tokens by type", kindParts(t, false)),
        t.fastCost ? shareBar(t.unpriced ? "Known cost by speed" : "Cost by speed", [
          { label: "Standard", value: cost - t.fastCost, text: usd(cost - t.fastCost), tone: KIND_TONES[0] },
          { label: "Fast", value: t.fastCost, text: usd(t.fastCost), tone: KIND_TONES[1] },
        ]) : null),
      t.unpriced ? el("p", { className: "muted fine" }, `${whole.format(t.unpriced)} tokens have no known price in the LiteLLM price list.`) : null));
  close.onclick = () => dialog.close();
  // Esc closes this dialog only. The page under it must not also go up one page.
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  // A read can redraw the model button under this dialog, so the focus goes to its twin on close (WCAG 2.4.3).
  const back = returnTo(document.activeElement);
  dialog.addEventListener("close", () => {
    dialog.remove();
    setTimeout(() => {
      if (document.activeElement === document.body) back();
      // The model can be gone from the new period. The focus then goes to the Breakdown heading.
      if (document.activeElement === document.body) (document.getElementById("usage-breakdown") ?? document.querySelector('.usage-modal select[aria-label="Provider"]'))?.focus();
    });
  });
  // A press that starts and ends on the backdrop closes it. A text selection that ends there does not.
  let downOnBackdrop = false;
  dialog.addEventListener("pointerdown", (event) => (downOnBackdrop = event.target === dialog));
  dialog.addEventListener("click", (event) => {
    if (downOnBackdrop && event.target === dialog) dialog.close();
    downOnBackdrop = false;
  });
  document.body.append(dialog);
  dialog.showModal();
}

// --- The modal ----------------------------------------------------------------

let modal = null;

// tab: tokens, cost, limits, or skills. provider: the provider of the Skills tab.
export function openUsage({ tab, provider, onClose }) {
  const prefs = readPrefs();
  if (tab) prefs.metric = tab;
  if (modal?.dialog.open) {
    modal.prefs = { ...modal.prefs, ...(tab ? { metric: tab } : {}) };
    modal.provider = provider;
    modal.onClose = onClose;
    return modal.draw();
  }
  const body = el("div", { className: "modal-body" });
  const tools = el("div", { className: "modal-tools" });
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close (Esc)" }, icon("close"));
  const status = el("p", { className: "visually-hidden", role: "status" });
  // The page is inert under the modal, so notes from page controls, such as Count again, come here.
  const notes = el("p", { className: "visually-hidden", role: "status" });
  notes.dataset.announce = "";
  const dialog = el("dialog", { className: "app-modal usage-modal", ariaLabel: "Usage" },
    // Close comes before the tabs, so the keyboard order matches the narrow layout, where Close is on row 1.
    el("header", { className: "modal-head" }, el("h2", { id: "usage-title" }, "Usage"), close, tools),
    // The toast line is there from the start, so a screen reader hears its first message (WCAG 4.1.3).
    el("p", { className: "toast", role: "status" }),
    status,
    notes,
    body);
  modal = { dialog, prefs, provider, onClose, draw: null };
  let waited = false;
  let saidPriceError = null;
  let saidEmpty = null;
  const setPrefs = (patch) => {
    modal.prefs = { ...modal.prefs, ...patch };
    savePrefs(modal.prefs);
    draw();
  };

  function drawTools() {
    const p = modal.prefs;
    const tokenView = p.metric === "tokens" || p.metric === "cost";
    const refresh = el("button", { type: "button", className: "icon-button", ariaLabel: "Read the logs again", title: "Read the logs again" }, icon("sync"));
    refresh.classList.toggle("spinning", Boolean(reading));
    refresh.onclick = () => {
      status.textContent = "Reading the session logs again.";
      waited = true;
      load(true);
      draw();
    };
    const choose = el("select", { ariaLabel: "Provider" },
      ...[["all", "All providers"], ...SERIES_ORDER.map((id) => [id, PROVIDERS[id]])].map(([id, text]) => el("option", { value: id, selected: p.provider === id }, text)));
    choose.onchange = () => setPrefs({ provider: choose.value });
    // The tabs come first and the filters keep their space on every tab, so the tabs never move.
    // visibility: hidden also takes the filters out of the tab order and the accessibility tree.
    const filters = el("div", { className: "modal-filters" }, choose, toggleGroup("Usage period", PERIODS, p.days, (days) => setPrefs({ days })), refresh);
    filters.classList.toggle("idle", !tokenView);
    tools.replaceChildren(toggleGroup("Usage metric", METRICS, p.metric, (metric) => setPrefs({ metric })), filters);
  }

  // A redraw replaces the controls. keepFocus puts the focus on the same control in the new content (WCAG 2.4.3).
  function draw() {
    // A read can end after this modal closed. Its redraw then has nothing to draw.
    if (modal?.dialog !== dialog) return;
    const focused = document.activeElement;
    const wasInside = dialog.contains(focused);
    keepFocus(dialog, drawNow);
    // A read can remove the focused model, for example when it has no use in the period. The focus then goes
    // to the Breakdown heading, not to the page (WCAG 2.4.3). A moved twin comes into view.
    if (!wasInside || focused.isConnected) return;
    if (dialog.contains(document.activeElement)) document.activeElement.scrollIntoView({ block: "nearest" });
    // The empty view has no Breakdown heading. The Provider filter is then the place to go on from.
    else (document.getElementById("usage-breakdown") ?? dialog.querySelector('select[aria-label="Provider"]'))?.focus();
  }

  function drawNow() {
    drawTools();
    const p = modal.prefs;
    // The limit cards update themselves. A log read that ends while they show must not replace them,
    // or the focused reset control goes away (WCAG 2.4.3).
    if (p.metric === "limits" && body.dataset.metric === "limits") return;
    body.dataset.metric = p.metric;
    if (p.metric === "limits") return body.replaceChildren(...limitsSection());
    if (p.metric === "skills") return body.replaceChildren(...skillsUsage(draw, modal.provider));
    if (!data) {
      if (!reading && !readError) load(false);
      // The visible line is new on each draw. The status line stays, so a screen reader hears the error (WCAG 4.1.3).
      status.textContent = readError ? `Cannot read the session logs: ${readError}` : "Reading the session logs.";
      waited = !readError;
      return body.replaceChildren(readError
        ? el("p", { className: "warn" }, `Cannot read the session logs: ${readError}`)
        : el("p", { className: "muted" }, "Reading the session logs. The first read of a large log folder can take a minute."));
    }
    // The visible note says a read runs, so its start and its end are said too, also for the read after the saved counts.
    if (reading && !waited) status.textContent = "Reading the session logs again.";
    if (reading) waited = true;
    const sum = summary(p);
    const notes = [
      data.cached || reading ? el("p", { className: "meta" }, `Saved counts from ${new Date(data.readAt * 1000).toLocaleString()}.${reading ? " Reading the logs again." : ""}`) : null,
      readError ? el("p", { className: "warn" }, `Cannot read the logs again: ${readError}`) : null,
      data.priceError ? el("p", { className: "warn fine" }, `${data.pricesAt ? "Prices from the saved list" : "No prices"}: ${data.priceError}`) : null,
    ];
    const scroll = body.scrollTop;
    const tableOpen = body.querySelector(".chart-numbers")?.open;
    // With no use, one message replaces the chart, the totals, and the breakdown. The filters stay.
    const views = tokensOf(sum.total) === 0
      ? [el("p", { className: "muted usage-empty" }, "No activity for this provider and period. Choose another provider or a longer period.")]
      : [overview(sum, p.metric), totals(sum), breakdown(sum, p, setPrefs)];
    body.replaceChildren(...notes.filter(Boolean), ...views,
      el("p", { className: "meta" }, `From the Claude Code and Codex session logs on this computer. Costs are API estimates from the ${data.priceSource} price list${data.pricesAt ? `, read ${new Date(data.pricesAt * 1000).toLocaleDateString()}` : ""}. Plans bill differently.`));
    // The empty view has no table, so it opens only when there is one.
    const table = body.querySelector(".chart-numbers");
    if (tableOpen && table) table.open = true;
    body.scrollTop = scroll;
    // New notes that show now are said once, with the read result when there is one (WCAG 4.1.3):
    // a price warning, also from the saved counts, and an empty result for the chosen filter.
    const priceNote = data.priceError && data.priceError !== saidPriceError ? ` ${data.pricesAt ? "Prices from the saved list" : "No prices"}: ${data.priceError}.` : "";
    saidPriceError = data.priceError ?? null;
    const emptyKey = tokensOf(sum.total) === 0 ? `${p.provider}:${p.days}` : null;
    const emptyNote = emptyKey && emptyKey !== saidEmpty ? " No activity for this provider and period." : "";
    saidEmpty = emptyKey;
    if (reading) {
      if (priceNote || emptyNote) status.textContent = `Reading the session logs again.${priceNote}${emptyNote}`;
      return;
    }
    // The wait message goes away, so a screen reader hears that the read ended.
    const result = readError ? `Cannot read the logs again: ${readError}.` : waited ? "Read the session logs." : "";
    const said = `${result}${priceNote}${emptyNote}`.trim();
    if (said || !waited) status.textContent = said;
    waited = false;
  }

  modal.draw = draw;
  close.onclick = () => dialog.close();
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  // A press that starts and ends on the backdrop closes the modal. A text selection that ends there does not.
  let downOnBackdrop = false;
  dialog.addEventListener("pointerdown", (event) => (downOnBackdrop = event.target === dialog));
  dialog.addEventListener("click", (event) => {
    if (downOnBackdrop && event.target === dialog) dialog.close();
    downOnBackdrop = false;
  });
  // Go to closes before Usage opens, so its input is no place to return to. Its opener, the Go to button, is.
  const opener = document.activeElement;
  dialog.addEventListener("close", () => {
    dialog.remove();
    const done = modal.onClose;
    modal = null;
    done?.();
    setTimeout(() => {
      if (document.activeElement !== document.body) return;
      const back = opener?.isConnected && !opener.closest("#palette") && opener !== document.body ? opener : document.getElementById("palette-open");
      back?.focus();
    });
  });
  document.body.append(dialog);
  dialog.showModal();
  dialog.focus();
  draw();
}

export function closeUsage() {
  if (!modal) return;
  modal.onClose = null;
  modal.dialog.close();
}

export const usageOpen = () => Boolean(modal);

// The first read can take a while, so the page starts it before the modal opens.
export function prefetchTokens() {
  load(false);
}

// The 7-day sums for Welcome: the total, the providers with tokens, and the top model of each choice.
// Null until the first read answers.
export function weekUsage() {
  if (!data) return null;
  const all = summary({ days: 7, provider: "all" });
  const scopes = new Map([["all", all]]);
  for (const [id, t] of all.byProvider) if (tokensOf(t) > 0) scopes.set(id, summary({ days: 7, provider: id }));
  return new Map([...scopes].map(([id, sum]) => [id, {
    total: sum.total,
    top: [...sum.byModel].sort((a, b) => tokensOf(b.totals) - tokensOf(a.totals))[0] ?? null,
    // Tokens by model name, the most used first. A model that two providers serve counts once.
    models: [...sum.byModel.reduce((m, x) => m.set(x.model, (m.get(x.model) ?? 0) + tokensOf(x.totals)), new Map())]
      .map(([model, tokens]) => ({ model, tokens })).filter((m) => m.tokens > 0).sort((a, b) => b.tokens - a.tokens),
    // The tokens and the cost of each of the 7 days, the oldest first, and the weekly average of the 3 weeks before.
    days: sum.byBucket.map((b, i) => ({ at: sum.period.list[i].at, tokens: tokensOf(b.totals), cost: costOf(b.totals) })),
    before: weekAverage(id),
  }]));
}

// The weekly average tokens and cost of the 3 weeks before the last 7 days, from the 28-day rows. One light week
// then does not make a large change. Weeks before the first use do not count, so a new setup is not compared with
// empty weeks. `weeks` is how many weeks the average has: 0 to 3.
function weekAverage(provider) {
  const days = summary({ days: 28, provider }).byBucket.slice(0, 21);
  const weeks = [0, 7, 14].map((i) => days.slice(i, i + 7)).map((w) => ({
    tokens: w.reduce((n, b) => n + tokensOf(b.totals), 0),
    cost: w.reduce((n, b) => n + costOf(b.totals), 0),
  }));
  const used = weeks.slice(Math.max(0, weeks.findIndex((w) => w.tokens > 0)));
  if (!used.some((w) => w.tokens > 0)) return { tokens: 0, cost: 0, weeks: 0 };
  const avg = (key) => used.reduce((n, w) => n + w[key], 0) / used.length;
  return { tokens: avg("tokens"), cost: avg("cost"), weeks: used.length };
}
