// The local app answers /api/mode. The hosted page is static files with no server, so the request fails there.
// Parts that run commands or read this computer show only when local is true.

const answer = await fetch("api/mode")
  .then((response) => (response.ok ? response.json() : null))
  .catch(() => null);

export const local = answer?.mode === "local";

// False only on the first run of the local app, before the owner picks a folder for the repo.
export const hasRepo = answer?.repo !== false;

// Set only when the server runs with --watch, for work on the page itself.
export const watchStamp = answer?.watch ?? null;
