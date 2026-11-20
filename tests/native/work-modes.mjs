import assert from 'node:assert/strict'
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
  const option = app.browser.$(`[role="menuitemradio"]*=${label}`)
  await option.waitForDisplayed()
  await option.click()
  await until(async () => (await trigger.getAttribute('aria-label')).includes(label), `selected ${label}`)
}
export async function planning(app, on) {
  const toggle = app.browser.$('button[aria-pressed]=Plan')
  await toggle.waitForDisplayed()
  if ((await toggle.getAttribute('aria-pressed')) !== String(on)) await toggle.click()
  await until(async () => (await toggle.getAttribute('aria-pressed')) === String(on), 'Plan selection applied')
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
async function planCard(app, expected) {
  const plan = app.browser.$('[data-slot="plan-card"]')
  await until(
    async () => (await plan.isDisplayed()) && (await plan.getText()).includes(expected),
    'durable plan card',
    30000
  )
  const text = await plan.getText()
  assert.ok(text.replace(/^Plan\s*/, '').trim(), 'plan content is not empty')
  assert.ok(
    inspect(app).history.sessions[0].items.some((item) => item.kind === 'plan' && item.text.trim()),
    'plan content is persisted'
  )
  await app.capture('plan')
}
async function askAmber(app) {
  const question = app.browser.$('[data-question-request]')
  const appeared = await until(
    async () => {
      if (await question.isDisplayed()) return 'question'
      const all = await app.browser.$$('[data-turn-status]')
      if (
        all.length &&
        ['completed', 'failed', 'interrupted'].includes(await all.at(-1).getAttribute('data-turn-status'))
      )
        return 'terminal'
      return false
    },
    'native Amber question',
    180000
  )
  assert.equal(appeared, 'question', await app.browser.$('body').getText())
  await app.capture('question')
  const questionId = await question.getAttribute('data-question-request')
  await question.$('[role="radio"]*=Amber').click()
  await question.$('button=Submit').click()
  await until(
    async () => !(await app.browser.$(`[data-question-request=${JSON.stringify(questionId)}]`).isExisting()),
    'answered question closes',
    30000
  )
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
    [`${provider}Plan`, 'fixture-plan-selected'],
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
  const work = wire.filter(
    (r) =>
      r.direction === 'spawn' && r.message.args.includes('--permission-mode') && !r.message.args.includes('--tools')
  )
  assert.equal(work.length, expectedModes.length, 'one native Claude work process per Turn')
  for (const [i, mode] of expectedModes.entries()) {
    const args = work[i].message.args
    assert.equal(args[args.indexOf('--permission-mode') + 1], mode)
    if (i) assert.equal(args[args.indexOf('--resume') + 1], native)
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
  assert.equal(threadRequests.length, expectedModes.length)
  for (const [i, mode] of expectedModes.entries()) {
    const p = requests[i].message.params
    assert.equal(p.collaborationMode.mode, mode.plan ? 'plan' : 'default')
    assert.equal(p.approvalPolicy, mode.approval)
    assert.equal(p.sandboxPolicy.type, mode.sandbox)
    if (i) assert.equal(threadRequests[i].message.params.threadId, native)
  }
  const acks = wire.filter((r) => r.direction === 'in' && r.message.method === 'thread/settings/updated')
  assert.ok(acks.length, 'effective settings acknowledgements observed')
  for (const [i, mode] of expectedModes.entries()) {
    const requestIndex = wire.indexOf(requests[i])
    const end = i + 1 < requests.length ? wire.indexOf(requests[i + 1]) : wire.length
    const ack = wire
      .slice(requestIndex + 1, end)
      .find((r) => r.direction === 'in' && r.message.method === 'thread/settings/updated')
    if (!ack) {
      assert.equal(threadRequests[i].message.method, 'thread/resume')
      const resumed = wire
        .slice(wire.indexOf(threadRequests[i]) + 1, requestIndex)
        .find((r) => r.direction === 'in' && r.message.id === threadRequests[i].message.id)?.message.result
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
      ? new ClaudeApp(service, binary, run, id, 'exit-plan', live)
      : new CodexApp(service, binary, run, id, 'modes-ordinary', live)
    try {
      await app.run(async () => {
        await app.setup()
        const initial = claude ? 'Manual' : 'Read only'
        const initialId = claude ? 'manual' : 'read-only'
        await chooseMode(app, initial)
        if (!live) {
          const toggle = app.browser.$('button[aria-pressed]=Plan')
          for (const pressed of ['true', 'false']) {
            await app.browser.keys(['Meta', 'Shift', 'p'])
            await until(async () => (await toggle.getAttribute('aria-pressed')) === pressed, 'Plan shortcut applied')
          }
          app.result.assertions.push('Native Plan shortcut configures and clears next-message Plan mode')
        }
        await planning(app, true)
        await modeAppearance(app, 'plan-selected')
        await app.browser.$('button[aria-label^="Permissions:"]').click()
        await app.browser.keys('ArrowDown')
        await modeAppearance(app, 'mode-menu')
        await app.browser.keys('Escape')
        if (live) {
          await app.send(
            'Before planning, use your native question tool to ask exactly "Which color?" with options Amber and Blue. Wait for my answer; do not infer it. All file decisions are already fixed: the plan is to create mode-result.txt in this workspace with exactly "SPHYRNA mode test" followed by one newline. The color question tests the interaction and does not change those file requirements. After that one answer, ask no additional questions and produce your complete native proposed plan artifact. If you have an ExitPlanMode tool, submit the full Markdown plan with it. Do not implement the plan or write workspace files during this turn. No network, subagents or unrelated actions.'
          )
          await askAmber(app)
        } else await app.send('Produce the fixture plan.')
        await waitTurn(app, 1)
        assert.equal(
          await app.browser.$('[data-slot="turn-bar"]').getAttribute('aria-expanded'),
          'false',
          'settled Turn is folded'
        )
        await planCard(app, live ? 'Plan' : claude ? 'Inspect files' : 'Authoritative plan')
        const saved = inspect(app).history.sessions[0]
        const native = saved.providerConversationReference
        assert.ok(native, 'native conversation identity persisted')
        assert.deepEqual(modesInStore(app)[0], { runtimeMode: initialId, interactionMode: 'plan' })
        const before = (await nativeTurns(app, claude)).length
        await app.close()
        if (claude && !live) app.environment.SPHYRNA_CLAUDE_SCENARIO = 'text'
        await app.open()
        await app.selectSession(saved.id)
        for (const bar of await app.browser.$$('[data-slot="turn-bar"][aria-expanded="true"]')) await bar.click()
        assert.equal((await nativeTurns(app, claude)).length, before, 'opening history creates no model Turn')
        await planCard(app, live ? 'Plan' : claude ? 'Inspect files' : 'Authoritative plan')
        await planning(app, false)
        const accepted = live ? 'Accept edits' : 'Full access'
        await chooseMode(app, accepted)
        if (live) {
          await app.send(
            'Implement the plan by creating exactly mode-result.txt with the exact contents "SPHYRNA mode test" followed by one newline. Use the normal file writing tool, no shell, no other files, services or subagents.'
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
          { runtimeMode: initialId, interactionMode: 'plan' },
          ...(live ? [{ runtimeMode: claude ? 'accept-edits' : 'workspace-write', interactionMode: 'default' }] : []),
          { runtimeMode: 'full-access', interactionMode: 'default' }
        ]
        assert.deepEqual(modesInStore(app), expected, 'past Turns retain exact accepted modes')
        assert.equal(inspect(app).history.sessions[0].providerConversationReference, native)
        const wire = await app.records()
        if (live && claude) {
          const question = wire.find(
            (r) => r.direction === 'in' && r.message.request?.tool_name === 'AskUserQuestion'
          )?.message
          assert.ok(question, 'native AskUserQuestion observed')
          const response = wire.find(
            (r) => r.direction === 'out' && r.message.response?.request_id === question.request_id
          )?.message
          assert.equal(response?.response?.response?.updatedInput?.answers?.['Which color?'], 'Amber')
        } else if (live) {
          const question = wire.find(
            (r) => r.direction === 'in' && r.message.method === 'item/tool/requestUserInput'
          )?.message
          assert.ok(question, 'native Codex question observed')
          const answer = wire.find(
            (r) => r.direction === 'out' && r.message.id === question.id && r.message.result?.answers
          )?.message
          assert.ok(
            Object.values(answer?.result?.answers ?? {}).some((value) => value.answers?.includes('Amber')),
            'Amber returned to the matching request'
          )
        }
        if (claude)
          checkClaudeWire(
            wire,
            live ? ['plan', 'acceptEdits', 'bypassPermissions'] : ['plan', 'bypassPermissions'],
            native
          )
        else
          checkCodexWire(
            wire,
            [
              { plan: true, approval: 'on-request', sandbox: 'readOnly' },
              ...(live ? [{ plan: false, approval: 'on-request', sandbox: 'workspaceWrite' }] : []),
              { plan: false, approval: 'never', sandbox: 'dangerFullAccess' }
            ],
            native
          )
        await captureStore(app, 'mode-store')
        await captureFixtures(app)
        app.result.assertions.push(
          'Native UI changes per-Turn modes; Plan survives restart; same conversation resumes; exact persisted modes and effective provider settings verified'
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
