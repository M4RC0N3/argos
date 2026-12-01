import { expect, mock, test } from 'claude-code/testing'

// His prompts to the book of his asks (`argosd ask`), after the hook returns. Data invented.

const HOME = '/Users/inventado'
const ARGOSD = `${HOME}/.argos/bin/argosd`
const PROMPT = 'como está a vitrine inventada?'

function world(on: any, opts: { env?: Record<string, string>; exit?: number } = {}) {
  const clock = mock.clock(on)
  mock.env(on, { HOME, ARGOS_SESSION: 'k-inventada', ...opts.env })
  on('session.id', () => ({ value: 's-inventada' }))
  on('classic.UserPromptSubmit', () => ({}))
  const logs: string[] = []
  on('ui.log', (_: any, e: any) => {
    logs.push(e.text ?? String(e))
    return { value: undefined }
  })
  const runs: { argv: string[]; stdin?: string; timeoutMs?: number }[] = []
  on('process.run', (_: any, e: any) => {
    runs.push({ argv: [...e.argv], stdin: e.init?.stdin ?? e.stdin, timeoutMs: e.init?.timeoutMs ?? e.timeoutMs })
    return { value: { exitCode: opts.exit ?? 0, stdout: '', stderr: '' } }
  })
  const asks = () => runs.filter((x) => x.argv[1] === 'ask')
  return { runs, asks, logs, settle: () => clock.settle() }
}

test('a_prompt_goes_to_argosd_ask_after_the_hook_returns', async ($, on) => {
  const w = world(on)
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: PROMPT } as never)
  // nothing ran while the hook was returning
  expect(w.asks()).toEqual([])
  await w.settle()
  expect(w.asks().map((x) => x.argv)).toEqual([[ARGOSD, 'ask', '--conversation', 's-inventada']])
  expect(w.asks()[0]!.stdin).toBe(PROMPT)
  expect(w.asks()[0]!.timeoutMs).toBe(3000)
})

test('no_ask_outside_an_argos_session', async ($, on) => {
  const w = world(on, { env: { ARGOS_SESSION: '' } })
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: PROMPT } as never)
  await w.settle()
  expect(w.asks()).toEqual([])
})

test('an empty prompt or a subagent sends no ask', async ($, on) => {
  const w = world(on)
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: '  \n' } as never)
  await $.classic.UserPromptSubmit({ session_id: 's-inventada' } as never)
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: PROMPT, agentId: 'a-inventado' } as never)
  await w.settle()
  expect(w.asks()).toEqual([])
})

test('an argosd that does not know ask is one debug line', async ($, on) => {
  const w = world(on, { exit: 2 })
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: PROMPT } as never)
  await w.settle()
  expect(w.asks().length).toBe(1)
  expect(w.logs.filter((l) => l.includes('argosd ask saiu com 2')).length).toBe(1)
})

test('a_queued_prompt_after_a_turn_reaches_argosd_after_it', async ($, on) => {
  // he queued a prompt: Claude Code submits it the moment the turn it waited for ends
  const clock = mock.clock(on)
  mock.env(on, { HOME, ARGOS_SESSION: 'k-inventada' })
  on('session.id', () => ({ value: 's-inventada' }))
  on('turn.complete', () => ({ text: 'Resposta inventada.' }))
  on('classic.UserPromptSubmit', () => ({}))
  on('ui.log', () => ({ value: undefined }))
  const started: string[] = []
  const release: (() => void)[] = []
  const done = { value: { exitCode: 0, stdout: '', stderr: '' } }
  on('process.run', (_: any, e: any) => {
    if (e.argv[1] === 'state') return done
    started.push(e.argv[1])
    return new Promise((resolve) => release.push(() => resolve(done)))
  })
  await $.turn.complete({ answer: 'x', durationMs: 1, isAborted: false, turnId: 't1', reason: 'answer' } as never)
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: PROMPT } as never)
  await clock.settle()
  // the ask waits while the turn's run has not ended
  expect(started).toEqual(['turn'])
  release.shift()!()
  for (let i = 0; i < 20 && started.length < 2; i++) {
    await clock.settle()
    await new Promise((r) => setTimeout(r, 1))
  }
  expect(started).toEqual(['turn', 'ask'])
  release.shift()!()
})

test('a_blocked_prompt_sends_no_ask', async ($, on) => {
  // a hook beneath blocked the prompt (`block`, a command hook's exit 2) or stopped the session: it never entered
  const runs: string[] = []
  const clock = mock.clock(on)
  mock.env(on, { HOME, ARGOS_SESSION: 'k-inventada' })
  on('session.id', () => ({ value: 's-inventada' }))
  on('ui.log', () => ({ value: undefined }))
  let beneath: Record<string, unknown> = { block: 'barrado por um gancho inventado' }
  on('classic.UserPromptSubmit', () => beneath)
  on('process.run', (_: any, e: any) => {
    runs.push(e.argv[1])
    return { value: { exitCode: 0, stdout: '', stderr: '', isStdoutTruncated: false, isStderrTruncated: false } }
  })
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: PROMPT } as never)
  beneath = { preventContinuation: true, stopReason: 'parado' }
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: PROMPT } as never)
  await clock.settle()
  expect(runs.filter((r) => r === 'ask')).toEqual([])
  // the same prompt, not blocked, goes
  beneath = {}
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: PROMPT } as never)
  await clock.settle()
  expect(runs.filter((r) => r === 'ask')).toEqual(['ask'])
})
