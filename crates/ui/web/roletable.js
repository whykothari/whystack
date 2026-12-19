import { el, icon, badge } from "./dom.js";
import { withMark } from "./marks.js";
import { staleRoles } from "./edit.js";
import { openPickMode } from "./pickmode.js";
import { subRolesOf, modeHref } from "./modes.js";
import { firstSentence } from "./wizardparts.js";
import { readProjects } from "./rolefiles.js";
import { sortHeads, sortBy } from "./sortcol.js";

const skillTotal = (modes, mode) => new Set([...(modes.find((m) => m.name === "core")?.skills ?? []), ...mode.skills]).size;
const pluginTotal = (mode) => new Set([...mode.tools, ...mode.plugins]).size;
const aboutOf = (mode) => {
  const text = firstSentence(mode.description).replace(/^The [\w-]+ role:\s*/i, "");
  return text.charAt(0).toUpperCase() + text.slice(1);
};

function rowMenu(model, mode) {
  const opener = el("button", { type: "button", className: "icon-button role-more", ariaLabel: `More for ${mode.name}`, title: "More", ariaHaspopup: "menu", ariaExpanded: "false" }, icon("more"));
  const item = (label, action) => {
    const node = typeof action === "string"
      ? el("a", { className: "role-menu-item", role: "menuitem", href: action }, label)
      : el("button", { type: "button", className: "role-menu-item", role: "menuitem", onclick: action }, label);
    return node;
  };
  const menu = el("div", { className: "role-menu", popover: "auto", role: "menu", ariaLabel: `Actions for ${mode.name}` },
    item("Open", modeHref(mode.name)),
    mode.parent ? null : item("New sub-role", `#/roles/new/${encodeURIComponent(mode.name)}`),
    item("Edit file", modeHref(mode.name, "files")),
    item("Use on a project", () => {
      menu.hidePopover();
      openPickMode(model, null, null, mode.name);
    }));
  menu.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    const box = opener.getBoundingClientRect();
    menu.style.setProperty("top", `${Math.round(box.bottom + 4)}px`);
    menu.style.setProperty("left", `${Math.round(box.right - 180)}px`);
  });
  menu.addEventListener("toggle", (event) => {
    opener.ariaExpanded = String(event.newState === "open");
    if (event.newState === "open") menu.querySelector(".role-menu-item")?.focus();
  });
  menu.addEventListener("click", (event) => event.target.closest("a") && menu.hidePopover());
  menu.addEventListener("keydown", (event) => {
    const items = [...menu.querySelectorAll(".role-menu-item")];
    const at = items.indexOf(document.activeElement);
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      menu.hidePopover();
      opener.focus();
    }
  });
  opener.popoverTargetElement = menu;
  return [opener, menu];
}

const roleSort = { key: "name", dir: 1 };

function roleList(model, modes) {
  const core = modes.find((m) => m.name === "core");
  const roles = modes.filter((m) => !m.parent && m.name !== "core");
  const counts = new Map();
  let failed = false;
  let stale = [];
  const columns = [
    { key: "name", label: "Mode", value: (m) => m.name },
    { key: "projects", label: "Projects", num: true, first: -1, value: (m) => counts.get(m.name) ?? -1 },
    { key: "plugins", label: "Plugins", num: true, first: -1, value: pluginTotal },
    { key: "skills", label: "Skills", num: true, first: -1, value: (m) => skillTotal(modes, m) },
  ];
  const num = (label, text) => {
    const none = text === "–";
    return el("span", { className: `role-num${text === "0" || none ? " zero" : ""}` },
      el("span", { className: "visually-hidden" }, `${label}: ${none ? "none" : ""}`),
      el("span", { className: "role-value", ariaHidden: none ? "true" : null }, text));
  };
  const projectText = (mode) => {
    if (mode.name === "core") return "all";
    if (failed) return "?";
    return counts.has(mode.name) ? String(counts.get(mode.name)) : "…";
  };
  const row = (mode, kind) => {
    const isCore = mode.name === "core";
    const item = el("div", { className: `role-row ${kind}`, role: "listitem" },
      withMark(el("span", { className: "role-name" },
        el("span", { className: "role-line" },
          el("a", { className: "role-open", href: modeHref(mode.name) },
            ...(mode.parent ? [el("span", { className: "role-parent" }, mode.parent), el("span", { className: "role-slash" }, "/")] : []), el("span", { className: "role-leaf" }, mode.name)),
          stale.includes(mode.name) ? badge("needs Sync", "warning") : el("span", { className: "role-mark" })),
        el("span", { className: "role-about" }, aboutOf(mode))), mode.name, null, 28),
      num("Projects", projectText(mode)),
      num("Plugins", isCore ? "–" : String(pluginTotal(mode))),
      num("Skills", String(isCore ? mode.skills.length : skillTotal(modes, mode))),
      el("span", { className: "role-act" }, ...(isCore ? [] : rowMenu(model, mode))));
    item.dataset.mode = mode.name;
    item.onclick = (event) => {
      if (!event.target.closest("a, button, [popover]")) location.hash = modeHref(mode.name);
    };
    return item;
  };
  const head = el("div", { className: "role-row role-head" });
  const body = el("div", { role: "list", ariaLabel: "Roles and sub-roles" });
  const draw = () => {
    head.replaceChildren(...sortHeads(columns, roleSort, draw), el("span"));
    const families = core ? [[row(core, "core")]] : [];
    for (const mode of sortBy(roles, roleSort, columns)) families.push([row(mode, "role"), ...sortBy(subRolesOf(modes, mode.name), roleSort, columns).map((sub) => row(sub, "sub"))]);
    body.replaceChildren(...families.map((rows) => el("div", { className: "role-family", role: "none" }, ...rows)));
  };
  draw();
  readProjects().then((data) => {
    for (const mode of modes) counts.set(mode.name, (data.projects ?? []).filter((p) => p.role === mode.name).length);
  }).catch(() => {
    failed = true;
  }).then(draw);
  if (model.shelf) {
    staleRoles().then((list) => {
      stale = list;
      draw();
    });
  }
  return el("div", { className: "role-list" }, head, body,
    el("a", { className: "role-add", href: "#/roles/new" }, icon("plus"), "New role"));
}

export function listPage(model, modes) {
  return [
    el("div", { className: "skill-head" },
      el("h1", {}, "Roles"),
      el("div", { className: "button-row" }, el("a", { className: "icon-button role-new", href: "#/roles/new", ariaLabel: "New role", title: "New role" }, icon("plus")))),
    el("p", { className: "muted role-intro" }, "Manage roles, sub-roles, and the skills, tools, and MCP servers they give an agent."),
    modes.length ? roleList(model, modes) : el("p", { className: "muted" }, "The stack has no role yet. Click New role to make the first one."),
  ];
}
