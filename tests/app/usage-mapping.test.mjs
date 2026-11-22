import assert from 'node:assert/strict'
import { test } from 'node:test'
import { usageView } from '../../apps/desktop/src/screens/usage-mapping.ts'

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
  assert.equal(Math.round(session.meters[0].elapsed * 100), 60, 'three of five hours have run')
  assert.equal(view.updatedLabel, 'Updated 2m ago')
})

test('a model-scoped week names the unscoped one, and an API-key account says it has no plan limits', () => {
  const view = usageView(
    [
      limits('claude', 'Claude', [window('weekly', 47, 81, 10080), window('weekly', 29, 81, 10080, 'Opus')]),
      limits('codex-work', 'Codex', [], { plan: null, unavailable: { kind: 'unsupported' } })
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
  assert.deepEqual(codex.windows, [])
  assert.equal(codex.unavailable, 'No plan limits for this account.')
  assert.equal(codex.plan, undefined)
})
