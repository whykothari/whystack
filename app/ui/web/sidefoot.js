// The sidebar footer, as in T3 Code: a Usage button on the left and a small update button at the
// bottom right. When a provider CLI or app has an update, a pill above them says so.

import { el, icon, announce, shortVersion } from "./dom.js";
import { readUpdates } from "./manage.js";
import { openUpdates, currentRun, onRun, runLabel, runList, resumeRun, stableHtml, tickElapsed, updatedSoFar } from "./updaterun.js";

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
  } catch {
    // Storage can be off. The pill then shows again after a reload.
  }
}

// One key per set of updates, so a new version shows the pill again after a dismiss.
const keyOf = (outdated) => outdated.map((i) => `${i.id}@${i.latest}`).sort().join(",");

export function setupFooter({ onUsage }) {
  const foot = document.getElementById("side-foot");
  const pill = document.getElementById("update-pill");
  const usageButton = document.getElementById("usage-open");
  const button = document.getElementById("update-check");
  let data = null;
  // When the list was read, so the dialog can say how old it is.
  let checkedAt = null;
  let checking = false;
  let justChecked = false;
  let failed = null;
  let pending = null;
  let pendingFresh = false;

  const outdated = () => data?.items.filter((i) => i.outdated) ?? [];
  // The dialog opens at once with the last list, and checks again under it.
  // If the startup read is still open, its list goes to the dialog as soon as it arrives.
  const fresh = (early) => {
    if (pending && !pendingFresh) pending.then(() => !failed && data && early?.(data, checkedAt));
    return freshCheck();
  };
  const freshCheck = () => check(true).then(() => {
    // A failed check still hands over the last good list, such as the one the startup check read.
    if (failed) throw Object.assign(new Error(failed), { data, at: checkedAt });
    return data;
  });
  const open = () => openUpdates(data, fresh, () => check(true), checkedAt);
  // The list of a run opens over the button, as the capsule popover does in T3 Code.
  const pop = el("div", { className: "update-pop", id: "update-pop", popover: "auto", role: "dialog", ariaLabel: "Updates" });
  document.body.append(pop);
  // A redraw that changes nothing keeps the list as it is, so a text selection survives the poll.
  // A redraw keeps the focus on the same control. A Retry that went away gives the focus to its row.
  const drawPop = () => {
    const key = pop.contains(document.activeElement) ? document.activeElement.dataset.focusKey : null;
    const next = el("div", {}, el("p", { className: "pop-title", tabIndex: -1, dataset: { focusKey: "title" } }, "Updates"), ...runList(() => check(true)));
    // The time of a running update does not count as a change, so a Cancel button stays put between polls.
    if (stableHtml(pop.innerHTML) === stableHtml(next.innerHTML)) return tickElapsed(pop);
    pop.replaceChildren(...next.childNodes);
    if (!key) return;
    const find = (k) => pop.querySelector(`[data-focus-key="${CSS.escape(k)}"]`);
    (find(key) || find(key.replace(/^(retry|copy):/, "row:")) || find("title"))?.focus();
  };
  // On a narrow screen the top bar can wrap, so the list opens below the measured bottom of the button and never covers it.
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
  // The list takes the focus when it opens, so Tab moves through its rows and not past them.
  pop.addEventListener("toggle", (event) => event.newState === "open" && pop.querySelector(".pop-title")?.focus());
  addEventListener("resize", () => pop.matches(":popover-open") && place());
  // Escape closes only the list and gives the focus back to the button, so the page behind does not also act on it.
  pop.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    event.preventDefault();
    pop.hidePopover();
    button.focus();
  });
  // Escape with the focus on the button closes the list first, so the page does not also go up one level.
  addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !pop.matches(":popover-open")) return;
    event.preventDefault();
    pop.hidePopover();
    button.focus();
  }, true);
  // The status line says each new item of the run once.
  let saidKey = "";

  function drawRun(state) {
    button.ariaLabel = state.long;
    button.title = state.long;
    button.ariaBusy = String(state.busy);
    // The browser opens and closes the list from the button, and says whether it is open.
    button.popoverTargetElement = pop;
    button.classList.remove("has-update");
    button.classList.toggle("spinning", state.busy);
    // During a run the button grows a bar that fills as items finish, as the T3 Code button does.
    const bar = state.busy ? el("progress", { className: "run-bar", max: state.total, value: state.done, ariaHidden: "true" }) : null;
    button.classList.toggle("running", state.busy);
    // A narrow screen hides the label, so a short count or state shows in its place.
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
    // A hover shows what Update would run, as T3 Code does. Updates to do by hand are not in the run, so they are only counted.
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

  // One check runs at a time. A click joins the check that runs, or waits for it and then checks again.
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
      // The server stops its check after 60 seconds. A reply that never comes ends here, so the dialog does not wait for ever.
      let timer;
      const late = new Promise((_, reject) => { timer = setTimeout(() => reject(new Error("the update check got no reply in 90 seconds")), 90000); });
      const read = await Promise.race([readUpdates(fresh), late]).finally(() => clearTimeout(timer));
      // A reply with no item list is a failed check, so it does not replace the last good list with an empty one.
      if (!Array.isArray(read?.items)) throw new Error("the update check gave no list");
      // A version that this check could not read keeps the one an earlier check read, as "Last known".
      // The match uses the ID and the path, so a reused ID for another app does not give its version.
      const same = (i) => `${i.id}\n${i.path ?? ""}`;
      const before = new Map((data?.items ?? []).map((i) => [same(i), i.installed ?? i.lastKnown]));
      data = { ...read, items: (read.items ?? []).map((i) => (!i.installed && before.get(same(i)) ? { ...i, lastKnown: before.get(same(i)) } : i)) };
      // A read that is not fresh can give the list that the page has already, from an earlier time.
      if (fresh || !checkedAt) checkedAt = Date.now();
      justChecked = fresh && outdated().length === 0;
      // The label changes in place, which a screen reader does not read, so the result is said too (WCAG 4.1.3).
      // An open update dialog says the result itself.
      if (fresh && !document.querySelector(".update-modal[open]")) announce(outdated().length ? `${outdated().length} provider updates are out.` : "No provider updates are out.");
    } catch (error) {
      // The failure stays on the button until the next check, so it does not go away before you read it.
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

  // Each item that updates reads the list again, so the count and the pill drop at once.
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
    // During a run, the browser opens the list of the run from the button.
    if (!currentRun()) open();
  };
  usageButton.onclick = onUsage;
  usageButton.replaceChildren(icon("chart"), el("span", { className: "foot-label", ariaHidden: "true" }, "Usage"));
  foot.hidden = false;
  check(false);
  // The server keeps the update queue, so after a reload the button shows the run again and checks when it ends.
  resumeRun(() => check(true));
}
