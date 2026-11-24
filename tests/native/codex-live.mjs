import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { installedBackgroundTask, installedBackgroundContinuation } from './background-tasks.mjs'
import { CodexApp, until, exists } from './codex-app.mjs'

export async function runLiveAcceptance({ service, binary, run, only }) {
  const cases = ['L1', 'L2', 'L3', 'L4', 'L5-background-task', 'L6-background-continuation']
  assert.ok(!only || cases.includes(only), `Unknown live Codex case ${only}`)
  const results = cases.map((id) => ({ id, status: 'unverified' }))
  const scenario = async (id, body) => {
    if (only && id !== only) return
    const app = new CodexApp(service, binary, run, id, 'live', true)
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
      'Read only fixture.txt in this disposable workspace. Create result.txt with exactly the line "SPHYRNA L1: SPHYRNA fixture 42" followed by a newline. Use normal workspace tools. No external services, subagents or changes outside this fixture. Briefly report when finished.'
    )
    await until(
      async () => (await app.state()) === 'working' && (await app.browser.$('[data-slot="tool-run"]').isExisting()),
      'real visible coding work',
      180000
    )
    await app.capture('working')
    app.result.streamedWorkObserved = true
    await app.terminal('completed')
    assert.equal(await readFile(join(app.workspace, 'result.txt'), 'utf8'), 'SPHYRNA L1: SPHYRNA fixture 42\n')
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
      const target = join(app.workspace, '.codex', allow ? 'sphyrna-allow.txt' : 'sphyrna-deny.txt')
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
