import assert from 'node:assert/strict'
import { test } from 'node:test'
import { usageView } from '../../apps/desktop/src/screens/usage-limits-mapping.ts'
import { closestLimit } from '../../apps/desktop/src/components/usage/usage-limits-wording.ts'

import { formatTokens } from '../../apps/desktop/src/components/usage/usage-wording.ts'

test('token counts preserve significant zeros at every scale', () => {
  assert.deepEqual([950, 12400, 100000, 120000000, 300000000000, 1000000000000].map(formatTokens), [
    '950',
    '12.4K',
    '100K',
    '120M',
    '300B',
    '1T'
  ])
})

const now = Date.UTC(2026, 10, 22, 12, 0)
const hour = 3_600_000
const window = (kind, usedPercent, resetsInHours, durationMins, scope = null) => ({
  id: `${kind}-${scope ?? 'all'}`,
  kind,
  scope,
  usedPercent,
  resetsAtMs: now + resetsInHours * hour,
  windowDurationMins: durationMins
})
const limits = (providerInstance, provider, windows, extra = {}) => ({
  providerInstance,
  provider,
  reading: false,
  checkedAtMs: now - 2 * 60_000,
  plan: 'Pro',
  windows,
  unavailable: null,
  ...extra
})
const instances = [
  { id: 'codex-personal', name: 'Personal' },
  { id: 'codex-work', name: 'Work' },
  { id: 'claude', name: 'Claude' }
]

test('accounts of one provider share a card per window, with what is left across them', () => {
  const view = usageView(
    [
      limits('codex-personal', 'Codex', [window('weekly', 31, 24 * 6, 10080), window('session', 62, 2, 300)]),
      limits('codex-work', 'Codex', [window('session', 0, 5, 300)])
    ],
    instances,
    now
  )
  const [codex] = view.providers
  assert.deepEqual(
    codex.windows.map((card) => card.label),
    ['Session', 'Weekly'],
    'the session window leads'
  )
  const session = codex.windows[0]
  assert.deepEqual(
    session.meters.map((meter) => [meter.label, Math.round(meter.left * 100), meter.resetLabel]),
    [
      ['Personal', 38, '2h 0m'],
      ['Work', 100, '5h 0m']
    ]
  )
  assert.equal(Math.round(session.left * 100), 69)
  assert.equal(closestLimit(view).hint, 'Codex session · Personal · 38% left')
  assert.equal(Math.round(session.meters[0].elapsed * 100), 60, 'three of five hours have run')
  assert.equal(view.updatedLabel, 'Updated 2m ago')
})

test('a model-scoped week names the unscoped one, and an API-key account says it has no plan limits', () => {
  const view = usageView(
    [
      limits('claude', 'Claude', [window('weekly', 47, 81, 10080), window('weekly', 29, 81, 10080, 'Opus')]),
      limits('codex-work', 'Codex', [], {
        plan: null,
        checkedAtMs: now - 9 * hour,
        unavailable: { kind: 'unsupported' }
      })
    ],
    instances,
    now
  )
  const [claude, codex] = view.providers
  assert.deepEqual(
    claude.windows[0].meters.map((meter) => meter.label),
    ['All models', 'Opus']
  )
  assert.equal(claude.windows[0].meters[0].resetLabel, '3d 9h')
  assert.equal(Math.round(claude.windows[0].left * 100), 53, 'the card shows the account-wide week, not an average')
  assert.deepEqual(codex.windows, [])
  assert.equal(codex.unavailable, 'No plan limits for this account.')
  assert.equal(codex.plan, undefined)
  assert.equal(view.updatedLabel, 'Updated 2m ago', 'unsupported accounts do not age active balances')
})

test('a nearly spent account-wide week is not hidden by an unused model-only week', () => {
  const view = usageView(
    [limits('claude', 'Claude', [window('weekly', 92, 81, 10080), window('weekly', 0, 81, 10080, 'Opus')])],
    instances,
    now
  )
  const [week] = view.providers[0].windows
  assert.equal(Math.round(week.left * 100), 8)
  assert.equal(Math.round(week.lowest * 100), 8, 'the card and the status bar icon turn red')
})

test('the icon identifies a nearly spent model even when the weekly pool has room', () => {
  const view = usageView(
    [limits('claude', 'Claude', [window('weekly', 20, 81, 10080), window('weekly', 95, 81, 10080, 'Opus')])],
    instances,
    now
  )
  assert.equal(closestLimit(view).hint, 'Claude weekly · Opus · 5% left')
})

test('two accounts of one model-only window pool together', () => {
  const view = usageView(
    [
      limits('codex-personal', 'Codex', [window('weekly', 20, 24, 10080, 'Spark')]),
      limits('codex-work', 'Codex', [window('weekly', 60, 24, 10080, 'Spark')])
    ],
    instances,
    now
  )
  const [week] = view.providers[0].windows
  assert.equal(Math.round(week.left * 100), 60)
  assert.equal(Math.round(week.lowest * 100), 40)
})

test('model families metered apart are never averaged into one figure', () => {
  const view = usageView(
    [
      limits(
        'antigravity',
        'Antigravity',
        [window('session', 60, 2, 300, 'Gemini'), window('session', 0, 5, 300, 'Claude and GPT')],
        { plan: null }
      )
    ],
    instances,
    now
  )
  const [session] = view.providers[0].windows
  assert.deepEqual(
    session.meters.map((meter) => [meter.label, Math.round(meter.left * 100)]),
    [
      ['Gemini', 40],
      ['Claude and GPT', 100]
    ]
  )
  assert.equal(Math.round(session.left * 100), 40, 'the card shows the family closest to its limit, not 70%')
  assert.equal(view.providers[0].plan, undefined)
})

test('distinct buckets on one account never pool even when their family names match', () => {
  const view = usageView(
    [
      limits('antigravity', 'Antigravity', [
        { ...window('session', 100, 2, 300, 'Gemini'), id: 'gemini-5h' },
        { ...window('session', 0, 5, 300, 'Gemini'), id: 'gemini-argon-5h' }
      ])
    ],
    instances,
    now
  )
  const [session] = view.providers[0].windows
  assert.equal(session.left, 0)
  const [gemini, argon] = session.meters
  assert.notEqual(gemini.label, argon.label)
  assert.notEqual(gemini.id, argon.id)
})

test('a window past its reset reads full, without a refill time, and turns nothing red', () => {
  const view = usageView(
    [limits('claude', 'Claude', [window('session', 97, -0.5, 300), window('weekly', 40, 81, 10080)])],
    instances,
    now
  )
  const [session, week] = view.providers[0].windows
  assert.equal(session.left, 1)
  assert.equal(session.lowest, 1, 'the status bar icon stays neutral')
  assert.equal(session.meters[0].resetLabel, undefined)
  assert.equal(session.meters[0].elapsed, undefined)
  assert.equal(week.meters[0].resetLabel, '3d 9h', 'a window still running keeps its refill time')
})

test('a failed account refresh stays visible beside new readings and never invents a refill', () => {
  const failure = { kind: 'readFailed', message: 'Offline' }
  const view = usageView(
    [
      limits('codex-personal', 'Codex', [window('weekly', 20, 12, 10080)], { checkedAtMs: now }),
      limits('codex-work', 'Codex', [window('session', 100, -1, 300), window('weekly', 98, 24, 10080)], {
        unavailable: failure
      })
    ],
    instances,
    now
  )
  const [codex] = view.providers
  assert.match(codex.unavailable, /Work.*Offline.*2m ago/)
  assert.deepEqual(
    codex.windows.map((w) => w.label),
    ['Weekly']
  )
  assert.equal(view.updatedLabel, 'Refresh incomplete')
  assert.match(closestLimit(view).hint, /Work.*2% left.*last known/i)
})
