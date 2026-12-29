import { el, icon, badge, openInspector, closeInspector, toast, shortVersion } from "./dom.js";
import { enqueue, resumeRun, onRun, afterCheck, updatedSoFar } from "./updaterun.js";
import { updateControl, via, commandTip, chip, change, kind, changelogLink, sort, fullName, unreadVersion } from "./updaterows.js";
import { again, asyncArea, savedFirst } from "./sources.js";

export const updates = savedFirst("api/updates");
export function askUpdate(item, onDone) {
  const yes = el("button", { type: "button", className: "primary" }, icon("download"), `Update ${item.name}`);
  yes.onclick = () => {
    closeInspector();
    enqueue([item], onDone);
    if (location.hash !== "#/updates") toast(`The update for ${item.name} is queued. Check its progress with the update button at the bottom of the sidebar.`);
  };
  openInspector(`Update ${item.name}`,
    el("p", {}, `${shortVersion(item.installed) ?? "?"} to ${shortVersion(item.latest) ?? "the newest version"}, through ${item.source}.`),
    el("p", {}, el("code", {}, item.command)),
    el("p", { className: "warn" }, "This changes programs on this computer. Close the agent sessions that use it first."),
    el("p", { className: "muted" }, "Updates run one at a time for Homebrew and for each npm prefix. Updates with different installers or npm prefixes can run at the same time."),
    yes);
}
let pageRerender = null;
let refreshTimer = null;
export const refreshUpdates = () => {
  clearTimeout(refreshTimer);
  refreshTimer = setTimeout(() => {
    if (location.hash.startsWith("#/updates")) pageRerender?.();
  }, 300);
};
afterCheck(refreshUpdates);
let updatedSeen = 0;
onRun(() => {
  if (updatedSoFar() === updatedSeen) return;
  updatedSeen = updatedSoFar();
  refreshUpdates();
});
function updateRow(item, unread = false) {
  const version = item.outdated ? change(item) : unread ? unreadVersion(item)
    : el("span", { className: "mono muted" }, item.installed ? shortVersion(item.installed) : "version unknown");
  return el("div", { className: "row update-row" },
    el("div", { className: "update-who" },
      el("div", { className: "product-head" }, el("strong", {}, item.name), chip(kind(item))),
      el("span", { className: "update-how small-text" }, el("span", { className: "muted" }, via(item)), item.command ? commandTip(item.command, `page-${item.id}`) : "")),
    el("div", { className: "update-version" }, version, item.outdated ? "" : changelogLink(fullName(item.name, kind(item)), item.changelog, item.id)),
    item.outdated ? el("div", { className: "update-act" }, item.command ? updateControl(item, () => enqueue([item], refreshUpdates)) : badge("Update manually"),
      changelogLink(fullName(item.name, kind(item)), item.changelog, item.id, true)) : null);
}
export function updatesArea(rerender) {
  pageRerender = rerender;
  resumeRun(refreshUpdates);
  return asyncArea(updates, "Updates", "Agent CLIs and apps. whystack updates each one with its installer.", (data) => {
    const parts = sort(data);
    const outdated = [...parts.ready, ...parts.byHand];
    const groups = [["Ready to update", outdated], ["Not checked", parts.unknown], ["Up to date", parts.current], ["Update themselves", parts.self]].filter(([, list]) => list.length);
    return [
      el("div", { className: "section-head" }, el("h2", {}, groups[0]?.[0] ?? "Up to date"), again(updates, rerender, "Check again")),
      outdated.length || parts.unknown.length ? null : el("p", {}, "Everything that the page can check is up to date."),
      ...groups.flatMap(([name, list], n) => [n ? el("h2", {}, name) : null, el("div", { className: "rows" }, ...list.map((i) => updateRow(i, list === parts.unknown)))]),
    ];
  }, rerender);
}
export function readUpdates(fresh = false) {
  if (fresh === "quiet") return updates.refresh();
  if (fresh) updates.forget();
  return updates.get();
}
