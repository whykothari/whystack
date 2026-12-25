import { el, icon, keepFocus } from "./dom.js";
import { mark, withMark } from "./marks.js";
import { warnSign } from "./hookdetail.js";
import { sortHeads, sortBy } from "./sortcol.js";
import { plural } from "./wizardparts.js";
import { ON, deviceNeeds, needRow, note } from "./deviceneeds.js";
import { deviceSplit } from "./devicesplit.js";

const sort = { key: null, dir: 1 };
const hrefOf = (id) => `#/devices/agents/${encodeURIComponent(id)}`;

export function agentsTab(data, selected, reload) {
  const holder = el("div", { className: "project-skills" });
  const needs = deviceNeeds(holder, reload, () => draw());
  const { read, errors } = needs;

  const hooksOf = (agent) => {
    if (!read.hooks) return errors.hooks ? null : undefined;
    if (!read.hooks.agents.some((a) => a.id === agent.id && a.supported)) return null;
    return read.hooks.hooks.filter((hook) => hook.source !== "project" && ON.includes(hook.agents[agent.id])).length;
  };
  const num = (agent, what, n) => (n === null
    ? el("span", { className: "role-num" }, el("span", { className: "visually-hidden" }, `whystack can’t read ${what} for ${agent.name}`))
    : el("span", { className: `role-num${n ? "" : " zero"}` }, String(n ?? "…")));
  const used = (agent) => (agent.plugins ?? 0) + (agent.skills ?? 0);
  const agents = [...data.agents].sort((a, b) => used(b) - used(a) || a.name.localeCompare(b.name));
  const warning = (agent) => {
    const found = needs.needsOf(agent);
    return found.length ? warnSign(found.map((need) => `${need.name}: ${need.about}`).join(". ")) : null;
  };

  const list = () => {
    const columns = [
      { key: "plugins", label: "Plugins", num: true, first: -1, value: (a) => a.plugins ?? -1 },
      { key: "skills", label: "Skills", num: true, first: -1, value: (a) => a.skills ?? -1 },
      { key: "hooks", label: "Hooks", num: true, first: -1, value: (a) => hooksOf(a) ?? -1 },
    ];
    const rows = sortBy(agents, sort, [{ value: (a) => a.name }, ...columns]).map((agent) => {
      const link = el("a", { className: "role-open", href: hrefOf(agent.id), dataset: { focusKey: `agent:${agent.id}` } }, el("span", { className: "role-leaf device-agent" }, agent.name));
      return el("div", { className: "role-row", role: "listitem", onclick: (event) => {
        if (!event.target.closest("a, button")) location.hash = link.hash;
      } },
      withMark(el("span", { className: "role-name" }, el("span", { className: "role-line" }, link, warning(agent))), agent.name, null, 28),
      num(agent, "plugins", agent.plugins), num(agent, "skills", agent.skills), num(agent, "hooks", hooksOf(agent)), icon("chevron"));
    });
    return el("div", { className: "role-list device-list" },
      el("div", { className: "role-row role-head" }, el("span"), ...sortHeads(columns, sort, draw), el("span")),
      el("div", { className: "role-family", role: "list", ariaLabel: "Agents" }, ...rows));
  };

  const panel = (agent) => {
    if (!agent) return el("div", { className: "split-detail" }, note("This agent isn’t installed on this Mac.", "warn"));
    const found = needs.needsOf(agent);
    const failed = needs.failed();
    const agentError = read.servers?.errors?.[agent.id];
    return el("div", { className: "split-detail agent-panel" },
      el("div", { className: "device-agent-head" }, mark(agent.name, null, 32), el("h2", {}, agent.name)),
      found.length ? el("div", { className: "agent-lists", role: "list", ariaLabel: `${plural(found.length, "thing")} to do in ${agent.name}` }, ...found.map(needRow)) : "",
      ...failed,
      agentError ? note(agentError, "warn") : "",
      needs.reading() ? el("p", { className: "muted small-text", role: "status" }, "Checking…")
        : found.length || failed.length || agentError || !agent.connected ? "" : note("Nothing to do."),
      agent.connected ? "" : el("p", { className: "small-text" }, el("a", { href: `#/providers/${encodeURIComponent(agent.company)}` }, `Connect ${agent.name} on the Providers page`)));
  };

  function draw() {
    keepFocus(holder, () => holder.replaceChildren(selected
      ? deviceSplit("agents", agents.map((agent) => ({ key: agent.id, name: agent.name, href: hrefOf(agent.id), end: warning(agent) })), selected, panel(agents.find(({ id }) => id === selected)))
      : list()));
  }

  if (!agents.length) return [note("No agent is installed on this Mac. You can install one on the Providers page.", "muted")];
  draw();
  needs.start();
  return [holder];
}
