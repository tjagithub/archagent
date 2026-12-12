import { card, news, pane, title } from './lines.js'

const PANE = 'archagent'
const MIN_COLUMNS = 70 // narrower than this the card would cover too much: draw nothing
const CARD_WIDTH = 34 // inside the border, at least; a longer row widens the card up to MAX_CARD_WIDTH
const MAX_CARD_WIDTH = 64
const HIDDEN_RIGHT_PAD = 5 // clear of Claude Code's own panel toggle at the band's top right
const HIDE = '▾ hide'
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
let hidden = false

const draw = (Text, parts, props) =>
  Text({ ...props, children: parts.map((p) => Text({ ...TONES[p.tone], children: [p.text] })) })

function toggle($) {
  hidden = !hidden
  $.ui.invalidate('ui.render')
}

const width = (parts) => parts.reduce((n, p) => n + p.text.length, 0)

// A rounded card at the right edge, sized to its longest row.
function drawCard({ Box, Text, Button }, { status, rows }, columns, onHide) {
  const version = state?.version ? ' v' + state.version : ''
  const head = 'archagent'.length + version.length + 2 + status.text.length + 1 + HIDE.length
  const inner = Math.min(Math.max(CARD_WIDTH, head, ...rows.map(width)), MAX_CARD_WIDTH, columns - 8)
  const header = Box({
    key: 'head',
    flexDirection: 'row',
    children: [
      Text({ bold: true, color: 'claude', children: ['archagent'] }),
      Text({ dimColor: true, children: [version] }),
      Box({ flexGrow: 1 }),
      draw(Text, [status, { text: ' ', tone: 'plain' }], {}),
      Button({ key: 'hide', label: HIDE, plain: true, dimColor: true, hover: { color: 'claude' }, onPress: onHide }),
    ],
  })
  const body = rows.map((r) => draw(Text, r, { wrap: 'truncate-end' }))
  const inside = Box({ width: inner + 4, flexDirection: 'column', borderStyle: 'round', borderColor: 'claude', paddingX: 1, children: [header, ...body] })
  return Box({ justifyContent: 'flex-end', paddingRight: 1, children: [inside] })
}

function drawHidden({ Box, Button }, { status }, onShow) {
  const bad = status.tone === 'bad' || status.tone === 'warn'
  const label = '▴ archagent' + (bad ? ' ' + status.text : '')
  const button = Button({ key: 'show', label, plain: true, dimColor: !bad, hover: { color: 'claude' }, onPress: onShow })
  return Box({ key: 'shown', justifyContent: 'flex-end', paddingRight: HIDDEN_RIGHT_PAD, children: [button] })
}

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
    const argv = [$.plugin.root + '/bin/archagent', '--json', 'session', 'watch']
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

  // A hidden card comes back first; the pane is for when the card already shows.
  on('command.run', { command: 'archagent' }, async ($) => {
    if (hidden && card(state)) {
      toggle($)
      return {}
    }
    await $.ui.open({ id: PANE, title: title(state), focus: true, closeOnEscape: true })
    return {}
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    const below = await next(e).catch(() => null)
    const shown = card(state)
    if (!shown || e.surface === 'desktop' || e.props.hasSurvey || e.props.bodyColumns < MIN_COLUMNS) return below
    const ui = $.ui.resolve(e)
    const onPress = () => toggle($)
    const ours = hidden ? drawHidden(ui, shown, onPress) : drawCard(ui, shown, e.props.bodyColumns, onPress)
    return ui.Box({ flexDirection: 'column', children: [below, ours].filter(Boolean) })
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
