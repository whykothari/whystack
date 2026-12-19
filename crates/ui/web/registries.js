import { el, icon, getJson, postJson } from "./dom.js";
import { message, say, askModal } from "./edit.js";
import { firstSentence } from "./wizardparts.js";

export const readRegistries = () => getJson("api/registries");

export async function registryChoices(kind) {
  const { registries } = await readRegistries();
  return registries.flatMap((r) => r.entries
    .filter((e) => e.kind === kind)
    .map((e) => ({ ...e, registry: r.name, marketplace: r.marketplace, about: firstSentence(e.description) })));
}

export const undoable = new Map();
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

export function itemButton(item, undo, act) {
  return el("button", { type: "button", ariaLabel: `${undo ? "Undo" : "Update"} ${item.name}`,
    onclick: () => act(undo ? `Restoring ${item.name}.` : `Updating ${item.name}.`, async () => {
      const result = await postJson(`api/registries/item/${undo ? "undo" : "update"}`, { kind: item.kind, name: item.name });
      if (undo) undoable.delete(itemKey(item.kind, item.name));
      else if (result.changed !== false) undoable.set(itemKey(item.kind, item.name), item);
    }, undo ? `Restored ${item.name}.` : `Updated ${item.name}.`) }, icon(undo ? "undo" : "sync"), undo ? "Undo" : "Update");
}

const PAGE_KINDS = { plugins: ["plugins", "mods"], hooks: ["hooks"], skills: ["skills"], roles: ["roles"] };

export function updatesBox(area, refresh) {
  const kinds = PAGE_KINDS[area];
  const status = message();
  const rows = el("div", { className: "rows" });
  const box = el("section", { className: "item-updates", hidden: true, ariaLabel: "Updates from the registries" }, el("h2", {}, "Registry updates"), rows, status);
  let busy = false;
  const act = async (text, work, done) => {
    if (busy) return;
    busy = true;
    box.inert = true;
    say(status, text);
    try {
      await work();
      await refresh(done);
    } catch (error) {
      say(status, error.message, "warn");
      box.inert = false;
    } finally {
      busy = false;
    }
  };
  const button = (item, undo) => itemButton(item, undo, act);
  const draw = (updates) => {
    const items = new Map();
    for (const item of updates) items.set(itemKey(item.kind, item.name), { update: item });
    for (const [key, item] of undoable) items.set(key, { ...items.get(key), undo: item });
    const own = [...items.values()].filter(({ update, undo }) => kinds.includes((update ?? undo).kind));
    rows.replaceChildren(...own.map(({ update, undo }) => {
      const item = update ?? undo;
      const line = update ? `${item.shop} has a newer version: ${item.installedCommit.slice(0, 7)} to ${item.commit.slice(0, 7)}.` : `Updated from ${item.shop}. You can undo it once.`;
      return el("div", { className: "row registry-row" },
        el("span", { className: "registry-main" }, el("strong", {}, item.name), el("span", { className: "muted small-text" }, line)),
        el("div", { className: "button-row" }, update ? button(update, false) : null, undo ? button(undo, true) : null));
    }));
    box.hidden = !own.length;
  };
  const load = () => readRegistries().then((data) => {
    draw(data.updates ?? []);
    if (data.refreshing) setTimeout(() => box.isConnected && !busy && load(), 2000);
  }, () => {});
  if (kinds) load();
  return box;
}

export const KIND_LABEL = { plugin: "Plugin", skill: "Skill", mcp: "MCP server", role: "Role" };
const PAGE_OF = { skill: "skills", role: "roles" };
export const pageOf = (entry) => `#/${PAGE_OF[entry.kind] ?? "plugins"}/${encodeURIComponent(entry.name)}`;
export const itemHref = (shop, entry) => `#/marketplace/${[shop, entry.kind, entry.name].map(encodeURIComponent).join("/")}`;

const initials = (name) => (name.split(/[-_.\s]+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join("") || "?").toUpperCase();
const HUES = [350, 20, 42, 150, 175, 200, 225, 255, 280, 315];
const hue = (name) => HUES[[...name].reduce((h, c) => Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0, 2166136261) % HUES.length];

export function mark(name, shop, logo) {
  const box = el("span", { className: "market-mark", ariaHidden: "true" }, initials(name));
  box.style.setProperty("--hue", hue(name));
  if (logo) {
    const img = el("img", { src: `registry-icons/${encodeURIComponent(shop)}/${encodeURIComponent(name)}`, alt: "", loading: "lazy", onerror: () => img.remove() });
    box.append(img);
  }
  return box;
}
