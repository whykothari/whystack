import { el, icon, postJson, pre } from "./dom.js";
import { modesOf } from "./modes.js";
import { hasMode } from "./pickparts.js";
import { openPickMode } from "./pickmode.js";
import { approvalFiles, approvalSum } from "./projects.js";
import { addMenu } from "./rolelists.js";
import { askModal } from "./skillrows.js";
import { projects } from "./sources.js";
import { versionsBox } from "./versions.js";
import { forgetWorkspaces } from "./workspaces.js";

const NO_MODE = "No mode";
let paused = null;
const forget = () => {
  projects.forget();
  forgetWorkspaces();
};

async function removeMode(dir, yesFor = null) {
  const result = await postJson("api/use", { dir, role: "none", ...(yesFor ? { yesFor } : {}) });
  forget();
  if (result.ok) return true;
  const output = result.output || "";
  const files = approvalFiles(output);
  if (yesFor || !files.length) throw new Error(output || "whystack did not remove the mode.");
  const go = await askModal("Read these files first", [
    el("p", {}, `The project has ${files.join(" and ")}. whystack applies these files when it removes the mode.`), pre(output),
  ], [{ label: "Cancel", value: null }, { label: "Remove the mode", value: true, tone: "primary" }]);
  if (!go) return false;
  const check = await postJson("api/use", { dir, role: "none", check: true });
  const sum = approvalSum(check.output || "");
  if (!sum) throw new Error(check.output || "whystack gave no approval sum.");
  return removeMode(dir, sum);
}

export function projectMode({ dir, name, mode, picked }, { model, base, refresh, showMode }) {
  const project = { dir, name, role: mode || null };
  const has = hasMode(project);
  const error = el("p", { className: "warn", role: "alert", hidden: true });
  const holder = el("div", { className: "mode-journey", hidden: true });
  const modes = modesOf(model).filter((m) => m.role.name !== "core")
    .map((m) => ({ name: m.name, about: m.name === mode ? "Apply this mode again" : m.parent ? `Sub-role of ${m.parent}` : m.description?.split(". ")[0] ?? "" }))
    .sort((x, y) => (y.name === mode) - (x.name === mode));
  const pick = (choice) => (choice === NO_MODE ? remove() : start(choice));
  const [opener, menu] = addMenu(`Mode of ${name}`, [...modes, ...(has ? [{ name: NO_MODE, about: "Remove the mode from this project" }] : [])], pick);
  const show = (text) => opener.replaceChildren(text, icon("chevron"));
  opener.className = "mode-pick";
  show(has ? mode : "Pick a mode");
  let applied = false;
  const close = () => {
    if (applied) return refresh();
    holder.replaceChildren();
    holder.hidden = true;
    opener.disabled = false;
    opener.focus();
  };
  const start = (role, kept = null) => {
    error.hidden = true;
    holder.hidden = false;
    opener.disabled = true;
    openPickMode(model, kept?.state, kept?.ctx, null, {
      project, mode: role, holder, close,
      applied: (now) => {
        applied = true;
        forget();
        show(now);
        showMode(now);
      },
      reopen: (state, ctx) => {
        paused = { dir, state, ctx };
        location.hash = `${base}/setup`;
      },
    });
  };
  const remove = async () => {
    const go = await askModal(`Remove ${mode} from ${name}?`, [
      el("p", {}, "This removes the plugins, the MCP servers, and the Codex config that whystack wrote."),
    ], [{ label: "Cancel", value: null }, { label: "Remove the mode", value: true, tone: "primary" }]);
    if (!go) return;
    opener.disabled = true;
    error.hidden = true;
    try {
      if (await removeMode(dir)) return void (await refresh());
    } catch (reason) {
      error.textContent = reason.message;
      error.hidden = false;
    }
    opener.disabled = false;
  };
  if (paused?.dir === dir) start(paused.state.mode, paused);
  paused = null;
  return el("section", {},
    el("div", { className: "mode-line" }, el("h2", {}, "Mode"), opener, menu),
    error, holder,
    versionsBox({ dir, mode: has ? mode : null }, refresh),
    picked && picked !== (mode || "none") ? el("p", { className: "warn" },
      `.whystack/config.toml picks ${picked}, but the project uses ${mode || "none"}. Pick ${picked} to apply it.`) : null);
}
