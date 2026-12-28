import { el, icon, getJson, postJson, toast } from "./dom.js";
import { modal } from "./serveradd.js";
import { mark } from "./marks.js";
import { coloredText } from "./highlight.js";
import { editor } from "./edit.js";
import { fileBox } from "./rolefiles.js";
import { newHook, entryJson } from "./hookedit.js";

function confirmChange(context, title, text, send) {
  const status = el("p", { className: "warn", role: "alert" });
  const confirm = el("button", { type: "button", className: "primary" }, title);
  const cancel = el("button", { type: "button", onclick: () => dialog.close() }, "Cancel");
  const dialog = modal(title, "custom-modal hook-modal",
    el("div", { className: "modal-body" }, el("p", {}, text), status),
    el("footer", { className: "modal-foot" }, cancel, confirm));
  cancel.focus();
  confirm.onclick = async () => {
    confirm.disabled = true;
    try {
      const result = await send();
      if (result.failed) throw new Error(result.next);
      dialog.close();
      await context.done(result);
    } catch (error) {
      status.textContent = error.message;
      confirm.disabled = false;
    }
  };
}

const has = (context, h, states) => context.agents.filter((a) => states.includes(h.agents[a.id]));
const ON = ["runs", "not trusted"];
export const THROUGH = ["runs through Claude", "runs through Cursor"];
const hrefOf = (context, id, tab) => `${context.base ?? "#/hooks/"}${id}${tab ? `/${tab}` : ""}`;

const canTurnOn = (context, h) => context.agents.filter((a) => h.agents[a.id] === "off" || h.agents[a.id] === "not set" && h.setup[a.id]?.can);

export function toggleHook(context, h) {
  const on = h.state === "off";
  return turn(context, h, on ? canTurnOn(context, h) : has(context, h, ON), on);
}

const removeHook = (context, h) => confirmChange(context, "Remove",
  `whystack removes ${h.name} from ${h.where}. A backup goes to ~/.whystack/trash.${h.copyOf ? ` ${h.copyOf.name} stays.` : ""}`,
  () => postJson("api/hooks/remove", { id: h.id }));

const moveHook = (context, h) => confirmChange(context, "Move to whystack",
  `whystack makes a hook plugin in the stack and removes the entry from ${h.where}. A backup goes to ~/.whystack/trash. The hook stays on.`,
  () => postJson("api/hooks/move", { id: h.id }));

const TOOL_EVENTS = ["PreToolUse", "PostToolUse", "PostToolUseFailure", "PermissionRequest", "PermissionDenied"];
export const matcherText = (e) => e.matcher || (TOOL_EVENTS.includes(e.event) ? "every tool" : null);

function copyBox(text) {
  const copy = el("button", { type: "button", className: "icon-button", title: "Copy", ariaLabel: "Copy the command" }, icon("copy"));
  copy.onclick = () => navigator.clipboard.writeText(text).then(() => {
    copy.replaceChildren(icon("check"));
    copy.title = copy.ariaLabel = "Copied";
  }, () => toast("Could not copy the command."));
  return el("div", { className: "command" }, el("code", {}, text), copy);
}

const row = (text, about) => el("div", { className: "hook-line" }, el("span", {}, text), about ? el("span", { className: "meta" }, about) : null);

function timeLimit(seconds) {
  if (seconds == null) return "";
  const [count, unit] = seconds >= 60 && seconds % 60 === 0 ? [seconds / 60, "minute"] : [seconds, "second"];
  return `timeout ${count} ${unit}${count === 1 ? "" : "s"}`;
}

const webLink = (url, hide) => /^https:\/\//.test(url ?? "") ? el("a", { href: url, target: "_blank", rel: "noreferrer" }, url.replace(hide, "")) : null;

export const runs = (e) => e.raw?.tool ? `${e.raw.tool}, from ${e.raw.server}` : e.command ?? e.raw?.prompt ?? e.raw?.url ?? e.type;

const RUNS_TITLES = { prompt: "Prompt", agent: "Prompt", http: "URL", mcp_tool: "Tool" };

function overview(h) {
  const box = (e) => e.raw?.tool ? row(runs(e)) : copyBox(runs(e));
  const same = new Set(h.entries.map(runs)).size === 1;
  const facts = [
    ["Source", h.added],
    ["Version", h.version],
    ["Repository", webLink(h.repository, "https://github.com/")],
    ["Homepage", webLink(h.homepage, "https://")],
    ["Installed", h.installed ? new Date(h.installed).toLocaleDateString("en-US", { dateStyle: "long" }) : null],
  ].filter(([, value]) => value);
  const title = (text) => el("h3", { className: "fact-title" }, text);
  const messages = h.entries.filter((e) => e.raw?.statusMessage);
  return [
    h.twice.length ? el("p", { className: "hook-warning warn" }, `This is the same script as ${h.copyOf.name} in whystack. ${h.twice.join(" and ")} runs it twice.`) : null,
    h.description ? el("p", { className: "fact-about" }, h.description) : null,
    messages.length ? el("div", { className: "fact hook-message" }, el("span", { className: "meta" }, "Status message"),
      ...messages.map((e) => el("span", {}, e.raw.statusMessage, h.entries.length > 1 ? el("span", { className: "meta" }, e.event) : null))) : null,
    el("div", { className: "fact-columns" }, ...facts.map(([key, value]) => el("div", { className: "fact" }, el("span", { className: "meta" }, key), el("span", {}, value)))),
    title(RUNS_TITLES[h.entries[0].type] ?? "Command"),
    ...(same ? [box(h.entries[0])] : h.entries.flatMap((e) => [el("div", { className: "meta hook-copy-for" }, e.event), box(e)])),
  ];
}

export function warnSign(text, onclick) {
  const sign = onclick ? el("button", { type: "button", className: "icon-button hook-sign", ariaLabel: text, onclick }, icon("warn"))
    : el("span", { className: "icon-button hook-sign", role: "img", tabIndex: 0, ariaLabel: "Warning: " + text }, icon("warn"));
  return el("span", { className: "reason-tip" }, sign, el("span", { className: "reason-tip-text", role: "tooltip" }, text));
}

const STATES = { runs: "On", "not trusted": "Needs trust", off: "Off",
  "runs through Claude": "Runs through Claude", "runs through Cursor": "Runs through Cursor" };

const sentences = (list) => [...new Set(list.filter(Boolean))].map((text) => el("p", { className: "muted" }, `${text}.`));
const notesOf = (h, a) => [h.reasons?.[a.id], ...(h.events[a.id]?.length && h.notes?.[a.id] || [])];

const eventRows = (entries) => el("div", { className: "hook-events" }, ...entries.flatMap((e) =>
  [el("span", {}, e.event), el("span", { className: "meta" }, matcherText(e)?.split("|").join(", ") ?? ""), el("span", { className: "meta" }, timeLimit(e.timeout))]));

const opened = new Set();

function wizard(context, h, title, pages) {
  let at = 0;
  let changed = null;
  const trail = el("ol", { className: "wizard-steps", hidden: pages.length < 2 });
  const body = el("div", { className: "wizard-page" });
  const status = el("p", { className: "warn", role: "alert" });
  const back = el("button", { type: "button" });
  const next = el("button", { type: "button", className: "primary" });
  const dialog = modal(title, "custom-modal hook-modal hook-wizard" + (pages.length < 2 ? " short" : ""),
    trail, el("div", { className: "modal-body" }, body, status), el("footer", { className: "modal-foot" }, back, next));
  dialog.querySelector(".modal-head h2").prepend(mark(h.name, null, 28));
  dialog.addEventListener("close", () => changed && context.done(changed));
  const page = () => pages[at];
  function show() {
    const last = at === pages.length - 1;
    trail.replaceChildren(...pages.map(({ name }, i) => el("li", { className: i < at || (last && at) ? "past" : i === at ? "now" : "", ariaCurrent: i === at ? "step" : null },
      el("span", { className: "wizard-dot" }, i < at || (last && at) ? icon("check") : String(i + 1)), el("span", {}, name))));
    body.replaceChildren(...page().body().filter(Boolean));
    status.textContent = "";
    back.textContent = changed ? "Later" : at ? "Back" : "Cancel";
    back.hidden = Boolean(changed) && last;
    next.textContent = page().button ?? "Next";
    (page().careful ? back : next).focus();
  }
  back.onclick = () => {
    if (!at || changed) return dialog.close();
    at -= 1;
    show();
  };
  next.onclick = async () => {
    next.disabled = true;
    try {
      const result = await page().run?.();
      if (result) changed = result;
      if (result?.failed) throw new Error(result.next);
      at += 1;
      while (at < pages.length - 1 && await pages[at].skip?.()) at += 1;
      if (at < pages.length) show();
      else dialog.close();
    } catch (error) {
      status.textContent = error.message;
    }
    next.disabled = false;
  };
  show();
}

const part = (title, ...nodes) => el("section", {}, el("h3", { className: "fact-title" }, title), ...nodes);
const commands = (h) => part("Command", ...[...new Set(h.entries.map(runs))].map(copyBox));
const chips = (agents, state) => el("div", { className: "agent-chips" }, ...agents.map((a) => el("span", { className: "agent-chip" }, mark(a.name, null, 20), a.name, state ? el("span", { className: "agent-chip-state" }, icon("check"), state) : null)));

function review(h, agents) {
  const same = agents.every((a) => JSON.stringify(h.events[a.id]) === JSON.stringify(h.events[agents[0].id]));
  return [
    h.description ? el("p", {}, h.description) : null,
    chips(agents),
    ...(same ? [part("Runs on", eventRows(h.events[agents[0].id]))] : agents.map((a) => part(`Runs on, in ${a.name}`, eventRows(h.events[a.id])))),
    commands(h),
    ...sentences(agents.flatMap((a) => notesOf(h, a))),
  ];
}

const scope = (h) => h.project ? h.folder : "all projects on this device";

function changes(h, agents) {
  const files = new Map();
  const add = (file, text) => files.set(file, [...(files.get(file) ?? []), text.trimEnd()]);
  const own = agents.filter((a) => a.file);
  for (const a of own.filter((a, i) => own.findIndex((b) => b.file === a.file) === i)) {
    const file = h.agents[a.id] === "off" && !h.plugin ? h.where : a.file;
    add(file, h.events[a.id].map((e) => `${e.event}${e.matcher ? ` (${e.matcher})` : ""}: ${runs(e)}`).join("\n"));
  }
  if (h.plugin && own.length) add("~/.whystack/stack/agents/stack.toml", [...new Set(own.map((a) => a.store))].map((id) => `[${id}.stackHooks]\n"${h.plugin}" = ["…"]`).join("\n"));
  for (const a of agents.filter((a) => !a.file)) {
    const codex = a.id === "codex";
    const off = h.agents[a.id] === "off";
    if (!h.plugin) {
      if (codex && off && !h.project) add("~/.codex/config.toml", `[hooks.state."${h.where}:…"]\nenabled = true`);
      else add(off ? h.where : codex ? "~/.codex/hooks.json" : "~/.claude/settings.json", entryJson(h));
      continue;
    }
    if (h.source === "stack") add("~/.whystack/stack/agents/stack.toml", codex ? `[codex.plugins."${h.plugin}"]\nenabled = true` : `[claude.enabledPlugins]\n"${h.plugin}" = true`);
    const market = h.setup[a.id]?.market;
    if (off && codex) add("~/.codex/config.toml", `[plugins."${h.plugin}"]\nenabled = true`);
    else add(a.name, `${market ? `${a.id} plugin marketplace add ${market}\n` : ""}${a.id} plugin ${off ? "enable" : codex ? "add" : "install"} ${h.plugin}`);
  }
  return [
    el("p", {}, h.source === "plugin" ? "whystack turns on the full plugin, in all projects on this device." : `whystack makes these changes now. The hook then works in ${scope(h)}.`),
    ...[...files].map(([file, texts]) => el("div", { className: "hook-change" }, el("code", { className: "hook-change-file" }, file),
      el("pre", {}, texts.join("\n\n").split("\n").map((line) => line && /^[~/]/.test(file) ? "+ " + line : line).join("\n")))),
  ];
}

const codexState = async (h) => (await getJson("api/hooks")).hooks.find((item) => item.id === h.id)?.agents.codex;
const trustPage = (h) => ({
  name: "Trust",
  button: "Check",
  skip: async () => await codexState(h) !== "not trusted",
  run: async () => {
    if (await codexState(h) === "not trusted") throw new Error("Codex does not trust this hook yet.");
    return { next: `Codex trusts ${h.name}.` };
  },
  body: () => [
    el("p", {}, "Codex runs this hook only after you trust it. Only you can do this."),
    el("ol", { className: "trust-list" },
      el("li", {}, "Start Codex", copyBox("codex")),
      el("li", {}, "Open the hooks list", copyBox("/hooks")),
      el("li", {}, "Choose ", el("b", {}, h.name), " and trust it")),
  ],
});
const donePage = (h, agents) => ({
  name: "Done",
  button: "Close",
  body: () => [el("div", { className: "wizard-done" }, el("span", { className: "wizard-done-mark" }, icon("check")), el("p", {}, `${h.name} is on.`), chips(agents, "On"))],
});

const switchHook = (h, agents, on) => postJson("api/hooks/off", { id: h.id, agents: agents.map((a) => a.id), on });

function setupWindow(context, h, agents) {
  wizard(context, h, `Turn on ${h.name}`, [
    { name: "Review", body: () => review(h, agents) },
    { name: "Preview", button: "Turn on", body: () => changes(h, agents), run: () => switchHook(h, agents, true) },
    agents.some((a) => a.id === "codex") ? trustPage(h) : null,
    donePage(h, agents),
  ].filter(Boolean));
}

export function trustWindow(context, h) {
  const agents = context.agents.filter((a) => a.id === "codex");
  wizard(context, h, `Trust ${h.name}`, [{ name: "Review", body: () => review(h, agents) }, trustPage(h), donePage(h, agents)]);
}

function offWindow(context, h, agents) {
  wizard(context, h, `Turn off ${h.name}`, [{
    button: "Turn off",
    careful: true,
    run: () => switchHook(h, agents, false),
    body: () => [
      el("p", {}, `The ${h.source === "plugin" ? "full plugin" : "hook"} stops in ${scope(h)}.`),
      chips(agents),
      h.description ? el("p", {}, h.description) : null,
      commands(h),
    ],
  }]);
}

function flip(on, label, onclick) {
  return el("button", { type: "button", className: "switch", role: "switch", ariaChecked: String(on), ariaLabel: label, onclick: (event) => {
    event.preventDefault();
    Promise.resolve(onclick()).catch((error) => toast(error.message));
  } });
}

function turn(context, h, agents, on) {
  if (h.kind === "block") return moveHook(context, h);
  if (!agents.length) return toast(`${h.name} does not work in a connected agent.`);
  const all = context.agents.filter((a) => agents.some((b) => b.id === a.id || b.file && b.file === a.file));
  return on ? setupWindow(context, h, all) : offWindow(context, h, all);
}

const pluginLink = (h, ...text) => el("a", { className: "button", href: "#/plugins/" + encodeURIComponent(h.name) }, icon("link"), ...text);

function topButtons(context, h) {
  const wanted = canTurnOn(context, h);
  const on = !wanted.length;
  return el("div", { className: "button-row hook-top" }, h.source === "plugin" ? pluginLink(h, "Open plugin") : null, el("span", { className: "hook-all" },
    flip(on, `${h.name} in all agents`, () => turn(context, h, on ? has(context, h, ON) : wanted, !on))));
}

function agentSwitch(context, h, a, state) {
  if (state === "not supported" || state === "not set" && !h.setup[a.id]?.can) return null;
  if (THROUGH.includes(state)) {
    return el("button", { type: "button", className: "switch", role: "switch", ariaChecked: "true", disabled: true, title: STATES[state], ariaLabel: `${h.name} in ${a.name}` });
  }
  const on = ON.includes(state);
  return flip(on, `${h.name} in ${a.name}`, () => turn(context, h, [a], !on));
}

function whyNot(context, h, a) {
  const other = h.setup[a.id]?.other;
  if (other) return el("p", {}, `${a.name} already has this hook, as `, el("a", { href: hrefOf(context, other.id, "status") }, other.name), ".");
  if (!h.setup[a.id]?.can && h.reasons?.[a.id]) return null;
  if (!h.setup[a.id]?.can) return el("p", {}, h.source === "plugin" ? `This plugin does not work in ${a.name}.` : `This hook is not set up in ${a.name}.`);
  return el("p", {}, `This hook is not in ${a.name}. Use the switch to turn it on.`);
}

function status(context, h) {
  const act = (text, onclick) => el("button", { type: "button", onclick }, text);
  return [el("div", { className: "hook-status" }, ...context.agents.map((a) => {
    const state = h.agents[a.id];
    const through = THROUGH.includes(state);
    const set = through || [...ON, "off"].includes(state);
    const text = state === "not supported" ? h.reasons[a.id] : STATES[state] ?? (h.setup[a.id]?.other ? "Set up separately" : "Not set up");
    const line = [icon("chevron"), mark(a.name, null, 24), el("span", { className: "mcp-fold-name" }, a.name),
      state === "not trusted"
        ? el("span", { className: "hook-agent-state" }, warnSign("Trust this hook in Codex", (event) => {
          event.preventDefault();
          trustWindow(context, h);
        }))
        : el("span", { className: "hook-agent-state " + (set ? "" : "meta") }, text),
      agentSwitch(context, h, a, state)].filter(Boolean);
    if (state === "not supported") return el("div", { className: "mcp-fold hook-agent-none" }, ...line);
    const from = through ? `This hook ${state.replace("runs", `runs in ${a.name}`)}. whystack does not write a second copy, so change it in ${state.split(" ").at(-1)}` : null;
    const notes = sentences([from, ...notesOf(h, a)]);
    const key = h.id + a.id;
    const box = el("details", { className: "mcp-fold", open: opened.has(key) }, el("summary", {}, ...line),
      set ? eventRows(h.events[a.id]) : null,
      !set || notes.length ? el("div", { className: "hook-setup" }, set ? null : whyNot(context, h, a), ...notes) : null);
    box.ontoggle = () => { if (box.isConnected) opened[box.open ? "add" : "delete"](key); };
    return box;
  })), h.source === "outside" || h.kind === "block" ? el("div", { className: "button-row hook-actions" },
    h.copyOf ? null : act("Move to whystack…", () => moveHook(context, h)),
    h.source === "outside" ? act("Remove…", () => removeHook(context, h)) : null) : null];
}

const head = (path, ...actions) => el("div", { className: "editor-head" }, el("code", {}, path), el("div", { className: "button-row" }, ...actions));
const preview = (path, text) => coloredText(text, path, { className: "explorer-text", tabIndex: 0, ariaLabel: path });
const openLink = (path) => el("a", { className: "icon-button", title: "Open in VS Code", ariaLabel: "Open in VS Code", href: "vscode://file" + path.split("/").map(encodeURIComponent).join("/") }, icon("external"));

function fileView(context, h, file) {
  const name = file.path.split("/").at(-1);
  const edit = (key, text, route, body, after = context.refresh) => {
    let result;
    return editor(key, text, () => after(result?.next ?? `Saved ${name}.`, result), file.where, undefined, async (sent) => {
      result = await postJson(route, body(sent));
      if (result.failed) throw new Error(result.next);
    });
  };
  if (file.main && !h.plugin && h.kind !== "block") {
    return edit(`hook:${h.id}.json`, entryJson(h), "api/hooks/edit", (text) => ({ id: h.id, text }), (_, result) => context.done(result));
  }
  if (file.script && file.text != null) return edit(file.where, file.text, "api/hooks/script", (text) => ({ id: h.id, path: file.full, text }));
  if (file.own && file.text != null) {
    return edit(file.own, file.text, "api/stack/write", (text) => ({ path: file.own, text }),
      async () => context.done(await postJson("api/hooks/refresh", { id: h.id })));
  }
  const note = file.part ? "Only the lines for this hook." : file.copy ? "A copy. Change the file in whystack." : null;
  return el("div", {}, head(file.where, openLink(file.full)), note ? el("p", { className: "muted explorer-note" }, note) : null,
    file.text == null ? el("p", { className: "warn explorer-note" }, "whystack cannot show this file. It is too large or is not text.") : preview(name, file.text));
}

function files(context, h) {
  const list = new Map(h.related.map((file) => [file.path, file]));
  return fileBox(context.model, `hook:${h.id}/`, h.name, context.refresh, {
    start: h.related.find((file) => file.main)?.path, root: h.name, more: [...list.keys()], view: (path) => fileView(context, h, list.get(path)),
  });
}

export function hookDetail(context, h, selected, tab) {
  const panel = el("div", { className: "split-detail plugin-detail mode-panel" });
  const title = (text) => el("h2", { tabIndex: -1 }, text);
  if (selected === "new") {
    panel.append(title("New hook"), newHook(context, () => { location.hash = "#/hooks"; }));
    return panel;
  }
  if (!h) {
    panel.append(title("Hook not found"), el("a", { href: context.home ?? "#/hooks" }, "Show hooks"));
    return panel;
  }
  const pages = { Overview: () => overview(h) };
  pages.Status = () => status(context, h);
  pages.Files = () => files(context, h);
  const labels = Object.keys(pages);
  const open = labels.find((label) => label.toLowerCase() === tab) || "Overview";
  const tabs = labels.map((label) => el("a", {
    className: "tab" + (label === open ? " active" : ""), ariaCurrent: label === open ? "page" : null,
    href: hrefOf(context, h.id, label === "Overview" ? "" : label.toLowerCase()), dataset: { label },
  }, label));
  panel.append(el("div", { className: "detail-top" },
    el("div", { className: "mode-head" }, el("div", { className: "mode-head-text" },
      el("div", { className: "mode-title" }, mark(h.name, null, 40), title(h.name))),
      topButtons(context, h)),
    el("nav", { className: "tabs", ariaLabel: "Hook details" }, ...tabs)), ...pages[open]().filter(Boolean));
  return panel;
}
