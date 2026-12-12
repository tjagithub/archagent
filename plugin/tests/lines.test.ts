import { expect, test } from 'claude-code/testing'
import { card, news, pane, title } from '../hooks/lines.js'
import { change, finding, MAIN, overview, place, SIDE } from './state'

const text = (parts: { text: string }[] | null) => parts && parts.map((p) => p.text).join('')
const lines = (state: unknown) => pane(state).flatMap((s) => [s.title, ...s.rows.map((r) => '  ' + text(r))]).join('\n')

const rows = (state: unknown) => {
  const shown = card(state)
  return shown && [text([shown.status]), ...shown.rows.map(text)]
}

test('the card has a status, the rules, each worktree and the top findings', async () => {
  expect(card(null)).toBe(null)
  expect(card(overview([place(MAIN, null, { rules: null })]))).toBe(null)
  expect(rows(overview([place(MAIN, null)]))).toEqual(['◐ checking', 'rules  4 must pass · 5 warn  45e450fd', '● shop  checking'])
  const busy = overview([place(MAIN, change(0)), place(SIDE, change(15, [], 69))])
  expect(rows(busy)).toEqual([
    '● clean',
    'rules  4 must pass · 5 warn  45e450fd',
    '● shop  clean',
    '● cart  15 changed · nothing new · 69 from before',
  ])
  const many = ['pg', 'fs', 'os', 'net'].map((k) => finding(k))
  const claims = [{ scope: 'layer:ui', session: 's1' }]
  expect(rows(overview([place(MAIN, change(2, [...many, finding('io', false)]))], claims))).toEqual([
    '✗ 4 must be fixed',
    'rules  4 must pass · 5 warn  45e450fd',
    '● shop  2 changed · 4 must be fixed · 1 warning',
    '✗ domain must not import pg  cart.ts:3',
    '✗ domain must not import fs  cart.ts:3',
    '✗ domain must not import os  cart.ts:3',
    'and 2 more · /archagent',
    'claims layer:ui (yours)',
  ])
  expect(rows(overview([place(MAIN, null, { error: 'bad rule' })]))?.[0]).toBe('! not checked')
  const updating = { ...overview([place(MAIN, change(0))]), update: 'updating archagent to 1a2b3c4d' }
  expect(rows(updating)?.at(-1)).toBe('◐ updating archagent to 1a2b3c4d')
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

test('the title names the version that runs', () => {
  expect(title({ ...overview([]), version: '0.1.0' })).toBe('archagent v0.1.0')
  expect(title(overview([]))).toBe('archagent')
  expect(title(null)).toBe('archagent')
})

test('a session let into a claim of this one is news once, and the card names it', async () => {
  const mine = { id: 'c1', scope: 'context:cart', session: 's1' }
  const shared = { ...mine, shared: [{ session: 's2', title: 'ui-tweaks', at: 1, told: false }] }
  const theirs = { id: 'c2', scope: 'layer:ui', session: 's2', shared: [{ session: 's3', title: null, at: 1, told: false }] }
  const before = overview([place(MAIN, change(0))], [mine, { ...theirs, shared: [] }])
  const now = overview([place(MAIN, change(0))], [shared, theirs])
  expect(news(before, now)).toBe('Shared claim: "ui-tweaks" edits in context:cart.')
  expect(news(now, now)).toBe(null)
  expect(news(null, now)).toBe(null)
  expect(rows(now)).toContain('claims context:cart (yours + "ui-tweaks"), layer:ui (s2 + session s3)')
})
