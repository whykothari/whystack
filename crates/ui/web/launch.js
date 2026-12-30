import { deck } from "./launchdeck.js";
import { startFilm } from "./launchfilm.js";
import { journeys } from "./launchjourneys.js";
import { soundButton } from "./launchsound.js";

if (/^#\/\w/.test(location.hash)) location.replace(`browse.html${location.hash}`);

const one = (query) => document.querySelector(query);
const every = (query) => [...document.querySelectorAll(query)];
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
const scenes = every(".scene");

function place() {
  const middle = innerHeight * 0.5;
  const reach = innerHeight * 0.45;
  return scenes.slice(1).reduce((sum, scene) => {
    const t = Math.min(1, Math.max(0, (middle - scene.getBoundingClientRect().top + reach) / (2 * reach)));
    return sum + t * t * (3 - 2 * t);
  }, 0);
}

function reveal() {
  document.documentElement.classList.add("moving");
  const watch = new IntersectionObserver((entries) => {
    for (const entry of entries) if (entry.isIntersecting) entry.target.classList.add("in");
  }, { threshold: 0.08 });
  for (const node of every(".fade")) watch.observe(node);
}

let toastTimer;
function toast(text) {
  const note = one("#toast");
  note.textContent = text;
  note.classList.add("on");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => note.classList.remove("on"), 2200);
}

function selectText(node) {
  const range = document.createRange();
  range.selectNodeContents(node);
  getSelection().removeAllRanges();
  getSelection().addRange(range);
}

for (const button of every("[data-copy]")) {
  const code = button.previousElementSibling;
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(button.dataset.copy || code.textContent);
      toast("Copied. Paste it in your terminal.");
    } catch {
      if (button.dataset.copy) return toast(button.dataset.copy);
      selectText(code);
      toast("Selected. Copy it with the keyboard.");
    }
  });
}

const roles = every(".roles button");
for (const button of roles) {
  button.addEventListener("click", () => {
    for (const other of roles) other.setAttribute("aria-pressed", String(other === button));
    for (const count of every("[data-count]")) count.textContent = button.dataset[count.dataset.count];
    one("#role [data-line]").textContent = button.dataset.line;
    const top = button.dataset.top.split(/, | \| /);
    every("#role li").forEach((item, i) => (item.textContent = top[i]));
  });
}

one("#apply").addEventListener("click", () => {
  const applied = one("#after").hidden;
  one("#before").hidden = applied;
  one("#after").hidden = !applied;
  one("#apply").textContent = applied ? "Undo" : "Apply this change";
  one("#applied").textContent = applied ? "Applied. You can put it back." : "Back to how it was.";
});

if (!still) reveal();
journeys(one("#journeys"), { still });
deck(one("#skills"), { still });
const flat = () => (one(".film img").hidden = false);
startFilm(one("#film"), { place, still, flat }).catch((error) => {
  console.error(error);
  flat();
});
soundButton(one("#sound"));
