import { badge, el, keepFocus, postJson } from "./dom.js";
import { COST_LABEL } from "./forms.js";
import { plural } from "./pickparts.js";
import { pluginList, typeTag } from "./plugins.js";
import { locked } from "./projectskilllist.js";
import { agentText, costCell, manageOf, note } from "./projectskills.js";
import { askPluginOff } from "./skillrows.js";
import { firstSentence, sw } from "./wizardparts.js";

const shortId = (id) => id.split("@")[0];
const and = (names) => new Intl.ListFormat("en").format(names);

function merge(agents, list, keyOf) {
  const rows = new Map();
  for (const { agent, [list]: items } of agents) {
    for (const item of items) {
      const row = rows.get(keyOf(item));
      if (!row) {
        rows.set(keyOf(item), { ...item, agents: [agent], onIn: item.on ? [agent] : [], lockedIn: item.locked ? [agent] : [] });
        continue;
      }
      row.agents.push(agent);
      if (item.on) row.onIn.push(agent);
      if (item.locked) row.lockedIn.push(agent);
      for (const key of ["shared", "others"]) if (item[key]) row[key] = [...new Set([...row[key], ...item[key]])];
      if (item.always) row.always = Math.max(row.always, item.always);
    }
  }
  return [...rows.values()];
}

function pluginGroups(rows) {
  const byId = new Map(rows.map((row) => [row.id, row]));
  const left = new Set(byId.keys());
  const groups = [];
  for (const row of rows) {
    if (!left.has(row.id)) continue;
    const group = [];
    const queue = [row.id];
    while (queue.length) {
      const id = queue.shift();
      if (!left.delete(id)) continue;
      const found = byId.get(id);
      group.push(found);
      queue.push(...found.others.filter((other) => left.has(other)));
    }
    if (group.length > 1 || row.covered || row.again !== null) groups.push(group.sort((a, b) => a.adds - b.adds));
  }
  return groups;
}

function inTwoPlugins(plugins) {
  const all = plugins.flatMap((plugin) => plugin.shared);
  return [...new Set(all.filter((name, i) => all.indexOf(name) !== i))];
}

const skillGroups = (rows) => [...Map.groupBy(rows, (row) => row.name)].sort(([a], [b]) => a.localeCompare(b));

export const anyDuplicates = (report) => report.agents.some((found) => found.plugins.length || found.skills.length);
export const readDuplicates = (body) => postJson("api/use/duplicates", body);

function leftText(agents) {
  const lines = agents.map(({ agent, skills }) => {
    const twice = [...Map.groupBy(skills.filter((copy) => copy.on), (copy) => copy.name).values()].filter((copies) => copies.length > 1);
    return [agent, twice.length];
  }).filter(([, n]) => n);
  if (!lines.length) return "No skill loads two times.";
  const same = lines.every(([, n]) => n === lines[0][1]);
  if (same) return `${agentText(lines.map(([id]) => id))}: ${plural(lines[0][1], "skill")} still load from two places.`;
  return lines.map(([id, n]) => `${agentText([id])}: ${plural(n, "skill")} still load from two places.`).join(" ");
}

export function duplicatesStep({ report, choices, tab, model, bodyOf, onTab, onReport }) {
  const box = el("div", { className: "dupes" });
  const failed = el("p", { className: "warn", role: "alert", hidden: true });
  const kinds = new Map(pluginList(model).map((plugin) => [plugin.name, plugin]));
  const change = (edit) => async () => {
    const before = structuredClone(choices);
    edit();
    try {
      report = await readDuplicates(bodyOf());
      failed.hidden = true;
      onReport(report);
    } catch (error) {
      Object.assign(choices, before);
      failed.hidden = false;
      failed.textContent = `Cannot check this choice: ${error.message}`;
    }
    draw();
  };
  const setAdd = (id, on) => change(() => (choices.add[id] = on));
  const setOff = (id, on) => change(() => (choices.off = on ? choices.off.filter((other) => other !== id) : [...choices.off, id]));
  const repeat = (id, on) => change(() => {
    if (on) choices.add[id] = true;
    else delete choices.add[id];
  });
  const setLoose = (name, on) => change(() => (choices.loose[name] = on));

  const row = ({ name, about, type, from, adds, cost, control, off }) => el("div", { className: `dupe-row${off ? " is-off" : ""}`, role: "listitem" },
    el("span", { className: "dupe-text" }, el("span", { className: "dupe-name" }, name), el("span", { className: "dupe-about", title: about }, about)),
    el("span", { className: "dupe-type" }, type),
    el("span", { className: "dupe-from" }, el("span", {}, from), el("span", { className: "muted small-text" }, adds ? "The mode adds it" : "Here now")),
    costCell(cost), control);

  const group = (name, sub, rows) => el("section", { className: "dupe-group", ariaLabel: name },
    el("h4", { className: "dupe-head" }, name, el("span", { className: "muted" }, sub)),
    el("div", { role: "list" }, ...rows));

  const pluginRow = (plugin, adds, on, onclick) => {
    const [name, market] = plugin.id.split("@");
    const known = kinds.get(name);
    return row({
      name, adds, off: !on, about: firstSentence(plugin.about || known?.description || ""),
      type: known ? typeTag(known) : badge("outside", "type"), from: market, cost: plugin.skills ? plugin : null,
      control: onclick ? sw(`${name}, ${adds ? "from the mode" : "here now"}`, on, onclick) : locked("The mode uses this plugin, so it stays on."),
    });
  };
  const pluginsPage = () => pluginGroups(merge(report.agents, "plugins", (plugin) => plugin.id)).map((plugins) => {
    const [first] = plugins;
    if (plugins.length === 1 && first.again !== null) {
      const again = report.agents.some((found) => found.plugins.some((plugin) => plugin.id === first.id && plugin.again));
      return group(shortId(first.id), `on already in ${agentText(first.agents)}`, [
        pluginRow(first, false, true, null),
        pluginRow(first, true, again, repeat(first.id, !again)),
      ]);
    }
    const shared = plugins.length > 1 ? inTwoPlugins(plugins) : first.shared;
    const sub = `${plural(shared.length, "same skill")}${plugins.length > 1 ? "" : ` in ${and(first.others.map(shortId))}`}: ${and(shared)}`;
    return group(and(plugins.map((plugin) => shortId(plugin.id))), sub, plugins.map((plugin) => {
      const on = plugin.onIn.length > 0;
      return pluginRow(plugin, plugin.adds, on, (plugin.adds ? setAdd : setOff)(plugin.id, !on));
    }));
  });

  const skillsPage = () => skillGroups(merge(report.agents, "skills", (copy) => `${copy.name} ${copy.from} ${copy.adds}`)).map(([name, copies]) => {
    const sub = copies.every((copy) => copy.same) ? "the same text" : "different text";
    return group(name, `${copies.length} copies, ${sub}`, copies.map((copy) => {
      const free = copy.agents.filter((id) => !copy.lockedIn.includes(id));
      const on = free.length ? free.some((id) => copy.onIn.includes(id)) : copy.onIn.length > 0;
      const turnPlugin = async () => {
        const count = report.agents.flatMap((found) => found.plugins).find((plugin) => plugin.id === copy.plugin)?.skills ?? 1;
        if (on && !await askPluginOff({ name, kind: "skill", plugin: copy.from, place: "in this project", others: count - 1, ...manageOf(model, bodyOf().dir, copy.plugin) })) return;
        await (copy.adds ? setAdd : setOff)(copy.plugin, !on)();
      };
      const turn = copy.plugin ? turnPlugin : free.length ? setLoose(name, !on) : null;
      return row({
        name: copy.from, adds: copy.adds, off: !on, about: firstSentence(copy.about),
        type: badge(copy.plugin ? "in a plugin" : "single", "type"), from: copy.plugin ? copy.plugin.split("@")[1] : copy.from, cost: copy,
        control: turn ? sw(`${name} from ${copy.from}`, on, turn) : locked(`${agentText(copy.agents)} cannot turn off this copy in one project, because other projects use the same file.`),
      });
    }));
  });

  function draw() {
    const pages = { plugins: pluginsPage(), skills: skillsPage() };
    const open = pages[tab].length ? tab : pages.plugins.length ? "plugins" : "skills";
    const tabButton = (id, label) => el("button", { type: "button", className: `tab${id === open ? " active" : ""}`, ariaPressed: String(id === open), onclick: () => {
      tab = id;
      onTab(id);
      draw();
    } }, `${label} (${pages[id].length})`);
    keepFocus(box, () => box.replaceChildren(
      el("div", { className: "tabs", role: "group", ariaLabel: "Duplicates" }, tabButton("plugins", "Plugins"), tabButton("skills", "Skills")),
      failed,
      pages[open].length ? el("div", { className: "dupe-list" },
        el("div", { className: "dupe-row dupe-cols", ariaHidden: "true" }, el("span", {}, "Name"), el("span", {}, "Type"), el("span", {}, "Source"), el("span", {}, COST_LABEL), el("span", {})),
        ...pages[open]) : note(`No duplicate ${open === "plugins" ? "plugin" : "skill"}.`),
      el("p", { className: "dupe-left", role: "status" }, leftText(report.agents))));
  }
  draw();
  return box;
}
