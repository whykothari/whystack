import { el, icon, badge, keepFocus, announce } from "./dom.js";
import { findAll } from "./search.js";
import { skillLoad, OFF_TABLES, offLists } from "./model.js";
import { readUsage, readUsageAgain } from "./manage.js";
import { allSkills, message, plural, say, SHELF } from "./forms.js";
import { deleteSkills, firstSentence, offBadges, showSources, skillPanel } from "./skillrows.js";
import { addSkillModal } from "./skillpage.js";
import { marketModal } from "./serveradd.js";
import { mark } from "./marks.js";

let skillQuery = "";
let skillSort = null;
const NAME_FIRST = { key: "name", dir: 1 };
let panelKey = null;
let reopenKey = null;
export const reopenLater = (key) => {
  reopenKey = key;
};
let panelTree = null;
const treeRow = () => el("tr", { className: "tree-tr" }, el("td", {}, panelTree));
export const openFolders = new Set();
let checkBefore = null;
let skillChanges = { added: new Set(), changed: new Set() };
function skillPrints(model) {
  return new Map(allSkills(model).map((s) => [skillKey(s), [...s.files, ...s.files.map((f) => model.text.get(`${s.folder}${f}`) ?? "")].join("\0")]));
}
function changeSummary(before, after) {
  const added = new Set([...after.keys()].filter((key) => !before.has(key)));
  const changed = new Set([...after.keys()].filter((key) => before.has(key) && before.get(key) !== after.get(key)));
  const removed = [...before.keys()].filter((key) => !after.has(key)).length;
  const parts = [added.size ? `${added.size} new` : "", changed.size ? `${changed.size} changed` : "", removed ? `${removed} removed` : ""].filter(Boolean);
  return { added, changed, quiet: !parts.length, text: parts.length ? `${plural(added.size + changed.size + removed, "skill")}: ${parts.join(", ")}.` : "No skill changes." };
}
export const picked = new Set();
export const skillKey = (skill) => `${skill.owner}/${skill.name}`;
export const LOAD_TEXT = { auto: "Auto", call: "Manual", mixed: "Mixed" };
const LOAD_LONG = { auto: "Auto, starts by itself", call: "Manual, starts when you call it" };
export let usageCounts = null;
let usageFailed = false;
function countsOf(data) {
  const counts = new Map(data.skills.map((s) => [`${s.kind}s/${s.owner}/${s.name}`, s]));
  for (const s of data.skills) if (s.kind === "role") counts.set(`${SHELF}/${s.name}`, s);
  return counts;
}
export function readCounts(redraw) {
  if (usageCounts || usageFailed) return;
  readUsage().then((data) => {
    usageCounts = countsOf(data);
    redraw();
  }, () => {
    usageFailed = true;
    redraw();
  });
}
export const usesOf = (skill) => usageCounts?.get(skillKey(skill))?.total ?? (usageCounts ? 0 : null);
export const usesBy = (skill) => usageCounts?.get(skillKey(skill))?.by ?? {};
export const tokens = (text) => Math.round((text ?? "").length / 4);
export const tokenText = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e4 ? `${Math.round(n / 1e3)}k` : n.toLocaleString());
export const ROUGH = "Rough estimate (bytes ÷ 4). Varies by model.";
const usesText = (skill) => (usageCounts ? String(usesOf(skill) ?? 0) : "–");
const SORTS = {
  name: { label: "Name", value: (s) => s.name, first: 1 },
  load: { label: "Starts", value: (s) => LOAD_TEXT[skillLoad(s)] ?? "", first: 1 },
  uses: { label: "Uses", value: (s) => usesOf(s) ?? -1, first: -1 },
};
export function sortSkills(list) {
  const sort = skillSort ?? NAME_FIRST;
  const { value } = SORTS[sort.key];
  return [...list].sort((a, b) => {
    const [x, y] = [value(a), value(b)];
    const order = typeof x === "number" ? x - y : x.localeCompare(y);
    return order * sort.dir || a.name.localeCompare(b.name);
  });
}
function skillTable(list, show, redraw, label, offTags = () => []) {
  const most = Math.max(1, ...list.map((s) => usesOf(s) ?? 0));
  const head = (key) => {
    const sort = skillSort ?? NAME_FIRST;
    const on = sort.key === key;
    const button = el("button", { type: "button", className: "sort" }, SORTS[key].label, icon(on ? (sort.dir > 0 ? "sortUp" : "sortDown") : "sortBoth"));
    button.title = `Sort by ${SORTS[key].label.toLowerCase()}`;
    button.onclick = () => {
      skillSort = on ? { key, dir: -sort.dir } : { key, dir: SORTS[key].first };
      redraw();
    };
    return el("th", { scope: "col", className: `col-${key}`, ariaSort: on ? (sort.dir > 0 ? "ascending" : "descending") : null }, button);
  };
  const all = el("input", { type: "checkbox", ariaLabel: `Pick all ${label}` });
  all.checked = list.length > 0 && list.every((s) => picked.has(skillKey(s)));
  all.onchange = () => {
    list.forEach((s) => (all.checked ? picked.add(skillKey(s)) : picked.delete(skillKey(s))));
    redraw();
  };
  return el("table", { className: "skill-table" },
    el("caption", { className: "visually-hidden" }, label),
    el("thead", {}, el("tr", {}, el("th", { scope: "col", className: "col-pick" }, el("label", { className: "pick-hit" }, all)), head("name"), head("load"), head("uses"))),
    el("tbody", {}, ...list.map((skill) => {
      const key = skillKey(skill);
      const box = el("input", { type: "checkbox", checked: picked.has(key), ariaLabel: `Pick ${skill.name}` });
      box.onchange = () => {
        if (box.checked) picked.add(key);
        else picked.delete(key);
        redraw();
      };
      const open = el("button", { type: "button", className: "skill-open", ariaExpanded: String(panelKey === key), ariaControls: "skill-detail" }, icon("chevron"), mark(skill.name, null, 24), skill.name);
      open.dataset.focusKey = `skill:${key}`;
      open.onclick = () => show(skill);
      const row = el("tr", { className: panelKey === key ? "open" : "" },
        el("td", { className: "col-pick" }, el("label", { className: "pick-hit" }, box)),
        el("td", { className: "col-name" }, open, ...offTags(skill), el("span", { className: "skill-about" }, firstSentence(skill.description))),
        el("td", { className: "col-load" }, LOAD_TEXT[skillLoad(skill)] ?? skillLoad(skill)),
        el("td", { className: "col-uses" }, el("span", { className: "use-bar", ariaHidden: "true", style: `--share: ${((usesOf(skill) ?? 0) / most) * 100}%` }), usesText(skill)));
      row.dataset.key = key;
      row.onclick = (event) => {
        if (!event.target.closest("input, button, a, label")) open.click();
      };
      return panelKey === key && panelTree ? [row, treeRow()] : row;
    }).flat()));
}
export function skillsArea(model, refresh) {
  const skills = allSkills(model);
  const lists = offLists(model);
  const known = new Set(skills.map(skillKey));
  [...picked].forEach((key) => known.has(key) || picked.delete(key));
  const search = el("input", { type: "search", value: skillQuery, placeholder: "Find by name or description", ariaLabel: "Find a skill", className: "search", spellcheck: false });
  const holder = el("div", { className: "skill-list" });
  const offTags = (skill) => [
    ...(skillChanges.added.has(skillKey(skill)) ? [badge("new", "on")] : skillChanges.changed.has(skillKey(skill)) ? [badge("changed", "on")] : []),
    ...offBadges(skill, lists)];
  const checked = checkBefore && changeSummary(checkBefore, skillPrints(model));
  if (checked) {
    skillChanges = checked;
    checkBefore = null;
  }
  const add = el("button", { type: "button", className: "icon-button", ariaLabel: "Add a skill", title: "Add a skill" }, icon("plus"));
  add.onclick = () => marketModal({ title: "Add a skill", tab: "skill", refresh, extra: (done) => el("button", { type: "button", onclick: () => {
    done();
    addSkillModal(model, refresh, add);
  } }, icon("plus"), "New skill") });
  const check = el("button", { type: "button", className: "icon-button skill-check", ariaLabel: "Check for skill changes", title: "Check for skill changes" }, icon("sync"));
  check.onclick = async () => {
    check.classList.add("busy");
    check.disabled = true;
    checkBefore = skillPrints(model);
    await readUsageAgain().then((data) => {
      usageCounts = countsOf(data);
    }, () => {});
    try {
      await refresh();
    } catch (error) {
      checkBefore = null;
      check.classList.remove("busy");
      check.disabled = false;
      say(status, `Cannot read the skills again: ${error.message}`, "warn");
    }
  };
  const offOther = [...new Set(Object.values(lists).flat())]
    .filter((name) => !skills.some((s) => s.name === name))
    .map((name) => [name, lists.skills.includes(name) ? "" : `off in ${OFF_TABLES.filter(([t]) => lists[t].includes(name)).map(([t]) => t[0].toUpperCase() + t.slice(1).split(".")[0]).join(", ")}`]);
  const count = el("p", { className: "visually-hidden", role: "status" });
  const status = message();
  const detail = el("section", { id: "skill-detail", className: "skill-detail", hidden: true, ariaLabelledby: "skill-detail-title" });
  const split = el("div", { className: "skill-split" }, el("div", { className: "skill-list-col" }, count, holder), detail);
  const hide = () => {
    const key = panelKey;
    panelKey = null;
    panelTree = null;
    holder.querySelectorAll(".tree-tr").forEach((tr) => tr.remove());
    holder.querySelectorAll("tr.on-file").forEach((tr) => tr.classList.remove("on-file"));
    detail.hidden = true;
    split.classList.remove("open");
    holder.querySelectorAll("tr.open").forEach((tr) => tr.classList.remove("open"));
    holder.querySelectorAll(".skill-open").forEach((b) => b.setAttribute("aria-expanded", "false"));
    const back = key && holder.querySelector(`[data-focus-key="${CSS.escape(`skill:${key}`)}"]`);
    (back ?? search).focus();
  };
  const show = (skill, focus = true) => {
    panelKey = skillKey(skill);
    const title = el("h2", { id: "skill-detail-title", tabIndex: -1 }, el("span", { className: "skill-crumb", ariaHidden: "true" }, "/ "), mark(skill.name, null, 28), skill.name);
    const back = el("button", { type: "button", className: "skill-back", title: "Back to Skills" }, icon("chevronLeft"), el("span", {}, "Skills"));
    const close = el("button", { type: "button", className: "icon-button skill-close", ariaLabel: `Close ${skill.name}`, title: "Close (Esc)" }, icon("close"));
    back.onclick = hide;
    close.onclick = hide;
    const panel = skillPanel(skill, model, refresh, hide);
    detail.replaceChildren(el("div", { className: "skill-detail-head" }, el("div", { className: "skill-title" }, back, title), el("div", { className: "skill-tools" }, ...panel.tools, close)), ...panel.body.filter(Boolean));
    panelTree = panel.tree;
    holder.querySelectorAll(".tree-tr").forEach((tr) => tr.remove());
    holder.querySelectorAll("tr.on-file").forEach((tr) => tr.classList.remove("on-file"));
    if (panelTree) holder.querySelector(`tr[data-key="${CSS.escape(panelKey)}"]`)?.after(treeRow());
    detail.onkeydown = (event) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        hide();
      }
    };
    detail.hidden = false;
    split.classList.add("open");
    holder.querySelectorAll("tr[data-key]").forEach((tr) => {
      tr.classList.toggle("open", tr.dataset.key === panelKey);
      tr.querySelector(".skill-open")?.setAttribute("aria-expanded", String(tr.dataset.key === panelKey));
    });
    detail.scrollTop = 0;
    if (focus) title.focus({ preventScroll: true });
  };
  const fill = () => {
    const q = skillQuery.trim();
    const found = findAll(skills, q, (s) => ({ name: s.name, text: `${s.ownerName} ${s.description}` }));
    const sorted = q && !skillSort ? found : sortSkills(found);
    const chosen = skills.filter((s) => picked.has(skillKey(s)));
    const del = deleteSkills(chosen, refresh, status);
    const delButton = el("button", { type: "button", className: "danger" }, "Delete");
    delButton.onclick = () => del(delButton);
    const clear = el("button", { type: "button", className: "link-button" }, "Clear");
    clear.onclick = () => {
      picked.clear();
      fill();
    };
    const sources = el("button", { type: "button", className: "link-button", ariaHaspopup: "dialog", title: "See the plugins" }, `${plural(offOther.length, "skill")} from other plugins ${offOther.length === 1 ? "is" : "are"} off.`, icon("chevron"));
    sources.onclick = () => showSources(offOther.map(([name]) => name), sources);
    const external = el("p", { className: "meta skill-external" },
      q ? `${found.length} of ${plural(skills.length, "skill")} shown.` : `${plural(skills.length, "skill")} in the stack.`,
      offOther.length ? " " : null,
      offOther.length ? sources : null);
    keepFocus(holder, () => holder.replaceChildren(...[
      chosen.length ? el("div", { className: "bulk-bar", role: "region", ariaLabel: "Picked skills" },
        el("span", {}, `${plural(chosen.length, "skill")} picked`), delButton, clear) : null,
      status,
      sorted.length ? skillTable(sorted, show, fill, "Skills", offTags) : el("p", { className: "muted" }, q ? "No skill matches." : "No skills yet."),
      external].filter(Boolean)));
    count.textContent = q ? `${found.length} of ${skills.length} skills shown.` : count.textContent && `All ${skills.length} skills shown.`;
  };
  search.oninput = () => {
    skillQuery = search.value;
    fill();
  };
  panelKey = null;
  fill();
  if (checked?.quiet) announce(checked.text);
  else if (checked) say(status, checked.text);
  readCounts(() => holder.isConnected && fill());
  const reopen = reopenKey && skills.find((s) => skillKey(s) === reopenKey);
  reopenKey = null;
  if (reopen) show(reopen);
  return [
    el("div", { className: "skill-head" },
      el("h1", {}, "Skills"),
      el("div", { className: "button-row" }, search, check, add)),
    split,
  ];
}
