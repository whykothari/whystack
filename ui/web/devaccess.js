// The dev view shows only for a dev whose code matches the SHA-256 hash for their username in devs.json.
// This hides the view. It is not security, because the code is public.
// To add a dev, make a code and its hash, give the code to the dev, and add "username": "hash" to devs.json:
//   code="$(LC_ALL=C tr -dc A-Z < /dev/urandom | head -c 6)"; echo "$code"; printf '%s' "$code" | shasum -a 256

export const CODE_LENGTH = 6;
export const CODE_PATTERN = /^[A-Z]{6}$/;

async function getJson(url, options) {
  const response = await fetch(url, options);
  const body = await response.json().catch(() => ({}));
  if (!response.ok) throw new Error(body.error ?? response.statusText);
  return body;
}

async function sha256(text) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

async function matches(username, code) {
  const devs = await getJson("/devs.json");
  return Object.hasOwn(devs, username) && devs[username] === (await sha256(code));
}

// The username of the dev that this Mac's Keychain holds, when that code still matches.
export async function savedDev() {
  const saved = await getJson("/api/dev-code").catch(() => ({}));
  if (!saved.username || !saved.code) return null;
  return (await matches(saved.username, saved.code)) ? saved.username : null;
}

export async function enterCode(username, code) {
  if (!(await matches(username, code))) return false;
  await getJson("/api/dev-code", { method: "POST", body: JSON.stringify({ username, code }) });
  return true;
}

export async function forgetCode() {
  await getJson("/api/dev-code/forget", { method: "POST" });
}
