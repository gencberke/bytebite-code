import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { until } from './codex-app.mjs'
import { measureRendererPhase } from './measurement-renderer-phase.mjs'
import { macCounters } from './measurement-macos.mjs'
import { MeasuredApp } from './measurement-app.mjs'
import { appearanceEnvironment, applyMeasuredAppearance } from './measurement-appearance.mjs'
import { composerReady, startFrames, stopFrames } from './measurement-page.mjs'

// A reproducible tool-free answer. A local UTF-8 fixture can replay an observed reply
// on both builds without contacting a provider or putting user history in the repo.
const stock = Array.from(
  { length: 31 },
  (_, i) => `### Check ${i + 1}\n\n- Keep the **answer** ✓, its timing and the current scroll position.\n`
).join('\n')

async function observeAnimations(browser) {
  return browser.execute(() =>
    document
      .getAnimations()
      .filter((animation) => animation.playState === 'running')
      .map((animation) => ({
        name: animation.animationName ?? animation.transitionProperty ?? animation.constructor.name,
        target: animation.effect?.target?.getAttribute?.('data-slot') ?? animation.effect?.target?.tagName ?? null
      }))
  )
}

// Keep settlement gated until we have sampled dismissal and the following frames.
async function measureSettingsReturn(browser) {
  await browser.execute(() => {
    const close = document.querySelector('button[aria-label="Close settings"]')
    close.addEventListener(
      'click',
      () => {
        const start = performance.now()
        // No geometry reads here. Observe the commit separately from WebKit's next frame.
        let removedAtMs = null
        const removal = new MutationObserver(() => {
          if (close.isConnected) return
          removedAtMs = performance.now() - start
          removal.disconnect()
        })
        removal.observe(document.body, { childList: true, subtree: true })
        let last = window.__measureFrames.last
        const gaps = []
        const sample = (time) => {
          gaps.push(time - last)
          last = time
          if (gaps.length === 1) {
            removal.disconnect()
            window.__settingsReturn = {
              removedAtMs,
              firstFrameMs: performance.now() - start,
              firstReply: document.querySelector('[data-slot="assistant-message"] [data-slot="chat-markdown"]')
                ?.textContent,
              modalGone: !document.querySelector('button[aria-label="Close settings"]')
            }
          }
          if (gaps.length < 4) requestAnimationFrame(sample)
          else window.__settingsReturn.gaps = gaps
        }
        requestAnimationFrame(sample)
      },
      { capture: true, once: true }
    )
  })
  await browser.$('button[aria-label="Close settings"]').click()
  await until(() => browser.execute(() => !!window.__settingsReturn?.gaps), 'four frames after Settings closes')
  return browser.execute(() => window.__settingsReturn)
}

export async function shortReply({ service, binary, root, fixtures, index }, settings) {
  const covered = settings === 'during'
  // GEN-228: `BYTEBITE_CODE_MEASURE_FRAMES=none` skips the frame recorder, whose
  // requestAnimationFrame loop asks for a rendering update on every frame.
  const framesSwitch = process.env.BYTEBITE_CODE_MEASURE_FRAMES
  if (framesSwitch !== undefined && framesSwitch !== 'none')
    throw new Error(`BYTEBITE_CODE_MEASURE_FRAMES accepts only 'none', not '${framesSwitch}'`)
  const recordFrames = framesSwitch === undefined
  const workingSecondsRaw = process.env.BYTEBITE_CODE_MEASURE_WORKING_SECONDS
  const workingSeconds = workingSecondsRaw === undefined ? 0 : Number(workingSecondsRaw)
  if (!Number.isFinite(workingSeconds) || workingSeconds < 0 || workingSeconds > 120)
    throw new Error(`BYTEBITE_CODE_MEASURE_WORKING_SECONDS must be 0 to 120, not '${workingSecondsRaw}'`)
  const text = process.env.BYTEBITE_CODE_MEASURE_REPLY
    ? await readFile(process.env.BYTEBITE_CODE_MEASURE_REPLY, 'utf8')
    : stock
  assert.ok(text.length > 0 && Buffer.byteLength(text) <= 64 * 1024 && !text.includes('\0'), 'bounded UTF-8 reply')
  const workspace = await fixtures.workspace()
  const sampleCounters = await macCounters(workspace)
  const app = new MeasuredApp({
    service,
    binary,
    root,
    fixtures,
    id: `short-reply-${index}`,
    scenario: 'measure-reply',
    workspace
  })
  Object.assign(app.environment, appearanceEnvironment())
  const spec = { reply: text, fragments: 200, perTick: 2, intervalMs: 100 }
  await mkdir(app.control, { recursive: true })
  await writeFile(join(app.control, 'measure-stream.json'), JSON.stringify(spec))
  await writeFile(join(app.control, 'measure-hold'), 'hold')
  const raw = {
    covered,
    settings,
    sha256: createHash('sha256').update(text).digest('hex'),
    bytes: Buffer.byteLength(text),
    targetFragmentBytes: Math.ceil(Buffer.byteLength(text) / spec.fragments),
    perTick: spec.perTick,
    intervalMs: spec.intervalMs
  }
  await app.measure(async () => {
    const browser = app.browser
    await composerReady(browser)
    raw.appearance = await applyMeasuredAppearance(app)
    // Let a Settings visit finish closing before the idle sample.
    if (raw.appearance.requested.translucency || raw.appearance.requested.motion || raw.appearance.requested.mode)
      await sleep(3000)
    let idleAnimations = []
    raw.idle = await measureRendererPhase(app, sampleCounters, async () => {
      await sleep(1000)
      idleAnimations = await observeAnimations(browser)
      await sleep(1500)
    })
    raw.idle.animations = idleAnimations
    raw.idle.runningAnimations = idleAnimations.length
    await browser.$('textarea[aria-label="Message"]').setValue('Replay the measured short reply')
    await browser.$('button[aria-label="Send"]').click()
    await until(async () => (await app.latestStatus()) === 'working', 'the short Turn is working')
    const openSettings = async () => {
      await browser.$('button[aria-label="Settings"]').click()
      await browser.$('button[aria-label="Close settings"]').waitForDisplayed()
    }
    if (covered) await openSettings()
    if (workingSeconds > 0) {
      let workingAnimations = []
      raw.working = await measureRendererPhase(app, sampleCounters, async () => {
        await sleep(Math.min(1500, workingSeconds * 1000))
        workingAnimations = await observeAnimations(browser)
        const remaining = workingSeconds * 1000 - 1500
        if (remaining > 0) await sleep(remaining)
      })
      raw.working.animations = workingAnimations
      raw.working.runningAnimations = workingAnimations.length
    }
    const streamStartedAt = Date.now()
    if (recordFrames) await startFrames(browser)
    let streamAnimations = []
    raw.stream = await measureRendererPhase(app, sampleCounters, async () => {
      await rm(join(app.control, 'measure-hold'))
      await sleep(2000)
      streamAnimations = await observeAnimations(browser)
      await app.waitForPeer('measure-stream-emitted')
      if (settings) {
        let readyReply
        if (settings === 'after') {
          // Compare the same modal on a still-working Turn. Validate that the
          // visible text had caught up before opening, with no continuous poll.
          await sleep(1200)
          readyReply = await browser.execute(
            () => document.querySelector('[data-slot="assistant-message"] [data-slot="chat-markdown"]')?.textContent
          )
          assert.ok(readyReply, 'the control has a visible reply')
          await openSettings()
          await sleep(1000)
        }
        if (!recordFrames) {
          // Keep the stream passive. Collect just a lead-in frame and the dismissal interval.
          await startFrames(browser)
          await browser.executeAsync((done) => requestAnimationFrame(() => done()))
        }
        raw.settingsReturn = await measureSettingsReturn(browser)
        if (!recordFrames) await stopFrames(browser)
        if (settings === 'after') assert.equal(raw.settingsReturn.firstReply, readyReply, 'no reply catch-up')
      }
      await app.gate('continue')
      await until(
        () =>
          browser.execute(
            () => document.querySelector('[data-turn-status="completed"] button[aria-label="Copy reply"]') !== null
          ),
        'completed reply and Copy are visible'
      )
    })
    raw.stream.animations = streamAnimations
    raw.stream.runningAnimations = streamAnimations.length
    if (settings) {
      const settled = await browser.execute(
        () => document.querySelector('[data-slot="assistant-message"] [data-slot="chat-markdown"]')?.textContent
      )
      assert.ok(raw.settingsReturn.modalGone && settled !== undefined)
      assert.equal(
        raw.settingsReturn.firstReply,
        settled,
        'the first uncovered frame already contains the complete reply'
      )
      delete raw.settingsReturn.firstReply
    }
    if (recordFrames) {
      raw.frames = await stopFrames(browser)
      assert.ok(raw.frames.frames > 0 && raw.frames.visibility === 'visible', 'visible replay produced frames')
    } else {
      raw.frames = { recorded: false, startedAt: streamStartedAt, stoppedAt: Date.now(), longestFrameMs: null }
    }
    raw.sceneCanvas = await browser.execute(() => !!document.querySelector('canvas[data-slot="scene-backdrop"]'))
    raw.motion = await browser.execute(() => document.documentElement.dataset.motion ?? null)
    raw.settled = await measureRendererPhase(app, sampleCounters, () => sleep(2500))
    // Exercise the actual Copy handler without modifying the user's system clipboard.
    const copied = await browser.executeAsync((done) => {
      const clipboard = navigator.clipboard
      Object.defineProperty(clipboard, 'writeText', {
        configurable: true,
        value: async (value) => {
          delete clipboard.writeText
          done(value)
        }
      })
      document.querySelector('[data-turn-status="completed"] button[aria-label="Copy reply"]').click()
    })
    assert.equal(copied, text, 'the rendered final reply supplies the exact Markdown to Copy')
  })
  const query =
    "SELECT content FROM paging_text_parts WHERE text_id = (SELECT x.id FROM paging_texts x JOIN paging_turns t ON t.final_item_id = x.owner_id WHERE x.field = 'text' LIMIT 1) ORDER BY position"
  const rows = JSON.parse(
    execFileSync('/usr/bin/sqlite3', ['-readonly', '-json', join(app.dataDir, 'history.sqlite3'), query], {
      encoding: 'utf8'
    })
  )
  assert.equal(rows.map(({ content }) => content).join(''), text)
  const metrics = recordFrames ? { 'reply.longestFrameMs': raw.frames.longestFrameMs } : {}
  if (settings) {
    if (raw.settingsReturn.removedAtMs != null) metrics['reply.settingsRemovedMs'] = raw.settingsReturn.removedAtMs
    metrics['reply.settingsFirstFrameMs'] = raw.settingsReturn.firstFrameMs
    metrics['reply.settingsLongestFrameMs'] = Math.max(...raw.settingsReturn.gaps)
  }
  const phaseKeys = workingSeconds > 0 ? ['idle', 'working', 'stream', 'settled'] : ['idle', 'stream', 'settled']
  for (const key of phaseKeys) {
    for (const name of [
      'durationMs',
      'hostCpuMs',
      'webContentCpuMs',
      'webContentPeakRssBytes',
      'deviceGpuMedianPercent',
      'deviceGpuPeakPercent',
      'deviceBatteryMedianWatts',
      'deviceEnergyJ',
      'deviceMeanWatts',
      'hostPeakFootprintBytes',
      'hostCpuMsPerSec',
      'webContentCpuMsPerSec',
      'hostIdleWakeupsPerSec',
      'webContentIdleWakeupsPerSec',
      'hostEnergyJ',
      'webContentEnergyJ',
      'webContentPeakFootprintBytes',
      'runningAnimations'
    ]) {
      const value = raw[key]?.[name]
      if (Number.isFinite(value)) metrics[`reply.${key}.${name}`] = value
    }
  }
  const streamSamples = raw.stream.samples
  for (const role of ['host', 'webContent']) {
    const first = streamSamples[0].counters[role]
    const last = streamSamples.at(-1).counters[role]
    if (first?.energyNj > 0 && last?.energyNj > first.energyNj)
      metrics[`reply.stream.${role}EnergyJ`] = (last.energyNj - first.energyNj) / 1e9
    const sizes = streamSamples.flatMap((sample) => sample.counters[role]?.footprintBytes ?? [])
    if (sizes.length) metrics[`reply.stream.${role}PeakFootprintBytes`] = Math.max(...sizes)
  }
  return { metrics, raw }
}
