import { el, icon, getJson, keepFocus, returnTo } from "./dom.js";
import { limitsSection, skillsUsage } from "./manage.js";

export const PROVIDERS = { claude: "Claude Code", codex: "Codex" };
const BAR_FILL = { claude: "var(--text)", codex: "url(#codex-stripes)" };
const SERIES_FILL = { claude: "var(--text)", codex: "repeating-linear-gradient(135deg, var(--muted) 0 2px, transparent 2px 4px)" };
const SERIES_ORDER = ["claude", "codex"];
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
  }
}

const compact = new Intl.NumberFormat(undefined, { notation: "compact", minimumSignificantDigits: 3, maximumSignificantDigits: 3 });
const whole = new Intl.NumberFormat();
export const tokensText = (n) => (Math.abs(n) < 1000 ? whole.format(Math.round(n)) : compact.format(n));
export function costText(t) {
  if (noPrice(t)) return "Unpriced";
  return t.unpriced ? `${usd(costOf(t))} known` : usd(costOf(t));
}

export const costAmount = (t) => usd(costOf(t));

export function noPrice(t) {
  return t.unpriced > 0 && t.unpriced >= tokensOf(t);
}

function usd(n) {
  const digits = n !== 0 && Math.abs(n) < 1 ? 2 : n >= 1000 ? 0 : 2;
  return new Intl.NumberFormat(undefined, { style: "currency", currency: "USD", minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
}
const percent = (n) => {
  const digits = n > 0 && n < 0.1 ? 1 : 0;
  return new Intl.NumberFormat(undefined, { style: "percent", minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
};

let data = null;
let reading = null;
let readError = null;

function load(fresh) {
  if (reading) return reading;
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
      if (data?.cached && !fresh) load(true);
      modal?.draw();
      document.dispatchEvent(new Event("whystack-tokens"));
    });
  return reading;
}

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
    index: (ms) => {
      const d = new Date(ms);
      return Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()) - first) / 86_400_000);
    },
  };
}

const emptyTotals = () => ({ uncached: 0, cached: 0, write: 0, output: 0, reasoning: 0, cost: [0, 0, 0, 0], fastCost: 0, savings: 0, unpriced: 0, unpricedCached: 0 });
export const tokensOf = (t) => t.uncached + t.cached + t.write + t.output;
const costOf = (t) => t.cost[0] + t.cost[1] + t.cost[2] + t.cost[3];
export const costValue = (t) => costOf(t);

function addRow(t, r) {
  const [, , , fast, uncached, cached, write, output, reasoning, cost, savings] = r;
  t.uncached += uncached;
  t.cached += cached;
  t.write += write;
  t.output += output;
  t.reasoning += reasoning;
  if (cost) {
    const parts = [uncached, cached, write, output];
    cost.forEach((c, i) => {
      if (c === null) t.unpriced += parts[i];
      else t.cost[i] += c;
    });
    if (cost[1] === null) t.unpricedCached += cached;
    if (fast) t.fastCost += cost.reduce((a, b) => a + (b ?? 0), 0);
    t.savings += savings ?? 0;
  } else {
    t.unpriced += uncached + cached + write + output;
    t.unpricedCached += cached;
  }
}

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

function toggleGroup(label, options, value, onPick) {
  return el("div", { className: "seg", role: "group", ariaLabel: label },
    ...options.map(([id, text]) => el("button", { type: "button", ariaPressed: String(id === value), onclick: () => onPick(id) }, text)));
}

function shareBar(label, parts) {
  const sum = parts.reduce((n, p) => n + p.value, 0);
  const shown = parts.filter((p) => p.value > 0);
  return el("div", { className: "share" },
    el("div", { className: "share-head" }, el("span", {}, label)),
    el("span", { className: "bar", role: "img", ariaLabel: `${label}: ${shown.map((p) => `${p.label} ${percent(p.value / sum)}`).join(", ") || "none"}` },
      ...shown.map((p) => el("span", { style: `width:${(p.value / sum) * 100}%;background:${p.tone}`, title: `${p.label}: ${p.text} (${percent(p.value / sum)})` }))),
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

function niceTop(n) {
  if (n <= 0) return 1;
  const step = 10 ** Math.floor(Math.log10(n));
  return [1, 2, 2.5, 5, 10].map((m) => m * step).find((v) => v >= n);
}

let chartWidth = 640;

function chart(sum, metric) {
  const value = (t) => (metric === "cost" ? costOf(t) : tokensOf(t));
  const text = (n) => (metric === "cost" ? usd(n) : tokensText(n));
  const n = sum.byBucket.length;
  const max = niceTop(Math.max(0, ...sum.byBucket.map((b) => value(b.totals))));
  const name = `${sum.period.hourly ? "Hourly" : "Daily"} ${metric === "cost" ? "cost" : "processed tokens"}`;
  const peak = sum.byBucket.reduce((best, b, i) => (value(b.totals) > value(sum.byBucket[best].totals) ? i : best), 0);
  const used = sum.byBucket.some((b) => tokensOf(b.totals) > 0);
  const flat = value(sum.byBucket[peak].totals) === 0;
  const partial = metric === "cost" && sum.total.unpriced > 0;
  const flatText = !used ? "No use in this period." : noPrice(sum.total) ? "No known price in this period."
    : partial ? "The known cost in this period is $0.00." : "The cost in this period is $0.00.";
  const peakText = flat ? flatText : `Highest ${partial ? "known cost " : ""}${text(value(sum.byBucket[peak].totals))}, ${sum.period.list[peak].long}.`;
  const cents = new Intl.NumberFormat(undefined, { style: "currency", currency: "USD" });
  const about = (t, exactly) => (metric !== "cost" ? (exactly ? whole.format(tokensOf(t)) : tokensText(tokensOf(t)))
    : noPrice(t) ? "Unpriced" : `${exactly ? cents.format(costOf(t)) : usd(costOf(t))}${t.unpriced ? " known" : ""}`);

  function plot(width) {
    const W = Math.max(240, Math.round(width)), H = 220, left = 56, bottom = 26, top = 12;
    const plotH = H - bottom - top, plotW = W - left - 4;
    const slot = plotW / n;
    const barW = Math.max(2, Math.min(28, slot * 0.7));
    const lines = [0, 0.5, 1].map((f) => {
      const y = top + plotH - f * plotH;
      return svg("g", {}, svg("line", { x1: left, x2: W, y1: y, y2: y, class: "grid-line" }), svg("text", { x: left - 6, y: y + 4, "text-anchor": "end", class: "axis" }, text(max * f)));
    });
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
  const table = el("details", { className: "more chart-numbers" },
    el("summary", {}, "Show the numbers as a table"),
    el("div", { className: "table-wrap", tabIndex: 0, role: "region", ariaLabel: `${name}, table` },
      el("table", { className: "numbers-table" },
        el("caption", { className: "visually-hidden" }, name),
        el("thead", {}, el("tr", {}, el("th", { scope: "col" }, sum.period.hourly ? "Hour" : "Day"), ...shown.map((p) => el("th", { scope: "col" }, PROVIDERS[p])), el("th", { scope: "col" }, "Total"))),
        el("tbody", {}, ...sum.byBucket.map((b, i) => el("tr", {},
          el("th", { scope: "row" }, sum.period.list[i].long),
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

function keyLine(items) {
  return el("p", { className: "share-key" }, ...items.map((item) => el("span", { className: "key-item" }, el("span", { className: "key", style: `background:${item.tone}` }), item.text)));
}

function overview(sum, metric) {
  const isCost = metric === "cost";
  const total = isCost ? costOf(sum.total) : tokensOf(sum.total);
  const providers = SERIES_ORDER.filter((p) => sum.byProvider.has(p));
  const sessions = `${whole.format(sum.sessions)} ${sum.sessions === 1 ? "session" : "sessions"}`;
  const unpriced = isCost && sum.total.unpriced > 0;
  const figure = isCost ? costText(sum.total).replace(/ known$/, "") : tokensText(total);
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
      const hideShare = byCost && (noPrice(r.totals) || !costOf(sum.total));
      const name = r.provider
        ? modelButton(r, sum)
        : el("span", {}, r.name);
      return el("tr", {},
        el("td", { className: "muted" }, String(i + 1)),
        el("td", { className: "name-cell" },
          el("div", { className: "model-line" }, r.provider ? el("span", { className: "key", style: `background:${SERIES_FILL[r.provider]}`, title: PROVIDERS[r.provider] }) : null, name,
            r.provider ? el("span", { className: "muted fine" }, PROVIDERS[r.provider]) : null),
          hideShare ? null : el("span", { className: "muted fine narrow-only" }, `${percent(share)} of ${shareWord}`),
          hideShare ? null : el("span", { className: "bar thin", ariaHidden: "true" }, el("span", { style: `width:${share * 100}%;background:${r.provider ? SERIES_FILL[r.provider] : "var(--text)"}` }))),
        el("td", {}, priced(r.totals)),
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

function modelButton(r, sum) {
  const button = el("button", { type: "button", className: "link-button", onclick: () => modelDialog(r, sum) }, r.name);
  button.dataset.focusKey = `model:${r.provider}:${r.name}`;
  return button;
}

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
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  const back = returnTo(document.activeElement);
  dialog.addEventListener("close", () => {
    dialog.remove();
    setTimeout(() => {
      if (document.activeElement === document.body) back();
      if (document.activeElement === document.body) (document.getElementById("usage-breakdown") ?? document.querySelector('.usage-modal select[aria-label="Provider"]'))?.focus();
    });
  });
  closeOnBackdrop(dialog);
  document.body.append(dialog);
  dialog.showModal();
}

function closeOnBackdrop(dialog) {
  let downOnBackdrop = false;
  dialog.addEventListener("pointerdown", (event) => (downOnBackdrop = event.target === dialog));
  dialog.addEventListener("click", (event) => {
    if (downOnBackdrop && event.target === dialog) dialog.close();
    downOnBackdrop = false;
  });
}

let modal = null;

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
  const notes = el("p", { className: "visually-hidden", role: "status" });
  notes.dataset.announce = "";
  const dialog = el("dialog", { className: "app-modal usage-modal", ariaLabel: "Usage" },
    el("header", { className: "modal-head" }, el("h2", { id: "usage-title" }, "Usage"), close, tools),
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
    const filters = el("div", { className: "modal-filters" }, choose, toggleGroup("Usage period", PERIODS, p.days, (days) => setPrefs({ days })), refresh);
    filters.classList.toggle("idle", !tokenView);
    tools.replaceChildren(toggleGroup("Usage metric", METRICS, p.metric, (metric) => setPrefs({ metric })), filters);
  }

  function draw() {
    if (modal?.dialog !== dialog) return;
    const focused = document.activeElement;
    const wasInside = dialog.contains(focused);
    keepFocus(dialog, drawNow);
    if (!wasInside || focused.isConnected) return;
    if (dialog.contains(document.activeElement)) document.activeElement.scrollIntoView({ block: "nearest" });
    else (document.getElementById("usage-breakdown") ?? dialog.querySelector('select[aria-label="Provider"]'))?.focus();
  }

  function drawNow() {
    drawTools();
    const p = modal.prefs;
    if (p.metric === "limits" && body.dataset.metric === "limits") return;
    body.dataset.metric = p.metric;
    if (p.metric === "limits") return body.replaceChildren(...limitsSection());
    if (p.metric === "skills") return body.replaceChildren(...skillsUsage(draw, modal.provider));
    if (!data) {
      if (!reading && !readError) load(false);
      status.textContent = readError ? `Cannot read the session logs: ${readError}` : "Reading the session logs.";
      waited = !readError;
      return body.replaceChildren(readError
        ? el("p", { className: "warn" }, `Cannot read the session logs: ${readError}`)
        : el("p", { className: "muted" }, "Reading the session logs. The first read of a large log folder can take a minute."));
    }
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
    const views = tokensOf(sum.total) === 0
      ? [el("p", { className: "muted usage-empty" }, "No activity for this provider and period. Choose another provider or a longer period.")]
      : [overview(sum, p.metric), totals(sum), breakdown(sum, p, setPrefs)];
    body.replaceChildren(...notes.filter(Boolean), ...views,
      el("p", { className: "meta" }, `From the Claude Code and Codex session logs on this computer. Costs are API estimates from the ${data.priceSource} price list${data.pricesAt ? `, read ${new Date(data.pricesAt * 1000).toLocaleDateString()}` : ""}. Plans bill differently.`));
    const table = body.querySelector(".chart-numbers");
    if (tableOpen && table) table.open = true;
    body.scrollTop = scroll;
    const priceNote = data.priceError && data.priceError !== saidPriceError ? ` ${data.pricesAt ? "Prices from the saved list" : "No prices"}: ${data.priceError}.` : "";
    saidPriceError = data.priceError ?? null;
    const emptyKey = tokensOf(sum.total) === 0 ? `${p.provider}:${p.days}` : null;
    const emptyNote = emptyKey && emptyKey !== saidEmpty ? " No activity for this provider and period." : "";
    saidEmpty = emptyKey;
    if (reading) {
      if (priceNote || emptyNote) status.textContent = `Reading the session logs again.${priceNote}${emptyNote}`;
      return;
    }
    const result = readError ? `Cannot read the logs again: ${readError}.` : waited ? "Read the session logs." : "";
    const said = `${result}${priceNote}${emptyNote}`.trim();
    if (said || !waited) status.textContent = said;
    waited = false;
  }

  modal.draw = draw;
  close.onclick = () => dialog.close();
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  closeOnBackdrop(dialog);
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

export function prefetchTokens() {
  load(false);
}

export function weekUsage() {
  if (!data) return null;
  const all = summary({ days: 7, provider: "all" });
  const scopes = new Map([["all", all]]);
  for (const [id, t] of all.byProvider) if (tokensOf(t) > 0) scopes.set(id, summary({ days: 7, provider: id }));
  return new Map([...scopes].map(([id, sum]) => [id, {
    total: sum.total,
    top: [...sum.byModel].sort((a, b) => tokensOf(b.totals) - tokensOf(a.totals))[0] ?? null,
    models: [...sum.byModel.reduce((m, x) => m.set(x.model, (m.get(x.model) ?? 0) + tokensOf(x.totals)), new Map())]
      .map(([model, tokens]) => ({ model, tokens })).filter((m) => m.tokens > 0).sort((a, b) => b.tokens - a.tokens),
    days: sum.byBucket.map((b, i) => ({ at: sum.period.list[i].at, tokens: tokensOf(b.totals), cost: costOf(b.totals) })),
    before: weekAverage(id),
  }]));
}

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
