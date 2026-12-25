/**
 * In-page probes for GEN-62 measurement runs. They observe the real WebView and
 * change nothing the app does: clicks are timed by a capture listener, commands
 * and reconnects by wrapping `window.fetch` (Tauri's IPC transport) without
 * altering requests or responses, screen changes by a MutationObserver, and
 * frames by requestAnimationFrame deltas. All times are epoch milliseconds
 * (`Date.now()`), the same clock as the host's `events.jsonl`.
 */
import { until } from './codex-app.mjs'

const IPC_COMMANDS = [
  'dispatch',
  'connect',
  'read_session_history',
  'read_turn_items',
  'read_history_text',
  'read_workspace_file'
]

/** Install the click, command and read probe once per page. */
export async function installProbe(browser) {
  await browser.execute((commands) => {
    if (window.__measure) return
    const probe = { clicks: [], commands: [], reads: [], watches: {} }
    window.__measure = probe
    document.addEventListener(
      'click',
      (event) => {
        const control = event.target.closest?.('button, [role="button"]')
        probe.clicks.push({
          at: Date.now(),
          label: control?.getAttribute('aria-label') ?? control?.textContent?.slice(0, 60)
        })
      },
      true
    )
    const urls = new Map(commands.map((name) => [window.__TAURI_INTERNALS__.convertFileSrc(name, 'ipc'), name]))
    const original = window.fetch
    window.fetch = async function (...args) {
      const name = urls.get(String(args[0]))
      const sentAt = Date.now()
      let command
      if (name === 'dispatch') {
        try {
          command = JSON.parse(args[1]?.body).command
        } catch {
          command = undefined
        }
      }
      const response = await original.apply(this, args)
      if (!name) return response
      const respondedAt = Date.now()
      if (name === 'dispatch') {
        let receipt
        try {
          receipt = await response.clone().json()
        } catch {
          receipt = undefined
        }
        probe.commands.push({
          kind: command?.kind,
          commandId: command?.commandId,
          sessionId: command?.sessionId,
          sentAt,
          respondedAt,
          accepted: receipt?.accepted,
          receiptSessionId: receipt?.sessionId,
          receiptTurnId: receipt?.turnId
        })
      } else {
        const bytes = Number(response.headers.get('content-length')) || undefined
        probe.reads.push({ command: name, sentAt, respondedAt, bytes })
      }
      return response
    }
  }, IPC_COMMANDS)
}

export const probeRecord = (browser) =>
  browser.execute(() => ({
    clicks: window.__measure.clicks.slice(),
    commands: window.__measure.commands.slice(),
    reads: window.__measure.reads.slice(),
    watches: { ...window.__measure.watches }
  }))

/**
 * Arm a screen watch before an action. `condition` is a self-contained function
 * serialized into the page; the watch records the first DOM mutation after
 * which it holds (`shownAt`) and the next animation frame (`frameAt`). An
 * expensive condition can be coalesced to one check per task (`coalesce`),
 * which adds at most a timer turn to `shownAt`.
 */
export async function armWatch(browser, name, condition, args = [], { coalesce = false } = {}) {
  const initiallyTrue = await browser.execute(
    `const condition = (${condition});
     const [name, args, coalesce] = arguments
     const watch = { armedAt: Date.now(), shownAt: null, frameAt: null, coalesced: coalesce }
     window.__measure.watches[name] = watch
     let scheduled = false
     const observed = () => {
       if (!coalesce) return check()
       if (scheduled) return
       scheduled = true
       setTimeout(() => { scheduled = false; check() }, 0)
     }
     const check = () => {
       if (watch.shownAt) return
       let holds = false
       try { holds = condition(...args) } catch { holds = false }
       if (!holds) return
       watch.shownAt = Date.now()
       observer.disconnect()
       requestAnimationFrame(() => { watch.frameAt = Date.now() })
     }
     const observer = new MutationObserver(observed)
     observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true })
     let holds = false
     try { holds = condition(...args) } catch { holds = false }
     return holds`,
    name,
    args,
    coalesce
  )
  if (initiallyTrue) throw new Error(`Screen watch ${name} already holds before its action`)
}

export async function watched(browser, name, timeout = 30000) {
  return until(
    () =>
      browser.execute(
        (name) => (window.__measure.watches[name]?.shownAt ? window.__measure.watches[name] : null),
        name
      ),
    `screen watch ${name}`,
    timeout
  )
}

/**
 * Start recording animation-frame deltas and, every 250 ms, the rows drawn and
 * the history resident in memory. WebKit has no Long Tasks API (checked at run
 * time and reported); a covered or hidden window delivers no frames.
 */
export async function startFrames(browser, { sampleLiveReply = false } = {}) {
  await browser.execute((sampleLiveReply) => {
    const record = {
      deltas: [],
      counts: [],
      last: null,
      running: true,
      startedAt: Date.now(),
      longtaskSupported: (globalThis.PerformanceObserver?.supportedEntryTypes ?? []).includes('longtask'),
      longtasks: []
    }
    window.__measureFrames = record
    const frame = (time) => {
      if (record.last !== null) record.deltas.push(time - record.last)
      record.last = time
      if (record.running) requestAnimationFrame(frame)
    }
    requestAnimationFrame(frame)
    const count = () => {
      const metrics = window.__BYTEBITE_CODE_HISTORY_METRICS__?.()
      let liveReplyChars
      if (sampleLiveReply) {
        const reply = document.querySelector(
          '[data-turn-status="working"] [data-slot="assistant-message"] [data-slot="chat-markdown"]'
        )
        liveReplyChars = 0
        if (reply) {
          // Count text already in the working Turn without building another copy of the answer.
          const walker = document.createTreeWalker(reply, NodeFilter.SHOW_TEXT)
          for (let node = walker.nextNode(); node; node = walker.nextNode()) liveReplyChars += node.length
        }
      }
      record.counts.push({
        liveReplyChars,
        at: Date.now(),
        drawnRows: document.querySelectorAll('[data-slot="history-scroll"] [data-item-id]').length,
        residentEntries: metrics?.entries,
        residentBytes: metrics?.bytes,
        residentTurns: metrics?.displayed?.turns,
        residentChildEntries: metrics?.displayed?.childEntries
      })
    }
    count()
    record.timer = setInterval(count, 250)
    if (record.longtaskSupported) {
      record.observer = new PerformanceObserver((list) => {
        for (const entry of list.getEntries()) record.longtasks.push(entry.duration)
      })
      record.observer.observe({ type: 'longtask' })
    }
  }, sampleLiveReply)
}

export async function stopFrames(browser) {
  const raw = await browser.execute(() => {
    const record = window.__measureFrames
    record.running = false
    clearInterval(record.timer)
    record.observer?.disconnect()
    delete window.__measureFrames
    return {
      startedAt: record.startedAt,
      stoppedAt: Date.now(),
      deltas: record.deltas,
      counts: record.counts,
      longtaskSupported: record.longtaskSupported,
      longtasks: record.longtasks,
      visibility: document.visibilityState,
      focused: document.hasFocus()
    }
  })
  const sorted = [...raw.deltas].sort((a, b) => a - b)
  const max = (key) => Math.max(0, ...raw.counts.map((c) => c[key] ?? 0))
  return {
    ...raw,
    frames: sorted.length,
    // No frames means the window was covered or hidden: unmeasured, not fast.
    longestFrameMs: sorted.length ? sorted.at(-1) : null,
    medianFrameMs: sorted.length ? sorted[Math.floor(sorted.length / 2)] : null,
    framesOver50Ms: sorted.filter((d) => d > 50).length,
    framesOver33Ms: sorted.filter((d) => d > 33.4).length,
    maxDrawnRows: max('drawnRows'),
    maxResidentEntries: max('residentEntries'),
    maxResidentBytes: max('residentBytes'),
    last: raw.counts.at(-1)
  }
}

/** Composer of the selected Session or new-session view accepts a message. */
export const composerReady = (browser) =>
  until(
    async () => {
      const message = browser.$('textarea[aria-label="Message"]')
      return (await message.isExisting()) && !(await message.getProperty('readOnly'))
    },
    'composer accepts a message',
    45000
  )
