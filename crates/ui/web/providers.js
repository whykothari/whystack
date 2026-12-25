import { el, icon, badge, pre, field, getJson, postJson, openInspector, closeInspector, focusLost, toast, announce, shortVersion } from "./dom.js";
import { again, asyncArea, freshAfterSaved, plural, providers, savedFirst } from "./sources.js";
import { askUpdate, updates } from "./updatesarea.js";
import { ago } from "./usage.js";
import { findAll } from "./search.js";

const AUTH = {
  signed_in: ["signed in", "on"],
  signed_out: ["signed out", "warning"],
  unknown: ["sign-in unknown", "muted"],
};
const found = (p) => Boolean(p.path || p.app);
const STATUS = {
  warning: ["check", "warning"],
  error: ["needs action", "warning"],
};
function companyState(company) {
  const states = company.products.map((p) => p.auth?.state);
  if (states.includes("signed_in")) return "signed_in";
  if (states.includes("signed_out")) return "signed_out";
  return company.products.some(found) ? "unknown" : "missing";
}
const COMPANY_STATE = { ...AUTH, missing: ["not installed", "muted"] };
function companyBadge(state) {
  const [text, tone] = COMPANY_STATE[state];
  return badge(text, tone);
}
function companyRowBadge(company) {
  const state = companyState(company);
  const connected = company.products.filter((p) => p.connected).length;
  return connected && state !== "signed_out" ? badge(`${connected} connected`, "on") : companyBadge(state);
}
function productKind(p) {
  if (p.path && p.app) return "CLI and app";
  if (p.path) return "CLI";
  if (p.app) return "App";
  return "Not installed";
}
function productBlock(p, rerender) {
  const [authText, authTone] = p.auth ? AUTH[p.auth.state] ?? AUTH.unknown : [null];
  const status = el("p", { className: "muted small-text", role: "status" });
  const refresh = () => {
    providers.forget();
    updates.forget();
    rerender();
  };
  const signedIn = p.auth?.state === "signed_in";
  const headBadges = el("div", { className: "badges" },
    badge(productKind(p)),
    authText ? badge(authText, authTone) : null,
    STATUS[p.status] ? badge(...STATUS[p.status]) : null,
    p.mcp && p.path ? badge("MCP sign-in") : null);
  const buttons = [
    !found(p) && p.install ? installButton(p, refresh) : null,
    !found(p) && !p.install && p.site ? el("a", { className: "button primary", href: p.site, target: "_blank", rel: "noopener noreferrer" }, icon("download"), `Get ${p.name}`) : null,
    p.usage ? el("a", { className: "button", href: `#/usage/analytics/${p.id}` }, icon("chart"), "Usage") : null,
    found(p) ? updateSlot(p, refresh, headBadges) : null,
    p.path && p.login && !signedIn ? signInButton(p, status, refresh) : null,
    p.path && p.logout && signedIn ? signOutButton(p, status, refresh) : null,
  ].filter(Boolean);
  return el("div", { className: found(p) ? "product" : "product missing" },
    el("div", { className: "product-head" },
      el("h3", {}, p.name),
      headBadges),
    found(p) || p.connected ? connectRow(p, refresh) : null,
    p.message ? el("p", { className: p.status === "error" ? "warn" : "muted" }, p.message) : null,
    ...(found(p) ? [
      p.version ? field("Version", p.version) : null,
      p.auth?.detail ? field("Signed in with", p.auth.detail) : null,
      el("details", { className: "more" }, el("summary", {}, "Where it is installed"),
        field("CLI", p.path ?? (p.bin ? `no ${p.bin} on PATH` : "none")),
        field("App", p.app ?? "none"),
        field("Config", p.config ?? "none"),
        p.acp ? field("ACP registry", p.acp) : null),
    ] : [
      el("p", { className: "muted" }, p.bin ? `No ${p.bin} on PATH and no app.` : "No app."),
      p.install ? field("Install", el("code", {}, p.install)) : null,
    ]),
    buttons.length ? el("div", { className: "button-row" }, ...buttons) : null,
    p.path && p.login && !signedIn ? el("p", { className: "muted small-text gap" }, "Or run ", el("code", {}, p.login), " in a terminal.") : null,
    status);
}
function connectRow(p, refresh) {
  const on = Boolean(p.connected);
  const can = Boolean(p.found);
  const line = on && can ? "whystack uses it for MCP servers, tool plugins, limits, and usage."
    : on ? "whystack waits until it is installed and signed in again."
    : can ? "whystack does not use it."
    : "Sign in first, then connect it.";
  const button = el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: `Connect ${p.name} to whystack` });
  if (!on && !can) button.setAttribute("aria-disabled", "true");
  button.onclick = async () => {
    if (button.getAttribute("aria-disabled") === "true") return;
    button.setAttribute("aria-disabled", "true");
    try {
      await postJson("api/connections/set", { id: p.id, on: !on });
      announce(on ? `${p.name} is disconnected.` : `${p.name} is connected.`);
      window.dispatchEvent(new CustomEvent("whystack:providers"));
      refresh();
    } catch (error) {
      toast(error.message);
      button.removeAttribute("aria-disabled");
    }
  };
  return el("div", { className: "connect-row" }, button,
    el("div", {},
      el("p", { className: "connect-state" }, on ? (can ? "Connected to whystack" : "Connected, paused") : "Not connected"),
      el("p", { className: "muted small-text" }, line)));
}
const JOB_STATE = {
  queued: "Queued. Another install with the same installer goes first.",
  running: "Installing.",
  done: "Installed. Reading the providers again.",
  failed: "The install failed.",
};
function installButton(p, onDone) {
  const ask = () => {
    const yes = el("button", { type: "button", className: "primary" }, icon("download"), `Install ${p.name}`);
    const status = el("p", { className: "muted", role: "status" });
    const output = el("div", {});
    const poll = async () => {
      try {
        const job = (await getJson("api/updates/jobs")).jobs.find((j) => j.id === `install:${p.id}`);
        status.textContent = JOB_STATE[job?.state] ?? "";
        if (job?.state === "running" || job?.state === "queued") return setTimeout(poll, 2000);
        if (job?.output) output.replaceChildren(pre(job.output));
        if (job?.state === "done") onDone();
        else yes.disabled = false;
      } catch (error) {
        status.textContent = error.message;
        yes.disabled = false;
      }
    };
    yes.onclick = async () => {
      yes.disabled = true;
      try {
        await postJson("api/providers/install", { id: p.id });
        status.textContent = JOB_STATE.running;
        poll();
      } catch (error) {
        status.textContent = error.message;
        yes.disabled = false;
      }
    };
    openInspector(`Install ${p.name}`,
      el("p", {}, "whystack runs the install command from the maker's docs:"),
      el("p", {}, el("code", {}, p.install)),
      el("p", { className: "warn" }, "This downloads a program and installs it on this computer."),
      p.site ? el("p", { className: "small-text gap" }, siteLink(p)) : null,
      yes, status, output);
  };
  return el("button", { type: "button", className: "primary", onclick: ask }, icon("download"), `Install ${p.name}`);
}
const siteLink = (p) => (p.site ? el("a", { href: p.site, target: "_blank", rel: "noopener noreferrer" }, `${p.name} site`) : null);
const LOGIN_STATE = {
  waiting: "Finish the sign-in in the browser.",
  done: "Signed in. Reading the providers again.",
  failed: "The sign-in stopped. It may need a terminal.",
  timed_out: "The sign-in took more than 5 minutes, so the page stopped it.",
};
export function signInButton(p, status, onDone, label = `Sign in to ${p.name}`) {
  const button = el("button", { type: "button", className: "primary" }, icon("play"), label);
  const poll = async () => {
    try {
      const job = (await getJson("api/providers/jobs")).jobs.find((j) => j.id === p.id);
      status.textContent = LOGIN_STATE[job?.state] ?? "";
      if (job?.state === "waiting") return setTimeout(poll, 2000);
      button.disabled = false;
      if (job?.state === "done") setTimeout(onDone, 1000);
    } catch (error) {
      status.textContent = error.message;
      button.disabled = false;
    }
  };
  button.onclick = async () => {
    button.disabled = true;
    try {
      await postJson("api/providers/login", { id: p.id });
      poll();
    } catch (error) {
      status.textContent = error.message;
      button.disabled = false;
    }
  };
  return button;
}
function signOutButton(p, status, onDone) {
  const ask = () => {
    const yes = el("button", { type: "button", className: "primary" }, `Sign out of ${p.name}`);
    const keep = el("button", { type: "button", onclick: closeInspector }, "Stay signed in");
    yes.onclick = async () => {
      yes.disabled = true;
      try {
        const result = await postJson("api/providers/logout", { id: p.id });
        closeInspector();
        status.textContent = result.ok ? "Signed out. Reading the providers again." : `The sign-out of ${p.name} failed.`;
        if (result.ok) onDone();
      } catch (error) {
        closeInspector();
        status.textContent = error.message;
      }
    };
    openInspector(`Sign out of ${p.name}?`,
      el("p", {}, `${p.name} forgets its sign-in on this computer. Agent sessions that use it stop working until you sign in again.`),
      el("div", { className: "button-row" }, keep, yes));
    keep.focus();
  };
  return el("button", { type: "button", onclick: ask }, "Sign out");
}
function updateSlot(p, onDone, badges) {
  const slot = el("span", { className: "update-slot" });
  updates.get().then((data) => {
    const mine = data.items.filter((i) => i.id === p.id || i.id === `${p.id}-app` || i.id.startsWith(`${p.id}-app-`));
    const outdated = mine.filter((i) => i.outdated);
    if (outdated.length) {
      slot.replaceChildren(...outdated.map((item) =>
        el("button", { type: "button", onclick: () => askUpdate(item, onDone) }, icon("download"),
          `Update ${item.kind === "app" ? item.name : "CLI"} to ${shortVersion(item.latest)}`)));
    } else if (mine.some((i) => i.latest)) {
      slot.remove();
      badges.append(badge("up to date"));
    } else {
      slot.replaceChildren(el("a", { className: "button", href: "#/updates" }, icon("download"), "Updates"));
    }
  }).catch(() => slot.replaceChildren());
  return slot;
}
const ACP_NAME = "ACP registry";
const acp = savedFirst("api/acp");
let acpQuery = "";
function acpDetail(products, rerender) {
  const holder = el("div", {}, el("p", { className: "muted" }, "Reading the ACP registry."));
  const status = el("p", { role: "status" });
  const warn = (text) => { status.className = "warn"; status.textContent = text; };
  const here = new Set(products.filter(found).map((p) => p.id));
  const search = el("input", { type: "search", value: acpQuery, placeholder: "Filter agents", className: "search", spellcheck: false, autocomplete: "off", ariaLabel: "Filter agents" });
  const agentRow = (a) => el("div", { className: "row acp-row" },
    el("div", {},
      el("div", { className: "product-head" }, el("strong", {}, a.name), el("span", { className: "muted small-text" }, a.version)),
      el("p", { className: "muted small-text" }, a.description),
      el("p", { className: "small-text" }, [a.authors.join(", "), a.license].filter(Boolean).join(" · "))),
    el("div", { className: "badges" },
      a.provider && here.has(a.provider) ? badge("on this computer", "on") : null,
      ...a.distribution.map((d) => badge(d)),
      a.website ? el("a", { href: a.website, target: "_blank", rel: "noopener noreferrer", className: "small-text", ariaLabel: `${a.name} site` }, "site") : null));
  const draw = (data) => {
    const list = el("div", { className: "rows" });
    const count = el("p", { className: "visually-hidden", role: "status" });
    const show = () => {
      const q = search.value.trim().toLowerCase();
      const agents = findAll(data.agents, q, (a) => ({ name: a.name, text: `${a.id} ${a.authors.join(" ")} ${a.description}` }));
      list.replaceChildren(...(agents.length ? agents.map(agentRow) : [el("p", { className: "muted" }, "No agents match.")]));
      if (q) count.textContent = agents.length ? `${agents.length} ${agents.length === 1 ? "agent matches" : "agents match"}.` : "No agents match.";
      else if (count.textContent) count.textContent = `All ${data.agents.length} agents shown.`;
    };
    search.oninput = () => {
      acpQuery = search.value;
      show();
    };
    show();
    holder.replaceChildren(...[
      el("p", { className: "muted" }, `${data.agents.length} agents that speak the Agent Client Protocol, from the public registry, read at ${new Date(data.fetchedAt * 1000).toLocaleString()}. The page installs none of them.`),
      el("div", { className: "button-row" }, search, again(acp, rerender, "Read the registry again", "small")),
      count,
      list,
    ]);
    focusLost();
    if (data.error) warn(`The registry did not answer, so this is the saved copy: ${data.error}`);
  };
  const retry = el("button", { type: "button" }, icon("sync"), "Try again");
  const failed = (error) => {
    warn(error.message);
    retry.ariaDisabled = null;
    if (!retry.isConnected) holder.replaceChildren(el("div", { className: "button-row" }, retry));
  };
  retry.onclick = () => {
    if (retry.ariaDisabled === "true") return;
    retry.ariaDisabled = "true";
    status.className = "muted";
    status.textContent = "Reading the ACP registry again.";
    acp.forget();
    acp.get().then((data) => {
      const had = document.activeElement === retry;
      status.className = "";
      status.textContent = "";
      draw(data);
      if (had) search.focus();
    }, failed);
  };
  acp.get().then(draw, failed);
  return el("div", { className: "split-detail" }, el("div", { className: "product-head" }, el("h2", {}, ACP_NAME)), status, holder);
}
function companyDetail(company, rerender) {
  const agents = company.products.filter((p) => p.mcpCheck && (p.path || p.app || p.config)).map((p) => p.id);
  return el("div", { className: "split-detail" },
    el("h2", { className: "pane-title" }, company.name),
    ...company.products.map((p) => productBlock(p, rerender)),
    agents.length ? el("p", { className: "muted" }, "The MCP servers of your user, with their switches and sign-in, are on each tool page under ", el("a", { href: "#/plugins/type/tool" }, "Plugins"), ".") : null);
}
let providersRedraw = null;
window.addEventListener("whystack:connections", () => {
  providers.forget();
  if (location.hash.startsWith("#/providers")) providersRedraw?.();
});
export function providersArea(rerender, selected) {
  providersRedraw = rerender;
  return asyncArea(providers, "Providers", "The agent CLIs and apps on this computer, by company.", (data, redraw) => {
    const companies = data.companies;
    const order = ["signed_in", "signed_out", "unknown", "missing"];
    const sorted = [...companies].sort((a, b) => order.indexOf(companyState(a)) - order.indexOf(companyState(b)));
    const registry = selected === ACP_NAME;
    const current = companies.find((c) => c.name === selected) ?? sorted[0];
    const products = companies.flatMap((c) => c.products);
    freshAfterSaved(data, providers, redraw);
    const when = ago(data.checkedAt);
    return [
      el("div", { className: "read-line" },
        el("p", { className: "muted" }, `${plural(products.filter(found).length, "product")} found, ${companies.filter((c) => companyState(c) === "signed_in").length} of ${companies.length} companies signed in, ${data.connectedCount ?? 0} connected to whystack. ${data.cached ? `Saved list from ${when}. Asking each provider again.` : `Read ${when}.`}`),
        again(providers, rerender, "Read again", "small")),
      data.saveError ? el("p", { className: "warn" }, `The page could not save this list: ${data.saveError}`) : null,
      el("div", { className: "split gap" },
        el("nav", { className: "rows split-list", ariaLabel: "Companies" }, ...sorted.map((c) =>
          el("a", { className: c === current && !registry ? "row active" : "row", href: `#/providers/${encodeURIComponent(c.name)}`, ariaCurrent: c === current && !registry ? "page" : null },
            el("span", {}, c.name), companyRowBadge(c))),
          el("a", { className: registry ? "row active" : "row", href: `#/providers/${encodeURIComponent(ACP_NAME)}`, ariaCurrent: registry ? "page" : null },
            el("span", {}, ACP_NAME), badge("agents"))),
        registry ? acpDetail(products, rerender) : current ? companyDetail(current, rerender) : el("p", {}, "No providers known.")),

    ];
  }, rerender);
}
