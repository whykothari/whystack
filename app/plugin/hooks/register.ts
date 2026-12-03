import type { Register } from 'claude-code'

const PORT = '4747'
const PAGE = `http://127.0.0.1:${PORT}/`

const OPEN = [
  'h="${WHYSTACK_HOME:-}"; case "$h" in /*) ;; *) h="$HOME/.whystack" ;; esac',
  'if [ -d "$h/roles" ]; then d="$h/state"; else d="${XDG_STATE_HOME:-$HOME/.local/state}/whystack"; fi',
  'u="$2"; [ -f "$d/ui-open-$1.html" ] && u="$d/ui-open-$1.html"',
  'command -v open >/dev/null && exec open "$u" || exec xdg-open "$u"',
].join('\n')

const START = 'w="$(command -v whystack || echo "$HOME/.local/bin/whystack")"; nohup "$w" ui >/dev/null 2>&1 &'

const MODE = 'w="$(command -v whystack || echo "$HOME/.local/bin/whystack")"; exec "$w" mode "$@"'

const COMMANDS = [
  { name: 'whystack', description: 'Open whystack-ui in your browser' },
  { name: 'mode', description: 'Show or switch the mode of this repo: /mode <mode> [--yes]' },
]

export const register: Register = (on) => {
  on('session.start', async ($, e, next) => {
    for (const command of COMMANDS) {
      try {
        await $.command.register({ ...command, immediate: true })
      } catch (error) {
        $.ui.log('cannot add /' + command.name + ': ' + String((error as Error)?.message ?? error))
      }
    }
    return next(e)
  })

  on('command.run', { command: 'mode' }, async ($, e) => {
    const words = (e.args ?? '').trim().split(/\s+/).filter(Boolean)
    const yes = words.filter((w) => w === '--yes')
    const names = words.filter((w) => w !== '--yes')
    if (names.length > 1 || names.some((w) => w.startsWith('-') || w.includes('/'))) {
      return { text: 'Use /mode, /mode <mode>, or /mode <mode> --yes. /mode works on the repo of this session.' }
    }
    try {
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
      running = (await $.http.fetch(PAGE + 'app.css')).ok
    } catch {
      running = false
    }
    try {
      if (running) {
        await $.process.run(['/bin/sh', '-c', OPEN, 'sh', PORT, PAGE])
        return { text: 'Opened whystack-ui at ' + PAGE }
      }
      await $.process.run(['/bin/sh', '-c', START])
      return { text: 'Starting whystack-ui. It opens in your browser. The first start in a clone builds it, which can take a minute.' }
    } catch (error) {
      return { text: 'Cannot open whystack-ui: ' + String((error as Error)?.message ?? error) + '. Run `whystack ui` in a terminal.' }
    }
  })
}
