import { el, icon, badge, getJson, focusLost, toast, keepFocus, announce } from "./dom.js";

const STATE = {
  ok: ["ok", "on"],
  missing: ["missing", "warning"],
  broken: ["broken", "warning"],
  file: ["real file", "warning"],
  other: ["links elsewhere", "warning"],
};
export function stateBadge(state) {
  const [text, tone] = STATE[state] ?? [state, "muted"];
  return badge(text, tone);
}
export function plural(n, word) {
  return `${n} ${word}${n === 1 ? "" : "s"}`;
}
export function stat(value, label) {
  const text = typeof value === "number" ? value.toLocaleString() : String(value);
  return el("div", { className: "stat" }, el("b", {}, text), el("span", { className: "muted" }, label));
}
export function cached(url) {
  let promise = null;
  return {
    get: () => (promise ??= getJson(url)),
    forget: () => (promise = null),
    refresh: () => keepOnFail(getJson(url), (next) => (promise = next)),
  };
}
function keepOnFail(next, keep) {
  return next.then((data) => {
    keep(next);
    return data;
  });
}
export function savedFirst(url) {
  let promise = null;
  let fresh = false;
  return {
    get: () => (promise ??= getJson(fresh ? `${url}?fresh=1` : url)),
    forget: () => {
      promise = null;
      fresh = true;
    },
    refresh: () => {
      fresh = true;
      return keepOnFail(getJson(`${url}?fresh=1`), (next) => (promise = next));
    },
  };
}
export function freshAfterSaved(data, source, rerender) {
  if (!data.cached) return;
  const read = (tries) => source.refresh().then(rerender, (error) => {
    if (tries > 1) setTimeout(() => read(tries - 1), RETRY_WAIT);
    else toast(`Could not read again: ${sentence(error.message)} The page shows the saved copy.`);
  });
  read(2);
}
const RETRY_WAIT = 3000;
export const sentence = (text) => `${text}`.replace(/\.?$/, ".");
export const mac = cached("api/mac");
export const projects = cached("api/projects");
export const usage = savedFirst("api/usage");
export const providers = savedFirst("api/providers");
export function asyncArea(source, title, line, build, rerender) {
  const h1 = el("h1");
  const head = (data) => {
    h1.textContent = typeof title === "function" ? title(data) : title;
    return [title ? h1 : null, line ? el("p", { className: "muted" }, line) : null];
  };
  const status = el("p", { className: "muted", role: "status" }, "Reading this computer.");
  const holder = el("div", {}, ...head(null), status);
  const fill = (...nodes) => {
    keepFocus(holder, () => holder.replaceChildren(...nodes.filter(Boolean)));
    focusLost();
  };
  const redraw = () => holder.isConnected && rerender();
  const retry = el("button", { type: "button" }, icon("sync"), "Try again");
  const read = () => source.get()
    .then((data) => {
      const onRetry = document.activeElement === retry;
      fill(...head(data), ...build(data, redraw, reload));
      if (onRetry && title) {
        h1.tabIndex = -1;
        h1.focus();
      }
    })
    .catch((error) => {
      status.className = "warn";
      status.textContent = error.message;
      retry.ariaDisabled = null;
      if (!retry.isConnected) fill(...head(null), status, el("div", { className: "button-row" }, retry));
    });
  const reload = () => source.refresh().then(
    (data) => fill(...head(data), ...build(data, redraw, reload)),
    (error) => toast(`The page could not read again: ${error.message}`));
  retry.onclick = () => {
    if (retry.ariaDisabled === "true") return;
    retry.ariaDisabled = "true";
    status.className = "muted";
    status.textContent = "Reading again.";
    source.forget();
    read();
  };
  read();
  return [holder];
}
export function again(source, rerender, label = "Read again", className = "") {
  const button = el("button", { type: "button", className }, icon("sync"), label);
  button.dataset.again = label;
  button.onclick = async () => {
    if (button.ariaDisabled === "true") return;
    button.ariaDisabled = "true";
    button.lastChild.textContent = "Reading…";
    announce("Reading again.");
    const error = await source.refresh().then(() => null, (e) => e);
    if (!error) announce("The read is done. The page shows the new data.");
    else toast(`Could not read again: ${sentence(error.message)} The page shows the last copy.`);
    button.ariaDisabled = "false";
    button.lastChild.textContent = label;
    if (!button.isConnected) return;
    const kept = document.activeElement === button || document.activeElement === document.body;
    rerender();
    if (kept) setTimeout(() => document.querySelector(`button[data-again="${label}"]`)?.focus());
  };
  return button;
}
