// Coordinates are client pixels at the beta's 1280 x 850 reference viewport.
// Wait for the underlying state, then use real painted controls and focus.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { checkWelcome, question, screens, welcome } from './screens.mjs'

const wait = (state) => ({ op: 'wait', state })
const click = (x, y) => ({ op: 'click', x, y })
const pointer = (action, x, y) => ({ op: 'pointer', action, x, y })
const panelPointer = (action, tab) => ({ op: 'panel_pointer', action, tab })
const capture = { op: 'capture' }
const press = (key) => ({ op: 'key', key })
const switchList = (direction, list) => [
  press('left'),
  wait({ workspace_list: null }),
  press(direction),
  press('right'),
  wait({ workspace_list: list })
]
const side = (text, submit = false) => ({ op: 'input', target: 'side', text, submit })
const passage = 'Second streamed chunk.'
const opening = '> Explain this'
const followup = opening + ' in detail'
const sideNote = 'Keep this separate'
const close = click(1015, 18)
const undo = click(1214, 80)
const outputText = (letter) => (letter.repeat(63) + '\n').repeat(256)
// Split a line across the first boundary so line wrapping cannot move page 2.
const outputPages = [outputText('A').slice(0, -1) + 'A', ...[...'BCDEF'].map(outputText)]
const outputPage = (page, pages, text = outputPages[page - 1]) => ({
  op: 'wait_output',
  page,
  pages,
  sha256: createHash('sha256').update(text).digest('hex')
})
const hitOutput = (control) => ({ op: 'click_output', control })
const liveReply = (pages) =>
  wait({ status: 'working', history: true, reply_bytes: 512, live_reply_bytes: String(pages * 16384) })
// The first page links to an actual local file. A partial message must
// remain readable without mounting a web preview.
const replyHead = '[Report](report.html)'.padEnd(62) + '\n\n' + outputText('A').slice(64)
const replyBytes = 2 * 1024 * 1024 + 4
const longReply = () => replyHead + outputPages[1] + outputPages[2].repeat(126) + '🦈'
const copyReply = (parts) => {
  const hash = createHash('sha256')
  for (const part of parts) hash.update(part)
  return [wait({ copy_sha256: null }), hitOutput('reply_copy'), wait({ copy_sha256: hash.digest('hex') })]
}
const hitArchive = (control) => ({ op: 'click_archive', control })
const sidebar = (control) => ({ op: 'sidebar', control })
const archivedCommand = 'sh scripts/read-fixture.sh --write'
const archivedReply = '## Result\n\n- Saved locally\n\n```rust\nlet total = 42;\n```'
// A normal send settlement would consume this shared prefix.
const unsent = question + ' keep this unsent note'
const followUp = 'One more'
const coveredReply = 'Working on the local change. '.repeat(568).padEnd(16384, '.').slice(0, 16384)
const coveredBytes = Buffer.byteLength('Codex peer is working.' + coveredReply)
const queueText = 'Remove this follow up'
const savedQueueText = queueText + ' saved'

function sendWithFiles(deferred = false) {
  return [
    wait({ online: true, model_ready: true, onboarding: false, editor: true, sessions: 0 }),
    { op: 'resize', width: 1280, height: 850 },
    wait({ width: 1280, height: 850 }),
    { op: 'text', text: question },
    { op: 'files', gesture: 'enter' },
    wait({ file_drag: true }),
    ...(deferred ? [{ op: 'hold_intake' }] : []),
    { op: 'files', gesture: 'drop' },
    ...(deferred
      ? [
          wait({ preparing_files: true, editor: true }),
          press('enter'),
          wait({ waiting_for_files: true }),
          { op: 'release_intake' },
          wait({ preparing_files: false, draft_files: 0, sessions: 1 }),
          { op: 'files', gesture: 'remove_sources' }
        ]
      : [
          wait({ draft_files: 2, preparing_files: false, file_drag: false, editor: true }),
          { op: 'files', gesture: 'remove_sources' },
          press('enter')
        ])
  ]
}

const chooseSkill = (key) => [
  { op: 'text', text: '/fixture-review' },
  wait({ suggestions: true, selected_suggestion: 'fixture-review' }),
  press(key),
  wait({ suggestions: false, draft_skills: 1, draft_bytes: 0, editor: true })
]

function typedQuestion(withSkill = false) {
  return [
    wait({ online: true, model_ready: true, onboarding: false, editor: true }),
    { op: 'resize', width: 1280, height: 850 },
    wait({ width: 1280, height: 850 }),
    ...(withSkill ? chooseSkill('enter') : []),
    { op: 'text', text: question }
  ]
}

function completedSession(withSkill = false) {
  return [
    ...typedQuestion(withSkill),
    press('enter'),
    wait({ sessions: 1, status: 'completed', turns: 1, history: true, draft_bytes: 0 }),
    capture
  ]
}

// One reply exercises every block the transcript renders itself. The image
// target is absent on purpose: a missing picture must not hide the prose.
const replyFormats = [
  '## Release notes',
  'Read **bold**, _emphasis_, `inline code` and [the guide](https://example.com/guide).',
  '- First point\n- Second point\n  1. Nested step',
  '```rust\nfn total(items: &[u32]) -> u32 {\n    items.iter().sum()\n}\n```',
  '| Target | State |\n| :-- | --: |\n| Windows | 21 |\n| Debian | 110 |',
  '```math\n\\frac{a+b}{c} = \\sqrt{x}\n```',
  '```mermaid\nflowchart LR\n  Draft --> Review\n  Review --> Release\n```',
  '```mermaid\nflowchart LR\n  Draft --> [\n```',
  '![Missing](missing.png)',
  'End of the reply.'
].join('\n\n')

function replyTable() {
  // Each row must move as a whole. Keep both 10s stable, even when descending.
  const headers = ['Score', 'Report', 'Note', 'Branch', 'Build identifier', 'Environment', 'Owner', 'Artifact']
  const rows = [
    ['10', 'Alpha', 'ready, verified', 'feature/navigation-updates', '103', 'east', 'Core', 'a.zip'],
    ['2', 'Beta', '=1+2', 'main', '20261230-000000000104', 'west', 'Tools', 'b.zip'],
    ['10', 'Gamma', 'review', 'main', '105', 'integration-europe-central', 'UI', 'c.zip'],
    ['-3.5', 'Delta', 'retry', 'main', '106', 'test', 'Media', 'workspace-renderer-release.tar.gz']
  ]
  const source = [0, 1, 2, 3]
  const ascending = [3, 1, 0, 2]
  const descending = [0, 2, 1, 3]
  const markdown = (order) =>
    [
      headers,
      ['--:', ':--', ':--', ':--', ':--', ':--', ':--', ':--'],
      ...order.map((i) => {
        const [score, label, ...rest] = rows[i]
        return [score, '[' + label + '](reports/' + label + '.md)', ...rest]
      })
    ]
      .map((cells) => '| ' + cells.join(' | ') + ' |')
      .join('\n')
  // CSV has the displayed labels, quoted fields, a protected formula and CRLF.
  const csv = (order) =>
    [headers, ...order.map((i) => rows[i])]
      .map((cells) => cells.map((text) => '"' + (text === '=1+2' ? "'=1+2" : text) + '"').join(','))
      .join('\r\n')
  const copy = (control, text) => [
    hitOutput(control),
    wait({ dialog: control !== 'inline_markdown', copy_sha256: createHash('sha256').update(text).digest('hex') })
  ]
  return {
    // Use compact input so copying the raw reply cannot pass the Markdown check.
    reply: markdown(source).replaceAll(' |', '|').replaceAll('| ', '|'),
    steps: [
      ...completedSession().slice(0, -1),
      wait({ dialog: false, editor: true, copy_sha256: null }),
      capture,
      hitOutput('table_expand'),
      wait({ dialog: true }),
      hitOutput('table_sort'),
      ...copy('table_csv', csv(ascending)),
      ...copy('table_markdown', markdown(ascending)),
      capture,
      hitOutput('table_reset'),
      ...copy('table_csv', csv(source)),
      hitOutput('table_sort'),
      hitOutput('table_sort'),
      ...copy('table_csv', csv(descending)),
      capture,
      press('escape'),
      wait({ dialog: false, editor: true }),
      ...copy('inline_markdown', markdown(source)),
      capture
    ]
  }
}

function twoListedSessions() {
  return [
    ...completedSession().slice(0, -1),
    { op: 'action', action: 'new_session' },
    wait({ session: false, sessions: 1, editor: true }),
    { op: 'text', text: 'Second task' },
    press('enter'),
    wait({ sessions: 2, status: 'completed', turns: 1, draft_bytes: 0, editor: true }),
    // Distinguish the newer Session by its history, independent of generated titles.
    { op: 'text', text: 'Follow up' },
    press('enter'),
    wait({ sessions: 2, status: 'completed', turns: 2, draft_bytes: 0, editor: true }),
    press('session_down'),
    wait({ turns: 1, editor: true, draft_bytes: 0 })
  ]
}

const previewOf = (prompt) => createHash('sha256').update(prompt).update('\0Completed').digest('hex')

const afterSend = 'keep this note'

function lostFork(bind) {
  const status = bind ? 'completed' : 'failed'
  return {
    forkProbe: true,
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'focus_tab_actions' },
      wait({ tab_actions_focused: true }),
      press('menu_enter'),
      wait({ menu: 'session' }),
      { op: 'click_fork' },
      wait({ sessions: 2, menu: null, fork_bound: false, history: true, turns: 0, editor: true }),
      { op: 'mark', name: 'refuse-fork' },
      { op: 'await_signal', name: 'start-failure' },
      { op: 'lose_followup' },
      { op: 'text', text: 'A' },
      press('enter'),
      wait({ status: 'failed', turns: 1, fork_bound: false, delivery_uncertain: true, sending: false, editor: true }),
      { op: 'check_draft', text: 'A', pending_fork: true },
      capture,
      { op: 'mark', name: 'before-send' },
      ...(bind
        ? [
            { op: 'mark', name: 'allow-fork' },
            { op: 'await_signal', name: 'fork-ready' }
          ]
        : []),
      press('end'),
      press('backspace'),
      wait({ draft_bytes: 0 }),
      { op: 'text', text: 'B' },
      { op: 'hold_ordinary' },
      press('enter'),
      wait({ sending: true, checking_delivery: false, editor: true, turns: 1 }),
      // Re-enter the earlier words while B owns the in-flight command.
      press('end'),
      press('backspace'),
      wait({ sending: true, draft_bytes: 0 }),
      { op: 'text', text: 'A' },
      wait({ sending: true, draft_bytes: 1 }),
      { op: 'release_dispatch' },
      wait({ status, turns: 2, fork_bound: bind, sending: false, delivery_uncertain: true, queued: 0 }),
      { op: 'check_draft', text: 'A', pending_fork: true },
      capture,
      { op: 'click_check_delivery' },
      wait({ sending: false, delivery_uncertain: false, status, turns: 2, queued: 0 }),
      { op: 'check_draft', text: 'A' },
      capture
    ]
  }
}

function loseSend(alternate) {
  const gate = alternate ? 'end' : 'start'
  return [
    ...completedSession(),
    { op: 'mark', name: 'arm-followup' },
    { op: 'await_signal', name: 'hold-followup-' + gate },
    { op: 'lose_followup' },
    { op: 'text', text: followUp },
    { op: 'hold_ordinary' },
    press('enter'),
    wait({ sending: true, delivery_uncertain: false, turns: 1, queued: 0 }),
    capture,
    { op: 'release_dispatch' },
    ...(alternate ? [] : [{ op: 'await_signal', name: 'followup-received' }]),
    wait({
      session: true,
      turns: 2,
      queued: 0,
      status: 'working',
      distinct_modes: alternate,
      delivery_uncertain: true,
      sending: false,
      editor: true,
      fault: true
    })
  ]
}

function lostFollowup(alternate) {
  const gate = alternate ? 'end' : 'start'
  const suffix = ' ' + afterSend
  const working = { session: true, turns: 2, queued: 0, status: 'working', distinct_modes: alternate }
  return {
    reply: 'Completed',
    followupGate: gate,
    steps: [
      ...loseSend(alternate),
      press('end'),
      { op: 'text', text: suffix },
      wait({ ...working, draft_bytes: followUp.length + suffix.length, editor: true }),
      capture,
      { op: 'hold_ordinary' },
      press('modified_enter'),
      wait({ ...working, sending: true, draft_bytes: followUp.length + suffix.length }),
      capture,
      { op: 'release_dispatch' },
      ...(alternate ? [{ op: 'await_signal', name: 'followup-steered' }] : []),
      wait({ sending: false, turns: 2, status: 'working', queued: 0, draft_bytes: alternate ? 0 : afterSend.length }),
      ...(alternate ? [] : [{ op: 'check_draft', text: afterSend }]),
      { op: 'mark', name: 'finish-followup' },
      wait({ status: 'completed', turns: 2, queued: 0, sending: false, draft_bytes: alternate ? 0 : afterSend.length }),
      ...(alternate ? [] : [{ op: 'check_draft', text: afterSend }]),
      capture,
      ...(alternate
        ? [
            // Retype the original message after Steer has consumed that edit.
            // The Check delivery button must only retire the older receipt.
            { op: 'text', text: followUp },
            wait({ draft_bytes: followUp.length, delivery_uncertain: true }),
            { op: 'click_check_delivery' },
            wait({ delivery_uncertain: false, sending: false, turns: 2, queued: 0, draft_bytes: followUp.length }),
            { op: 'check_draft', text: followUp }
          ]
        : [])
    ]
  }
}

// A completed provider Turn must already exist before the extra words are
// typed. The editor is still New session because its receipt has not arrived.
function lateFirstReceipt(interrupted, composing = false) {
  const suffix = unsent.slice(question.length)
  const remaining = suffix.trimStart()
  const pending = { op: 'check_draft', new_session: true, text: unsent, pending_first: true }
  const admit = [
    { op: 'hold_first_receipt' },
    press('enter'),
    { op: 'wait_first_receipt' },
    wait({ session: false, sessions: 1, sending: true, editor: true })
  ]
  const settled = {
    session: true,
    sessions: 1,
    turns: 1,
    history: true,
    status: 'completed',
    sending: false,
    fault: false
  }
  const retained = interrupted ? remaining : remaining + (composing ? '!に' : '!')
  const finish = [
    ...(composing ? [press('preedit'), wait({ editor: true, composing: true, sending: true })] : []),
    { op: 'release_first_receipt' },
    ...(composing
      ? [
          wait({ composing: true, sending: true, delivery_deferred: true }),
          { op: 'action', action: 'settings' },
          wait({ settings: true, sending: false }),
          { op: 'action', action: 'close_tab' },
          wait({ editor: true, settings: false })
        ]
      : []),
    wait({ ...settled, draft_bytes: Buffer.byteLength(retained) }),
    { op: 'check_draft', text: retained }
  ]
  const fresh = wait({ online: true, session: false, sessions: 1, editor: true, sending: false })
  const empty = { op: 'check_draft', new_session: true, text: '' }
  return {
    reply: 'Completed',
    steps: [
      ...typedQuestion(),
      ...admit,
      { op: 'text', text: suffix },
      pending,
      // The interrupted run ends with the actual result still in the driver.
      // Exercise the final edit without waiting for its debounce before release.
      ...(interrupted ? [] : [{ op: 'text', text: '!' }, ...finish])
    ],
    reopen: interrupted
      ? [
          fresh,
          pending,
          // Explicitly retry. A second provider Turn is never acceptable.
          ...admit,
          ...finish,
          { op: 'action', action: 'new_tab' },
          fresh,
          empty,
          { op: 'action', action: 'previous_tab' },
          wait(settled),
          { op: 'check_draft', text: remaining }
        ]
      : [
          fresh,
          empty,
          wait({ sidebar: true, activity: false }),
          sidebar('activity'),
          wait({ activity: true }),
          sidebar('open'),
          wait(settled),
          { op: 'check_draft', text: retained }
        ]
  }
}

// Follow the published row while New still owns the pending first message.
// Never infer its identity from the title or from the number of rows.
function stopBeforeReceipt(locked, intake = false) {
  const suffix = unsent.slice(question.length)
  return {
    stopBeforeReceipt: true,
    steps: [
      ...typedQuestion(),
      { op: 'hold_first_receipt' },
      press('enter'),
      { op: 'wait_first_receipt', working: true },
      wait({ session: false, sessions: 1, sending: true, editor: true, sidebar: true, activity: false }),
      { op: 'text', text: suffix },
      { op: 'check_draft', new_session: true, text: unsent, pending_first: true },
      sidebar('activity'),
      wait({ activity: true, saved_activity: true }),
      { op: 'await_signal', name: 'provider-streaming' },
      ...(locked
        ? [
            { op: 'mark', name: 'begin-lock' },
            { op: 'await_signal', name: 'locked' }
          ]
        : []),
      sidebar('open'),
      wait({ session: true, sessions: 1, tabs: 2, status: 'working', stop_pending: false, read_only: locked }),
      ...(intake
        ? [
            wait({ editor: true, history: true, queued: 0 }),
            { op: 'text', text: queueText },
            press('enter'),
            wait({ queued: 1, queue_waiting: true, sending: false, draft_bytes: 0, editor: true }),
            { op: 'text', text: followUp },
            { op: 'hold_intake' },
            { op: 'files', gesture: 'enter' },
            wait({ file_drag: true }),
            { op: 'files', gesture: 'drop' },
            wait({ preparing_files: true, editor: true, draft_files: 0 }),
            press('enter'),
            wait({ waiting_for_files: true, queue_waiting: true, status: 'working', queued: 1 }),
            { op: 'click_remove_queued' },
            wait({ waiting_for_files: true, status: 'working', queued: 0 }),
            { op: 'release_intake' },
            wait({ preparing_files: false, status: 'working', queued: 0, sending: false, draft_files: 2 }),
            { op: 'files', gesture: 'remove_sources' },
            { op: 'check_draft', text: followUp, dropped_files: true }
          ]
        : []),
      capture,
      { op: 'click_stop' },
      wait({ status: 'interrupted', stop_pending: false }),
      capture,
      ...(locked
        ? [
            { op: 'mark', name: 'stopped' },
            { op: 'await_signal', name: 'writable' }
          ]
        : []),
      { op: 'release_first_receipt' },
      wait({
        session: true,
        tabs: 1,
        sessions: 1,
        status: 'interrupted',
        history: true,
        turns: 1,
        sending: false,
        read_only: false
      }),
      intake
        ? { op: 'check_draft', text: followUp + '\n\n' + suffix.trimStart(), dropped_files: true }
        : { op: 'check_draft', text: suffix.trimStart() },
      capture
    ]
  }
}

function disconnectedStop(alreadyPressed) {
  return [
    wait({ online: true, model_ready: true, onboarding: false, editor: true }),
    { op: 'resize', width: 1280, height: 850 },
    wait({ width: 1280, height: 850 }),
    { op: 'text', text: question },
    press('enter'),
    wait({ sessions: 1, status: 'working', history: true, reply_bytes: 67, draft_bytes: 0 }),
    capture,
    ...(alreadyPressed ? [{ op: 'hold_control' }, { op: 'click_stop' }, wait({ stop_pending: true })] : []),
    { op: 'subscription_gaps' },
    wait({ online: false, history: true, status: 'working', stop_pending: alreadyPressed, reply_bytes: 67 }),
    capture,
    { op: alreadyPressed ? 'release_dispatch' : 'click_stop' },
    wait({ online: true, history: true, status: 'interrupted', turns: 1, stop_pending: false }),
    capture
  ]
}

// An item of the menu in the header of a file, counted from its first or last one.
const fileAction = (focus, ...keys) => [{ op: focus }, press('space'), ...keys.map(press), press('popup_enter')]

const panel = (kind) => wait({ panel_kind: kind, panel_loaded: true })
const refreshFiles = () => click(1226, 54)
const crowdedTabs = ['Files', 'bravo.txt', 'baker.txt', 'alpha.txt', 'romero.txt']
// Otherwise the next file takes this one's tab.
const keepTab = (tab) => [
  wait({ panel_preview: tab }),
  panelPointer('context', tab),
  press('down'),
  press('popup_enter'),
  wait({ panel_preview: null })
]

function documentPage(file, page, expanded = false) {
  return {
    ...wait({
      panel_kind: 'file',
      panel_loaded: true,
      file_open: file,
      file_expanded: expanded,
      visible_document: [page, 2],
      turns: 1
    }),
    timeout_ms: 5000
  }
}

function cancelPageNumber(expanded) {
  return [
    { op: 'focus_document_number' },
    { op: 'input', target: 'document_number', text: '1', submit: false },
    { ...wait({ document_edit: '1', file_expanded: expanded }), timeout_ms: 1800 },
    press('escape'),
    wait({ document_edit: null, focus_rendered: true, stop_armed: false }),
    documentPage('Report.pdf', 2, expanded)
  ]
}

function readTwoPages(file) {
  return [
    { op: 'focus_new_panel' },
    press('space'),
    panel('new'),
    { op: 'focus_panel_search' },
    { op: 'input', target: 'panel_search', text: file.split('.')[0].toLowerCase(), submit: false },
    { op: 'input', target: 'panel_search', text: '', submit: true },
    documentPage(file, 1),
    capture,
    { op: 'focus_next_page' },
    press('space'),
    documentPage(file, 2),
    capture
  ]
}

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
    { op: 'focus_new_panel' },
    press('space'),
    panel('new'),
    click(880, 242),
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
const resizeExpandedReply = (width, covered) => [
  { op: 'resize', width, height: 850 },
  wait({ width, inspector: true, panes: 2, panel_covers_editor: covered, pages: pages(true, true) }),
  capture
]
const empty = pages(false)
const missingReport = { ...empty, failed: 1 }
const liveReport = `<!doctype html><html><meta charset="utf-8">
      <style>body{font:18px system-ui;background:#18354b;color:#eef8fa}main{margin:30px}
      button{font:inherit;padding:8px 20px;border:0;background:#bfe5fc;color:#123;border-radius:9px}</style>
      <main><h2>Local preview</h2><p id="status">Opening…</p><button>Add one</button></main>
      <script>
        let n = 0
        function show(){document.querySelector('#status').textContent='Running locally · count '+n}
        document.querySelector('button').onclick=()=>{n++;show()}
        show()
      </script></html>`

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

function retryMessage(withFiles, text) {
  const draft = { op: 'check_draft', text }
  const failed = { sessions: 1, history: true, turns: 1, status: 'failed', runtime_present: false, draft_files: 0 }
  return {
    // This peer reports a final sandbox failure, with no limit, on the first
    // attempt only. Its next ordinary turn waits for the continue marker.
    retry: true,
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, sessions: 0 }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: question },
      ...(withFiles
        ? [
            { op: 'files', gesture: 'enter' },
            wait({ file_drag: true }),
            { op: 'files', gesture: 'drop' },
            wait({ draft_files: 2, preparing_files: false, editor: true }),
            { op: 'files', gesture: 'remove_sources' }
          ]
        : []),
      { op: 'key', key: 'enter' },
      wait({ ...failed, draft_bytes: 0, editor: true }),
      ...(text ? [{ op: 'text', text }, wait({ draft_bytes: text.length })] : []),
      draft,
      // With an empty draft, Up normally restores this text immediately.
      // A pending retry must exclude recall and be cancelled on departure.
      ...(!text
        ? [
            { op: 'hold_message_copy' },
            { op: 'click_retry' },
            wait({ retry_preparing: true }),
            click(605, 780),
            wait({ retry_preparing: true, editor: true }),
            press('up'),
            draft
          ]
        : []),
      // Revisit the failed conversation before granting another dispatch.
      { op: 'action', action: 'new_tab' },
      wait({ session: false, tabs: 2 }),
      { op: 'action', action: 'previous_tab' },
      wait({ ...failed, draft_bytes: text.length, retry_preparing: false }),
      // The cancelled copy cannot send a message. If the model picker opens
      // during the next copy, reveal the refusal before another deliberate try.
      ...(!text
        ? [
            { op: 'release_message_copy' },
            { op: 'hold_message_copy' },
            { op: 'click_retry' },
            wait({ ...failed, retry_preparing: true, fault: false }),
            click(1100, 824),
            wait({ menu: 'model', retry_preparing: true }),
            { op: 'release_message_copy' },
            wait({ ...failed, retry_preparing: false, fault: true, menu: 'model' }),
            press('escape'),
            wait({ ...failed, menu: null, fault: true })
          ]
        : []),
      draft,
      capture,
      { op: 'click_retry' },
      wait({ sessions: 1, turns: 2, status: 'working', reply: true, fault: false }),
      draft,
      capture,
      { op: 'mark', name: 'release-retry' },
      wait({ sessions: 1, turns: 2, status: 'completed', runtime_present: false, reply: true }),
      draft,
      capture
    ]
  }
}

const hitQuestion = (control) => ({ op: 'click_question', control })
const promptState = (step, count, choice = 0, bytes = 0, editing = false, locked = false) =>
  wait({ question: { step, count, choices: choice ? [choice] : [], bytes, editing, locked } })

// Page one ends just before a UTF-8 scalar straddling the 16 KiB boundary.
const receiptPages = [
  ('Select a shape. '.repeat(3) + 'Select a shape.\n').repeat(256).trimEnd(),
  '🦈 Which shape should we use?'
]

const deniedCommand = ['review ' + 'x'.repeat(16376), '🦈 --do-not-run']

function approvalJourney(once) {
  const label = once ? 'Run once' : 'Decline'
  const hit = (control) => ({ op: 'click_approval', control })
  const pending = (approval) => wait({ sessions: 1, turns: 1, status: 'working', approval, fault: false })
  const settled = wait({
    sessions: 1,
    turns: 1,
    status: 'completed',
    approval: null,
    saved_approval: label,
    fault: false
  })
  return {
    approval: { label, decision: once ? 'accept' : 'decline', command: once ? undefined : deniedCommand.join('') },
    steps: [
      ...typedQuestion(),
      press('enter'),
      pending('open'),
      capture,
      ...(once ? [] : Array(3).fill({ op: 'scroll', x: 561, y: 490, delta: -2048 })),
      hit('details'),
      capture,
      hit('details'),
      hit(once ? 'once' : 'deny'),
      pending(label),
      // Probe both the locked alternative and the selected option's painted clock.
      hit(once ? 'deny' : 'once'),
      hit('clock'),
      pending(label),
      capture,
      { op: 'mark', name: 'reviewed-answer' },
      settled,
      capture
    ],
    reopen: [
      wait({ online: true, session: false, sessions: 1, sidebar: true, activity: false }),
      sidebar('activity'),
      wait({ activity: true }),
      sidebar('open'),
      settled,
      ...(once
        ? []
        : [
            hitOutput('activity'),
            hitOutput('receipt'),
            outputPage(1, 2, deniedCommand[0]),
            hitOutput('receipt_next'),
            outputPage(2, 2, deniedCommand[1]),
            settled
          ]),
      capture
    ]
  }
}

function reviewReceipt() {
  return [
    ...typedQuestion(),
    press('enter'),
    promptState(1, 2),
    hitQuestion('field'),
    { op: 'input', target: 'answer', text: 'Violet', submit: true },
    promptState(2, 2),
    hitQuestion({ choice: 1 }),
    promptState(2, 2, 2),
    hitQuestion('advance'),
    promptState(1, 2, 0, 6, false, true),
    { op: 'mark', name: 'reviewed-answer' },
    promptState(1, 1),
    hitQuestion({ choice: 1 }),
    promptState(1, 1, 2),
    // The new choice must survive reading the old prompt, still unsubmitted.
    hitOutput('receipt'),
    outputPage(1, 2, receiptPages[0]),
    promptState(1, 1, 2),
    capture,
    hitOutput('receipt_next'),
    {
      ...outputPage(2, 2, receiptPages[1]),
      // Inspect the same painted frame as the second page. The new answer
      // is still pending while both old answers appear with their labels.
      receipt: ['Codex question', '→ Color: Violet', '→ Shape: Square', receiptPages[1]].map((text) =>
        createHash('sha256').update(text).digest('hex')
      )
    },
    promptState(1, 1, 2),
    capture,
    hitQuestion('advance'),
    wait({ status: 'completed', sessions: 1, turns: 1, question: null, draft_bytes: 0, fault: false }),
    capture
  ]
}

function answerPair() {
  return [
    ...typedQuestion(),
    press('enter'),
    promptState(1, 2),
    capture,
    // A last answer cannot bypass a missing required step.
    hitQuestion({ step: 1 }),
    promptState(2, 2),
    hitQuestion({ choice: 0 }),
    promptState(2, 2, 1),
    hitQuestion('advance'),
    promptState(1, 2),
    hitQuestion({ choice: 0 }),
    promptState(2, 2, 1),
    hitQuestion({ step: 0 }),
    promptState(1, 2, 1),
    hitQuestion('field'),
    { op: 'input', target: 'answer', text: 'Violet' },
    promptState(1, 2, 0, 6, true),
    capture,
    // Move focus to the empty split, then close the original tab. Neither
    // transition may clear the answer or bind Enter to a stale editor.
    { op: 'action', action: 'split' },
    wait({ session: false, panes: 2, tabs: 2, question: null }),
    { op: 'action', action: 'previous_tab' },
    promptState(1, 2, 0, 6),
    { op: 'action', action: 'close_tab' },
    wait({ session: false, tabs: 1, question: null }),
    capture,
    click(100, 231),
    promptState(1, 2, 0, 6),
    wait({ editor: true }),
    { op: 'text', text: '/' },
    wait({ draft_bytes: 1, suggestions: true }),
    hitQuestion('field'),
    wait({ draft_bytes: 1, suggestions: false }),
    { op: 'input', target: 'answer', text: '', submit: true },
    promptState(2, 2, 1),
    hitQuestion('field'),
    { op: 'input', target: 'answer', text: 'Replace this' },
    promptState(2, 2, 0, 12, true),
    hitQuestion({ choice: 1 }),
    promptState(2, 2, 2),
    { op: 'check_draft', text: '/' },
    click(605, 780),
    wait({ editor: true }),
    press('backspace'),
    wait({ draft_bytes: 0 }),
    capture,
    { op: 'lose_answer' },
    hitQuestion('advance'),
    wait({ question_retry: true, status: 'working', sessions: 1, turns: 1 }),
    capture,
    hitQuestion('retry'),
    // Inspect the engine's accepted answer before the peer resolves it.
    promptState(1, 2, 0, 6, false, true),
    hitQuestion({ step: 1 }),
    promptState(2, 2, 2, 0, false, true),
    hitQuestion({ choice: 0 }),
    promptState(2, 2, 2, 0, false, true),
    capture,
    { op: 'mark', name: 'reviewed-answer' },
    promptState(1, 1),
    { op: 'resize', width: 800, height: 600 },
    wait({ width: 800, height: 600 }),
    capture,
    press('page_down'),
    capture,
    press('page_up'),
    press({ digit: 9 }),
    promptState(1, 1, 9),
    capture,
    press({ digit: 2 }),
    promptState(1, 1, 2),
    press('tab'),
    press('space'),
    promptState(1, 1, 1),
    press('tab'),
    press('space'),
    promptState(1, 1, 2),
    hitQuestion({ choice: 1 }),
    promptState(1, 1, 2),
    capture,
    hitQuestion('advance'),
    wait({ status: 'completed', sessions: 1, turns: 1, question: null, draft_bytes: 0, fault: false, editor: true }),
    capture
  ]
}

const idleActivity = {
  visible: true,
  sidebar: true,
  activity: true,
  idle_only: true,
  sessions: 1,
  session_read: true,
  status: 'completed',
  turns: 1
}

const listedReply = {
  visible: true,
  sidebar: true,
  activity: true,
  activity_current: true,
  sessions: 1,
  session: true,
  history: true,
  status: 'completed',
  turns: 1,
  final_reply_bytes: '9',
  archive_tab: false,
  archive_history: false,
  sending: false,
  menu: null
}

const undoOffered = {
  visible: true,
  sidebar: true,
  activity: true,
  sessions: 0,
  session: false,
  menu: null,
  archive_pending: false,
  archive_undo: true
}
const undoSettled = { archive_pending: false, archive_undo: false, fault: false }
const archiveToOffer = [
  sidebar('hover'),
  sidebar('session_menu'),
  wait({ menu: 'session' }),
  hitArchive('archive'),
  wait(undoOffered)
]

function removedOffline(closeTab) {
  return {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'text', text: unsent },
      { op: 'check_draft', text: unsent },
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      wait({ panel_saved: true }),
      ...(closeTab
        ? [
            { op: 'action', action: 'new_tab' },
            wait({ tabs: 2, session: false, editor: true }),
            { op: 'action', action: 'previous_tab' },
            wait({ session: true, editor: true, draft_bytes: unsent.length }),
            { op: 'action', action: 'close_tab' },
            wait({ tabs: 1, session: false, sessions: 1, editor: true })
          ]
        : []),
      { op: 'subscription_gaps' },
      wait({ online: false, sessions: 1, session: !closeTab }),
      { op: 'hold_reconnect' },
      { op: 'delete_during_gap' },
      { op: 'release_reconnect' },
      wait({ online: true, sessions: 0 }),
      { op: 'check_removed_session' },
      wait({ tabs: 1, session: false, editor: true, draft_bytes: 0, fault: false }),
      capture
    ]
  }
}

function openSettingsArchive() {
  return [
    ...completedSession(),
    click(475, 18),
    wait({ menu: 'session' }),
    hitArchive('archive'),
    wait({ sessions: 0, session: false, archive_pending: false, menu: null }),
    { op: 'action', action: 'settings' },
    wait({ settings_page: 'General' }),
    click(384, 414),
    wait({ settings_page: 'Archive', settings_archive: { reads: 1, rows: 1, settled: true, restore_focused: false } })
  ]
}

function offlineGrant(blockSave = false) {
  const action = (control) => [{ op: 'focus_access', control }, press('space')]
  const review = (managed, mode = null, removed = false, unsaved = false) =>
    wait({
      settings_page: 'Remote access',
      settings_access: { off: true, grants: removed ? 0 : 1, managed, pending: removed ? 1 : 0, review: mode, unsaved }
    })
  const confirm = (change, removed) => [
    ...(blockSave
      ? [
          { op: 'mark', name: 'block-' + change },
          { op: 'await_signal', name: change + '-blocked' }
        ]
      : []),
    ...action('confirm'),
    ...(blockSave
      ? [
          review(0, null, removed, true),
          capture,
          { op: 'check_quit_prompt', expected: true },
          ...(removed
            ? [
                press('escape'),
                wait({ settings: false, sessions: 0, editor: true }),
                { op: 'check_quit_prompt', expected: true },
                { op: 'action', action: 'settings' },
                review(0, null, true, true)
              ]
            : []),
          { op: 'mark', name: 'restore-' + change + '-file' },
          { op: 'await_signal', name: change + '-writable' },
          ...action('retry')
        ]
      : []),
    review(0, null, removed),
    ...(blockSave ? [{ op: 'check_quit_prompt', expected: false }] : [])
  ]
  return {
    steps: [
      wait({ online: true, editor: true, model_ready: true, sessions: 0 }),
      { op: 'action', action: 'settings' },
      wait({ settings_page: 'General' }),
      click(380, 276),
      review(1),
      capture,
      ...action('manage'),
      review(1, 'on'),
      ...action('toggle'),
      review(1, 'off'),
      capture,
      ...confirm('controls', false),
      ...action('revoke'),
      review(0, 'stop'),
      capture,
      ...action('cancel'),
      review(0),
      ...action('revoke'),
      review(0, 'stop'),
      ...confirm('access', true),
      { op: 'check_saved_access' },
      capture,
      press('escape'),
      wait({ settings: false, sessions: 0, editor: true })
    ]
  }
}

function delayedAccount(steps) {
  return {
    twoAccounts: true,
    holdSecond: true,
    reply: 'Completed',
    steps: [
      wait({ editor: true, primary_signed_out: true, second_ready: false, draft_provider: 'default' }),
      ...steps,
      wait({
        menu: null,
        settings: false,
        draft_provider: 'second',
        model_ready: true,
        target_blocked: false,
        editor: true
      }),
      { op: 'text', text: question },
      { op: 'mark', name: 'before-send' },
      press('enter'),
      wait({ session_provider: 'second', sessions: 1, turns: 1, status: 'completed', reply: true }),
      capture
    ]
  }
}

function delayedPicker(menu, open) {
  return delayedAccount([
    open,
    wait(menu === 'checkout' ? { menu, workspace_ready: true } : { menu }),
    { op: 'mark', name: 'release-check' },
    wait({ menu, second_ready: true }),
    capture,
    // A background account check cannot invalidate the open picker.
    wait({ menu, draft_provider: 'default', target_blocked: false, sessions: 0 }),
    press('escape')
  ])
}

function onboarding(blockFinish = false) {
  const saved = { setup_dark: true, cursor_editor: true, sessions: 0 }
  return {
    firstRun: true,
    blockFinish,
    steps: [
      wait({ online: true, onboarding: true, setup_step: 'Welcome' }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      capture,
      click(84, 500),
      wait({ setup_step: 'Agents', setup_focused: true, model_ready: true, default_removed: false }),
      capture,
      // The Linux system font wraps the introductory text one line earlier.
      click(462, 456),
      wait({ setup_step: 'Agents', default_removed: true }),
      capture,
      click(65, 796),
      wait({ setup_step: 'Welcome', setup_focused: true }),
      click(84, 500),
      wait({ setup_step: 'Agents', default_removed: true }),
      click(201, 501),
      wait({ setup_step: 'Agents', default_removed: false, model_ready: true }),
      capture,
      click(437, 796),
      wait({ setup_step: 'Account', setup_focused: true }),
      capture,
      click(420, 796),
      wait({ setup_step: 'Basics', setup_focused: true }),
      capture,
      click(434, 516),
      wait({ setup_step: 'Basics', cursor_editor: true }),
      // Reverse two pending choices. The later dark mode event proves
      // delivery has advanced beyond the editor writes before reopening.
      { op: 'hold_ordinary' },
      click(268, 516),
      click(434, 516),
      click(366, 421),
      click(319, 421),
      click(442, 421),
      { op: 'release_dispatch' },
      wait({ setup_step: 'Basics', setup_dark: true, cursor_editor: true }),
      capture,
      ...(blockFinish
        ? [
            { op: 'mark', name: 'before-finish' },
            { op: 'await_signal', name: 'finish-blocked' }
          ]
        : []),
      click(362, 796),
      wait(
        blockFinish
          ? { ...saved, onboarding: true, setup_step: 'Basics', storage_blocked: true, editor: false }
          : { ...saved, onboarding: false, editor: true }
      ),
      capture
    ]
  }
}

export function windowCommandSteps(platform) {
  return [
    ...completedSession(),
    // Help takes focus, scrolls on a short screen and returns to its
    // opener. Closing it must not close the Session or submit a message.
    { op: 'resize', width: 800, height: 600 },
    wait({ width: 800, height: 600, editor: true }),
    { op: 'focus_sidebar_toggle' },
    wait({ sidebar_toggle_focused: true }),
    { op: 'action', action: 'keyboard_shortcuts' },
    wait({ menu: 'shortcuts', sidebar_toggle_focused: false, editor: false }),
    capture,
    press('page_down'),
    capture,
    press('tab'),
    press('space'),
    wait({ menu: null, sidebar_toggle_focused: true, tabs: 1 }),
    { op: 'action', action: 'keyboard_shortcuts' },
    wait({ menu: 'shortcuts' }),
    press('escape'),
    wait({ menu: null, sidebar_toggle_focused: true, turns: 1 }),
    { op: 'resize', width: 1280, height: 850 },
    wait({ width: 1280, height: 850 }),
    { op: 'action', action: 'new_tab' },
    wait({ tabs: 2, session: false, editor: true }),
    // A late acceptance must not close the editor under a new edit.
    wait({ can_go_back: true }),
    { op: 'hold_ordinary' },
    { op: 'action', action: 'close_tab' },
    wait({ can_go_back: false, tabs: 2, session: false, editor: true }),
    { op: 'text', text: unsent },
    { op: 'release_dispatch' },
    wait({ can_go_back: true, tabs: 2, session: false, draft_bytes: unsent.length }),
    { op: 'check_draft', text: unsent, new_session: true },
    // A failed selection of the neighboring Session keeps both the draft
    // and its focused Close control. Retry from the keyboard.
    { op: 'hold_ordinary' },
    { op: 'fill_ordinary' },
    wait({ ordinary_full: true }),
    { op: 'focus_current_close' },
    wait({ close_focused: true, tabs: 2, session: false }),
    press('space'),
    wait({ close_focused: true, tabs: 2, session: false, ordinary_full: true, draft_bytes: unsent.length }),
    { op: 'release_dispatch' },
    wait({ ordinary_full: false, close_focused: true }),
    press('space'),
    wait({ tabs: 1, session: true, turns: 1, editor: true, notice: null }),
    // Splitting the single Session opens the saved draft in the other
    // pane. A late Close pane must yield to a newer tab selection.
    { op: 'action', action: 'split' },
    wait({ panes: 2, tabs: 2, session: false, editor: true, can_go_back: true }),
    { op: 'check_draft', text: unsent, new_session: true },
    // Settings opened on the right. Selecting the left Session must not
    // move it. Its full-window strip still belongs to the right draft.
    { op: 'action', action: 'settings' },
    wait({ settings: true, panes: 2 }),
    click(354, 18),
    wait({ settings: false, session: false, editor: true }),
    { op: 'action', action: 'previous_tab' },
    wait({ session: true, panes: 2, can_go_back: true }),
    capture,
    click(1060, 18),
    wait({ settings: true, session: true, selecting: false }),
    click(354, 18),
    wait({ settings: false, session: false, editor: true, can_go_back: true }),
    { op: 'check_draft', text: unsent, new_session: true },
    { op: 'hold_ordinary' },
    { op: 'focus_current_pane_close' },
    press('space'),
    wait({ panes: 2, tabs: 2, session: false, can_go_back: false }),
    { op: 'action', action: 'previous_tab' },
    wait({ panes: 2, tabs: 2, session: true }),
    { op: 'release_dispatch' },
    wait({ panes: 2, tabs: 2, session: true, can_go_back: true }),
    { op: 'action', action: 'next_tab' },
    wait({ panes: 2, session: false, draft_bytes: unsent.length }),
    { op: 'focus_current_pane_close' },
    press('space'),
    wait({ panes: 1, tabs: 1, session: true, turns: 1, editor: true }),
    { op: 'action', action: 'toggle_panel' },
    panel('changes'),
    { op: 'focus_new_panel' },
    press('space'),
    panel('new'),
    { op: 'focus_open_files' },
    press('space'),
    panel('files'),
    ...[true, false].flatMap((open) => [
      { op: 'action', action: 'search' },
      wait({ search_field: true }),
      { op: 'input', target: 'search', text: '>show or hide changes', submit: false },
      { op: 'input', target: 'search', text: '', submit: true },
      wait({ search: false, inspector: open, editor: true }),
      ...(open ? [panel('changes')] : []),
      capture
    ]),
    // macOS can keep working on attachments in a hidden window.
    ...(platform === 'darwin'
      ? []
      : [
          { op: 'files', gesture: 'enter' },
          wait({ file_drag: true }),
          { op: 'hold_intake' },
          { op: 'files', gesture: 'drop' },
          wait({ preparing_files: true, notice: null }),
          { op: 'action', action: 'close_tab' },
          wait({ closing: false, preparing_files: true, notice: 'Wait for attachments to finish before quitting.' }),
          { op: 'release_intake' },
          wait({ tabs: 1, turns: 1, draft_files: 2, preparing_files: false, notice: null }),
          { op: 'files', gesture: 'remove_sources' },
          capture
        ])
  ]
}

const secondSibling = 'Review the second sibling.'
const pairPrompts = {
  'sibling-host': 'Review the first sibling.',
  'sibling-reader': 'Review the local workspace.',
  'archive-host': 'Review the remote project.',
  'archive-reader': 'Review my local project.',
  'retain-host-a': 'Review the first project.',
  'retain-host-b': 'Review the second project.',
  'retain-reader': 'Review the local project.'
}
const pairSession = (name) =>
  completedSession().map((step) => (step.op === 'text' ? { ...step, text: pairPrompts[name] } : step))

function archiveOn(name) {
  return [
    ...pairSession(name),
    click(475, 18),
    wait({ menu: 'session' }),
    hitArchive('archive'),
    wait({ sessions: 0, session: false, menu: null, editor: true }),
    ...(name === 'archive-reader'
      ? [{ op: 'text', text: unsent }, wait({ draft_bytes: Buffer.byteLength(unsent) })]
      : []),
    sidebar('archived'),
    wait({ archive_open: true, archived_rows: 1 }),
    capture
  ]
}
// Keep the real opener outside the reader’s 4 KiB overlap. A second
// page without its fence context would interpret the asterisks as markup.
const codeMatch = 'skylark **review**'
const archiveGroup = (manage, rows = 1) => ({
  peer_archive: { label: 'Archive host', rows, manage },
  archive_open: true,
  archived_rows: 1,
  peer_view: false
})
const peerDraft = (text, files, starting = false) => ({
  peer_view: true,
  peer_edit_starting: starting,
  peer_edit_sha256: createHash('sha256').update(text).digest('hex'),
  peer_edit_files: files
})
const pair = (phase) => ({ op: 'desktop_pair', phase })

const copyOnComputer = (trigger) => [
  sidebar(trigger),
  wait({ menu: 'peer_session' }),
  sidebar('copy_peer_session'),
  wait({ menu: null, peer_view: false, session: false, both_hosts: true }),
  { op: 'check_draft', new_session: true, text: unsent }
]

const hostVisit = (host) => ({
  reply: 'Completed review.',
  steps: [
    ...pairSession('retain-host-' + host).flatMap((step) =>
      host === 'a' && step.op === 'text'
        ? [
            { op: 'add_project' },
            wait({ project_selected: true, projects: 1, target_blocked: false, editor: true }),
            step
          ]
        : [step]
    ),
    // Our paired devices share read progress. Leave the source before
    // setting the reminder so only the reader can clear it during pairing.
    ...(host === 'a'
      ? [
          wait({ session_read: true }),
          sidebar('activity'),
          wait({ activity: true, menu: null }),
          { op: 'action', action: 'new_session' },
          wait({ session: false, only_session_unread: false }),
          sidebar('source_menu'),
          wait({ menu: 'session' }),
          sidebar('mark_source_unread'),
          wait({ menu: null, only_session_unread: true })
        ]
      : []),
    pair('host_' + host),
    ...(host === 'a' ? [wait({ session: false, only_session_unread: false, activity: true }), sidebar('open')] : []),
    wait({ sessions: 1, turns: 1, status: 'completed', draft_files: 0 }),
    { op: 'check_draft', text: '' },
    capture
  ]
})
const remoteNotes = { a: 'private draft for the first host', b: 'private draft for the second host' }
const projectNote = 'private starting draft on the first host'
const visitProject = (write, unread) => [
  wait({ activity: false, both_hosts: true, host_a_project_unread: unread }),
  sidebar('new_in_host_a'),
  ...(write
    ? [
        wait({ ...peerDraft('', 0, true), peer_source_unread: unread }),
        { op: 'focus_peer_composer' },
        wait({ peer_edit_focused: true, peer_edit_starting: true }),
        { op: 'input', target: 'peer', text: projectNote, submit: false }
      ]
    : []),
  wait({ ...peerDraft(projectNote, 0, true), peer_source_unread: unread }),
  capture,
  sidebar('this_computer'),
  {
    ...wait({ peer_view: false, editor: true, session: false, both_hosts: true, host_a_project_unread: unread }),
    timeout_ms: 30000
  },
  { op: 'check_draft', new_session: true, text: unsent }
]

const visitDraft = (host, edit) => [
  sidebar('open_host_' + host),
  ...(edit
    ? [
        wait({ ...peerDraft('', 0), ...(host === 'a' ? { peer_source_unread: false } : {}) }),
        { op: 'focus_peer_composer' },
        wait({ peer_edit_focused: true }),
        { op: 'input', target: 'peer', text: remoteNotes[host], submit: false },
        wait(peerDraft(remoteNotes[host], 0)),
        { op: 'drop_peer_files', alternate: host === 'b' }
      ]
    : []),
  wait(peerDraft(remoteNotes[host], 2)),
  ...(edit ? [{ op: 'files', gesture: 'remove_sources' }] : []),
  capture,
  sidebar('this_computer'),
  { ...wait({ peer_view: false, editor: true, session: false, draft_files: 0, both_hosts: true }), timeout_ms: 30000 },
  { op: 'check_draft', new_session: true, text: unsent },
  { op: 'check_quit_prompt', expected: true },
  capture
]

const siblingA = 'unsent notes for sibling a'
const siblingB = 'unsent notes for sibling b'
const siblingVisit = (text) =>
  wait({ ...peerDraft(text, 2), visible_readers: 1, can_go_back: true, can_go_forward: true, selecting: false })
const siblingHome = [
  wait({
    peer_view: false,
    editor: true,
    session: false,
    sessions: 1,
    draft_files: 0,
    visible_readers: 0,
    can_go_back: true,
    can_go_forward: false,
    selecting: false
  }),
  { op: 'check_draft', new_session: true, text: unsent }
]
const editSibling = (text, alternate) => [
  { op: 'focus_peer_composer' },
  wait({ peer_edit_focused: true }),
  { op: 'input', target: 'peer', text, submit: false },
  wait(peerDraft(text, 0)),
  { op: 'drop_peer_files', alternate },
  wait(peerDraft(text, 2)),
  { op: 'files', gesture: 'remove_sources' },
  capture
]

// A stopped job keeps the bounded UTF-8 tail even after its Turn was interrupted.
const taskPrefix = '[Output truncated: 17874 bytes dropped]\n'
const taskFirstPage = taskPrefix + 'é'.repeat(Math.floor((16384 - taskPrefix.length) / 2))
const taskPrompt = 'Leave two commands running'
function coveredStream(backgroundTab) {
  return {
    stream: { reply: coveredReply, fragments: backgroundTab ? 96 : 64, perTick: 1, intervalMs: 32 },
    steps: [
      ...typedQuestion(),
      press('enter'),
      wait({ status: 'working', reply: true }),
      ...(backgroundTab
        ? [
            // Release the peer while visible. Let the initial status and focus settle
            // before sampling, then hide the same Turn while it is still streaming.
            { op: 'mark', name: 'release-stream' },
            { op: 'sleep', ms: 320 },
            { op: 'mark', name: 'visible-start' },
            { op: 'sleep', ms: 720 },
            { op: 'mark', name: 'visible-end' }
          ]
        : []),
      { op: 'action', action: backgroundTab ? 'new_tab' : 'settings' },
      wait(backgroundTab ? { tabs: 2, session: false, editor: true } : { settings_page: 'General' }),
      { op: 'mark', name: 'cover-start' },
      backgroundTab
        ? { op: 'await_signal', name: 'reply-emitted' }
        : wait({ settings: true, status: 'working', reply_bytes: coveredBytes }),
      { op: 'mark', name: 'cover-end' },
      { op: 'action', action: backgroundTab ? 'previous_tab' : 'close_tab' },
      wait({ settings: false, status: 'working', reply_bytes: coveredBytes }),
      capture,
      { op: 'mark', name: 'finish-stream' },
      wait({ status: 'completed' }),
      ...copyReply(['Codex peer is working.', coveredReply])
    ]
  }
}

const budgetStream = { totalBytes: 448, fragments: 64, perTick: 1, intervalMs: 75 }
const budgetMark = (name) => ({ op: 'mark', name })
const redrawBudget = {
  redrawBudget: true,
  stream: budgetStream,
  steps: [
    ...typedQuestion().slice(0, -1),
    // Past the resize and the caret, which rests five seconds after the last
    // focus. Then only the scene moves.
    { op: 'sleep', ms: 6500 },
    budgetMark('scene'),
    { op: 'sleep', ms: 4000 },
    budgetMark('scene-end'),
    { op: 'text', text: question },
    press('enter'),
    wait({ status: 'working', reply: true, draft_bytes: 0, editor: true }),
    budgetMark('stream'),
    wait({ status: 'working', reply_bytes: 'Codex peer is working.'.length + budgetStream.totalBytes }),
    budgetMark('stream-end'),
    { op: 'click_stop' },
    wait({ status: 'interrupted', turns: 1 }),
    { op: 'sleep', ms: 400 },
    budgetMark('caret'),
    { op: 'sleep', ms: 5000 },
    budgetMark('caret-end'),
    { op: 'sleep', ms: 2000 },
    budgetMark('still'),
    { op: 'sleep', ms: 5000 },
    budgetMark('still-end')
  ]
}

// Counts, not timings: a view that redraws without cause fails here on any
// machine. Lower a limit when a change removes redraws. Never meet one by
// drawing the scene, the text or the caret less often.
export function checkRedrawBudget(events) {
  const at = (name) => events.find((e) => e.op === 'mark' && e.name === name)
  const between = (name) => {
    const [from, to] = [at(name), at(name + '-end')]
    const delta = (field) => to.state[field] - from.state[field]
    return {
      seconds: (to.at - from.at) / 1000,
      root: delta('renders'),
      transcript: delta('transcript_renders'),
      composer: delta('composer_renders'),
      sessionList: delta('sidebar_list_renders'),
      sceneFrames: to.state.scene.frames - from.state.scene.frames
    }
  }
  const within = (phase, name, limit) =>
    assert.ok(phase[name] <= limit, name + ' view redrawn ' + phase[name] + ' times, limit ' + limit)
  for (const { state } of ['scene', 'stream', 'caret', 'still'].map(at))
    assert.ok(state.visible && state.active_window && !state.reduce_motion, 'needs a focused window with full motion')

  const scene = between('scene')
  assert.ok(at('scene').state.scene.moving && scene.sceneFrames / scene.seconds >= 7, 'the scene lost its motion')
  // The scene draws itself. The view around it must not follow each frame.
  within(scene, 'root', 4)
  within(scene, 'sessionList', 1)

  const stream = between('stream')
  assert.ok(stream.transcript > 0, 'the reply did not appear while it streamed')
  // A fragment appears in one frame and nothing fades after it. GPUI draws the
  // root view in every frame, so it counts frames. The composer beside it
  // follows only status changes.
  within(stream, 'root', budgetStream.fragments * 1.3)
  within(stream, 'transcript', budgetStream.fragments * 1.2)
  within(stream, 'composer', budgetStream.fragments * 0.4)
  within(stream, 'sessionList', budgetStream.fragments * 0.5)

  // Ten caret changes in five seconds, then the caret rests.
  const caret = between('caret')
  within(caret, 'root', 14)
  within(caret, 'transcript', 2)
  within(caret, 'sessionList', 2)
  const still = between('still')
  within(still, 'root', 2)
  within(still, 'transcript', 1)
  within(still, 'sessionList', 1)
  for (const phase of [caret, still]) assert.equal(phase.sceneFrames, 0, 'a covered scene still draws')
}

function queueWhileReading() {
  const draft = queueText
  const stream = { totalBytes: 14400, fragments: 60, perTick: 2, intervalMs: 25 }
  const ready = { status: 'working', editor: true, sending: false, draft_bytes: 0, fault: false }
  const reading = { ...ready, history_at_end: false }
  return {
    stream,
    steps: [
      ...typedQuestion(),
      press('enter'),
      wait({ ...ready, distinct_modes: true, reply_bytes: 'Codex peer is working.'.length + stream.totalBytes }),
      { op: 'repeat', input: { scroll: { delta: 74, x: 710, y: 263 } }, count: 10, every_ms: 24 },
      wait({ ...reading, queued: 0 }),
      { op: 'text', text: queueText },
      press('enter'),
      wait({ ...reading, queued: 1 }),
      // Steer returns to the live Turn and gives the field its focus back.
      // Another Enter from the disappearing button must not send the draft.
      { op: 'text', text: draft },
      { op: 'check_draft', text: draft, queued_text: queueText },
      { op: 'click_steer_queued' },
      press('enter'),
      wait({ ...ready, queued: 0, history_at_end: true, draft_bytes: draft.length }),
      { op: 'check_draft', text: draft },
      { op: 'repeat', input: { scroll: { delta: 74, x: 710, y: 263 } }, count: 10, every_ms: 24 },
      wait({ ...reading, queued: 0, draft_bytes: draft.length }),
      { op: 'text', text: savedQueueText.slice(draft.length) },
      { op: 'files', gesture: 'enter' },
      wait({ file_drag: true }),
      { op: 'files', gesture: 'drop' },
      wait({ draft_files: 2, preparing_files: false, editor: true }),
      { op: 'files', gesture: 'remove_sources' },
      press('enter'),
      wait({ ...reading, queued: 1, draft_files: 0 }),
      // A Steer is delivered to the live Turn and should resume following.
      { op: 'text', text: followUp },
      press('modified_enter'),
      wait({ ...ready, queued: 1, history_at_end: true }),
      { op: 'click_stop' },
      wait({ status: 'interrupted', turns: 1, queued: 1, stop_pending: false })
    ]
  }
}

function coveredQueue(saving) {
  return {
    steps: [
      ...typedQuestion(),
      press('enter'),
      wait({ status: 'working', reply_bytes: 67, draft_bytes: 0, editor: true }),
      { op: 'text', text: queueText },
      press('enter'),
      wait({ queued: 1, queue_waiting: true, draft_bytes: 0, sending: false }),
      { op: 'text', text: unsent },
      { op: 'check_draft', text: unsent, queued_text: queueText },
      { op: 'click_edit_queued' },
      wait({ queue_editor: true }),
      press('end'),
      { op: 'input', target: 'queue', text: ' saved' },
      ...(saving
        ? [
            { op: 'hold_queue_receipt' },
            { op: 'input', target: 'queue', text: '', submit: true },
            wait({ queued_bytes: savedQueueText.length, editing_queue: true })
          ]
        : []),
      { op: 'action', action: 'settings' },
      wait({ settings: true, editing_queue: true }),
      { op: 'mark', name: 'run-queued' },
      wait({ settings: true, status: 'completed', queued: 0, turns: 2 }),
      ...(saving ? [{ op: 'release_queue_receipt' }] : []),
      { ...wait({ editing_queue: false, settings: true }), timeout_ms: 1800 },
      { op: 'check_draft', text: unsent + '\n\n' + savedQueueText },
      ...(saving ? [{ op: 'action', action: 'close_tab' }, wait({ settings: false, editor: true })] : [])
    ],
    reopen: [
      wait({ online: true, session: false, sessions: 1, sidebar: true }),
      sidebar('activity'),
      wait({ activity: true }),
      sidebar('open'),
      wait({ turns: 2, status: 'completed', editor: true }),
      { op: 'check_draft', text: unsent + '\n\n' + savedQueueText }
    ]
  }
}

function taskDetails(mode = 'normal') {
  const gap = mode === 'gap'
  const retry = mode === 'retry'
  const both = { details: true, details_ready: true, both_running: true }
  return {
    taskDetails: true,
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, active_window: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: taskPrompt },
      { op: 'hold_history' },
      press('enter'),
      wait({ session: true, sessions: 1, history: false, history_opening: true, draft_bytes: 0 }),
      click(1228, 18),
      wait({ ...both, history: false }),
      { op: 'task_row', control: 'show' },
      wait({ menu: null, editor: true, history: false, history_opening: true }),
      { op: 'text', text: 'a' },
      wait({ draft_bytes: 1, editor: true }),
      { op: 'release_history' },
      wait({ history_opening: false, editor: true, draft_bytes: 1, fault: false }),
      { op: 'text', text: 'b' },
      { op: 'check_draft', text: 'ab' },
      wait({ status: 'working', history: true, turns: 1, sessions: 1, editor: true, fault: false }),
      press('backspace'),
      press('backspace'),
      wait({ draft_bytes: 0, editor: true }),
      // The card is still open after all of this.
      wait({ ...both, status: 'working' }),
      capture,
      press('escape'),
      wait({ details: false, status: 'working' }),
      { op: 'click_stop' },
      wait({ status: 'interrupted', stop_pending: false }),
      click(1228, 18),
      wait({ ...both, status: 'interrupted' }),
      { op: 'task_row', control: 'hover' },
      capture,
      ...(gap ? [{ op: 'hold_control' }] : []),
      ...(retry
        ? [
            { op: 'mark', name: 'before-stop' },
            { op: 'await_signal', name: 'hold-ready' }
          ]
        : []),
      { op: 'task_row', control: 'stop' },
      ...(gap
        ? [
            { op: 'subscription_gaps' },
            wait({ online: false, details: true }),
            { op: 'hold_reconnect' },
            wait({ ...both, online: false }),
            { op: 'release_dispatch' },
            { op: 'wait_offline_task_stop' },
            { op: 'release_reconnect' }
          ]
        : []),
      ...(retry
        ? [
            wait({ details: true, first_stop_unconfirmed: true }),
            { op: 'mark', name: 'stop-unconfirmed' },
            { op: 'await_signal', name: 'retry-stop' },
            { op: 'task_row', control: 'stop' }
          ]
        : []),
      wait({ online: true, details: true, details_ready: true, only_second_running: true }),
      capture,
      { op: 'task_row', control: 'show' },
      wait({ menu: null, inspector: false, task_focused: true, active_window: true }),
      capture,
      press('space'),
      outputPage(1, 1, 'Output appears when this command finishes.'),
      capture,
      press('space'),
      { op: 'task_row', control: 'end' },
      outputPage(1, 17, taskFirstPage),
      capture,
      { op: 'mark', name: 'tasks-observed' }
    ]
  }
}

const delegatePrompt = 'Delegate two checks'
const parentNote = 'Keep this note in the parent'
const childButton = (control) => ({ op: 'click_child', control })
const heldChildren = {
  sessions: 3,
  status: 'completed',
  turns: 1,
  history: true,
  working_children: 2,
  archive_tab: false,
  archive_history: false,
  archive_pending: false,
  archive_undo: false
}

const childList = { ...heldChildren, menu: null, inspector: true, panel_kind: 'session', panel_loaded: true }
const childReport = { ...childList, panel_kind: 'detail', child_report: true }

const originalReview = {
  label: '−1–+1',
  diff: '@@ -1,1 +1,1 @@\n-initial\n+before',
  comment: 'Check this edit'
}

const savedReview = { path: 'review.txt', layer: 'uncommitted', sectionIndex: 0, ...originalReview }
const editedReview = { ...savedReview, comment: 'Keep the original range' }
const openInEditor = fileAction('focus_preferred_editor', 'down')
const discardedComment = 'Discard this'

export const journeys = {
  'reply-table': replyTable(),
  'reply-formats': {
    reply: replyFormats,
    steps: [
      { op: 'resize', width: 1280, height: 1000 },
      ...completedSession().slice(0, -1),
      wait({ reply: true, editor: true, fault: false }),
      // Diagrams and formulas are drawn by a worker after the text settles.
      { op: 'sleep', ms: 2000 },
      capture,
      hitOutput('diagram_expand'),
      wait({ dialog: true, editor: false }),
      press('escape'),
      wait({ dialog: false, editor: true }),
      { op: 'scroll', x: 780, y: 400, delta: 2048 },
      { op: 'sleep', ms: 500 },
      capture
    ]
  },
  'pane-layout': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'action', action: 'split' },
      wait({ panes: 2, tabs: 2, session: false, editor: true }),
      { op: 'text', text: 'keep' },
      wait({ draft_bytes: 4 }),
      capture,
      // Panes keep equal halves. Only a pane's own side panel is resizable.
      { op: 'action', action: 'toggle_sidebar' },
      wait({ sidebar: false }),
      { op: 'action', action: 'previous_tab' },
      wait({ session: true, turns: 1, panes: 2 }),
      { op: 'action', action: 'toggle_panel' },
      wait({ inspector: true, panel_loaded: true }),
      capture,
      pointer('move', 384, 500),
      pointer('press', 384, 500),
      pointer('drag', 300, 500),
      pointer('release', 300, 500),
      { op: 'sleep', ms: 400 },
      capture,
      { op: 'action', action: 'toggle_panel' },
      wait({ inspector: false }),
      { op: 'action', action: 'next_tab' },
      wait({ session: false, draft_bytes: 4 }),
      { op: 'action', action: 'close_tab' },
      wait({ panes: 1, tabs: 1, session: true, turns: 1 }),
      capture
    ]
  },
  'details-changes': {
    reply: 'Note ready.',
    steps: [
      ...completedSession().slice(0, -2),
      { op: 'await_signal', name: 'reply-visible' },
      wait({ turns: 1, history: true }),
      click(1228, 18),
      wait({ details: true, details_ready: true, detail_changes: 'No changes', inspector: false }),
      capture,
      { op: 'mark', name: 'details-open' },
      wait({ status: 'completed', turns: 1 }),
      capture,
      {
        ...wait({ details: true, detail_changes: '1 file', detail_lines: [1, 0], inspector: false }),
        timeout_ms: 3500
      },
      capture
    ]
  },
  'generated-files': {
    reply: 'Reports ready.',
    steps: [
      ...completedSession(),
      {
        ...wait({ generated_files: ['a/report.csv', 'b.csv', 'c.csv', 'show all'], editor: true }),
        timeout_ms: 4500
      },
      { op: 'text', text: 'keep' },
      wait({ draft_bytes: 4 }),
      capture,
      { op: 'click_generated', file: 'show all' },
      wait({ generated_files: ['a/report.csv', 'b.csv', 'c.csv', 'd.csv', 'z/report.csv', 'show all'] }),
      capture,
      { op: 'click_generated', file: 'z/report.csv' },
      // The file opens over the window and leaves the side panel alone.
      wait({
        file_open: null,
        file_viewer: {
          file: 'z/report.csv',
          loaded: true,
          table: [
            ['output', 'value'],
            ['z/report.csv', '42']
          ]
        }
      }),
      capture,
      press('escape'),
      wait({ file_viewer: null, file_open: null }),
      wait({ turns: 1, queued: 0, sending: false, draft_bytes: 4 }),
      { op: 'check_draft', text: 'keep' },
      capture
    ]
  },
  'panel-editor': {
    reply: '[Review the selected line in this file](review.txt:1:3)',
    steps: [
      ...completedSession().slice(0, -1),
      { op: 'text', text: 'other' },
      { op: 'action', action: 'new_tab' },
      wait({ tabs: 2, session: false, editor: true }),
      { op: 'text', text: 'Second task' },
      press('enter'),
      wait({ sessions: 2, status: 'completed', turns: 1, draft_bytes: 0, editor: true }),
      { op: 'text', text: 'keep' },
      click(475, 203),
      { ...wait({ panel_loaded: true, file_open: 'review.txt', file_first_line: 'initial' }), timeout_ms: 2000 },
      wait({ editor_calls: 0, editor_pending: false, editor_opening: false, editor_failure: false }),
      ...openInEditor,
      wait({ editor_calls: 1, editor_pending: true, editor_opening: true, editor_failure: false }),
      // A second activation while the same target is opening cannot launch it twice.
      ...openInEditor,
      wait({ editor_calls: 1, editor_pending: true, editor_opening: true }),
      capture,
      // The same file in the same workspace must not inherit the parked Session's feedback.
      { op: 'action', action: 'previous_tab' },
      wait({ draft_bytes: 5, inspector: false }),
      click(475, 203),
      { ...wait({ panel_loaded: true, file_open: 'review.txt', file_first_line: 'initial' }), timeout_ms: 2000 },
      wait({ editor_calls: 1, editor_pending: true, editor_opening: false, editor_failure: false, notice: null }),
      { op: 'check_draft', text: 'other' },
      { op: 'release_editor' },
      wait({ editor_calls: 1, editor_pending: false, editor_opening: false, editor_failure: false, notice: null }),
      capture,
      { op: 'action', action: 'next_tab' },
      wait({ draft_bytes: 4, file_open: 'review.txt', editor_calls: 1, editor_opening: false, editor_failure: true }),
      capture,
      { op: 'focus_preferred_editor' },
      press('space'),
      wait({ editor_calls: 2, editor_pending: false, editor_opening: false, editor_failure: false, notice: null }),
      wait({ file_open: 'review.txt', file_first_line: 'initial', turns: 1 }),
      { op: 'check_draft', text: 'keep' },
      capture
    ]
  },
  'changes-refresh': {
    reply: 'Review ready.',
    steps: [
      ...completedSession().slice(0, -1),
      { op: 'text', text: 'other' },
      { op: 'action', action: 'new_tab' },
      wait({ tabs: 2, session: false, editor: true }),
      { op: 'text', text: 'Second task' },
      press('enter'),
      wait({ sessions: 2, status: 'completed', turns: 1, draft_bytes: 0, editor: true }),
      { op: 'text', text: 'keep' },
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      wait({ panel_changes: [['review.txt', 1, 1]] }),
      capture,
      { op: 'focus_file_tree' },
      press('down'),
      press('space'),
      panel('file'),
      // A file opened from the list shows what changed in it.
      wait({ file_open: 'review.txt', panel_diffs: [['review.txt', ['-initial', '+before']]] }),
      { op: 'focus_review_lines' },
      press('home'),
      press('shift_down'),
      press('review_enter'),
      { op: 'input', target: 'review', text: originalReview.comment },
      wait({ panel_review: originalReview }),
      capture,
      { op: 'mark', name: 'edit-workspace' },
      { op: 'await_signal', name: 'workspace-edited' },
      // A notification leads to the other Session in this workspace. The open
      // comment stays with its owner and waits there.
      { op: 'open_notification', missing: false },
      wait({ draft_bytes: 5, inspector: false }),
      { op: 'action', action: 'toggle_panel' },
      wait({ panel_kind: 'changes', panel_loaded: true, panel_review: null }),
      { op: 'check_draft', text: 'other' },
      { op: 'action', action: 'next_tab' },
      // One diff from the last commit, staged or not.
      wait({
        draft_bytes: 4,
        file_open: 'review.txt',
        panel_loaded: true,
        panel_diffs: [['review.txt', ['-initial', '+after', '+second line']]],
        panel_review: originalReview
      }),
      capture,
      { op: 'check_draft', text: 'keep' },
      { op: 'focus_add_review' },
      press('space'),
      wait({ panel_review: null, editor: true, queued: 0, sending: false }),
      { op: 'check_draft', text: 'keep', review: savedReview },
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      wait({
        panel_changes: [
          ['added.txt', 1, 0],
          ['review.txt', 2, 1]
        ]
      }),
      capture,
      // Staging moves nothing out of the list. The saved comment keeps its lines.
      { op: 'mark', name: 'stage-workspace' },
      { op: 'await_signal', name: 'workspace-staged' },
      { op: 'click_edit_review' },
      wait({ saved_review_bytes: Buffer.byteLength(savedReview.comment) }),
      { op: 'input', target: 'replace_saved_review', text: editedReview.comment, submit: true },
      wait({ saved_review_bytes: null, editor: true, panel_review: null, queued: 0, sending: false }),
      { op: 'check_draft', text: 'keep', review: editedReview },
      { op: 'click_edit_review' },
      wait({ saved_review_bytes: Buffer.byteLength(editedReview.comment) }),
      { op: 'input', target: 'replace_saved_review', text: discardedComment, submit: false },
      wait({ saved_review_bytes: Buffer.byteLength(discardedComment) }),
      { op: 'check_draft', text: 'keep', review: editedReview },
      capture,
      press('escape'),
      wait({ saved_review_bytes: null, editor: true, panel_review: null }),
      { op: 'check_draft', text: 'keep', review: editedReview },
      { op: 'click_remove_review' },
      wait({ turns: 1, queued: 0, sending: false, draft_bytes: 4, editor: true, notice: null }),
      { op: 'check_draft', text: 'keep' },
      capture,
      { op: 'action', action: 'previous_tab' },
      wait({ draft_bytes: 5, panel_kind: 'changes', panel_loaded: true, panel_review: null }),
      { op: 'check_draft', text: 'other' }
    ]
  },
  'inspector-tasks': taskDetails(),
  'inspector-tasks-gap': taskDetails('gap'),
  'inspector-tasks-retry': taskDetails('retry'),
  'delegate-approvals': {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, sessions: 0 }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      // Ask delegates read-only work, which must reject escalation. Use
      // Auto inside this fresh scripted profile so children can ask.
      { op: 'click_permissions' },
      wait({ menu: 'permissions' }),
      press('down'),
      press('down'),
      press('space'),
      wait({ menu: null, permission: 'auto', editor: true, sessions: 0 }),
      { op: 'text', text: delegatePrompt },
      press('enter'),
      wait({ ...heldChildren, open_child_approvals: 0, fault: false }),
      { op: 'mark', name: 'ask-children' },
      wait({ ...heldChildren, open_child_approvals: 2, fault: false }),
      capture,
      // The second card extends below the visible dock. Reach it first.
      { op: 'scroll', x: 562, y: 367, delta: -550 },
      { op: 'click_approval', control: 'child_once' },
      wait({ ...heldChildren, open_child_approvals: 1, fault: false }),
      capture,
      { op: 'click_approval', control: 'child_deny' },
      wait({ ...heldChildren, open_child_approvals: 0, fault: false }),
      capture,
      { op: 'mark', name: 'tasks-observed' }
    ]
  },
  'delegate-parked': {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, sessions: 0 }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: delegatePrompt },
      press('enter'),
      { op: 'await_signal', name: 'children-started' },
      wait({ ...heldChildren, archive_wait: null }),
      click(1228, 18),
      wait({ details: true, details_ready: true }),
      childButton('agents'),
      wait(childReport),
      capture,
      childButton('open'),
      wait({ history: true, status: 'working', turns: 1, selecting: false, can_go_back: true }),
      // Keep the parent parked while its original B finishes and B2 starts.
      { op: 'mark', name: 'release-b' },
      { op: 'await_signal', name: 'follow-b-started' },
      wait({ history: true, status: 'working', turns: 2, selecting: false, can_go_back: true }),
      click(228, 18),
      wait({ ...childList, turns: 2, panel_kind: 'detail', child_followup: true }),
      capture,
      { op: 'mark', name: 'tasks-observed' }
    ]
  },
  'delegate-wait': {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, sessions: 0 }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: delegatePrompt },
      press('enter'),
      { op: 'await_signal', name: 'children-started' },
      wait({ ...heldChildren, archive_wait: null }),
      click(475, 18),
      wait({ menu: 'session' }),
      hitArchive('archive'),
      wait({ ...heldChildren, menu: 'session', session_editing: true, archive_wait: null }),
      capture,
      hitArchive('after_tasks'),
      wait({ ...heldChildren, menu: null, session_editing: false, waiting_for_children: true }),
      capture,
      { ...hitArchive('cancel_wait'), rearm: true },
      wait({ ...heldChildren, waiting_for_children: true }),
      hitArchive('cancel_wait'),
      wait({ ...heldChildren, menu: null, archive_wait: null }),
      capture,
      hitArchive('composer'),
      wait({ editor: true }),
      { op: 'text', text: parentNote },
      { op: 'check_draft', text: parentNote },
      click(1228, 18),
      wait({ details: true, details_ready: true }),
      childButton('agents'),
      wait(childReport),
      childButton('back'),
      wait(childList),
      capture,
      childButton('expand'),
      wait(childList),
      childButton('select'),
      wait(childReport),
      { op: 'check_draft', text: parentNote },
      capture,
      childButton('back'),
      wait(childList),
      // Two launches start expanded. Collapse and reopen before following the timeline link.
      childButton('group'),
      capture,
      childButton('group'),
      childButton('timeline'),
      wait(childReport),
      childButton('open'),
      wait({ history: true, status: 'working', turns: 1, selecting: false, can_go_back: true, draft_bytes: 0 }),
      { op: 'check_draft', text: '' },
      capture,
      // Desktop Back, distinct from the inspector's own Back above.
      click(228, 18),
      wait({ ...heldChildren, selecting: false, archive_wait: null, draft_bytes: parentNote.length }),
      { op: 'check_draft', text: parentNote },
      capture,
      wait(childReport),
      // Leave the original A + B confirmation open while B gets a follow-up.
      click(475, 18),
      wait({ menu: 'session' }),
      hitArchive('archive'),
      wait({ ...heldChildren, menu: 'session', session_editing: true }),
      { op: 'mark', name: 'release-b' },
      { op: 'await_signal', name: 'follow-b-started' },
      wait({ ...heldChildren, turns: 2, menu: 'session', session_editing: true, child_followup: true }),
      hitArchive('stop_tasks'),
      wait({ ...heldChildren, turns: 2, menu: 'session', archive_refused: true }),
      press('escape'),
      // Wait for the original, still-open panel to move to the new task without reselecting B.
      wait({ ...childList, turns: 2, panel_kind: 'detail', child_followup: true }),
      { op: 'check_draft', text: parentNote },
      capture,
      childButton('back'),
      wait({ ...childList, turns: 2 }),
      { op: 'check_draft', text: parentNote },
      capture,
      childButton('expand'),
      wait({ ...childList, turns: 2 }),
      childButton('select'),
      wait({ ...childList, turns: 2, panel_kind: 'detail', child_followup: true }),
      childButton('open'),
      wait({ history: true, status: 'working', turns: 2, selecting: false, can_go_back: true, draft_bytes: 0 }),
      capture,
      click(228, 18),
      wait({ ...heldChildren, turns: 2, selecting: false, draft_bytes: parentNote.length }),
      { op: 'check_draft', text: parentNote },
      click(475, 18),
      wait({ menu: 'session' }),
      hitArchive('archive'),
      wait({ ...heldChildren, turns: 2, menu: 'session', session_editing: true, archive_refused: false }),
      { op: 'mark', name: 'before-stop' },
      hitArchive('stop_tasks'),
      { op: 'await_signal', name: 'children-stopped' },
      wait({ sessions: 2, archive_pending: false, menu: null, session_editing: false }),
      { op: 'mark', name: 'tasks-observed' }
    ]
  },
  'sibling-host': {
    reply: 'Completed sibling review.',
    steps: [
      ...pairSession('sibling-host'),
      { op: 'action', action: 'new_session' },
      wait({ session: false, sessions: 1, editor: true }),
      { op: 'text', text: secondSibling },
      press('enter'),
      wait({ sessions: 2, status: 'completed', turns: 1, history: true, draft_bytes: 0 }),
      capture,
      pair('host_sibling'),
      wait({ sessions: 2, status: 'completed', turns: 1, draft_files: 0 }),
      { op: 'check_draft', text: '' },
      capture
    ]
  },
  'sibling-reader': {
    reply: 'Completed local review.',
    steps: [
      ...pairSession('sibling-reader'),
      { op: 'action', action: 'new_session' },
      wait({ session: false, editor: true, sessions: 1 }),
      { op: 'text', text: unsent },
      { op: 'check_draft', new_session: true, text: unsent },
      pair('bind_sibling'),
      { ...wait({ sibling_rows: true, sidebar: true, peer_view: false }), timeout_ms: 15000 },
      sidebar('open_sibling_a'),
      wait({ ...peerDraft('', 0), remote_tabs: 1 }),
      ...editSibling(siblingA, false),
      sidebar('open_sibling_b'),
      wait({ ...peerDraft('', 0), remote_tabs: 2, panes: 1 }),
      { op: 'action', action: 'split' },
      wait({ ...peerDraft('', 0), sibling_ready: true }),
      ...editSibling(siblingB, true),
      { op: 'action', action: 'next_tab' },
      wait({ ...peerDraft(siblingA, 2), sibling_ready: true }),
      capture,
      // Selecting the other visible row must focus its tab without making another.
      sidebar('open_sibling_b'),
      wait({ ...peerDraft(siblingB, 2), sibling_ready: true }),
      capture,
      { op: 'action', action: 'split' },
      wait({ ...peerDraft(siblingB, 2), panes: 1, visible_readers: 1 }),
      capture,
      { op: 'action', action: 'next_tab' },
      wait(peerDraft(siblingA, 2)),
      capture,
      { op: 'action', action: 'previous_tab' },
      wait(peerDraft(siblingB, 2)),
      capture,
      sidebar('this_computer'),
      ...siblingHome,
      { op: 'check_quit_prompt', expected: true },
      capture,
      // Back and Forward must revisit the same parked tabs in visit order.
      click(228, 18),
      siblingVisit(siblingB),
      capture,
      click(228, 18),
      siblingVisit(siblingA),
      capture,
      click(258, 18),
      siblingVisit(siblingB),
      capture,
      // A local selection can settle after a fresh edit on this computer.
      // It must leave both the edit and the next Forward destination intact.
      { op: 'hold_ordinary' },
      click(258, 18),
      wait({ selecting: true, peer_view: true }),
      { op: 'focus_peer_composer' },
      wait({ peer_edit_focused: true }),
      press('end'),
      { op: 'input', target: 'peer', text: 'x', submit: false },
      wait({ ...peerDraft(siblingB + 'x', 2), selecting: true }),
      { op: 'release_dispatch' },
      siblingVisit(siblingB + 'x'),
      press('backspace'),
      siblingVisit(siblingB),
      click(258, 18),
      ...siblingHome,
      capture,
      { op: 'action', action: 'next_tab' },
      wait({ ...peerDraft(siblingB, 2), panes: 1 }),
      { op: 'action', action: 'split' },
      wait({ ...peerDraft(siblingB, 2), sibling_ready: true, sibling_rows: true }),
      capture,
      pair('revoke_sibling'),
      wait({ local_only: true, peer_view: false, editor: true, session: false, sessions: 1, draft_files: 0 }),
      { op: 'check_draft', new_session: true, text: unsent },
      capture,
      // Removed registrations must leave no unreachable history stop.
      click(228, 18),
      wait({ peer_view: false, session: true, history: true, can_go_forward: true, selecting: false }),
      capture,
      click(258, 18),
      wait({ peer_view: false, editor: true, session: false, can_go_forward: false, selecting: false }),
      { op: 'check_draft', new_session: true, text: unsent },
      capture,
      pair('finish')
    ]
  },
  'retain-host-a': hostVisit('a'),
  'retain-host-b': hostVisit('b'),
  'retain-reader': {
    reply: 'Completed local review. Bluejay.',
    steps: [
      ...pairSession('retain-reader'),
      { op: 'action', action: 'new_session' },
      wait({ session: false, editor: true, sessions: 1 }),
      { op: 'text', text: unsent },
      { op: 'check_draft', new_session: true, text: unsent },
      pair('bind_a'),
      pair('bind_b'),
      { ...wait({ activity: false, both_hosts: true, peer_view: false }), timeout_ms: 15000 },
      capture,
      { op: 'check_quit_prompt', expected: false },
      ...copyOnComputer('host_a_ids'),
      // A completed round trip to a peer supersedes a delayed local Back.
      wait({ can_go_back: true }),
      { op: 'hold_ordinary' },
      click(228, 18),
      wait({ selecting: true, session: false }),
      ...visitProject(true, true),
      { op: 'release_dispatch' },
      wait({ selecting: false }),
      { ...wait({ session: false, editor: true }), timeout_ms: 3000 },
      { op: 'check_draft', new_session: true, text: unsent },
      ...visitProject(false, true),
      ...visitDraft('a', true),
      ...visitProject(false, false),
      sidebar('activity'),
      wait({ activity: true, both_hosts: true, peer_view: false }),
      ...copyOnComputer('host_b_menu'),
      ...visitDraft('b', true),
      ...visitDraft('a', false),
      ...visitDraft('b', false),
      // The newest follow-up is next to the local draft. The older Project
      // tab can be shown alongside it without changing either draft.
      wait({ remote_tabs: 3, panes: 1, editor: true }),
      { op: 'action', action: 'next_tab' },
      wait(peerDraft(remoteNotes.b, 2)),
      { op: 'action', action: 'split' },
      wait({ panes: 2, visible_readers: 2, peer_view: true, peer_edit_files: 2 }),
      { op: 'focus_peer_composer' },
      wait({ peer_edit_focused: true }),
      capture,
      { op: 'action', action: 'search' },
      wait({ search_field: true }),
      { op: 'input', target: 'search', text: 'bluejay', submit: false },
      wait({ search_field: true, palette_messages: 1 }),
      press('escape'),
      wait({ search: false, peer_view: true, peer_edit_focused: true, panes: 2 }),
      capture,
      { op: 'action', action: 'previous_tab' },
      wait({ editor: true, peer_view: false, visible_readers: 1, panes: 2 }),
      { op: 'action', action: 'split' },
      wait({ editor: true, peer_view: false, visible_readers: 0, panes: 1, sessions: 1 }),
      capture,
      pair('finish')
    ]
  },
  'archive-host': {
    reply: '~~~md\n' + 'sample line '.repeat(5750) + '\n' + codeMatch + '\n~~~',
    steps: [
      ...archiveOn('archive-host'),
      pair('host'),
      wait({ online: true, sessions: 1, archived_rows: 0, archive_open: true }),
      capture,
      sidebar('activity'),
      wait({ activity: true, sessions: 1, menu: null }),
      sidebar('hover'),
      sidebar('quick_archive'),
      wait({ sessions: 0, archived_rows: 1, archive_pending: false }),
      capture,
      pair('host_archive'),
      // The reader has a visible Undo for this occurrence. Restore independently.
      wait({ online: true, sessions: 0, archived_rows: 1, archive_pending: false, archive_undo: false }),
      sidebar('restore'),
      wait({ sessions: 1, archived_rows: 0, tray_restoring: false }),
      capture,
      pair('host_restore'),
      wait({ online: true, sessions: 1, archived_rows: 0 }),
      capture
    ]
  },
  'archive-reader': {
    reply: 'Completed skyline review.',
    steps: [
      ...archiveOn('archive-reader'),
      pair('read'),
      { ...wait({ ...archiveGroup(false), visible: true }), timeout_ms: 30000 },
      { op: 'check_no_peer_restore' },
      capture,
      sidebar('peer_archive_ids'),
      wait({ menu: 'archive_ids' }),
      sidebar('copy_archive_session'),
      wait({ menu: null }),
      sidebar('read_peer_archive'),
      wait({ peer_view: true, peer_archive_turns: 1 }),
      { op: 'check_no_composer' },
      capture,
      sidebar('this_computer'),
      wait({ ...archiveGroup(false), archive_heading_focused: true, draft_bytes: Buffer.byteLength(unsent) }),
      pair('manage'),
      { ...wait(archiveGroup(true)), timeout_ms: 30000 },
      capture,
      sidebar('restore_peer'),
      wait({
        ...archiveGroup(true, 0),
        sessions: 0,
        archive_heading_focused: true,
        draft_bytes: Buffer.byteLength(unsent)
      }),
      capture,
      sidebar('activity'),
      wait({ activity: true, peer_active: true, sessions: 0, archived_rows: 1 }),
      sidebar('open_host_a'),
      wait(peerDraft('', 0)),
      { op: 'drop_peer_files', alternate: false },
      wait(peerDraft('', 2)),
      { op: 'files', gesture: 'remove_sources' },
      capture,
      sidebar('this_computer'),
      wait({ ...archiveGroup(true, 0), peer_active: true }),
      pair('restored'),
      // The host archives again without a new connection, lease or grant.
      wait({ ...archiveGroup(true), draft_bytes: Buffer.byteLength(unsent) }),
      capture,
      sidebar('read_peer_archive'),
      wait({ peer_view: true, peer_archive_turns: 1 }),
      sidebar('local_drafts'),
      wait({ local_attachment_copies: 2 }),
      capture,
      sidebar('this_computer'),
      wait({ ...archiveGroup(true), archive_heading_focused: true }),
      sidebar('restore_peer'),
      wait({ ...archiveGroup(true, 0), peer_active: true }),
      sidebar('open_host_a'),
      wait(peerDraft('', 2)),
      capture,
      sidebar('this_computer'),
      wait({ activity: true, peer_active: true, peer_view: false, sessions: 0, archived_rows: 1 }),
      sidebar('restore'),
      wait({ sessions: 1, archived_rows: 0, peer_active: true, draft_bytes: Buffer.byteLength(unsent) }),
      // Before starting either Undo clock, find both replies and narrow to
      // the host. Result arrival order must not decide which row Enter opens.
      { op: 'action', action: 'search' },
      wait({ search_field: true }),
      { op: 'input', target: 'search', text: 'skyl', submit: false },
      wait({ search_field: true, palette_messages: 2 }),
      capture,
      { op: 'input', target: 'search', text: codeMatch.slice(4), submit: false },
      wait({ search_field: true, palette_messages: 1 }),
      { op: 'input', target: 'search', text: '', submit: true },
      wait({
        search: false,
        search_field: false,
        peer_view: true,
        peer_hit_sha256: createHash('sha256').update(codeMatch).digest('hex')
      }),
      capture,
      sidebar('this_computer'),
      wait({
        ...archiveGroup(true, 0),
        archived_rows: 0,
        editor: true,
        session: false,
        peer_active: true,
        sessions: 1
      }),
      { op: 'check_draft', new_session: true, text: unsent },
      sidebar('hover'),
      sidebar('quick_archive'),
      wait({ sessions: 0, archived_rows: 1, archive_pending: false, archive_undo: true, peer_undo: false }),
      capture,
      sidebar('quick_peer_archive'),
      wait({ archive_undo: true, peer_undo: true, peer_active: false, ...archiveGroup(true) }),
      capture,
      pair('offered'),
      // Earlier local Undo must reappear before its own, shorter remaining TTL expires.
      wait({ ...archiveGroup(true, 0), peer_active: true, archive_undo: true, peer_undo: false }),
      capture,
      sidebar('quick_peer_archive'),
      wait({ archive_undo: true, peer_undo: true, peer_active: false, ...archiveGroup(true) }),
      capture,
      sidebar('undo'),
      // The local offer is still bound to its original eight-second window.
      wait({ archive_undo: true, peer_undo: false, sessions: 0, archived_rows: 1 }),
      capture,
      wait({ ...archiveGroup(true, 0), peer_active: true, sessions: 0, draft_bytes: Buffer.byteLength(unsent) }),
      capture,
      pair('finish')
    ]
  },
  'workspace-notice': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'resize', width: 800, height: 850 },
      wait({ width: 800, height: 850, status: 'completed', history: true }),
      capture,
      { op: 'hover_workspace_notice' },
      { op: 'sleep', ms: 1000 },
      capture
    ]
  },
  'mac-focus-login': {
    steps: [
      wait({ online: true, active_window: true, primary_signed_out: true, editor: true }),
      { op: 'text', text: unsent },
      { op: 'check_draft', new_session: true, text: unsent },
      capture,
      { op: 'hide_and_reopen' },
      { op: 'await_signal', name: 'auth-ready' },
      wait({ active_window: true, primary_signed_out: true }),
      // A burst of activations must not keep launching the CLI.
      { op: 'hide_and_reopen' },
      wait({ visible: true, active_window: true }),
      { op: 'sleep', ms: 10100 },
      wait({ primary_signed_out: true, sessions: 0 }),
      { op: 'hide_and_reopen' },
      wait({ active_window: true, primary_signed_out: false, model_ready: true, sessions: 0 }),
      { op: 'check_draft', new_session: true, text: unsent },
      capture,
      { op: 'hide_and_reopen' },
      wait({ visible: true, active_window: true, editor: true, model_ready: true, sessions: 0 }),
      capture
    ]
  },
  'initial-provider': {
    twoAccounts: true,
    reply: 'Completed',
    steps: [
      wait({ online: true, primary_signed_out: true, second_ready: true, sessions: 0 }),
      capture,
      wait({ draft_provider: 'second', model_ready: true, editor: true, target_blocked: false }),
      { op: 'text', text: question },
      { op: 'mark', name: 'before-send' },
      press('enter'),
      wait({ session_provider: 'second', sessions: 1, turns: 1, status: 'completed', reply: true }),
      capture
    ]
  },
  'initial-provider-edit': {
    twoAccounts: true,
    holdSecond: true,
    reply: 'Completed',
    steps: [
      wait({ editor: true, primary_signed_out: true, second_ready: false, draft_provider: 'default' }),
      { op: 'text', text: 'x' },
      { op: 'check_draft', text: 'x', new_session: true },
      { op: 'mark', name: 'release-check' },
      wait({ second_ready: true, draft_provider: 'default', target_blocked: false, draft_bytes: 1 }),
      capture,
      // Only an empty draft may move. A premature Enter must not be replayed.
      { op: 'hold_ordinary' },
      press('backspace'),
      wait({ draft_bytes: 0, target_blocked: true, draft_provider: 'default' }),
      { op: 'text', text: question },
      press('enter'),
      wait({ sessions: 0, sending: false, target_blocked: true, draft_bytes: question.length }),
      { op: 'release_dispatch' },
      wait({ draft_provider: 'second', model_ready: true, editor: true, target_blocked: false, sessions: 0 }),
      { op: 'check_draft', text: question, new_session: true },
      capture,
      { op: 'mark', name: 'before-send' },
      press('enter'),
      wait({ session_provider: 'second', sessions: 1, turns: 1, status: 'completed', reply: true }),
      capture
    ]
  },
  'initial-provider-permissions': {
    twoAccounts: true,
    holdSecond: true,
    reply: 'Completed',
    steps: [
      wait({
        editor: true,
        primary_signed_out: true,
        second_ready: false,
        draft_provider: 'default',
        permission: 'manual'
      }),
      { op: 'click_permissions' },
      wait({ menu: 'permissions' }),
      press('space'),
      wait({ menu: null, permission: 'read-only', target_blocked: false }),
      { op: 'mark', name: 'release-check' },
      wait({ second_ready: true }),
      capture,
      wait({ draft_provider: 'default', permission: 'read-only', target_blocked: false, sessions: 0, notice: null })
    ]
  },
  'initial-provider-checkout': delayedPicker('checkout', { op: 'click_workspace' }),
  'initial-provider-model': delayedPicker('model', { op: 'click_model' }),
  'initial-provider-busy': delayedAccount([
    { op: 'hold_ordinary' },
    { op: 'fill_ordinary' },
    { op: 'mark', name: 'release-check' },
    wait({ second_ready: true, ordinary_full: true }),
    capture,
    // An automatic choice refused at admission leaves neither a user-facing
    // error nor a failed workspace guard. Reconsider on returning to the draft.
    wait({ draft_provider: 'default', target_blocked: false, notice: null, sessions: 0 }),
    { op: 'action', action: 'settings' },
    wait({ settings_page: 'General' }),
    { op: 'release_dispatch' },
    wait({ ordinary_full: false, draft_provider: 'default', target_blocked: false }),
    press('escape')
  ]),
  onboarding: onboarding(),
  'onboarding-write-error': onboarding(true),
  'palette-theme': {
    steps: [
      wait({ online: true, editor: true, sessions: 0, model_ready: true }),
      { op: 'action', action: 'search' },
      wait({ search_field: true }),
      { op: 'input', target: 'search', text: '>appearance', submit: false },
      { op: 'input', target: 'search', text: '', submit: true },
      wait({ settings_page: 'Appearance', text_sizes: [14, 14, 12] }),
      { op: 'focus_larger_conversation' },
      { op: 'hold_ordinary' },
      press('space'),
      press('escape'),
      wait({ settings: false, editor: true, text_sizes: [14, 14, 12] }),
      { op: 'action', action: 'search' },
      wait({ search_field: true }),
      { op: 'input', target: 'search', text: '>use the dark theme', submit: false },
      { op: 'input', target: 'search', text: '', submit: true },
      wait({ search: false, setup_dark: false }),
      { op: 'release_dispatch' },
      wait({ setup_dark: true, text_sizes: [14, 15, 12], sessions: 0 }),
      capture
    ]
  },
  'palette-accents': {
    steps: [
      wait({ online: true, editor: true, sessions: 0, model_ready: true }),
      { op: 'action', action: 'search' },
      wait({ search_field: true }),
      { op: 'input', target: 'search', text: '>gěneral', submit: false },
      capture,
      { op: 'input', target: 'search', text: '', submit: true },
      wait({ settings_page: 'General', search: false, sessions: 0 }),
      capture,
      press('escape'),
      wait({ settings: false, editor: true, draft_bytes: 0 })
    ]
  },
  'panel-documents': {
    reply: 'Completed',
    steps: [
      ...completedSession().slice(0, -1),
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      ...readTwoPages('Report.pdf'),
      ...fileAction('focus_expand_file', 'up'),
      documentPage('Report.pdf', 2, true),
      ...cancelPageNumber(true),
      press('page_up'),
      documentPage('Report.pdf', 1, true),
      press('equals'),
      wait({ document_percent: 125, visible_document: [1, 2] }),
      press({ digit: 0 }),
      wait({ document_percent: 100 }),
      press('page_down'),
      documentPage('Report.pdf', 2, true),
      press('minus'),
      wait({ document_percent: 75, visible_document: [2, 2] }),
      capture,
      // Select the second page's title in the scaled PDF, using the private clipboard sink.
      pointer('press', 451, 146),
      pointer('drag', 630, 146),
      pointer('release', 630, 146),
      press('copy_document'),
      { ...wait({ copy_sha256: createHash('sha256').update('Weekly activity').digest('hex') }), timeout_ms: 1600 },
      press('escape'),
      documentPage('Report.pdf', 2),
      wait({ focus_rendered: true, stop_armed: false }),
      capture,
      ...keepTab('Report.pdf'),
      ...readTwoPages('Slides.pptx'),
      wait({ document_percent: 100 }),
      // Closing the presentation returns to the parked PDF, including its reading position.
      { op: 'focus_panel_tab_close' },
      press('space'),
      documentPage('Report.pdf', 2),
      wait({ document_percent: 75 }),
      ...cancelPageNumber(false),
      capture,
      // The same change must navigate when explicitly committed.
      { op: 'focus_document_number' },
      { op: 'input', target: 'document_number', text: '1', submit: true },
      documentPage('Report.pdf', 1)
    ]
  },
  'panel-video': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      { op: 'focus_new_panel' },
      press('space'),
      panel('new'),
      { op: 'focus_open_files' },
      press('space'),
      panel('files'),
      { op: 'focus_file_tree' },
      press('home'),
      wait({ tree_name: 'Clip.mp4' }),
      press('space'),
      panel('file'),
      wait({ file_open: 'Clip.mp4', preview_id: null, video_ready: false, pages: empty }),
      { op: 'focus_preview_html' },
      press('space'),
      { ...wait({ video_ready: true, pages: pages(true) }), timeout_ms: 35000 },
      capture,
      { op: 'focus_expand_html' },
      press('space'),
      wait({ video_ready: true, pages: pages(true, true) }),
      capture,
      press('escape'),
      wait({ file_open: 'Clip.mp4', video_ready: true, pages: pages(true) }),
      capture,
      { op: 'focus_preview_html' },
      press('space'),
      wait({ file_open: 'Clip.mp4', preview_id: null, video_ready: false, pages: empty }),
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      { op: 'action', action: 'toggle_panel' },
      wait({ inspector: false, sidebar: true }),
      { op: 'resize', width: 960, height: 700 },
      wait({ width: 960, height: 700 }),
      { op: 'action', action: 'toggle_sidebar' },
      wait({ sidebar: false, width: 960, height: 700, pages: empty, turns: 1 })
    ]
  },
  'find-occurrence': {
    reply: 'TOP comets\n\n' + 'A paragraph between the matches.\n\n'.repeat(65) + 'BOTTOM co**met**s',
    steps: [
      ...completedSession().slice(0, -1),
      { op: 'resize', width: 800, height: 600 },
      wait({ width: 800, height: 600, editor: true }),
      { op: 'action', action: 'find' },
      wait({ search_field: true }),
      { op: 'input', target: 'search', text: 'comet', submit: false },
      wait({ search_field: true, find_position: [1, 2], find_edge: 'start' }),
      capture,
      // Navigating within the same query supersedes a delayed Close.
      { op: 'hold_ordinary' },
      { op: 'focus_current_close' },
      wait({ close_focused: true }),
      press('space'),
      wait({ selecting: true, session: true, find_position: [1, 2] }),
      { op: 'action', action: 'find' },
      wait({ search_field: true, find_position: [1, 2] }),
      press('right'),
      { op: 'input', target: 'search', text: '', submit: true },
      { op: 'release_dispatch' },
      wait({ selecting: false, session: true, search_field: true, find_position: [2, 2], find_edge: 'end' }),
      capture,
      press('up'),
      wait({ search_field: true, find_position: [1, 2], find_edge: 'start' }),
      capture,
      // The updated query is still settling when the user scrolls away.
      // Only a later explicit Next should move the reader to the end.
      { op: 'input', target: 'search', text: 's', submit: false },
      { op: 'scroll', x: 540, y: 310, delta: -650 },
      wait({ search_field: true, find_position: [1, 2], find_edge: 'middle' }),
      { op: 'input', target: 'search', text: '', submit: true },
      wait({ search_field: true, find_position: [2, 2], find_edge: 'end' }),
      press('escape'),
      wait({ search: false, editor: true, draft_bytes: 0 })
    ]
  },
  'palette-selection': {
    reply: 'Skylark and snowfall.',
    steps: [
      ...completedSession(),
      { op: 'action', action: 'new_tab' },
      wait({ tabs: 2, session: false, editor: true, can_go_back: true }),
      { op: 'text', text: unsent },
      { op: 'hold_ordinary' },
      { op: 'fill_ordinary' },
      wait({ ordinary_full: true }),
      { op: 'action', action: 'search' },
      wait({ search_field: true }),
      { op: 'input', target: 'search', text: 'skyl', submit: false },
      wait({ search_field: true, palette_messages: 1 }),
      { op: 'input', target: 'search', text: '', submit: true },
      // A full command lane must not move focus, the active editor or the query.
      wait({ search_field: true, palette_retry: true, session: false, draft_bytes: unsent.length }),
      { op: 'release_dispatch' },
      wait({ ordinary_full: false, search_field: true, palette_retry: true }),
      { op: 'input', target: 'search', text: '', submit: true },
      wait({ search_field: true, palette_messages: 1 }),
      { op: 'hold_ordinary' },
      { op: 'input', target: 'search', text: '', submit: true },
      wait({ search_field: true, selecting: true, session: false }),
      // An accepted selection belongs to the old query only.
      { op: 'input', target: 'search', text: 'ark', submit: false },
      { op: 'release_dispatch' },
      wait({ search_field: true, selecting: false, palette_messages: 1, session: false }),
      { op: 'check_draft', text: unsent, new_session: true },
      { op: 'input', target: 'search', text: '', submit: true },
      wait({ session: true, search_field: true, find_position: [1, 1], turns: 1 }),
      capture,
      press('escape'),
      wait({ search: false, editor: true })
    ]
  },
  'window-commands': {
    reply: 'Completed',
    steps: windowCommandSteps(process.platform)
  },
  'panel-deleted': {
    reply: 'Completed',
    steps: [
      ...completedSession().slice(0, -1),
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      { op: 'focus_new_panel' },
      press('space'),
      panel('new'),
      // The launcher only has Git and the initial directory, no parked file tab.
      { op: 'focus_panel_search' },
      { op: 'input', target: 'panel_search', text: 'review', submit: false },
      { op: 'input', target: 'panel_search', text: '', submit: true },
      panel('file'),
      wait({ file_open: 'review.txt', file_first_line: 'Deleted from the workspace.' }),
      { op: 'focus_panel_tab_close' },
      press('space'),
      panel('changes'),
      { op: 'focus_new_panel' },
      press('space'),
      panel('new'),
      { op: 'focus_open_files' },
      press('space'),
      panel('files'),
      { op: 'focus_file_tree' },
      press('home'),
      wait({ tree_name: 'review.txt' }),
      capture,
      press('space'),
      panel('file'),
      wait({ file_open: 'review.txt', file_first_line: 'Deleted from the workspace.', panel_tab_focused: true }),
      capture,
      // Leave the deleted tab parked. Reopening this path must read its new contents.
      press('left'),
      press('panel_enter'),
      panel('files'),
      { op: 'mark', name: 'restore-file' },
      { op: 'await_signal', name: 'file-restored' },
      refreshFiles(),
      panel('files'),
      { op: 'focus_file_tree' },
      press('home'),
      wait({ tree_name: 'review.txt' }),
      press('space'),
      panel('file'),
      wait({
        file_open: 'review.txt',
        file_first_line: 'Recreated in the workspace.',
        panel_diffs: [['review.txt', ['-initial', '+Recreated in the workspace.']]],
        turns: 1
      }),
      capture
    ]
  },
  'panel-workspace-keys': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      { op: 'focus_new_panel' },
      press('space'),
      panel('new'),
      { op: 'focus_open_files' },
      press('space'),
      panel('files'),
      wait({ panel_tab_focused: true }),
      { op: 'focus_file_tree' },
      press('home'),
      wait({ tree_name: 'alpha.txt' }),
      // A single-letter search would land on romeo.txt after baker.txt.
      { op: 'input', target: 'file_tree', text: 'br', submit: false },
      wait({ tree_name: 'bravo.txt' }),
      capture,
      { op: 'input', target: 'file_tree', text: '/', submit: false },
      { op: 'input', target: 'panel_search', text: 'rome', submit: false },
      wait({ file_match: 'romeo.txt' }),
      press('down'),
      { op: 'mark', name: 'rename-selection' },
      { op: 'await_signal', name: 'selection-renamed' },
      refreshFiles(),
      panel('files'),
      { op: 'focus_panel_search' },
      capture,
      // Explicit selection was removed. Enter must not follow the row number.
      { op: 'input', target: 'panel_search', text: '', submit: true },
      wait({ panel_kind: 'files', file_open: null, file_match: null }),
      // No row exists above a removed selection. Up cannot choose a new path implicitly.
      press('up'),
      { op: 'input', target: 'panel_search', text: '', submit: true },
      press('down'),
      wait({ file_match: 'romero.txt' }),
      press('escape'),
      wait({ file_match: null, panel_kind: 'files', tree_name: 'bravo.txt' }),
      { op: 'focus_file_tree' },
      press('space'),
      wait({ file_open: 'bravo.txt' }),
      panel('file'),
      wait({ panel_tab_focused: true }),
      // A file stays right of the tools. Files opens only on Enter.
      press('move_panel_left'),
      wait({ panel_kind: 'file', panel_tab_focused: true, panel_tabs: ['Files', 'bravo.txt'] }),
      press('home'),
      press('panel_enter'),
      panel('files'),
      capture,
      press('end'),
      press('panel_enter'),
      panel('file'),
      // A held key must not close the next tab as it inherits focus.
      press('hold_panel_delete'),
      panel('files'),
      wait({ panel_tab_focused: true, turns: 1, draft_bytes: 0 }),
      { op: 'focus_panel_search' },
      { op: 'input', target: 'panel_search', text: 'brav', submit: false },
      wait({ file_match: 'bravo.txt' }),
      capture,
      { op: 'input', target: 'panel_search', text: '', submit: true },
      panel('file'),
      wait({ file_open: 'bravo.txt', file_wrap: true }),
      ...fileAction('focus_wrap_lines', 'up'),
      wait({ file_open: 'bravo.txt', file_wrap: false }),
      ...fileAction('focus_expand_file', 'up', 'up'),
      wait({ file_expanded: true, file_wrap: false }),
      { op: 'action', action: 'new_tab' },
      { op: 'action', action: 'keyboard_shortcuts' },
      { op: 'action', action: 'find' },
      wait({ file_expanded: true, menu: null, search: false, editor: false, tabs: 1, turns: 1 }),
      { op: 'files', gesture: 'enter' },
      { op: 'files', gesture: 'drop' },
      wait({ file_expanded: true, draft_bytes: 0, preparing_files: false, draft_files: 0, file_drag: false }),
      capture,
      press('escape'),
      wait({ file_expanded: false, file_open: 'bravo.txt', file_wrap: false, turns: 1 }),
      capture,
      ...keepTab('bravo.txt'),
      { op: 'focus_new_panel' },
      press('space'),
      panel('new'),
      { op: 'focus_panel_search' },
      { op: 'input', target: 'panel_search', text: 'baker', submit: false },
      { op: 'input', target: 'panel_search', text: '', submit: true },
      panel('file'),
      wait({ panel_tab_focused: true, file_open: 'baker.txt', turns: 1, draft_bytes: 0 }),
      capture,
      // Drag an inactive file across another. The active document must not change.
      wait({ panel_tabs: ['Files', 'bravo.txt', 'baker.txt'], panel_preview: 'baker.txt' }),
      panelPointer('press', 'bravo.txt'),
      panelPointer('drag', 'bravo.txt'),
      wait({ dragging: true }),
      panelPointer('drag', 'baker.txt'),
      panelPointer('release', 'baker.txt'),
      wait({ dragging: false, panel_tabs: ['Files', 'baker.txt', 'bravo.txt'], file_open: 'baker.txt' }),
      panelPointer('context', 'baker.txt'),
      press('up'),
      capture,
      press('popup_enter'),
      wait({ panel_tabs: ['Files', 'bravo.txt', 'baker.txt'], panel_tab_focus: 'baker.txt', file_open: 'baker.txt' }),
      { op: 'action', action: 'toggle_sidebar' },
      wait({ sidebar: false, inspector: true, file_open: 'baker.txt' })
    ],
    // Relaunch without a resize or provider command. Window state applies to
    // the new draft, while the open file belongs to the original Session.
    reopen: [
      wait({ online: true, sidebar: false, inspector: false, session: false, sessions: 1 }),
      { op: 'action', action: 'toggle_sidebar' },
      wait({ sidebar: true, activity: false }),
      sidebar('activity'),
      wait({ activity: true }),
      sidebar('open'),
      panel('file'),
      wait({
        inspector: true,
        file_open: 'baker.txt',
        panel_tabs: ['Files', 'bravo.txt', 'baker.txt'],
        panel_preview: 'baker.txt',
        turns: 1,
        draft_bytes: 0
      }),
      capture,
      ...keepTab('baker.txt'),
      ...['alpha', 'romero'].flatMap((text) => [
        { op: 'focus_new_panel' },
        press('space'),
        panel('new'),
        { op: 'focus_panel_search' },
        { op: 'input', target: 'panel_search', text },
        { op: 'input', target: 'panel_search', text: '', submit: true },
        wait({ panel_loaded: true, panel_tab_focus: text + '.txt', file_open: text + '.txt' }),
        ...keepTab(text + '.txt')
      ]),
      { op: 'resize', width: 1104, height: 740 },
      wait({ width: 1104, height: 740, panel_tabs: crowdedTabs, panel_edges: [true, false] }),
      press('home'),
      press('right'),
      wait({ panel_tab_focus: 'bravo.txt', file_open: 'romero.txt', panel_edges: [false, true] }),
      capture,
      press('panel_enter'),
      wait({ panel_loaded: true, file_open: 'bravo.txt', file_first_line: 'bravo.txt' }),
      press('end'),
      wait({ panel_tab_focus: 'romero.txt', file_open: 'bravo.txt', panel_edges: [true, false] }),
      press('panel_enter'),
      wait({ panel_loaded: true, file_open: 'romero.txt', file_first_line: 'romeo.txt' }),
      // Return to the same file before hiding the panel.
      press('home'),
      press('right'),
      press('right'),
      press('panel_enter'),
      wait({ panel_loaded: true, file_open: 'baker.txt', panel_tabs: crowdedTabs }),
      // The header control hides this panel. The Changes shortcut would switch tools.
      { op: 'click_side_panel' },
      wait({ inspector: false }),
      { op: 'click_side_panel' },
      wait({ panel_loaded: true, file_open: 'baker.txt', panel_tabs: crowdedTabs }),
      capture
    ]
  },
  'panel-button-keys': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      // A tool is only its icon. New tab has the button.
      { op: 'focus_new_panel' },
      press('space'),
      panel('new'),
      { op: 'focus_panel_tab_close' },
      press('shift_space'),
      panel('new'),
      press('space'),
      panel('changes'),
      capture
    ]
  },
  'extension-button-keys': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'text', text: unsent },
      { op: 'check_draft', text: unsent },
      click(140, 126),
      wait({ extensions: true, extension_page: 'browse' }),
      { op: 'focus_extension_ask' },
      press('shift_space'),
      wait({ extensions: true, tabs: 1 }),
      press('space'),
      wait({ extensions: false, editor: true, session: false, tabs: 2 }),
      { op: 'check_draft', text: 'Find and set up an extension that can ', new_session: true },
      { op: 'action', action: 'previous_tab' },
      wait({ editor: true, session: true, tabs: 2, turns: 1 }),
      { op: 'check_draft', text: unsent },
      capture
    ]
  },
  'sidebar-peek': {
    reply: 'Completed',
    steps: [
      ...completedSession().slice(0, -1),
      { op: 'focus_sidebar_toggle' },
      wait({ visible: true, sidebar: true, sidebar_toggle_focused: true }),
      press('space'),
      wait({ sidebar: false, sidebar_peek: false, sidebar_toggle_focused: true }),
      capture,
      // 1280 px main panel. The five controls sit at bottom left.
      click(72, 824),
      wait({ menu: 'usage' }),
      press('escape'),
      // Focus returns to Usage. Prove it can reopen from the keyboard.
      wait({ menu: null, editor: false, focus_rendered: true }),
      press('space'),
      wait({ menu: 'usage' }),
      press('escape'),
      wait({ menu: null, editor: false, focus_rendered: true }),
      hitArchive('composer'),
      wait({ editor: true }),
      { op: 'text', text: 'unfinished' },
      wait({ draft_bytes: 10 }),
      pointer('move', 4, 320),
      wait({ sidebar: false, sidebar_peek: true, editor: true }),
      // Crossing out to the left need not produce an in-window mouse move.
      pointer('exit', 0, 320),
      wait({ sidebar_peek: false, editor: true }),
      pointer('move', 4, 320),
      wait({ sidebar_peek: true }),
      // Escape cancels a pending hover without shielding the sidebar.
      pointer('move', 112, 232),
      wait({ session_preview: 'pending' }),
      press('escape'),
      wait({ sidebar_peek: false, session_preview: null, editor: true }),
      pointer('move', 600, 320),
      pointer('move', 4, 320),
      wait({ sidebar_peek: true }),
      pointer('move', 112, 232),
      wait({ session_preview: previewOf(question), sidebar_peek: true }),
      capture,
      press('escape'),
      wait({ sidebar_peek: true, session_preview: null, editor: true, draft_bytes: 10 }),
      press('escape'),
      wait({ sidebar: false, sidebar_peek: false, stop_armed: false, editor: true, draft_bytes: 10 }),
      { op: 'check_draft', text: 'unfinished' },
      pointer('move', 600, 320),
      // Drag the existing Session out over a different tab. The floating
      // list withdraws without destroying the source before mouse-up.
      { op: 'action', action: 'new_tab' },
      wait({ tabs: 2, session: false, editor: true }),
      pointer('move', 4, 320),
      wait({ sidebar_peek: true }),
      pointer('press', 87, 237),
      pointer('drag', 124, 239),
      wait({ dragging: true }),
      pointer('drag', 510, 18),
      wait({ sidebar_peek: false, dragging: true, session: false }),
      pointer('release', 510, 18),
      wait({ dragging: false, sidebar: false, sidebar_peek: false, session: true, tabs: 2, editor: true }),
      { op: 'check_draft', text: 'unfinished' },
      { op: 'resize', width: 960, height: 760 },
      wait({ width: 960, height: 760, sidebar: false, sidebar_peek: false }),
      capture,
      // The narrow Awake button is the final control in the 40 px rail.
      pointer('move', 4, 320),
      wait({ sidebar_peek: true }),
      press('escape'),
      wait({ sidebar_peek: false }),
      pointer('exit', 0, 320),
      pointer('move', 4, 320),
      wait({ sidebar_peek: true }),
      pointer('move', 600, 320),
      wait({ sidebar_peek: false }),
      click(20, 736),
      wait({ menu: 'awake' }),
      press('escape'),
      wait({ menu: null, editor: true }),
      pointer('move', 4, 320),
      wait({ sidebar: false, sidebar_peek: true }),
      click(55, 733),
      wait({ sidebar_peek: true, menu: 'updates' }),
      pointer('move', 600, 320),
      wait({ sidebar_peek: true, menu: 'updates' }),
      press('escape'),
      wait({ sidebar_peek: true, menu: null }),
      pointer('move', 615, 320),
      wait({ sidebar: false, sidebar_peek: false, stop_armed: false, draft_bytes: 10 }),
      { op: 'check_draft', text: 'unfinished' },
      click(20, 632),
      wait({ settings: true, sidebar: false, sidebar_peek: false }),
      capture
    ]
  },
  'session-menu-keys': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'focus_sidebar_toggle' },
      wait({ sidebar: true, sidebar_toggle_focused: true }),
      press('space'),
      wait({ sidebar: false, sidebar_toggle_focused: true }),
      press('space'),
      wait({ sidebar: true, sidebar_toggle_focused: true }),
      { op: 'focus_tab_actions' },
      wait({ menu: null, tab_actions_focused: true }),
      press('menu_enter'),
      wait({ menu: 'session' }),
      capture,
      wait({ rename_focused: true, session_editing: false }),
      press('up'),
      wait({ rename_focused: true, session_pinned: false }),
      press('down'),
      wait({ pin_focused: true }),
      press('tab'),
      wait({ pin_focused: true }),
      press('shift_tab'),
      wait({ pin_focused: true }),
      press('end'),
      wait({ delete_focused: true }),
      press('down'),
      wait({ delete_focused: true }),
      press('page_up'),
      wait({ rename_focused: true }),
      press('page_down'),
      wait({ delete_focused: true }),
      press('home'),
      wait({ rename_focused: true }),
      press('down'),
      wait({ pin_focused: true }),
      press('menu_enter'),
      wait({ menu: null, session_pinned: true, session_editing: false, tab_actions_focused: true }),
      press('menu_enter'),
      wait({ menu: 'session', rename_focused: true }),
      press('down'),
      wait({ pin_focused: true }),
      press('space'),
      wait({ menu: null, session_pinned: false, tab_actions_focused: true }),
      press('down'),
      wait({ menu: 'session', rename_focused: true }),
      press('escape'),
      wait({ menu: null, tab_actions_focused: true }),
      press('space'),
      wait({ menu: 'session', rename_focused: true }),
      press('escape'),
      wait({ menu: null, tab_actions_focused: true }),
      press('down'),
      wait({ menu: 'session', rename_focused: true }),
      press('menu_enter'),
      wait({ session_editing: true, rename_focused: false }),
      capture,
      press('escape'),
      wait({ menu: null, session_editing: false, editor: true }),
      click(475, 18),
      wait({ menu: 'session', rename_focused: false }),
      capture,
      press('escape'),
      wait({ menu: null, session_editing: false, turns: 1, draft_bytes: 0 })
    ]
  },
  'remote-pairing-focus': {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: unsent },
      { op: 'sample_pairing', device: 1 },
      wait({ dialog: true, pairing_sample: 1, editor: false, settings: false }),
      { op: 'sleep', ms: 1100 },
      press('dialog_enter'),
      wait({ dialog: true, pairing_sample: 1, sessions: 0 }),
      capture,
      { op: 'sample_pairing', device: 2 },
      wait({ dialog: true, pairing_sample: 2, editor: false }),
      press('dialog_enter'),
      wait({ dialog: true, pairing_sample: 2, sessions: 0 }),
      capture,
      press('escape'),
      wait({ dialog: false, editor: true }),
      { op: 'check_draft', text: unsent, new_session: true },
      { op: 'sample_pairing', device: 3 },
      wait({ dialog: true, pairing_sample: 3, editor: false }),
      { op: 'sample_pairing', device: null },
      wait({ dialog: false, editor: true, sessions: 0 }),
      { op: 'check_draft', text: unsent, new_session: true },
      capture
    ]
  },
  'remote-offline-grant': offlineGrant(),
  'remote-offline-write-error': offlineGrant(true),
  remote: {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, sessions: 0, editor: true, draft_bytes: 0 }),
      { op: 'add_remote_project' },
      wait({ project_selected: true, projects: 1, target_blocked: false, editor: true, draft_bytes: 0 }),
      { op: 'text', text: 'Read fixture.txt and summarize this project.' },
      { op: 'check_draft', text: 'Read fixture.txt and summarize this project.', new_session: true },
      press('enter'),
      wait({ sessions: 1, status: 'completed', turns: 1, draft_bytes: 0 }),
      capture,
      { op: 'remote_host' },
      wait({ sessions: 2, status: 'completed', turns: 2, draft_bytes: 0 }),
      capture
    ]
  },
  'removed-offline': removedOffline(false),
  'removed-closed-offline': removedOffline(true),
  'archive-offline': {
    reply: 'Completed',
    steps: [
      ...openSettingsArchive(),
      { op: 'subscription_gaps' },
      wait({ online: false, settings_page: 'Archive' }),
      { op: 'hold_reconnect' },
      hitArchive('open'),
      wait({ online: false, settings_page: 'Archive', session: false }),
      capture,
      { op: 'release_reconnect' },
      wait({ online: true, settings_page: 'Archive' }),
      hitArchive('open'),
      wait({ settings: false, archive_history: true, sessions: 0, turns: 1 }),
      { op: 'check_no_composer' },
      capture
    ]
  },
  'provider-removal-race': {
    reply: 'Completed',
    steps: [
      ...typedQuestion(),
      { op: 'hold_ordinary' },
      press('enter'),
      wait({ sending: true, sessions: 0 }),
      { op: 'action', action: 'settings' },
      wait({ settings_page: 'General' }),
      click(384, 484),
      wait({ settings_page: 'Providers' }),
      click(1220, 207),
      click(1150, 242),
      wait({ reviewed_sessions: 0 }),
      capture,
      // A first send ahead of Remove has not published its Session yet.
      click(648, 210),
      wait({ removing_provider: true }),
      { op: 'release_dispatch' },
      wait({
        sessions: 1,
        reviewed_sessions: null,
        removing_provider: false,
        default_removed: false,
        status: 'completed'
      }),
      capture,
      click(1220, 207),
      click(1150, 242),
      wait({ reviewed_sessions: 1, default_removed: false }),
      capture
    ]
  },
  'archive-refresh': {
    reply: 'Completed',
    steps: [
      ...openSettingsArchive(),
      capture,
      hitArchive('settings_restore'),
      // The receipt, Session event and settings sync describe the same restore.
      wait({ sessions: 1, settings_archive: { reads: 2, rows: 0, settled: true, restore_focused: true } }),
      capture,
      // Restoring here has no open transcript to force a full Settings refresh.
      click(384, 484),
      wait({ settings_page: 'Providers', default_removed: false }),
      click(1220, 207),
      click(1150, 242),
      wait({ reviewed_sessions: 1, default_removed: false }),
      capture
    ]
  },
  'archive-restore-race': {
    reply: 'Completed',
    steps: [
      ...openSettingsArchive(),
      { op: 'subscription_gaps' },
      wait({ online: false, settings_page: 'Archive' }),
      { op: 'hold_reconnect' },
      { op: 'hold_ordinary' },
      hitArchive('settings_restore'),
      wait({ settings_archive: { reads: 1, rows: 1, settled: false, restore_focused: true } }),
      { op: 'rearchive_session' },
      { op: 'release_dispatch' },
      // Wait for the stale Restore receipt before allowing a replacement snapshot.
      wait({ online: false, settings_archive: { reads: 1, rows: 1, settled: true, restore_focused: true } }),
      capture,
      { op: 'release_reconnect' },
      wait({
        online: true,
        sessions: 0,
        settings_archive: { reads: 2, rows: 1, settled: true, restore_focused: true }
      }),
      hitArchive('open'),
      wait({ settings: false, archive_history: true, sessions: 0, turns: 1 }),
      { op: 'check_no_composer' },
      capture
    ]
  },
  'archive-restore-offline': {
    reply: 'Completed',
    steps: [
      ...openSettingsArchive(),
      { op: 'subscription_gaps' },
      wait({ online: false, settings_page: 'Archive' }),
      { op: 'hold_reconnect' },
      hitArchive('settings_restore'),
      wait({ online: false, settings_archive: { reads: 1, rows: 0, settled: true, restore_focused: true } }),
      capture,
      { op: 'release_reconnect' },
      wait({
        online: true,
        sessions: 1,
        settings_archive: { reads: 2, rows: 0, settled: true, restore_focused: true }
      }),
      capture
    ]
  },
  'archive-undo': {
    reply: 'Completed',
    steps: [
      ...completedSession().slice(0, -1),
      wait({ visible: true, sidebar: true, activity: false, menu: null }),
      sidebar('activity'),
      wait({ ...listedReply, ...undoSettled }),
      capture,
      // Find is non-modal. Undo still owns the previously selected Session.
      { op: 'action', action: 'find' },
      wait({ search: true, search_field: true }),
      ...archiveToOffer,
      capture,
      // With no new choice, Undo should reopen the original conversation.
      sidebar('undo'),
      wait({ ...listedReply, ...undoSettled, tabs: 2 }),
      capture,
      // Prepare the other tab before archiving again. Typing after the
      // archive would mask a missed New Session action on the fallback tab.
      { op: 'action', action: 'new_session' },
      wait({ session: false, editor: true, tabs: 2, draft_bytes: 0 }),
      { op: 'text', text: unsent },
      { op: 'check_draft', text: unsent, new_session: true },
      { op: 'action', action: 'next_tab' },
      wait({ ...listedReply, tabs: 2 }),
      ...archiveToOffer,
      { op: 'action', action: 'new_session' },
      wait({ ...undoOffered, editor: true, tabs: 1, draft_bytes: unsent.length }),
      capture,
      sidebar('undo'),
      // A Session event can arrive before the restore receipt. Check the
      // selected draft only once both have been processed.
      wait({ ...undoSettled, visible: true, sessions: 1, session: false, tabs: 1, draft_bytes: unsent.length }),
      { op: 'check_draft', text: unsent, new_session: true },
      capture,
      sidebar('open'),
      wait({ ...listedReply, ...undoSettled }),
      ...copyReply(['Completed']),
      capture
    ]
  },
  'archive-tray': {
    reply: archivedReply,
    steps: [
      ...completedSession(),
      click(475, 18),
      wait({ menu: 'session' }),
      hitArchive('archive'),
      wait({ sessions: 0, session: false, menu: null, editor: true }),
      { op: 'text', text: unsent },
      sidebar('archived'),
      wait({ archive_open: true, menu: null, archived_rows: 1 }),
      capture,
      sidebar('read_archived'),
      wait({ archive_tab: true, archive_history: true, editor: false, sessions: 0, history: true }),
      { op: 'check_no_composer' },
      capture,
      wait({ archive_tab: true, editor: false, sessions: 0 }),
      sidebar('archived'),
      wait({ archive_open: false, archived_rows: null, archive_tab: true }),
      sidebar('archived'),
      wait({ archive_open: true, archived_rows: 1, sessions: 0 }),
      { op: 'subscription_gaps' },
      wait({ online: false, archive_tab: true, archive_history: true }),
      { op: 'hold_reconnect' },
      ...copyReply([archivedReply]),
      wait({ online: false, archive_tab: true, editor: false, sessions: 0 }),
      { op: 'release_reconnect' },
      wait({
        online: true,
        archive_undo: true,
        archive_open: true,
        archived_rows: 1,
        archive_tab: true,
        archive_history: true
      }),
      { op: 'hold_ordinary' },
      sidebar('restore'),
      wait({ tray_restoring: true, archive_undo: true }),
      sidebar('undo'),
      wait({ tray_restoring: true, archive_pending: false, archive_heading_focused: true }),
      { op: 'release_dispatch' },
      wait({ fault: false, archive_tab: false, history: true, archived_rows: 0, sessions: 1, turns: 1 }),
      capture,
      { op: 'action', action: 'previous_tab' },
      wait({ session: false, editor: true, draft_bytes: unsent.length }),
      { op: 'check_draft', text: unsent, new_session: true }
    ]
  },
  'activity-worktree': {
    reply: 'Completed',
    steps: [
      ...completedSession().slice(0, -1),
      wait({ visible: true, sidebar: true, activity: false, menu: null, activity_worktree: null }),
      { op: 'hold_ordinary' },
      sidebar('activity'),
      // The selected view must respond even while earlier commands occupy the engine.
      { ...wait({ ...listedReply, activity_worktree: 'activity-check' }), timeout_ms: 3500 },
      sidebar('settings'),
      wait({ menu: 'activity', activity_groups: [true, true], saved_activity: false }),
      sidebar('attention'),
      wait({ menu: 'activity', activity_groups: [false, true] }),
      sidebar('last_activity'),
      wait({ activity_groups: [false, false], saved_groups: [true, true], saved_activity: false }),
      press('escape'),
      { op: 'release_dispatch' },
      wait({
        ...listedReply,
        activity_worktree: 'activity-check',
        activity_groups: [false, false],
        saved_groups: [false, false],
        saved_activity: true,
        fault: false
      }),
      capture
    ]
  },
  'activity-archive': {
    reply: 'Completed',
    steps: [
      ...completedSession().slice(0, -1),
      wait({ visible: true, sidebar: true, activity: false, menu: null }),
      sidebar('activity'),
      wait(listedReply),
      // Right-click the active tab and locate a painted filter in its settings.
      sidebar('settings'),
      wait({ ...listedReply, menu: 'activity' }),
      sidebar('status'),
      capture,
      press('left'),
      wait({ ...listedReply, menu: 'activity' }),
      press('escape'),
      wait(listedReply),
      { op: 'action', action: 'new_session' },
      wait({ session: false, sessions: 1, editor: true }),
      // Give hover a frame to reveal the local row's direct archive button.
      sidebar('hover'),
      capture,
      sidebar('quick_archive'),
      wait({ visible: true, sessions: 0, session: false, editor: true, activity_current: false, menu: null }),
      sidebar('archived'),
      wait({ visible: true, menu: null, archive_open: true, archived_rows: 1, sessions: 0 }),
      sidebar('restore'),
      wait({ visible: true, menu: null, archived_rows: 0, sessions: 1, activity: true }),
      sidebar('open'),
      wait(listedReply),
      ...copyReply(['Completed']),
      hitArchive('composer'),
      wait({ editor: true }),
      { op: 'text', text: unsent },
      { op: 'check_draft', text: unsent },
      capture
    ]
  },
  'stop-before-receipt': stopBeforeReceipt(false),
  'intake-queue-race': stopBeforeReceipt(false, true),
  'stop-before-receipt-locked': stopBeforeReceipt(true),
  'late-first-receipt': lateFirstReceipt(false),
  'composing-first-receipt': lateFirstReceipt(false, true),
  'lost-first-receipt': lateFirstReceipt(true),
  'fork-lost-send': lostFork(true),
  'fork-unbound': lostFork(false),
  'lost-send-context': {
    reply: 'Completed',
    followupGate: 'start',
    steps: [
      ...loseSend(false),
      { op: 'mark', name: 'finish-followup' },
      wait({ status: 'completed', turns: 2, sending: false, delivery_uncertain: true, editor: true }),
      // Editing the last word starts a distinct draft. An earlier plain send
      // must neither lock out its first file nor claim it on confirmation.
      press('end'),
      { op: 'text', text: '!' },
      wait({ draft_bytes: followUp.length + 1, delivery_uncertain: true }),
      { op: 'paste_sample' },
      wait({ draft_files: 1, preparing_files: false, delivery_uncertain: true }),
      capture,
      { op: 'click_check_delivery' },
      wait({ delivery_uncertain: false, sending: false, turns: 2, draft_bytes: followUp.length + 1, draft_files: 1 }),
      capture
    ],
    reopen: [
      wait({ online: true, session: false, sessions: 1, sidebar: true, activity: false }),
      sidebar('activity'),
      wait({ activity: true }),
      sidebar('open'),
      wait({
        history: true,
        status: 'completed',
        turns: 2,
        draft_bytes: followUp.length + 1,
        draft_files: 1,
        delivery_uncertain: false
      }),
      capture
    ]
  },
  'lost-send-modifier': lostFollowup(false),
  'lost-send-steer': lostFollowup(true),
  'quit-composing': {
    steps: [
      wait({ online: true, sessions: 0, editor: true, draft_bytes: 0 }),
      { op: 'text', text: 'draft' },
      { op: 'check_draft', new_session: true, text: 'draft' },
      { op: 'mark', name: 'begin-lock' },
      { op: 'await_signal', name: 'locked' },
      press('preedit'),
      wait({ composing: true, editor: true, draft_bytes: 5 }),
      { op: 'action', action: 'quit' },
      wait({ composing: true, editor: true, closing: false, fault: true, draft_bytes: 5 }),
      { op: 'mark', name: 'refused' },
      { op: 'await_signal', name: 'writable' },
      capture,
      // Moving focus normally commits the composition. It must survive a cold open.
      { op: 'action', action: 'settings' },
      wait({ settings: true, composing: false }),
      { op: 'action', action: 'close_tab' },
      wait({ settings: false, editor: true, draft_bytes: 8 }),
      { op: 'check_draft', new_session: true, text: 'draftに' }
    ],
    reopen: [
      wait({ online: true, editor: true, sessions: 0, draft_bytes: 8 }),
      { op: 'check_draft', new_session: true, text: 'draftに' }
    ]
  },
  'draft-write-retry': {
    steps: [
      ...typedQuestion(),
      { op: 'check_draft', new_session: true, text: question },
      wait({ fault: false, sessions: 0, editor: true }),
      { op: 'mark', name: 'begin-lock' },
      { op: 'await_signal', name: 'locked' },
      { op: 'mark', name: 'before-edit' },
      { op: 'text', text: ' keep this unsent note' },
      press('enter'),
      wait({ fault: true, sessions: 0, sending: false, draft_bytes: unsent.length }),
      { op: 'mark', name: 'refused' },
      { op: 'await_signal', name: 'writable' },
      // Another edit retries the pending draft without pressing Send.
      { op: 'text', text: '!' },
      { op: 'check_draft', new_session: true, text: unsent + '!' },
      wait({ fault: false, sessions: 0, sending: false, draft_bytes: unsent.length + 1 })
    ],
    reopen: [
      wait({ online: true, editor: true, sessions: 0, sending: false, draft_bytes: unsent.length + 1 }),
      { op: 'check_draft', new_session: true, text: unsent + '!' }
    ]
  },
  'idle-composer': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      wait({ editor: true, visible: true, active_window: true }),
      // Keep the first input focused past the five-second caret timeout.
      { op: 'sleep', ms: 7000 },
      { op: 'mark', name: 'idle-start' },
      { op: 'sleep', ms: 5000 },
      { op: 'mark', name: 'idle-end' },
      { op: 'text', text: 'Still editing' },
      { op: 'check_draft', text: 'Still editing' }
    ]
  },
  'activity-idle': {
    reply: 'Completed',
    steps: [
      ...completedSession().slice(0, -1),
      wait({ visible: true, activity: false, sidebar: true, session_read: true, idle_only: true }),
      click(98, 168),
      wait({ ...idleActivity, sidebar_rows: 0, activity_current: false, activity_kept: false }),
      capture,
      // Let the read mark expire without sending another input event.
      { ...wait({ ...idleActivity, activity_current: true, activity_kept: true }), timeout_ms: 35000 },
      capture
    ]
  },
  screens,
  welcome,
  'question-multi': {
    steps: [
      ...typedQuestion(),
      press('enter'),
      promptState(1, 2),
      hitQuestion({ choice: 0 }),
      promptState(2, 2),
      hitQuestion({ choice: 0 }),
      promptState(2, 2, 1),
      hitQuestion({ choice: 1 }),
      wait({ question: { step: 2, count: 2, choices: [1, 2], bytes: 0, editing: false, locked: false } }),
      capture,
      hitQuestion('advance'),
      wait({
        status: 'completed',
        sessions: 1,
        turns: 1,
        question: null,
        draft_bytes: 0,
        fault: false,
        multi_answer_exact: true
      }),
      capture
    ]
  },
  'question-many': {
    steps: [
      ...typedQuestion(),
      press('enter'),
      promptState(1, 129),
      hitQuestion('field'),
      { op: 'input', target: 'answer', text: 'Violet', submit: true },
      promptState(2, 129),
      hitQuestion({ step: 0 }),
      promptState(1, 129, 0, 6),
      hitQuestion('field'),
      { op: 'input', target: 'answer', text: '', submit: true },
      ...[2, 34, 66, 98].map((first) => ({ op: 'answer_question_batch', first })),
      promptState(129, 129),
      hitQuestion({ step: 0 }),
      promptState(1, 129, 0, 6),
      hitQuestion({ step: 128 }),
      promptState(129, 129),
      hitQuestion('advance'),
      promptState(129, 129),
      wait({ fault: false, draft_bytes: 0 }),
      capture,
      hitQuestion({ choice: 1 }),
      promptState(129, 129, 2),
      hitQuestion('advance'),
      promptState(1, 129, 0, 6, false, true),
      { op: 'mark', name: 'reviewed-answer' },
      wait({ status: 'completed', sessions: 1, turns: 1, question: null, draft_bytes: 0, fault: false }),
      capture
    ]
  },
  'question-pair': { steps: answerPair() },
  'approval-once': approvalJourney(true),
  'approval-deny': approvalJourney(false),
  'question-receipt': { steps: reviewReceipt() },
  'main-retry': retryMessage(true, unsent),
  'main-retry-text': retryMessage(false, unsent),
  'main-retry-empty': retryMessage(false, ''),
  'recall-long': {
    reply: 'Completed',
    steps: [
      wait({ online: true, model_ready: true, editor: true, sessions: 0 }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'insert_long_message' },
      wait({ draft_bytes: 2 * 1024 * 1024 + 5 }),
      press('enter'),
      wait({ sessions: 1, status: 'completed', turns: 1, history: true, draft_bytes: 0, editor: true }),
      capture,
      press('up'),
      wait({ draft_bytes: 2 * 1024 * 1024 + 5, recalling: false, editor: true }),
      { op: 'text', text: '!' },
      { op: 'check_draft', long_prefix: true, text: '!' }
    ],
    reopen: [
      wait({ online: true, session: false, sessions: 1, sidebar: true, activity: false }),
      sidebar('activity'),
      wait({ activity: true }),
      sidebar('open'),
      wait({ history: true, status: 'completed', turns: 1, draft_bytes: 2 * 1024 * 1024 + 6 }),
      { op: 'check_draft', long_prefix: true, text: '!' },
      capture
    ]
  },
  'recall-text': {
    reply: 'Completed',
    steps: [
      ...completedSession(true),
      wait({ editor: true }),
      press('up'),
      wait({ draft_bytes: question.length, draft_files: 0, recalling: false }),
      { op: 'check_draft', text: question },
      capture,
      { op: 'text', text: ' @note' },
      wait({ suggestions: true, selected_suggestion: 'note-a.txt' }),
      press('down'),
      wait({ selected_suggestion: 'note-b.txt' }),
      press('up'),
      wait({ selected_suggestion: 'note-a.txt' }),
      press('enter'),
      wait({ suggestions: false, editor: true }),
      { op: 'check_draft', text: question + ' [note-a.txt](note-a.txt) ' }
    ]
  },
  'restore-stopped': {
    steps: [
      ...sendWithFiles(),
      wait({ sessions: 1, turns: 1, status: 'working', reply_bytes: 67, draft_files: 0, sending: false }),
      { op: 'click_stop' },
      wait({ status: 'interrupted', history: true, runtime_present: false, draft_bytes: 0 }),
      { op: 'check_draft', text: '' },
      capture,
      { op: 'hold_message_copy' },
      { op: 'click_edit_stopped' },
      wait({ recalling: true, editor: true, draft_bytes: 0, draft_files: 0 }),
      { op: 'text', text: 'x' },
      wait({ recalling: false, draft_bytes: 1, draft_files: 0 }),
      { op: 'release_message_copy' },
      { op: 'check_draft', text: 'x' },
      press('backspace'),
      { op: 'check_draft', text: '' },
      ...chooseSkill('tab'),
      { op: 'add_recall_quote' },
      press('up'),
      wait({ recalling: false, draft_bytes: 0, draft_files: 0 }),
      { op: 'check_draft', text: '' },
      { op: 'click_edit_stopped' },
      wait({ recalling: false, draft_bytes: question.length, draft_files: 2, editor: true }),
      { op: 'check_draft', text: question, recalled_files: true },
      capture,
      { op: 'text', text: '!' },
      { op: 'check_draft', text: question + '!', recalled_files: true }
    ]
  },
  'recall-message': {
    reply: 'Completed',
    steps: [
      ...sendWithFiles(true),
      wait({ sessions: 1, turns: 1, status: 'completed', runtime_present: false, editor: true, draft_files: 0 }),
      { op: 'check_draft', text: '' },
      capture,
      // Up in a written draft can move the caret. Return to the end to clear it.
      { op: 'text', text: 'x' },
      press('up'),
      { op: 'check_draft', text: 'x' },
      press('right'),
      press('backspace'),
      { op: 'check_draft', text: '' },
      // Stall the copy before I/O. Clearing a typed character or returning to
      // the same editor must not resurrect a cancelled request.
      { op: 'hold_message_copy' },
      press('up'),
      wait({ recalling: true, draft_bytes: 0 }),
      capture,
      { op: 'text', text: 'x' },
      wait({ recalling: false, draft_bytes: 1 }),
      press('backspace'),
      { op: 'check_draft', text: '' },
      press('up'),
      wait({ recalling: true }),
      { op: 'action', action: 'new_tab' },
      wait({ tabs: 2, session: false }),
      { op: 'action', action: 'previous_tab' },
      wait({ session: true, editor: true, recalling: false }),
      { op: 'release_message_copy' },
      { op: 'check_draft', text: '' },
      press('up'),
      wait({ draft_bytes: question.length, draft_files: 2, editor: true, fault: false }),
      { op: 'check_draft', text: question, recalled_files: true },
      capture,
      // The caret should be ready to append. Files alone still count as a draft.
      { op: 'text', text: '!' },
      { op: 'check_draft', text: question + '!', recalled_files: true },
      ...Array.from(question + '!', () => press('backspace')),
      { op: 'check_draft', text: '', recalled_files: true },
      press('up'),
      capture,
      { op: 'check_draft', text: '', recalled_files: true }
    ]
  },
  // The model, then its effort, must reach the provider with the first message.
  'launch-choices': {
    secondModel: true,
    reply: 'Completed',
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, sessions: 0 }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      click(857, 454),
      wait({ menu: 'workspace', editor: false }),
      capture,
      press('escape'),
      wait({ menu: null, editor: true }),
      click(1180, 568),
      wait({ menu: 'model', editor: false }),
      click(1012, 533),
      wait({ menu: 'model', target_blocked: false }),
      press('right'),
      wait({ menu: 'model', target_blocked: false }),
      capture,
      press('escape'),
      wait({ menu: null, editor: true, sessions: 0 }),
      { op: 'text', text: question },
      wait({ draft_bytes: question.length, target_blocked: false }),
      press('enter'),
      wait({ sessions: 1, status: 'completed', draft_bytes: 0, fault: false })
    ]
  },
  'launch-menus': {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, sessions: 0, permission: 'manual' }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'click_workspace' },
      wait({ menu: 'checkout', workspace_ready: true, workspace_list: null }),
      capture,
      { op: 'key', key: 'right' },
      wait({ workspace_list: 'checkout' }),
      capture,
      ...switchList('down', 'base'),
      capture,
      ...switchList('down', 'checkout'),
      ...switchList('up', 'base'),
      ...switchList('home', 'checkout'),
      ...switchList('end', 'base'),
      press('escape'),
      wait({ menu: null, sessions: 0, editor: true }),
      click(360, 568),
      wait({ menu: 'permissions' }),
      { op: 'key', key: 'space' },
      wait({ menu: null, permission: 'read-only', editor: true }),
      capture,
      click(360, 568),
      wait({ menu: 'permissions' }),
      { op: 'key', key: 'down' },
      { op: 'key', key: 'space' },
      wait({ menu: null, permission: 'manual', editor: true, sessions: 0, fault: false }),
      capture
    ]
  },
  'draft-branch': {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, sessions: 0, permission: 'manual' }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: question },
      { op: 'click_workspace' },
      wait({ menu: 'checkout', workspace_ready: true }),
      press('right'),
      wait({ workspace_list: 'checkout', branch_search: true }),
      capture,
      { op: 'branch_search', text: 'topic2' },
      press('down'),
      capture,
      press('choose_branch'),
      wait({ menu: null, pending_branch: ['topic21', false, false], editor: true }),
      { op: 'check_draft', text: question, new_session: true },
      capture,
      click(360, 568),
      wait({ menu: 'permissions' }),
      press('space'),
      wait({ menu: null, permission: 'read-only', editor: true, pending_branch: ['topic21', false, false] }),
      { op: 'check_draft', text: question, new_session: true },
      capture,
      { op: 'click_workspace' },
      wait({ workspace_ready: true }),
      press('down'),
      press('right'),
      wait({ workspace_list: 'base', branch_search: true }),
      { op: 'branch_search', text: 'zzzz' },
      press('choose_branch'),
      wait({ workspace_list: 'base', branch_search: true }),
      capture,
      press('escape'),
      wait({ menu: null, editor: true, sessions: 0, pending_branch: ['topic21', false, false] }),
      { op: 'check_draft', text: question, new_session: true },
      { op: 'click_workspace' },
      wait({ workspace_ready: true }),
      press('down'),
      press('right'),
      wait({ workspace_list: 'base', branch_search: true }),
      { op: 'branch_search', text: 'topic05' },
      press('choose_branch'),
      wait({ menu: null, worktree_base: 'topic05', pending_branch: null, editor: true }),
      capture,
      { op: 'click_workspace' },
      wait({ workspace_ready: true }),
      press('right'),
      wait({ workspace_list: 'checkout', branch_search: true }),
      { op: 'branch_search', text: 'topic07' },
      press('choose_branch'),
      wait({
        menu: null,
        pending_branch: ['topic07', false, false],
        worktree_base: null,
        editor: true,
        sessions: 0,
        fault: false
      }),
      { op: 'check_draft', text: question, new_session: true },
      capture
    ]
  },
  'import-session': importSession(true),
  'import-read-only': importSession(false),
  'export-session': {
    steps: [
      ...importSession(true).steps,
      wait({ turns: 1, sample_exchanges: 1 }),
      { op: 'text', text: 'Keep this local draft' },
      { op: 'mark', name: 'imported' },
      { op: 'extend_sample_history' },
      click(1228, 18),
      wait({ details: true, details_ready: true, export: [true, false, null], turns: 1, sample_exchanges: 1 }),
      capture,
      // Opens "Continue in a terminal", and copies its command once it is open.
      { op: 'click_export' },
      { op: 'click_refresh' },
      wait({ export: [true, false, 2], sessions: 1, turns: 2, sample_exchanges: 2 }),
      { op: 'mark', name: 'appended' },
      capture,
      { op: 'click_refresh' },
      wait({ export: [true, false, 0], sessions: 1, turns: 2, sample_exchanges: 2 }),
      capture,
      // The isolated driver refuses access to the system clipboard.
      { op: 'click_export' },
      wait({ export: [true, true, 0], sample_exchanges: 2 }),
      { op: 'mark', name: 'handoff' },
      capture,
      { op: 'key', key: 'escape' },
      wait({ details: false, export: null, sessions: 1, turns: 2, sample_exchanges: 2, fault: false }),
      { op: 'check_draft', text: 'Keep this local draft' }
    ]
  },
  extensions: {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      click(140, 126),
      wait({ extensions: true, extension_page: 'browse' }),
      capture,
      // The window page has no extension tab or new-draft button.
      click(758, 18),
      wait({ extensions: true, session: true, tabs: 1 }),
      click(486, 219),
      wait({ extension_page: 'collection' }),
      capture,
      press('escape'),
      wait({ extensions: true, extension_page: 'browse', tabs: 1 }),
      { op: 'resize', width: 960, height: 700 },
      wait({ width: 960, height: 700 }),
      capture,
      press('escape'),
      wait({ extensions: false, session: true, status: 'completed', editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      click(140, 126),
      wait({ extensions: true }),
      { op: 'action', action: 'settings' },
      wait({ extensions: false, settings: true }),
      click(140, 126),
      wait({ extensions: true, settings: false }),
      // The existing Settings tab stays available when a Session is reopened.
      click(228, 18),
      wait({ extensions: false, session: true, status: 'completed', editor: true }),
      click(570, 18),
      wait({ settings: true }),
      // Back uncovers the Session. The same Settings tab can reopen it.
      click(228, 18),
      wait({ settings: false, session: true, editor: true, tabs: 1 }),
      click(570, 18),
      wait({ settings: true }),
      press('escape'),
      wait({ settings: false, session: true, editor: true, tabs: 1 }),
      capture
    ]
  },
  'settings-retry': {
    steps: [
      ...completedSession().slice(0, 3),
      click(20, 831),
      wait({ settings_page: 'General' }),
      { op: 'focus_sessions_page' },
      press('space'),
      wait({ settings_page: 'Sessions', sessions: 0 }),
      { op: 'hold_ordinary' },
      { op: 'fill_ordinary' },
      wait({ ordinary_full: true }),
      { op: 'focus_continue' },
      press('space'),
      { op: 'focus_resume' },
      press('space'),
      wait({
        unattended: {
          continuation: { selected: true, saved: false, busy: false, error: true },
          resume: { selected: true, saved: false, busy: false, error: true }
        }
      }),
      capture,
      { op: 'release_dispatch' },
      wait({ ordinary_full: false }),
      { op: 'focus_retry_continue' },
      press('space'),
      wait({
        unattended: {
          continuation: { selected: true, saved: true, busy: false, error: false },
          resume: { selected: true, saved: false, busy: false, error: true }
        }
      }),
      { op: 'focus_continue' },
      press('space'),
      { op: 'focus_resume' },
      press('space'),
      wait({
        sessions: 0,
        unattended: {
          continuation: { selected: false, saved: false, busy: false, error: false },
          resume: { selected: false, saved: false, busy: false, error: false }
        }
      }),
      capture,
      // Withhold setting events across Off. Selecting 30 days must now
      // require a fresh size preview and confirmation, even with no output.
      click(384, 414),
      wait({ settings_page: 'Archive', output_retention: { days: null, busy: false, review: null, bytes: null } }),
      click(1218, 335),
      click(1120, 399),
      wait({ output_retention: { days: null, busy: false, review: 7, bytes: 0 } }),
      click(674, 437),
      wait({ output_retention: { days: 7, busy: false, review: null, bytes: null } }),
      { op: 'subscription_gaps' },
      wait({ online: false, settings_page: 'Archive' }),
      { op: 'hold_reconnect' },
      click(1218, 370),
      click(1120, 407),
      wait({ online: false, output_retention: { days: null, busy: false, review: null, bytes: null } }),
      click(1218, 370),
      click(1120, 490),
      wait({ online: false, output_retention: { days: null, busy: false, review: 30, bytes: 0 } }),
      press('escape'),
      { op: 'release_reconnect' },
      wait({
        online: true,
        settings_page: 'Archive',
        output_retention: { days: null, busy: false, review: null, bytes: null }
      }),
      // Neither Cancel nor Escape can withdraw a removal already sent to
      // the engine. Keep the review open until its own receipt arrives.
      click(384, 484),
      wait({ settings_page: 'Providers', default_removed: false }),
      click(1220, 207),
      click(1150, 242),
      { op: 'hold_ordinary' },
      click(648, 210),
      click(562, 210),
      press('escape'),
      click(381, 106),
      wait({ settings_page: 'Providers', default_removed: false }),
      { op: 'release_dispatch' },
      wait({ settings_page: 'Providers', default_removed: true }),
      click(1156, 134),
      { op: 'hold_ordinary' },
      click(1206, 178),
      press('escape'),
      click(381, 106),
      wait({ settings_page: 'Providers', default_removed: true }),
      { op: 'release_dispatch' },
      wait({ settings_page: 'Providers', default_removed: false, model_ready: true }),
      // Escape closes setup first and leaves the restored provider listed.
      press('escape'),
      wait({ settings_page: 'Providers', default_removed: false }),
      { op: 'focus_sessions_page' },
      ...Array.from({ length: 5 }, () => press('shift_tab')),
      press('space'),
      wait({ settings_page: 'Appearance', text_sizes: [14, 14, 12] }),
      { op: 'focus_larger_conversation' },
      { op: 'hold_ordinary' },
      press('space'),
      press('space'),
      wait({ text_sizes: [14, 14, 12] }),
      { op: 'release_dispatch' },
      wait({ text_sizes: [14, 16, 12] }),
      press('escape'),
      wait({ settings: false, sessions: 0, text_sizes: [14, 16, 12] })
    ]
  },
  'local-log': {
    steps: [
      ...completedSession().slice(0, 3),
      click(20, 831),
      wait({ settings_page: 'General' }),
      { op: 'focus_open_log' },
      ...[true, false].flatMap((escape) => [
        wait({ settings_log: { open: false, loaded: false, reading: false, opener: true } }),
        press('space'),
        wait({ settings_log: { open: true, loaded: true, reading: true, opener: false } }),
        ...(escape ? [capture] : []),
        press('escape'),
        wait({ settings_page: 'General', settings_log: { open: false, loaded: false, reading: false, opener: true } })
      ]),
      press('escape'),
      wait({ settings: false, sessions: 0 })
    ]
  },
  'notification-session': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'action', action: 'new_session' },
      wait({ session: false, sessions: 1, editor: true }),
      { op: 'text', text: afterSend },
      wait({ draft_bytes: afterSend.length }),
      { op: 'action', action: 'settings' },
      wait({ settings_page: 'General' }),
      { op: 'open_notification', missing: false },
      wait({ settings: false, session: true, turns: 1, status: 'completed' }),
      capture,
      { op: 'open_notification', missing: true },
      wait({ session: false, notice: 'This session no longer exists.', draft_bytes: afterSend.length }),
      { op: 'check_draft', new_session: true, text: afterSend },
      capture
    ]
  },
  'whats-new': {
    steps: [
      ...completedSession().slice(0, 3),
      click(20, 831),
      wait({ settings_page: 'General' }),
      click(1168, 406),
      wait({ dialog: true }),
      capture,
      { op: 'scroll', x: 661, y: 520, delta: -450 },
      capture,
      press('escape'),
      wait({ dialog: false, settings_page: 'General' }),
      press('escape'),
      wait({ settings: false }),
      click(46, 832),
      wait({ menu: 'updates' }),
      click(99, 719),
      wait({ dialog: true, menu: null }),
      { op: 'resize', width: 960, height: 700 },
      wait({ width: 960, height: 700, dialog: true }),
      capture,
      press('escape'),
      wait({ dialog: false, settings: false, sessions: 0 })
    ]
  },
  'saved-images': {
    reply: 'Saved charts.',
    steps: [
      ...typedQuestion(),
      ...['enter', 'enter_alternate'].flatMap((gesture, index) => [
        { op: 'files', gesture },
        wait({ file_drag: true }),
        { op: 'files', gesture: 'drop' },
        wait({ draft_files: (index + 1) * 2, preparing_files: false, file_drag: false, editor: true }),
        { op: 'files', gesture: 'remove_sources' }
      ]),
      press('enter'),
      wait({ status: 'completed', reply: true, turns: 1, draft_files: 0, editor: true }),
      { op: 'text', text: 'keep' },
      click(1226, 18),
      wait({ details: true, details_ready: true, details_files: 4 }),
      capture,
      { op: 'click_detail_image' },
      wait({ attachment_content: 'image', saved_image_bgr: [227, 172, 78], editor: false }),
      capture,
      { op: 'mark', name: 'hold-chart' },
      { op: 'await_signal', name: 'chart-held' },
      press('right'),
      wait({ attachment_content: 'image', saved_image_bgr: [34, 100, 189] }),
      capture,
      press('left'),
      wait({ attachment_content: 'failed', editor: false }),
      capture,
      { op: 'mark', name: 'restore-chart' },
      { op: 'await_signal', name: 'chart-restored' },
      press('tab'),
      wait({ attachment_focus: 'close' }),
      press('tab'),
      wait({ attachment_focus: 'retry', attachment_content: 'failed' }),
      press('space'),
      wait({ attachment_content: 'image', saved_image_bgr: [227, 172, 78] }),
      capture,
      press('escape'),
      {
        ...wait({
          attachment_open: false,
          focus_rendered: true,
          stop_armed: false,
          turns: 1,
          draft_bytes: 4,
          queued: 0
        }),
        timeout_ms: 2500
      },
      { op: 'check_draft', text: 'keep' }
    ]
  },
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
      { op: 'hold_intake' },
      { op: 'files', gesture: 'drop' },
      wait({ preparing_files: true, file_drag: false }),
      { op: 'action', action: 'settings' },
      wait({ settings: true, closing: false, notice: null }),
      { op: 'action', action: 'quit' },
      wait({ closing: false, notice: 'Wait for attachments to finish before quitting.' }),
      { op: 'release_intake' },
      { op: 'action', action: 'close_tab' },
      wait({ settings: false, draft_files: 2, preparing_files: false, file_drag: false, editor: true, notice: null }),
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
      wait({ attachment_open: true, attachment_content: 'image', editor: false }),
      // Close is the picture's only control. Tab must stay on it both ways.
      press('tab'),
      { ...wait({ attachment_focus: 'close', editor: false }), timeout_ms: 1500 },
      press('shift_tab'),
      { ...wait({ attachment_focus: 'close', attachment_content: 'image', draft_bytes: 0 }), timeout_ms: 1500 },
      capture,
      press('escape'),
      wait({ attachment_open: false, focus_rendered: true, stop_armed: false, draft_bytes: 0 }),
      click(716, 185),
      wait({ attachment_open: true, attachment_content: 'text', editor: false }),
      // Reverse traversal must land on Copy without touching the system clipboard.
      press('shift_tab'),
      { ...wait({ attachment_focus: 'copy', editor: false }), timeout_ms: 1500 },
      press('tab'),
      wait({ attachment_focus: 'close', attachment_content: 'text', editor: false }),
      capture,
      press('escape'),
      wait({ attachment_open: false, focus_rendered: true, stop_armed: false, turns: 1, draft_bytes: 0 }),
      click(1226, 18),
      wait({ details: true, details_ready: true, details_files: 3 }),
      capture
    ]
  },
  'reply-image-tail': {
    // Broken references above the viewport must not use up the preview budget.
    reply: [...Array.from({ length: 24 }, (_, i) => '![Missing](' + i + '.png)'), '![Chart](chart.png)'].join('\n\n'),
    steps: [
      ...completedSession(),
      { ...wait({ gallery_position: [1, null], turns: 1, editor: true }), timeout_ms: 4000 },
      capture
    ]
  },
  'reply-gallery': {
    reply: '![Chart](chart.png)\n\n![Map](map.png)',
    steps: [
      ...completedSession().slice(0, -1),
      wait({ reply_thumbnail: true, gallery_position: [2, null], editor: true }),
      { op: 'text', text: 'keep' },
      wait({ draft_bytes: 4 }),
      { op: 'click_reply_image' },
      wait({ gallery: true, gallery_position: [2, 0] }),
      press('right'),
      wait({ gallery_position: [2, 1] }),
      { op: 'action', action: 'new_tab' },
      { op: 'action', action: 'settings' },
      { op: 'action', action: 'find' },
      wait({ gallery_focus: true, editor: false, turns: 1, draft_bytes: 4, tabs: 1, settings: false, search: false }),
      press('left'),
      wait({ gallery_focus: true, gallery_position: [2, 0], editor: false }),
      capture,
      press('escape'),
      wait({ gallery: false, thumbnail_focus: true, stop_armed: false, editor: false }),
      // Space must reopen the exact trigger rather than append to the draft.
      press('space'),
      wait({ gallery_focus: true, gallery_position: [2, 0] }),
      // Close is the only control: Tab reaches it and Space presses it.
      press('tab'),
      press('space'),
      wait({ gallery: false, thumbnail_focus: true, turns: 1, tabs: 1, draft_bytes: 4, queued: 0 }),
      { op: 'check_draft', text: 'keep' }
    ]
  },
  'live-card-retry': {
    reply: 'Local chart\n\n[Report](report.html)',
    html: liveReport,
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true, pages: empty }),
      { op: 'resize', width: 960, height: 850 },
      wait({ width: 960, height: 850, sidebar: true }),
      { op: 'text', text: question },
      press('enter'),
      wait({ status: 'completed', reply: true, turns: 1 }),
      { op: 'action', action: 'split' },
      wait({ panes: 2, tabs: 2, session: false }),
      { op: 'action', action: 'previous_tab' },
      { ...wait({ panes: 2, session: true, inspector: false, pages: missingReport }), timeout_ms: 35000 },
      capture,
      // A new read will now succeed. Only the reader's Retry may start it.
      { op: 'mark', name: 'restore-report' },
      { op: 'await_signal', name: 'report-restored' },
      { op: 'action', action: 'settings' },
      wait({ settings: true, pages: missingReport }),
      press('escape'),
      wait({ settings: false, pages: missingReport }),
      { op: 'action', action: 'toggle_panel' },
      panel('changes'),
      wait({ panes: 2, inspector: true, sidebar: true, width: 960 }),
      // Confirm the active conversation is actually covered in this split.
      { op: 'check_no_composer' },
      capture,
      { op: 'action', action: 'toggle_panel' },
      { ...wait({ inspector: false, pages: missingReport }), timeout_ms: 4000 },
      capture,
      hitOutput('page_retry'),
      { ...visibleCard, timeout_ms: 35000 },
      capture,
      // Dock Changes beside the reply before crossing the narrow-panel threshold.
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, panes: 2, sidebar: true, pages: pages(true) }),
      { op: 'action', action: 'toggle_panel' },
      { ...panel('changes'), timeout_ms: 4500 },
      wait({ inspector: true, panel_covers_editor: false, pages: pages(true) }),
      { op: 'focus_expand_reply' },
      press('space'),
      wait({ pages: pages(true, true) }),
      ...resizeExpandedReply(960, true),
      ...resizeExpandedReply(1280, false),
      press('escape'),
      wait({ pages: pages(true), reply_expand_focused: true, editor: false, draft_bytes: 0 }),
      capture,
      // Reopen by keyboard, then return while the originating button is absent.
      press('space'),
      wait({ pages: pages(true, true), draft_bytes: 0 }),
      ...resizeExpandedReply(960, true),
      press('escape'),
      wait({ pages: empty, inspector: true, panel_covers_editor: true, editor: false, draft_bytes: 0 }),
      { op: 'check_no_composer' },
      capture
    ]
  },
  'live-card': {
    reply: 'Local chart\n\n[Report](report.html)',
    html: liveReport,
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
      // Space should activate the original expand button, never the draft.
      press('space'),
      { ...wait({ pages: pages(true, true), draft_bytes: 0 }), timeout_ms: 3500 },
      press('escape'),
      wait({ pages: pages(true), reply_expand_focused: true, editor: false, draft_bytes: 0 }),
      { op: 'action', action: 'new_tab' },
      wait({ session: false, pages: empty }),
      capture,
      { op: 'action', action: 'previous_tab' },
      wait({ session: true }),
      visibleCard,
      capture,
      { op: 'action', action: 'settings' },
      wait({ settings: true, pages: empty }),
      capture,
      // End the run with a live child. Exit must drain this profile too.
      press('escape'),
      visibleCard,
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
  'session-preview': {
    reply: 'Completed',
    steps: [
      ...twoListedSessions(),
      { op: 'text', text: 'Keep editing' },
      { op: 'check_draft', text: 'Keep editing' },
      wait({ visible: true, active_window: true, sidebar: true, activity: false, session_preview: null }),
      capture,
      sidebar('hover_other'),
      wait({ session_preview: previewOf('Follow up'), editor: true }),
      capture,
      sidebar('hover_current'),
      wait({ session_preview: previewOf(question), editor: true }),
      capture,
      sidebar('hover_activity'),
      wait({ session_preview: null, activity: false, editor: true }),
      capture,
      sidebar('activity'),
      wait({ activity: true, menu: null, session_preview: null }),
      { op: 'focus_before_other_session' },
      wait({ other_session_focused: false, session_preview: null }),
      press('tab'),
      wait({ other_session_focused: true, session_preview: previewOf('Follow up') }),
      capture,
      press('escape'),
      wait({ other_session_focused: true, session_preview: null, sidebar: true, menu: null }),
      { op: 'check_draft', text: 'Keep editing' },
      capture
    ]
  },
  'session-keys': {
    reply: 'Completed',
    steps: [
      ...twoListedSessions(),
      press('session_up'),
      wait({ turns: 2, editor: true, draft_bytes: 0 }),
      { op: 'text', text: 'Keep editing' },
      press('session_down'),
      wait({ turns: 2, editor: true, draft_bytes: 12 }),
      { op: 'check_draft', text: 'Keep editing' },
      capture
    ]
  },
  // Opening a new Session replaces the tab whose draft just became saveable.
  'draft-write-replaced': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'mark', name: 'begin-lock' },
      { op: 'await_signal', name: 'locked' },
      { op: 'text', text: 'Keep editing' },
      wait({ fault: true, draft_bytes: 12 }),
      { op: 'mark', name: 'refused' },
      { op: 'await_signal', name: 'writable' },
      { op: 'action', action: 'new_session' },
      wait({ session: false, tabs: 1, editor: true, draft_bytes: 0, fault: false })
    ]
  },
  'history-race': {
    reply: 'Completed',
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: question },
      press('enter'),
      wait({ sessions: 1, status: 'completed', turns: 1, draft_bytes: 0, can_go_back: true }),
      capture,
      click(530, 18),
      wait({ session: false, tabs: 2, editor: true, can_go_back: true, target_blocked: false }),
      // A later edit cancels the pending selection without moving the cursor.
      { op: 'hold_ordinary' },
      click(228, 18),
      wait({ session: false, can_go_back: false }),
      click(580, 524),
      wait({ editor: true }),
      { op: 'text', text: 'Second task' },
      { op: 'release_dispatch' },
      wait({ session: false, can_go_back: true, draft_bytes: 11, fault: false }),
      { op: 'check_draft', text: 'Second task', new_session: true },
      // An earlier first send must not overwrite a later Back.
      { op: 'hold_ordinary' },
      press('enter'),
      wait({ sending: true, session: false, can_go_back: true }),
      click(228, 18),
      wait({ sending: true, session: false, can_go_back: false }),
      { op: 'release_dispatch' },
      wait({ session: true, sessions: 2, tabs: 2, can_go_forward: true, status: 'completed', editor: true }),
      capture,
      // Forward is still available through a window page. A later Back
      // there supersedes an in-flight Forward without consuming history.
      { op: 'action', action: 'settings' },
      wait({ settings: true, can_go_forward: true }),
      { op: 'hold_ordinary' },
      click(258, 18),
      wait({ settings: true, can_go_forward: false }),
      click(228, 18),
      wait({ settings: false, editor: true }),
      { op: 'release_dispatch' },
      wait({ session: true, can_go_forward: true, editor: true }),
      // Explicitly selecting the tab under Settings also cancels Forward,
      // even though the active tab itself has not changed.
      { op: 'action', action: 'settings' },
      wait({ settings: true, can_go_forward: true }),
      { op: 'hold_ordinary' },
      click(258, 18),
      wait({ settings: true, can_go_forward: false }),
      click(380, 18),
      wait({ settings: false, editor: true }),
      { op: 'release_dispatch' },
      wait({ session: true, can_go_forward: true, editor: true }),
      click(140, 126),
      wait({ extensions: true, can_go_forward: true }),
      click(258, 18),
      wait({
        extensions: false,
        editor: true,
        session: true,
        sessions: 2,
        status: 'completed',
        draft_bytes: 0,
        can_go_back: true,
        can_go_forward: false
      }),
      capture
    ]
  },
  'escape-stop': {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'text', text: question },
      press('enter'),
      wait({ sessions: 1, status: 'working', reply_bytes: 67, draft_bytes: 0, editor: true }),
      { op: 'action', action: 'find' },
      wait({ search: true, search_field: true, stop_armed: false }),
      press('preedit'),
      wait({ composing: true }),
      press('escape_repeat'),
      wait({ search: true, search_field: true, composing: false, status: 'working', stop_armed: false }),
      press('escape_repeat'),
      wait({ search: false, editor: true, stop_armed: false, status: 'working' }),
      press('escape'),
      wait({ stop_armed: true }),
      { op: 'action', action: 'toggle_sidebar' },
      press('escape_repeat'),
      wait({ stop_armed: true, status: 'working' }),
      press('escape'),
      wait({ status: 'interrupted', turns: 1, stop_armed: false }),
      capture
    ]
  },
  'covered-stream': coveredStream(false),
  'background-stream': coveredStream(true),
  'redraw-budget': redrawBudget,
  'queue-reading': queueWhileReading(),
  'queue-documents': {
    steps: [
      ...typedQuestion(),
      press('enter'),
      wait({ status: 'working', distinct_modes: true, reply_bytes: 67, editor: true }),
      { op: 'text', text: followUp },
      { op: 'files', gesture: 'enter' },
      wait({ file_drag: true }),
      { op: 'files', gesture: 'drop' },
      wait({ draft_files: 2, preparing_files: false, editor: true }),
      { op: 'files', gesture: 'remove_sources' },
      press('modified_enter'),
      wait({ queued: 1, queue_waiting: true, sending: false, draft_files: 0, draft_bytes: 0, fault: false }),
      capture,
      { op: 'click_stop' },
      wait({ status: 'interrupted', queued: 1, stop_pending: false }),
      capture
    ]
  },
  'covered-queue': coveredQueue(false),
  'covered-queue-save': coveredQueue(true),
  'queue-remove': {
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: question },
      press('enter'),
      wait({ sessions: 1, status: 'working', reply_bytes: 67, draft_bytes: 0, editor: true, queued: 0 }),
      capture,
      // Model search handles Escape as an action before the editor receives repeats.
      click(1100, 824),
      wait({ menu: 'model' }),
      press('preedit'),
      wait({ menu: 'model', composing: true }),
      press('escape_repeat'),
      wait({ menu: 'model', composing: false, stop_armed: false }),
      press('escape_repeat'),
      wait({ menu: null, editor: true, stop_armed: false }),
      press('escape'),
      wait({ stop_armed: true }),
      press('right'),
      wait({ stop_armed: false }),
      press('escape'),
      wait({ stop_armed: true, status: 'working' }),
      // Up can be consumed by the editor's MoveUp action before raw key events.
      press('up'),
      press('escape'),
      wait({ stop_armed: true, status: 'working', draft_bytes: question.length }),
      ...Array.from(question, () => press('backspace')),
      wait({ stop_armed: false, status: 'working', draft_bytes: 0 }),
      { op: 'text', text: queueText },
      press('enter'),
      wait({ status: 'working', turns: 1, queued: 1, queue_waiting: true, draft_bytes: 0, fault: false }),
      capture,
      { op: 'click_edit_queued' },
      wait({ queue_editor: true, stop_armed: false }),
      { op: 'input', target: 'queue', text: ' discard' },
      press('preedit'),
      wait({ queue_editor: true, composing: true }),
      press('escape_repeat'),
      wait({ queue_editor: true, composing: false, editing_queue: true, stop_armed: false }),
      press('escape_repeat'),
      wait({ editing_queue: false, stop_armed: false, queued_bytes: queueText.length, editor: true }),
      { op: 'text', text: unsent },
      { op: 'check_draft', text: unsent, queued_text: queueText },
      press('escape'),
      wait({ stop_armed: true, status: 'working' }),
      { op: 'click_edit_queued' },
      wait({ queue_editor: true, stop_armed: false }),
      press('end'),
      { op: 'input', target: 'queue', text: ' saved' },
      { op: 'action', action: 'find' },
      wait({ search: true, search_field: true, editing_queue: true, queue_editor: false }),
      { op: 'input', target: 'search', text: 'acceptance' },
      { op: 'click_queue_editor' },
      wait({ search: true, search_match: true, search_field: false, editing_queue: true, queue_editor: true }),
      press('escape_repeat'),
      wait({
        search: false,
        editor: false,
        editing_queue: true,
        queue_editor: true,
        stop_armed: false,
        queued_bytes: queueText.length,
        draft_bytes: unsent.length
      }),
      capture,
      // Send only Enter to the still-focused queue field. No refocus or retyping.
      { op: 'input', target: 'queue', text: '', submit: true },
      wait({
        editing_queue: false,
        queue_editor: false,
        status: 'working',
        turns: 1,
        queued: 1,
        queued_bytes: savedQueueText.length,
        queue_waiting: true,
        stop_armed: false,
        draft_bytes: unsent.length
      }),
      { op: 'check_draft', text: unsent, queued_text: savedQueueText },
      capture,
      { op: 'click_remove_queued' },
      wait({ status: 'working', turns: 1, queued: 0, fault: false }),
      { op: 'check_draft', text: unsent },
      capture,
      { op: 'click_stop' },
      wait({ status: 'interrupted', turns: 1, queued: 0, fault: false, can_go_back: true }),
      capture,
      click(228, 18),
      wait({ session: false, sessions: 1, editor: true, draft_bytes: 0, can_go_back: false, can_go_forward: true }),
      capture,
      click(258, 18),
      wait({
        session: true,
        sessions: 1,
        status: 'interrupted',
        turns: 1,
        queued: 0,
        fault: false,
        can_go_forward: false
      }),
      { op: 'check_draft', text: unsent },
      capture,
      // Switching tabs also visits a place, even when neither tab is replaced.
      click(530, 18),
      wait({ session: false, tabs: 2, can_go_back: true }),
      click(380, 18),
      wait({ session: true, tabs: 2, can_go_back: true, can_go_forward: false }),
      click(228, 18),
      wait({ session: false, tabs: 2, can_go_forward: true, fault: false }),
      click(380, 18),
      wait({ session: true, tabs: 2, status: 'interrupted' }),
      { op: 'action', action: 'find' },
      wait({ search: true, search_field: true }),
      // Close the active Session from its tab, bypassing the Find shortcut.
      click(498, 18),
      wait({ session: false, tabs: 1, search: false, editor: true }),
      { op: 'action', action: 'search' },
      wait({ search: true, search_field: true }),
      { op: 'action', action: 'keyboard_shortcuts' },
      wait({ search: true, search_field: true, menu: null }),
      press('escape'),
      wait({ search: false, menu: null, editor: true })
    ]
  },
  'offline-stop': { steps: disconnectedStop(true) },
  'offline-first-stop': { steps: disconnectedStop(false) },
  'offline-selection': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      wait({ can_go_back: true }),
      // Fill the ordinary lane with real tab changes while a read is stalled.
      { op: 'hold_ordinary' },
      { op: 'action', action: 'new_tab' },
      wait({ session: false, tabs: 2 }),
      ...Array.from({ length: 31 }, (_, i) => [
        { op: 'action', action: 'next_tab' },
        wait({ session: i % 2 === 0 })
      ]).flat(),
      wait({ session: true, status: 'completed', fault: false }),
      { op: 'subscription_gaps' },
      wait({ online: false, history: true }),
      capture,
      { op: 'action', action: 'next_tab' },
      wait({ online: false, session: false, editor: true }),
      { op: 'text', text: unsent },
      click(1220, 18),
      wait({ online: true, session: false }),
      { op: 'release_dispatch' },
      wait({ can_go_back: true, fault: false }),
      { op: 'check_draft', text: unsent, new_session: true },
      capture,
      click(228, 18),
      wait({ session: true, history: true, status: 'completed', can_go_forward: true }),
      capture,
      click(258, 18),
      wait({ session: false, can_go_back: true, can_go_forward: false }),
      { op: 'check_draft', text: unsent, new_session: true }
    ]
  },
  'offline-history': {
    reply: 'Completed',
    restoreTranscript: true,
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: question },
      press('enter'),
      wait({ status: 'completed', history: false, fault: true, draft_bytes: 0 }),
      capture,
      { op: 'mark', name: 'read-failed' },
      { op: 'await_signal', name: 'read-available' },
      { op: 'subscription_gaps' },
      wait({ online: false }),
      wait({ online: true, history: true, turns: 1, status: 'completed', reply_bytes: 9, fault: false }),
      capture
    ]
  },
  'offline-recovery': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'subscription_gaps' },
      wait({ online: false, history: true, status: 'completed', turns: 1 }),
      capture,
      // No command or user action should be needed to resume updates.
      wait({ online: true, history: true, status: 'completed', turns: 1 }),
      capture,
      { op: 'subscription_gaps' },
      wait({ online: false, history: true, status: 'completed' }),
      click(530, 54),
      wait({ online: false, session: false, tabs: 2, editor: true }),
      { op: 'text', text: unsent },
      click(1220, 18),
      wait({ online: true, session: false, tabs: 2, can_go_back: true }),
      { op: 'check_draft', text: unsent, new_session: true },
      capture,
      click(228, 18),
      wait({ session: true, history: true, turns: 1, status: 'completed', can_go_forward: true }),
      capture
    ]
  },
  'offline-followup': {
    reply: 'Completed',
    steps: [
      ...completedSession(),
      { op: 'hold_ordinary' },
      { op: 'text', text: followUp },
      press('enter'),
      wait({ sending: true, turns: 1 }),
      { op: 'subscription_gaps' },
      wait({ online: false, history: true, status: 'completed', sending: true }),
      capture,
      { op: 'release_dispatch' },
      wait({
        online: true,
        history: true,
        status: 'completed',
        turns: 2,
        draft_bytes: 0,
        sending: false,
        reply_bytes: 9
      }),
      capture
    ]
  },
  'large-diff': {
    get steps() {
      // The peer creates a whole new file. Copy must include the sign of
      // every line, including the scalar on page 129, without a final LF.
      const copied = createHash('sha256')
      for (const letter of 'AB' + 'C'.repeat(126)) {
        copied.update(('+' + letter.repeat(63) + '\n').repeat(256))
      }
      const saved = { saved_diff: [String(2 * 1024 * 1024 + 4), false] }
      return [
        ...completedSession().slice(0, -1),
        hitOutput('activity'),
        hitOutput('run'),
        wait({ ...saved, copy_sha256: null }),
        capture,
        hitOutput('diff'),
        outputPage(1, 129, outputText('A')),
        capture,
        hitOutput('diff_next'),
        outputPage(2, 129, outputText('B')),
        capture,
        hitOutput('diff_copy'),
        wait({ ...saved, copy_sha256: copied.update('+🦈').digest('hex') }),
        hitOutput('diff_less'),
        { op: 'check_diff_collapsed' },
        wait({ ...saved, status: 'completed', sessions: 1, turns: 1, draft_bytes: 0, fault: false }),
        capture
      ]
    }
  },
  'tail-reply': {
    get steps() {
      const page = outputText('C')
      const prefix = page.repeat(32)
      const liveTail = (length) =>
        wait({ status: 'working', history: true, reply_bytes: 512, live_reply_bytes: String(prefix.length + length) })
      return [
        ...typedQuestion(),
        press('enter'),
        liveTail(1),
        hitOutput('message'),
        outputPage(1, 33, page),
        ...Array.from({ length: 32 }, (_, i) => [
          hitOutput('message_next'),
          outputPage(i + 2, 33, i === 31 ? 'A' : page)
        ]).flat(),
        capture,
        // No replacement read can finish until both live revisions have painted.
        { op: 'hold_page_reads' },
        ...[1, 2].flatMap((n) => [
          { op: 'mark', name: 'append-output-' + n },
          liveTail(1 + n),
          capture,
          outputPage(33, 33, 'A')
        ]),
        { op: 'release_page_reads', fail: true },
        { ...outputPage(33, 33, 'A'), retry: true },
        capture,
        { op: 'hold_page_reads' },
        hitOutput('message_retry'),
        outputPage(33, 33, 'A'),
        { op: 'release_page_reads' },
        outputPage(33, 33, 'AEF'),
        capture,
        // Settlement replaces the live token. Verify a read failure on the
        // committed revision can be retried without navigating from page one.
        { op: 'hold_page_reads' },
        { op: 'mark', name: 'continue' },
        wait({
          status: 'completed',
          final_reply_bytes: String(prefix.length + 3),
          turns: 1,
          fault: false,
          draft_bytes: 0
        }),
        { op: 'release_page_reads', fail: true },
        { op: 'wait_page_error' },
        { op: 'hold_page_reads' },
        hitOutput('message_retry'),
        { op: 'release_page_reads' },
        outputPage(33, 33, 'AEF'),
        ...copyReply([prefix, 'AEF']),
        capture
      ]
    }
  },
  'delta-reply': {
    get steps() {
      // A late initial history read could otherwise open the 40-page preview
      // directly and skip the transition from a fully retained live reply.
      const steps = journeys['stream-reply'].steps
      return [
        ...steps.slice(0, 5),
        wait({ history: true, status: 'working', turns: 1, reply_bytes: 16384, live_reply_bytes: null }),
        { op: 'mark', name: 'delta-prefix-ready' },
        ...steps.slice(5)
      ]
    }
  },
  'stream-reply': {
    steps: [
      ...typedQuestion(),
      press('enter'),
      liveReply(40),
      hitOutput('message'),
      outputPage(1, 40, outputText('A')),
      capture,
      hitOutput('message_next'),
      outputPage(2, 40),
      capture,
      ...[1, 2].flatMap((n) => [
        { op: 'mark', name: 'append-output-' + n },
        liveReply(40 + n),
        outputPage(2, 40 + n),
        capture
      ]),
      { op: 'mark', name: 'continue' },
      wait({ status: 'completed', final_reply_bytes: String(42 * 16384), turns: 1, fault: false, draft_bytes: 0 }),
      outputPage(2, 42),
      ...copyReply([
        outputText('A'),
        outputText('B'),
        ...Array(38).fill(outputText('C')),
        outputText('E'),
        outputText('F')
      ]),
      capture,
      hitOutput('message_less'),
      { op: 'check_message_collapsed' },
      hitOutput('message'),
      outputPage(1, 42, outputText('A'))
    ]
  },
  'long-reply': {
    // Materialize only in the isolated peer's workspace, never inside the steps.
    source: longReply,
    steps: [
      ...completedSession().slice(0, -1),
      wait({ final_reply_bytes: String(replyBytes), status: 'completed', history: true }),
      capture,
      hitOutput('message'),
      outputPage(1, 129, replyHead),
      capture,
      hitOutput('message_next'),
      outputPage(2, 129, outputPages[1]),
      { op: 'action', action: 'find' },
      wait({ search: true, search_field: true }),
      ...copyReply([replyHead, outputPages[1], ...Array(126).fill(outputPages[2]), '🦈']),
      capture,
      // The card stands beside Find. A press in the conversation closes neither.
      click(1228, 18),
      wait({ search: true, details: true, details_ready: true }),
      click(370, 415),
      wait({ search: true, details: true, menu: null }),
      click(1228, 18),
      wait({ search: true, details: false }),
      click(1100, 824),
      wait({ search: true, menu: 'model', search_field: false }),
      press('escape_repeat'),
      wait({ search: true, menu: null, search_field: true }),
      { op: 'action', action: 'find' },
      wait({ search: true, search_field: true }),
      press('escape'),
      wait({ search: false }),
      hitOutput('message_less'),
      { op: 'check_message_collapsed' },
      wait({ status: 'completed', sessions: 1, turns: 1, draft_bytes: 0, fault: false }),
      capture
    ]
  },
  'archive-session': {
    source: outputPages.slice(0, 4).join(''),
    steps: [
      ...typedQuestion(),
      press('enter'),
      wait({ sessions: 1, status: 'working', history: true, turns: 1, command_bytes: '65536' }),
      { op: 'mark', name: 'append-output-1' },
      wait({ status: 'working', command_bytes: '81920' }),
      { op: 'mark', name: 'append-output-2' },
      wait({ status: 'working', command_bytes: '98304' }),
      { op: 'mark', name: 'continue' },
      wait({ sessions: 1, status: 'completed', history: true, turns: 1, archive_tab: false, draft_bytes: 0 }),
      capture,
      hitArchive('composer'),
      wait({ editor: true }),
      { op: 'text', text: question },
      { op: 'check_draft', text: question },
      // Same tab menu and Settings navigation as screens.mjs at 1280 × 850.
      click(475, 18),
      wait({ menu: 'session' }),
      // Commit while the subscription is down so only the snapshot can close the tab.
      { op: 'hold_ordinary' },
      hitArchive('archive'),
      wait({ archive_pending: true }),
      { op: 'subscription_gaps' },
      wait({ online: false, session: true }),
      { op: 'release_dispatch' },
      wait({
        online: true,
        sessions: 0,
        session: false,
        menu: null,
        editor: true,
        draft_bytes: 0,
        archive_pending: false,
        archive_undo: false
      }),
      // The first key must reach the replacement editor without an extra paint.
      { op: 'text', immediate: true, text: 'x' },
      { op: 'check_draft', text: 'x', new_session: true },
      press('backspace'),
      { op: 'check_draft', text: '', new_session: true },
      { op: 'action', action: 'settings' },
      wait({ settings_page: 'General' }),
      click(384, 414),
      wait({ settings_page: 'Archive' }),
      hitArchive('open'),
      wait({
        settings: false,
        sessions: 0,
        session: true,
        history: true,
        status: 'completed',
        archive_tab: true,
        archive_history: true,
        editor: false,
        question: null,
        draft_bytes: question.length
      }),
      // An explicit Open from the archive survives the same reconnect.
      { op: 'subscription_gaps' },
      wait({ online: false, archive_tab: true }),
      wait({ online: true, archive_tab: true, archive_history: true, history: true }),
      { op: 'check_no_composer' },
      capture,
      hitArchive('activity'),
      hitArchive('command'),
      { ...outputPage(1, 1, archivedCommand), command: true },
      outputPage(1, 6),
      capture,
      hitOutput('next'),
      outputPage(2, 6),
      { op: 'check_no_composer' },
      capture,
      ...[3, 4, 5, 6].flatMap((page) => [hitOutput('next'), outputPage(page, 6)]),
      capture,
      hitArchive('restore'),
      wait({
        sessions: 1,
        session: true,
        history: true,
        archive_tab: false,
        archive_history: false,
        status: 'completed',
        turns: 1
      }),
      hitArchive('composer'),
      wait({ editor: true }),
      { op: 'check_draft', text: question },
      press('end'),
      { op: 'text', text: unsent.slice(question.length) },
      { op: 'check_draft', text: unsent },
      capture
    ]
  },
  'large-output': {
    source: outputPages.slice(0, 4).join(''),
    steps: [
      wait({ online: true, model_ready: true, onboarding: false, editor: true }),
      { op: 'resize', width: 1280, height: 850 },
      wait({ width: 1280, height: 850 }),
      { op: 'text', text: question },
      press('enter'),
      wait({ sessions: 1, status: 'working', history: true, turns: 1, command_bytes: '65536' }),
      hitOutput('run'),
      hitOutput('call'),
      outputPage(1, 4),
      capture,
      hitOutput('next'),
      outputPage(2, 4),
      capture,
      { op: 'mark', name: 'append-output-1' },
      outputPage(2, 5),
      capture,
      { op: 'mark', name: 'append-output-2' },
      outputPage(2, 6),
      capture,
      ...[3, 4, 5, 6].flatMap((page) => [hitOutput('next'), outputPage(page, 6)]),
      capture,
      { op: 'click_stop' },
      wait({ status: 'interrupted', turns: 1, stop_pending: false }),
      capture
    ]
  },
  'mac-quit': {
    steps: [
      ...typedQuestion(),
      press('enter'),
      wait({ status: 'working', reply: true, turns: 1, editor: true }),
      { op: 'text', text: unsent },
      wait({ draft_bytes: unsent.length }),
      capture,
      { op: 'system_quit' },
      wait({ closing: true, status: 'working' }),
      { op: 'cancel_quit' },
      wait({ closing: false, status: 'working', draft_bytes: unsent.length }),
      { op: 'check_draft', text: unsent },
      // Escape cancels the question too. It neither arms Stop nor edits the draft.
      { op: 'system_quit' },
      wait({ closing: true, status: 'working' }),
      capture,
      press('escape'),
      wait({ closing: false, status: 'working', stop_armed: false, editor: true, draft_bytes: unsent.length }),
      capture,
      { op: 'click_stop' },
      wait({ status: 'interrupted', turns: 1, draft_bytes: unsent.length }),
      { op: 'files', gesture: 'enter' },
      wait({ file_drag: true }),
      { op: 'hold_intake' },
      { op: 'drop_and_quit' },
      { op: 'hide_and_reopen' },
      wait({ visible: true, preparing_files: true, closing: false, draft_bytes: unsent.length }),
      { op: 'release_intake' },
      wait({ preparing_files: false, draft_files: 2, notice: null }),
      { op: 'files', gesture: 'remove_sources' },
      capture,
      { op: 'action', action: 'settings' },
      wait({ settings_page: 'General' }),
      { op: 'focus_sessions_page' },
      ...Array.from({ length: 3 }, () => press('shift_tab')),
      press('space'),
      wait({ settings_page: 'Scene', active_window: true, visible: true }),
      capture,
      { op: 'hide_and_reopen' },
      wait({ settings_page: 'Scene', active_window: true, visible: true }),
      capture,
      press('escape'),
      wait({ settings: false, draft_files: 2, draft_bytes: unsent.length })
    ]
  },
  'panic-recovery': {
    steps: [
      ...typedQuestion(),
      press('enter'),
      wait({ status: 'working', reply: true, draft_bytes: 0, editor: true }),
      { op: 'text', text: unsent },
      { op: 'check_draft', text: unsent },
      { op: 'panic' }
    ],
    reopen: [
      wait({ online: true, session: false, sessions: 1, sidebar: true }),
      sidebar('activity'),
      wait({ activity: true }),
      sidebar('open'),
      wait({ history: true, turns: 1, status: 'interrupted', editor: true }),
      { op: 'check_draft', text: unsent }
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
  'side-recovery': {
    steps: [
      ...openSide(true),
      { op: 'quote_side_passage', passage },
      wait({ side_editor: true }),
      side(opening, true),
      { op: 'await_signal', name: 'provider-streaming' },
      wait({ side_status: 'working', side_history: true, side_draft_loaded: true }),
      { op: 'click_side_stop' },
      wait({ side_status: 'interrupted', status: 'working', side_draft_bytes: 0 }),
      capture,
      { op: 'click_side_edit' },
      wait({ side_editor: true, side_input_bytes: opening.length }),
      { op: 'check_side_draft', text: opening, quote: passage },
      capture,
      press('end'),
      side(' in detail'),
      { op: 'check_side_draft', text: followup, quote: passage },
      { op: 'mark', name: 'arm-side-failure' },
      { op: 'await_signal', name: 'fail-next-stream' },
      side('', true),
      wait({ side_status: 'failed', side_sending: false, side_draft_bytes: 0, side_editor: true }),
      side(sideNote),
      { op: 'check_side_draft', text: sideNote },
      capture,
      { op: 'lose_followup' },
      { op: 'click_side_retry' },
      { op: 'await_signal', name: 'side-retried' },
      wait({ side_status: 'working', side_sending: false, side_uncertain: true, status: 'working' }),
      { op: 'check_side_draft', text: sideNote },
      { op: 'click_side_delivery' },
      wait({
        side_status: 'working',
        side_sending: false,
        side_uncertain: false,
        status: 'working',
        side_editor: true
      }),
      { op: 'check_side_draft', text: sideNote },
      capture,
      { op: 'click_side_stop' },
      wait({ side_status: 'interrupted', status: 'working' }),
      { op: 'click_stop' },
      wait({ status: 'interrupted', side_status: 'interrupted' }),
      { op: 'check_side_draft', text: sideNote },
      capture
    ]
  },
  'side-stop-locked': {
    steps: [
      ...openSide(true),
      { op: 'mark', name: 'begin-lock' },
      { op: 'await_signal', name: 'locked' },
      side('Check side only', true),
      { op: 'await_signal', name: 'provider-streaming' },
      wait({ side_status: 'working', status: 'working', side_loaded: true, side_draft_loaded: false }),
      capture,
      click(1232, 813),
      wait({ side_status: 'interrupted', status: 'working', side_draft_loaded: false }),
      capture,
      { op: 'mark', name: 'stopped' },
      { op: 'await_signal', name: 'writable' },
      { op: 'click_reopen_side_draft' },
      wait({ side_draft_loaded: true }),
      click(920, 747),
      wait({ side_editor: true }),
      side('private note'),
      wait({ side_draft_bytes: 12, side_input_bytes: 12 }),
      capture,
      { op: 'click_stop' },
      wait({ status: 'interrupted', side_status: 'interrupted', side_draft_bytes: 12 }),
      capture
    ]
  },
  'side-stop': {
    unavailableSideHistory: true,
    steps: [
      ...openSide(true),
      { op: 'lose_followup' },
      side('Check side only', true),
      // Working can precede dispatch. Exercise interruption of both live turns.
      { op: 'await_signal', name: 'provider-streaming' },
      wait({ side_status: 'working', side_history: false, status: 'working', fault: true }),
      { op: 'click_check_side' },
      wait({ side_status: 'working', side_history: false, status: 'working', side_editor: true, fault: false }),
      side('private note'),
      wait({ side_draft_bytes: 12, side_input_bytes: 12, draft_bytes: 0 }),
      capture,
      close,
      wait({ side_confirm: true }),
      capture,
      press('tab'),
      press('space'),
      wait({ status: 'working', side_chat: false, side_undo: true }),
      capture,
      undo,
      wait({
        side_chat: true,
        side_history: false,
        side_status: 'interrupted',
        status: 'working',
        side_draft_bytes: 12
      }),
      capture,
      { op: 'click_stop' },
      wait({ status: 'interrupted', side_status: 'interrupted' }),
      capture
    ]
  }
}

// The UI and the provider have separate identifiers. Hold each pair stable
// across captures and match the terminal event to the provider stream.
const singleTurnCaptures = new Map([
  ['reply-table', 4],
  ['reply-formats', 2],
  ['panel-deleted', 3],
  ['stop-before-receipt', 3],
  ['intake-queue-race', 3],
  ['stop-before-receipt-locked', 3],
  ['sidebar-peek', 4],
  ['find-occurrence', 3],
  ['palette-selection', 2],
  ['session-menu-keys', 4],
  ['activity-archive', 3],
  ['archive-tray', 4],
  ['activity-worktree', 1],
  ['archive-undo', 6],
  ['large-output', 6],
  ['approval-once', 4],
  ['approval-deny', 4],
  ['question-receipt', 3],
  ['question-many', 2],
  ['archive-session', 6],
  ['stream-reply', 5],
  ['delta-reply', 5],
  ['tail-reply', 6],
  ['large-diff', 4],
  ['long-reply', 4]
])

function checkSingleTurn(name, trace, events, params, threadId) {
  const frames = events.filter((e) => e.capture).map((e) => e.state)
  assert.equal(frames.length, singleTurnCaptures.get(name), 'unexpected number of captures')
  const { session_id: session, turn_id: turn } = frames[0]
  assert.ok(typeof session === 'string' && session.trim() && typeof turn === 'string' && turn.trim())
  for (const frame of frames) {
    if (['archive-undo', 'activity-archive', 'archive-tray'].includes(name) && !frame.session) continue
    assert.equal(frame.session_id, session, 'capture changed session')
    assert.equal(frame.turn_id, turn, 'capture changed turn')
  }

  const stopped = name === 'large-output' || journeys[name]?.stopBeforeReceipt
  const status = stopped ? 'interrupted' : 'completed'
  assert.equal(frames.at(-1).status, status)
  assert.equal(params('turn/steer').length, 0, 'unexpected steering')
  assert.equal(params('thread/inject_items').length, 0, 'unexpected injected input')
  const incoming = (method) =>
    trace.filter((e) => e.direction === 'in' && e.message.method === method).map((e) => e.message.params)
  const [first] = incoming('item/agentMessage/delta')
  assert.ok(first?.turnId && first.threadId === threadId, 'missing provider stream for this thread')
  assert.deepEqual(
    incoming('turn/completed').map((p) => [p.threadId, p.turn.id, p.turn.status]),
    [[threadId, first.turnId, status]],
    'wrong or duplicate terminal event'
  )
  assert.deepEqual(
    params('turn/interrupt').map((p) => [p.threadId, p.turnId]),
    stopped ? [[threadId, first.turnId]] : [],
    'wrong or duplicate interrupt'
  )
  return { frames, providerTurn: first.turnId }
}

export function checkSiblingReaders(host, reader) {
  const frames = (events) => events.filter((e) => e.capture).map((e) => e.state)
  const [first, second, last] = frames(host)
  const [local, a, b, splitA, refocusedB, joined, resumedA, resumedB, home, ...tail] = frames(reader)
  const history = tail.slice(0, 4)
  const [reopened, revoked, departed, restored] = tail.slice(4)
  const [backB, backA, forwardB, forwardHome] = history
  assert.equal(forwardHome.focused_key, home.focused_key)
  assert.ok(first.turn_id && second.turn_id && first.turn_id !== second.turn_id)
  assert.deepEqual([last.session_id, last.turn_id], [second.session_id, second.turn_id])
  const ids = [first.session_id, second.session_id].sort()
  assert.ok(ids.every(Boolean) && local.session_id && new Set([...ids, local.session_id]).size === 3)
  assert.deepEqual([a.peer_edit_session, b.peer_edit_session], ids)
  const keys = [home.focused_key, b.focused_key, a.focused_key]
  assert.ok(keys.every(Boolean) && new Set(keys).size === 3)
  for (const [original, note, visits, sample] of [
    [a, siblingA, [a, splitA, resumedA, backA], 'Local notes written before the file was dropped.'],
    [b, siblingB, [b, refocusedB, joined, resumedB, backB, forwardB, reopened], 'Another computer, same file name.']
  ]) {
    assert.deepEqual(
      original.peer_samples.map((file) => file.name),
      ['Notes.txt', 'Chart.png']
    )
    assert.equal(original.peer_samples[0].sha256, createHash('sha256').update(sample).digest('hex'))
    assert.match(original.peer_samples[1].sha256, /^[a-f0-9]{64}$/)
    for (const frame of visits) {
      assert.equal(frame.focused_key, original.focused_key)
      assert.equal(frame.peer_edit_session, original.peer_edit_session)
      assert.equal(frame.peer_edit_starting, false)
      assert.equal(frame.peer_edit_sha256, peerDraft(note, 2).peer_edit_sha256)
      assert.deepEqual(frame.peer_samples, original.peer_samples)
    }
  }
  assert.notEqual(a.peer_samples[1].sha256, b.peer_samples[1].sha256)
  for (const frame of [b, splitA, refocusedB, reopened]) {
    assert.deepEqual(frame.pane_keys, [b.focused_key, a.focused_key])
    assert.deepEqual(frame.sibling_sessions, [ids[1], ids[0]])
  }
  for (const frame of [b, splitA, refocusedB, joined, resumedA, resumedB, home, reopened, ...history]) {
    assert.deepEqual(frame.strip_keys, keys)
    assert.equal(frame.remote_tabs, 2)
  }
  assert.equal(revoked.local_only, true)
  assert.equal(departed.session_id, local.session_id)
  assert.equal(departed.turn_id, local.turn_id)
  assert.equal(restored.can_go_forward, false)
  assert.equal(revoked.focused_key, home.focused_key)
  for (const frame of [joined, resumedA, resumedB, home, ...history]) {
    assert.deepEqual(frame.pane_keys, [frame.focused_key])
  }
}

export function checkRetainedOwners(first, second, reader) {
  const frames = (events) => events.filter((e) => e.capture).map((e) => e.state)
  const shots = frames(reader)
  const [local, projects, a, homeA, b, homeB, againA, backA, againB, backB, split, returned, joined] = shots.filter(
    (s) => !s.peer_edit_starting
  )
  const starts = shots.filter((s) => s.peer_edit_starting)
  assert.equal(reader.filter((e) => e.state?.sidebar_action === 'new_in_host_a').length, 3)
  assert.deepEqual(
    starts.map((s) => s.peer_source_unread),
    [true, true, false]
  )
  assert.match(starts[0].peer_template_sha256, /^[a-f0-9]{64}$/)
  for (const review of starts) {
    assert.equal(review.focused_key, starts[0].focused_key)
    assert.equal(review.peer_edit_session, frames(first)[0].session_id)
    assert.equal(review.peer_edit_files, 0)
    assert.equal(review.peer_edit_sha256, peerDraft(projectNote, 0, true).peer_edit_sha256)
    assert.equal(review.peer_template_sha256, starts[0].peer_template_sha256)
  }
  assert.ok(projects.both_hosts && !projects.activity && !homeA.activity && homeB.activity)
  const copies = reader.filter((event) => event.state?.sidebar_action === 'copy_peer_session')
  assert.deepEqual(
    copies.map((event) => event.state.copy_sha256),
    [first, second].map((events) => createHash('sha256').update(frames(events)[0].session_id).digest('hex'))
  )
  for (const [events, edit, resumed, note] of [
    [first, a, againA, remoteNotes.a],
    [second, b, againB, remoteNotes.b]
  ]) {
    const [before, after] = frames(events)
    assert.ok(before.session_id && before.turn_id)
    assert.equal(after.session_id, before.session_id)
    assert.equal(after.turn_id, before.turn_id)
    assert.equal(resumed.focused_key, edit.focused_key)
    for (const visit of [edit, resumed]) {
      assert.equal(visit.peer_edit_starting, false)
      assert.equal(visit.peer_edit_session, before.session_id)
      assert.equal(visit.peer_edit_sha256, peerDraft(note, 2).peer_edit_sha256)
      assert.deepEqual(
        visit.peer_samples.map((f) => f.name),
        ['Notes.txt', 'Chart.png']
      )
      assert.ok(visit.peer_samples.every((f) => /^[a-f0-9]{64}$/.test(f.sha256)))
    }
    assert.deepEqual(resumed.peer_samples, edit.peer_samples)
  }
  assert.equal(new Set([local.session_id, a.peer_edit_session, b.peer_edit_session]).size, 3)
  for (const i of [0, 1]) assert.notEqual(a.peer_samples[i].sha256, b.peer_samples[i].sha256)
  const draft = homeA.focused_key
  const keys = [draft, starts[0].focused_key, a.focused_key, b.focused_key]
  assert.ok(keys.every(Boolean) && new Set(keys).size === 4)
  for (const frame of [homeB, againA, backA, againB, backB, split, returned, joined]) {
    assert.equal(frame.remote_tabs, 3)
    assert.deepEqual([...frame.strip_keys].sort(), [...keys].sort())
  }
  for (const pane of [split, returned]) {
    assert.equal(pane.focused_key, b.focused_key)
    assert.deepEqual(pane.pane_keys, [b.focused_key, starts[0].focused_key])
    assert.equal(pane.peer_edit_session, b.peer_edit_session)
    assert.equal(pane.peer_edit_sha256, b.peer_edit_sha256)
    assert.deepEqual(pane.peer_samples, b.peer_samples)
  }
  for (const back of [homeA, homeB, backA, backB, joined]) {
    assert.deepEqual(back.pane_keys, [draft])
    assert.equal(back.focused_key, draft)
    assert.equal(back.peer_view, false)
    assert.equal(back.peer_edit_session, null)
    assert.equal(back.draft_files, 0)
    assert.equal(back.draft_bytes, Buffer.byteLength(unsent))
  }
}

export function checkComputerArchive(hostEvents, readerEvents) {
  const frames = (events) => events.filter((e) => e.capture).map((e) => e.state)
  const [original, archived, restored, rearchived, independent, undone] = frames(hostEvents)
  const [
    local,
    kept,
    readOnly,
    reading,
    manage,
    after,
    staged,
    refreshed,
    copies,
    resumed,
    palette,
    hit,
    a,
    b,
    fallback,
    again,
    previous,
    final
  ] = frames(readerEvents)
  assert.ok(original.session_id && local.session_id)
  assert.notEqual(local.session_id, original.session_id)
  assert.equal(staged.peer_edit_session, original.session_id)
  assert.equal(copies.peer_archive_open_id, original.session_id)
  assert.equal(copies.local_attachment_copies, 2)
  assert.equal(resumed.peer_edit_session, original.session_id)
  assert.equal(staged.peer_samples.length, 2)
  assert.deepEqual(resumed.peer_samples, staged.peer_samples)
  assert.equal(palette.only_session, local.session_id)
  assert.equal(palette.palette_messages, 2)
  assert.ok(palette.search_field && hit.peer_view && !hit.search)
  assert.equal(hit.peer_hit_session, original.session_id)
  assert.equal(hit.peer_hit_sha256, createHash('sha256').update(codeMatch).digest('hex'))
  const copied = readerEvents.find((event) => event.state?.sidebar_action === 'copy_archive_session')
  assert.equal(copied?.state.copy_sha256, createHash('sha256').update(original.session_id).digest('hex'))
  for (const frame of [kept, readOnly, manage, after, refreshed, a, b, fallback, again, previous, final])
    assert.equal(frame.archived_id, local.session_id)
  for (const id of [
    archived.archived_id,
    readOnly.peer_archived_id,
    reading.peer_archive_open_id,
    manage.peer_archived_id,
    restored.only_session,
    rearchived.archived_id,
    refreshed.peer_archived_id,
    a.peer_active_id,
    b.archive_undo_id,
    b.peer_archived_id,
    independent.only_session,
    fallback.peer_active_id,
    again.archive_undo_id,
    again.peer_archived_id,
    final.peer_active_id,
    undone.only_session
  ]) {
    assert.equal(id, original.session_id, 'the same host Session must survive the grant change and Restore')
  }
  assert.equal(a.archive_undo_id, local.session_id)
  assert.equal(fallback.archive_undo_id, local.session_id)
  assert.equal(fallback.peer_archived_id, null)
  assert.equal(fallback.draft_bytes, Buffer.byteLength(unsent))
  assert.equal(previous.archive_undo_id, local.session_id)
  assert.equal(after.peer_archived_id, null)
  assert.equal(restored.archived_id, null)
  assert.equal(after.draft_bytes, Buffer.byteLength(unsent))
}

// Provider traffic catches silent double submission, misplaced text and
// interrupts delivered to the wrong conversation even when the UI looks right.
export function checkDelivery(name, trace, events, beforeRetry) {
  if (name === 'welcome') {
    checkWelcome(trace)
    return 0
  }
  const calls = trace.filter((e) => e.direction === 'out').map((e) => e.message)
  const params = (method) => calls.filter((m) => m.method === method).map((m) => m.params)
  const starts = params('turn/start')
  const interrupts = params('turn/interrupt').map((p) => p.threadId)
  const ids = starts.map((p) => p.threadId)
  if (['side-stop', 'side-stop-locked', 'side-recovery'].includes(name)) {
    // Retries share a provider thread. Its interrupted terminals identify the actual turns.
    const stopped = trace
      .filter((e) => e.direction === 'in' && e.message.method === 'turn/completed')
      .map((e) => e.message.params)
      .filter((p) => p.turn.status === 'interrupted')
      .map((p) => [p.threadId, p.turn.id])
    assert.ok(
      stopped.every(([thread, turn]) => thread && turn),
      'missing interrupted provider identity'
    )
    assert.deepEqual(
      params('turn/interrupt').map((p) => [p.threadId, p.turnId]),
      stopped,
      'wrong provider turn for Side chat Stop'
    )
  }
  if (name === 'changes-refresh' || name === 'panel-editor') {
    assert.deepEqual(
      starts.map((start) => start.input.map((part) => part.text)),
      [[question], ['Second task']]
    )
    assert.ok(ids.every(Boolean) && new Set(ids).size === 2)
    assert.equal(params('thread/start').length, 2)
    assert.equal(params('turn/steer').length + params('thread/inject_items').length + interrupts.length, 0)
    if (name === 'panel-editor') {
      const frames = events.filter((e) => e.capture).map((e) => e.state)
      assert.equal(frames.length, 4)
      const [opening, other, failed, retried] = frames
      const owner = opening.session_id
      assert.ok(owner && other.session_id && owner !== other.session_id)
      assert.ok(opening.turn_id && other.turn_id && opening.turn_id !== other.turn_id)
      for (const frame of frames) {
        assert.equal(frame.file_open, 'review.txt')
        assert.deepEqual(frame.editor_target, [owner, 'review.txt', 1, 3])
      }
      for (const { state } of events) {
        if (state.session_id === other.session_id && state.editor_calls === 1) {
          assert.equal(state.editor_failure, false)
          assert.equal(state.notice, null)
        }
      }
      for (const frame of [failed, retried]) {
        assert.equal(frame.session_id, owner)
        assert.equal(frame.turn_id, opening.turn_id)
      }
      assert.deepEqual(
        events.filter((e) => e.op === 'check_draft').map((e) => e.state.session_id),
        [other.session_id, owner]
      )
      return starts.length
    }
    const owners = events.filter((e) => e.op === 'check_draft').map((e) => e.state.session_id)
    const [other, owner] = owners
    assert.ok(owner && other && owner !== other)
    assert.equal(owners.length, 8)
    assert.ok(owners.slice(1, -1).every((id) => id === owner))
    assert.equal(owners.at(-1), other)
    for (const frame of events.filter((e) => e.capture)) assert.equal(frame.state.session_id, owner)
    return starts.length
  }
  if (name === 'delegate-approvals') {
    assert.equal(params('thread/start').length, 3)
    assert.equal(starts.length, 3)
    assert.ok(ids.every(Boolean) && new Set(ids).size === 3)
    assert.equal(starts[0].input[0].text, delegatePrompt)
    assert.deepEqual(
      starts
        .slice(1)
        .map((p) => p.input[0].text)
        .sort(),
      ['Hold archive child A', 'Hold archive child B']
    )
    for (const method of ['thread/resume', 'thread/fork', 'thread/inject_items', 'turn/steer']) {
      assert.equal(params(method).length, 0, method)
    }
    return starts.length
  }
  if (name === 'delegate-wait' || name === 'delegate-parked') {
    assert.equal(params('thread/start').length, 3)
    assert.equal(starts.length, 5)
    assert.ok(ids.every(Boolean) && new Set(ids.slice(0, 3)).size === 3)
    assert.equal(starts[0].input[0].text, delegatePrompt)
    const initial = starts.slice(1, 3)
    assert.deepEqual(initial.map((p) => p.input[0].text).sort(), ['Hold archive child A', 'Hold archive child B'])
    const b = initial.find((p) => p.input[0].text === 'Hold archive child B').threadId
    assert.deepEqual(ids.slice(3), [ids[0], b])
    assert.equal(starts[4].input[0].text, 'Follow up B')
    for (const resume of params('thread/resume')) assert.ok([ids[0], b].includes(resume.threadId))
    for (const method of ['thread/fork', 'thread/inject_items', 'turn/steer']) {
      assert.equal(params(method).length, 0, method)
    }
    return starts.length
  }
  if (journeys[name]?.taskDetails) {
    assert.deepEqual(
      starts.map((p) => p.input[0].text),
      [taskPrompt]
    )
    assert.equal(params('thread/start').length, 1)
    for (const method of ['thread/resume', 'thread/fork', 'thread/inject_items', 'turn/steer']) {
      assert.equal(params(method).length, 0, method)
    }
    const completed = trace.filter((e) => e.direction === 'in' && e.message.method === 'turn/completed')
    assert.equal(completed.length, 1)
    const { threadId, turn } = completed[0].message.params
    assert.ok(threadId && threadId === ids[0] && turn.id && turn.status === 'interrupted')
    assert.deepEqual(
      params('turn/interrupt').map((p) => [p.threadId, p.turnId]),
      [[threadId, turn.id]]
    )
    const terminate = 'thread/backgroundTerminals/terminate'
    const attempts = name === 'inspector-tasks-retry' ? 2 : 1
    assert.deepEqual(
      params(terminate).map((p) => [p.threadId, p.processId]),
      Array.from({ length: attempts }, () => [threadId, 'job-1'])
    )
    const stops = trace.filter((e) => e.direction === 'out' && e.message.method === terminate)
    const stop = stops.at(-1)
    assert.ok(trace.indexOf(stops[0]) > trace.indexOf(completed[0]))
    const replied = trace
      .slice(trace.indexOf(stop) + 1)
      .find(
        (e) =>
          e.direction === 'in' && e.pid === stop.pid && (e.wireId ?? e.message.id) === (stop.wireId ?? stop.message.id)
      )
    assert.equal(replied?.message.result?.terminated, true)

    const frames = events.filter((e) => e.capture).map((e) => e.state)
    const [working, interrupted, stopped, jumped] = frames
    assert.equal(jumped.focused_task_id, working.task_ids[1])
    assert.ok(working.session_id && working.turn_id && working.both_running && interrupted.both_running)
    assert.ok(stopped.only_second_running && stopped.details)
    for (const frame of frames) {
      assert.equal(frame.session_id, working.session_id)
      assert.equal(frame.turn_id, working.turn_id)
      assert.equal(frame.status, frame === working ? 'working' : 'interrupted')
    }
    for (const field of ['task_ids', 'task_items']) {
      assert.ok(working[field].every(Boolean) && new Set(working[field]).size === 2)
      assert.deepEqual(interrupted[field], working[field])
      assert.deepEqual(stopped[field], working[field])
    }
    for (const frame of [working, interrupted, stopped]) {
      assert.deepEqual(frame.task_turns, [working.turn_id, working.turn_id])
    }
    return starts.length
  }
  if (Object.hasOwn(pairPrompts, name)) {
    const prompts = name === 'sibling-host' ? [pairPrompts[name], secondSibling] : [pairPrompts[name]]
    assert.deepEqual(
      starts.map((p) => p.input[0].text),
      prompts
    )
    assert.equal(params('thread/start').length, prompts.length)
    if (name === 'sibling-host' || name === 'sibling-reader') {
      assert.equal(params('thread/fork').length, 0)
      assert.ok(ids.every(Boolean) && new Set(ids).size === prompts.length)
      assert.ok(starts.every((p) => p.input.length === 1))
      const completed = trace.filter((e) => e.direction === 'in' && e.message.method === 'turn/completed')
      assert.deepEqual(
        completed.map(({ message: { params: p } }) => [p.threadId, p.turn.status]),
        ids.map((id) => [id, 'completed'])
      )
    }
    assert.equal(params('thread/resume').length + params('thread/inject_items').length + params('turn/steer').length, 0)
    assert.deepEqual(interrupts, [])
    assert.ok(events.some((e) => e.capture && e.state.status === 'completed' && e.state.turns === 1))
    return starts.length
  }
  if (name === 'remote') {
    assert.deepEqual(
      starts.map((p) => p.input[0].text),
      [
        'Read fixture.txt and summarize this project.',
        'Can you check fixture.txt again?',
        'Summarize the existing fixture in a new session.'
      ]
    )
    assert.ok(ids[0] && ids[2] && ids[0] === ids[1] && ids[0] !== ids[2])
    assert.equal(interrupts.length + params('turn/steer').length, 0)
    const [first, last] = events.filter((e) => e.capture).map((e) => e.state)
    assert.ok(first.session_id && first.session_id === last.session_id && last.turn_id !== first.turn_id)
    return starts.length
  }
  if (journeys[name]?.retry) {
    const clicks = events.filter((e) => e.op === 'click_retry')
    assert.equal(clicks.length, name === 'main-retry-empty' ? 3 : 1, 'unexpected retry clicks')
    const attempts = (lines) =>
      lines.flatMap(({ direction, message }) => {
        if (direction === 'out' && ['turn/start', 'turn/steer', 'turn/interrupt'].includes(message.method)) {
          return [message.method]
        }
        if (direction === 'in' && message.method === 'turn/completed') {
          assert.equal(message.params.threadId, ids[0], 'terminal on a different thread')
          return [message.params.turn.status]
        }
        return []
      })
    assert.deepEqual(attempts(beforeRetry), ['turn/start', 'failed'], 'unexpected work before Try again')
    assert.deepEqual(attempts(trace), ['turn/start', 'failed', 'turn/start', 'completed'], 'wrong retry sequence')
    assert.ok(ids[0] && ids[0] === ids[1], 'retry left the original provider conversation')
    const [{ input, ...settings }, { input: retryInput, ...retrySettings }] = starts
    assert.deepEqual(retrySettings, settings, 'retry changed the model, workspace or permissions')
    assert.ok(settings.model && settings.cwd && settings.sandboxPolicy)
    assert.equal(input[0].text, question)
    assert.deepEqual(retryInput[0], input[0], 'wrong message retried')
    assert.ok(!JSON.stringify(starts).includes(unsent), 'draft leaked to the provider')
    const files = name === 'main-retry'
    assert.equal(input.length, files ? 4 : 1)
    assert.equal(retryInput.length, input.length, 'attachment lost or duplicated')
    if (files) {
      for (const blocks of [input, retryInput]) {
        assert.match(blocks[1].text, /^\[Attached file "Notes\.txt" is saved at: .+\]$/)
        assert.match(blocks[2].text, /^\[Attached image "Chart\.png" is saved at: .+\]$/)
        assert.equal(blocks[3].type, 'image')
        assert.match(blocks[3].url, /^data:image\/png;base64,.+/)
      }
      for (const i of [1, 2]) assert.notEqual(retryInput[i].text, input[i].text, 'saved handle was reused')
      assert.deepEqual(retryInput[3], input[3], 'image content changed')
    }
    const [failed, working, completed] = events.filter((e) => e.capture).map((e) => e.state)
    assert.ok(failed.session_id && failed.turn_id && working.turn_id)
    assert.equal(working.session_id, failed.session_id)
    assert.equal(completed.session_id, failed.session_id)
    assert.notEqual(working.turn_id, failed.turn_id)
    assert.equal(completed.turn_id, working.turn_id)
    return starts.length
  }
  if (journeys[name]?.forkProbe) {
    const [source, failed, bound, checked] = events.filter((e) => e.capture).map((e) => e.state)
    assert.ok(source.session_id && source.turn_id && failed.session_id && failed.turn_id && bound.turn_id)
    assert.notEqual(failed.session_id, source.session_id)
    assert.notEqual(failed.turn_id, bound.turn_id)
    for (const frame of [failed, bound, checked]) {
      assert.deepEqual(frame.fork_source, [source.session_id, source.turn_id])
      assert.equal(frame.session_id, failed.session_id)
    }
    assert.equal(checked.turn_id, bound.turn_id)
    const audit = checked.delivery_events
    assert.equal(audit.length, 2)
    for (const [index, frame] of [failed, bound].entries()) {
      const send = audit[index]
      assert.ok(send.kind === 'send' && send.accepted && !send.check && send.token === send.receipt)
      assert.equal(send.lost, index === 0)
      assert.equal(send.session, frame.session_id)
      assert.equal(send.turn, frame.turn_id)
    }
    assert.notEqual(audit[0].token, audit[1].token)
    assert.deepEqual(
      events.filter((e) => e.state.pending_fork).map((e) => e.state.pending_fork),
      [audit[0].token, audit[0].token]
    )
    assert.ok(ids[0])
    if (bound.fork_bound) assert.ok(ids[1] && ids[0] !== ids[1])
    assert.deepEqual(
      starts.map((p) => p.input.map((item) => item.text)),
      bound.fork_bound ? [[question], ['B']] : [[question]]
    )
    const prior = beforeRetry.filter((e) => e.direction === 'out').map((e) => e.message.method)
    assert.equal(prior.filter((m) => m === 'turn/start').length, 1, 'failed opening submitted a prompt')
    // The adapter can retry one refused fork RPC without the optional agent server.
    const refused = prior.filter((m) => m === 'thread/fork').length
    assert.ok(refused === 1 || refused === 2, 'expected a refused native fork')
    const forks = params('thread/fork')
    const subsequent = forks.length - refused
    assert.ok(subsequent === 1 || (!bound.fork_bound && subsequent === 2))
    assert.ok(forks.every((p) => p.threadId === ids[0]))
    assert.equal(params('turn/steer').length + params('thread/inject_items').length + interrupts.length, 0)
    return starts.length
  }
  if (name === 'lost-send-context') {
    const last = events.at(-1).state
    const [send] = last.delivery_events
    assert.ok(send.lost && send.accepted && !send.check && send.token === send.receipt)
    assert.equal(last.session_id, send.session)
    assert.equal(last.turn_id, send.turn)
    assert.equal(last.queued, 0)
    assert.deepEqual(
      starts.map((p) => p.input[0].text),
      [question, followUp]
    )
    assert.ok(ids[0] && ids[0] === ids[1])
    assert.equal(params('turn/steer').length + interrupts.length + params('thread/inject_items').length, 0)
    return starts.length
  }
  if (journeys[name]?.followupGate) {
    const alternate = journeys[name].followupGate === 'end'
    const frames = events.filter((e) => e.capture).map((e) => e.state)
    assert.equal(frames.length, 5)
    const [before, submitting, edited, pending, settled] = frames
    const audit = events.at(-1).state.delivery_events
    assert.equal(audit.length, 2, 'expected the lost send and exactly one subsequent operation')
    const [send, second] = audit
    assert.ok(send.token && send.turn && send.session && before.turn_id !== send.turn)
    assert.equal(send.kind, 'send')
    assert.ok(!send.check && send.lost && send.accepted && send.token === send.receipt)
    assert.equal(submitting.delivery_token, send.token)
    assert.ok(submitting.sending && pending.sending)
    assert.equal(submitting.checking_delivery, false)
    assert.equal(edited.checking_delivery, false)
    assert.equal(pending.checking_delivery, !alternate)
    assert.equal(settled.checking_delivery, false)
    assert.equal(pending.delivery_token, second.token)
    assert.ok(second.accepted && !second.lost && second.receipt === second.token)
    assert.equal(second.session, send.session)
    assert.equal(second.kind, alternate ? 'steer' : 'send')
    assert.equal(second.check, !alternate)
    assert.equal(second.token === send.token, !alternate)
    if (!alternate) assert.equal(second.turn, send.turn)
    assert.ok(edited.delivery_uncertain && !edited.sending)
    for (const frame of [before, submitting, edited, pending, settled]) {
      assert.equal(frame.session_id, send.session)
      assert.equal(frame.queued, 0)
    }
    for (const frame of [edited, pending, settled]) assert.equal(frame.turn_id, send.turn)
    assert.deepEqual(
      starts.map((p) => p.input[0].text),
      [question, followUp]
    )
    assert.ok(ids[0] && ids[0] === ids[1])
    assert.equal(interrupts.length + params('thread/inject_items').length, 0)
    const steers = params('turn/steer')
    assert.equal(steers.length, alternate ? 1 : 0)
    if (alternate) {
      assert.equal(steers[0].threadId, ids[1])
      assert.equal(steers[0].input[0].text, followUp + ' ' + afterSend)
    }
    return starts.length
  }
  if (name === 'offline-followup') {
    assert.deepEqual(
      starts.map((p) => p.input[0].text),
      [question, followUp]
    )
    assert.ok(ids[0] && ids[0] === ids[1], 'follow-up left the original provider conversation')
    assert.deepEqual(interrupts, [])
    assert.equal(params('turn/steer').length, 0)
    const [before, offline, settled] = events.filter((e) => e.capture).map((e) => e.state)
    assert.ok(before.session_id && before.turn_id && settled.turn_id)
    assert.equal(offline.session_id, before.session_id)
    assert.equal(offline.turn_id, before.turn_id)
    assert.equal(settled.session_id, before.session_id)
    assert.notEqual(settled.turn_id, before.turn_id)
    return starts.length
  }
  if (name === 'session-keys' || name === 'session-preview') {
    if (name === 'session-preview') {
      const baseline = events.findIndex((event) => event.capture)
      assert.ok(baseline >= 0)
      const { session_id, turn_id, tabs } = events[baseline].state
      assert.ok(session_id && turn_id && tabs)
      for (const { state } of events.slice(baseline)) {
        assert.deepEqual([state.session_id, state.turn_id, state.tabs], [session_id, turn_id, tabs])
        assert.deepEqual(
          [state.sessions, state.turns, state.queued, state.draft_bytes, state.sending],
          [2, 1, 0, 12, false]
        )
      }
      assert.equal(params('thread/inject_items').length, 0)
    }
    assert.deepEqual(
      starts.map((p) => p.input[0].text),
      [question, 'Second task', 'Follow up']
    )
    assert.ok(ids[0] && ids[1] && ids[0] !== ids[1] && ids[1] === ids[2])
    assert.equal(interrupts.length + params('turn/steer').length, 0)
    return starts.length
  }
  if (name === 'history-race') {
    assert.deepEqual(
      starts.map((p) => p.input[0].text),
      [question, 'Second task']
    )
    assert.ok(ids.every(Boolean) && new Set(ids).size === 2, 'wrong provider conversation')
    assert.deepEqual(interrupts, [])
    assert.equal(params('turn/steer').length, 0)
    const [before, returned, next] = events.filter((e) => e.capture).map((e) => e.state)
    assert.ok(before.session_id && next.session_id && next.session_id !== before.session_id)
    assert.equal(returned.session_id, before.session_id, 'earlier send replaced Back')
    assert.equal(returned.turn_id, before.turn_id, 'earlier send changed the first turn')
    return starts.length
  }
  if (name === 'mac-focus-login') {
    const accounts = trace.filter((e) => e.direction === 'in' && e.message.id === 'bytebite-code:account')
    assert.deepEqual(
      accounts.map((e) => e.message.result.signedIn),
      [false, false, true]
    )
    assert.equal(params('model/list').length, 1)
    assert.ok(!calls.some((m) => m.method?.startsWith('thread/') || m.method?.startsWith('turn/')))
    return 0
  }
  if (
    name === 'draft-write-retry' ||
    name === 'quit-composing' ||
    name === 'initial-provider-permissions' ||
    name === 'palette-accents' ||
    name === 'palette-theme' ||
    name === 'remote-pairing-focus' ||
    name === 'remote-offline-grant' ||
    name === 'remote-offline-write-error'
  ) {
    assert.equal(starts.length + interrupts.length, 0)
    assert.ok(!calls.some((m) => m.method?.startsWith('thread/') || m.method?.startsWith('turn/')))
    return 0
  }
  if (journeys[name]?.firstRun) {
    for (const method of ['thread/start', 'thread/resume', 'thread/inject_items', 'turn/steer']) {
      assert.equal(params(method).length, 0, 'setup caused unexpected work')
    }
  }
  if (
    journeys[name]?.firstRun ||
    name === 'launch-menus' ||
    name === 'draft-branch' ||
    name === 'whats-new' ||
    name === 'local-log' ||
    name === 'settings-retry'
  ) {
    assert.equal(starts.length, 0, 'browsing desktop settings must not send a turn')
    assert.equal(interrupts.length, 0)
    return 0
  }
  if (name === 'import-session' || name === 'import-read-only' || name === 'export-session') {
    if (name === 'export-session') {
      assert.ok(!calls.some((m) => m.method?.startsWith('thread/') || m.method?.startsWith('turn/')))
    }
    assert.equal(starts.length, 0, 'import must never start a provider turn')
    assert.equal(interrupts.length, 0, 'import must not interrupt another conversation')
    return 0
  }
  if (name === 'side-recovery') {
    const before = beforeRetry.filter((e) => e.direction === 'out' && e.message.method === 'turn/start')
    assert.equal(before.length, 3, 'dispatch before Try again')
    const terminals = beforeRetry
      .filter((e) => e.direction === 'in' && e.message.method === 'turn/completed')
      .map((e) => [e.message.params.threadId, e.message.params.turn.status])
    assert.deepEqual(terminals, [
      [ids[1], 'interrupted'],
      [ids[1], 'failed']
    ])
    assert.equal(starts.length, 4)
    assert.ok(ids[0] && ids[1] && ids[0] !== ids[1])
    assert.deepEqual(ids.slice(2), [ids[1], ids[1]])
    assert.equal(params('thread/start').length, 2)
    assert.equal(params('turn/steer').length + params('thread/inject_items').length, 0)
    assert.deepEqual(interrupts, [ids[1], ids[1], ids[0]])
    assert.equal(starts[0].input[0].text, question)
    assert.ok(starts[1].input.at(-1).text.endsWith('\nSide request:\n' + opening + '\n\n> ' + passage))
    assert.equal(starts[2].input.length, 1)
    assert.equal(starts[2].input[0].text, followup + '\n\n> ' + passage)
    assert.deepEqual(starts[3], starts[2], 'retry changed the input or run settings')
    const [main, stopped, edited, failed, retried, final] = events.filter((e) => e.capture).map((e) => e.state)
    assert.ok(main.session_id && main.turn_id && stopped.side_session_id && main.session_id !== stopped.side_session_id)
    for (const frame of [stopped, edited, failed, retried, final]) {
      assert.equal(frame.session_id, main.session_id)
      assert.equal(frame.turn_id, main.turn_id)
      assert.equal(frame.side_session_id, stopped.side_session_id)
      assert.ok(frame.side_turn_id)
      assert.deepEqual([frame.queued, frame.side_queued, frame.draft_bytes], [0, 0, 0])
    }
    assert.ok(edited.side_editor && failed.side_editor)
    const [lost, ...extra] = final.delivery_events
    assert.deepEqual(extra, [])
    assert.ok(lost.lost && lost.accepted && !lost.check && lost.kind === 'send')
    assert.equal(lost.token, lost.receipt)
    assert.equal(lost.session, stopped.side_session_id)
    assert.equal(lost.turn, retried.side_turn_id)
    assert.equal(edited.side_turn_id, stopped.side_turn_id)
    assert.equal(new Set([stopped.side_turn_id, failed.side_turn_id, retried.side_turn_id]).size, 3)
    assert.equal(final.side_turn_id, retried.side_turn_id)
    return starts.length
  }
  if (name === 'queue-reading') {
    assert.equal(params('thread/start').length, 1)
    assert.equal(params('thread/resume').length + params('thread/inject_items').length, 0)
    const steers = params('turn/steer')
    assert.deepEqual(
      steers.map((steer) => steer.threadId),
      [ids[0], ids[0]]
    )
    assert.deepEqual(
      steers.map((steer) => steer.input.map((part) => part.text)),
      [[queueText], [followUp]]
    )
  }
  if (name === 'queue-documents') {
    assert.equal(params('turn/steer').length + params('thread/inject_items').length, 0)
  }
  if (name === 'covered-stream' || name === 'background-stream') {
    const state = (name) => events.find((e) => e.name === name).state
    if (name === 'background-stream') {
      const start = state('visible-start')
      const end = state('visible-end')
      assert.ok(start.sidebar && end.sidebar && start.sidebar_list_renders > 0)
      assert.ok(end.reply_bytes > start.reply_bytes && end.reply_bytes < coveredBytes)
      assert.ok(end.transcript_renders > start.transcript_renders, 'visible transcript did not refresh')
      assert.equal(end.sidebar_list_renders, start.sidebar_list_renders, 'streaming invalidated the Session list')
    }
    const frames = (name) => state(name).renders
    const count = frames('cover-end') - frames('cover-start')
    // Allow incidental focus, window and status updates. Text delivered to
    // an entirely covered conversation must not repaint the window per chunk.
    assert.ok(count < 32, count + ' covered redraws')
  }
  if (name === 'covered-queue' || name === 'covered-queue-save') {
    if (name === 'covered-queue-save') {
      const covered = events.find((e) => e.op === 'check_draft' && e.state.settings)
      assert.equal(covered.state.notice, 'Edit saved. The message left the queue. Check history before resending.')
      assert.equal(events.at(-1).state.notice, covered.state.notice, 'warning lost when closing Settings')
    }
    assert.deepEqual(
      starts.map((start) => start.input.map((part) => part.text)),
      [[question], [name === 'covered-queue-save' ? savedQueueText : queueText]]
    )
    assert.ok(ids.every(Boolean) && new Set(ids).size === 1)
    assert.equal(interrupts.length, 0)
    assert.equal(params('thread/start').length, 1)
    assert.equal(params('turn/steer').length + params('thread/inject_items').length, 0)
    return starts.length
  }
  if (name === 'main' || Object.hasOwn(journeys, name)) {
    const hasSide = ['side-stop', 'side-stop-locked', 'side-undo'].includes(name)
    assert.equal(starts.length, hasSide ? 2 : 1, 'unexpected number of provider dispatches')
    assert.ok(ids.every(Boolean) && new Set(ids).size === ids.length, 'conversation reused')
    if (name === 'launch-choices') {
      assert.deepEqual([starts[0].model, starts[0].effort], ['alternate', 'high'])
    }
    if (name === 'panic-recovery') {
      assert.equal(params('turn/steer').length + params('thread/inject_items').length, 0)
      assert.ok(!JSON.stringify(starts).includes(unsent))
    }
    if (name === 'recall-long') {
      const body = ('0123456789abcdef'.repeat(8).slice(0, -1) + '\n').repeat(16384).slice(0, -1) + '🦈é'
      assert.ok(starts[0].input[0].text === body, 'provider received a different message')
    } else if (name === 'recall-text') {
      const inputs = starts[0].input
      assert.deepEqual(
        inputs.map((item) => item.type),
        ['skill', 'text']
      )
      assert.equal(inputs[0].name, 'fixture-review')
      assert.equal(inputs[1].text, question)
    } else {
      assert.equal(starts[0].input[0].text, question)
    }
    if (
      journeys[name]?.stopBeforeReceipt ||
      ['late-first-receipt', 'lost-first-receipt', 'composing-first-receipt'].includes(name)
    ) {
      assert.deepEqual(
        starts[0].input.filter((item) => item.type === 'text').map((item) => item.text),
        [question]
      )
      assert.equal(params('thread/start').length, 1)
      assert.equal(params('turn/steer').length + params('thread/inject_items').length, 0)
    }
    const single = singleTurnCaptures.has(name) ? checkSingleTurn(name, trace, events, params, ids[0]) : null
    if (journeys[name]?.twoAccounts) {
      assert.equal(params('thread/start').length, 1)
      assert.equal(params('thread/resume').length, 0)
      assert.equal(params('thread/inject_items').length + params('turn/steer').length, 0)
    }
    if (name === 'removed-offline' || name === 'removed-closed-offline') {
      assert.equal(params('thread/start').length, 1)
      assert.equal(
        params('thread/resume').length + params('thread/inject_items').length + params('turn/steer').length,
        0
      )
    }
    if (['archive-offline', 'archive-refresh', 'archive-restore-offline', 'archive-restore-race'].includes(name)) {
      assert.equal(params('thread/start').length, 1)
      assert.equal(
        params('thread/resume').length + params('thread/inject_items').length + params('turn/steer').length,
        0
      )
      const [original, , after] = events.filter((e) => e.capture).map((e) => e.state)
      if (name === 'archive-offline') assert.equal(after.session_id, original.session_id)
      if (name === 'archive-restore-race') {
        assert.ok(original.session_id && original.turn_id)
        assert.equal(after.session_id, original.session_id)
        assert.equal(after.turn_id, original.turn_id)
      }
    }
    if (name === 'activity-archive' || name === 'archive-undo' || name === 'reply-table' || name === 'reply-formats') {
      assert.equal(starts[0].input.length, 1)
      const replies = trace
        .filter((e) => e.direction === 'in' && e.message.method === 'item/completed')
        .map((e) => e.message.params)
        .filter((p) => p.item.type === 'agentMessage')
      assert.equal(replies.length, 1)
      assert.equal(replies[0].threadId, ids[0])
      assert.equal(replies[0].turnId, single.providerTurn)
      assert.equal(replies[0].item.text, journeys[name].reply)
    }
    if (name === 'archive-undo') {
      const [original, firstOffer, reopened, secondOffer, kept, restored] = single.frames
      assert.deepEqual(
        events.filter((e) => e.op === 'sidebar').map((e) => e.state.sidebar_action),
        ['activity', 'hover', 'session_menu', 'undo', 'hover', 'session_menu', 'undo', 'open']
      )
      assert.equal(events.filter((e) => e.op === 'click_archive').length, 2)
      for (const frame of [original, reopened, restored]) {
        for (const [key, value] of Object.entries({ ...listedReply, ...undoSettled })) {
          assert.equal(frame[key], value, key)
        }
      }
      for (const offer of [firstOffer, secondOffer]) {
        for (const [key, value] of Object.entries(undoOffered)) assert.equal(offer[key], value, key)
        assert.equal(offer.archive_undo_id, original.session_id, 'Undo offered for another session')
      }
      for (const frame of [firstOffer, secondOffer, kept]) {
        assert.equal(frame.session_id, null)
        assert.equal(frame.turn_id, null)
      }
      assert.equal(secondOffer.draft_bytes, unsent.length)
      assert.equal(kept.active, secondOffer.active, 'Undo took over the selected draft')
      assert.equal(kept.session, false)
      assert.equal(kept.sessions, 1)
      assert.equal(kept.draft_bytes, unsent.length)
      assert.equal(kept.archive_pending, false)
      assert.equal(kept.archive_undo, false)
      assert.equal(restored.copy_sha256, createHash('sha256').update(journeys[name].reply).digest('hex'))
    }
    if (name === 'archive-tray') {
      const [original, tray, reading, restored] = single.frames
      assert.equal(tray.archived_id, original.session_id)
      assert.equal(reading.archived_id, original.session_id)
      assert.equal(reading.archive_history, true)
      assert.equal(restored.archive_history, false)
      assert.equal(restored.session_id, original.session_id)
      assert.equal(params('thread/start').length, 1)
      assert.deepEqual(params('thread/resume'), [])
    }
    if (name === 'activity-archive') {
      const { frames } = single
      const [settings, hovered, restored] = frames
      assert.deepEqual(
        events.filter((e) => e.op === 'sidebar').map((e) => e.state.sidebar_action),
        ['activity', 'settings', 'status', 'hover', 'quick_archive', 'archived', 'restore', 'open']
      )
      const archived = events.find((e) => e.op === 'wait' && e.state.archived_rows === 1)?.state
      assert.equal(archived?.archived_id, settings.session_id, 'wrong session in Archived')
      assert.equal(archived.archived_rows, 1)
      assert.equal(archived.sessions, 0)
      for (const frame of [settings, restored]) {
        for (const [key, value] of Object.entries(listedReply)) {
          assert.equal(frame[key], frame === settings && key === 'menu' ? 'activity' : value, key)
        }
      }
      assert.equal(hovered.session_id, null)
      assert.equal(hovered.turn_id, null)
      assert.equal(hovered.session, false)
      assert.equal(hovered.sessions, 1)
      assert.equal(hovered.menu, null)
      assert.equal(hovered.activity, true)
      assert.equal(hovered.editor, true)
      assert.equal(hovered.draft_bytes, 0)
      assert.equal(restored.copy_sha256, createHash('sha256').update(journeys[name].reply).digest('hex'))
      assert.equal(restored.draft_bytes, unsent.length)
      assert.equal(restored.editor, true)
    }
    if (name === 'stream-reply' || name === 'delta-reply' || name === 'tail-reply') {
      const incoming = (method) =>
        trace.filter((e) => e.direction === 'in' && e.message.method === method).map((e) => e.message.params)
      const started = incoming('item/started').filter((p) => p.item.type === 'agentMessage')
      const deltas = incoming('item/agentMessage/delta')
      const replies = incoming('item/completed').filter((p) => p.item.type === 'agentMessage')
      assert.equal(started.length, 1)
      assert.equal(replies.length, 1)
      const [{ item, threadId, turnId }] = started
      assert.ok(turnId && threadId === ids[0] && item.id)
      const tail = name === 'tail-reply'
      const prefix = tail
        ? outputText('C').repeat(32) + 'A'
        : outputText('A') + outputText('B') + outputText('C').repeat(38)
      assert.ok(item.text === (name === 'delta-reply' ? '' : prefix), 'wrong starting text')
      if (name === 'delta-reply') {
        const gates = events.filter((e) => e.op === 'mark' && e.name === 'delta-prefix-ready')
        assert.equal(gates.length, 1)
        const { state } = gates[0]
        assert.equal(state.session_id, single.frames[0].session_id)
        assert.equal(state.turn_id, single.frames[0].turn_id)
        assert.equal(state.status, 'working')
        assert.equal(state.history, true)
        assert.equal(state.reply_bytes, 16384)
        assert.equal(state.live_reply_bytes, null)
      }
      // The adapter deliberately omits live text from its trace. Check the
      // routes here, each painted length above and the exact settled text.
      assert.equal(deltas.length, name === 'delta-reply' ? 42 : 2)
      assert.ok(deltas.every((p) => !Object.hasOwn(p, 'delta')))
      for (const p of [...deltas, ...replies]) {
        assert.equal(p.threadId, threadId)
        assert.equal(p.turnId, turnId)
        assert.equal(p.itemId ?? p.item.id, item.id)
      }
      const suffix = tail ? 'EF' : outputText('E') + outputText('F')
      assert.ok(replies[0].item.text === prefix + suffix, 'wrong settled text')
      assert.equal(turnId, single.providerTurn)
      assert.deepEqual(
        single.frames.slice(0, tail ? 5 : 4).map((f) => [f.reply_bytes, f.live_reply_bytes]),
        tail
          ? [0, 1, 2, 2, 2].map((n) => [512, String(prefix.length + n)])
          : [40, 40, 41, 42].map((n) => [512, String(n * 16384)])
      )
    }
    if (name === 'long-reply' || name === 'large-diff') {
      const diff = name === 'large-diff'
      const replies = trace
        .filter((e) => e.direction === 'in' && e.message.method === 'item/completed')
        .map((e) => e.message.params)
        .filter((p) => p.item.type === (diff ? 'fileChange' : 'agentMessage'))
      assert.equal(replies.length, 1)
      const [{ item, turnId, threadId }] = replies
      assert.equal(threadId, ids[0])
      assert.equal(turnId, single.providerTurn)
      if (diff) {
        assert.equal(item.changes.length, 1)
        assert.equal(item.changes[0].kind.type, 'add')
        assert.equal(item.changes[0].diff, outputText('A') + outputText('B') + outputText('C').repeat(126) + '🦈')
      } else {
        assert.equal(Buffer.byteLength(item.text), replyBytes)
        assert.ok(item.text.endsWith('🦈'))
      }
      for (const frame of single.frames) {
        if (diff) assert.deepEqual(frame.saved_diff, [String(replyBytes), false])
        else assert.equal(frame.final_reply_bytes, String(replyBytes))
        assert.equal(frame.status, 'completed')
      }
      for (const {
        state: { pages }
      } of events) {
        assert.equal(pages.hosts + pages.children + pages.failed + pages.reading, 0)
      }
    }
    if (journeys[name]?.approval) {
      const { label, decision } = journeys[name].approval
      const [open, details, locked, saved] = single.frames
      assert.ok(open.approval_id)
      assert.deepEqual([open.approval, details.approval, locked.approval], ['open', 'open', label])
      assert.equal(details.approval_id, open.approval_id)
      assert.equal(locked.approval_id, open.approval_id)
      assert.equal(saved.saved_approval_id, open.approval_id)
      assert.equal(saved.saved_approval, label)
      assert.equal(params('thread/start').length, 1)
      const exchange = []
      for (const { direction, message } of trace) {
        const { method, params: p, id } = message
        if (direction === 'in' && method === 'item/commandExecution/requestApproval') {
          assert.equal(p.threadId, ids[0])
          assert.equal(p.turnId, single.providerTurn)
          if (journeys[name].approval.command) assert.equal(p.command, journeys[name].approval.command)
          exchange.push(['request', id])
        } else if (direction === 'out' && (Object.hasOwn(message, 'result') || Object.hasOwn(message, 'error'))) {
          exchange.push(['answer', id, message.result])
        } else if (direction === 'in' && method === 'serverRequest/resolved') {
          assert.equal(p.threadId, ids[0])
          exchange.push(['resolved', p.requestId])
        }
      }
      assert.deepEqual(exchange, [
        ['request', 7],
        ['answer', 7, { decision }],
        ['resolved', 7]
      ])
    }
    if (name === 'question-pair' || name === 'question-receipt' || name === 'question-many') {
      assert.equal(params('turn/steer').length, 0, 'an answer steered the turn')
      const exchange = []
      let turn
      for (const { direction, message } of trace) {
        const { method, params: p, id } = message
        if (direction === 'out' && (Object.hasOwn(message, 'result') || Object.hasOwn(message, 'error'))) {
          exchange.push(['answer', id, message.result])
        } else if (direction === 'in' && method === 'item/tool/requestUserInput') {
          turn ??= p.turnId
          assert.ok(turn && p.turnId === turn && p.threadId === ids[0], 'question left the original turn')
          if (name === 'question-many') {
            assert.deepEqual(
              p.questions.map((q) => q.id),
              ['color', ...Array.from({ length: 127 }, (_, i) => 'q' + (i + 2)), 'shape']
            )
          }
          if (name === 'question-receipt' && id === 7) {
            assert.equal(p.questions[1].question, receiptPages.join(''))
          }
          if (name === 'question-pair' && id === '7') {
            assert.equal(p.questions[0].options.length, 10)
            assert.ok(p.questions[0].question.length > 800)
          }
          exchange.push(['question', id])
        } else if (direction === 'in' && method === 'serverRequest/resolved') {
          assert.equal(p.threadId, ids[0])
          exchange.push(['resolved', p.requestId])
        } else if (direction === 'in' && method === 'turn/completed') {
          assert.equal(p.threadId, ids[0])
          assert.equal(p.turn.id, turn)
          exchange.push(['terminal', p.turn.status])
        }
      }
      if (name === 'question-pair') {
        const [retry, ...extra] = events.filter((e) => e.capture && e.state.question_retry)
        assert.ok(retry && !extra.length, 'missing or duplicate retry card')
        const [lost, resent, ...more] = events.at(-1).state.delivery_events
        assert.ok(lost.token && lost.request && lost.blocked && !more.length)
        assert.deepEqual(retry.state.delivery_events, [lost], 'unexpected automatic retry')
        assert.equal(lost.token, retry.state.question_retry_token)
        assert.equal(lost.session, retry.state.session_id)
        assert.equal(lost.session, events.at(-1).state.session_id)
        assert.equal(retry.state.turn_id, events.at(-1).state.turn_id)
        assert.deepEqual(resent, { ...lost, blocked: false, same_command: true })
      }
      if (name === 'question-many') {
        const answers = { color: { answers: ['Violet'] }, shape: { answers: ['Square'] } }
        for (let n = 2; n <= 128; n++) answers['q' + n] = { answers: ['Step ' + n] }
        assert.deepEqual(exchange, [
          ['question', 7],
          ['answer', 7, { answers }],
          ['resolved', 7],
          ['terminal', 'completed']
        ])
      } else {
        // The peer deliberately reuses the same digits with two different JSON types.
        assert.deepEqual(exchange, [
          ['question', 7],
          ['answer', 7, { answers: { color: { answers: ['Violet'] }, shape: { answers: ['Square'] } } }],
          ['resolved', 7],
          ['question', '7'],
          ['answer', '7', { answers: { color: { answers: ['Blue'] } } }],
          ['resolved', '7'],
          ['terminal', 'completed']
        ])
      }
    }
    if (name === 'saved-images') {
      const images = starts[0].input.filter((item) => item.type === 'image')
      assert.equal(images.length, 2)
      assert.ok(images[0].url !== images[1].url, 'the two chart inputs must differ')
      assert.equal(params('turn/steer').length + params('thread/inject_items').length, 0)
      const [details, blue, orange, failed, recovered] = events.filter((e) => e.capture).map((e) => e.state)
      assert.ok(details.session_id && details.turn_id)
      assert.ok(blue.saved_image_id && orange.saved_image_id && blue.saved_image_id !== orange.saved_image_id)
      assert.equal(failed.saved_image_id, blue.saved_image_id)
      assert.equal(recovered.saved_image_id, blue.saved_image_id)
      for (const frame of [blue, orange, failed, recovered]) {
        assert.equal(frame.session_id, details.session_id)
        assert.equal(frame.turn_id, details.turn_id)
      }
    }
    if (name === 'attachments' || name === 'recall-message' || name === 'restore-stopped') {
      const [, note, chart, image, paste] = starts[0].input
      assert.equal(starts[0].input.length, name === 'attachments' ? 5 : 4, 'unexpected or duplicated attachment')
      assert.match(note.text, /"Notes\.txt"/)
      assert.match(chart.text, /"Chart\.png"/)
      assert.equal(image.type, 'image')
      assert.match(image.url, /^data:image\/png;base64,/)
      if (name === 'attachments') assert.match(paste.text, /"pasted-text\.txt"/)
    }
    if (name === 'idle-composer') {
      const [start, end] = events.filter((e) => e.op === 'mark')
      for (const { state } of [start, end]) {
        assert.ok(state.editor && state.visible && state.active_window, 'idle editor lost focus')
        assert.equal(state.scene.moving, false)
        assert.equal(state.status, 'completed')
      }
      assert.ok(end.at - start.at >= 4900, 'idle sample was cut short')
      // Allow incidental window updates, but reject a continuing blink loop.
      const renders = end.state.renders - start.state.renders
      assert.ok(renders <= 2, `focused idle composer repainted the desktop ${renders} times`)
      assert.equal(interrupts.length, 0)
      assert.equal(params('turn/steer').length, 0)
    }
    if (name === 'redraw-budget') checkRedrawBudget(events)
    if (name === 'activity-idle') {
      const frames = events.filter((e) => e.capture)
      assert.equal(frames.length, 2)
      const [empty, listed] = frames
      const { session_id, turn_id, last_activity_ms } = empty.state
      assert.ok(session_id && turn_id && Number.isFinite(last_activity_ms))
      assert.equal(empty.state.sidebar_rows, 0)
      for (const { state } of frames) {
        for (const [key, value] of Object.entries(idleActivity)) assert.equal(state[key], value, key)
        assert.equal(state.session_id, session_id)
        assert.equal(state.turn_id, turn_id)
        assert.equal(state.last_activity_ms, last_activity_ms)
      }
      assert.ok(empty.at < last_activity_ms + 30000, 'missed the read grace period')
      assert.ok(listed.at >= last_activity_ms + 30000, 'listed as Idle before the grace period')
      // A second periodic poll would leave the row hidden for up to a minute.
      // Allow for dispatch and capture after the observed unread -> read change.
      assert.ok(listed.at <= empty.at + 33000, 'missed the 30 second read deadline')
      assert.equal(listed.state.activity_current, true)
    }
    if (['recall-message', 'recall-text', 'recall-long', 'restore-stopped'].includes(name)) {
      assert.equal(params('turn/steer').length, 0, 'recalling a message must not steer')
      const settled = events.findIndex((e) => e.capture)
      assert.ok(settled >= 0, 'missing original turn')
      const { session_id, turn_id } = events[settled].state
      assert.ok(session_id && turn_id)
      for (const { state } of events.slice(settled)) {
        if (!state.session) {
          assert.equal(state.tabs, 2)
          assert.equal(state.sessions, 1)
          assert.equal(state.draft_bytes, 0)
          continue
        }
        assert.equal(state.session_id, session_id, 'recall changed the session')
        assert.equal(state.turn_id, turn_id, 'recall changed the turn')
        assert.equal(state.status, name === 'restore-stopped' ? 'interrupted' : 'completed')
        assert.equal(state.sending, false, 'recall sent a message')
        assert.equal(state.queued, 0, 'recall queued a message')
      }
    }
    if (hasSide) {
      if (name === 'side-stop') {
        const [lost, checked, ...other] = events.at(-1).state.delivery_events
        assert.ok(lost?.accepted && lost.lost && !lost.check && lost.kind === 'side')
        assert.deepEqual(checked, { ...lost, lost: false, check: true })
        assert.deepEqual(other, [])
      }
      const request = starts[1].input.at(-1).text
      const expected = name === 'side-undo' ? 'Temporary question after undo' : 'Check side only'
      assert.ok(request.endsWith('\nSide request:\n' + expected), 'side draft was lost or duplicated')
      assert.equal(starts[1].cwd, starts[0].cwd)
      for (const field of ['approvalPolicy', 'sandboxPolicy', 'model', 'effort']) {
        assert.deepEqual(starts[1][field], starts[0][field], 'side request changed ' + field)
      }
    }
    if (name === 'queue-remove') {
      const picker = events.findIndex((event) => event.state.menu === 'model')
      const dismissed = events.slice(picker + 1).find((event) => event.op === 'key')
      assert.ok(picker >= 0 && dismissed && !dismissed.state.stop_armed, 'closing the model picker armed Stop')
      const edit = events.findIndex((event) => event.state.queue_editor)
      const cancel = events.slice(edit + 1).find((event) => event.op === 'key')
      assert.ok(edit >= 0 && cancel && !cancel.state.stop_armed, 'closing the queue editor armed Stop')
      assert.equal(starts[0].input.length, 1, 'unexpected provider input')
      assert.equal(params('turn/steer').length, 0, 'queued message steered the running turn')
      assert.equal(params('thread/inject_items').length, 0, 'unexpected input while editing the queue')
      const frames = events.filter((e) => e.capture).map((e) => e.state)
      assert.equal(frames.length, 8)
      const [running, queued, focused, saved, removed, stopped, draft, returned] = frames
      assert.ok(running.session_id && running.turn_id)
      const clicks = events.filter((e) => e.op === 'click_queue_editor')
      assert.equal(clicks.length, 1)
      const click = events.indexOf(clicks[0])
      assert.ok(events[click - 1].state.search_field && !events[click - 1].state.queue_editor)
      const refocused = events[click + 1].state
      assert.ok(refocused.search && !refocused.search_field && refocused.queue_editor)
      assert.ok(queued.queued_id, 'missing queued message')
      for (const frame of [focused, saved]) {
        assert.equal(frame.queued_id, queued.queued_id, 'edit replaced the queued message')
        assert.equal(frame.queued, 1)
        assert.equal(frame.status, 'working')
        assert.equal(frame.turns, 1)
        assert.equal(frame.search, false)
        assert.equal(frame.stop_armed, false)
        assert.equal(frame.sending, false)
      }
      assert.ok(focused.editing_queue && focused.queue_editor && !focused.editor)
      assert.equal(focused.queued_bytes, queueText.length)
      assert.ok(!saved.editing_queue && !saved.queue_editor && saved.queue_waiting)
      assert.equal(saved.queued_bytes, savedQueueText.length)
      for (const frame of [focused, saved, removed, stopped, returned]) {
        assert.equal(frame.draft_bytes, unsent.length, 'main draft changed during queue edit')
      }
      assert.equal(draft.session, false, 'Back did not restore the new session draft')
      for (const frame of [queued, focused, saved, removed, stopped, returned]) {
        assert.equal(frame.session_id, running.session_id, 'session changed')
        assert.equal(frame.turn_id, running.turn_id, 'original turn changed')
      }
    }
    if (name === 'offline-history') {
      const [before, after] = events.filter((e) => e.capture).map((e) => e.state)
      assert.ok(before.session_id && before.turn_id)
      assert.equal(before.session_id, after.session_id)
      assert.equal(before.turn_id, after.turn_id)
    }
    if (name === 'offline-recovery' || name === 'offline-selection') {
      assert.equal(params('turn/steer').length, 0)
      const [before, offline, ...rest] = events.filter((e) => e.capture).map((e) => e.state)
      const [draft, returned] = rest.splice(-2)
      assert.ok(before.session_id && before.turn_id)
      assert.equal(draft.session, false)
      for (const frame of [offline, ...rest, returned]) {
        assert.equal(frame.session_id, before.session_id)
        assert.equal(frame.turn_id, before.turn_id)
      }
    }
    if (name === 'large-output' || name === 'archive-session') {
      const deltas = trace
        .filter((e) => e.direction === 'in' && e.message.method === 'item/commandExecution/outputDelta')
        .map((e) => e.message.params)
      const { frames, providerTurn: turn } = single
      assert.ok(deltas.every((p) => p.threadId === ids[0] && p.turnId === turn && p.itemId === 'work'))
      assert.equal(deltas.map((p) => p.delta).join(''), outputPages.join(''))
      if (name === 'archive-session') {
        const commands = trace.filter(
          ({ direction, message }) =>
            direction === 'in' && message.method === 'item/completed' && message.params.item.id === 'work'
        )
        assert.equal(commands.length, 1)
        const command = commands[0].message.params
        assert.equal(command.item.command, archivedCommand)
        assert.equal(command.threadId, ids[0])
        assert.equal(command.turnId, turn)
        assert.deepEqual(
          frames.map((s) => s.archive_tab),
          [false, true, true, true, true, false]
        )
        for (const frame of frames) {
          assert.equal(frame.status, 'completed')
          assert.equal(frame.archive_history, frame.archive_tab)
          if (frame.archive_tab) {
            assert.equal(frame.editor, false)
            assert.equal(frame.draft_bytes, question.length)
            assert.equal(frame.sending, false)
          }
        }
        assert.equal(frames.at(-1).draft_bytes, unsent.length)
        return starts.length
      }
      assert.deepEqual(
        frames.map((f) => f.status),
        [...Array(5).fill('working'), 'interrupted']
      )
      return starts.length
    }
    if (journeys[name]?.stopBeforeReceipt) {
      const held = events.find((e) => e.op === 'wait_first_receipt').state.held_first
      assert.ok(held?.command_id && held.session_id && held.turn_id)
      assert.equal(events.find((e) => e.op === 'check_draft').state.pending_first, held.command_id)
      const [working, interrupted, settled] = single.frames
      assert.deepEqual(working.held_first, held)
      assert.deepEqual(interrupted.held_first, held)
      assert.equal(settled.held_first, undefined)
      assert.equal(working.session_id, held.session_id)
      assert.equal(working.turn_id, held.turn_id)
      assert.deepEqual(
        single.frames.map((s) => s.status),
        ['working', 'interrupted', 'interrupted']
      )
      return starts.length
    }
    const offlineStop = name === 'offline-stop' || name === 'offline-first-stop'
    if (offlineStop) {
      const [before, disconnected, after] = events.filter((e) => e.capture).map((e) => e.state)
      assert.ok(before.session_id && before.turn_id)
      for (const frame of [disconnected, after]) {
        assert.equal(frame.session_id, before.session_id)
        assert.equal(frame.turn_id, before.turn_id)
      }
    }
    if (name === 'escape-stop') {
      const commands = events.filter((e) => e.op === 'action')
      assert.equal(commands.length, 2)
      assert.equal(commands[1].state.stop_armed, false, 'menu command retained Stop')
      const keys = events.filter((e) => e.op === 'key')
      assert.equal(keys.at(-2).state.stop_armed, true, 'a repeated keydown confirmed Stop before keyup')
    }
    if (name === 'mac-quit') {
      const [before, cancelled, stopped, preview, returned] = events.filter((e) => e.capture).map((e) => e.state)
      assert.equal(preview.scene.moving, true, 'expected a moving Scene preview before hide')
      assert.equal(returned.scene.moving, true, 'Scene preview stayed paused after reopen')
      assert.ok(returned.scene.frames > preview.scene.frames, 'no Scene preview painted on return')
      assert.ok(before.session_id && before.turn_id)
      for (const frame of [cancelled, stopped]) {
        assert.equal(frame.session_id, before.session_id)
        assert.equal(frame.turn_id, before.turn_id)
      }
      assert.ok(!JSON.stringify(starts).includes(unsent), 'unsent draft reached the provider')
    }
    if (
      [
        'mac-quit',
        'main-stop',
        'redraw-budget',
        'restore-stopped',
        'escape-stop',
        'queue-remove',
        'queue-reading',
        'queue-documents'
      ].includes(name) ||
      offlineStop
    ) {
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
      offlineStop ||
        [
          'side-stop',
          'side-stop-locked',
          'main-stop',
          'redraw-budget',
          'restore-stopped',
          'mac-quit',
          'escape-stop',
          'queue-remove',
          'queue-reading',
          'queue-documents',
          'main',
          'screens'
        ].includes(name)
        ? [...ids].reverse()
        : [],
      'wrong interrupt target or duplicate'
    )
  }
  return starts.length
}
