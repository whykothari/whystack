import { el, icon, badge, getJson, keepFocus, returnTo } from "./dom.js";
import { outsideServers } from "./edit.js";
import { group } from "./wizardparts.js";

function letter(name) {
  return el("span", { className: "server-icon letter", ariaHidden: "true" }, (name.match(/[a-z0-9]/i)?.[0] ?? "?").toUpperCase());
}

function serverIcon(server) {
  if (!server.icon) return letter(server.name);
  const img = el("img", { src: server.icon, alt: "", width: 24, height: 24 });
  const frame = el("span", { className: "server-icon", ariaHidden: "true" }, img);
  img.onerror = () => frame.replaceWith(letter(server.name));
  return frame;
}

function definitionOf(text) {
  const value = JSON.parse(text);
  const servers = value.mcpServers ?? value;
  if (servers.command || servers.url) return [[null, servers]];
  return Object.entries(servers).filter(([, d]) => d && typeof d === "object" && (d.command || d.url));
}

const TAG_TIPS = {
  hosted: "Runs on the maker's server. The agent connects to it by URL.",
  "runs on Mac": "A package that the agent starts on this Mac.",
  token: "Needs a token or key.",
};

function tagBadge(t) {
  const b = badge(t, t === "token" ? "warning" : "muted");
  if (TAG_TIPS[t]) b.title = TAG_TIPS[t];
  return b;
}

export function addServers(ctx) {
  const { name, taken, onAdd, stack = [], inputs = false } = ctx;
  const picks = new Map();
  let side = "installed";
  let asking = false;
  let installed = null;
  let publicList = null;
  let publicError = null;
  let timer = null;
  let custom = null;
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close (Esc)" }, icon("close"));
  const sideButtons = el("div", { className: "pill-pair", role: "group", ariaLabel: "Where to look" });
  const search = el("input", { type: "search", className: "search", spellcheck: false, autocomplete: "off" });
  const menu = el("details", { className: "custom-menu" }, el("summary", { className: "button" }, "Custom", icon("chevron")),
    el("div", { className: "custom-menu-list" },
      ...[["url", "Server URL"], ["command", "Command"], ["json", "Paste JSON"]].map(([id, label]) => el("button", { type: "button", onclick: () => {
        custom = id;
        menu.open = false;
        draw();
        list.querySelector("input, textarea")?.focus();
      } }, label))));
  const list = el("div", { className: "modal-body server-pick-list server-cards" });
  const count = el("p", { className: "muted", role: "status" });
  const addButton = el("button", { type: "button", className: "primary" });
  const tools = el("div", { className: "server-modal-tools" }, sideButtons, search, menu);
  const cancel = el("button", { type: "button" });
  const dialog = el("dialog", { className: "app-modal server-modal", ariaLabel: `Add servers to ${name}` },
    el("header", { className: "modal-head" }, el("h2", {}, `Add servers to ${name}`), close),
    tools,
    list,
    el("footer", { className: "modal-foot" }, count, cancel, addButton));
  const inputRows = () => [
    el("p", { className: "muted" }, "Type the values that these servers need. A token goes to the macOS Keychain, and the stack file holds only ${NAME}."),
    ...[...picks.values()].filter((pick) => pick.inputs?.length).map((pick) => el("div", { className: "custom-form" },
      el("h3", {}, pick.title ?? pick.name),
      ...pick.inputs.map((input) => {
        const field = el("input", { type: input.secret ? "password" : "text", autocomplete: "off", spellcheck: false, value: pick.secrets?.[input.name] ?? "", placeholder: input.name, ariaLabel: `${input.name} for ${pick.name}` });
        field.dataset.focusKey = `input:${pick.name}:${input.name}`;
        field.oninput = () => {
          pick.secrets = { ...(pick.secrets ?? {}), [input.name]: field.value };
        };
        return el("label", {}, el("span", { className: "muted" }, input.name, input.secret ? " · goes to the Keychain" : ""), field);
      }))),
  ];
  const unique = (base) => {
    let n = base;
    for (let i = 2; taken(n) || [...picks.values()].some((p) => p.name === n); i++) n = `${base}-${i}`;
    return n;
  };
  const toggle = (key, make) => {
    if (picks.has(key)) picks.delete(key);
    else picks.set(key, make());
    draw();
  };
  const addRow = (key, server, sub, tags, make) => {
    const on = picks.has(key);
    const button = el("button", { type: "button", className: on ? "added" : "", ariaPressed: String(on), onclick: () => toggle(key, make) },
      ...(on ? [icon("check"), "Added"] : [icon("plus"), el("span", { className: "visually-hidden" }, `Add ${server.title ?? server.name}`)]));
    button.dataset.focusKey = `add:${key}`;
    return el("div", { className: "row server-pick" },
      serverIcon(server),
      el("span", { className: "pick-text" },
        el("span", { className: "pick-name" }, server.title ?? server.name), tags.length ? el("span", { className: "pick-tags" }, ...tags.map((t) => tagBadge(t))) : null,
        sub ? el("span", { className: "muted small-text clamp" }, sub) : null),
      button);
  };
  const customForm = () => {
    const status = el("p", { className: "small-text warn", role: "status" });
    const nameInput = el("input", { type: "text", placeholder: "name", spellcheck: false, autocomplete: "off", ariaLabel: "Server name" });
    const fields = {
      url: el("input", { type: "url", placeholder: "https://example.com/mcp", ariaLabel: "Server URL", spellcheck: false }),
      command: el("input", { type: "text", placeholder: "npx -y some-mcp-server", ariaLabel: "Command", spellcheck: false }),
      json: el("textarea", { className: "code-edit", rows: 8, ariaLabel: "Server JSON", spellcheck: false, placeholder: '{ "mcpServers": { "name": { "command": "..." } } }' }),
    };
    const done = () => {
      try {
        let made = [];
        if (custom === "url") {
          const url = fields.url.value.trim();
          if (!/^https:\/\/\S+$/.test(url)) throw new Error("Type an https:// address.");
          made = [[nameInput.value.trim(), { type: "streamable-http", url }]];
        } else if (custom === "command") {
          const parts = fields.command.value.trim().split(/\s+/).filter(Boolean);
          if (!parts.length) throw new Error("Type a command.");
          made = [[nameInput.value.trim(), { type: "stdio", command: parts[0], args: parts.slice(1) }]];
        } else {
          made = definitionOf(fields.json.value).map(([n, d]) => [n ?? nameInput.value.trim(), d]);
          if (!made.length) throw new Error("The JSON has no server with a command or a url.");
        }
        for (const [raw, definition] of made) {
          const base = (raw || "").toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "");
          if (!base) throw new Error("Type a name for the server.");
          const key = `custom:${base}:${picks.size}`;
          picks.set(key, { name: unique(base), source: "custom", definition, inputs: [] });
        }
        custom = null;
        draw();
      } catch (error) {
        status.textContent = error instanceof SyntaxError ? "The JSON is not valid." : error.message;
      }
    };
    return el("div", { className: "custom-form" },
      el("h3", {}, { url: "Server URL", command: "Command", json: "Paste JSON" }[custom]),
      custom === "json" ? null : el("label", {}, el("span", { className: "muted" }, "Name"), nameInput),
      el("label", {}, el("span", { className: "muted" }, { url: "Address", command: "Command and arguments", json: "JSON" }[custom]), fields[custom]),
      custom === "json" ? el("p", { className: "meta" }, "Do not paste a token. Write ${NAME} in its place, and type the token on the Servers step.") : null,
      el("div", { className: "button-row" }, el("button", { type: "button", className: "primary", onclick: done }, "Select"), el("button", { type: "button", onclick: () => { custom = null; draw(); } }, "Back")),
      status);
  };
  const draw = () => keepFocus(dialog, () => {
    sideButtons.replaceChildren(...[
      el("button", { type: "button", ariaPressed: String(side === "installed"), onclick: () => { side = "installed"; draw(); } }, `Installed · ${installed ? installed.length + stack.length : "…"}`),
      el("button", { type: "button", ariaPressed: String(side === "public"), onclick: () => { side = "public"; draw(); if (!publicList) find(); } }, "Public"),
    ].filter(Boolean));
    search.placeholder = { installed: "Search the servers of the stack and this Mac", public: "Search the public MCP registry" }[side];
    search.ariaLabel = search.placeholder;
    tools.hidden = asking;
    cancel.textContent = asking ? "Back" : "Cancel";
    const q = search.value.trim().toLowerCase();
    let rows;
    if (asking) {
      rows = inputRows();
    } else if (custom) {
      rows = [customForm()];
    } else if (side === "installed") {
      const inStack = stack.filter((s) => !q || s.includes(q)).map((s) => addRow(`stack:${s}`, { name: s }, "In the stack, mcp-registry/", ["stack"], () => ({ name: s, source: "stack", inputs: [] })));
      const onMac = (installed ?? []).filter((s) => !q || s.name.toLowerCase().includes(q))
        .map((s) => addRow(`mac:${s.name}`, s, `On this Mac · ${s.agents}`, ["Mac"], () => ({ name: unique(s.name.toLowerCase().replace(/[^a-z0-9-]+/g, "-")), source: "mac", installed: true, from: s.name, inputs: [] })));
      rows = [...inStack, ...onMac];
      if (installed === null) rows.push(el("p", { className: "muted" }, "Reading the servers on this Mac."));
      else if (!rows.length) rows = [el("p", { className: "muted" }, stack.length || installed.length ? "No server matches." : "No server in the stack or on this Mac.")];
    } else {
      rows = publicError ? [el("p", { className: "warn" }, publicError)]
        : publicList === null ? [el("p", { className: "muted" }, "Searching the public MCP registry.")]
          : publicList.length ? publicList.map((s) => addRow(`reg:${s.id}`, s, s.description, [s.inputs.some((i) => i.secret) ? "token" : null, s.remote ? "hosted" : "runs on Mac"].filter(Boolean),
            () => ({ name: unique(s.name), source: "registry", definition: s.definition, inputs: s.inputs, icon: s.icon, title: s.title })))
            : [el("p", { className: "muted" }, "No server in the registry matches.")];
    }
    list.replaceChildren(...rows);
    count.textContent = `${picks.size} selected`;
    addButton.textContent = asking ? `Add to ${name}` : `Add to ${name} (${picks.size})`;
    addButton.disabled = picks.size === 0;
  });
  const find = () => {
    publicError = null;
    const q = search.value.trim();
    getJson(`api/mcp/registry?q=${encodeURIComponent(q)}`).then((data) => {
      if (search.value.trim() !== q || side !== "public") return;
      publicList = data.servers ?? [];
      publicError = data.error && !publicList.length ? data.error : null;
      draw();
    }).catch((error) => {
      publicError = error.message;
      draw();
    });
  };
  search.oninput = () => {
    if (side === "public") {
      clearTimeout(timer);
      timer = setTimeout(find, 350);
    } else {
      draw();
    }
  };
  addButton.onclick = () => {
    if (inputs && !asking && [...picks.values()].some((pick) => pick.inputs?.length)) {
      asking = true;
      draw();
      list.querySelector("input")?.focus();
      return;
    }
    onAdd([...picks.values()]);
    dialog.close();
  };
  cancel.onclick = () => {
    if (!asking) return dialog.close();
    asking = false;
    draw();
  };
  close.onclick = () => dialog.close();
  const back = returnTo(document.activeElement);
  dialog.addEventListener("close", () => {
    clearTimeout(timer);
    dialog.remove();
    setTimeout(back);
  });
  let down = false;
  dialog.addEventListener("pointerdown", (event) => (down = event.target === dialog));
  dialog.addEventListener("click", (event) => {
    if (down && event.target === dialog) dialog.close();
    down = false;
  });
  getJson("api/mcp?dir=~").then((data) => {
    installed = outsideServers(data).filter((s) => !s.name.startsWith("plugin:") && !s.name.includes(" ")).map((s) => ({
      name: s.name, agents: ["claude", "codex"].filter((a) => s[a]).map((a) => (a === "claude" ? "Claude" : "Codex")).join(" · "),
    }));
    draw();
  }).catch(() => {
    installed = [];
    draw();
  });
  draw();
  document.body.append(dialog);
  dialog.showModal();
  search.focus();
}
