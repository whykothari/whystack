import { el, icon, badge, loadBadge, getJson, postJson } from "./dom.js";
import { withMark } from "./marks.js";
import { markdown, withoutFrontmatter } from "./md.js";
import { skillLoad, OFF_TABLES, offLists } from "./model.js";
import { message, plural, say, skillHref, SHELF, usedText } from "./forms.js";
import { LOAD_TEXT, picked, ROUGH, skillKey, sortSkills, tokens, tokenText, usageCounts, usesBy, usesOf } from "./skillsarea.js";
import { fileMenu, fileTree } from "./skillpage.js";

const LOAD_WORDS = { auto: "loads by itself", call: "on call" };
function groupFacts(group) {
  const sameKind = group.length > 0 && group.every((s) => s.kind === group[0].kind);
  const loads = group.map((s) => skillLoad(s));
  const usualLoad = group.length > 2 ? [...new Set(loads)].sort((a, b) => loads.filter((l) => l === b).length - loads.filter((l) => l === a).length)[0] : null;
  const n = `${group.length} ${sameKind ? `${group[0].kind} ` : ""}${group.length === 1 ? "skill" : "skills"}`;
  return { sameKind, usualLoad, summary: `${n}${usualLoad ? `, ${LOAD_WORDS[usualLoad] ?? usualLoad} unless marked` : ""}` };
}
export function ownerSkills(skills, lists) {
  const { sameKind, usualLoad, summary } = groupFacts(skills);
  return [
    el("p", { className: "muted small-text" }, `${summary[0].toUpperCase()}${summary.slice(1)}.`),
    el("div", { className: "rows" }, ...skills.map((s) => skillRow(s, lists, { kindInHeading: sameKind, usualLoad }))),
  ];
}
export function offBadges(skill, lists) {
  return OFF_TABLES.filter(([table]) => lists[table].includes(skill.name))
    .map(([table]) => badge(table === "skills" ? "off" : `off in ${table.split(".")[0]}`, "warning"));
}
export const firstSentence = (text) => (text ?? "").trim().split(/(?<=\.)\s/)[0];
function skillRow(skill, lists, { kindInHeading = false, usualLoad = null } = {}) {
  const load = skillLoad(skill);
  const about = firstSentence(skill.description);
  return el("a", { className: "row skill-row", href: skillHref(skill), title: about },
    withMark(el("span", { className: "skill-text" },
      el("span", { className: "usage-name" }, skill.name),
      about ? el("span", { className: "skill-about" }, about) : null), skill.name, null, 24),
    el("span", { className: "badges" }, kindInHeading ? null : badge(skill.kind), load === usualLoad ? null : loadBadge(load), ...offBadges(skill, lists)));
}
export function askModal(title, body, buttons) {
  return new Promise((resolve) => {
    let answer = null;
    const dialog = el("dialog", { className: "app-modal ask-modal", ariaLabelledby: "ask-title" },
      el("h2", { id: "ask-title" }, title),
      ...body,
      el("div", { className: "button-row" }, ...buttons.map((b) => {
        const button = el("button", { type: "button", className: b.tone ?? "" }, b.label);
        button.onclick = () => {
          answer = b.value;
          dialog.close();
        };
        return button;
      })));
    dialog.addEventListener("close", () => {
      dialog.remove();
      resolve(answer);
    });
    dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
    document.body.append(dialog);
    dialog.showModal();
    dialog.querySelector("button").focus();
  });
}
export function askPluginOff({ name, kind, plugin, place, others = 0, stays = [], hint = "", href, verb = "Turn off" }) {
  const link = href ? el("a", { href, onclick: () => link.closest("dialog").close() }, `Manage the ${plugin} plugin yourself`) : null;
  const more = [others ? `${verb === "Remove" ? "This also removes" : "This also turns off"} its ${others === 1 ? "other skill" : `${others} other skills`}.` : "",
    stays.length ? `${new Intl.ListFormat("en").format(stays)} ${stays.length === 1 ? "stays" : "stay"} on.` : "", hint].filter(Boolean).join(" ");
  return askModal(`${verb} the ${plugin} plugin ${place}?`, [
    el("p", {}, `The ${plugin} plugin brings the ${name} ${kind}, so whystack ${verb === "Remove" ? "removes" : "turns off"} the full ${plugin} plugin.`),
    more ? el("p", {}, more) : "", link ? el("p", {}, link) : "",
  ], [{ label: "Cancel", value: false }, { label: `${verb} plugin`, value: true, tone: "danger" }]);
}
function pluginGroups(skills) {
  const groups = new Map();
  for (const skill of skills) {
    const source = skill.sources.find((s) => s.state === "on") ?? skill.sources.find((s) => s.state === "off") ?? skill.sources[0];
    const key = !source ? "Not found" : source.plugin ? source.plugin.split("@")[0] : `${source.agent} skill folder`;
    if (!groups.has(key)) groups.set(key, { name: key, where: source ? [source.agent, source.state].join(" · ") : "", skills: [] });
    groups.get(key).skills.push(skill.name);
  }
  return [...groups.values()].sort((a, b) => (a.name === "Not found") - (b.name === "Not found") || b.skills.length - a.skills.length);
}
export async function showSources(names, opener) {
  const list = el("div", { className: "plugin-groups" }, el("p", { className: "meta" }, "Reading the plugin folders."));
  const asked = askModal("Other plugins", [
    el("p", {}, "Manage these plugins in Codex or Claude. agents/stack.toml keeps their skills off."), list],
  [{ label: "Close", value: null }]);
  try {
    const data = await getJson(`api/skills/sources?names=${encodeURIComponent(names.join(","))}`);
    list.replaceChildren(...pluginGroups(data.skills).map((group) => el("details", { className: "plugin-group" },
      el("summary", {}, icon("chevron"), el("span", { className: "ask-name" }, group.name),
        el("span", { className: "ask-meta" }, [plural(group.skills.length, "skill"), group.where].filter(Boolean).join(" · "))),
      el("p", { className: "meta mono-list" }, group.skills.join(", ")))));
  } catch (error) {
    list.replaceChildren(el("p", { className: "meta" }, `Cannot read the plugins: ${error.message}`));
  }
  await asked;
  opener?.focus();
}
export function deleteSkills(skills, refresh, status, done) {
  return async (opener) => {
    const one = skills.length === 1;
    const sure = await askModal(one ? `Delete ${skills[0].name}?` : `Delete ${plural(skills.length, "skill")}?`,
      [el("p", {}, one ? "Are you sure you want to delete this skill?" : "Are you sure you want to delete these skills?"),
        skills.some((s) => s.owner === SHELF) ? el("p", { className: "meta" }, "Each mode that lists it loses it too.") : null,
        el("ul", { className: "ask-list" }, ...sortSkills(skills).map((s) => el("li", {}, el("span", { className: "ask-name" }, s.name),
          el("span", { className: "ask-meta" }, usageCounts ? `${s.ownerName} · ${plural(usesOf(s) ?? 0, "use")}` : s.ownerName))))],
      [{ label: "Cancel", value: false }, { label: "Delete", value: true, tone: "danger" }]);
    if (!sure) {
      opener?.focus();
      return;
    }
    try {
      for (const s of skills) {
        await postJson("api/stack/skill/delete", { owner: s.owner, name: s.name });
        picked.delete(skillKey(s));
      }
      done?.();
      await refresh(`Deleted ${one ? skills[0].name : plural(skills.length, "skill")}.`);
    } catch (error) {
      say(status, error.message, "warn");
    }
  };
}
function filePreview(skill, file, model) {
  const text = model.text.get(`${skill.folder}${file}`);
  if (text === undefined || text === null) return el("p", { className: "muted small-text" }, "This file has no preview. Open the full page to see it.");
  if (!/\.md$/i.test(file)) return el("pre", { className: "md-file" }, text);
  const nodes = markdown(file === "SKILL.md" ? withoutFrontmatter(text) : text);
  const plain = (t) => t.toLowerCase().replace(/[^a-z0-9]/g, "");
  const first = nodes[0];
  if (file === "SKILL.md" && /^H[1-3]$/.test(first?.tagName) && plain(first.textContent) === plain(skill.name)) nodes.shift();
  return el("div", { className: "md" }, ...nodes);
}
export function skillFacts(skill, model, text = model.text.get(`${skill.folder}SKILL.md`)) {
  const lazy = tokens(withoutFrontmatter(text));
  const auto = skill.claude === "auto" || skill.codex === "auto";
  const active = auto ? tokens(`${skill.name} ${skill.description}`) : 0;
  const counted = skill.by !== undefined;
  const uses = counted ? skill.by && Object.values(skill.by).reduce((sum, n) => sum + n, 0) : usesOf(skill);
  const by = Object.entries((counted ? skill.by : usesBy(skill)) ?? {}).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]);
  const agent = (id) => id[0].toUpperCase() + id.slice(1);
  const loads = skill.claude === skill.codex
    ? LOAD_TEXT[skill.claude] ?? skill.claude
    : [["Claude", skill.claude], ["Codex", skill.codex]].map(([name, load]) => `${LOAD_TEXT[load] ?? load} in ${name}`).join(", ");
  const whole = active + lazy || 1;
  return el("div", { className: "skill-facts" },
    el("div", { className: "cost-block", title: ROUGH },
      el("div", { className: "cost-head" }, el("span", {}, "Context cost"), el("span", { className: "cost-load", title: "Loads" }, loads)),
      el("div", { className: "cost-bar", ariaHidden: "true" },
        el("span", { className: "cost-on", style: `width: ${(active / whole) * 100}%` }),
        el("span", { className: "cost-use", style: `width: ${(lazy / whole) * 100}%` })),
      el("div", { className: "cost-legend" },
        el("span", {}, el("i", { className: "cost-on", ariaHidden: "true" }), `Always on ${tokenText(active)}`),
        el("span", {}, el("i", { className: "cost-use", ariaHidden: "true" }), `Per use ${tokenText(lazy)}`))),
    el("p", { className: "skill-facts-head" }, "Usage, 30 days"),
    usageTiles(uses, by, lazy, agent));
}
function usageTiles(uses, by, lazy, agent) {
  const tile = (value, label, title) => el("div", { className: "usage-tile", ...(title ? { title } : {}) }, el("strong", {}, value), el("span", {}, label));
  const tiles = el("div", { className: "usage-tiles" },
    tile(uses === null ? "…" : uses.toLocaleString(), uses === 1 ? "use" : "uses"),
    tile(uses === null ? "…" : tokenText(uses * lazy), "tokens", ROUGH));
  if (!uses) return el("div", { className: "usage-block" }, tiles, uses === null ? el("p", { className: "usage-none" }, "Counting.") : null);
  const share = (n) => `${(n / uses) * 100}%`;
  return el("div", { className: "usage-block" }, tiles,
    el("div", { className: "usage-split", ariaHidden: "true" }, ...by.map(([, n], i) => el("span", { className: `seg-${Math.min(i, 3)}`, style: `width: ${share(n)}` }))),
    el("ul", { className: "usage-legend", ariaLabel: "Uses by agent" }, ...by.map(([id, n], i) => el("li", {}, el("span", { className: `seg-${Math.min(i, 3)}`, ariaHidden: "true" }), `${agent(id)} ${n.toLocaleString()}`))));
}
function frontmatter(text) {
  const block = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text ?? "");
  const fields = {};
  let parent = null;
  for (const line of block ? block[1].split(/\r?\n/) : []) {
    const match = /^(\s*)([\w-]+):\s*(.*)$/.exec(line);
    if (!match) continue;
    const value = match[3].replace(/^["']|["']$/g, "");
    if (!match[1]) {
      parent = value ? null : match[2];
      fields[match[2]] = value || {};
    } else if (parent) fields[parent][match[2]] = value;
  }
  return fields;
}
function skillDetails(skill, model) {
  const fm = frontmatter(model.text.get(`${skill.folder}SKILL.md`));
  const meta = typeof fm.metadata === "object" ? fm.metadata : {};
  const licenseFile = skill.files.find((f) => /^LICEN[CS]E(\.|$)/i.test(f));
  const licenseText = licenseFile ? model.text.get(`${skill.folder}${licenseFile}`) ?? "" : "";
  const holder = /copyright\s+(?:\(c\)|©)?\s*(?:\d{4}(?:\s*[-–]\s*\d{4})?,?\s*)?(.+)/i.exec(licenseText)?.[1]?.trim();
  const text = (v) => (typeof v === "string" && v ? v : null);
  const updated = Math.max(0, ...skill.files.map((f) => model.times?.[`${skill.folder}${f}`] ?? 0));
  const rows = [
    ["Version", text(fm.version) ?? text(meta.version)],
    ["Author", text(fm.author) ?? text(meta.author) ?? holder],
    ["License", text(fm.license) ?? (licenseText.split("\n")[0].replace(/\s+license$/i, "").trim() || null)],
    ["Compatibility", text(fm.compatibility)],
    ["Allowed tools", text(fm["allowed-tools"])],
    ["Updated", updated ? new Date(updated * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }) : null],
    ["Model", text(fm.model)],
    ["Arguments", text(fm["argument-hint"])],
    ...(skill.facts ?? [skill.owner === SHELF ? ["Used by", usedText(skill)] : ["Source", skill.owner]]),
  ].filter(([, v]) => v);
  return el("dl", { className: "overview-source" }, ...rows.map(([k, v]) => el("div", {}, el("dt", {}, k), el("dd", {}, v))));
}
function skillOverview(skill, model, lists) {
  const off = offBadges(skill, lists);
  return el("div", { className: "skill-overview" },
    el("div", { className: "overview-main" },
      el("p", { className: "skill-panel-about" }, skill.description || "No description.")),
    el("div", { className: "overview-side" },
      off.length ? el("div", { className: "badges" }, ...off) : null,
      skillFacts(skill, model),
      skillDetails(skill, model)));
}
export function skillPanel(skill, model, refresh, hide) {
  const lists = offLists(model);
  const status = message();
  const body = el("div", { className: "skill-preview" });
  const tree = el("nav", { className: "panel-tree", ariaLabel: `Files in ${skill.name}` });
  const filePick = el("button", { type: "button", className: "skill-file-pick", ariaHaspopup: "true", ariaExpanded: "false" });
  const menuHolder = el("div", { className: "file-menu-holder" });
  const showFile = (file) => {
    body.classList.toggle("on-file", Boolean(file));
    body.replaceChildren(file ? filePreview(skill, file, model) : skillOverview(skill, model, lists));
    tree.replaceChildren(fileTree(skill, file ?? "", 1, showFile, true));
    tree.closest(".tree-tr")?.previousElementSibling?.classList.toggle("on-file", Boolean(file));
    const fromMenu = menuHolder.contains(document.activeElement);
    menuHolder.replaceChildren(fileMenu(skill, file ?? "", filePick, showFile));
    filePick.ariaLabel = `${file ? `File: ${file}` : "Overview"}. Choose a file`;
    filePick.replaceChildren(icon(file ? "file" : "info"), el("span", {}, file ?? "Overview"), icon("chevron"));
    filePick.ariaExpanded = "false";
    if (fromMenu) filePick.focus();
  };
  showFile(null);
  const del = deleteSkills([skill], refresh, status, hide);
  const edit = el("a", { className: "icon-button", href: skillHref(skill), ariaLabel: `Edit ${skill.name}`, title: "Edit" }, icon("pencil"));
  const remove = el("button", { type: "button", className: "icon-button danger-icon", ariaLabel: `Delete ${skill.name}`, title: "Delete" }, icon("trash"));
  remove.onclick = () => del(remove);
  return {
    tools: [edit, remove],
    body: [status, filePick, menuHolder, body],
    tree,
  };
}
