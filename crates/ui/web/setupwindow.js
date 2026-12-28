import { el, icon, closeOnBackdrop, keepFocus, plural, postJson } from "./dom.js";
import { folderPicker } from "./projects.js";
import { journeyBar } from "./wizard.js";
import { agentStep, stackStep, reviewStep, doneStep } from "./setupsteps.js";

const STEPS = ["Agents", "Stack", "Folders", "Review", "Done"];
const [AGENTS, STACK, FOLDERS, REVIEW, DONE] = STEPS.keys();

let setup = null;

function newSetup() {
  const picker = folderPicker();
  const agents = agentStep(() => draw());
  return {
    step: AGENTS, reached: AGENTS, made: false, busy: false, error: null,
    agents, stack: stackStep(agents.chosen), picker, added: new Set(), copied: [], copyErrors: [], trust: [], preview: null,
  };
}

const previewKey = () => JSON.stringify([setup.stack.kind(), setup.stack.from(), setup.agents.chosen()]);

async function readPreview() {
  const key = previewKey();
  if (setup.preview?.key === key && !setup.preview.error) return;
  const preview = { key, data: null, error: null };
  setup.preview = preview;
  if (setup.stack.kind() !== "mac") return;
  try {
    preview.data = await postJson("api/setup/preview", { kind: "mac", agents: setup.agents.chosen() });
  } catch (error) {
    preview.error = error.message;
  }
  if (setup.preview === preview && setup.step === REVIEW) draw();
}

function go(step, error = null) {
  const problem = step > STACK && !setup.made && setup.stack.problem();
  if (problem) [step, error] = [STACK, problem];
  setup.step = step;
  setup.reached = Math.max(setup.reached, step);
  setup.error = error;
  if (step === REVIEW) readPreview();
  draw();
  if (problem) return setup.stack.focus();
  setup.dialog?.querySelector(".setup-step h3")?.focus();
}

async function addFolders() {
  const failed = [];
  for (const path of setup.picker.paths().filter((p) => !setup.added.has(p))) {
    try {
      const { copied = [], copyErrors = [] } = await postJson("api/workspaces/add", { path });
      setup.added.add(path);
      setup.copied.push(...copied);
      setup.copyErrors.push(...copyErrors);
    } catch (error) {
      failed.push(`${path}: ${error.message}`);
    }
  }
  return failed;
}

async function save() {
  setup.busy = true;
  setup.error = null;
  draw();
  let step = AGENTS;
  try {
    if (!setup.made) {
      const agents = setup.agents.chosen();
      const kind = setup.stack.kind();
      await postJson("api/connections/setup", { ids: agents });
      step = kind === "own" ? STACK : REVIEW;
      await postJson("api/setup", { kind, from: setup.stack.from(), agents, sum: setup.preview?.data?.sum });
      setup.made = true;
      setup.trust = setup.preview?.data?.trust ?? [];
    }
    step = FOLDERS;
    const failed = await addFolders();
    if (failed.length) throw new Error(`The stack is ready, but ${plural(failed.length, "folder")} could not be added. ${failed.join(" ")}`);
    setup.busy = false;
    go(DONE);
  } catch (error) {
    setup.busy = false;
    if (step === REVIEW) setup.preview = null;
    go(step, error.message);
  }
}

function stepNodes() {
  switch (setup.step) {
    case AGENTS: return setup.agents.nodes;
    case STACK: return setup.stack.nodes();
    case FOLDERS: return [
      el("h3", { tabIndex: -1 }, "Which folders hold your projects?"),
      el("p", { className: "muted" }, "whystack lists the projects inside each folder. It copies their skills, hooks, and MCP servers into your stack, and leaves the project files as they are."),
      setup.picker.node,
    ];
    case REVIEW: return reviewStep(setup, go, () => go(REVIEW), { AGENTS, STACK, FOLDERS });
    default: return doneStep(setup);
  }
}

function footer() {
  const button = (text, onclick, primary = false) => el("button", { type: "button", className: primary ? "primary" : "", disabled: setup.busy, onclick }, text);
  const { step, made, busy } = setup;
  if (step === DONE) return [button("Open whystack", () => location.reload(), true)];
  if (made) return [button("Finish without them", () => go(DONE)), button(busy ? "Adding folders" : "Try again", save, true)];
  const back = step === AGENTS ? null : button("Back", () => go(step - 1));
  if (step !== REVIEW) {
    const forward = button(step === FOLDERS && !setup.picker.paths().length ? "Skip" : "Next", () => go(setup.step + 1), true);
    forward.disabled = !setup.agents.ready();
    return [back, forward];
  }
  const confirm = button(busy ? "Setting up" : "Set up whystack", save, true);
  confirm.disabled = busy || (setup.stack.kind() === "mac" && !setup.preview?.data);
  return [back, confirm];
}

const draw = () => setup?.dialog && keepFocus(setup.dialog, drawNow);

function drawNow() {
  const { dialog, step, error, busy } = setup;
  const reach = setup.made ? { step, reached: -1 } : setup;
  dialog.querySelector(".setup-bar").replaceChildren(journeyBar(STEPS, reach, () => !busy, (i) => go(i)));
  const body = dialog.querySelector(".modal-body");
  const section = el("section", { className: "setup-step", ariaLabel: STEPS[step] }, ...stepNodes());
  body.replaceChildren(...[error ? el("p", { className: "warn setup-error", role: "alert" }, error) : null, section].filter(Boolean));
  body.inert = busy;
  dialog.querySelector(".modal-foot").replaceChildren(...footer().filter(Boolean));
}

export function openSetup() {
  setup ??= newSetup();
  if (setup.dialog?.open) return;
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close (Esc)", onclick: () => setup.busy || dialog.close() }, icon("close"));
  const dialog = el("dialog", { className: "app-modal setup-modal", ariaLabel: "Set up whystack" },
    el("header", { className: "modal-head" }, el("h2", {}, "Set up whystack"), close),
    el("div", { className: "setup-bar" }),
    el("div", { className: "modal-body" }),
    el("footer", { className: "modal-foot" }));
  setup.dialog = dialog;
  setup.picker.onChange(draw);
  dialog.addEventListener("cancel", (event) => setup.busy && event.preventDefault());
  dialog.addEventListener("close", () => {
    dialog.remove();
    setup.dialog = null;
    if (setup.step === DONE) return location.reload();
    document.getElementById("setup-continue")?.focus();
  });
  closeOnBackdrop(dialog, () => setup.busy);
  document.body.append(dialog);
  draw();
  dialog.showModal();
  dialog.querySelector(".setup-step h3").focus();
}

export function setupPage() {
  if (!setup) queueMicrotask(openSetup);
  return [
    el("div", { className: "welcome" },
      el("h1", { className: "hero" }, "whystack is not set up yet"),
      el("p", { className: "lead muted" }, "Pick your agents, choose how your stack starts, and add your project folders. Your answers stay here until you finish or reload the page."),
      el("button", { type: "button", id: "setup-continue", className: "primary", onclick: openSetup }, "Continue setup"),
      el("p", { className: "meta" }, "You can also run whystack init in a terminal.")),
  ];
}
