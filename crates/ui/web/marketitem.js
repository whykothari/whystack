import { el, icon, badge, getJson } from "./dom.js";
import { message, say } from "./edit.js";
import { KIND_LABEL, copyEntry, pageOf, readRegistries } from "./registries.js";
import { mark, shopIcon } from "./marks.js";

const block = (title, ...children) => el("section", { className: "market-section", ariaLabel: title }, el("h2", {}, title), ...children);

export function marketplaceItem(shop, kind, name, refresh) {
  const status = message();
  const body = el("div", {}, el("p", { className: "muted" }, `Reading ${name}.`));

  const install = async () => {
    body.inert = true;
    say(status, `Installing ${name}.`);
    try {
      if ((await copyEntry({ registry: shop, kind, name })) === false) return say(status, "");
      await refresh(`Installed ${name}.`);
      location.hash = pageOf({ kind, name });
    } catch (error) {
      say(status, error.message, "warn");
    } finally {
      body.inert = false;
    }
  };

  const draw = (item, installed, update) => {
    const meta = [KIND_LABEL[kind] ?? kind, item.author ? `by ${item.author}` : null, `from ${shop}`, item.version ? `v${item.version}` : null];
    const action = installed
      ? el("span", { className: "button-row" }, update ? badge("Update available", "warning") : badge("Installed", "on"), el("a", { className: "button", href: pageOf({ kind, name }) }, "Open"))
      : el("button", { type: "button", className: "primary", onclick: install }, icon("plus"), "Install");
    const links = [
      item.page ? el("a", { href: item.page, target: "_blank", rel: "noopener" }, "Source", icon("external")) : null,
      item.homepage ? el("a", { href: item.homepage, target: "_blank", rel: "noopener" }, "Website", icon("external")) : null,
    ].filter(Boolean);
    const list = (rows) => el("div", { className: "market-list" }, ...rows.map(([title, about]) =>
      el("div", { className: "market-row market-plain" }, el("span", { className: "market-main" }, el("strong", {}, title), about ? el("span", { className: "muted small-text" }, about) : null))));
    body.replaceChildren(...[
      el("div", { className: "market-item-head" }, mark(name, item.icon ? shopIcon(shop, name) : null),
        el("div", { className: "market-main" }, el("h1", {}, name), el("span", { className: "muted" }, meta.filter(Boolean).join(" · "))),
        action),
      status,
      block("About", el("p", { className: "market-about-text" }, item.about || item.description || "No description."),
        item.category ? badge(item.category, "muted") : null),
      item.text ? block("SKILL.md", el("pre", { className: "market-skill-text" }, item.text)) : null,
      item.skills?.length ? block(`Skills (${item.skills.length})`, list(item.skills.map((s) => [s.name, s.description]))) : null,
      item.servers?.length ? block(`MCP servers (${item.servers.length})`, list(item.servers.map((s) => [s, ""]))) : null,
      links.length ? block("Links", el("p", { className: "market-links" }, ...links)) : null,
    ].filter(Boolean));
  };

  const query = new URLSearchParams({ registry: shop, kind, name });
  Promise.all([getJson(`api/registries/entry?${query}`), readRegistries()]).then(([item, data]) => {
    const entry = data.registries.find((r) => r.name === shop)?.entries.find((e) => e.kind === kind && e.name === name);
    draw(item, entry?.installed, data.updates.some((u) => u.shop === shop && u.entry === name));
  }).catch((error) => body.replaceChildren(el("p", { className: "warn" }, error.message)));

  return [body];
}
