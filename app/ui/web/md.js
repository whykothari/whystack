import { el } from "./dom.js";

const INLINE = /(`[^`]+`)|(\*\*[^*]+\*\*)|(\*[^*\s][^*]*\*|_[^_\s][^_]*_)|(\[[^\]]+\]\([^)\s]+\))/g;

function inline(text) {
  const out = [];
  let last = 0;
  for (const match of text.matchAll(INLINE)) {
    if (match.index > last) out.push(text.slice(last, match.index));
    const [whole, code, bold, em, link] = match;
    if (code) out.push(el("code", {}, code.slice(1, -1)));
    else if (bold) out.push(el("strong", {}, ...inline(bold.slice(2, -2))));
    else if (em) out.push(el("em", {}, ...inline(em.slice(1, -1))));
    else if (link) {
      const [, label, href] = /^\[([^\]]+)\]\(([^)\s]+)\)$/.exec(link);
      out.push(/^https?:\/\//.test(href) ? el("a", { href, target: "_blank", rel: "noopener noreferrer" }, ...inline(label)) : el("span", {}, ...inline(label)));
    } else out.push(whole);
    last = match.index + whole.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

const cells = (line) => line.trim().replace(/^\||\|$/g, "").split("|").map((cell) => cell.trim());

export function withoutFrontmatter(text) {
  const match = /^---\r?\n[\s\S]*?\r?\n---\r?\n?/.exec(text ?? "");
  return match ? text.slice(match[0].length) : text ?? "";
}

export function markdown(text) {
  const lines = (text ?? "").replace(/\r\n/g, "\n").split("\n");
  const blocks = [];
  let i = 0;
  const take = (test) => {
    const start = i;
    while (i < lines.length && test(lines[i])) i++;
    return lines.slice(start, i);
  };
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = /^\s*(```|~~~)/.exec(line);
    if (fence) {
      i++;
      const body = take((l) => !l.trim().startsWith(fence[1]));
      i++;
      blocks.push(el("pre", {}, el("code", {}, body.join("\n"))));
      continue;
    }
    const heading = /^(#{1,6})\s+(.*)$/.exec(line);
    if (heading) {
      blocks.push(el(`h${Math.min(6, heading[1].length + 2)}`, {}, ...inline(heading[2])));
      i++;
      continue;
    }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
      blocks.push(el("hr"));
      i++;
      continue;
    }
    if (/^\s*\|/.test(line)) {
      const rows = take((l) => /^\s*\|/.test(l)).filter((l) => !/^\s*\|?\s*:?-{2,}/.test(l)).map(cells);
      const [head, ...body] = rows;
      blocks.push(el("div", { className: "md-table" }, el("table", {},
        el("thead", {}, el("tr", {}, ...head.map((c) => el("th", {}, ...inline(c))))),
        el("tbody", {}, ...body.map((r) => el("tr", {}, ...r.map((c) => el("td", {}, ...inline(c)))))))));
      continue;
    }
    if (/^\s*>/.test(line)) {
      const quote = take((l) => /^\s*>/.test(l)).map((l) => l.replace(/^\s*>\s?/, ""));
      blocks.push(el("blockquote", {}, ...markdown(quote.join("\n"))));
      continue;
    }
    const item = /^\s*([-*+]|\d+[.)])\s+/;
    if (item.test(line)) {
      const ordered = /\d/.test(item.exec(line)[1]);
      const items = [];
      for (const l of take((l) => item.test(l) || (/^\s{2,}\S/.test(l) && !!l.trim()))) {
        if (item.test(l)) items.push(l.replace(item, ""));
        else items[items.length - 1] += ` ${l.trim()}`;
      }
      blocks.push(el(ordered ? "ol" : "ul", {}, ...items.map((t) => el("li", {}, ...inline(t)))));
      continue;
    }
    const rest = take((l) => l.trim() && !/^(#{1,6}\s|\s*```|\s*~~~|\s*>|\s*\||\s*([-*+]|\d+[.)])\s)/.test(l));
    const para = rest.length ? rest : [lines[i++]];
    blocks.push(el("p", {}, ...inline(para.map((l) => l.trim()).join(" "))));
  }
  return blocks;
}
