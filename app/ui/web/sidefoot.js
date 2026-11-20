// The sidebar footer, as in T3 Code: a Usage button on the left and a small update button at the
// bottom right. When a provider CLI or app has an update, a pill above them says so.

import { el, icon, announce } from "./dom.js";
import { readUpdates } from "./manage.js";
import { openUpdates, currentRun, onRun, runLabel, runList } from "./updaterun.js";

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
  let checking = false;
  let justChecked = false;
  let failed = null;
  let pending = null;
  let pendingFresh = false;

  const outdated = () => data?.items.filter((i) => i.outdated) ?? [];
  // The dialog opens at once with the last list, and checks again under it.
  const fresh = () => check(true).then(() => {
    if (failed) throw new Error(failed);
    return data;
  });
  const open = () => openUpdates(data, fresh, () => check(true));
  // The list of a run opens over the button, as the capsule popover does in T3 Code.
  const pop = el("div", { className: "update-pop", id: "update-pop", popover: "auto", role: "dialog", ariaLabel: "Updates" });
  document.body.append(pop);
  const drawPop = () => pop.replaceChildren(el("p", { className: "pop-title" }, "Updates"), ...runList(() => check(true)));
  pop.addEventListener("beforetoggle", (event) => event.newState === "open" && drawPop());

  function drawRun(state) {
    button.ariaLabel = state.long;
    button.title = state.long;
    button.ariaBusy = String(state.busy);
    // The browser opens and closes the list from the button, and says whether it is open.
    button.popoverTargetElement = pop;
    button.classList.remove("has-update");
    button.classList.toggle("spinning", state.busy);
    button.replaceChildren(icon(state.icon), el("span", { className: "foot-label", ariaHidden: "true" }, state.short));
    pill.hidden = true;
  }

  function draw() {
    const state = runLabel();
    if (state) return drawRun(state);
    button.popoverTargetElement = null;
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
    button.title = label;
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
    const text = out.length === 1 ? `${out[0].name} ${out[0].latest} is out` : `${out.length} provider updates are out`;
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
      data = await readUpdates(fresh);
      justChecked = fresh && outdated().length === 0;
      // The label changes in place, which a screen reader does not read, so the result is said too (WCAG 4.1.3).
      if (fresh) announce(outdated().length ? `${outdated().length} provider updates are out.` : "No provider updates are out.");
    } catch (error) {
      // The failure stays on the button until the next check, so it does not go away before you read it.
      failed = error.message;
      if (fresh) announce(`Cannot check for updates: ${error.message}`);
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

  onRun(() => {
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
}
