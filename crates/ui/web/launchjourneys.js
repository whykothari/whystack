const STEP_MS = 1000;

export function journeys(section, { still }) {
  const row = section.querySelector(".row");
  const stops = [...row.children];
  const names = [...section.querySelectorAll("[data-to]")];
  let now = -1;
  let seen = false;

  function show(stop, step) {
    stop.dataset.step = step;
    stop.querySelectorAll(".beats li").forEach((item, i) => item.classList.toggle("now", i <= step));
  }

  function play() {
    const stop = stops[now];
    if (!seen || stop.dataset.step) return;
    if (still) return show(stop, 2);
    for (const step of [0, 1, 2]) setTimeout(show, step * STEP_MS, stop, step);
  }

  const middle = (stop) => stop.offsetLeft - (row.clientWidth - stop.offsetWidth) / 2;

  function follow() {
    const away = stops.map((stop) => Math.abs(middle(stop) - row.scrollLeft));
    const nearest = away.indexOf(Math.min(...away));
    if (nearest === now) return;
    now = nearest;
    stops.forEach((stop, i) => stop.classList.toggle("here", i === now));
    names.forEach((name, i) => name.setAttribute("aria-current", String(i === now)));
    play();
  }

  const go = (i) => row.scrollTo({ left: middle(stops[i]), behavior: still ? "auto" : "smooth" });

  section.addEventListener("click", (event) => {
    const { to, by } = event.target.closest("button")?.dataset ?? {};
    if (to) go(Number(to));
    if (by) go((now + Number(by) + stops.length) % stops.length);
  });
  row.addEventListener("keydown", (event) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!by || event.target !== row) return;
    event.preventDefault();
    go(Math.min(stops.length - 1, Math.max(0, now + by)));
  });
  row.addEventListener("scroll", follow, { passive: true });
  addEventListener("resize", follow);
  new IntersectionObserver(([entry]) => {
    if (!entry.isIntersecting) return;
    seen = true;
    play();
  }, { threshold: 0.35 }).observe(row);
  section.querySelector(".controls").hidden = false;
  follow();
}
