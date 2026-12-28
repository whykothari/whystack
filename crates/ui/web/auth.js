(() => {
  const KEY = "whystack-ui-token";
  const given = /^#token=([0-9a-f]{64})$/.exec(location.hash)?.[1] ?? null;
  let token = given;
  try {
    if (given) localStorage.setItem(KEY, given);
    else token = localStorage.getItem(KEY);
  } catch {}
  if (given) history.replaceState(null, "", location.pathname + location.search);

  const toApi = (input) => {
    const url = new URL(input instanceof Request ? input.url : String(input), location.href);
    return url.origin === location.origin && url.pathname.startsWith("/api/");
  };

  let said = false;
  const locked = async () => {
    if (said) return;
    said = true;
    document.documentElement.classList.add("signed-out");
    const { el, icon } = await import("./dom.js");
    const note = el("div", { className: "warn signin", role: "alert" });

    const show = (state) => {
      const mark = icon(state.icon);
      mark.classList.toggle("spin", Boolean(state.spin));
      const parts = [mark, el("div", { className: "signin-text" }, state.title && el("b", {}, state.title), state.body)];
      if (state.code) parts.push(el("div", { className: "signin-code" }, state.code));
      if (state.button) {
        const primary = state.button === "signin";
        const sign = icon(state.busy ? "spinner" : primary ? "signin" : "sync");
        sign.classList.toggle("spin", Boolean(state.busy));
        const button = el("button", { type: "button", className: primary ? "primary" : "again" }, sign, primary ? "Sign in" : "Try again");
        if (state.busy) button.ariaBusy = "true";
        else button.onclick = ask;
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
          } catch {}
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
