import assert from 'node:assert/strict'
import { readFile, realpath, writeFile } from 'node:fs/promises'
import { basename, join } from 'node:path'
import { randomUUID } from 'node:crypto'
import { alive, until } from './codex-app.mjs'

function hostTaskControls(app) {
  // Task controls have a production host contract before their UI is connected.
  const tasks = (sessionId) =>
    app.browser.execute(
      async (id) => (await window.__TAURI_INTERNALS__.invoke('read_background_tasks', { sessionId: id })).tasks,
      sessionId
    )
  const stop = async (sessionId, taskId) => {
    const [receipt] = await app.browser.execute(
      async (command) => [await window.__TAURI_INTERNALS__.invoke('dispatch', { command })],
      {
        kind: 'stopBackgroundTask',
        commandId: randomUUID(),
        sessionId,
        taskId
      }
    )
    return receipt
  }
  return { tasks, stop }
}

export async function backgroundTasks(app) {
  const { tasks, stop } = hostTaskControls(app)
  const workspace = await realpath(app.workspace)
  await app.seedProject(workspace)
  const start = async (prompt) => {
    await app.chooseProject(basename(workspace))
    await app.setup()
    await app.send(prompt)
    return (await app.identity()).session
  }
  const runningPair = async (session) => {
    const roster = await tasks(session)
    return roster.length === 2 && roster.every((task) => task.state.kind === 'running') && roster
  }

  const first = await start('Start two background commands in the first Session')
  const pair = await until(() => runningPair(first), 'two running tasks in the first Session')
  await app.newSession()
  const second = await start('Start two independent commands in the same folder')
  assert.notEqual(first, second)
  await until(() => runningPair(second), 'two running tasks in the second Session')
  await app.selectSession(first, { expand: false })
  await app.browser.$('button[aria-label="Stop the agent"]').click()
  await app.terminal('interrupted', { expand: false })
  assert.ok(await runningPair(first), 'Turn Stop preserved both tasks')
  const [selected, sibling] = pair
  assert.equal((await stop(second, selected.id)).accepted, false)
  assert.equal((await stop(first, selected.id)).accepted, true)
  await until(async () => {
    const roster = await tasks(first)
    const ended = roster.find((task) => task.id === selected.id)?.state
    return (
      ended?.kind === 'ended' &&
      ended.reason === 'stopped' &&
      roster.some((task) => task.id === sibling.id && task.state.kind === 'running')
    )
  }, 'only the selected task ended')
  await until(
    () =>
      app.browser.execute(
        async (sessionId, taskId) => {
          const out = await window.__TAURI_INTERNALS__.invoke('read_background_task_output', { sessionId, taskId })
          return (
            out.tail.endsWith(' finished in Codex') &&
            Number(out.droppedBytes) > 0 &&
            new TextEncoder().encode(out.tail).length <= 256 * 1024
          )
        },
        first,
        selected.id
      ),
    'bounded final task output readable through the host'
  )
  await app.selectSession(second, { expand: false })
  assert.equal(await app.state(), 'working')
  assert.ok(await runningPair(second))
  app.result.assertions.push(
    'Turn Stop preserved both tasks. The host rejected a cross-Session Stop. Stopping one owned task preserved its sibling and both tasks and the active Turn in the other Session.'
  )
}

export async function installedBackgroundTask(app) {
  const { tasks, stop } = hostTaskControls(app)
  await app.setup()
  await app.send(
    'In this disposable workspace use exec_command exactly once with the shell command "echo $$ > task.pid; echo task-started; exec /bin/sleep 120" and yield_time_ms=1000. Leave the returned session running. Reply STARTED immediately without polling it. No other operations.'
  )
  await app.terminal('completed', { expand: false })
  const { session } = await app.identity()
  const pid = Number((await readFile(join(app.workspace, 'task.pid'), 'utf8')).trim())
  assert.ok(Number.isSafeInteger(pid) && pid > 1 && alive(pid), 'task process survived the user Turn')
  const task = await until(
    async () =>
      (await tasks(session)).find((entry) => entry.state.kind === 'running' && entry.label.includes('/bin/sleep 120')),
    'installed Codex reported the running command'
  )
  assert.equal((await stop(session, task.id)).accepted, true)
  await until(async () => {
    const entry = (await tasks(session)).find((row) => row.id === task.id)
    return entry?.state.kind === 'ended' && entry.state.reason === 'stopped' && !alive(pid)
  }, 'provider confirmed Stop and the owned process exited')
  app.result.assertions.push(
    'Installed Codex left the task process alive after its Turn. The Session task Stop ended that process and recorded its stopped state.'
  )
}

async function prepareGatedCommand(app) {
  const script = 'finish-task.sh'
  const marker = 'Workspace task completed with receipt 81472.'
  await writeFile(
    join(app.workspace, script),
    [
      'for i in $(seq 1 90); do',
      '  if test -f release-task; then',
      `    echo "${marker}"`,
      '    exit 0',
      '  fi',
      '  sleep 1',
      'done',
      'exit 1',
      ''
    ].join('\n')
  )
  return { script, marker, release: () => writeFile(join(app.workspace, 'release-task'), '') }
}

export async function installedBackgroundContinuation(app) {
  const { script, marker, release } = await prepareGatedCommand(app)
  await app.setup()
  await app.send(
    'Use exec_command twice in order, with separate calls. First run exactly /bin/sleep 3 with yield_time_ms=10000 and wait for it to exit. Then run exactly /bin/sh finish-task.sh with yield_time_ms=1000. Leave the second command running without polling. Reply STARTED immediately. When its completion arrives later, briefly report the receipt from its output, without tools. No other work.'
  )
  await app.terminal('completed', { expand: false })
  const { session } = await app.identity()
  const { tasks } = hostTaskControls(app)
  const foreground = (await app.records()).find(({ direction, message }) => {
    const item = message.params?.item
    return (
      direction === 'in' &&
      message.method === 'item/completed' &&
      item?.type === 'commandExecution' &&
      item.command.includes('/bin/sleep 3') &&
      item.exitCode === 0
    )
  })
  assert.ok(foreground, 'the separate foreground command actually ran and exited')
  const roster = await tasks(session)
  assert.equal(roster.length, 1, 'only the yielded command became a background task')
  assert.ok(roster[0].state.kind === 'running' && roster[0].label.includes(script))
  assert.equal(await app.browser.$('[data-turn-origin="provider"]').isExisting(), false)
  await release()
  const followUp = app.browser.$('[data-turn-origin="provider"]')
  await until(
    async () => (await followUp.getAttribute('data-turn-status')) === 'completed',
    'installed Codex completed its automatic follow-up',
    180000
  )
  assert.equal(await followUp.getAttribute('data-session-id'), session)
  assert.equal(await followUp.$('[data-slot="user-message"]').isExisting(), false)
  const endLine = followUp.$('[data-slot="background-task-end-line"]')
  await endLine.waitForDisplayed()
  assert.match(await endLine.getText(), /finish-task\.sh/)
  await until(
    async () => (await followUp.$('[data-slot="assistant-message"]').getText()).trim().length > 0,
    'provider-origin reply visible'
  )
  const starts = (await app.records()).filter((r) => r.direction === 'out' && r.message.method === 'turn/start')
  assert.equal(starts.length, 2)
  const prompt = starts[1].message.params.input[0].text
  assert.ok(prompt.includes('Exit code: 0') && prompt.includes(marker), 'follow-up received the actual exit and output')
  await app.capture('provider-origin-completed')
  app.result.assertions.push(
    'A foreground command exited without creating a task or Turn. A gated command exited after its user Turn. Its single follow-up received exit 0 and the receipt in its output. It showed a task notice and answer in the same Session.'
  )
}

export async function installedClaudeBackgroundContinuation(app, answerApprovals) {
  const { release } = await prepareGatedCommand(app)
  await app.send(
    'Use Bash exactly once to run /bin/sh finish-task.sh with run_in_background=true. Leave it running and reply STARTED without polling. When notified that it finished, reply DONE without tools.'
  )
  await answerApprovals(app, 'completed')
  const { session } = await app.identity()
  const { tasks } = hostTaskControls(app)
  const running = await until(async () => {
    const roster = await tasks(session)
    return roster.length === 1 && roster[0].state.kind === 'running' && roster[0]
  }, 'installed Claude task still running after its user Turn')
  const wake = app.browser.$('[data-turn-origin="provider"]')
  assert.equal(await wake.isExisting(), false)
  await release()
  await wake.waitForExist({ timeout: 120000 })
  await until(
    async () => (await wake.getAttribute('data-turn-status')) === 'completed',
    'Claude finished its automatic Turn',
    120000
  )
  assert.equal(await wake.getAttribute('data-session-id'), session)
  assert.equal(await wake.$('[data-slot="user-message"]').isExisting(), false)
  const endLine = wake.$('[data-slot="background-task-end-line"]')
  await endLine.waitForDisplayed()
  assert.ok((await endLine.getText()).includes(running.label))
  assert.ok((await wake.$('[data-slot="assistant-message"]').getText()).trim())
  assert.equal((await app.browser.$$('[data-turn-origin="provider"]')).length, 1)
  const wire = await app.records()
  assert.equal(wire.filter((r) => r.direction === 'out' && r.message.type === 'user').length, 1)
  assert.ok(
    wire.some(
      (r) =>
        r.direction === 'in' &&
        r.message.type === 'result' &&
        r.message.origin?.kind === 'task-notification' &&
        r.message.num_turns > 0
    )
  )
  const ended = (await tasks(session)).find((task) => task.id === running.id)?.state
  assert.ok(ended?.kind === 'ended' && ended.reason === 'exited')
  await app.capture('installed-claude-task-continuation')
  app.result.assertions.push(
    'Installed Claude started one automatic Turn after its task exited and reported a task-notification result. The user sent one prompt, the task remained on its Session, and its reply had a task notice and no user bubble.'
  )
}
