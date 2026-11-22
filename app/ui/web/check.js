import { el, icon, openInspector, inspectorOpen } from "./dom.js";

// The check reads the working tree and the links on this computer. It runs in about two seconds, so the page runs it on load.

let pending = null;
let last = null;

const status = () => document.getElementById("check");

function problems(output) {
  return output.split("\n").filter(Boolean).map((line) => line.replace(/^whystack: /, ""));
}

// The status bar item is a button, which a screen reader does not read when it changes. A hidden status line does.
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
  // Other parts of the page, such as Welcome, show the result too. The event tells them when a run starts and ends.
  // It goes out after pending is set, so a listener waits for this run, not the last one.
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

// The newest result, or the check that runs now. Null when no check has run.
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
  // The reader can close the inspector or open another item while the check runs. Then the result shows only in the status bar.
  if (inspectorOpen() && document.getElementById("inspector-title").textContent === title) showResult(result);
}

export function setupCheck() {
  status().hidden = false;
  status().addEventListener("click", () => openCheck());
  // The status line must exist before its first change, or a screen reader can miss it.
  announce("");
  runCheck();
}
