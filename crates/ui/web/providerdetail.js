import { el, icon, getJson, postJson, openInspector, closeInspector, shortVersion, versionText, keepFocus, focusLost } from "./dom.js";
import { mark } from "./marks.js";
import { askUpdate, updates } from "./updatesarea.js";
import { limitList, resetText } from "./usage.js";
import { data, tokensOf, whole } from "./usagedata.js";
import { summary } from "./usagechart.js";
import { mcpSection } from "./mcpsection.js";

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
      button.ariaDisabled = "false";
      if (job?.state === "done") setTimeout(onDone, 1000);
    } catch (error) {
      status.textContent = error.message;
      button.ariaDisabled = "false";
    }
  };
  button.onclick = async () => {
    if (button.ariaDisabled === "true") return;
    button.ariaDisabled = "true";
    try {
      await postJson("api/providers/login", { id: p.id });
      poll();
    } catch (error) {
      status.textContent = error.message;
      button.ariaDisabled = "false";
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

export function siteLink(name, href, key) {
  return /^https:\/\//.test(href) ? el("a", { href, target: "_blank", rel: "noopener noreferrer",
    ariaLabel: `Open site for ${name}`, dataset: { focusKey: "site-" + key } }, "Open site") : null;
}

function row(label, ...parts) {
  return el("div", { className: "provider-fact" }, el("dt", {}, label), el("dd", {}, ...parts));
}

function connection(p) {
  return p.connected && p.found ? "whystack uses it for MCP servers, tool plugins, limits, and usage."
    : p.connected ? `whystack uses it again after you ${p.path || p.app ? "sign in" : "install it"}.`
    : p.found ? "whystack does not use it."
    : "Sign in first, then connect it.";
}

function account(p, refresh) {
  const signed = p.auth?.state === "signed_in";
  if (!signed && p.auth?.state !== "signed_out") return null;
  const status = el("span", { className: "muted", role: "status" });
  const button = signed ? p.logout && signOutButton(p, status, refresh)
    : p.login && signInButton(p, status, refresh, "Sign in");
  if (button) {
    button.classList.add("small");
    button.dataset.focusKey = "account-" + p.id;
    button.ariaLabel = `${signed ? "Sign out of" : "Sign in to"} ${p.name}`;
  }
  const method = p.auth.detail === "claudeAi" ? "claude.ai" : p.auth.detail;
  const text = signed ? (method ? `Signed in with ${method}` : "Signed in")
    : p.login ? el("code", {}, p.login) : `Open ${p.name} to sign in.`;
  return row("Account", text, button, status);
}

function updateSlot(p, refresh) {
  const slot = el("span", { className: "provider-updates" });
  updates.get().then(({ items }) => {
    const matches = items.filter((i) => (p.app && i.path === p.app) || (p.kind === "agent" && i.id === p.id));
    const older = matches.filter((i) => i.outdated);
    if (!older.length && p.kind === "agent" && matches.some((i) => i.latest)) slot.textContent = "up to date";
    for (const item of older) {
      const label = item.latest ? `Update to ${shortVersion(item.latest)}` : "Update";
      const props = { className: "small", dataset: { focusKey: "update-" + item.id }, ariaLabel: `${item.command ? label : "Update manually"} for ${item.name}` };
      slot.append(item.command ? el("button", { ...props, type: "button", onclick: () => askUpdate(item, refresh) }, label)
        : el("a", { ...props, href: "#/updates" }, "Update manually"));
    }
    if (slot.isConnected) focusLost();
  }).catch(() => {});
  return slot;
}

function limits(w) {
  const percent = Math.max(0, Math.min(100, w.percent));
  const bar = el("span", { className: "bar", ariaHidden: "true" },
    el("span", { style: `width:${percent}%;background:${percent >= 90 ? "var(--warn)" : "var(--text)"}` }));
  return row(w.label, bar, `${Math.round(percent)}% used`, el("span", { className: "muted" }, resetText(w.resetsAt)));
}

const serverPanels = new Map();
function serverPanel(p) {
  if (!serverPanels.has(p.id)) {
    const panel = el("details", { className: "mcp-fold" }, el("summary", {}, icon("chevron"), "MCP servers"));
    panel.addEventListener("toggle", () => panel.append(el("div", { style: "padding: 0 12px 12px" }, ...mcpSection({ dir: "~" }, null, [p.id], { title: "On this computer", empty: "This agent lists no MCP server." }))), { once: true });
    serverPanels.set(p.id, panel);
  }
  return serverPanels.get(p.id);
}

function serverRow(id, servers) {
  const states = servers.map((s) => s[id]).filter((s) => s && s.copy !== false).map((s) => s.state);
  const count = (...values) => states.filter((s) => values.includes(s)).length;
  const ok = count("ok");
  const need = count("needs_login", "failed", "pending", "timed_out");
  const off = count("disabled", "off");
  const other = states.length - ok - need - off;
  const parts = [`${ok} ${ok === 1 ? "answers" : "answer"}`, `${need} ${need === 1 ? "needs" : "need"} action`, `${off} off`];
  if (other) parts.push(`${other} unchecked`);
  return row("MCP servers", states.length ? parts.join(", ") : "None", el("a", { href: "#/plugins/type/tool", dataset: { focusKey: "tools-" + id } }, "Open tools"));
}

export function fillUsage(body, servers) {
  const slots = body.querySelectorAll("[data-provider-usage]");
  if (!slots.length) return;
  const totals = data && summary({ days: 30, provider: "all" }).byProvider;
  for (const slot of slots) {
    const id = slot.dataset.providerUsage;
    const windows = limitList().find((p) => p.id === id)?.windows ?? [];
    const tokens = totals?.get(id);
    keepFocus(slot, () => slot.replaceChildren(...[
      ...windows.map(limits),
      tokens ? row("Tokens, 30 days", whole.format(tokensOf(tokens)),
        el("a", { href: "#/usage/tokens", dataset: { focusKey: "usage-" + id } }, "Open usage")) : null,
      slot.dataset.mcp && servers ? serverRow(id, servers) : null,
    ].filter(Boolean)));
  }
}

export function productBlock(p, refresh, toggle, warning) {
  const agent = p.kind === "agent";
  const registry = p.kind === "registry";
  const label = registry ? "From the ACP registry" : agent ? null : "App";
  const version = p.version?.match(/\b\d+\.\d+(?:\.\d+)*(?:[-+][\w.-]+)?/)?.[0] ?? p.version;
  const paths = [["CLI", p.path], ["App", p.app], ["Config", p.config]].filter(([, path]) => path);
  return el("section", { className: "provider-product" },
    el("div", { className: "provider-head" }, mark(p.name, null, 24), el("h3", {}, p.name),
      version ? versionText(version) : null, label, registry ? siteLink(p.name, p.site, p.id) : updateSlot(p, refresh),
      agent ? toggle() : null),
    warning && p.message ? el("p", { className: "provider-issue" }, p.message) : null,
    agent ? el("dl", {}, account(p, refresh), row("In whystack", connection(p))) : null,
    agent ? el("dl", { dataset: { providerUsage: p.id, mcp: p.mcpCheck || "" } }) : null,
    agent && p.connected && p.mcpCheck ? serverPanel(p) : null,
    el("dl", {}, ...paths.map(([name, path]) => row(name, el("code", {}, path)))),
    p.kind === "app" ? el("p", { className: "muted" }, "whystack does not use chat apps.") : null);
}
