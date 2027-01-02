import { chooseMode } from './work-modes.mjs'
import { pastePhoto } from './attachments.mjs'
import assert from 'node:assert/strict'
import { executableName } from '../../scripts/toolchain.mjs'
import { execFileSync } from 'node:child_process'
import { startSentinel, windowsParent } from './os-processes.mjs'
import { copyFile, readFile, realpath, writeFile, mkdir } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { fileDiffRows, copyFileDiff } from './file-diff.mjs'
import { CodexApp, until, exists, jsonLines, alive } from './codex-app.mjs'
import { backgroundTasks } from './background-tasks.mjs'
import { composerRetry } from './composer-retry.mjs'
import { closeProviders, openProviders, providerRow } from './provider-profiles.mjs'
import { passiveStartup } from './durable-history.mjs'
import { hostPid } from './app-quit.mjs'
import { hostWindow, pageWindow } from './window-visibility.mjs'
import { notificationRecord, turnOnNotifications } from './notifications.mjs'
import { sendWithSkill } from './slash-menu.mjs'

// Must match the scripted peer's STREAMED_CHUNKS, REPORTED_FAILURE and SILENT_EXIT_CODE.
const STREAMED_CHUNKS = ['Codex peer is working.', ' Second streamed chunk.', ' Third streamed chunk.']
const REPORTED_FAILURE = 'Scripted Codex reported a failure: fixture usage limit'
const SILENT_EXIT_CODE = 37
const peerJournal = (app) => jsonLines(join(app.control, 'peer.jsonl'))
const occurrences = (text, part) => text.split(part).length - 1
export async function runCodexAcceptance({ service, binary, run, only }) {
  await mkdir(run, { recursive: true })
  if (only === 'remote-access') {
    const { runRemoteAcceptance } = await import('./remote-access.mjs')
    return runRemoteAcceptance({ service, binary, run })
  }
  const quitOnClose = process.platform === 'win32' || process.platform === 'linux'
  const quitCase = quitOnClose ? 'C6-window-quit' : 'C6-menu'
  const backgroundCase = quitOnClose ? 'C7-minimize' : 'C7-window-close'
  const results = [
    'C1',
    'C1-stream',
    'C1-titled-work',
    'C1-send-retry',
    'C2-command',
    'C2-file',
    'C2-permission',
    'C3',
    'C4',
    'C4-background-tasks',
    'C5-exit',
    'C5-capability',
    'C5-reported',
    'C5-silent-exit',
    'C6',
    quitCase,
    'C7-window-layout',
    backgroundCase,
    'C7-window-close-confirm',
    'C8-notify-completed',
    'C8-notify-approval',
    'C9-skill',
    'C9-subagents'
  ].map((id) => ({ id, status: 'unverified' }))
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
      const layout = app.environment?.BYTEBITE_CODE_ACCEPTANCE_LAYOUT
      if (layout && process.platform === 'darwin') {
        const domain = basename(binary)
        const key = `NSWindow Frame ${layout}`
        // The acceptance host runs as a standalone executable with its own defaults domain.
        if (execFileSync('/usr/bin/defaults', ['read', domain], { encoding: 'utf8' }).includes(key))
          execFileSync('/usr/bin/defaults', ['delete', domain, key])
      }
      results[results.findIndex((r) => r.id === id)] = app.result
      await writeFile(join(run, 'results.json'), JSON.stringify(results, null, 2))
    }
  }
  await scenario(
    'C1',
    'setup',
    async (app) => {
      const check = () => app.browser.$('[data-slot="provider-setup"]').$('button=Check Codex')
      const error = async (pattern) => {
        await until(
          async () => (await check().isEnabled()) && pattern.test(await app.browser.$('[role="alert"]').getText()),
          'actionable setup error'
        )
        app.result.assertions.push(await app.browser.$('[role="alert"]').getText())
      }
      // The alert of the check before stays up while the next one runs. Reading it as the new
      // result would open the next gate under a check that is still starting its provider.
      const probes = join(app.control, 'version-probes.jsonl')
      const recheck = async () => {
        const before = (await exists(probes)) ? (await jsonLines(probes)).length : 0
        await app.retryProviderSetup()
        await until(async () => (await exists(probes)) && (await jsonLines(probes)).length > before, 'a new check')
      }
      await error(/not available/)
      await copyFile(app.scriptedExecutable, app.executable)
      await recheck()
      await error(/not signed in/)
      await app.gate('protocol-ready')
      await recheck()
      await error(/not signed in/)
      await app.gate('auth-ready')
      await app.retryProviderSetup()
      await app.setup()
      await openProviders(app)
      app.result.discoveryExecutable = await (await providerRow(app, 'Codex', 'ready')).getText()
      assert.ok(app.result.discoveryExecutable.includes(app.executable))
      await closeProviders(app)
      const passive = await jsonLines(join(app.control, 'peer.jsonl'))
      if (process.platform === 'win32') {
        const launches = passive.filter((r) => r.stage === 'spawned')
        assert.ok(launches.length)
        for (const launch of launches) assert.equal(launch.value.registered_core, false)
      }
      // Absence of a start means something only if the peer journaled the passive reads it did receive.
      assert.ok(
        passive.some((r) => r.stage === 'received' && r.value.id === 'bytebite-code:config'),
        'the peer journal recorded the passive config read'
      )
      assert.equal(
        passive.some((r) => r.stage === 'turn-started' || r.value.method === 'thread/start'),
        false
      )
      const sizes = passive
        .filter((r) => r.stage === 'sent' && ['bytebite-code:config', 'bytebite-code:models:0'].includes(r.value.id))
        .map((r) => ({ id: r.value.id, bytes: Buffer.byteLength(JSON.stringify(r.value)) }))
      assert.ok(sizes.length >= 2 && sizes.every((r) => r.bytes > 128 * 1024))
      app.result.passiveResponseSizes = sizes
      await app.send()
      await app.partial()
      assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
      await app.gate('continue')
      await app.terminal('completed', { expand: false })
      const bar = app.browser.$('[data-slot="turn-line"]')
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
      const spawns = (await app.records()).filter((r) => r.direction === 'spawn')
      assert.ok(spawns.length > 0, 'the adapter recorded at least one provider launch')
      assert.ok(spawns.every((r) => r.message.executable === app.executable))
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
      if (process.platform === 'win32') app.environment = { CODEX_WINDOWS_REGISTERED_CORE: 'parent-only' }
      app.discoveryRoot = join(app.control, 'discovery')
      app.executable = join(app.discoveryRoot, 'home', '.local', 'bin', executableName('codex'))
    }
  )
  await scenario('C1-stream', 'streamed', async (app) => {
    await app.setup()
    const journalBefore = (await peerJournal(app)).length
    const traceBefore = (await app.records()).length
    await app.send()
    await app.partial()
    assert.equal(await app.text(), STREAMED_CHUNKS[0])
    await app.gate('more')
    await until(
      async () => (await app.text()) === STREAMED_CHUNKS.join('') && (await app.state()) === 'working',
      'every streamed chunk visible while working'
    )
    await app.capture('streamed')
    await app.gate('continue')
    await app.terminal('completed')
    const text = await app.text()
    assert.equal(text, STREAMED_CHUNKS.join(''))
    for (const chunk of STREAMED_CHUNKS)
      assert.equal(occurrences(text, chunk.trim()), 1, `streamed chunk shown once: ${chunk}`)
    assert.equal((await app.browser.$$('[data-slot="assistant-message"]')).length, 1)
    const journal = (await peerJournal(app)).slice(journalBefore)
    // A usage limits read has its own short process and may start beside the Turn.
    const usageReads = new Set(journal.filter((r) => r.value?.method === 'account/rateLimits/read').map((r) => r.pid))
    const spawned = journal.filter((r) => r.stage === 'spawned' && !usageReads.has(r.pid))
    const turns = journal.filter((r) => r.stage === 'turn-started')
    assert.equal(spawned.length, 1, 'one provider process for the Turn')
    assert.equal(turns.length, 1, 'one Turn started')
    assert.equal(turns[0].pid, spawned[0].pid, 'the Turn ran in the process launched for it')
    assert.equal(journal.filter((r) => r.stage === 'conversation-started').length, 1)
    const spawns = (await app.records())
      .slice(traceBefore)
      .filter((r) => r.direction === 'spawn' && !usageReads.has(r.message.pid))
    assert.equal(spawns.length, 1, 'the adapter launched one app-server for the Turn')
    app.result.providerLaunches = { peer: spawned.map((r) => r.pid), adapter: spawns.map((r) => r.message.pid) }
    app.result.assertions.push(
      'Three streamed deltas shown while working; after the completed Item the visible text holds each chunk exactly once; one provider process launched for the Turn'
    )
  })
  await scenario('C1-titled-work', 'titled-work', async (app) => {
    await app.setup()
    await app.gate('hold-activity')
    await app.send()
    const { browser } = app
    const run = '[data-slot="tool-run"]'
    const thoughts = '[data-slot="reasoning-row"]'
    const liveSelector = `${run} [data-work-status="running"] [data-slot="tool-line"]`
    const header = `${run} > span > button`
    await until(
      async () => (await browser.$(header).getText()).includes('scripts/check.mjs'),
      'first command in header'
    )
    const height = await browser.$(run).getSize('height')
    assert.equal(await browser.$(liveSelector).isExisting(), false)
    await app.gate('finish-first')
    await until(async () => (await browser.$(header).getText()).includes('git status'), 'second command in header')
    assert.equal(await browser.$(run).getSize('height'), height)
    assert.equal(await browser.$(liveSelector).isExisting(), false)
    assert.equal(await browser.$('[data-slot="turn-line"] svg').isExisting(), false)
    await app.appearance('current-tool')
    const toggle = browser.$(`${run} > span > button`)
    await toggle.click()
    assert.match(await browser.$(liveSelector).getText(), /Running\s*git status/)
    assert.match(await browser.$(run).getText(), /scripts\/check.mjs[\s\S]*Running\s*git status/)
    await toggle.click()
    await app.gate('finish-command')
    await until(
      async () => (await browser.$('[data-slot="turn-work"]').getText()).includes('Ran 2 commands'),
      'two commands in one disclosure'
    )
    await until(async () => (await browser.$(header).getText()).includes('Thinking'), 'latest thought in header')
    assert.equal(await browser.$(run).getSize('height'), height)
    assert.equal((await browser.$$(run)).length, 1)
    assert.equal((await browser.$$(thoughts)).length, 0)
    assert.equal(await browser.$(`${run} > span > button`).getAttribute('aria-expanded'), 'false')
    await app.appearance('compact')
    await browser.$(`${run} > span > button`).click()
    await until(async () => (await browser.$$(`${run} ${thoughts}`)).length === 4, 'all thoughts expanded')
    await app.appearance('expanded')
    await app.gate('finish-activity')
    await app.terminal('completed')
    const command = app.browser.$('[data-slot="tool-run"]').$('[data-slot="tool-line"]').$('button')
    assert.match(await command.getText(), /^Ran\s*scripts\/check\.mjs\s*exit 0$/)
    assert.doesNotMatch(await command.getText(), /--quick/)
    await command.click()
    await until(
      async () => (await app.browser.$('[data-turn-status]').getText()).includes('node scripts/check.mjs --quick'),
      'full command visible in detail'
    )
    const rows = await app.browser.$$('[data-slot="reasoning-row"]')
    assert.equal(rows.length, 4)
    const paragraphs = []
    for (const row of rows) {
      await row.$('button').click()
      paragraphs.push(await row.$('p').getText())
    }
    assert.deepEqual(paragraphs, [
      'Compare the results.',
      'Check the output.',
      'Review the command.',
      'Check the files.'
    ])
    await app.capture('work-details')
    const origin = await browser.getUrl()
    for (const state of ['compactActivity', 'expandedActivity', 'runningActivity']) {
      await browser.url(
        new URL(`/fixtures.html?file=components/session-timeline/tool-run&state=${state}&bare=1`, origin).href
      )
      await browser.$('[data-fixture-root]').waitForExist()
      await app.appearance('fixture-' + state)
    }
    await browser.url(origin)
    await browser.$('[data-engine-ready="true"]').waitForExist()
    app.result.assertions.push(
      'Command detail retained the full shell line. One live group kept the latest thought visible and restored four readable thoughts on expansion.'
    )
  })
  await scenario('C1-send-retry', 'ordinary', composerRetry)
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
      await app.reload()
      await app.selectSession()
      await app.approval()
      assert.deepEqual(await app.identity(), identity)
      await app.choose({ permission: 'Allow for this turn', command: 'Run once', file: 'Allow once' }[type])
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
      await app.reload()
      await app.selectSession()
      await until(
        async () => await app.browser.$('[data-response-submitted="true"]').isExisting(),
        'response-in-flight restored after reload'
      )
      assert.deepEqual(await app.identity(), identity)
      assert.equal(await app.browser.$('button[aria-label="Decline"]').isEnabled(), false)
      await app.gate('resolution')
      await app.terminal('completed')
      assert.equal(await readFile(join(app.workspace, 'approved.txt'), 'utf8'), 'approved\n')
      await app.browser.$('[data-slot="request-receipt"]').waitForDisplayed({ timeout: 15000 })
      app.result.receipt = await app.browser.$('[data-slot="request-receipt"]').getText()
      assert.match(app.result.receipt, /Resolved/)
      if (type === 'command') await app.appearance('receipt-tools')
      if (type === 'file') {
        const files = app.browser.$('button*=3 files')
        await files.waitForDisplayed()
        if ((await files.getAttribute('aria-expanded')) === 'false') await files.click()
        const file = app.browser.$('[data-slot="file-change-card"]')
        await file.waitForDisplayed()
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
    await app.choose('Decline')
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
  // GEN-68: two linked subagent threads; one child asks to run a command, the other fails.
  await scenario('C9-subagents', 'subagents', async (app) => {
    await app.setup()
    await chooseMode(app, 'Auto')
    await app.send()
    const card = await app.approval()
    assert.match(card, /Ping: /, 'the card names the child that asks')
    const group = app.browser.$('[data-slot="child-work-group"]')
    await group.waitForDisplayed()
    assert.match(await group.getText(), /2 subagents/)
    // The parent has nothing left but to wait: its work folds and the wait call has no row.
    const lines = () => app.browser.$$('[data-slot="turn-line"]').map((line) => line.getText())
    await until(async () => /^Worked for .* · waiting for subagents$/.test((await lines())[0]), 'the parent waits')
    assert.equal((await lines()).length, 1)
    assert.doesNotMatch(await app.text(), /Wait for subagents/)
    assert.ok(await app.browser.$('button[aria-label="Stop the agent"]').isExisting(), 'the Turn is still open')
    await app.capture('child-awaiting-approval')
    await app.choose('Run once')
    await app.terminal('completed')
    assert.equal((await lines()).length, 1, 'the Turn ends as one')
    assert.doesNotMatch((await lines())[0], /waiting/)
    // Found again: the settled group may be a new node, and WebView2 reads a stale one as empty.
    assert.match(
      await app.browser.$('[data-slot="child-work-group"]').getText(),
      /1 failed/,
      'a settled group names what needs a look'
    )
    assert.doesNotMatch(await app.browser.$('body').getText(), /Codex activity/)
    const answers = (await jsonLines(join(app.control, 'peer.jsonl'))).filter((r) => r.stage === 'answer')
    assert.equal(answers.length, 1, "the child's approval was answered once, on its own id")
    await app.capture('children-settled')
    await app.browser.$('button[aria-label="Show side panel"]').click()
    const chooser = app.browser.$('[data-slot="panel-open-page"]')
    await chooser.$('button*=Subagents').waitForDisplayed()
    const offset = await chooser.execute((page) => {
      const search = page.querySelector('input').getBoundingClientRect()
      const tools = page.querySelector('ul').getBoundingClientRect()
      return (tools.top + tools.bottom - search.bottom - page.getBoundingClientRect().bottom) / 2
    })
    assert.ok(Math.abs(offset) < 10, 'the tool group is centered in the space below search')
    await app.appearance('panel-tools')
    await chooser.$('button*=Subagents').click()
    const agents = app.browser.$('[data-slot="subagents-panel"]')
    await agents.$('button*=Ping').waitForDisplayed()
    assert.match(await agents.$('button*=Ping').getText(), /gpt[- ]6[- ]sol/i, 'the child reports its resolved model')
    assert.match(await agents.$('button*=Pong').getText(), /gpt[- ]6[- ]luna/i, 'the other child keeps its spawn model')
    await app.appearance('child-models')
    app.result.assertions.push(
      "Codex's linked subagent threads showed as children of the parent Turn; the child's approval named it and was answered; the failed child shows its failure"
    )
  })
  await scenario('C4-background-tasks', 'multiplexed-background', backgroundTasks)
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
    assert.match(await app.browser.$('[data-slot="turn-line"]').getText(), /^Stopping/)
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
  await scenario('C5-reported', 'reported-failure', async (app) => {
    await app.setup()
    await pastePhoto(app, 'evidence.png')
    await app.send()
    await app.partial()
    await app.gate('continue')
    await app.terminal('failed')
    assert.match(app.result.error, /Turn failed/)
    assert.ok(app.result.error.includes(REPORTED_FAILURE), `provider error visible: ${app.result.error}`)
    assert.equal(await app.text(), STREAMED_CHUNKS[0])
    assert.equal(await app.browser.$('[data-work-status="running"]').isExisting(), false)
    assert.equal(await app.browser.$('button[aria-label="Stop the agent"]').isExisting(), false)
    app.result.assertions.push(
      "Provider-reported Turn failure shows the provider's error; accepted partial text retained"
    )
    const messages = () => app.browser.$$('[data-slot="user-message"]').map((message) => message.getText())
    const [sent] = await messages()
    await app.browser.$('button=Try again').click()
    await until(
      async () => (await app.browser.$$('[data-turn-status="failed"]').length) === 2,
      'the same message starts another Turn'
    )
    const texts = await messages()
    assert.equal(texts.length, 2)
    assert.equal(texts[1].split('\n')[0], sent.split('\n')[0])
    assert.equal(await app.browser.$$('button=Try again').length, 1, 'only the latest failed Turn offers it')
    const pictures = '[data-slot="saved-attachments"] button[aria-label="Inspect evidence.png"]'
    assert.equal(await app.browser.$$(pictures).length, 2, 'each Turn keeps its own copy of the picture')
    const field = app.browser.$('textarea[aria-label="Message"]')
    await field.click()
    await app.browser.keys('ArrowUp')
    await app.browser.$('ul[aria-label="Attachments"] button[aria-label="Inspect evidence.png"]').waitForDisplayed()
    assert.notEqual(await field.getValue(), '')
    app.result.assertions.push(
      'Try again sends the failed message and its picture as a new Turn; Up brings both back to the box'
    )
  })
  await scenario('C5-silent-exit', 'silent-exit', async (app) => {
    await app.setup()
    await app.send()
    await app.partial()
    const peer = (await peerJournal(app)).find((r) => r.stage === 'turn-started').pid
    assert.equal(alive(peer), true)
    await app.gate('continue')
    await app.terminal('failed')
    assert.equal((await peerJournal(app)).find((r) => r.stage === 'exiting')?.value.code, SILENT_EXIT_CODE)
    // The product names the exit, not its code; whether the code shows is recorded, not required.
    assert.match(app.result.error, /Turn failed/)
    assert.match(app.result.error, /Codex exited before the turn finished/)
    app.result.exitCodeShown = app.result.error.includes(String(SILENT_EXIT_CODE))
    assert.equal(await app.text(), STREAMED_CHUNKS[0])
    assert.equal(await app.browser.$('[data-work-status="running"]').isExisting(), false)
    await until(() => !alive(peer), 'exited provider child reaped', 10000)
    await app.gone({ required: true })
    app.result.assertions.push(
      `Provider exit ${SILENT_EXIT_CODE} without a terminal event shows a visible failure naming the exit; partial text retained; child gone`
    )
  })
  await scenario('C6', 'running', async (app) => {
    const windows = process.platform === 'win32'
    const sentinel = startSentinel()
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
      }, 'external work reports its PID')
      assert.ok(alive(detached) && alive(sentinel.pid))
      if (windows) {
        const provider = (await peerJournal(app)).find((row) => row.stage === 'turn-started').pid
        assert.notEqual(detached, peer)
        assert.equal(await windowsParent(detached), provider)
        assert.equal(await windowsParent(peer), provider)
        app.result.ownership.beforeQuit = { detachedPid: detached, provider, childPid: peer }
      } else {
        birth = execFileSync('/bin/ps', ['-p', String(detached), '-o', 'lstart='], { encoding: 'utf8' })
        if (process.platform === 'linux') {
          // Each provider has its own launcher subreaper. Match it to this
          // Turn and the staged host before checking the orphan's new parent.
          const provider = (await peerJournal(app)).find((row) => row.stage === 'turn-started').pid
          assert.ok((await app.records()).some((r) => r.direction === 'spawn' && r.message.pid === provider))
          const parent = (pid) => Number(processState(pid).split(/\s+/)[1])
          const supervisor = parent(provider)
          assert.equal(parent(supervisor), await hostPid(app.control))
          assert.equal(
            await realpath(`/proc/${supervisor}/exe`),
            await realpath(join(app.binary, '..', 'bytebite-code-launcher'))
          )
          assert.equal(parent(peer), provider)
          // The grandchild may have published its PID just before the intermediate parent exited.
          await until(() => parent(detached) === supervisor, 'the provider launcher adopts the detached work')
          app.result.ownership.beforeQuit = {
            detachedPid: detached,
            detachedProcess: processState(detached),
            separateGroupPid: peer,
            provider,
            supervisor
          }
        } else {
          const before = processState(detached)
          assert.equal(Number(before.split(/\s+/)[1]), 1)
          app.result.ownership.beforeQuit = { detachedPid: detached, detachedProcess: before, separateGroupPid: peer }
        }
      }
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
        windows
          ? 'Shutdown stopped both provider children and preserved the unrelated process. Relaunch restored interrupted history and the prior file write.'
          : 'Acceptance shutdown cleaned reparented/double-forked work and separate process group; no delayed effect; unrelated sentinel survived; relaunch restores interrupted history and omits unfinished text with prior disk write retained'
      )
    } finally {
      let emergencyKill = false
      try {
        if (!windows && detached && alive(detached)) {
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
  await scenario(quitCase, 'ordinary', async (app) => {
    await app.setup()
    const prompt = 'Read fixture.txt and keep working until the application quits.'
    await app.send(prompt)
    await app.partial()
    const peer = (await peerJournal(app)).find((r) => r.stage === 'turn-started').pid
    assert.equal(alive(peer), true)
    if (quitOnClose) {
      const host = await hostPid(app.control)
      await hostWindow(app.control, 'close')
      const quit = app.browser.$('button=Quit')
      await quit.waitForDisplayed()
      await quit.click().catch((error) => {
        app.result.quitResponse = String(error)
      })
      await app.gone({ required: true })
      await until(() => !alive(host), 'host exits after confirmed close', 10000)
      await app.service.cleanupWdioSession(app.browser)
      app.browser = undefined
    } else await app.quitFromMenu()
    assert.equal(alive(peer), false)
    const records = await app.records()
    await app.open()
    const startup = await passiveStartup(app, records)
    await app.selectSession(app.result.initialIdentity.session)
    assert.equal((await app.browser.$$('[data-session-id]')).length, 1)
    assert.equal(await app.state(), 'interrupted')
    const users = await app.browser.$$('[data-slot="user-message"]')
    assert.equal(users.length, 1)
    assert.ok((await users[0].getText()).includes(prompt), 'the accepted user message is restored')
    assert.equal((await app.browser.$$('[data-slot="assistant-message"]')).length, 0)
    assert.equal(await app.text(), '')
    const alerts = (await app.browser.$$('[role="alert"]').map((alert) => alert.getText())).join('\n')
    assert.match(alerts, /Application closed/)
    app.result.visibleRelaunchResult = { visible: true, text: alerts }
    await app.capture('relaunch-history')
    assert.deepEqual(await app.records(), startup, 'reading restored history starts no provider')
    assert.equal((await peerJournal(app)).filter((r) => r.stage === 'turn-started').length, 1)
    app.result.assertions.push(
      'Native Quit reaped the live provider; relaunch restores the same interrupted Session with its user message, no unfinished assistant text, the Application closed alert and no provider start'
    )
    // Fixture inspection stays separate from the preceding application flow.
    const origin = await app.browser.getUrl()
    for (const theme of ['light', 'dark']) {
      await app.browser.url(
        new URL(`/fixtures.html?file=components/session-timeline/session-turn&theme=${theme}&motion=reduced`, origin)
          .href
      )
      await app.browser.$('[data-fixture-state="ready"]').waitForDisplayed({ timeout: 15000 })
      assert.ok((await app.browser.$$('[data-slot="session-turn"]')).length > 0)
      await app.capture(`fixtures-${theme}`)
    }
    await app.browser.url(origin)
    await app.browser.$('[data-engine-ready="true"]').waitForExist()
  })
  await scenario(
    'C7-window-layout',
    'ordinary',
    async (app) => {
      await app.setup()
      await app.send()
      await app.partial()
      await app.gate('continue')
      await app.terminal('completed', { expand: false })
      await app.browser.setWindowRect(64, 80, 1100, 680)
      await app.browser.$('button[aria-label="Show side panel"]').click()
      const handle = (label) => app.browser.$(`[role="separator"][aria-label="Resize ${label}"]`)
      const width = async (label) => Number(await handle(label).getAttribute('aria-valuenow'))
      for (const [label, key] of [
        ['sidebar', 'ArrowRight'],
        ['panel', 'ArrowLeft']
      ]) {
        await handle(label).waitForDisplayed()
        const initial = await width(label)
        await handle(label).execute((element) => element.focus())
        await app.browser.keys(key)
        assert.ok((await width(label)) > initial)
      }
      const sidebar = await width('sidebar')
      const panel = await width('panel')
      await app.browser.$('button[aria-label="Hide sidebar"]').click()
      const frame = await app.browser.getWindowRect()
      await app.capture('before-quit')
      await app.close()
      await app.open()
      await app.browser.$('button[aria-label="Show sidebar"]').waitForDisplayed()
      const restoredFrame = await app.browser.getWindowRect()
      app.result.layout = { frame, restoredFrame, sidebar, panel }
      if (process.platform === 'linux') {
        // GTK restores the size. The compositor owns placement, so retain
        // both observed positions without requiring a global origin.
        assert.equal(restoredFrame.width, frame.width)
        assert.equal(restoredFrame.height, frame.height)
      } else assert.deepEqual(restoredFrame, frame)
      await app.capture('after-relaunch')
      await app.browser.$('button[aria-label="Show sidebar"]').click()
      assert.equal(await width('sidebar'), sidebar)
      await app.selectSession(app.result.initialIdentity.session, { expand: false })
      await handle('panel').waitForDisplayed()
      assert.equal(await width('panel'), panel)
      await app.browser.setWindowSize(800, 650)
      await until(async () => (await width('panel')) < panel, 'narrow frame fits both panels')
      await app.browser.setWindowSize(frame.width, frame.height)
      await until(
        async () => (await width('panel')) === panel && (await width('sidebar')) === sidebar,
        'preferred widths return'
      )
      if (process.platform === 'win32') {
        await hostWindow(app.control, 'maximize')
        await until(async () => (await hostWindow(app.control)).maximized, 'window maximized')
        await hostWindow(app.control, 'hide')
        await until(async () => (await hostWindow(app.control)).minimized, 'window minimized')
        await app.close()
        await app.open()
        assert.equal((await hostWindow(app.control)).maximized, true, 'relaunch restores maximized, not minimized')
        await hostWindow(app.control, 'restore')
        await until(async () => (await app.browser.getWindowRect()).width === frame.width, 'normal width restored')
        assert.deepEqual(await app.browser.getWindowRect(), frame)
      }
      app.result.assertions.push(
        process.platform === 'linux'
          ? 'Window size, hidden sidebar and both panel widths survive Quit and relaunch.'
          : 'Window frame, hidden sidebar and both panel widths survive Quit and relaunch.'
      )
    },
    (app) => {
      app.environment = { BYTEBITE_CODE_ACCEPTANCE_LAYOUT: `Layout-${Date.now()}` }
    }
  )
  // GEN-76: closing the last window keeps work running (the default), the Dock reopens it and Dock Quit
  // still takes the awaited shutdown. Needs a visible session with Accessibility access.
  await scenario(backgroundCase, 'streamed', async (app) => {
    await app.setup()
    await app.send('Read fixture.txt and keep streaming while the window is closed.')
    await app.partial()
    const host = await hostPid(app.control)
    const peer = (await peerJournal(app)).find((r) => r.stage === 'turn-started').pid
    const spawns = (await app.records()).filter((r) => r.direction === 'spawn').length
    // Read from the DOM: a hidden window renders events at once but draws nothing.
    const shownText = () =>
      app.browser.execute(() =>
        [...document.querySelectorAll('[data-slot="assistant-message"]')].map((node) => node.textContent).join('')
      )
    const close = await hostWindow(app.control, quitOnClose ? 'hide' : 'close')
    assert.equal(quitOnClose ? close.requested.minimize : close.requested.close, true)
    await until(async () => (await pageWindow(app.browser)).visibility === 'hidden', 'the closed window reports hidden')
    const closed = await hostWindow(app.control)
    assert.equal(closed.running, true, 'the application keeps running')
    if (quitOnClose) assert.equal(closed.minimized, true)
    else assert.equal(closed.windows, 0, 'no window is left on screen')
    assert.equal(alive(host), true)
    assert.equal(alive(peer), true, 'the provider keeps working')
    await app.gate('more')
    await until(
      async () => (await shownText()).includes(STREAMED_CHUNKS.join('')),
      'later chunks stream while the window is closed'
    )
    assert.equal(await app.state(), 'working')
    await app.gate('continue')
    await until(async () => (await app.state()) === 'completed', 'the Turn settles while the window is closed')
    app.result.whileClosed = { host: closed, page: await pageWindow(app.browser), text: await shownText() }
    const reopen = await hostWindow(app.control, quitOnClose ? 'restore' : 'reopen')
    assert.equal(quitOnClose ? reopen.requested.restore : reopen.requested.dock, true)
    await until(async () => (await pageWindow(app.browser)).visibility === 'visible', 'the window is visible again')
    assert.equal(alive(host), true, 'the same host process')
    assert.equal(
      await app.browser.$('[data-session-id]').getAttribute('data-session-id'),
      app.result.initialIdentity.session,
      'the selected Session is shown again'
    )
    assert.equal(await app.state(), 'completed')
    assert.equal(await app.text(), STREAMED_CHUNKS.join(''))
    assert.equal((await peerJournal(app)).filter((r) => r.stage === 'turn-started').length, 1)
    assert.equal(
      (await app.records()).filter((r) => r.direction === 'spawn').length,
      spawns,
      'reopening starts no provider process'
    )
    await app.capture('reopened')
    if (quitOnClose) {
      app.result.assertions.push('Minimizing and restoring preserves the working provider and its completed response.')
      return
    }
    await app.quitFromDock()
    app.result.assertions.push(
      'Closing the last window during a working Turn hid it while the same host and provider streamed the later chunks and completed the Turn; the Dock showed the window again on the same Session with no new provider process; Dock Quit reached the awaited shutdown and reaped owned processes'
    )
  })
  // GEN-76: with Keep sessions running off, closing the last window during live work asks first.
  // Cancel keeps the window and the Turn; Quit takes the awaited shutdown. Needs Accessibility access.
  await scenario('C7-window-close-confirm', 'streamed', async (app) => {
    await app.setup()
    await app.send('Read fixture.txt and keep streaming until the window close is confirmed.')
    await app.partial()
    const host = await hostPid(app.control)
    const peer = (await peerJournal(app)).find((r) => r.stage === 'turn-started').pid
    const keepRunningLabel = 'Keep sessions running when the window closes'
    const keepRunning = () => app.browser.$(`button[aria-label="${keepRunningLabel}"]`)
    const savedKeepRunning = async () => {
      const [snapshot] = await app.browser.execute(async () => [
        await window.__TAURI_INTERNALS__.invoke('read_settings')
      ])
      return snapshot.settings.find(({ key }) => key === 'general.keepRunning')?.value
    }
    await app.browser.$('button[aria-label="Settings"]').click()
    await app.browser.$('aside[aria-label="Settings pages"]').$('button=Sessions').click()
    await app.browser.$('h1=Sessions').waitForDisplayed()
    if (quitOnClose) {
      assert.equal(
        await keepRunning().isExisting(),
        false,
        'a host that quits on close cannot continue in the background'
      )
    } else {
      assert.equal(await keepRunning().getAttribute('aria-checked'), 'true', 'work keeps running by default')
      await keepRunning().click()
      await until(async () => (await savedKeepRunning()) === false, 'Keep sessions running is saved off')
      await until(async () => (await keepRunning().getAttribute('aria-checked')) === 'false', 'the switch shows Off')
    }
    await app.browser.$('button[aria-label="Close settings"]').click()
    await app.browser.$('[data-slot="settings-page"]').waitForExist({ reverse: true })
    assert.equal(
      await app.browser.$('[data-session-id]').getAttribute('data-session-id'),
      app.result.initialIdentity.session
    )
    assert.equal(await app.state(), 'working')

    // An expanded file is a native modal. A confirmation behind it cannot take focus or clicks.
    const viewer = app.browser.$('[data-slot="file-viewer"][open]')
    if (quitOnClose) {
      await app.browser.$('button[aria-label="Show side panel"]').click()
      await app.browser.$('[data-slot="panel-open-page"]').$('button*=Files').click()
      await app.browser.$('[role="treeitem"][title="fixture.txt"]').click()
      await app.browser.$('button[aria-label="Expand file"]').click()
      await viewer.waitForDisplayed()
    }
    const dialogSelector = '[data-slot="dialog-content"]'
    const confirmation = async (fromCaption) => {
      if (fromCaption) {
        await app.browser.$('button[aria-label="Close window"]').click()
      } else {
        const close = await hostWindow(app.control, 'close')
        assert.equal(close.requested.close, true, 'the system requested a close')
      }
      const dialog = app.browser.$(dialogSelector)
      await dialog.waitForDisplayed({ timeout: 15000 })
      await until(
        async () => (await dialog.getText()).includes('Stop running work and quit?'),
        'the window asks before stopping live work'
      )
      return dialog
    }
    // Exercise both routes on Windows and Linux. macOS uses the native button for both.
    const asked = await confirmation(quitOnClose)
    await app.capture('confirmation')
    app.result.confirmation = { text: await asked.getText() }
    if (quitOnClose) {
      assert.ok(await asked.$('button=Cancel').isFocused(), 'Cancel takes focus over the expanded file')
      assert.doesNotMatch(app.result.confirmation.text, /Keep sessions running/)
    }
    await asked.$('button=Cancel').click()
    await app.browser.$(dialogSelector).waitForExist({ reverse: true, timeout: 15000 })
    if (quitOnClose) {
      assert.ok(await viewer.isDisplayed(), 'Cancel preserves the expanded file')
      await confirmation(true)
      await app.browser.keys('Escape')
      await app.browser.$(dialogSelector).waitForExist({ reverse: true, timeout: 15000 })
      assert.ok(await viewer.isDisplayed(), 'Escape dismisses only the confirmation')
      await app.capture('expanded-after-cancel')
      await viewer.$('button[aria-label="Return to side panel"]').click()
      await viewer.waitForExist({ reverse: true })
    }
    assert.equal((await pageWindow(app.browser)).visibility, 'visible', 'Cancel keeps the window')
    const kept = await hostWindow(app.control)
    assert.equal(kept.running, true)
    assert.ok(kept.windows >= 1, 'the window stays on screen')
    assert.equal(alive(host), true)
    assert.equal(alive(peer), true, 'Cancel leaves the provider working')
    assert.equal(await app.state(), 'working', 'Cancel does not interrupt the Turn')
    app.result.afterCancel = { host: kept, page: await pageWindow(app.browser) }

    const quit = await confirmation(false)
    // The host exits after this click, so its WebDriver reply may never arrive.
    await quit
      .$('button=Quit')
      .click()
      .catch((error) => {
        app.result.quitResponse = String(error)
      })
    await app.gone({ required: true })
    assert.equal(alive(peer), false, 'Quit stopped the provider')
    await until(() => !alive(host), 'host exits after the confirmed close', 10000)
    await app.service.cleanupWdioSession(app.browser)
    app.browser = undefined
    app.result.assertions.push(
      'Closing the last window under the quit policy during a working Turn asked "Stop running work and quit?"; Cancel kept the window and the working Turn and provider; Quit in the confirmation took the awaited shutdown, reaped every owned provider process and ended the host'
    )
  })
  // On Windows and Linux the last window cannot close in the background. Minimize
  // it while the Turn runs. Acceptance records delivery on both platforms.
  const backgroundForNotification = async (app) => {
    if (quitOnClose) {
      const minimized = await hostWindow(app.control, 'hide')
      assert.equal(minimized.requested.minimize, true)
      await until(async () => (await hostWindow(app.control)).minimized, 'the owned window minimizes')
      return
    }
    const close = await hostWindow(app.control, 'close')
    assert.equal(close.requested.close, true, 'the close button was pressed')
    await until(async () => (await pageWindow(app.browser)).visibility === 'hidden', 'the closed window reports hidden')
  }
  await scenario('C8-notify-completed', 'streamed', async (app) => {
    await app.setup()
    await turnOnNotifications(app)
    await app.send('Read fixture.txt and keep streaming while the window is closed.')
    await app.partial()
    const session = app.result.initialIdentity.session
    // The click must open the Session, so the window leaves it first.
    await app.newSession()
    await backgroundForNotification(app)
    assert.deepEqual((await notificationRecord(app)).delivered, [], 'nothing is delivered while the Turn works')
    await app.gate('more')
    await app.gate('continue')
    const delivered = await until(async () => {
      const record = await notificationRecord(app)
      // The sink writes the delivery and then the badge.
      return record.delivered.length > 0 && record.badge === 1 && record
    }, 'a notification and the app badge are recorded for the completed Turn')
    const [control] = await app.browser.execute(
      async (sessionId) => [await window.__TAURI_INTERNALS__.invoke('read_session_control', { sessionId })],
      session
    )
    assert.equal(control.summary.latestTurnStatus, 'completed')
    assert.deepEqual(delivered.delivered, [
      { sessionId: session, kind: 'completion', title: 'Session completed', body: control.summary.title }
    ])
    assert.equal(delivered.shown.length, 1)
    assert.equal(delivered.badge, 1, 'the app badge counts the shown notification')
    app.result.whileClosed = delivered
    if (quitOnClose) {
      const restored = await hostWindow(app.control, 'restore')
      assert.equal(restored.requested.restore, true)
      await until(async () => (await hostWindow(app.control)).active, 'the restored window takes focus')
    } else {
      const reopen = await hostWindow(app.control, 'reopen')
      assert.equal(reopen.requested.dock, true, 'the Dock tile was clicked')
    }
    const forward = await until(async () => {
      const record = await notificationRecord(app)
      return record.shown.length === 0 && record.badge === 0 && record
    }, 'coming to the foreground removes the shown notification and clears the app badge')
    assert.equal(forward.delivered.length, 1, 'one delivery for the one completed Turn')
    app.result.afterForeground = forward
    app.result.assertions.push(
      'A background Turn recorded one Session completed notification with the Session title and a badge of 1. Returning to the foreground cleared both.'
    )
  })
  // GEN-41: an approval that arrives in the background delivers Approval needed; clicking it
  // shows the window on that Session with the Request, removes the notification and clears the badge.
  await scenario('C8-notify-approval', 'paged-history', async (app) => {
    // The paged-history peer reads its approval subject from the workspace.
    await writeFile(join(app.workspace, 'paging-approval-command.txt'), 'deploy staging with the rotated certificates')
    await app.setup()
    await turnOnNotifications(app)
    await app.send('Read fixture.txt and ask before deploying.')
    await app.partial()
    const session = app.result.initialIdentity.session
    await app.newSession()
    await backgroundForNotification(app)
    await app.gate('paging-approval')
    const delivered = await until(async () => {
      const record = await notificationRecord(app)
      return record.delivered.length > 0 && record.badge === 1 && record
    }, 'a notification and the app badge are recorded for the approval')
    assert.deepEqual(
      delivered.delivered.map(({ sessionId, kind, title }) => ({ sessionId, kind, title })),
      [{ sessionId: session, kind: 'approval', title: 'Approval needed' }]
    )
    const [summary] = await app.browser.execute(
      async (sessionId) => [(await window.__TAURI_INTERNALS__.invoke('read_session_control', { sessionId })).summary],
      session
    )
    assert.equal(delivered.delivered[0].body, summary.title, 'the Session title')
    assert.ok(summary.title, 'the Session has a title')
    assert.doesNotMatch(delivered.delivered[0].body, /deploy staging/, 'never the tool input')
    app.result.whileClosed = delivered
    await app.browser.execute(
      (sessionId) => window.__TAURI_INTERNALS__.invoke('click_notification', { sessionId }),
      session
    )
    await until(async () => {
      const host = await hostWindow(app.control)
      return host.windows >= 1 && !host.minimized
    }, 'the click shows the window again')
    await until(
      async () =>
        (await app.browser
          .$('[data-session-id]')
          .getAttribute('data-session-id')
          .catch(() => null)) === session,
      'the click opens the Session'
    )
    await app.browser.$('[aria-label="Approval request"]').waitForExist({ timeout: 15000 })
    const cleared = await until(async () => {
      const record = await notificationRecord(app)
      return record.shown.length === 0 && record.badge === 0 && record
    }, 'the clicked notification is removed and the app badge cleared')
    assert.equal(await app.state(), 'working', 'clicking answers nothing')
    app.result.afterClick = { record: cleared, window: await hostWindow(app.control) }
    await app.capture('clicked')
    app.result.assertions.push(
      'An approval that arrived in the background recorded one Approval needed notification with the Session title, not the command; a click on it showed the window on that Session with the Request still waiting, removed the notification and cleared the badge'
    )
  })
  // GEN-75: the scripted peer lists one repo Skill for the workspace (`skills/list`); chosen from
  // the menu, it reaches Codex as its own `skill` input item with the listed path, before the text.
  await scenario('C9-skill', 'ordinary', async (app) => {
    await app.setup()
    await sendWithSkill(app, 'fixture-review', 'focus on errors', 'skill')
    // The Turn shows before Codex receives turn/start, and the ordinary peer keeps working, so
    // the case waits for turn/start in the journal rather than for the Turn to settle.
    const started = await until(async () => {
      const received = (await peerJournal(app)).filter((r) => r.stage === 'received')
      return received.find((r) => r.value.method === 'turn/start')
    }, 'turn/start reached the Codex peer')
    const journal = await peerJournal(app)
    const listed = journal.filter((r) => r.stage === 'received' && r.value.method === 'skills/list')
    assert.equal(listed.length, 1, 'the list was read once for the menu, not per key')
    assert.deepEqual(listed[0].value.params.cwds, [app.workspace])
    assert.deepEqual(started.value.params.input.slice(0, 2), [
      {
        type: 'skill',
        name: 'fixture-review',
        path: `${app.workspace}/.agents/skills/fixture-review/SKILL.md`
      },
      { type: 'text', text: 'focus on errors', text_elements: [] }
    ])
    app.result.assertions.push(
      'Typing /fixture-review listed the Skill Codex reported for the workspace; Enter turned it into a pill, the sent Turn carried it as a skill input item with its path before the text, and the list was read once'
    )
  })
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
}
