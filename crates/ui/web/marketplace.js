import { el, icon, badge, getJson, postJson } from "./dom.js";
import { message, say, askModal } from "./edit.js";
import { firstSentence, plural } from "./wizardparts.js";
import { KIND_LABEL, copyEntry, itemButton, itemHref, pageOf, readRegistries, undoable } from "./registries.js";
import { mark, shopIcon } from "./marks.js";
import { macServers, pluginFromServer, registrySection, registryServers } from "./marketreg.js";

const TABS = [["all", "All"], ["plugin", "Plugins"], ["skill", "Skills"], ["mcp", "MCP servers"], ["hook", "Hooks"]];
const BRINGS = { skill: "Plugins with skills", mcp: "Plugins with MCP servers", hook: "Plugins with hooks" };
const SHOWN = 6;
const SCANS = { ath: "Agent Trust Hub", socket: "Socket", snyk: "Snyk" };
const RISK_TONE = { safe: "on", low: "on", medium: "warning", high: "warning", critical: "warning" };
const pageView = { q: "", tab: "all", open: new Set() };
const repoOf = (url) => url.replace(/^https:\/\/github\.com\//, "").replace(/\.git$/, "");

function age(at) {
  if (!at) return "no copy yet";
  const hours = Math.floor((Date.now() / 1000 - at) / 3600);
  if (hours < 1) return "refreshed less than an hour ago";
  return hours < 48 ? `refreshed ${plural(hours, "hour")} ago` : `refreshed ${plural(Math.floor(hours / 24), "day")} ago`;
}

function moreMenu(items) {
  const opener = el("button", { type: "button", className: "icon-button market-more", ariaLabel: "Marketplace actions", title: "More", ariaHaspopup: "menu", ariaExpanded: "false" }, icon("more"));
  const menu = el("div", { className: "role-menu market-menu", popover: "auto", role: "menu", ariaLabel: "Marketplace actions" },
    ...items.map(([label, action]) => el("button", { type: "button", className: "role-menu-item", role: "menuitem", onclick: () => {
      menu.hidePopover();
      action();
    } }, label)));
  menu.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    const box = opener.getBoundingClientRect();
    menu.style.setProperty("top", `${Math.round(box.bottom + 4)}px`);
    menu.style.setProperty("left", `${Math.round(box.right - 220)}px`);
  });
  menu.addEventListener("toggle", (event) => {
    opener.ariaExpanded = String(event.newState === "open");
    if (event.newState === "open") menu.querySelector(".role-menu-item")?.focus();
  });
  opener.popoverTargetElement = menu;
  return [opener, menu];
}

export function marketBrowse(refresh, opts = {}) {
  const view = opts.tab ? { q: "", tab: opts.tab, open: new Set() } : pageView;
  const status = message();
  const body = el("div", {}, el("p", { className: "muted" }, "Reading the marketplaces."));
  const search = el("input", { type: "search", className: "search", value: view.q, placeholder: "Search plugins, skills, MCP servers, and hooks", ariaLabel: "Search the marketplaces", spellcheck: false });
  const tabs = el("div", { className: "market-tabs", role: "group", ariaLabel: "Item type" });
  let data = { registries: [], updates: [] };
  let found = { q: "", skills: [], error: "" };
  let timer = null;
  let busy = false;
  const redraw = () => body.isConnected && draw();
  const registry = registryServers(redraw);
  const mac = opts.onAdd ? macServers(redraw) : null;

  const act = async (text, work, done, after) => {
    if (busy) return;
    busy = true;
    body.inert = true;
    say(status, text);
    try {
      const result = await work();
      if (result === false) return say(status, "");
      opts.done?.();
      await refresh(typeof done === "function" ? done(result) : done);
      say(status, "");
      after?.(result);
    } catch (error) {
      say(status, error.message, "warn");
    } finally {
      busy = false;
      body.inert = false;
      if (body.isConnected) load();
    }
  };

  const named = (entry, shop) => !view.q || `${entry.name} ${entry.description ?? ""} ${shop}`.toLowerCase().includes(view.q);
  const matches = (entry, shop) => (view.tab === "all" ? !entry.from : entry.kind === view.tab) && named(entry, shop);

  const installedRow = (entry, shop) => {
    const update = data.updates.find((u) => u.shop === shop && u.entry === entry.name);
    const undo = [...undoable.values()].find((u) => u.shop === shop && u.entry === entry.name && u.kind && u.name);
    return el("div", { className: "market-row" }, mark(entry.name, entry.icon ? shopIcon(shop, entry.name) : null),
      el("span", { className: "market-main" },
        el("span", {}, el("a", { className: "market-link", href: pageOf(entry), onclick: () => opts.done?.() }, entry.name), update ? badge("Update available", "warning") : null),
        el("span", { className: "muted small-text" }, `${KIND_LABEL[entry.kind] ?? entry.kind} · ${shop}`)),
      el("span", { className: "button-row" }, update ? itemButton(update, false, act) : null, undo && !update ? itemButton(undo, true, act) : null));
  };

  const installed = (entry) => {
    if (opts.onPlugin && entry.kind === "plugin") return opts.onPlugin(entry.name);
    location.hash = pageOf(entry);
  };

  const entryRow = (entry, shop, withShop) => {
    const install = el("button", { type: "button", className: "icon-button market-add", ariaLabel: `Install ${entry.name}`, title: "Install",
      onclick: () => act(`Installing ${entry.name}.`, () => copyEntry({ ...entry, registry: shop }), `Installed ${entry.name}.`, () => installed(entry)) }, icon("plus"));
    return el("div", { className: "market-row" }, mark(entry.name, entry.icon ? shopIcon(shop, entry.name) : null),
      el("span", { className: "market-main" },
        entry.from ? el("strong", {}, entry.name) : el("a", { className: "market-link", href: itemHref(shop, entry), onclick: () => opts.done?.() }, entry.name),
        entry.description ? el("span", { className: "muted small-text market-about" }, firstSentence(entry.description)) : null,
        el("span", { className: "meta" }, `${KIND_LABEL[entry.kind] ?? entry.kind}${withShop ? ` · ${shop}` : ""}${entry.inStack ? " · name in use" : ""}`)),
      entry.from ? el("span", { className: "muted small-text" }, `In ${entry.from}`) : install);
  };

  const reviewSkill = async (item) => {
    say(status, `Checking ${item.skill}.`);
    let review;
    try {
      review = await postJson("api/skills-sh/review", { source: item.source, skill: item.skill });
      say(status, "");
    } catch (error) {
      return say(status, error.message, "warn");
    }
    const audited = review.audits.length > 0;
    const tick = el("input", { type: "checkbox" });
    const go = await askModal(`Install ${item.skill}?`, [
      el("p", { className: "muted" }, `From ${item.source} at ${review.commit.slice(0, 7)}. whystack copies it from GitHub, not from skills.sh.`),
      audited
        ? el("div", { className: "market-audits" }, ...review.audits.map((a) => badge(`${SCANS[a.provider] ?? a.provider}: ${a.risk}`, RISK_TONE[a.risk] ?? "muted")))
        : el("p", { className: "small-text warn" }, "skills.sh has no security audit for this skill yet."),
      review.blocked ? el("p", { className: "small-text warn" }, "An audit marks it as high risk, so whystack does not install it.") : null,
      review.outside.length ? el("p", { className: "small-text warn" }, `${plural(review.outside.length, "link")} ${review.outside.length === 1 ? "points" : "point"} outside this skill, so ${review.outside.length === 1 ? "it does" : "they do"} not work after the install: ${review.outside.join(", ")}`) : null,
      review.page ? el("a", { href: review.page, target: "_blank", rel: "noopener", className: "small-text" }, "View source", icon("external")) : null,
      el("pre", { className: "market-skill-text" }, review.text),
      audited || review.blocked ? null : el("label", { className: "market-tick" }, tick, "I read the source"),
    ], review.blocked ? [{ label: "Close", value: false }] : [{ label: "Cancel", value: false }, { label: "Install", value: true, tone: "primary" }]);
    if (!go) return;
    if (!audited && !tick.checked) return say(status, "Tick I read the source to install a skill with no audit.", "warn");
    act(`Installing ${item.skill}.`, async () => {
      const { registry: shop } = await postJson("api/skills-sh/source", { source: item.source, skill: item.skill, reviewed: tick.checked });
      return copyEntry({ registry: shop, kind: "skill", name: item.skill });
    }, `Installed ${item.skill}.`, () => (location.hash = `#/skills/${encodeURIComponent(item.skill)}`));
  };

  const foundRow = (item) => el("div", { className: "market-row" }, mark(item.skill),
    el("span", { className: "market-main" },
      el("button", { type: "button", className: "market-link", onclick: () => reviewSkill(item) }, item.skill),
      el("span", { className: "meta" }, `Skill · ${item.source} · ${item.installs.toLocaleString()} installs`)),
    el("button", { type: "button", className: "icon-button market-add", ariaLabel: `Install ${item.skill} from skills.sh`, title: "Install", onclick: () => reviewSkill(item) }, icon("plus")));

  const searchSkillsSh = () => {
    clearTimeout(timer);
    const q = view.q;
    if (q.length < 2) {
      found = { q, skills: [], error: "" };
      return;
    }
    timer = setTimeout(async () => {
      try {
        const answer = await getJson(`api/skills-sh/search?q=${encodeURIComponent(q)}`);
        if (view.q === q) found = { q, skills: answer.skills, error: "" };
      } catch (error) {
        found = { q, skills: [], error: error.message };
      }
      redraw();
    }, 400);
  };

  const pickServer = (server, make) => {
    opts.onAdd([make(server)]);
    opts.done?.();
  };

  const section = (key, title, rows, extra) => {
    if (!rows.length) return null;
    const all = view.open.has(key) || view.q || view.tab !== "all";
    const more = rows.length > SHOWN && !view.q && view.tab === "all"
      ? el("button", { type: "button", className: "quiet small-text", onclick: () => {
        view.open[view.open.has(key) ? "delete" : "add"](key);
        draw();
      } }, view.open.has(key) ? "Show less" : `Show all ${rows.length}`, icon("chevron"))
      : null;
    return el("section", { className: "market-section", ariaLabel: title },
      el("div", { className: "market-section-head" }, el("h2", {}, title), more),
      extra,
      el("div", { className: key === "installed" ? "market-list" : "market-grid" }, ...(all ? rows : rows.slice(0, SHOWN))));
  };

  const draw = () => {
    tabs.replaceChildren(...TABS.map(([id, label]) => el("button", { type: "button", ariaPressed: String(view.tab === id), onclick: () => {
      view.tab = id;
      draw();
    } }, label)));
    const servers = view.tab === "mcp" || (view.tab === "all" && view.q.length >= 2);
    if (servers) registry.search(view.q);
    const onServer = opts.onAdd ? (s) => pickServer(s, opts.pick.registry) : (s) => act(`Making a plugin for ${s.title ?? s.name}.`, () => pluginFromServer(s), (made) => made.note, (made) => (location.hash = `#/plugins/${encodeURIComponent(made.name)}`));
    const installedRows = data.registries.flatMap((r) => r.entries.filter((e) => e.installed && !e.from && matches(e, r.name)).map((e) => installedRow(e, r.name)));
    const shops = data.registries.map((r) => section(r.name, `From ${r.name}`,
      r.entries.filter((e) => !e.installed && matches(e, r.name)).map((e) => entryRow(e, r.name)),
      r.error ? el("p", { className: "small-text warn" }, `The last refresh failed, so this is the old copy. ${r.error}`) : null));
    const bringers = BRINGS[view.tab] ? section("brings", BRINGS[view.tab], data.registries.flatMap((r) => r.entries
      .filter((e) => e.kind === "plugin" && !e.installed && e.brings?.includes(view.tab) && named(e, r.name)).map((e) => entryRow(e, r.name, true)))) : null;
    const fromSkillsSh = found.q === view.q && (view.tab === "all" || view.tab === "skill")
      ? found.error
        ? el("section", { className: "market-section", ariaLabel: "From skills.sh" }, el("h2", {}, "From skills.sh"),
          el("p", { className: "small-text warn" }, `${found.error}. `, el("a", { href: `https://skills.sh/?q=${encodeURIComponent(view.q)}`, target: "_blank", rel: "noopener" }, "Search on skills.sh")))
        : section("skills.sh", "From skills.sh", found.skills.map(foundRow))
      : null;
    const onMac = mac && view.tab === "mcp" ? mac(view.q, (s) => pickServer(s, opts.pick.mac)) : null;
    const parts = [section("installed", "Installed", installedRows), onMac, servers ? registrySection(registry, onServer) : null, ...shops, fromSkillsSh, bringers].filter(Boolean);
    body.replaceChildren(...(parts.length ? parts : [el("p", { className: "muted" }, "Nothing matches.")]));
  };

  async function load() {
    try {
      data = await readRegistries();
      draw();
      if (data.refreshing) setTimeout(() => body.isConnected && !busy && load(), 2000);
    } catch (error) {
      body.replaceChildren(el("p", { className: "warn" }, error.message));
    }
  }

  search.oninput = () => {
    view.q = search.value.trim().toLowerCase();
    searchSkillsSh();
    draw();
  };
  load();
  searchSkillsSh();
  return { search, bar: el("div", { className: "market-bar" }, search, tabs), status, body, act, load, data: () => data };
}

export function marketplaceArea(refresh) {
  const { bar, status, body, act, load, data } = marketBrowse(refresh);

  const addMarketplace = async () => {
    const url = el("input", { type: "text", placeholder: "owner/repo or a git URL", ariaLabel: "Address of the marketplace", spellcheck: false, autocomplete: "off" });
    const ref = el("input", { type: "text", placeholder: "branch or tag (optional)", ariaLabel: "Branch or tag", spellcheck: false, autocomplete: "off" });
    const name = el("input", { type: "text", placeholder: "name (optional)", ariaLabel: "Name of the marketplace", spellcheck: false, autocomplete: "off" });
    const go = await askModal("Add a marketplace", [
      el("p", { className: "muted" }, "A Claude or Codex marketplace, a stack, or a repo with skills/. whystack keeps a copy on this computer."),
      el("div", { className: "market-form" }, url, ref, name),
    ], [{ label: "Cancel", value: false }, { label: "Add", value: true, tone: "primary" }]);
    if (!go || !url.value.trim()) return;
    act("Reading the marketplace.", () => postJson("api/registries/add", { url: url.value, ref: ref.value, name: name.value }), "Added the marketplace. Run whystack link so Claude can use it.");
  };

  const manageMarketplaces = async () => {
    let shops = data().registries;
    let changed = false;
    const list = el("div", { className: "market-shops" });
    const note = message();
    const run = async (text, work) => {
      say(note, text);
      list.inert = true;
      try {
        if ((await work()) !== false) {
          shops = (await readRegistries()).registries;
          fill();
        }
        say(note, "");
      } catch (error) {
        say(note, error.message, "warn");
      } finally {
        list.inert = false;
      }
    };
    const remove = async (shop) => {
      const sure = await askModal(`Remove ${shop.name}?`, [el("p", {}, "What you installed from it stays in the stack.")],
        [{ label: "Cancel", value: false }, { label: "Remove", value: true, tone: "primary" }]);
      if (!sure) return false;
      const answer = await postJson("api/registries/remove", { name: shop.name });
      if (!answer.ok) {
        const still = await askModal(`${shop.name} is in use`, [
          el("p", {}, "These roles use a plugin from it. The plugin then has no marketplace."),
          el("ul", {}, ...answer.usedBy.map((u) => el("li", {}, u))),
        ], [{ label: "Cancel", value: false }, { label: "Remove", value: true, tone: "primary" }]);
        if (!still) return false;
        await postJson("api/registries/remove", { name: shop.name, yes: true });
      }
      changed = true;
    };
    const fill = () => list.replaceChildren(...shops.map((shop) => {
      const own = shop.entries.filter((e) => !e.from).length;
      const link = shop.source.startsWith("https://")
        ? el("a", { href: shop.source.replace(/\.git$/, ""), target: "_blank", rel: "noopener", className: "small-text" }, repoOf(shop.source), icon("external"))
        : el("span", { className: "small-text muted" }, shop.source);
      return el("div", { className: "market-shop" },
        el("span", { className: "market-main" },
          el("span", {}, el("strong", {}, shop.name), shop.builtIn ? badge("built in") : null),
          link,
          shop.error
            ? el("span", { className: "small-text warn" }, `The last refresh failed, so the old copy is in use. ${shop.error}`)
            : el("span", { className: "meta" }, `${plural(own, "item")} · ${age(shop.fetchedAt)}`)),
        el("span", { className: "button-row" },
          el("button", { type: "button", className: "icon-button", ariaLabel: `Refresh ${shop.name}`, title: "Refresh",
            onclick: () => run(`Refreshing ${shop.name}.`, () => postJson("api/registries/update", { name: shop.name })) }, icon("sync")),
          shop.builtIn ? null : el("button", { type: "button", className: "icon-button danger-icon", ariaLabel: `Remove ${shop.name}`, title: "Remove",
            onclick: () => run(`Removing ${shop.name}.`, () => remove(shop)) }, icon("trash"))));
    }));
    fill();
    await askModal("Marketplaces", [list, note], [{ label: "Done", value: null }]);
    if (changed) act("Reading the stack.", async () => {}, "Removed the marketplace.");
    else load();
  };

  const [opener, menu] = moreMenu([["Add a marketplace…", addMarketplace], ["Manage marketplaces…", manageMarketplaces]]);
  return [
    el("div", { className: "market-head" }, el("h1", {}, "Marketplace"), opener, menu),
    bar,
    status,
    body,
  ];
}
