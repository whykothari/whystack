// The notice carousel at the top of each page of the local app. It shows the changes to the agents on
// this computer. They go in order of how much they need you: a failed check to fix, then a choice to
// make, then a change, then plain news. In each level the newest goes first. Your own action in whystack
// makes no notice, and a notice stays until you click one of its buttons. One banner shows at a time, and it moves to the next after a few
// seconds. The dots in the banner show the place: the current dot grows into a pill that fills up.

import { el, icon, getJson, postJson, toast, announce } from "./dom.js";

// The levels, most need of you first. The color of a level shows on its banner, its tag, and its main button.
// fix (red): a check failed. decide (yellow): a choice waits. change (blue): a change. info (gray): plain news.
const LEVEL = {
  fix: { rank: 1, icon: "warn" },
  decide: { rank: 2, icon: "plug" },
  change: { rank: 3, icon: "info" },
  info: { rank: 4, icon: "info" },
};

const SECONDS = 8;
// The providers are read again now and then while the app is open, so a change shows without a reload.
const READ_EVERY = 15 * 60 * 1000;

let root = null;
let data = null;
let at = 0;
let atKey = null;

const providersLink = (agent) => `#/providers/${encodeURIComponent(agent.company ?? "")}`;
const names = (list) => list.map((a) => a.name).join(", ");

async function send(url, body, done) {
  try {
    data = await postJson(url, body);
    if (done) announce(done);
    draw();
    // The Providers page shows the same list, so it reads it again.
    window.dispatchEvent(new CustomEvent("whystack:connections"));
  } catch (error) {
    toast(error.message);
  }
}

const connect = (ids, done) => send("api/connections/set", { ids, on: true }, done);
const dismiss = (id) => send("api/connections/dismiss", { id });

// Why an agent is not found now, from its state in the last read.
const WHY = {
  signed_out: "It is signed out.",
  unchecked: "whystack could not check its sign-in.",
  missing: "It is not installed now.",
  installed: "It is not installed now.",
};

// The notices of the last answer: the level with the most need of you first, and the newest first in a level.
// "when" is the place of the event in the list, where a later place is a newer event.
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

// The banners lie on top of each other. The current one shows, and the others wait at the side they come
// from, so a move fades the old banner out and slides the new one in a short way.
const place = (k) => (k === at ? "current" : k < at ? "before" : "after");

// Moves without a full redraw, so the banners fade and the pill grows. dir is the way of the move: 1 goes
// forward and -1 goes back. A move from the last banner to the first still goes forward, so the auto move
// always slides the same way.
function show(i, byHand, dir) {
  const list = noticesOf(data);
  if (!list.length || !root) return;
  const from = at;
  at = (i + list.length) % list.length;
  const way = dir ?? (Math.sign(at - from) || 1);
  const ahead = way > 0 ? "after" : "before";
  const behind = way > 0 ? "before" : "after";
  atKey = list[at].key;
  // The surface takes the color of the new banner, and the color moves there over the change.
  root.querySelector(".notice-viewport").className = `notice-viewport level-${list[at].level}`;
  root.querySelectorAll(".notice").forEach((n, k) => {
    if (k === at && k !== from) {
      // The new banner jumps with no motion to the side it comes from, and then slides in from there.
      n.classList.add("jump");
      n.classList.remove("current", "before", "after");
      n.classList.add(ahead);
      void n.offsetWidth;
      n.classList.remove("jump", ahead);
      n.classList.add("current");
    } else if (k === from && k !== at) {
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
    // A reflow between the remove and the add starts the fill of the pill again.
    void dot.offsetWidth;
    dot.classList.add("active");
    if (byHand) dot.focus();
  }
}

async function read(fresh) {
  try {
    data = await getJson(fresh ? "api/connections?fresh=1" : "api/connections");
    draw();
  } catch {
    // A failed read keeps the last notices. The next read tries again.
  }
}

// The saved list shows at once. A fresh read of the providers follows, and finds any change.
export function setupNotices(node) {
  root = node;
  read(false).then(() => read(true));
  setInterval(() => read(true), READ_EVERY);
  window.addEventListener("whystack:providers", () => read(false));
}
