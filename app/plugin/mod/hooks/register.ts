import type { Register } from 'claude-code'

const PORT = '4747'
const PAGE = `http://127.0.0.1:${PORT}/`
const PANE = 'whystack-mod'
const MAX = 6

const OPEN = [
  'h="${WHYSTACK_HOME:-}"; case "$h" in /*) ;; *) h="$HOME/.whystack" ;; esac',
  'a="$h/state/ui-open-$1.html"; b="${XDG_STATE_HOME:-$HOME/.local/state}/whystack/ui-open-$1.html"',
  'u="$2"; [ -f "$b" ] && u="$b"; [ -f "$a" ] && { [ ! -f "$b" ] || [ "$a" -nt "$b" ]; } && u="$a"',
  'command -v open >/dev/null && exec open "$u" || exec xdg-open "$u"',
].join('\n')

const WHYSTACK = 'w="$(command -v whystack || echo "$HOME/.local/bin/whystack")"; '
const START = WHYSTACK + 'nohup "$w" ui >/dev/null 2>&1 &'
const MODE = WHYSTACK + 'exec "$w" mode "$@"'
const APPLIED = WHYSTACK + 'exec "$w" mode --applied "$1"'

const TOOLS: [string, 'read' | 'write' | 'risky', string][] = [
  ['mode_show', 'read', 'Show the mode'],
  ['plan', 'read', 'Plan a change'],
  ['mode_apply', 'write', 'Apply a mode'],
  ['allow_apply', 'write', 'Allow a domain'],
  ['link_apply', 'risky', 'Link the stack'],
]

const TIER = { read: 'success', write: 'warning', risky: 'error' } as const

type Group = { label: string; items: string[] }

type Status = {
  root: string
  mode: string
  top: string
  plugins: Group[]
  servers: Group[]
  skills: Group[]
  counts: [number, number, number]
  alerts: string[]
}

let status: Status | undefined

const slug = (name: string) => name.replace(/[^A-Za-z0-9_-]/g, '_')

const common = (names: string[]) => {
  let prefix = names[0] ?? ''
  for (const name of names) while (!name.startsWith(prefix)) prefix = prefix.slice(0, -1)
  return prefix.slice(0, prefix.lastIndexOf('-') + 1)
}

function byPrefix(names: string[]): Group[] {
  const keys = new Map<string, string[]>()
  for (const name of names) {
    const key = name.split('-')[0] ?? name
    keys.set(key, [...(keys.get(key) ?? []), name])
  }
  const groups: Group[] = []
  const rest: string[] = []
  for (const list of keys.values()) {
    const prefix = list.length > 1 ? common(list) : ''
    if (prefix) groups.push({ label: prefix.slice(0, -1), items: list.map((n) => n.slice(prefix.length)) })
    else rest.push(...list)
  }
  if (rest.length) groups.push({ label: groups.length ? 'other' : '', items: rest })
  return groups
}

function byHost(servers: [string, number][]): Group[] {
  const hosts = new Map<string, string[]>()
  for (const [name, count] of servers) {
    const space = name.indexOf(' ')
    const host = space > 0 && servers.filter(([n]) => n.startsWith(name.slice(0, space + 1))).length > 1 ? name.slice(0, space) : 'local'
    hosts.set(host, [...(hosts.get(host) ?? []), `${host === 'local' ? name : name.slice(space + 1)} ${count}`])
  }
  return [...hosts].map(([label, items]) => ({ label, items })).sort((a, b) => Number(a.label === 'local') - Number(b.label === 'local'))
}

function bySource(commands: { name: string; plugin?: string; source: string }[]): Group[] {
  const counts = new Map<string, number>()
  for (const c of commands) {
    const from = c.name.includes(':') ? (c.name.split(':')[0] ?? c.name) : c.source === 'user' ? 'yours' : (c.plugin ?? 'yours')
    counts.set(from, (counts.get(from) ?? 0) + 1)
  }
  const items = [...counts].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([name, n]) => `${name} ${n}`)
  return [{ label: '', items }]
}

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
  const plugins: string[] = ((await $.state.get({ plugin: 'engine', key: 'plugins' })).value ?? [])
    .filter((p: { state: string }) => p.state === 'enabled')
    .map((p: { name: string }) => p.name)
    .sort()
  const tools: string[] = ((await $.tool.list()) ?? []).map((t: { name: string }) => t.name)
  const live: { name: string; state: string }[] = ((await $.state.get({ plugin: 'engine', key: 'servers' })).value ?? [])
    .filter((s: { state: string }) => s.state !== 'disabled')
    .sort((a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name))
  const servers: [string, number][] = live
    .filter((s) => s.state === 'connected')
    .map((s) => [s.name, tools.filter((t) => t.startsWith(`mcp__${slug(s.name)}__`)).length])
  const alerts = live.filter((s) => s.state !== 'connected').map((s) => `${s.name.replace(/^\S+ (?=\S)/, '')} ${s.state === 'needs-auth' ? 'needs sign-in' : s.state}`)
  const skills = ((await $.command.list()) ?? []).filter(
    (c: { source: string; plugin?: string }) => (c.source === 'plugin' || c.source === 'user') && c.plugin !== PANE,
  )
  return {
    root,
    mode,
    top,
    plugins: byPrefix(plugins),
    servers: byHost(servers),
    skills: bySource(skills),
    counts: [plugins.length, live.length, skills.length],
    alerts,
  }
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
    const cell = (width: number, text: string, props: object = {}) =>
      Box({ width, flexShrink: 0, children: [Text({ ...props, wrap: 'truncate-end', children: [text] })] })
    const line = (label: string, value: string) =>
      Box({ flexDirection: 'row', children: [cell(9, label, { dimColor: true }), Text({ wrap: 'truncate-middle', children: [value] })] })
    const head = (text: string) => Box({ marginTop: 1, children: [Text({ bold: true, color: 'suggestion', children: [text] })] })
    const items = (list: string[], join: string) =>
      list.length > MAX ? list.slice(0, MAX).join(join) + ` +${list.length - MAX}` : list.join(join) || 'none'
    const groups = (list: Group[], join: string) =>
      list.map((g) =>
        Box({
          flexDirection: 'row',
          children: [
            ...(list.some((x) => x.label) ? [cell(11, g.label, { dimColor: true })] : []),
            Box({ flexGrow: 1, flexShrink: 1, children: [Text({ wrap: 'wrap', children: [items(g.items, join)] })] }),
          ],
        }),
      )
    const [plugins, servers, skills] = s.counts
    return Box({
      flexDirection: 'column',
      children: [
        s.mode
          ? Box({
              flexDirection: 'row',
              columnGap: 1,
              children: [Text({ inverse: true, bold: true, color: 'success', children: [` ● ${s.mode} `] }), Text({ dimColor: true, children: ['mode'] })],
            })
          : Text({ color: 'warning', wrap: 'wrap', children: ['No mode · type /mode <name> or ask Claude'] }),
        line('root', s.top),
        ...(s.root !== s.top ? [line('project', s.root)] : []),
        Text({ dimColor: true, children: [`${plugins} plugins · ${servers} servers · ${skills} skills`] }),
        ...s.alerts.map((a) => Text({ color: 'warning', wrap: 'truncate-end', children: [`! ${a}`] })),
        head('PLUGINS'),
        ...groups(s.plugins, ' '),
        head('MCP SERVERS · TOOLS'),
        ...groups(s.servers, ' · '),
        head('SKILLS BY SOURCE'),
        ...groups(s.skills, ' · '),
        head('WHYSTACK TOOLS'),
        ...TOOLS.map(([name, tier, text]) =>
          Box({ flexDirection: 'row', children: [cell(13, name), cell(7, tier, { color: TIER[tier] }), Text({ wrap: 'truncate-end', children: [text] })] }),
        ),
        Text({ dimColor: true, children: ['write and risky ask you first'] }),
        Box({
          flexDirection: 'row',
          columnGap: 2,
          marginTop: 1,
          children: [
            Button({ key: 'open', label: 'Open whystack-ui', hotkey: 'o', plain: true, onPress: async () => $.ui.toast(await openPage($)) }),
            Button({
              key: 'refresh',
              label: 'Refresh',
              plain: true,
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
