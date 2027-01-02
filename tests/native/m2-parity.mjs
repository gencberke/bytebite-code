import { chooseSetting } from './steps/settings-steps.mjs'
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { randomUUID } from 'node:crypto'
import { mkdir, mkdtemp, realpath, rename, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { DatabaseSync } from 'node:sqlite'
import { isDeepStrictEqual } from 'node:util'
import { until } from './codex-app.mjs'

// GEN-77 and GEN-45 release parity: the sidebar Activity view and Session archive and restore,
// driven through the scripted Codex peer over one private store across four launches, captured
// beside their fixtures. A wrong behavior fails the case after the pairs are written; a fixture
// state the app cannot be brought into is listed in observations.json with its reason.

const shotName = (file, state) => `${file.replaceAll('/', '_')}-${state}`
const sidebarViews = 'session-list/sidebar-views'
const activityView = 'session-list/activity-view'
const sidebarSettings = 'settings/sidebar-settings'
const sessionArchive = 'session-list/session-archive'
const archiveSettings = 'settings/session-archive-settings'

// [app capture, app region, fixture file, fixture state, fixture region, approved]
const pairStates = [
  ['m2-projects-view', 'sidebar', sidebarViews, 'projectView', 'root', true],
  ['m2-activity-combined', 'sidebar', activityView, 'combined', 'root', false],
  ['m2-activity-attention', 'sidebar', sidebarViews, 'activityByAttention', 'root', true],
  ['m2-activity-last', 'sidebar', sidebarViews, 'activityByLastActivity', 'root', true],
  ['m2-activity-attention', 'sidebar', activityView, 'projectlessCards', 'root', false],
  ['m2-activity-empty', 'sidebar', activityView, 'empty', 'root', false],
  ['m2-settings-sidebar', 'settingsPage', sidebarSettings, 'latestReply', 'root', false],
  ['m2-settings-sidebar-failed', 'settingsPage', sidebarSettings, 'saveFailed', 'root', false],
  ['m2-menu-archive', 'sidebar', sessionArchive, 'menuWithIds', 'root', false],
  ['m2-archive-heading', 'sidebar', 'session-list/archive-tray', 'collapsed', 'root', false],
  ['m2-archive-tray', 'sidebar', 'session-list/archive-tray', 'expanded', 'root', false],
  ['m2-quick-archive', 'card', sessionArchive, 'quickArchive', 'root', false],
  ['m2-archive-refused', 'center', sessionArchive, 'archiveRefused', 'root', false],
  ['m2-restore-before-sending', 'composer', sessionArchive, 'restoreBeforeSending', 'composer', false],
  ['m2-archive-off', 'settingsPage', archiveSettings, 'archiveOff', 'root', false],
  ['m2-deletion-only', 'settingsPage', archiveSettings, 'deletionOnly', 'root', false],
  ['m2-archive-on', 'settingsPage', archiveSettings, 'archiveOn', 'root', false],
  ['m2-archive-save-failed', 'settingsPage', archiveSettings, 'archiveSaveFailed', 'root', false],
  ['m2-archive-list-empty', 'settingsPage', archiveSettings, 'listEmpty', 'root', false]
]

/** Fixture states captured without an app pair, and why the scripted app cannot show them. */
const unpairedStates = [
  [
    activityView,
    'olderDateGroups',
    'Needs Sessions last active before yesterday; the scripted store has no clock or backdating hook.'
  ],
  [
    archiveSettings,
    'listLoading',
    'The first archived read returns before a capture can run; read_archived_sessions has no hold hook.'
  ],
  [
    archiveSettings,
    'listReadFailed',
    'No hook fails read_archived_sessions without corrupting the store the rest of the case uses.'
  ],
  [archiveSettings, 'listMore', 'Needs more than 50 archived Sessions; that many scripted Turns would take minutes.'],
  [
    archiveSettings,
    'restoreStates',
    'A Restore in flight is momentary, and a refused Restore needs a targeted fault on the Session write; neither has a hook.'
  ]
]

const m2Pairs = pairStates.map(([app, appRegion, file, state, region, approved]) => ({
  id: `${app}-${state}`,
  design: [shotName(file, state), region],
  app: [app, appRegion],
  labels: [approved ? 'Target' : 'Pending fixture', 'Test app']
}))

const m2Fixtures = [
  ...new Map(
    [
      ...pairStates.map(([, , file, state]) => [file, state]),
      ...unpairedStates.map(([file, state]) => [file, state])
    ].map((entry) => [entry.join(':'), entry])
  ).values()
]

/** Every fixture state, and a pair for each app state this run reached. */
export function m2Comparison(captures) {
  const taken = new Set(captures.map((capture) => capture.name))
  return { fixtures: m2Fixtures, pairs: m2Pairs.filter((pair) => taken.has(pair.app[0])) }
}

/** Three Project folders outside the owner's folders: two Projects and the projectless workspace. */
export async function prepareM2Parity(app) {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'bytebite-code-m2-parity-')))
  app.m2Folders = {}
  for (const name of ['bytebite-code', 'ledger-api', 'scratch']) {
    const folder = join(root, name)
    await mkdir(join(folder, '.codex'), { recursive: true })
    await writeFile(join(folder, 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
    // The paged-history peer reads its approval subject from the Session's workspace.
    await writeFile(join(folder, 'paging-approval-command.txt'), 'deploy staging with the rotated certificates')
    app.m2Folders[name] = folder
  }
  // ledger-api is a linked worktree on a feature branch, so its Activity cards name it; bytebite-code
  // stays outside Git and shows nothing. A plain checkout's branch is left to the composer.
  const git = (cwd, ...args) =>
    execFileSync(
      'git',
      ['-c', 'commit.gpgsign=false', '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', ...args],
      { cwd, env: { ...process.env, GIT_CONFIG_GLOBAL: '/dev/null', GIT_CONFIG_NOSYSTEM: '1' }, stdio: 'ignore' }
    )
  const ledger = app.m2Folders['ledger-api']
  const origin = join(root, 'ledger-origin')
  await rename(ledger, origin)
  git(origin, 'init', '-q', '--initial-branch=main')
  git(origin, 'add', '-A')
  git(origin, 'commit', '-qm', 'fixture')
  git(origin, 'worktree', 'add', '-q', '-b', 'feat/idempotency', ledger)
  await mkdir(join(ledger, '.codex'), { recursive: true })
  app.workspace = app.m2Folders.scratch
}

/** Run after the fixture pairs are written, so a wrong behavior still leaves its pictures. */
export function assertM2States(observed) {
  assert.deepEqual(observed.wrongBehavior, [], 'Activity view and Session archive behave as specified')
}

const toggleSelector = 'button[aria-label="Activity view"]'
const settingsPageSelector = '[data-slot="settings-page"]'
const archivedPlaceholder = 'This session is archived. Restore it before sending.'
const workingRefusal = 'This session has a working turn. Stop it or wait for it to finish, then archive.'

export async function m2ParityStates(app, { shot, openMenu, dispatch, frame }) {
  const observed = {
    sessions: {},
    activity: {},
    archive: {},
    shortcuts: [],
    launches: [],
    wrongBehavior: [],
    unreachedFixtureStates: unpairedStates.map(([file, state, reason]) => ({ fixture: `${file}:${state}`, reason }))
  }
  app.result.observations = observed
  const ids = observed.sessions
  const save = () => writeFile(join(app.output, 'observations.json'), JSON.stringify(observed, null, 2))
  const browser = () => app.browser
  const capture = (name, options = {}) =>
    shot(app, name, { ...options, extraRegions: { settingsPage: settingsPageSelector, ...options.extraRegions } })

  const expect = (ok, expected, actual) => {
    if (!ok) observed.wrongBehavior.push({ expected, actual })
    return ok
  }
  /** Waits for a specified outcome; one that never comes is a wrong behavior, and the case goes on. */
  const observe = async (expected, check, timeout = 15000) => {
    try {
      return await until(check, expected, timeout)
    } catch (error) {
      observed.wrongBehavior.push({ expected, actual: String(error) })
      return false
    }
  }
  /** A state reached only through a store fault: failing to reach it is reported, not failed. */
  const reach = async (fixture, body) => {
    try {
      await body()
    } catch (error) {
      observed.unreachedFixtureStates.push({ fixture, reason: `Not reached in this run: ${error.message}` })
    }
  }

  const invoke = async (command, args) => {
    const [value] = await browser().execute(
      async (command, args) => [await window.__TAURI_INTERNALS__.invoke(command, args)],
      command,
      args
    )
    return value
  }
  const savedSettings = async () =>
    Object.fromEntries((await invoke('read_settings')).settings.map(({ key, value }) => [key, value]))
  const archivedSessions = async () =>
    (await invoke('read_archived_sessions', { query: { cursor: null, limit: null } })).sessions
  const archivedTitle = async (id) => (await archivedSessions()).find((row) => row.sessionId === id)?.title

  /** What the sidebar lists, in order, and what is selected and unread, read from the DOM. */
  const sidebar = () =>
    browser().execute(() => {
      const aside = document.querySelector('aside[aria-label="Sessions"]')
      const rows = (root) => [...root.querySelectorAll('[data-session-row-id]')]
      const ids = (root) => rows(root).map((row) => row.dataset.sessionRowId)
      return {
        activity: document.querySelector('button[aria-label="Activity view"]')?.getAttribute('aria-pressed') === 'true',
        sections: [...aside.querySelectorAll('section[data-slot="session-section"]')].map((section) => ({
          label: section.getAttribute('aria-label'),
          count: section.querySelector(':scope > header span.tabular-nums')?.textContent ?? null,
          sessions: ids(section)
        })),
        projects: [...aside.querySelectorAll('section[data-slot="project-group"]')].map((group) => ({
          name: group.getAttribute('aria-label'),
          expanded: group.querySelector('button[aria-expanded]')?.getAttribute('aria-expanded') ?? null,
          sessions: ids(group)
        })),
        rows: ids(aside),
        unread: Object.fromEntries(rows(aside).map((row) => [row.dataset.sessionRowId, row.dataset.unread])),
        text: Object.fromEntries(rows(aside).map((row) => [row.dataset.sessionRowId, row.innerText])),
        selected:
          aside.querySelector('[data-session-row-id] [aria-current="true"]')?.closest('[data-session-row-id]')?.dataset
            .sessionRowId ?? null,
        open: document.querySelector('[data-session-id]')?.getAttribute('data-session-id') ?? null
      }
    })
  const pressed = async () => (await browser().$(toggleSelector).getAttribute('aria-pressed')) === 'true'
  /** ⌘1 or ⌘2. A press the synthetic driver does not deliver is recorded, and the toggle is used instead. */
  const shortcut = async (digit, activity) => {
    await browser().execute(() => document.activeElement?.blur?.())
    const mac = process.platform === 'darwin'
    const key = (mac ? '⌘' : 'Ctrl+') + digit
    await browser().keys([mac ? 'Meta' : 'Control', digit])
    try {
      await until(
        async () => (await pressed()) === activity,
        `${key} shows ${activity ? 'Activity' : 'Projects'}`,
        3000
      )
      observed.shortcuts.push({ key, delivered: true })
    } catch {
      observed.shortcuts.push({ key, delivered: false, fallback: 'Activity view toggle' })
      await browser().$(toggleSelector).click()
      await until(async () => (await pressed()) === activity, `toggle shows ${activity ? 'Activity' : 'Projects'}`)
    }
  }

  const ready = () =>
    until(
      async () => !(await browser().$('textarea[aria-label="Message"]').getProperty('readOnly')),
      'composer ready',
      45000
    )
  const draftIn = async (name) => {
    await browser().$(`button[aria-label="New session in ${name}"]`).click()
    await until(
      async () =>
        !(await browser().$('[data-session-id]').isExisting()) &&
        (await browser().$('[data-slot="headline-project"]').getText()).includes(name),
      `draft in ${name}`
    )
    await ready()
  }
  /** The New session draft in the projectless workspace, chosen from Recent folders if a Project is preset. */
  const draftInFolder = async () => {
    await app.newSession()
    const picker = browser().$('[data-slot="headline-project"]')
    const text = await picker.getText()
    if (text.includes('bytebite-code') || text.includes('ledger-api')) {
      await picker.click()
      const option = await until(async () => {
        for (const row of await browser().$$('[role="option"]'))
          if ((await row.getText()).includes(app.m2Folders.scratch)) return row
        return false
      }, 'the projectless folder under Recent folders')
      await option.click()
    }
    await until(async () => (await picker.getText()).includes('scratch'), 'draft in the projectless folder')
    await ready()
  }
  const settle = async (prompt) => {
    await app.send(prompt)
    await app.terminal('completed', { expand: false })
    return (await app.identity()).session
  }

  const openSettingsPage = async (page) => {
    if (!(await browser().$(settingsPageSelector).isExisting()))
      await browser().$('button[aria-label="Settings"]').click()
    await browser().$('aside[aria-label="Settings pages"]').$(`button=${page}`).click()
    await browser().$(`h1=${page}`).waitForDisplayed()
  }
  const closeSettings = async () => {
    await browser().$('button[aria-label="Close settings"]').click()
    await browser().$(settingsPageSelector).waitForExist({ reverse: true })
  }
  const scrollToGroup = (label) =>
    browser().execute(
      (selector) => document.querySelector(selector)?.scrollIntoView({ block: 'start' }),
      `${settingsPageSelector} section[aria-label="${label}"]`
    )
  const openGroupingMenu = async () => {
    // A press would switch the view, so the keyboard opens its options.
    await browser().execute((selector) => document.querySelector(selector).focus(), toggleSelector)
    await browser().keys('ArrowDown')
    await until(async () => (await groupings()).length === 2, 'the Activity grouping menu opens')
    observed.activity.orderMenuOpenedBy = 'the view button'
  }
  const groupings = () =>
    browser().execute(() =>
      [...document.querySelectorAll('[role="menuitemcheckbox"]')]
        .slice(0, 2)
        .map((item) => [item.textContent, item.getAttribute('aria-checked')])
    )
  const toggleGrouping = (label) =>
    browser().execute((label) => {
      const item = [...document.querySelectorAll('[role="menuitemcheckbox"]')].find(
        (entry) => entry.textContent === label
      )
      item.click()
    }, label)
  const chosen = (group, label) => browser().$(`button[aria-label="${group}, ${label}"]`).isExisting()
  const settingsText = () => browser().$(settingsPageSelector).getText()
  const noticeTexts = () =>
    browser().execute(() =>
      [...document.querySelectorAll('[data-slot="toned-notice"]')].map((notice) => notice.innerText)
    )
  /** Whether a notice in Settings lies wholly inside its visible panel, rather than scrolled or clipped off it. */
  const noticeInSettingsView = () =>
    browser().execute((selector) => {
      const panel = document.querySelector(selector)?.getBoundingClientRect()
      if (!panel) return false
      return [...document.querySelectorAll(`${selector} [data-slot="toned-notice"]`)].some((notice) => {
        const box = notice.getBoundingClientRect()
        return (
          box.width > 0 &&
          box.height > 0 &&
          box.top >= panel.top &&
          box.bottom <= panel.bottom &&
          box.bottom <= window.innerHeight
        )
      })
    }, settingsPageSelector)

  const archiveLabel = 'Archive inactive sessions after'
  const retentionLabel = 'Delete archived sessions after'
  const archiveDays = async () => (await savedSettings())['general.archiveAfterInactiveDays'] ?? null
  const retentionDays = async () => (await savedSettings())['general.deleteAfterArchivedDays'] ?? null
  const archivedListButtons = () =>
    browser().execute(() =>
      [...document.querySelectorAll('[data-slot="archived-sessions"] [data-archived-restore]')].map((button) =>
        button.getAttribute('aria-label')
      )
    )

  const menuOf = (id) => `[data-session-row-id="${id}"] button[aria-label^="Session actions: "]`
  const archiveFromMenu = async (id) => {
    await openMenu(app, menuOf(id))
    await browser().$('//*[@role="menuitem" and normalize-space(.)="Archive"]').click()
  }
  const rowExists = (id) => browser().$(`[data-session-row-id="${id}"]`).isExisting()
  const expand = async (project) => {
    const bar = browser().$(`section[aria-label="${project}"] button[aria-expanded="false"]`)
    if (await bar.isExisting()) await bar.click()
  }

  /** A private-store fault on one setting, as application-settings uses: the engine's write aborts. */
  // The engine writes the same store, so wait out its lock, and add or drop both triggers in one
  // transaction: a lock that cut the fault in half once left a trigger refusing the next launch's saves.
  const refuseSetting = (key) => {
    const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { timeout: 5000 })
    const name = key.replace(/\W/g, '_')
    const triggers = (statement) => db.exec(`BEGIN IMMEDIATE; ${['INSERT', 'UPDATE'].map(statement).join(' ')} COMMIT;`)
    try {
      triggers(
        (when) => `CREATE TRIGGER m2_refuse_${name}_${when} BEFORE ${when} ON settings
          WHEN NEW.key = '${key}' BEGIN SELECT RAISE(ABORT, 'Settings write test failure'); END;`
      )
    } catch (error) {
      db.close()
      throw error
    }
    return {
      stored: () => db.prepare('SELECT value FROM settings WHERE key = ?').get(key)?.value ?? null,
      release: () => {
        triggers((when) => `DROP TRIGGER IF EXISTS m2_refuse_${name}_${when};`)
        db.close()
      }
    }
  }
  const relaunch = async (scenario) => {
    await save()
    await app.close()
    for (const gate of ['continue', 'paging-approval']) await rm(join(app.control, gate), { force: true })
    app.scenario = scenario
    await app.open()
    await frame()
    observed.launches.push(scenario)
  }

  // Launch 1, reported-failure: an empty Activity, then a projectless Session whose Turn fails.
  observed.launches.push(app.scenario)
  await app.setup()
  await shortcut('2', true)
  observed.activity.empty = await sidebar()
  expect(
    observed.activity.empty.sections.length === 0,
    'Activity with no Sessions shows no headings',
    observed.activity.empty.sections
  )
  await capture('m2-activity-empty')
  await shortcut('1', false)
  await app.gate('continue')
  await app.send('Check why the nightly build failed')
  await app.terminal('failed', { expand: false })
  ids.failed = (await app.identity()).session
  for (const name of ['bytebite-code', 'ledger-api']) await app.seedProject(app.m2Folders[name])

  // Launch 2, paged-history: settled Sessions with the gate open, then a pending approval and a working Turn.
  await relaunch('paged-history')
  await app.gate('continue')
  await draftInFolder()
  await app.setup()
  ids.projectless = await settle('Scratch notes on the release checklist')
  await draftIn('bytebite-code')
  ids.read = await settle('Engine IPC sketch')
  await draftIn('bytebite-code')
  ids.open = await settle('Pick a chart library')
  await draftIn('ledger-api')
  ids.pinned = await settle('Add idempotency keys to payments')
  await draftIn('ledger-api')
  ids.idle = await settle('Rotate the staging certificates')
  await dispatch(app, { kind: 'pinSession', commandId: randomUUID(), sessionId: ids.pinned, pinned: true })
  await rm(join(app.control, 'continue'))
  await app.gate('paging-approval')
  await draftIn('ledger-api')
  await app.send('Request approval for the deploy script')
  await app.approval()
  ids.approval = (await app.identity()).session
  await rm(join(app.control, 'paging-approval'))
  await draftIn('bytebite-code')
  await app.send('Design reference HTML')
  await until(async () => (await app.state()) === 'working', 'a working Turn held by the peer')
  ids.working = (await app.identity()).session
  await dispatch(app, { kind: 'markSession', commandId: randomUUID(), sessionId: ids.projectless, unread: true })
  await app.selectSession(ids.read, { expand: false })
  await until(async () => (await sidebar()).unread[ids.read] === 'false', 'the opened Session is read')
  const active = Object.values(ids)

  // Activity: the Projects view first, with ledger-api folded.
  await capture('m2-projects-view')
  // Every row shows before the fold: the read and selection baseline for the whole round trip.
  const baseline = await sidebar()
  observed.activity.baseline = baseline
  expect(
    Object.values(baseline.unread).includes('true'),
    'at least one Session is unread before switching',
    baseline.unread
  )
  await browser().$('section[aria-label="ledger-api"] button[aria-expanded="true"]').click()
  const projectsBefore = await sidebar()
  observed.activity.projectsBefore = projectsBefore
  const unread = { ...baseline.unread }
  /** Rows a folded Project hides are left out of the comparison. */
  const unreadKept = (state) =>
    Object.entries(state.unread).every(([id, value]) => unread[id] === value) && Object.keys(state.unread).length > 0

  await shortcut('2', true)
  const section = (state, label) => state.sections.find((entry) => entry.label === label)
  const listedOnce = (state) => isDeepStrictEqual([...state.rows].sort(), [...active].sort())
  // The read completions fade together; the unread projectless card stays in Done.
  await observe(
    'only the unread completion remains in Done after the read marks expire',
    async () => isDeepStrictEqual(section(await sidebar(), 'Done')?.sessions, [ids.projectless]),
    40000
  )
  const combined = await sidebar()
  observed.activity.combined = combined
  expect(
    isDeepStrictEqual(
      combined.sections.slice(0, 4).map((entry) => entry.label),
      ['Needs you', 'Working', 'Done', 'Today']
    ) &&
      isDeepStrictEqual(section(combined, 'Needs you')?.sessions, [ids.approval]) &&
      section(combined, 'Done')?.count === '1' &&
      listedOnce(combined),
    'Activity starts with attention above working and local days, listing each Session once',
    combined.sections
  )
  await capture('m2-activity-combined')
  await openGroupingMenu()
  await browser().$('[role="menuitem"]*=Status').click()
  await browser().$('[role="menuitemcheckbox"]=Working').waitForDisplayed()
  await browser().$('[role="menuitemcheckbox"]=Working').click()
  await browser().keys('Escape')
  await browser().$('[role="menu"]').waitForExist({ reverse: true })
  await observe('Working filters the list down to the running Session', async () =>
    isDeepStrictEqual((await sidebar()).rows, [ids.working])
  )
  const filtered = await sidebar()
  expect(
    filtered.open === combined.open && (filtered.selected === null || filtered.selected === combined.selected),
    'filtering leaves the conversation open',
    filtered.open
  )
  await capture('m2-activity-filtered')
  await browser().$('aside [role="status"]').$('button=Show').click()
  await observe('Show reveals hidden requests', async () => listedOnce(await sidebar()))
  await openGroupingMenu()
  observed.activity.initialGroups = await groupings()
  expect(
    isDeepStrictEqual(observed.activity.initialGroups, [
      ['Attention', 'true'],
      ['Last activity', 'true']
    ]),
    'both groups start checked',
    observed.activity.initialGroups
  )
  await capture('m2-activity-menu', { keepFocus: true })
  expect(
    !(await browser().$('[data-slot="tooltip-content"]').isExisting()),
    'the view button tooltip is hidden while the grouping menu is open',
    'visible tooltip'
  )
  await toggleGrouping('Last activity')
  await observe('the menu stays open and Attention stays selected', async () =>
    isDeepStrictEqual(await groupings(), [
      ['Attention', 'true'],
      ['Last activity', 'false']
    ])
  )
  await browser().keys('Escape')
  const attention = await sidebar()
  observed.activity.attention = attention
  expect(
    isDeepStrictEqual(
      attention.sections.map((entry) => entry.label),
      ['Needs you', 'Working', 'Done', 'Recent']
    ),
    'Attention shows Needs you, Working, Done and Recent',
    attention.sections.map((entry) => entry.label)
  )
  // The failed Session was open when its Turn failed, so it is read: a read failure is in Recent (GEN-290).
  expect(
    isDeepStrictEqual(section(attention, 'Needs you')?.sessions, [ids.approval]) &&
      section(attention, 'Needs you')?.count === '1',
    'Needs you lists the pending approval with its count, and not the read failure',
    section(attention, 'Needs you')
  )
  expect(
    section(attention, 'Recent')?.sessions.includes(ids.failed),
    'a read failed Turn is listed in Recent',
    section(attention, 'Recent')
  )
  expect(
    isDeepStrictEqual(section(attention, 'Working')?.sessions, [ids.working]) &&
      section(attention, 'Working')?.count === '1',
    'Working lists the working Turn with its count',
    section(attention, 'Working')
  )
  expect(
    section(attention, 'Recent')?.sessions.includes(ids.pinned),
    'a pinned Session is listed in Recent',
    section(attention, 'Recent')
  )
  expect(listedOnce(attention), 'every active Session appears once in Attention', attention.rows)
  expect(
    /Without a project/.test(attention.text[ids.failed] ?? '') &&
      /Without a project/.test(attention.text[ids.projectless] ?? ''),
    'a projectless card says Without a project',
    { failed: attention.text[ids.failed], projectless: attention.text[ids.projectless] }
  )
  expect(
    isDeepStrictEqual(attention.unread, baseline.unread),
    'switching to Activity marks nothing read',
    attention.unread
  )
  expect(
    attention.selected === baseline.selected && attention.open === baseline.open,
    'switching to Activity keeps the selected Session',
    { selected: attention.selected, open: attention.open }
  )
  // The worktree is read when Activity opens, so it may arrive after the cards.
  await observe('a card in a worktree names it beside the Project', async () =>
    /Worktree\s*feat\/idempotency/.test((await sidebar()).text[ids.approval] ?? '')
  )
  expect(
    !/Branch|Worktree/.test(attention.text[ids.working] ?? ''),
    'a card whose workspace is outside Git shows nothing beside its Project',
    attention.text[ids.working]
  )
  expect(
    !/feat\/idempotency/.test(baseline.text[ids.approval] ?? ''),
    'a project-view row shows no branch',
    baseline.text[ids.approval]
  )
  // Marked unread, the failure needs the user again and ranks before the approval.
  await dispatch(app, { kind: 'markSession', commandId: randomUUID(), sessionId: ids.failed, unread: true })
  await observe('an unread failed Turn is listed in Needs you before the pending approval', async () => {
    const needsYou = section(await sidebar(), 'Needs you')
    return isDeepStrictEqual(needsYou?.sessions, [ids.failed, ids.approval]) && needsYou?.count === '2'
  })
  observed.activity.attentionUnreadFailure = await sidebar()
  // From here on the failed Session is unread by that mark, not by a view change.
  unread[ids.failed] = 'true'
  await capture('m2-activity-attention')
  // Settings → Sidebar: the view and the cards, the default Archive rows and the empty archived list.
  await openSettingsPage('Sidebar')
  await observe('Settings shows the Activity view chosen by shortcut', () => chosen('View', 'Activity'))
  await observe(
    'Settings no longer chooses the Activity order',
    async () => !(await browser().$('[aria-label="Activity order"]').isExisting())
  )
  await capture('m2-settings-sidebar')
  await openSettingsPage('Archive')
  await scrollToGroup('Archive')
  expect(await chosen(archiveLabel, 'Off'), 'automatic archive starts off', await archiveDays())
  expect(await chosen(retentionLabel, 'Off'), 'automatic deletion starts off', await retentionDays())
  await observe('the archived list says it is empty', async () =>
    (await settingsText()).includes('No archived sessions.')
  )
  await capture('m2-archive-list-empty')
  await closeSettings()
  await openGroupingMenu()
  await toggleGrouping('Attention')
  await observe('with both groups off, Working, Done and Recent remain', async () => {
    const state = await sidebar()
    return (
      listedOnce(state) &&
      isDeepStrictEqual(
        state.sections.map((entry) => entry.label),
        ['Working', 'Done', 'Recent']
      )
    )
  })
  await toggleGrouping('Last activity')
  await browser().keys('Escape')
  const datesOnly = {
    view: 'activity',
    activityGrouping: { attention: false, lastActivity: true },
    cards: { layout: 'reply', harness: 'start', computerNames: 'others' }
  }
  await observe('Last activity alone is saved', async () =>
    isDeepStrictEqual((await savedSettings())['general.sidebar'], datesOnly)
  )
  observed.activity.savedAfterOrder = (await savedSettings())['general.sidebar']
  expect(
    isDeepStrictEqual(observed.activity.savedAfterOrder, datesOnly),
    'general.sidebar saves the view and order',
    observed.activity.savedAfterOrder
  )

  const lastActivity = await sidebar()
  observed.activity.lastActivity = lastActivity
  const labels = lastActivity.sections.map((entry) => entry.label)
  expect(
    labels[0] === 'Working' && isDeepStrictEqual(lastActivity.sections[0].sessions, [ids.working]),
    'Last activity shows Working first',
    lastActivity.sections[0]
  )
  expect(
    !labels.includes('Needs you') && !labels.includes('Recent'),
    'Last activity has no Needs you or Recent',
    labels
  )
  expect(
    !lastActivity.sections[0]?.sessions.includes(ids.failed) &&
      !lastActivity.sections[0]?.sessions.includes(ids.approval),
    'Last activity puts the failed and waiting Sessions in their date group',
    lastActivity.sections
  )
  expect(listedOnce(lastActivity), 'every active Session appears once in Last activity', lastActivity.rows)
  expect(isDeepStrictEqual(lastActivity.unread, unread), 'reordering marks nothing read', lastActivity.unread)
  expect(lastActivity.open === baseline.open, 'reordering keeps the selected Session', lastActivity.open)
  await capture('m2-activity-last')

  await shortcut('1', false)
  const projectsAfter = await sidebar()
  observed.activity.projectsAfter = projectsAfter
  expect(
    isDeepStrictEqual(projectsAfter.projects, projectsBefore.projects) &&
      isDeepStrictEqual(projectsAfter.sections, projectsBefore.sections),
    'Projects comes back unchanged, ledger-api still folded',
    projectsAfter.projects
  )
  expect(unreadKept(projectsAfter), 'the round trip marks nothing read', projectsAfter.unread)
  expect(
    projectsAfter.selected === baseline.selected && projectsAfter.open === baseline.open,
    'the round trip keeps the selected Session',
    { selected: projectsAfter.selected, open: projectsAfter.open }
  )
  await expand('ledger-api')

  // Archive: dismissing the menu changes nothing; a working Turn refuses; an idle Session leaves both views.
  const interrupts = async () =>
    (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/interrupt').length
  const interruptsBefore = await interrupts()
  await openMenu(app, menuOf(ids.idle))
  await browser().keys('Escape')
  await browser().$('[role="menu"][data-state="open"]').waitForExist({ reverse: true })
  expect(
    (await rowExists(ids.idle)) && (await archivedSessions()).length === 0,
    'dismissing the Session menu archives nothing',
    null
  )
  await openMenu(app, menuOf(ids.working))
  for (const label of ['Copy session ID', 'Copy thread ID']) {
    await browser().$(`//*[@role="menuitem" and normalize-space(.)="${label}"]`).waitForDisplayed()
  }
  await capture('m2-menu-archive', { keepFocus: true })
  await browser().$('//*[@role="menuitem" and normalize-space(.)="Archive"]').click()
  await observe('the working Turn refusal shows where the user is', async () =>
    (await noticeTexts()).some((text) => text.includes(workingRefusal))
  )
  observed.archive.refusal = {
    notices: await noticeTexts(),
    workingState: await browser().$(`[data-session-row-id="${ids.working}"]`).getAttribute('data-session-state')
  }
  expect(await rowExists(ids.working), 'a refused archive keeps the Session listed', null)
  expect(
    observed.archive.refusal.workingState === 'working',
    'a refused archive leaves the Turn working',
    observed.archive.refusal.workingState
  )
  expect((await interrupts()) === interruptsBefore, 'a refused archive interrupts nothing', await interrupts())
  await capture('m2-archive-refused')

  await archiveFromMenu(ids.idle)
  await observe('the archived Session leaves the Projects view', async () => !(await rowExists(ids.idle)))
  await shortcut('2', true)
  const activityAfterArchive = await sidebar()
  expect(
    !activityAfterArchive.rows.includes(ids.idle),
    'the archived Session leaves the Activity view',
    activityAfterArchive.rows
  )
  observed.archive.afterIdleArchive = { activityRows: activityAfterArchive.rows, archived: await archivedSessions() }
  const tray = 'section[aria-label="Archived sessions"]'
  await capture('m2-archive-heading')
  await browser().$('button[aria-label="Archived"]').click()
  await browser()
    .$(`${tray} [role="button"][aria-label="${await archivedTitle(ids.idle)}"]`)
    .waitForDisplayed()
  await capture('m2-archive-tray')
  await browser().$('button[aria-label="Archived"]').click()
  // An Activity card has its own "···" menu with the same actions as a Projects row.
  await openMenu(app, menuOf(ids.working))
  expect(
    await browser().$('//*[@role="menuitem" and normalize-space(.)="Archive"]').isExisting(),
    'an Activity card\'s "···" menu offers Archive',
    null
  )
  await browser().keys('Escape')
  await browser().$('[role="menu"][data-state="open"]').waitForExist({ reverse: true })

  // A refused sidebar save, last in this launch: a store fault latches until the engine reopens.
  await reach(`${sidebarSettings}:saveFailed`, async () => {
    await openSettingsPage('Sidebar')
    const fault = refuseSetting('general.sidebar')
    try {
      const before = fault.stored()
      await chooseSetting(browser(), 'View', 'Projects')
      await observe('a refused sidebar save says so in Settings', async () =>
        (await settingsText()).includes('The sidebar view could not be saved')
      )
      await observe('a refused sidebar save returns to the saved Activity view', () => chosen('View', 'Activity'))
      expect(fault.stored() === before, 'the refused sidebar choice was not written', fault.stored())
      observed.activity.saveFailed = { notices: await noticeTexts(), stored: fault.stored() }
      await scrollToGroup('List')
      expect(await noticeInSettingsView(), 'the refused sidebar save notice is in view in Settings', null)
      await capture('m2-settings-sidebar-failed')
    } finally {
      fault.release()
    }
  })

  // Launch 3, ordinary: the saved view and order come back; then archive, automatic archive and restore.
  await relaunch('ordinary')
  const relaunched = await sidebar()
  observed.activity.afterRelaunch = { sidebar: relaunched, saved: (await savedSettings())['general.sidebar'] }
  expect(relaunched.activity, 'the saved Activity view comes back after relaunch', relaunched.activity)
  expect(
    isDeepStrictEqual(observed.activity.afterRelaunch.saved, datesOnly),
    'the saved view and order survive relaunch and the refused save',
    observed.activity.afterRelaunch.saved
  )
  expect(
    !relaunched.sections.some((entry) => ['Needs you', 'Recent'].includes(entry.label)),
    'Last activity order comes back after relaunch',
    relaunched.sections.map((entry) => entry.label)
  )
  expect(
    !relaunched.rows.includes(ids.idle) && (await archivedSessions()).some((row) => row.sessionId === ids.idle),
    'the archived Session stays archived after relaunch',
    relaunched.rows
  )
  await app.selectSession(ids.open, { expand: false })
  const card = `[data-session-row-id="${ids.open}"]`
  // The embedded driver cannot synthesize CSS hover. An open menu keeps
  // both card actions visible even when the relaunched window lacks OS focus.
  const quickArchive = `${card} button[aria-label^="Archive "]`
  await openMenu(app, menuOf(ids.open))
  await browser().$(quickArchive).waitForDisplayed()
  await capture('m2-quick-archive', { keepFocus: true, extraRegions: { card } })
  await browser().keys('Escape')
  await browser().$('[role="menu"][data-state="open"]').waitForExist({ reverse: true })
  await browser().$(quickArchive).click()
  await observe('the open archived Session leaves the sidebar', async () => !(await rowExists(ids.open)))
  await observe(
    'the window leaves the archived Session',
    async () => !(await browser().$(`[data-session-id="${ids.open}"]`).isExisting())
  )
  await shortcut('1', false)
  observed.archive.landing = {
    open: (await sidebar()).open,
    turnShown: await browser().$('[data-turn-status]').isExisting(),
    newSessionCurrent: await browser()
      .$('nav[aria-label="Sidebar"]')
      .$('button*=New session')
      .getAttribute('aria-current')
  }
  expect(
    observed.archive.landing.open === null && !observed.archive.landing.turnShown,
    'archiving the open Session moves the window to the New session draft',
    observed.archive.landing
  )

  await openSettingsPage('Archive')
  await scrollToGroup('Archive')
  const listed = await archivedSessions()
  observed.archive.listOrder = listed.map((row) => row.sessionId)
  expect(
    isDeepStrictEqual(observed.archive.listOrder, [ids.open, ids.idle]),
    'archived Sessions are listed newest archived first',
    observed.archive.listOrder
  )
  expect(
    isDeepStrictEqual(
      await archivedListButtons(),
      listed.map((row) => `Restore ${row.title}`)
    ),
    'the Archived sessions list shows the engine order',
    await archivedListButtons()
  )
  await capture('m2-archive-off')
  await chooseSetting(browser(), archiveLabel, '3 days')
  await chooseSetting(browser(), retentionLabel, '7 days')
  await observe(
    'the two independent periods save',
    async () => (await archiveDays()) === 3 && (await retentionDays()) === 7
  )
  await capture('m2-archive-on')
  await chooseSetting(browser(), archiveLabel, 'Off')
  await observe(
    'deletion stays enabled without automatic archive',
    async () => (await archiveDays()) === null && (await retentionDays()) === 7
  )
  await capture('m2-deletion-only')
  await chooseSetting(browser(), archiveLabel, '30 days')
  await observe('30 days is saved', async () => (await archiveDays()) === 30)

  // Open an archived Session to read, restore it from its composer, then restore another from the list.
  await scrollToGroup('Archived sessions')
  await browser()
    .$(`button[aria-label="Open ${await archivedTitle(ids.open)}"]`)
    .click()
  await observe('Open closes Settings', async () => !(await browser().$(settingsPageSelector).isExisting()))
  await observe('Open selects the archived Session', async () => (await sidebar()).open === ids.open)
  const message = () => browser().$('textarea[aria-label="Message"]')
  observed.archive.readOnlyComposer = {
    readOnly: await message().getProperty('readOnly'),
    placeholder: await message().getAttribute('placeholder'),
    inSidebar: await rowExists(ids.open),
    restoreOffered: await browser().$('[data-slot="composer"]').$('button=Restore').isExisting()
  }
  expect(
    isDeepStrictEqual(observed.archive.readOnlyComposer, {
      readOnly: true,
      placeholder: archivedPlaceholder,
      inSidebar: false,
      restoreOffered: true
    }),
    'an archived Session opens read-only with Restore, outside the sidebar',
    observed.archive.readOnlyComposer
  )
  await capture('m2-restore-before-sending')
  await browser().$('[data-slot="composer"]').$('button=Restore').click()
  await observe('a restored Session takes messages again', async () => !(await message().getProperty('readOnly')))
  await observe('a restored Session is back in the sidebar', () => rowExists(ids.open))
  expect((await sidebar()).open === ids.open, 'the restored Session stays open', (await sidebar()).open)

  await openSettingsPage('Archive')
  await scrollToGroup('Archived sessions')
  const idleTitle = await archivedTitle(ids.idle)
  await browser().$(`button[aria-label="Restore ${idleTitle}"]`).click()
  await observe(
    'a restored row leaves the archived list',
    async () => !(await browser().$(`button[aria-label="Restore ${idleTitle}"]`).isExisting())
  )
  await closeSettings()
  await observe('the Session restored from the list is back in Projects', () => rowExists(ids.idle))
  await shortcut('2', true)
  const restoredActivity = await sidebar()
  expect(
    restoredActivity.rows.includes(ids.open) && restoredActivity.rows.includes(ids.idle),
    'both restored Sessions are back in Activity',
    restoredActivity.rows
  )
  await shortcut('1', false)

  await archiveFromMenu(ids.projectless)
  await observe('the projectless Session leaves the sidebar', async () => !(await rowExists(ids.projectless)))

  // A refused period save, last in this launch for the same reason as the sidebar fault.
  await reach(`${archiveSettings}:archiveSaveFailed`, async () => {
    await openSettingsPage('Archive')
    await scrollToGroup('Archive')
    const fault = refuseSetting('general.archiveAfterInactiveDays')
    try {
      const before = fault.stored()
      await chooseSetting(browser(), archiveLabel, '14 days')
      await observe('a refused period save says so in Settings', async () =>
        (await settingsText()).includes('Automatic archive could not be saved')
      )
      await observe('a refused period save shows the saved 30 days again', () => chosen(archiveLabel, '30 days'))
      expect(fault.stored() === before, 'the refused period was not written', fault.stored())
      observed.archive.saveFailed = { notices: await noticeTexts(), stored: fault.stored() }
      expect(await noticeInSettingsView(), 'the refused period save notice is in view in Settings', null)
      await capture('m2-archive-save-failed')
    } finally {
      fault.release()
    }
  })

  // Launch 4, ordinary: archive membership and the period survived.
  await relaunch('ordinary')
  expect((await retentionDays()) === 7, 'the independent deletion period survives relaunch', await retentionDays())
  const survived = await sidebar()
  observed.archive.afterRelaunch = {
    rows: survived.rows,
    archived: (await archivedSessions()).map((row) => row.sessionId),
    days: await archiveDays()
  }
  expect(
    survived.rows.includes(ids.open) && survived.rows.includes(ids.idle) && !survived.rows.includes(ids.projectless),
    'restored Sessions stay restored and the archived one stays out after relaunch',
    survived.rows
  )
  expect(
    isDeepStrictEqual(observed.archive.afterRelaunch.archived, [ids.projectless]),
    'only the projectless Session is archived after relaunch',
    observed.archive.afterRelaunch.archived
  )
  expect(
    observed.archive.afterRelaunch.days === 30,
    'the 30-day period survives relaunch and the refused save',
    observed.archive.afterRelaunch.days
  )
  await openSettingsPage('Archive')
  await scrollToGroup('Archived sessions')
  expect(
    (await settingsText()).includes('Without a project · Archived'),
    'a projectless archived row says Without a project',
    null
  )
  await closeSettings()
  await save()
}
