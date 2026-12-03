import type { Register } from 'claude-code'

const PORT = '4747'
const PAGE = `http://127.0.0.1:${PORT}/`
const PANE = 'whystack-mod'
const MAX = 12

const OPEN = [
  'h="${WHYSTACK_HOME:-}"; case "$h" in /*) ;; *) h="$HOME/.whystack" ;; esac',
  'if [ -d "$h/roles" ]; then d="$h/state"; else d="${XDG_STATE_HOME:-$HOME/.local/state}/whystack"; fi',
  'u="$2"; [ -f "$d/ui-open-$1.html" ] && u="$d/ui-open-$1.html"',
  'command -v open >/dev/null && exec open "$u" || exec xdg-open "$u"',
].join('\n')

const WHYSTACK = 'w="$(command -v whystack || echo "$HOME/.local/bin/whystack")"; '
const START = WHYSTACK + 'nohup "$w" ui >/dev/null 2>&1 &'
const MODE = WHYSTACK + 'exec "$w" mode "$@"'
const APPLIED = WHYSTACK + 'exec "$w" mode --applied "$1"'

const TOOLS: [string, 'read' | 'write' | 'risky', string][] = [
  ['mode_show', 'read', 'Show the mode and the modes of the stack'],
  ['plan', 'read', 'Plan a mode, allow or link change. Changes nothing'],
  ['mode_apply', 'write', 'Apply a mode plan with its sum. Asks you first'],
  ['allow_apply', 'write', 'Allow a domain with its sum. Asks you first'],
  ['link_apply', 'risky', 'Link the stack to this computer. Asks you first'],
]

const TIER = { read: 'success', write: 'warning', risky: 'error' } as const

type Status = {
  root: string
  mode: string
  top: string
  plugins: string[]
  servers: string[]
  skills: string[]
}

let status: Status | undefined

const slug = (name: string) => name.replace(/[^A-Za-z0-9_-]/g, '_')

const words = (list: string[]) =>
  list.length > MAX ? list.slice(0, MAX).join('  ') + `  +${list.length - MAX}` : list.join('  ') || 'none'

async function read($: any): Promise<Status> {
  const root: string = await $.session.root()
  let mode = ''
  let top = root
  try {
    const r = await $.process.run(['/bin/sh', '-c', APPLIED, 'sh', root])
    const [name, at] = (r.stdout.split('\n')[0] ?? '').split('\t')
    if (name && at) {
      mode = name
      top = at
    }
  } catch {
    mode = '?'
  }
  const plugins = ((await $.state.get({ plugin: 'engine', key: 'plugins' })).value ?? [])
    .filter((p: { state: string }) => p.state === 'enabled')
    .map((p: { name: string }) => p.name)
    .sort()
  const tools: string[] = ((await $.tool.list()) ?? []).map((t: { name: string }) => t.name)
  const servers = ((await $.state.get({ plugin: 'engine', key: 'servers' })).value ?? [])
    .filter((s: { state: string }) => s.state !== 'disabled')
    .map((s: { name: string; state: string }) => {
      const count = tools.filter((t) => t.startsWith(`mcp__${slug(s.name)}__`)).length
      return s.state === 'connected' ? `${s.name} ${count}` : `${s.name} (${s.state})`
    })
    .sort()
  const skills = ((await $.command.list()) ?? [])
    .filter((c: { source: string; plugin?: string }) => (c.source === 'plugin' || c.source === 'user') && c.plugin !== PANE)
    .map((c: { name: string }) => c.name)
    .sort()
  return { root, mode, top, plugins, servers, skills }
}

async function openPage($: any): Promise<string> {
  let running = false
  try {
    running = (await $.http.fetch(PAGE + 'app.css')).ok
  } catch {
    running = false
  }
  try {
    if (running) {
      await $.process.run(['/bin/sh', '-c', OPEN, 'sh', PORT, PAGE])
      return 'Opened whystack-ui at ' + PAGE
    }
    await $.process.run(['/bin/sh', '-c', START])
    return 'Starting whystack-ui. It opens in your browser. The first start in a clone builds it, which can take a minute.'
  } catch (error) {
    return 'Cannot open whystack-ui: ' + String((error as Error)?.message ?? error) + '. Run `whystack ui` in a terminal.'
  }
}

export const register: Register = (on) => {
  on('session.start', async ($, e, next) => {
    const failed = (name: string) => (error: unknown) =>
      $.ui.log('cannot add /' + name + ': ' + String((error as Error)?.message ?? error))
    await $.command
      .register({ name: 'whystack-mod', description: 'Show the whystack mode, root, plugins, MCP servers and skills of this session', immediate: true })
      .catch(failed('whystack-mod'))
    await $.command
      .register({ name: 'mode', description: 'Show or switch the mode of this repo: /mode <mode> [--yes]', immediate: true })
      .catch(failed('mode'))
    return next(e)
  })

  on('command.run', { command: 'mode' }, async ($, e) => {
    const parts = (e.args ?? '').trim().split(/\s+/).filter(Boolean)
    const yes = parts.filter((w) => w === '--yes')
    const names = parts.filter((w) => w !== '--yes')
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

  on('command.run', { command: PANE }, async ($) => {
    try {
      status = await read($)
      await $.ui.open({ id: PANE, title: 'whystack', focus: true, closeOnEscape: true })
      return {}
    } catch (error) {
      return { text: 'Cannot open the whystack pane: ' + String((error as Error)?.message ?? error) }
    }
  })

  on('ui.render', { component: 'Pane' }, async ($, e, next) => {
    if (e.requestId !== PANE) return next(e)
    const { Box, Text, Button } = $.ui.resolve(e)
    const s = status ?? (status = await read($))
    const row = (label: string, value: string, color?: string) =>
      Box({ flexDirection: 'row', children: [Text({ dimColor: true, children: [label.padEnd(9)] }), Text({ color, children: [value] })] })
    const head = (text: string) => Text({ bold: true, color: 'suggestion', children: [text] })
    const gap = Text({ children: [' '] })
    const tools = TOOLS.map(([name, tier, text]) =>
      Box({
        flexDirection: 'row',
        children: [Text({ children: [name.padEnd(13)] }), Text({ color: TIER[tier], children: [tier.padEnd(7)] }), Text({ wrap: 'wrap', children: [text] })],
      }),
    )
    return Box({
      flexDirection: 'column',
      children: [
        row('project', s.root),
        row('root', s.top),
        s.mode
          ? row('mode', s.mode, 'success')
          : row('mode', 'none · type /mode <name> or ask Claude', 'warning'),
        gap,
        head(`PLUGINS · ${s.plugins.length}`),
        Text({ wrap: 'wrap', children: [words(s.plugins)] }),
        head(`MCP SERVERS · ${s.servers.length}`),
        Text({ wrap: 'wrap', children: [words(s.servers)] }),
        head(`SKILLS AND COMMANDS · ${s.skills.length}`),
        Text({ wrap: 'wrap', children: [words(s.skills)] }),
        gap,
        head('WHYSTACK MCP TOOLS'),
        ...tools,
        Text({ dimColor: true, wrap: 'wrap', children: ['Ask Claude: "switch this repo to design". It plans, shows you the plan, then applies.'] }),
        gap,
        Box({
          flexDirection: 'row',
          columnGap: 2,
          children: [
            Button({ key: 'open', label: 'Open whystack-ui', hotkey: 'o', onPress: async () => $.ui.toast(await openPage($)) }),
            Button({
              key: 'refresh',
              label: 'Refresh',
              hotkey: 'r',
              onPress: async () => {
                status = await read($)
                $.ui.invalidate('ui.render')
              },
            }),
          ],
        }),
      ],
    })
  })
}
