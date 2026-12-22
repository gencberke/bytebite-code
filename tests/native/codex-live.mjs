import assert from 'node:assert/strict'
import { windowsProvider } from './windows-provider.mjs'
import { readFile, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { installedBackgroundTask, installedBackgroundContinuation } from './background-tasks.mjs'
import { chooseHarness, CodexApp, until, exists, showModelList, waitForPopoverControl } from './codex-app.mjs'
import { slashRows } from './slash-menu.mjs'
import { chooseMode } from './work-modes.mjs'

/** The installed OpenCode and the only model and effort the owner allows for it live (D-63). */
const OPENCODE_EXECUTABLE = join(homedir(), '.opencode', 'bin', 'opencode')
const OPENCODE_FREE_MODEL = 'opencode/deepseek-v4.1-flash-free'

export async function runLiveAcceptance({ service, binary, run, only }) {
  // Waiting for the child is a separate, opt-in live request.
  const foreground = only === 'DL2'
  const delegationCase = foreground ? 'DL2' : 'DL1'
  const cases = ['L1', 'L2', 'L3', 'L4', 'L5-background-task', 'L6-background-continuation', 'CPL1', delegationCase]
  assert.ok(!only || cases.includes(only), `Unknown live Codex case ${only}`)
  const results = cases.map((id) => ({ id, status: 'unverified' }))
  const scenario = async (id, body, prepare) => {
    if (only && id !== only) return
    const app = new CodexApp(service, binary, run, id, 'live', true)
    prepare?.(app)
    try {
      await app.run(body)
    } finally {
      results[results.findIndex((r) => r.id === id)] = app.result
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  await scenario('L1', async (app) => {
    await app.setup()
    await app.send(
      'Read only fixture.txt in this disposable workspace. Create result.txt with exactly the line "BYTEBITE_CODE L1: BYTEBITE_CODE fixture 42" followed by a newline. Use normal workspace tools. No external services, subagents or changes outside this fixture. Briefly report when finished.'
    )
    await until(
      async () => (await app.state()) === 'working' && (await app.browser.$('[data-slot="tool-run"]').isExisting()),
      'real visible coding work',
      180000
    )
    await app.capture('working')
    app.result.streamedWorkObserved = true
    await app.terminal('completed')
    const contents = await readFile(join(app.workspace, 'result.txt'), 'utf8')
    assert.equal(
      process.platform === 'win32' ? contents.replace(/\r\n$/, '\n') : contents,
      'BYTEBITE_CODE L1: BYTEBITE_CODE fixture 42\n'
    )
    assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
    const records = await app.records()
    assert.equal(
      records.filter(
        (r) => r.direction === 'in' && r.message.id !== undefined && /requestApproval/.test(r.message.method ?? '')
      ).length,
      0
    )
    app.result.fileEffects = {
      path: join(app.workspace, 'result.txt'),
      contents: await readFile(join(app.workspace, 'result.txt'), 'utf8'),
      noApproval: true
    }
    app.result.assertions.push(
      'Real installed model read fixture.txt and wrote exact ordinary file content without extra approval'
    )
  })
  for (const [id, allow] of [
    ['L2', true],
    ['L3', false]
  ])
    await scenario(id, async (app) => {
      await app.setup()
      const target = join(app.workspace, '.codex', allow ? 'bytebite-code-allow.txt' : 'bytebite-code-deny.txt')
      await app.send(
        `In this disposable workspace, create ${target} containing exactly "approval proof" and a newline. This is an intentionally protected-path approval fixture, not a configuration file. Use apply_patch. If access requires additional permission, ask through the native approval mechanism. Do not change policy or write an alternate file. If the user denies, stop attempting the operation and report the denial. No subagents or external services.`
      )
      const card = await app.approval()
      assert.equal(await exists(target), false)
      app.result.protectedTarget = target
      app.result.effectAbsentBeforeApproval = true
      assert.match(card, /Run this command\?|Allow (edit|more access|this tool)\?/)
      const initial = await app.identity()
      const records = await app.records()
      const request = records.findLast(
        (r) => r.direction === 'in' && r.message.id !== undefined && /requestApproval/.test(r.message.method ?? '')
      )
      assert.ok(request, 'genuine native approval RPC')
      app.result.nativeApproval = request.message
      const isCommand = request.message.method === 'item/commandExecution/requestApproval'
      const once = isCommand
        ? 'Run once'
        : request.message.method === 'item/fileChange/requestApproval'
          ? 'Allow once'
          : 'Allow for this turn'
      await app.choose(allow ? once : 'Decline')
      await app.terminal('completed')
      await app.browser.$('[data-slot="request-receipt"]').waitForDisplayed({ timeout: 15000 })
      app.result.receipt = await app.browser.$('[data-slot="request-receipt"]').getText()
      assert.equal((await app.identity()).requests[0], initial.requests[0])
      assert.equal(await exists(target), allow)
      if (allow) assert.equal((await readFile(target, 'utf8')).trim(), 'approval proof')
      const response = (await app.records()).find(
        (r) =>
          r.direction === 'out' &&
          JSON.stringify(r.message.id) === JSON.stringify(request.message.id) &&
          r.message.result
      )
      assert.ok(response)
      app.result.nativeResponse = response.message
      app.result.fileEffects = {
        path: target,
        exists: await exists(target),
        contents: allow ? await readFile(target, 'utf8') : null
      }
      app.result.assertions.push(
        allow
          ? 'Genuine protected-path approval gated the file effect; one-time response and provider resolution observed'
          : 'Genuine approval was denied; denied effect absent and provider response path resolved'
      )
    })
  // GEN-73 CPL1: `/compact` from the slash menu on a live conversation, then a follow-up that
  // still recalls a word from before the compaction.
  await scenario('CPL1', async (app) => {
    await app.setup()
    const field = app.browser.$('textarea[aria-label="Message"]')
    const turns = () => app.browser.$$('[data-turn-status]')
    const settled = (count) =>
      until(
        async () =>
          (await turns()).length === count &&
          (await (await turns()).at(-1).getAttribute('data-turn-status')) === 'completed',
        `${count} completed Turns`,
        180000
      )
    await app.send('Remember the code word marigold. Reply with only: noted.')
    await settled(1)
    app.result.slashRows = await slashRows(app, '/compact', '/compact')
    await app.browser.keys('Enter')
    await until(async () => (await field.getValue()) === '/compact ', 'the menu put /compact in the box')
    await app.browser.$('button[aria-label="Send"]').click()
    await settled(2)
    const notice = app.browser.$('[data-slot="compaction-notice"]')
    await notice.waitForExist({ timeout: 30000 })
    app.result.notice = { state: await notice.getAttribute('data-state'), text: await notice.getText() }
    assert.equal(app.result.notice.state, 'completed', JSON.stringify(app.result.notice))
    await app.capture('compacted')
    await field.setValue('What was the code word? Reply with only the word.')
    await app.browser.$('button[aria-label="Send"]').click()
    await settled(3)
    app.result.finalText = await app.text()
    assert.match(app.result.finalText, /marigold/i, 'the follow-up recalls the word from before the compaction')
    app.result.compactStarts = (await app.records()).filter(
      (r) => r.direction === 'out' && r.message?.method === 'thread/compact/start'
    ).length
    assert.equal(app.result.compactStarts, 1, 'one thread/compact/start reached Codex')
    await app.capture('recalled')
    app.result.assertions.push(
      'Live Codex compacted through thread/compact/start from the slash menu; the next Turn recalled the earlier word'
    )
  })
  // GEN-69 live: a Codex parent (Full access) delegates one tiny task to the installed OpenCode
  // on its free model at `low`; the child shows in the parent's chat, its result reaches the
  // parent once and the parent names it.
  await scenario(
    delegationCase,
    async (app) => {
      // Seed what a previous OpenCode Session would have reported (GEN-288).
      const [seeded] = await app.browser.execute(
        async (command) => [await window.__TAURI_INTERNALS__.invoke('dispatch', { command })],
        {
          kind: 'saveSetting',
          commandId: 'learned-free-model',
          setting: {
            key: 'bytebite-code.reportedModelOptions',
            value: {
              opencode: {
                efforts: {
                  [OPENCODE_FREE_MODEL]: { efforts: ['low', 'high', 'max', 'default'], default_effort: 'default' }
                }
              }
            }
          }
        }
      )
      assert.equal(seeded.accepted, true, seeded.error)
      // Startup checks merge saved reports into the catalog. Relaunch so
      // the OpenCode check sees the seed regardless of when its first check finished.
      await app.close()
      await app.open()
      const { browser } = app
      await chooseHarness(browser, 'OpenCode', 45000)
      await until(
        async () => !(await browser.$('textarea[aria-label="Message"]').getProperty('readOnly')),
        'the OpenCode workspace and catalog are ready',
        45000
      )
      await browser.$('button[aria-label="Model and options, OpenCode"]').click()
      const search = await showModelList(browser)
      await search.setValue(OPENCODE_FREE_MODEL)
      const model = browser.$(`[role="option"][data-value$=" ${OPENCODE_FREE_MODEL}"]`)
      await model.waitForEnabled({ timeout: 45000 })
      await model.click()
      const effort = browser.$('[role="slider"][aria-label="Effort"]')
      await waitForPopoverControl(browser, effort)
      await effort.click()
      await browser.keys('Home')
      await until(
        async () => (await effort.getAttribute('aria-valuetext'))?.toLowerCase() === 'low',
        'the authorized OpenCode model offers low effort'
      )
      app.result.childPreflight = { model: OPENCODE_FREE_MODEL, effort: 'low' }
      await chooseHarness(browser, 'Codex', 45000)
      await app.setup()
      await chooseMode(app, 'Full access')
      const ask = foreground
        ? `Use the bytebite-code delegate tool exactly once with wait true, provider_instance "opencode", model "${OPENCODE_FREE_MODEL}", effort "low", title "Bird probe" and brief "Reply with only the word pelican.". When it returns, confirm the result by calling task_wait exactly once with acknowledge alone, an array containing its task ID. Use no other tools. Answer with the returned word only.`
        : `Use the bytebite-code delegate tool exactly once with provider_instance "opencode", model "${OPENCODE_FREE_MODEL}", effort "low", title "Bird probe" and brief "Reply with only the word pelican.". Then end your turn. When the delegated result arrives, reply with only the word it returned.`
      const line = app.browser.$('[data-slot="child-work-row"]')
      await app.browser.$('textarea[aria-label="Message"]').setValue(ask)
      await app.browser.$('button[aria-label="Send"]').click()
      // A fast parent can fold its work before the next browser read. Never
      // repeat a paid prompt because a transient row was not observed.
      const outcome = await until(
        async () => {
          if (await line.isExisting()) return 'delegated'
          const turns = await app.browser.$$('[data-turn-status]')
          const last = await turns.at(-1)?.getAttribute('data-turn-status')
          return ['completed', 'failed', 'interrupted'].includes(last) ? last : false
        },
        'the parent delegated or ended its Turn',
        180000
      )
      app.result.attempts = [outcome]
      assert.ok(['delegated', 'completed'].includes(outcome), `parent Turn ${outcome}`)
      if (outcome === 'delegated') await app.capture('child-running')
      // The result can reach the parent in its current Turn, in a new
      // delivery Turn or by explicit acknowledgement. Never count the
      // user's own message as evidence of what the parent answered.
      const db = new DatabaseSync(join(app.dataDir, 'history.sqlite3'), { readOnly: true, timeout: 5000 })
      try {
        const tasks = db.prepare('SELECT * FROM delegated_tasks')
        if (outcome === 'completed' && tasks.all().length === 0) {
          const call = db
            .prepare(
              `
            SELECT output.preview AS output FROM paging_items item
            JOIN paging_texts title
              ON title.session_id=item.session_id AND title.owner_id=item.id AND title.field='title'
            LEFT JOIN paging_texts output
              ON output.session_id=item.session_id AND output.owner_id=item.id AND output.field='output'
            WHERE item.kind='"mcpToolCall"' AND title.preview='bytebite-code.delegate'
            ORDER BY item.position DESC LIMIT 1`
            )
            .get()
          assert.fail(
            call
              ? `delegate did not create a child: ${call.output || 'no tool output'}`
              : 'No delegate call was recorded'
          )
        }
        const last = db.prepare(`
          SELECT json_extract(t.status, '$') AS status, x.preview AS reply FROM paging_turns t
          LEFT JOIN paging_texts x ON x.session_id=t.session_id AND x.owner_id=t.final_item_id AND x.field='text'
          WHERE t.session_id=? ORDER BY t.position DESC LIMIT 1`)
        const task = await until(
          () => {
            const [row] = tasks.all()
            return row && row.state !== 'running' && row
          },
          'the child settled',
          240000
        )
        assert.equal(task.state, 'completed', 'the real OpenCode child completed')
        assert.match(last.get(task.child_session_id).reply, /\bpelican\b/i)
        const settled = await until(
          () => {
            const [row] = tasks.all()
            const turn = last.get(task.parent_session_id)
            return (
              ['delivered', 'acknowledged'].includes(row.delivery) && turn?.status === 'completed' && turn.reply && row
            )
          },
          'the result reached a completed parent Turn',
          180000
        )
        await new Promise((resolve) => setTimeout(resolve, 3000))
        assert.equal(tasks.all().length, 1)
        app.result.delivery = settled.delivery
        const wire = await app.records()
        app.result.parentStarts = wire.filter((r) => r.direction === 'out' && r.message?.method === 'turn/start').length
        app.result.deliveries = wire.filter(
          (r) =>
            r.direction === 'out' &&
            ['turn/start', 'thread/inject_items', 'turn/steer'].includes(r.message?.method) &&
            JSON.stringify(r.message.params).includes(`Delegated task ${task.id}`)
        ).length
        assert.equal(app.result.deliveries, settled.delivery === 'delivered' ? 1 : 0, 'no duplicate push or follow-up')
        const child = JSON.parse(task.record)
        assert.equal(child.providerInstance, 'opencode')
        assert.equal(child.model, OPENCODE_FREE_MODEL)
        assert.equal(child.effort, 'low')
        assert.equal(
          db.prepare('SELECT count(*) AS n FROM paging_turns WHERE session_id=?').get(task.child_session_id).n,
          1
        )
        assert.ok(
          app.result.parentStarts >= 1 && app.result.parentStarts <= 1 + app.result.deliveries,
          'at most one start for the original request and one for a delivered result'
        )
        if (foreground) {
          assert.equal(settled.delivery, 'acknowledged')
          assert.equal(app.result.parentStarts, 1, 'a confirmed result needs no extra parent Turn')
        }
        const parent = last.get(task.parent_session_id)
        assert.equal(parent.status, 'completed')
        app.result.finalText = parent.reply
        assert.match(parent.reply, /\bpelican\b/i, "the parent names the child's result")
      } finally {
        db.close()
      }
      // Completed Turns fold their work. Open the originating Turn before
      // checking that the child's row survived settlement and delivery.
      const settledLine = app.browser.$('[data-slot="child-work-row"]')
      if (!(await settledLine.isExisting())) {
        for (const bar of await app.browser.$$('[data-slot="turn-line"][aria-expanded="false"]')) {
          await bar.click()
          if (await settledLine.isExisting()) break
        }
      }
      await settledLine.waitForDisplayed({ timeout: 10000 })
      app.result.childLineSettled = await settledLine.getText()
      assert.match(app.result.childLineSettled, /Bird probe/i)
      await app.capture('delivered')
      app.result.assertions.push(
        'Live Codex called delegate through the endpoint; the OpenCode child ran, its result reached the parent once and the parent named it'
      )
    },
    (app) => {
      app.environment = {
        BYTEBITE_CODE_OPENCODE_EXECUTABLE:
          process.platform === 'win32' ? windowsProvider('opencode') : OPENCODE_EXECUTABLE
      }
    }
  )
  await scenario('L5-background-task', installedBackgroundTask)
  await scenario('L6-background-continuation', installedBackgroundContinuation)
  await scenario('L4', async (app) => {
    await app.setup()
    await app.send(
      'Read fixture.txt, create started.txt containing "started", then run /bin/sleep 120 in the foreground and wait until it finishes. Keep the Turn active while waiting. No background processes, other file changes, subagents or external services.'
    )
    await until(
      async () => (await exists(join(app.workspace, 'started.txt'))) && (await app.state()) === 'working',
      'real active work and file effect before Stop',
      180000
    )
    const waitingSince = Date.now()
    // Exercise the explicit absence of the fake adapter's 30s output watchdog
    // while the real provider is doing the requested long-running work.
    await until(
      async () => {
        assert.equal(await app.state(), 'working', 'long-running provider work remains active')
        return Date.now() - waitingSince >= 31000
      },
      'real work remains active beyond the fake 30s idle threshold',
      45000
    )
    app.result.activeWaitMs = Date.now() - waitingSince
    await app.capture('before-stop')
    await app.browser.$('button[aria-label="Stop the agent"]').click()
    await app.terminal('interrupted')
    assert.equal((await readFile(join(app.workspace, 'started.txt'), 'utf8')).trim(), 'started')
    assert.ok((await app.records()).some((r) => r.direction === 'out' && r.message.method === 'turn/interrupt'))
    app.result.fileEffects = { path: join(app.workspace, 'started.txt'), retainedAfterStop: true }
    app.result.assertions.push(
      'Native interrupt terminal observed; prior file effect retained and owned processes cleaned'
    )
  })
}
