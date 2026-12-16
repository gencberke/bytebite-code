import assert from 'node:assert/strict'
import { readFile, writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { CodexApp, until, exists, alive } from './codex-app.mjs'
import { ClaudeApp } from './claude-app.mjs'
import { inspect } from './durable-history.mjs'
import { commitWorkspaceBaseline } from './workspace-changes.mjs'
import { chooseMode } from './work-modes.mjs'

async function evidence(app, name, value) {
  await writeFile(join(app.output, name + '.json'), JSON.stringify(value, null, 2))
  await app.capture(name)
}

async function end(app, count, expected = 'completed') {
  const status = await until(
    async () => {
      const turns = await app.browser.$$('[data-turn-status]')
      const card = app.browser.$('[aria-label="Approval request"]')
      if (expected === 'completed' && (await card.isDisplayed())) {
        const runOnce = card.$('button=Run once')
        await app.choose((await runOnce.isExisting()) ? 'Run once' : 'Allow once')
      }
      if (turns.length !== count) return
      const value = await turns.at(-1).getAttribute('data-turn-status')
      if (['completed', 'interrupted', 'failed'].includes(value)) return value
    },
    'latest Turn finishes',
    180000
  )
  assert.equal(status, expected)
}

async function enqueue(app, text) {
  const input = app.browser.$('textarea[aria-label="Message"]')
  await input.setValue(text)
  await input.click()
  await app.browser.keys('Enter')
  await until(
    async () => (await app.browser.$('[data-slot="queued-messages"]').getText()).includes(text),
    'queued follow-up visible'
  )
}

async function recovery(app) {
  await app.send('Run /bin/sleep 40 in the foreground and wait. Do nothing else.')
  await readyWork(app)
  const prompt = 'Append exactly one line HELLO to resumed.txt in the workspace, then finish.'
  await enqueue(app, prompt)
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await end(app, 1, 'interrupted')
  const saved = () => inspect(app).history.sessions[0]
  const first = saved()
  assert.ok(first.providerConversationReference)
  assert.equal(first.queue.entries.length, 1)
  await evidence(app, 'stopped', first)
  await app.close()
  await app.open()
  await app.selectSession(first.id)
  const resumed = saved()
  await evidence(app, 'reopened', resumed)
  assert.equal(resumed.turns.length, 1)
  assert.equal(resumed.queue.paused, true)
  assert.deepEqual(resumed.queue.entries, first.queue.entries)
  assert.match(await app.browser.$('[data-slot="queued-messages"]').getText(), /HELLO/)
  assert.equal(await exists(join(app.workspace, 'resumed.txt')), false)
  await app.browser.$('button=Resume').click()
  await end(app, 2)
  const after = saved()
  const bytes = await readFile(join(app.workspace, 'resumed.txt'), 'utf8')
  await evidence(app, 'resumed', { after, bytes })
  assert.equal(bytes, 'HELLO\n')
  assert.equal(after.id, first.id)
  assert.equal(after.providerConversationReference, first.providerConversationReference)
  assert.equal(after.queue.entries.length, 0)
  assert.equal(after.turns.length, 2)
}

async function edited(app) {
  const file = join(app.workspace, 'fixture.txt')
  for (const [i, instruction] of [
    'Append exactly one line ONE to fixture.txt.',
    'Append exactly two lines TWO and THREE to fixture.txt.'
  ].entries()) {
    await app.send(instruction + ' Leave all existing lines intact. Reply briefly.')
    await end(app, i + 1)
    await evidence(app, 'edit-' + (i + 1), {
      bytes: await readFile(file, 'utf8'),
      session: inspect(app).history.sessions[0]
    })
  }
  await inspectEditedLines(app)
}

export async function inspectEditedLines(app) {
  const { browser } = app
  const lines = () => browser.$$('[data-slot="turn-changes-line"]')
  await until(async () => (await lines()).length === 2, 'both measured change summaries')
  const counts = () => lines().map((el) => el.getText())
  const before = await counts()
  assert.notEqual(before[0], before[1], 'each Turn shows its own counts')
  const scroll = () => browser.execute(() => document.querySelector('[data-slot="history-scroll"]').scrollTop)
  // Bring the first line into view once, as a reader would, then press it where it is: a WebDriver
  // click centres its target first and would move the reading position itself.
  await browser.execute(() =>
    document.querySelector('[data-slot="turn-changes-line"]').scrollIntoView({ block: 'center' })
  )
  const observed = {
    counts: before,
    activations: [],
    physicalEnter: 'needs a person: the embedded driver cannot press Enter on a native button'
  }
  for (const action of ['click', 'keyboard']) {
    const top = await scroll()
    await browser.execute(() =>
      document.querySelector('[data-slot="turn-changes-line"]').focus({ preventScroll: true })
    )
    const tooltip = browser.$('[data-slot="tooltip-content"]')
    await tooltip.waitForDisplayed({ timeout: 5000 })
    const tooltipText = await tooltip.getText()
    const label = await browser.$('[data-slot="turn-changes-line"]').getAttribute('aria-label')
    // The embedded driver's Enter is a synthetic KeyboardEvent, which never activates a native
    // button, so the keyboard pass presses the focused element; its physical Enter needs a person.
    if (action === 'click')
      await browser.execute(() => document.querySelector('[data-slot="turn-changes-line"]').click())
    else await browser.execute(() => document.activeElement.click())
    const panel = browser.$('[data-slot="changes-panel"]')
    await panel.waitForDisplayed()
    await panel.$('[data-change-path="fixture.txt"]').waitForDisplayed()
    const after = await scroll()
    observed.activations.push({ action, tooltipText, label, top, after, countsAfter: await counts() })
    await app.capture('edited-' + action)
    await browser.$('button[aria-label="Close side panel"]').click()
    await panel.waitForExist({ reverse: true })
  }
  await writeFile(join(app.output, 'edited-lines.json'), JSON.stringify(observed, null, 2))
  for (const a of observed.activations) {
    assert.match(a.tooltipText, /current workspace changes/i, a.action + ' tooltip names the destination')
    assert.deepEqual(a.countsAfter, before, a.action + ' leaves each Turn its own counts')
    assert.ok(Math.abs(a.after - a.top) < 3, a.action + ' keeps the reading position')
  }
}

async function links(app) {
  await app.send(
    'Reply with just these two Markdown links: [short](fixture.txt:1) and [deep](deep.txt:2750). No tools.'
  )
  await end(app, 1)
  for (const [path, n] of [
    ['fixture.txt', 1],
    ['deep.txt', 2750]
  ]) {
    const button = app.browser.$('button[aria-label*="' + path + ', line ' + n + '"]')
    await button.waitForDisplayed()
    await button.click()
    const panel = app.browser.$('[data-slot="file-viewer"]')
    await panel.waitForDisplayed()
    const measure = () =>
      app.browser.execute((n) => {
        const panel = document.querySelector('[data-slot="file-viewer"]')
        const line = panel
          ?.querySelector('diffs-container')
          ?.shadowRoot?.querySelector('[data-line="' + n + '"][data-selected-line]')
        const box = line?.getBoundingClientRect(),
          view = panel?.getBoundingClientRect()
        return {
          text: line?.textContent,
          y: box?.top,
          pane: view?.toJSON(),
          visible: !!box && box.top >= view.top && box.bottom <= Math.min(innerHeight, view.bottom)
        }
      }, n)
    const result = await until(
      async () => {
        const r = await measure()
        return r.visible && r
      },
      'positioned line visible',
      10000
    ).catch(measure)
    await evidence(app, 'link-' + n, result)
    assert.equal(result.visible, true)
  }
}

export async function runMatrix({ service, binary, run, only }) {
  const [, provider, scenario] = only.split('-')
  const bodies = {
    scroll: readPosition,
    concurrent,
    recovery,
    edited,
    links,
    foreground,
    server,
    consecutive,
    toolanswer,
    hosted,
    fifo,
    steering,
    stopstream: interrupted,
    toolstop: interrupted,
    approvalstop: interrupted,
    decline: interrupted,
    restart: interrupted,
    crash: interrupted
  }
  assert.ok(['claude', 'codex'].includes(provider), 'Unknown live matrix provider')
  assert.ok(Object.hasOwn(bodies, scenario))
  if (['steering', 'server', 'foreground'].includes(scenario)) assert.equal(provider, 'codex')
  if (['toolanswer', 'hosted'].includes(scenario)) assert.equal(provider, 'claude')
  const App = provider === 'claude' ? ClaudeApp : CodexApp
  const app = new App(service, binary, run, only, 'live', true)
  await app.run(async () => {
    await writeFile(
      join(app.workspace, 'deep.txt'),
      Array.from({ length: 3200 }, (_, i) => 'Fixture line ' + (i + 1) + '\n').join('')
    )
    commitWorkspaceBaseline(app.workspace)
    if (scenario === 'concurrent') {
      await app.seedProject(app.workspace)
      await app.chooseProject(basename(app.workspace))
    }
    await app.setup()
    await bodies[scenario](app, scenario)
  })
}

const waitCommand =
  'Run /bin/sleep 25 as a foreground command and wait for it to exit. If it yields, keep polling. Reply DONE.'
const stopButton = (app) => app.browser.$('button[aria-label="Stop the agent"]')
const turnTexts = (app) =>
  inspect(app)
    .history.sessions[0].items.filter((i) => i.kind === 'userMessage')
    .map((i) => i.text)

async function readyWork(app) {
  await until(
    async () => {
      const card = app.browser.$('[aria-label="Approval request"]')
      if (await card.isDisplayed()) {
        const runOnce = card.$('button=Run once')
        await app.choose((await runOnce.isExisting()) ? 'Run once' : 'Allow once')
      }
      return (await app.state()) === 'working' && (await app.browser.$('[data-slot="tool-run"]').isExisting())
    },
    'visible real tool work',
    60000
  )
}

async function toolanswer(app) {
  await app.send('Use the Read tool on fixture.txt, then reply with only its first line. Nothing else.')
  await end(app, 1)
  const session = inspect(app).history.sessions[0]
  const answers = session.items.filter((i) => i.kind === 'assistantMessage' && /BYTEBITE_CODE fixture 42/.test(i.text))
  const visible = await app.browser.execute(
    () =>
      (document.querySelector('[data-slot="history-scroll"]').textContent.match(/BYTEBITE_CODE fixture 42/g) ?? [])
        .length
  )
  await evidence(app, 'tool-answer', { session, visibleOccurrences: visible })
  assert.ok(
    session.items.some((i) => !['userMessage', 'assistantMessage', 'reasoning'].includes(i.kind)),
    'a tool ran'
  )
  assert.equal(answers.length, 1, 'the answer is saved once')
  assert.equal(visible, 1, 'the answer is shown once')
}

async function hosted(app) {
  await app.send('Use the WebSearch tool once to look up the capital of France, then reply with only the city name.')
  await end(app, 1)
  const session = inspect(app).history.sessions[0]
  await evidence(app, 'hosted-tool', { session, text: await app.text() })
  assert.equal(session.turns[0].status, 'completed')
  assert.match(await app.text(), /Paris/)
}

async function consecutive(app) {
  for (let i = 1; i <= 3; i++) {
    await app.send('Reply with only ACK' + i + '. No tools.')
    await end(app, i)
  }
  const session = inspect(app).history.sessions[0]
  await evidence(app, 'three-replies', session)
  assert.equal(session.turns.length, 3)
  for (const [i, turn] of session.turns.entries()) {
    const items = session.items.filter((item) => item.turnId === turn.id)
    assert.equal(
      items.find((item) => item.kind === 'userMessage')?.text,
      'Reply with only ACK' + (i + 1) + '. No tools.'
    )
    assert.ok(items.some((item) => item.kind === 'assistantMessage' && item.text.trim().length > 0))
  }
}

async function fifo(app) {
  const prompts = [waitCommand, 'Reply FIRST, no tools.', 'Reply SECOND, no tools.']
  await app.send(prompts[0])
  await readyWork(app)
  for (const text of prompts.slice(1)) await enqueue(app, text)
  await evidence(app, 'queue', inspect(app).history.sessions[0].queue)
  await end(app, 3)
  await evidence(app, 'finished', inspect(app).history.sessions[0])
  assert.deepEqual(turnTexts(app), prompts)
}

async function foreground(app) {
  const start = Date.now()
  await app.send(waitCommand)
  await end(app, 1)
  await new Promise((resolve) => setTimeout(resolve, 10000))
  const session = inspect(app).history.sessions[0]
  const commands = (await app.records())
    .filter((r) => r.message.method === 'item/completed' && r.message.params?.item?.type === 'commandExecution')
    .map((r) => r.message.params.item)
  await evidence(app, 'foreground-completed', {
    session,
    commands,
    elapsedMs: Date.now() - start,
    postCompletionWatchMs: 10000
  })
  assert.ok(commands.some((c) => c.command.includes('sleep 25') && c.exitCode === 0))
  assert.equal(session.turns.length, 1)
}

async function server(app) {
  const script = 'server.py'
  await writeFile(
    join(app.workspace, script),
    [
      'from http.server import ThreadingHTTPServer, SimpleHTTPRequestHandler',
      'from pathlib import Path',
      'import os, signal',
      'signal.alarm(120)',
      'with ThreadingHTTPServer(("127.0.0.1", 0), SimpleHTTPRequestHandler) as server:',
      '    Path("server.info").write_text(f"{os.getpid()} {server.server_port}")',
      '    server.serve_forever()',
      ''
    ].join('\n')
  )
  // The default sandbox refused the loopback bind in the 01:47 run; Full access lets the server start.
  await chooseMode(app, 'Full access')
  await app.send(
    'Run exactly "exec python3 server.py" via exec_command with yield_time_ms=1000. Request one-time native permission to run this exact loopback server if the sandbox blocks bind. Leave its returned session running. Reply briefly.'
  )
  await end(app, 1)
  const info = join(app.workspace, 'server.info')
  await until(() => exists(info), 'server wrote its port', 30000)
  const [pid, port] = (await readFile(info, 'utf8')).split(' ').map(Number)
  const response = await fetch('http://127.0.0.1:' + port + '/fixture.txt', { signal: AbortSignal.timeout(3000) })
  assert.equal(await response.text(), 'BYTEBITE_CODE fixture 42\n')
  await app.browser.$('button[aria-label^="Session details, 1 background task"]').click()
  const dialog = app.browser.$('[role="dialog"][aria-label="Session details"]')
  const stop = dialog.$('button[aria-label^="Stop "][aria-label*="server.py"]')
  await stop.waitForExist()
  await evidence(app, 'listed', { pid, port, inspector: await dialog.getText() })
  await stop.click()
  await until(() => !alive(pid), 'server process ended', 15000)
  await app.browser.keys('Escape')
  await app.send('Reply ALIVE. No tools.')
  await end(app, 2)
  await evidence(app, 'after-stop', { pidGone: !alive(pid), session: inspect(app).history.sessions[0] })
}

async function steering(app) {
  await app.send(waitCommand)
  await readyWork(app)
  const guidance = 'Reply STEERED after the command exits.'
  await enqueue(app, guidance)
  await app.browser.$('[data-slot="queued-messages"]').$('button=Steer').click()
  await end(app, 1)
  const session = inspect(app).history.sessions[0]
  await evidence(app, 'steered', session)
  assert.equal(session.queue.entries.length, 0)
  assert.ok((await app.records()).some((r) => r.message.method === 'turn/steer'))
  assert.match(await app.text(), /STEERED/)
}

async function interrupted(app, scenario) {
  const permission =
    app instanceof ClaudeApp
      ? 'Use Write to create denied.txt containing HELLO. If denied, simply reply OK.'
      : 'Use apply_patch to write .codex/denied.txt containing HELLO. Request native permission if required. If denied, do not try again.'
  await app.send(
    ['approvalstop', 'decline', 'restart'].includes(scenario)
      ? permission
      : scenario === 'stopstream'
        ? 'Stream a numbered list of 200 short words, one per line. No tools.'
        : waitCommand
  )
  if (['approvalstop', 'decline', 'restart'].includes(scenario)) {
    await app.approval()
    await app.capture('approval-pending')
  } else if (scenario === 'stopstream') {
    await until(
      async () =>
        (await app.browser.$('[data-slot="assistant-message"]').getText()).length > 10 &&
        (await app.state()) === 'working',
      'reply streaming',
      60000
    )
  } else await readyWork(app)
  const session = inspect(app).history.sessions[0]
  if (scenario === 'restart') {
    await app.close()
    await app.open()
    await app.selectSession(session.id, { expand: false })
    const after = inspect(app).history.sessions[0]
    await evidence(app, 'reopened', after)
    assert.equal(after.turns.length, 1)
    assert.equal(after.turns[0].status, 'interrupted')
    // A Quit prevents a restart continuation offer (session-continuation spec); the composer
    // is the way on, and the lost approval is a receipt, not a live card.
    assert.equal(await app.browser.$('[data-slot="history-recovery"]').isExisting(), false)
    assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
    assert.equal(after.requests?.every((r) => r.status !== 'pending') ?? true, true)
    await app.send('Reply AFTER. No tools.')
    await end(app, 2)
    await evidence(app, 'after-restart', inspect(app).history.sessions[0])
    return
  }
  if (scenario === 'crash') {
    const records = await app.records()
    const activeCodexPid = records.findLast((r) => r.direction === 'out' && r.message.method === 'turn/start')?.pid
    const spawn = records.findLast(
      (r) =>
        r.direction === 'spawn' &&
        (app instanceof ClaudeApp
          ? r.message.args?.includes(session.providerConversationReference)
          : r.message.pid === activeCodexPid)
    )
    assert.ok(spawn && alive(spawn.message.pid))
    process.kill(spawn.message.pid, 'SIGKILL')
    await end(app, 1, 'failed')
    const alert = app.browser.$('[role="alert"]')
    await evidence(app, 'provider-exit', { pid: spawn.message.pid, alert: await alert.getText() })
  } else if (scenario === 'decline') {
    const card = app.browser.$('[aria-label="Approval request"]')
    const button = (await card.$('button=Deny').isExisting()) ? 'Deny' : 'Decline'
    await app.choose(button)
    await end(app, 1)
  } else {
    const visibleReply = () =>
      app.browser.execute(() =>
        [...document.querySelectorAll('[data-slot="assistant-message"]')].map((e) => e.textContent.length)
      )
    const beforeStop = await visibleReply()
    await stopButton(app).click()
    await end(app, 1, 'interrupted')
    if (scenario === 'stopstream') {
      const afterStop = { lengths: await visibleReply(), text: await app.text() }
      await app.capture('after-stop')
      const durable = inspect(app).history.sessions[0]
      await app.close()
      await app.open()
      await app.selectSession(session.id, { expand: false })
      const reopened = { lengths: await visibleReply(), text: await app.text() }
      await app.capture('after-reopen')
      await evidence(app, 'partial-text', {
        beforeStop,
        afterStop,
        reopened,
        durableAssistantLengths: durable.items.filter((i) => i.kind === 'assistantMessage').map((i) => i.text.length)
      })
    }
  }
  await app.send('Reply NEXT. No tools.')
  await end(app, 2)
  const after = inspect(app).history.sessions[0]
  await evidence(app, 'next-completed', after)
  assert.equal(after.id, session.id)
  assert.equal(after.turns.length, 2)
  assert.match(await app.text(), /NEXT/)
  if (['approvalstop', 'decline'].includes(scenario)) {
    assert.equal(await exists(join(app.workspace, 'denied.txt')), false)
    assert.equal(await exists(join(app.workspace, '.codex', 'denied.txt')), false)
  }
}

async function readPosition(app) {
  await app.send(
    'Output exactly 300 numbered lines, one fruit name per line, newline after each. No intro, tools, or code.'
  )
  const sample = () =>
    app.browser.execute(() => {
      const e = document.querySelector('[data-slot="history-scroll"]')
      const reply = e?.querySelector('[data-slot="assistant-message"]')
      return {
        top: e?.scrollTop,
        height: e?.scrollHeight,
        viewport: e?.clientHeight,
        textLength: reply?.textContent.length ?? 0,
        status: e?.querySelector('[data-turn-status]')?.dataset.turnStatus
      }
    })
  await until(
    async () => {
      const s = await sample()
      return s.status === 'working' && s.textLength > 30 && s.height - s.viewport > 120
    },
    'overflowing reply still streaming',
    90000
  )
  await app.browser.execute(() => {
    const e = document.querySelector('[data-slot="history-scroll"]')
    e.scrollTop = 35
    e.dispatchEvent(new Event('scroll'))
  })
  const before = await sample()
  await until(async () => (await sample()).textLength > before.textLength + 20, 'stream grows after scrolling', 20000)
  const during = await sample()
  await end(app, 1)
  const after = await sample()
  await evidence(app, 'reading-position', { before, during, after })
  assert.ok(Math.abs(before.top - after.top) < 3 && Math.abs(before.top - during.top) < 3)
}

async function concurrent(app) {
  const prompt = 'Run /bin/sleep 75 in the foreground, wait for it, then reply DONE.'
  await app.send(prompt)
  await readyWork(app)
  const first = (await app.identity()).session
  const chip = () => app.browser.$('button[aria-label^="Model and options"]').getText()
  const chosen = await chip()
  await app.newSession()
  await app.chooseProject(basename(app.workspace))
  // The new Session starts on the model and effort already chosen; setup would reopen the picker.
  if ((await chip()) !== chosen) await app.setup()
  await app.send(prompt)
  await readyWork(app)
  const second = (await app.identity()).session
  assert.notEqual(first, second)
  const sessions = () => inspect(app).history.sessions
  const both = sessions()
  assert.equal(both.length, 2)
  assert.ok(both[0].projectId)
  assert.equal(both[0].projectId, both[1].projectId)
  assert.ok(both.every((s) => s.turns[0].status === 'working'))
  await evidence(app, 'both-working', both)
  for (const id of [first, second]) {
    await app.selectSession(id, { expand: false })
    await stopButton(app).click()
    await end(app, 1, 'interrupted')
    if (id === first) assert.equal(sessions().find((s) => s.id === second).turns[0].status, 'working')
    await app.send('Reply OK. No tools.')
    await end(app, 2)
  }
  await evidence(app, 'both-continued', sessions())
}
