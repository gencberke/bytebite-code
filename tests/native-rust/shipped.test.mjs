// The rules that decide a shipped-app result. Opens no application.
import assert from 'node:assert/strict'
import test from 'node:test'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { programDigest, touchesPersonalData } from './shipped-host.mjs'
import { analyzeRun, groups, replyCosts, summarizeShipped, table, used } from './shipped-results.mjs'

const mib = 1024 ** 2
const row = (pid, role, cpuMs, extra = {}) => ({
  ...{ pid, role, cpuMs, startUs: 1000, cycles: cpuMs * 1000, instructions: cpuMs * 1000, energyNj: cpuMs * 1000 },
  ...{ gpuNs: 0, idleWakeups: 0, interruptWakeups: 0, diskReadBytes: 0, diskWriteBytes: 0, logicalWriteBytes: 0 },
  ...{ footprintBytes: 100 * mib, threads: 4, ...extra }
})
const sample = (at, rows, extra = {}) => ({
  ...{ at, rows, active: true, hidden: false, unlocked: true, complete: true, power: 'AC Power', thermal: 0 },
  device: {
    busyMs: rows.reduce((n, r) => n + r.cpuMs, 0),
    windowServerCpuMs: 0,
    windowServerGpuNs: 0,
    lowPower: false
  },
  ...extra
})
const recorded = (perSample, change = () => ({})) => {
  const samples = Array.from({ length: 21 }, (_, i) =>
    sample(10000 + i * 500, [row(1, 'host', i * perSample), row(2, 'provider', i)], change(i))
  )
  const phases = [{ name: 'idle', from: 10000, to: 20000, expect: 'front' }]
  const record = { samples, sampleErrors: [], phases, conditions: { scale: 2 } }
  analyzeRun(record, { backgroundPercent: 100 })
  return record
}

test('a helper that starts or ends inside a phase keeps its own cost', () => {
  const samples = [
    sample(1000, [row(1, 'host', 50), row(3, 'com.apple.WebKit.GPU', 900)]),
    sample(1500, [row(1, 'host', 60), row(3, 'com.apple.WebKit.GPU', 905), row(4, 'helper', 7, { startUs: 1.2e6 })]),
    sample(2000, [row(1, 'host', 70), row(3, 'com.apple.WebKit.GPU', 910)])
  ]
  assert.deepEqual(used(samples, groups.app, 'cpuMs'), { value: 20 + 10 + 7, ended: 1 })
  assert.deepEqual(used(samples, groups.helpers, 'cpuMs'), { value: 17, ended: 1 })
  assert.deepEqual(used(samples, groups.provider, 'cpuMs'), { value: 0, ended: 0 })
})

test('a phase that is invalid for one app is left out for both', () => {
  const lost = recorded(5, (i) => (i === 9 ? { active: false } : {}))
  const summary = summarizeShipped([{ number: 1, tauri: recorded(10), gpui: lost }])
  assert.deepEqual(summary.metrics, {})
  assert.deepEqual(summary.excluded, [{ pair: 1, phase: 'idle', beta: [], candidate: ['window was not front'] }])
})

test('other work on the Mac invalidates a phase', () => {
  const busy = recorded(5, (i) => ({ device: { busyMs: i * 2000, windowServerCpuMs: 0, lowPower: false } }))
  assert.match(busy.results.idle.problems[0], /^other work on the Mac/)
})

test('losses are named and one pair in the other direction is no win', () => {
  const pairs = [
    { number: 1, tauri: recorded(10), gpui: recorded(20) },
    { number: 2, tauri: recorded(10), gpui: recorded(20) }
  ]
  const summary = summarizeShipped(pairs)
  assert.equal(summary.metrics['idle.host.cpuPercent'].beta.median, 2)
  assert.ok(summary.verdicts.loss.includes('idle.app.cpuPercent'))
  const page = table(summary, { labels: { tauri: 'Beta', gpui: 'Rust' }, turns: [] })
  assert.match(page.split('## Excluded')[0], /- idle\.app\.cpuPercent/)
  pairs[1].gpui = recorded(5)
  assert.equal(summarizeShipped(pairs).metrics['idle.app.cpuPercent'].verdict, 'mixed')
})

test('only the owner’s own ByteBite folders count as personal data', () => {
  const own = join(homedir(), 'Library/Application Support/dev.bytebite.code/history.sqlite3')
  const temporary = '/private/tmp/bbs-x/run/trial/home/Library/Application Support/dev.bytebite.code/history.sqlite3'
  assert.deepEqual(touchesPersonalData([own, temporary]), [own])
})

test('a new signature keeps the program digest and a changed program does not', () => {
  const image = (signature, code) => {
    const bytes = Buffer.alloc(200 + signature.length)
    bytes.writeUInt32LE(0xfeedfacf, 0)
    bytes.writeUInt32LE(1, 16)
    bytes.writeUInt32LE(16, 20)
    bytes.writeUInt32LE(0x1d, 32)
    bytes.writeUInt32LE(16, 36)
    bytes.writeUInt32LE(200, 40)
    bytes.writeUInt32LE(signature.length, 44)
    bytes.write(code, 100)
    bytes.write(signature, 200)
    return bytes
  }
  assert.equal(programDigest(image('first', 'code')), programDigest(image('another one', 'code')))
  assert.notEqual(programDigest(image('first', 'code')), programDigest(image('first', 'edit')))
})

test('identical app totals split across host and helpers produce no wins or losses', () => {
  const split = (hostCpu, helperCpu) => {
    const samples = Array.from({ length: 21 }, (_, i) => {
      const rows = [row(1, 'host', i * hostCpu, { footprintBytes: 50 * mib, threads: 4 })]
      if (helperCpu > 0)
        rows.push(row(2, 'com.apple.WebKit.WebContent', i * helperCpu, { footprintBytes: 50 * mib, threads: 4 }))
      else rows[0] = row(1, 'host', i * hostCpu, { footprintBytes: 100 * mib, threads: 8 })
      return sample(10000 + i * 500, rows)
    })
    const record = {
      samples,
      sampleErrors: [],
      phases: [{ name: 'idle', from: 10000, to: 20000, expect: 'front' }],
      conditions: { scale: 2 }
    }
    analyzeRun(record, { backgroundPercent: 100 })
    return record
  }
  const summary = summarizeShipped([{ number: 1, tauri: split(2, 3), gpui: split(5, 0) }])
  assert.deepEqual(summary.verdicts.win, [])
  assert.deepEqual(summary.verdicts.loss, [])
  assert.equal(summary.metrics['idle.host.cpuPercent'].verdict, 'breakdown')
  assert.equal(summary.metrics['idle.helpers.cpuPercent'].verdict, 'breakdown')
  assert.equal(summary.metrics['idle.app.processesMedian'].verdict, 'breakdown')
  assert.equal(summary.metrics['idle.app.cpuPercent'].verdict, 'tie')
})

test('reply streaming cost ignores pre-output thinking time and reports wait separately', () => {
  const make = (waitSec) => {
    const start = 10000
    const firstOutputAt = start + waitSec * 1000
    const settledAt = firstOutputAt + 10000
    const end = settledAt + 500
    const samples = []
    for (let t = start, i = 0; t <= end; t += 500, i++) {
      // Constant 10% CPU = 50 ms per 500 ms sample.
      samples.push(sample(t, [row(1, 'host', i * 50)]))
    }
    const phase = {
      name: 'reply',
      from: start,
      to: end,
      expect: 'front',
      turn: { startedAt: start, firstOutputAt, settledAt, characters: 1000 }
    }
    return replyCosts({ samples }, phase)
  }
  const shortWait = make(2)
  const longWait = make(20)
  assert.equal(shortWait['reply.app.cpuMsPerStreamingSec'], 100)
  assert.equal(longWait['reply.app.cpuMsPerStreamingSec'], 100)
  assert.equal(shortWait['reply.app.cpuMsPer1000Chars'], 1000)
  assert.equal(longWait['reply.app.cpuMsPer1000Chars'], 1000)
  assert.equal(shortWait['reply.app.cpuMsPerWaitSec'], 100)
  assert.equal(longWait['reply.app.cpuMsPerWaitSec'], 100)
})

test('scene drawing costs, launch window time and live raw reply totals are not given win/loss verdicts', () => {
  const make = (perSample, phaseName, mode) => {
    const samples = Array.from({ length: 21 }, (_, i) => sample(10000 + i * 500, [row(1, 'host', i * perSample)]))
    const record = {
      mode,
      windowMs: perSample * 10,
      samples,
      sampleErrors: [],
      phases: [{ name: phaseName, from: 10000, to: 20000, expect: 'front' }],
      conditions: { scale: 2 }
    }
    analyzeRun(record, { backgroundPercent: 100 })
    return record
  }
  const launchSummary = summarizeShipped([
    { number: 1, tauri: make(10, 'launch', 'scripted'), gpui: make(5, 'launch', 'scripted') }
  ])
  assert.equal(launchSummary.metrics['launch.windowOnScreenMs'].verdict, 'info')
  assert.equal(launchSummary.metrics['launch.app.cpuPercent'].verdict, 'motion not verified')
  assert.ok(!launchSummary.verdicts.win.includes('launch.app.cpuPercent'))
  assert.ok(!launchSummary.verdicts.win.includes('launch.windowOnScreenMs'))

  const liveSummary = summarizeShipped([
    { number: 1, tauri: make(10, 'reply', 'live'), gpui: make(5, 'reply', 'live') }
  ])
  assert.equal(liveSummary.metrics['reply.app.energyJ'].verdict, 'live length varies')
  assert.ok(!liveSummary.verdicts.win.includes('reply.app.energyJ'))
})
