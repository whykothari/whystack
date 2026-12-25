const EDGE = 8;
const GAP = 4;
let shown = null;

function hide() {
  if (shown?.tip.isConnected) shown.tip.hidePopover();
  shown = null;
}

function show(host) {
  const tip = host.querySelector(":scope > .reason-tip-text");
  if (!tip || shown?.tip === tip) return;
  hide();
  tip.popover = "manual";
  tip.showPopover();
  shown = { host, tip };
  const from = host.getBoundingClientRect();
  const size = tip.getBoundingClientRect();
  const below = from.bottom + GAP;
  const top = below + size.height > innerHeight - EDGE ? from.top - GAP - size.height : below;
  tip.style.left = `${Math.max(EDGE, Math.min(from.left, innerWidth - EDGE - size.width))}px`;
  tip.style.top = `${Math.max(EDGE, top)}px`;
}

const hostOf = (node) => (node instanceof Element ? node.closest(".reason-tip") : null);

export function setupTips() {
  document.addEventListener("pointerover", (event) => {
    const host = hostOf(event.target);
    if (host) show(host);
    else if (!shown?.host.contains(document.activeElement)) hide();
  });
  document.addEventListener("focusin", (event) => {
    const host = hostOf(event.target);
    if (host && event.target.matches(":focus-visible")) show(host);
    else hide();
  });
  document.addEventListener("focusout", hide);
  document.addEventListener("scroll", hide, true);
  document.documentElement.addEventListener("pointerleave", hide);
  addEventListener("hashchange", hide);
  document.addEventListener("keydown", (event) => event.key === "Escape" && hide(), true);
}
