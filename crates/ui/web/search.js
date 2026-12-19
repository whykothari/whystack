function score(label, query) {
  const text = label.toLowerCase();
  if (!query) return 1;
  const at = text.indexOf(query);
  if (at === 0) return 4;
  if (at > 0 && (text[at - 1] === " " || text[at - 1] === "/" || text[at - 1] === "-")) return 3;
  if (query.length > 1 && text.split(/[\s/_-]+/).map((w) => w[0] ?? "").join("").includes(query)) return 2.5;
  if (at > 0) return 2;
  let from = 0;
  for (const letter of query) {
    from = text.indexOf(letter, from) + 1;
    if (!from) return 0;
  }
  return 1;
}

function oneEdit(a, b) {
  if (Math.abs(a.length - b.length) > 1) return false;
  let prev = Array.from({ length: b.length + 1 }, (_, j) => j);
  let before = null;
  for (let i = 1; i <= a.length; i++) {
    const row = [i];
    for (let j = 1; j <= b.length; j++) {
      row[j] = Math.min(prev[j] + 1, row[j - 1] + 1, prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (before && i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) row[j] = Math.min(row[j], before[j - 2] + 1);
    }
    before = prev;
    prev = row;
  }
  return prev[b.length] <= 1;
}

const TYPO_MIN = 4;

function wordScore(entry, word, typo) {
  const hit = score(entry.name, word) * 2 || (entry.text.includes(word) ? 1 : 0);
  if (hit || !typo || word.length < TYPO_MIN) return hit;
  return entry.words.some((w) => oneEdit(word, w) || oneEdit(word, w.slice(0, word.length))) ? 0.5 : 0;
}

const FAR = 10000;

function place(entry, word) {
  const inName = entry.name.indexOf(word);
  if (inName >= 0) return inName;
  const inText = entry.text.indexOf(word);
  return inText >= 0 ? FAR + inText : 2 * FAR;
}

export function findAll(items, query, fields) {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return items;
  const entries = items.map((item) => {
    const { name, text } = fields(item);
    const lower = { name: name.toLowerCase(), text: text.toLowerCase() };
    return { item, ...lower, words: `${lower.name} ${lower.text}`.split(/[^a-z0-9]+/).filter((w) => w.length >= TYPO_MIN - 1) };
  });
  const run = (typo) => entries
    .map((entry) => {
      let total = 0;
      let at = 0;
      for (const word of words) {
        const hit = wordScore(entry, word, typo);
        if (!hit) return null;
        total += hit;
        at += place(entry, word);
      }
      return { item: entry.item, total, at, size: entry.name.length };
    })
    .filter(Boolean)
    .sort((a, b) => b.total - a.total || a.at - b.at || a.size - b.size);
  const exact = run(false);
  return (exact.length ? exact : run(true)).map((hit) => hit.item);
}

export const byName = (items, query) => findAll(items, query, (item) => ({ name: item.name, text: "" }));
