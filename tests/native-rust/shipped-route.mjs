// What both shipped apps are asked to do. One schedule, one set of keys and one
// pointer path. Nothing here depends on which app is measured.
export const viewport = { width: 1280, height: 850 }

/** The only model and effort allowed, and the hard limits of a live run. */
export const live = { model: 'gpt-6-luna', effort: 'medium', turnsPerLaunch: 2, maxTurns: 8, turnMs: 90000 }

const every = (count, ms, event) => Array.from({ length: count }, (_, i) => ({ at: i * ms, ...event(i) }))
export const keys = (text, ms) => every(text.length, ms, (i) => ({ key: text[i] }))
export const command = (key, at = 0) => ({ at, key, command: true })
export const press = (key, at = 0) => ({ at, key })

// Outside the window, so an idle phase shows no hover state in either app.
export const park = [{ at: 0, x: -20, y: 425 }]
const draft = 'the measured draft grows one key at a time and is never sent to an agent by this script at all'
// 157 ms is no multiple of a display frame, so keys land all over the frame.
export const typing = keys(draft, 157)
export const clearDraft = [command('a'), press('delete', 200)]

// Down the session list, then across the conversation.
export const hover = every(160, 60, (i) =>
  i < 80 ? { x: 130, y: 170 + ((i * 13) % 560) } : { x: 420 + (i - 80) * 9, y: 200 + (((i - 80) * 17) % 420) }
)
// Six thousand pixels a second for six seconds, into older history and back.
export const scroll = [{ at: 0, x: 760, y: 360 }, ...every(120, 104, (i) => ({ wheel: i < 60 ? 600 : -600 }))].map(
  (event, i) => (i ? { ...event, at: event.at + 100 } : event)
)
export const sidebar = every(24, 500, () => ({ key: 'b', command: true }))
export const stop = [press('escape'), press('escape', 400)]

export const prompts = {
  finished: 'without using any tools write about three hundred words of plain prose on ocean tides',
  stopped: 'without using any tools write about two thousand words of plain prose on ocean tides'
}

// Every phase lasts the same time in both apps, except a reply that runs live.
export const lengths = {
  warmup: 12000,
  launch: 15000,
  newSession: 20000,
  typing: 17000,
  hover: 12000,
  scroll: 14000,
  sidebar: 14000,
  idle: 20000,
  unfocused: 20000,
  hidden: 20000,
  returned: 10000,
  afterReply: 20000,
  after60: 10000,
  stopAfter: 5000,
  afterStop: 20000
}
export const settleMs = 5000
export const limits = { backgroundPercent: 100 }
// Eighteen seconds of steady output from the scripted agent.
export const scriptedReply = { totalBytes: 1680, fragments: 240, perTick: 1, intervalMs: 75 }
// Twenty sessions of one hundred turns each: a list to hover and a long conversation.
export const store = { sessions: 20, turns: 100, items: 10, 'text-bytes': 2048, seed: 2 }
