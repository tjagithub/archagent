import { expect, test } from 'claude-code/testing'
import { band, news, pane } from '../hooks/lines.js'
import { change, finding, MAIN, overview, place, SIDE } from './state'

const text = (parts: { text: string }[] | null) => parts && parts.map((p) => p.text).join('')
const lines = (state: unknown) => pane(state).flatMap((s) => [s.title, ...s.rows.map((r) => '  ' + text(r))]).join('\n')

test('the band names only the worktrees with work in them', async () => {
  expect(band(null)).toBe(null)
  expect(band(overview([place(MAIN, null, { rules: null })]))).toBe(null)
  expect(text(band(overview([place(MAIN, null)])))).toBe('archagent  ● shop  checking')
  expect(text(band(overview([place(MAIN, change(0)), place(SIDE, change(0))])))).toBe('archagent  ● shop  clean')
  const busy = overview([place(MAIN, change(0)), place(SIDE, change(15, [], 69))])
  expect(text(band(busy))).toBe('archagent  ● cart  15 changed · nothing new · 69 from before')
  const open = overview([place(MAIN, change(2, [finding('pg'), finding('fs', false)]))])
  expect(text(band(open))).toBe('archagent  ● shop  2 changed · 1 must be fixed · 1 warning')
  expect(text(band(overview([place(MAIN, null, { error: 'bad rule' })])))).toBe('archagent  ● shop  not checked')
})

test('the pane lists rules, worktrees, findings and claims', async () => {
  const claims = [{ scope: 'layer:ui', session: 's1' }, { scope: 'context:cart', session: 's2' }]
  const all = lines(overview([place(MAIN, change(0)), place(SIDE, change(1, [finding('pg')]))], claims))
  expect(all).toBe(
    [
      'Rules',
      '  4 must pass, 5 only warn  45e450fd',
      'Worktrees',
      '  ● shop  clean',
      '  ● cart  1 changed · 1 must be fixed',
      'New findings',
      '  ✗ domain must not import pg. Use a port.  line 3 in cart',
      '  fix: Move it to the adapter',
      'Claims',
      '  layer:ui  yours',
      '  context:cart  s2',
    ].join('\n'),
  )
  expect(lines(null)).toContain('Nothing is checked here')
})

test('only a finding that the last state did not have is news', async () => {
  const one = overview([place(MAIN, change(1, [finding('pg')]))])
  const two = overview([place(MAIN, change(1, [finding('pg'), finding('fs'), finding('os', false)]))])
  expect(news(null, one)).toBe(null)
  expect(news(overview([place(MAIN, null)]), one)).toBe(null)
  expect(news(one, one)).toBe(null)
  expect(news(two, one)).toBe(null)
  expect(news(one, two)).toBe('Must be fixed: domain must not import fs, and 1 more. See /archagent.')
})
