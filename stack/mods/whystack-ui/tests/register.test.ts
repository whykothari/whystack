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

  expect(text).toBe('Opened whystack-ui at http://localhost:4747/')
  expect(ran.length).toBe(1)
  expect(ran[0]?.at(-1)).toBe('http://localhost:4747/')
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
