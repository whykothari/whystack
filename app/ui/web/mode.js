const answer = await fetch("api/mode")
  .then((response) => (response.ok ? response.json() : null))
  .catch(() => null);

export const local = answer?.mode === "local";

export const hasRepo = answer?.repo !== false;

export const watchStamp = answer?.watch ?? null;
