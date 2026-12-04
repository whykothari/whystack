import { el, icon, postJson, toast, versionText } from "./dom.js";
import { run, listeners, versions, ACTIVE, saved, checkAgain, unsure, loadSaved, elapsed, cancelItem } from "./updaterun.js";

export let everyItem = [];
export const setEveryItem = (items) => { everyItem = items; };
export const label = (i) => (everyItem.filter((j) => j.name === i.name).length > 1 ? `${i.name} ${i.kind === "app" ? "app" : "CLI"}` : i.name);

const selfUpdating = (i) => /updates itself/i.test(i.note ?? "") || i.source === "the app";
export const sentence = (text) => {
  const t = text.replace(/\.+$/, "");
  return /^\S+ is not on PATH/.test(t) ? t : t.charAt(0).toUpperCase() + t.slice(1);
};

const LOOKUP = new Set(["npm", "Homebrew", "Homebrew cask", "Claude installer", "Muse launcher"]);

const NO_INSTALLER = "Unknown installer";
const SOURCE_LABEL = { "the app": "The app" };
const installer = (i) => (i.source === "its own updater" ? `${i.name} installer` : SOURCE_LABEL[i.source] ?? i.source);

export function via(i) {
  if (i.outdated && i.command) return installer(i);
  if (i.outdated && !i.command && selfUpdating(i)) return i.kind === "app" ? "Restart the app" : "Restart";
  if (i.outdated && !i.command) return i.site ? "Website" : i.kind === "app" ? "In the app" : "Its installer";
  if (selfUpdating(i)) return "Automatic";
  if (!i.source || i.source === "unknown") return i.site ? "Website" : NO_INSTALLER;
  return installer(i);
}
export function ago(at) {
  if (!at) return "";
  const m = Math.floor((Date.now() - at) / 60000);
  if (m < 1) return "just now";
  if (m < 60) return `${plural(m, "minute", "minutes")} ago`;
  const h = Math.floor(m / 60);
  return h < 24 ? `${plural(h, "hour", "hours")} ago` : `${plural(Math.floor(h / 24), "day", "days")} ago`;
}
export function hint(failure) {
  const missing = /^(\S+) is not on PATH/.exec(failure ?? "");
  if (missing) return `Install ${missing[1]} or add it to PATH first.`;
  if (/gave no reply/.test(failure ?? "")) return "Restart whystack-ui, then try again.";
  if (/took more than|stopped the check after/.test(failure ?? "")) return "Timed out. Try again later.";
  if (/fetch|network|load failed/i.test(failure ?? "")) return "Refresh the page.";
  return "Error. Try again later.";
}
export const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
const cell = (...nodes) => el("span", { role: "cell" }, ...nodes);
const nameCell = (...nodes) => el("span", { role: "rowheader" }, ...nodes);
export const chip = (text) => el("span", { className: "kind-chip" }, text);
export const kind = (i) => (i.kind !== "app" ? "CLI" : i.withCli ? "App + CLI" : "App");
const byName = (a, b) => a.name.localeCompare(b.name);
function kindWords(list) {
  const apps = list.filter((i) => i.kind === "app").length;
  if (!apps) return ["CLI", "CLIs"];
  if (apps === list.length) return ["app", "apps"];
  return ["item", "items"];
}
const COLUMNS = 4;

export function sort(data) {
  const items = data?.items ?? [];
  const outdated = items.filter((i) => i.outdated);
  const rest = items.filter((i) => !i.outdated);
  const current = rest.filter((i) => i.installed && i.latest);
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

function group(text, lead = false, count = null) {
  const head = el("span", { role: "rowheader" }, text, count === null ? "" : el("span", { className: "update-count" }, el("span", { className: "visually-hidden" }, ", "), String(count)));
  head.setAttribute("aria-colspan", String(COLUMNS));
  return el("div", { className: `update-group${lead ? " act" : ""}`, role: "row" }, head);
}

const outIcon = () => {
  const i = icon("external");
  i.classList.add("out");
  return i;
};

export function changelogLink(name, url, key, news = false, strong = false) {
  if (!url) return "";
  const link = el("a", { className: strong ? "changelog news strong" : news ? "changelog news" : "changelog", href: url, target: "_blank", rel: "noopener noreferrer", ariaLabel: `${news ? `What's new in ${name}` : `Changelog for ${name}`} (opens in a new tab)` }, el("span", { className: "changelog-text" }, news ? "What's new" : "Changelog"), outIcon());
  link.dataset.focusKey = `changelog:${key}`;
  return link;
}

export const fullName = (name, tag) => (!tag || name.toLowerCase().endsWith(` ${String(tag).toLowerCase()}`) ? name : `${name} ${tag}`);

function copyTip(name, command, key) {
  const id = `copy-tip-${key.replace(/\W/g, "-")}`;
  const ask = "Check it yourself with this command:";
  const say = el("span", { className: "copy-tip-say", ariaLive: "polite" }, ask);
  const button = el("button", { type: "button", className: "command-tip-button", ariaLabel: `Copy command for ${name}` }, icon("copy"));
  button.setAttribute("aria-describedby", id);
  button.dataset.focusKey = `copy:${key}`;
  const back = (ms) => setTimeout(() => { say.textContent = ask; }, ms);
  button.onclick = () => (navigator.clipboard ? navigator.clipboard.writeText(command) : Promise.reject(new Error("no clipboard"))).then(
    () => { say.textContent = "Copied:"; back(2000); },
    () => { say.textContent = "Select the command to copy it:"; back(4000); });
  return el("span", { className: "command-tip copy-tip" }, button, el("span", { className: "command-tip-text", role: "tooltip", id }, say, el("code", {}, command)));
}

export function unreadVersion(i, fresh = true) {
  const lastOnly = !i.installed && Boolean(i.lastKnown);
  const latest = i.latest ? ["latest ", versionText(i.latest)] : via(i) !== NO_INSTALLER && LOOKUP.has(i.source) ? [`latest not read${fresh ? ". Check again" : ""}`] : null;
  const bits = [lastOnly ? ["last known ", versionText(i.lastKnown)] : null, latest].filter(Boolean);
  return el("span", { className: "update-unread" },
    el("span", { className: "mono muted" }, i.installed ? versionText(i.installed) : "Not read"),
    ...bits.map((bit) => el("span", { className: "mono faint" }, " · ", ...bit)),
    i.command ? copyTip(fullName(i.name, kind(i)), i.command, i.id) : "");
}

function getLink(name, url, key) {
  const link = el("a", { className: "changelog get-link", href: url, target: "_blank", rel: "noopener noreferrer", ariaLabel: `Download page for ${name} (opens in a new tab)` }, el("span", { className: "changelog-text" }, "Download page"), outIcon());
  link.dataset.focusKey = `get:${key}`;
  return link;
}

export function commandTip(command, key) {
  const id = `command-${key.replace(/\W/g, "-")}`;
  const button = el("button", { type: "button", className: "command-tip-button", ariaLabel: "Command" }, icon("info"));
  button.setAttribute("aria-describedby", id);
  return el("span", { className: "command-tip" }, button, el("code", { className: "command-tip-text", role: "tooltip", id }, command));
}

const line = (name, tag, version, how, url, { lead = false, hand = false, getUrl = null, key = name, command = null, news = false, strong = false, groupName = "", onUpdate = null } = {}) => el("div", { className: `update-line${lead ? " act" : ""}${hand ? " hand" : ""}`, role: "row" },
  nameCell(el("span", { className: "update-name" }, name), tag && fullName(name, tag) !== name ? chip(tag) : "", groupName ? el("span", { className: "visually-hidden" }, `, ${groupName}`) : ""),
  cell(version),
  cell(getUrl ? "" : el("span", { className: "update-how" }, el("span", { className: "muted" }, how), command ? commandTip(command, key) : ""), getUrl ? getLink(fullName(name, tag), getUrl, key) : "",
  ),
  cell(onUpdate ? rowButton(fullName(name, tag), key, onUpdate, "list") : "",
    changelogLink(fullName(name, tag), url, key, news, strong) || el("span", { className: "visually-hidden" }, "No changelog")));

function confirmStopped(name, key) {
  const yes = el("button", { type: "button", className: "small", ariaLabel: `Yes, the ${name} installer stopped`, dataset: { focusKey: `update:${key}` }, onclick: () => {
    postJson("api/updates/confirm", { id: key }).then(() => loadSaved(), (error) => toast(error.message));
  } }, icon("check"), "Yes, it stopped");
  return el("span", { className: "update-how" }, el("span", { className: "muted" }, "Result unknown. Did the installer stop?"), yes);
}

function rowButton(name, key, onUpdate, scope = "row") {
  if (unsure.has(key)) return confirmStopped(name, key);
  const found = run?.items.find((i) => i.id === key);
  const item = found && found.status !== "cancelled" ? found : saved.has(key) && !found ? { status: "failed" } : null;
  const busy = item && ACTIVE.has(item.status);
  const text = !item ? "Update" : item.status === "running" ? "Updating" : item.status === "queued" ? "Queued" : item.status === "done" ? "Updated" : item.lost ? "Check versions" : "Retry";
  const off = Boolean(busy) || item?.status === "done";
  const button = el("button", { type: "button", className: `small update-row${item?.status === "running" ? " spinning" : ""}${item?.status === "queued" ? " queued" : ""}`, ariaLabel: `${text} ${name}`, dataset: { focusKey: `update:${key}` }, onclick: () => {
    if (off) return;
    if (item?.lost) checkAgain(item);
    else onUpdate();
  } },
    item?.status === "running" ? icon("sync") : item?.status === "queued" ? icon("history") : item?.status === "done" ? icon("check") : item?.status === "failed" ? icon("warn") : "", text,
    item?.status === "running" && item.startedAt ? clock(item.startedAt) : "");
  if (off) button.setAttribute("aria-disabled", "true");
  if (busy) button.ariaBusy = "true";
  if (item?.status === "queued" && item.seen !== false) return queuedButton(name, key);
  return item?.status === "failed" ? withReason(button, key, scope) : button;
}

let armedKey = null;
export function queuedButton(name, key, small = true) {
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
  button.addEventListener("blur", () => setTimeout(() => {
    if (!button.isConnected || button.contains(document.activeElement)) return;
    if (armedKey === key) armedKey = null;
    button.classList.remove("armed");
  }));
  return button;
}

export const clock = (startedAt) => el("span", { className: "elapsed", dataset: { started: String(startedAt) } }, ` ${elapsed(Date.now() - startedAt)}`);
export const tickElapsed = (root) => root.querySelectorAll(".elapsed[data-started]").forEach((span) => { span.textContent = ` ${elapsed(Date.now() - Number(span.dataset.started))}`; });
export const stableHtml = (html) => html.replace(/(<span class="elapsed"[^>]*>)[^<]*(<\/span>)/g, "$1$2").replace(/ armed"/g, '"');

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

function withReason(button, key, scope) {
  const item = run?.items.find((i) => i.id === key);
  const failure = item ? item.failure : saved.get(key);
  if (!failure) return button;
  const id = `reason-${scope}-${key.replace(/\W/g, "-")}`;
  button.setAttribute("aria-describedby", id);
  return el("span", { className: "reason-tip" }, button, el("span", { className: "reason-tip-text", role: "tooltip", id }, failure));
}

export const change = (i) => el("span", { className: "mono update-change" },
  el("span", { className: "muted" }, i.installed ? versionText(i.installed) : "not read"),
  el("span", { className: "update-to" },
    el("span", { className: "update-arrow", ariaHidden: "true" }, " → "),
    el("span", { className: "visually-hidden" }, " to "),
    el("strong", {}, i.latest ? versionText(i.latest) : "newest")));

const version = (v, quiet = false) => (v ? el("span", { className: quiet ? "mono muted" : "mono" }, versionText(v))
  : el("span", { className: "muted" }, "Version not read"));

function foldRow(count, what, open, toggle, rows) {
  const button = el("button", { type: "button", className: "update-fold", ariaExpanded: String(open), onclick: toggle },
    icon("chevron"), open ? `Hide ${count} that need no action` : `Show ${count} more: ${what}`);
  button.dataset.focusKey = "fold";
  if (open) button.setAttribute("aria-controls", Array.from({ length: rows }, (_, n) => `update-rest-${n}`).join(" "));
  const head = el("span", { role: "cell" }, button);
  head.setAttribute("aria-colspan", String(COLUMNS));
  return el("div", { className: "update-group fold", role: "row" }, head);
}

export function versionTable(data, parts, fresh, folded, toggle, updateRow = null) {
  const readyName = fresh ? "Ready to update" : "Available at the last check";
  const handName = fresh ? "Update by hand" : "By hand at the last check";
  const act = (i) => line(i.name, kind(i), change(i), via(i), i.changelog, { lead: fresh, key: i.id, command: i.command, news: true, groupName: readyName, onUpdate: fresh && updateRow ? () => updateRow(i) : null });
  const hand = (i) => line(i.name, kind(i), change(i), via(i), i.changelog, { lead: fresh, hand: true, getUrl: selfUpdating(i) ? null : i.site, key: i.id, news: true, groupName: handName });
  const fold = parts.ready.length + parts.byHand.length > 0;
  const row = (groupName) => (i) => {
    if (parts.unknown.includes(i)) return line(i.name, kind(i), unreadVersion(i, fresh), via(i), i.changelog, { key: i.id, groupName, getUrl: via(i) === "Website" ? i.site : null, command: i.command, strong: via(i) === NO_INSTALLER });
    return line(i.name, kind(i), version(i.installed, fold), via(i), i.changelog, { key: i.id, groupName });
  };
  const part = (label, list) => (list.length ? [group(label, false, list.length), ...[...list].sort(byName).map(row(label))] : []);
  const rest = [
    ...part("Up to date", parts.current),
    ...part("Update themselves", parts.self),
    data.whystack ? group("This app") : null,
    data.whystack ? line("whystack", "", version(data.whystack, fold), "whystack repo", null, { groupName: "This app" }) : null,
  ].filter(Boolean);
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

export const placeholder = () => el("div", { className: "update-skeleton", ariaHidden: "true" },
  el("div", { className: "head" }, el("span", {}, "Name"), el("span", {}, "Version"), el("span", {}, "How it updates"), el("span", {})),
  ...[2, 1, 1].flatMap((rows, g) => [el("div", { className: "group" }, el("span", {})),
    ...Array.from({ length: rows }, () => el("div", { className: ["two", "three", "hint"][g] }, el("span", {}), el("span", {}), el("span", {}), el("span", {})))]),
  el("div", { className: "group fold" }, el("span", {})));

export function spoken(parts) {
  const names = (list) => list.map(label).join(", ");
  return [
    parts.ready.length ? `${plural(parts.ready.length, "update", "updates")} ready: ${names(parts.ready)}.` : "Nothing for whystack to update.",
    parts.byHand.length ? `${parts.byHand.length} to update by hand: ${names(parts.byHand)}.` : "",
    parts.current.length ? `${parts.current.length} up to date.` : "",
    parts.self.length ? `${parts.self.length} update themselves.` : "",
    parts.unknown.length ? `Not checked: ${names(parts.unknown)}.` : "",
  ].filter(Boolean).join(" ");
}

export function next(parts) {
  if (!parts.ready.length && !parts.byHand.length && !parts.unknown.length && !parts.current.length && !parts.self.length) return "whystack found none on this computer.";
  const names = (list) => list.map(label).sort().join(" and ");
  const byHand = parts.byHand.length && parts.ready.length ? `${parts.byHand.length} by hand.` : "";
  const unread = parts.unknown.length ? `${parts.unknown.length} not checked.` : "";
  const sites = parts.byHand.every((i) => i.site);
  const handStep = !sites ? "whystack cannot run these. Each row says how to update." : parts.byHand.length > 1 ? "Get the new versions from each maker's site." : "Get the new version from the maker's site.";
  const runs = parts.ready.length ? `whystack runs the ${parts.ready.length === 1 ? "command" : `${parts.ready.length} commands`} below.` : handStep;
  if (parts.ready.length || parts.byHand.length) return [runs, byHand, unread].filter(Boolean).join(" ");
  const self = parts.self.length === 1 ? "1 item updates itself." : parts.self.length ? `${parts.self.length} items update themselves.` : "";
  const unreadNames = parts.unknown.length === 1 ? `${names(parts.unknown)} was not checked.` : parts.unknown.length ? `${parts.unknown.length} items were not checked. See Not checked.` : "";
  return [unreadNames, self].filter(Boolean).join(" ") || `${plural(parts.current.length, "item", "items")} checked.`;
}

export function ignoreHeldKey(button) {
  button.addEventListener("keydown", (event) => { if (event.repeat && (event.key === "Enter" || event.key === " ")) event.preventDefault(); });
}
