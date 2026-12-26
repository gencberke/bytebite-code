// Design parity captures (docs/workflows/ui-parity.md, step 3). The connected app is driven
// into each supported state through the scripted Codex peer; the approved fixture is rendered
// alone in the same native webview at the same viewport; both are saved in light and dark and
// joined into side-by-side pairs for the owner. Captures are evidence, not acceptance.
import assert from 'node:assert/strict'
import { executableName } from '../../scripts/toolchain.mjs'
import { copyFile, mkdir, mkdtemp, realpath, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { randomUUID } from 'node:crypto'
import { showModelList, CodexApp, jsonLines, until, waitForHistoryContent } from './codex-app.mjs'
import { ClaudeApp } from './claude-app.mjs'
import { claudeAttachments, codexAttachments } from './attachments.mjs'
import { nativeAttachmentInput } from './attachment-input.mjs'
import { claudeTurnProgress, codexTurnProgress } from './turn-progress.mjs'
import { providerState } from './provider-state.mjs'
import { providerProfiles } from './provider-profiles.mjs'
import { prepareProviderChecks, providerChecks } from './provider-checks.mjs'
import {
  InstalledProviderChecksApp,
  installedProviderChecks,
  prepareInstalledProviderChecks
} from './provider-checks-installed.mjs'
import {
  prepareProviderUpdateOffline,
  prepareProviderUpdateOutdated,
  prepareProviderUpdateQuit,
  prepareProviderUpdates,
  providerUpdateOffline,
  providerUpdateOutdated,
  providerUpdateQuit,
  providerUpdates
} from './provider-updates.mjs'
import { appearanceSettings } from './appearance-settings.mjs'
import { applicationSettings } from './application-settings.mjs'
import { prepareScriptedTitles, scriptedTitles } from './session-titles.mjs'
import { editorLinks } from './editor-links.mjs'
import { localErrorLog } from './local-error-log.mjs'
import { restartContinuation } from './restart-continuation.mjs'
import { limitRecovery, prepareLimitRecovery } from './limit-recovery.mjs'
import { largeFileDiff, unavailableFileDiff } from './file-diff.mjs'
import { applyMeasuredAppearance } from './measurement-appearance.mjs'
import { macCounters } from './measurement-macos.mjs'
import { sideChat } from './side-chat.mjs'
import { visualReplies } from './visual-replies.mjs'
import { htmlPage } from './html-page.mjs'
import { filePreviews } from './file-previews.mjs'
import { linkedAudio } from './linked-audio.mjs'
import { chatScroll } from './chat-scroll.mjs'
import { pagingSmoke } from './paging-smoke.mjs'
import { multiSession } from './multi-session.mjs'
import { diffComments, workspaceChanges } from './workspace-changes.mjs'
import { workspaceFiles } from './workspace-files.mjs'
import { turnChanges } from './turn-changes.mjs'
import { backgroundTasksUi, pagedBackgroundTask } from './background-tasks-ui.mjs'
import { branchSwitching } from './branch-switching.mjs'
import { largeContent, retainedLargeOutput, outputRetention } from './large-content.mjs'
import { historyReadRetry } from './history-read-retry.mjs'
import { concurrentSessionControls, prepareConcurrentSessionControls } from './concurrent-session-controls.mjs'
import {
  historyDiffRevisions,
  historyResync,
  historyTraversal,
  historySelection,
  historyArchiveGap,
  historyNestedResync,
  historyFilePages,
  historyMigration,
  historyColdCorruption,
  historyMultiRestart,
  prepareMigration,
  prepareColdCorruption,
  prepareLargeHistory
} from './paged-history.mjs'
import { withHistoryResources } from './history-resource-sampling.mjs'
import { historyPressure, historyPressureFixtures } from './history-pressure.mjs'
import {
  captureSteeringReceiptFixtures,
  nextModel,
  queueDuringStop,
  agentSender,
  queuedRecovery,
  queuedWork
} from './queued-work.mjs'
import {
  questionAnswers,
  questionExpiry,
  questionOpenLifecycle,
  questionRestart,
  questionStop
} from './question-requests.mjs'
import { externalToolActivity } from './tool-activity.mjs'
import { readFixturePair, renderFixturePair } from './fixture-pair.mjs'
import { composerDesign } from './composer-design.mjs'
import { windowCommands } from './window-commands.mjs'
import { assertComposerStates, m1ComposerStates, m1EditedTooltip } from './m1-parity.mjs'
import { assertM2States, m2Comparison, m2ParityStates, prepareM2Parity } from './m2-parity.mjs'
import {
  DelegationApp,
  delegationArchiveComparison,
  delegationArchiveStates,
  delegationComparison,
  delegationLimit,
  DelegationPushApp,
  delegationPushComparison,
  delegationPushStates,
  delegationStates
} from './delegated-tasks.mjs'
import { OpenCodeApp, openCodeComparison, openCodeStates, openCodeSteer } from './opencode-app.mjs'
import { CompactionApp, compactionComparison, compactionStates } from './idle-compaction.mjs'
import { keepAwakeStates, resourceStates, StatusBarApp, statusBarComparison } from './keep-awake-and-resources.mjs'
import {
  usageComparison,
  usageLimits,
  usageProviders,
  UsageProvidersApp,
  usageProvidersComparison
} from './usage-limits.mjs'
import { prepareExtensions, extensions } from './extensions.mjs'
import { prepareImport, externalSessions } from './external-sessions.mjs'
import { seedUsageHome, usagePage } from './usage-page.mjs'
import { draftCoveredMotion } from './draft-covered-motion.mjs'
import { coveredReplacement, replacementComparison } from './covered-replacement.mjs'
import { firstRun } from './first-run.mjs'

const VIEWPORT = { width: 1280, height: 850 }
const settingsNarrow = { width: 800, height: 700 }
const themes = ['light', 'dark']

// Native portions of PH1–PH9. Real-store decode/rollback measurements remain
// engine checks; these cases exercise the assembled renderer and controls.
const pagedHistoryCases = {
  PH1: ['history-traversal'],
  PH2: ['paging-smoke', 'history-traversal', 'history-nested-resync'],
  PH3: ['large-content', 'large-output'],
  PH4: ['history-diff-revisions', 'history-file-pages', 'history-pressure', 'history-read-retry'],
  PH5: ['history-selection', 'history-resync', 'history-nested-resync', 'history-archive-gap'],
  PH6: ['history-resync', 'chat-scroll'],
  PH7: ['history-multi-restart'],
  PH8: ['history-migration', 'history-corruption'],
  PH9: ['history-traversal', 'history-pressure']
}

export async function runPagedHistoryAcceptance({ service, binary, run, only }) {
  const all = [...new Set(Object.values(pagedHistoryCases).flat())]
  const selection = only ? (pagedHistoryCases[only] ?? (all.includes(only) ? [only] : undefined)) : all
  if (!selection) throw new Error(`Unknown paged-history case: ${only}`)
  await runCases(selection, { service, binary, run })
}

// Behavior cases that share the parity scenarios' setup: provider state, the
// Changes panel, the message queue and provider questions.
const controlCases = [
  'providers',
  'workspace-changes',
  'next-model',
  'queue',
  'queue-recovery',
  'queue-during-stop',
  'agent-sender',
  'concurrent-session-controls',
  'questions',
  'codex-progress',
  'claude-progress',
  'question-stop',
  'question-restart',
  'question-expiry',
  'external-tools'
]
export async function runControlsAcceptance({ service, binary, run }) {
  await runCases(controlCases, { service, binary, run })
}

const closeoutCases = [
  'first-run',
  'application-settings',
  'titles',
  'editor-links',
  'restart-continuation',
  'local-error-log',
  'provider-profiles',
  'provider-checks',
  'attachments',
  'attachments-native-pick',
  'question-lifecycle',
  'mcp-approval',
  'mcp-decline',
  'provider-updates',
  'version-broken'
]

export async function runCloseoutAcceptance({ service, binary, run }) {
  await runCases(closeoutCases, { service, binary, run })
}

async function runCases(selection, { service, binary, run }) {
  const cases = []
  await mkdir(run, { recursive: true })
  try {
    for (const id of selection) {
      try {
        await runUiParityCapture({ service, binary, run: join(run, id), only: id })
        cases.push({ id, status: 'passed', results: `${id}/results.json` })
      } catch (error) {
        // Keep going: one failing case must not hide the state of the others.
        const status = error.code === 'NATIVE_INPUT_UNVERIFIED' ? 'unverified' : 'failed'
        cases.push({ id, status, results: `${id}/results.json`, error: error.message })
      }
    }
  } finally {
    const status =
      cases.length !== selection.length || cases.some((c) => c.status === 'failed')
        ? 'failed'
        : cases.some((c) => c.status === 'unverified')
          ? 'unverified'
          : 'passed'
    await writeFile(join(run, 'results.json'), JSON.stringify({ status, selection, cases }, null, 2))
  }
  const failed = cases.filter((c) => c.status === 'failed')
  if (failed.length) throw new Error(`Failed cases: ${failed.map((c) => `${c.id}: ${c.error}`).join('; ')}`)
  const unverified = cases.filter((c) => c.status === 'unverified')
  if (unverified.length)
    throw Object.assign(new Error(unverified.map((c) => `${c.id}: ${c.error}`).join('; ')), {
      code: 'NATIVE_INPUT_UNVERIFIED'
    })
}

/** Regions the pairs crop from an app capture, measured at capture time in CSS pixels. */
const regions = {
  dashboard: '[data-slot="dashboard"]',
  loadingReply: '[data-slot="loading-reply"]',
  sidebar: 'aside[aria-label="Sessions"]',
  window: 'html',
  usageSubagents: '[data-slot="usage-page"] section[aria-label="Totals"] > p',
  usageSummary: '[data-slot="usage-page"] section:has([data-slot="usage-total"]) > div:first-child',
  settingsPage: '[data-slot="settings-page"]',
  center: '[data-slot="app-panel"]',
  timeline: '[data-slot="session-view"] > div:first-child',
  childChatRow: '[data-slot="child-work-row"]',
  childDetail: '[data-slot="child-work-panel"]',
  childDetailHeader: '[data-slot="child-work-panel"] > div:has(dl)',
  composer: '[data-slot="composer"]',
  launchCanvas: '[data-slot="new-session"]',
  providerNotice: '[data-slot="provider-version-notice"][data-compatibility="unsupported"]',
  providerRow: '[data-provider-instance="default"]',
  profileDialog: '[role="dialog"]',
  missingProviderRow: '[data-provider-status="missing"]',
  profileCheckRow: '[data-provider-status="signed-out"]',
  titleSettings: 'section[aria-label="Session titles"]',
  logDialog: '[data-slot="dialog-content"]',
  editorNotice: '[data-slot="editor-attempt"]',
  providerUpdateAll: '[data-slot="provider-update-all"]',
  claudeUpdateRow: '[data-provider-instance="claude"], [data-provider-instance="claude-default"]',
  providerUpdatePopup: '[role="dialog"][aria-label="Provider updates"]',
  checksSwitch: 'section[aria-label="Provider updates"]',
  attachmentOverlay: '[data-slot="attachment-drop-overlay"]',
  sessionDetails: '[role="dialog"][aria-label="Session details"]',
  attachmentPreview: '[role="dialog"]',
  sentThumbnail: '[data-slot="saved-attachments"] button[aria-label="Inspect reference.png"]',
  replyThumbnail: '[data-slot="chat-image"]',
  attachmentQueue: '[data-slot="queued-messages"]',
  request: '[aria-label="Approval request"]',
  question: '[aria-label="Question from the agent"]',
  toolRun: '[data-slot="tool-run"]',
  agentMessage: '[data-slot="user-message"]:has([data-slot="message-sender"])',
  liveTasks: '[data-slot="live-task-list"]',
  // The latest Turn's context, in the Session details' Model section (GEN-290).
  contextSection: '[data-slot="popover-content"][aria-label="Session details"] section[aria-label="Model"]',
  progressBar: '[data-slot="turn-line"]',
  settledTasks: '[data-slot="task-list"]',
  dock: '[data-slot="session-view"] > div:last-child',
  status: '[data-slot="status-bar"]',
  titlebar: '[data-slot="frame-bar"]',
  outcomeNotice: '[data-slot="toned-notice"][role="alert"]',
  restartOffer: '[data-slot="history-recovery"] [data-slot="toned-notice"]',
  restartFixture: '[data-fixture-root] [data-slot="toned-notice"]',
  editedLineOpen: '[data-slot="turn-changes-line"][data-state$="open"]',
  editedTooltip: '[data-slot="tooltip-content"]',
  // Settings → Sessions → Conversation, which holds "Compact idle sessions" (GEN-73).
  sessionsGroup: '[data-slot="settings-content"] section[aria-label="Conversation"]',
  // The status bar's open resource popover and Keep awake menu (GEN-44).
  statusPopover: '[data-slot="popover-content"][data-state="open"]',
  statusMenu: '[role="menu"][data-state="open"]'
}

/**
 * Finishes finite animations until none is left. A theme change starts color transitions, and ending
 * a parent's gives its children a new inherited color, which starts theirs a frame later.
 */
async function settle(browser) {
  await browser.executeAsync((done) => {
    const finite = () =>
      document.getAnimations().filter((animation) => animation.effect?.getTiming().iterations !== Infinity)
    const frame = (next) => {
      let called = false
      const once = () => {
        if (called) return
        called = true
        next()
      }
      setTimeout(once, 150)
      requestAnimationFrame(() => requestAnimationFrame(once))
    }
    const round = (left) => {
      document.body.getBoundingClientRect()
      const running = finite()
      for (const animation of running) {
        try {
          animation.finish()
        } catch {
          /* Detached animation. */
        }
      }
      if (document.hidden) return done()
      frame(() => (running.length && left ? round(left - 1) : done()))
    }
    round(20)
  })
}

async function measure(browser, selectors) {
  return browser.execute((selectors) => {
    const rects = {}
    for (const [name, selector] of Object.entries(selectors)) {
      const element = document.querySelector(selector)
      if (!element) continue
      const rect = element.getBoundingClientRect()
      rects[name] = { x: rect.x, y: rect.y, width: rect.width, height: rect.height }
    }
    return rects
  }, selectors)
}

async function dispatch(app, command) {
  const [receipt] = await app.browser.execute(
    async (value) => [await window.__TAURI_INTERNALS__.invoke('dispatch', { command: value })],
    command
  )
  return receipt
}

/**
 * Saves the current window in both themes with reduced motion, plus the region rects. Focus
 * left by the driver's clicks is cleared first unless the state is an open menu.
 */
async function shot(app, name, { keepFocus = false, extraRegions, pendingHistory = false } = {}) {
  const { browser } = app
  if (!pendingHistory) await waitForHistoryContent(browser)
  if (!keepFocus) await browser.execute(() => document.activeElement?.blur?.())
  for (const theme of themes) {
    await browser.execute((theme) => {
      document.documentElement.classList.toggle('dark', theme === 'dark')
      document.documentElement.dataset.motion = 'reduced'
    }, theme)
    await settle(browser)
    await browser.saveScreenshot(join(app.output, `${name}-${theme}.png`))
  }
  await browser.execute(() => document.documentElement.classList.remove('dark'))
  const rects = await measure(browser, { ...regions, ...extraRegions })
  app.result.captures.push({ name, rects })
  await writeFile(join(app.output, 'captures.json'), JSON.stringify(app.result.captures, null, 2))
}

/** Opens a hover-revealed menu the way a keyboard user does when the click only focuses it. */
async function openMenu(app, selector) {
  await app.browser.$(selector).click()
  if (!(await app.browser.$('[role="menu"][data-state="open"]').isExisting())) await app.browser.keys('ArrowDown')
  await app.browser.$('[role="menu"][data-state="open"]').waitForDisplayed()
}

/** Opens settled Turns the way a reader does; their tool runs stay folded, as in the design. */
async function openTurns(app) {
  for (const bar of await app.browser.$$('[data-slot="turn-line"][aria-expanded="false"]')) await bar.click()
}

const message = (app) => app.browser.$('textarea[aria-label="Message"]')

/** The window size includes its title bar; grow it until the page itself has the size. */
async function viewport(browser, width, height) {
  await browser.setWindowSize(width, height)
  const inner = await browser.execute(() => ({ width: innerWidth, height: innerHeight }))
  if (inner.height !== height || inner.width !== width)
    await browser.setWindowSize(width * 2 - inner.width, height * 2 - inner.height)
}

async function ready(app) {
  await until(
    async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
    'composer ready',
    45000
  )
}

async function projectTarget(app, name) {
  await app.browser.$(`button[aria-label="New session in ${name}"]`).click()
  await until(
    async () =>
      !(await app.browser.$('[data-session-id]').isExisting()) &&
      (await app.browser.$('[data-slot="headline-project"]').getText()).includes(name),
    `draft in ${name}`
  )
  await ready(app)
}

async function start(app, text) {
  await app.send(text)
  return app.browser.$('[data-session-id]').getAttribute('data-session-id')
}

async function settledTurns(app, count) {
  await until(
    async () =>
      (await app.browser.$$('[data-turn-status]')).length === count &&
      ['completed', 'failed', 'interrupted'].includes(
        await (await app.browser.$$('[data-turn-status]')).at(-1).getAttribute('data-turn-status')
      ),
    `${count} settled Turns`
  )
}

async function folders(names) {
  const root = await realpath(await mkdtemp(join(tmpdir(), 'bytebite-code-parity-')))
  const paths = {}
  for (const name of names) {
    paths[name] = join(root, name)
    await mkdir(join(paths[name], '.codex'), { recursive: true })
    await writeFile(join(paths[name], 'fixture.txt'), 'BYTEBITE_CODE fixture 42\n')
  }
  return paths
}

// The cases whose captures the fixture/app pairs join: one run, without the behavior cases.
const pairCases = [
  'main',
  'approval',
  'interrupt',
  'failure',
  'version',
  'setup',
  'mcp-approval',
  'external-tools',
  'fixtures'
]
const attachmentInputCases = new Map([
  ['attachments-native-input', 'all'],
  ['attachments-native-pick', 'pick'],
  ['attachments-native-paste', 'paste'],
  ['attachments-native-drop', 'drop']
])

export async function runUiParityCapture({ service, binary, run, only }) {
  await mkdir(run, { recursive: true })
  const attachmentInput = attachmentInputCases.get(only)
  if (
    attachmentInput &&
    (process.env.BYTEBITE_CODE_MANUAL_PICKER !== '1' || process.env.BYTEBITE_CODE_ACCEPTANCE_BACKGROUND === '1')
  ) {
    const error = 'Physical attachment intake requires the foreground manual picker handoff.'
    await writeFile(join(run, 'results.json'), JSON.stringify([{ id: only, status: 'unverified', error }], null, 2))
    throw Object.assign(new Error(error), { code: 'NATIVE_INPUT_UNVERIFIED', cases: 'ui-parity/results.json' })
  }
  const results = []
  const selected =
    only === 'pairs'
      ? pairCases
      : only === 'attachments'
        ? ['attachments-codex', 'attachments-claude']
        : only === 'm1-parity'
          ? ['m1-parity-edited', 'm1-parity']
          : only === 'provider-update-actions'
            ? ['provider-update-offline', 'provider-updates']
            : only === 'provider-updates'
              ? ['provider-update-offline', 'provider-updates', 'provider-update-outdated', 'provider-update-quit']
              : only
                ? [only]
                : undefined
  const scenario = async (id, script, body, prepare, App = CodexApp) => {
    if (selected && !selected.includes(id)) return
    const app = new App(service, binary, run, id, script)
    if (id === 'history-read-retry' || id === 'history-nested-resync') {
      app.environment = { ...app.environment, BYTEBITE_CODE_TEST_READ_LOCK: '1' }
    }
    app.result.captures = []
    let cleanFixture
    try {
      cleanFixture = await prepare?.(app)
      await app.run(async () => {
        await viewport(app.browser, VIEWPORT.width, VIEWPORT.height)
        app.result.viewport = await app.browser.execute(() => ({ width: innerWidth, height: innerHeight }))
        if (process.env.BYTEBITE_CODE_MEASURE_TRANSLUCENCY)
          app.result.appearanceCondition = await applyMeasuredAppearance(app)
        if (process.env.BYTEBITE_CODE_MEASURE_SURFACE_RESOURCES === '1') {
          await withHistoryResources(app, body, await macCounters(app.control), { firstWindow: true })
        } else {
          await body(app)
        }
      })
    } catch (error) {
      // A state that cannot be reached is evidence too; the remaining scenarios still run.
      failures.push(`${id}: ${error.message}`)
    } finally {
      if (typeof cleanFixture === 'function') await cleanFixture()
      results.push(app.result)
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  const failures = []

  await scenario('providers', 'ordinary', providerState, async (app) => {
    await mkdir(app.control, { recursive: true })
    await app.gate('hold-models')
  })
  if (only === 'appearance')
    await scenario('appearance', 'ordinary', async (app) => {
      try {
        await appearanceSettings(app)
      } finally {
        if (
          app.browser &&
          (await app.browser
            .$('[data-slot="settings-page"]')
            .isExisting()
            .catch(() => false))
        )
          await app.browser.$('button[aria-label="Close settings"]').click()
      }
    })
  await scenario('diff-large', 'diff-large', largeFileDiff)
  await scenario('diff-unavailable', 'diff-unavailable', unavailableFileDiff)
  if (only === 'side-chat') await scenario('side-chat', 'measure-reply', (app) => sideChat(app, shot))
  if (only === 'visual-replies')
    await scenario('visual-replies', 'measure-reply', (app) => visualReplies(app, shot, themes, settle))
  if (only === 'html-page') await scenario('html-page', 'measure-reply', (app) => htmlPage(app, shot))
  if (only === 'file-previews')
    await scenario('file-previews', 'measure-reply', (app) => filePreviews(app, shot, openMenu))
  if (only === 'linked-audio') await scenario('linked-audio', 'measure-reply', (app) => linkedAudio(app, shot))
  if (only === 'html-page-unavailable' && process.platform === 'win32')
    await scenario(
      'html-page-unavailable',
      'measure-reply',
      (app) => htmlPage(app, shot, false),
      (app) => {
        app.environment = {
          ...app.environment,
          WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--disable-features=ConnectionAllowlists'
        }
      }
    )
  await scenario('chat-scroll', 'ordinary', chatScroll)
  await scenario('paging-smoke', 'ordinary', pagingSmoke)
  await scenario('workspace-changes', 'ordinary', workspaceChanges)
  await scenario('large-content', 'large-content', largeContent)
  await scenario('large-output', 'large-output', retainedLargeOutput)
  if (only === 'output-retention') await scenario('output-retention', 'large-output', outputRetention)
  await scenario('history-read-retry', 'ordinary', historyReadRetry)
  await scenario('history-diff-revisions', 'paged-history', (app) => withHistoryResources(app, historyDiffRevisions))
  await scenario('history-resync', 'paged-history', (app) => withHistoryResources(app, historyResync))
  await scenario('history-selection', 'paged-history', historySelection)
  await scenario('multi-session', 'paged-history', multiSession)
  await scenario('history-archive-gap', 'paged-history', historyArchiveGap)
  await scenario('history-nested-resync', 'paged-history', (app) => withHistoryResources(app, historyNestedResync))
  await scenario('history-file-pages', 'paged-history', (app) => withHistoryResources(app, historyFilePages))
  await scenario('history-pressure', 'paged-history', async (app) => {
    await withHistoryResources(app, historyPressure)
    await historyPressureFixtures(app)
  })
  await scenario('history-migration', 'ordinary', historyMigration, prepareMigration)
  await scenario('history-corruption', 'ordinary', historyColdCorruption, prepareColdCorruption)
  await scenario('history-multi-restart', 'history-crash', historyMultiRestart, prepareLargeHistory)
  await scenario(
    'history-traversal',
    'ordinary',
    (app) => withHistoryResources(app, historyTraversal),
    prepareLargeHistory
  )
  await scenario('next-model', 'ordinary', nextModel, async (app) => {
    await mkdir(app.control, { recursive: true })
    await app.gate('extended-model-catalog')
  })
  if (only === 'opencode-steer') await scenario('opencode-steer', 'ordinary', openCodeSteer, undefined, OpenCodeApp)
  await scenario('queue', 'ordinary', queuedWork, async (app) => {
    await mkdir(app.control, { recursive: true })
    await app.gate('extended-model-catalog')
  })
  await scenario('queue-recovery', 'ordinary', queuedRecovery)
  await scenario('queue-during-stop', 'ordinary', queueDuringStop)
  await scenario(
    'concurrent-session-controls',
    'measure-stream',
    concurrentSessionControls,
    prepareConcurrentSessionControls
  )
  await scenario('questions', 'question-number', questionAnswers)
  await scenario('question-stop', 'question-number', questionStop)
  await scenario('question-restart', 'question-number', questionRestart)
  await scenario('question-expiry', 'question-preclose', questionExpiry)

  // Launch view, sidebar organization, a streaming and a settled Turn, follow-up while working.
  const main = async (app) => {
    await ready(app)
    assert.equal(await app.browser.$('button=Connection details').isExisting(), false)
    await shot(app, 'launch-folder')
    await app.gate('continue')
    await start(app, 'Scratch notes on the release checklist')
    await settledTurns(app, 1)
    await rm(join(app.control, 'continue'))
    await app.newSession()
    for (const name of ['bytebite-code', 'ledger-api']) await app.seedProject(join(app.workspace, '..', name))
    await app.chooseProject('bytebite-code')
    await ready(app)
    assert.equal(await app.browser.$('button=Connection details').isExisting(), false)
    await shot(app, 'launch-project')
    await app.browser.$('button[aria-label="Model and options, Codex"]').click()
    await showModelList(app.browser)
    await shot(app, 'launch-model-open')
    await app.browser.keys('Escape')

    // First Turn held by the peer: streaming text and running work.
    const design = await start(app, 'Design reference HTML')
    await app.partial()
    const sidebarRow = app.browser.$(`[data-session-row-id="${design}"]`)
    await until(async () => (await sidebarRow.getAttribute('data-session-state')) === 'working', 'live sidebar state')
    await shot(app, 'working')
    // UI-3/J04: drafting stays editable and Stop keeps the composer send slot.
    assert.equal(await message(app).getProperty('readOnly'), false, 'message box is editable while a Turn works')
    await message(app).setValue('Also check the dark theme.')
    assert.equal(await message(app).getValue(), 'Also check the dark theme.')
    const stop = app.browser.$('[data-slot="composer"]').$('button[aria-label="Stop the agent"]')
    assert.ok(await stop.isDisplayed(), 'Stop stays in the composer')
    assert.ok(await stop.isEnabled(), 'Stop remains actionable with a working draft')
    await shot(app, 'working-draft')
    await message(app).setValue('')
    app.result.assertions.push('UI-3/J04: draft typed while working; Stop stays in the composer')
    await app.gate('continue')
    await app.terminal('completed', { expand: false })
    await until(
      async () => (await sidebarRow.getAttribute('data-session-state')) === 'completed',
      'settled sidebar state'
    )
    await shot(app, 'settled-folded')
    await openTurns(app)
    await shot(app, 'settled-expanded')
    await app.expandWork()
    await shot(app, 'settled-runs-open')

    await projectTarget(app, 'bytebite-code')
    const engine = await start(app, 'Engine IPC sketch')
    await settledTurns(app, 1)
    await projectTarget(app, 'bytebite-code')
    const chart = await start(app, 'Pick a chart library')
    await settledTurns(app, 1)
    await projectTarget(app, 'ledger-api')
    const payments = await start(app, 'Add idempotency keys to payments')
    await settledTurns(app, 1)
    await dispatch(app, { kind: 'pinSession', commandId: randomUUID(), sessionId: chart, pinned: true })
    await dispatch(app, { kind: 'markSession', commandId: randomUUID(), sessionId: design, unread: true })
    await app.selectSession(payments)
    for (const bar of await app.browser.$$('[data-slot="turn-line"][aria-expanded="true"]')) await bar.click()
    await shot(app, 'sidebar-full')

    // UI-5: each Session keeps its own unsent draft.
    await message(app).setValue('Draft for the payments session')
    await app.selectSession(engine)
    assert.equal(await message(app).getValue(), '', 'another Session starts without that draft')
    await app.selectSession(payments)
    assert.equal(await message(app).getValue(), 'Draft for the payments session')
    await message(app).setValue('')
    app.result.assertions.push('UI-5: drafts stay with their Session across switches')

    // UI-2: a follow-up keeps the open timeline instead of selecting the Session again.
    await rm(join(app.control, 'continue'), { force: true })
    await app.selectSession(engine)
    await app.browser.execute(() => document.querySelector('[data-turn-id]')?.setAttribute('data-parity-kept', 'yes'))
    await message(app).setValue('Check the protocol tests too.')
    await app.browser.$('button[aria-label="Send"]').click()
    await until(async () => (await app.browser.$$('[data-turn-status]')).length === 2, 'follow-up Turn')
    assert.ok(await app.browser.$('[data-parity-kept="yes"]').isExisting(), 'earlier Turn was not remounted')
    assert.equal((await app.identity()).session, engine)
    app.result.assertions.push('UI-2: follow-up appended without reselecting or remounting the timeline')
    await shot(app, 'followup-working')
    await app.selectSession(payments)
    await shot(app, 'sidebar-with-working')
    await app.gate('continue')

    // The Project bar itself folds the group.
    await app.browser.$('section[aria-label="ledger-api"] button[aria-expanded="true"]').click()
    await shot(app, 'group-collapsed')
    await app.browser.$('section[aria-label="ledger-api"] button[aria-expanded="false"]').click()
    await openMenu(app, `[data-session-row-id="${engine}"] button[aria-label="Session actions: Engine IPC sketch"]`)
    await shot(app, 'row-menu', { keepFocus: true })
    await app.browser.keys('Escape')
    await openMenu(app, 'button[aria-label="Project actions: bytebite-code"]')
    await shot(app, 'project-menu', { keepFocus: true })
    await app.browser.keys('Escape')
    // D-55: the current Session tab's "···" holds the row's actions.
    await openMenu(app, '[data-slot="session-tab"][data-current="true"] button[aria-label^="Session actions: "]')
    await shot(app, 'tab-menu', { keepFocus: true })
    await app.browser.keys('Escape')

    await viewport(app.browser, 760, 700)
    await shot(app, 'narrow-settled')
    await viewport(app.browser, VIEWPORT.width, VIEWPORT.height)
  }
  await scenario('main', 'ordinary', main, async (app) => {
    const paths = await folders(['bytebite-code', 'ledger-api', 'scratch'])
    app.workspace = paths.scratch
  })

  // A live approval, then its receipt after the provider resolves it.
  await scenario('approval', 'approval-command', async (app) => {
    await app.setup()
    await start(app, 'Add a comment to src/a.ts.')
    await app.partial()
    await app.approval()
    // The card takes focus when it arrives; its ring is part of the approved state.
    await shot(app, 'approval-pending', { keepFocus: true })
    const visibleCommand = await app.browser.execute(() => {
      const detail = [...document.querySelectorAll('[data-slot="tool-run"] span')].find(
        (span) => span.textContent === 'scripts/read-fixture.sh'
      )
      return !!detail && detail.clientWidth > 0 && detail.scrollWidth <= detail.clientWidth
    })
    assert.ok(visibleCommand, 'the live run header displays the full short command detail')
    const card = app.browser.$('[data-slot="request-card"]')
    const details = card.$('button=Details')
    const summary = await card.getText()
    assert.match(summary, /Run this command\?/)
    assert.match(summary, /Network access: example\.invalid \(https\)/)
    assert.match(summary, /Allow for this turn/)
    assert.match(summary, /Decline/)
    await details.click()
    const expanded = await card.getText()
    assert.match(expanded, /Allow it again until this turn ends/)
    assert.doesNotMatch(expanded, /"networkApprovalContext"|"threadId"/)
    // The card keeps its focus ring in the fixture; the click left focus on Details.
    await app.browser.execute(() => document.querySelector('[data-slot="request-card"]')?.focus())
    await shot(app, 'approval-details-open', { keepFocus: true })
    await details.click()
    await app.choose('Run once')
    await until(async () => app.browser.$('[data-response-submitted="true"]').isExisting(), 'response submitted')
    await shot(app, 'approval-submitted', { keepFocus: true })
    await app.gate('resolution')
    await app.terminal('completed', { expand: false })
    await shot(app, 'approval-receipt-folded')
    await app.expandWork()
    await shot(app, 'approval-receipt-expanded')
    // UI-4: the receipt names what was approved.
    const receipt = await app.browser.$('[data-slot="request-receipt"]').getText()
    assert.match(receipt, /approved\.txt/)
    assert.match(receipt, /Run once/)
    app.result.assertions.push(`UI-4: receipt keeps its subject: ${receipt.replaceAll('\n', ' | ')}`)
  })

  // Stop while an approval waits: Stopping, the cancelled receipt, then Interrupted.
  await scenario('interrupt', 'approval-command', async (app) => {
    await app.setup()
    await start(app, 'Run the migration check.')
    await app.partial()
    await app.approval()
    await app.browser.$('button[aria-label="Stop the agent"]').click()
    await until(async () => (await app.state()) === 'stopping', 'Stopping')
    await shot(app, 'stopping')
    await app.gate('interrupt-terminal')
    await app.terminal('interrupted', { expand: false })
    await shot(app, 'interrupted-folded')
    await openTurns(app)
    await shot(app, 'interrupted-expanded')
  })

  // The provider exits: a failed Turn with work whose outcome is unconfirmed.
  await scenario('failure', 'failure', async (app) => {
    await app.setup()
    await start(app, "Map the ledger's settlement states")
    await app.partial()
    await app.approval()
    await app.gate('continue')
    await app.terminal('failed', { expand: false })
    assert.match(app.result.error, /Codex exited before the turn finished\./)
    await shot(app, 'failed-folded')
    await openTurns(app)
    await shot(app, 'failed-expanded')
    await app.expandWork()
    await shot(app, 'failed-runs-open')
    if (only === 'failure') {
      const excerpt = 'Error: permission denied while loading fixture 私'
      const { browser } = app
      const openFailureDetails = async () => {
        const notice = browser.$('[data-slot="toned-notice"][role="alert"]')
        await notice.$('button=Details').waitForDisplayed()
        assert.equal(await notice.$('pre').isExisting(), false)
        await notice.$('button=Details').click()
        assert.equal(await notice.$('pre').getText(), excerpt)
      }
      await openFailureDetails()
      await shot(app, 'provider-failure-details')
      app.result.assertions.push('Failed Turn shows the private provider excerpt behind Details.')
      const origin = await browser.getUrl()
      await browser.url(
        new URL(
          '/fixtures.html?file=components/session-timeline/plans-and-notices&state=providerProcessFailure&bare=1&motion=reduced',
          origin
        ).href
      )
      try {
        await browser.$('[data-fixture-state="ready"]').waitForExist()
        await openFailureDetails()
        await shot(app, 'provider-failure-details-fixture')
      } finally {
        await browser.url(origin)
        await browser.$('[data-engine-ready="true"]').waitForExist()
      }
    }
  })

  // Provider setup that cannot finish: no Codex on the machine, then Codex signed out.
  await scenario(
    'setup',
    'setup',
    async (app) => {
      const failedCheck = async (pattern, name) => {
        await until(async () => pattern.test(await app.browser.$('[role="alert"]').getText()), 'setup error', 45000)
        assert.equal(await app.browser.$('button=Connection details').isExisting(), false)
        await shot(app, name)
      }
      await failedCheck(/not available/, 'launch-missing')
      await copyFile(app.scriptedExecutable, app.executable)
      await app.retryProviderSetup()
      await failedCheck(/not signed in/, 'launch-signed-out')
    },
    async (app) => {
      app.discoveryRoot = join(app.control, 'discovery')
      app.executable = join(app.discoveryRoot, 'home', '.local', 'bin', executableName('codex'))
    }
  )

  // The approved fixtures in the same webview and viewport, then the pairs.
  const captureFixtures = async (app, selection = 'all') => {
    const { browser } = app
    const origin = await browser.getUrl()
    try {
      const fixture = async (file, state, frame = VIEWPORT, suffix = '') => {
        const name = `${file.replaceAll('/', '_')}-${state}${suffix}`
        await viewport(browser, frame.width, frame.height)
        await browser.url(
          new URL(`/fixtures.html?file=components/${file}&state=${state}&bare=1&motion=reduced`, origin).href
        )
        // Native navigation may return while the previous fixture's document is still loaded; a
        // capture step run there would be lost with it. Wait for the requested state's document.
        await until(
          () =>
            browser.execute(
              (state) =>
                new URLSearchParams(location.search).get('state') === state &&
                Boolean(document.querySelector('[data-fixture-state="ready"] [data-fixture-root]')),
              state
            ),
          `${name} fixture rendered`
        )
        if (file === 'session-list/session-archive' && state === 'quickArchive') {
          await openMenu(app, 'button[aria-label^="Session actions: "]')
        }
        if (selection === 'diff-comments' && state === 'lineComment') {
          await browser.$('input[aria-label="Line number"]').setValue('1')
          await browser.$('textarea[aria-label="Review comment"]').setValue('Why was this changed?')
        }
        if (selection === 'local-error-log' && state.startsWith('providerLogs')) {
          const button = browser.$('button=Open folder')
          await button.waitForExist()
          await button.scrollIntoView({ block: 'center' })
          if (state === 'providerLogsFailed') {
            await button.click()
            await browser.$('button=Try again').waitForDisplayed()
          }
        } else if (selection === 'local-error-log') {
          const expected = {
            connectedLogEmpty: 'No errors recorded.',
            connectedLogWarning: 'Some stored entries could not be read.',
            connectedLogFailed: 'The local error log file could not be read.'
          }[state]
          await until(
            async () => (await browser.$(regions.logDialog).getText()).includes(expected),
            'requested local log fixture rendered'
          )
        }
        if (selection === 'output') {
          const expected = {
            commandOutputSuccess: 'Build step 20 completed',
            commandOutputFailed: 'Build failed.',
            commandOutputDropNotice: 'Retained output follows.',
            commandOutputRefreshing: 'Loading content…',
            commandOutputRetainedRetry: 'Showing previously loaded content.',
            commandOutputRetainedReady: 'Previously loaded output line 20'
          }[state]
          // Native navigation may return while the previous fixture is still mounted.
          await until(
            () =>
              browser.execute(
                (text) => document.querySelector('[data-fixture-root]')?.textContent.includes(text),
                expected
              ),
            'requested command-output fixture rendered'
          )
        }
        if (file === 'session-timeline/file-change' && state === 'fileChangeOpenWithGap') {
          await until(
            () =>
              browser.execute(() => {
                const bodies = [...document.querySelectorAll('[data-slot="diff-lines"]')]
                return (
                  bodies.length === 2 &&
                  bodies.every((body) =>
                    body.querySelector('diffs-container')?.shadowRoot?.querySelector('[data-line]')
                  )
                )
              }),
            'file-change fixture diffs hydrated'
          )
        }
        if (state.endsWith('Open') || state === 'effortPanelOpen' || state === 'codexSessionEffortPanel')
          await browser
            .$('[data-state="open"]')
            .waitForExist({ timeout: 5000 })
            .catch(() => {})
        // A fixture taller than the window is captured whole: grow the window to its content.
        const content = await browser.execute(() => {
          const root = document.querySelector('[data-fixture-root] > *')
          return Math.ceil(Math.max(root?.scrollHeight ?? 0, root?.getBoundingClientRect().bottom ?? 0))
        })
        if (content > frame.height) await viewport(browser, frame.width, content)
        for (const theme of themes) {
          await browser.execute((theme) => document.documentElement.classList.toggle('dark', theme === 'dark'), theme)
          await settle(browser)
          await browser.saveScreenshot(join(app.output, `${name}-${theme}.png`))
        }
        const rects = await measure(browser, { root: '[data-fixture-root] > *', ...regions })
        if (rects.root) rects.root.height = Math.max(rects.root.height, content - rects.root.y)
        if (content > frame.height) await viewport(browser, frame.width, frame.height)
        app.result.captures.push({ name, rects })
        if (selection === 'attachments' && state === 'replyPreview') {
          await browser.$('[role="dialog"] img').click()
          await shot(app, name + '-zoomed')
        }
        if (selection === 'attachments' && state === 'fileImage') {
          await browser.$('[data-slot="file-viewer"] button[aria-label^="Open image:"]').click()
          await browser.$('[role="dialog"] img').waitForDisplayed()
          await shot(app, name + '-expanded')
        }
        if (selection === 'workspace' && state === 'currentChanges') {
          for (const [variant, selectors] of [
            ['staged', ['[data-change-layer="staged"]']],
            [
              'limits',
              [
                '[data-change-layer="unstaged"][data-change-path="same.txt"]',
                '[data-change-path="new.txt"]',
                '[data-change-path="binary.bin"]',
                '[data-change-path="large.txt"]'
              ]
            ]
          ]) {
            for (const selector of selectors) await browser.$(`${selector} button[aria-expanded]`).click()
            await until(
              () =>
                browser.execute(() =>
                  [...document.querySelectorAll('[data-slot="diff-lines"]')].every((body) =>
                    body.querySelector('diffs-container')?.shadowRoot?.querySelector('[data-line]')
                  )
                ),
              'workspace fixture diff hydration'
            )
            for (const theme of themes) {
              await browser.execute(
                (theme) => document.documentElement.classList.toggle('dark', theme === 'dark'),
                theme
              )
              await settle(browser)
              await browser.saveScreenshot(join(app.output, `${name}-${variant}-${theme}.png`))
            }
            app.result.captures.push({ name: `${name}-${variant}`, rects })
          }
        }
        await writeFile(join(app.output, 'captures.json'), JSON.stringify(app.result.captures, null, 2))
      }
      const states =
        selection === 'output'
          ? [
              'commandOutputSuccess',
              'commandOutputFailed',
              'commandOutputDropNotice',
              'commandOutputRefreshing',
              'commandOutputRetainedRetry',
              'commandOutputRetainedReady'
            ].map((state) => ['session-timeline/command-output', state])
          : selection === 'workspace'
            ? [
                'currentChanges',
                'currentClean',
                'currentNoGit',
                'currentLoading',
                'currentUnavailable',
                'currentError'
              ].map((state) => ['changes-panel/workspace-changes', state])
            : selection === 'provider-version' || selection === 'provider-version-pairs'
              ? [
                  ['settings/provider-management', 'unsupported'],
                  ['session-timeline/plans-and-notices', 'providerVersionWarning']
                ]
              : selection === 'history'
                ? historyFixtureStates
                : selection === 'diff'
                  ? [
                      ['session-timeline/file-change', 'fileChangesFolded'],
                      ['session-timeline/file-change', 'fileChangeOpenWithGap'],
                      ['session-timeline/file-change', 'fileChangeUnavailable'],
                      ['composer/work-control', 'paused'],
                      ['session-timeline/user-message', 'steerDelivery']
                    ]
                  : fixtureStates
      const comparison =
        (selection === 'covered-replacement' ? replacementComparison : undefined) ??
        (selection === 'agent-sender'
          ? {
              fixtures: [['session-timeline/user-message', 'agentMessage']],
              pairs: [
                {
                  id: 'sender',
                  design: ['session-timeline_user-message-agentMessage', 'agentMessage'],
                  app: ['agent-message', 'agentMessage'],
                  labels: ['Fixture', 'Test app']
                }
              ]
            }
          : undefined) ??
        (selection === 'dashboard'
          ? {
              fixtures: [
                ['dashboard/dashboard', 'overview'],
                ['dashboard/dashboard', 'conversation'],
                ['dashboard/dashboard', 'recap'],
                ['dashboard/dashboard', 'reading'],
                ['dashboard/dashboard', 'readingConversation'],
                ['dashboard/dashboard', 'narrow'],
                ['dashboard/dashboard', 'narrowReading']
              ],
              pairs: [
                ...[
                  ['overview', 'overview'],
                  ['conversation', 'conversation'],
                  ['recap', 'recap'],
                  ['project-activity', 'reading'],
                  ['reading', 'readingConversation'],
                  ['narrow-chat', 'narrow'],
                  ['narrow-reading', 'narrowReading']
                ].map(([id, state]) => ({
                  id: 'dashboard-' + id,
                  design: [shotName('dashboard/dashboard', state), 'dashboard'],
                  app: ['dashboard-' + id, 'dashboard']
                })),
                {
                  id: 'dashboard-settings',
                  design: [shotName('settings/settings-directions', 'groupedDashboard'), 'settingsPage'],
                  app: ['dashboard-settings', 'settingsPage']
                }
              ]
            }
          : undefined) ??
        (selection === 'usage-limits' ? usageComparison : undefined) ??
        (selection === 'usage-providers' ? usageProvidersComparison : undefined) ??
        (selection === 'composer-design' ? composerDesignComparison : undefined) ??
        (selection === 'window-commands' ? windowCommandsComparison : undefined) ??
        progressComparisons[selection] ??
        providerUpdateComparisons[selection] ??
        (selection === 'attachments' ? attachmentComparison : undefined) ??
        (selection === 'local-error-log' ? logComparison : undefined) ??
        (selection === 'provider-profiles' ? providerProfilesComparison : undefined) ??
        (selection === 'provider-checks' ? providerChecksComparison : undefined) ??
        (selection === 'question-lifecycle' ? questionComparison : undefined) ??
        (selection === 'm1-parity' ? m1Comparison : undefined) ??
        (selection === 'm2-parity' ? m2Comparison(app.result.captures) : undefined) ??
        (selection === 'delegation' ? delegationComparison : undefined) ??
        (selection === 'delegation-archive' ? delegationArchiveComparison : undefined) ??
        (selection === 'delegation-push' ? delegationPushComparison : undefined) ??
        (selection === 'opencode' ? openCodeComparison : undefined) ??
        (selection === 'compaction' ? compactionComparison : undefined) ??
        (selection === 'keep-awake' || selection === 'resources'
          ? statusBarComparison(app.result.captures, app.result)
          : undefined) ??
        (selection === 'restart-continuation' ? restartPairs : undefined)
      if (selection === 'settings') {
        // The fixture fills its viewport. Match the connected dialog, including when the host is narrow.
        for (const [id, file, state, suffix] of settingsStates) {
          const frame = app.result.captures.find((capture) => capture.name === id).rects.settingsPage
          await fixture(file, state, frame, suffix)
        }
      } else if (selection === 'dashboard') {
        const frame = app.result.captures.find((capture) => capture.name === 'dashboard-settings').rects.settingsPage
        await fixture('settings/settings-directions', 'groupedDashboard', frame)
        for (const [file, state] of comparison.fixtures) await fixture(file, state)
      } else if (selection === 'multi-session') {
        await fixture('session-tabs/session-tab-strip', 'openSessions')
        for (const state of ['temporaryProjects', 'activityPreview'])
          await fixture('session-list/session-preview', state)
        for (const state of ['splitPreview', 'twoDrafts', 'twoTools'])
          await fixture('session-tabs/session-panes', state)
        await fixture('composer/composer', 'sessionReference')
      } else if (selection === 'titles') {
        for (const [, state] of titleSettingsFixtures) await fixture(settingsFixture, state)
      } else if (selection === 'editor-links') {
        for (const [, state] of editorFixtures) await fixture('attachments/attachments', state)
      } else if (selection === 'diff-comments') {
        await fixture('changes-panel/workspace-changes', 'lineComment')
        await fixture('composer/composer', 'withReviewComment')
      } else if (selection === 'workspace-files') {
        await fixture('composer/composer', 'fileMentions')
        for (const state of ['tree', 'fileWrapped', 'fileMarkdownPreview', 'fileImage', 'fileLarge']) {
          await fixture('files-panel/files', state)
        }
        for (const state of ['openPage', 'newTabTools', 'overflow480', 'overflow320'])
          await fixture('side-panel/panel-tabs', state)
      } else {
        const selectedFixtures =
          comparison?.fixtures ??
          (selection === 'mcp'
            ? [mcpApprovalFixture]
            : selection === 'broken-version'
              ? brokenVersionFixtures
              : selection === 'external-tools'
                ? externalToolFixtures
                : states)
        for (const [file, state] of selectedFixtures) await fixture(file, state)
      }
      if (
        !comparison &&
        ![
          'all',
          'mcp',
          'settings',
          'titles',
          'editor-links',
          'provider-version-pairs',
          'broken-version',
          'external-tools'
        ].includes(selection)
      )
        return

      const captures = new Map()
      for (const result of results)
        for (const capture of result.captures ?? [])
          captures.set(capture.name, { ...capture, dir: join(run, result.id) })
      for (const capture of app.result.captures) captures.set(capture.name, { ...capture, dir: app.output })
      await mkdir(join(run, 'pairs'), { recursive: true })
      const selectedPairs =
        comparison?.pairs ??
        (selection === 'editor-links'
          ? editorPairs
          : selection === 'titles'
            ? titleSettingsPairs
            : selection === 'settings'
              ? settingsPairs
              : selection === 'mcp'
                ? [mcpApprovalPair]
                : selection === 'provider-version-pairs'
                  ? providerVersionPairs
                  : selection === 'broken-version'
                    ? brokenVersionPairs
                    : selection === 'external-tools'
                      ? externalToolPairs
                      : pairs)
      const pairErrors = []
      for (const pair of selectedPairs) {
        let byTheme
        try {
          byTheme = await readFixturePair(captures, pair, themes)
        } catch (error) {
          app.result.missingPairs ??= []
          app.result.missingPairs.push(pair.id)
          pairErrors.push(error.message)
          continue
        }
        for (const [theme, images] of byTheme) {
          // A pair may name its own labels, such as Target or Pending fixture beside Test app.
          const labels = pair.labels ?? [
            (comparison && !providerUpdateComparisons[selection]) ||
            ['provider-updates-off', 'provider-updates-unavailable', 'provider-updates-current'].includes(pair.id) ||
            pair.id === 'provider-updates-checks' ||
            pair.id === 'provider-updates-all' ||
            pair.id === 'provider-updates-available' ||
            // These post-install states await the owner's visual review.
            pair.id === 'provider-updates-outdated' ||
            pair.id === 'provider-updates-unverified' ||
            pair.id === 'composer-idle' ||
            selection === 'settings' ||
            selection === 'titles' ||
            selection === 'editor-links' ||
            pair === mcpApprovalPair ||
            providerVersionPairs.includes(pair) ||
            externalToolPairs.includes(pair)
              ? 'Pending fixture'
              : 'Approved design',
            'App'
          ]
          const png = await renderFixturePair(browser, images, labels, theme)
          await writeFile(join(run, 'pairs', `${pair.id}-${theme}.png`), png)
        }
      }
      if (pairErrors.length) throw new Error(`Missing ${selection} pairs: ${pairErrors.join('; ')}`)
    } finally {
      await browser.setWindowSize(VIEWPORT.width, VIEWPORT.height)
      await browser.url(origin)
      await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
    }
  }
  if (only?.startsWith('attachments')) {
    const capture = (app) => (name) => shot(app, name, { keepFocus: true })
    await scenario('attachments-codex', 'ordinary', async (app) => {
      await codexAttachments(app, capture(app))
      await captureFixtures(app, 'attachments')
    })
    await scenario('attachments-claude', 'resume', claudeAttachments, undefined, ClaudeApp)
  }
  if (attachmentInput) await scenario(only, 'ordinary', (app) => nativeAttachmentInput(app, attachmentInput))
  if (only?.startsWith('provider-update')) {
    const updateCapture = (app) => (name) => shot(app, name, { keepFocus: true })
    await scenario(
      'provider-update-offline',
      'ordinary',
      (app) => providerUpdateOffline(app, updateCapture(app)),
      prepareProviderUpdateOffline
    )
    await scenario(
      'provider-updates',
      'ordinary',
      async (app) => {
        await providerUpdates(app, updateCapture(app))
        await captureFixtures(app, 'provider-updates')
      },
      prepareProviderUpdates
    )
    await scenario(
      'provider-update-outdated',
      'ordinary',
      async (app) => {
        await providerUpdateOutdated(app, updateCapture(app))
        await captureFixtures(app, 'provider-update-outdated')
      },
      prepareProviderUpdateOutdated
    )
    await scenario('provider-update-quit', 'ordinary', providerUpdateQuit, prepareProviderUpdateQuit)
  }
  await scenario('version', 'older-version', async (app) => {
    await app.setup()
    const warning = () => app.browser.$(regions.providerNotice)
    await warning().waitForDisplayed()
    assert.match(await warning().getText(), /Codex 0\.166\.0.*Install Codex 0\.167\.0 or newer/)
    assert.equal(await message(app).getProperty('readOnly'), false)
    assert.equal((await app.browser.$$(regions.providerNotice)).length, 1)
    await shot(app, 'version-warning')
    await warning().$('button=Provider settings').click()
    const row = app.browser.$(regions.providerRow)
    await row.waitForDisplayed()
    assert.equal(await row.getAttribute('data-provider-status'), 'unsupported')
    assert.match(await row.getText(), /Unsupported version/)
    assert.equal(await row.$('span=0.166.0').isDisplayed(), true)
    assert.doesNotMatch(await row.getText(), /codex-cli /)
    await shot(app, 'version-settings')
    await app.browser.$('button[aria-label="Close settings"]').click()
    await warning().$('button=Dismiss').click()
    await warning().waitForExist({ reverse: true })
    assert.equal(await message(app).getProperty('readOnly'), false)
    app.result.assertions.push(
      'One dismissible older-version notice above the composer opens compact Providers without blocking the draft.'
    )
    if (only === 'version') await captureFixtures(app, 'provider-version-pairs')
  })
  if (only === 'version-broken')
    await scenario(
      'version-broken',
      'ordinary',
      async (app) => {
        await app.setup()
        const id = await start(app, 'Open a Session on the supported fixture release')
        await app.gate('continue')
        await app.terminal('completed', { expand: false })
        const { browser } = app
        const text = 'Add idempotency keys to the payments handler.'
        const field = message(app)
        const send = () => browser.$('button[aria-label="Send"]')
        const turnStarts = async () =>
          (await app.records()).filter((row) => row.direction === 'out' && row.message?.method === 'turn/start').length
        const before = await turnStarts()
        assert.equal(before, 1)
        await field.setValue(text)
        assert.equal(await send().isEnabled(), true)
        await app.gate('broken-version')
        // Admission discovers the replacement after the draft was composed on a supported release.
        await send().click()
        const selector = '[data-slot="provider-version-notice"][data-compatibility="broken"]'
        const warning = () => browser.$(selector)
        await warning().waitForDisplayed()
        assert.match(await warning().getText(), /Codex 0\.0\.9999 is incompatible.*Install Codex 0\.167\.0 or newer/)
        assert.equal(await field.getValue(), text)
        assert.equal(await send().isEnabled(), false)
        assert.equal(await turnStarts(), before)
        assert.equal((await browser.$$('[data-turn-status]')).length, 1)
        assert.equal((await app.identity()).session, id)
        await shot(app, 'broken-version-composer')

        await warning().$('button=Provider settings').click()
        const row = browser.$(regions.providerRow)
        await row.waitForDisplayed()
        assert.equal(await row.getAttribute('data-provider-status'), 'incompatible')
        assert.match(await row.getText(), /Needs an update/)
        assert.equal(await row.$('span=0.0.9999').isDisplayed(), true)
        assert.doesNotMatch(await row.getText(), /codex-cli /)
        await shot(app, 'broken-version-settings')
        await browser.$('button[aria-label="Close settings"]').click()
        await until(
          () => browser.execute((selector) => document.activeElement?.matches(`${selector} button`), selector),
          'focus returns to the broken-version action'
        )
        assert.equal(await field.getValue(), text)
        app.result.assertions.push(
          'A synthetic release classified only in the acceptance build is refused by real admission, leaves the saved Session and its draft in place, opens the compact Providers row, and restores focus when Settings closes.'
        )
        await captureFixtures(app, 'broken-version')
      },
      (app) => {
        app.environment = { ...app.environment, BYTEBITE_CODE_CODEX_COMPATIBILITY_FIXTURE: 'broken-version' }
      }
    )
  await scenario('mcp-approval', 'mcp-approval-string', async (app) => {
    await app.setup()
    for (const [index, choice] of ['Allow once', 'Decline'].entries()) {
      await app.send('Read the calendar.')
      const card = app.browser.$('[aria-label="Approval request"]')
      await card.waitForDisplayed({ timeout: 15000 })
      const shown = await card.getText()
      assert.match(shown, /MCP approval/)
      assert.match(shown, /Calendar/)
      assert.doesNotMatch(shown, /Always allow/)
      if (index === 0) await shot(app, 'mcp-approval-pending', { keepFocus: true })
      await app.choose(choice)
      await app.gate('resolution')
      await settledTurns(app, index + 1)
      const turns = await app.browser.$$('[data-turn-status]')
      assert.equal(await turns.at(-1).getAttribute('data-turn-status'), 'completed')
      await rm(join(app.control, 'resolution'))
    }
    const answers = (await jsonLines(join(app.control, 'peer.jsonl'))).filter((row) => row.stage === 'answer')
    assert.deepEqual(
      answers.map((row) => row.value),
      [{ action: 'accept', content: { approval: 'once' } }, { action: 'decline' }]
    )
    app.result.assertions.push(
      'Calendar connector appears in the approval card, and allow and decline each finish a Turn.'
    )
    if (only === 'mcp-approval') await captureFixtures(app, 'mcp')
  })
  if (only === 'mcp-decline')
    await scenario('mcp-decline', 'mcp-approval-input', async (app) => {
      await app.setup()
      await app.send('Read the calendar.')
      await app.terminal('completed', { expand: true })
      await until(
        async () =>
          (await app.browser.$('[data-slot="session-view"]').getText()).includes('Codex declined an MCP request'),
        'automatic MCP decline notice in the conversation'
      )
      assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
      const answers = (await jsonLines(join(app.control, 'peer.jsonl'))).filter((row) => row.stage === 'answer')
      assert.deepEqual(
        answers.map((row) => row.value),
        [{ action: 'decline' }]
      )
      await shot(app, 'mcp-request-declined')
      app.result.assertions.push(
        'An unsupported MCP request is declined on the wire and explained in the completed Turn.'
      )
    })
  await scenario('external-tools', 'external-tools', async (app) => {
    await externalToolActivity(app, shot)
    if (only === 'external-tools') await captureFixtures(app, 'external-tools')
  })
  await scenario('codex-progress', 'turn-progress', async (app) => {
    await codexTurnProgress(app, shot)
    await captureFixtures(app, 'codex-progress')
  })
  await scenario(
    'claude-progress',
    'turn-progress',
    async (app) => {
      await claudeTurnProgress(app, shot)
      await captureFixtures(app, 'claude-progress')
    },
    undefined,
    ClaudeApp
  )
  if (only === 'provider-checks-installed') {
    await scenario(
      'provider-checks-installed',
      'installed-passive',
      installedProviderChecks,
      prepareInstalledProviderChecks,
      InstalledProviderChecksApp
    )
  }
  if (only === 'provider-checks') {
    await scenario(
      'provider-checks',
      'ordinary',
      async (app) => {
        await providerChecks(app, (name) => shot(app, name))
        await captureFixtures(app, 'provider-checks')
      },
      prepareProviderChecks
    )
  }
  if (only === 'provider-profiles') {
    await scenario('provider-profiles', 'ordinary', async (app) => {
      await providerProfiles(app, (name) => shot(app, name, { keepFocus: true }))
      await captureFixtures(app, 'provider-profiles')
    })
  }
  if (only === 'restart-continuation') {
    await scenario('restart-continuation', 'ordinary', async (app) => {
      await restartContinuation(app, (name) => shot(app, name))
      await captureFixtures(app, 'restart-continuation')
    })
  }
  if (only === 'agent-sender')
    await scenario('agent-sender', 'agent-sender', async (app) => {
      await agentSender(app, (name) => shot(app, name))
      await captureFixtures(app, 'agent-sender')
    })
  if (only === 'delegation-limit')
    await scenario('delegation-limit', 'ordinary', delegationLimit, undefined, DelegationApp)
  if (only === 'limit-recovery')
    await scenario(
      'limit-recovery',
      'usage-limit',
      (app) => limitRecovery(app, (name) => shot(app, name)),
      prepareLimitRecovery
    )
  if (only === 'question-lifecycle') {
    await scenario('question-lifecycle', 'question-number', async (app) => {
      await questionOpenLifecycle(app, (name) => shot(app, name))
      await captureFixtures(app, 'question-lifecycle')
      assert.deepEqual(app.result.missingPairs ?? [], [])
      app.result.parityDifference = 'The fixture shows Cancel. Live blocking questions offer Answer or Stop.'
    })
  }
  if (only === 'composer-design') {
    await scenario('composer-design', 'ordinary', async (app) => {
      await composerDesign(app, { openMenu, shot, viewport })
      await captureFixtures(app, 'composer-design')
    })
  }
  if (only === 'window-commands')
    await scenario('window-commands', 'approval-command', async (app) => {
      await windowCommands(app, { shot })
      await captureFixtures(app, 'window-commands')
    })
  if (only === 'm1-parity') {
    await scenario('m1-parity-edited', 'approval-file', (app) => m1EditedTooltip(app, { shot }))
    await scenario('m1-parity', 'ordinary', async (app) => {
      await m1ComposerStates(app, { shot })
      await captureFixtures(app, 'm1-parity')
      assertComposerStates(app.result.observations)
    })
  }
  if (only === 'm2-parity')
    await scenario(
      'm2-parity',
      'reported-failure',
      async (app) => {
        await m2ParityStates(app, {
          shot,
          openMenu,
          dispatch,
          // A relaunched window opens at its configured size; captures need the parity viewport.
          frame: () => viewport(app.browser, VIEWPORT.width, VIEWPORT.height)
        })
        await captureFixtures(app, 'm2-parity')
        assertM2States(app.result.observations)
      },
      prepareM2Parity
    )
  // GEN-69, GEN-302, GEN-73 and GEN-44 on the assembled app; each writes its fixture pairs.
  for (const [id, states, App] of [
    ['delegation', delegationStates, DelegationApp],
    ['delegation-archive', delegationArchiveStates, DelegationApp],
    ['delegation-push', delegationPushStates, DelegationPushApp],
    ['opencode', openCodeStates, OpenCodeApp],
    // GEN-73 CP6, GEN-44 KA2 and RU3.
    ['compaction', compactionStates, CompactionApp],
    ['keep-awake', keepAwakeStates, StatusBarApp],
    ['resources', resourceStates, StatusBarApp]
  ])
    if (only === id)
      await scenario(
        id,
        'ordinary',
        async (app) => {
          // A relaunched window opens at its configured size; captures need the parity viewport.
          await states(app, { shot, openMenu, frame: () => viewport(app.browser, VIEWPORT.width, VIEWPORT.height) })
          await captureFixtures(app, id)
          assert.deepEqual(app.result.missingPairs ?? [], [])
        },
        undefined,
        App
      )
  if (only === 'usage-limits')
    await scenario('usage-limits', 'ordinary', async (app) => {
      await usageLimits(app, { shot })
      await captureFixtures(app, 'usage-limits')
      assert.deepEqual(app.result.missingPairs ?? [], [])
    })
  if (only === 'usage-providers')
    await scenario(
      'usage-providers',
      'ordinary',
      async (app) => {
        await usageProviders(app, { shot })
        await captureFixtures(app, 'usage-providers')
        assert.deepEqual(app.result.missingPairs ?? [], [])
      },
      seedUsageHome,
      UsageProvidersApp
    )
  if (only === 'draft-covered-motion') await scenario('draft-covered-motion', 'ordinary', draftCoveredMotion)
  if (only === 'covered-replacement')
    await scenario('covered-replacement', 'large-content', async (app) => {
      await coveredReplacement(app, { shot })
      await captureFixtures(app, 'covered-replacement')
      assert.deepEqual(app.result.missingPairs ?? [], [])
    })
  if (only === 'extensions')
    await scenario('extensions', 'ordinary', (app) => extensions(app, { shot, openMenu, viewport }), prepareExtensions)
  if (only === 'external-sessions')
    await scenario('external-sessions', 'ordinary', (app) => externalSessions(app, { shot }), prepareImport)
  if (only === 'usage-page') await scenario('usage-page', 'ordinary', (app) => usagePage(app, { shot }), seedUsageHome)
  if (only === 'first-run') await scenario('first-run', 'ordinary', firstRun)
  if (only === 'local-error-log') {
    await scenario('local-error-log', 'ordinary', async (app) => {
      await localErrorLog(app, (name) => shot(app, name), settle)
      await captureFixtures(app, 'local-error-log')
      assert.deepEqual(app.result.missingPairs ?? [], [])
    })
  }
  if (only === 'diff-comments') {
    await scenario('diff-comments', 'ordinary', async (app) => {
      await diffComments(app, (name) => shot(app, name), settle)
      await captureFixtures(app, 'diff-comments')
    })
  }
  if (only === 'workspace-files') {
    await scenario('workspace-files', 'workspace-preview', async (app) => {
      await workspaceFiles(app, (name) => shot(app, name, { keepFocus: name.endsWith('-mentions') }))
      await captureFixtures(app, 'workspace-files')
    })
  }
  if (only === 'turn-changes') {
    await scenario('turn-changes', 'approval-file', (app) => turnChanges(app, (name) => shot(app, name)))
  }
  if (only === 'paged-background-task') {
    await scenario('paged-background-task', 'multiplexed-background', (app) =>
      pagedBackgroundTask(app, (name, options) => shot(app, name, options))
    )
  }
  if (only === 'background-tasks-ui') {
    await scenario('background-tasks-ui', 'multiplexed-background', (app) =>
      backgroundTasksUi(app, (name, options) => shot(app, name, options))
    )
  }
  if (only === 'branch-switching') await scenario('branch-switching', 'ordinary', branchSwitching)
  if (only === 'editor-links') {
    await scenario('editor-links', 'editor-links', async (app) => {
      await editorLinks(app, (name) => shot(app, name))
      await captureFixtures(app, 'editor-links')
      assert.deepEqual(app.result.missingPairs ?? [], [])
    })
  }
  if (only === 'dashboard') {
    await scenario(
      'dashboard',
      'ordinary',
      async (app) => {
        const { browser } = app
        const open = async () => {
          await browser.$('nav[aria-label="Sidebar"]').$('button*=Dashboard').click()
          await browser.$('[data-slot="dashboard"]').waitForDisplayed()
        }
        const change = async (label, value) =>
          until(
            () =>
              browser.execute(
                (label, value) => {
                  const element = document.querySelector('select[aria-label="' + label + '"]')
                  if (!element || ![...element.options].some((option) => option.value === value)) return false
                  element.value = value
                  element.dispatchEvent(new Event('change', { bubbles: true }))
                  return true
                },
                label,
                value
              ),
            label + ' ready'
          )
        const input = () => browser.$('textarea[aria-label="Dashboard question"]')
        const calls = async () =>
          (await jsonLines(join(app.control, 'peer.jsonl'))).filter((r) => r.stage === 'title-exec')
        await app.setup()
        await app.gate('continue')
        let target
        for (const project of ['bytebite-code', 'ledger-api', 'thesis-notes', 'portfolio']) {
          await app.seedProject(join(app.workspace, '..', project))
          await app.chooseProject(project)
          await ready(app)
          if (project === 'bytebite-code') {
            for (const task of [
              'Verify settings',
              'Review uploads',
              'Test focus',
              'Check usage',
              'Run migration tests',
              'Review keyboard shortcuts',
              'Check session recovery',
              'Update labels'
            ]) {
              await start(app, task)
              await settledTurns(app, 1)
              await app.newSession()
              await ready(app)
            }
          }
          target = await start(app, 'Review ' + project)
          await settledTurns(app, 1)
          await app.newSession()
          await ready(app)
        }
        await openMenu(app, `[data-session-row-id="${target}"] button[aria-label^="Session actions: "]`)
        await browser.$('[role="menuitem"]*=Mark as unread').click()
        await browser.$('[role="menu"]').waitForExist({ reverse: true })
        // The row menu returns focus to its trigger, which consumes keyboard events.
        await message(app).click()
        await browser.keys([process.platform === 'darwin' ? 'Meta' : 'Control', 'd'])
        await browser.$('[data-slot="dashboard"]').waitForDisplayed()
        const waiting = () => browser.$('section[aria-label="Sessions"] section[aria-label="Waiting for you"]')
        await waiting().waitForDisplayed()
        assert.match(await waiting().getText(), /Review portfolio/)
        // Match dashboard.fixture.tsx inside the shell, excluding the sidebar and title bar.
        const frame = (await measure(browser, { dashboard: regions.dashboard })).dashboard
        const dashboardSize = (width) =>
          viewport(browser, VIEWPORT.width - frame.width + width, VIEWPORT.height - frame.height + 800)
        await dashboardSize(1014)
        assert.equal((await calls()).length, 0)
        const recentWork = () => browser.$('[aria-label="Recent work"]')
        await recentWork().waitForDisplayed()
        assert.match(await recentWork().getText(), /Latest session/)
        const picker = () => browser.$('[data-slot="dashboard"] [data-model-picker]')
        await picker().waitForDisplayed()
        await picker().click()
        const search = await showModelList(browser)
        await shot(app, 'dashboard-model-list', { keepFocus: true })
        await browser.$('[aria-label="Harness"] button[aria-label="Codex"]').click()
        await search.setValue('Alternate')
        await browser.$('[role="option"]*=Alternate').click()
        const effort = browser.$('[role="slider"][aria-label="Effort"]')
        await effort.waitForDisplayed()
        await effort.click()
        await browser.keys('End')
        await until(async () => (await effort.getAttribute('aria-valuetext')) === 'High', 'Dashboard effort changed')
        await shot(app, 'dashboard-model-effort', { keepFocus: true })
        await browser.keys('Escape')
        await until(
          async () => (await picker().getAttribute('title')) === 'Alternate · High',
          'Dashboard selection shown'
        )
        assert.equal((await calls()).length, 0)
        await browser.$('button[aria-label="Refresh recap"]').click()
        await browser.$('button=What needs approval?').waitForDisplayed({ timeout: 30000 })
        const args = (await calls())[0].value.arguments
        assert.equal(args[args.indexOf('--model') + 1], 'alternate')
        assert.ok(args.includes('model_reasoning_effort="high"'))
        await browser.$('button*=Notes').click()
        await browser.$('input[aria-label="New note"]').setValue('Check migrations first')
        await browser.$('button=Add note').click()
        await shot(app, 'dashboard-notes')
        await browser.$('button=Close').click()
        await shot(app, 'dashboard-overview')
        for (const palette of ['warm', 'cool']) {
          await browser.execute((value) => {
            document.documentElement.dataset.palette = value
          }, palette)
          await shot(app, 'dashboard-' + palette)
        }
        await browser.execute(() => {
          delete document.documentElement.dataset.palette
          document.documentElement.dataset.motion = 'full'
        })
        await input().setValue('Keep this question')
        const projectRow = (name) =>
          browser.$('aside[aria-label="Overview"] section[aria-label="Projects"]').$('button*=' + name)
        const recap = () => browser.$('[aria-label="Recap for portfolio"]')
        assert.match(await recentWork().getText(), /The project index now groups/)
        await recentWork().$('button[aria-label="View recap for portfolio"]').click()
        await recap().waitForDisplayed()
        assert.equal(await browser.$('button=Clear chat').isExisting(), false)
        await browser.$('button=Overview').click()
        await recentWork().waitForDisplayed()
        assert.equal(await input().getValue(), 'Keep this question')
        await projectRow('portfolio').click()
        await recap().waitForDisplayed()
        assert.match(await recap().getText(), /The final accessibility review is still pending\./)
        assert.equal(await input().getValue(), 'Keep this question')
        const usageHeading = () => browser.$('aside section[aria-label="Usage"] button[aria-expanded]')
        await usageHeading().click()
        await shot(app, 'dashboard-recap')
        await usageHeading().click()
        await projectRow('thesis-notes').click()
        await recap().waitForExist({ reverse: true })
        await browser.$('button[aria-label="Stop asking about thesis-notes"]').click()
        const log = () => browser.$('[aria-label="Dashboard conversation"]')
        await log().waitForExist({ reverse: true })
        assert.equal(await input().getValue(), 'Keep this question')
        await input().clearValue()
        assert.equal((await calls()).length, 1)
        const fits = async (message) =>
          assert.ok(
            await browser.execute(() => {
              const box = document.querySelector('[data-slot="dashboard"]')
              const panel = box.closest('[data-slot="app-panel"]')
              const foot = box.querySelector('[data-slot="composer-foot"]').getBoundingClientRect()
              return (
                box.scrollHeight <= box.clientHeight + 1 &&
                box.scrollWidth <= box.clientWidth + 1 &&
                panel.scrollHeight <= panel.clientHeight + 1 &&
                foot.bottom <= box.getBoundingClientRect().bottom
              )
            }),
            message
          )
        await fits('the page holds still with the composer at its foot')
        const sessions = () => browser.$('section[aria-label="Sessions"]')
        const resize = async (arrow) => {
          const handle = browser.$('[role="separator"][aria-label="Resize Dashboard panel"]')
          await handle.waitForDisplayed()
          const width = () => browser.execute(() => document.querySelector('[data-slot="dashboard"] aside').clientWidth)
          const before = await width()
          await handle.execute((el) => el.focus())
          await browser.keys(arrow)
          await until(async () => (await width()) > before, 'the panel widens towards the chat')
          await fits('resizing keeps the composer in the window')
          return width()
        }
        const checkScroll = async () => {
          assert.ok(
            await browser.execute(() => {
              const column = document.querySelector('[data-slot="dashboard"] aside')
              const list = column.querySelector('[aria-label="Session list"]')
              const projects = column.querySelector('section[aria-label="Projects"], article').parentElement
              const usage = column.querySelector('section[aria-label="Usage"]')
              const top = usage.getBoundingClientRect().top
              list.scrollTop = projects.scrollTop = 0
              list.scrollTop = list.scrollHeight
              if (!list.scrollTop || projects.scrollTop) return false
              const end = list.scrollTop
              projects.scrollTop = projects.scrollHeight
              const independent =
                projects.scrollTop > 0 && list.scrollTop === end && usage.getBoundingClientRect().top === top
              list.scrollTop = projects.scrollTop = 0
              return independent
            }),
            'projects or reader and sessions scroll independently above Usage'
          )
        }
        const filter = async (label) => {
          const trigger = sessions().$('button[aria-label^="Filter sessions,"]')
          await trigger.execute((el) => el.focus())
          await browser.keys('Enter')
          const item = browser.$('[role="menuitemradio"]*=' + label)
          await item.waitForDisplayed()
          await item.click()
          await until(
            async () => (await trigger.getAttribute('aria-label')).startsWith('Filter sessions, ' + label),
            'filter ' + label
          )
        }
        await sessions().waitForDisplayed()
        await checkScroll()
        const overviewWidth = await resize('ArrowLeft')
        await filter('Working')
        assert.match(await sessions().getText(), /No sessions here/)
        await filter('All')
        assert.match(await sessions().getText(), /Review portfolio/)
        assert.equal((await sessions().$$('[aria-label="Session list"] button')).length, 12)
        await sessions().$('button[aria-label="Search sessions"]').click()
        const sessionSearch = browser.$('input[aria-label="Search dashboard sessions"]')
        await sessionSearch.setValue('LEDGER-API')
        assert.equal((await sessions().$$('[aria-label="Session list"] button')).length, 1)
        assert.match(await sessions().getText(), /Review ledger-api/)
        await browser.keys('Escape')
        await sessionSearch.waitForExist({ reverse: true })
        assert.equal((await sessions().$$('[aria-label="Session list"] button')).length, 12)
        await shot(app, 'dashboard-sessions', { keepFocus: true })
        const usageDetails = () => browser.$('button[aria-label="Usage details"]')
        await usageHeading().click()
        await usageDetails().waitForExist({ reverse: true })
        assert.match(await usageHeading().getText(), /% left/)
        await shot(app, 'dashboard-usage-folded')
        await usageHeading().click()
        await usageDetails().click()
        const details = browser.$('[data-slot="popover-content"]')
        await details.waitForDisplayed()
        const limits = browser.$('[aria-label="Remaining plan limits"]')
        assert.match(await limits.getText(), /Monthly/)
        assert.ok(
          await browser.execute((grid) => grid.scrollWidth <= grid.clientWidth + 1, await limits),
          'the monthly percentage fits in the usage details'
        )
        const daily = (label) => browser.$('[aria-label="' + label + '"] [role="img"][aria-label*="Claude"]')
        const costs = daily('Daily API estimates')
        await costs.waitForExist()
        assert.match(await costs.getAttribute('aria-label'), /Claude · \$0\.24 · 60%/)
        await details.$('button*=tokens').click()
        const tokens = daily('Daily tokens')
        await tokens.waitForDisplayed()
        assert.match(await tokens.getAttribute('aria-label'), /Claude · 40K · 40%/)
        assert.match(await tokens.getAttribute('aria-label'), /Codex · 61.1K · 60%/)
        await shot(app, 'dashboard-tokens', { keepFocus: true })
        await browser.keys('Escape')
        await details.waitForExist({ reverse: true })
        const answered = (count, answer) =>
          until(
            async () => (await log().isExisting()) && (await log().getText()).split(answer).length === count + 1,
            count + ' answers in the conversation',
            30000
          )
        await browser.$('button=What needs approval?').click()
        await answered(1, 'scripted Dashboard answer')
        assert.match((await calls()).at(-1).value.input, /Check migrations first/)
        await shot(app, 'dashboard-conversation')
        await dashboardSize(560)
        await shot(app, 'dashboard-narrow-chat')
        await fits('the narrow conversation keeps its composer visible')
        await dashboardSize(1014)
        const chooseLayout = async (name) => {
          await browser.$('button[aria-label="Settings"]').click()
          await browser.$('aside[aria-label="Settings pages"]').$('button=Dashboard').click()
          const item = browser.$('[data-slot="settings-content"]').$('button=' + name)
          await item.click()
          await until(async () => (await item.getAttribute('data-state')) === 'on', 'selected ' + name)
          await browser.$('button[aria-label="Close settings"]').click()
          await settle(browser)
        }
        await input().setValue('Keep this draft')
        await chooseLayout('Reading & chat')
        const projects = () => browser.$('[aria-label="Recent projects"]')
        await projects().$('button*=ledger-api').click()
        await until(
          async () => /ledger-api/.test(await projects().$('[aria-pressed="true"]').getText()),
          'the reader shows the chosen project'
        )
        await projects().$('button*=portfolio').click()
        assert.match(await browser.$('aside[aria-label="Reader"]').getText(), /accessibility review is still pending/)
        await sessions().waitForDisplayed()
        await checkScroll()
        await shot(app, 'dashboard-reading')
        await dashboardSize(560)
        await shot(app, 'dashboard-narrow-reading')
        await fits('the narrow reader keeps its composer visible')
        await dashboardSize(1014)
        await resize('ArrowRight')
        await fits('the reader, chat and composer fit together')
        await browser.$('button*=Notes').click()
        await browser.$('input[aria-label="New note"]').setValue('Unfinished note')
        await chooseLayout('Overview')
        assert.equal(
          await browser.execute(() => document.querySelector('aside[aria-label="Overview"]').clientWidth),
          overviewWidth
        )
        assert.equal(await browser.$('input[aria-label="New note"]').getValue(), 'Unfinished note')
        await browser.$('button=Close').click()
        assert.equal(await input().getValue(), 'Keep this draft')
        assert.match(await log().getText(), /scripted Dashboard answer/)
        assert.equal((await calls()).length, 2)
        assert.ok(await recap().isDisplayed(), 'the project from the reader stays with the conversation')
        await input().setValue('What should I check before publishing?')
        await input().click()
        await browser.keys('Enter')
        await answered(2, 'scripted Dashboard answer')
        assert.equal(await input().getValue(), '')
        assert.equal((await calls()).length, 3)
        await shot(app, 'dashboard-follow-up')
        await fits('a longer conversation scrolls inside its own area')
        await app.newSession()
        await ready(app)
        await open()
        assert.ok(await log().isDisplayed())
        assert.equal(await picker().getAttribute('title'), 'Alternate · High')
        await browser.$('button=Clear chat').click()
        assert.equal(await log().isExisting(), false)
        await recentWork().waitForDisplayed()
        await chooseLayout('Reading & chat')
        await projects().$('button*=ledger-api').click()
        const activity = browser.$('[aria-label="Project activity"]')
        await activity.waitForDisplayed()
        assert.match(await activity.getText(), /Review ledger-api/)
        assert.doesNotMatch(await activity.getText(), /Review portfolio/)
        await shot(app, 'dashboard-project-activity')
        await viewport(browser, VIEWPORT.width, VIEWPORT.height)
        await chooseLayout('Overview')
        await browser.$('button=Overview').click()
        await recentWork().waitForDisplayed()
        await waiting().$('button*=Review portfolio').click()
        await until(async () => (await app.identity()).session === target, 'the waiting item opens the correct Session')
        await open()
        await waiting().waitForExist({ reverse: true })
        assert.equal((await calls()).length, 3)
        await browser.$('button*=Notes').click()
        await browser.$('button[aria-label="Delete note 1"]').click()
        await browser.$('button=Close').click()
        await browser.$('button=@ Session').click()
        await change('Target session', target)
        await input().setValue('Check another pause')
        await shot(app, 'dashboard-target', { keepFocus: true })
        await input().click()
        await browser.keys('Enter')
        const draft = browser.$('textarea[aria-label="Message draft"]')
        await draft.waitForDisplayed({ timeout: 30000 })
        await app.gate('hold-dashboard')
        await browser.$('button[aria-label="Refresh recap"]').click()
        const stop = browser.$('button[aria-label="Stop Dashboard request"]')
        await stop.waitForDisplayed()
        await until(async () => (await calls()).length === 5, 'recap running during draft')
        await stop.click()
        await stop.waitForExist({ reverse: true })
        await rm(join(app.control, 'hold-dashboard'))
        assert.equal(await draft.getValue(), 'Check a second pause.')
        await browser.$('button[aria-label="Cancel message"]').click()
        await browser.$('button=@ Session').click()
        await change('Target session', target)
        await browser.$('button=Write and send').click()
        await browser.$('button*=Sent to').waitForDisplayed({ timeout: 30000 })
        assert.equal((await calls()).length, 6)
        await browser.$('button*=Sent to').click()
        await settledTurns(app, 2)
        assert.equal(await browser.$('[data-session-id]').getAttribute('data-session-id'), target)
        assert.match(await browser.$('main').getText(), /Check a second pause/)
        await browser.$('button[aria-label="Settings"]').click()
        await browser.$('aside[aria-label="Settings pages"]').$('button=Dashboard').click()
        const settings = browser.$('[data-slot="settings-content"]')
        const settingsModel = settings.$('[data-model-picker]')
        assert.equal(await settingsModel.getAttribute('title'), 'Alternate · High')
        await settingsModel.click()
        const settingsEffort = browser.$('[role="slider"][aria-label="Effort"]')
        await settingsEffort.waitForDisplayed()
        await settingsEffort.click()
        await browser.keys('Home')
        await until(
          async () => (await settingsEffort.getAttribute('aria-valuetext')) !== 'High',
          'Settings effort changed'
        )
        await browser.keys('Escape')
        await settle(browser)
        const title = await settingsModel.getAttribute('title')
        assert.equal(title, 'Alternate · Low')
        const interval = (value) => browser.$('button[aria-label="Automatic recap, ' + value + '"]')
        // The embedded driver's click omits pointerdown. Open the Radix menu from the keyboard.
        await browser.execute((button) => button.focus(), await interval('Off'))
        await browser.keys('Enter')
        await browser.$('[role="menuitemradio"]').waitForDisplayed()
        const options = await browser.execute(() =>
          [...document.querySelectorAll('[role="menuitemradio"]')].map((item) => item.textContent)
        )
        assert.deepEqual(options, [
          'Off',
          '5 minutes',
          '10 minutes',
          '20 minutes',
          '30 minutes',
          '1 hour',
          '3 hours',
          '5 hours',
          'Daily'
        ])
        await browser.$('//*[@role="menuitemradio" and normalize-space(.)="3 hours"]').click()
        await interval('3 hours').waitForDisplayed()
        await shot(app, 'dashboard-settings')
        await viewport(browser, settingsNarrow.width, settingsNarrow.height)
        assert.equal(await browser.$('select[aria-label="Settings page"]').getValue(), 'dashboard')
        assert.ok(await browser.execute((page) => page.scrollWidth <= page.clientWidth + 1, await settings))
        await shot(app, 'dashboard-settings-narrow')
        await browser.$('button[aria-label="Close settings"]').click()
        await open()
        assert.equal(await picker().getAttribute('title'), title)
        assert.equal((await calls()).length, 6)
        await shot(app, 'dashboard-narrow')
        await checkScroll()
        assert.equal(await browser.$('[aria-label="Resize Dashboard panel"]').isDisplayed(), false)
        assert.ok(
          await browser.execute(() => {
            const readings = document.querySelector('[aria-label="Usage details"]').getBoundingClientRect()
            const panel = document.querySelector('aside[aria-label="Overview"]').getBoundingClientRect()
            return readings.height > 0 && readings.bottom <= panel.bottom && readings.top >= panel.top
          }),
          'usage stays in view in a narrow window'
        )
        assert.ok(
          await browser.execute(() => {
            const dashboard = document.querySelector('[data-slot="dashboard"]')
            const send = dashboard.querySelector('[aria-label="Send"]').getBoundingClientRect()
            const picker = dashboard.querySelector('[data-model-picker]').getBoundingClientRect()
            return (
              dashboard.scrollWidth <= dashboard.clientWidth + 1 &&
              Math.abs(send.y + send.height / 2 - picker.y - picker.height / 2) < 2
            )
          })
        )
        await viewport(browser, VIEWPORT.width, VIEWPORT.height)
        await picker().click()
        await showModelList(browser)
        await browser.$('button=Clear model').click()
        await until(
          async () => !(await browser.$('button[aria-label="Refresh recap"]').isEnabled()),
          'cleared model stops refresh'
        )
        assert.equal((await calls()).length, 6)
        await picker().click()
        await showModelList(browser)
        await browser.$('[aria-label="Harness"] button[aria-label="Antigravity"]').click()
        await browser.$('[role="option"]*=Gemini').click()
        await until(async () => {
          if ((await picker().getAttribute('aria-expanded')) !== 'true') return true
          await browser.keys('Escape')
          return false
        }, 'Antigravity selected')
        for (const [index, prompt] of ['First question', 'Follow up'].entries()) {
          await input().setValue(prompt)
          await browser.$('[data-slot="dashboard"] button[aria-label="Send"]').click()
          await answered(index + 1, 'Scripted Antigravity answer')
        }
        const agy = await jsonLines(join(app.control, 'dashboard.jsonl'))
        assert.equal(agy.length, 2)
        assert.ok(agy[1].args.includes('--conversation'))
        assert.deepEqual(agy[1].payload, { task: 'ask', question: 'Follow up' })
        await shot(app, 'dashboard-agy')
        await captureFixtures(app, 'dashboard')
        assert.deepEqual(app.result.missingPairs ?? [], [])
      },
      async (app) => {
        const paths = await folders(['bytebite-code', 'ledger-api', 'thesis-notes', 'portfolio', 'scratch'])
        app.workspace = paths.scratch
        app.environment.BYTEBITE_CODE_ANTIGRAVITY_SCENARIO = 'dashboard'
        await prepareScriptedTitles(app)
        return seedUsageHome(app, { includeClaude: true })
      },
      UsageProvidersApp
    )
  }
  if (only === 'titles') {
    await scenario(
      'titles',
      'ordinary',
      async (app) => {
        await scriptedTitles(app, (name) => shot(app, name))
        await captureFixtures(app, 'titles')
        assert.deepEqual(app.result.missingPairs ?? [], [])
      },
      prepareScriptedTitles
    )
  }
  if (only === 'application-settings') {
    await scenario('application-settings', 'ordinary', async (app) => {
      await applicationSettings(app, {
        general: () => shot(app, 'settings-general'),
        sessions: () => shot(app, 'settings-sessions'),
        archive: () => shot(app, 'settings-archive'),
        appearance: () => shot(app, 'settings-appearance'),
        sessionView: () => shot(app, 'settings-session-view'),
        narrow: async () => {
          await viewport(app.browser, settingsNarrow.width, settingsNarrow.height)
          await shot(app, 'settings-general-narrow')
          await viewport(app.browser, VIEWPORT.width, VIEWPORT.height)
        },
        failed: () => shot(app, 'settings-save-failed')
      })
      await captureFixtures(app, 'settings')
    })
  }
  await scenario('fixtures', 'fixture-only', (app) =>
    captureFixtures(app, only === 'fixtures' ? 'baseline-fixtures' : 'all')
  )
  if (only === 'multi-session-fixtures')
    await scenario('multi-session-fixtures', 'fixture-only', (app) => captureFixtures(app, 'multi-session'))
  if (only === 'history-fixtures')
    await scenario('history-fixtures', 'fixture-only', (app) => captureFixtures(app, 'history'))
  if (only === 'diff-fixtures') await scenario('diff-fixtures', 'fixture-only', (app) => captureFixtures(app, 'diff'))
  if (only === 'workspace-fixtures')
    await scenario('workspace-fixtures', 'fixture-only', (app) => captureFixtures(app, 'workspace'))
  if (only === 'provider-version-fixtures')
    await scenario('provider-version-fixtures', 'fixture-only', (app) => captureFixtures(app, 'provider-version'))
  if (only === 'steering-receipt-fixtures')
    await scenario('steering-receipt-fixtures', 'fixture-only', captureSteeringReceiptFixtures)
  if (only === 'output-fixtures')
    await scenario('output-fixtures', 'fixture-only', (app) => captureFixtures(app, 'output'))
  if (only && !results.length) throw new Error(`Unknown UI parity case: ${only}`)
  const missing = selected?.filter((id) => !results.some((result) => result.id === id))
  if (missing?.length) throw new Error(`Unselected UI parity cases: ${missing.join(', ')}`)
  if (failures.length) throw new Error(`Unreached parity states: ${failures.join('; ')}`)
}

/** Focused history captures are independent images, not app/fixture parity pairs. */
const historyFixtureStates = [
  ['session-timeline/session-turn', 'settledFolded'],
  ['session-timeline/session-turn', 'settledUnfolded'],
  ['session-timeline/session-turn', 'working'],
  ['composer/composer', 'codexSessionIdle'],
  ['composer/composer', 'codexSessionWorkingDraft'],
  ['composer/composer', 'stopping'],
  ['session-timeline/tool-run', 'openRunWithFailure'],
  ['session-view/history-edge', 'loading'],
  ['session-view/history-edge', 'retry'],
  ['session-timeline/history-content', 'loading'],
  ['session-timeline/history-content', 'retry']
]

const progressFixture = 'session-timeline/reported-progress'

function progressComparison(states) {
  return {
    fixtures: states.map(([state]) => [progressFixture, state]),
    pairs: states.map(([state, capture, region]) => ({
      id: capture,
      design: [shotName(progressFixture, state), region],
      app: [capture, region]
    }))
  }
}

const mcpApprovalFixture = ['session-requests/approval-card', 'mcpConnector']

/** Fixture states captured for the pairs. */
const externalToolFixtures = ['externalToolsRunning', 'externalToolsSettled'].map((state) => [
  'session-timeline/tool-run',
  state
])

/** Fixture states captured for the pairs. */
const fixtureStates = [
  ['app-shell/app-shell', 'settledSession'],
  ['app-shell/app-shell', 'workingWithPendingApproval'],
  ['app-shell/app-shell', 'newSession'],
  ['session-list/sidebar-views', 'projectView'],
  ['session-list/sidebar-views', 'projectGroupControls'],
  ['session-list/sidebar-views', 'projectGroupFolded'],
  ['session-list/sidebar-views', 'projectShowMore'],
  ['session-list/sidebar-views', 'projectShowLess'],
  ['session-list/session-row', 'readUnreadAndStates'],
  ['session-list/session-menu', 'rightClickForMenu'],
  ['session-list/session-menu', 'rowActionsMenuOpen'],
  ['session-tabs/session-tab-strip', 'tabActionsMenuOpen'],
  ['session-list/session-menu', 'removeProjectConfirm'],
  ['composer/composer', 'codexSessionIdle'],
  ['composer/composer', 'codexSessionWorkingDraft'],
  ['composer/composer', 'codexSessionCannotContinue'],
  ['session-timeline/plans-and-notices', 'stateNotices'],
  ['session-timeline/plans-and-notices', 'providerVersionWarning'],
  ['settings/provider-management', 'unsupported'],
  ['session-timeline/plans-and-notices', 'turnOutcomes'],
  ['session-requests/request-timeline', 'receiptDeliveryUncertain'],
  ['composer/composer', 'idleEmpty'],
  ['composer/composer', 'workingStop'],
  ['composer/composer', 'stopping'],
  ['composer/composer', 'sendDisabled'],
  ['composer/composer', 'codexSessionEffortPanel'],
  ['composer/composer', 'modelPickerOpen'],
  ['composer/composer', 'frozenModelOptions'],
  ['session-timeline/session-turn', 'settledFolded'],
  ['session-timeline/session-turn', 'settledUnfolded'],
  ['session-timeline/session-turn', 'working'],
  ['session-timeline/session-turn', 'lineStates'],
  ['session-timeline/tool-run', 'openRunWithFailure'],
  ['session-timeline/tool-run', 'unconfirmedOutcome'],
  ['session-timeline/file-change', 'fileChangesFolded'],
  ['session-timeline/plans-and-notices', 'notices'],
  ['session-requests/approval-card', 'commandWithReasonAndAccess'],
  ['session-requests/approval-card', 'sendingAnswer'],
  mcpApprovalFixture,
  ...externalToolFixtures,
  ['session-requests/request-timeline', 'pendingInPlaceOfComposer'],
  ['session-requests/request-timeline', 'receiptStates'],
  ['new-session/new-session', 'folderWithoutGit'],
  ['new-session/new-session', 'gitProjectReady'],
  ['new-session/launch-connection', 'missingCli'],
  ['new-session/launch-connection', 'signedOut'],
  ['composer/work-modes', 'codexIdle'],
  ['session-requests/approval-card', 'optionDescriptionsInDetails'],
  ['status-bar/status-bar', 'working']
]

const shotName = (file, state) => `${file.replaceAll('/', '_')}-${state}`

// New session's headline over the card composer in a Git Project, and the card during a working
// Turn with nothing queued (GEN-290). The live task list is compared by codex-progress and
// claude-progress.
const composerDesignFixtures = [
  ['new-session/new-session', 'gitProjectReady'],
  ['composer/composer', 'workingCodex']
]

const composerDesignComparison = {
  fixtures: composerDesignFixtures,
  pairs: [
    {
      id: 'composer-design-launch',
      design: [shotName(...composerDesignFixtures[0]), 'launchCanvas'],
      app: ['design-launch-reference-size', 'launchCanvas']
    },
    {
      id: 'composer-design-working',
      design: [shotName(...composerDesignFixtures[1]), 'composer'],
      app: ['design-working', 'composer']
    }
  ]
}

// The ways through the window without a mouse (GEN-348), beside their pending fixtures.
const windowCommandsFixtures = [
  ['new-session/new-session', 'sessionsWaiting'],
  ['session-search/session-search', 'actionsOnly'],
  ['shortcuts/shortcut-overview', 'overview'],
  ['session-list/archive-tray', 'justArchived']
]

const windowCommandsComparison = {
  fixtures: windowCommandsFixtures,
  pairs: [
    ['commands-greeting', 'launchCanvas', 'launchCanvas'],
    ['commands-actions', 'root', 'logDialog'],
    ['commands-shortcuts', 'logDialog', 'logDialog'],
    ['commands-undo', 'root', 'sidebar']
  ].map(([id, design, live], index) => ({
    id,
    design: [shotName(...windowCommandsFixtures[index]), design],
    app: [id, live],
    labels: ['Pending fixture', 'Test app']
  }))
}

const progressComparisons = {
  'codex-progress': progressComparison([
    ['codexLiveTasks', 'codex-live-tasks', 'liveTasks'],
    ['codexLiveContext', 'codex-live-context', 'contextSection'],
    ['codexCompleteUsage', 'codex-complete-usage', 'progressBar'],
    ['codexSettledTasks', 'codex-settled-tasks', 'settledTasks']
  ]),
  'claude-progress': progressComparison([
    ['claudeLiveTasks', 'claude-live-tasks', 'liveTasks'],
    ['claudeLiveContext', 'claude-live-context', 'contextSection'],
    ['claudePartialUsage', 'claude-partial-usage', 'progressBar'],
    ['claudeUnavailableUsage', 'claude-unavailable-usage', 'progressBar']
  ])
}

const updatePairStates = [
  ['off', 'status-bar/status-bar', 'updateChecksOff', 'providerUpdatePopup'],
  ['unavailable', 'status-bar/status-bar', 'updateCheckUnavailable', 'providerUpdatePopup'],
  ['current', 'status-bar/status-bar', 'updateCurrent', 'providerUpdatePopup'],
  ['available', 'status-bar/status-bar', 'updateAvailableManual', 'providerUpdatePopup'],
  ['updating', 'status-bar/status-bar', 'updating', 'providerUpdatePopup'],
  ['failed', 'status-bar/status-bar', 'updateFailed', 'providerUpdatePopup'],
  ['updated', 'status-bar/status-bar', 'updated', 'providerUpdatePopup'],
  ['all', 'settings/provider-management', 'updateAll', 'providerUpdateAll'],
  ['manual', 'settings/provider-management', 'manualUpdate', 'claudeUpdateRow'],
  ['settings-failed', 'settings/provider-management', 'updateFailed', 'providerRow'],
  ['checks', 'settings/provider-management', 'ready', 'checksSwitch'],
  ['composer', 'composer/composer', 'providerUpdating', 'root', 'dock']
]
function providerUpdateComparison(states) {
  return {
    fixtures: states.map(([, file, state]) => [file, state]),
    pairs: states.map(([name, file, state, region, appRegion = region]) => ({
      id: `provider-updates-${name}`,
      design: [shotName(file, state), region],
      app: [`provider-updates-${name}`, appRegion]
    }))
  }
}

const providerUpdateComparisons = {
  'provider-updates': providerUpdateComparison(updatePairStates),
  'provider-update-outdated': providerUpdateComparison([
    ['outdated', 'status-bar/status-bar', 'stillOutdated', 'providerUpdatePopup'],
    ['unverified', 'status-bar/status-bar', 'versionUnverified', 'providerUpdatePopup']
  ])
}

const attachmentStates = [
  ['attachments-drop-overlay', 'attachments/attachments', 'drop', 'attachmentOverlay'],
  ['attachments-inspector', 'session-inspector/session-inspector', 'attachments', 'sessionDetails'],
  ['attachments-sent', 'attachments/attachments', 'sentThumbnail', 'sentThumbnail'],
  ['attachments-saved-image', 'attachments/attachments', 'sentPreview', 'attachmentPreview'],
  ['attachments-reply', 'attachments/attachments', 'replyThumbnail', 'replyThumbnail'],
  ['attachments-expanded-reply', 'attachments/attachments', 'replyPreview', 'attachmentPreview'],
  ['attachments-queued', 'composer/work-control', 'queuedAttachment', 'attachmentQueue']
]
const attachmentComparison = {
  fixtures: [...attachmentStates.map(([, file, state]) => [file, state]), ['files-panel/files', 'fileImage']],
  pairs: [
    ...attachmentStates.map(([id, file, state, region]) => ({
      id,
      design: [shotName(file, state), region],
      app: [id, region]
    })),
    {
      id: 'workspace-files-expanded-image',
      design: [shotName('files-panel/files', 'fileImage') + '-expanded', 'attachmentPreview'],
      app: ['workspace-files-expanded-image', 'attachmentPreview']
    },
    {
      id: 'attachments-zoomed-reply',
      design: [shotName('attachments/attachments', 'replyPreview') + '-zoomed', 'attachmentPreview'],
      app: ['attachments-zoomed-reply', 'attachmentPreview']
    }
  ]
}

const mcpApprovalPair = {
  id: 'mcp-approval',
  design: [shotName(...mcpApprovalFixture), 'request'],
  app: ['mcp-approval-pending', 'request']
}

const externalToolPairs = externalToolFixtures.map(([file, state], index) => {
  const id = index === 0 ? 'external-tools-running' : 'external-tools-settled'
  return { id, design: [shotName(file, state), 'toolRun'], app: [id, 'toolRun'] }
})

// GEN-29 release parity for the composer and Edited-line states changed after 0.1.11. The
// queueUnavailable fixture is captured without an app pair: no scripted path reaches its reason.
const m1PairStates = [
  ['m1-composer-idle', 'composer/composer', 'idleEmpty', 'composer'],
  ['m1-image-draft', 'composer/composer', 'imageDraftThumbnails', 'composer'],
  ['m1-mixed-draft', 'composer/composer', 'mixedFileAndImageDraft', 'composer'],
  ['m1-stop-requested', 'composer/work-control', 'stopRequested', 'composer'],
  ['m1-edited-tooltip', 'session-timeline/pending-turn', 'changesLine', 'editedTooltip'],
  ['m1-edited-tooltip', 'session-timeline/pending-turn', 'changesLine', 'editedLineOpen']
]
const m1Comparison = {
  fixtures: [
    ...new Map(
      [...m1PairStates.map(([, file, state]) => [file, state]), ['composer/work-control', 'queueUnavailable']].map(
        (entry) => [entry.join(':'), entry]
      )
    ).values()
  ],
  pairs: m1PairStates.map(([app, file, state, region]) => ({
    id: `${app}-${region}`,
    design: [shotName(file, state), region],
    app: [app, region]
  }))
}

const questionFixture = ['session-requests/question-card', 'twoQuestionsOnSecond']
const questionComparison = {
  fixtures: [questionFixture],
  pairs: [
    {
      id: 'question-answer-or-stop',
      design: [shotName(...questionFixture), 'question'],
      app: ['question-answer-or-stop', 'question']
    }
  ]
}
const settingsFixture = 'settings/application-settings'
const logStates = [
  ['local-log-empty', 'connectedLogEmpty'],
  ['local-log-warning', 'connectedLogWarning'],
  ['local-log-failed', 'connectedLogFailed']
]
const logComparison = {
  fixtures: [
    ...logStates.map(([, state]) => [settingsFixture, state]),
    [settingsFixture, 'providerLogs'],
    [settingsFixture, 'providerLogsFailed']
  ],
  pairs: logStates.map(([id, state]) => ({
    id,
    design: [shotName(settingsFixture, state), 'logDialog'],
    app: [id, 'logDialog']
  }))
}
const editorFixtures = [
  ['editor-missing-file', 'editorMissingFile'],
  ['editor-system-position', 'editorSystemPosition']
]
const editorPairs = editorFixtures.map(([id, state]) => ({
  id,
  design: [shotName('attachments/attachments', state), 'editorNotice'],
  app: [id, 'editorNotice']
}))
const titleSettingsFixtures = [
  ['title-not-selected', 'titleNotSelected'],
  ['title-selected', 'titleSelected'],
  ['title-endpoint-unavailable', 'titleEndpointUnavailable']
]
const titleSettingsPairs = titleSettingsFixtures.map(([id, state]) => ({
  id,
  design: [shotName(settingsFixture, state), 'titleSettings'],
  app: [id, 'titleSettings']
}))
const settingsStates = [
  ['settings-general', settingsFixture, 'generalNavigation'],
  ['settings-general-narrow', settingsFixture, 'generalNavigation', '-narrow'],
  ['settings-sessions', settingsFixture, 'sessionsNavigation'],
  ['settings-appearance', 'settings/settings-directions', 'groupedAppearance'],
  ['settings-archive', 'settings/settings-directions', 'groupedArchive'],
  ['settings-session-view', settingsFixture, 'pinnedSessionView'],
  ['settings-save-failed', settingsFixture, 'pinnedSaveFailed']
]
const settingsPairs = settingsStates.map(([id, file, state, suffix = '']) => ({
  id,
  design: [`${shotName(file, state)}${suffix}`, 'settingsPage'],
  app: [id, 'settingsPage']
}))

/** Pair id → [design capture, region] and [app capture, region]. */
const providerVersionPairs = [
  {
    id: 'launch-version',
    design: [shotName('session-timeline/plans-and-notices', 'providerVersionWarning'), 'providerNotice'],
    app: ['version-warning', 'providerNotice']
  },
  {
    id: 'settings-provider-version',
    design: [shotName('settings/provider-management', 'unsupported'), 'providerRow'],
    app: ['version-settings', 'providerRow']
  }
]

const providerChecksComparison = {
  fixtures: [
    ['settings/provider-management', 'profileSignedOut'],
    ['settings/provider-management', 'claudeMissing']
  ],
  pairs: [
    {
      id: 'provider-missing',
      design: [shotName('settings/provider-management', 'claudeMissing'), 'missingProviderRow'],
      app: ['provider-missing', 'missingProviderRow']
    },
    {
      id: 'profile-check-failed',
      design: [shotName('settings/provider-management', 'profileSignedOut'), 'profileCheckRow'],
      app: ['profile-check-failed', 'profileCheckRow']
    }
  ]
}

const profileFixtureStates = [
  ['profile-add', 'addAccount'],
  ['profile-save-error', 'profileSaveFailed'],
  ['profile-edit-bound', 'editBoundProfile'],
  ['profile-remove', 'removeAccount'],
  ['provider-remove', 'removeProvider'],
  ['provider-restored', 'setupReady']
]
const providerProfilesComparison = {
  fixtures: profileFixtureStates.map(([, state]) => ['settings/provider-management', state]),
  pairs: profileFixtureStates.map(([id, state]) => ({
    id,
    design: [shotName('settings/provider-management', state), 'profileDialog'],
    app: [id, 'profileDialog']
  }))
}

const restartFixtureStates = [
  ['session-timeline/recovery-notice', 'manual'],
  ['session-timeline/plans-and-notices', 'autoContinueCountdown']
]
const restartPairs = {
  fixtures: restartFixtureStates,
  pairs: restartFixtureStates.map(([file, state], index) => {
    const id = index === 0 ? 'restart-manual' : 'restart-countdown'
    return { id, design: [shotName(file, state), 'restartFixture'], app: [id, 'restartOffer'] }
  })
}

const brokenVersionFixtures = [
  ['composer/composer', 'versionRefused'],
  ['settings/provider-management', 'brokenVersion']
]
const brokenVersionPairs = [
  {
    id: 'broken-version-composer',
    design: [shotName(...brokenVersionFixtures[0]), 'root'],
    app: ['broken-version-composer', 'dock']
  },
  {
    id: 'broken-version-settings',
    design: [shotName(...brokenVersionFixtures[1]), 'providerRow'],
    app: ['broken-version-settings', 'providerRow']
  }
]

const pairs = [
  mcpApprovalPair,
  ...externalToolPairs,
  {
    id: 'sidebar-full',
    design: [shotName('app-shell/app-shell', 'settledSession'), 'sidebar'],
    app: ['sidebar-full', 'sidebar']
  },
  {
    id: 'sidebar-working',
    design: [shotName('session-list/session-row', 'readUnreadAndStates'), 'root'],
    app: ['sidebar-with-working', 'sidebar']
  },
  {
    id: 'sidebar-collapsed-group',
    design: [shotName('session-list/sidebar-views', 'projectGroupFolded'), 'root'],
    app: ['group-collapsed', 'sidebar']
  },
  {
    id: 'tab-menu',
    design: [shotName('session-tabs/session-tab-strip', 'tabActionsMenuOpen'), 'root'],
    app: ['tab-menu', 'window']
  },
  {
    id: 'sidebar-row-menu',
    design: [shotName('session-list/session-menu', 'rowActionsMenuOpen'), 'root'],
    app: ['row-menu', 'sidebar']
  },
  {
    id: 'window-settled',
    design: [shotName('app-shell/app-shell', 'settledSession'), 'root'],
    app: ['sidebar-full', 'window']
  },
  {
    id: 'window-approval',
    design: [shotName('app-shell/app-shell', 'workingWithPendingApproval'), 'root'],
    app: ['approval-pending', 'window']
  },
  {
    id: 'window-new-session',
    design: [shotName('app-shell/app-shell', 'newSession'), 'root'],
    app: ['launch-project', 'window']
  },
  {
    id: 'composer-idle',
    design: [shotName('composer/work-modes', 'codexIdle'), 'root'],
    app: ['settled-folded', 'dock']
  },
  { id: 'composer-working', design: [shotName('composer/composer', 'workingStop'), 'root'], app: ['working', 'dock'] },
  {
    id: 'composer-working-draft',
    design: [shotName('composer/composer', 'codexSessionWorkingDraft'), 'root'],
    app: ['working-draft', 'dock']
  },
  { id: 'composer-stopping', design: [shotName('composer/composer', 'stopping'), 'root'], app: ['stopping', 'dock'] },
  {
    id: 'composer-model-open',
    design: [shotName('composer/composer', 'modelPickerOpen'), 'root'],
    app: ['launch-model-open', 'center']
  },
  {
    id: 'turn-settled-folded',
    design: [shotName('session-timeline/session-turn', 'settledFolded'), 'root'],
    app: ['settled-folded', 'timeline']
  },
  {
    id: 'turn-settled-expanded',
    design: [shotName('session-timeline/session-turn', 'settledUnfolded'), 'root'],
    app: ['settled-expanded', 'timeline']
  },
  {
    id: 'turn-working',
    design: [shotName('session-timeline/session-turn', 'working'), 'root'],
    app: ['working', 'timeline']
  },
  {
    id: 'turn-file-changes',
    design: [shotName('session-timeline/file-change', 'fileChangesFolded'), 'root'],
    app: ['settled-runs-open', 'timeline']
  },
  {
    id: 'turn-runs-open',
    design: [shotName('session-timeline/tool-run', 'openRunWithFailure'), 'root'],
    app: ['settled-runs-open', 'timeline']
  },
  {
    id: 'turn-failed',
    design: [shotName('session-timeline/tool-run', 'unconfirmedOutcome'), 'root'],
    app: ['failed-runs-open', 'timeline']
  },
  {
    id: 'turn-failed-notice',
    design: [shotName('session-timeline/plans-and-notices', 'turnOutcomes'), 'root'],
    app: ['failed-folded', 'timeline']
  },
  {
    id: 'turn-interrupted',
    design: [shotName('session-timeline/plans-and-notices', 'turnOutcomes'), 'root'],
    app: ['interrupted-folded', 'timeline']
  },
  {
    id: 'approval-dock',
    design: [shotName('session-requests/request-timeline', 'pendingInPlaceOfComposer'), 'root'],
    app: ['approval-pending', 'center']
  },
  {
    id: 'approval-details-open',
    design: [shotName('session-requests/approval-card', 'optionDescriptionsInDetails'), 'root'],
    app: ['approval-details-open', 'dock']
  },
  {
    id: 'approval-submitted',
    design: [shotName('session-requests/approval-card', 'sendingAnswer'), 'root'],
    app: ['approval-submitted', 'dock']
  },
  {
    id: 'approval-receipt',
    design: [shotName('session-requests/request-timeline', 'receiptStates'), 'root'],
    app: ['approval-receipt-expanded', 'timeline']
  },
  {
    id: 'launch-folder',
    design: [shotName('new-session/new-session', 'folderWithoutGit'), 'root'],
    app: ['launch-folder', 'center']
  },
  {
    id: 'launch-project',
    design: [shotName('new-session/new-session', 'gitProjectReady'), 'root'],
    app: ['launch-project', 'center']
  },
  {
    id: 'launch-missing',
    design: [shotName('new-session/launch-connection', 'missingCli'), 'root'],
    app: ['launch-missing', 'center']
  },
  {
    id: 'launch-signed-out',
    design: [shotName('new-session/launch-connection', 'signedOut'), 'root'],
    app: ['launch-signed-out', 'center']
  },
  ...providerVersionPairs,
  {
    id: 'status-bar',
    design: [shotName('status-bar/status-bar', 'working'), 'status'],
    app: ['sidebar-with-working', 'status']
  },
  {
    id: 'narrow',
    design: [shotName('app-shell/app-shell', 'settledSession'), 'root'],
    app: ['narrow-settled', 'window']
  }
]
