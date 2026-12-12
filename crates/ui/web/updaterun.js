import { getJson, postJson, toast, shortVersion } from "./dom.js";

export let run = null;
export const listeners = new Set();

export const currentRun = () => run;
export function onRun(listener) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
const emit = () => listeners.forEach((listener) => listener(run));

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
export const versions = (item) => `${shortVersion(item.from) ?? "?"} → ${shortVersion(item.to) ?? "newest"}`;
export const ACTIVE = new Set(["queued", "running"]);
export const ENDED = new Set(["done", "failed", "cancelled"]);

const lastLine = (text) => {
  const lines = (text ?? "").trim().split("\n").map((l) => l.trim()).filter(Boolean);
  return (lines.findLast((l) => /^(error|fatal)\b|\berror:/i.test(l)) ?? lines.at(-1))?.slice(0, 300) ?? "";
};

export let saved = new Map();
let checkVersions = null;
let recheckAll = null;
const checked = new Set();
export const onCheckVersions = (fn) => { recheckAll = fn; };
export const claimCheck = (fn) => { checkVersions = fn; };
export const releaseCheck = (fn) => { if (checkVersions === fn) checkVersions = null; };
export function afterCheck(fn) {
  checked.add(fn);
  return () => checked.delete(fn);
}
export const LOST = "whystack stopped responding. Check if update worked?";
export function checkAgain(item) {
  if (run) {
    run.items = run.items.filter((i) => i !== item);
    if (!run.items.length) run = null;
  }
  emit();
  Promise.resolve(checkVersions ? checkVersions() : recheckAll?.()).then(() => checked.forEach((fn) => fn()), () => {});
}
export let unsure = new Set();
export const loadSaved = (onDone) => getJson("api/updates/jobs").then((r) => {
  saved = new Map(r.jobs.filter((j) => j.state === "failed").map((j) => [j.id, lastLine(j.output) || "The update failed."]));
  unsure = new Set(r.jobs.filter((j) => j.confirm).map((j) => j.id));
  follow(r.jobs, onDone);
}, () => {});

export function elapsed(ms) {
  const s = Math.max(0, Math.round(ms / 1000));
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
}

function settle() {
  if (!run || run.finished || !run.items.every((i) => ENDED.has(i.status))) return;
  run.finished = true;
  emit();
  const items = run.items.filter((i) => i.pass && i.status !== "cancelled");
  run.items.forEach((i) => { i.pass = false; });
  const failed = items.filter((i) => i.status === "failed" && !i.lost).length;
  const lost = items.some((i) => i.lost);
  if (items.length) toast(lost ? `${LOST} Press Check versions.` : failed ? `${failed} of ${items.length} ${items.length === 1 ? "update" : "updates"} failed. Point at Retry to see the reason.` : `Updated ${items.map((i) => i.name).join(", ")}. Start new agent sessions to use the new versions.`);
  run.done.forEach((done) => done());
  run.done.clear();
}

const MISSES = 10;

async function track(item, post = true) {
  item.failure = null;
  item.output = "";
  emit();
  if (post) {
    const send = posting.then(() => postJson("api/updates/run", { id: item.id }));
    posting = send.catch(() => {});
    try {
      await send;
    } catch (error) {
      if (!/is updating already/.test(error.message)) {
        item.status = "failed";
        item.failure = error.message;
        emit();
        settle();
        return;
      }
    }
  }
  let misses = 0;
  for (;;) {
    const job = await getJson("api/updates/jobs").then((r) => r.jobs.find((j) => j.id === item.id), () => "skip");
    if (item.status === "cancelled") break;
    misses = job === "skip" ? misses + 1 : 0;
    if (misses >= MISSES) {
      item.status = "failed";
      item.lost = true;
      item.failure = LOST;
      break;
    }
    if (job !== "skip" && ACTIVE.has(job?.state)) {
      item.status = job.state;
      item.seen = true;
      item.startedAt = job.started || null;
    }
    if (job === "skip" || ACTIVE.has(job?.state)) {
      emit();
      await sleep(2000);
      continue;
    }
    item.status = job?.state === "done" || job?.state === "cancelled" ? job.state : "failed";
    if (item.status === "done") updatedCount += 1;
    if (!job) item.failure = "whystack has no record of this update. Check again to read the installed version.";
    if (job?.state === "failed") {
      item.output = job.output ?? "";
      item.failure = lastLine(job.output) || "The update failed.";
    }
    break;
  }
  emit();
  settle();
}

let posting = Promise.resolve();

export let updatedCount = 0;
export const updatedSoFar = () => updatedCount;

const fresh = () => ({ items: [], finished: false, done: new Set() });
const entry = (i, status = "queued") => ({ id: i.id, name: i.name, from: i.installed ?? null, to: i.latest ?? null, command: i.command ?? null, status, startedAt: null, failure: null, pass: true, seen: false });

export function enqueue(items, onDone) {
  if (!run || run.finished) run = fresh();
  if (onDone) run.done.add(onDone);
  for (const i of items) {
    if (run.items.some((r) => r.id === i.id && ACTIVE.has(r.status))) continue;
    run.items = run.items.filter((r) => r.id !== i.id);
    const item = entry(i);
    run.items.push(item);
    track(item);
  }
  emit();
}

function follow(jobs, onDone) {
  const active = jobs.filter((j) => ACTIVE.has(j.state) && !j.id.startsWith("install:"));
  if (!active.length) return emit();
  if (!run || run.finished) run = fresh();
  if (onDone) run.done.add(onDone);
  for (const j of active) {
    const old = run.items.find((r) => r.id === j.id);
    if (old && ACTIVE.has(old.status)) continue;
    if (old) run.items = run.items.filter((r) => r !== old);
    const item = entry({ id: j.id, name: old?.name ?? (j.name || j.id), installed: old?.from, latest: old?.to, command: old?.command }, j.state);
    item.seen = true;
    item.startedAt = j.started || null;
    run.items.push(item);
    track(item, false);
  }
  emit();
}
export const resumeRun = loadSaved;

export function cancelItem(id) {
  const item = run?.items.find((i) => i.id === id && i.status === "queued");
  if (!item) return;
  postJson("api/updates/cancel", { id }).then(() => {
    item.status = "cancelled";
    emit();
    settle();
  }, (error) => toast(error.message));
}

export function retryItem(id, onDone) {
  const old = run?.items.find((i) => i.id === id && i.status === "failed" && !i.lost);
  if (!old) return;
  run.finished = false;
  enqueue([{ id: old.id, name: old.name, installed: old.from, latest: old.to, command: old.command }], onDone);
}

export function dismissRun() {
  if (run && !run.finished) return;
  run = null;
  emit();
}
