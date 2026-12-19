import { el } from "./dom.js";

const INLINE = /(`[^`]+`)|(\*\*[^*]+\*\*)|(\*[^*\s][^*]*\*|_[^_\s][^_]*_)|(!\[[^\]]*\]\([^)\s]+\))|(\[(?:!\[[^\]]*\]\([^)\s]+\)|[^\]])+\]\([^)\s]+\))|(<img\s[^>]*>)/g;
const attr = (tag, name) => new RegExp(`\\s${name}\\s*=\\s*"([^"]*)"`, "i").exec(tag)?.[1] ?? "";

function image(src, alt, picture, width = "") {
  const url = picture?.(src);
  const img = url ? el("img", { className: "md-img", src: url, alt, loading: "lazy" }) : el("span", { className: "muted" }, alt);
  if (url && /^\d+$/.test(width)) img.width = Number(width);
  return img;
}

function inline(text, picture) {
  const out = [];
  let last = 0;
  for (const match of text.matchAll(INLINE)) {
    if (match.index > last) out.push(text.slice(last, match.index));
    const [whole, code, bold, em, img, link, tag] = match;
    if (code) out.push(el("code", {}, code.slice(1, -1)));
    else if (bold) out.push(el("strong", {}, ...inline(bold.slice(2, -2), picture)));
    else if (em) out.push(el("em", {}, ...inline(em.slice(1, -1), picture)));
    else if (img) {
      const [, alt, src] = /^!\[([^\]]*)\]\(([^)\s]+)\)$/.exec(img);
      out.push(image(src, alt, picture));
    } else if (tag) out.push(image(attr(tag, "src"), attr(tag, "alt"), picture, attr(tag, "width")));
    else if (link) {
      const [, label, href] = /^\[(.+)\]\(([^)\s]+)\)$/.exec(link);
      out.push(/^https?:\/\//.test(href) ? el("a", { href, target: "_blank", rel: "noopener noreferrer" }, ...inline(label, picture)) : el("span", {}, ...inline(label, picture)));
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

export function markdown(text, picture = null) {
  const spans = (t) => inline(t, picture);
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
    if (/^\s*<\/?[a-z][^>]*>\s*$/i.test(line) && !/<img\s/i.test(line)) {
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
      blocks.push(el(`h${Math.min(6, heading[1].length + 2)}`, {}, ...spans(heading[2])));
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
        el("thead", {}, el("tr", {}, ...head.map((c) => el("th", {}, ...spans(c))))),
        el("tbody", {}, ...body.map((r) => el("tr", {}, ...r.map((c) => el("td", {}, ...spans(c)))))))));
      continue;
    }
    if (/^\s*>/.test(line)) {
      const quote = take((l) => /^\s*>/.test(l)).map((l) => l.replace(/^\s*>\s?/, ""));
      blocks.push(el("blockquote", {}, ...markdown(quote.join("\n"), picture)));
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
      blocks.push(el(ordered ? "ol" : "ul", {}, ...items.map((t) => el("li", {}, ...spans(t)))));
      continue;
    }
    const rest = take((l) => l.trim() && !/^(#{1,6}\s|\s*```|\s*~~~|\s*>|\s*\||\s*([-*+]|\d+[.)])\s)/.test(l));
    const para = rest.length ? rest : [lines[i++]];
    blocks.push(el("p", {}, ...spans(para.map((l) => (l.trim().startsWith("<") ? l.replace(/<\/?(?!img\b)[a-z][^>]*>/gi, "") : l).trim()).join(" "))));
  }
  return blocks;
}
