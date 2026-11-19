// The local app answers /api/mode. The hosted page is static files with no server, so the request fails there.
// Parts that run commands or read this Mac show only when local is true.

const answer = await fetch("/api/mode")
  .then((response) => (response.ok ? response.json() : null))
  .catch(() => null);

export const local = answer?.mode === "local";

// Set only when the server runs with --watch, for work on the page itself.
export const watchStamp = answer?.watch ?? null;
