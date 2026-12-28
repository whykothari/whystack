import { el, icon, getJson, postJson, keepFocus, toast } from "./dom.js";
import { modal } from "./serveradd.js";
import { findAll } from "./search.js";
import { withMark } from "./marks.js";
import { siteLink } from "./providerdetail.js";

const states = {
  queued: "Queued behind another install.",
  running: "Installing.",
  done: "Installed. Reading the providers again.",
  failed: "The install failed.",
};
const fields = (p) => ({ name: p.name, text: [p.company, p.description, p.id].join(" ") });

function choice(p, registry) {
  const agent = p.install ? null : registry;
  return {
    ...p,
    site: p.site || agent?.website,
    installId: agent?.installable ? "acp-" + agent.id : p.id,
    steps: p.install ? [{ code: p.install }] : agent?.installable ? agent.steps : [],
  };
}

function confirmInstall(dialog, body, p, back, refresh) {
  const previous = el("button", { type: "button", className: "small", onclick: back }, icon("chevronLeft"), "Back");
  const title = el("h3", { tabIndex: -1 }, `Install ${p.name}?`);
  const status = el("p", { role: "status" });
  const output = el("pre", {});
  const cancel = el("button", { type: "button", onclick: () => dialog.close() }, "Cancel");
  const install = el("button", { type: "button", className: "primary" }, "Install");
  const steps = p.steps.map((step) => el("li", {}, step.title, el("code", {}, step.code)));
  body.replaceChildren(el("div", { className: "provider-confirm" }, previous, title,
    el("p", {}, p.install ? "whystack runs this command." : `whystack follows the ACP registry steps for ${p.name}.`),
    el("ol", {}, ...steps),
    el("p", { className: "warn" }, "This downloads a program and installs it on this Mac."),
    siteLink(p.name, p.site, p.id), status, output,
    el("div", { className: "button-row" }, cancel, install)));
  body.scrollTop = 0;
  title.focus();
  const busy = (value) => {
    previous.disabled = value;
    install.ariaDisabled = String(value);
    cancel.textContent = value ? "Close" : "Cancel";
  };
  function failed(error) {
    status.textContent = error.message;
    busy(false);
    if (!dialog.open) toast(error.message);
  }
  async function poll() {
    try {
      const { jobs } = await getJson("api/updates/jobs");
      const job = jobs.find((j) => j.id === "install:" + p.installId);
      if (!job) throw new Error("Could not find the install job.");
      status.textContent = states[job.state] ?? job.state;
      output.textContent = job.output || "";
      if (["running", "queued"].includes(job.state)) return setTimeout(poll, 2000);
      if (job.state !== "done") return failed(new Error(status.textContent));
      const data = await refresh();
      if (!dialog.open) return;
      if (!data) {
        status.textContent = "Installed. Close this window and refresh Providers.";
        return;
      }
      const company = data.companies.find((c) => c.products.some((row) => row.id === p.installId || row.id === p.id));
      dialog.close();
      location.hash = "#/providers/" + encodeURIComponent(company?.name || p.company);
    } catch (error) {
      failed(error);
    }
  }
  install.onclick = async () => {
    if (install.ariaDisabled === "true") return;
    busy(true);
    status.textContent = "Starting the install.";
    output.textContent = "";
    try {
      await postJson("api/providers/install", { id: p.installId });
      poll();
    } catch (error) {
      failed(error);
    }
  };
}

export function addProvider(missing, refresh) {
  const search = el("input", { type: "search", className: "search", placeholder: "Find a provider", ariaLabel: "Find a provider",
    spellcheck: false, autocomplete: "off", autofocus: true });
  const count = el("span", { className: "visually-hidden", role: "status" });
  const list = el("div", {});
  const body = el("div", { className: "modal-body" }, list);
  const bar = el("div", { className: "provider-search" }, search, count);
  const dialog = modal("Add provider", "provider-modal", bar, body);
  let agents = [];
  const message = el("p", { role: "status", className: "muted" });
  const reload = el("button", { type: "button", className: "small", ariaLabel: "Refresh the ACP registry", onclick: () => read(true) }, icon("sync"), "Refresh");
  const heading = el("div", { className: "product-head" }, el("h3", {}, "More agents"), reload);

  function open(p) {
    const top = body.scrollTop;
    bar.hidden = true;
    confirmInstall(dialog, body, p, () => {
      bar.hidden = false;
      body.replaceChildren(list);
      body.scrollTop = top;
      const target = list.querySelector(`[data-focus-key="install-${CSS.escape(p.id)}"]`);
      (target ?? search).focus({ preventScroll: true });
    }, refresh);
  }
  function item(p) {
    const text = el("span", { className: "provider-name" }, p.name, el("span", { className: "muted" }, p.company),
      p.description ? el("span", { className: "dupe-about", title: p.description }, p.description) : null);
    const action = p.steps.length ? el("button", { type: "button", className: "small", ariaLabel: `Install ${p.name}`,
      dataset: { focusKey: "install-" + p.id }, onclick: () => open(p) }, "Install") : siteLink(p.name, p.site, p.id);
    return el("div", { className: "plain-row" }, withMark(text, p.name, null, 28), action ?? el("span", { className: "muted" }, "No site"));
  }
  function section(items) {
    return items.length ? el("div", { className: "plain-rows" }, ...items.map(item)) : el("p", { className: "muted" }, "No matches.");
  }
  function draw() {
    const known = findAll(missing(), search.value, fields).map((p) => choice(p, agents.find((a) => a.provider === p.id && a.installable)));
    const more = findAll(agents.filter((a) => !a.provider && !a.installed), search.value, fields)
      .map((a) => choice({ ...a, id: "acp-" + a.id }, a));
    const results = more.length || reload.ariaDisabled !== "true" ? section(more) : el("div", {});
    keepFocus(list, () => list.replaceChildren(el("h3", {}, "Agents that whystack knows"), section(known),
      heading, message, results));
    const total = known.length + more.length;
    count.textContent = `${total} ${total === 1 ? "result" : "results"}`;
  }
  async function read(fresh) {
    if (reload.ariaDisabled === "true") return;
    reload.ariaDisabled = "true";
    message.className = "muted";
    message.textContent = "Reading the ACP registry.";
    try {
      const answer = await getJson(fresh ? "api/acp?fresh=1" : "api/acp");
      agents = answer.agents;
      message.textContent = "";
      if (answer.error) throw new Error(answer.error);
    } catch (error) {
      message.className = "warn";
      message.textContent = "The registry did not answer. " + (agents.length ? "Showing the saved copy. " : "") + error.message;
    } finally {
      reload.ariaDisabled = "false";
      draw();
    }
  }
  search.oninput = () => {
    body.scrollTop = 0;
    draw();
  };
  search.focus();
  read(false);
  draw();
  return () => { if (dialog.open) draw(); };
}
