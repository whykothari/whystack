// Update everything, as in T3 Code: the update button opens a dialog at once, checks under it, and asks first.
// After Update, the button shows the run, such as "Updating 1 of 3", and a click on it lists each item.
// The items update one at a time, as Homebrew lets only one install run at once.

import { el, icon, getJson, postJson, toast, returnTo } from "./dom.js";

let run = null;
const listeners = new Set();

export const currentRun = () => run;
export function onRun(listener) {
  listeners.add(listener);
}
const emit = () => listeners.forEach((listener) => listener(run));

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const versions = (item) => `${item.from ?? "?"} → ${item.to ?? "newest"}`;

// The last line of the installer output says the most about a failure.
const lastLine = (text) => (text ?? "").trim().split("\n").filter(Boolean).at(-1)?.slice(0, 300) ?? "";

export function elapsed(ms) {
  const s = Math.max(0, Math.round(ms / 1000));
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
}

async function updateOne(item) {
  item.status = "running";
  item.startedAt = Date.now();
  item.failure = null;
  emit();
  try {
    await postJson("api/updates/run", { id: item.id });
  } catch (error) {
    // An update that the Updates page started is the same job, so the run waits for it.
    if (!/updating already/.test(error.message)) {
      item.status = "failed";
      item.failure = error.message;
      emit();
      return;
    }
  }
  for (;;) {
    await sleep(2000);
    let job;
    try {
      job = (await getJson("api/updates/jobs")).jobs.find((j) => j.id === item.id);
    } catch {
      // The server can restart during an update. The run asks again.
      continue;
    }
    if (job?.state === "running") {
      emit();
      continue;
    }
    item.status = job?.state === "done" ? "done" : "failed";
    if (item.status === "failed") item.failure = lastLine(job?.output) || "The update failed.";
    emit();
    return;
  }
}

function report() {
  const done = run.items.filter((i) => i.status === "done");
  const failed = run.items.filter((i) => i.status === "failed");
  if (!failed.length) toast(`Updated ${done.map((i) => i.name).join(", ")}. Start new agent sessions to use the new versions.`);
  else toast(`${failed.length} of ${run.items.length} ${run.items.length === 1 ? "update" : "updates"} failed. Open the update button for the reason.`);
}

async function go(items, onDone) {
  run.finished = false;
  emit();
  for (const item of items) await updateOne(item);
  run.finished = true;
  emit();
  report();
  onDone?.();
}

function start(items, onDone) {
  run = {
    items: items.map((i) => ({ id: i.id, name: i.name, from: i.installed, to: i.latest, source: i.source, status: "waiting", startedAt: null, failure: null })),
    finished: false,
  };
  go(run.items, onDone);
}

export function retryFailed(onDone) {
  if (!run?.finished) return;
  const failed = run.items.filter((i) => i.status === "failed");
  for (const item of failed) item.status = "waiting";
  go(failed, onDone);
}

export function dismissRun() {
  if (run && !run.finished) return;
  run = null;
  emit();
}

// How each item gets new versions, as a noun, so a row says the same in each state.
function via(i) {
  if (i.outdated && !i.command) return "by hand";
  if (/updates itself/i.test(i.note ?? "") || i.source === "the app") return "itself";
  if (i.source === "unknown") return "unknown";
  return i.source;
}
const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
const cell = (...nodes) => el("span", { role: "cell" }, ...nodes);
const chip = (text) => el("span", { className: "kind-chip" }, text);
const kind = (i) => (i.kind === "app" ? "App" : "CLI");
const byName = (a, b) => a.name.localeCompare(b.name);
const COLUMNS = 4;

// The parts of a list: what whystack updates, what you update by hand, and the rest.
function sort(data) {
  const items = data?.items ?? [];
  const outdated = items.filter((i) => i.outdated);
  return {
    ready: outdated.filter((i) => i.command).sort(byName),
    byHand: outdated.filter((i) => !i.command).sort(byName),
    current: items.filter((i) => !i.outdated && i.installed),
    unknown: items.filter((i) => !i.outdated && !i.installed),
  };
}

function table(...rows) {
  return el("div", { className: "update-table", role: "table", ariaLabel: "Provider CLIs and apps" },
    el("div", { className: "update-line head", role: "row" },
      el("span", { role: "columnheader" }, "Name"),
      el("span", { role: "columnheader" }, "Version"),
      el("span", { role: "columnheader" }, "Updates via"),
      el("span", { role: "columnheader" }, el("span", { className: "visually-hidden" }, "Changelog"))),
    ...rows);
}

function group(text, lead = false) {
  const head = el("span", { role: "rowheader" }, text);
  head.setAttribute("aria-colspan", String(COLUMNS));
  return el("div", { className: `update-group${lead ? " act" : ""}`, role: "row" }, head);
}

// The maker's changelog opens in a new tab. The key lets a redraw put the focus back on it.
function changelogLink(name, url) {
  if (!url) return "";
  const link = el("a", { className: "changelog", href: url, target: "_blank", rel: "noopener noreferrer", ariaLabel: `${name} changelog (opens in a new tab)`, title: `${name} changelog` }, icon("history"), el("span", { className: "changelog-text" }, "Changelog"));
  link.dataset.focusKey = `changelog:${name}`;
  return link;
}

const line = (name, tag, version, how, url, lead = false) => el("div", { className: `update-line${lead ? " act" : ""}`, role: "row" },
  cell(el("span", { className: "update-name" }, name), chip(tag)),
  cell(version),
  cell(el("span", { className: "muted" }, how)),
  cell(changelogLink(name, url)));

// What changes: the old version, an arrow, and the new version in bold.
const change = (i) => el("span", { className: "mono" },
  el("span", { className: "muted" }, i.installed ?? "?"),
  el("span", { className: "update-arrow", ariaHidden: "true" }, " → "),
  el("span", { className: "visually-hidden" }, " to "),
  el("strong", {}, i.latest ?? "newest"));

const version = (v) => (v ? el("span", { className: "mono" }, v) : el("span", { className: "muted" }, "unknown"));

// One table for all: what to update first, then the version of whystack and of each other provider CLI and app.
function versionTable(data, parts) {
  const act = (i) => line(i.name, kind(i), change(i), via(i), i.changelog, true);
  const row = (i) => line(i.name, kind(i), version(i.installed), via(i), i.changelog);
  const rest = [...parts.current, ...parts.unknown];
  const clis = rest.filter((i) => i.kind !== "app").sort(byName);
  const apps = rest.filter((i) => i.kind === "app").sort(byName);
  return table(
    parts.ready.length ? group(`Ready to update (${parts.ready.length})`, true) : null,
    ...parts.ready.map(act),
    parts.byHand.length ? group(`Update by hand (${parts.byHand.length})`, true) : null,
    ...parts.byHand.map(act),
    data.whystack ? group("This app") : null,
    data.whystack ? line("whystack", "UI", version(data.whystack), "—", null) : null,
    clis.length ? group("Provider CLIs") : null,
    ...clis.map(row),
    apps.length ? group("Provider apps") : null,
    ...apps.map(row));
}

// Gray bars in the shape of the table, while the first check runs.
const placeholder = () => el("div", { className: "update-skeleton", ariaHidden: "true" },
  ...[0, 1, 2, 3].map(() => el("div", {}, el("span", {}), el("span", {}), el("span", {}))));

// The counts under the title. A part that is zero is left out.
function counts(parts) {
  const bits = [
    parts.ready.length && `${parts.ready.length} ready`,
    parts.byHand.length && `${parts.byHand.length} by hand`,
    parts.current.length && `${parts.current.length} up to date`,
    parts.unknown.length && `${parts.unknown.length} unknown`,
  ].filter(Boolean);
  return bits.join(" · ");
}

// The update dialog opens at once. It shows the last list it has, and checks again under it.
// known: the last list, or null. check(): a promise of the new list.
export function openUpdates(known, check, onDone) {
  let data = known;
  let phase = "checking";
  let failure = "";
  let open = true;
  const mark = el("span", { className: "update-mark" });
  const title = el("h2", { id: "update-title" });
  const sub = el("p", { className: "update-sub", id: "update-sub" });
  const body = el("div", { className: "modal-body" });
  const note = el("p", { className: "muted fine" }, "Agent sessions keep the old version until you start them again.");
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close" }, icon("close"));
  const again = el("button", { type: "button", className: "again" }, "Check again");
  const cancel = el("button", { type: "button" }, "Cancel");
  const confirm = el("button", { type: "button", className: "primary" }, "Update");
  const dialog = el("dialog", { className: "app-modal update-modal" },
    el("header", { className: "modal-head update-head" }, mark, el("div", { className: "update-head-text" }, title, sub), close),
    body,
    el("footer", { className: "modal-foot" }, again, note, cancel, confirm));
  dialog.setAttribute("aria-labelledby", "update-title");
  dialog.setAttribute("aria-describedby", "update-sub");

  function fill() {
    const parts = sort(data);
    const { ready, byHand } = parts;
    const checking = phase === "checking";
    const tone = phase === "failed" ? "warn" : checking || !data ? "idle" : ready.length ? "ready" : "done";
    mark.dataset.tone = tone;
    mark.classList.toggle("spinning", checking);
    mark.replaceChildren(icon(checking ? "sync" : tone === "warn" ? "warn" : tone === "ready" ? "download" : "check"));
    title.textContent = checking
      ? "Checking for updates"
      : phase === "failed"
        ? "Could not check for updates"
        : ready.length
          ? `Update ${plural(ready.length, "CLI or app", "CLIs and apps")}?`
          : byHand.length ? `${plural(byHand.length, "update", "updates")} to run by hand`
            : parts.unknown.length ? "No updates found" : "Everything is up to date";
    sub.textContent = phase === "failed"
      ? `${failure}.${data ? " The list is from the last check." : ""}`
      : checking
        ? data ? `Showing the last check: ${counts(parts)}.` : "Reading each provider CLI and app."
        : `${counts(parts)}.`;
    sub.classList.toggle("warn-text", phase === "failed");
    // A redraw keeps the focus on the same control when it is still there.
    const key = body.contains(document.activeElement) ? document.activeElement.dataset.focusKey : null;
    const hadFocus = body.contains(document.activeElement);
    body.setAttribute("aria-busy", String(checking));
    body.replaceChildren(...[
      data
        ? versionTable(data, parts)
        : checking ? placeholder() : el("p", { className: "update-empty muted" }, "No list yet. Check again when the problem is fixed."),
      el("p", { className: "fine" }, el("a", { href: "#/updates", onclick: () => dialog.close() }, "All provider CLIs and apps")),
    ]);
    if (hadFocus) (key && body.querySelector(`[data-focus-key="${CSS.escape(key)}"]`) || cancel).focus();
    // The footer has room for the note or for Check again, not both.
    note.hidden = !ready.length || phase === "failed";
    again.hidden = phase !== "failed";
    confirm.hidden = !ready.length;
    // The list can change when the check ends, so Update waits for it.
    confirm.disabled = checking;
    confirm.textContent = checking ? "Checking…" : ready.length > 1 ? `Update ${ready.length}` : "Update";
    cancel.textContent = ready.length ? "Cancel" : "Close";
    confirm.onclick = () => {
      dialog.close();
      start(ready, onDone);
    };
  }

  function recheck() {
    phase = "checking";
    fill();
    check().then(
      (fresh) => {
        data = fresh;
        phase = "ready";
      },
      (error) => {
        phase = "failed";
        failure = error.message;
      },
    ).then(() => open && fill());
  }

  close.onclick = () => dialog.close();
  cancel.onclick = () => dialog.close();
  again.onclick = () => {
    recheck();
    cancel.focus();
  };
  // Esc closes this dialog only. The page under it must not also go up one page.
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  // A press on the backdrop closes the dialog, as the Usage dialog does.
  dialog.addEventListener("click", (event) => event.target === dialog && dialog.close());
  const back = returnTo(document.activeElement);
  dialog.addEventListener("close", () => {
    open = false;
    dialog.remove();
    setTimeout(() => document.activeElement === document.body && back());
  });
  document.body.append(dialog);
  dialog.showModal();
  recheck();
  // Cancel takes the focus first, so a stray Enter does not change the computer.
  cancel.focus();
}

// The list of a run, in a popover over the update button.
export function runList(onDone) {
  if (!run) return [];
  const label = { waiting: "waiting", running: "updating", done: "done", failed: "failed" };
  const rows = run.items.map((item) => el("div", { className: "run-item" },
    el("div", { className: "run-line" },
      el("span", {}, item.name),
      el("span", { className: item.status === "failed" ? "run-failed" : "muted" },
        `${label[item.status]}${item.status === "running" ? ` ${elapsed(Date.now() - item.startedAt)}` : ""}`)),
    el("span", { className: "muted" }, versions(item)),
    item.failure ? el("span", { className: "muted run-failure" }, item.failure) : null));
  const failed = run.items.some((i) => i.status === "failed");
  const actions = run.finished
    ? el("div", { className: "run-actions" },
      failed ? el("button", { type: "button", className: "small", onclick: () => retryFailed(onDone) }, "Retry") : null,
      el("button", { type: "button", className: "small quiet", onclick: dismissRun }, "Dismiss"))
    : null;
  return [...rows, actions];
}

// The short state for the update button.
export function runLabel() {
  if (!run) return null;
  const total = run.items.length;
  const done = run.items.filter((i) => i.status === "done").length;
  const failed = run.items.filter((i) => i.status === "failed").length;
  if (!run.finished) {
    const at = run.items.findIndex((i) => i.status === "running" || i.status === "waiting") + 1;
    return { short: `Updating ${at} of ${total}`, long: `Updating ${at} of ${total}. Show each update`, icon: "sync", busy: true };
  }
  if (failed) return { short: `${failed} failed`, long: `${failed} of ${total} updates failed. Show why`, icon: "warn", busy: false };
  return { short: `Updated ${done}`, long: `Updated ${done} of ${total}. Show the list`, icon: "check", busy: false };
}

