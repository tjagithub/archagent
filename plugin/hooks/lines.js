// Turns the state that `archagent session watch` sends into lines of { text, tone } parts. Draws nothing itself.

const base = (path) => path.split('/').filter(Boolean).pop() ?? path
const plural = (n, what) => n + ' ' + what + (n === 1 ? '' : 's')
const part = (text, tone = 'dim') => ({ text, tone })

// A worktree folder is often named after the main one: psx-music.soul-reaver shows as soul-reaver.
function names(places) {
  const all = places.map((p) => base(p.root))
  return all.map((name) => {
    const main = all.find((m) => name.startsWith(m + '.'))
    return main ? name.slice(main.length + 1) : name
  })
}

const ruled = (state) => {
  const called = names(state.worktrees)
  return state.worktrees.map((p, i) => ({ ...p, name: called[i] })).filter((p) => p.rules || p.error)
}

const tone = (p) => {
  if (p.change?.enforce) return 'bad'
  return p.error || p.change?.warn ? 'warn' : 'good'
}

// What one worktree's change holds, worst first.
function counts(p) {
  if (p.error) return [part('not checked', 'warn')]
  if (!p.change) return [part('checking')]
  const { files, enforce, warn, summary } = p.change
  if (!files && !enforce && !warn) return [part('clean', 'good')]
  return [
    part(files + ' changed', 'plain'),
    enforce > 0 && part(enforce + ' must be fixed', 'bad'),
    warn > 0 && part(plural(warn, 'warning'), 'warn'),
    !enforce && !warn && part('nothing new', 'good'),
    summary.unchanged > 0 && part(summary.unchanged + ' from before'),
  ].filter(Boolean)
}

const dotted = (parts) => parts.flatMap((p, i) => (i ? [part(' · '), p] : [p]))

// The header's status: the worst of all worktrees.
function status(places) {
  const sum = (key) => places.reduce((n, p) => n + (p.change?.[key] ?? 0), 0)
  const [enforce, warn] = [sum('enforce'), sum('warn')]
  if (enforce) return part('✗ ' + enforce + ' must be fixed', 'bad')
  if (warn) return part('▲ ' + plural(warn, 'warning'), 'warn')
  if (places.some((p) => p.error)) return part('! not checked', 'warn')
  return places.some((p) => !p.change) ? part('◐ checking') : part('● clean', 'good')
}

// A session by its title when it has one.
const who = (s) => (s.title ? '"' + s.title + '"' : 'session ' + s.session)
const sharers = (c) => (c.shared?.length ? ' + ' + c.shared.map(who).join(', ') : '')

const CARD_PLACES = 4
const CARD_FINDINGS = 3
const label = (text) => part(text.padEnd(7))
const first = (message) => message.split('. ')[0].replace(/\.$/, '')

/** The name and the version of archagent that runs, as `--version` writes them but with a `v`. */
export const title = (state) => (state?.version ? 'archagent v' + state.version : 'archagent')

/** The card above the prompt: a status for its header and rows of parts, or null when nothing is checked. */
export function card(state) {
  const places = state ? ruled(state) : []
  if (!places.length) return null
  const seen = new Set()
  const rules = places
    .filter((p) => p.rules && !seen.has(p.rules.sha) && seen.add(p.rules.sha))
    .map(({ rules: r }) => [label('rules'), part(r.enforce + ' must pass · ' + r.warn + ' warn', 'plain'), part('  ' + r.sha)])
  const shown = places.slice(0, CARD_PLACES).map((p) => [part('● ', tone(p)), part(p.name + '  ', 'bold'), ...dotted(counts(p))])
  const hidden = places.length - shown.length
  const open = places.flatMap((p) => p.change?.open ?? [])
  const findings = open.slice(0, CARD_FINDINGS).map((f) => [
    part(f.enforce ? '✗ ' : '▲ ', f.enforce ? 'bad' : 'warn'),
    part(first(f.message), 'plain'),
    part('  ' + base(f.path) + ':' + f.line),
  ])
  const all = places.reduce((n, p) => n + (p.change?.enforce ?? 0) + (p.change?.warn ?? 0), 0)
  const owner = (c) => (c.session === state.session ? 'yours' : c.session)
  const claims = state.claims.map((c) => c.scope + ' (' + owner(c) + sharers(c) + ')')
  const rows = [
    ...rules,
    ...shown,
    ...(hidden > 0 ? [[part('and ' + hidden + ' more worktrees')]] : []),
    ...findings,
    ...(all > findings.length ? [[part('and ' + (all - findings.length) + ' more · /archagent')]] : []),
    ...(claims.length ? [[label('claims'), part(claims.join(', '), 'plain')]] : []),
    ...(state.update ? [[part('◐ ', 'warn'), part(state.update)]] : []),
  ]
  return { status: status(places), rows }
}

const section = (title, rows) => ({ title, rows: rows.length ? rows : [[part('none')]] })

// The message already names the file.
const finding = (f, where) => [
  [part(f.enforce ? '✗ ' : '! ', f.enforce ? 'bad' : 'warn'), part(f.message, 'plain'), part('  line ' + f.line + where)],
  ...(f.fix ? [[part('fix: ' + f.fix)]] : []),
]

function open(p, where) {
  const { open: listed = [], enforce = 0, warn = 0 } = p.change ?? {}
  const more = enforce + warn - listed.length
  return [...listed.flatMap((f) => finding(f, where)), ...(more > 0 ? [[part('and ' + more + ' more' + where)]] : [])]
}

const policy = ({ enforce, warn, sha }) => [part(enforce + ' must pass, ' + warn + ' only warn', 'plain'), part('  ' + sha)]

/** The pane as sections of lines: rules, worktrees, new findings and claims. A pane can be under 40 columns wide. */
export function pane(state) {
  const places = state ? ruled(state) : []
  if (!places.length) {
    return [{ title: 'archagent', rows: [[part('Nothing is checked here: no archagent.toml, or archagent does not run.')]] }]
  }
  const shas = new Set(places.filter((p) => p.rules).map((p) => p.rules.sha))
  const rules = places.filter((p) => p.rules && shas.delete(p.rules.sha)).map((p) => policy(p.rules))
  const worktrees = places.flatMap((p) => [
    [part('● ', tone(p)), part(p.name + '  ', 'bold'), ...dotted(counts(p))],
    ...(p.error ? [[part(p.error, 'warn')]] : []),
  ])
  const findings = places.flatMap((p) => open(p, places.length > 1 ? ' in ' + p.name : ''))
  const owner = (c) => (c.session === state.session ? 'yours' : c.session)
  const claims = state.claims.map((c) => [part(c.scope, 'plain'), part('  ' + owner(c) + sharers(c))])
  return [
    section('Rules', rules),
    section('Worktrees', worktrees),
    section('New findings', findings),
    section('Claims', claims),
  ]
}

// Sessions the user let into this session's claims since the last state.
function joined(before, now) {
  const known = new Set((before?.claims ?? []).flatMap((c) => (c.shared ?? []).map((s) => c.id + ' ' + s.session)))
  const fresh = now.claims
    .filter((c) => c.session === now.session)
    .flatMap((c) => (c.shared ?? []).filter((s) => !known.has(c.id + ' ' + s.session)).map((s) => who(s) + ' edits in ' + c.scope))
  return before && fresh.length ? 'Shared claim: ' + fresh.join(', ') + '.' : null
}

/** The text for findings and shared claims that came since the last state, or null. A first check is not news. */
export function news(before, now) {
  const shared = joined(before, now)
  const found = findings(before, now)
  return found && shared ? found + ' ' + shared : found ?? shared
}

function findings(before, now) {
  const known = new Map((before?.worktrees ?? []).filter((p) => p.change).map((p) => [p.root, p.change.open]))
  const fresh = now.worktrees.flatMap((p) => {
    const old = known.get(p.root)
    return old ? (p.change?.open ?? []).filter((f) => !old.some((o) => o.key === f.key)) : []
  })
  if (!fresh.length) return null
  const [f] = fresh
  const what = f.message.split('. ')[0].replace(/\.$/, '')
  const more = fresh.length > 1 ? ', and ' + (fresh.length - 1) + ' more' : ''
  return (f.enforce ? 'Must be fixed: ' : 'Warning: ') + what + more + '. See /archagent.'
}
