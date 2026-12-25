import { el, icon, getJson, postJson, roleMenu } from "./dom.js";

export function openIn(dir) {
  const controls = el("div", { className: "button-row", id: "project-open" });
  const error = el("p", { className: "warn", role: "alert", hidden: true });
  const showError = (reason) => {
    error.textContent = reason.message;
    error.hidden = false;
  };
  getJson(`api/project/open?dir=${encodeURIComponent(dir)}`).then(({ entries }) => {
    if (!entries.length) return;
    const opener = el("button", { type: "button", className: "quiet", ariaHasPopup: "menu", ariaExpanded: "false" }, icon("folder"), "Open in");
    const menu = el("div", { className: "role-menu", popover: "auto", role: "menu", ariaLabel: "Open in" });
    const launch = async (id) => {
      if (opener.disabled) return;
      opener.disabled = true;
      error.hidden = true;
      try {
        await postJson("api/project/open", { dir, id });
      } catch (reason) {
        showError(reason);
      } finally {
        opener.disabled = false;
        if (menu.matches(":popover-open")) {
          menu.hidePopover();
          opener.focus();
        }
      }
    };
    for (const { id, label } of entries) {
      menu.append(el("button", { type: "button", className: "role-menu-item", role: "menuitem", onclick: () => launch(id) }, label));
    }
    controls.append(...roleMenu(opener, menu, 240));
  }).catch(showError);
  return { controls, error };
}
