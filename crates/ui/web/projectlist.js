import { el, badge, getJson, keepFocus } from "./dom.js";
import { sortHeads, sortBy } from "./sortcol.js";

const facts = new Map();
const order = { key: "name", dir: 1 };
const READERS = 3;

const COLUMNS = [
  { key: "name", label: "Name", value: (p) => p.name },
  { key: "path", label: "Path", value: (p) => p.dir },
  { key: "size", label: "Size", num: true, first: -1, value: (p) => facts.get(p.dir)?.size ?? -1 },
  { key: "created", label: "Created", num: true, first: -1, value: (p) => facts.get(p.dir)?.created ?? -1 },
  { key: "updated", label: "Updated", num: true, first: -1, value: (p) => facts.get(p.dir)?.updated ?? -1 },
];

function sizeText(bytes) {
  const units = ["KB", "MB", "GB", "TB"];
  let [n, at] = [bytes / 1000, 0];
  while (n >= 999.5 && at < units.length - 1) [n, at] = [n / 1000, at + 1];
  return `${n < 10 && at ? n.toFixed(1) : Math.round(n)} ${units[at]}`;
}
const day = (seconds) => new Date(seconds * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

function fill(cells, found, exists = true) {
  const text = (value, say) => (!found && exists ? "…" : value == null ? "–" : say(value));
  cells.size.textContent = text(found?.size, sizeText);
  for (const key of ["created", "updated"]) {
    cells[key].textContent = text(found?.[key], day);
    cells[key].title = found?.[key] ? new Date(found[key] * 1000).toLocaleString() : "";
  }
  if (found?.error) cells.size.title = found.error;
}

export function projectList(projects, href) {
  const rows = new Map();
  const head = el("div", { className: "role-row role-head" });
  const body = el("div", { className: "role-family", role: "list", ariaLabel: "Projects" });
  const row = (project) => {
    const cells = Object.fromEntries(["size", "created", "updated"].map((key) => [key, el("span", { className: "role-num" })]));
    fill(cells, facts.get(project.dir), project.exists);
    rows.set(project.dir, cells);
    const item = el("div", { className: "role-row", role: "listitem" },
      el("span", { className: "role-line" }, el("a", { className: "role-open", href: href(project.dir) }, el("span", { className: "role-leaf" }, project.name)),
        project.exists ? null : badge("missing", "warning"),
        project.differs ? badge("setup differs", "warning") : null),
      el("span", { className: "role-about", title: project.dir }, project.dir),
      cells.size, cells.created, cells.updated);
    item.onclick = (event) => {
      if (!event.target.closest("a")) location.hash = href(project.dir);
    };
    return item;
  };
  const draw = () => {
    head.replaceChildren(...sortHeads(COLUMNS, order, () => keepFocus(head, draw)));
    body.replaceChildren(...sortBy(projects, order, COLUMNS).map(row));
  };
  draw();
  const node = el("div", { className: "role-list project-list" }, head, body);
  return { node, draw, update: (dir) => rows.has(dir) && fill(rows.get(dir), facts.get(dir)) };
}

export async function readFacts(projects, shown, update, done) {
  const left = projects.filter((p) => p.exists);
  const next = async () => {
    for (let p = left.shift(); p && shown(); p = left.shift()) {
      const found = await getJson(`api/project/facts?dir=${encodeURIComponent(p.dir)}`).catch((error) => ({ error: error.message }));
      facts.set(p.dir, found);
      update(p.dir);
    }
  };
  await Promise.all(Array.from({ length: READERS }, next));
  if (shown() && !["name", "path"].includes(order.key)) done();
}
