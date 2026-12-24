import { el, icon, returnTo } from "./dom.js";
import { marketBrowse } from "./marketplace.js";
import { serverPick } from "./marketreg.js";

function definitionOf(text) {
  const value = JSON.parse(text);
  const servers = value.mcpServers ?? value;
  if (servers.command || servers.url) return [[null, servers]];
  return Object.entries(servers).filter(([, d]) => d && typeof d === "object" && (d.command || d.url));
}

export function modal(title, className, ...parts) {
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close (Esc)" }, icon("close"));
  const dialog = el("dialog", { className: `app-modal ${className}`, ariaLabel: title },
    el("header", { className: "modal-head" }, el("h2", {}, title), close), ...parts);
  close.onclick = () => dialog.close();
  const back = returnTo(document.activeElement);
  dialog.addEventListener("close", () => {
    dialog.remove();
    setTimeout(back);
  });
  let down = false;
  dialog.addEventListener("pointerdown", (event) => (down = event.target === dialog));
  dialog.addEventListener("click", (event) => {
    if (down && event.target === dialog) dialog.close();
    down = false;
  });
  document.body.append(dialog);
  dialog.showModal();
  return dialog;
}

const FORMS = [["url", "Server URL"], ["command", "Command"], ["json", "Paste JSON"]];

function customServers(pick, onAdd, done) {
  let kind = "url";
  const status = el("p", { className: "small-text warn", role: "status" });
  const nameInput = el("input", { type: "text", placeholder: "name", spellcheck: false, autocomplete: "off", ariaLabel: "Server name" });
  const fields = {
    url: el("input", { type: "url", placeholder: "https://example.com/mcp", ariaLabel: "Server URL", spellcheck: false }),
    command: el("input", { type: "text", placeholder: "npx -y some-mcp-server", ariaLabel: "Command", spellcheck: false }),
    json: el("textarea", { className: "code-edit", rows: 8, ariaLabel: "Server JSON", spellcheck: false, placeholder: '{ "mcpServers": { "name": { "command": "..." } } }' }),
  };
  const kinds = el("div", { className: "pill-pair", role: "group", ariaLabel: "Kind of server" });
  const form = el("div", { className: "custom-form" });
  const draw = () => {
    kinds.replaceChildren(...FORMS.map(([id, label]) => el("button", { type: "button", ariaPressed: String(kind === id), onclick: () => {
      kind = id;
      draw();
      fields[id].focus();
    } }, label)));
    form.replaceChildren(...[
      kind === "json" ? null : el("label", {}, el("span", { className: "muted" }, "Name"), nameInput),
      el("label", {}, el("span", { className: "muted" }, { url: "Address", command: "Command and arguments", json: "JSON" }[kind]), fields[kind]),
      kind === "json" ? el("p", { className: "meta" }, "Do not paste a token. Write ${NAME} in its place, and type the token on the Servers step.") : null,
      status].filter(Boolean));
  };
  const add = el("button", { type: "button", className: "primary" }, "Add");
  const dialog = modal("Custom MCP server", "custom-modal", el("div", { className: "modal-body" }, kinds, form), el("footer", { className: "modal-foot" }, add));
  add.onclick = () => {
    try {
      let made;
      if (kind === "url") {
        const url = fields.url.value.trim();
        if (!/^https:\/\/\S+$/.test(url)) throw new Error("Type an https:// address.");
        made = [[nameInput.value.trim(), { type: "streamable-http", url }]];
      } else if (kind === "command") {
        const parts = fields.command.value.trim().split(/\s+/).filter(Boolean);
        if (!parts.length) throw new Error("Type a command.");
        made = [[nameInput.value.trim(), { type: "stdio", command: parts[0], args: parts.slice(1) }]];
      } else {
        made = definitionOf(fields.json.value).map(([n, d]) => [n ?? nameInput.value.trim(), d]);
        if (!made.length) throw new Error("The JSON has no server with a command or a url.");
      }
      const list = made.map(([raw, definition]) => {
        if (!/[a-z0-9]/i.test(raw ?? "")) throw new Error("Type a name for the server.");
        return { ...pick.custom(raw), definition };
      });
      onAdd(list);
      dialog.close();
      done();
    } catch (error) {
      status.textContent = error instanceof SyntaxError ? "The JSON is not valid." : error.message;
    }
  };
  draw();
  fields.url.focus();
}

export function marketModal({ title, tab, refresh = async () => {}, onAdd, taken = () => false, onPlugin, extra }) {
  let dialog = null;
  const done = () => dialog?.close();
  const pick = serverPick(taken);
  const { search, bar, status, body } = marketBrowse(refresh, { tab, onAdd, pick, onPlugin, done });
  const custom = onAdd ? el("button", { type: "button", onclick: () => customServers(pick, onAdd, done) }, icon("plus"), "Custom server") : extra?.(done);
  dialog = modal(title, "market-modal", el("div", { className: "market-modal-tools" }, bar, custom), el("div", { className: "modal-body" }, status, body));
  search.focus();
}

export const addServers = ({ name, ...rest }) => marketModal({ title: `Add MCP servers to ${name}`, tab: "mcp", ...rest });
