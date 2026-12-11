import { band, news, pane } from './lines.js'

const PANE = 'archagent'
const TONES = {
  plain: {},
  bold: { bold: true },
  dim: { dimColor: true },
  good: { color: 'success' },
  warn: { color: 'warning' },
  bad: { color: 'error' },
}

// The last state, and the number of the child that may set it. A child runs while `live` is its number.
let state = null
let live = 0
let runs = 0
let child = null

const draw = (Text, parts, props) =>
  Text({ ...props, children: parts.map((p) => Text({ ...TONES[p.tone], children: [p.text] })) })

function show($, next) {
  const text = state && next && news(state, next)
  state = next
  $.ui.invalidate('ui.render')
  if (text) $.ui.toast(text, { timeoutMs: 8000 })
}

// archagent pushes the whole state after each change, so nothing here polls. The child ends with the session.
async function follow($) {
  const run = ++runs
  live = run
  if (child) void child.return()
  state = null
  try {
    const id = await $.session.id()
    if (live !== run) return
    const argv = ['archagent', '--json', 'session', 'watch']
    child = $.process.spawn({ argv, env: { CLAUDE_CODE_SESSION_ID: id } })
    let rest = ''
    for await (const { stream, text } of child) {
      if (live !== run) return
      if (stream !== 'stdout') continue
      const lines = (rest + text).split('\n')
      rest = lines.pop()
      for (const line of lines) show($, JSON.parse(line))
    }
  } catch {
    // archagent is not installed or sent no JSON: show nothing.
  } finally {
    if (live === run) {
      live = 0
      child = null
      show($, null)
    }
  }
}

// After the daemon stopped, the next prompt or turn end looks again. A `-p` run draws nowhere and needs no child.
async function resume($) {
  const drawn = live ? [] : await $.session.surfaces().catch(() => [])
  if (drawn.length && !live) void follow($)
}

export function register(on) {
  on('session.start', async ($, e, next) => {
    const started = await next(e)
    await $.command.register({ name: 'archagent', description: 'Show the architecture state of this session', immediate: true })
    if (e.isInteractive) void follow($)
    return started
  })

  on('classic.SessionStart', async ($, e, next) => {
    const answer = await next(e)
    if (live && ['clear', 'resume', 'fork'].includes(e.source)) void follow($)
    return answer
  })

  on('prompt.submit', ($, e, next) => {
    void resume($)
    return next(e)
  })

  on('turn.complete', ($, e, next) => {
    if (!e.agentId) void resume($)
    return next(e)
  })

  on('command.run', { command: 'archagent' }, async ($) => {
    await $.ui.open({ id: PANE, title: 'archagent', focus: true, closeOnEscape: true })
    return {}
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    const others = await next(e)
    const parts = band(state)
    if (!parts) return others
    const { Box, Text } = $.ui.resolve(e)
    return Box({ flexDirection: 'column', children: [others, draw(Text, parts, { wrap: 'truncate-end' })].filter(Boolean) })
  })

  on('ui.render', { component: 'Pane' }, async ($, e, next) => {
    if (e.requestId !== PANE) return next(e)
    const { Box, Text } = $.ui.resolve(e)
    const section = ({ title, rows }) =>
      Box({
        flexDirection: 'column',
        marginBottom: 1,
        children: [
          Text({ bold: true, children: [title] }),
          Box({ flexDirection: 'column', paddingLeft: 2, children: rows.map((r) => draw(Text, r, { wrap: 'wrap' })) }),
        ],
      })
    return Box({ flexDirection: 'column', children: pane(state).map(section) })
  })
}
