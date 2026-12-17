import { el, icon, postJson, toast } from "./dom.js";
import { costText, lineDiff, modeHref, showMade } from "./modes.js";
import { addServers } from "./serveradd.js";
import { SUGGEST, firstSentence, group, lock, overlap, pickRow, plural, sw, words } from "./wizardparts.js";

export function serversStep(w) {
  const { state, model, registry, parent, cost, draw, go } = w;
  const p = parent();
  const c = cost();
  const lockedRows = [];
  const seen = new Set();
  const lockRow = (name, from) => {
    if (seen.has(name)) return;
    seen.add(name);
    lockedRows.push(pickRow(name, null, costText(c.server(name)), lock(from)));
  };
  for (const t of [...(p?.tools ?? []), ...state.tools]) for (const s of model.tools.find((x) => x.name === t)?.mcpServers ?? []) lockRow(s, `from tool ${t}`);
  for (const s of p?.mcp ?? []) lockRow(s, `copied from ${p.name}`);
  const toggle = (name) => {
    if (state.mcp.has(name)) state.mcp.delete(name);
    else state.mcp.add(name);
    draw();
  };
  const shelfRows = registry.filter((s) => !seen.has(s)).map((s) => pickRow(s, "only this role · in mcp-registry/", costText(c.server(s)), sw(s, state.mcp.has(s), () => toggle(s))));
  const newRows = state.servers.map((s) => {
    const fields = (s.inputs ?? []).map((input) => {
      const field = el("input", { type: input.secret ? "password" : "text", autocomplete: "off", spellcheck: false, value: s.secrets?.[input.name] ?? "", placeholder: input.name, ariaLabel: `${input.name} for ${s.name}` });
      field.dataset.focusKey = `input:${s.name}:${input.name}`;
      field.oninput = () => {
        s.secrets = { ...(s.secrets ?? {}), [input.name]: field.value };
      };
      return el("label", { className: "token-field" }, el("span", { className: "muted small-text" }, input.name, input.secret ? " · goes to the Keychain at Apply" : ""), field);
    });
    const remove = sw(s.name, true, () => {
      state.servers = state.servers.filter((x) => x !== s);
      draw();
    });
    return pickRow(s.name, `Only this role · ${s.source === "mac" ? "from this Mac" : s.source === "registry" ? "from the registry" : "custom"}`, costText(c.server(s.name)), remove,
      fields.length ? el("span", { className: "token-fields" }, ...fields) : null);
  });
  const taken = (n) => registry.includes(n) || state.servers.some((s) => s.name === n) || seen.has(n);
  const add = el("button", { type: "button", className: "quiet add-server" }, icon("plus"), "Add a server");
  add.onclick = () => addServers({
    name: state.name, taken, stack: registry.filter((s) => !seen.has(s) && !state.mcp.has(s)),
    onAdd: (picked) => {
      for (const s of picked.filter((x) => x.source === "stack")) state.mcp.add(s.name);
      picked = picked.filter((x) => x.source !== "stack");
      state.servers.push(...picked);
      draw();
      if (picked.length) toast(`${plural(picked.length, "server")} added`);
    },
  });
  const rows = [...lockedRows, ...newRows, ...shelfRows];
  return el("div", {},
    el("div", { className: "step-head" }, el("p", { className: "muted" }, "The MCP servers of this mode. Tools bring their own servers. Add others for this mode only."), add),
    rows.length ? el("div", { className: "rows server-list" }, ...rows) : el("p", { className: "muted small-text" }, "No server yet."),
    el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(1) }, "Back"), el("button", { type: "button", className: "primary", onclick: () => go(3) }, "Next")));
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
    el("p", { className: "muted" }, `Pick skills from skills-registry/. The mode names each one in its config. ${state.name || "The mode"} gets a skill of its own name too.`),
    search,
    q ? group("Search", null, candidates.filter((s) => `${s.name} ${s.description}`.toLowerCase().includes(q)).map(row)) ?? el("p", { className: "muted" }, "No skill matches.")
      : el("div", {},
        group("On", null, on.map(row)),
        group(`Fits ${state.name || "this mode"}`, "based on name and description", shownFits.map(row)),
        group("You use often", usage ? "from your agent logs" : "reading the logs", shownOften.map(row)),
        others.length ? el("details", { className: "more" }, el("summary", {}, `Show more (${others.length})`), el("div", { className: "rows" }, ...others.map(row))) : null),
    folded(`${plural(coreSkills.size, "skill")} always on, from core`, [...coreSkills]),
    p ? folded(`${plural(from.size, "skill")} from ${p.name}`, [...from]) : null,
    el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(2) }, "Back"), el("button", { type: "button", className: "primary", onclick: () => go(4) }, "Next")));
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
    mcp: [...state.mcp],
    skills: [...state.skills],
    servers: state.servers.map((s) => ({ name: s.name, installed: s.source === "mac", definition: s.definition ?? null, secrets: dry ? {} : s.secrets ?? {} })),
  };
}

const changeCounts = (added, removed) => [el("span", { className: "token-add" }, `+${added}`), " ", el("span", { className: "token-del" }, `\u2212${removed}`)];

function tokenLine(t) {
  return el("div", { className: "preview-line" },
    el("span", { className: "preview-label" }, "Tokens"),
    el("span", { className: "preview-text" }, `about ${t.start} at start · about ${t.lazy} lazy${t.missing ? ` · ${plural(t.missing, "part")} not counted yet` : ""}`));
}

export function previewStep(w) {
  const { state, refresh, parent, go, totals } = w;
  const line = (n, label, text) => el("div", { className: "preview-line" },
    el("span", { className: "preview-label" }, label), el("span", { className: "preview-text" }, text),
    el("button", { type: "button", className: "link-button", onclick: () => go(n) }, "Edit", el("span", { className: "visually-hidden" }, ` ${label}`)));
  const list = (names, none = "none") => (names.length ? names.join(", ") : none);
  const holder = el("div", { className: "preview-files" }, el("p", { className: "muted", role: "status" }, "Reading what Apply writes."));
  const status = el("p", { className: "small-text", role: "status" });
  const apply = el("button", { type: "button", className: "primary" }, "Apply");
  const missing = state.servers.flatMap((s) => (s.inputs ?? []).filter((i) => i.secret && !s.secrets?.[i.name]).map((i) => `${s.name} ${i.name}`));
  const sums = el("span", { className: "diff-sums" });
  const drawFiles = (files) => {
    const counted = files.map((f) => ({ ...f, lines: lineDiff(f.before, f.after) }));
    const total = (kind, list) => list.filter((l) => l.kind === kind).length;
    sums.replaceChildren(...changeCounts(counted.reduce((s, f) => s + total("add", f.lines), 0), counted.reduce((s, f) => s + total("del", f.lines), 0)));
    holder.replaceChildren(
      el("p", { className: "muted small-text" }, `${plural(files.length, "file")} that Apply writes · ${files.filter((f) => f.new).length} new`),
      el("div", { className: "preview-diffs" }, ...counted.map((f) => el("details", { className: "diff-file" },
        el("summary", {}, icon("chevron"), el("span", { className: "diff-path" }, f.path),
          el("span", { className: "diff-count" }, f.new ? el("span", { className: "muted" }, "new ") : null, ...changeCounts(total("add", f.lines), total("del", f.lines)))),
        el("div", { className: "diff" }, ...f.lines.map((l) => (l.kind === "hunk"
          ? el("div", { className: "diff-row diff-hunk" }, el("span", { className: "diff-hunk-text" }, l.text))
          : el("div", { className: `diff-row${l.kind === "same" ? "" : ` diff-${l.kind}`}` },
            el("span", { className: "diff-sign" }, l.kind === "add" ? "+" : l.kind === "del" ? "−" : " "),
            el("span", { className: "diff-text" }, l.text)))))))));
  };
  if (state.preview?.files) drawFiles(state.preview.files);
  else if (state.preview?.error) holder.replaceChildren(el("p", { className: "warn" }, state.preview.error));
  else {
    postJson("api/stack/mode", body(w, true)).then((data) => {
      state.preview = { files: data.files };
      if (state.step === 4) drawFiles(data.files);
    }).catch((error) => {
      state.preview = { error: error.message };
      if (state.step === 4) {
        holder.replaceChildren(el("p", { className: "warn" }, error.message));
        apply.disabled = true;
      }
    });
  }
  apply.disabled = Boolean(state.preview?.error);
  apply.onclick = async () => {
    if (apply.ariaDisabled === "true") return;
    apply.ariaDisabled = "true";
    status.className = "small-text muted";
    status.textContent = "Writing the files, then running whystack.";
    try {
      const result = await postJson("api/stack/mode", body(w, false));
      const name = state.name;
      w.reset();
      showMade(name);
      await refresh(`Made ${name}.${result.warnings?.length ? ` ${result.warnings.join(" ")}` : ""}`);
      location.hash = modeHref(name);
    } catch (error) {
      status.className = "small-text warn";
      status.textContent = error.message;
      apply.ariaDisabled = null;
    }
  };
  const p = parent();
  return el("div", {},
    el("div", { className: "preview-lines" },
      line(0, "Name", `${state.name} · ${p ? `sub-role of ${p.name}` : "role"}${state.template ? ` · from ${state.template}` : ""} · ${state.description.trim()}`),
      line(1, "Tools", `${list([...state.tools])}${pluginList(w).length ? ` · plugins: ${pluginList(w).join(", ")}` : ""}`),
      line(2, "Servers", list([...state.mcp, ...state.servers.map((s) => s.name)])),
      line(3, "Skills", list([state.name, ...state.skills])),
      tokenLine(totals())),
    missing.length ? el("p", { className: "small-text warn" }, `No token typed for ${missing.join(", ")}. The server cannot sign in until you add it.`) : null,
    el("div", { className: "preview-head" }, el("h3", {}, "Full diff"), sums),
    holder,
    el("div", { className: "journey-foot" }, el("button", { type: "button", onclick: () => go(3) }, "Back"), apply),
    status);
}
