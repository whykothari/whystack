import { el, icon } from "./dom.js";

export function sortHeads(columns, sort, redraw) {
  return columns.map((column) => {
    const on = sort.key === column.key;
    const button = el("button", { type: "button", className: "sort", title: `Sort by ${column.label.toLowerCase()}` },
      column.label, icon(on ? (sort.dir > 0 ? "sortUp" : "sortDown") : "sortBoth"));
    button.onclick = () => {
      Object.assign(sort, on ? { dir: -sort.dir } : { key: column.key, dir: column.first ?? 1 }, { picked: true });
      redraw();
    };
    return el("span", { role: "columnheader", className: column.num ? "role-num" : "", ariaSort: on ? (sort.dir > 0 ? "ascending" : "descending") : null }, button);
  });
}

export function sortBy(list, sort, columns) {
  const column = columns.find((c) => c.key === sort.key);
  if (!column) return list;
  const name = (item) => String(columns[0].value(item));
  return [...list].sort((a, b) => {
    const [x, y] = [column.value(a), column.value(b)];
    const order = typeof x === "number" ? x - y : String(x).localeCompare(String(y));
    return order * sort.dir || name(a).localeCompare(name(b));
  });
}
