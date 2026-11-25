/**
 * Holistic "daily-driver" end-to-end journey in the real Tauri desktop app.
 *
 * Exercises 6 product domains in ONE continuous real user session without
 * mocking IPC, skipping restarts, or mutating internal state:
 *   1. Settings & Appearance (live switch to Translucent + Full motion + native opacity check)
 *   2. Session Lifecycle & Codex Provider (real prompt -> working -> completed reply)
 *   3. Workspace Files & Markdown Preview (Source -> Preview -> focus DOM preservation -> tab switch)
 *   4. Workspace Changes & Git (real disk edit -> Refresh changes -> real diff entry)
 *   5. Full Desktop Process Restart & SQLite Durability (appearance + completed Session survive)
 *   6. Zero uncaught frontend errors / unhandled promise rejections throughout the entire session
 *
 * Run via:
 *   pnpm test:suite --journey daily-driver --native
 *   pnpm test:native --holistic --case daily-driver
 */
import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { CodexApp } from './codex-app.mjs'
import {
  armRuntimeErrorTrap,
  assertNoRuntimeErrors,
  configureAppearanceViaSettings,
  restartAndVerifyPersistence,
  sendPromptAndVerifyCompletedReply
} from './steps/session-steps.mjs'
import {
  seedRealisticGitWorkspace,
  verifyFilesAndMarkdownPreviewFlow,
  verifyRealGitEditShowsInChangesPanel
} from './steps/workspace-steps.mjs'

export const HOLISTIC_JOURNEY_RUNNERS = {
  'daily-driver': runDailyDriverJourney
}

async function runDailyDriverJourney({ service, binary, run }) {
  const app = new CodexApp(service, binary, run, 'daily-driver', 'ordinary')
  const phases = []

  await app.run(async () => {
    await armRuntimeErrorTrap(app.browser)

    // Phase 1: Real Git workspace files on disk.
    await seedRealisticGitWorkspace(app.workspace)
    phases.push({ phase: 'seed-git-workspace', status: 'passed' })

    // Phase 2: Settings -> Appearance (real clicks + native window check).
    await configureAppearanceViaSettings(app, { transparency: 'Translucent', motion: 'Full' })
    await assertNoRuntimeErrors(app.browser, 'settings-appearance')
    phases.push({ phase: 'settings-appearance', transparency: 'Translucent', motion: 'Full', status: 'passed' })

    // Phase 3: Real Turn send, working transition, and completed reply.
    const turn = await sendPromptAndVerifyCompletedReply(
      app,
      'Summarize the daily driver workspace architecture notes.'
    )
    await assertNoRuntimeErrors(app.browser, 'turn-send-and-complete')
    phases.push({
      phase: 'turn-send-and-complete',
      sessionId: turn.identity.session,
      replyLength: turn.replyText.length,
      status: 'passed'
    })

    // Phase 4: Side Panel -> Files -> Markdown Source/Preview -> Focus DOM preservation -> Tab churn.
    const markdown = await verifyFilesAndMarkdownPreviewFlow(app, { filePath: 'docs/guide.md' })
    await assertNoRuntimeErrors(app.browser, 'workspace-files-markdown')
    phases.push({ phase: 'workspace-files-markdown', ...markdown, status: 'passed' })

    // Phase 5: Real tracked file edit -> Changes panel refresh -> diff verified.
    const changes = await verifyRealGitEditShowsInChangesPanel(app, { filePath: 'src/app.ts' })
    await assertNoRuntimeErrors(app.browser, 'workspace-git-changes')
    phases.push({ phase: 'workspace-git-changes', ...changes, status: 'passed' })

    // Phase 6: Full desktop process restart & SQLite durability verification.
    const persisted = await restartAndVerifyPersistence(app, {
      expectedSessionId: turn.identity.session,
      expectedTransparency: 'Translucent',
      expectedMotion: 'Full'
    })
    assert.equal(
      persisted.restoredReply,
      turn.replyText,
      'Restored reply after restart matches the exact completed reply saved before restart'
    )
    await assertNoRuntimeErrors(app.browser, 'restart-persistence')
    phases.push({ phase: 'restart-persistence', status: 'passed' })

    app.result.holistic = {
      journey: 'daily-driver',
      evidenceTier: 'native-scripted-provider',
      directStateInjections: 0,
      phases
    }
    app.result.assertions.push(
      'Holistic daily-driver journey verified live Settings (Translucent + Full), real Codex Turn completion, side-panel Markdown Preview with focus DOM preservation, real Git Changes refresh, and full process restart SQLite durability with zero runtime errors.'
    )
  })

  return app.result
}

export async function runHolisticAcceptance({ service, binary, run, only }) {
  await mkdir(run, { recursive: true })
  const available = Object.keys(HOLISTIC_JOURNEY_RUNNERS)
  const selected = only ? [only] : available
  for (const id of selected) {
    if (!HOLISTIC_JOURNEY_RUNNERS[id]) {
      throw new Error(`Unknown holistic journey '${id}'. Available: ${available.join(', ')}`)
    }
  }

  const results = []
  const failures = []
  for (const id of selected) {
    try {
      const outcome = await HOLISTIC_JOURNEY_RUNNERS[id]({ service, binary, run })
      results.push({ id, status: 'passed', result: outcome })
    } catch (error) {
      failures.push(`${id}: ${error.message}`)
      results.push({ id, status: 'failed', error: error.stack ?? error.message })
    } finally {
      await writeFile(
        join(run, 'results.json'),
        JSON.stringify({ status: failures.length ? 'failed' : 'passed', results }, null, 2)
      )
    }
  }

  if (failures.length) throw new Error(`Failed holistic journeys: ${failures.join('; ')}`)
}
