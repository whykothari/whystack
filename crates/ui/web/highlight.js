import { el } from "./dom.js";

const LIMIT = 200000;
const NUMBER = ["number", /-?\b\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?\b/y];
const DOUBLE = ["string", /"(?:\\.|[^"\\])*"?/y];
const SINGLE = ["string", /'(?:\\.|[^'\\])*'?/y];
const URL = ["url", /\bhttps?:\/\/[^\s<>()"'`]+[^\s<>()"'`.,;:!?]/y];
const HASH_COMMENT = ["comment", /(?<![^\s])#.*/y];

const RULES = {
  toml: [
    ["comment", /#.*/y],
    ["section", /(?<=^\s*)\[\[?[^\]]*\]\]?/y],
    ["key", /(?<=^\s*)[\w.-]+(?=\s*=)|(?<=^\s*)"[^"]*"(?=\s*=)/y],
    ["string", /"""[\s\S]*?(?:"""|$)|'''[\s\S]*?(?:'''|$)/y],
    DOUBLE,
    SINGLE,
    ["literal", /\b(?:true|false)\b/y],
    NUMBER,
  ],
  json: [
    ["key", /"(?:\\.|[^"\\])*"(?=\s*:)/y],
    DOUBLE,
    ["literal", /\b(?:true|false|null)\b/y],
    NUMBER,
  ],
  yaml: [
    HASH_COMMENT,
    ["punct", /^(?:---|\.\.\.)\s*$/y],
    ["punct", /(?<=^\s*)-(?=\s|$)/y],
    ["key", /(?<=^\s*(?:-\s+)?)[^\s#:'"\-][^:#]*?(?=:(?:\s|$))|(?<=^\s*(?:-\s+)?)"[^"]*"(?=:(?:\s|$))/y],
    DOUBLE,
    SINGLE,
    ["literal", /(?<=:\s+|-\s+)(?:true|false|null|yes|no|~)(?=\s*$)/y],
    ["punct", /(?<=:\s+)[|>][-+]?(?=\s*$)/y],
    NUMBER,
  ],
  sh: [
    HASH_COMMENT,
    DOUBLE,
    SINGLE,
    ["var", /\$\{[^}]*\}|\$[\w@#?*$!-]/y],
    ["keyword", /\b(?:if|then|else|elif|fi|for|in|do|done|while|until|case|esac|function|return|local|export|readonly|exit|set|shift|break|continue)\b/y],
    NUMBER,
  ],
  py: [
    ["comment", /#.*/y],
    ["string", /[rbfuRBFU]{0,2}(?:"(?:\\.|[^"\\])*"?|'(?:\\.|[^'\\])*'?)/y],
    ["keyword", /\b(?:and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield)\b/y],
    ["literal", /\b(?:True|False|None)\b/y],
    NUMBER,
  ],
  js: [
    ["comment", /\/\/.*|\/\*.*?(?:\*\/|$)/y],
    DOUBLE,
    SINGLE,
    ["string", /`(?:\\.|[^`\\])*`?/y],
    ["keyword", /\b(?:as|async|await|break|case|catch|class|const|continue|default|delete|do|else|export|extends|finally|for|from|function|if|import|in|instanceof|interface|let|new|of|return|static|switch|throw|try|type|typeof|var|void|while|yield)\b/y],
    ["literal", /\b(?:true|false|null|undefined|this)\b/y],
    NUMBER,
  ],
  txt: [URL],
  mdInline: [
    ["comment", /<!--.*?(?:-->|$)/y],
    ["code", /`[^`]+`/y],
    ["strong", /\*\*[^*]+\*\*|__[^_]+__/y],
    ["em", /\*[^*\s][^*]*\*|(?<![\w])_[^_\s][^_]*_(?![\w])/y],
    ["link", /!?\[[^\]]*\]\([^)\s]*\)/y],
    URL,
  ],
};

const TYPES = { toml: "toml", json: "json", jsonc: "json", yaml: "yaml", yml: "yaml", md: "md", markdown: "md", txt: "txt", sh: "sh", bash: "sh", zsh: "sh", py: "py", js: "js", mjs: "js", cjs: "js", jsx: "js", ts: "js", tsx: "js" };

export const languageOf = (path) => TYPES[/\.([a-z0-9]+)$/i.exec(path ?? "")?.[1]?.toLowerCase()] ?? null;

function tokens(line, rules) {
  const out = [];
  let plain = "";
  let at = 0;
  while (at < line.length) {
    let hit = null;
    for (const [kind, rule] of rules) {
      rule.lastIndex = at;
      const match = rule.exec(line);
      if (match && match[0].length) {
        hit = [kind, match[0]];
        break;
      }
    }
    if (!hit) {
      plain += line[at++];
      continue;
    }
    if (plain) out.push(["", plain]);
    plain = "";
    out.push(hit);
    at += hit[1].length;
  }
  if (plain) out.push(["", plain]);
  return out;
}

function markdownLine(line, state) {
  if (state.front) {
    if (/^(?:---|\.\.\.)\s*$/.test(line)) {
      state.front = false;
      return [["punct", line]];
    }
    return tokens(line, RULES.yaml);
  }
  if (state.first && /^---\s*$/.test(line)) {
    state.front = true;
    return [["punct", line]];
  }
  const fence = /^\s*(`{3,}|~{3,})/.exec(line);
  if (state.fence) {
    if (fence && fence[1][0] === state.fence[0] && fence[1].length >= state.fence.length) state.fence = "";
    return [["code", line]];
  }
  if (fence) {
    state.fence = fence[1];
    return [["code", line]];
  }
  if (/^\s{0,3}#{1,6}(?:\s|$)/.test(line)) return [["heading", line]];
  if (/^\s{0,3}(?:[-*_]\s*){3,}$/.test(line)) return [["punct", line]];
  const lead = /^\s*(?:>\s*)*(?:(?:[-*+]|\d+[.)])(?=\s))?/.exec(line)[0];
  return [...(lead.trim() ? [["punct", lead]] : lead ? [["", lead]] : []), ...tokens(line.slice(lead.length), RULES.mdInline)];
}

function blockLines(lines, rules) {
  let inside = false;
  return lines.map((line) => {
    let head = [];
    let rest = line;
    if (inside) {
      const end = line.indexOf("*/");
      if (end < 0) return [["comment", line]];
      head = [["comment", line.slice(0, end + 2)]];
      rest = line.slice(end + 2);
      inside = false;
    }
    const out = [...head, ...tokens(rest, rules)];
    const last = out.at(-1);
    inside = last?.[0] === "comment" && last[1].startsWith("/*") && !last[1].endsWith("*/");
    return out;
  });
}

function lineTokens(text, language) {
  const lines = text.split("\n");
  if (language === "md") {
    const state = { first: true, front: false, fence: "" };
    return lines.map((line) => {
      const out = markdownLine(line, state);
      state.first = false;
      return out;
    });
  }
  if (language === "js") return blockLines(lines, RULES.js);
  return lines.map((line) => tokens(line, RULES[language]));
}

function paint(target, text, language) {
  const nodes = [];
  lineTokens(text, language).forEach((parts, i) => {
    if (i) nodes.push("\n");
    for (const [kind, part] of parts) nodes.push(kind ? el("span", { className: `hl-${kind}` }, part) : part);
  });
  if (text.endsWith("\n")) nodes.push(" ");
  target.replaceChildren(...nodes);
}

export function coloredText(text, path, props = {}) {
  const pre = el("pre", props);
  const language = languageOf(path);
  if (language && text.length <= LIMIT) paint(pre, text, language);
  else pre.textContent = text;
  return pre;
}

const COPIED = ["font", "letterSpacing", "tabSize", "paddingTop", "paddingRight", "paddingBottom", "paddingLeft", "borderTopWidth", "borderRightWidth", "borderBottomWidth", "borderLeftWidth", "borderRadius"];

export function colorArea(area, path) {
  const language = languageOf(path);
  if (!language) return area;
  const colors = el("pre", { className: "code-colors", ariaHidden: "true" });
  const box = el("div", { className: "code-box" }, area, colors);
  const draw = () => {
    if (!colors.parentNode) return;
    const plain = area.value.length > LIMIT;
    box.classList.toggle("plain", plain);
    if (plain) colors.replaceChildren();
    else paint(colors, area.value, language);
    colors.scrollTop = area.scrollTop;
    colors.scrollLeft = area.scrollLeft;
  };
  const copy = () => {
    const style = getComputedStyle(area);
    for (const name of COPIED) colors.style[name] = style[name];
  };
  area.addEventListener("input", draw);
  area.addEventListener("scroll", () => {
    colors.scrollTop = area.scrollTop;
    colors.scrollLeft = area.scrollLeft;
  });
  new ResizeObserver(() => {
    copy();
    colors.scrollTop = area.scrollTop;
  }).observe(area);
  draw();
  return box;
}
