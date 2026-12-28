import { changeCounts, el, icon, plural, postJson, toast } from "./dom.js";
import { costText, lineDiff, modeHref, showMade } from "./modes.js";
import { addServers } from "./serveradd.js";
import { SUGGEST, firstSentence, group, lock, overlap, pickRow, sw, takenNames, toolsStep, words } from "./wizardparts.js";

const serverKey = (name, def) => def?.url ?? def?.httpUrl ?? (def?.command ? [def.command, ...(def.args ?? [])].join(" ") : `name:${name}`);
const defOf = (tool, name) => tool?.mcp?.value?.mcpServers?.[name];
const serverOnly = (tool) => tool.mcpServers.length === 1 && !tool.skills.length;

function serverGroups(w) {
  const { state, model, parent } = w;
  const p = parent();
  const groups = new Map();
  const put = (name, def, from) => {
    const key = serverKey(name, def);
    const g = groups.get(key) ?? { name, from: [] };
    g.from.push(from);
    groups.set(key, g);
  };
  for (const t of new Set([...(p?.tools ?? []), ...state.tools])) {
    const tool = model.tools.find((x) => x.name === t);
    for (const name of tool?.mcpServers ?? []) put(name, defOf(tool, name), { tool, locked: Boolean(p?.tools.includes(t)) });
  }
  for (const server of state.servers) put(server.name, server.definition, { server });
  return [...groups.values()];
}

function dropRepeats(w) {
  const { state } = w;
  const notes = [];
  for (const g of serverGroups(w).filter((x) => x.from.length > 1)) {
    const rank = (f) => (f.locked ? 0 : f.tool && !serverOnly(f.tool) ? 1 : f.tool ? 2 : 3);
    const [keep, ...rest] = [...g.from].sort((a, b) => rank(a) - rank(b));
    const label = (f) => (f.tool ? f.tool.name : f.server.name);
    const drop = rest.filter((f) => f.server || (!f.locked && serverOnly(f.tool)));
    for (const f of drop) {
      if (f.tool) state.tools.delete(f.tool.name);
      else state.servers = state.servers.filter((x) => x !== f.server);
    }
    if (drop.length) notes.push(`${drop.map(label).join(", ")} runs the same server as ${label(keep)}. Kept ${label(keep)} only.`);
  }
  return notes;
}

function serverSection(w) {
  const { state, parent, draw } = w;
  const p = parent();
  const groups = serverGroups(w);
  const twice = groups.filter((g) => g.from.length > 1)
    .map((g) => `${g.name} runs two times: ${g.from.map((f) => f.tool?.name ?? f.server.name).join(" and ")} each carry it with skills.`);
  const about = (from) => `From ${from.map((f) => (f.tool ? `plugin ${f.tool.name}` : "a new plugin")).join(", ")}`;
  const redo = () => {
    state.preview = null;
    draw();
  };
  const live = new Set(groups.map((g) => g.name));
  state.serversOff = (state.serversOff ?? []).filter((g) => !live.has(g.name));
  const rows = groups.map((g) => {
    const locked = g.from.find((f) => f.locked);
    const bundled = g.from.find((f) => f.tool && !serverOnly(f.tool));
    const control = locked ? lock(`from ${p.name}`) : bundled ? lock(`part of ${bundled.tool.name}`) : sw(g.name, true, () => {
      for (const f of g.from) {
        if (f.tool) state.tools.delete(f.tool.name);
        else state.servers = state.servers.filter((x) => x !== f.server);
      }
      state.serversOff.push(g);
      redo();
    });
    return pickRow(g.name, about(g.from), null, control);
  });
  const offRows = state.serversOff.map((g) => pickRow(g.name, about(g.from), null, sw(g.name, false, () => {
    for (const f of g.from) {
      if (f.tool) state.tools.add(f.tool.name);
      else state.servers.push(f.server);
    }
    state.serversOff = state.serversOff.filter((x) => x !== g);
    redo();
  })));
  const all = [...rows, ...offRows];
  if (!all.length) return null;
  return el("section", { className: "pick-group" },
    el("h3", {}, "MCP servers"),
    el("div", { className: "rows server-list" }, ...all),
    ...(state.repeats ?? []).map((text) => el("p", { className: "small-text muted" }, text)),
    ...twice.map((text) => el("p", { className: "small-text warn" }, text)));
}

export function pluginsStep(w) {
  return toolsStep(w, newServers(w));
}

export function tokenFields(server, hint) {
  const fields = (server.inputs ?? []).map((input) => {
    const field = el("input", { type: input.secret ? "password" : "text", autocomplete: "off", spellcheck: false, value: server.secrets?.[input.name] ?? "", placeholder: input.name, ariaLabel: `${input.name} for ${server.name}` });
    field.dataset.focusKey = `input:${server.name}:${input.name}`;
    field.oninput = () => {
      server.secrets = { ...(server.secrets ?? {}), [input.name]: field.value };
    };
    return el("label", { className: "token-field" }, el("span", { className: "muted small-text" }, input.name, input.secret ? hint : ""), field);
  });
  return fields.length ? el("span", { className: "token-fields" }, ...fields) : null;
}

function newServers(w) {
  const { state, model, modes, parent, cost, draw } = w;
  const p = parent();
  const c = cost();
  const seen = new Set([...(p?.tools ?? []), ...state.tools].flatMap((t) => model.tools.find((x) => x.name === t)?.mcpServers ?? []));
  const newRows = state.servers.map((s) => {
    const remove = sw(s.name, true, () => {
      state.servers = state.servers.filter((x) => x !== s);
      draw();
    });
    return pickRow(s.name, `New plugin · ${s.source === "mac" ? "from this Mac" : s.source === "registry" ? "from the registry" : "custom"}`, costText(c.server(s.name)), remove,
      tokenFields(s, " · goes to the Keychain at Apply"));
  });
  const names = takenNames(model, modes);
  const taken = (n) => n === state.name || names.has(n) || state.servers.some((s) => s.name === n) || seen.has(n);
  const add = el("button", { type: "button", className: "quiet add-server" }, icon("plus"), "Add a new MCP server");
  add.onclick = () => addServers({
    name: state.name, taken,
    onAdd: (picked) => {
      const owners = new Map(model.tools.flatMap((t) => t.mcpServers.map((n) => [serverKey(n, defOf(t, n)), t.name])));
      const reused = [];
      for (const s of picked) {
        const owner = s.definition ? owners.get(serverKey(s.name, s.definition)) : null;
        if (owner) {
          state.tools.add(owner);
          reused.push(owner);
        } else state.servers.push(s);
      }
      draw();
      toast(reused.length ? `${plural(picked.length, "server")} added. The stack has ${reused.join(", ")} already, so the mode uses it.` : `${plural(picked.length, "server")} added`);
    },
  });
  return el("section", { className: "pick-group" },
    el("div", { className: "step-head" }, el("h3", {}, "New MCP servers"), add),
    el("p", { className: "meta" }, "Each server that you add becomes a new plugin in plugins/."),
    newRows.length ? el("div", { className: "rows server-list" }, ...newRows) : el("p", { className: "muted small-text" }, "None."));
}

export function skillsStep(w) {
  const { state, modes, core, shelf, usage, parent, cost, draw, go } = w;
  const p = parent();
  const c = cost();
  const coreSkills = new Set(core?.skills ?? []);
  const from = new Set(p?.skills ?? []);
  const candidates = shelf.filter((s) => !coreSkills.has(s.name) && !from.has(s.name) && s.name !== state.name && !modes.some((m) => m.name === s.name));
  const toggle = (name) => {
    if (state.skills.has(name)) state.skills.delete(name);
    else state.skills.add(name);
    draw();
  };
  const row = (s) => pickRow(s.name, firstSentence(s.description), costText(c.skill(s.name)), sw(s.name, state.skills.has(s.name), () => toggle(s.name)));
  const q = state.skillQuery.trim().toLowerCase();
  const search = el("input", { type: "search", className: "search", placeholder: "Search all skills", ariaLabel: "Search all skills", value: state.skillQuery, spellcheck: false, dataset: { focusKey: "skill-search" } });
  search.oninput = () => {
    state.skillQuery = search.value;
    draw();
  };
  const on = candidates.filter((s) => state.skills.has(s.name));
  const rest = candidates.filter((s) => !state.skills.has(s.name));
  const own = words(`${state.name.replace(/-/g, " ")} ${state.description}`);
  const fits = rest.map((s) => [s, overlap(own, `${s.name.replace(/-/g, " ")} ${s.description}`)]).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1]).map(([s]) => s);
  const loads = new Map((usage?.skills ?? []).map((s) => [s.name, s.total ?? 0]));
  const often = rest.filter((s) => !fits.includes(s) && (loads.get(s.name) ?? 0) > 0).sort((a, b) => loads.get(b.name) - loads.get(a.name));
  const shownFits = fits.slice(0, SUGGEST);
  const shownOften = often.slice(0, SUGGEST);
  const others = rest.filter((s) => !shownFits.includes(s) && !shownOften.includes(s));
  const folded = (label, names) => (names.length ? el("details", { className: "more" }, el("summary", {}, label),
    el("div", { className: "chips" }, ...names.map((n) => el("span", { className: "chip static" }, n)))) : null);
  return el("div", {},
    el("p", { className: "muted" }, w.skillNote ?? `Pick skills from skills/. The mode names each one in its config. ${state.name || "The mode"} gets a skill of its own name too.`),
    search,
    q ? group("Search", null, candidates.filter((s) => `${s.name} ${s.description}`.toLowerCase().includes(q)).map(row)) ?? el("p", { className: "muted" }, "No skill matches.")
      : el("div", {},
        group("On", null, on.map(row)),
        group(`Fits ${state.name || "this mode"}`, "based on name and description", shownFits.map(row)),
        group("You use often", usage ? "from your agent logs" : "reading the logs", shownOften.map(row)),
        others.length ? el("details", { className: "more" }, el("summary", {}, `Show more (${others.length})`), el("div", { className: "rows" }, ...others.map(row))) : null),
    folded(`${plural(coreSkills.size, "skill")} always on, from core`, [...coreSkills]),
    p ? folded(`${plural(from.size, "skill")} from ${p.name}`, [...from]) : null,
    el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(1) }, "Back"), el("button", { type: "button", className: "primary", onclick: () => go(3) }, "Next")));
}

function pluginList(w) {
  const { state } = w;
  const p = w.parent();
  if (!p) return [...(state.plugins ?? [])];
  return p.plugins.filter((id) => !state.plugins || state.plugins.has(id));
}
function body(w, dry) {
  const { state } = w;
  return {
    dry,
    name: state.name,
    description: state.description.trim(),
    parent: state.parent,
    inherit: [...state.tools],
    plugins: pluginList(w),
    skills: [...state.skills],
    servers: state.servers.map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: dry ? {} : s.secrets ?? {} })),
  };
}

function tokenLine(chip) {
  return el("div", { className: "preview-line" }, el("span", { className: "preview-label" }, "Tokens"), chip);
}

function drawDiffs(holder, sums, files, button) {
  const counted = files.map((f) => ({ ...f, lines: lineDiff(f.before, f.after) }));
  const total = (kind, list) => list.filter((l) => l.kind === kind).length;
  sums.replaceChildren(...changeCounts(counted.reduce((s, f) => s + total("add", f.lines), 0), counted.reduce((s, f) => s + total("del", f.lines), 0)));
  holder.replaceChildren(
    el("p", { className: "muted small-text" }, `${plural(files.length, "file")} that ${button} writes · ${files.filter((f) => f.new).length} new`),
    el("div", { className: "preview-diffs" }, ...counted.map((f) => el("details", { className: "diff-file" },
      el("summary", {}, icon("chevron"), el("span", { className: "diff-path" }, f.path),
        el("span", { className: "diff-count" }, f.new ? el("span", { className: "muted" }, "new ") : null, ...changeCounts(total("add", f.lines), total("del", f.lines)))),
      el("div", { className: "diff" }, ...f.lines.map((l) => (l.kind === "hunk"
        ? el("div", { className: "diff-row diff-hunk" }, el("span", { className: "diff-hunk-text" }, l.text))
        : el("div", { className: `diff-row${l.kind === "same" ? "" : ` diff-${l.kind}`}` },
          el("span", { className: "diff-sign" }, l.kind === "add" ? "+" : l.kind === "del" ? "−" : " "),
          el("span", { className: "diff-text" }, l.text)))))))));
}

export function previewFrame(w, { url, body, button, writing, lines, extra = null, done }) {
  const { state, go } = w;
  const line = (n, label, text) => el("div", { className: "preview-line" },
    el("span", { className: "preview-label" }, label), el("span", { className: "preview-text" }, text),
    el("button", { type: "button", className: "link-button", onclick: () => go(n) }, "Edit", el("span", { className: "visually-hidden" }, ` ${label}`)));
  const list = (names) => (names.length ? names.join(", ") : "none");
  const holder = el("div", { className: "preview-files" }, el("p", { className: "muted", role: "status" }, `Reading what ${button} writes.`));
  const sums = el("span", { className: "diff-sums" });
  const status = el("p", { className: "small-text", role: "status" });
  const apply = el("button", { type: "button", className: "primary" }, button);
  const missing = state.servers.flatMap((s) => (s.inputs ?? []).filter((i) => i.secret && !s.secrets?.[i.name]).map((i) => `${s.name} ${i.name}`));
  const show = ({ files, error }) => {
    if (files) return drawDiffs(holder, sums, files, button);
    holder.replaceChildren(el("p", { className: "warn" }, error));
    apply.disabled = true;
  };
  if (state.preview) show(state.preview);
  else {
    postJson(url, body(true)).then(({ files }) => ({ files }), (error) => ({ error: error.message })).then((preview) => {
      state.preview = preview;
      if (state.step === 3) show(preview);
    });
  }
  apply.onclick = async () => {
    if (apply.ariaDisabled === "true") return;
    apply.ariaDisabled = "true";
    status.className = "small-text muted";
    status.textContent = writing;
    try {
      await done(await postJson(url, body(false)));
    } catch (error) {
      status.className = "small-text warn";
      status.textContent = error.message;
      apply.ariaDisabled = null;
    }
  };
  return el("div", {},
    el("div", { className: "preview-lines" }, ...lines(line, list)),
    extra,
    missing.length ? el("p", { className: "small-text warn" }, `No token typed for ${missing.join(", ")}. The server cannot sign in until you add it.`) : null,
    el("div", { className: "preview-head" }, el("h3", {}, "Full diff"), sums),
    holder,
    el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(2) }, "Back"), apply),
    status);
}

export function previewStep(w) {
  const { state, refresh, parent, tokens } = w;
  const repeats = dropRepeats(w);
  if (repeats.length) {
    state.repeats = [...(state.repeats ?? []), ...repeats];
    state.preview = null;
  }
  const p = parent();
  const outside = pluginList(w);
  return previewFrame(w, {
    url: "api/stack/mode",
    body: (dry) => body(w, dry),
    button: "Apply",
    writing: "Writing the files, then running whystack.",
    lines: (line, list) => [
      line(0, "Name", `${state.name} · ${p ? `sub-role of ${p.name}` : "role"}${state.template ? ` · from ${state.template}` : ""} · ${state.description.trim()}`),
      line(1, "Plugins", `${list([...state.tools, ...state.servers.map((s) => s.name)])}${outside.length ? ` · outside: ${outside.join(", ")}` : ""}`),
      line(2, "Skills", list([state.name, ...state.skills])),
      tokenLine(tokens()),
    ],
    extra: serverSection(w),
    done: async (result) => {
      const { name } = state;
      w.reset();
      showMade(name);
      await refresh(`Made ${name}.${result.warnings?.length ? ` ${result.warnings.join(" ")}` : ""}`);
      location.hash = modeHref(name);
    },
  });
}
