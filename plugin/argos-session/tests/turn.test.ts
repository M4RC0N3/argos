import { expect, mock, test } from 'claude-code/testing'

// The plugin's runs of argosd: the finished turn (`argosd turn`) and the session's record (`argosd state`). Data invented.

const HOME = '/Users/inventado'
const ARGOSD = `${HOME}/.argos/bin/argosd`
const ANSWER = '> **Para você:** Rodar o roteiro inventado.'

const turnEnd = (extra: Record<string, unknown> = {}) =>
  ({ answer: ANSWER, durationMs: 10, isAborted: false, turnId: 't1', reason: 'answer', ...extra }) as never

type Step = { answer: string; tools?: number }

function world(
  on: any,
  opts: { env?: Record<string, string>; exit?: number; answer?: string; stdout?: string; steps?: Step[]; fails?: number } = {},
) {
  const clock = mock.clock(on)
  mock.env(on, { HOME, ARGOS_SESSION: 'k-inventada', ...opts.env })
  on('session.id', () => ({ value: 's-inventada' }))
  // the engine beneath the end of the turn; the first `fails` of them throw
  let fails = opts.fails ?? 0
  on('turn.complete', () => {
    if (fails > 0) {
      fails -= 1
      throw new Error('falha inventada')
    }
    return { text: opts.answer ?? ANSWER }
  })
  // the model beneath each step of the turn: its text and how many tools it asked for
  on('turn.step', async function* (_: any, e: any) {
    const s = opts.steps?.[e.index] ?? { answer: '' }
    const toolUses = Array.from({ length: s.tools ?? 0 }, (_, i) => ({ id: `u${i}`, name: 'Bash', input: {} }))
    return { turnId: e.turnId, index: e.index, answer: s.answer, toolUses, stopReason: toolUses.length ? 'tool_use' : 'end_turn', usage: null }
  })
  // the engine beneath the classic events: nothing blocks
  for (const event of ['UserPromptSubmit', 'PostToolUse', 'SubagentStop', 'PermissionRequest', 'Stop', 'StopFailure', 'SessionStart', 'SessionEnd', 'PreToolUse']) {
    on(`classic.${event}`, () => ({}))
  }
  const logs: string[] = []
  on('ui.log', (_: any, e: any) => {
    logs.push(e.text ?? String(e))
    return { value: undefined }
  })
  const runs: { argv: string[]; stdin?: string; timeoutMs?: number }[] = []
  on('process.run', (_: any, e: any) => {
    runs.push({ argv: [...e.argv], stdin: e.init?.stdin ?? e.stdin, timeoutMs: e.init?.timeoutMs ?? e.timeoutMs })
    const said = e.argv[1] === 'turn' ? (opts.stdout ?? '') : ''
    return { value: { exitCode: opts.exit ?? 0, stdout: said, stderr: '' } }
  })
  return { runs, logs, settle: () => clock.settle() }
}

test('a main answer goes to argosd turn, on stdin, and the turn is unchanged', async ($, on) => {
  const w = world(on)
  const r = await $.turn.complete(turnEnd())
  expect(r.text).toBe(ANSWER)
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
  expect(w.runs[0].stdin).toBe(ANSWER)
  expect(w.runs[0].timeoutMs).toBe(3000)
})

test('with the duck-os as the source, the turn still goes, saying so', { options: { pendencias: 'duck-os' } }, async ($, on) => {
  // his requests live in the duck-os: argosd keeps the answer and no request (25/11, the inflated list)
  const w = world(on)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada', '--pendencias', 'duck-os']])
  expect(w.runs[0].stdin).toBe(ANSWER)
})

test('a subagent, an aborted turn or an error sends nothing', async ($, on) => {
  const w = world(on)
  await $.turn.complete(turnEnd({ agentId: 'a-inventado' }))
  await $.turn.complete(turnEnd({ reason: 'aborted', isAborted: true }))
  await $.turn.complete(turnEnd({ reason: 'error' }))
  await w.settle()
  expect(w.runs).toEqual([])
})

/** One model request of the turn, read to its end, as the engine runs it. */
async function step($: any, index: number, extra: Record<string, unknown> = {}) {
  const s = $.turn.step({ turnId: 't1', index, model: 'modelo-inventado', messageCount: 1, ...extra })
  for (;;) {
    const got = await s.next()
    if (got.done) return got.value
  }
}

const BEFORE = 'Vou olhar antes.\n\n> **Para você:** Trocar a chave da horta inventada.'

test('a message written before a tool goes as a part of the turn, before the final answer', async ($, on) => {
  // the duck-os keeps each message of the turn; the final answer alone never had this request
  const w = world(on, { steps: [{ answer: BEFORE, tools: 1 }, { answer: '', tools: 1 }, { answer: ANSWER }] })
  const first = await step($, 0)
  expect(first.answer).toBe(BEFORE)
  await step($, 1)
  await step($, 2)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([
    [ARGOSD, 'turn', '--conversation', 's-inventada', '--part'],
    [ARGOSD, 'turn', '--conversation', 's-inventada'],
  ])
  expect(w.runs.map((x) => x.stdin)).toEqual([BEFORE, ANSWER])
})

test('with the duck-os as the source, a part says so too', { options: { pendencias: 'duck-os' } }, async ($, on) => {
  const w = world(on, { steps: [{ answer: BEFORE, tools: 1 }, { answer: ANSWER }] })
  await step($, 0)
  await step($, 1)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs[0].argv).toEqual([ARGOSD, 'turn', '--conversation', 's-inventada', '--pendencias', 'duck-os', '--part'])
})

test("a subagent's step is no part", async ($, on) => {
  const w = world(on, { steps: [{ answer: BEFORE, tools: 1 }] })
  await step($, 0, { agentId: 'a-inventado' })
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
})

test('an interrupted turn sends no part, and the next turn carries none of it', async ($, on) => {
  const w = world(on, { steps: [{ answer: BEFORE, tools: 1 }] })
  await step($, 0)
  await $.turn.complete(turnEnd({ reason: 'aborted', isAborted: true }))
  await w.settle()
  expect(w.runs).toEqual([])
  await $.turn.complete(turnEnd({ turnId: 't2' }))
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
})

test('the same turn id after an interrupted turn sends none of its parts', async ($, on) => {
  const w = world(on, { steps: [{ answer: BEFORE, tools: 1 }] })
  await step($, 0)
  await $.turn.complete(turnEnd({ reason: 'aborted', isAborted: true }))
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
})

const AFTER = 'Agora o segundo.\n\n> **Para você:** Renovar o certificado inventado.'

test('two parts go in the order of their steps, both before the final answer', async ($, on) => {
  const w = world(on, { steps: [{ answer: BEFORE, tools: 1 }, { answer: AFTER, tools: 2 }, { answer: ANSWER }] })
  await step($, 0)
  await step($, 1)
  await step($, 2)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.stdin)).toEqual([BEFORE, AFTER, ANSWER])
  expect(w.runs.map((x) => x.argv.at(-1))).toEqual(['--part', '--part', 's-inventada'])
})

test('a turn whose end throws beneath leaves none of its parts for the same id', async ($, on) => {
  const w = world(on, { steps: [{ answer: BEFORE, tools: 1 }], fails: 1 })
  await step($, 0)
  let threw = false
  try {
    await $.turn.complete(turnEnd())
  } catch {
    threw = true
  }
  expect(threw).toBe(true)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
})

const SENT_BACK = 'Pronto.\n\n> **Para você:** Rodar o roteiro inventado de novo.'

test('a message the Stop sent back goes as a part, and the final once', async ($, on) => {
  // a Stop hook blocked the first message, with no tool, and the turn went on to the final
  const w = world(on, { steps: [{ answer: SENT_BACK }, { answer: ANSWER }] })
  await step($, 0)
  await step($, 1)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([
    [ARGOSD, 'turn', '--conversation', 's-inventada', '--part'],
    [ARGOSD, 'turn', '--conversation', 's-inventada'],
  ])
  expect(w.runs.map((x) => x.stdin)).toEqual([SENT_BACK, ANSWER])
})

test('a message before a tool is a part even when the final step is not heard', async ($, on) => {
  const w = world(on, { steps: [{ answer: BEFORE, tools: 1 }] })
  await step($, 0)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.stdin)).toEqual([BEFORE, ANSWER])
})

test('the final told apart from the last step by spaces alone is still the final', async ($, on) => {
  const w = world(on, { steps: [{ answer: `${ANSWER}\n` }] })
  await step($, 0)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
})

test('a turn of one step sends the final alone', async ($, on) => {
  const w = world(on, { steps: [{ answer: ANSWER }] })
  await step($, 0)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
})

test('the last step is the final by the engine answer, even when a hook beneath rewrites the text', async ($, on) => {
  const w = world(on, { steps: [{ answer: ANSWER }], answer: 'Reescrita inventada.' })
  await step($, 0)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
  expect(w.runs[0].stdin).toBe('Reescrita inventada.')
})

test('a message sent back and written again word for word goes as a part too', async ($, on) => {
  // the same text has the same ids in argosd: the request stays one
  const w = world(on, { steps: [{ answer: ANSWER }, { answer: ANSWER }] })
  await step($, 0)
  await step($, 1)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv.at(-1))).toEqual(['--part', 's-inventada'])
})

test('a part goes as the step wrote it, the spaces at its ends included', async ($, on) => {
  const written = `\n${BEFORE}\n\n`
  const w = world(on, { steps: [{ answer: written, tools: 1 }, { answer: ANSWER }] })
  await step($, 0)
  await step($, 1)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.stdin)).toEqual([written, ANSWER])
})

test('a final with spaces at its ends is still told from the last step', async ($, on) => {
  const w = world(on, { steps: [{ answer: ANSWER }] })
  await step($, 0)
  await $.turn.complete(turnEnd({ answer: `\n${ANSWER}\n\n` }))
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
})

test('a last part inside the final, but not the final, goes as a part', async ($, on) => {
  const final = `Parte inventada.\n\n${ANSWER}`
  const w = world(on, { steps: [{ answer: 'Parte inventada.' }], answer: final })
  await step($, 0)
  await $.turn.complete(turnEnd({ answer: final }))
  await w.settle()
  expect(w.runs.map((x) => x.stdin)).toEqual(['Parte inventada.', final])
})

test('a last part told from the final by its inner spaces goes as a part', async ($, on) => {
  // only the spaces at the ends are left out of the comparison
  const final = 'Feito. Agora o resto inventado.'
  const w = world(on, { steps: [{ answer: 'Feito.  Agora o resto inventado.' }], answer: final })
  await step($, 0)
  await $.turn.complete(turnEnd({ answer: final }))
  await w.settle()
  expect(w.runs.map((x) => x.argv.at(-1))).toEqual(['--part', 's-inventada'])
})

test('a step of spaces alone before a tool is no part', async ($, on) => {
  const w = world(on, { steps: [{ answer: '\n\n', tools: 1 }, { answer: ANSWER }] })
  await step($, 0)
  await step($, 1)
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.map((x) => x.argv)).toEqual([[ARGOSD, 'turn', '--conversation', 's-inventada']])
})

test('outside Argos no turn is sent', async ($, on) => {
  const w = world(on, { env: { ARGOS_SESSION: '' } })
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs).toEqual([])
})

test('an argosd that refuses is one debug line and nothing else', async ($, on) => {
  const w = world(on, { exit: 2 })
  await $.turn.complete(turnEnd())
  await w.settle()
  expect(w.runs.length).toBe(1)
  expect(w.logs.some((l) => l.includes('argosd turn saiu com 2'))).toBe(true)
})

test('a hook event goes to argosd state with its whole input', async ($, on) => {
  const w = world(on)
  await $.classic.Stop({ session_id: 's-inventada', stop_hook_active: false } as never)
  await w.settle()
  const run = w.runs.find((x) => x.argv[1] === 'state')!
  expect(run.argv).toEqual([ARGOSD, 'state', 'finished'])
  const sent = JSON.parse(run.stdin!)
  expect(sent.hook_event_name).toBe('Stop')
  expect(sent.session_id).toBe('s-inventada')
})

test('his prompt is working and the end of the session is ended', async ($, on) => {
  const w = world(on)
  await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: 'oi' } as never)
  await $.classic.SessionEnd({ session_id: 's-inventada', reason: 'other' } as never)
  await w.settle()
  // his prompt also goes to argosd ask (ask.test.ts); here only the record runs
  expect(w.runs.filter((x) => x.argv[1] === 'state').map((x) => x.argv.slice(1))).toEqual([
    ['state', 'working'],
    ['state', 'ended'],
  ])
})

test('the record runs go one at a time, in the order the events came', async ($, on) => {
  const clock = mock.clock(on)
  mock.env(on, { HOME, ARGOS_SESSION: 'k-inventada' })
  on('session.id', () => ({ value: 's-inventada' }))
  on('ui.log', () => ({ value: undefined }))
  for (const event of ['PermissionRequest', 'PostToolUse']) on(`classic.${event}`, () => ({}))
  const started: string[] = []
  const release: (() => void)[] = []
  on('process.run', (_: any, e: any) => {
    started.push(e.argv[2])
    return new Promise((resolve) => release.push(() => resolve({ value: { exitCode: 0, stdout: '', stderr: '' } })))
  })
  await $.classic.PermissionRequest({ session_id: 's-inventada', tool_name: 'Bash' } as never)
  await $.classic.PostToolUse({ session_id: 's-inventada', tool_name: 'Bash' } as never)
  await clock.settle()
  expect(started).toEqual(['permission'])
  release.shift()!()
  for (let i = 0; i < 20 && started.length < 2; i++) {
    await clock.settle()
    await new Promise((r) => setTimeout(r, 1))
  }
  expect(started).toEqual(['permission', 'working'])
  release.shift()!()
})

// The front owner notice (plan 2026-11-21-dono-de-frente): what argosd turn printed goes to the next turn, once.
const NOTICE = 'Aviso do Argos: a frente "inventada" já é da sessão outra-inventada, desde 21/11 19:50.'

test('what argosd turn printed is handed to the next prompt, once', async ($, on) => {
  const w = world(on, { stdout: `${NOTICE}\n` })
  await $.turn.complete(turnEnd())
  await w.settle()
  const first = await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: 'segue' } as never)
  expect(first.additionalContext).toEqual([NOTICE])
  const second = await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: 'segue' } as never)
  expect(second.additionalContext ?? []).toEqual([])
})

test('a session still working hears it after its next tool, and only there', async ($, on) => {
  const w = world(on, { stdout: NOTICE })
  await $.turn.complete(turnEnd())
  await w.settle()
  const tool = await $.classic.PostToolUse({ session_id: 's-inventada', tool_name: 'Bash' } as never)
  expect(tool.additionalContext).toEqual([NOTICE])
  const prompt = await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: 'segue' } as never)
  expect(prompt.additionalContext ?? []).toEqual([])
})

test('a turn that printed nothing hands nothing', async ($, on) => {
  const w = world(on)
  await $.turn.complete(turnEnd())
  await w.settle()
  const r = await $.classic.UserPromptSubmit({ session_id: 's-inventada', prompt: 'segue' } as never)
  expect(r.additionalContext ?? []).toEqual([])
})
