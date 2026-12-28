import { el, icon, getJson, postJson, announce, toast, keepFocus, focusLost } from "./dom.js";
import { providers } from "./sources.js";
import { withMark } from "./marks.js";
import { updates } from "./updatesarea.js";
import { addProvider } from "./provideradd.js";
import { productBlock, fillUsage } from "./providerdetail.js";
import { openFeatures } from "./providerfeatures.js";

export { signInButton } from "./providerdetail.js";

const kinds = ["agent", "app", "registry"];
const here = (p) => p.path || p.app || p.found;
const needs = (p) => p.kind === "agent" && ["warning", "error"].includes(p.status);
const rank = (c) => c.products.some(needs) ? 0 : c.products.some((p) => p.connected) ? 1 : 2;
const href = (name) => `#/providers/${encodeURIComponent(name)}`;
let order = null;
let active = null;
let shown = null;
let reading = null;
let changing = false;

function age(at) {
  const minutes = Math.floor((Date.now() / 1000 - at) / 60);
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes}m`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)}h`;
  return `${Math.floor(minutes / 1440)}d`;
}

function companies(data, selected) {
  const list = data.companies.map(({ name, products }) => ({
    name, products: products.filter((p) => here(p) || p.connected)
      .sort((a, b) => kinds.indexOf(a.kind) - kinds.indexOf(b.kind)),
  })).filter((c) => c.products.length || c.name === selected);
  const position = (c) => order?.get(c.name) ?? (order ? order.size : rank(c));
  return list.sort((a, b) => position(a) - position(b));
}

async function change(ids, on, list) {
  if (changing) return;
  order ??= new Map(list.map((c, i) => [c.name, i]));
  changing = true;
  active.busy();
  try {
    await postJson("api/connections/set", { ids, on });
    window.dispatchEvent(new CustomEvent("whystack:providers"));
    announce(on ? "Connected to whystack." : "Disconnected from whystack.");
    await refresh();
  } catch (error) {
    toast(error.message);
  } finally {
    changing = false;
    active?.busy();
  }
}

function toggle(name, agents, list, company = false) {
  if (!agents.length) return null;
  const connected = agents.filter((p) => p.connected);
  const on = connected.length > 0;
  const ids = (on ? connected : agents.filter((p) => p.found)).map((p) => p.id);
  const reason = !ids.length ? "Sign in before you connect to whystack." : "";
  const label = company ? `${name}, ${connected.length} of ${agents.length} on` : `Connect ${name} to whystack`;
  return el("button", { type: "button", className: "switch", role: "switch", title: reason,
    ariaChecked: String(on), ariaDisabled: String(!ids.length || changing), ariaLabel: label, ariaDescription: reason,
    dataset: { focusKey: company ? "company-" + name : "agent-" + agents[0].id },
    onclick: () => ids.length && change(ids, !on, list) });
}

function companyRow(c, current, list) {
  const agents = c.products.filter((p) => p.kind === "agent");
  const names = c.products.filter(here).map((p) => p.name);
  const text = el("span", { className: "provider-name" }, c.name,
    el("span", { className: "muted" }, names.join(", ") || "Not installed"),
    ...agents.filter(needs).map((p) => el("span", { className: "provider-warning" },
      el("span", { className: "mcp-dot need", ariaHidden: "true" }), p.message || `${p.name} needs action.`)));
  return el("div", { className: "provider-company" },
    el("a", { href: href(c.name), ariaCurrent: c === current ? "page" : null }, withMark(text, c.name, null, 28)),
    toggle(c.name, agents, list, true));
}

function refresh() {
  updates.forget();
  providers.forget();
  return read(true);
}

async function read(fresh = false) {
  const request = fresh ? providers.refresh() : providers.get();
  reading = request;
  active?.busy();
  try {
    const data = await request;
    if (request !== reading) return;
    shown = data;
    active?.draw(data);
    reading = null;
    if (data.cached && !fresh) return read(true);
    active?.busy();
    return data;
  } catch (error) {
    if (request !== reading) return;
    reading = null;
    active?.fail(error.message);
  }
}

window.addEventListener("whystack:connections", () => {
  if (active?.root.isConnected) refresh();
  else providers.forget();
});
window.addEventListener("hashchange", () => {
  if (!location.hash.startsWith("#/providers")) {
    order = null;
    shown = null;
    active = null;
  }
});
for (const event of ["whystack-tokens", "whystack-limits"]) {
  document.addEventListener(event, () => active?.usage());
}

export function providersArea(_rerender, selected) {
  let data = null;
  let servers = null;
  let loadingServers = false;
  let picker = null;
  const time = el("span", { className: "muted small-text", role: "status" });
  const button = (label, symbol, onclick) => el("button", {
    type: "button", className: "icon-button", title: label, ariaLabel: label, onclick,
  }, icon(symbol));
  const reload = button("Refresh providers", "sync", () => !reading && refresh());
  function add() {
    const missing = () => data.companies.flatMap((c) => c.products).filter((p) => !here(p) && p.kind !== "registry");
    picker = addProvider(missing, refresh);
  }
  const plus = button("Add provider", "plus", add);
  const features = el("button", { type: "button", onclick: openFeatures }, "Supported features");
  const body = el("div", {});
  const error = el("p", { className: "warn", role: "alert" });
  const root = el("div", { className: "providers" },
    el("div", { className: "provider-top" }, el("h1", {}, "Providers"), time, features, reload, plus), error, body);
  const usage = () => fillUsage(body, servers);
  function busy() {
    time.textContent = reading ? "Checking" : data ? age(data.checkedAt) : "";
    reload.ariaDisabled = String(Boolean(reading));
    plus.disabled = !data;
    for (const control of body.querySelectorAll(".switch")) control.ariaDisabled = String(changing || Boolean(control.title));
  }
  function draw(answer) {
    data = answer;
    error.textContent = data.saveError || "";
    const list = companies(data, selected);
    const current = list.find((c) => c.name === selected) ?? list[0];
    const nav = el("nav", { ariaLabel: "Companies" }, ...list.map((c) => companyRow(c, current, list)),
      el("button", { type: "button", className: "role-add", dataset: { focusKey: "provider-add" }, onclick: add }, icon("plus"), "Add provider"));
    const detail = el("div", { className: "split-detail provider-detail" },
      current ? el("h2", {}, current.name) : null,
      ...(current?.products ?? []).map((p) => productBlock(p, refresh, () => toggle(p.name, [p], list), needs(p))),
      current?.products.length ? null : el("p", { className: "muted" }, "No products installed."));
    keepFocus(body, () => {
      body.replaceChildren(el("div", { className: "provider-card" + (selected ? " open" : "") }, nav, detail));
      usage();
    });
    focusLost();
    picker?.();
    if (!loadingServers && current?.products.some((p) => p.mcpCheck)) {
      loadingServers = true;
      getJson("api/mcp?dir=~").then((result) => {
        servers = result.servers;
        usage();
      }).catch(() => {}).finally(() => { loadingServers = false; });
    }
  }
  function fail(message) {
    error.textContent = message;
    busy();
  }
  active = { root, draw, busy, fail, usage };
  if (reading) {
    if (shown) draw(shown);
    busy();
  } else read();
  return [root];
}
