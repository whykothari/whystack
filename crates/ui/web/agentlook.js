import { el, getJson, icon, keepFocus, plural } from "./dom.js";
import { sentence } from "./sources.js";

const FEW = 5;
const list = new Intl.ListFormat("en", { type: "conjunction" });

const unused = (skill) => skill.uses === 0;
const copied = (skill) => skill.others.length > 0;
const rowOf = (skill, tone, text) => el("li", { className: `look-row ${tone}` },
  el("span", { className: "look-name", title: skill.plugin ? `${skill.name}, from the plugin ${skill.plugin}` : skill.name }, skill.name, skill.plugin ? el("small", {}, skill.plugin) : null),
  el("span", { className: "look-mark" }, text));

function noise(agent) {
  return [
    ...agent.skills.filter(copied).map((s) => rowOf(s, "copy", s.others.length === 1 ? `other copy in ${s.others[0]}` : `other copy in ${s.others.length} agents`)),
    ...agent.skills.filter((s) => unused(s) && !copied(s)).map((s) => rowOf(s, "idle", "not used")),
  ];
}

function moreRows(rows, name, open) {
  if (open || rows.length <= FEW + 1) return [el("ul", {}, ...rows)];
  const rest = rows.slice(FEW);
  for (const row of rest) row.hidden = true;
  const button = el("button", { type: "button", className: "look-more", ariaLabel: `Show ${rest.length} more skills of ${name}` }, `Show ${rest.length} more`);
  button.onclick = () => {
    for (const row of rest) row.hidden = false;
    rest[0].tabIndex = -1;
    rest[0].focus();
    button.closest(".look-card").dataset.open = "";
    button.remove();
  };
  return [el("ul", {}, ...rows), button];
}

function count(agent, { counted, failed, days }) {
  const total = agent.skills.length;
  if (!counted) return [String(total), agent.logs && !failed ? "skills. Counting the uses…" : "skills", null];
  if (!agent.logs) return [String(total), "skills. whystack cannot read how often this agent uses them.", null];
  if (!agent.sessions) return [String(total), `skills. You did not start this agent in ${days} days.`, null];
  const used = agent.skills.filter((s) => s.uses > 0).length;
  return [`${used} of ${total}`, `skills used in the last ${days} days`, [used, total - used]];
}

function agentCard(agent, data, open) {
  const [number, text, parts] = count(agent, data);
  const idle = Boolean(parts);
  const rows = noise(idle ? agent : { ...agent, skills: agent.skills.map((s) => ({ ...s, uses: null })) });
  const bar = parts ? el("progress", { className: `look-bar${parts.includes(0) ? " whole" : ""}`, max: parts[0] + parts[1], value: parts[0], ariaHidden: "true" }) : null;
  const plugins = agent.pluginsRead ? agent.plugins && `Skills of ${plural(agent.plugins, "plugin")} are in the count.` : "Its plugins could not be read, so their skills are not in the count.";
  const card = el("article", { className: "look-card" },
    el("h2", {}, agent.name),
    el("p", { className: "look-count" }, number),
    el("p", { className: "look-text" }, text),
    bar,
    ...(rows.length ? moreRows(rows, agent.name, open) : idle ? [el("p", { className: "look-clean" }, icon("check"), "You use every skill.")] : []),
    plugins ? el("p", { className: "look-plugins" }, plugins) : null);
  card.dataset.agent = agent.id;
  if (open) card.dataset.open = "";
  return card;
}

function lookNodes(data, open) {
  const shown = data.agents.filter((agent) => agent.skills.length);
  const empty = data.agents.filter((agent) => !agent.skills.length).map((agent) => agent.name);
  return [
    shown.length ? el("div", { className: "look-cards" }, ...shown.map((agent) => agentCard(agent, data, open.includes(agent.id)))) : null,
    empty.length ? el("p", { className: "look-empty" }, `${list.format(empty)} ${empty.length === 1 ? "has" : "have"} no skills yet.`) : null,
  ].filter(Boolean);
}

export function agentLook(start) {
  const body = el("div", { className: "look-body", ariaBusy: "true" }, el("p", { className: "look-text", role: "status" }, "Reading your agents."));
  const status = el("p", { className: "look-said", role: "status" });
  let last = null;
  let failure = false;
  const draw = (data) => {
    last = data;
    const open = [...body.querySelectorAll(".look-card[data-open]")].map((card) => card.dataset.agent);
    keepFocus(body, () => body.replaceChildren(...(data.agents.length ? lookNodes(data, open) : [el("p", { className: "look-text" }, "No agent found on this Mac. Install one, or go on and add it later.")])));
  };
  const show = (data) => {
    if (last?.counted) return;
    draw({ ...data, failed: failure });
    if (!data.counted) return;
    body.ariaBusy = "false";
    status.textContent = "whystack only looked. It changed none of your files, and sent nothing from this Mac.";
  };
  const failed = (error) => {
    failure = true;
    body.ariaBusy = "false";
    if (last) draw({ ...last, failed: true });
    else body.replaceChildren();
    status.classList.add("warn");
    status.textContent = `${last ? "The uses could not be counted" : "Your agents could not be read"}: ${sentence(error.message)}`;
  };
  getJson("api/look").then(show, () => {});
  getJson("api/look?uses=1").then(show, failed);
  return el("div", { className: "look" },
    el("h1", {}, "Meet your agents"),
    el("p", { className: "look-lead" }, "What each one has on this Mac, and what you do not use."),
    body,
    el("div", { className: "look-foot" }, start, status));
}
