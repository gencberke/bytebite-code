// One optional macOS phase after the last foreground recovery sample.
// The driver has no command or frame requests during the measured interval.
import assert from 'node:assert/strict'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { jsonLines } from '../native/codex-app.mjs'

const dwellMs = 30000
const cadence = 500
const slotMs = 60000
const guard = (record, pid) => {
  const hosts = record.samples.flatMap((s) => s.rows.filter((r) => r.role === 'host'))
  const start = hosts[0]?.startUs
  assert.ok(Number.isSafeInteger(pid) && pid > 1 && Number.isSafeInteger(start) && start > 0)
  assert.ok(
    hosts.every((r) => r.pid === pid && r.startUs === start),
    'host changed before hide'
  )
  return start
}

export function withHiddenSlot(steps) {
  return [...steps, { op: 'sleep', ms: slotMs }, { op: 'wait', state: { visible: true, session: false } }]
}

export async function nativeHidden({ child, record, root, counter, stop, steps }) {
  // The last preview step is a 900 ms buffer after after60. Its journal
  // entry precedes the long timer. Reading the log cannot drive a GPUI frame.
  const file = join(root, 'evidence', 'events.jsonl')
  const limit = performance.now() + 170000
  const abort = new AbortController()
  const exited = () => abort.abort()
  child.once('close', exited)
  try {
    if (!child.pid || child.exitCode !== null || child.signalCode) throw Error('host exited before hidden phase')
    await sleep(70000, undefined, { signal: abort.signal })
    while (performance.now() < limit) {
      const events = await jsonLines(file)
      const slot = events.find((e) => e.index === steps.length - 3 && e.op === 'sleep')
      if (slot) {
        assert.equal(events.at(-1), slot)
        assert.equal(events.at(-2)?.name, 'after60')
        assert.ok(slot.state.visible && slot.state.active_window && !slot.state.session)
        await stop()
        assert.ok(Date.now() - slot.at < 2500, 'driver sleep started too long ago')
        await hiddenDwell(record, counter, child.pid, slot.at)
        return
      }
      await sleep(500, undefined, { signal: abort.signal })
    }
    throw Error('missing driver sleep before hidden phase')
  } finally {
    child.off('close', exited)
  }
}

export async function hiddenDwell(record, counter, pid, slotAt) {
  // Leave room for the confirmed restore. Sampling is allowed only while
  // the native driver is on its long timer. Its journal is rechecked later.
  const checkSlot = () => {
    if (slotAt !== undefined) assert.ok(Date.now() < slotAt + slotMs - 10000, 'driver timer nearly over')
  }
  const startUs = guard(record, pid)
  const phase = (record.hidden = { pid, startUs, slotAt, dwellMs, cadence, samples: [], transitions: [] })
  const read = async (mode = 'observe') => {
    const s = await counter.visibility(pid, record.binary, startUs, mode)
    if (mode !== 'sample') phase.transitions.push({ mode, ...s })
    const hosts = s.rows.filter((r) => r.role === 'host')
    assert.ok(hosts.length === 1 && hosts[0].pid === pid && hosts[0].startUs === startUs, 'wrong host')
    return s
  }
  const confirm = async (hidden) => {
    const deadline = performance.now() + 3500
    do {
      const s = await read()
      if (s.hidden === hidden && s.active === !hidden && s.unlocked) return s
      await sleep(150)
    } while (performance.now() < deadline)
    throw Error(hidden ? 'host did not hide' : 'host did not return to foreground')
  }
  checkSlot()
  const before = await read()
  assert.ok(before.unlocked && before.active && !before.hidden, 'host unavailable before hide')
  phase.power = before.power
  phase.coalition = before.coalition
  const errors = []
  try {
    await read('hide')
    await confirm(true)
    await sleep(2000)
    const base = performance.now()
    // Serialize reads, anchor to the same cadence, never backfill a missed tick.
    for (let dt = 0; dt <= dwellMs; dt += cadence) {
      const delay = base + dt - performance.now()
      if (delay > 0) await sleep(delay)
      assert.ok(performance.now() - base - dt < cadence, 'hidden sampler fell behind')
      checkSlot()
      const sample = await read('sample')
      phase.samples.push(sample)
      assert.ok(sample.unlocked && sample.hidden && !sample.active, 'app no longer hidden or screen locked')
    }
  } catch (error) {
    errors.push(error)
  } finally {
    // Even a timeout in the action itself may mean Hide was delivered.
    // Every retry is bound again to the original process inside AppKit.
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        await read('restore')
        phase.restoredAt = (await confirm(false)).at
        break
      } catch (error) {
        errors.push(error)
      }
    }
  }
  if (errors.length) {
    phase.errors = errors.map(String)
    throw new AggregateError(errors, phase.errors.join(' / '))
  }
}

export function hiddenSummary(pairs, summarize) {
  return summarize(
    pairs.map(({ number, tauri, gpui }) => {
      const select = (r) => (r?.status === 'measured' ? r.hidden?.report : undefined)
      return { number, tauri: select(tauri), gpui: select(gpui) }
    })
  )
}
