import { el, icon, badge } from "./dom.js";
import { staleRoles } from "./edit.js";
import { openPickMode } from "./pickmode.js";
import { subRolesOf, modeHref } from "./modes.js";
import { firstSentence } from "./wizardparts.js";
import { readProjects } from "./rolefiles.js";

const skillTotal = (modes, mode) => new Set([...(modes.find((m) => m.name === "core")?.skills ?? []), ...mode.skills]).size;
const pluginTotal = (mode) => new Set([...mode.tools, ...mode.plugins]).size;
const mcpTotal = (model, mode) => {
  const fromTools = mode.tools.flatMap((name) => model.tools.find((t) => t.name === name)?.mcpServers ?? []);
  return new Set([...fromTools, ...mode.mcp]).size;
};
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

function roleList(model, modes) {
  const core = modes.find((m) => m.name === "core");
  const roles = modes.filter((m) => !m.parent && m.name !== "core");
  const used = new Map();
  const num = (label, text) => {
    const none = text === "–";
    return el("span", { className: `role-num${text === "0" || none ? " zero" : ""}` },
      el("span", { className: "visually-hidden" }, `${label}: ${none ? "none" : ""}`),
      el("span", { className: "role-value", ariaHidden: none ? "true" : null }, text));
  };
  const row = (mode, kind) => {
    const isCore = mode.name === "core";
    const projects = num("Projects", isCore ? "all" : "…");
    const mark = el("span", { className: "role-mark" });
    if (!isCore) used.set(mode.name, projects);
    const item = el("div", { className: `role-row ${kind}`, role: "listitem" },
      el("span", { className: "role-name" },
        el("span", { className: "role-line" },
          el("a", { className: "role-open", href: modeHref(mode.name) },
            ...(mode.parent ? [el("span", { className: "role-parent" }, mode.parent), el("span", { className: "role-slash" }, "/")] : []), el("span", { className: "role-leaf" }, mode.name)),
          mark),
        el("span", { className: "role-about" }, aboutOf(mode))),
      projects,
      num("Plugins", isCore ? "–" : String(pluginTotal(mode))),
      num("Skills", String(isCore ? mode.skills.length : skillTotal(modes, mode))),
      num("MCP servers", String(mcpTotal(model, mode))),
      el("span", { className: "role-act" }, ...(isCore ? [] : rowMenu(model, mode))));
    item.dataset.mode = mode.name;
    item.onclick = (event) => {
      if (!event.target.closest("a, button, [popover]")) location.hash = modeHref(mode.name);
    };
    return item;
  };
  const families = [];
  if (core) families.push([row(core, "core")]);
  for (const mode of roles) families.push([row(mode, "role"), ...subRolesOf(modes, mode.name).map((sub) => row(sub, "sub"))]);
  readProjects().then((data) => {
    for (const [name, cell] of used) {
      const n = (data.projects ?? []).filter((p) => p.role === name).length;
      cell.querySelector(".role-value").textContent = String(n);
      cell.classList.toggle("zero", !n);
    }
  }).catch(() => {
    for (const cell of used.values()) cell.querySelector(".role-value").textContent = "?";
  });
  if (model.shelf) {
    staleRoles().then((list) => {
      for (const item of families.flat()) if (list.includes(item.dataset.mode)) item.querySelector(".role-mark").replaceWith(badge("needs Refresh", "warning"));
    });
  }
  return el("div", { className: "role-list" },
    el("div", { className: "role-row role-head", ariaHidden: "true" },
      el("span", {}, "Mode"), el("span", { className: "role-num" }, "Projects"), el("span", { className: "role-num" }, "Plugins"), el("span", { className: "role-num" }, "Skills"), el("span", { className: "role-num" }, "MCPs"), el("span")),
    el("div", { role: "list", ariaLabel: "Roles and sub-roles" },
      ...families.map((rows) => el("div", { className: "role-family", role: "none" }, ...rows))),
    el("div", { className: "button-row role-add" }, el("a", { className: "button quiet", href: "#/roles/new" }, icon("plus"), "New role")));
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
