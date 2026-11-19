// The server checks the dev code against a slow hash built into the binary, and keeps it in ~/.config/whystack/dev-code.
// The page only asks. The dev routes of the server refuse to answer without the code.
// To add a dev, run `whystack-ui --new-dev <username>`, give the code to the dev, and add the entry to ui/src/devs.json.

import { getJson } from "./dom.js";

export const CODE_LENGTH = 10;
export const CODE_PATTERN = /^[A-Z]{10}$/;

// The username of the dev that this computer holds a valid code for, or null.
export async function savedDev() {
  const { username } = await getJson("api/dev-code").catch(() => ({}));
  return username ?? null;
}

export async function enterCode(username, code) {
  const answer = await getJson("api/dev-code", { method: "POST", body: JSON.stringify({ username, code }) });
  return Boolean(answer.username);
}

export async function forgetCode() {
  await getJson("api/dev-code/forget", { method: "POST" });
}
