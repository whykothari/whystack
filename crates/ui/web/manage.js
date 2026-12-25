import { el, badge, getJson, postJson } from "./dom.js";
import { saveWorkspaces, folderPicker } from "./projects.js";
export { readUpdates, updatesArea } from "./updatesarea.js";
export { providersArea } from "./providers.js";
export { lastToolCheck, mcpSection } from "./mcpsection.js";
export { limitList, limitsSection, prefetchUsage, readUsage, readUsageAgain, resetText, skillsUsage, TOOLS_KEY } from "./usage.js";

const KINDS = [
  { id: "default", label: "Yes, use the default stack", line: "The app installs core and the starter roles from the whystack registry in ~/.whystack/stack. It includes the skills and plugins they use." },
  { id: "empty", label: "No, start empty", line: "The app makes an empty stack in ~/.whystack/stack. It has roles/core for the skills every mode gets. Add plugins, skills, and MCP servers from the registries later." },
  { id: "own", label: "No, use my own stack", line: "Clone your stack from its git URL into ~/.whystack/stack, or link ~/.whystack/stack to a stack folder on this computer.", wait: "A git URL gets a clone, which can take a minute." },
];
function setupAgents() {
  const boxes = [];
  const list = el("div", { className: "setup-agents" }, el("p", { className: "muted small-text" }, "Looking for agents on this computer."));
  const node = el("fieldset", { className: "kinds" },
    el("legend", {}, "Agents found on this computer"),
    el("p", { className: "muted small-text" }, "whystack uses only the agents that you connect. It asks before it uses a new one."),
    list);
  getJson("api/providers?fresh=1").then((data) => {
    const rows = data.companies.flatMap((c) => c.products).filter((p) => p.found);
    if (!rows.length) {
      list.replaceChildren(el("p", { className: "muted small-text" }, "No agent found. You can connect one later on the Providers page."));
      return;
    }
    list.replaceChildren(...rows.map((p) => {
      const box = el("input", { type: "checkbox", checked: p.auth?.state === "signed_in", value: p.id, id: `setup-agent-${p.id}` });
      boxes.push(box);
      return el("label", { className: "setup-agent", htmlFor: box.id }, box,
        el("span", {}, p.name),
        badge(p.auth?.state === "signed_in" ? "signed in" : "installed", "on"));
    }));
  }, () => list.replaceChildren(el("p", { className: "muted small-text" }, "The agents could not be read. You can connect them later on the Providers page.")));
  return { node, chosen: () => boxes.filter((b) => b.checked).map((b) => b.value) };
}
export function setupPage() {
  let kind = KINDS[0];
  const agents = setupAgents();
  const from = el("input", { type: "text", placeholder: "https://github.com/you/stack.git or ~/stack", spellcheck: false, autocomplete: "off", id: "setup-from" });
  const fromField = el("label", { hidden: true }, el("span", { className: "muted" }, "Git URL of your stack, or its folder on this computer"), from);
  const folders = folderPicker();
  const message = el("p", { className: "small-text gap", role: "status" });
  const submit = el("button", { type: "submit", className: "primary" }, "Set up");
  const pick = (next) => {
    kind = next;
    fromField.hidden = kind.id !== "own";
    from.required = kind.id === "own";
  };
  const choices = el("fieldset", { className: "kinds" },
    el("legend", {}, "Use the default stack?"),
    ...KINDS.map((k, i) => {
      const radio = el("input", { type: "radio", name: "kind", value: k.id, checked: i === 0, id: `kind-${k.id}` });
      radio.onchange = () => pick(k);
      return el("label", { className: "kind", htmlFor: `kind-${k.id}` }, radio,
        el("span", {}, el("b", {}, k.label), el("span", { className: "muted" }, k.line)));
    }));
  const form = el("form", { className: "form setup" },
    choices,
    fromField,
    el("fieldset", { className: "kinds" },
      el("legend", {}, "Folders with projects"),
      el("p", { className: "muted small-text" }, "Pick each folder that holds your projects. whystack lists the projects inside it."),
      folders.node),
    agents.node,
    submit,
    message);
  form.onsubmit = async (event) => {
    event.preventDefault();
    submit.disabled = true;
    message.className = "small-text gap muted";
    const clones = kind.id === "own" && /^(https:|ssh:|git@)/.test(from.value.trim());
    message.textContent = `Setting up. ${clones ? kind.wait : ""}`.trim();
    try {
      await postJson("api/setup", { kind: kind.id, from: kind.id === "own" ? from.value : "" });
      await postJson("api/connections/setup", { ids: agents.chosen() }).catch(() => null);
      const failed = await saveWorkspaces(folders.paths().join("\n"));
      if (failed.length) {
        message.className = "small-text gap warn";
        message.textContent = `The stack is set up. Some project folders were not added: ${failed.join(" ")} Add them on the Projects page.`;
        setTimeout(() => location.reload(), 4000);
        return;
      }
      location.reload();
    } catch (error) {
      message.className = "small-text gap warn";
      message.textContent = error.message;
      submit.disabled = false;
    }
  };
  return [
    el("div", { className: "welcome" },
      el("h1", { className: "hero" }, "Set up whystack"),
      el("p", { className: "lead muted" }, "Your stack is the ~/.whystack/stack folder. It holds roles, skills, and agent settings. Each role is a mode you can choose for a project. Choose how to start. Select the folders that hold your projects."),
      form,
      el("p", { className: "meta" }, "This runs whystack init, so the whystack command makes the same stack. Your stack is a git repo on this computer. whystack does not push it.")),
  ];
}
