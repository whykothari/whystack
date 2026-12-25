import { el } from "./dom.js";
import { withMark } from "./marks.js";

const scrolled = new Map();

export function deviceSplit(tab, items, selected, panel) {
  const rail = el("nav", { className: "rows split-list mode-rail", ariaLabel: tab[0].toUpperCase() + tab.slice(1) }, ...items.map((item) => el("a", {
    className: `row agent-rail-row${item.key === selected ? " active" : ""}`, href: item.href, ariaCurrent: item.key === selected ? "page" : null, dataset: { focusKey: `rail:${item.key}` },
  }, withMark(el("span", { title: item.name }, item.name), item.name, null, 20), item.twin ? el("span", { className: "rail-type" }, item.twin) : "", item.end ?? "")));
  const column = el("div", { className: "rail-col" }, rail);
  column.onscroll = () => scrolled.set(tab, column.scrollTop);
  requestAnimationFrame(() => {
    if (scrolled.has(tab)) column.scrollTop = scrolled.get(tab);
    else column.scrollTop = (rail.querySelector(".active")?.offsetTop ?? 0) - column.clientHeight / 2;
  });
  return el("div", { className: "split roles-split device-split" }, column, panel);
}
