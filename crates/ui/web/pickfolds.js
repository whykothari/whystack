import { el, icon, getJson } from "./dom.js";
import { previewHref } from "./projects.js";
import { plural, wordTag } from "./pickparts.js";

const SHOWN_TOOLS = 6;
let toolsOpen = false;
function toolPills(chips) {
  const list = el("ul", { className: "journey-names tool" }, ...chips);
  const rest = chips.slice(SHOWN_TOOLS);
  if (!rest.length) return list;
  const button = el("button", { type: "button", className: "journey-more" });
  const draw = () => {
    for (const chip of rest) chip.hidden = !toolsOpen;
    button.ariaExpanded = String(toolsOpen);
    button.textContent = toolsOpen ? "Show less" : `+${rest.length} more`;
  };
  button.onclick = () => {
    toolsOpen = !toolsOpen;
    draw();
  };
  list.append(el("li", { className: "journey-more-item" }, button));
  draw();
  return list;
}
const SESSION_AGENTS = ["claude", "codex"];
export function nextSession(p, from) {
  return el("section", { className: "journey-next", ariaLabel: "Next step" },
    el("p", { className: "journey-next-head" }, "Start a new agent session"),
    el("p", { className: "muted small-text" }, from ? `A session that is open now keeps ${from}.` : "A session that is open now keeps its old setup."),
    ...SESSION_AGENTS.map((agent) => commandRow(`cd ${shellDir(p.dir)} && ${agent}`)));
}
function shellDir(dir) {
  if (/^[\w./~+-]+$/.test(dir)) return dir;
  const [lead, rest] = dir.startsWith("~/") ? ["~/", dir.slice(2)] : ["", dir];
  return `${lead}'${rest.replace(/'/g, "'\\''")}'`;
}
function commandRow(command) {
  const say = el("span", { className: "visually-hidden", ariaLive: "polite" });
  const copy = el("button", { type: "button", className: "icon-button", ariaLabel: `Copy ${command}`, title: "Copy" }, icon("copy"));
  const back = (ms) => setTimeout(() => {
    copy.replaceChildren(icon("copy"));
    say.textContent = "";
  }, ms);
  const code = el("code", {}, command);
  const select = () => {
    const range = document.createRange();
    range.selectNodeContents(code);
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    say.textContent = "The command is selected. Copy it with the keyboard.";
    back(4000);
  };
  copy.onclick = () => (navigator.clipboard ? navigator.clipboard.writeText(command) : Promise.reject(new Error("no clipboard"))).then(
    () => { copy.replaceChildren(icon("check")); say.textContent = "Copied"; back(2000); }, select);
  return el("div", { className: "journey-command" }, code, copy, say);
}
let changesOpen = false;
export function changedFold(dir, n, link) {
  const data = getJson(`api/project/changes?dir=${encodeURIComponent(dir)}`);
  const lines = (added, removed) => [el("span", { className: "token-add" }, `+${added}`), " ", el("span", { className: "token-del" }, `\u2212${removed}`)];
  const counts = el("span", { className: "journey-changed-sum" });
  data.then((d) => counts.replaceChildren(...lines(d.changes.reduce((s, c) => s + c.added, 0), d.changes.reduce((s, c) => s + c.removed, 0))), () => {});
  const holder = el("div", { className: "journey-changed" });
  const button = el("button", { type: "button", className: "link-button journey-fold" }, icon("chevron"), `${plural(n, "file")} changed`, counts);
  let list = null;
  const draw = () => {
    button.ariaExpanded = String(changesOpen);
    if (changesOpen && !list) {
      holder.append((list = el("ul", { className: "journey-changed-list" }, el("li", { className: "muted" }, "Reading the changes."))));
      data.then(
        (d) => list.replaceChildren(...d.changes.map((c) => el("li", {}, el("code", {}, c.path), el("span", {}, ...lines(c.added, c.removed))))),
        (error) => list.replaceChildren(el("li", { className: "warn" }, `Cannot read the changes: ${error.message}`)));
    }
    if (list) list.hidden = !changesOpen;
  };
  button.onclick = () => {
    changesOpen = !changesOpen;
    draw();
  };
  holder.append(el("div", { className: "journey-changed-head" }, button, link));
  draw();
  return holder;
}
let skillsFoldOpen = false;
export function inToolsFold(n, body) {
  if (!n) return null;
  let made = null;
  const holder = el("div", { className: "journey-in-tools" });
  const button = el("button", { type: "button", className: "link-button journey-fold" });
  const draw = () => {
    const open = skillsFoldOpen;
    if (open && !made) holder.append((made = body()));
    if (made) made.hidden = !open;
    button.ariaExpanded = String(open);
    button.replaceChildren(icon("chevron"), `${open ? "Hide" : "Show"} ${plural(n, "skill")} in tools`);
  };
  button.onclick = () => {
    skillsFoldOpen = !skillsFoldOpen;
    draw();
  };
  holder.prepend(button);
  draw();
  return holder;
}
const MCP_STATES = {
  ok: [0, "ok", "connected"],
  listed: [1, "muted", "set up"],
  disabled: [2, "muted", "off"],
  off: [2, "muted", "off"],
  unknown: [3, "muted", "unknown"],
  absent: [4, "muted", "not on yet"],
  pending: [5, "warn", "not approved"],
  needs_login: [6, "warn", "sign in"],
  failed: [7, "fail", "failed"],
};
export const AGENT_LABELS = { claude: "Claude", codex: "Codex", opencode: "OpenCode", antigravity: "Antigravity", cursor: "Cursor", vscode: "VS Code", copilot: "Copilot" };
export const serverKey = (name) => name.replace(/^plugin:[^:]+:/, "").replace(/^claude\.ai /, "").toLowerCase();
export const newChecks = () => ({ files: new Map(), mcp: new Map(), off: null });
function filesOf(ctx, dir) {
  if (!ctx.files.has(dir)) {
    const check = getJson(`api/use/files?dir=${encodeURIComponent(dir)}`);
    check.catch(() => ctx.files.delete(dir));
    ctx.files.set(dir, check);
  }
  return ctx.files.get(dir);
}
function offPick(ctx, dir, choice) {
  return filesOf(ctx, dir).catch(() => ({})).then((files) => {
    if (!ctx.off || ctx.off.dir !== dir || ctx.off.choice !== choice) {
      const start = new Set(choice === "only" ? [] : files.mcpOff ?? []);
      ctx.off = { dir, choice, start, now: new Set(start) };
    }
    return ctx.off;
  });
}
function offChange(ctx) {
  const pick = ctx.off;
  if (!pick) return null;
  const same = pick.start.size === pick.now.size && [...pick.now].every((n) => pick.start.has(n));
  return same ? null : [...pick.now];
}
export function mcpList(ctx, p, servers, onOff, { extra = [], choice = null, onChecked = null, tools = [] } = {}) {
  const probe = (chip, names, dot, word) => ({ chip, names, dot, word });
  const serverChip = (server) => {
    const dot = el("span", { className: "journey-dot t-muted", ariaHidden: "true" });
    const word = el("span", { className: "journey-dot-word muted" });
    const chip = el("li", { className: "journey-mcp" }, dot, server.name,
      server.from && server.from !== server.name ? el("span", { className: "muted" }, ` from ${server.from}`) : null, word,
      wordTag(server.tag));
    return probe(chip, [server.name], dot, word);
  };
  const chips = servers.map(serverChip);
  const toolChips = tools.map((t) => {
    const hasDot = t.servers.length > 0 || t.off;
    const dot = hasDot ? el("span", { className: "journey-dot t-muted", ariaHidden: "true" }) : null;
    const word = el("span", { className: "journey-dot-word muted" }, t.off ? " · off" : "");
    const skills = t.skills.length ? el("span", { className: "muted" }, ` · ${plural(t.skills.length, "skill")}`) : null;
    const chip = el("li", { className: `journey-tool${t.tag === "gone" ? " gone" : ""}` }, dot, t.name, skills, word, wordTag(t.tag));
    return probe(chip, t.servers, dot, word);
  }).map((c) => ({ ...c, probes: c.names.length > 0 }));
  const probes = [...chips, ...toolChips.filter((c) => c.probes)];
  const others = el("div", { className: "journey-mcp-others", hidden: true });
  const checkButton = el("button", { type: "button", className: "icon-button", ariaLabel: "Check the status of each MCP server",
    title: "Check status: starts each server in each agent" }, icon("sync"));
  const holder = el("div", {},
    servers.length || extra.length
      ? el("ul", { className: "journey-names" }, ...chips.map((c) => c.chip), ...extra.map((x) => el("li", { className: `journey-mcp${x.tag === "gone" ? " gone" : ""}` },
        el("span", { className: "journey-dot t-muted", ariaHidden: "true" }), x.name, x.off ? el("span", { className: "journey-dot-word muted" }, " · off") : null, wordTag(x.tag))))
      : el("span", { className: "muted" }, "None from this mode"),
    others);
  const changed = (i) => (tools[i].tag ? 0 : 1);
  const ordered = toolChips.map((c, i) => [c.chip, changed(i)]).sort((x, y) => x[1] - y[1]).map(([chip]) => chip);
  holder.tools = tools.length ? toolPills(ordered) : el("span", { className: "muted" }, "No tools");
  holder.check = checkButton;
  const pickReady = offPick(ctx, p.dir, choice);
  const run = () => {
    checkButton.hidden = true;
    for (const { dot, word } of probes) {
      dot.className = "journey-dot checking";
      word.textContent = " · checking";
    }
    const fresh = !ctx.mcp.has(p.dir);
    if (fresh) {
      const check = getJson(`api/mcp?dir=${encodeURIComponent(p.dir)}`);
      check.catch(() => ctx.mcp.delete(p.dir));
      ctx.mcp.set(p.dir, check);
    }
    Promise.all([ctx.mcp.get(p.dir), pickReady]).then(([data, pick]) => {
      if (fresh) onChecked?.();
      const agents = data.agents ?? [];
      const found = new Set();
      const worstOf = (states) => states.reduce((w, st) => (MCP_STATES[st][0] > MCP_STATES[w][0] ? st : w), states[0] ?? "absent");
      for (const { names, chip, dot, word } of probes) {
        const rows = names.map((name) => (data.servers ?? []).find((s) => serverKey(s.name) === serverKey(name)));
        for (const row of rows) if (row) found.add(row.name);
        const each = agents.map((a) => [a, worstOf(rows.map((row) => row?.[a]?.state ?? "absent").filter((st) => MCP_STATES[st]))])
          .filter(([, st]) => MCP_STATES[st]);
        const worst = each.reduce((w, [, st]) => (MCP_STATES[st][0] > MCP_STATES[w][0] ? st : w), each.length ? each[0][1] : "absent");
        const [, tone, label] = MCP_STATES[worst];
        dot.className = `journey-dot t-${tone}`;
        word.className = worst === "ok" ? "visually-hidden" : `journey-dot-word ${tone === "muted" ? "muted" : `t-${tone}`}`;
        word.textContent = worst === "ok" ? ", connected" : ` · ${label}`;
        chip.title = each.length ? each.map(([a, st]) => `${AGENT_LABELS[a] ?? a}: ${MCP_STATES[st][2]}`).join(", ") : "No agent checked";
      }
      const listed = (name) => extra.some((x) => serverKey(x.name) === serverKey(name));
      const names = [...new Set([
        ...(data.servers ?? []).filter((s) => !found.has(s.name) && agents.some((a) => s[a]?.state === "ok")).map((s) => s.name),
        ...pick.now,
      ])].filter((name) => !listed(name));
      if (!names.length) return;
      const pill = (name) => {
        const said = el("span", { className: "visually-hidden" });
        const button = el("button", { type: "button", className: "journey-pill" },
          el("span", { className: "journey-dot", ariaHidden: "true" }), el("span", { className: "journey-pill-name" }, serverKey(name)), said);
        const draw = () => {
          const off = pick.now.has(name);
          button.classList.toggle("off", off);
          button.ariaPressed = String(!off);
          said.textContent = off ? ", off in this project" : ", on";
          button.title = off ? `Turn ${name} on again in this project` : `Leave ${name} off in this project`;
        };
        button.onclick = () => {
          if (pick.now.has(name)) pick.now.delete(name);
          else pick.now.add(name);
          draw();
          onOff?.();
        };
        draw();
        return el("li", {}, button);
      };
      others.hidden = false;
      holder.onShow?.();
      others.replaceChildren(
        el("p", { className: "muted small-text" }, "Also on in every mode. Click one to turn it off here."),
        el("ul", { className: "journey-names" }, ...names.map(pill)));
    }).catch((error) => {
      for (const { dot, word } of probes) {
        dot.className = "journey-dot t-muted";
        word.className = "journey-dot-word muted";
        word.textContent = " · not checked";
      }
      others.hidden = false;
      holder.onShow?.();
      others.replaceChildren(el("p", { className: "muted small-text" }, `Cannot check the servers: ${error.message}`));
    });
  };
  checkButton.onclick = run;
  if (ctx.mcp.has(p.dir)) run();
  return holder;
}
export function useBody(ctx, dir, role, choice, check) {
  const off = offChange(ctx);
  const merge = choice === "keep" && check?.approval;
  return { dir, role, ...(merge ? { yesFor: check.approval } : {}), onlyMode: choice === "only", ...(off ? { mcpOff: off } : {}), trustCodex: Boolean(ctx.trust), ...(ctx.dupes ? { duplicates: ctx.dupes } : {}) };
}
export const FILE_NOTES = {
  ".whystack/config.toml": "the mode pick",
  ".claude/settings.local.json": "plugins for Claude",
  ".codex/config.toml": "plugins and MCP servers for Codex",
  "~/.codex/config.toml": "Codex trust for this project",
  "~/.claude.json": "MCP servers for this project, and the ones it leaves off",
};
export function changeList(ctx, p, mcp, body) {
  const holder = el("div", { className: "journey-changes" }, el("p", { className: "muted small-text" }, "Checking the files…"));
  let files = null;
  const draw = () => {
    const shown = files.filter((f) => (!f.mcp || mcp || offChange(ctx)) && (f.path !== "~/.codex/config.toml" || ctx.trust));
    const asksTrust = files.some((f) => f.path === "~/.codex/config.toml");
    const trustBox = el("input", { type: "checkbox", checked: Boolean(ctx.trust) });
    trustBox.onchange = () => {
      ctx.trust = trustBox.checked;
      draw();
    };
    const made = shown.filter((f) => !f.exists).length;
    const full = el("a", { className: "diff-link", href: previewHref(p.dir), onclick: () => previewHref(p.dir, body(), reopen),
      title: "See each line that Apply will change. Nothing changes yet." }, icon("diff"), "Full diff", icon("chevron"));
    holder.replaceChildren(
      el("div", { className: "journey-changes-head" },
        el("p", { className: "muted small-text" }, `${plural(shown.length, "file")} that Apply writes · ${made} new, ${shown.length - made} existing`), full),
      el("ul", { ariaLabel: "Files that Apply writes" }, ...shown.map((f) => {
        const slash = f.path.lastIndexOf("/") + 1;
        return el("li", { title: FILE_NOTES[f.path] ?? "" },
          el("code", {}, el("span", { className: "muted" }, f.path.slice(0, slash)), f.path.slice(slash)),
          el("span", { className: `journey-change-mark ${f.exists ? "mod" : "add"}`, title: f.exists ? "Existing file" : "New file" },
            icon(f.exists ? "square-dot" : "square-plus"), el("span", { className: "visually-hidden" }, f.exists ? ", existing" : ", new")));
      })),
      ...(asksTrust ? [el("label", { className: "small-text" }, trustBox, " Trust this project in Codex. Codex then reads its .codex files and runs their hooks and MCP servers.")] : []));
  };
  holder.redraw = () => files && draw();
  filesOf(ctx, p.dir).then((data) => {
    files = data.files;
    draw();
  }).catch((error) => holder.replaceChildren(el("p", { className: "muted small-text" }, error.message)));
  return holder;
}
export let reopen = null;
export const keepReopen = (fn) => {
  reopen = fn;
};
