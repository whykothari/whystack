const STEP_MS = 1500;
const HOLD_MS = 6500;
const LAST = 3;
const EASE_MS = 120;
const LEAN = 7;
const DRAG_FROM = 8;

export function deck(section, { still }) {
  const table = section.querySelector(".table");
  const cards = [...table.children];
  const names = [...section.querySelectorAll("[data-to]")];
  const count = cards.length;
  const lean = { x: 0, y: 0, toX: 0, toY: 0 };
  let at = 0;
  let goal = 0;
  let front = -1;
  let seen = false;
  let timer = 0;
  let settle = 0;
  let last = 0;
  let drag = null;

  const wrap = (x) => ((((x + count / 2) % count) + count) % count) - count / 2;
  const stepWidth = () => cards[0].offsetWidth * 0.62;

  function play(step = 0) {
    clearTimeout(timer);
    const card = cards[front];
    if (still || !seen) return void (card.dataset.step = LAST);
    card.dataset.step = step;
    timer = setTimeout(play, step === LAST ? HOLD_MS : STEP_MS, step === LAST ? 0 : step + 1);
  }

  function face(next) {
    if (front >= 0) cards[front].dataset.step = LAST;
    front = next;
    cards.forEach((card, i) => {
      card.classList.toggle("here", i === front);
      card.querySelector("button").tabIndex = i === front ? 0 : -1;
    });
    names.forEach((name, i) => name.setAttribute("aria-current", String(i === front)));
    play();
  }

  function draw() {
    cards.forEach((card, i) => {
      const off = wrap(i - at);
      const far = Math.abs(off);
      card.style.setProperty("--at", off.toFixed(4));
      card.style.setProperty("--far", far.toFixed(4));
      card.style.zIndex = Math.round(20 - far * 4);
      card.style.opacity = Math.min(1, Math.max(0, (2.7 - far) / 0.6));
      card.style.visibility = far > 2.7 ? "hidden" : "visible";
    });
    table.style.setProperty("--lean-x", `${lean.x.toFixed(2)}deg`);
    table.style.setProperty("--lean-y", `${lean.y.toFixed(2)}deg`);
    const nearest = ((Math.round(at) % count) + count) % count;
    if (nearest !== front) face(nearest);
  }

  function tick(now) {
    const part = still ? 1 : 1 - Math.exp(-Math.min(50, now - last) / EASE_MS);
    last = now;
    at += (goal - at) * part;
    lean.x += (lean.toX - lean.x) * part;
    lean.y += (lean.toY - lean.y) * part;
    const left = Math.max(Math.abs(goal - at), Math.abs(lean.toX - lean.x) / 40, Math.abs(lean.toY - lean.y) / 40);
    if (left < 0.001) {
      at = goal;
      last = 0;
    }
    draw();
    if (last) requestAnimationFrame(tick);
  }

  function move() {
    if (last) return;
    last = performance.now();
    requestAnimationFrame(tick);
  }

  function go(i) {
    goal = Math.round(goal);
    goal += wrap(i - goal);
    move();
  }

  function snap(push = 0) {
    goal = Math.round(at + push);
    move();
  }

  section.addEventListener("click", (event) => {
    if (drag?.moved) return void (drag = null);
    const { to, by } = event.target.closest("button")?.dataset ?? {};
    if (to) go(Number(to));
    if (by) go(Math.round(goal) + Number(by));
    const card = cards.indexOf(event.target.closest(".table > li"));
    if (card >= 0 && card !== front) go(card);
  });
  table.addEventListener("keydown", (event) => {
    const by = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!by) return;
    event.preventDefault();
    go(Math.round(goal) + by);
  });
  table.addEventListener("wheel", (event) => {
    if (Math.abs(event.deltaX) <= Math.abs(event.deltaY)) return;
    event.preventDefault();
    goal += event.deltaX / stepWidth();
    move();
    clearTimeout(settle);
    settle = setTimeout(() => (goal = Math.round(goal), move()), 140);
  }, { passive: false });

  table.addEventListener("pointerdown", (event) => {
    if (event.button) return;
    drag = { id: event.pointerId, x: event.clientX, from: at, moved: false, seenX: event.clientX, seenAt: event.timeStamp, speed: 0 };
  });
  table.addEventListener("pointermove", (event) => {
    if (drag?.id === event.pointerId && event.buttons) {
      const by = event.clientX - drag.x;
      if (!drag.moved && Math.abs(by) < DRAG_FROM) return;
      if (!drag.moved) table.setPointerCapture(event.pointerId);
      drag.moved = true;
      drag.speed = (event.clientX - drag.seenX) / Math.max(1, event.timeStamp - drag.seenAt);
      drag.seenX = event.clientX;
      drag.seenAt = event.timeStamp;
      goal = drag.from - by / stepWidth();
      return move();
    }
    if (still || event.pointerType !== "mouse") return;
    const box = cards[front].getBoundingClientRect();
    const x = (event.clientX - box.left) / box.width - 0.5;
    const y = (event.clientY - box.top) / box.height - 0.5;
    const over = Math.abs(x) < 0.5 && Math.abs(y) < 0.5;
    lean.toY = over ? x * 2 * LEAN : 0;
    lean.toX = over ? y * -2 * LEAN : 0;
    move();
  });
  const drop = (event) => {
    if (drag?.id !== event.pointerId || !drag.moved) return;
    snap(Math.max(-1, Math.min(1, -drag.speed * 0.45)));
  };
  table.addEventListener("pointerup", drop);
  table.addEventListener("pointercancel", drop);
  table.addEventListener("pointerleave", () => {
    lean.toX = lean.toY = 0;
    move();
  });

  new IntersectionObserver(([entry]) => {
    if (entry.isIntersecting === seen) return;
    seen = entry.isIntersecting;
    play();
  }, { threshold: 0.35 }).observe(table);
  for (const card of cards) card.dataset.step = LAST;
  section.classList.add("turns");
  section.querySelector(".controls").hidden = false;
  draw();
}
