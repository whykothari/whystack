import { expect, test } from 'claude-code/testing'

import type { CommandRunInput } from 'claude-code'

const DONE = { value: { exitCode: 0, stdout: '', stderr: '', isStdoutTruncated: false, isStderrTruncated: false } }
// The engine fills in origin and presentation when a test runs a command.
const RUN = { command: 'whystack', args: '' } as CommandRunInput

test('opens the page when whystack-ui runs', async ($, on) => {
  const ran: (readonly string[])[] = []
  on('http.fetch', () => ({ value: { status: 200, ok: true, headers: {}, text: '' } }))
  on('process.run', (_, e) => {
    ran.push(e.argv)
    return DONE
  })

  const { text } = await $.command.run(RUN)

  expect(text).toBe('Opened whystack-ui at http://127.0.0.1:4747/')
  expect(ran.length).toBe(1)
  expect(ran[0]?.at(-1)).toBe('http://127.0.0.1:4747/')
})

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

test('starts whystack ui when the page does not answer', async ($, on) => {
  const ran: (readonly string[])[] = []
  on('http.fetch', () => ({ deny: 'connection refused' }))
  on('process.run', (_, e) => {
    ran.push(e.argv)
    return DONE
  })

  const { text } = await $.command.run(RUN)

  expect(text?.startsWith('Starting whystack-ui.')).toBe(true)
  expect(ran.length).toBe(1)
  expect(ran[0]?.join(' ')).toContain('ui >/dev/null')
})
