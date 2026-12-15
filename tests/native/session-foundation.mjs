import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, realpath, writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { CodexApp, until, jsonLines, showChanges } from './codex-app.mjs'
import { inspect, crash, passiveStartup, currentHistorySchema } from './durable-history.mjs'
import { framesWithin, hideHost, restoreVisibility } from './window-visibility.mjs'
import { platformLimit, throwIfUnverified, unverifiedResult } from './platform-limits.mjs'

const dbPath = (app) => join(app.dataDir, 'history.sqlite3')
async function fixture(app, kind, conflict = false) {
  await mkdir(app.dataDir, { recursive: true })
  const db = new DatabaseSync(dbPath(app))
  try {
    db.exec(await readFile(`tests/fixtures/session-foundation/${kind}-v1.sql`, 'utf8'))
    const projection = JSON.parse(db.prepare('SELECT payload FROM projection WHERE id=1').get().payload)
    const receipts = db.prepare('SELECT * FROM receipts ORDER BY rowid').all()
    if (conflict) db.exec('CREATE TABLE items (conflicting_column TEXT)')
    return { projection, receipts }
  } finally {
    db.close()
  }
}
async function save(app, name) {
  const value = inspect(app)
  await writeFile(join(app.output, `${name}.json`), JSON.stringify(value, null, 2))
  return value
}
const session = (app, id) => inspect(app).history.sessions.find((s) => s.id === id)
async function checkDetail(app, expected) {
  await app.selectSession(expected.id)
  const identity = await app.identity()
  assert.equal(identity.turn, expected.turns[0].id)
  // Visual work/answer grouping differs from persisted order; every Item must remain present once.
  assert.deepEqual(
    identity.items.toSorted(),
    expected.items
      .filter((item) => item.kind === 'userMessage' || item.completed || item.text || item.work)
      .map((item) => item.id)
      .sort()
  )
  assert.deepEqual(
    identity.requests,
    expected.requests.map((request) => request.id)
  )
  const text = await app.text()
  for (const item of expected.items.filter((i) => i.kind === 'assistantMessage' && i.text))
    assert.ok(text.includes(item.text))
}
async function peer(app) {
  return jsonLines(join(app.control, 'peer.jsonl'))
}
async function starts(app) {
  return (await peer(app)).filter((r) => r.stage === 'turn-started')
}
async function answers(app) {
  return (await peer(app)).filter((r) => r.stage === 'answer')
}
async function pending(app, id) {
  await until(() => session(app, id)?.requests.some((r) => r.status === 'pending'), `pending request for ${id}`)
}

export async function runFoundationAcceptance({ service, binary, run, only }) {
  await mkdir(run, { recursive: true })
  const results = []
  const failures = []
  const scenario = async (id, script, body, prepare) => {
    if (only && only !== id && !(only === 'N1' && id.startsWith('N1-'))) return
    const limit = platformLimit(id)
    if (limit) {
      results.push(unverifiedResult(id, limit))
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
      return
    }
    const app = new CodexApp(service, binary, run, id, script)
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
  for (const kind of ['completed', 'pending', 'failure']) {
    await scenario(
      `N1-${kind}`,
      'ordinary',
      async (app) => {
        if (kind === 'failure') {
          await app.browser.$('[data-slot="storage-error"]').waitForDisplayed()
          assert.match(await app.browser.$('[data-slot="storage-error"]').getText(), /History unavailable/)
          assert.deepEqual(await readFile(dbPath(app)), app.beforeBytes)
          assert.equal((await app.records()).length, 0)
          await app.capture('migration-failed')
          app.result.assertions.push(
            'Mid-migration SQLite failure preserves every original byte and shows a storage error'
          )
          return
        }
        const checked = await passiveStartup(app, [])
        const old = app.old.projection.sessions[0]
        const migrated = await save(app, 'migrated')
        assert.equal(migrated.schema, currentHistorySchema)
        // Mounting the screen now records its explicit new-draft selection.
        const oldReceiptIds = new Set(app.old.receipts.map((row) => row.command_id))
        const keptReceipts = migrated.receipts.filter((row) => oldReceiptIds.has(row.command_id))
        assert.deepEqual(
          keptReceipts.map(({ command_id, payload }) => ({ command_id, payload })),
          app.old.receipts.map(({ command_id, payload }) => ({ command_id, payload }))
        )
        // The paged-history schema adds the receipt's Session column from its payload.
        for (const row of keptReceipts) assert.equal(row.session_id, JSON.parse(row.payload).sessionId)
        const addedReceipts = migrated.receipts.filter((row) => !oldReceiptIds.has(row.command_id))
        assert.equal(addedReceipts.length, 1)
        assert.deepEqual(JSON.parse(addedReceipts[0].payload), {
          projectId: null,
          commandId: addedReceipts[0].command_id,
          accepted: true,
          sessionId: null,
          turnId: null,
          error: null
        })
        const actual = migrated.history.sessions[0]
        assert.deepEqual(actual.queue, {
          entries: [],
          paused: false,
          pauseReason: null
        })
        assert.equal(actual.id, old.id)
        assert.equal(actual.turns[0].id, old.turns[0].id)
        if (kind === 'completed') {
          assert.deepEqual(
            actual.items,
            old.items.map((item, position) => ({
              ...item,
              position,
              work: item.work ? { ...item.work, outputDroppedBytes: 0 } : null
            }))
          )
          assert.deepEqual(
            actual.turns,
            old.turns.map((turn, position) => ({ ...turn, position, workModes: null }))
          )
          assert.deepEqual(
            actual.requests,
            old.requests.map((request) => ({ ...request, question: null }))
          )
          await checkDetail(app, actual)
          assert.equal(await app.state(), 'completed')
          assert.ok(await app.browser.$('[data-slot="request-receipt"]').isDisplayed())
        } else {
          const identityFields = (item) => ({ id: item.id, kind: item.kind, completed: item.completed })
          assert.deepEqual(actual.items.map(identityFields), old.items.map(identityFields))
          for (const item of actual.items.filter((entry) => !entry.completed)) {
            assert.equal(item.text, '')
            if (item.work) {
              assert.equal(item.work.status, 'unconfirmed')
              assert.equal(item.work.output, '')
              assert.ok(item.work.changes.every((change) => !change.diff))
            }
          }
          assert.ok(actual.items.some((item) => !item.completed && item.work?.status === 'unconfirmed'))
          assert.equal(actual.turns[0].status, 'interrupted')
          assert.equal(actual.requests[0].id, old.requests[0].id)
          assert.equal(actual.requests[0].status, 'expired')
          assert.equal(actual.requests[0].uncertain, false)
          await checkDetail(app, actual)
          await app.terminal('interrupted')
          assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
        }
        assert.deepEqual(await app.records(), checked)
        await app.capture('migrated-visible')
        app.result.assertions.push(
          'Genuine v1 projection and receipts migrate with empty queue and non-question defaults; after passive startup, history reads create no provider traffic'
        )
      },
      async (app) => {
        app.old = await fixture(app, kind === 'pending' ? 'pending' : 'completed', kind === 'failure')
        if (kind === 'failure') app.beforeBytes = await readFile(dbPath(app))
      }
    )
  }
  await scenario(
    'N2',
    'ordinary',
    async (app) => {
      const old = inspect(app).history.sessions[0]
      await app.setup()
      await app.send('New session beside migrated history')
      await app.partial()
      const newer = (await app.identity()).session
      await app.selectSession(old.id)
      assert.equal(await app.state(), 'completed')
      await app.selectSession(newer)
      await app.gate('continue')
      await app.terminal('completed')
      const before = (await save(app, 'before-relaunch')).history.sessions
      await app.close()
      const traffic = await app.records()
      await app.open()
      const checked = await passiveStartup(app, traffic)
      assert.equal(await app.browser.$('[data-turn-status]').isExisting(), false)
      assert.equal((await app.browser.$$('[data-session-row-id]')).length, 2)
      for (const value of before) await checkDetail(app, value)
      assert.deepEqual((await save(app, 'after-relaunch')).history.sessions, before)
      assert.deepEqual(await app.records(), checked)
      app.result.assertions.push(
        'A new Session works beside migrated history; both remain separately readable after relaunch'
      )
    },
    async (app) => {
      await fixture(app, 'completed')
    }
  )
  await scenario(
    'N3',
    'approval-command',
    async (app) => {
      const old = inspect(app).history.sessions[0].id
      await app.setup()
      await app.send('Switch during streaming')
      const active = (await app.identity()).session
      await app.partial()
      await app.selectSession(old)
      await pending(app, active)
      await until(
        async () =>
          (await app.browser.$(`[data-session-row-id="${active}"]`).getAttribute('data-session-state')) ===
          'needs-approval',
        'unselected row needs approval'
      )
      await app.reload()
      await app.selectSession(active)
      await app.approval()
      const before = await app.identity()
      assert.equal(new Set(before.items).size, before.items.length)
      await app.selectSession(old)
      await app.selectSession(active)
      assert.deepEqual(await app.identity(), before)
      await app.choose('Run once')
      await until(async () => (await answers(app)).length === 1, 'one peer answer')
      await app.gate('resolution')
      await app.terminal('completed')
      assert.equal((await answers(app)).length, 1)
      app.result.peerAnswers = await answers(app)
      app.result.assertions.push(
        'Switch and renderer reload preserve streamed items; unselected row signals approval and the correct runtime receives one answer'
      )
    },
    async (app) => {
      await fixture(app, 'completed')
    }
  )
  await scenario('N4', 'multiplexed-approval', async (app) => {
    const workspace = await realpath(app.workspace)
    const gitEnv = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('GIT_')))
    execFileSync('git', ['-C', workspace, 'init', '-q'], { env: gitEnv })
    await app.seedProject(workspace)
    const project = basename(workspace)
    await app.chooseProject(project)
    await app.setup()
    await app.send('First Session in the shared Project')
    const a = (await app.identity()).session
    await app.approval()
    const firstStart = await starts(app)
    assert.equal(firstStart.length, 1)
    await app.newSession()
    await app.chooseProject(project)
    await app.setup()
    await app.send('Second Session in the shared Project')
    const b = (await app.identity()).session
    assert.notEqual(a, b)
    await app.approval()
    await pending(app, a)
    const firstSession = session(app, a)
    const secondSession = session(app, b)
    assert.ok(firstSession.projectId)
    assert.equal(secondSession.projectId, firstSession.projectId)
    assert.equal(firstSession.workspace, workspace)
    assert.equal(secondSession.workspace, workspace)
    const started = await starts(app)
    assert.equal(started.length, 2)
    assert.deepEqual(
      started.map((r) => r.value.cwd),
      [workspace, workspace]
    )
    const pid = firstStart[0].pid
    const threadA = firstSession.providerConversationReference
    const threadB = secondSession.providerConversationReference
    assert.ok(pid && threadA && threadB)
    assert.notEqual(threadA, threadB)
    assert.deepEqual(
      started.map((r) => [r.pid, r.value.threadId]),
      [
        [pid, threadA],
        [pid, threadB]
      ]
    )
    await app.choose('Run once')
    await until(
      async () => (await answers(app)).some((r) => r.value.threadId === threadB),
      'answer reached the second conversation'
    )
    await app.selectSession(a)
    await app.browser.$('button[aria-label="Stop the agent"]').click()
    await app.gate('interrupt-terminal')
    await app.terminal('interrupted')
    await app.selectSession(b)
    assert.equal(await app.state(), 'working')
    await app.gate('resolution')
    await app.terminal('completed')
    const answered = await answers(app)
    const interrupted = (await peer(app)).filter((r) => r.stage === 'interrupt')
    assert.deepEqual(
      answered.map((r) => [r.pid, r.value.threadId]),
      [[pid, threadB]]
    )
    assert.deepEqual(
      interrupted.map((r) => [r.pid, r.value.threadId]),
      [[pid, threadA]]
    )
    assert.equal(await readFile(join(workspace, 'approved.txt'), 'utf8'), 'approved\n')
    for (const id of [b, a]) {
      await app.selectSession(id)
      await showChanges(app.browser)
      await until(
        () => app.browser.$('[data-slot="changes-panel"] [data-change-path="approved.txt"]').isDisplayed(),
        'shared edit visible in the selected Session'
      )
    }
    app.result.peerCorrelation = { started, answers: answered, interrupted }
    app.result.assertions.push(
      'Concurrent Sessions in one Project folder share one Codex process. Approval and Stop reached only their respective conversations. Both Changes panels show the edit from the second Session.'
    )
  })
  await scenario(
    'N5',
    'approval-command',
    async (app) => {
      const completed = inspect(app).history.sessions[0]
      await app.setup()
      await app.send('Active during host loss')
      const active = (await app.identity()).session
      await app.approval()
      const before = await save(app, 'before-crash')
      await crash(app)
      let records = await app.records()
      await app.open()
      records = await passiveStartup(app, records)
      const recovered = await save(app, 'recovered')
      assert.deepEqual(
        recovered.history.sessions.find((s) => s.id === completed.id),
        completed
      )
      assert.equal(recovered.history.sessions.find((s) => s.id === active).unread, true)
      assert.equal(recovered.history.sessions.find((s) => s.id === active).turns[0].status, 'interrupted')
      assert.equal(recovered.history.sessions.find((s) => s.id === active).requests[0].status, 'expired')
      assert.equal(before.history.sessions.find((s) => s.id === active).turns[0].status, 'working')
      await checkDetail(
        app,
        recovered.history.sessions.find((s) => s.id === active)
      )
      await app.terminal('interrupted')
      await checkDetail(app, completed)
      await app.close()
      assert.deepEqual(await app.records(), records, 'recovered Session reads remain passive through Quit')
      await app.open()
      records = await passiveStartup(app, records)
      // Viewing the recovered Session explicitly clears its new unread state.
      assert.deepEqual(
        (await save(app, 'second-relaunch')).history.sessions,
        recovered.history.sessions.map((session) => (session.id === active ? { ...session, unread: false } : session))
      )
      await checkDetail(app, completed)
      await checkDetail(
        app,
        recovered.history.sessions.find((s) => s.id === active)
      )
      assert.deepEqual(await app.records(), records)
      app.result.assertions.push(
        'Host loss interrupts only the active Session; completed history is unchanged and recovery is idempotent'
      )
    },
    async (app) => {
      await fixture(app, 'completed')
    }
  )
  // GEN-89: a relaunched host that comes back hidden delivers no animation frames.
  await scenario(
    'N7-hidden-window',
    'ordinary',
    async (app) => {
      const completed = inspect(app).history.sessions[0]
      await app.close()
      await app.open()
      assert.equal(app.result.windowAtOpen.at(-1).page.visibility, 'visible', 'the relaunch opens visible')
      const frameBoundMs = 2000
      const hidden = await hideHost(app.browser, app.control)
      const started = Date.now()
      // The page timer, not the WebDriver script timeout, ends this wait.
      assert.equal(await framesWithin(app.browser, frameBoundMs), false, 'a hidden host delivers no frames')
      const hiddenWaitMs = Date.now() - started
      const restored = await restoreVisibility(app.browser, app.control)
      assert.equal(restored.restored, true)
      assert.equal(await framesWithin(app.browser, frameBoundMs), true, 'the restored host delivers frames')
      app.result.hiddenWindow = { frameBoundMs, hiddenWaitMs, hidden, restored }
      await checkDetail(app, completed)
      await app.capture('restored')
      app.result.assertions.push(
        'After a restart, a hidden host stalls a two-frame wait; restoring the owned PID resumes frames and hydrated history'
      )
    },
    async (app) => {
      await fixture(app, 'completed')
    }
  )
  assert.ok(results.length, `No foundation case selected: ${only}`)
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
  throwIfUnverified(results)
}
