// Keep both desktop drivers on the same beta surfaces. Captures use real
// input, native menus and engine state in a disposable workspace.
import assert from 'node:assert/strict'

export function checkWelcome(trace) {
  const calls = trace.filter((e) => e.direction === 'out').map((e) => e.message.method)
  assert.ok(calls.includes('initialized'), 'missing scripted peer initialization')
  assert.ok(!calls.some((method) => method?.startsWith('turn/')), 'unexpected work on startup')
}

export const pages = [
  'General',
  'Appearance',
  'Sidebar',
  'Scene',
  'Notifications',
  'Remote access',
  'Sessions',
  'Transcript',
  'Archive',
  'Providers',
  'Usage'
]

export const question = 'Acceptance flow'
// The peer stays working until Stop. Hold the same partial answer on screen
// regardless of how long a WebDriver or GPUI capture takes.
export const stream = { reply: ' The project is ready for review.', fragments: 1, perTick: 1 }
export const partial = 'Codex peer is working.' + stream.reply

const steps = []
const frames = {}
const click = (x, y) => steps.push({ op: 'click', x, y })
const wait = (state) => steps.push({ op: 'wait', state })
const key = (key) => steps.push({ op: 'key', key })
const shot = (name) => {
  frames[steps.length] = name
  steps.push({ op: 'capture' })
}
const resize = (width, height) => {
  steps.push({ op: 'resize', width, height })
  wait({ width, height })
}
const captureMenu = (id, name = 'menu-' + id) => {
  const state = id === 'search' ? { search: true, search_field: true } : id === 'detail' ? {} : { menu: id }
  if (id === 'detail') Object.assign(state, { details: true, details_ready: true })
  if (id === 'checkout') state.workspace_ready = true
  wait(state)
  shot(name)
  key('escape')
  wait({ menu: null, search: false, details: false })
}

wait({ online: true, onboarding: false, model_ready: true, editor: true, sessions: 0 })
resize(1280, 850)
shot('welcome')
// A startup failure can be investigated without driving the menus or sending a Turn.
export const welcome = { steps: [...steps], frames: { ...frames }, stream }
const menu = (id, x, y, name) => {
  click(x, y)
  captureMenu(id, name)
}
menu('permissions', 360, 568)
menu('model', 1180, 568)
menu('workspace', 862, 454, 'menu-project')
steps.push({ op: 'click_workspace' })
captureMenu('checkout', 'menu-workspace')
menu('environment', 780, 603)
menu('updates', 46, 832)
menu('usage', 208, 832)
menu('resources', 234, 832)
menu('awake', 260, 832)
menu('search', 258, 54)
click(580, 524)
steps.push({ op: 'text', text: question })
wait({ draft_bytes: 15 })
shot('typed')
key('enter')
wait({ sessions: 1, status: 'working', reply_bytes: Buffer.byteLength(partial), draft_bytes: 0 })
shot('working')
steps.push({ op: 'click_stop' })
wait({ status: 'interrupted', turns: 1 })
shot('interrupted')
menu('detail', 1228, 18, 'session-detail')
menu('session', 475, 18, 'session-actions')
click(1257, 18)
wait({ inspector: true, panel_kind: 'new', panel_loaded: true })
shot('inspector')
click(1257, 18)
wait({ inspector: false })
click(98, 168)
wait({ activity: true })
shot('activity')
click(36, 168)
wait({ activity: false })
click(20, 831)
const positions = [106, 140, 174, 208, 242, 276, 346, 380, 414, 484, 518]
for (const [index, label] of pages.entries()) {
  if (index) click(384, positions[index])
  wait({ settings_page: label })
  shot('settings-' + label.toLowerCase().replaceAll(' ', '-'))
}
key('escape')
wait({ settings: false })
resize(960, 700)
shot('narrow')
resize(1280, 850)
click(140, 126)
wait({ extensions: true })
shot('extensions')
export const screens = { steps, frames, stream }
