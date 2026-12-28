import { closeOnBackdrop, el, icon } from "./dom.js";
import { withMark } from "./marks.js";

const COLUMNS = ["Skills, rules", "Project mode", "MCP switch", "Plugins", "Hooks", "Usage"];
const YES = ["Yes", "full"];
const part = (text) => [text, "part"];
const none = (text) => [text, "none"];
const TOKENS = part("Tokens only");
const NO_LOG = none("No log");
const NO = none("Not available");
const AGENTS = [
  ["Claude Code", YES, YES, YES, YES, YES, YES],
  ["Codex", YES, YES, YES, YES, YES, YES],
  ["Antigravity", YES, YES, YES, YES, YES, YES],
  ["GitHub Copilot", YES, YES, YES, YES, YES, TOKENS],
  ["VS Code", YES, YES, part("Computer only"), part("With Copilot"), part("With Copilot"), NO_LOG],
  ["Cursor", part("Skills only"), YES, part("Computer only"), YES, YES, NO_LOG],
  ["Grok Build", YES, YES, YES, YES, YES, TOKENS],
  ["OpenCode", YES, YES, YES, NO, NO, TOKENS],
  ["Pi", YES, YES, YES, NO, NO, TOKENS],
  ["Muse Code", NO, part("MCP servers only"), NO, NO, NO, part("Limits only")],
];
const LEGEND = [["full", "Complete"], ["part", "Part of it"], ["none", "Not available"]];

export function openFeatures() {
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close (Esc)", onclick: () => dialog.close() }, icon("close"));
  const table = el("table", { className: "feature-table", ariaLabelledby: "features-title" },
    el("thead", {}, el("tr", {}, el("th", { scope: "col" }, "Agent"), ...COLUMNS.map((name) => el("th", { scope: "col" }, name)))),
    el("tbody", {}, ...AGENTS.map(([name, ...cells]) => el("tr", {},
      el("th", { scope: "row" }, withMark(el("span", {}, name), name, null, 24)),
      ...cells.map(([text, tone]) => el("td", {}, el("span", { className: `feature ${tone}` }, text)))))));
  const dialog = el("dialog", { className: "app-modal features-modal", ariaLabelledby: "features-title" },
    el("header", { className: "modal-head" }, el("h2", { id: "features-title" }, "Supported features"), close),
    el("div", { className: "modal-body" },
      el("div", { className: "feature-scroll" }, table),
      el("p", { className: "feature-legend" }, ...LEGEND.map(([tone, text]) => el("span", {}, el("i", { className: `feature ${tone}`, ariaHidden: "true" }), text)))));
  closeOnBackdrop(dialog);
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  dialog.addEventListener("close", () => dialog.remove());
  document.body.append(dialog);
  dialog.showModal();
}
