// argos-session: what Argos needs from a Claude Code session, without Janus or duck-os (spec
// 2026-11-17-argos-app-com-plugins §4.1). Three things here, all through `argosd`, the program Argos installs:
// - each main-loop answer goes to `argosd turn`, whose requests enter the Pendências do Argos with the window closed
//   (with the duck-os as this account's source, `--pendencias duck-os`: the answer still goes, and no request enters);
// - each classic hook event goes to `argosd state`, the session's record in ~/.argos/state/ (Janus's rules, in Rust);
// - the vocabulary of the pieces Argos draws is the session's last prompt section.
// Each prompt he types also goes to `argosd ask`, the book of his asks (livro de pedidos).
// The fourth, the argos_* tools, is the manifest's `mcpServers`. The turn never waits for any of it: every run goes in a
// timer after the hook returns, with a ceiling, and a failure is one debug line.

import type { Register } from 'claude-code'
import { BOARD, CENTRAL_VOCABULARY, VOCABULARY } from './vocabulary'

/** The longest a run of argosd may take before the plugin lets it go. */
export const RUN_MS = 3000

/** Each classic hook event, and what it says happened, as Janus's hooks name it (emit/hooks/claude-code.json). */
export const CALLS: Record<string, string> = {
  UserPromptSubmit: 'working',
  PostToolUse: 'working',
  SubagentStop: 'working',
  PermissionRequest: 'permission',
  Stop: 'finished',
  StopFailure: 'finished',
  SessionStart: 'finished',
  SessionEnd: 'ended',
}

/** The tool Claude Code asks him a question with: its call is a wait on him (Janus's `PreToolUse` matcher). */
export const QUESTION_TOOL = 'AskUserQuestion'

/** The tool one session messages another with. To a sleeping session of Argos it would find no one: argosd keeps the
 * message instead and types it when the session wakes (his "sim, monta uma fila", 25/11, ~16:30). */
export const MESSAGE_TOOL = 'SendMessage'

/** A name on the rail (`^[a-z0-9-]{1,40}$`): a recipient of another shape (`main`, an agent id) is no session. */
const RAIL_NAME = /^[a-z0-9-]{1,40}$/

const debug = ($: any, text: string) => $.ui.log(`argos-session: ${text}`, { to: 'debug' })

/** argosd: where the Argos that started this session says (`ARGOS_BIN`, on Windows, beside the window), else
 * `~/.argos/bin/argosd`, where the Mac's `make install-daemon` puts it. */
async function argosd($: any): Promise<string | null> {
  const bin = await $.env.get('ARGOS_BIN')
  if (bin) return bin
  const home = await $.env.get('HOME')
  return home ? `${home}/.argos/bin/argosd` : null
}

/** Runs argosd with `stdin`; what it printed when it went well, else nothing. */
async function run($: any, args: string[], stdin: string): Promise<string> {
  try {
    const bin = await argosd($)
    if (!bin) return ''
    const out = await $.process.run([bin, ...args], { stdin, timeoutMs: RUN_MS })
    if (out?.exitCode !== 0) {
      debug($, `argosd ${args[0]} saiu com ${out?.exitCode}`)
      return ''
    }
    return out?.stdout ?? ''
  } catch (err: any) {
    debug($, `argosd ${args[0]} não rodou (${err?.name ?? 'Error'})`)
    return ''
  }
}

// What `argosd turn` printed (plan 2026-11-21-dono-de-frente): another session owns the front this one declared. It
// goes to the next prompt or tool result, once. A reload forgets it, and the next turn of the same front says nothing
// more, since argosd tells a session once.
/** The message handed to `argosd send`, for the sleeping session `to`; what the stopped call answers the model when
 * argosd kept it, else nothing (the session is awake, not on the rail, of another profile, or argosd did not run), and
 * the SendMessage goes on as it would. */
async function kept($: any, to: string, by: string, message: string): Promise<string | null> {
  try {
    const bin = await argosd($)
    if (!bin) return null
    const out = await $.process.run([bin, 'send', to, '--by', by], { stdin: message, timeoutMs: RUN_MS })
    if (out?.exitCode !== 0) return null
    const said = (out?.stdout ?? '').trim()
    return said || null
  } catch (err: any) {
    debug($, `argosd send não rodou (${err?.name ?? 'Error'})`)
    return null
  }
}

let notice: string | null = null

/** The notice waiting, handed once, on top of what the hooks beneath gave. */
function handed(r: any) {
  if (!notice) return r
  const text = notice
  notice = null
  return { ...r, additionalContext: [...(r?.additionalContext ?? []), text] }
}

// The turn and ask runs of this process, one after the other in the order the events came: a prompt he queued is
// submitted right after the turn it waited for ends, and its ask must reach argosd after that turn, or the turn's
// answer would go to it. A reload starts the line over.
let talks: Promise<void> = Promise.resolve()

/** Queues a turn or ask run after the hook has returned. */
function talked($: any, work: () => Promise<void>) {
  $.clock.after(0, () => {
    talks = talks.then(work).catch(() => {})
  })
}

/** The turn's run, after the hook has returned and never holding the session; its output is the next turn's
 * notice. */
function turnLater($: any, conversation: string, text: string, elsewhere: boolean, part = false) {
  const args = [
    'turn',
    '--conversation',
    conversation,
    ...(elsewhere ? ['--pendencias', 'duck-os'] : []),
    ...(part ? ['--part'] : []),
  ]
  talked($, async () => {
    const said = (await run($, args, text)).trim()
    if (said) notice = said
  })
}

// The messages of the main loop the session wrote before a tool, by turn, in order: the finished answer is only the
// last, and the duck-os keeps each one. They go when the turn finishes, before its answer; a turn that does not finish
// in an answer sends none. A reload starts over.
const parts = new Map<string, string[]>()

/** His message, to `argosd ask` (the book of his asks), after the hook has returned and never holding the turn, on
 * the same line as the turns (`talked`). An older argosd that does not know `ask` is one debug line. */
function askLater($: any, conversation: string, prompt: string) {
  talked($, async () => {
    await run($, ['ask', '--conversation', conversation], prompt)
  })
}

// The record runs of this process, one after the other in the order the events came: a `working` must never land after
// a `permission` that came before it, and two runs never write the record at once. A reload starts the line over.
let records: Promise<void> = Promise.resolve()

/** Queues a record run after the hook has returned. */
function recorded($: any, call: string, stdin: string) {
  $.clock.after(0, () => {
    records = records.then(async () => {
      await run($, ['state', call], stdin)
    })
  })
}

export const register: Register = (on, options) => {
  // Where his Pendências live in this account (`userConfig.pendencias`): with the duck-os, the leitura mod teaches the
  // vocabulary with its own check line, and this plugin teaches nothing, so no session learns it twice (part C).
  const teaches = (options as any)?.pendencias !== 'duck-os'

  // Each model request of the main loop that said something, with a tool or not (a message a Stop hook sent back has
  // none): that text is a part of the turn, and the last one is the final answer itself.
  on('turn.step', async function* ($, e, next) {
    const r = yield* next(e)
    if (e.agentId === undefined && r?.answer?.trim()) {
      const kept = parts.get(e.turnId) ?? []
      kept.push(r.answer)
      parts.set(e.turnId, kept)
    }
    return r
  })

  // The finished answer of the main loop, to argosd turn (part A): only in a session of Argos, which names its row.
  // The parts of the turn go first, in order, on the same line (`talked`).
  // The parts leave the map before the engine runs: a turn whose end throws beneath leaves none behind.
  on('turn.complete', async ($, e, next) => {
    const main = (e as any).agentId === undefined
    const before = main ? (parts.get(e.turnId) ?? []) : []
    if (main) parts.delete(e.turnId)
    // the last step is the final, by the engine's answer, which a hook beneath may rewrite in its result
    if (before.length && before[before.length - 1].trim() === (e.answer ?? '').trim()) before.pop()
    const r = await next(e)
    if (!main || e.reason !== 'answer' || !r?.text) return r
    const key = await $.env.get('ARGOS_SESSION')
    if (!key) return r
    const conversation = await $.session.id()
    for (const text of before) turnLater($, conversation, text, !teaches, true)
    turnLater($, conversation, r.text, !teaches)
    return r
  })

  // The session's record: each event as Janus's emitter hears it, its whole stdin input, with the word its hook line
  // names (`CALLS`). One literal hook per event: the engine reads each at the call site.
  on('classic.UserPromptSubmit', async ($, e, next) => {
    const r = await next(e)
    recorded($, CALLS.UserPromptSubmit, JSON.stringify(e))
    // What he typed, to the book of his asks: only in a session of Argos, never a subagent's, never an empty prompt,
    // and never one a hook beneath blocked (`block`) or that stopped the session (`preventContinuation`): it never
    // entered (ClassicResult in the mods API).
    const prompt = (e as any).prompt
    const subagent = (e as any).agentId !== undefined || (e as any).agent_id !== undefined
    const blocked = r?.block !== undefined || r?.preventContinuation === true
    if (typeof prompt === 'string' && prompt.trim() && !subagent && !blocked && (await $.env.get('ARGOS_SESSION'))) {
      askLater($, await $.session.id(), prompt)
    }
    return handed(r)
  }).catch(($, e, next) => next(e))
  on('classic.PostToolUse', async ($, e, next) => {
    const r = await next(e)
    recorded($, CALLS.PostToolUse, JSON.stringify(e))
    return handed(r)
  }).catch(($, e, next) => next(e))
  on('classic.SubagentStop', async ($, e, next) => {
    const r = await next(e)
    recorded($, CALLS.SubagentStop, JSON.stringify(e))
    return r
  }).catch(($, e, next) => next(e))
  on('classic.PermissionRequest', async ($, e, next) => {
    const r = await next(e)
    recorded($, CALLS.PermissionRequest, JSON.stringify(e))
    return r
  }).catch(($, e, next) => next(e))
  on('classic.Stop', async ($, e, next) => {
    const r = await next(e)
    recorded($, CALLS.Stop, JSON.stringify(e))
    return r
  }).catch(($, e, next) => next(e))
  on('classic.StopFailure', async ($, e, next) => {
    const r = await next(e)
    recorded($, CALLS.StopFailure, JSON.stringify(e))
    return r
  }).catch(($, e, next) => next(e))
  on('classic.SessionStart', async ($, e, next) => {
    const r = await next(e)
    recorded($, CALLS.SessionStart, JSON.stringify(e))
    return r
  }).catch(($, e, next) => next(e))
  on('classic.SessionEnd', async ($, e, next) => {
    const r = await next(e)
    recorded($, CALLS.SessionEnd, JSON.stringify(e))
    return r
  }).catch(($, e, next) => next(e))
  // A question to him is a tool call; the record says so, as Janus's `PreToolUse` hook for that tool does.
  on('classic.PreToolUse', async ($, e, next) => {
    const r = await next(e)
    if ((e as any).tool === QUESTION_TOOL) {
      const payload = {
        session_id: await $.session.id(),
        hook_event_name: 'PreToolUse',
        tool_name: QUESTION_TOOL,
        agent_id: (e as any).agentId,
      }
      recorded($, 'question', JSON.stringify(payload))
    }
    return r
  }).catch(($, e, next) => next(e))

  // A SendMessage to a sleeping session of this profile: argosd keeps the message, in the order it came, and types it
  // once the session wakes; the call stops with the words the model reads, so nothing is lost or sent twice. Only from
  // a session of Argos, which names its row; to any other recipient the call goes on untouched, and a failure here
  // lets it go on too (the plain "not listed" of Claude Code says it did not arrive).
  on('tool.call', { tool: MESSAGE_TOOL }, async ($, e, next) => {
    const key = await $.env.get('ARGOS_SESSION')
    const to = typeof (e as any).to === 'string' ? (e as any).to.replace(/ \[[^\]]*\]$/, '').trim() : ''
    const message = typeof (e as any).message === 'string' ? (e as any).message : ''
    if (!key || to === 'main' || !RAIL_NAME.test(to) || !message.trim()) return next(e)
    const said = await kept($, to, key, message)
    return said ? { deny: said } : next(e)
  }).catch(($, e, next) => next(e))

  // The pieces, last, on the session's side: rendered for each thread, so it outlives /compact and /clear.
  on('prompt.compose', async ($, e, next) => {
    const r = await next(e)
    if (e.traits?.some((t: string) => t === 'bare' || t === 'teammate')) return r
    // A standalone Argos keeps its maker's way of writing out of the sessions (`ARGOS_VOCABULARY=off`): the
    // pieces and the board both, which names his own sources (the midia MCP, make gastos).
    if ((await $.env.get('ARGOS_VOCABULARY')) === 'off') return r
    const central = (await $.env.get('CLAUDE_CENTRAL')) === '1'
    // The board is the Argos's own: a chief and the central learn it whatever the account's Pendências are.
    const board = central || !!(await $.env.get('ARGOS_CHIEF'))
    const sections = [...r.sections]
    if (teaches) sections.push({ id: 'argos:vocabulary', text: central ? CENTRAL_VOCABULARY : VOCABULARY, scope: 'session' })
    if (board) sections.push({ id: 'argos:board', text: BOARD, scope: 'session' })
    return sections.length === r.sections.length ? r : { ...r, sections }
  }).catch(($, e, next) => next(e))
}
