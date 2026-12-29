import { el, icon, getJson, postJson, toast, announce } from "./dom.js";
import { soonIfOld } from "./sources.js";

const LEVEL = {
  fix: { rank: 1, icon: "warn" },
  decide: { rank: 2, icon: "plug" },
  change: { rank: 3, icon: "info" },
  info: { rank: 4, icon: "info" },
};

const SECONDS = 8;
const READ_EVERY = 15 * 60 * 1000;

let root = null;
let data = null;
let at = 0;
let atKey = null;

const still = matchMedia("(prefers-reduced-motion: reduce)");

function enter(n, side) {
  n.getAnimations().forEach((a) => a.cancel());
  n.classList.remove("before", "after");
  n.classList.add("current");
  if (still.matches) return;
  const timing = { delay: 250, fill: "backwards" };
  n.animate([{ transform: `translateX(${side === "after" ? 16 : -16}px)` }, { transform: "none" }], { ...timing, duration: 1200, easing: "cubic-bezier(0.22, 1, 0.36, 1)" });
  n.animate([{ opacity: 0, filter: "blur(1px)" }, { opacity: 1, filter: "none" }], { ...timing, duration: 900, easing: "cubic-bezier(0.25, 0.1, 0.25, 1)" });
}

const providersLink = (agent) => `#/providers/${encodeURIComponent(agent.company ?? "")}`;
const names = (list) => list.map((a) => a.name).join(", ");

async function send(url, body, done) {
  try {
    data = await postJson(url, body);
    if (done) announce(done);
    draw();
    window.dispatchEvent(new CustomEvent("whystack:connections"));
  } catch (error) {
    toast(error.message);
  }
}

const connect = (ids, done) => send("api/connections/set", { ids, on: true }, done);
const dismiss = (id) => send("api/connections/dismiss", { id });

const WHY = {
  signed_out: "It is signed out.",
  unchecked: "whystack could not check its sign-in.",
  missing: "It is not installed now.",
};

export function noticesOf(answer) {
  const list = [];
  const events = (answer?.events ?? []).map((e, when) => ({ ...e, when }));
  for (const a of events.filter((e) => e.kind === "gone" && !e.found)) {
    const signedOut = a.state === "signed_out";
    const unchecked = a.state === "unchecked";
    list.push({ key: `gone-${a.id}`, level: unchecked ? "fix" : "decide", tag: unchecked ? "Check failed" : "Paused", when: a.when,
      title: `${a.name} is paused`, body: `${WHY[a.state] ?? WHY.missing} whystack stops using it until it is back.`,
      actions: [
        signedOut ? { label: "Sign in", href: providersLink(a), primary: true } : null,
        unchecked ? { label: "Check again", href: providersLink(a), primary: true } : null,
        { label: "OK", run: () => dismiss(a.id), primary: !signedOut && !unchecked },
        { label: "Disconnect", run: () => send("api/connections/set", { id: a.id, on: false }, `${a.name} is disconnected.`) },
      ].filter(Boolean) });
  }
  const ask = events.filter((e) => e.kind === "new" && e.found && !e.connected);
  if (ask.length > 1) list.push({ key: "all", level: "decide", tag: "New agents", when: Math.max(...ask.map((a) => a.when)) + 0.5,
    title: `${ask.length} new agents found`, body: `${names(ask)}. Connect all of them to whystack?`,
    actions: [
      { label: "Connect all", run: () => connect(ask.map((a) => a.id), `${names(ask)} connected.`), primary: true },
      { label: "Not now", run: () => send("api/connections/dismiss", { ids: ask.map((a) => a.id) }) },
    ] });
  for (const a of ask) list.push({ key: `new-${a.id}`, level: "decide", tag: "New agent", when: a.when,
    title: `Connect ${a.name}?`, body: `${a.name} ${a.checks ? "is now signed in" : "is now installed"}. whystack does not use it until you say yes.`,
    actions: [
      { label: "Connect", run: () => connect([a.id], `${a.name} connected.`), primary: true },
      { label: "Not now", run: () => dismiss(a.id) },
    ] });
  for (const a of events.filter((e) => e.kind === "new" && !e.found)) list.push({ key: `left-${a.id}`, level: "change", tag: "Change", when: a.when,
    title: `${a.name} is gone`, body: `${WHY[a.state] ?? WHY.missing} There is nothing to connect.`,
    actions: [{ label: "OK", run: () => dismiss(a.id), primary: true }] });
  for (const a of events.filter((e) => e.kind === "gone" && e.found)) list.push({ key: `back-${a.id}`, level: "change", tag: "Change", when: a.when,
    title: `${a.name} is back`, body: "whystack uses it again.",
    actions: [{ label: "OK", run: () => dismiss(a.id), primary: true }] });
  const moved = answer?.moved ?? [];
  if (moved.length) list.push({ key: "moved", level: "info", tag: "Info", when: -1, title: "Agents connected",
    body: `whystack connected the ${moved.length === 1 ? "agent" : `${moved.length} agents`} that are signed in: ${names(moved)}. It asks before it uses any other agent. Disconnect any on the Providers page.`,
    actions: [
      { label: "OK", run: () => send("api/connections/dismiss", { moved: true }), primary: true },
      { label: "Open Providers", href: "#/providers", run: () => send("api/connections/dismiss", { moved: true }) },
    ] });
  return list.sort((a, b) => LEVEL[a.level].rank - LEVEL[b.level].rank || b.when - a.when);
}

function action(a) {
  const className = a.primary ? "primary" : "";
  if (a.href) return el("a", { className: `button ${className}`, href: a.href, onclick: () => a.run?.() }, a.label);
  return el("button", { type: "button", className, onclick: a.run }, a.label);
}

function draw() {
  if (!root) return;
  const list = noticesOf(data);
  if (!list.length) {
    root.hidden = true;
    root.replaceChildren();
    return;
  }
  const found = list.findIndex((n) => n.key === atKey);
  at = found >= 0 ? found : Math.min(at, list.length - 1);
  atKey = list[at].key;
  const many = list.length > 1;
  const track = el("div", { className: "notice-track" },
    ...list.map((n, i) => {
      const slide = el("div", { className: `notice level-${n.level} ${place(i)}`, role: "group", ariaRoleDescription: "notice",
        ariaLabel: `${i + 1} of ${list.length}: ${n.tag}`, inert: i !== at },
        el("span", { className: "notice-icon", ariaHidden: "true" }, icon(LEVEL[n.level].icon)),
        el("div", { className: "notice-copy" },
          el("p", { className: "notice-head" }, el("span", { className: "notice-tag" }, n.tag), el("b", {}, n.title)),
          el("p", { className: "notice-body", title: n.body }, n.body)),
        el("div", { className: "notice-actions" }, ...n.actions.map(action)));
      slide.setAttribute("aria-hidden", String(i !== at));
      return slide;
    }));
  const foot = many ? el("div", { className: "notice-foot" },
    el("div", { className: "notice-dots", role: "tablist", ariaLabel: "Notices" },
      ...list.map((n, i) => {
        const dot = el("button", { type: "button", role: "tab", className: i === at ? "notice-dot active" : "notice-dot",
          ariaSelected: String(i === at), ariaLabel: `Notice ${i + 1}: ${n.title}`, onclick: () => show(i, true) });
        dot.addEventListener("animationend", () => show(at + 1, false, 1));
        return dot;
      })),
    el("span", { className: "notice-count" }, `${at + 1} of ${list.length}`),
    el("button", { type: "button", className: "notice-step", ariaLabel: "Previous notice", onclick: () => show(at - 1, false, -1) }, icon("chevronLeft")),
    el("button", { type: "button", className: "notice-step", ariaLabel: "Next notice", onclick: () => show(at + 1, false, 1) }, icon("chevron"))) : null;
  root.hidden = false;
  root.className = many ? "notices many" : "notices";
  root.style.setProperty("--notice-seconds", `${SECONDS}s`);
  root.replaceChildren(el("div", { className: `notice-viewport level-${list[at].level}` }, track, foot));
}

const place = (k) => (k === at ? "current" : k < at ? "before" : "after");

function show(i, byHand, dir) {
  const list = noticesOf(data);
  if (!list.length || !root) return;
  const from = at;
  at = (i + list.length) % list.length;
  const way = dir ?? (Math.sign(at - from) || 1);
  const ahead = way > 0 ? "after" : "before";
  const behind = way > 0 ? "before" : "after";
  atKey = list[at].key;
  root.querySelector(".notice-viewport").className = `notice-viewport level-${list[at].level}`;
  root.querySelectorAll(".notice").forEach((n, k) => {
    if (k === at && k !== from) {
      enter(n, ahead);
    } else if (k === from && k !== at) {
      n.getAnimations().forEach((a) => a.cancel());
      n.classList.remove("current");
      n.classList.add(behind);
    }
    n.inert = k !== at;
    n.setAttribute("aria-hidden", String(k !== at));
  });
  const count = root.querySelector(".notice-count");
  if (count) count.textContent = `${at + 1} of ${list.length}`;
  const dots = root.querySelectorAll(".notice-dot");
  dots.forEach((d, k) => {
    d.classList.remove("active");
    d.ariaSelected = String(k === at);
  });
  const dot = dots[at];
  if (dot) {
    dot.classList.add("active");
    dot.getAnimations({ subtree: true }).forEach((a) => { if (a.animationName === "notice-fill") a.currentTime = 0; });
    if (byHand) dot.focus();
  }
}

async function read(fresh) {
  try {
    data = await getJson(fresh ? "api/connections?fresh=1" : "api/connections");
    draw();
  } catch {}
}

export function setupNotices(node) {
  root = node;
  read(false).then(() => soonIfOld(data?.checkedAt, () => read(true)));
  setInterval(() => read(true), READ_EVERY);
  window.addEventListener("whystack:providers", () => read(false));
}
