import { el, icon, badge, getJson, postJson, toast } from "./dom.js";
import { message, say, askModal } from "./edit.js";
import { plural, firstSentence } from "./wizardparts.js";

const KINDS = [["plugin", "Plugins"], ["skill", "Skills"], ["mcp", "MCP servers"], ["role", "Roles"]];

const kept = { registries: [], search: "", opened: new Set() };

export const readRegistries = () => getJson("api/registries");

export async function registryChoices(kind) {
  const { registries } = await readRegistries();
  return registries.flatMap((r) => r.entries
    .filter((e) => e.kind === kind)
    .map((e) => ({ ...e, registry: r.name, marketplace: r.marketplace, about: firstSentence(e.description) })));
}

const undoable = new Map();
const itemKey = (kind, name) => `${kind}:${name}`;

function choiceCard(value, title, item, checked) {
  const page = item.page?.startsWith("https://")
    ? el("a", { href: item.page, target: "_blank", rel: "noopener", className: "small-text" }, "View source", icon("external"))
    : null;
  return el("label", { className: "registry-choice" },
    el("span", { className: "registry-choice-head" },
      el("input", { type: "radio", name: "clash-pick", value, checked }),
      el("strong", {}, title)),
    el("span", { className: "registry-choice-meta" },
      el("span", {}, item.shop ?? "yours"),
      el("span", { className: "muted" }, item.commit?.slice(0, 7) || "Unknown version")),
    el("p", {}, item.description || "No description."),
    page);
}

export async function copyEntry({ registry, kind, name }) {
  const pick = { registry, kind, name };
  const { clash } = await postJson("api/registries/pick", pick);
  const key = itemKey(kind, name);
  if (!clash) {
    undoable.delete(key);
    return true;
  }
  const cards = el("div", { className: "registry-compare" },
    choiceCard("installed", "Installed", clash.installed, true),
    choiceCard("new", "New", clash.incoming, false));
  const use = await askModal(`Which ${name} do you want?`, [
    el("p", { className: "muted" }, "Only one item can use a name. You can undo a replace once."),
    cards,
  ], [{ label: "Cancel", value: false }, { label: "Use selected", value: true, tone: "primary" }]);
  if (!use || cards.querySelector("input:checked")?.value !== "new") return false;
  await postJson("api/registries/pick", { ...pick, replace: true });
  undoable.set(key, { shop: registry, entry: name, kind: clash.incoming.kind, name });
  return true;
}

function catalog(registry, updates) {
  const entries = registry.entries.map((e) => ({ ...e }));
  const attach = (item, action) => {
    if (item.shop !== registry.name) return;
    const kind = item.kind === "skills" ? "skill" : item.kind === "roles" ? "role" : "plugin";
    let row = entries.find((e) => e.kind === kind && e.name === item.entry && !e.from);
    if (!row) {
      row = { kind, name: item.entry, id: `${item.entry}@${registry.name}`, inStack: true };
      entries.push(row);
    }
    row[action] = item;
  };
  for (const item of updates) attach(item, "update");
  for (const item of undoable.values()) attach(item, "undo");
  return { ...registry, entries };
}

function itemButton(entry, action, act) {
  const item = entry[action];
  const { kind, name } = item;
  const undo = action === "undo";
  const label = undo ? "Undo" : "Update";
  const work = async () => {
    const result = await postJson(`api/registries/item/${action}`, { kind, name });
    const key = itemKey(entry.kind, name);
    if (undo) undoable.delete(key);
    else if (result.changed !== false) undoable.set(key, item);
  };
  return el("button", { type: "button", ariaLabel: `${label} ${name}`,
    onclick: () => act(undo ? `Restoring ${name}.` : `Updating ${name}.`, work, undo ? `Restored ${name}.` : `Updated ${name}.`) },
  icon(undo ? "undo" : "sync"), label);
}

function age(at) {
  if (!at) return "No copy yet";
  const hours = Math.floor((Date.now() / 1000 - at) / 3600);
  if (hours < 1) return "Updated less than an hour ago";
  return hours < 48 ? `Updated ${plural(hours, "hour")} ago` : `Updated ${plural(Math.floor(hours / 24), "day")} ago`;
}

function entryRow(entry, registry, act) {
  const id = `${entry.kind}:${entry.id}:${entry.from ?? ""}`;
  let end;
  if (entry.update || entry.undo) {
    end = el("div", { className: "button-row" }, badge("in your stack"),
      entry.update && itemButton(entry, "update", act), entry.undo && itemButton(entry, "undo", act));
  }
  else if (entry.from) end = el("span", { className: "muted small-text" }, `Comes with ${entry.from}`);
  else if (entry.installed) end = badge("in your stack");
  else {
    const add = el("button", { type: "button", ariaLabel: `Add ${entry.name} to your stack`, onclick: () => act(`Adding ${entry.name}.`, () => copyEntry({ ...entry, registry: registry.name }), `Added ${entry.name} to your stack.`) }, icon("plus"), "Add");
    add.dataset.focusKey = id;
    end = el("div", { className: "button-row" }, entry.inStack ? badge("Name in use") : null,
      registry.marketplace && entry.kind === "plugin" ? el("a", { href: "#/roles", className: "small-text" }, "Add it to a role") : null, add);
  }
  return el("div", { className: "row registry-row" },
    el("span", { className: "registry-main" },
      el("strong", {}, entry.name, entry.version ? el("span", { className: "muted small-text" }, ` ${entry.version}`) : null),
      entry.description ? el("span", { className: "muted small-text" }, firstSentence(entry.description)) : null),
    end);
}

export function registriesArea(refreshModel) {
  const status = message();
  const body = el("div", {}, el("p", { className: "muted" }, "Reading the registries."));
  const search = el("input", { type: "search", className: "search", placeholder: "Find in all registries", ariaLabel: "Find in all registries", spellcheck: false });
  const url = el("input", { type: "text", placeholder: "owner/repo or a git URL", ariaLabel: "Address of the registry", spellcheck: false, autocomplete: "off" });
  const ref = el("input", { type: "text", placeholder: "branch or tag (optional)", ariaLabel: "Branch or tag", spellcheck: false, autocomplete: "off" });
  const name = el("input", { type: "text", placeholder: "name (optional)", ariaLabel: "Name of the registry", spellcheck: false, autocomplete: "off" });
  const opened = kept.opened;
  let busy = false;

  const act = async (text, work, done, changesStack = true) => {
    if (busy) return;
    busy = true;
    body.inert = true;
    say(status, text);
    try {
      const result = await work();
      if (result === false) return say(status, "");
      if (changesStack) await refreshModel(done);
      else toast(done);
      say(status, "");
      if (body.isConnected) await load();
    } catch (error) {
      say(status, error.message, "warn");
    } finally {
      busy = false;
      body.inert = false;
    }
  };

  const remove = async (registry) => {
    const answer = await postJson("api/registries/remove", { name: registry.name });
    if (answer.ok) return true;
    const go = await askModal(`Remove ${registry.name}?`, [
      el("p", {}, "These modes use a plugin from it. The plugin then has no registry."),
      el("ul", {}, ...answer.usedBy.map((u) => el("li", {}, u))),
    ], [{ label: "Cancel", value: false }, { label: "Remove", value: true, tone: "primary" }]);
    if (!go) return false;
    await postJson("api/registries/remove", { name: registry.name, yes: true });
    return true;
  };

  const card = (registry, q) => {
    const hits = registry.entries.filter((e) => !q || `${e.name} ${e.description} ${e.from ?? ""}`.toLowerCase().includes(q));
    if (q && !hits.length) return null;
    const counts = KINDS.map(([kind, label]) => [label, registry.entries.filter((e) => e.kind === kind).length]).filter(([, n]) => n);
    const groups = KINDS.map(([kind, label]) => [label, kind, hits.filter((e) => e.kind === kind)]).filter(([, , list]) => list.length);
    return el("section", { className: "registry gap" },
      el("div", { className: "product-head" }, el("h2", {}, registry.name), registry.builtIn ? badge("built in") : null, registry.marketplace ? badge("marketplace") : null),
      el("p", { className: "meta" }, `${registry.source}${registry.ref ? ` at ${registry.ref}` : ""} · ${age(registry.fetchedAt)}`),
      registry.error ? el("p", { className: "small-text warn" }, `The last refresh failed${registry.commit ? ", so this is the old copy" : ""}. ${registry.error}`) : null,
      counts.length ? el("p", { className: "muted" }, counts.map(([label, n]) => `${label}: ${n}`).join(" · ")) : null,
      el("div", { className: "button-row" },
        el("button", { type: "button", ariaLabel: `Refresh ${registry.name}`, onclick: () => act(`Refreshing ${registry.name}.`, () => postJson("api/registries/update", { name: registry.name }), `Refreshed ${registry.name}.`, false) }, icon("sync"), "Refresh"),
        registry.builtIn ? null : el("button", { type: "button", className: "quiet", ariaLabel: `Remove ${registry.name}`, onclick: () => act(`Removing ${registry.name}.`, () => remove(registry), `Removed ${registry.name}.`) }, icon("trash"), "Remove")),
      ...groups.map(([label, kind, list]) => {
        const key = `${registry.name}:${kind}`;
        const box = el("details", { className: "more", open: Boolean(q) || opened.has(key) }, el("summary", {}, `${label} (${list.length})`),
          el("div", { className: "rows" }, ...list.map((e) => entryRow(e, registry, act))));
        box.addEventListener("toggle", () => {
          if (search.value.trim()) return;
          if (box.open) opened.add(key);
          else opened.delete(key);
        });
        return box;
      }));
  };

  const draw = () => {
    const q = search.value.trim().toLowerCase();
    const cards = kept.registries.map((r) => card(r, q)).filter(Boolean);
    body.replaceChildren(...(cards.length ? cards : [el("p", { className: "muted" }, "No entry matches.")]));
  };

  async function load() {
    const data = await readRegistries();
    kept.registries = data.registries.map((r) => catalog(r, data.updates ?? []));
    draw();
    if (data.refreshing) setTimeout(() => body.isConnected && !busy && load().catch(() => {}), 2000);
  }

  search.value = kept.search;
  search.oninput = () => {
    kept.search = search.value;
    draw();
  };
  if (kept.registries.length) draw();
  load().catch((error) => body.replaceChildren(el("p", { className: "warn" }, error.message)));
  const form = el("form", { className: "button-row registry-form", onsubmit: (event) => {
    event.preventDefault();
    act("Reading the registry.", () => postJson("api/registries/add", { url: url.value, ref: ref.value, name: name.value }), "Added the registry. If it is a marketplace, run whystack link.");
  } }, url, ref, name, el("button", { type: "submit" }, icon("plus"), "Add a registry"));
  return [
    el("h1", {}, "Registries"),
    el("p", { className: "muted" }, "Where new plugins, skills, and MCP servers come from. whystack keeps a copy of each registry on this computer. Add copies an entry into your stack."),
    form,
    status,
    search,
    body,
  ];
}
