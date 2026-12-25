import { el, icon } from "./dom.js";
import { again, allHooks, asyncArea, device } from "./sources.js";
import { agentsTab } from "./deviceagents.js";
import { refreshNeeds } from "./deviceneeds.js";
import { filesTab, itemsTab } from "./devicetabs.js";
import { itemSplit } from "./deviceitem.js";

const TABS = [["overview", "Overview"], ["agents", "Agents"], ["plugins", "Plugins"], ["skills", "Skills"], ["hooks", "Hooks"], ["files", "Files"]];
const GIB = 1024 ** 3;
const GB = 1000 ** 3;

const page = {
  get: device.get,
  refresh: () => Promise.all([device.refresh(), allHooks.refresh().catch(() => null)]).then(([data]) => data),
};
const everything = { ...page, refresh: () => Promise.all([page.refresh(), refreshNeeds()]).then(([data]) => data) };

function overviewTab(data) {
  const facts = data.facts ?? {};
  const rows = [
    ["Chip", facts.chip],
    ["Cores", facts.cores],
    ["Memory", facts.memory && `${Math.round(facts.memory / GIB)} GB`],
    ["System", facts.os],
    ["Free storage", facts.free && `${Math.round(facts.free / GB)} GB${facts.size ? ` of ${Math.round(facts.size / GB)} GB` : ""}`],
  ].filter(([, value]) => value);
  return [rows.length
    ? el("div", { className: "fact-columns device-facts" }, ...rows.map(([label, value]) => el("div", { className: "fact" }, el("span", { className: "meta" }, label), el("span", {}, String(value)))))
    : el("p", { className: "muted" }, "whystack can’t read the facts of this Mac.")];
}

export function devicesArea(rerender, model, refresh, tab, agent, id = null, sub = null) {
  const open = TABS.some(([id]) => id === tab) ? tab : "overview";
  return asyncArea(page, null, null, (data, redraw, reload) => {
    const bodies = {
      overview: () => overviewTab(data),
      agents: () => agentsTab(data, agent, reload),
      files: () => filesTab(data, agent, model, refresh),
    };
    return [el("div", { className: "mode-panel device-panel" },
      el("div", { className: "mode-head" },
        el("div", { className: "mode-head-text" },
          el("div", { className: "mode-title" }, el("span", { className: "device-mark" }, icon("mac")), el("h1", {}, data.facts?.name || "This Mac"))),
        again(["agents", "plugins"].includes(open) ? everything : page, rerender, "Read again", "quiet")),
      el("nav", { className: "tabs", ariaLabel: "Parts of this device" }, ...TABS.map(([id, label]) => el("a", {
        className: `tab${id === open ? " active" : ""}`, href: `#/devices${id === "overview" ? "" : `/${id}`}`, ariaCurrent: id === open ? "page" : null, dataset: { label },
      }, label))),
      ...(bodies[open] ?? (() => (id ? itemSplit({ data, tab: open, id, sub, model, refresh, reload }) : itemsTab({ data, tab: open, agent, model, refresh, reload }))))())];
  }, rerender);
}
