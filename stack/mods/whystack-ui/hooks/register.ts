import type { Register } from 'claude-code'

// whystack-ui listens on this address unless you start it with --port.
const PAGE = 'http://localhost:4747/'

// Opens the page in the default browser: `open` on macOS, `xdg-open` on Linux.
const OPEN = 'command -v open >/dev/null && exec open "$1" || exec xdg-open "$1"'

// Starts `whystack ui` apart from Claude Code, so the page keeps running after the session ends.
// whystack ui opens the browser by itself once it listens.
const START = 'w="$(command -v whystack || echo "$HOME/.local/bin/whystack")"; nohup "$w" ui >/dev/null 2>&1 &'

export const register: Register = (on) => {
  on('session.start', async ($, e, next) => {
    try {
      await $.command.register({ name: 'whystack', description: 'Open whystack-ui in your browser', immediate: true })
    } catch (error) {
      $.ui.log('cannot add /whystack: ' + String((error as Error)?.message ?? error))
    }
    return next(e)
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
