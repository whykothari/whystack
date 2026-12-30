import { announce, el, getJson, icon, plural, postJson } from "./dom.js";
import { footPop } from "./footpop.js";
import { sentence } from "./sources.js";

const STAYS_KEY = "whystack-ui.restore-stays";
const COUNTS = [["skills", "Skills"], ["rules", "Rules files"], ["settings", "Settings files"], ["plugins", "Plugins"], ["projects", "Projects with a role"]];
const day = (seconds) => new Date(seconds * 1000).toLocaleDateString(undefined, { day: "numeric", month: "long" });
const line = (text) => el("p", {}, text);
const small = (text) => el("p", { className: "restore-fine" }, text);

function readStays() {
  const text = sessionStorage.getItem(STAYS_KEY);
  sessionStorage.removeItem(STAYS_KEY);
  return text ? JSON.parse(text) : null;
}

export function setupRestore(button) {
  let stays = readStays();
  let work = null;

  const title = (text) => el("p", { className: "pop-title", tabIndex: -1 }, text);
  const staysList = () => stays?.length
    ? [el("p", { className: "restore-head" }, `${plural(stays.length, "thing")} did not change`), el("ul", { className: "restore-stays" }, ...stays.map((text) => el("li", {}, sentence(text))))]
    : [];
  const show = (...nodes) => pop.replaceChildren(...nodes.flat(2).filter(Boolean));

  function act(label, busy, url, primary) {
    const go = el("button", { type: "button", className: primary ? "primary" : "" }, label);
    const problem = el("p", { className: "warn", role: "alert" });
    go.onclick = async () => {
      if (work) return;
      go.ariaDisabled = "true";
      go.replaceChildren(icon("sync"), busy);
      go.classList.add("spinning");
      problem.textContent = "";
      announce(busy);
      work = postJson(url);
      try {
        const done = await work;
        sessionStorage.setItem(STAYS_KEY, JSON.stringify(done.stays));
        location.reload();
      } catch (error) {
        work = null;
        go.ariaDisabled = null;
        go.classList.remove("spinning");
        go.replaceChildren(label);
        problem.textContent = sentence(error.message);
      }
    };
    return [go, problem];
  }

  function ready(data) {
    const rows = COUNTS.filter(([key]) => data[key]);
    const old = data.settings ? `Your settings files go back to ${day(data.since)}. An older whystack kept no earlier copy.` : "Your settings files stay as they are. An older whystack changed them and kept no copy.";
    return [
      title("Before whystack"),
      line(data.since && !data.late ? `whystack saved this copy on ${day(data.since)}, before its first change. This goes back:` : "This goes back:"),
      el("dl", { className: "restore-counts" }, ...rows.map(([key, label]) => el("div", {}, el("dt", {}, label), el("dd", {}, String(data[key]))))),
      data.late ? line(old) : null,
      staysList(),
      act("Put my Mac back", "Working…", "api/restore", true),
      small("Your stack stays, so you can come back."),
    ];
  }

  function restored(data) {
    return [
      title(data.late ? "Your files are back" : "Your Mac is back as it was"),
      line(data.late ? "An older whystack kept no first copy of your settings files. Restart your agents, so they read your files again." : "Your own later edits are still there. Restart your agents, so they read your files again."),
      staysList(),
      act("Bring whystack back", "Working…", "api/restore/back", false),
      small("Your stack is still in your whystack folder."),
    ];
  }

  function draw() {
    if (work) return;
    show(title("Before whystack"), line("Looking for your saved copy."));
    getJson("api/restore").then((data) => {
      if (work) return;
      const held = pop.contains(document.activeElement);
      show(data.state === "ready" ? ready(data) : data.state === "restored" ? restored(data)
        : [title("Before whystack"), line("whystack changed nothing on this Mac, so there is nothing to put back.")]);
      if (held) pop.querySelector(".pop-title").focus();
    }, (error) => show(title("Before whystack"), el("p", { className: "warn", role: "alert" }, sentence(error.message))));
  }

  const pop = footPop({ id: "restore-pop", label: "Restore", button, draw });
  button.popoverTargetElement = pop;
  button.replaceChildren(icon("history"), el("span", { className: "foot-label", ariaHidden: "true" }, "Restore"));
  if (stays) pop.showPopover();
}
