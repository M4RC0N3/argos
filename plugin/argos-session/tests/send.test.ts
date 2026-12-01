import { expect, mock, test } from 'claude-code/testing'

// A SendMessage to a sleeping session goes to argosd, which keeps the message (his "sim, monta uma fila", 25/11).
// Data invented.

const HOME = '/Users/inventado'
const ARGOSD = `${HOME}/.argos/bin/argosd`
const KEPT = 'A sessão dorme estava dormindo no Argos. O Argos guardou o recado e o entrega quando ela acordar (na fila agora). Não mande de novo.'

function world(on: any, opts: { env?: Record<string, string>; exit?: number; stdout?: string } = {}) {
  mock.env(on, { HOME, ARGOS_SESSION: 'k-inventada', ...opts.env })
  const sent: string[] = []
  // the engine beneath: the SendMessage itself
  on('tool.call', (_: any, e: any) => {
    sent.push(e.to)
    return { result: 'delivered' }
  })
  on('classic.PreToolUse', () => ({}))
  on('ui.log', () => ({ value: undefined }))
  const runs: { argv: string[]; stdin?: string }[] = []
  on('process.run', (_: any, e: any) => {
    runs.push({ argv: [...e.argv], stdin: e.init?.stdin ?? e.stdin })
    return { value: { exitCode: opts.exit ?? 0, stdout: opts.stdout ?? `${KEPT}\n`, stderr: '' } }
  })
  return { runs, sent }
}

test('a message for a sleeping session is kept by argosd and the call stops with where it went', async ($, on) => {
  const w = world(on)
  const r: any = await $.tool.call({ tool: 'SendMessage', to: 'dorme', message: 'linha um\nlinha dois' } as any)
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'send', 'dorme', '--by', 'k-inventada']])
  expect(w.runs[0].stdin).toBe('linha um\nlinha dois')
  // A test's own call reads the refusal as `{ deny }`; the model reads it as the errored result.
  expect(r.deny).toBe(KEPT)
  expect(w.sent).toEqual([])
})

test('a listing ref after the name is not part of it', async ($, on) => {
  const w = world(on)
  await $.tool.call({ tool: 'SendMessage', to: 'dorme [3fa9c1]', message: 'oi' } as any)
  expect(w.runs[0].argv[2]).toBe('dorme')
})

test('a session awake, or anything argosd refuses, gets its SendMessage as before', async ($, on) => {
  const w = world(on, { exit: 1, stdout: '' })
  const r: any = await $.tool.call({ tool: 'SendMessage', to: 'acordada', message: 'oi' } as any)
  expect(r.deny).toBeUndefined()
  expect(w.sent).toEqual(['acordada'])
})

test('outside Argos, to main, or with no message, argosd is not asked', async ($, on) => {
  const outside = world(on, { env: { ARGOS_SESSION: '' } })
  await $.tool.call({ tool: 'SendMessage', to: 'dorme', message: 'oi' } as any)
  await $.tool.call({ tool: 'SendMessage', to: 'main', message: 'oi' } as any)
  expect(outside.runs).toEqual([])
  expect(outside.sent).toEqual(['dorme', 'main'])
})

test('a subscription with no message goes on untouched', async ($, on) => {
  const w = world(on)
  await $.tool.call({ tool: 'SendMessage', to: 'dorme', notify_when_idle: true } as any)
  expect(w.runs).toEqual([])
  expect(w.sent).toEqual(['dorme'])
})
