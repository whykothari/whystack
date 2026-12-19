import { el } from "./dom.js";

const initials = (name) => (name.split(/[-_.\s]+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join("") || "?").toUpperCase();
const HUES = [350, 20, 42, 150, 175, 200, 225, 255, 280, 315];
const hue = (name) => HUES[[...name].reduce((h, c) => Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0, 2166136261) % HUES.length];

export const shopIcon = (shop, name) => `registry-icons/${encodeURIComponent(shop)}/${encodeURIComponent(name)}`;
export const stackIcon = (name) => `stack-icons/${encodeURIComponent(name)}`;

export function mark(name, src = null, size = null) {
  const box = el("span", { className: `market-mark${size ? ` mark-${size}` : ""}`, ariaHidden: "true" }, initials(name));
  box.style.setProperty("--hue", hue(name));
  if (src) {
    const img = el("img", { src, alt: "", loading: "lazy", onerror: () => img.remove() });
    box.append(img);
  }
  return box;
}

export const withMark = (node, name, src, size) => el("span", { className: `with-mark with-${size}` }, mark(name, src, size), node);
