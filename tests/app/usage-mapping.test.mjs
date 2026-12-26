import assert from 'node:assert/strict'
import { test } from 'node:test'
import { usageView } from '../../apps/desktop/src/screens/usage-limits-mapping.ts'
import { closestLimit } from '../../apps/desktop/src/components/usage/usage-limits-wording.ts'

import {
  formatTokens,
  formatPercent,
  formatUsd,
  formatUsdTick
} from '../../apps/desktop/src/components/usage/usage-wording.ts'

test('small costs and shares remain distinct from zero and full coverage', () => {
  assert.deepEqual([0, 0.00179, 0.01].map(formatUsd), ['$0.00', '<$0.01', '$0.01'])
  assert.deepEqual([0, 0.0001, 0.9999, 1].map(formatPercent), ['0%', '<1%', '>99%', '100%'])
  assert.equal(new Set([0, 0.001, 0.002].map((v) => formatUsdTick(v, 0.002))).size, 3)
})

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
/** @type {Parameters<typeof usageView>[1]} */
const codexAccounts = [
  { id: 'codex-personal', name: 'Personal', provider: 'Codex', status: 'ready' },
  { id: 'codex-work', name: 'Work', provider: 'Codex', status: 'ready' }
]

test('accounts of one provider share a card per window, with what is left across them', () => {
  const view = usageView(
    [
      limits('codex-personal', 'Codex', [window('weekly', 31, 24 * 6, 10080), window('session', 62, 2, 300)]),
      limits('codex-work', 'Codex', [window('session', 0, 5, 300)])
    ],
    codexAccounts,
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
    [codexAccounts[1]],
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
    [],
    now
  )
  const [week] = view.providers[0].windows
  assert.equal(Math.round(week.left * 100), 8)
  assert.equal(Math.round(week.lowest * 100), 8, 'the card and the status bar icon turn red')
})

test('the icon identifies a nearly spent model even when the weekly pool has room', () => {
  const view = usageView(
    [limits('claude', 'Claude', [window('weekly', 20, 81, 10080), window('weekly', 95, 81, 10080, 'Opus')])],
    [],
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
    codexAccounts,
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
    [],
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
    [],
    now
  )
  const [session] = view.providers[0].windows
  assert.equal(session.left, 0)
  const [gemini, argon] = session.meters
  assert.notEqual(gemini.label, argon.label)
  assert.notEqual(gemini.id, argon.id)
})

test('a window past its reset reads full, without a refill time, and marks awaiting refresh', () => {
  const view = usageView(
    [limits('claude', 'Claude', [window('session', 97, -0.5, 300), window('weekly', 40, 81, 10080)])],
    [],
    now
  )
  const [session, week] = view.providers[0].windows
  assert.equal(session.left, 1)
  assert.equal(session.lowest, 1, 'the status bar icon stays neutral')
  assert.equal(session.meters[0].resetLabel, undefined)
  assert.equal(session.meters[0].elapsed, undefined)
  assert.equal(session.meters[0].awaitingRefresh, true)
  assert.equal(week.meters[0].resetLabel, '3d 9h', 'a window still running keeps its refill time')
  assert.equal(week.meters[0].awaitingRefresh, undefined)

  const allExpired = usageView([limits('claude', 'Claude', [window('session', 97, -0.5, 300)])], [], now)
  assert.match(closestLimit(allExpired).hint, /100% left · awaiting refresh/)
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
    codexAccounts,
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

test('configured providers stay visible before limits arrive and after a failed check', () => {
  /** @type {Parameters<typeof usageView>[1]} */
  const providers = [
    { id: 'agy', provider: 'Antigravity', name: 'Default', status: 'checking' },
    { id: 'open', provider: 'OpenCode', name: 'Default', status: 'signed-out' },
    { id: 'work', provider: 'Codex', name: 'Work', status: 'ready' },
    { id: 'other', provider: 'Codex', name: 'Other', status: 'failed' }
  ]
  const reports = [limits('work', 'Codex', [window('weekly', 40, 24, 10080)])]
  const view = usageView(reports, providers, now)
  assert.deepEqual(
    view.providers.map((p) => p.provider.name),
    ['Antigravity', 'OpenCode', 'Codex']
  )
  assert.match(view.providers[0].unavailable, /Checking/)
  assert.match(view.providers[1].unavailable, /Sign in/)
  assert.match(view.providers[2].unavailable, /Other.*check failed/i)
  assert.equal(view.providers[2].windows[0].meters[0].label, 'Work')
  assert.equal(closestLimit(view).left, 0.6)

  const recovered = usageView(
    [...reports, limits('open', 'OpenCode', [window('monthly', 80, 24, 43200)])],
    providers.map((p) => ({ ...p, status: 'ready' })),
    now
  )
  assert.equal(recovered.providers[1].unavailable, undefined)
  assert.equal(recovered.providers[1].windows[0].label, 'Monthly')
  assert.equal(recovered.providers.length, 3)
})

test('a failed provider check keeps the last known balance without claiming a refill', () => {
  const view = usageView(
    [limits('agy', 'Antigravity', [window('session', 100, -1, 300), window('weekly', 90, 10, 10080)])],
    [{ id: 'agy', provider: 'Antigravity', name: 'Default', status: 'failed' }],
    now
  )
  assert.deepEqual(
    view.providers[0].windows.map((entry) => entry.label),
    ['Weekly']
  )
  assert.match(view.providers[0].unavailable, /check failed.*2m ago/)
  assert.match(closestLimit(view).hint, /last known/)
  assert.equal(view.updatedLabel, 'Refresh incomplete')
})

test('a usable CLI below the supported version floor keeps successful limits fresh', () => {
  const reports = [limits('codex-personal', 'Codex', [window('session', 62, 2, 300)])]
  const account = codexAccounts[0]
  assert.deepEqual(usageView(reports, [{ ...account, status: 'unsupported' }], now), usageView(reports, [account], now))
})
