import assert from 'node:assert/strict'
import test from 'node:test'
import { hiddenDwell } from '../native-rust/measurement-hidden.mjs'
import { analyzeHidden } from '../native-rust/measurement-results.mjs'
import { checkPreviewEvidence, previewMarks, previewSteps } from '../native-rust/measurement-preview.mjs'

const identity = { pid: 91, startUs: 73_000_123 }
const host = { ...identity, role: 'host', footprintBytes: 4 * 1024 ** 2 }
const helper = { ...host, pid: 93, role: 'com.apple.WebKit.WebContent' }

test('a failed macOS Hide observation restores only the pinned disposable host', async () => {
  const record = { binary: '/private/staged/host', samples: [{ rows: [host] }] }
  const actions = []
  const counter = {
    async visibility(pid, path, startUs, action) {
      assert.deepEqual([pid, path, startUs], [identity.pid, record.binary, identity.startUs])
      actions.push(action)
      if (action === 'hide') throw Error('reply lost')
      return { rows: [host], at: 1, active: true, hidden: false, unlocked: true }
    }
  }
  await assert.rejects(hiddenDwell(record, counter, identity.pid), /reply lost/)
  assert.deepEqual(actions, ['observe', 'hide', 'restore', 'observe'])
  actions.length = 0
  await assert.rejects(hiddenDwell(record, counter, identity.pid + 1), /host changed/)
  assert.deepEqual(actions, [])
})

test('a hidden dwell loses its score on reactivation or a surviving WebKit helper', () => {
  const hidden = {
    ...identity,
    slotAt: 0,
    restoredAt: 35000,
    dwellMs: 30000,
    cadence: 500,
    power: 'AC',
    coalition: 7,
    transitions: [],
    samples: Array.from({ length: 61 }, (_, i) => ({
      at: 2000 + i * 500,
      active: false,
      unlocked: true,
      hidden: true,
      complete: true,
      thermal: 0,
      power: 'AC',
      coalition: 7,
      rows: [{ ...host, cpuMs: 2 * i }]
    }))
  }
  const end = {
    op: 'sleep',
    at: 60000,
    state: { visible: true, active_window: true, pages: { children: 0, hosts: 0 } }
  }
  const record = { client: 'gpui', conditions: { power: 'AC' }, events: [end], hidden }
  analyzeHidden(record)
  assert.equal(hidden.report.status, 'measured')
  assert.equal(hidden.report.metrics['app.hidden.medianMiB'], 4)
  assert.equal(hidden.report.metrics['app.hidden.cpuPercent'], 0.4)
  hidden.samples[10].active = true
  hidden.samples[30].rows.push(helper)
  analyzeHidden(record)
  assert.equal(hidden.report.status, 'excluded')
  assert.deepEqual(hidden.report.reasons, ['hidden visibility lost', 'native WebKit after teardown'])
})

test('WebKit during expansion is required and a single helper after closing invalidates the run', () => {
  const marks = []
  const samples = []
  let at = 0
  let shown = false
  for (const step of previewSteps) {
    if (step.op !== 'mark') continue
    const { name } = step
    const open = ['inline', 'expanded', 'collapsed'].includes(name)
    const count = Number(open)
    const pages = {
      hosts: count,
      children: count,
      shown: count,
      ready: count,
      failed: 0,
      reading: 0,
      recovery_notes: 0,
      expanded: name === 'expanded'
    }
    marks.push({ name, at, state: open ? { session_id: 's', turn_id: 't', status: 'completed', pages } : { pages } })
    shown = ['send', 'reopen'].includes(name) || open
    const duration =
      { usable: 5000, idle: 5000, expanded: 4500, hidden: 5000, after30: 30000 }[name] ??
      (name === 'quiet' && marks.filter((m) => m.name === 'quiet').length === 3 ? 25000 : 500)
    for (const end = at + duration; at < end; at += 500) {
      samples.push({ at, complete: true, rows: shown ? [host, helper] : [host] })
    }
  }
  const record = { client: 'gpui', marks: previewMarks(marks), samples, sampleErrors: [] }
  const issues = []
  const collect = (ok, why) => {
    if (!ok) issues.push(why)
  }
  checkPreviewEvidence(record, collect)
  assert.deepEqual(issues, [])
  // WebKit's GPU helper outlives the last page. It is accepted only as the
  // process that drew a preview, and its memory is reported.
  const gpu = { ...helper, role: 'com.apple.WebKit.GPU', pid: 77, footprintBytes: 20 * 1024 ** 2 }
  const closed = marks.findLast((m) => m.name === 'hidden').at
  const lingering = samples.filter((s) => s.at < closed + 6000 && s.rows.length > 1)
  lingering.push(...samples.filter((s) => s.at >= closed && s.at < closed + 6000))
  for (const sample of lingering) sample.rows = [...sample.rows, gpu]
  checkPreviewEvidence(record, collect)
  assert.deepEqual(issues, [])
  assert.deepEqual(record.previewWeb.afterClose, { peakMiB: 20, lastSeenMs: 5500, aliveAtEnd: false })
  samples.at(-2).rows = [host, { ...gpu, pid: 78 }]
  checkPreviewEvidence(record, collect)
  assert.deepEqual(issues.splice(0), ['WebKit before preview or after teardown'])
  for (const sample of samples) sample.rows = sample.rows.filter((r) => r.role !== gpu.role)

  samples.at(-2).retriedAfterExit = { at: samples.at(-2).at, rows: [host, helper] }
  samples.find((s) => s.at === marks.find((m) => m.name === 'expanded').at).rows = [host]
  checkPreviewEvidence(record, collect)
  assert.deepEqual(issues, ['missing live WebContent', 'WebKit before preview or after teardown'])
  assert.equal(record.previewWeb.outside[0].pid, helper.pid)
})
