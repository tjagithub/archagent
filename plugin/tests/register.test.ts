import { expect, test } from 'claude-code/testing'
import { change, finding, MAIN, overview, place } from './state'

const VIEWPORT = { columns: 100, rows: 30 }
const scroll = { offset: 0, bodyRows: 10 }
const BAND = {
  plugin: 'archagent',
  component: 'AbovePrompt',
  requestId: 'above-prompt',
  surface: 'terminal',
  viewport: VIEWPORT,
  props: { hasSurvey: false, isWorking: false, maxRows: 10, bodyColumns: 100, scroll, view: {} },
} as const
const PANE = {
  ...BAND,
  component: 'Pane',
  requestId: 'archagent',
  props: { title: 'archagent', isFocused: true, bodyColumns: 80, placement: 'inline', scroll, view: {} },
} as const

const line = (state: unknown) => JSON.stringify(state) + '\n'
const START = { surface: 'terminal', isInteractive: true, cwd: '/work' } as const

// Stands in for archagent: each child prints what `say` gives it and ends at `end`.
function world(on: any) {
  const spawned: any[] = []
  const toasts: string[] = []
  const opened: string[] = []
  let id = 's1'
  on('session.start', () => ({ cwd: '/work' }))
  on('classic.SessionStart', () => ({}))
  on('command.register', () => ({ value: undefined }))
  on('session.id', () => ({ value: id }))
  on('session.surfaces', () => ({ value: ['terminal'] }))
  on('prompt.submit', ($: any, e: any) => ({ text: e.text }))
  on('ui.open', ($: any, e: any) => {
    opened.push(e.id)
    return { value: { isPlaced: true } }
  })
  on('ui.render', () => ({ type: 'Box', props: {}, children: [] }))
  on('ui.toast', ($: any, e: any) => {
    toasts.push(e.text)
    return { value: undefined }
  })
  on('process.spawn', async function* ($: any, e: any) {
    const queue: (string | null)[] = []
    let wake = () => {}
    const push = (text: string | null) => {
      queue.push(text)
      wake()
    }
    spawned.push({ ...e, say: push, end: () => push(null) })
    while (true) {
      while (!queue.length) await new Promise<void>((done) => (wake = done))
      const text = queue.shift()
      if (text == null) return { value: { code: 0, signal: null } }
      yield { stream: 'stdout', text }
    }
  })
  return { spawned, toasts, opened, become: (next: string) => (id = next) }
}

// Lets the mod's own loop read what a child wrote.
const settle = async () => {
  for (let i = 0; i < 50; i++) await Promise.resolve()
  await new Promise((done) => setTimeout(done, 0))
}

// While a child runs, the kit waits half a second in each call on a mounted site, so this leaves out `unmount`.
const shows = async ($: any, text: RegExp, site: object = BAND) => {
  const ui = await $.ui.mount(site)
  return Boolean(await ui.find({ type: 'Text', text }))
}

test('the card follows the state, and a new finding raises a toast', async ($, on) => {
  const { spawned, toasts } = world(on)
  await $.session.start(START)
  await settle()
  expect(spawned.length).toBe(1)
  expect(spawned[0].argv[0]).toMatch(/\/bin\/archagent$/)
  expect(spawned[0].argv.slice(1)).toEqual(['--json', 'session', 'watch'])
  expect(spawned[0].env).toEqual({ CLAUDE_CODE_SESSION_ID: 's1' })

  // A state can arrive in pieces.
  const first = line(overview([place(MAIN, change(0))]))
  spawned[0].say(first.slice(0, 30))
  await settle()
  spawned[0].say(first.slice(30))
  await settle()
  const ui = await $.ui.mount(BAND)
  expect(Boolean(await ui.find({ type: 'Text', text: /clean/ }))).toBe(true)
  expect(toasts).toEqual([])

  spawned[0].say(line(overview([place(MAIN, change(1, [finding('pg')]))])))
  await settle()
  expect(Boolean(await ui.find({ type: 'Text', text: /1 must be fixed/ }))).toBe(true)
  expect(toasts).toEqual(['Must be fixed: domain must not import pg. See /archagent.'])

  expect(await shows($, /4 must pass/, PANE)).toBe(true)
})

test('a stopped daemon clears the card until the next prompt', async ($, on) => {
  const { spawned } = world(on)
  await $.session.start(START)
  await settle()
  spawned[0].say(line(overview([place(MAIN, change(0))])))
  spawned[0].end()
  await settle()
  expect(await shows($, /archagent/)).toBe(false)
  expect(spawned.length).toBe(1)
  await $.prompt.submit({ text: 'go on' })
  await settle()
  expect(spawned.length).toBe(2)
})

test('after a clear the card follows the new session', async ($, on) => {
  const { spawned, toasts, become } = world(on)
  await $.session.start(START)
  await settle()
  spawned[0].say(line(overview([place(MAIN, change(0))])))
  await settle()
  become('s2')
  await $.classic.SessionStart({ source: 'clear' })
  await settle()
  expect(spawned.length).toBe(2)
  expect(spawned[1].env).toEqual({ CLAUDE_CODE_SESSION_ID: 's2' })
  spawned[1].say(line(overview([place(MAIN, change(3, [finding('pg')]))])))
  await settle()
  expect(await shows($, /3 changed/)).toBe(true)
  expect(toasts).toEqual([])
})

test('the card hides to one button and comes back', async ($, on) => {
  const { spawned } = world(on)
  await $.session.start(START)
  await settle()
  spawned[0].say(line(overview([place(MAIN, change(1, [finding('pg')]))])))
  await settle()
  const ui = await $.ui.mount(BAND)
  expect(Boolean(await ui.find({ type: 'Text', text: /domain must not import pg/ }))).toBe(true)
  await ui.press({ key: 'hide' })
  expect(await ui.find({ type: 'Text', text: /domain must not import pg/ })).toBeUndefined()
  expect((await ui.find({ key: 'show' }))?.props.label).toBe('▴ archagent ✗ 1 must be fixed')
  await ui.press({ key: 'show' })
  expect(Boolean(await ui.find({ key: 'hide' }))).toBe(true)
})

test('a narrow terminal gets no card', async ($, on) => {
  const { spawned } = world(on)
  await $.session.start(START)
  await settle()
  spawned[0].say(line(overview([place(MAIN, change(0))])))
  await settle()
  expect(await shows($, /clean/, { ...BAND, props: { ...BAND.props, bodyColumns: 60 } })).toBe(false)
})

test('a run without a person starts nothing', async ($, on) => {
  const { spawned } = world(on)
  await $.session.start({ ...START, surface: null, isInteractive: false })
  await settle()
  expect(spawned.length).toBe(0)
})

test('/archagent brings a hidden card back, then opens the pane', async ($, on) => {
  const { spawned, opened } = world(on)
  await $.session.start(START)
  await settle()
  spawned[0].say(line(overview([place(MAIN, change(0))])))
  await settle()
  const ui = await $.ui.mount(BAND)
  await ui.press({ key: 'hide' })
  await $.command.run({ command: 'archagent', args: '' })
  expect(Boolean(await ui.find({ key: 'hide' }))).toBe(true)
  expect(opened).toEqual([])
  await $.command.run({ command: 'archagent', args: '' })
  expect(opened).toEqual(['archagent'])
})
