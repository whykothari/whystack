import { getJson, store } from "./dom.js";
import { modal } from "./usagemodal.js";

const lines = (angle, width) => `repeating-linear-gradient(${angle}deg, var(--muted) 0 ${width}px, transparent ${width}px 4px)`;
const AGENTS = [
  { id: "claude", name: "Claude Code", tone: "var(--text)" },
  { id: "codex", name: "Codex", tone: lines(135, 2), path: "M0 0h2v4h-2z", turn: 45 },
  { id: "copilot", name: "GitHub Copilot", tone: "radial-gradient(circle, var(--muted) 1px, transparent 1.3px) 0 0 / 4px 4px", path: "M2 .8a1.2 1.2 0 1 0 .01 0z" },
  { id: "antigravity", name: "Antigravity", tone: lines(90, 2), path: "M0 0h2v4h-2z" },
  { id: "grok", name: "Grok Build", tone: lines(0, 2), path: "M0 0h4v2h-4z" },
  { id: "opencode", name: "OpenCode", tone: "var(--muted)" },
  { id: "pi", name: "Pi", tone: `${lines(45, 1)}, ${lines(135, 1)}`, path: "M0 0h4v1h-4zM0 1h1v3h-1z", turn: 45 },
];
const byAgent = (value) => Object.fromEntries(AGENTS.map((a) => [a.id, value(a)]));
export const PROVIDERS = byAgent((a) => a.name);
export const SERIES_ORDER = AGENTS.map((a) => a.id);
export const SERIES_FILL = byAgent((a) => a.tone);
export const BAR_FILL = byAgent((a) => (a.path ? `url(#bar-${a.id})` : a.tone));
export const BAR_PATTERNS = AGENTS.filter((a) => a.path);
export const KIND_TONES = [
  "var(--text)",
  "repeating-linear-gradient(135deg, var(--text) 0 2px, transparent 2px 4px)",
  "radial-gradient(circle, var(--muted) 1px, transparent 1.3px) 0 0 / 3px 3px",
  "var(--muted)",
];
export const METRICS = [["tokens", "Tokens"], ["cost", "Cost"], ["limits", "Limits"], ["skills", "Skills and tools"]];
export const PERIODS = [[1, "24h"], [7, "7d"], [30, "30d"]];
const PREFS_KEY = "whystack-ui.usage";
export function readPrefs() {
  try {
    return { metric: "tokens", days: 7, breakdown: "model", provider: "all", ...JSON.parse(localStorage.getItem(PREFS_KEY)) };
  } catch {
    return { metric: "tokens", days: 7, breakdown: "model", provider: "all" };
  }
}
export const savePrefs = (prefs) => store(PREFS_KEY, JSON.stringify(prefs));
const compact = new Intl.NumberFormat(undefined, { notation: "compact", minimumSignificantDigits: 3, maximumSignificantDigits: 3 });
export const whole = new Intl.NumberFormat();
export const tokensText = (n) => (Math.abs(n) < 1000 ? whole.format(Math.round(n)) : compact.format(n));
export function costText(t) {
  if (noPrice(t)) return "Unpriced";
  return t.unpriced ? `${usd(costOf(t))} known` : usd(costOf(t));
}
export const costAmount = (t) => usd(costOf(t));
export function noPrice(t) {
  return t.unpriced > 0 && t.unpriced >= tokensOf(t);
}
export function usd(n) {
  const digits = n !== 0 && Math.abs(n) < 1 ? 2 : n >= 1000 ? 0 : 2;
  return new Intl.NumberFormat(undefined, { style: "currency", currency: "USD", minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
}
export const percent = (n) => {
  const digits = n > 0 && n < 0.1 ? 1 : 0;
  return new Intl.NumberFormat(undefined, { style: "percent", minimumFractionDigits: digits, maximumFractionDigits: digits }).format(n);
};
export let data = null;
export let reading = null;
export let readError = null;
export function load(fresh) {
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
export function buckets(days) {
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
export const emptyTotals = () => ({ uncached: 0, cached: 0, write: 0, output: 0, reasoning: 0, cost: [0, 0, 0, 0], fastCost: 0, savings: 0, unpriced: 0, unpricedCached: 0 });
export const tokensOf = (t) => t.uncached + t.cached + t.write + t.output;
export const costOf = (t) => t.cost[0] + t.cost[1] + t.cost[2] + t.cost[3];
export const costValue = (t) => costOf(t);
export function addRow(t, r) {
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
