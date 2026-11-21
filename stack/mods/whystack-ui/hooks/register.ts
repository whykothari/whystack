import type { Register } from 'claude-code'

// whystack-ui listens on this address unless you start it with --port.
const PAGE = 'http://localhost:4747/'

// Opens the page in the default browser: `open` on macOS, `xdg-open` on Linux.
const OPEN = 'command -v open >/dev/null && exec open "$1" || exec xdg-open "$1"'

// Starts `whystack ui` apart from Claude Code, so the page keeps running after the session ends.
// whystack ui opens the browser by itself once it listens.
const START = 'w="$(command -v whystack || echo "$HOME/.local/bin/whystack")"; nohup "$w" ui >/dev/null 2>&1 &'

// Runs `whystack mode` in the folder of the session, the same command as a terminal and whystack-ui.
// The arguments are the mode and --yes, or none to show the mode of the repo.
const MODE = 'w="$(command -v whystack || echo "$HOME/.local/bin/whystack")"; exec "$w" mode "$@"'

export const register: Register = (on) => {
  on('session.start', async ($, e, next) => {
    try {
      await $.command.register({ name: 'whystack', description: 'Open whystack-ui in your browser', immediate: true })
      await $.command.register({ name: 'mode', description: 'Show or switch the mode of this repo: /mode <mode> [--yes]', immediate: true })
    } catch (error) {
      $.ui.log('cannot add the whystack commands: ' + String((error as Error)?.message ?? error))
    }
    return next(e)
  })

  on('command.run', { command: 'mode' }, async ($, e) => {
    const words = (e.args ?? '').trim().split(/\s+/).filter(Boolean)
    const yes = words.filter((w) => w === '--yes')
    const names = words.filter((w) => w !== '--yes')
    // The mode is always the repo of the session, so a folder is not an argument.
    if (names.length > 1 || names.some((w) => w.startsWith('-') || w.includes('/'))) {
      return { text: 'Use /mode, /mode <mode>, or /mode <mode> --yes. /mode works on the repo of this session.' }
    }
    try {
      // The command runs in the folder of the session, so it shows or switches the mode of that repo.
      const r = await $.process.run(['/bin/sh', '-c', MODE, 'sh', ...names, ...yes.slice(0, 1)])
      const text = (r.stdout + r.stderr).replace(/^whystack: /gm, '').trim()
      return { text: text || 'whystack mode printed nothing.' }
    } catch (error) {
      return { text: 'Cannot run whystack mode: ' + String((error as Error)?.message ?? error) + '. Run `whystack mode` in a terminal.' }
    }
  })

  on('command.run', { command: 'whystack' }, async ($) => {
    let running = false
    try {
      running = (await $.http.fetch(PAGE)).ok
    } catch {
      running = false
    }
    try {
      if (running) {
        await $.process.run(['/bin/sh', '-c', OPEN, 'sh', PAGE])
        return { text: 'Opened whystack-ui at ' + PAGE }
      }
      await $.process.run(['/bin/sh', '-c', START])
      return { text: 'Starting whystack-ui. It opens in your browser. The first start in a clone builds it, which can take a minute.' }
    } catch (error) {
      return { text: 'Cannot open whystack-ui: ' + String((error as Error)?.message ?? error) + '. Run `whystack ui` in a terminal.' }
    }
  })
}
