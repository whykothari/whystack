import { closeOnBackdrop, el, icon, keepFocus } from "./dom.js";
import { limitsSection, skillsUsage } from "./usage.js";
import { data, load, METRICS, PERIODS, PROVIDERS, readError, reading, readPrefs, savePrefs, SERIES_ORDER, tokensOf } from "./usagedata.js";
import { breakdown, overview, summary, toggleGroup, totals } from "./usagechart.js";

export let modal = null;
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
      ...[["all", "All providers"], ...SERIES_ORDER.filter((id) => id === p.provider || data?.rows.some((r) => r[1] === id)).map((id) => [id, PROVIDERS[id]])].map(([id, text]) => el("option", { value: id, selected: p.provider === id }, text)));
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
      el("p", { className: "meta" }, `From the session logs on this computer. Cursor and VS Code keep no token counts here. GitHub Copilot writes its counts when a session ends. Costs are API estimates from the ${data.priceSource} price list${data.pricesAt ? `, read ${new Date(data.pricesAt * 1000).toLocaleDateString()}` : ""}. Plans bill differently.`));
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
