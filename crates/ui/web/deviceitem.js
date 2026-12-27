import { el, icon, badge, getJson, keepFocus, postJson, toast } from "./dom.js";
import { allHooks } from "./sources.js";
import { mark, withMark } from "./marks.js";
import { fileBox } from "./rolefiles.js";
import { coloredText } from "./highlight.js";
import { markdown, withoutFrontmatter } from "./md.js";
import { ROUGH, tokenText } from "./skillsarea.js";
import { hookDetail } from "./hookdetail.js";
import { prepareAll } from "./hooks.js";
import { deviceNeeds, needRow, note } from "./deviceneeds.js";
import { deviceSplit } from "./devicesplit.js";
import { at, isOn, withTwins } from "./deviceitems.js";

const head = (item, open) => el("div", { className: "device-item-head" },
  mark(item.name, null, 32), el("h2", {}, item.name), badge(item.source, "type"),
  item.inStack && open.href ? el("a", { className: "button quiet", href: open.href }, icon("link"), open.label) : "");

const agentsOf = (data, item) => data.agents.filter((a) => item.agents[a.id]);
const missing = (text) => el("div", { className: "split-detail" }, note(text, "warn"));

function pluginPanel({ data, reload }, plugin, needs) {
  const flip = (agent, on) => {
    const button = el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: `${plugin.name} in ${agent.name}`, title: "On means on in every project, unless a project turns it off", dataset: { focusKey: `device-plugin-${agent.id}` } });
    button.onclick = async () => {
      if (button.ariaDisabled === "true") return;
      button.ariaDisabled = "true";
      try {
        await postJson("api/device/plugin", { agent: agent.id, id: plugin.id, on: !on });
        await reload();
        toast(`Turned ${on ? "off" : "on"} ${plugin.name} in ${agent.name}.`);
      } catch (error) {
        button.ariaDisabled = "false";
        toast(error.message);
      }
    };
    return button;
  };
  const rows = agentsOf(data, plugin).flatMap((agent) => {
    const on = plugin.agents[agent.id] === "on";
    const end = agent.connected ? (agent.switchesPlugins ? flip(agent, on) : "") : el("a", { className: "small-text", href: `#/providers/${encodeURIComponent(agent.company)}` }, "Connect on Providers");
    return [
      el("div", { className: "device-line", role: "listitem" }, withMark(el("span", { className: "role-name" }, agent.name), agent.name, null, 24), end),
      ...(on ? needs.needsOf(agent, plugin).map(needRow) : []),
    ];
  });
  return el("div", { className: "split-detail agent-panel" },
    head(plugin, { href: `#/plugins/${encodeURIComponent(plugin.name)}`, label: "Open plugin" }),
    el("div", { className: "agent-lists", role: "list", ariaLabel: `Agents for ${plugin.name}` }, ...rows),
    ...needs.failed(),
    needs.reading() ? el("p", { className: "muted small-text", role: "status" }, "Checking…") : "");
}

function readOnlyFiles(skill, read) {
  const files = new Map(read.files.map((file) => [file.path, file.text]));
  const view = (rel) => {
    const text = files.get(rel);
    const shown = text === null ? el("p", { className: "muted explorer-note" }, "whystack can’t show this file. It’s too large, or whystack can’t read its format.")
      : rel.endsWith(".md") ? el("div", { className: "md editor-preview" }, ...markdown(withoutFrontmatter(text)))
        : coloredText(text || "(empty)", rel, { className: "explorer-text" });
    return el("div", {}, el("div", { className: "explorer-path" }, el("span", {}, `${skill.path}/${rel}`)), shown);
  };
  return fileBox({ text: new Map() }, `device-skill/${skill.path}/`, skill.name, () => {}, { root: skill.name, more: [...files.keys()], start: "SKILL.md", view });
}

function skillHref(model, name) {
  if (model?.shelfSkills.some((s) => s.name === name)) return `#/skills/${encodeURIComponent(name)}`;
  const tool = model?.tools.find((t) => t.skills.some((s) => s.name === name));
  return tool ? `#/skills/plugins/${encodeURIComponent(tool.name)}/${encodeURIComponent(name)}` : null;
}

function skillPanel({ data, model, refresh }, skill) {
  const fact = (label, value, title = "") => el("div", { className: "fact", title }, el("span", { className: "meta" }, label), el("span", {}, value));
  const files = el("div", { className: "device-files-tab" });
  const base = `skills/${skill.name}/`;
  if (skill.inStack && model?.text.has(`${base}SKILL.md`)) files.append(...fileBox(model, base, skill.name, refresh, { root: skill.name, start: "SKILL.md" }));
  else {
    files.append(note("Reading the skill."));
    getJson(`api/device/skill?path=${encodeURIComponent(skill.path)}`).then(
      (read) => files.replaceChildren(...readOnlyFiles(skill, read)),
      (error) => files.replaceChildren(note(error.message, "warn")));
  }
  return el("div", { className: "split-detail agent-panel" },
    head(skill, { href: skillHref(model, skill.name), label: "Open skill" }),
    el("div", { className: "fact-columns" },
      fact("Active tokens", tokenText(skill.active), ROUGH),
      fact("Lazy tokens", tokenText(skill.lazy), ROUGH),
      fact("Agents", agentsOf(data, skill).map((a) => a.name).join(", "))),
    files);
}

const inRail = (tab, items, names) => withTwins(items, names).sort((a, b) => a.name.localeCompare(b.name)).map((item) => ({ key: item.key, name: item.name, twin: item.twin, href: at(tab, item.key) }));

function hooksSplit({ id, sub, model, refresh, reload }) {
  const holder = el("div", {}, el("p", { className: "muted", role: "status" }, "Reading hooks."));
  allHooks.get().then((found) => {
    const items = prepareAll(found).filter((h) => h.source !== "project");
    const context = { model, refresh, agents: found.agents, base: "#/devices/hooks/at/", home: "#/devices/hooks", done: async (result) => {
      toast(result.next || "Saved hook changes.");
      const next = result.gone ? "#/devices/hooks" : result.id && result.id !== id ? at("hooks", result.id) : null;
      await reload();
      if (next) location.hash = next;
    } };
    const rail = items.map((h) => ({ key: h.id, name: h.name, twin: h.twin, href: at("hooks", h.id) })).sort((a, b) => a.name.localeCompare(b.name));
    holder.replaceChildren(deviceSplit("hooks", rail, id, hookDetail(context, items.find((h) => h.id === id), id, sub)));
  }).catch((error) => {
    allHooks.forget();
    holder.replaceChildren(note(error.message, "warn"));
  });
  return holder;
}

function pluginsSplit(page, names) {
  const { data, id, reload } = page;
  const plugin = data.plugins.find((p) => p.id === id);
  const items = data.plugins.filter((p) => isOn(p) || p === plugin).map((p) => ({ ...p, key: p.id }));
  const holder = el("div", {});
  const draw = () => keepFocus(holder, () => holder.replaceChildren(deviceSplit("plugins", inRail("plugins", items, names), id,
    plugin ? pluginPanel(page, plugin, needs) : missing("This plugin isn’t on this Mac."))));
  const needs = deviceNeeds(holder, reload, draw);
  draw();
  needs.start();
  return holder;
}

export function itemSplit(page) {
  const { data, tab, id } = page;
  const names = new Map(data.agents.map((a) => [a.id, a.name]));
  if (tab === "hooks") return [hooksSplit(page)];
  if (tab === "plugins") return [pluginsSplit(page, names)];
  const skill = data.skills.find((s) => s.path === id);
  return [deviceSplit("skills", inRail("skills", data.skills.map((s) => ({ ...s, key: s.path })), names), id,
    skill ? skillPanel(page, skill) : missing("This skill isn’t on this Mac."))];
}
