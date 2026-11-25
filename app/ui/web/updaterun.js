// Update everything, as in T3 Code: the update button opens a dialog at once, checks under it, and asks first.
// After Update, the button shows the run, such as "Updating 1 of 3", and a click on it lists each item.
// The server keeps one lane per installer. Lanes run at the same time, and the items of one lane run
// one at a time, so two Homebrew or npm installs never collide. An Update during a run adds to the run.

import { el, icon, getJson, postJson, toast, returnTo, shortVersion, versionText } from "./dom.js";

let run = null;
const listeners = new Set();

export const currentRun = () => run;
export function onRun(listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
const emit = () => listeners.forEach((listener) => listener(run));

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const versions = (item) => `${shortVersion(item.from) ?? "?"} → ${shortVersion(item.to) ?? "newest"}`;
const ACTIVE = new Set(["queued", "running"]);
const ENDED = new Set(["done", "failed", "cancelled"]);

// The last error line of the installer output says the most about a failure, else its last line.
// A footer such as "See the log for details" comes after the error, so the error line goes first.
const lastLine = (text) => {
  const lines = (text ?? "").trim().split("\n").map((l) => l.trim()).filter(Boolean);
  return (lines.findLast((l) => /^(error|fatal)\b|\berror:/i.test(l)) ?? lines.at(-1))?.slice(0, 300) ?? "";
};

// The failed jobs that the server kept, by item id, so a reload of the page still shows each reason.
let saved = new Map();
const loadSaved = (onDone) => getJson("api/updates/jobs").then((r) => {
  saved = new Map(r.jobs.filter((j) => j.state === "failed").map((j) => [j.id, lastLine(j.output) || "The update failed."]));
  follow(r.jobs, onDone);
}, () => {});

export function elapsed(ms) {
  const s = Math.max(0, Math.round(ms / 1000));
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
}

// The run ends when each of its items ends. Then each page that asked for an update reads the new versions.
function settle() {
  if (!run || run.finished || !run.items.every((i) => ENDED.has(i.status))) return;
  run.finished = true;
  emit();
  // The toast names only the items of this pass, so a Retry does not list the earlier results again.
  const items = run.items.filter((i) => i.pass && i.status !== "cancelled");
  run.items.forEach((i) => { i.pass = false; });
  const failed = items.filter((i) => i.status === "failed").length;
  if (items.length) toast(failed ? `${failed} of ${items.length} ${items.length === 1 ? "update" : "updates"} failed. Point at Retry to see the reason.` : `Updated ${items.map((i) => i.name).join(", ")}. Start new agent sessions to use the new versions.`);
  run.done.forEach((done) => done());
  run.done.clear();
}

// The server is on this computer, so the run asks it about the job every 2 seconds until the job ends.
// post: false follows a job that the server has already, such as after a page reload.
async function track(item, post = true) {
  item.failure = null;
  item.output = "";
  emit();
  if (post) {
    // The POSTs go one after another, so the server queues a lane in the order of the list.
    const send = posting.then(() => postJson("api/updates/run", { id: item.id }));
    posting = send.catch(() => {});
    try {
      await send;
    } catch (error) {
      // An update that another page started is the same job, so the run follows it.
      // Only this error means that: "ChatGPT is at 1.2 already" is a real refusal with its own reason.
      if (!/is updating already/.test(error.message)) {
        item.status = "failed";
        item.failure = error.message;
        emit();
        settle();
        return;
      }
    }
  }
  for (;;) {
    // A server restart during an update only skips a poll.
    const job = await getJson("api/updates/jobs").then((r) => r.jobs.find((j) => j.id === item.id), () => "skip");
    // A cancel on this page ends the item at once, so a late poll does not bring it back.
    if (item.status === "cancelled") break;
    if (job !== "skip" && ACTIVE.has(job?.state)) {
      item.status = job.state;
      item.seen = true;
      item.startedAt = job.started || null;
    }
    if (job === "skip" || ACTIVE.has(job?.state)) {
      emit();
      await sleep(2000);
      continue;
    }
    item.status = job?.state === "done" || job?.state === "cancelled" ? job.state : "failed";
    if (item.status === "done") updatedCount += 1;
    if (!job) item.failure = "whystack has no record of this update. Check again to read the installed version.";
    if (job?.state === "failed") {
      item.output = job.output ?? "";
      item.failure = lastLine(job.output) || "The update failed.";
    }
    break;
  }
  emit();
  settle();
}

// The last POST of a run. The next one waits for it.
let posting = Promise.resolve();

// The number of items that updated since the page loaded. Each list reads the new versions when it grows,
// so an updated item leaves the update list at once and not only when the whole run ends.
let updatedCount = 0;
export const updatedSoFar = () => updatedCount;

const fresh = () => ({ items: [], finished: false, done: new Set() });
const entry = (i, status = "queued") => ({ id: i.id, name: i.name, from: i.installed ?? null, to: i.latest ?? null, command: i.command ?? null, status, startedAt: null, failure: null, pass: true, seen: false });

// Adds items to the run. An item that waits or runs already stays as it is.
// onDone runs once, when the whole run ends.
export function enqueue(items, onDone) {
  if (!run || run.finished) run = fresh();
  if (onDone) run.done.add(onDone);
  for (const i of items) {
    if (run.items.some((r) => r.id === i.id && ACTIVE.has(r.status))) continue;
    run.items = run.items.filter((r) => r.id !== i.id);
    const item = entry(i);
    run.items.push(item);
    track(item);
  }
  emit();
}

// The server keeps the queue, so a reload of the page follows the jobs that wait or run.
// An install from the Providers page has its own progress there, so the run leaves it out.
function follow(jobs, onDone) {
  const active = jobs.filter((j) => ACTIVE.has(j.state) && !j.id.startsWith("install:"));
  if (!active.length) return emit();
  if (!run || run.finished) run = fresh();
  if (onDone) run.done.add(onDone);
  for (const j of active) {
    // An item that ended here can run again from another tab or page, so the new job replaces the old result.
    const old = run.items.find((r) => r.id === j.id);
    if (old && ACTIVE.has(old.status)) continue;
    if (old) run.items = run.items.filter((r) => r !== old);
    const item = entry({ id: j.id, name: old?.name ?? (j.name || j.id), installed: old?.from, latest: old?.to, command: old?.command }, j.state);
    item.seen = true;
    item.startedAt = j.started || null;
    run.items.push(item);
    track(item, false);
  }
  emit();
}
export const resumeRun = loadSaved;

// A queued item can leave the queue. A running install does not stop, as an install that stops halfway can break the program.
export function cancelItem(id) {
  const item = run?.items.find((i) => i.id === id && i.status === "queued");
  if (!item) return;
  postJson("api/updates/cancel", { id }).then(() => {
    item.status = "cancelled";
    emit();
    settle();
  }, (error) => toast(error.message));
}

// One failed item can run again on its own, as T3 Code offers Retry for each server.
export function retryItem(id, onDone) {
  const old = run?.items.find((i) => i.id === id && i.status === "failed");
  if (!old) return;
  // The run keeps its other results, so their Retry buttons stay.
  run.finished = false;
  enqueue([{ id: old.id, name: old.name, installed: old.from, latest: old.to, command: old.command }], onDone);
}

export function dismissRun() {
  if (run && !run.finished) return;
  run = null;
  emit();
}

// A name with its kind when two items share it, such as "Codex CLI" and "Codex app".
// The list is every item in the check, so a name that is also in another group gets its kind too.
let everyItem = [];
const label = (i) => (everyItem.filter((j) => j.name === i.name).length > 1 ? `${i.name} ${i.kind === "app" ? "app" : "CLI"}` : i.name);

// How each item updates, as words that read the same in the table and on a phone line.
const selfUpdating = (i) => /updates itself/i.test(i.note ?? "") || i.source === "the app";
// An error as a sentence. A program name such as npm keeps its case, and a final period is not doubled.
const sentence = (text) => {
  const t = text.replace(/\.+$/, "");
  return /^\S+ is not on PATH/.test(t) ? t : t.charAt(0).toUpperCase() + t.slice(1);
};

// The installers that whystack can ask for the latest version. A failed lookup for one of them can work on a retry.
const LOOKUP = new Set(["npm", "Homebrew", "Homebrew cask", "Claude installer", "Muse launcher"]);

// With no installer and no site, the changelog is the one way to compare versions, so the row says so under this.
const NO_INSTALLER = "Unknown installer";
// The column says "How it updates", so each cell names only the installer, in a few words.
// A CLI from its maker's install script is named after the maker, as "Claude installer" is.
const SOURCE_LABEL = { "the app": "The app" };
const installer = (i) => (i.source === "its own updater" ? `${i.name} installer` : SOURCE_LABEL[i.source] ?? i.source);

export function via(i) {
  // The group says "by hand", so the row says only where.
  // A row that whystack can update names the installer, even when the item also updates itself.
  if (i.outdated && i.command) return installer(i);
  // An item that updates itself gets the new version when it restarts, so the row says that and not a download.
  if (i.outdated && !i.command && selfUpdating(i)) return i.kind === "app" ? "Restart the app" : "Restart";
  if (i.outdated && !i.command) return i.site ? "Website" : i.kind === "app" ? "In the app" : "Its installer";
  if (selfUpdating(i)) return "Automatic";
  if (!i.source || i.source === "unknown") return i.site ? "Website" : NO_INSTALLER;
  return installer(i);
}
// How long ago a time was, in words, such as "5 minutes ago".
function ago(at) {
  if (!at) return "";
  // The age rounds down, so a list never sounds older than it is.
  const m = Math.floor((Date.now() - at) / 60000);
  if (m < 1) return "just now";
  if (m < 60) return `${plural(m, "minute", "minutes")} ago`;
  const h = Math.floor(m / 60);
  return h < 24 ? `${plural(h, "hour", "hours")} ago` : `${plural(Math.floor(h / 24), "day", "days")} ago`;
}
// The next step after a failed check. A missing program is the usual cause.
function hint(failure) {
  const missing = /^(\S+) is not on PATH/.exec(failure ?? "");
  // The Check again button is next to the hint, so the hint gives only what to do first.
  if (missing) return `Install ${missing[1]} or add it to PATH first.`;
  // A timeout has no known cause, so the hint says only to try later.
  if (/took more than|got no reply/.test(failure ?? "")) return "Timed out. Try again later.";
  // The page works only while whystack runs, so a refresh shows whether it still runs.
  if (/fetch|network|load failed/i.test(failure ?? "")) return "Refresh the page.";
  return "Error. Try again later.";
}
const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
const cell = (...nodes) => el("span", { role: "cell" }, ...nodes);
// The name cell heads its row, so a screen reader names the item in each column.
const nameCell = (...nodes) => el("span", { role: "rowheader" }, ...nodes);
export const chip = (text) => el("span", { className: "kind-chip" }, text);
// An app that ships its CLI inside its bundle stands for both, so its tag names both.
export const kind = (i) => (i.kind !== "app" ? "CLI" : i.withCli ? "App + CLI" : "App");
const byName = (a, b) => a.name.localeCompare(b.name);
// "CLI" and "CLIs", "app" and "apps", or both, for the kinds in a list.
function kindWords(list) {
  const apps = list.filter((i) => i.kind === "app").length;
  if (!apps) return ["CLI", "CLIs"];
  if (apps === list.length) return ["app", "apps"];
  // A mixed set is "items", as the rows under Ready to update name each one.
  return ["item", "items"];
}
const COLUMNS = 4;

// The parts of a list: what whystack updates, what you update by hand, and the rest.
// Up to date means that the check knows both versions. A self-updating app keeps itself current.
export function sort(data) {
  const items = data?.items ?? [];
  const outdated = items.filter((i) => i.outdated);
  const rest = items.filter((i) => !i.outdated);
  const current = rest.filter((i) => i.installed && i.latest);
  // An app whose installed version was not read is not checked, even when it updates itself.
  const self = rest.filter((i) => !current.includes(i) && i.installed && selfUpdating(i));
  return {
    ready: outdated.filter((i) => i.command).sort(byName),
    byHand: outdated.filter((i) => !i.command).sort(byName),
    current,
    self,
    unknown: rest.filter((i) => !current.includes(i) && !self.includes(i)),
  };
}

function table(...rows) {
  return el("div", { className: "update-table", role: "table", ariaLabel: "Provider CLIs and apps" },
    el("div", { className: "update-line head", role: "row" },
      el("span", { role: "columnheader" }, "Name"),
      el("span", { role: "columnheader" }, "Version"),
      el("span", { role: "columnheader" }, "How it updates"),
      el("span", { role: "columnheader" }, el("span", { className: "visually-hidden" }, "Changelog"))),
    ...rows);
}

// The count is quiet, so the group name leads. The comma makes a screen reader pause before it.
function group(text, lead = false, count = null) {
  const head = el("span", { role: "rowheader" }, text, count === null ? "" : el("span", { className: "update-count" }, el("span", { className: "visually-hidden" }, ", "), String(count)));
  head.setAttribute("aria-colspan", String(COLUMNS));
  return el("div", { className: `update-group${lead ? " act" : ""}`, role: "row" }, head);
}

// The maker's changelog opens in a new tab. The key lets a redraw put the focus back on it.
// The name says CLI or app, as Codex has both, and the key uses the id for the same reason.
// A small arrow says that the link opens the maker's page in a new tab.
const outIcon = () => {
  const i = icon("external");
  i.classList.add("out");
  return i;
};

// A strong link is the next step of its row, so it looks like "What's new" but keeps the "Changelog" label.
export function changelogLink(name, url, key, news = false, strong = false) {
  if (!url) return "";
  const link = el("a", { className: strong ? "changelog news strong" : news ? "changelog news" : "changelog", href: url, target: "_blank", rel: "noopener noreferrer", ariaLabel: `${news ? `What's new in ${name}` : `Changelog for ${name}`} (opens in a new tab)` }, el("span", { className: "changelog-text" }, news ? "What's new" : "Changelog"), outIcon());
  link.dataset.focusKey = `changelog:${key}`;
  return link;
}

// A command to run by hand has a copy button, so you do not have to select the text. Its label says when it is copied.
// A link name says the kind once, so "GitHub Copilot CLI" does not become "GitHub Copilot CLI CLI".
export const fullName = (name, tag) => (!tag || name.toLowerCase().endsWith(` ${String(tag).toLowerCase()}`) ? name : `${name} ${tag}`);

function copyButton(name, command, key) {
  const text = el("span", { ariaLive: "polite" }, "Copy command");
  const button = el("button", { type: "button", className: "changelog copy-command", ariaLabel: `Copy command for ${name}` }, icon("copy"), text);
  button.dataset.focusKey = `copy:${key}`;
  // A browser with no clipboard API gets the same "select it" message as a failed copy.
  button.onclick = () => (navigator.clipboard ? navigator.clipboard.writeText(command) : Promise.reject(new Error("no clipboard"))).then(
    () => { text.textContent = "Copied"; button.ariaLabel = null; setTimeout(() => { text.textContent = "Copy command"; button.ariaLabel = `Copy command for ${name}`; }, 2000); },
    () => { text.textContent = "Select the command to copy it"; button.ariaLabel = null; setTimeout(() => { text.textContent = "Copy command"; button.ariaLabel = `Copy command for ${name}`; }, 4000); });
  return button;
}

// A by-hand row also links to the maker's download page, so it always has a next step.
function getLink(name, url, key) {
  const link = el("a", { className: "changelog get-link", href: url, target: "_blank", rel: "noopener noreferrer", ariaLabel: `Download page for ${name} (opens in a new tab)` }, el("span", { className: "changelog-text" }, "Download page"), outIcon());
  link.dataset.focusKey = `get:${key}`;
  return link;
}

// A tip shows the command on hover, on keyboard focus, and on a tap, which gives the button the focus.
export function commandTip(command, key) {
  const id = `command-${key.replace(/\W/g, "-")}`;
  const button = el("button", { type: "button", className: "command-tip-button", ariaLabel: "Command" }, icon("info"));
  button.setAttribute("aria-describedby", id);
  return el("span", { className: "command-tip" }, button, el("code", { className: "command-tip-text", role: "tooltip", id }, command));
}

// A row with an update also shows the command it runs, so you see what changes on the computer.
const line = (name, tag, version, how, url, { lead = false, hand = false, getUrl = null, key = name, command = null, copy = false, news = false, strong = false, groupName = "", onUpdate = null } = {}) => el("div", { className: `update-line${lead ? " act" : ""}${hand ? " hand" : ""}`, role: "row" },
  // The group name is in each row header too, so a screen reader names it on each row.
  nameCell(el("span", { className: "update-name" }, name), tag && fullName(name, tag) !== name ? chip(tag) : "", groupName ? el("span", { className: "visually-hidden" }, `, ${groupName}`) : ""),
  cell(version),
  // The download link is the next step of a by-hand row, so it sits under how the row updates.
  // The command that whystack runs sits in a tip next to the installer, so the row stays one line.
  // A by-hand row keeps the command in view, as you copy and run it yourself.
  // A row with a download link shows only the link, as the link already says where the update comes from.
  cell(getUrl ? "" : el("span", { className: "update-how" }, el("span", { className: "muted" }, how), command && !copy ? commandTip(command, key) : ""), command && copy ? el("code", { className: "update-command" }, command) : "", copy && command ? copyButton(fullName(name, tag), command, key) : "", getUrl ? getLink(fullName(name, tag), getUrl, key) : "",
  ),
  // A ready row can update on its own, as the Providers page does. Its button sits at the end of the row,
  // above the changelog link, so the row takes two lines and not three.
  // A row with a new version links to what is new in it. Other rows keep a quiet changelog link.
  // A row with no changelog says so to a screen reader, so the cell is not read as blank.
  cell(onUpdate ? rowButton(fullName(name, tag), key, onUpdate, "list") : "",
    changelogLink(fullName(name, tag), url, key, news, strong) || el("span", { className: "visually-hidden" }, "No changelog")));

// The Update button of a ready row. During a run it shows the state of its item, with a spinner while it runs.
// A queued item says Queued, and turns into Cancel on hover. See queuedButton.
function rowButton(name, key, onUpdate, scope = "row") {
  const found = run?.items.find((i) => i.id === key);
  const item = found && found.status !== "cancelled" ? found : saved.has(key) && !found ? { status: "failed" } : null;
  const busy = item && ACTIVE.has(item.status);
  const text = !item ? "Update" : item.status === "running" ? "Updating" : item.status === "queued" ? "Queued" : item.status === "done" ? "Updated" : "Retry";
  // A busy or done button is off with aria-disabled, not disabled, so it keeps the keyboard focus when the state changes.
  const off = Boolean(busy) || item?.status === "done";
  const button = el("button", { type: "button", className: `small update-row${item?.status === "running" ? " spinning" : ""}${item?.status === "queued" ? " queued" : ""}`, ariaLabel: `${text} ${name}`, dataset: { focusKey: `update:${key}` }, onclick: () => { if (!off) onUpdate(); } },
    item?.status === "running" ? icon("sync") : item?.status === "queued" ? icon("history") : item?.status === "done" ? icon("check") : item?.status === "failed" ? icon("warn") : "", text,
    item?.status === "running" && item.startedAt ? clock(item.startedAt) : "");
  if (off) button.setAttribute("aria-disabled", "true");
  if (busy) button.ariaBusy = "true";
  // Cancel shows only after the server says that the item waits. Before that, the item can start at once.
  if (item?.status === "queued" && item.seen !== false) return queuedButton(name, key);
  return item?.status === "failed" ? withReason(button, key, scope) : button;
}

// A queued item is one quiet button that says Queued. A hover or the keyboard focus turns it into Cancel,
// and a click takes the item out of the queue. A touch screen has no hover, so the first tap shows Cancel
// and a second tap cancels.
// The key of the Queued button that a first tap armed. A redraw arms the new button again.
let armedKey = null;
function queuedButton(name, key, small = true) {
  const button = el("button", { type: "button", className: `${small ? "small " : ""}queued-toggle`, ariaLabel: `Queued. Cancel update for ${name}`, dataset: { focusKey: `update:${key}` } },
    el("span", { className: "queued-idle", ariaHidden: "true" }, icon("history"), "Queued"),
    el("span", { className: "queued-cancel", ariaHidden: "true" }, icon("close"), "Cancel"));
  if (armedKey === key) button.classList.add("armed");
  button.onclick = () => {
    if (matchMedia("(hover: none)").matches && !button.classList.contains("armed")) {
      armedKey = key;
      button.classList.add("armed");
      return;
    }
    armedKey = null;
    cancelItem(key);
  };
  // A redraw removes the old button, which is not a tap somewhere else, so only a button still on the page disarms.
  button.addEventListener("blur", () => setTimeout(() => {
    if (!button.isConnected || button.contains(document.activeElement)) return;
    if (armedKey === key) armedKey = null;
    button.classList.remove("armed");
  }));
  return button;
}

// The time a job runs, in a span that tickElapsed updates in place. A redraw that changes only
// this time keeps the old buttons, so a click that lands between two polls is not lost.
const clock = (startedAt) => el("span", { className: "elapsed", dataset: { started: String(startedAt) } }, ` ${elapsed(Date.now() - startedAt)}`);
export const tickElapsed = (root) => root.querySelectorAll(".elapsed[data-started]").forEach((span) => { span.textContent = ` ${elapsed(Date.now() - Number(span.dataset.started))}`; });
// The armed class of a tapped Queued button does not count either, so a poll does not undo the first tap.
export const stableHtml = (html) => html.replace(/(<span class="elapsed"[^>]*>)[^<]*(<\/span>)/g, "$1$2").replace(/ armed"/g, '"');

// The Update control of a row on the Updates page. It follows the run by itself, so the page does not redraw.
const controls = new WeakMap();
export function updateControl(item, onUpdate) {
  const node = el("div", { className: "update-control", dataset: { queueId: item.id } });
  controls.set(node, { name: item.name, onUpdate });
  drawControl(node);
  return node;
}
function drawControl(node) {
  const spec = controls.get(node);
  if (!spec) return;
  // A redraw keeps the focus on the same control, or on the row's main button when that control went away.
  const next = el("div", {}, rowButton(spec.name, node.dataset.queueId, spec.onUpdate));
  if (stableHtml(next.innerHTML) === stableHtml(node.innerHTML)) return tickElapsed(node);
  const key = node.contains(document.activeElement) ? document.activeElement.dataset.focusKey : null;
  node.replaceChildren(...next.childNodes);
  if (!key) return;
  const find = (k) => node.querySelector(`[data-focus-key="${CSS.escape(k)}"]`);
  const target = find(key) ?? find(`update:${node.dataset.queueId}`);
  if (target && !target.disabled) target.focus();
  else node.closest(".row")?.focus?.();
}
listeners.add(() => document.querySelectorAll("[data-queue-id]").forEach(drawControl));

// A failed row shows only Retry. A hover or the keyboard focus on Retry opens the reason in a tip.
function withReason(button, key, scope) {
  const item = run?.items.find((i) => i.id === key);
  const failure = item ? item.failure : saved.get(key);
  if (!failure) return button;
  // The id comes from the item, so a redraw that changes nothing keeps the same markup and the open tip.
  const id = `reason-${scope}-${key.replace(/\W/g, "-")}`;
  button.setAttribute("aria-describedby", id);
  return el("span", { className: "reason-tip" }, button, el("span", { className: "reason-tip-text", role: "tooltip", id }, failure));
}

// What changes: the old version, an arrow, and the new version in bold.
export const change = (i) => el("span", { className: "mono update-change" },
  // A version that was not read is said in words, not as a question mark.
  el("span", { className: "muted" }, i.installed ? versionText(i.installed) : "not read"),
  // The arrow stays with the new version, so a wrap never leaves it alone on a line.
  el("span", { className: "update-to" },
    el("span", { className: "update-arrow", ariaHidden: "true" }, " → "),
    el("span", { className: "visually-hidden" }, " to "),
    el("strong", {}, i.latest ? versionText(i.latest) : "newest")));

// A quiet version is for a row that needs nothing, beside rows that do.
const version = (v, quiet = false) => (v ? el("span", { className: quiet ? "mono muted" : "mono" }, versionText(v))
  : el("span", { className: "muted" }, "Version not read"));

// The rows that need nothing from you fold under one row, as the Claude and Codex apps keep their version
// details one click away. A list with nothing to act on has nothing to fold, so it shows all of them.
// The closed label names what it holds, so you know every item is in the list.
function foldRow(count, what, open, toggle, rows) {
  const button = el("button", { type: "button", className: "update-fold", ariaExpanded: String(open), onclick: toggle },
    icon("chevron"), open ? `Hide ${count} that need no action` : `Show ${count} more: ${what}`);
  button.dataset.focusKey = "fold";
  // The open fold names the rows it shows, so a screen reader can go to them.
  if (open) button.setAttribute("aria-controls", Array.from({ length: rows }, (_, n) => `update-rest-${n}`).join(" "));
  const head = el("span", { role: "cell" }, button);
  head.setAttribute("aria-colspan", String(COLUMNS));
  return el("div", { className: "update-group fold", role: "row" }, head);
}

// One table for all: what to act on first, then what the check could not read, then every other
// provider CLI and app by state, and whystack last. Each group has the name and count of the line under the title.
function versionTable(data, parts, fresh, folded, toggle, updateRow = null) {
  const readyName = fresh ? "Ready to update" : "Available at the last check";
  const handName = fresh ? "Update by hand" : "By hand at the last check";
  const act = (i) => line(i.name, kind(i), change(i), via(i), i.changelog, { lead: fresh, key: i.id, command: i.command, news: true, groupName: readyName, onUpdate: fresh && updateRow ? () => updateRow(i) : null });
  const hand = (i) => line(i.name, kind(i), change(i), via(i), i.changelog, { lead: fresh, hand: true, getUrl: selfUpdating(i) ? null : i.site, key: i.id, news: true, groupName: handName });
  // A row the check could not read says so under how it updates, and links to the download page when there is one.
  const fold = parts.ready.length + parts.byHand.length > 0;
  const row = (groupName) => (i) => {
    const unread = parts.unknown.includes(i);
    // A missing latest version is a fact about the version, so it goes under the installed version.
    // "Unknown installer" already says why the row was not checked, so the row does not say it twice.
    // A version that this check could not read shows the last known one in its place, with a label, so the column still compares.
    const lastOnly = unread && !i.installed && Boolean(i.lastKnown);
    const missing = lastOnly ? "Last known. Not read this time." : unread && !i.installed && i.latest ? `Latest known: ${i.latest}` : unread && !i.latest && via(i) !== NO_INSTALLER ? (LOOKUP.has(i.source) ? `Could not read the latest version.${fresh ? " Check again." : ""}` : "Latest version not known") : "";
    // In a list with rows to act on, every installed version is muted, so a dark version is always a new one.
    const ver = lastOnly ? el("span", {}, version(i.lastKnown, fold), el("span", { className: "update-missing" }, missing), i.latest ? el("span", { className: "update-missing" }, "Latest: ", version(i.latest, true)) : "")
      : missing ? el("span", {}, version(i.installed, fold), el("span", { className: "update-missing" }, missing)) : version(i.installed, fold);
    const how = via(i) === NO_INSTALLER && i.changelog ? el("span", {}, NO_INSTALLER, el("span", { className: "update-missing" }, "Check the changelog for a newer version")) : via(i);
    // An unread row keeps its command, so you can still run it by hand. It stays out of the bulk update.
    // Update skips this row. Its command is a choice, not a required step, so the label says "Or run by hand".
    const byHand = unread && i.command ? el("span", {}, how, el("span", { className: "update-missing" }, "Or run by hand:")) : how;
    return line(i.name, kind(i), ver, byHand, i.changelog, { key: i.id, groupName, getUrl: unread && via(i) === "Website" ? i.site : null, command: unread ? i.command : undefined, copy: unread, strong: unread && via(i) === NO_INSTALLER });
  };
  // An old list says so on the groups to act on, so they do not look current.
  const part = (label, list) => (list.length ? [group(label, false, list.length), ...[...list].sort(byName).map(row(label))] : []);
  const rest = [
    ...part("Up to date", parts.current),
    ...part("Update themselves", parts.self),
    data.whystack ? group("This app") : null,
    data.whystack ? line("whystack", "", version(data.whystack, fold), "whystack repo", null, { groupName: "This app" }) : null,
  ].filter(Boolean);
  // With nothing to act on, what the check could not read leads, as the title names it. What is current comes after.
  const unreadName = "Not checked";
  if (!fold) return table(...part(unreadName, parts.unknown), ...part("Up to date", parts.current), ...part("Update themselves", parts.self), ...rest.slice(rest.length - (data.whystack ? 2 : 0)));
  const restCount = parts.current.length + parts.self.length + (data.whystack ? 1 : 0);
  const what = [
    parts.current.length ? `${parts.current.length} up to date` : "",
    parts.self.length ? `${parts.self.length} ${parts.self.length === 1 ? "updates itself" : "update themselves"}` : "",
    data.whystack ? "whystack" : "",
  ].filter(Boolean).join(", ");
  return table(
    parts.ready.length ? group(readyName, true, parts.ready.length) : null,
    ...parts.ready.map(act),
    parts.byHand.length ? group(handName, true, parts.byHand.length) : null,
    ...parts.byHand.map(hand),
    ...part(unreadName, parts.unknown),
    rest.length ? foldRow(restCount, what, !folded, toggle, rest.length) : null,
    ...(folded ? [] : rest.map((row, n) => Object.assign(row, { id: `update-rest-${n}` }))));
}

// Gray bars in the shape and height of the table, while the first check runs.
// The column names are real, so the box reads as the table that is about to fill.
const placeholder = () => el("div", { className: "update-skeleton", ariaHidden: "true" },
  el("div", { className: "head" }, el("span", {}, "Name"), el("span", {}, "Version"), el("span", {}, "How it updates"), el("span", {})),
  // Three groups of 2, 1, and 1 rows: the common shape of a result, so the dialog does not grow when it lands.
  // The rows are two lines high, as a ready row has its command under it and an unread row its hint.
  // The by-hand row has a third line for its download link.
  ...[2, 1, 1].flatMap((rows, g) => [el("div", { className: "group" }, el("span", {})),
    ...Array.from({ length: rows }, () => el("div", { className: ["two", "three", "hint"][g] }, el("span", {}), el("span", {}), el("span", {}), el("span", {})))]),
  el("div", { className: "group fold" }, el("span", {})));

// The result in words for a screen reader, with each group on its own.
function spoken(parts) {
  // The kind goes with a name that two items share, such as the Codex app and CLI.
  const names = (list) => list.map(label).join(", ");
  return [
    parts.ready.length ? `${plural(parts.ready.length, "update", "updates")} ready: ${names(parts.ready)}.` : "Nothing for whystack to update.",
    parts.byHand.length ? `${parts.byHand.length} to update by hand: ${names(parts.byHand)}.` : "",
    parts.current.length ? `${parts.current.length} up to date.` : "",
    parts.self.length ? `${parts.self.length} update themselves.` : "",
    parts.unknown.length ? `Not checked: ${names(parts.unknown)}.` : "",
  ].filter(Boolean).join(" ");
}

// The line under the title: what the Update button leaves to you, in one plain sentence.
// The groups in the table carry the counts.
function next(parts) {
  // A check that found no provider says so, and does not count zero items.
  if (!parts.ready.length && !parts.byHand.length && !parts.unknown.length && !parts.current.length && !parts.self.length) return "whystack found none on this computer.";
  const names = (list) => list.map(label).sort().join(" and ");
  // The line leads with what Update does, or with the next step when nothing is ready.
  // Counts, not names: the rows name each item, so the line stays short on a phone.
  const byHand = parts.byHand.length && parts.ready.length ? `${parts.byHand.length} by hand.` : "";
  const unread = parts.unknown.length ? `${parts.unknown.length} not checked.` : "";
  // With nothing ready, the line fits the by-hand rows: a maker's site when each has one, else the rows say how.
  const sites = parts.byHand.every((i) => i.site);
  const handStep = !sites ? "whystack cannot run these. Each row says how to update." : parts.byHand.length > 1 ? "Get the new versions from each maker's site." : "Get the new version from the maker's site.";
  const runs = parts.ready.length ? `whystack runs the ${parts.ready.length === 1 ? "command" : `${parts.ready.length} commands`} below.` : handStep;
  if (parts.ready.length || parts.byHand.length) return [runs, byHand, unread].filter(Boolean).join(" ");
  const self = parts.self.length === 1 ? "1 item updates itself." : parts.self.length ? `${parts.self.length} items update themselves.` : "";
  // Here the title gives the count, so the line names the unread items.
  // Two or more unread names would push the list down on a phone, so the line gives the count and points to the group.
  const unreadNames = parts.unknown.length === 1 ? `${names(parts.unknown)} was not checked.` : parts.unknown.length ? `${parts.unknown.length} items were not checked. See Not checked.` : "";
  return [unreadNames, self].filter(Boolean).join(" ") || `${plural(parts.current.length, "item", "items")} checked.`;
}

// The update dialog opens at once. It shows the last list it has, and checks again under it.
// known: the last list, or null, and knownAt: when that list was read. check(): a promise of the new list.
export function openUpdates(known, check, onDone, knownAt = null) {
  let data = known;
  let at = knownAt;
  // The rows with nothing to do start folded. The choice holds through each redraw.
  let folded = true;
  let phase = "checking";
  let failure = "";
  let open = true;
  const mark = el("span", { className: "update-mark" });
  const title = el("h2", { id: "update-title" });
  const sub = el("p", { className: "update-sub", id: "update-sub" });
  const content = el("div", { className: "update-content" });
  // The footer says what to do next: restart sessions after an update, or how to fix a failed check.
  const note = el("p", { className: "muted fine update-note", id: "update-note" });
  // The link stays in place through each redraw, so it keeps the focus.
  const more = el("a", { className: "fine update-more", href: "#/updates", onclick: () => dialog.close() }, "Open Updates");
  const lead = el("div", { className: "update-foot-text" }, note, more);
  const body = el("div", { className: "modal-body" }, content);
  // A list that scrolls is a Tab stop, so a keyboard can scroll it when no link is in view.
  // The check runs again each time the list or the window changes size.
  // A shadow over the footer says that more rows sit below the fold of the box.
  const stale = () => Boolean(at) && Date.now() - at > 10 * 60000;
  // Update on one ready row runs that item alone. An old list checks again first, as Update all does.
  // The dialog stays open during a run, and each row shows its progress. A new run waits for the one that runs.
  const updateRow = (item) => {
    if (phase !== "ready") return;
    if (stale()) { recheck(); return; }
    enqueue([item], onDone);
  };
  const shade = () => foot.classList.toggle("more-below", body.scrollTop + body.clientHeight < body.scrollHeight - 1);
  body.addEventListener("scroll", shade, { passive: true });
  const scrollWatch = new ResizeObserver(() => {
    shade();
    // The right edge of the list is 20px, as the header and footer are, with a classic or an overlay scrollbar.
    body.style.paddingRight = `${Math.max(12, 20 - (body.offsetWidth - body.clientWidth))}px`;
    if (body.scrollHeight > body.clientHeight) {
      body.tabIndex = 0;
      body.setAttribute("role", "group");
      body.setAttribute("aria-label", "Update list");
    } else {
      body.removeAttribute("tabindex");
      body.removeAttribute("role");
      body.removeAttribute("aria-label");
    }
  });
  scrollWatch.observe(content);
  scrollWatch.observe(body);
  // The result is said inside the dialog, as the page behind it is inert while it is open.
  const said = el("p", { className: "visually-hidden", role: "status" });
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close" }, icon("close"));
  const again = el("button", { type: "button", className: "again" }, "Check again");
  // The footer button only closes the dialog, so it says Close. A queued row has its own Cancel update.
  const cancel = el("button", { type: "button" }, "Close");
  const confirm = el("button", { type: "button", className: "primary" }, "Update");
  const foot = el("footer", { className: "modal-foot" }, lead, cancel, confirm, again);
  const dialog = el("dialog", { className: "app-modal update-modal" },
    el("header", { className: "modal-head update-head" }, mark, el("div", { className: "update-head-text" }, title, sub), close),
    body,
    foot, said);
  dialog.setAttribute("aria-labelledby", "update-title");
  dialog.setAttribute("aria-describedby", "update-sub");

  let slow;
  // A press on Update with an old list starts a check, and the note says to press again.
  let pressed = false;
  // True while a check runs because the list became old. Only then does a press on Update say the list was old.
  let staleCheck = false;
  // True when the last check changed the ready rows, their versions, or their commands.
  let changed = false;
  // A note that a press on Update wrote stays until the next check, so a redraw or the age timer does not erase it.
  let pressNote = "";
  // A changed list leads the note on its own strong line, so it does not blend into the age of the list.
  const setNote = (text) => {
    const m = /^(The update list changed\. [^.]*\.)\s*(.*)$/.exec(text);
    note.replaceChildren(...(m ? [el("strong", { className: "update-change" }, m[1]), m[2] ? ` ${m[2]}` : ""] : [text]));
    note.hidden = !text;
  };
  const noteNow = (ready, checking) => (pressNote && !checking ? `${pressNote}${at ? ` Checked ${ago(at)}.` : ""}` : noteText(ready, checking));
  // True after a check that a press on Update started. The note then says what to do next.
  let afterPress = false;
  const readySig = () => sort(data).ready.map((i) => `${i.id}:${i.path ?? ""}:${i.installed}:${i.latest}:${i.command}`).join();
  // After 8 seconds the line says that the check still runs, so it does not look stuck. The line is not announced.
  let slowNow = false;
  // A check that starts while Check again has the focus keeps Check again in place, off, until the check ends.
  let holding = false;
  let pressOff = null;
  // The ready list when a press on Update began, so a press on a list that changed under it does not install.
  let pressSig = null;
  const recent = () => at && Date.now() - at < 60000;
  const checkingText = () => (slowNow ? "Still checking provider versions." : "") + (data ? `${slowNow ? " " : ""}${at ? `Showing the check from ${recent() ? "less than a minute ago" : ago(at)}` : "Showing the last check"}${slowNow ? "." : " while a new one runs."}` : slowNow ? "" : "Reading each provider CLI and app.");
  function noteText(ready, checking) {
    return phase === "failed" ? (data ? hint(failure) : "")
      // While a check runs, the line says why Update waits, so the footer keeps its height.
      : checking ? (data && ready.length ? (pressed ? "Checking first. Then press Update again." : "Update waits for this check.") : data ? "" : "Checking. You can close this.")
        : [afterPress && !changed ? (ready.length ? "Check complete. Press Update to install." : (sort(data).byHand.length ? "Nothing for whystack to install. Update the rest by hand." : "Check complete. No updates to install.")) : "", changed ? (ready.length ? "List changed. Review it, then press Update." : "List changed. Nothing to update.") : "", at ? `Checked ${ago(at)}.` : ""].filter(Boolean).join(" ");
  }

  function fill(speak = true) {
    const parts = sort(data);
    everyItem = data?.items ?? [];
    const { ready, byHand } = parts;
    const checking = phase === "checking";
    const tone = phase === "failed" ? "warn" : checking || !data ? "idle" : ready.length ? "ready" : byHand.length || parts.unknown.length || !(parts.current.length || parts.self.length) ? "idle" : "done";
    mark.dataset.tone = tone;
    mark.classList.toggle("spinning", checking);
    // The check mark is only for a full, good result.
    mark.replaceChildren(icon(checking ? "sync" : tone === "warn" ? "warn" : tone === "ready" || byHand.length ? "download" : tone === "done" ? "check" : "info"));
    title.textContent = checking
      ? "Checking for updates"
      : phase === "failed"
        ? "Could not check for updates"
        : ready.length
          ? ready.length <= 2 ? `Update ${ready.map(label).join(" and ")}?` : `Update ${plural(ready.length, ...kindWords(ready))}?`
          : byHand.length ? `${plural(byHand.length, "update", "updates")} to do by hand`
            : !parts.unknown.length ? (parts.current.length && !parts.self.length ? "Providers are up to date" : parts.current.length || parts.self.length ? "No updates to run" : "No provider CLIs or apps found")
              : parts.current.length ? `Up to date, ${parts.unknown.length} not checked` : `${parts.unknown.length} not checked`;
    // After a failure, only the error is amber. The age of the list is a quiet fact after it.
    if (phase === "failed") {
      sub.replaceChildren(
        // The browser's own fetch error names no cause, so the line says which program did not answer.
        el("span", { className: "warn-text" }, /fetch|network|load failed/i.test(failure) ? "whystack did not answer." : `${sentence(failure)}.`),
        data ? el("span", { className: "muted update-age" }, at ? ` The list is from ${recent() ? "less than a minute ago" : ago(at)}.` : " The list is from the last check.") : "");
    } else {
      sub.textContent = checking ? checkingText() : next(parts);
    }

    // A redraw keeps the focus on the same control when it is still there.
    const hadFocus = content.contains(document.activeElement);
    const key = hadFocus ? document.activeElement.dataset.focusKey : null;
    // Only the placeholder is busy. An old list shown during a check stays readable.
    content.setAttribute("aria-busy", String(checking && !data));
    // A redraw keeps the scroll position, so a refresh does not move the list.
    const scroll = body.scrollTop;
    const view = data
      ? versionTable(data, parts, phase === "ready", folded, toggleFold, updateRow)
      : checking ? placeholder() : el("p", { className: "update-empty" }, `No list yet. ${hint(failure) || "Check again to load it."}`);
    function toggleFold() {
      folded = !folded;
      // The open fold shows its first row, so the rows do not open out of sight.
      // On a short screen the fold button stays in view, so the focus does not go out of sight.
      if (!folded) requestAnimationFrame(() => {
        const row = content.querySelector("#update-rest-0 + .update-line") ?? content.querySelector("#update-rest-0");
        const fold = content.querySelector('[data-focus-key="fold"]');
        if (!row || !fold) return;
        // The sticky column names cover the top of the list, so their room does not count.
        const head = content.querySelector(".update-line.head");
        const room = body.clientHeight - (head && getComputedStyle(head).position === "sticky" ? 48 : 0);
        const fits = row.getBoundingClientRect().bottom - fold.getBoundingClientRect().top <= room;
        (fits ? row : fold).scrollIntoView({ block: fits ? "nearest" : "start" });
      });
      // A fold changes no result, so the status line stays quiet.
      fill(false);
    }
    // A list that did not change stays in place, so a text selection or a copy in progress survives the refresh.
    // The handlers in the table are the fold toggle and Copy command, and the old ones do the same thing.
    // The time of a running update changes on each poll, so it does not count as a change. It updates in place.
    if (content.childElementCount !== 1 || stableHtml(content.firstElementChild.outerHTML) !== stableHtml(view.outerHTML)) content.replaceChildren(view);
    tickElapsed(content);
    body.scrollTop = scroll;
    // A link that went away gives the focus to the other link of the same row, if it is still there.
    const row = key && /^(get|changelog|copy):/.test(key) ? key.replace(/^[a-z]+:/, "") : null;
    const find = (k) => k && content.querySelector(`[data-focus-key="${CSS.escape(k)}"]`);
    const sameRow = row ? ["changelog", "get", "copy"].map((p) => find(`${p}:${row}`)).find(Boolean) : null;
    // The fold gets the focus only when the row is still in the list, under the fold. A row that went away gives it to the title.
    const underFold = row && everyItem.some((i) => i.id === row) ? content.querySelector('[data-focus-key="fold"]') : null;
    if (hadFocus) (find(key) || sameRow || underFold || title).focus();
    // A good result says when it was checked, so you know the list is fresh.
    // After a failed check, the line gives the next step. With no list, the body gives the cause.
    // The link keeps one name in every state, so a focused link does not change its name under you.
    more.textContent = "Open Updates";
    setNote(noteNow(ready, checking));
    if (speak && !checking) said.textContent = phase === "failed" ? `${title.textContent}. ${sub.textContent} ${hint(failure)}`.trim() : spoken(parts);
    // After a failed check the list is old, so Check again leads and Update waits for a good check.
    // A partial result also offers Check again, as a plain button, so the unread item has a next step.
    // Check again shows after every check, as the Claude and Codex apps always offer "Check for updates".
    // A list older than 10 minutes also offers Check again, so a dialog left open can refresh.
    // A check that starts from Check again, or while it has the focus, keeps it in place and off.
    // The focus stays on it, so a second Enter does nothing and cannot close the dialog.
    const onAgain = document.activeElement === again;
    const holdAgain = checking && holding;
    again.hidden = !(phase === "failed" || phase === "ready" || holdAgain);
    if (holdAgain) again.setAttribute("aria-disabled", "true"); else again.removeAttribute("aria-disabled");
    body.classList.toggle("empty-fail", !data && phase === "failed");
    if (again.hidden && onAgain) cancel.focus();
    again.classList.toggle("primary", phase === "failed");
    // The main action goes last: Check again after a failed check, else Update. The focus stays on its button.
    const order = phase === "failed" ? [cancel, confirm, again] : [again, cancel, confirm];
    const focused = document.activeElement;
    // The buttons move only when their order changes, so a focused button is not taken out and put back.
    const now = [...foot.children].filter((c) => order.includes(c));
    if (now.some((c, n) => c !== order[n])) foot.append(...order);
    if (order.includes(focused) && document.activeElement !== focused) focused.focus();
    // Update shows only after a good check, as the list can change when the check ends.
    // While the check runs, Update stays in place but waits, so the footer does not jump.
    // After a failed check, Update stays in place but off, so the footer note can name it.
    // If Update had the focus and goes away, the focus moves to Close, not to the page.
    if (!ready.length && document.activeElement === confirm) cancel.focus();
    // During the first check, an off Update holds the right edge, so Close does not sit where Update appears.
    confirm.hidden = !ready.length && !(checking && !data);
    // The list can change when the check ends, so Update waits for a good check.
    // aria-disabled keeps Update in the tab order, and the footer note says why it is off.
    const off = checking || phase === "failed";
    confirm.setAttribute("aria-disabled", String(off));
    if (off) confirm.setAttribute("aria-describedby", "update-note"); else confirm.removeAttribute("aria-describedby");
    // The off button keeps its label, as the title and the mark already say that a check runs.
    confirm.textContent = ready.length > 1 ? "Update all" : ready.length ? `Update ${label(ready[0])}` : "Update";
    // During a run the button shows the count and a spinner, unless a ready item is not in the run yet.
    const busyRun = run && !run.finished ? runLabel() : null;
    // A ready item that is not in the run yet can join it, so Update stays on for it.
    const extra = busyRun ? ready.filter((i) => !run.items.some((r) => r.id === i.id && ACTIVE.has(r.status))) : [];
    confirm.classList.toggle("spinning", Boolean(busyRun) && !extra.length);
    if (busyRun && extra.length && !off) confirm.textContent = extra.length > 1 ? `Add ${extra.length} more` : `Update ${label(extra[0])}`;
    else if (busyRun) {
      confirm.replaceChildren(icon("sync"), ` Updating, ${busyRun.done} of ${busyRun.total} done`);
      confirm.setAttribute("aria-disabled", "true");
    }
    // Close, not Cancel, while the check runs: it closes the dialog and does not stop the check.
    confirm.onclick = () => {
      // A press that began while Update was off does not install, even if the check ends before the release.
      const began = pressOff;
      const saw = pressSig;
      pressOff = null;
      pressSig = null;
      // It keeps the focus on Update and says the next step, so the press does not end with no feedback.
      if (began && confirm.getAttribute("aria-disabled") !== "true") {
        // A list that changed while the button was off asks for a review first.
        pressNote = changed ? (sort(data).ready.length ? "List changed. Review it, then press Update." : "List changed. Nothing to update.") : "Check complete. Press Update to install.";
        setNote(pressNote);
        said.textContent = "";
        requestAnimationFrame(() => { said.textContent = note.textContent; });
        return;
      }
      // A list that changed during the press does not install. Update runs only the list that you saw.
      if (saw && saw !== readySig()) {
        changed = true;
        pressNote = sort(data).ready.length ? "List changed. Review it, then press Update." : "List changed. Nothing to update.";
        setNote(pressNote);
        said.textContent = "";
        requestAnimationFrame(() => { said.textContent = note.textContent; });
        return;
      }
      // A press while an automatic check runs is not lost: the note says to press again when the check ends.
      if (confirm.getAttribute("aria-disabled") === "true") {
        if (phase === "checking" && staleCheck && !pressed) { pressed = true; setNote(noteText(ready, true)); said.textContent = ""; requestAnimationFrame(() => { said.textContent = note.textContent; }); }
        // The focus stays on Update. A screen reader hears why it is off.
        else { said.textContent = ""; requestAnimationFrame(() => { said.textContent = note.textContent; }); }
        return;
      }
      // An old list checks again first, so Update never runs on old targets. The focus stays on Update.
      if (stale()) { pressed = true; staleCheck = true; recheck(); return; }
      // During a run, Update adds the ready items that are not in it yet. enqueue skips the others.
      enqueue(ready, onDone);
    };
  }

  // A check that starts by itself stays quiet, and speaks again only when the result changes or fails.
  // The spoken result and the version pairs, so a new target version is said even when the names stay the same.
  const heard = () => `${spoken(sort(data))}|${(data?.items ?? []).map((i) => `${i.id}:${i.installed}:${i.latest}:${i.outdated}`).join()}`;
  // A check after a run expects new versions, so it does not say that the list changed.
  function recheck(auto = false, afterRun = false) {
    const before = data ? heard() : "";
    const targets = new Map((data?.items ?? []).map((i) => [i.id, i.latest]));
    // Only a list that Update could already run counts, so the first check after open does not say "changed".
    const readyWas = data && phase === "ready" && !afterRun ? readySig() : null;
    changed = false;
    pressNote = "";
    afterPress = false;
    slowNow = false;
    holding = document.activeElement === again && !again.hidden;
    phase = "checking";
    fill(!auto);
    if (!auto) said.textContent = "Checking for updates.";
    // A slow check says that it still runs, so it does not look stuck. The line is not announced.
    clearTimeout(slow);
    slow = setTimeout(() => { if (open && phase === "checking") { slowNow = true; sub.textContent = checkingText(); } }, 8000);
    // A list that the startup read gives while the dialog is empty shows at once, as an old list.
    check((early, earlyAt) => {
      if (!open || phase !== "checking" || data) return;
      data = early;
      at = earlyAt;
      fill(false);
    }).then(
      (fresh) => {
        // A version that this check could not read keeps the one the last check read, as "Last known".
        // The match uses the ID and the path, so a reused ID for another app does not give its version.
        const same = (i) => `${i.id}\n${i.path ?? ""}`;
        const known = new Map((data?.items ?? []).map((i) => [same(i), i.installed ?? i.lastKnown]));
        data = { ...fresh, items: fresh.items.map((i) => (!i.installed && known.get(same(i)) ? { ...i, lastKnown: known.get(same(i)) } : i)) };
        at = Date.now();
        phase = "ready";
      },
      (error) => {
        phase = "failed";
        failure = error.message;
        // A list that arrived while the dialog was open is still worth showing, as an old list.
        if (!data && error.data) {
          data = error.data;
          at = error.at ?? null;
        }
      },
    ).then(() => {
      if (!open) return;
      clearTimeout(slow);
      // A check that a press on Update started ends with the next step, so the press is not forgotten.
      afterPress = pressed && phase === "ready";
      pressed = false;
      staleCheck = false;
      holding = false;
      const spoke = !auto || phase === "failed" || heard() !== before;
      fill(spoke);
      // A ready list that changed while you looked at it says so, so you review it before you press Update.
      if (phase === "ready" && readyWas && readySig() !== readyWas) {
        changed = true;
        setNote(noteText(sort(data).ready, false));
      }
      // A new target version is said by name, as the summary can stay the same.
      const moved = phase === "ready" ? (data?.items ?? []).filter((i) => i.outdated && i.latest && targets.has(i.id) && targets.get(i.id) !== i.latest) : [];
      // A changed list, or a first fresh result, brings its first ready row into view, so the change is next to the decision.
      // It does not move the list while the focus is in it, so a focused link stays in view.
      // The scroll area itself counts, so a keyboard user who scrolls it keeps the place.
      if ((changed || !readyWas) && phase === "ready" && !body.contains(document.activeElement)) content.querySelector(".update-line.act")?.scrollIntoView({ block: "nearest" });
      // After a press, the status line says one current next step. It does not add to the earlier "press again" line.
      if (afterPress) said.textContent = spoke ? `${said.textContent} ${note.textContent}` : note.textContent;
      if (moved.length || (changed && !afterPress)) said.textContent = `${said.textContent} ${changed && !afterPress ? (sort(data).ready.length ? "List changed. Review it, then press Update." : "List changed. Nothing to update.") : ""} ${moved.map((i) => `${i.name} ${shortVersion(i.latest)} is out.`).join(" ")}`.replace(/\s+/g, " ").trim();
    });
  }

  close.onclick = () => dialog.close();
  // The state of Update when a press begins, so only a press that begins on an on button can install.
  const isOff = () => confirm.getAttribute("aria-disabled") === "true";
  const begin = () => { pressOff = isOff(); pressSig = !pressOff && data && phase === "ready" ? readySig() : null; };
  const drop = () => { pressOff = null; pressSig = null; };
  confirm.addEventListener("pointerdown", begin);
  confirm.addEventListener("keydown", (event) => { if (!event.repeat && (event.key === "Enter" || event.key === " ")) begin(); });
  confirm.addEventListener("pointercancel", drop);
  // A press that gives no click (a drag off the button, Space then Tab) is cleared by the next press anywhere else.
  // No timer clears it, because a touch screen can send the click of a real press in a later task.
  const elsewhere = (event) => { if (!confirm.contains(event.target)) drop(); };
  window.addEventListener("pointerdown", elsewhere, true);
  window.addEventListener("keydown", elsewhere, true);
  // A held Enter repeats. Only a new press can start an update, so a key held through a check does not install.
  confirm.addEventListener("keydown", (event) => { if (event.repeat && (event.key === "Enter" || event.key === " ")) event.preventDefault(); });
  cancel.onclick = () => dialog.close();
  // Check again stays in place, off, while its check runs. The focus stays on it, and the user moves it.
  title.tabIndex = -1;
  // A held Enter repeats. Only a new press starts a check, so a key held through one check does not start the next.
  again.addEventListener("keydown", (event) => { if (event.repeat && (event.key === "Enter" || event.key === " ")) event.preventDefault(); });
  again.onclick = () => {
    if (again.getAttribute("aria-disabled") === "true") return;
    again.focus();
    recheck();
  };
  // Esc closes this dialog only. The page under it must not also go up one page.
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  // A press on the backdrop closes the dialog, as the Usage dialog does.
  // The press and the release must both be on the backdrop, so a text selection that ends there does not close it.
  let downOnBackdrop = false;
  dialog.addEventListener("pointerdown", (event) => { downOnBackdrop = event.target === dialog; });
  dialog.addEventListener("click", (event) => event.target === dialog && downOnBackdrop && dialog.close());
  const back = returnTo(document.activeElement);
  // The age in the footer stays true while the dialog is open. A redraw keeps focus and says nothing.
  // Only the age text changes, so a selection in the table and the hover state stay.
  const tick = setInterval(() => {
    if (!open) return;
    if (phase === "checking") {
      sub.textContent = checkingText();
      return;
    }
    // When the list becomes old, the footer offers Check again.
    // An old list checks again by itself, so Update never runs on old targets.
    if (phase === "ready" && stale()) { staleCheck = true; recheck(true); return; }
    setNote(noteNow(sort(data).ready, false));
    const age = sub.querySelector(".update-age");
    if (age && at) age.textContent = ` The list is from ${recent() ? "less than a minute ago" : ago(at)}.`;
  }, 60000);
  // Each change of the run redraws the rows. When the run ends, the dialog checks again to show the new versions.
  // Each item that updates also checks again, so it leaves the list at once.
  let wasRunning = Boolean(run && !run.finished);
  let seen = updatedCount;
  const stopRun = onRun(() => {
    if (!open) return;
    const running = Boolean(run && !run.finished);
    if ((wasRunning && !running) || updatedCount > seen) recheck(false, true);
    else fill(false);
    wasRunning = running;
    seen = updatedCount;
  });
  // A failed update from before a reload keeps its reason and its Retry button.
  loadSaved();
  dialog.addEventListener("close", () => {
    stopRun();
    window.removeEventListener("pointerdown", elsewhere, true);
    window.removeEventListener("keydown", elsewhere, true);
    clearInterval(tick);
    clearTimeout(slow);
    open = false;
    scrollWatch.disconnect();
    dialog.remove();
    // The notice that opened the dialog can go away, so the focus then goes to the update button.
    setTimeout(() => {
      if (document.activeElement !== document.body) return;
      back();
      if (document.activeElement === document.body) document.getElementById("update-check")?.focus();
    });
  });
  document.body.append(dialog);
  // The first draw comes before the dialog opens, so it never opens with no title.
  recheck();
  // Cancel takes the focus first, so a stray Enter does not change the computer. The dialog gives it the focus once, as it opens.
  cancel.autofocus = true;
  dialog.showModal();
}

function copyOutput(item, button) {
  const done = (text) => { button.textContent = text; setTimeout(() => { if (button.isConnected) button.textContent = "Copy details"; }, 2000); };
  (navigator.clipboard ? navigator.clipboard.writeText(item.output) : Promise.reject(new Error("no clipboard"))).then(() => done("Copied"), () => done("Copy failed"));
}

// The list of a run, in a popover over the update button.
export function runList(onDone) {
  if (!run) return [];
  const label = { queued: "queued", running: "updating", done: "done", failed: "failed", cancelled: "cancelled" };
  // Each row and button has a key, so a redraw can give the focus back to the same control.
  const rows = run.items.map((item) => el("div", { className: "run-item", tabIndex: -1, dataset: { focusKey: `row:${item.id}` } },
    el("div", { className: "run-line" },
      el("span", {}, item.name),
      item.status === "queued" && item.seen !== false ? queuedButton(item.name, item.id)
        : el("span", { className: item.status === "failed" ? "run-failed" : "muted" },
          label[item.status], item.status === "running" && item.startedAt ? clock(item.startedAt) : "")),
    // A run that came back after a reload has no versions, so the line is left out.
    item.from || item.to ? el("span", { className: "muted" }, versions(item)) : null,
    item.failure ? el("span", { className: "muted run-failure" }, item.failure) : null,
    // Each failed item has its own Retry, so one failure does not run the others again.
    item.status === "failed" ? el("div", { className: "run-item-actions" },
      el("button", { type: "button", className: "small run-retry", ariaLabel: `Retry ${item.name}`, dataset: { focusKey: `retry:${item.id}` }, onclick: () => retryItem(item.id, onDone) }, "Retry"),
      // The whole installer output goes to the clipboard, as the row shows only its last line.
      item.output ? el("button", { type: "button", className: "small quiet", ariaLabel: `Copy the installer output for ${item.name}`, dataset: { focusKey: `copy:${item.id}` }, onclick: (event) => copyOutput(item, event.currentTarget) }, "Copy details") : null) : null));
  const actions = run.finished ? el("div", { className: "run-actions" }, el("button", { type: "button", className: "small quiet", dataset: { focusKey: "dismiss" }, onclick: dismissRun }, "Dismiss")) : null;
  return [...rows, actions];
}

// The short state for the update button: the count and name while it runs, then the result.
export function runLabel() {
  if (!run) return null;
  // A cancelled item is not part of the count.
  const items = run.items.filter((i) => i.status !== "cancelled");
  if (run.finished) {
    const failed = items.filter((i) => i.status === "failed").length;
    const done = items.length - failed;
    if (failed) return { short: `${failed} failed`, long: `${failed} of ${items.length} updates failed. Show why`, icon: "warn", busy: false, compact: `${failed} failed` };
    if (!done) return { short: "All cancelled", long: "You cancelled all updates. Show the update list.", icon: "check", busy: false, compact: "Done" };
    return { short: `Updated ${done}`, long: `Updated ${done} of ${items.length}. Show the list`, icon: "check", busy: false, compact: "Done" };
  }
  const total = items.length;
  const ended = items.filter((i) => ENDED.has(i.status)).length;
  const now = items.find((i) => i.status === "running");
  const at = Math.min(ended + 1, total);
  const running = items.filter((i) => i.status === "running").length;
  return {
    short: running > 1 ? `${ended}/${total} done` : now ? `${at}/${total} ${now.name}` : `Updating ${at} of ${total}`,
    long: running > 1 ? `Updating ${total}, ${ended} done. Show each update` : `Updating ${at} of ${total}${now ? `: ${now.name}` : ""}. Show each update`,
    icon: "sync", busy: true, done: ended, total, compact: `${at}/${total}`,
    say: now ? `Updating ${now.name}, ${at} of ${total}.` : "", sayKey: now?.id ?? "",
  };
}
