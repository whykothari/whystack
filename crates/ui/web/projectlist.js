import { el, badge, getJson, keepFocus } from "./dom.js";
import { mark } from "./marks.js";
import { sortHeads, sortBy } from "./sortcol.js";

const KEY = "whystack-ui.project-facts";
const facts = new Map(savedFacts());
const reading = new Map();
const order = { key: "name", dir: 1 };
const READERS = 2;

const COLUMNS = [
  { key: "name", label: "Name", value: (p) => (p.holder ? `${p.holder}/${p.leaf}` : p.leaf) },
  { key: "path", label: "Path", value: (p) => p.dir },
  { key: "size", label: "Size", num: true, first: -1, value: (p) => facts.get(p.dir)?.size ?? -1 },
  { key: "created", label: "Created", num: true, first: -1, value: (p) => facts.get(p.dir)?.created ?? -1 },
  { key: "updated", label: "Updated", num: true, first: -1, value: (p) => facts.get(p.dir)?.updated ?? -1 },
];

function savedFacts() {
  try {
    return JSON.parse(localStorage.getItem(KEY)) ?? [];
  } catch {
    return [];
  }
}
function saveFacts() {
  try {
    localStorage.setItem(KEY, JSON.stringify([...facts].filter(([, found]) => !found.error)));
  } catch {}
}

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

export function withHolders(projects) {
  const parent = (dir) => dir.slice(0, dir.lastIndexOf("/"));
  const holders = new Set(projects.map((p) => parent(p.dir)));
  return projects.map((p) => {
    const leaf = p.dir.split("/").at(-1);
    if (holders.has(p.dir)) return { ...p, leaf, head: true, box: p.dir };
    const box = parent(p.dir);
    return { ...p, leaf, box, holder: box === "~" ? "" : box.split("/").at(-1) };
  });
}

function families(projects) {
  const boxes = new Map();
  for (const p of sortBy(projects, order, COLUMNS)) boxes.set(p.box, [...(boxes.get(p.box) ?? []), p]);
  const list = [...boxes.values()].map((box) => box.sort((a, b) => Boolean(b.head) - Boolean(a.head)));
  const first = new Map(list.map((box) => [box[0], box]));
  return sortBy([...first.keys()], order, COLUMNS).map((p) => first.get(p));
}

export function projectList(projects, href, picked, onPick) {
  const boxes = new Map();
  const rows = new Map();
  const head = el("div", { className: "role-row role-head" });
  const body = el("div", { role: "list", ariaLabel: "Projects" });
  const all = el("input", { type: "checkbox", ariaLabel: "Pick all projects" });
  const pickChanged = () => {
    const count = projects.filter((p) => picked.has(p.dir)).length;
    all.checked = count === projects.length;
    all.indeterminate = count > 0 && !all.checked;
    onPick();
  };
  const pick = (dir, on) => (on ? picked.add(dir) : picked.delete(dir));
  all.onchange = () => {
    projects.forEach((p) => {
      pick(p.dir, all.checked);
      boxes.get(p.dir).checked = all.checked;
    });
    pickChanged();
  };
  const row = (project, kind) => {
    const box = el("input", { type: "checkbox", checked: picked.has(project.dir), ariaLabel: `Pick ${project.name}` });
    box.onchange = () => {
      pick(project.dir, box.checked);
      pickChanged();
    };
    boxes.set(project.dir, box);
    const cells = Object.fromEntries(["size", "created", "updated"].map((key) => [key, el("span", { className: "role-num" })]));
    fill(cells, facts.get(project.dir), project.exists);
    rows.set(project.dir, cells);
    const item = el("div", { className: `role-row ${kind}`, role: "listitem" },
      el("label", { className: "pick-hit" }, box),
      mark(project.leaf, null, 28),
      el("span", { className: "role-line" }, el("a", { className: "role-open", href: href(project.dir) },
        ...(project.holder ? [el("span", { className: "role-parent" }, project.holder), el("span", { className: "role-slash" }, "/")] : []), el("span", { className: "role-leaf" }, project.leaf)),
        project.exists ? null : badge("missing", "warning"),
        project.differs ? badge("setup differs", "warning") : null),
      el("span", { className: "role-about", title: project.dir }, project.dir),
      cells.size, cells.created, cells.updated);
    item.onclick = (event) => {
      if (!event.target.closest("a, label")) location.hash = href(project.dir);
    };
    return item;
  };
  const draw = () => {
    head.replaceChildren(el("label", { className: "pick-hit" }, all), ...sortHeads(COLUMNS, order, () => keepFocus(head, draw)));
    body.replaceChildren(...families(projects).map((box) => el("div", { className: "role-family", role: "none" },
      ...box.map((p) => row(p, box[0].head && !p.head ? "sub" : "")))));
  };
  draw();
  pickChanged();
  const node = el("div", { className: "role-list project-list" }, head, body);
  return { node, draw, update: (dir) => rows.has(dir) && fill(rows.get(dir), facts.get(dir)) };
}

function readOne(dir) {
  if (!reading.has(dir)) {
    reading.set(dir, getJson(`api/project/facts?dir=${encodeURIComponent(dir)}`)
      .catch((error) => ({ error: error.message }))
      .finally(() => reading.delete(dir)));
  }
  return reading.get(dir);
}

export async function readFacts(projects, shown, update, done) {
  const read = new Set();
  const keep = (dir, found) => {
    facts.set(dir, found);
    read.add(dir);
    update(dir);
  };
  const heads = new Set(projects.filter((p) => p.head).map((p) => p.dir));
  const inside = (p) => !p.head && heads.has(p.box);
  const pass = async (left) => {
    const next = async () => {
      for (let p = left.shift(); p && shown(); p = left.shift()) {
        const { projects: inner = {}, ...found } = await readOne(p.dir);
        for (const [dir, item] of Object.entries(inner)) keep(dir, item);
        keep(p.dir, found);
      }
    };
    await Promise.all(Array.from({ length: READERS }, next));
  };
  const there = projects.filter((p) => p.exists);
  await pass(there.filter((p) => !inside(p)));
  await pass(there.filter((p) => !read.has(p.dir)));
  saveFacts();
  if (shown() && !["name", "path"].includes(order.key)) done();
}
