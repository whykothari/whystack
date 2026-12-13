import { el, icon, openInspector, inspectorOpen } from "./dom.js";

let pending = null;
let last = null;

const status = () => document.getElementById("check");

function problems(output) {
  return output.split("\n").filter(Boolean).map((line) => line.replace(/^whystack: /, ""));
}

function announce(text) {
  let live = document.getElementById("check-live");
  if (!live) {
    live = el("p", { id: "check-live", className: "visually-hidden", role: "status" });
    document.body.append(live);
  }
  live.textContent = text;
}

function setStatus(iconName, text, tone = "") {
  status().className = `status-item end ${tone}`.trim();
  status().replaceChildren(icon(iconName), text);
  announce(text === "Checking" ? "whystack check is running." : `whystack check: ${text}.`);
}

function showStatus(result) {
  if (result.error) return setStatus("warn", "Check did not run", "warning");
  if (result.ok) return setStatus("check", "Stack check passed");
  const count = problems(result.output).length;
  setStatus("warn", count === 1 ? "1 problem" : `${count} problems`, "warning");
}

export function runCheck() {
  if (pending) return pending;
  setStatus("sync", "Checking", "busy");
  pending = fetch("api/check", { method: "POST" })
    .then(async (response) => {
      const body = await response.json().catch(() => ({ error: response.statusText }));
      return response.ok ? body : { error: body.error ?? response.statusText };
    })
    .catch((error) => ({ error: error.message }))
    .then((result) => {
      last = result;
      pending = null;
      showStatus(result);
      document.dispatchEvent(new Event("whystack-check"));
      return result;
    });
  document.dispatchEvent(new Event("whystack-check"));
  return pending;
}

function showResult(result) {
  const again = el("button", { type: "button" }, "Run again");
  again.onclick = () => openCheck(true);
  let body;
  if (result.error) body = [el("p", { className: "warn" }, `The check did not run: ${result.error}`)];
  else if (result.ok) body = [el("p", {}, "All skills, links, configs, MCP files, and marketplaces pass.")];
  else body = [el("ul", { className: "problems" }, ...problems(result.output).map((line) => {
    const at = line.indexOf(": ");
    return at < 0 ? el("li", {}, line) : el("li", {}, el("code", {}, line.slice(0, at)), el("span", {}, line.slice(at + 2)));
  }))];
  openInspector(
    "whystack check",
    ...body,
    again,
    el("p", { className: "muted small-text gap" }, "It checks the working tree and the links on this computer."),
  );
}

export function checkRunning() {
  return pending !== null;
}

export function checkResult() {
  return pending ?? Promise.resolve(last);
}

export async function openCheck(fresh = false) {
  const title = "whystack check";
  openInspector(title, el("p", { className: "muted" }, "Checking skills, links, configs, MCP files, and marketplaces."));
  const result = fresh || !last ? await runCheck() : last;
  if (inspectorOpen() && document.getElementById("inspector-title").textContent === title) showResult(result);
}

export function setupCheck() {
  status().hidden = false;
  status().addEventListener("click", () => openCheck());
  announce("");
  runCheck();
}
