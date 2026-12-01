# 0022. The local server needs a page secret, and a person pairs each browser

Status: Accepted, 2026-12-01, recovered from code comments

## Context

whystack-ui is a local HTTP server. Some requests run whystack commands. Other accounts on the computer, other programs, and other web sites can all reach a port on localhost.

## Decision

- Every `/api` request carries the page secret in the `X-Whystack-Token` header. Another account cannot read the 0600 file that holds it.
- The app makes a new secret at each start, so a restart signs out every browser. The dev server (`--watch`) keeps the secret of its last start. `--new-token` makes a new one.
- The secret is written to `ui-token-<port>` and a sign-in page to `ui-open-<port>.html` in the state folder, both 0600.
- The sign-in link gives the secret in the URL fragment, which the browser never sends. `auth.js` runs before the page, keeps the secret in `localStorage`, takes it off the URL, and adds it to each `api/` fetch. The page reads the API only through fetch.
- With storage blocked, the secret lasts for this page only, and a reload loses it.
- Compare secrets in time that does not depend on where the texts differ.
- The page name is `whystack.localhost`. A browser keeps the secret per host name, so the link always uses one name. Use it only when the server also holds `::1`, else another program could listen there. Without `::1`, the link uses `127.0.0.1`.
- Answer only our own host names. Another site can point its own name at `127.0.0.1`. A POST must carry our own origin.
- A request without a valid secret gets 401. The page then shows one banner with a sign-in button.
- Pairing: the button asks the server for a code, and the Mac shows a native dialog with the same code. When the person clicks Allow, the browser that asked gets the secret. Only that browser knows the request id. A final answer ends the request, so the secret goes out once.
- Return does not click Allow, and Escape clicks Deny, so an Allow is always on purpose. The code goes to the dialog as an argument, never as script text.
- The code is four digits from two random bytes. The small bias does not matter: the code only shows which browser asked.
- One request waits at a time, and a rest time follows a Deny or a timeout, so no program can show dialog after dialog.
- The request line and headers have a 16 KiB cap. The body has its own cap: a stack edit or a project file save can send a whole file, and every other request stays small. Body bytes already in the buffer count against the limit.
- One thread per connection, as a browser opens spare connections that send nothing.
- The server sends `nosniff`, so each file has its own type.
- No outbound call follows a redirect, so the headers go only to the given URL. Only https URLs are permitted, and each answer has a size limit. The computer's own certificate store checks each server.

## Consequences

- Without the secret, any local program or web page can run whystack commands.
- A secret in a query string reaches logs and the history.
- A dialog with Allow on Return lets a script pair a browser with no person.

## Code

- `app/ui/src/main.rs`: `TOKEN`, `save_token`, `same_secret`, `page_host`, `body_limit`, `mode_json`
- `app/ui/src/pair.rs`: `start_json`, `status_json`, `dialog`, `code`, `rest_left`
- `app/ui/src/web.rs`: `call`, `get_text`
- `app/ui/web/auth.js`
