import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { installedBackgroundTask, installedBackgroundContinuation } from './background-tasks.mjs'
import { CodexApp, until, exists } from './codex-app.mjs'
import { slashRows } from './slash-menu.mjs'
import { chooseMode } from './work-modes.mjs'

/** The installed OpenCode and the only model and effort the owner allows for it live (D-63). */
const OPENCODE_EXECUTABLE = join(homedir(), '.opencode', 'bin', 'opencode')
const OPENCODE_FREE_MODEL = 'opencode/deepseek-v4.1-flash-free'

export async function runLiveAcceptance({ service, binary, run, only }) {
  const cases = ['L1', 'L2', 'L3', 'L4', 'L5-background-task', 'L6-background-continuation', 'CPL1', 'DL1']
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
    assert.equal(
      await readFile(join(app.workspace, 'result.txt'), 'utf8'),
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
      assert.ok(card.includes('Run this command?') || /approval/i.test(card))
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
          : 'Allow for turn'
      await app.choose(allow ? once : isCommand ? 'Decline' : 'Deny')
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
  // parent once and the parent names it. Two differently worded asks at most.
  await scenario(
    'DL1',
    async (app) => {
      await app.setup()
      // The free model's efforts as OpenCode reports them (GEN-288), saved through the engine's
      // own setting so `low` is known before any OpenCode Session has run (as the live engine
      // cases seed it).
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
      await chooseMode(app, 'Full access')
      const asks = [
        `Use the bytebite-code delegate tool exactly once with provider_instance "opencode", model "${OPENCODE_FREE_MODEL}", effort "low", title "Bird probe" and brief "Reply with only the word pelican.". Then end your turn. When the delegated result arrives, reply with only the word it returned.`,
        `Call the delegate tool from the bytebite-code MCP server now, one call: {"provider_instance":"opencode","model":"${OPENCODE_FREE_MODEL}","effort":"low","title":"Bird probe","brief":"Reply with only the word pelican."}. Do not do the task yourself. After the task's result message arrives, answer with only that word.`
      ]
      const line = app.browser.$('[data-slot="child-work-row"]')
      app.result.attempts = []
      for (const ask of asks) {
        await app.browser.$('textarea[aria-label="Message"]').setValue(ask)
        await app.browser.$('button[aria-label="Send"]').click()
        const outcome = await until(
          async () => {
            if (await line.isExisting()) return 'delegated'
            const turns = await app.browser.$$('[data-turn-status]')
            const last = await turns.at(-1)?.getAttribute('data-turn-status')
            return turns.length > app.result.attempts.length && ['completed', 'failed', 'interrupted'].includes(last)
              ? last
              : false
          },
          'the parent delegated or ended its Turn',
          180000
        )
        app.result.attempts.push(outcome)
        if (outcome === 'delegated') break
      }
      assert.equal(app.result.attempts.at(-1), 'delegated', 'the model did not call delegate after two asks')
      app.result.childLine = await line.getText()
      await app.capture('child-running')
      // The delivery Turn completes in the parent, which names the child's result.
      const deliveries = async () =>
        (await app.records()).filter(
          (r) =>
            r.direction === 'out' &&
            r.message?.method === 'turn/start' &&
            JSON.stringify(r.message.params?.input ?? '').includes('Delegated task ')
        ).length
      await until(async () => (await deliveries()) === 1, 'the result reached the parent', 240000)
      await until(
        async () => {
          const turns = await app.browser.$$('[data-turn-status]')
          return (await turns.at(-1)?.getAttribute('data-turn-status')) === 'completed' && (await deliveries()) === 1
        },
        'the delivery Turn completed',
        180000
      )
      await new Promise((resolve) => setTimeout(resolve, 3000))
      app.result.deliveries = await deliveries()
      assert.equal(app.result.deliveries, 1, 'the result was delivered once')
      await app.expandWork().catch(() => {})
      app.result.finalText = await app.text()
      app.result.childLineSettled = await app.browser.execute(
        () => document.querySelector('[data-slot="child-work-row"]')?.textContent ?? null
      )
      assert.match(app.result.finalText, /pelican/i, "the parent names the child's result")
      await app.capture('delivered')
      app.result.assertions.push(
        'Live Codex called delegate through the endpoint; the OpenCode child ran, its result reached the parent once and the parent named it'
      )
    },
    (app) => {
      app.environment = { BYTEBITE_CODE_OPENCODE_EXECUTABLE: OPENCODE_EXECUTABLE }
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
