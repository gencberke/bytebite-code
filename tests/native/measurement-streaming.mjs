/**
 * GEN-62 streaming: frame times while the same text streams into a Session of
 * 2,000 items as many small or as few large fragments, and a renderer whose
 * event consumer is delayed until the engine broadcast overflows, then
 * reconnects.
 */
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { until } from './codex-app.mjs'
import { MeasuredApp, lockMetrics, slowestLockSites } from './measurement-app.mjs'
import { applyMeasuredAppearance } from './measurement-appearance.mjs'
import { measureRendererPhase } from './measurement-renderer-phase.mjs'
import { macCounters } from './measurement-macos.mjs'
import { armWatch, composerReady, startFrames, stopFrames, watched } from './measurement-page.mjs'

/** Equal total text; the scripted peer cuts it into these fragments. */
export const STREAM_SHAPES = {
  small: { totalBytes: 256 * 1024, fragments: 4096, perTick: 10 },
  large: { totalBytes: 256 * 1024, fragments: 16, perTick: 1, intervalMs: 250 }
}
/** Far more events than the engine broadcast holds (256), so a paused consumer lags. */
export const RECONNECT_STREAM = { totalBytes: 64 * 1024, fragments: 2048, perTick: 8 }
/** The scripted peer's first agent-message delta, before the measured text. */
const FIRST_CHUNK = 'Codex peer is working.'

const compact = (text) => text.replace(/\s+/g, '')

async function streamingApp({ service, binary, root, fixtures, id, spec, store }) {
  const app = new MeasuredApp({
    service,
    binary,
    root,
    id,
    scenario: 'measure-stream',
    workspace: await fixtures.workspace()
  })
  await mkdir(app.control, { recursive: true })
  await writeFile(join(app.control, 'measure-stream.json'), JSON.stringify(spec))
  // Fragments wait until the measurement is ready to observe them.
  await writeFile(join(app.control, 'measure-hold'), 'hold\n')
  if (store) {
    await app.useStore(store.directory)
    await app.allowResume(store.summary.sessions)
  }
  return app
}

async function sendAndShow(app, text) {
  await composerReady(app.browser)
  const before = (await app.browser.$$('[data-turn-status]')).length
  await app.browser.$('textarea[aria-label="Message"]').setValue(text)
  await app.browser.$('button[aria-label="Send"]').click()
  await until(
    async () =>
      (await app.browser.$$('[data-turn-status]')).length > before && (await app.latestStatus()) === 'working',
    'the new Turn is working'
  )
}

// A working Turn can precede both creation and completion of the peer's write.
function replySource(app, spec) {
  return until(async () => {
    const bytes = await readFile(join(app.control, 'measure-stream-text.txt'))
    return bytes.length === spec.totalBytes && bytes.toString('utf8')
  }, 'the complete scripted reply source is ready')
}

function finalReplyShown(lastParagraph) {
  const turn = [...document.querySelectorAll('[data-turn-status]')].at(-1)
  const reply = [...(turn?.querySelectorAll('[data-slot="assistant-message"]') ?? [])].at(-1)
  return (
    turn?.dataset.turnStatus === 'completed' &&
    reply?.querySelector('button[aria-label="Copy reply"]') &&
    reply.querySelector('[data-slot="chat-markdown"] > :last-child')?.textContent === lastParagraph
  )
}

export async function streamShape({ service, binary, root, fixtures, index }) {
  const store = await fixtures.store('stream2000')
  const metrics = {}
  const raw = {}
  for (const [shape, spec] of Object.entries(STREAM_SHAPES)) {
    const app = await streamingApp({ service, binary, root, fixtures, id: `stream-${shape}-${index}`, spec, store })
    let frames
    let phase
    let appearance
    const sampler = process.env.BYTEBITE_CODE_MEASURE_TRANSLUCENCY
      ? await macCounters(await fixtures.workspace())
      : undefined
    await app.measure(async () => {
      if (sampler) appearance = await applyMeasuredAppearance(app)
      await app.browser.$('[data-session-row-id] [role="button"]').click()
      await until(async () => (await app.browser.$$('[data-turn-status]')).length > 0, 'the 2,000-item Session shows')
      await sendAndShow(app, `Measured ${shape} fragments`)
      const source = await replySource(app, spec)
      const lastParagraph = source.trimEnd().split('\n\n').at(-1).trim()
      const stream = async () => {
        await startFrames(app.browser, { sampleLiveReply: true })
        await rm(join(app.control, 'measure-hold'))
        await app.waitForPeer('measure-stream-emitted')
        await app.gate('continue')
        await until(
          () => app.browser.execute(finalReplyShown, lastParagraph),
          'the completed Turn shows its final paragraph and Copy',
          60000
        )
        await app.browser.executeAsync((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())))
        frames = await stopFrames(app.browser)
      }
      if (sampler) phase = await measureRendererPhase(app, sampler, stream)
      else await stream()
    })
    const key = (name) => `stream.${shape}.${name}`
    const set = (name, value) => {
      if (Number.isFinite(value)) metrics[key(name)] = value
    }
    set('longestFrameMs', frames.longestFrameMs)
    set('framesOver50Ms', frames.framesOver50Ms)
    set('medianFrameMs', frames.medianFrameMs)
    set('frames', frames.frames)
    set('durationMs', frames.stoppedAt - frames.startedAt)
    set('historyItems', store.summary.items)
    set('maxDrawnRows', frames.maxDrawnRows)
    set('lastDrawnRows', frames.last?.drawnRows)
    set('maxLiveReplyChars', Math.max(0, ...frames.counts.map((sample) => sample.liveReplyChars)))
    set('maxResidentEntries', frames.maxResidentEntries)
    set('maxResidentBytes', frames.maxResidentBytes)
    for (const [name, value] of Object.entries(lockMetrics(app.aggregates))) metrics[key(name)] = value
    if (phase) {
      for (const [name, value] of Object.entries(phase)) set(name === 'durationMs' ? 'resourceDurationMs' : name, value)
    }
    raw[shape] = {
      appearance,
      resourceSamples: phase?.samples,
      spec,
      frames,
      frameEnd: 'final paragraph and Copy, plus two animation frames',
      slowestLockSites: slowestLockSites(app.aggregates)
    }
  }
  const lock = {}
  for (const name of [
    'lock.holdP99Ms',
    'lock.holdMaxMs',
    'lock.waitP99Ms',
    'lock.waitMaxMs',
    'commit.p99Ms',
    'commit.maxMs'
  ])
    lock[name] = Math.max(...Object.keys(STREAM_SHAPES).map((shape) => metrics[`stream.${shape}.${name}`] ?? 0))
  return { metrics: { ...metrics, ...lock }, raw }
}

// The message body only: a completed reply also shows controls such as Copy.
const lastAssistantMatches = (expected) => {
  const bodies = document.querySelectorAll('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
  const text = bodies[bodies.length - 1]?.textContent ?? ''
  return text.length >= expected.length && text.replace(/\s+/g, '') === expected
}

export async function reconnect({ service, binary, root, fixtures, index }) {
  const app = await streamingApp({
    service,
    binary,
    root,
    fixtures,
    id: `reconnect-${index}`,
    spec: RECONNECT_STREAM
  })
  const timing = {}
  let finalText
  let expected
  await app.measure(async () => {
    await sendAndShow(app, 'Measured renderer reconnect')
    expected = compact(FIRST_CHUNK + (await replySource(app, RECONNECT_STREAM)))
    await writeFile(join(app.control, 'pause-renderer-events'), 'pause\n')
    await rm(join(app.control, 'measure-hold'))
    await until(
      () =>
        readFile(join(app.control, 'renderer-paused'), 'utf8').then(
          (text) => text.includes('paused'),
          () => false
        ),
      'host receiver paused'
    )
    await app.waitForPeer('measure-stream-emitted')
    await armWatch(app.browser, 'reconnect-content', lastAssistantMatches, [expected], { coalesce: true })
    timing.unpauseAt = Date.now()
    await rm(join(app.control, 'pause-renderer-events'))
    timing.content = await watched(app.browser, 'reconnect-content', 60000)
    await app.gate('continue')
    await until(async () => (await app.latestStatus()) === 'completed', 'the reconnected Turn completes', 60000)
    finalText = await app.browser.execute(() => {
      const bodies = document.querySelectorAll('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
      return bodies[bodies.length - 1]?.textContent ?? ''
    })
  })
  const resyncs = await readFile(join(app.control, 'renderer-resync.jsonl'), 'utf8').then(
    (text) => text.trim().split('\n').filter(Boolean).map(JSON.parse),
    () => []
  )
  const connects = app.probe.reads.filter((read) => read.command === 'connect' && read.sentAt >= timing.unpauseAt)
  const metrics = {
    'reconnect.unpauseToConnectMs': connects[0] ? connects[0].respondedAt - timing.unpauseAt : undefined,
    'reconnect.unpauseToContentMs': timing.content.shownAt - timing.unpauseAt,
    'reconnect.resyncCount': resyncs.length,
    'reconnect.connectCount': connects.length,
    'reconnect.droppedEvents': resyncs.reduce((total, entry) => total + entry.dropped, 0),
    'reconnect.exactFinalContent': compact(finalText) === expected ? 1 : 0,
    ...lockMetrics(app.aggregates)
  }
  for (const [name, value] of Object.entries(metrics)) if (!Number.isFinite(value)) delete metrics[name]
  return {
    metrics,
    raw: {
      spec: RECONNECT_STREAM,
      timing,
      resyncs,
      connects,
      expectedCompactLength: expected.length,
      finalCompactLength: compact(finalText).length,
      slowestLockSites: slowestLockSites(app.aggregates)
    }
  }
}
