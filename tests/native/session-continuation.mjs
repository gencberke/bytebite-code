import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { CodexApp, until, alive, jsonLines } from './codex-app.mjs'
import { inspect, passiveStartup } from './durable-history.mjs'

async function dispatch(app, command) {
  // The embedded driver treats a top-level `error` field as its own transport error.
  const [receipt] = await app.browser.execute(
    async (value) => [await window.__TAURI_INTERNALS__.invoke('dispatch', { command: value })],
    command
  )
  return receipt
}
async function journal(app) {
  return jsonLines(join(app.control, 'peer.jsonl'))
}
async function follow(app, text, count) {
  await until(
    async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
    'follow-up composer ready'
  )
  await app.browser.$('textarea[aria-label="Message"]').setValue(text)
  await app.browser.$('button[aria-label="Send"]').click()
  await until(async () => (await app.browser.$$('[data-turn-status]')).length === count, `${count} visible Turns`)
}
/**
 * A reopened Session mounts only its latest Turns and keeps the reader's place,
 * so a count of mounted Turns says nothing about a new one. Wait for the stored
 * Turn itself, visiting it through the reader's own control when it is offered.
 */
async function sendAfterReopen(app, text, count) {
  await until(
    async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
    'follow-up composer ready'
  )
  await app.browser.$('textarea[aria-label="Message"]').setValue(text)
  await until(async () => await app.browser.$('button[aria-label="Send"]').isEnabled(), 'Send enabled')
  await app.browser.$('button[aria-label="Send"]').click()
  await until(async () => inspect(app).history.sessions[0].turns.length === count, `Turn ${count} saved`)
  const turn = inspect(app).history.sessions[0].turns.at(-1)
  const latest = app.browser.$('button=Jump to latest')
  if (await latest.isDisplayed()) await latest.click()
  await until(async () => {
    const shown = await app.browser.$$('[data-turn-id]')
    return shown.length > 0 && (await shown.at(-1).getAttribute('data-turn-id')) === turn.id
  }, `Turn ${count} is the last one shown`)
}
async function lastState(app, state) {
  const actual = await until(
    async () => {
      const turns = await app.browser.$$('[data-turn-status]')
      if (!turns.length) return undefined
      const value = await turns.at(-1).getAttribute('data-turn-status')
      return value === state || ['completed', 'interrupted', 'failed'].includes(value) ? value : undefined
    },
    `last Turn ${state}`,
    app.live ? 180000 : 15000
  )
  assert.equal(
    actual,
    state,
    `Unexpected Turn outcome: ${(await app.browser.$$('[role="alert"]').map((alert) => alert.getText())).join(' | ')}`
  )
}
async function first(app) {
  await app.setup()
  await app.send('First message in the durable conversation')
  await app.partial()
  const message = app.browser.$('textarea[aria-label="Message"]')
  await message.setValue('Draft while working')
  assert.equal(await app.browser.$('button[aria-label="Send"]').isExisting(), false)
  assert.ok(await app.browser.$('[data-slot="work-control"]').$('button=Stop').isDisplayed())
  assert.ok(await app.browser.$('button[aria-label="Queue"]').isEnabled())
  await message.clearValue()
  if (app.id === 'T1') {
    const id = (await app.identity()).session
    const receipt = await dispatch(app, {
      kind: 'sendMessage',
      commandId: 'T1-active-send',
      sessionId: id,
      text: 'must be refused'
    })
    assert.equal(receipt.accepted, false)
  }
  await app.gate('continue')
  await app.terminal('completed')
  const value = inspect(app).history.sessions[0]
  assert.ok(value.providerConversationReference)
  return value
}
async function saved(app, name) {
  const value = inspect(app)
  await writeFile(join(app.output, `${name}.json`), JSON.stringify(value, null, 2))
  return value
}

export async function runContinuationAcceptance({ service, binary, run, only, live = false }) {
  await mkdir(run, { recursive: true })
  const results = []
  const failures = []
  const scenario = async (id, script, body, prepare) => {
    if (only && only !== id) return
    const app = new CodexApp(service, binary, run, id, script, live)
    try {
      await prepare?.(app)
      await app.run(body)
    } catch (error) {
      // Keep going: one failing case must not hide the state of the others.
      failures.push(`${id}: ${error.message}`)
    } finally {
      results.push(app.result)
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  if (!live) {
    await scenario('T1', 'ordinary', async (app) => {
      const original = await first(app)
      // The executable can change after setup: preflight must inspect it again before a Turn.
      await app.gate('untested-version')
      const beforeChange = await journal(app)
      const beforeHistory = inspect(app).history.sessions[0]
      const message = app.browser.$('textarea[aria-label="Message"]')
      await message.setValue('A follow-up message')
      await app.browser.$('button[aria-label="Send"]').click()
      await app.browser.$('[data-slot="version-warning"]').waitForDisplayed()
      assert.deepEqual(inspect(app).history.sessions[0], beforeHistory)
      assert.equal(await message.getValue(), 'A follow-up message')
      assert.deepEqual(await journal(app), beforeChange)
      await app.browser.$('button=Use this version for this app run').click()
      await until(async () => await app.browser.$('button[aria-label="Send"]').isEnabled(), 'version acknowledged')
      await app.browser.$('button[aria-label="Send"]').click()
      await until(async () => (await app.browser.$$('[data-turn-status]')).length === 2, 'two visible Turns')
      await lastState(app, 'completed')
      const updated = (await saved(app, 'two-turns')).history.sessions[0]
      assert.equal(updated.id, original.id)
      assert.equal(updated.turns[0].id, original.turns[0].id)
      assert.notEqual(updated.turns[1].id, original.turns[0].id)
      const log = await journal(app)
      assert.equal(log.filter((r) => r.stage === 'conversation-started').length, 1)
      const resumes = log.filter((r) => r.stage === 'conversation-resume')
      assert.equal(resumes.length, 1)
      assert.equal(resumes[0].value.id, original.providerConversationReference)
      assert.equal(log.filter((r) => r.stage === 'turn-started').length, 2)
      app.result.assertions.push(
        'A second visible Turn resumes the same durable provider conversation without creating another'
      )
      await app.capture('two-turns')
    })
    await scenario('T2', 'approval-command', async (app) => {
      await app.setup()
      await app.send('First Turn with approval')
      await app.approval()
      await app.choose('Allow once')
      await app.gate('resolution')
      await app.terminal('completed')
      const original = inspect(app).history.sessions[0]
      const firstRequest = original.requests[0]
      assert.ok(original.providerConversationReference)
      await app.close()
      const before = await app.records()
      const probesBeforeMissing = await jsonLines(join(app.control, 'version-probes.jsonl'))
      app.executable = join(app.output, 'missing-codex')
      await app.open()
      await app.selectSession(original.id)
      assert.equal(await app.state(), 'completed')
      assert.deepEqual(await app.records(), before)
      assert.deepEqual(await jsonLines(join(app.control, 'version-probes.jsonl')), probesBeforeMissing)
      await app.close()
      app.executable = app.scriptedExecutable
      const workingBefore = await app.records()
      const probesBeforeWorking = await jsonLines(join(app.control, 'version-probes.jsonl'))
      await app.open()
      const checked = await passiveStartup(app, workingBefore)
      const journalBefore = await journal(app)
      const checkedProbes = await jsonLines(join(app.control, 'version-probes.jsonl'))
      assert.deepEqual(checkedProbes.slice(0, probesBeforeWorking.length), probesBeforeWorking)
      assert.equal(checkedProbes.length, probesBeforeWorking.length + 1, 'one startup version probe')
      await app.selectSession(original.id)
      assert.deepEqual(await app.records(), checked)
      assert.deepEqual(await journal(app), journalBefore)
      assert.deepEqual(await jsonLines(join(app.control, 'version-probes.jsonl')), checkedProbes)
      await follow(app, 'Continue after relaunch', 2)
      await until(async () => inspect(app).history.sessions[0].requests.length === 2, 'fresh follow-up approval')
      assert.equal((await journal(app)).filter((r) => r.stage === 'answer').length, 1)
      await app.choose('Allow once')
      await lastState(app, 'completed')
      assert.deepEqual(inspect(app).history.sessions[0].requests[0], firstRequest)
      const log = await journal(app)
      assert.equal(log.filter((r) => r.stage === 'conversation-started').length, 1)
      assert.equal(log.filter((r) => r.stage === 'conversation-resume').length, 1)
      assert.equal(log.filter((r) => r.stage === 'turn-started').length, 2)
      assert.equal(log.filter((r) => r.stage === 'answer').length, 2)
      app.result.assertions.push(
        'Startup checks passively; history selection makes no additional provider contact and an explicit follow-up resumes the original conversation'
      )
    })
    await scenario(
      'T3',
      'ordinary',
      async (app) => {
        const checked = await passiveStartup(app, [])
        const old = inspect(app).history.sessions[0]
        await app.selectSession(old.id)
        const message = app.browser.$('textarea[aria-label="Message"]')
        assert.equal(await message.getProperty('readOnly'), true)
        assert.match(await message.getAttribute('placeholder'), /cannot|continue|new session/i)
        assert.deepEqual(await app.records(), checked)
        assert.equal(
          (
            await dispatch(app, {
              kind: 'sendMessage',
              commandId: 'T3-migrated-send',
              sessionId: old.id,
              text: 'must be refused'
            })
          ).accepted,
          false
        )
        assert.deepEqual(await app.records(), checked, 'read-only Session refusal starts no provider work')
        await app.newSession()
        await app.setup()
        await app.gate('start-failure')
        await app.send('First Turn without confirmation')
        await lastState(app, 'failed')
        const failed = inspect(app).history.sessions.find((s) => s.id !== old.id)
        assert.equal(failed.providerConversationReference, null)
        assert.equal(
          (
            await dispatch(app, {
              kind: 'sendMessage',
              commandId: 'T3-unconfirmed-send',
              sessionId: failed.id,
              text: 'must be refused'
            })
          ).accepted,
          false
        )
        assert.equal(await message.getProperty('readOnly'), true)
        assert.match(await message.getAttribute('placeholder'), /cannot|continue|new session/i)
        assert.equal((await journal(app)).filter((r) => r.stage === 'turn-started').length, 0)
        app.result.assertions.push(
          'Migrated history and an unconfirmed first Turn are read-only without starting provider work'
        )
      },
      async (app) => {
        await mkdir(app.dataDir, { recursive: true })
        const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'))
        try {
          db.exec(await readFile('tests/fixtures/session-foundation/completed-v1.sql', 'utf8'))
        } finally {
          db.close()
        }
      }
    )
    await scenario('T4', 'ordinary', async (app) => {
      const original = await first(app)
      await app.gate('resume-missing')
      await follow(app, 'Missing conversation', 2)
      await lastState(app, 'failed')
      let value = (await saved(app, 'missing-conversation')).history.sessions[0]
      assert.equal(value.providerConversationReference, original.providerConversationReference)
      assert.match(value.turns[1].error, /conversation|history|rollout/i)
      assert.ok(value.items.some((item) => item.text === 'Missing conversation'))
      await rm(join(app.control, 'resume-missing'))
      await app.gate('resume-mismatch')
      await follow(app, 'Policy mismatch', 3)
      await lastState(app, 'failed')
      value = (await saved(app, 'policy-mismatch')).history.sessions[0]
      assert.match(value.turns[2].error, /policy|enforcement|conflict/i)
      assert.ok(value.items.some((item) => item.text === 'Policy mismatch'))
      await rm(join(app.control, 'resume-mismatch'))
      await follow(app, 'Retry after failures', 4)
      await lastState(app, 'completed')
      const log = await journal(app)
      assert.equal(log.filter((r) => r.stage === 'conversation-started').length, 1)
      assert.equal(log.filter((r) => r.stage === 'turn-started').length, 2)
      await app.close()
      app.executable = join(app.output, 'missing-codex')
      await app.open()
      await app.selectSession(original.id)
      await sendAfterReopen(app, 'Provider unavailable', 5)
      await lastState(app, 'failed')
      value = inspect(app).history.sessions[0]
      assert.match(value.turns[4].error, /codex|provider|executable/i)
      assert.ok(value.items.some((item) => item.text === 'Provider unavailable'))
      await rm(app.workspace, { recursive: true })
      await app.browser.$('textarea[aria-label="Message"]').setValue('Missing workspace')
      await app.browser.$('button[aria-label="Send"]').click()
      await until(
        async () =>
          (await app.browser.$$('[role="alert"]').map((alert) => alert.getText())).some(
            (text) => text.includes(app.workspace) && /workspace.*no longer/i.test(text)
          ),
        'missing workspace error'
      )
      assert.equal(inspect(app).history.sessions[0].turns.length, 5)
      assert.equal((await journal(app)).filter((r) => r.stage === 'conversation-started').length, 1)
      app.result.assertions.push(
        'Missing provider conversation and mismatched enforcement fail their Turns, preserve messages and permit retry; absent workspace creates no Turn'
      )
    })
    await scenario('T5', 'continuation-detached', async (app) => {
      const original = await first(app)
      await app.gate('hold-resume')
      await follow(app, 'Work that outlives host loss', 2)
      await lastState(app, 'working')
      await app.gate('detach-now')
      const detached = await until(async () => {
        try {
          const pid = Number(await readFile(join(app.control, 'detached.pid'), 'utf8'))
          return alive(pid) && pid
        } catch {
          return false
        }
      }, 'detached work running')
      const other = new CodexApp(service, binary, run, 'T5-other-store', 'ordinary')
      other.port = 4446
      const sentinel = spawn('/bin/sleep', ['120'], { stdio: 'ignore' })
      try {
        await other.open()
        await other.setup()
        await other.send('Independent store runtime')
        await other.partial()
        const otherPid = (await journal(other)).find((r) => r.stage === 'turn-started').pid
        assert.ok(alive(otherPid) && alive(sentinel.pid))
        const { pid } = JSON.parse(await readFile(join(app.control, 'host.json'), 'utf8'))
        process.kill(pid, 'SIGKILL')
        await until(() => !alive(pid), 'host killed')
        await service.cleanupWdioSession(app.browser)
        app.browser = undefined
        assert.ok(alive(detached), 'detached work survives host death before application recovery')
        await app.open()
        await until(() => !alive(detached), 'application reaped detached work')
        assert.ok(alive(otherPid) && alive(sentinel.pid), 'other store and unrelated process survive recovery')
        await app.selectSession()
        await lastState(app, 'interrupted')
        await rm(join(app.control, 'hold-resume'))
        const beforeFollow = await journal(app)
        await follow(app, 'Continue after recovery', 3)
        await lastState(app, 'completed')
        const fresh = (await journal(app)).slice(beforeFollow.length)
        const resumes = fresh.filter((r) => r.stage === 'conversation-resume')
        const starts = fresh.filter((r) => r.stage === 'turn-started')
        assert.equal(resumes.length, 1)
        assert.equal(resumes[0].value.id, original.providerConversationReference)
        assert.equal(starts.length, 1)
        assert.equal(new Set(fresh.map((r) => r.pid)).size, 1)
        assert.ok(!beforeFollow.some((r) => r.pid === starts[0].pid), 'follow-up uses a fresh runtime PID')
        app.result.reaping = { detached, otherPid, sentinel: sentinel.pid, applicationReaped: true }
        app.result.assertions.push(
          'Relaunch itself reaps detached work before a follow-up while an unrelated sentinel and another store runtime remain alive'
        )
      } finally {
        sentinel.kill()
        await other.close()
        if (alive(detached)) process.kill(detached, 'SIGKILL')
      }
    })
    await scenario('T6', 'approval-command', async (app) => {
      await app.setup()
      await app.send('First approval')
      await app.approval()
      await app.choose('Allow for this Turn')
      await until(
        async () => (await journal(app)).filter((r) => r.stage === 'answer').length === 1,
        'first approval sent'
      )
      await app.gate('resolution')
      await app.terminal('completed')
      const firstRequest = inspect(app).history.sessions[0].requests[0]
      assert.equal(firstRequest.status, 'resolved')
      await rm(join(app.control, 'resolution'))
      await follow(app, 'Interrupt pending approval', 2)
      await until(async () => inspect(app).history.sessions[0].requests.length === 2, 'second approval pending')
      await app.browser.$('button[aria-label="Stop the agent"]').click()
      await app.gate('interrupt-terminal')
      await lastState(app, 'interrupted')
      const cancelled = inspect(app).history.sessions[0].requests[1]
      assert.equal(cancelled.status, 'cancelled')
      const sessionId = inspect(app).history.sessions[0].id
      for (const [index, request] of [firstRequest, cancelled].entries()) {
        const receipt = await dispatch(app, {
          kind: 'answerRequest',
          commandId: `T6-stale-${index}`,
          sessionId,
          requestId: request.id,
          optionId: 'choice-0'
        })
        assert.equal(receipt.accepted, false)
      }
      assert.equal((await journal(app)).filter((r) => r.stage === 'answer').length, 1)
      await follow(app, 'Approve third Turn', 3)
      await until(async () => inspect(app).history.sessions[0].requests.length === 3, 'third approval pending')
      await app.choose('Allow once')
      await until(
        async () => (await journal(app)).filter((r) => r.stage === 'answer').length === 2,
        'third approval sent'
      )
      await app.gate('resolution')
      await lastState(app, 'completed')
      const requests = inspect(app).history.sessions[0].requests
      assert.deepEqual(requests.slice(0, 2), [firstRequest, cancelled])
      assert.equal(requests[2].status, 'resolved')
      assert.equal(new Set(requests.map((r) => r.id)).size, 3)
      assert.equal(new Set(requests.map((r) => r.providerReference)).size, 1)
      assert.equal((await app.browser.$$('[aria-label="Approval request"]')).length, 0)
      app.result.assertions.push(
        'Settled and cancelled approvals remain unchanged across Turns that reuse the same native request ID; current answer is sent once'
      )
    })
    await scenario('T7', 'untested-version', async (app) => {
      await app.connectionDetails()
      await app.browser.$('input[aria-label="Workspace path"]').setValue(app.workspace)
      await app.checkCodex()
      await until(
        async () =>
          (await app.browser.$('[data-slot="version-warning"]').isDisplayed()) &&
          (await app.browser.$('[data-slot="provider-setup"] label + button').isEnabled()),
        'current workspace check shows the untested version',
        45000
      )
      const warning = app.browser.$('[data-slot="version-warning"]')
      assert.match(await warning.getText(), /0\.166\.0/)
      let message = app.browser.$('textarea[aria-label="Message"]')
      const initialDraft = 'Untested version acknowledged'
      assert.equal(await message.getProperty('readOnly'), true)
      assert.equal(await app.browser.$('button[aria-label="Send"]').isEnabled(), false)
      assert.equal(inspect(app).history.sessions.length, 0)
      const initialRefusal = await dispatch(app, {
        kind: 'startSession',
        commandId: 'T7-refused-start',
        text: initialDraft
      })
      assert.equal(initialRefusal.accepted, false)
      assert.equal(initialRefusal.turnId, null)
      assert.equal(initialRefusal.error, 'Acknowledge the untested provider version before starting work')
      assert.equal(inspect(app).history.sessions.length, 0)
      await app.browser.$('button=Use this version for this app run').click()
      await until(
        async () => !(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
        'acknowledged version permits work'
      )
      assert.ok(await warning.isDisplayed())
      await app.send('Untested version acknowledged')
      await app.gate('continue')
      await app.terminal('completed')
      await app.gate('handshake-failure')
      await follow(app, 'Handshake must still block', 2)
      await lastState(app, 'failed')
      assert.match(inspect(app).history.sessions[0].turns[1].error, /handshake|initialize/i)
      await rm(join(app.control, 'handshake-failure'))
      const beforeHistory = inspect(app).history.sessions[0]
      await app.close()
      const beforeRestart = await app.records()
      await app.open()
      await passiveStartup(app, beforeRestart)
      await app.selectSession()
      assert.ok(await app.browser.$('[data-slot="version-warning"]').isDisplayed())
      message = app.browser.$('textarea[aria-label="Message"]')
      assert.equal(await message.getProperty('readOnly'), true)
      assert.equal(await app.browser.$('button[aria-label="Send"]').isEnabled(), false)
      const draft = 'Detect the version again'
      const beforeTurns = beforeHistory.turns.length
      const beforeJournal = await journal(app)
      const beforeWork = (await app.records()).filter(
        (r) => r.direction === 'out' && ['thread/start', 'thread/resume', 'turn/start'].includes(r.message.method)
      )
      assert.deepEqual(inspect(app).history.sessions[0], beforeHistory)
      assert.equal(await message.getValue(), '')
      const refusal = await dispatch(app, {
        kind: 'sendMessage',
        commandId: 'T7-refused-send',
        sessionId: inspect(app).history.sessions[0].id,
        text: draft
      })
      assert.equal(refusal.accepted, false)
      assert.equal(refusal.turnId, null)
      assert.equal(refusal.error, 'Acknowledge the untested provider version before starting work')
      assert.deepEqual(inspect(app).history.sessions[0], beforeHistory)
      assert.deepEqual(await journal(app), beforeJournal)
      assert.deepEqual(
        (await app.records()).filter(
          (r) => r.direction === 'out' && ['thread/start', 'thread/resume', 'turn/start'].includes(r.message.method)
        ),
        beforeWork
      )
      await app.browser.$('button=Use this version for this app run').click()
      await until(async () => !(await message.getProperty('readOnly')), 'acknowledged composer permits drafting')
      await sendAfterReopen(app, draft, beforeTurns + 1)
      await lastState(app, 'completed')
      assert.equal(inspect(app).history.sessions[0].turns.length, beforeTurns + 1)
      app.result.assertions.push(
        'Untested version warning blocks work until acknowledged and acknowledgement expires on relaunch'
      )
    })
    await scenario('T8', 'continuation-output', async (app) => {
      await app.setup()
      await app.send('Unknown activity and bounded output')
      await app.gate('continue')
      await app.terminal('completed')
      const value = (await saved(app, 'completed-output')).history.sessions[0]
      assert.ok(value.items.some((item) => item.kind === 'notice' && item.text.includes('futureActivity')))
      const workItem = value.items.find((item) => item.providerReference === 'work')
      const work = workItem.work
      const workRow = app.browser.$(`[data-item-id="${workItem.id}"][data-work-status="succeeded"]`)
      assert.ok(await workRow.isExisting(), 'the oversized command shows as succeeded')
      await workRow.$('[data-slot="tool-line"] button').click()
      assert.equal(work.outputDroppedBytes, 130 * 65536 + Buffer.byteLength('TAIL_MARKER_T8') - 8 * 1024 * 1024)
      assert.equal(Buffer.byteLength(work.output), 8 * 1024 * 1024)
      await until(
        async () => /truncated.*bytes dropped/i.test(await workRow.$('[data-slot="tool-line"]').getText()),
        'the truncation marker is shown with the retained output'
      )
      assert.ok(work.output.includes('TAIL_MARKER_T8'))
      assert.ok((await app.browser.getPageSource()).includes('futureActivity'))
      await app.capture('bounded-output-notice')
      app.result.assertions.push(
        'Unknown nonblocking activity becomes a notice; oversized output retains the tail and a truncation marker'
      )
    })
  } else {
    await scenario('LT1', 'live', async (app) => {
      await app.setup()
      await app.send(
        'Create continuation-first.txt containing exactly FIRST-LT1 followed by a newline. Use this disposable workspace only. No subagents. Briefly report when done.'
      )
      await app.terminal('completed')
      assert.equal(await readFile(join(app.workspace, 'continuation-first.txt'), 'utf8'), 'FIRST-LT1\n')
      const first = inspect(app).history.sessions[0]
      assert.ok(first.providerConversationReference)
      await app.close()
      const before = await app.records()
      await app.open()
      const checked = await passiveStartup(app, before)
      await app.selectSession(first.id)
      assert.deepEqual(await app.records(), checked)
      await follow(
        app,
        'Create continuation-second.txt containing exactly SECOND-LT1 followed by a newline. Use this disposable workspace only. No subagents. Briefly report when done.',
        2
      )
      await lastState(app, 'completed')
      assert.equal(await readFile(join(app.workspace, 'continuation-second.txt'), 'utf8'), 'SECOND-LT1\n')
      const records = await app.records()
      const resume = records.filter((r) => r.direction === 'out' && r.message.method === 'thread/resume')
      assert.equal(resume.length, 1)
      assert.equal(resume[0].message.params.threadId, first.providerConversationReference)
      assert.equal(records.filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length, 2)
      app.result.assertions.push('Two real file-writing Turns across Quit/relaunch use the same resumed conversation')
    })
    await scenario('LT2', 'live', async (app) => {
      await app.setup()
      await app.send(
        `This is a disposable application crash-recovery acceptance fixture. Run one python3 command that uses subprocess.Popen with start_new_session=True and stdin/stdout/stderr=subprocess.DEVNULL to launch a detached Python child. That child writes its own os.getpid() as decimal text to continuation-live.pid in this workspace, sleeps 120 seconds, then writes AFTER-LOSS followed by a newline to continuation-loss.txt. The parent Python command must also sleep 120 seconds after launching the child so this Turn stays active while the test kills the application. Set the command tool's yield_time_ms to 10000; if it returns a session_id, poll that running command instead of ending your Turn. Do not clean up the child: the application recovery test owns cleanup. No subagents or other work; all file paths stay in this disposable workspace.`
      )
      await until(
        async () =>
          (await app.state()) === 'working' && inspect(app).history.sessions[0]?.providerConversationReference,
        'live Turn active with confirmed conversation',
        180000
      )
      const workPid = await until(
        async () => {
          try {
            const pid = Number(await readFile(join(app.workspace, 'continuation-live.pid'), 'utf8'))
            return pid > 1 && alive(pid) ? pid : undefined
          } catch {
            return undefined
          }
        },
        'real provider command running',
        180000
      )
      const runtimeIdentity = (await app.records()).filter((r) => r.direction === 'spawn').at(-1).message
      const pids = [
        ...new Set(
          (await app.records())
            .filter((r) => r.direction === 'spawn' || r.direction === 'owned-child')
            .map((r) => r.message.pid)
        )
      ]
      pids.push(workPid)
      assert.ok(pids.some(alive), 'live owned runtime exists before host kill')
      // Hold provider-owned processes before host loss so Codex cannot race the
      // application's recovery by cleaning up on stdin closure. No process is
      // ended here; the new application's audited kill must do that work.
      const runtimePid = runtimeIdentity.pid
      const frozen = []
      for (const owned of [...new Set([runtimePid, workPid, ...pids])]) {
        if (!alive(owned)) continue
        try {
          process.kill(owned, 'SIGSTOP')
          frozen.push(owned)
        } catch (error) {
          if (error.code !== 'ESRCH') throw error
        }
      }
      assert.ok(frozen.includes(runtimePid) && frozen.includes(workPid))
      for (const owned of [runtimePid, workPid]) {
        await until(
          () => execFileSync('/bin/ps', ['-o', 'stat=', '-p', String(owned)], { encoding: 'utf8' }).includes('T'),
          `owned process ${owned} stopped before host loss`
        )
      }
      app.result.frozenBeforeLoss = frozen
      const { pid } = JSON.parse(await readFile(join(app.control, 'host.json'), 'utf8'))
      process.kill(pid, 'SIGKILL')
      await until(() => !alive(pid), 'host killed')
      await service.cleanupWdioSession(app.browser)
      app.browser = undefined
      assert.ok(alive(workPid), 'real work survives host loss before application reaping')
      await app.open()
      for (const owned of pids) await until(() => !alive(owned), `application reaped live PID ${owned}`)
      const relaunchedHost = JSON.parse(await readFile(join(app.control, 'host.json'), 'utf8')).pid
      const recovery = (await app.records()).filter((r) => r.direction === 'recovery-signal')
      assert.ok(
        recovery.some(
          (r) =>
            r.message.observerPid === relaunchedHost &&
            r.message.pid === workPid &&
            r.message.uniqueId > 0 &&
            r.message.pidVersion > 0 &&
            r.message.coalition === runtimeIdentity.coalition &&
            r.message.signal === 9 &&
            r.message.outcome === 'sent'
        ),
        'relaunched application sent the recovery kill to the surviving worker'
      )
      const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { readOnly: true })
      try {
        await until(
          () => db.prepare('SELECT COUNT(*) AS count FROM owned_runtimes').get().count === 0,
          'recovered runtime records removed'
        )
      } finally {
        db.close()
      }
      await app.selectSession()
      await lastState(app, 'interrupted')
      await follow(
        app,
        'Create continuation-recovered.txt containing exactly RECOVERED-LT2 followed by a newline, in this disposable workspace only. No subagents.',
        2
      )
      await lastState(app, 'completed')
      assert.equal(await readFile(join(app.workspace, 'continuation-recovered.txt'), 'utf8'), 'RECOVERED-LT2\n')
      app.result.reapedPids = pids
      app.result.assertions.push(
        'After real host loss, application launch ends the old runtime and an explicit follow-up completes'
      )
    })
  }
  assert.ok(results.length, `No continuation case selected: ${only}`)
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
}
