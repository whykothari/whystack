import { expect, test } from 'claude-code/testing'

import type { CommandRunInput } from 'claude-code'

const DONE = { value: { exitCode: 0, stdout: '', stderr: '', isStdoutTruncated: false, isStderrTruncated: false } }

const PANE = {
  plugin: 'whystack-mod',
  component: 'Pane',
  requestId: 'whystack-mod',
  viewport: { columns: 120, rows: 40 },
  props: {
    title: 'whystack',
    isFocused: true,
    bodyColumns: 70,
    placement: 'dock',
    scroll: { offset: 0, bodyRows: 30 },
    view: {},
  },
} as const

function session(on: any, applied: string, ran: (readonly string[])[] = []) {
  on('session.root', () => ({ value: '/work/api' }))
  on('tool.list', () => ({ value: [{ name: 'mcp__plugin_whystack_whystack__plan' }, { name: 'mcp__plugin_whystack_whystack__mode_show' }] }))
  on('command.list', () => ({
    value: [
      { name: 'unslop', description: '', source: 'user' },
      { name: 'whystack:whystack', description: '', source: 'plugin', plugin: 'whystack' },
      { name: 'whystack-mod', description: '', source: 'plugin', plugin: 'whystack-mod' },
      { name: 'help', description: '', source: 'builtin' },
    ],
  }))
  on('state.get', (_: unknown, e: { key: string }) => ({
    value: {
      value:
        e.key === 'plugins'
          ? [
              { name: 'cc-plugin-diff', scope: 'user', state: 'enabled' },
              { name: 'cc-plugin-tips', scope: 'user', state: 'enabled' },
              { name: 'canva', scope: 'user', state: 'enabled' },
              { name: 'legal', scope: 'user', state: 'disabled' },
            ]
          : [
              { name: 'plugin_whystack_whystack', scope: 'user', state: 'connected' },
              { name: 'claude.ai Gmail', scope: 'user', state: 'connected' },
              { name: 'claude.ai Drive', scope: 'user', state: 'connected' },
              { name: 'claude.ai Figma', scope: 'user', state: 'needs-auth' },
            ],
    },
  }))
  on('ui.open', () => ({ value: { isPlaced: true } }))
  on('process.run', (_: unknown, e: { argv: readonly string[] }) => {
    ran.push(e.argv)
    return { value: { ...DONE.value, stdout: e.argv.join(' ').includes('--applied') ? applied : '' } }
  })
}

test('/mode runs whystack mode with the mode', async ($, on) => {
  const ran: (readonly string[])[] = []
  on('process.run', (_, e) => {
    ran.push(e.argv)
    return { value: { ...DONE.value, stdout: 'whystack: ~/p now uses the mode design. Start a new agent session there\n' } }
  })

  const { text } = await $.command.run({ command: 'mode', args: ' design ' } as CommandRunInput)

  expect(text).toBe('~/p now uses the mode design. Start a new agent session there')
  expect(ran[0]?.slice(4)).toEqual(['design'])
})

test('/mode passes --yes and shows the mode with no arguments', async ($, on) => {
  const ran: (readonly string[])[] = []
  on('process.run', (_, e) => {
    ran.push(e.argv)
    return DONE
  })

  await $.command.run({ command: 'mode', args: '--yes design' } as CommandRunInput)
  await $.command.run({ command: 'mode', args: '' } as CommandRunInput)
  const { text } = await $.command.run({ command: 'mode', args: '~/other' } as CommandRunInput)

  expect(ran[0]?.slice(4)).toEqual(['design', '--yes'])
  expect(ran[1]?.slice(4)).toEqual([])
  expect(ran.length).toBe(2)
  expect(text).toBe('Use /mode, /mode <mode>, or /mode <mode> --yes. /mode works on the repo of this session.')
})

test('the pane shows the mode, the root and the project first', async ($, on) => {
  session(on, 'software-engineer\t/work\n')

  await $.command.run({ command: 'whystack-mod', args: '' } as CommandRunInput)
  const ui = await $.ui.mount({ ...PANE, surface: 'desktop' })

  expect(await ui.find({ type: 'Text', text: ' ● software-engineer ' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: '/work' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: '/work/api' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: '3 plugins · 4 servers · 2 skills' })).toBeDefined()
  expect(await ui.find({ key: 'open' })).toBeDefined()
})

test('the pane groups plugins, servers and skills, and warns about a server', async ($, on) => {
  session(on, '')

  await $.command.run({ command: 'whystack-mod', args: '' } as CommandRunInput)
  const ui = await $.ui.mount({ ...PANE, surface: 'terminal' })

  expect(await ui.find({ type: 'Text', text: 'cc-plugin' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: 'diff tips' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: 'Drive 0 · Gmail 0' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: 'plugin_whystack_whystack 2' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: '! Figma needs sign-in' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: 'whystack 1 · yours 1' })).toBeDefined()
  expect(await ui.find({ type: 'Text', text: 'mode_apply' })).toBeDefined()
})

test('the pane says how to pick a mode when the project has none', async ($, on) => {
  session(on, '')

  await $.command.run({ command: 'whystack-mod', args: '' } as CommandRunInput)
  const ui = await $.ui.mount({ ...PANE, surface: 'terminal' })

  expect(await ui.find({ type: 'Text', text: /^No mode · type \/mode/ })).toBeDefined()
})

test('the open button opens whystack-ui when it runs', async ($, on) => {
  const ran: (readonly string[])[] = []
  const toasts: string[] = []
  session(on, '', ran)
  on('http.fetch', () => ({ value: { status: 200, ok: true, headers: {}, text: '' } }))
  on('ui.toast', (_, e) => {
    toasts.push(e.text)
    return { value: undefined }
  })

  await $.command.run({ command: 'whystack-mod', args: '' } as CommandRunInput)
  const ui = await $.ui.mount({ ...PANE, surface: 'desktop' })
  await ui.press({ key: 'open' })

  expect(toasts).toEqual(['Opened whystack-ui at http://127.0.0.1:4747/'])
  expect(ran.at(-1)?.at(-1)).toBe('http://127.0.0.1:4747/')
})
