import { el } from "./dom.js";

export function footPop({ id, label, button, draw }) {
  const pop = el("div", { className: "foot-pop", id, popover: "auto", role: "dialog", ariaLabel: label });
  document.body.append(pop);
  const place = () => {
    if (!matchMedia("(max-width: 720px)").matches) {
      pop.style.removeProperty("top");
      pop.style.removeProperty("max-height");
      return;
    }
    const below = Math.round(button.getBoundingClientRect().bottom + 8);
    pop.style.setProperty("top", `${below}px`);
    pop.style.setProperty("max-height", `calc(100dvh - ${below + 12}px)`);
  };
  pop.addEventListener("beforetoggle", (event) => {
    if (event.newState !== "open") return;
    draw();
    place();
  });
  pop.addEventListener("toggle", (event) => {
    const open = event.newState === "open";
    button.classList.toggle("open", open);
    if (open) pop.querySelector(".pop-title")?.focus();
  });
  addEventListener("resize", () => pop.matches(":popover-open") && place());
  addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !pop.matches(":popover-open")) return;
    event.preventDefault();
    pop.hidePopover();
    button.focus();
  }, true);
  return pop;
}
