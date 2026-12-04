import { el, icon, announce, shortVersion } from "./dom.js";
import { readUpdates } from "./manage.js";
import { currentRun, onRun, onCheckVersions, resumeRun, updatedSoFar } from "./updaterun.js";
import { stableHtml, tickElapsed } from "./updaterows.js";
import { openUpdates, runLabel, runList } from "./updatepane.js";

const DISMISS_KEY = "whystack-ui.updates-dismissed";

function dismissed() {
  try {
    return localStorage.getItem(DISMISS_KEY);
  } catch {
    return null;
  }
}

function dismiss(key) {
  try {
    localStorage.setItem(DISMISS_KEY, key);
  } catch {}
}

const keyOf = (outdated) => outdated.map((i) => `${i.id}@${i.latest}`).sort().join(",");

export function setupFooter({ onUsage }) {
  const foot = document.getElementById("side-foot");
  const pill = document.getElementById("update-pill");
  const usageButton = document.getElementById("usage-open");
  const button = document.getElementById("update-check");
  let data = null;
  let checkedAt = null;
  let checking = false;
  let justChecked = false;
  let failed = null;
  let pending = null;
  let pendingFresh = false;

  const outdated = () => data?.items.filter((i) => i.outdated) ?? [];
  const fresh = (early) => {
    if (pending && !pendingFresh) pending.then(() => !failed && data && early?.(data, checkedAt));
    return freshCheck();
  };
  const freshCheck = () => check(true).then(() => {
    if (failed) throw Object.assign(new Error(failed), { data, at: checkedAt });
    return data;
  });
  const open = () => openUpdates(data, fresh, () => check(true), checkedAt);
  onCheckVersions(() => check(true));
  const pop = el("div", { className: "update-pop", id: "update-pop", popover: "auto", role: "dialog", ariaLabel: "Updates" });
  document.body.append(pop);
  const drawPop = () => {
    const key = pop.contains(document.activeElement) ? document.activeElement.dataset.focusKey : null;
    const next = el("div", {}, el("p", { className: "pop-title", tabIndex: -1, dataset: { focusKey: "title" } }, "Updates"), ...runList(() => check(true)));
    if (stableHtml(pop.innerHTML) === stableHtml(next.innerHTML)) return tickElapsed(pop);
    pop.replaceChildren(...next.childNodes);
    if (!key) return;
    const find = (k) => pop.querySelector(`[data-focus-key="${CSS.escape(k)}"]`);
    (find(key) || find(key.replace(/^(retry|copy):/, "row:")) || find("title"))?.focus();
  };
  const place = () => {
    if (!matchMedia("(max-width: 720px)").matches) {
      pop.style.removeProperty("top");
      pop.style.removeProperty("max-height");
      return;
    }
    const below = Math.round(button.getBoundingClientRect().bottom + 8);
    pop.style.setProperty("top", `${below}px`);
    pop.style.setProperty("max-height", `calc(100dvh - ${below + 12}px)`);
  };
  pop.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    drawPop();
    place();
  });
  pop.addEventListener("toggle", (event) => event.newState === "open" && pop.querySelector(".pop-title")?.focus());
  addEventListener("resize", () => pop.matches(":popover-open") && place());
  pop.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    event.preventDefault();
    pop.hidePopover();
    button.focus();
  });
  addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !pop.matches(":popover-open")) return;
    event.preventDefault();
    pop.hidePopover();
    button.focus();
  }, true);
  let saidKey = "";

  function drawRun(state) {
    button.ariaLabel = state.long;
    button.title = state.long;
    button.ariaBusy = String(state.busy);
    button.popoverTargetElement = pop;
    button.classList.remove("has-update");
    button.classList.toggle("spinning", state.busy);
    const bar = state.busy ? el("progress", { className: "run-bar", max: state.total, value: state.done, ariaHidden: "true" }) : null;
    button.classList.toggle("running", state.busy);
    const compact = state.compact ? el("span", { className: "run-compact", ariaHidden: "true" }, state.compact) : null;
    button.replaceChildren(...[icon(state.icon), el("span", { className: "foot-label", ariaHidden: "true" }, state.short), compact, bar].filter(Boolean));
    if (state.sayKey && state.sayKey !== saidKey) {
      saidKey = state.sayKey;
      announce(state.say);
    }
    if (!state.busy) saidKey = "";
    pill.hidden = true;
  }

  function draw() {
    const state = runLabel();
    if (state) return drawRun(state);
    button.popoverTargetElement = null;
    button.classList.remove("running");
    if (pop.matches(":popover-open")) pop.hidePopover();
    const out = outdated();
    const label = checking
      ? "Checking for updates"
      : failed
        ? `Not checked. Cannot check for updates: ${failed}. Try again`
        : out.length
        ? `${out.length} ${out.length === 1 ? "update" : "updates"}. Show ${out.length === 1 ? "it" : "them"}`
        : justChecked ? "Up to date. Show the list" : "Check for updates";
    button.ariaLabel = label;
    const runs = out.filter((i) => i.command).sort((a, b) => a.name.localeCompare(b.name));
    const byHand = out.length - runs.length;
    const preview = [...runs.map((i) => `${i.name} ${shortVersion(i.installed) ?? "?"} → ${shortVersion(i.latest)}`), byHand ? `${byHand} more to do by hand` : ""].filter(Boolean).join("\n");
    button.title = out.length && !checking && !failed ? `${label}\n${preview}` : label;
    button.ariaBusy = String(checking);
    button.classList.toggle("has-update", out.length > 0 && !checking);
    button.classList.toggle("spinning", checking);
    const short = checking ? "Checking" : failed ? "Not checked" : out.length ? `${out.length} ${out.length === 1 ? "update" : "updates"}` : justChecked ? "Up to date" : "Updates";
    button.replaceChildren(icon(checking ? "sync" : failed ? "warn" : out.length ? "download" : justChecked ? "check" : "sync"), el("span", { className: "foot-label", ariaHidden: "true" }, short));
    const key = keyOf(out);
    if (!out.length || checking || dismissed() === key) {
      pill.hidden = true;
      return;
    }
    const text = out.length === 1 ? `${out[0].name} ${shortVersion(out[0].latest)} is out` : `${out.length} provider updates are out`;
    const main = el("button", { type: "button", className: "pill-main", onclick: open }, icon("download"), el("span", {}, text));
    const close = el("button", { type: "button", className: "pill-close", ariaLabel: "Dismiss the update notice", title: "Dismiss" }, icon("close"));
    close.onclick = () => {
      dismiss(key);
      draw();
      button.focus();
    };
    pill.replaceChildren(main, close);
    pill.hidden = false;
  }

  function check(fresh) {
    if (pending && (pendingFresh || !fresh)) return pending;
    const job = (pending ?? Promise.resolve()).then(() => checkNow(fresh));
    pending = job;
    pendingFresh = fresh;
    job.finally(() => pending === job && (pending = null));
    return job;
  }

  async function checkNow(fresh) {
    checking = true;
    failed = null;
    draw();
    try {
      let timer;
      const late = new Promise((_, reject) => { timer = setTimeout(() => reject(new Error("the server gave no reply in 90 seconds, but it must reply in 60")), 90000); });
      const read = await Promise.race([readUpdates(fresh), late]).finally(() => clearTimeout(timer));
      if (!Array.isArray(read?.items)) throw new Error("the update check gave no list");
      const same = (i) => `${i.id}\n${i.path ?? ""}`;
      const before = new Map((data?.items ?? []).map((i) => [same(i), i.installed ?? i.lastKnown]));
      data = { ...read, items: read.items.map((i) => (!i.installed && before.get(same(i)) ? { ...i, lastKnown: before.get(same(i)) } : i)) };
      if (fresh || !checkedAt) checkedAt = Date.now();
      justChecked = fresh && outdated().length === 0;
      if (fresh && !document.querySelector(".update-modal[open]")) announce(outdated().length ? `${outdated().length} provider updates are out.` : "No provider updates are out.");
    } catch (error) {
      failed = error.message;
      if (fresh && !document.querySelector(".update-modal[open]")) announce(`Cannot check for updates: ${error.message}`);
    }
    checking = false;
    draw();
    if (justChecked) {
      setTimeout(() => {
        justChecked = false;
        draw();
      }, 10000);
    }
  }

  let updatedSeen = updatedSoFar();
  onRun(() => {
    if (updatedSoFar() > updatedSeen) {
      updatedSeen = updatedSoFar();
      check(true);
    }
    draw();
    if (pop.matches(":popover-open")) {
      if (currentRun()) drawPop();
      else {
        pop.hidePopover();
        button.focus();
      }
    }
  });

  button.onclick = () => {
    if (!currentRun()) open();
  };
  usageButton.onclick = onUsage;
  usageButton.replaceChildren(icon("chart"), el("span", { className: "foot-label", ariaHidden: "true" }, "Usage"));
  foot.hidden = false;
  check(false);
  resumeRun(() => check(true));
}
