import { badge, el, getJson, icon, keepFocus, plural, postJson } from "./dom.js";
import { COST_LABEL, SHELF } from "./forms.js";
import { warnSign } from "./hookdetail.js";
import { buildSkill } from "./model.js";
import { skillAdder } from "./projectadd.js";
import { agentText, costCell, entryLock, finder, isOff, lockText, manageOf, note, pluginAgents, pluginOff, prepare, problem, read, readTools, seen, setPlugin, setSkill, SINGLE, skippedPlugins, skippedText, start, stillText, switchable, viewOf } from "./projectskills.js";
import { mark } from "./marks.js";
import { askModal, askPluginOff, skillPanel } from "./skillrows.js";
import { LOAD_TEXT } from "./skillsarea.js";
import { sortBy, sortHeads } from "./sortcol.js";
import { usage } from "./sources.js";
import { firstSentence, sw } from "./wizardparts.js";

const contents = new Map();
const here = new Map();
let loads = null;
let asked = false;

function readLoads(redraw) {
  if (asked) return;
  asked = true;
  const take = (data) => {
    if (data.loads) loads = Object.entries(data.loads);
    redraw();
    return data;
  };
  usage.get().then(take).then((data) => data.cached && usage.refresh().then(take)).catch(() => {
    asked = false;
  });
}

function readHere(dir, redraw) {
  getJson(`api/project/usage?dir=${encodeURIComponent(dir)}`).then((data) => {
    here.set(dir, Object.entries(data.loads));
    redraw();
  }).catch(() => {});
}

function usesOf(home, group, skill, loads) {
  if (!loads) return null;
  const [plugin, market] = (group.plugin ?? "").split("@");
  const names = plugin ? [`${plugin}:${skill.name}`]
    : group.kind === "account" ? [`anthropic-skills:${skill.name}`]
      : [skill.name, `${home}/.claude/skills/${skill.name}`, `${home}/.agents/skills/${skill.name}`];
  const isIt = (key) => names.includes(key) || key === skill.path
    || (plugin && key.includes(`/plugins/cache/${market}/${plugin}/`) && key.endsWith(`/skills/${skill.name}`));
  const by = {};
  for (const [key, counts] of loads) if (isIt(key)) for (const [agent, n] of Object.entries(counts)) by[agent] = (by[agent] ?? 0) + n;
  return by;
}

const total = (by) => Object.values(by ?? {}).reduce((sum, n) => sum + n, 0);
const startOf = (skill) => {
  const ways = [...new Set(Object.values(skill.starts))];
  return LOAD_TEXT[ways.length > 1 ? "mixed" : ways[0]] ?? "";
};
const PLACES = { project: "Project", account: "Cloud account" };
const COLUMNS = [
  { key: "name", label: "Name", className: "col-name", value: (x) => x.name },
  { key: "place", label: "Location", className: "col-place", value: (x) => x.place },
  { key: "starts", label: "Starts", className: "col-load", value: (x) => x.starts },
  { key: "always", label: COST_LABEL, className: "col-cost", value: (x) => x.always, first: -1 },
  { key: "here", label: "Uses here", className: "col-here", value: (x) => x.here, first: -1 },
  { key: "uses", label: "All uses", className: "col-uses", value: (x) => x.uses, first: -1 },
];

export const locked = (text) => el("span", { className: "reason-tip" },
  el("span", { className: "role-lock", role: "img", tabIndex: 0, ariaLabel: text }, icon("lock")),
  el("span", { className: "reason-tip-text", role: "tooltip" }, text));

const loadsTwice = (ids, copies, counts) => ids.some((id) => copies.filter(({ skill }) => counts(skill, id)).length > 1);
const listsIt = (skill, id) => skill.agents.includes(id);
const loadsIt = (skill, id) => listsIt(skill, id) && !skill.off.includes(id);

async function readSkill(path) {
  const { files } = await getJson(`api/project/skill?path=${encodeURIComponent(path)}`);
  const folder = `${path}/`;
  contents.set(path, {
    paths: files.map((file) => folder + file.name),
    text: new Map(files.map((file) => [folder + file.name, file.text])),
    times: Object.fromEntries(files.map((file) => [folder + file.name, file.time])),
  });
}

function panelOf(group, skill, path, by) {
  const found = contents.get(skill.path);
  const built = buildSkill(`${skill.path}/`, skill.name, group.kind, found.paths, found.text);
  const start = { claude: skill.agents.includes("claude") ? built.claude : built.codex, codex: skill.agents.includes("codex") ? built.codex : built.claude };
  const loadedBy = skill.agents.filter((id) => !skill.off.includes(id));
  return skillPanel({
    ...built, ...start,
    owner: group.kind === "core" ? SHELF : group.id,
    by,
    facts: [["Loads in", loadedBy.length ? agentText(loadedBy) : "Off in this project"], ["Source", group.title], ["Path", path]],
  }, { text: found.text, times: found.times });
}

export function projectSkills(project, model, refreshModel) {
  const { dir } = project;
  const view = viewOf(dir);
  const kept = new Set();
  const seg = el("div", { className: "seg", hidden: true, role: "group", ariaLabel: "Show" });
  const rowsBox = el("div", { className: "project-skills" });
  let made = {};
  const pick = (change) => () => {
    Object.assign(view, change);
    draw();
  };

  const adder = skillAdder(project, model, refreshModel, { turnOn: (on) => on(), failed: (error) => pick({ error: error.message })() });
  const search = finder(view.query, "Find by name or description", (value) => pick({ query: value })());

  const draw = () => {
    if (!seen.has(dir)) return;
    const data = prepare(seen.get(dir));
    const query = view.query.trim().toLowerCase();
    const shortPath = (path) => (path.startsWith(data.home) ? `~${path.slice(data.home.length)}` : path);
    const matches = ({ group, skill }) => `${skill.name} ${skill.about} ${group.title} ${shortPath(skill.path)}`.toLowerCase().includes(query);
    const ids = Object.keys(data.agents);
    const twice = [...data.copies.values()].filter((copies) => loadsTwice(ids, copies, listsIt)).sort(([a], [b]) => a.skill.name.localeCompare(b.skill.name));
    const left = twice.filter((copies) => loadsTwice(ids, copies, loadsIt)).length;
    const duplicates = view.duplicates && twice.length > 0;

    const rowOf = (group, skill) => ({ group, skill, name: skill.name, place: PLACES[group.kind] ?? "This device", starts: startOf(skill), always: skill.always, perUse: skill.perUse, here: total(usesOf(data.home, group, skill, here.get(dir))), uses: total(usesOf(data.home, group, skill, loads)) });

    const gone = (skill) => skill.off.length >= skill.agents.length;
    const deleteFiles = async (skill) => {
      view.error = "";
      try {
        await postJson("api/project/skill/delete", { dir, path: skill.path });
        if (skill.path === view.skill) view.skill = null;
      } catch (error) {
        view.error = error.message;
      }
      await read(dir);
      draw();
    };
    const askDelete = (skill) => askModal(`Remove ${skill.name} from ${project.name}?`, [
      el("p", {}, `This deletes ${shortPath(skill.path)}, and each equal copy in this project. To bring it back, run whystack undo in the project.`),
    ], [{ label: "Cancel", value: false }, { label: "Remove", value: true, tone: "danger" }]);
    const setPluginOn = (group, on) => {
      const state = data.plugins[group.id] ?? Object.fromEntries(group.agents.map((agent) => [agent, true]));
      return setPlugin(dir, group.id, Object.keys(state).filter((agent) => on || state[agent]), on, draw);
    };
    const control = (group, skill) => {
      const label = `${skill.name} in this project`;
      const locks = group.kind === "plugin" ? entryLock(dir, { id: group.id, agents: skill.agents }) : null;
      if (locks) return locked(locks);
      const pluginGone = pluginAgents(dir, skill.agents).every((id) => skill.off.includes(id));
      if (group.kind === "plugin") return sw(label, !pluginGone, async () => {
        if (!pluginGone && !await askPluginOff({ name: skill.name, kind: "skill", plugin: group.title, place: `in ${project.name}`, others: group.skills.length - 1, ...manageOf(model, dir, group.id, data.plugins) })) return;
        kept.add(skill.path);
        await setPluginOn(group, pluginGone);
      });
      if (group.kind === "account") return locked("From your claude.ai account. Change it there.");
      if (group.kind === "project" && skill.path.startsWith(`${data.dir}/`)) return sw(label, true, async () => await askDelete(skill) && deleteFiles(skill));
      if (!SINGLE.includes(group.kind) || !switchable(data, skill).length) return locked(lockText(data, skill));
      return sw(label, !isOff(data, skill), () => {
        kept.add(skill.path);
        return setSkill(dir, skill, isOff(data, skill), draw);
      });
    };
    const show = (skill) => () => {
      view.skill = view.skill === skill.path ? null : skill.path;
      draw();
      if (view.skill && !contents.has(skill.path)) {
        readSkill(skill.path).then(draw).catch((error) => {
          view.error = `Cannot read ${skill.name}: ${error.message}`;
          view.skill = null;
          draw();
        });
      }
    };

    const stays = (skill) => !gone(skill) || kept.has(skill.path);
    const listing = data.groups.flatMap((group) => group.skills.filter(stays).map((skill) => rowOf(group, skill))).filter(matches);
    const most = Math.max(1, ...listing.map((row) => row.uses));
    const aboutOf = ({ group, skill }) => {
      if (gone(skill)) return group.kind === "plugin" ? `Off, with the ${group.title} plugin.` : "Removed from this project.";
      if (skill.off.length) return stillText(skill);
      return duplicates ? `From ${group.title}` : firstSentence(skill.about);
    };
    const skillRow = (row, first = false) => {
      const { group, skill } = row;
      const isOpen = view.skill === skill.path;
      const open = el("button", { type: "button", className: "skill-open", ariaExpanded: String(isOpen), onclick: show(skill) }, icon("chevron"), mark(skill.name, null, 24), skill.name);
      open.dataset.focusKey = `skill:${skill.path}`;
      const skipped = group.kind === "plugin" ? skippedText(project, group.title) : null;
      return el("tr", { className: [isOpen && "open", gone(skill) && "is-off", first && "first-copy"].filter(Boolean).join(" "), onclick: (event) => !event.target.closest("button, a, .reason-tip") && show(skill)() },
        el("td", { className: "col-name" }, open, skipped ? warnSign(skipped) : "", el("span", { className: "skill-about" }, aboutOf(row))),
        el("td", { className: "col-place", title: `${group.title}: ${shortPath(skill.path)}` }, badge(row.place)),
        el("td", { className: "col-load" }, row.starts),
        el("td", { className: "col-cost" }, costCell(skill)),
        el("td", { className: "col-here", title: "In this project, last 30 days, all agents" }, row.here.toLocaleString()),
        el("td", { className: "col-uses", title: "On this computer, last 30 days, all agents" },
          el("span", { className: "use-bar", ariaHidden: "true", style: `--share: ${(row.uses / most) * 100}%` }), loads ? row.uses.toLocaleString() : "–"),
        el("td", { className: "col-switch" }, control(group, skill)));
    };
    const skippedRow = (plugin, skill) => el("tr", {},
      el("td", { className: "col-name" }, el("a", { className: "skill-open", href: `#/skills/plugins/${encodeURIComponent(plugin)}/${encodeURIComponent(skill.name)}` }, mark(skill.name, null, 24), skill.name),
        warnSign(skippedText(project, plugin)), el("span", { className: "skill-about" }, firstSentence(skill.description))),
      el("td", { className: "col-place" }, badge("This device")),
      ...["col-load", "col-cost", "col-here", "col-uses", "col-switch"].map((className) => el("td", { className })));
    const skippedRows = () => skippedPlugins(project).filter((plugin) => !listing.some(({ group }) => group.title === plugin))
      .flatMap((plugin) => (model.tools.find((tool) => tool.name === plugin)?.skills ?? [])
        .filter((skill) => `${skill.name} ${skill.description} ${plugin}`.toLowerCase().includes(query)).map((skill) => skippedRow(plugin, skill)));
    const copyRows = () => sortBy(twice.map((copies) => copies.map(({ group, skill }) => rowOf(group, skill))).filter((copies) => copies.some(matches))
      .map((copies) => ({ ...copies[0], copies })), view.sort, COLUMNS).flatMap(({ copies }) => copies.map((row, i) => skillRow(row, i === 0)));

    const detailOf = () => {
      const [group, skill] = data.groups.flatMap((g) => g.skills.map((s) => [g, s])).find(([, s]) => s.path === view.skill) ?? [];
      if (!skill) return null;
      const key = JSON.stringify([skill, contents.has(skill.path), usesOf(data.home, group, skill, loads)]);
      if (made.key !== key) made = { key, panel: contents.has(skill.path) ? panelOf(group, skill, shortPath(skill.path), usesOf(data.home, group, skill, loads)) : null };
      const close = el("button", { type: "button", className: "icon-button", ariaLabel: `Close ${skill.name}`, title: "Close (Esc)", onclick: show(skill) }, icon("close"));
      const detail = el("section", { className: "skill-detail", ariaLabel: skill.name },
        el("div", { className: "skill-detail-head" },
          el("div", { className: "skill-title" }, el("button", { type: "button", className: "skill-back", onclick: show(skill) }, icon("chevronLeft"), el("span", {}, "Skills")), el("h2", {}, skill.name)),
          el("div", { className: "skill-tools" },
            el("a", { className: "button small", href: `vscode://file${encodeURI(skill.path)}/SKILL.md` }, "Open in VS Code"),
            control(group, skill), close)),
        ...(made.panel ? made.panel.body.filter(Boolean) : [note("Reading the skill.")]));
      detail.onkeydown = (event) => event.key === "Escape" && show(skill)();
      return detail;
    };

    const taken = data.groups.flatMap((group) => group.skills).filter((skill) => !gone(skill)).map((skill) => skill.name);
    const off = data.groups.flatMap((group) => {
      if (group.kind === "plugin") return pluginOff(data, group.id) ? [{ name: group.title, about: `Plugin with ${plural(group.skills.length, "skill")}`, off: () => setPluginOn(group, true) }] : [];
      return group.skills.filter(gone).map((skill) => ({ name: skill.name, about: group.title, off: () => setSkill(dir, skill, true, draw) }));
    });
    adder.setOff(taken, off);
    const agents = Object.entries(data.agents);
    const detail = detailOf();
    const tab = (label, on) => el("button", { type: "button", ariaPressed: String(duplicates === on), onclick: pick({ duplicates: on }) }, label);
    const lines = duplicates ? copyRows() : sortBy(listing, view.sort, COLUMNS).map((row) => skillRow(row)).concat(skippedRows());
    const heads = sortHeads(COLUMNS, view.sort, draw).map((head, i) => el("th", { scope: "col", className: COLUMNS[i].className, ariaSort: head.ariaSort }, head.firstChild));
    const column = el("div", { className: "skill-list-col" }, lines.length
      ? el("table", { className: "skill-table" }, el("thead", {}, el("tr", {}, ...heads, el("th", { className: "col-switch" }, el("span", { className: "visually-hidden" }, "In this project")))), el("tbody", {}, ...lines))
      : note("No skill matches."));
    if (detail && made.panel?.tree) column.querySelector("tr.open")?.after(el("tr", { className: "tree-tr" }, el("td", {}, made.panel.tree)));
    const scrolled = rowsBox.querySelector(".skill-list-col")?.scrollTop ?? 0;
    seg.hidden = !twice.length;
    keepFocus(seg, () => seg.replaceChildren(tab("All sources", false), tab(`Duplicates (${left})`, true)));
    keepFocus(rowsBox, () => rowsBox.replaceChildren(...[
      agents.length ? null : note("No agent is connected."),
      ...agents.filter(([, agent]) => agent.error).map(([, agent]) => note(`Cannot read the skills of ${agent.name}: ${agent.error}`, "warn")),
      problem(view),
      el("div", { className: `skill-split${detail ? " open" : ""}` }, column, detail ?? ""),
    ].filter(Boolean)));
    column.scrollTop = scrolled;
  };

  const holder = el("div", { className: "project-skills" }, el("div", { className: "plugin-bar" }, search, seg, ...adder.nodes), rowsBox);
  start(dir, rowsBox, draw);
  readTools(dir).then(() => holder.isConnected && draw()).catch(() => {});
  readHere(dir, () => holder.isConnected && seen.has(dir) && draw());
  readLoads(() => holder.isConnected && seen.has(dir) && draw());
  return holder;
}
