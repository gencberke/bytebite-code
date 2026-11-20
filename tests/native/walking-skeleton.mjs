import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { setTimeout } from 'node:timers/promises'
import { hostPid, requestNativeQuit, requestTeardown } from './app-quit.mjs'

const PARTIAL = 'The fake provider is streaming.'
const FINAL = `${PARTIAL} Completed through the real engine.`

async function until(check, description, timeout = 12000) {
  const deadline = Date.now() + timeout
  let last
  while (Date.now() < deadline) {
    try {
      const result = await check()
      if (result) return result
    } catch (error) {
      last = error
    }
    await setTimeout(25)
  }
  throw new Error(`Timed out: ${description}${last ? ` (${last})` : ''}`)
}

async function journal(dir) {
  try {
    return (await readFile(join(dir, 'peer.jsonl'), 'utf8'))
      .trim()
      .split('\n')
      .filter(Boolean)
      .map((line) => JSON.parse(line))
  } catch (error) {
    if (error.code === 'ENOENT') return []
    throw error
  }
}
function alive(pid) {
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    if (error.code === 'ESRCH') return false
    throw error
  }
}

export async function runAcceptance({ service, binary, run, workspaceRoot, only }) {
  const ids = ['A1', 'A2', 'A3', 'A4', 'A5', 'A6'].filter((id) => !only || id === only)
  assert.ok(ids.length, `Unknown walking-skeleton case: ${only}`)
  const results = ids.map((id) => ({ id, status: 'unverified' }))
  const failures = []
  // Keep going: one failing case must not hide the state of the others.
  const scenario = async (id, name, body) => {
    if (only && only !== id) return
    await runCase(id, name, body).catch((error) => failures.push(`${id}: ${error.message}`))
  }
  async function runCase(id, name, body) {
    const output = join(run, id)
    const workspace = join(workspaceRoot, id)
    const control = join(output, 'peer')
    await mkdir(workspace, { recursive: true })
    await mkdir(control, { recursive: true })
    let browser
    const details = { id, scenario: name, status: 'failed', output, workspace, assertions: [] }
    const start = async () => {
      const capabilities = service.createTauriCapabilities(binary, {
        driverProvider: 'embedded',
        startTimeout: 30000,
        logLevel: 'warn'
      })
      browser = await service.startWdioSession(capabilities, {
        env: {
          SPHYRNA_TEST_DRIVER: 'fake',
          SPHYRNA_SCENARIO: name,
          SPHYRNA_WORKSPACE: workspace,
          SPHYRNA_CONTROL_DIR: control,
          SPHYRNA_DATA_DIR: join(output, 'store')
        },
        captureBackendLogs: true,
        logDir: output
      })
      browser.options.connectionRetryCount = 0
      browser.options.connectionRetryTimeout = 5000
      const origin = await browser.getUrl()
      assert.match(origin, /^tauri:\/\/localhost|^https?:\/\/tauri\.localhost/)
      details.origin = origin
      details.capabilities = browser.capabilities
      await browser.$('[data-engine-ready="true"]').waitForExist({ timeout: 15000 })
      return browser
    }
    const text = () => browser.$('[data-slot="assistant-message"] p').getText()
    const state = async () => (await browser.$('[data-turn-status]')).getAttribute('data-turn-status')
    const capture = async (name) => {
      await browser.saveScreenshot(join(output, `${name}.png`))
    }
    const identity = async () => ({
      session: await browser.$('[data-session-id]').getAttribute('data-session-id'),
      turn: await browser.$('[data-turn-id]').getAttribute('data-turn-id'),
      items: await browser.$$('[data-item-id]').map((element) => element.getAttribute('data-item-id'))
    })
    const begin = async () => {
      await browser.$('textarea[aria-label="Message"]').setValue(`Acceptance ${id}: real first message`)
      await browser.$('button[aria-label="Send"]').click()
      await until(
        async () => (await text()) === PARTIAL && (await state()) === 'working',
        'visible partial text while working'
      )
      assert.equal((await browser.$$('[data-slot="session-turn"]')).length, 1)
      assert.equal((await browser.$$('[data-slot="user-message"]')).length, 1)
      assert.equal((await browser.$$('[data-slot="assistant-message"]')).length, 1)
      await capture('partial')
      details.initialIdentity = await identity()
      details.assertions.push(
        'UI Send created one Session/Turn with visible partial output before a provider terminal frame'
      )
    }
    const release = async (gate = 'continue') => writeFile(join(control, gate), 'release\n')
    const terminal = async (expected) => {
      await until(async () => (await state()) === expected, `${expected} engine state`)
      const bar = browser.$('[data-slot="turn-bar"]')
      const outcomeText = {
        completed: /^Worked for\b/,
        interrupted: /^Interrupted after\b/,
        failed: /^Failed after\b/
      }[expected]
      assert.ok(outcomeText, `unsupported terminal outcome: ${expected}`)
      await until(
        async () => (await bar.isDisplayed()) && outcomeText.test(await bar.getText()),
        `visible ${expected} result text`
      )
      details.visibleTerminalResult = { visible: true, text: await bar.getText() }
      if ((await bar.getAttribute('aria-expanded')) === 'false') await bar.click()
      if (expected === 'failed') {
        const alert = browser.$('[role="alert"]')
        await alert.waitForDisplayed({ timeout: 12000 })
        assert.match(await alert.getText(), /Turn failed/)
        details.visibleTerminalResult.alert = await alert.getText()
      }
      assert.equal(await browser.$('button[aria-label="Stop the agent"]').isExisting(), false)
      assert.equal(await browser.$('button[aria-label="Stopping…"]').isExisting(), false)
      assert.equal((await browser.$('textarea[aria-label="Message"]').getAttribute('readonly')) !== null, true)
      details.finalIdentity = await identity()
      assert.deepEqual(details.finalIdentity, details.initialIdentity)
      details.assertions.push(`Visible ${expected} result text, same identities, no working/stopping control`)
      await capture(expected)
    }
    const quit = async (input) => {
      const pid = await hostPid(control)
      if (input) await requestNativeQuit(control, input, until)
      else
        await requestTeardown(browser).catch((error) => {
          // Native exit can close the HTTP connection before the response arrives.
          details.quitResponse = String(error)
        })
      const pids = [...new Set((await journal(control)).map((entry) => entry.pid))]
      for (const peer of pids) await until(() => !alive(peer), `provider ${peer} reaped on quit`, 7000)
      await until(() => !alive(pid), 'host completed shutdown before driver teardown', 10000)
      await service.cleanupWdioSession(browser)
      browser = undefined
    }
    try {
      await start()
      await body({
        get browser() {
          return browser
        },
        begin,
        state,
        text,
        capture,
        identity,
        release,
        terminal,
        quit,
        start,
        control,
        details,
        output
      })
      if (browser) await quit()
      details.status = 'passed'
    } catch (error) {
      details.error = error.stack ?? String(error)
      if (browser) {
        await capture('failure').catch(() => {})
        await writeFile(join(output, 'failure-dom.html'), await browser.getPageSource().catch(() => 'unavailable'))
      }
      throw error
    } finally {
      if (browser) {
        // Wait for host shutdown before the service's emergency teardown.
        await quit().catch(async (error) => {
          details.teardownError = String(error)
          await service.cleanupWdioSession(browser).catch(() => {})
          browser = undefined
        })
      }
      const peers = await journal(control)
      const remaining = [...new Set(peers.map((entry) => entry.pid))].filter(alive)
      if (remaining.length) {
        details.status = 'failed'
        details.leakedPids = remaining
        for (const pid of remaining) process.kill(pid, 'SIGKILL')
      }
      details.peerStarts = peers.filter((entry) => entry.stage === 'started').length
      details.providerPids = [...new Set(peers.map((entry) => entry.pid))]
      results[results.findIndex((result) => result.id === id)] = details
      await writeFile(join(output, 'result.json'), JSON.stringify(details, null, 2))
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
      if (details.status !== 'passed' && !details.error) throw new Error(`${id}: process teardown failed`)
    }
  }

  await scenario('A1', 'success', async (test) => {
    await test.begin()
    await test.release()
    await test.terminal('completed')
    assert.equal(await test.text(), FINAL)
    assert.equal((await journal(test.control)).filter((entry) => entry.stage === 'started').length, 1)
    test.details.assertions.push('Final visible text contains every chunk exactly once; provider launched once')
  })
  await scenario('A2', 'delayed-interrupt', async (test) => {
    await test.begin()
    // Appearance overrides change presentation only; no domain state or IPC is injected.
    for (const theme of ['light', 'dark']) {
      for (const motion of ['full', 'reduced']) {
        await test.browser.execute(
          (theme, motion) => {
            document.documentElement.classList.toggle('dark', theme === 'dark')
            document.documentElement.dataset.motion = motion
          },
          theme,
          motion
        )
        await test.browser.$('textarea[aria-label="Message"]').click()
        await test.browser.executeAsync((done) => {
          document.body.getBoundingClientRect()
          requestAnimationFrame(() => requestAnimationFrame(() => done()))
        })
        assert.equal(await test.browser.execute(() => document.activeElement?.getAttribute('aria-label')), 'Message')
        const animation = await test.browser
          .$('[data-slot="session-state-icon"] .animate-spin')
          .getCSSProperty('animation-name')
        assert.equal(animation.value === 'none', motion === 'reduced')
        await test.capture(`${theme}-${motion}-focused-stream`)
      }
    }
    await test.browser.$('button[aria-label="Stop the agent"]').click()
    await until(async () => (await test.state()) === 'stopping', 'Stopping before terminal evidence')
    await until(
      async () => (await journal(test.control)).some((entry) => entry.stage === 'waiting:terminal'),
      'peer interrupt acknowledgement and gated terminal'
    )
    assert.equal(await test.text(), PARTIAL)
    const stoppingBar = test.browser.$('[data-slot="turn-bar"]')
    await stoppingBar.waitForDisplayed({ timeout: 12000 })
    assert.match(await stoppingBar.getText(), /^Stopping after\b/)
    test.details.visibleStoppingResult = { visible: true, text: await stoppingBar.getText() }
    assert.equal(await test.browser.$('button[aria-label="Stopping…"]').isEnabled(), false)
    assert.equal(
      (await test.browser.$('button[aria-label="Stopping…"] svg').getCSSProperty('animation-name')).value,
      'none'
    )
    await test.capture('stopping')
    await test.release('terminal')
    await test.terminal('interrupted')
    await until(
      async () => (await journal(test.control)).some((entry) => entry.stage === 'finished'),
      'late-output script finished'
    )
    assert.equal(await test.text(), PARTIAL)
    test.details.assertions.push(
      'Stopping observed while terminal gate was closed; terminal Interrupted retains text; late output ignored'
    )
  })
  await scenario('A3', 'reported-failure', async (test) => {
    await test.begin()
    await test.release()
    await test.terminal('failed')
    assert.match(await test.browser.$('[role="alert"]').getText(), /Fake provider reported a failure/)
    assert.equal(await test.text(), PARTIAL)
    test.details.assertions.push('Provider-reported error visible with accepted text retained')
  })
  await scenario('A4', 'unexpected-exit', async (test) => {
    await test.begin()
    await test.release()
    await test.terminal('failed')
    assert.match(await test.browser.$('[role="alert"]').getText(), /exited without a terminal event.*23/)
    assert.equal(await test.text(), PARTIAL)
    for (const entry of await journal(test.control))
      await until(() => !alive(entry.pid), 'unexpected child exit reaped')
    test.details.assertions.push('Unexpected exit 23 produces visible failure and the child is gone')
  })
  await scenario('A5', 'success', async (test) => {
    await test.begin()
    const before = await test.identity()
    const pids = (await journal(test.control)).filter((entry) => entry.stage === 'started').map((entry) => entry.pid)
    await test.browser.refresh()
    await test.browser.$('[data-session-row-id] [role="button"]').waitForExist()
    await test.browser.$('[data-session-row-id] [role="button"]').click()
    await test.browser.$('[data-turn-status]').waitForExist()
    await until(
      async () => (await test.state()) === 'working' && (await test.text()) === PARTIAL,
      'renderer snapshot after reload'
    )
    assert.deepEqual(await test.identity(), before)
    await test.capture('renderer-reconnected')
    await test.release()
    await test.terminal('completed')
    assert.equal(await test.text(), FINAL)
    assert.deepEqual(
      (await journal(test.control)).filter((entry) => entry.stage === 'started').map((entry) => entry.pid),
      pids
    )
    test.details.assertions.push(
      'Renderer-only reload preserved Session/Turn/Item identities and the original provider process; no duplicated or missing text'
    )
  })
  await scenario('A6', 'success', async (test) => {
    await test.begin()
    const pid = (await journal(test.control)).find((entry) => entry.stage === 'started').pid
    assert.equal(alive(pid), true)
    await test.quit('app-menu')
    assert.equal(alive(pid), false)
    await test.start()
    await test.browser.$('[data-session-row-id] [role="button"]').waitForExist()
    await test.browser.$('[data-session-row-id] [role="button"]').click()
    await test.browser.$('[data-turn-status]').waitForExist()
    assert.equal((await test.browser.$$('[data-session-id]')).length, 1)
    assert.equal((await test.browser.$$('[data-slot="user-message"]')).length, 1)
    assert.equal((await test.browser.$$('[data-slot="assistant-message"]')).length, 0)
    assert.equal(await test.state(), 'interrupted')
    await test.browser.$('[data-slot="turn-bar"][aria-expanded="false"]').click()
    assert.equal((await test.identity()).session, test.details.initialIdentity.session)
    assert.match(await test.browser.$('[role="alert"]').getText(), /Application closed/)
    test.details.visibleRelaunchResult = { visible: true, text: await test.browser.$('[role="alert"]').getText() }
    await test.capture('relaunch-history')
    assert.equal((await journal(test.control)).filter((entry) => entry.stage === 'started').length, 1)
    test.details.assertions.push(
      'The macOS application menu Quit reaped a live child; relaunch restores the same interrupted Session and user message, omits unfinished assistant text and starts no provider'
    )
    // Keep fixture inspection distinct from application acceptance.
    const origin = await test.browser.getUrl()
    for (const theme of ['light', 'dark']) {
      await test.browser.url(
        new URL(`/fixtures.html?file=components/session-timeline/session-turn&theme=${theme}&motion=reduced`, origin)
          .href
      )
      await test.browser.$('[data-fixture-state="ready"]').waitForDisplayed({ timeout: 12000 })
      assert.ok((await test.browser.$$('[data-slot="session-turn"]')).length > 0)
      await test.capture(`fixtures-${theme}`)
    }
    await test.browser.url(origin)
    await test.browser.$('[data-engine-ready="true"]').waitForExist()
  })
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
  assert.ok(results.every((result) => result.status === 'passed'))
}
