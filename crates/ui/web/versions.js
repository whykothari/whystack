import { el, icon, getJson, postJson, plural, toast } from "./dom.js";

const FIRST = "0.1.0";

export function versionOf(version, model, folder) {
  if (version) return version;
  const commit = /^commit\s*=\s*["']([0-9a-f]{7})/m.exec(model.text.get(`${folder}/SOURCE.toml`) ?? "")?.[1];
  return commit ?? FIRST;
}

export function manifestVersion(model, folder) {
  for (const file of ["plugin.json", ".claude-plugin/plugin.json"]) {
    try {
      const manifest = JSON.parse(model.text.get(`${folder}/${file}`) ?? "null");
      if (manifest) return versionOf(manifest.version, model, folder);
    } catch {
      continue;
    }
  }
  return null;
}

const line = (item) => el("div", { className: "row registry-row" },
  el("span", { className: "registry-main" },
    el("strong", {}, item.name),
    item.becameYours ? el("span", { className: "muted small-text" }, "You edited it, so it becomes yours. The registry no longer updates it.") : null),
  el("span", { className: "mono" }, `${item.from} → ${item.to}`));

export function versionsBox({ dir, mode }, refresh) {
  const box = el("section", { className: "item-updates", hidden: true, ariaLabel: `Changes in ${mode}` });
  if (!mode) return box;
  const error = el("p", { className: "warn", role: "alert", hidden: true });
  const button = el("button", { type: "button", className: "primary" }, icon("sync"), "Refresh");
  const fail = (text) => {
    error.textContent = text;
    error.hidden = false;
    button.disabled = false;
  };
  button.onclick = async () => {
    button.disabled = true;
    error.hidden = true;
    try {
      const result = await postJson("api/project/refresh", { dir });
      if (!result.ok) return fail(result.output || "whystack did not refresh the mode.");
      await refresh();
      toast(`Refreshed ${mode}. Start a new agent session to use it.`);
    } catch (reason) {
      fail(reason.message);
    }
  };
  getJson(`api/project/versions?dir=${encodeURIComponent(dir)}`).then(({ stale, items, projects }) => {
    if (!stale) return;
    const about = items.length ? `${plural(items.length, "item")} changed since the last refresh.` : "Your agents have an older copy of this mode.";
    const others = projects.length ? ` Refresh also updates ${projects.join(", ")}.` : "";
    box.append(
      el("div", { className: "mode-line" }, el("h2", {}, `${mode} has changes`), button),
      el("p", { className: "muted" }, about + others),
      ...(items.length ? [el("div", { className: "rows" }, ...items.map(line))] : []),
      error);
    box.hidden = false;
  }, () => {});
  return box;
}
