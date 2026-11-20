import assert from 'node:assert/strict'
import { execFileSync, spawn } from 'node:child_process'
import { copyFile, readFile, writeFile, mkdir } from 'node:fs/promises'
import { join } from 'node:path'
import { fileDiffRows, copyFileDiff } from './file-diff.mjs'
import { CodexApp, until, exists, jsonLines, alive } from './codex-app.mjs'
import { closeProviders, openProviders, providerRow } from './provider-profiles.mjs'
export async function runCodexAcceptance({ service, binary, run, only }) {
  await mkdir(run, { recursive: true })
  const results = ['C1', 'C2-command', 'C2-file', 'C2-permission', 'C3', 'C4', 'C5-exit', 'C5-capability', 'C6'].map(
    (id) => ({ id, status: 'unverified' })
  )
  if (only && !results.some((r) => r.id === only)) throw new Error(`Unknown Codex native case: ${only}`)
  const failures = []
  const scenario = async (id, script, body, customize) => {
    if (only && id !== only) return
    const app = new CodexApp(service, binary, run, id, script)
    customize?.(app)
    try {
      await app.run(body)
    } catch (error) {
      // Keep going: one failing case must not hide the state of the others.
      failures.push(`${id}: ${error.message}`)
    } finally {
      results[results.findIndex((r) => r.id === id)] = app.result
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  await scenario(
    'C1',
    'setup',
    async (app) => {
      const error = async (pattern) => {
        await until(async () => pattern.test(await app.browser.$('[role="alert"]').getText()), 'actionable setup error')
        app.result.assertions.push(await app.browser.$('[role="alert"]').getText())
      }
      await error(/not available/)
      await copyFile(app.scriptedExecutable, app.executable)
      await app.retryProviderSetup()
      await error(/not signed in/)
      await app.gate('protocol-ready')
      await app.retryProviderSetup()
      await error(/not signed in/)
      await app.gate('auth-ready')
      await app.retryProviderSetup()
      await app.setup()
      await openProviders(app)
      app.result.discoveryExecutable = await (await providerRow(app, 'Codex', 'ready')).getText()
      assert.ok(app.result.discoveryExecutable.includes(app.executable))
      await closeProviders(app)
      const passive = await jsonLines(join(app.control, 'peer.jsonl'))
      assert.equal(
        passive.some((r) => r.stage === 'turn-started' || r.value.method === 'thread/start'),
        false
      )
      const sizes = passive
        .filter((r) => r.stage === 'sent' && ['sphyrna:config', 'sphyrna:models:0'].includes(r.value.id))
        .map((r) => ({ id: r.value.id, bytes: Buffer.byteLength(JSON.stringify(r.value)) }))
      assert.ok(sizes.length >= 2 && sizes.every((r) => r.bytes > 128 * 1024))
      app.result.passiveResponseSizes = sizes
      await app.send()
      await app.partial()
      assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
      await app.gate('continue')
      await app.terminal('completed', { expand: false })
      const bar = app.browser.$('[data-slot="turn-bar"]')
      assert.equal(await bar.getAttribute('aria-expanded'), 'false')
      assert.equal(await app.browser.$('[data-work-status="failed"]').isExisting(), false)
      assert.equal(await app.text(), 'Codex peer finished.')
      await bar.click()
      await app.expandWork()
      assert.ok(await app.browser.$('[data-work-status="failed"]').isExisting())
      await bar.click()
      assert.equal(await app.browser.$('[data-work-status="failed"]').isExisting(), false)
      assert.equal(await app.text(), 'Codex peer finished.')
      await app.expandWork()
      assert.equal(await readFile(join(app.workspace, 'ordinary.txt'), 'utf8'), 'ordinary\n')
      assert.equal(await app.text(), 'Codex peer finished.')
      assert.match((await app.browser.$$('[data-slot="tool-run"]').map((run) => run.getText())).join('\n'), /failed/i)
      assert.equal(
        (await jsonLines(join(app.control, 'peer.jsonl'))).filter((r) => r.stage === 'turn-started').length,
        1
      )
      assert.ok(
        (await app.records())
          .filter((r) => r.direction === 'spawn')
          .every((r) => r.message.executable === app.executable)
      )
      app.result.fileEffects = {
        ordinary: await readFile(join(app.workspace, 'ordinary.txt'), 'utf8'),
        discoveredExecutable: app.executable,
        noApproval: true
      }
      // Appearance evidence stays separate from the preceding connected flow.
      const origin = await app.browser.getUrl()
      for (const theme of ['light', 'dark']) {
        await app.browser.url(
          new URL(`/fixtures.html?file=components/new-session/launch-connection&theme=${theme}&motion=reduced`, origin)
            .href
        )
        await app.browser.$('[data-fixture-state="ready"]').waitForDisplayed({ timeout: 15000 })
        for (const section of await app.browser.$$('[data-fixture-state="ready"] > div > section')) {
          const name = await section.$('h2').getText()
          await section.scrollIntoView()
          await app.capture(`setup-fixture-${name}-${theme}`)
        }
      }
      await app.browser.url(origin)
      await app.browser.$('[data-engine-ready="true"]').waitForExist()
    },
    (app) => {
      app.discoveryRoot = join(app.control, 'discovery')
      app.executable = join(app.discoveryRoot, 'home', '.local', 'bin', 'codex')
    }
  )
  for (const type of ['command', 'file', 'permission'])
    await scenario(`C2-${type}`, `approval-${type}`, async (app) => {
      await app.setup()
      if (type === 'file') {
        await writeFile(
          join(app.workspace, 'updated.txt'),
          '-- count\nkeep\nfiller 3\nfiller 4\nfiller 5\nfiller 6\nfiller 7\nold last\n'
        )
        await writeFile(join(app.workspace, 'deleted.txt'), '+++ old content\n')
      }
      await app.send()
      await app.partial()
      await app.approval()
      const identity = await app.identity()
      const before = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
      assert.equal(await exists(join(app.workspace, 'approved.txt')), false)
      if (type === 'file') {
        const updated = await readFile(join(app.workspace, 'updated.txt'), 'utf8')
        const deleted = await readFile(join(app.workspace, 'deleted.txt'), 'utf8')
        assert.equal(updated, '-- count\nkeep\nfiller 3\nfiller 4\nfiller 5\nfiller 6\nfiller 7\nold last\n')
        assert.equal(deleted, '+++ old content\n')
        app.result.updateDisk = { beforeApproval: { updated, deleted } }
      }
      assert.equal(
        await app.browser.execute(() => document.activeElement?.getAttribute('aria-label')),
        'Approval request'
      )
      if (type === 'command') await app.appearance('approval')
      await app.browser.refresh()
      await app.selectSession()
      await app.approval()
      assert.deepEqual(await app.identity(), identity)
      await app.choose({ permission: 'Allow for turn', command: 'Run once', file: 'Allow once' }[type])
      await until(
        async () => (await jsonLines(join(app.control, 'peer.jsonl'))).some((r) => r.stage === 'answer'),
        'native response received'
      )
      await until(
        async () => await app.browser.$('[data-response-submitted="true"]').isExisting(),
        'engine submitted response'
      )
      const record = (await jsonLines(join(app.control, 'peer.jsonl'))).find((r) => r.stage === 'answer')
      if (type === 'permission') {
        assert.equal(record.value.scope, 'turn')
        assert.ok(record.value.permissions.fileSystem)
      } else assert.equal(record.value.decision, 'accept')
      assert.equal(await exists(join(app.workspace, 'approved.txt')), false)
      await app.capture('response-submitted')
      await app.browser.refresh()
      await app.selectSession()
      await until(
        async () => await app.browser.$('[data-response-submitted="true"]').isExisting(),
        'response-in-flight restored after reload'
      )
      assert.deepEqual(await app.identity(), identity)
      const decline = type === 'command' ? 'Decline' : 'Deny'
      assert.equal(await app.browser.$(`button[aria-label="${decline}"]`).isEnabled(), false)
      await app.gate('resolution')
      await app.terminal('completed')
      assert.equal(await readFile(join(app.workspace, 'approved.txt'), 'utf8'), 'approved\n')
      await app.browser.$('[data-slot="request-receipt"]').waitForDisplayed({ timeout: 15000 })
      app.result.receipt = await app.browser.$('[data-slot="request-receipt"]').getText()
      assert.match(app.result.receipt, /Resolved/)
      if (type === 'command') await app.appearance('receipt-tools')
      if (type === 'file') {
        const file = app.browser.$('[data-slot="file-change-card"]')
        assert.match(await file.getText(), /Created/)
        assert.match(await file.getText(), /\+1/)
        await file.$('button').click()
        await until(
          async () => (await fileDiffRows(app, 0)).some((row) => row[2] === 'approved'),
          'created file diff visible'
        )
        await app.capture('file-change-expanded')
        const cards = await app.browser.$$('[data-slot="file-change-card"]')
        assert.equal(cards.length, 3)
        const update = cards[1]
        assert.match(await update.getText(), /Edited\s*updated\.txt/)
        assert.match(await update.getText(), /\+2/)
        assert.match(await update.getText(), /−2/)
        await update.$('button').click()
        const rows = await until(async () => {
          const rows = await fileDiffRows(app, 1)
          return rows.length === 5 ? rows : false
        }, 'five visible update diff rows')
        assert.deepEqual(rows, [
          ['1', '-', '-- count'],
          ['1', '+', '++ count'],
          ['2', ' ', 'keep'],
          ['8', '-', 'old last'],
          ['8', '+', 'new last']
        ])
        assert.equal(
          await readFile(join(app.workspace, 'updated.txt'), 'utf8'),
          '++ count\nkeep\nfiller 3\nfiller 4\nfiller 5\nfiller 6\nfiller 7\nnew last\n'
        )
        assert.equal(await exists(join(app.workspace, 'deleted.txt')), false)
        app.result.updateDisk.afterApproval = {
          updated: await readFile(join(app.workspace, 'updated.txt'), 'utf8'),
          deletedAbsent: true
        }
        await cards[2].$('button').click()
        await until(
          async () => (await fileDiffRows(app, 2)).some((row) => row[2] === '+++ old content'),
          'deleted file diff visible'
        )
        app.result.updateRows = rows
        await app.capture('update-diff-expanded')
        app.result.diffDom = await app.browser.execute(() => {
          const body = document.querySelector('[data-slot="file-change-card"] [data-slot="diff-lines"]')
          const nodes = [body, ...body.querySelectorAll('*')]
          const shadow = body.querySelector('diffs-container')?.shadowRoot
          if (shadow)
            nodes.push(
              ...shadow.querySelectorAll('pre,code,[data-code],[data-gutter],[data-line],[data-column-number]')
            )
          return nodes.slice(0, 25).map((node) => {
            const css = getComputedStyle(node),
              box = node.getBoundingClientRect()
            return {
              tag: node.tagName,
              attributes: node.getAttributeNames().filter((name) => name.startsWith('data-')),
              height: box.height,
              top: box.top,
              background: css.backgroundColor,
              padding: css.padding,
              margin: css.margin,
              diffsBg: css.getPropertyValue('--diffs-bg'),
              codeBg: css.getPropertyValue('--chat-code-surface'),
              scrollbarGutter: css.getPropertyValue('--diffs-scrollbar-gutter')
            }
          })
        })
        await app.appearance('file-diff')
        await app.browser.setWindowSize(760, 700)
        await app.appearance('file-diff-narrow')
        await app.browser.setWindowSize(1280, 850)
        await copyFileDiff(app, 0, '+approved')
        await copyFileDiff(app, 1, '--- count\n+++ count\n keep\n...\n-old last\n+new last')
        await copyFileDiff(app, 2, '-+++ old content')
        app.result.assertions.push(
          'Add/update/delete diff rows, hunk line numbers, literal diff-prefix source text and exact OS clipboard contents'
        )
      }
      assert.equal((await jsonLines(join(app.control, 'peer.jsonl'))).filter((r) => r.stage === 'answer').length, 1)
      assert.equal(
        (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length,
        before.length
      )
      app.result.fileEffects = { beforeResponse: false, afterResponse: 'approved\n' }
      app.result.assertions.push(
        'Same ids/runtime on both pending and submitted reloads; exact one-time native choice, one response, truthful resolved receipt'
      )
    })
  await scenario('C3', 'approval-permission-string', async (app) => {
    await app.setup()
    await app.send()
    await app.approval()
    await app.choose('Deny')
    await until(
      async () => (await jsonLines(join(app.control, 'peer.jsonl'))).some((r) => r.stage === 'answer'),
      'native denial'
    )
    const answer = (await jsonLines(join(app.control, 'peer.jsonl'))).find((r) => r.stage === 'answer')
    assert.deepEqual(answer.value, { permissions: {}, scope: 'turn' })
    await app.gate('resolution')
    await app.terminal('completed')
    assert.equal(await exists(join(app.workspace, 'approved.txt')), false)
    app.result.fileEffects = { deniedFileAbsent: true }
    app.result.assertions.push('String native id preserved; empty permission grant; provider continued after denial')
  })
  await scenario('C4', 'approval-command', async (app) => {
    await app.setup()
    await app.send()
    await app.partial()
    await app.approval()
    await app.browser.$('button[aria-label="Stop the agent"]').click()
    await until(async () => (await app.state()) === 'stopping', 'Stopping while approval terminal is gated')
    assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
    await app.browser.$('[data-slot="request-receipt"]').waitForDisplayed({ timeout: 15000 })
    assert.match(await app.browser.$('[data-slot="request-receipt"]').getText(), /Cancelled/)
    assert.match(await app.browser.$('[data-slot="turn-bar"]').getText(), /^Stopping/)
    await app.capture('stopping')
    await app.gate('interrupt-terminal')
    await app.terminal('interrupted')
    assert.equal((await jsonLines(join(app.control, 'peer.jsonl'))).filter((r) => r.stage === 'answer').length, 0)
    assert.equal(await exists(join(app.workspace, 'approved.txt')), false)
    app.result.assertions.push(
      'Pending Request cancelled; no grant sent; text/work retained until actual interrupt terminal'
    )
  })
  for (const [id, script, pattern] of [
    ['C5-exit', 'failure', /exited|stdout/],
    ['C5-capability', 'unsupported', /Unsupported blocking Codex capability/]
  ])
    await scenario(id, script, async (app) => {
      await app.setup()
      await app.send()
      await app.partial()
      await app.approval()
      await app.gate('continue')
      await app.terminal('failed')
      assert.match(app.result.error, pattern)
      if (id === 'C5-exit') {
        const notice = app.browser.$('[data-slot="toned-notice"][role="alert"]')
        assert.equal(await notice.$('pre').isExisting(), false)
        await notice.$('button=Details').click()
        assert.equal(await notice.$('pre').getText(), 'Error: permission denied while loading fixture 私')
      }
      assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
      assert.match(await app.browser.$('[data-slot="request-receipt"]').getText(), /No longer answerable/)
      assert.ok((await app.text()).includes('Codex peer is working.'))
      assert.equal(await app.browser.$('[data-work-status="running"]').isExisting(), false)
      assert.ok(await app.browser.$('[data-work-status="unknown"]').isExisting())
      assert.match(
        (await app.browser.$$('[data-slot="tool-run"]').map((run) => run.getText())).join('\n'),
        /outcome unconfirmed/i
      )
      await app.appearance('failed-work')
    })
  await scenario('C6', 'running', async (app) => {
    const sentinel = spawn('/bin/sleep', ['120'], { stdio: 'ignore' })
    const sentinelExited = new Promise((resolve, reject) => {
      sentinel.once('exit', resolve)
      sentinel.once('error', reject)
    })
    const processState = (pid) =>
      execFileSync('/bin/ps', ['-p', String(pid), '-o', 'pid=,ppid=,pgid=,lstart=,stat='], { encoding: 'utf8' }).trim()
    let detached
    let birth
    app.result.ownership = { sentinelPid: sentinel.pid }
    try {
      await app.setup()
      await app.send()
      await app.partial()
      await until(
        async () => (await jsonLines(join(app.control, 'peer.jsonl'))).some((r) => r.stage === 'work-child'),
        'external work child started'
      )
      const peer = (await jsonLines(join(app.control, 'peer.jsonl'))).find((r) => r.stage === 'work-child').value.pid
      assert.equal(alive(peer), true)
      await app.gate('detach-now')
      detached = await until(async () => {
        const pid = Number(await readFile(join(app.control, 'detached.pid'), 'utf8'))
        return Number.isInteger(pid) && pid > 1 ? pid : undefined
      }, 'double-forked work reparented')
      birth = execFileSync('/bin/ps', ['-p', String(detached), '-o', 'lstart='], { encoding: 'utf8' })
      const before = processState(detached)
      assert.equal(Number(before.split(/\s+/)[1]), 1)
      assert.ok(alive(detached) && alive(sentinel.pid))
      app.result.ownership.beforeQuit = { detachedPid: detached, detachedProcess: before, separateGroupPid: peer }
      const closing = Date.now()
      await app.close()
      app.result.ownership.cleanupMs = Date.now() - closing
      await app.gate('after-cleanup')
      assert.equal(alive(peer), false)
      assert.equal(alive(detached), false)
      assert.equal(await exists(join(app.control, 'after-cleanup.txt')), false)
      assert.equal(alive(sentinel.pid), true)
      app.result.ownership.afterQuit = {
        detachedAlive: false,
        delayedEffect: false,
        sentinelAlive: true,
        kernelIdentity: (await app.records()).find((r) => r.direction === 'owned-child' && r.message.pid === detached)
          ?.message
      }
      assert.equal(await readFile(join(app.workspace, 'ordinary.txt'), 'utf8'), 'ordinary\n')
      await app.open()
      await app.selectSession()
      assert.equal(await app.browser.$('[data-session-id]').isExisting(), true)
      assert.equal(await app.state(), 'interrupted')
      assert.equal(await app.text(), '')
      assert.deepEqual((await app.identity()).session, app.result.initialIdentity.session)
      await app.capture('relaunch-history')
      app.result.fileEffects = { priorWriteRetained: true }
      app.result.assertions.push(
        'Acceptance shutdown cleaned reparented/double-forked work and separate process group; no delayed effect; unrelated sentinel survived; relaunch restores interrupted history and omits unfinished text with prior disk write retained'
      )
    } finally {
      let emergencyKill = false
      try {
        if (detached && alive(detached)) {
          const current = execFileSync('/bin/ps', ['-p', String(detached), '-o', 'lstart='], { encoding: 'utf8' })
          if (current === birth) {
            process.kill(detached, 'SIGKILL')
            emergencyKill = true
          }
          await until(() => !alive(detached), 'probe-owned detached work reaped in failure teardown', 3000)
        }
      } finally {
        sentinel.kill('SIGKILL')
        await until(
          () => sentinel.exitCode !== null || sentinel.signalCode !== null,
          'sentinel reaped in teardown',
          3000
        )
        await sentinelExited
        app.result.ownership.failureTeardown = {
          emergencyKill,
          detachedAbsent: !detached || !alive(detached),
          sentinelReaped: !alive(sentinel.pid)
        }
      }
    }
  })
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
}
