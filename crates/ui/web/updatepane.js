import { el, icon, returnTo, shortVersion } from "./dom.js";
import { run, onRun, versions, ACTIVE, ENDED, LOST, checkAgain, loadSaved, updatedCount, enqueue, retryItem, dismissRun, claimCheck, releaseCheck } from "./updaterun.js";
import { everyItem, setEveryItem, label, sentence, ago, hint, plural, kindWords, sort, queuedButton, clock, tickElapsed, stableHtml, versionTable, placeholder, spoken, next, ignoreHeldKey } from "./updaterows.js";
export function openUpdates(known, check, onDone, knownAt = null) {
  let data = known;
  let at = knownAt;
  let folded = true;
  let phase = "checking";
  let failure = "";
  let open = true;
  const mark = el("span", { className: "update-mark" });
  const title = el("h2", { id: "update-title" });
  const sub = el("p", { className: "update-sub", id: "update-sub" });
  const content = el("div", { className: "update-content" });
  const note = el("p", { className: "muted fine update-note", id: "update-note" });
  const more = el("a", { className: "fine update-more", href: "#/updates", onclick: () => dialog.close() }, "Open Updates");
  const lead = el("div", { className: "update-foot-text" }, note, more);
  const body = el("div", { className: "modal-body" }, content);
  const stale = () => Boolean(at) && Date.now() - at > 10 * 60000;
  const updateRow = (item) => {
    if (phase !== "ready") return;
    if (stale()) { recheck(); return; }
    enqueue([item], onDone);
  };
  const shade = () => foot.classList.toggle("more-below", body.scrollTop + body.clientHeight < body.scrollHeight - 1);
  body.addEventListener("scroll", shade, { passive: true });
  const scrollWatch = new ResizeObserver(() => {
    shade();
    body.style.paddingRight = `${Math.max(12, 20 - (body.offsetWidth - body.clientWidth))}px`;
    if (body.scrollHeight > body.clientHeight) {
      body.tabIndex = 0;
      body.setAttribute("role", "group");
      body.setAttribute("aria-label", "Update list");
    } else {
      body.removeAttribute("tabindex");
      body.removeAttribute("role");
      body.removeAttribute("aria-label");
    }
  });
  scrollWatch.observe(content);
  scrollWatch.observe(body);
  const said = el("p", { className: "visually-hidden", role: "status" });
  const close = el("button", { type: "button", className: "icon-button", ariaLabel: "Close", title: "Close" }, icon("close"));
  const again = el("button", { type: "button", className: "again" }, "Check again");
  const cancel = el("button", { type: "button" }, "Close");
  const confirm = el("button", { type: "button", className: "primary" }, "Update");
  const foot = el("footer", { className: "modal-foot" }, lead, cancel, confirm, again);
  const dialog = el("dialog", { className: "app-modal update-modal" },
    el("header", { className: "modal-head update-head" }, mark, el("div", { className: "update-head-text" }, title, sub), close),
    body,
    foot, said);
  dialog.setAttribute("aria-labelledby", "update-title");
  dialog.setAttribute("aria-describedby", "update-sub");

  let slow;
  let pressed = false;
  let staleCheck = false;
  let changed = false;
  let pressNote = "";
  const setNote = (text) => {
    const m = /^(The update list changed\. [^.]*\.)\s*(.*)$/.exec(text);
    note.replaceChildren(...(m ? [el("strong", { className: "update-change" }, m[1]), m[2] ? ` ${m[2]}` : ""] : [text]));
    note.hidden = !text;
  };
  const noteNow = (ready, checking) => (pressNote && !checking ? `${pressNote}${at ? ` Checked ${ago(at)}.` : ""}` : noteText(ready, checking));
  let afterPress = false;
  const readySig = () => sort(data).ready.map((i) => `${i.id}:${i.path ?? ""}:${i.installed}:${i.latest}:${i.command}`).join();
  let slowNow = false;
  let holding = false;
  let pressOff = null;
  let pressSig = null;
  const recent = () => at && Date.now() - at < 60000;
  const checkingText = () => (slowNow ? "Still checking provider versions." : "") + (data ? `${slowNow ? " " : ""}${at ? `Showing the check from ${recent() ? "less than a minute ago" : ago(at)}` : "Showing the last check"}${slowNow ? "." : " while a new one runs."}` : slowNow ? "" : "Reading each provider CLI and app.");
  function noteText(ready, checking) {
    return phase === "failed" ? (data ? hint(failure) : "")
      : checking ? (data && ready.length ? (pressed ? "Checking first. Then press Update again." : "Update waits for this check.") : data ? "" : "Checking. You can close this.")
        : [afterPress && !changed ? (ready.length ? "Check complete. Press Update to install." : (sort(data).byHand.length ? "Nothing for whystack to install. Update the rest by hand." : "Check complete. No updates to install.")) : "", changed ? (ready.length ? "List changed. Review it, then press Update." : "List changed. Nothing to update.") : "", at ? `Checked ${ago(at)}.` : ""].filter(Boolean).join(" ");
  }

  function fill(speak = true) {
    const parts = sort(data);
    setEveryItem(data?.items ?? []);
    const { ready, byHand } = parts;
    const checking = phase === "checking";
    const tone = phase === "failed" ? "warn" : checking || !data ? "idle" : ready.length ? "ready" : byHand.length || parts.unknown.length || !(parts.current.length || parts.self.length) ? "idle" : "done";
    mark.dataset.tone = tone;
    mark.classList.toggle("spinning", checking);
    mark.replaceChildren(icon(checking ? "sync" : tone === "warn" ? "warn" : tone === "ready" || byHand.length ? "download" : tone === "done" ? "check" : "info"));
    title.textContent = checking
      ? "Checking for updates"
      : phase === "failed"
        ? "Could not check for updates"
        : ready.length
          ? ready.length <= 2 ? `Update ${ready.map(label).join(" and ")}?` : `Update ${plural(ready.length, ...kindWords(ready))}?`
          : byHand.length ? `${plural(byHand.length, "update", "updates")} to do by hand`
            : !parts.unknown.length ? (parts.current.length && !parts.self.length ? "Providers are up to date" : parts.current.length || parts.self.length ? "No updates to run" : "No provider CLIs or apps found")
              : parts.current.length ? `Up to date, ${parts.unknown.length} not checked` : `${parts.unknown.length} not checked`;
    if (phase === "failed") {
      sub.replaceChildren(
        el("span", { className: "warn-text" }, /fetch|network|load failed/i.test(failure) ? "whystack did not answer." : `${sentence(failure)}.`),
        data ? el("span", { className: "muted update-age" }, at ? ` The list is from ${recent() ? "less than a minute ago" : ago(at)}.` : " The list is from the last check.") : "");
    } else {
      sub.textContent = checking ? checkingText() : next(parts);
    }

    const hadFocus = content.contains(document.activeElement);
    const key = hadFocus ? document.activeElement.dataset.focusKey : null;
    content.setAttribute("aria-busy", String(checking && !data));
    const scroll = body.scrollTop;
    const view = data
      ? versionTable(data, parts, phase === "ready", folded, toggleFold, updateRow)
      : checking ? placeholder() : el("p", { className: "update-empty" }, `No list yet. ${hint(failure) || "Check again to load it."}`);
    function toggleFold() {
      folded = !folded;
      if (!folded) requestAnimationFrame(() => {
        const row = content.querySelector("#update-rest-0 + .update-line") ?? content.querySelector("#update-rest-0");
        const fold = content.querySelector('[data-focus-key="fold"]');
        if (!row || !fold) return;
        const head = content.querySelector(".update-line.head");
        const room = body.clientHeight - (head && getComputedStyle(head).position === "sticky" ? 48 : 0);
        const fits = row.getBoundingClientRect().bottom - fold.getBoundingClientRect().top <= room;
        (fits ? row : fold).scrollIntoView({ block: fits ? "nearest" : "start" });
      });
      fill(false);
    }
    if (content.childElementCount !== 1 || stableHtml(content.firstElementChild.outerHTML) !== stableHtml(view.outerHTML)) content.replaceChildren(view);
    tickElapsed(content);
    body.scrollTop = scroll;
    const row = key && /^(get|changelog|copy):/.test(key) ? key.replace(/^[a-z]+:/, "") : null;
    const find = (k) => k && content.querySelector(`[data-focus-key="${CSS.escape(k)}"]`);
    const sameRow = row ? ["changelog", "get", "copy"].map((p) => find(`${p}:${row}`)).find(Boolean) : null;
    const underFold = row && everyItem.some((i) => i.id === row) ? content.querySelector('[data-focus-key="fold"]') : null;
    if (hadFocus) (find(key) || sameRow || underFold || title).focus();
    more.textContent = "Open Updates";
    setNote(noteNow(ready, checking));
    if (speak && !checking) said.textContent = phase === "failed" ? `${title.textContent}. ${sub.textContent} ${hint(failure)}`.trim() : spoken(parts);
    const onAgain = document.activeElement === again;
    const holdAgain = checking && holding;
    again.hidden = !(phase === "failed" || phase === "ready" || holdAgain);
    if (holdAgain) again.setAttribute("aria-disabled", "true"); else again.removeAttribute("aria-disabled");
    body.classList.toggle("empty-fail", !data && phase === "failed");
    if (again.hidden && onAgain) cancel.focus();
    again.classList.toggle("primary", phase === "failed");
    const order = phase === "failed" ? [cancel, confirm, again] : [again, cancel, confirm];
    const focused = document.activeElement;
    const now = [...foot.children].filter((c) => order.includes(c));
    if (now.some((c, n) => c !== order[n])) foot.append(...order);
    if (order.includes(focused) && document.activeElement !== focused) focused.focus();
    if (!ready.length && document.activeElement === confirm) cancel.focus();
    confirm.hidden = !ready.length && !(checking && !data);
    const off = checking || phase === "failed";
    confirm.setAttribute("aria-disabled", String(off));
    if (off) confirm.setAttribute("aria-describedby", "update-note"); else confirm.removeAttribute("aria-describedby");
    confirm.textContent = ready.length > 1 ? "Update all" : ready.length ? `Update ${label(ready[0])}` : "Update";
    const busyRun = run && !run.finished ? runLabel() : null;
    const extra = busyRun ? ready.filter((i) => !run.items.some((r) => r.id === i.id && ACTIVE.has(r.status))) : [];
    confirm.classList.toggle("spinning", Boolean(busyRun) && !extra.length);
    if (busyRun && extra.length && !off) confirm.textContent = extra.length > 1 ? `Add ${extra.length} more` : `Update ${label(extra[0])}`;
    else if (busyRun) {
      confirm.replaceChildren(icon("sync"), ` Updating, ${busyRun.done} of ${busyRun.total} done`);
      confirm.setAttribute("aria-disabled", "true");
    }
    confirm.onclick = () => {
      const began = pressOff;
      const saw = pressSig;
      pressOff = null;
      pressSig = null;
      if (began && confirm.getAttribute("aria-disabled") !== "true") {
        pressNote = changed ? (sort(data).ready.length ? "List changed. Review it, then press Update." : "List changed. Nothing to update.") : "Check complete. Press Update to install.";
        setNote(pressNote);
        said.textContent = "";
        requestAnimationFrame(() => { said.textContent = note.textContent; });
        return;
      }
      if (saw && saw !== readySig()) {
        changed = true;
        pressNote = sort(data).ready.length ? "List changed. Review it, then press Update." : "List changed. Nothing to update.";
        setNote(pressNote);
        said.textContent = "";
        requestAnimationFrame(() => { said.textContent = note.textContent; });
        return;
      }
      if (confirm.getAttribute("aria-disabled") === "true") {
        if (phase === "checking" && staleCheck && !pressed) { pressed = true; setNote(noteText(ready, true)); said.textContent = ""; requestAnimationFrame(() => { said.textContent = note.textContent; }); }
        else { said.textContent = ""; requestAnimationFrame(() => { said.textContent = note.textContent; }); }
        return;
      }
      if (stale()) { pressed = true; staleCheck = true; recheck(); return; }
      enqueue(ready, onDone);
    };
  }

  const heard = () => `${spoken(sort(data))}|${(data?.items ?? []).map((i) => `${i.id}:${i.installed}:${i.latest}:${i.outdated}`).join()}`;
  function recheck(auto = false, afterRun = false) {
    const before = data ? heard() : "";
    const targets = new Map((data?.items ?? []).map((i) => [i.id, i.latest]));
    const readyWas = data && phase === "ready" && !afterRun ? readySig() : null;
    changed = false;
    pressNote = "";
    afterPress = false;
    slowNow = false;
    holding = document.activeElement === again && !again.hidden;
    phase = "checking";
    fill(!auto);
    if (!auto) said.textContent = "Checking for updates.";
    clearTimeout(slow);
    slow = setTimeout(() => { if (open && phase === "checking") { slowNow = true; sub.textContent = checkingText(); } }, 8000);
    check((early, earlyAt) => {
      if (!open || phase !== "checking" || data) return;
      data = early;
      at = earlyAt;
      fill(false);
    }).then(
      (fresh) => {
        const same = (i) => `${i.id}\n${i.path ?? ""}`;
        const known = new Map((data?.items ?? []).map((i) => [same(i), i.installed ?? i.lastKnown]));
        data = { ...fresh, items: fresh.items.map((i) => (!i.installed && known.get(same(i)) ? { ...i, lastKnown: known.get(same(i)) } : i)) };
        at = Date.now();
        phase = "ready";
      },
      (error) => {
        phase = "failed";
        failure = error.message;
        if (!data && error.data) {
          data = error.data;
          at = error.at ?? null;
        }
      },
    ).then(() => {
      if (!open) return;
      clearTimeout(slow);
      afterPress = pressed && phase === "ready";
      pressed = false;
      staleCheck = false;
      holding = false;
      const spoke = !auto || phase === "failed" || heard() !== before;
      fill(spoke);
      if (phase === "ready" && readyWas && readySig() !== readyWas) {
        changed = true;
        setNote(noteText(sort(data).ready, false));
      }
      const moved = phase === "ready" ? (data?.items ?? []).filter((i) => i.outdated && i.latest && targets.has(i.id) && targets.get(i.id) !== i.latest) : [];
      if ((changed || !readyWas) && phase === "ready" && !body.contains(document.activeElement)) content.querySelector(".update-line.act")?.scrollIntoView({ block: "nearest" });
      if (afterPress) said.textContent = spoke ? `${said.textContent} ${note.textContent}` : note.textContent;
      if (moved.length || (changed && !afterPress)) said.textContent = `${said.textContent} ${changed && !afterPress ? (sort(data).ready.length ? "List changed. Review it, then press Update." : "List changed. Nothing to update.") : ""} ${moved.map((i) => `${i.name} ${shortVersion(i.latest)} is out.`).join(" ")}`.replace(/\s+/g, " ").trim();
    });
  }

  close.onclick = () => dialog.close();
  const isOff = () => confirm.getAttribute("aria-disabled") === "true";
  const begin = () => { pressOff = isOff(); pressSig = !pressOff && data && phase === "ready" ? readySig() : null; };
  const drop = () => { pressOff = null; pressSig = null; };
  confirm.addEventListener("pointerdown", begin);
  confirm.addEventListener("keydown", (event) => { if (!event.repeat && (event.key === "Enter" || event.key === " ")) begin(); });
  confirm.addEventListener("pointercancel", drop);
  const elsewhere = (event) => { if (!confirm.contains(event.target)) drop(); };
  window.addEventListener("pointerdown", elsewhere, true);
  window.addEventListener("keydown", elsewhere, true);
  ignoreHeldKey(confirm);
  cancel.onclick = () => dialog.close();
  title.tabIndex = -1;
  ignoreHeldKey(again);
  again.onclick = () => {
    if (again.getAttribute("aria-disabled") === "true") return;
    again.focus();
    recheck();
  };
  dialog.addEventListener("keydown", (event) => event.key === "Escape" && event.stopPropagation());
  let downOnBackdrop = false;
  dialog.addEventListener("pointerdown", (event) => { downOnBackdrop = event.target === dialog; });
  dialog.addEventListener("click", (event) => event.target === dialog && downOnBackdrop && dialog.close());
  const back = returnTo(document.activeElement);
  const tick = setInterval(() => {
    if (!open) return;
    if (phase === "checking") {
      sub.textContent = checkingText();
      return;
    }
    if (phase === "ready" && stale()) { staleCheck = true; recheck(true); return; }
    setNote(noteNow(sort(data).ready, false));
    const age = sub.querySelector(".update-age");
    if (age && at) age.textContent = ` The list is from ${recent() ? "less than a minute ago" : ago(at)}.`;
  }, 60000);
  let wasRunning = Boolean(run && !run.finished);
  let seen = updatedCount;
  const stopRun = onRun(() => {
    if (!open) return;
    const running = Boolean(run && !run.finished);
    if ((wasRunning && !running) || updatedCount > seen) recheck(false, true);
    else fill(false);
    wasRunning = running;
    seen = updatedCount;
  });
  loadSaved();
  dialog.addEventListener("close", () => {
    stopRun();
    window.removeEventListener("pointerdown", elsewhere, true);
    window.removeEventListener("keydown", elsewhere, true);
    clearInterval(tick);
    clearTimeout(slow);
    open = false;
    releaseCheck(ownCheck);
    scrollWatch.disconnect();
    dialog.remove();
    setTimeout(() => {
      if (document.activeElement !== document.body) return;
      back();
      if (document.activeElement === document.body) document.getElementById("update-check")?.focus();
    });
  });
  document.body.append(dialog);
  const ownCheck = () => recheck();
  claimCheck(ownCheck);
  recheck();
  cancel.autofocus = true;
  dialog.showModal();
}

function copyOutput(item, button) {
  const done = (text) => { button.textContent = text; setTimeout(() => { if (button.isConnected) button.textContent = "Copy details"; }, 2000); };
  (navigator.clipboard ? navigator.clipboard.writeText(item.output) : Promise.reject(new Error("no clipboard"))).then(() => done("Copied"), () => done("Copy failed"));
}

export function runList(onDone) {
  if (!run) return [];
  const label = { queued: "queued", running: "updating", done: "done", failed: "failed", cancelled: "cancelled" };
  const lostLabel = "no reply";
  const rows = run.items.map((item) => el("div", { className: "run-item", tabIndex: -1, dataset: { focusKey: `row:${item.id}` } },
    el("div", { className: "run-line" },
      el("span", {}, item.name),
      item.status === "queued" && item.seen !== false ? queuedButton(item.name, item.id)
        : el("span", { className: item.status === "failed" ? "run-failed" : "muted" },
          item.lost ? lostLabel : label[item.status], item.status === "running" && item.startedAt ? clock(item.startedAt) : "")),
    item.from || item.to ? el("span", { className: "muted" }, versions(item)) : null,
    item.failure ? el("span", { className: "muted run-failure" }, item.failure) : null,
    item.status === "failed" ? el("div", { className: "run-item-actions" },
      item.lost
        ? el("button", { type: "button", className: "small run-retry", ariaLabel: `Check versions for ${item.name}`, dataset: { focusKey: `retry:${item.id}` }, onclick: () => checkAgain(item) }, "Check versions")
        : el("button", { type: "button", className: "small run-retry", ariaLabel: `Retry ${item.name}`, dataset: { focusKey: `retry:${item.id}` }, onclick: () => retryItem(item.id, onDone) }, "Retry"),
      item.output ? el("button", { type: "button", className: "small quiet", ariaLabel: `Copy the installer output for ${item.name}`, dataset: { focusKey: `copy:${item.id}` }, onclick: (event) => copyOutput(item, event.currentTarget) }, "Copy details") : null) : null));
  const actions = run.finished ? el("div", { className: "run-actions" }, el("button", { type: "button", className: "small quiet", dataset: { focusKey: "dismiss" }, onclick: dismissRun }, "Dismiss")) : null;
  return [...rows, actions];
}

export function runLabel() {
  if (!run) return null;
  const items = run.items.filter((i) => i.status !== "cancelled");
  if (run.finished) {
    const failed = items.filter((i) => i.status === "failed").length;
    const done = items.length - failed;
    if (items.some((i) => i.lost)) return { short: "No reply", long: `${LOST} Show the list`, icon: "warn", busy: false, compact: "No reply" };
    if (failed) return { short: `${failed} failed`, long: `${failed} of ${items.length} updates failed. Show why`, icon: "warn", busy: false, compact: `${failed} failed` };
    if (!done) return { short: "All cancelled", long: "You cancelled all updates. Show the update list.", icon: "check", busy: false, compact: "Done" };
    return { short: `Updated ${done}`, long: `Updated ${done} of ${items.length}. Show the list`, icon: "check", busy: false, compact: "Done" };
  }
  const total = items.length;
  const ended = items.filter((i) => ENDED.has(i.status)).length;
  const now = items.find((i) => i.status === "running");
  const at = Math.min(ended + 1, total);
  const running = items.filter((i) => i.status === "running").length;
  return {
    short: running > 1 ? `${ended}/${total} done` : now ? `${at}/${total} ${now.name}` : `Updating ${at} of ${total}`,
    long: running > 1 ? `Updating ${total}, ${ended} done. Show each update` : `Updating ${at} of ${total}${now ? `: ${now.name}` : ""}. Show each update`,
    icon: "sync", busy: true, done: ended, total, compact: `${at}/${total}`,
    say: now ? `Updating ${now.name}, ${at} of ${total}.` : "", sayKey: now?.id ?? "",
  };
}
