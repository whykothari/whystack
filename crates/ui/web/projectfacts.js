import { el, getJson } from "./dom.js";
import { day, readOne, sizeText } from "./projectlist.js";

const SHOWN = 6;
const seen = new Map();

function languageBar(languages) {
  const total = languages.reduce((sum, l) => sum + l.bytes, 0);
  const rest = languages.slice(SHOWN).reduce((sum, l) => sum + l.bytes, 0);
  const rows = [...languages.slice(0, SHOWN), ...(rest ? [{ name: "Other", color: "var(--faint)", bytes: rest }] : [])]
    .map((l) => ({ ...l, share: (l.bytes / total) * 100 }));
  const piece = (row) => {
    const part = el("span", { title: `${row.name} ${row.share.toFixed(1)}%` });
    part.style.setProperty("flex-grow", String(row.share));
    part.style.setProperty("background", row.color);
    return part;
  };
  const label = (row) => {
    const dot = el("span", { className: "language-dot", ariaHidden: "true" });
    dot.style.setProperty("background", row.color);
    return el("li", {}, dot, el("strong", {}, row.name), el("span", { className: "muted" }, `${row.share.toFixed(1)}%`));
  };
  return [
    el("div", { className: "language-bar", ariaHidden: "true" }, ...rows.map(piece)),
    el("ul", { className: "language-list", ariaLabel: "Languages" }, ...rows.map(label)),
  ];
}

export function projectFacts(dir) {
  const box = el("section", { className: "project-facts", ariaLabel: "Project facts" });
  const found = seen.get(dir) ?? {};
  seen.set(dir, found);
  const fact = (name, value) => el("span", {}, el("span", { className: "muted" }, `${name} `), value);
  const draw = () => box.replaceChildren(
    el("p", { className: "fact-line" },
      fact("Size", found.facts ? (found.facts.size != null ? sizeText(found.facts.size) : "–") : "…"),
      found.facts?.updated ? fact("Updated", day(found.facts.updated)) : "",
      found.facts?.created ? fact("Created", day(found.facts.created)) : ""),
    ...(found.languages?.length ? languageBar(found.languages) : []));
  draw();
  readOne(dir).then((facts) => {
    found.facts = facts;
    draw();
  });
  getJson(`api/project/languages?dir=${encodeURIComponent(dir)}`).then(({ languages }) => {
    found.languages = languages;
    draw();
  }).catch(() => {});
  return box;
}
