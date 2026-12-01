# 0018. Updates run in a server queue, one lane per installer

Status: Accepted, 2026-12-01, recovered from code comments

## Context

whystack-ui updates the agent CLIs and desktop apps of each provider. Two installs through one installer can break each other. The page is a browser tab that can reload or close. An install that stops half way can break the program.

## Decision

- The page updates only agent CLIs and agent desktop apps. Other programs are not on this page.
- The page finds how each program was installed from its real path, and updates it only through that installer.
- The page never takes a command from the browser. The server builds each command. An install sends only the provider id, and uses the command from the maker's docs. The job id is `install:<id>`.
- Each update and install asks first, as it changes the computer.
- The server keeps one lane per installer. Lanes run at the same time. Jobs in one lane run one at a time, in the order you asked, so two Homebrew or npm installs never collide.
- Homebrew stops at once when another brew process holds its lock. Two `npm -g` installs into one prefix can break each other's files. The npm lane is the real global prefix of the npm on PATH, so an install and an update into one prefix share one lane. A shim, such as one of asdf, sits outside that prefix.
- npm runs from the same Node install, with its bin folder first on PATH, as npm is a Node script.
- One lock holds the check and the add, so two requests cannot both add a job. A job that waits or runs already gives `busy`.
- An update that another page started is the same job, so the run follows it. Only the `busy` error means that. Another refusal has its own reason.
- A queued item can leave the queue. A running install does not stop.
- The work of a queued job lives only in this process. After a restart a queued job never installs, so a restart does not change the computer by itself. It fails with a reason, and the page offers Retry.
- A panic fails only its job, so the lane goes on to the next one.
- An update gets more time than a query (`UPDATE_LIMIT`), as a package manager can download a lot.
- `pipefail`: a failed download in `curl ... | bash` fails the job.
- The saved job list can name folders, so the file is 0600.
- One Homebrew call reads the installed and newest versions of the installed agents only, from the local index. AGENTS.md lets the page read Homebrew only for installed agents, so it names each package.
- `brew info` never updates the index, so an old index says that an outdated app is current. A check reads a new index when it is more than 6 hours old. The app keeps the time of its last try, so a failed index update does not run on each check. A slow or failed index update leaves the old index, and the check goes on.
- `--greedy` also updates a cask that updates itself, which `brew upgrade` skips by default.
- A read must not start a background update.
- A CLI that ships inside an app bundle has the installer of that app. The app row stands for both.
- The page links to the maker's changelog of each CLI and app. It does not read them.
- The page shows the version of this whystack-ui build. It does not look up a newer release.
- The page polls a job every 2 seconds until it ends, as the server is on this computer. The POSTs go one after another, so the server queues a lane in the order of the list.
- The server keeps the queue, so a page reload follows the jobs that wait or run. An install from the Providers page shows its progress there, so the update run leaves it out.

## Consequences

- One shared queue makes a slow Homebrew update block an npm update for minutes.
- Two parallel installs into one prefix can leave a broken CLI.
- A command from the browser lets any page that gets the secret run any program.

## Code

- `app/ui/src/updates.rs`: `enqueue`, `finish`, `cancel_json`, `install_json`, `install_lane`, `npm_lane`, `brew_info`, `refresh_brew_index`, `fold_bundled`, `save`, `TASKS`, `NOT_STARTED`, `INDEX_AGE`, `UPDATE_LIMIT`, `CHANGELOGS`
- `app/ui/web/updaterun.js`: `track`, `follow`, `cancelItem`
- `app/ui/web/manage.js`: `askUpdate`, `installButton`
- `app/ui/web/sidefoot.js`
