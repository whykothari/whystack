import { el, icon, postJson } from "./dom.js";
import { modesOf } from "./modes.js";
import { copyEntry, registryChoices } from "./registries.js";
import { addMenu } from "./rolelists.js";
import { addServers } from "./serveradd.js";
import { addSkillModal } from "./skillpage.js";
import { askModal } from "./skillrows.js";
import { readPlugins } from "./toolswitch.js";
import { firstSentence, takenNames } from "./wizardparts.js";

const PROJECT = "project";
const MODE = "mode";

async function askPlace(name, project, mode) {
  if (!mode) return PROJECT;
  return askModal(`Where do you want ${name}?`, [
    el("p", {}, `${project.name} uses the ${mode.name} mode. The mode adds it to each project that uses the mode.`),
  ], [{ label: "Cancel", value: null }, { label: "Only this project", value: PROJECT }, { label: `The ${mode.name} mode`, value: MODE, tone: "primary" }]);
}

const modeOf = (model, project) => modesOf(model).find((mode) => mode.name === project.mode) ?? null;

async function useAgain(project) {
  const { codex } = (await readPlugins(project.dir, true)).agents;
  const result = await postJson("api/use", { dir: project.dir, role: project.mode, trustCodex: Boolean(codex?.trusted) });
  if (!result.ok) throw new Error(`The ${project.mode} mode has the change, but ${project.name} does not have it yet. To finish, pick the mode again in Overview.`);
}

function adder(what, project, options, pick, create, more) {
  const [opener, menu] = addMenu(`Add ${what} to ${project.name}`, options, pick, create, more);
  opener.className = "plugin-add";
  opener.replaceChildren(icon("plus"), `Add ${what}`);
  return [opener, menu];
}

export function skillAdder(project, model, refreshModel, { turnOn, failed }) {
  const mode = modeOf(model, project);
  const roles = new Set(modesOf(model).map((m) => m.name));
  const options = [];
  const taken = new Set();
  const add = async (name) => {
    try {
      const place = await askPlace(name, project, mode);
      if (!place) return;
      if (place === MODE) {
        await postJson("api/stack/role/list", { role: mode.role.name, mode: mode.name, key: "skills", names: [...mode.skills, name] });
        const copied = await postJson("api/stack/refresh", { modes: [mode.name] });
        if (copied.ok === false) throw new Error(copied.output || "whystack did not copy the skill.");
        await useAgain(project);
      } else {
        await postJson("api/project/skill/add", { dir: project.dir, name });
      }
      await refreshModel(`Added ${name} to ${place === MODE ? `the ${mode.name} mode` : project.name}.`);
    } catch (error) {
      failed(error);
    }
  };
  const pick = async (name, entry) => {
    if (entry?.off) return turnOn(entry.off);
    try {
      if (entry?.registry && !await copyEntry(entry)) return;
      await add(name);
    } catch (error) {
      failed(error);
    }
  };
  const nodes = adder("skills", project, options, pick, [
    { label: "Add your own skill", onclick: () => addSkillModal(model, refreshModel, nodes[0], add) },
    { label: "Browse the marketplace", href: "#/marketplace" },
  ], async () => (await registryChoices("skill")).filter((entry) => !taken.has(entry.name) && !roles.has(entry.name) && !model.shelfSkills.some((s) => s.name === entry.name)));
  const setOff = (names, off) => {
    taken.clear();
    for (const name of names) taken.add(name);
    const gone = new Set(off.map((entry) => entry.name));
    options.splice(0, options.length, ...off, ...model.shelfSkills.filter((s) => !taken.has(s.name) && !gone.has(s.name) && !roles.has(s.name)).map((s) => ({ name: s.name, about: firstSentence(s.description) })));
  };
  return { nodes, setOff };
}

export const connected = (project, data) => Object.keys(data.agents).filter((id) => data.agents[id].found && project.agents.some((a) => a.id === id));

async function addPlugin(project, mode, name) {
  const place = await askPlace(name, project, mode);
  if (!place) return null;
  const data = await readPlugins(project.dir, true);
  const row = data.tools.find((tool) => tool.name === name);
  for (const agent of connected(project, data).filter((id) => data.agents[id].eachProject && !data.agents[id].homeNote && !row?.[id].added && !row?.[id].unreadable)) {
    await postJson("api/plugins/set", { agent, what: "mac", tool: name, on: true });
  }
  if (place === MODE) {
    await postJson("api/stack/role/tools", { role: mode.role.name, mode: mode.name, tools: [...mode.tools, name], also: [] });
    await useAgain(project);
  }
  return place;
}

export function pluginAdder(project, model, refreshModel, { turnOn, added, failed }) {
  const mode = modeOf(model, project);
  const options = [];
  let known = new Set();
  const isNew = (name) => !known.has(name);
  const pick = async (name, entry) => {
    if (entry?.off) return turnOn(entry.off);
    const plugin = entry?.from ?? name;
    try {
      if (entry?.registry && !await copyEntry({ ...entry, kind: entry.from ? "plugin" : entry.kind, name: plugin })) return;
      const place = await addPlugin(project, mode, plugin);
      if (place === PROJECT) {
        const data = await readPlugins(project.dir, true);
        const row = data.tools.find((tool) => tool.name === plugin);
        await added(`${plugin}@${data.marketplace}`, connected(project, data).filter((id) => data.agents[id].project && row?.[id].canEnable));
      }
      if (place && (place === MODE || entry?.registry)) await refreshModel(`Added ${plugin} to ${place === MODE ? `the ${mode.name} mode` : project.name}.`);
    } catch (error) {
      failed(error);
    }
  };
  const addNew = async (picked) => {
    try {
      const result = await postJson("api/stack/role/servers", {
        role: mode.role.name, mode: mode.name,
        servers: picked.map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: s.secrets ?? {} })),
      });
      await useAgain(project);
      await refreshModel([`Added ${picked.map((s) => s.name).join(", ")} to the ${mode.name} mode.`, ...(result.warnings ?? [])].join(" "));
    } catch (error) {
      failed(error);
    }
  };
  const names = takenNames(model, modesOf(model));
  const newServer = () => addServers({ name: `the ${mode.name} mode`, refresh: refreshModel, onAdd: addNew, onPlugin: (name) => pick(name), taken: (name) => names.has(name) });
  const nodes = adder("plugins", project, options, pick, [
    { label: "Create a new plugin", href: "#/plugins/new" },
    mode && { label: "Add a new MCP server", onclick: newServer },
  ], async () => (await Promise.all([registryChoices("plugin"), registryChoices("mcp")])).flat()
    .filter((entry) => !entry.marketplace && isNew(entry.from ?? entry.name) && !model.tools.some((tool) => tool.name === (entry.from ?? entry.name))));
  const setOff = (entries, data) => {
    known = new Set(entries.map((entry) => entry.name));
    const aboutOf = (name) => firstSentence(model.tools.find((tool) => tool.name === name)?.description);
    const more = (data?.tools ?? []).filter((tool) => isNew(tool.name))
      .map((tool) => ({ name: tool.name, about: aboutOf(tool.name) }));
    options.splice(0, options.length, ...[...entries.filter((entry) => entry.off).map((entry) => ({ name: entry.name, about: aboutOf(entry.name) || entry.about, off: entry })), ...more]
      .sort((a, b) => a.name.localeCompare(b.name)));
  };
  return { nodes, setOff };
}
