// Additional receipt and window state cases use the same isolated profile, driver and scripted peer.
import assert from 'node:assert/strict'

const wait = (state) => ({ op: 'wait', state })
const click = (x, y) => ({ op: 'click', x, y })
const ready = [
  wait({ online: true, model_ready: true, onboarding: false, editor: true }),
  { op: 'resize', width: 1280, height: 850 },
  wait({ width: 1280, height: 850 })
]
const start = [...ready, { op: 'text', text: 'Acceptance flow' }, { op: 'key', key: 'enter' }]
const settle = { op: 'sleep', ms: 500 }
const press = (key) => ({ op: 'key', key })
const complete = (turns) => wait({ status: 'completed', turns, history: true, draft_bytes: 0, editor: true })
const capture = { op: 'capture' }

export const submissions = {
  // The rail must follow the Session being opened, not the one being left.
  'sidebar-fold': {
    starts: 2,
    reply: 'Completed',
    receipts: [],
    steps: [
      ...start,
      complete(1),
      { op: 'focus_tab_actions' },
      wait({ tab_actions_focused: true }),
      press('menu_enter'),
      wait({ menu: 'session', rename_focused: true }),
      press('down'),
      wait({ pin_focused: true }),
      press('menu_enter'),
      wait({ menu: null, session_pinned: true }),
      { op: 'action', action: 'new_session' },
      wait({ session: false, sessions: 1, editor: true }),
      { op: 'text', text: 'Second task' },
      press('enter'),
      wait({ sessions: 2, session_pinned: false }),
      complete(1),
      click(38, 278),
      wait({ sidebar_folds: ['projects:recents'] }),
      click(91, 232),
      wait({ session_pinned: true, editor: true }),
      settle,
      wait({ sidebar_folds: ['projects:recents'] }),
      capture
    ]
  },
  'submission-settings': {
    starts: 0,
    receipts: ['WorkSettings true', 'Status true', 'SidebarSetting { preferences: true } true', 'Other false'],
    steps: [
      ...ready,
      { op: 'add_project' },
      wait({ target_blocked: false }),
      { op: 'refresh_usage' },
      { op: 'action', action: 'settings' },
      wait({ settings: true }),
      { op: 'compact_sidebar' },
      settle,
      { op: 'key', key: 'escape' },
      wait({ settings: false, notice: null }),
      { op: 'pin_missing_session' },
      wait({ fault: true })
    ]
  },
  'submission-restore': {
    starts: 1,
    reply: 'Archived reply',
    receipts: ['TranscriptRestore true'],
    steps: [
      ...start,
      wait({ status: 'completed', history: true, draft_bytes: 0 }),
      click(475, 18),
      wait({ menu: 'session' }),
      { op: 'click_archive', control: 'archive' },
      wait({ sessions: 0, session: false, menu: null, editor: true }),
      { op: 'sidebar', control: 'archived' },
      wait({ archive_open: true, archived_rows: 1 }),
      { op: 'sidebar', control: 'read_archived' },
      wait({ archive_tab: true, archive_history: true, editor: false }),
      { op: 'click_archive', control: 'restore' },
      wait({ sessions: 1, archive_tab: false, history: true, fault: false }),
      settle
    ]
  },
  'submission-restart': {
    starts: 2,
    scenario: 'usage-limit',
    receipts: ['Restart true'],
    steps: [
      ...start,
      wait({ status: 'failed', history: true, draft_bytes: 0 }),
      { op: 'click_resume_limit' },
      wait({ turns: 2, status: 'completed' })
    ]
  },
  'submission-stop-all': {
    starts: 2,
    scenario: 'background-continuation',
    receipts: ['StopAllTasks true', 'SideChat true'],
    steps: [
      ...start,
      wait({ status: 'working', draft_bytes: 0, history: true }),
      { op: 'action', action: 'toggle_panel' },
      wait({ panel_kind: 'changes', panel_loaded: true }),
      { op: 'focus_new_panel' },
      press('space'),
      wait({ panel_kind: 'new', panel_loaded: true }),
      click(880, 242),
      wait({ side_editor: true, side_loaded: false }),
      { op: 'input', target: 'side', text: 'Run a task', submit: true },
      wait({ side_background: true, side_history: true, side_draft_bytes: 0 }),
      click(1015, 18),
      wait({ side_confirm: true }),
      press('tab'),
      press('space'),
      wait({ side_chat: false, side_undo: true }),
      settle
    ]
  }
}

export function checkSubmissions(name, trace, events) {
  const { starts, receipts } = submissions[name]
  const final = events.at(-1).state
  const calls = trace.filter((e) => e.direction === 'out' && e.message.method === 'turn/start')
  assert.equal(calls.length, starts)
  for (const item of receipts) assert.ok(final.receipts.includes(item), JSON.stringify(final.receipts))
  if (name === 'submission-settings') assert.equal(final.notice, 'Session not found')
  console.log(JSON.stringify({ receipts: final.receipts, notice: final.notice }))
  return calls.length
}
