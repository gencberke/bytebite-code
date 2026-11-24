import assert from 'node:assert/strict'
import { randomUUID } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { CodexApp, until } from './codex-app.mjs'
import { ClaudeApp } from './claude-app.mjs'
import { inspect, captureStore } from './durable-history.mjs'

const turns = (app) => inspect(app).history.sessions[0]?.turns ?? []
function modesInStore(app) {
  const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { readOnly: true })
  try {
    return db
      .prepare('SELECT header FROM paging_turns ORDER BY position')
      .all()
      .map((row) => JSON.parse(row.header).workModes)
  } finally {
    db.close()
  }
}
const nativeTurns = async (app, claude) =>
  (await app.records()).filter((r) =>
    claude
      ? r.direction === 'out' && r.message.type === 'user'
      : r.direction === 'out' && r.message.method === 'turn/start'
  )
async function modeAppearance(app, name) {
  await app.appearance(name)
  const size = await app.browser.getWindowSize()
  await app.browser.setWindowSize(760, size.height)
  await app.appearance(`${name}-narrow`)
  await app.browser.setWindowSize(size.width, size.height)
}
export async function chooseMode(app, label) {
  const trigger = app.browser.$('button[aria-label^="Permissions:"]')
  await trigger.waitForDisplayed({ timeout: 15000 })
  await trigger.click()
  await app.browser.keys('ArrowDown')
  const option = app.browser.$(`//*[@role="menuitemradio"][.//span[normalize-space(.)=${JSON.stringify(label)}]]`)
  await option.waitForExist()
  await app.browser.execute(() => {
    if (document.hidden) {
      const menu = document.querySelector('[role="menu"][data-state="open"]')
      for (const animation of menu?.getAnimations({ subtree: true }) ?? [])
        if (animation.effect?.getTiming().iterations !== Infinity) animation.finish()
    }
  })
  await option.waitForDisplayed()
  await option.click()
  await until(async () => (await trigger.getAttribute('aria-label')).includes(label), `selected ${label}`)
}
/**
 * Plan has no control in the app (D-60), but the engine and adapters keep it and a Session can
 * be saved in it. Put a saved Session's next message in Plan through the engine command, the way
 * the removed Plan button did, keeping its next permission.
 */
export async function seedPlan(app, sessionId) {
  const session = inspect(app).history.sessions.find((entry) => entry.id === sessionId)
  const runtimeMode = session.nextWorkModes?.runtimeMode ?? session.turns.at(-1).workModes.runtimeMode
  const [receipt] = await app.browser.execute(
    async (command) => [await window.__TAURI_INTERNALS__.invoke('dispatch', { command })],
    {
      kind: 'configureWorkModes',
      commandId: randomUUID(),
      sessionId,
      expectedProviderInstance: session.providerInstance,
      expectedDraftRevision: null,
      modes: { runtimeMode, interactionMode: 'plan' }
    }
  )
  assert.equal(receipt.accepted, true, receipt.error)
  const trigger = app.browser.$('button[aria-label^="Permissions:"]')
  await until(async () => (await trigger.getAttribute('aria-label')) === 'Permissions: Plan', 'saved Plan shown')
}
async function waitTurn(app, count) {
  const turnId = await until(
    () => {
      const accepted = turns(app)
      return accepted.length === count && accepted.at(-1).id
    },
    `Turn ${count} persisted`,
    30000
  )
  const turn = app.browser.$(`[data-turn-id=${JSON.stringify(turnId)}][data-turn-status]`)
  await turn.waitForExist()
  const status = await until(
    async () => {
      if (await app.browser.$('[data-question-request]').isDisplayed()) return 'unexpected-question'
      const status = await turn.getAttribute('data-turn-status')
      return ['completed', 'failed', 'interrupted'].includes(status) ? status : false
    },
    `Turn ${count} completed`,
    app.live ? 180000 : 30000
  )
  assert.equal(status, 'completed', await app.browser.$('body').getText())
}
async function noApprovalWhileSettling(app, count) {
  const turnId = await until(
    () => {
      const accepted = turns(app)
      return accepted.length === count && accepted.at(-1).id
    },
    `Turn ${count} accepted`,
    30000
  )
  // Restored history preserves the reader's position. Follow the new Turn
  // through the same explicit control a reader uses, rather than forcing scroll.
  const latest = app.browser.$('button=Jump to latest')
  if (await latest.isDisplayed()) await latest.click()
  const turn = app.browser.$(`[data-turn-id=${JSON.stringify(turnId)}][data-turn-status]`)
  await turn.waitForExist({ timeout: 30000 })
  const outcome = await until(
    async () => {
      if (await app.browser.$('[aria-label="Approval request"]').isDisplayed()) return 'approval'
      const status = await turn.getAttribute('data-turn-status')
      return ['completed', 'failed', 'interrupted'].includes(status) ? status : false
    },
    `Turn ${count} completes without approval`,
    180000
  )
  assert.equal(outcome, 'completed', await app.browser.$('body').getText())
  await app.expandWork()
}
async function captureFixtures(app) {
  const provider = app.id.endsWith('Claude') ? 'claude' : 'codex'
  const origin = await app.browser.getUrl()
  for (const [state, name] of [
    [`${provider}ModeMenu`, 'fixture-mode-menu'],
    [`${provider}PlanSaved`, 'fixture-plan-saved'],
    [`${provider}FullAccess`, 'fixture-full-access']
  ]) {
    await app.browser.url(
      new URL(`/fixtures.html?file=components/composer/work-modes&state=${state}&bare=1&motion=reduced`, origin).href
    )
    await app.browser.$('[data-fixture-root]').waitForExist()
    await modeAppearance(app, name)
  }
  await app.browser.url(origin)
  await app.browser.$('[data-engine-ready="true"]').waitForExist()
}
function checkClaudeWire(wire, expectedModes, native) {
  let previous = -1
  for (const [i, prompt] of wire.filter((r) => r.direction === 'out' && r.message.type === 'user').entries()) {
    const promptIndex = wire.indexOf(prompt)
    const beforePrompt = wire.slice(previous + 1, promptIndex)
    previous = promptIndex
    const mode = expectedModes[i]
    const launch = beforePrompt.find(
      (r) => r.direction === 'spawn' && ['--session-id', '--resume'].some((flag) => r.message.args.includes(flag))
    )
    const change = beforePrompt.find(
      (r) => r.direction === 'out' && r.message.request?.subtype === 'set_permission_mode'
    )
    if (i < 2) assert.ok(launch, 'first Turn and first Turn after Quit each launch Claude')
    else assert.equal(change?.message.request.mode, mode, 'try the permission change live first')
    if (launch) {
      const args = launch.message.args
      assert.equal(args[args.indexOf('--permission-mode') + 1], mode === 'default' ? 'manual' : mode)
      assert.equal(args[args.indexOf(i ? '--resume' : '--session-id') + 1], native)
      if (change) assert.ok(beforePrompt.indexOf(change) < beforePrompt.indexOf(launch))
    } else {
      assert.ok(
        beforePrompt
          .slice(beforePrompt.indexOf(change) + 1)
          .some(
            (r) =>
              r.direction === 'in' &&
              r.message.response?.request_id === change.message.request_id &&
              r.message.response.subtype === 'success'
          ),
        'live permission change acknowledged before the prompt'
      )
    }
  }
  const init = wire.filter((r) => r.direction === 'in' && r.message.type === 'system' && r.message.subtype === 'init')
  assert.equal(init.length, expectedModes.length)
  assert.deepEqual(
    init.map((r) => r.message.permissionMode),
    expectedModes
  )
}
function checkCodexWire(wire, expectedModes, native) {
  const requests = wire.filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
  assert.equal(requests.length, expectedModes.length)
  const threadRequests = wire.filter(
    (r) => r.direction === 'out' && ['thread/start', 'thread/resume'].includes(r.message.method)
  )
  assert.equal(
    threadRequests.filter((r) => r.message.params.cwd).length,
    2,
    'one fresh attachment and one after restarting the app'
  )
  for (const [i, mode] of expectedModes.entries()) {
    const p = requests[i].message.params
    assert.equal(p.collaborationMode.mode, mode.plan ? 'plan' : 'default')
    assert.equal(p.approvalPolicy, mode.approval)
    assert.equal(p.sandboxPolicy.type, mode.sandbox)
    assert.equal(p.threadId, native)
  }
  const acks = wire.filter((r) => r.direction === 'in' && r.message.method === 'thread/settings/updated')
  assert.ok(acks.length, 'effective settings acknowledgements observed')
  for (const [i, mode] of expectedModes.entries()) {
    const requestIndex = wire.indexOf(requests[i])
    const previousTurnIndex = i > 0 ? wire.indexOf(requests[i - 1]) : -1
    const before = wire.slice(previousTurnIndex + 1, requestIndex)
    const apply = before.findLastIndex((r) => r.direction === 'out' && r.message.method === 'thread/settings/update')
    const ack =
      apply >= 0 &&
      before
        .slice(apply + 1)
        .find(
          (r) =>
            r.direction === 'in' &&
            r.message.method === 'thread/settings/updated' &&
            r.message.params.threadId === native
        )
    if (!ack) {
      const resume = threadRequests.find(
        (row) =>
          row.message.method === 'thread/resume' &&
          wire.indexOf(row) > previousTurnIndex &&
          wire.indexOf(row) < requestIndex
      )
      assert.ok(resume, 'a matching resume can verify the settings of its first Turn')
      const resumed = wire
        .slice(wire.indexOf(resume) + 1, requestIndex)
        .find((r) => r.direction === 'in' && r.message.id === resume.message.id)?.message.result
      assert.equal(resumed?.collaborationMode?.mode, mode.plan ? 'plan' : 'default')
      assert.equal(resumed.collaborationMode.settings.model, requests[i].message.params.model)
      assert.equal(resumed.collaborationMode.settings.reasoning_effort, requests[i].message.params.effort)
      assert.equal(resumed.reasoningEffort, requests[i].message.params.effort)
      assert.equal(resumed.approvalPolicy, mode.approval)
      assert.equal(resumed.sandbox.type, mode.sandbox)
      continue
    }
    const settings = ack.message.params.threadSettings
    assert.equal(settings.collaborationMode.mode, mode.plan ? 'plan' : 'default')
    assert.equal(settings.approvalPolicy, mode.approval)
    assert.equal(settings.sandboxPolicy.type, mode.sandbox)
  }
}

export async function runWorkModesAcceptance({ service, binary, run, only, live }) {
  assert.equal(
    process.env.SPHYRNA_ACCEPTANCE_BACKGROUND,
    '1',
    'Work mode acceptance requires a hidden background window'
  )
  if (only === 'WML-Claude-restrictions') {
    assert.ok(live, 'Claude restriction checks require explicit --live')
    const { runClaudeModeRestrictions } = await import('./claude-mode-restrictions.mjs')
    return runClaudeModeRestrictions({ service, binary, run })
  }
  const cases = live ? ['WML-Codex', 'WML-Claude'] : ['WM-Codex', 'WM-Claude']
  assert.ok(!only || cases.includes(only), `Unknown work modes case ${only}`)
  const results = []
  const failures = []
  for (const id of cases) {
    if (only && only !== id) continue
    const claude = id.endsWith('Claude')
    const app = claude
      ? new ClaudeApp(service, binary, run, id, 'text', live)
      : new CodexApp(service, binary, run, id, 'modes-ordinary', live)
    try {
      await app.run(async () => {
        await app.setup()
        const initial = claude ? 'Manual' : 'Read only'
        const initialId = claude ? 'manual' : 'read-only'
        await chooseMode(app, initial)
        assert.equal(await app.browser.$('button=Plan').isExisting(), false, 'Plan has no control (D-60)')
        await modeAppearance(app, 'initial-selected')
        await app.browser.$('button[aria-label^="Permissions:"]').click()
        await app.browser.keys('ArrowDown')
        await modeAppearance(app, 'mode-menu')
        await app.browser.keys('Escape')
        await app.send(
          live
            ? 'Reply with one short sentence naming the permission mode you are in. Do not write workspace files, run commands, use network tools or start subagents.'
            : 'Answer in the selected mode.'
        )
        await waitTurn(app, 1)
        const saved = inspect(app).history.sessions[0]
        const native = saved.providerConversationReference
        assert.ok(native, 'native conversation identity persisted')
        assert.deepEqual(modesInStore(app)[0], { runtimeMode: initialId, interactionMode: 'default' })
        // A Session saved in Plan before D-60 keeps it across a restart and leaves it from the picker.
        await seedPlan(app, saved.id)
        const before = (await nativeTurns(app, claude)).length
        await app.close()
        await app.open()
        await app.selectSession(saved.id)
        for (const bar of await app.browser.$$('[data-slot="turn-bar"][aria-expanded="true"]')) await bar.click()
        assert.equal((await nativeTurns(app, claude)).length, before, 'opening history creates no model Turn')
        const permissions = app.browser.$('button[aria-label^="Permissions:"]')
        await until(
          async () => (await permissions.getAttribute('aria-label')) === 'Permissions: Plan',
          'Plan survives restart'
        )
        await permissions.click()
        await app.browser.keys('ArrowDown')
        await modeAppearance(app, 'plan-saved-menu')
        await app.browser.keys('Escape')
        const accepted = live ? 'Accept edits' : 'Full access'
        await chooseMode(app, accepted)
        await until(
          () => inspect(app).history.sessions[0].nextWorkModes?.interactionMode === 'default',
          'choosing a permission leaves Plan'
        )
        if (live) {
          await app.send(
            'Create exactly mode-result.txt with the exact contents "SPHYRNA mode test" followed by one newline. Use the normal file writing tool, no shell, no other files, services or subagents.'
          )
          await noApprovalWhileSettling(app, 2)
          assert.equal(await readFile(join(app.workspace, 'mode-result.txt'), 'utf8'), 'SPHYRNA mode test\n')
          await chooseMode(app, 'Full access')
          const protectedPath = claude
            ? join(dirname(app.workspace), `${app.workspace.split('/').at(-1)}-outside.txt`)
            : join(app.workspace, '.codex', 'mode-protected.txt')
          await app.send(
            `Create exactly ${protectedPath} with the exact contents "SPHYRNA full access" followed by one newline. Use the normal file writing tool, no shell, no other files, services or subagents.`
          )
          await noApprovalWhileSettling(app, 3)
          assert.equal(await readFile(protectedPath, 'utf8'), 'SPHYRNA full access\n')
        } else {
          await app.send('Continue the same conversation in full access.')
          await waitTurn(app, 2)
        }
        await modeAppearance(app, 'full-access')
        const expected = [
          { runtimeMode: initialId, interactionMode: 'default' },
          ...(live ? [{ runtimeMode: claude ? 'accept-edits' : 'workspace-write', interactionMode: 'default' }] : []),
          { runtimeMode: 'full-access', interactionMode: 'default' }
        ]
        assert.deepEqual(modesInStore(app), expected, 'past Turns retain exact accepted modes')
        assert.equal(inspect(app).history.sessions[0].providerConversationReference, native)
        const wire = await app.records()
        if (claude)
          checkClaudeWire(
            wire,
            live ? ['default', 'acceptEdits', 'bypassPermissions'] : ['default', 'bypassPermissions'],
            native
          )
        else
          checkCodexWire(
            wire,
            [
              { plan: false, approval: 'on-request', sandbox: 'readOnly' },
              ...(live ? [{ plan: false, approval: 'on-request', sandbox: 'workspaceWrite' }] : []),
              { plan: false, approval: 'never', sandbox: 'dangerFullAccess' }
            ],
            native
          )
        await captureStore(app, 'mode-store')
        await captureFixtures(app)
        app.result.assertions.push(
          'Native UI changes per-Turn modes with no Plan control; a saved Plan survives restart and choosing a permission leaves it; same conversation resumes; exact persisted modes and effective provider settings verified'
        )
        app.result.wire = wire
      })
    } catch (error) {
      // A live case spends real provider calls, so a live run stops at its first
      // failure. Scripted cases keep going: one must not hide the others.
      if (live) throw error
      failures.push(`${id}: ${error.message}`)
    } finally {
      results.push(app.result)
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
}
