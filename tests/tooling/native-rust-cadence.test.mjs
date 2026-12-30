import assert from 'node:assert/strict'
import test from 'node:test'
import { cadenceEvidence, launchEvidence } from '../native-rust/measurement-cadence.mjs'

function fixture(client) {
  const route = { prompts: ['a', 'b', 'c'], warmupRounds: 1 }
  return {
    route,
    client,
    frameDiagnostic: true,
    renderProbe: { status: 'observed' },
    renderRows: route.prompts.flatMap((_, round) => {
      const base = 5000 * round
      return [
        { round, kind: 'send', inputMs: base + 4, witnessMs: base + 30, renderMs: base + 40 },
        {
          round,
          kind: 'key',
          inputMs: base + 50,
          witnessMs: base + 70,
          renderMs: base + 80,
          callbacks: [...Array.from({ length: 140 }, (_, i) => base + 70 + i * 20), base + 3180]
        },
        { round, kind: 'stop', inputMs: base + 4450, witnessMs: base + 4500, renderMs: base + 4550 }
      ]
    })
  }
}

test('callback observations preserve a crossing freeze and exclude warm-up', () => {
  for (const client of ['gpui', 'tauri']) {
    const record = fixture(client)
    const result = cadenceEvidence(record)
    assert.deepEqual(
      result.rounds.map((row) => row.round),
      [1, 2]
    )
    assert.equal(result.rounds[0].p95CallbackIntervalMs, 20)
    assert.equal(result.rounds[0].longestCallbackGapMs, 330)
    assert.equal(result.rounds[0].gapsOver250Ms, 1)
    assert.equal(result.frames.missedFrames, null)
    record.renderRows[4].callbacks.pop()
    assert.equal(cadenceEvidence(record).status, 'unavailable')
  }
})

test('a changed host or lost readiness cannot produce a launch observation', () => {
  const state = {
    visible: true,
    active_window: true,
    sidebar_rows: 2,
    draft_bytes: 0,
    engineReady: true,
    rowVisible: true,
    composerReady: true,
    readyAt: 1300
  }
  const host = { role: 'host', pid: 10, startUs: 1100500 }
  const record = {
    client: 'tauri',
    samples: [{ rows: [host] }],
    launchAt: 1000,
    marks: [
      { name: 'usable', at: 1290, state },
      { name: 'idle', at: 6300 }
    ]
  }
  assert.equal(launchEvidence(record).upperBoundMs, 201)
  state.composerReady = false
  assert.equal(launchEvidence(record).status, 'unavailable')
  state.composerReady = true
  record.samples.push({ rows: [{ ...host, startUs: 1200000 }] })
  assert.equal(launchEvidence(record).status, 'unavailable')
})
