// The local app needs the secret of its start on each API request. The sign-in link that whystack ui opens
// gives it in the fragment, #token=<secret>, which the browser never sends to a server. This script runs
// before the page: it keeps the secret in localStorage, which belongs to this origin alone, port included,
// takes it off the URL, and adds it to each fetch of api/ on this origin as the X-Whystack-Token header.
// The page reads the API only through fetch, so no request needs another way to carry it.
// The hosted page has no API, so this script does nothing there.
(() => {
  const KEY = "whystack-ui-token";
  const given = /^#token=([0-9a-f]{64})$/.exec(location.hash)?.[1] ?? null;
  let token = given;
  try {
    if (given) localStorage.setItem(KEY, given);
    else token = localStorage.getItem(KEY);
  } catch {
    // With storage blocked, the secret lasts for this page only.
  }
  if (given) history.replaceState(null, "", location.pathname + location.search);

  const toApi = (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input), location.href);
    return url.origin === location.origin && url.pathname.startsWith("/api/");
  };

  // A request with no valid secret gets 401. The page then says how to sign in, once.
  let said = false;
  const locked = () => {
    if (said) return;
    said = true;
    const note = document.createElement("p");
    note.className = "warn";
    note.setAttribute("role", "alert");
    note.textContent = "This browser is not signed in to whystack-ui. Run whystack ui, or /whystack in Claude Code, to open it signed in.";
    const show = () => document.body.prepend(note);
    if (document.body) show();
    else addEventListener("DOMContentLoaded", show, { once: true });
  };

  const plain = window.fetch.bind(window);
  window.fetch = (input, init) => {
    if (!toApi(input)) return plain(input, init);
    let request = new Request(input, init);
    if (token) {
      const headers = new Headers(request.headers);
      headers.set("X-Whystack-Token", token);
      request = new Request(request, { headers });
    }
    return plain(request).then((response) => {
      if (response.status === 401) locked();
      return response;
    });
  };
})();
