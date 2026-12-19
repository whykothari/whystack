import { el, icon, badge, getJson, postJson } from "./dom.js";
import { askModal, outsideServers } from "./edit.js";
import { firstSentence, plural } from "./wizardparts.js";
import { mark } from "./registries.js";

const TAG_TIPS = {
  hosted: "Runs on the maker's server. The agent connects to it by URL.",
  "runs on Mac": "A package that the agent starts on this Mac.",
  token: "Needs a token or key.",
};

function tagBadge(t) {
  const b = badge(t, t === "token" ? "warning" : "muted");
  if (TAG_TIPS[t]) b.title = TAG_TIPS[t];
  return b;
}

const tagsOf = (s) => [s.inputs.some((i) => i.secret) ? "token" : null, s.remote ? "hosted" : "runs on Mac"].filter(Boolean);
const slug = (name) => name.toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "");

function serverMark(s) {
  const box = mark(s.title ?? s.name);
  if (s.icon) {
    const img = el("img", { src: s.icon, alt: "", loading: "lazy", onerror: () => img.remove() });
    box.append(img);
  }
  return box;
}

function serverRow(s, sub, tags, onAdd) {
  const title = s.title ?? s.name;
  return el("div", { className: "market-row" }, serverMark(s),
    el("span", { className: "market-main" },
      el("strong", {}, title),
      sub ? el("span", { className: "muted small-text market-about" }, sub) : null,
      tags.length ? el("span", { className: "pick-tags" }, ...tags.map(tagBadge)) : null),
    el("button", { type: "button", className: "icon-button market-add", ariaLabel: `Add ${title}`, title: "Add", onclick: onAdd }, icon("plus")));
}

async function askInputs(s) {
  if (!s.inputs.length) return {};
  const fields = s.inputs.map((input) => [input.name, el("input", { type: input.secret ? "password" : "text", autocomplete: "off", spellcheck: false, placeholder: input.name, ariaLabel: input.name })]);
  const go = await askModal(`Values for ${s.title ?? s.name}`, [
    el("p", { className: "muted" }, "A token goes to the macOS Keychain. The stack file holds only ${NAME}."),
    el("div", { className: "market-form" }, ...fields.map(([, field]) => field)),
  ], [{ label: "Cancel", value: false }, { label: "Add", value: true, tone: "primary" }]);
  return go ? Object.fromEntries(fields.filter(([, f]) => f.value).map(([name, f]) => [name, f.value])) : null;
}

export function registryServers(redraw) {
  let state = { q: null, list: [], next: null, error: "", busy: false };
  let timer = null;
  const read = (q, cursor) => getJson(`api/mcp/registry?q=${encodeURIComponent(q)}${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ""}`);
  const take = (q, data) => {
    if (state.q !== q) return;
    const seen = new Set(state.list.map((s) => s.id));
    state.list = [...state.list, ...(data.servers ?? []).filter((s) => !seen.has(s.id))];
    state.next = data.next ?? null;
    state.error = data.error && !state.list.length ? data.error : "";
  };
  const run = async (q, cursor) => {
    try {
      take(q, await read(q, cursor));
    } catch (error) {
      if (state.q === q) state.error = error.message;
    }
    state.busy = false;
    redraw();
  };
  const search = (q) => {
    if (state.q === q) return;
    clearTimeout(timer);
    state = { q, list: [], next: null, error: "", busy: true };
    timer = setTimeout(() => run(q), 350);
  };
  const more = () => {
    if (!state.next || state.busy) return;
    state.busy = true;
    redraw();
    run(state.q, state.next);
  };
  return { search, more, get: () => state };
}

export function registrySection(source, onPick) {
  const { list, next, error, busy } = source.get();
  const rows = list.map((s) => serverRow(s, firstSentence(s.description ?? ""), tagsOf(s), async () => {
    const secrets = await askInputs(s);
    if (secrets) onPick({ ...s, secrets });
  }));
  const note = error ? el("p", { className: "small-text warn" }, error)
    : busy && !list.length ? el("p", { className: "muted small-text" }, "Searching the MCP registry.")
      : !list.length ? el("p", { className: "muted small-text" }, "No server in the MCP registry matches.") : null;
  const more = next ? el("button", { type: "button", className: "quiet small-text", disabled: busy, onclick: source.more }, busy ? "Reading more." : "Show more", icon("chevron")) : null;
  return el("section", { className: "market-section", ariaLabel: "From the MCP registry" },
    el("div", { className: "market-section-head" }, el("h2", {}, "From the MCP registry"), list.length ? el("span", { className: "muted small-text" }, plural(list.length, "server")) : null),
    note,
    rows.length ? el("div", { className: "market-grid" }, ...rows) : null,
    more);
}

export function macServers(redraw) {
  let list = null;
  getJson("api/mcp?dir=~").then((data) => {
    list = outsideServers(data).filter((s) => !s.name.startsWith("plugin:") && !s.name.includes(" ")).map((s) => ({
      name: s.name, agents: ["claude", "codex"].filter((a) => s[a]).map((a) => (a === "claude" ? "Claude" : "Codex")).join(" · "),
    }));
  }, () => (list = [])).finally(redraw);
  return (q, onPick) => {
    const rows = (list ?? []).filter((s) => !q || s.name.toLowerCase().includes(q)).map((s) => serverRow(s, `On this Mac · ${s.agents}`, [], () => onPick(s)));
    if (!rows.length) return null;
    return el("section", { className: "market-section", ariaLabel: "On this Mac" },
      el("div", { className: "market-section-head" }, el("h2", {}, "On this Mac")),
      el("div", { className: "market-grid" }, ...rows));
  };
}

export const serverPick = (taken) => {
  const unique = (base) => {
    let n = base || "server";
    for (let i = 2; taken(n); i++) n = `${base}-${i}`;
    return n;
  };
  return {
    registry: (s) => ({ name: unique(slug(s.name)), source: "registry", definition: s.definition, inputs: s.inputs, secrets: s.secrets, icon: s.icon, title: s.title }),
    mac: (s) => ({ name: unique(slug(s.name)), source: "mac", installed: true, from: s.name, inputs: [] }),
    custom: (raw) => ({ name: unique(slug(raw)), source: "custom", inputs: [] }),
  };
};

export async function pluginFromServer(s) {
  const name = slug(s.name);
  const about = firstSentence(s.description ?? "").replace(/\s+/g, " ").trim();
  const description = (about || `The ${s.title ?? s.name} MCP server.`).slice(0, 120);
  const result = await postJson("api/stack/plugin", { dry: false, name, description, skills: [],
    servers: [{ name, installed: false, definition: s.definition, secrets: s.secrets ?? {} }] });
  return { name, note: [`Made the plugin ${name}. Add it to a role, then run whystack link.`, ...(result.warnings ?? [])].join(" ") };
}
