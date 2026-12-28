// Coordinates are client pixels at the beta's 1280 x 850 reference viewport.
// Wait for the underlying state, then use real painted controls and focus.
import assert from 'node:assert/strict'
import { screens } from './screens.mjs'

const wait = (state) => ({ op: 'wait', state })
const click = (x, y) => ({ op: 'click', x, y })
const capture = { op: 'capture' }
const side = (text, submit = false) => ({ op: 'input', target: 'side', text, submit })
const close = click(1015, 18)
const undo = click(1214, 80)
const question = 'Acceptance flow'
const panel = (kind) => wait({ panel_kind: kind, panel_loaded: true })

function openSide(active) {
  return [
    wait({ online: true, model_ready: true, onboarding: false, editor: true }),
    { op: 'resize', width: 1280, height: 850 },
    wait({ width: 1280, height: 850 }),
    { op: 'text', text: question },
    { op: 'key', key: 'enter' },
    wait(
      active
        ? { sessions: 1, status: 'working', reply_bytes: 67, draft_bytes: 0 }
        : { status: 'completed', reply: true, turns: 1, draft_bytes: 0 }
    ),
    { op: 'action', action: 'toggle_panel' },
    panel('changes'),
    click(932, 18),
    panel('new'),
    click(906, 525),
    wait({ side_chat: true, side_editor: true, side_loaded: false }),
    capture
  ]
}

const pages = (open, expanded = false) => ({
  hosts: Number(open),
  children: Number(open),
  shown: Number(open),
  ready: Number(open),
  failed: 0,
  reading: 0,
  recovery_notes: 0,
  expanded
})
const visibleCard = wait({ pages: pages(true) })
const empty = pages(false)

function importSession(settled) {
  const tab = { op: 'key', key: 'tab' }
  const activate = { op: 'key', key: 'space' }
  return {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'add_project' },
      wait({ project_selected: true, projects: 1, target_blocked: false }),
      { op: 'sample_history', settled },
      capture,
      click(710, 618),
      wait({ import: [1, false, false] }),
      capture,
      tab,
      activate,
      wait({ import: [1, true, false] }),
      capture,
      tab,
      tab,
      tab,
      activate,
      wait({ import: [1, true, true], sessions: 0 }),
      capture,
      tab,
      tab,
      activate,
      wait({ import: null, sessions: 1, history: true, read_only: !settled, editor: settled, fault: false }),
      capture
    ]
  }
}

export const journeys = {
  screens,
  'import-session': importSession(true),
  'import-read-only': importSession(false),
  attachments: {
    reply: 'Scripted answer.',
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      // A dialog that takes over a drag must invalidate that gesture permanently.
      { op: 'files', gesture: 'enter' },
      wait({ file_drag: true }),
      { op: 'action', action: 'settings' },
      wait({ settings: true, file_drag: false }),
      { op: 'action', action: 'close_tab' },
      wait({ settings: false, editor: true }),
      { op: 'files', gesture: 'drop' },
      wait({ draft_files: 0, preparing_files: false, file_drag: false }),
      { op: 'files', gesture: 'remove_sources' },
      // The last input before this drop is a keystroke. Do not synthesize a
      // mouse move that would conceal a keyboard-modality regression in GPUI.
      { op: 'text', text: question },
      { op: 'files', gesture: 'enter' },
      wait({ file_drag: true }),
      capture,
      { op: 'files', gesture: 'drop' },
      wait({ draft_files: 2, preparing_files: false, file_drag: false, editor: true }),
      { op: 'files', gesture: 'remove_sources' },
      capture,
      { op: 'paste_sample' },
      wait({ draft_files: 3, preparing_files: false, editor: true }),
      capture,
      { op: 'key', key: 'enter' },
      wait({ status: 'completed', reply: true, turns: 1, draft_files: 0 }),
      { op: 'sleep', ms: 470 },
      capture,
      click(890, 127),
      wait({ attachment_open: true, attachment_content: 'image' }),
      capture,
      { op: 'key', key: 'escape' },
      wait({ attachment_open: false }),
      click(716, 185),
      wait({ attachment_open: true, attachment_content: 'text' }),
      capture,
      { op: 'key', key: 'escape' },
      wait({ attachment_open: false }),
      click(1226, 18),
      wait({ menu: 'detail', details_ready: true, details_files: 3 }),
      capture
    ]
  },
  'live-card': {
    reply: 'Local chart\n\n[Report](report.html)',
    html: `<!doctype html><html><meta charset="utf-8">
      <style>body{font:18px system-ui;background:#18354b;color:#eef8fa}main{margin:30px}
      button{font:inherit;padding:8px 20px;border:0;background:#bfe5fc;color:#123;border-radius:9px}</style>
      <main><h2>Local preview</h2><p id="status">Opening…</p><button>Add one</button></main>
      <script>
        let n = 0
        function show(){document.querySelector('#status').textContent='Running locally · count '+n}
        document.querySelector('button').onclick=()=>{n++;show()}
        show()
      </script></html>`,
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, pages: empty }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: question },
      { op: 'key', key: 'enter' },
      wait({ status: 'completed', reply: true, turns: 1 }),
      visibleCard,
      capture,
      click(1127, 192),
      wait({ pages: pages(true, true) }),
      capture,
      click(1239, 34),
      visibleCard,
      capture,
      { op: 'action', action: 'new_tab' },
      wait({ session: false, pages: empty }),
      capture,
      { op: 'action', action: 'previous_tab' },
      wait({ session: true }),
      visibleCard,
      capture,
      { op: 'action', action: 'settings' },
      wait({ settings: true, pages: empty }),
      capture
    ]
  },
  'side-undo': {
    reply: 'Scripted answer.',
    steps: [
      ...openSide(false),
      side('Temporary question'),
      close,
      wait({ side_chat: false, side_undo: true }),
      undo,
      wait({ side_chat: true, side_editor: true }),
      capture,
      click(845, 18),
      panel('changes'),
      wait({ side_chat: false, inspector: true }),
      click(958, 18),
      wait({ side_chat: true, side_editor: true }),
      side(' after undo', true),
      wait({ side_status: 'completed', side_history: true, side_editor: true }),
      capture,
      close,
      wait({ side_chat: false, side_undo: true }),
      undo,
      wait({ side_chat: true, side_status: 'completed', side_history: true, side_editor: true }),
      capture
    ]
  },
  'main-stop': {
    unavailableMainHistory: true,
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: question },
      { op: 'key', key: 'enter' },
      { op: 'await_signal', name: 'provider-streaming' },
      wait({ sessions: 1, session: true, history: false, fault: true, status: 'working', draft_bytes: 0 }),
      capture,
      { op: 'click_stop' },
      wait({ sessions: 1, session: true, history: false, status: 'interrupted' }),
      capture
    ]
  },
  'side-stop': {
    unavailableSideHistory: true,
    steps: [
      ...openSide(true),
      side('Check side only', true),
      wait({ side_status: 'working', side_history: false, status: 'working', side_editor: true }),
      capture,
      close,
      wait({ side_confirm: true }),
      capture,
      click(951, 813),
      wait({ status: 'working', side_chat: false, side_undo: true }),
      capture,
      undo,
      wait({ side_chat: true, side_history: false, side_status: 'interrupted', status: 'working' }),
      capture,
      { op: 'click_stop' },
      wait({ status: 'interrupted', side_status: 'interrupted' }),
      capture
    ]
  }
}

// Provider traffic catches silent double submission, misplaced text and
// interrupts delivered to the wrong conversation even when the UI looks right.
export function checkDelivery(name, trace) {
  const calls = trace.filter((e) => e.direction === 'out').map((e) => e.message)
  const params = (method) => calls.filter((m) => m.method === method).map((m) => m.params)
  const starts = params('turn/start')
  const interrupts = params('turn/interrupt').map((p) => p.threadId)
  const ids = starts.map((p) => p.threadId)
  if (name === 'import-session' || name === 'import-read-only') {
    assert.equal(starts.length, 0, 'import must never start a provider turn')
    assert.equal(interrupts.length, 0, 'import must not interrupt another conversation')
    return 0
  }
  if (name === 'main' || Object.hasOwn(journeys, name)) {
    const hasSide = name === 'side-stop' || name === 'side-undo'
    assert.equal(starts.length, hasSide ? 2 : 1, 'unexpected number of provider dispatches')
    assert.ok(ids.every(Boolean) && new Set(ids).size === ids.length, 'conversation reused')
    assert.equal(starts[0].input[0].text, question)
    if (name === 'attachments') {
      const [, note, chart, image, paste] = starts[0].input
      assert.equal(starts[0].input.length, 5, 'unexpected or duplicated attachment')
      assert.match(note.text, /"Notes\.txt"/)
      assert.match(chart.text, /"Chart\.png"/)
      assert.equal(image.type, 'image')
      assert.match(image.url, /^data:image\/png;base64,/)
      assert.match(paste.text, /"pasted-text\.txt"/)
    }
    if (hasSide) {
      const request = starts[1].input.at(-1).text
      const expected = name === 'side-stop' ? 'Check side only' : 'Temporary question after undo'
      assert.ok(request.endsWith('\nSide request:\n' + expected), 'side draft was lost or duplicated')
      assert.equal(starts[1].cwd, starts[0].cwd)
      for (const field of ['approvalPolicy', 'sandboxPolicy', 'model', 'effort']) {
        assert.deepEqual(starts[1][field], starts[0][field], 'side request changed ' + field)
      }
    }
    if (name === 'main-stop') {
      const delta = trace.find((e) => e.direction === 'in' && e.message.method === 'item/agentMessage/delta')
      const target = delta?.message.params
      assert.ok(target?.turnId && target.threadId === ids[0], 'missing provider stream for the submitted turn')
      assert.deepEqual(
        params('turn/interrupt').map((p) => p.turnId),
        [target.turnId],
        'wrong provider turn'
      )
    }
    assert.deepEqual(
      interrupts,
      ['side-stop', 'main-stop', 'main', 'screens'].includes(name) ? [...ids].reverse() : [],
      'wrong interrupt target or duplicate'
    )
  }
  return starts.length
}
