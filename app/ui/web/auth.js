// The local app needs the page secret on each API request. The sign-in link that whystack ui opens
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

  // A request with no valid secret gets 401. The page then shows, once, a banner with a sign-in button. The button
  // asks the server for a code, and the Mac shows a dialog with the same code. Allow there gives this browser
  // the secret. See pair.rs. Codex wrote the copy.
  // Lucide 1.70.0. The licence notice is in dom.js.
  const ICONS = {
    lock: '<rect width="18" height="11" x="3" y="11" rx="2" ry="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
    signin: '<path d="m10 17 5-5-5-5"/><path d="M15 12H3"/><path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/>',
    again: '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"/><path d="M8 16H3v5"/>',
    spinner: '<path d="M21 12a9 9 0 1 1-6.219-8.56"/>',
    check: '<path d="M20 6 9 17l-5-5"/>',
  };
  const icon = (name, spin) => {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("class", spin ? "icon spin" : "icon");
    svg.setAttribute("aria-hidden", "true");
    svg.innerHTML = ICONS[name];
    return svg;
  };
  const make = (tag, className, ...children) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    node.append(...children);
    return node;
  };

  let said = false;
  const locked = () => {
    if (said) return;
    said = true;
    // A signed-out browser shows only this note. The agent notices hide, since their buttons would fail.
    document.documentElement.classList.add("signed-out");
    // role="alert" reads the banner when it shows and reads each new state.
    const note = make("div", "warn signin");
    note.setAttribute("role", "alert");

    // state: { icon, spin, title, body, code, button: "signin" | "again", busy }
    const show = (state) => {
      const text = make("div", "signin-text");
      if (state.title) text.append(make("b", "", state.title));
      if (state.body) text.append(state.body);
      const parts = [icon(state.icon, state.spin), text];
      if (state.code) parts.push(make("div", "signin-code", state.code));
      if (state.button) {
        const primary = state.button === "signin";
        const button = make(
          "button",
          primary ? "primary" : "again",
          icon(state.busy ? "spinner" : primary ? "signin" : "again", state.busy),
          primary ? "Sign in" : "Try again",
        );
        button.type = "button";
        if (state.busy) button.setAttribute("aria-busy", "true");
        else button.addEventListener("click", ask);
        parts.push(button);
      }
      const hadFocus = note.contains(document.activeElement);
      note.replaceChildren(...parts);
      if (hadFocus) note.querySelector("button")?.focus();
    };
    const failed = (body) => show({ icon: "lock", body, button: "again" });

    const post = (path, body) => plain(path, { method: "POST", body }).then((r) => r.json());
    const wait = (id) =>
      post("/pair/status", id).then((answer) => {
        if (answer.state === "allowed" && answer.token) {
          try {
            localStorage.setItem(KEY, answer.token);
          } catch {
            // With storage blocked, the secret lasts for this page only, and a reload loses it.
          }
          token = answer.token;
          show({ icon: "check", body: "You’re signed in." });
          setTimeout(() => location.reload(), 600);
        } else if (answer.state === "waiting") {
          setTimeout(() => wait(id), 1000);
        } else if (answer.state === "denied") {
          failed("The Mac denied the request or the dialog timed out.");
        } else {
          failed("The sign-in request ended.");
        }
      });
    function ask() {
      show({
        icon: "lock",
        title: "This browser isn’t signed in",
        body: "Sending a sign-in request to your Mac",
        button: "signin",
        busy: true,
      });
      post("/pair/start", "")
        .then((answer) => {
          if (answer.error) return failed(answer.error);
          show({
            icon: "spinner",
            spin: true,
            title: "Confirm sign-in on your Mac",
            body: "Click Allow on your Mac only if the dialog shows the code you see here.",
            code: answer.code,
          });
          return wait(answer.id);
        })
        .catch(() => failed("The server isn’t responding. Run whystack ui to start it."));
    }

    show({
      icon: "lock",
      title: "This browser isn’t signed in",
      body: "Open a dialog on your Mac to sign in.",
      button: "signin",
    });
    // The note goes at the top of the page column, like the notices, and not across the sidebar.
    const place = () => (document.getElementById("main") ?? document.body).prepend(note);
    if (document.body) place();
    else addEventListener("DOMContentLoaded", place, { once: true });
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
