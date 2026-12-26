import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, writeFile, rm, stat, symlink, link, unlink } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { createHash } from 'node:crypto'
import { backup, DatabaseSync } from 'node:sqlite'
import { CodexApp, until, jsonLines, alive, waitForPopoverControl } from './codex-app.mjs'
import { inspectHistoryStore } from './history-store-inspection.mjs'
import { sessionAction } from './projects-and-sessions.mjs'

// Migration cases share the expected version of a freshly opened app store.
export const currentHistorySchema = 17

const database = (app) => join(app.dataDir, 'history.sqlite3')
// The active database can contain committed pages in either file.
async function liveStoreBytes(app) {
  const path = database(app)
  return Buffer.concat(await Promise.all([readFile(path), readFile(`${path}-wal`)]))
}

export function inspect(app) {
  return inspectHistoryStore(database(app))
}
/** A consistent copy of the actual isolated app store, retained for migration checks. */
export async function captureStore(app, name) {
  const destination = join(app.output, `${name}.sqlite3`)
  const db = new DatabaseSync(database(app), { readOnly: true })
  try {
    await backup(db, destination)
  } finally {
    db.close()
  }
  const copy = new DatabaseSync(destination, { readOnly: true })
  try {
    await writeFile(
      join(app.output, `${name}-provenance.json`),
      JSON.stringify(
        {
          source: 'SQLite backup of the running isolated native acceptance application',
          schema: copy.prepare('PRAGMA user_version').get().user_version,
          sequence: copy.prepare('SELECT sequence FROM metadata').get().sequence,
          sha256: createHash('sha256')
            .update(await readFile(destination))
            .digest('hex')
        },
        null,
        2
      )
    )
  } finally {
    copy.close()
  }
}
async function saveStore(app, name) {
  const data = inspect(app)
  await writeFile(join(app.output, `${name}.json`), JSON.stringify(data, null, 2))
  return data
}
async function noNewProvider(app, before) {
  assert.deepEqual(await app.records(), before, 'reading restored history must not launch or contact a provider')
  assert.equal(await app.browser.$('[aria-label="Approval request"]').isExisting(), false)
  assert.equal(await app.browser.$('button[aria-label="Stop the agent"]').isExisting(), false)
  const continuable = inspect(app).history.sessions.some((session) => session.providerConversationReference)
  assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), !continuable)
  if (!continuable)
    assert.match(
      await app.browser.$('textarea[aria-label="Message"]').getAttribute('placeholder'),
      /cannot be continued/
    )
}
/**
 * Windows starts a console host (conhost.exe) for every console process it creates, inside the
 * same job, and a runtime's shutdown inventory records it as an owned child. On Windows a
 * process identity's birth and unique id are creation times in 100 ns units, so a child born
 * within two seconds of its root is that console host, there since the root started, and not
 * work or a process the teardown started. macOS has no such member.
 */
const CONSOLE_HOST_BIRTH_LIMIT = 2 * 10_000_000
function consoleHost(records, { pid, direction, message }, counted) {
  if (process.platform !== 'win32' || direction !== 'owned-child' || counted.has(pid)) return false
  const root = records.find((record) => record.direction === 'spawn' && record.pid === pid)?.message
  const age = message.birth - (root?.uniqueId ?? Infinity)
  if (!(age >= 0 && age <= CONSOLE_HOST_BIRTH_LIMIT)) return false
  counted.add(pid)
  return true
}
export function assertCodexTeardown(records, before, threadIds, { reaped = true, confirmed = false } = {}) {
  assert.deepEqual(records.slice(0, before.length), before, 'prior provider evidence is preserved')
  const hosts = new Set(
    before
      .filter((record) => record.direction === 'out' && record.message.method === 'turn/start')
      .map((record) => record.pid)
  )
  assert.equal(hosts.size, 1, 'Sessions share one conversation app-server')
  const pending = new Map()
  const unsubscribed = new Set()
  const closed = new Set()
  let reaps = 0
  const consoleHosts = new Set()
  for (const record of records.slice(before.length)) {
    const { pid, direction, message } = record
    assert.ok(hosts.has(pid), 'only the existing conversation host can produce teardown traffic')
    assert.equal(reaps, 0, 'no provider traffic after the host is reaped')
    if (consoleHost(records, record, consoleHosts)) continue
    if (direction === 'out' && message.method === 'thread/unsubscribe') {
      const threadId = message.params.threadId
      assert.ok(threadIds.includes(threadId), 'only expected threads may be released')
      assert.ok(!unsubscribed.has(threadId), 'each thread is released at most once')
      unsubscribed.add(threadId)
      pending.set(message.id, (pending.get(message.id) ?? 0) + 1)
    } else if (direction === 'in' && message.result?.status === 'unsubscribed') {
      const count = pending.get(message.id)
      assert.ok(count, 'unsubscribe reply matches a release request')
      if (count === 1) pending.delete(message.id)
      else pending.set(message.id, count - 1)
    } else if (direction === 'in' && message.method === 'thread/closed') {
      const threadId = message.params.threadId
      assert.ok(unsubscribed.has(threadId) && !closed.has(threadId), 'closed notification matches a release request')
      closed.add(threadId)
    } else {
      assert.equal(direction, 'reaped', 'teardown permits no new provider work or process')
      reaps++
    }
  }
  assert.equal(reaps, Number(reaped), 'only the expected conversation host is reaped')
  if (confirmed) {
    assert.equal(pending.size, 0, 'every release receives an unsubscribe reply')
    assert.deepEqual([...closed].sort(), [...threadIds].sort(), 'every released thread confirms closure')
  }
}

export async function passiveStartup(app, before, quittingThreads) {
  // D-39 starts one passive check on launch, and its success starts one plan limits read
  // (usage-limits spec). Fence both lifecycles before selecting history so history reads must
  // still produce exactly zero traffic.
  const finished = (startup) => {
    const spawned = startup.filter((record) => record.direction === 'spawn')
    return (
      spawned.length >= 2 &&
      spawned.every((spawn) => startup.some((record) => record.direction === 'reaped' && record.pid === spawn.pid))
    )
  }
  await until(
    async () => finished((await app.records()).slice(before.length)),
    'startup passive check and limits read cleaned up',
    app.live ? 45000 : 15000
  )
  const records = await app.records()
  assert.deepEqual(records.slice(0, before.length), before, 'prior provider evidence is preserved')
  let startup = records.slice(before.length)
  const spawned = startup.filter((record) => record.direction === 'spawn')
  assert.equal(spawned.length, 2, 'exactly one startup passive app-server and one limits read')
  if (quittingThreads) {
    // Quit can end the host before every unsubscribe is traced. The host's
    // reap belongs to the previous launch even if it lands after the baseline.
    const probes = new Set(spawned.map((record) => record.pid))
    const teardown = startup.filter((record) => !probes.has(record.pid))
    assertCodexTeardown([...before, ...teardown], before, quittingThreads)
    startup = startup.filter((record) => probes.has(record.pid))
  }
  const reaped = startup.filter((record) => record.direction === 'reaped')
  assert.equal(reaped.length, 2, 'both startup app-servers are reaped before reading history')
  const sentBy = (pid) =>
    startup.filter((record) => record.direction === 'out' && record.pid === pid).map((record) => record.message)
  const [check, limits] = spawned
  const limitsMethods = sentBy(limits.pid).map((message) => message.method)
  assert.deepEqual(
    limitsMethods,
    ['initialize', 'initialized', 'account/read', 'account/rateLimits/read'].slice(0, limitsMethods.length),
    'the limits read asks only for the account and its limits'
  )
  assert.ok(limitsMethods.length >= 3, 'the limits read reads the account')
  const sent = sentBy(check.pid)
  const methods = sent.map((message) => message.method)
  assert.deepEqual(methods.slice(0, 4), ['initialize', 'initialized', 'account/read', 'config/read'])
  const pages = sent.slice(4)
  assert.ok(pages.length >= 1 && pages.length <= (app.live ? 4 : 1), 'bounded startup model pagination')
  let cursor = null
  for (const page of pages) {
    assert.equal(page.method, 'model/list', 'startup permits no conversation, Turn, answer or login')
    assert.equal(page.params.cursor, cursor)
    const response = startup.find(
      (record) => record.pid === check.pid && record.direction === 'in' && record.message.id === page.id
    )?.message
    assert.ok(Array.isArray(response?.result?.data), 'each startup catalog page succeeds')
    cursor = response.result.nextCursor ?? null
  }
  assert.equal(cursor, null, 'startup catalog pagination is complete')
  app.result.assertions.push(
    'Relaunch completes exactly one passive startup check and one limits read before history selection; no work or answer replay'
  )
  return records
}
export async function crash(app) {
  const { pid } = JSON.parse(await readFile(join(app.control, 'host.json'), 'utf8'))
  assert.ok(pid > 1 && alive(pid))
  app.result.forcedHostPids ??= []
  app.result.forcedHostPids.push(pid)
  // This PID comes from this launch's private control directory, not a name scan.
  process.kill(pid, 'SIGKILL')
  await until(() => !alive(pid), 'actual native host killed')
  await app.service.cleanupWdioSession(app.browser)
  app.browser = undefined
  app.result.crashFixtureCleanup ??= []
  if (process.platform === 'linux') {
    // A closed owner pipe wakes the supervisor. Let the runtime do the
    // cleanup and check that all recorded provider PIDs really disappear.
    app.result.crashFixtureCleanup.push({ mechanism: 'supervisor observed host loss', released: [] })
    await app.gone()
    return
  }
  if (process.platform === 'win32') {
    // Each owned runtime is a Job Object that ends every member when the host's handle
    // closes, so a killed host leaves no job to release; `gone` below proves each recorded
    // provider process exited.
    app.result.crashFixtureCleanup.push({ mechanism: 'job object ended with the host', released: [] })
    await app.gone()
    return
  }
  // History recovery does not imply OS crash cleanup. Release only launchd jobs
  // whose private staged plist names this case's exact workspace and launcher.
  const cleanup = JSON.parse(
    execFileSync(
      '/usr/bin/python3',
      [
        '-c',
        `
import pathlib,plistlib,subprocess,sys,os,json
root=pathlib.Path(sys.argv[1]); workspace=sys.argv[2]; launcher=sys.argv[3]; jobs=[]
for p in root.glob('bytebite-code-runtime-*/job.plist'):
 try:
  value=plistlib.loads(p.read_bytes())
  if value.get('WorkingDirectory')!=workspace or value.get('ProgramArguments',[None])[0]!=launcher:continue
  label=value['Label']
  if not label.startswith('dev.bytebite.code.runtime.bytebite-code-runtime-'):raise RuntimeError('unexpected fixture label')
  target='gui/'+str(os.geteuid())+'/'+label
  result=subprocess.run(['/bin/launchctl','bootout',target],capture_output=True,text=True,timeout=5)
  probe=subprocess.run(['/bin/launchctl','print',target],capture_output=True,timeout=5)
  if probe.returncode==0:raise RuntimeError('fixture launchd job survived cleanup')
  jobs.append({'target':target,'bootout':result.returncode,'removed':True})
 except FileNotFoundError:pass
print(json.dumps(jobs))
`,
        tmpdir(),
        app.workspace,
        join(app.binary, '..', 'bytebite-code-launcher')
      ],
      { encoding: 'utf8' }
    )
  )
  app.result.crashFixtureCleanup.push(...cleanup)
  await app.gone()
}

export async function runHistoryAcceptance({ service, binary, run, only, live = false }) {
  await mkdir(run, { recursive: true })
  const results = []
  const failures = []
  const scenario = async (id, script, body, prepare) => {
    if ((only && only !== id) || live !== (id === 'H6')) return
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
  await scenario('H1', 'approval-command', async (app) => {
    await app.setup()
    await app.send()
    await app.approval()
    await app.choose('Run once')
    await until(async () => await app.browser.$('[data-response-submitted="true"]').isExisting(), 'submitted approval')
    // A diagnostic reader overlaps the approval result on the running store.
    const reader = new DatabaseSync(database(app), { readOnly: true })
    try {
      reader.exec('BEGIN; SELECT sequence FROM metadata')
      await app.gate('resolution')
      await app.terminal('completed')
    } finally {
      reader.close()
    }
    assert.equal(await app.browser.$('[data-slot="storage-error"]').isExisting(), false)
    const identity = await app.identity()
    const text = await app.text()
    const receipt = await app.browser.$('[data-slot="request-receipt"]').getText()
    const before = await saveStore(app, 'completed-store')
    assert.equal(before.history.sessions[0].requests[0].status, 'resolved')
    await app.close()
    const log = await readFile(join(app.dataDir, 'diagnostics', 'provider', 'events.jsonl'), 'utf8')
    const events = log
      .trimEnd()
      .split('\n')
      .map((line) => JSON.parse(line))
    assert.equal(events.filter((row) => row.agent === 'codex' && row.event?.written === 'prompt').length, 1)
    assert.ok(events.some((row) => row.event?.received === 'completed'))
    for (const privateValue of [identity.session, identity.turn, app.workspace, 'fixture.txt']) {
      assert.ok(!log.includes(privateValue), 'provider diagnostics exclude private data')
    }
    // The restored projection must stand alone without its workspace. The scripted provider stays
    // installed and journaling, so a start, resume or answer replay while reading history is seen.
    await rm(app.workspace, { recursive: true })
    const replays = async () =>
      (await jsonLines(join(app.control, 'peer.jsonl'))).filter((r) =>
        ['conversation-started', 'conversation-resume', 'turn-started', 'answer'].includes(r.stage)
      )
    const original = await replays()
    assert.equal(original.filter((r) => r.stage === 'turn-started').length, 1, 'the provider recorded the Turn')
    assert.equal(original.filter((r) => r.stage === 'answer').length, 1, 'the provider recorded the answer')
    const noReplay = async () =>
      assert.deepEqual(
        await replays(),
        original,
        'reading restored history sends the provider no start, resume or answer'
      )
    const prior = await app.records()
    await app.open()
    const records = await passiveStartup(app, prior)
    const [results] = await app.browser.execute(async () => [
      await window.__TAURI_INTERNALS__.invoke('search_sessions', {
        query: { query: 'peer finished', activeSessionId: null, pickedSessionId: null }
      })
    ])
    const savedSession = before.history.sessions[0]
    const answer = savedSession.items.find((item) => item.kind === 'assistantMessage' && item.completed)
    assert.equal(results.messages.length, 1)
    const [match] = results.messages
    assert.equal(match.sessionId, savedSession.id)
    assert.equal(match.turnId, answer.turnId)
    assert.equal(match.messageId, answer.id)
    assert.equal(match.author, 'assistant')
    assert.deepEqual(
      match.snippetMatches.map(({ start, end }) => match.snippet.slice(start, end)),
      ['peer', 'finished']
    )
    const [found] = await app.browser.execute(
      async (hit) => [
        await window.__TAURI_INTERNALS__.invoke('find_in_session', {
          query: {
            sessionId: hit.sessionId,
            query: hit.findQuery,
            start: { itemId: hit.messageId, occurrence: 0 },
            expectedText: hit.textRef,
            offset: 0
          }
        })
      ],
      match
    )
    assert.equal(found.totalMatches, 1)
    assert.equal(found.target.position.itemId, answer.id)
    assert.deepEqual(found.target.textRef, match.textRef)
    app.result.assertions.push(
      'Search and Find resolved the same saved reply by Session, Turn, Item and revision after relaunch.'
    )
    await app.browser.$('button[aria-label="Search sessions"]').click()
    const palette = app.browser.$('[data-slot="command-input"]')
    await waitForPopoverControl(app.browser, palette)
    await palette.setValue('peer finished')
    const hit = app.browser.$('[data-slot="command-item"]')
    await until(
      async () => (await hit.isExisting()) && (await hit.getText()).includes('peer finished'),
      'matching reply in palette'
    )
    await app.appearance('saved-search')
    await app.browser.keys('Enter')
    const find = app.browser.$('[data-slot="session-find"] input')
    await find.waitForDisplayed()
    const highlighted = () =>
      app.browser.execute(() => {
        const range = CSS.highlights?.get('session-match')?.values().next().value
        if (!range) return null
        const scroller = document.querySelector('[data-slot="history-scroll"]').getBoundingClientRect()
        const box = range.getBoundingClientRect()
        return [
          range.toString(),
          range.startContainer.parentElement.closest('[data-item-id]')?.dataset.itemId,
          box.top >= scroller.top && box.bottom <= scroller.bottom
        ]
      })
    await until(async () => (await highlighted())?.[0] === 'peer finished', 'visible Find highlight')
    assert.deepEqual(await highlighted(), ['peer finished', answer.id, true])
    assert.equal(await find.isFocused(), true, 'Find owns the keyboard after opening a message')
    assert.equal(await app.browser.$('[data-slot="session-find"] [role="status"]').getText(), '1 of 1')
    await app.appearance('session-find')
    await app.browser.keys('Escape')
    await find.waitForExist({ reverse: true })
    assert.equal(await highlighted(), null)
    await app.browser.execute(() =>
      document.activeElement.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'f',
          metaKey: /Mac/.test(navigator.platform),
          ctrlKey: !/Mac/.test(navigator.platform),
          bubbles: true,
          cancelable: true
        })
      )
    )
    const reopened = app.browser.$('[data-slot="session-find"] input')
    await reopened.waitForDisplayed()
    await reopened.setValue('fixture')
    const count = () => app.browser.$('[data-slot="session-find"] [role="status"]').getText()
    await until(async () => (await count()) === '1 of 2', 'two occurrences in a single message')
    await app.browser.keys('Enter')
    await until(async () => (await count()) === '2 of 2', 'second occurrence')
    await app.browser.$('button[aria-label="Next match"]').click()
    await until(async () => (await count()) === '1 of 2', 'forward wrap')
    await app.browser.$('button[aria-label="Previous match"]').click()
    await until(async () => (await count()) === '2 of 2', 'backward wrap')
    await reopened.setValue('no such reply')
    await until(
      async () => (await app.browser.$('[data-slot="session-find"] [role="status"]').getText()) === 'No matches',
      'zero hits'
    )
    const draft = app.browser.$('textarea[aria-label="Message"]')
    await draft.setValue('Leave this draft unsent')
    await app.browser.execute(() =>
      document.activeElement.dispatchEvent(
        new KeyboardEvent('keydown', {
          key: 'k',
          metaKey: /Mac/.test(navigator.platform),
          ctrlKey: !/Mac/.test(navigator.platform),
          bubbles: true,
          cancelable: true
        })
      )
    )
    const sameSession = app.browser.$('[data-slot="command-input"]')
    await waitForPopoverControl(app.browser, sameSession)
    await sameSession.setValue('peer finished')
    const row = app.browser.$('[data-slot="command-item"]')
    await row.waitForDisplayed()
    await row.click()
    await until(
      async () => (await count()) === '1 of 1' && (await reopened.isFocused()),
      'new result focuses an already open Find'
    )
    await app.browser.keys('Enter')
    await until(async () => (await count()) === '1 of 1' && (await reopened.isFocused()), 'Enter stays in Find')
    assert.equal(await draft.getValue(), 'Leave this draft unsent')
    await app.browser.$('button[aria-label="Close find"]').click()
    await draft.clearValue()
    await reopened.waitForExist({ reverse: true })
    app.result.assertions.push(
      'The palette opens the saved reply on Enter. Find focuses and highlights the exact text, closes on Escape, reopens on the platform shortcut and reports zero matches.'
    )
    await app.selectSession()
    assert.deepEqual(await app.identity(), identity)
    assert.equal(await app.text(), text)
    assert.equal(await app.browser.$('[data-slot="request-receipt"]').getText(), receipt)
    assert.equal(await app.state(), 'completed')
    await noNewProvider(app, records)
    await noReplay()
    await app.reload()
    await app.selectSession()
    await app.browser.$('[data-turn-status="completed"]').waitForExist()
    assert.deepEqual(await app.identity(), identity)
    assert.equal(await app.text(), text)
    await noNewProvider(app, records)
    await noReplay()
    await app.appearance('restored-history')
    assert.deepEqual((await saveStore(app, 'restored-store')).history.sessions, before.history.sessions)
    // An unavailable CLI must not hide history either; replay was observed above, with the CLI present.
    await app.close()
    app.executable = join(app.output, 'absent-codex')
    await app.open()
    await app.selectSession()
    assert.deepEqual(await app.identity(), identity)
    assert.equal(await app.text(), text)
    assert.equal(await app.browser.$('[data-slot="request-receipt"]').getText(), receipt)
    assert.equal(await app.state(), 'completed')
    await noReplay()
    const origin = await app.browser.getUrl()
    for (const [state, selector] of [
      ['find', '[data-slot="session-find"]'],
      ['savedReply', '[data-slot="command-item"]']
    ]) {
      await app.browser.url(
        new URL(
          `/fixtures.html?file=components/session-search/session-search&state=${state}&bare=1&motion=reduced`,
          origin
        ).href
      )
      await app.browser.$(`[data-fixture-root] ${selector}`).waitForDisplayed()
      await app.appearance(`target-${state}`)
    }
    app.result.assertions.push(
      'Completed messages/work/settled approval receipt preserve IDs, order, text, selection and outcome after Quit/relaunch/reload without the workspace, with the installed provider recording no start, resume or answer, and after a relaunch without the CLI'
    )
  })
  await scenario('H2', 'history-crash', async (app) => {
    await app.setup()
    await app.send()
    await until(
      async () => (await app.text()).includes('UNFINISHED_SECRET_FRAGMENT_H2'),
      'distinct completed and unfinished messages'
    )
    const before = await saveStore(app, 'before-crash-store')
    const session = before.history.sessions[0]
    assert.equal(
      session.items.find((i) => i.providerReference === 'assistant').text,
      'Completed before application loss.'
    )
    assert.equal(session.items.find((i) => i.providerReference === 'unfinished-message').text, '')
    const bytes = await liveStoreBytes(app)
    assert.equal(bytes.includes(Buffer.from('UNFINISHED_SECRET_FRAGMENT_H2')), false)
    assert.equal(bytes.includes(Buffer.from('UNFINISHED_COMMAND_FRAGMENT_H2')), false)
    assert.equal(JSON.stringify(before).includes('UNFINISHED_'), false)
    await app.capture('before-forced-kill')
    await crash(app)
    let records = await app.records()
    await app.open()
    records = await passiveStartup(app, records)
    await app.selectSession()
    await app.terminal('interrupted')
    assert.equal(await app.text(), 'Completed before application loss.')
    assert.equal((await app.identity()).session, session.id)
    assert.match(await app.browser.$('[role="alert"]').getText(), /Application lost/)
    assert.ok(await app.browser.$('[data-work-status="unknown"]').isExisting())
    assert.match(
      (await app.browser.$$('[data-slot="tool-run"]').map((run) => run.getText())).join('\n'),
      /outcome unconfirmed/i
    )
    await noNewProvider(app, records)
    const recovered = await saveStore(app, 'recovered-store')
    assert.deepEqual(
      recovered.history.sessions[0].items.map((i) => i.id),
      session.items.map((i) => i.id)
    )
    assert.ok(recovered.history.sequence > before.history.sequence)
    const identity = await app.identity()
    await app.close()
    assert.deepEqual(await app.records(), records, 'restored history stays passive through Quit')
    await app.open()
    records = await passiveStartup(app, records)
    await app.selectSession()
    assert.deepEqual(await app.identity(), identity)
    assert.equal(await app.text(), 'Completed before application loss.')
    assert.deepEqual((await saveStore(app, 'second-relaunch-store')).history.sessions, recovered.history.sessions)
    await noNewProvider(app, records)
    app.result.assertions.push(
      'SIGKILL of actual host preserves earlier completed message and user/IDs; unfinished message/output absent from SQLite bytes and every payload; recovery is truthful and idempotent'
    )
  })
  for (const outcome of ['interrupted', 'completed'])
    await scenario(`H2-terminal-${outcome}`, `history-terminal-${outcome}`, async (app) => {
      await app.setup()
      await app.send()
      await until(
        async () =>
          (await jsonLines(join(app.control, 'peer.jsonl'))).some((r) => r.stage === 'terminal-history-ready'),
        'completed Items before terminal snapshot'
      )
      await until(
        async () =>
          inspect(app).history.sessions[0].items.find((i) => i.providerReference === 'completed-file')?.completed,
        'completed Items committed before stale terminal entries'
      )
      const before = await saveStore(app, 'before-terminal-store')
      const oldItems = before.history.sessions[0].items
      await app.gate('continue')
      await app.terminal(outcome)
      const terminal = await saveStore(app, 'terminal-store')
      const identity = await app.identity()
      const terminalBytesContainFragment = (await liveStoreBytes(app)).includes(Buffer.from('UNFINISHED_TERMINAL_'))
      await app.close()
      let records = await app.records()
      await app.open()
      records = await passiveStartup(app, records)
      await app.selectSession()
      assert.equal(await app.state(), outcome)
      assert.deepEqual(await app.identity(), identity)
      await noNewProvider(app, records)
      const restored = await saveStore(app, 'restored-terminal-store')
      const items = restored.history.sessions[0].items
      const find = (reference) => items.find((i) => i.providerReference === reference)
      const observed = {
        priorItemsUnchanged: oldItems.every(
          (old) => JSON.stringify(items.find((i) => i.id === old.id)) === JSON.stringify(old)
        ),
        unfinishedCommandComplete: find('unfinished-terminal-command').completed,
        unfinishedCommandOutput: find('unfinished-terminal-command').work.output,
        unfinishedFileComplete: find('unfinished-terminal-file').completed,
        unfinishedFileDiff: find('unfinished-terminal-file').work.changes[0].diff,
        terminalPayloadContainsFragment: JSON.stringify(terminal).includes('UNFINISHED_TERMINAL_'),
        terminalBytesContainFragment,
        restoredPayloadContainsFragment: JSON.stringify(restored).includes('UNFINISHED_TERMINAL_'),
        finalMessage: find('terminal-final-message').text,
        finalMessageComplete: find('terminal-final-message').completed,
        confirmedCommand: find('terminal-confirmed-command').work,
        confirmedFileComplete: find('terminal-confirmed-file').completed,
        confirmedFileDiff: find('terminal-confirmed-file').work.changes[0].diff,
        failedCommandComplete: find('terminal-failed-command').completed,
        failedCommandStatus: find('terminal-failed-command').work.status,
        failedCommandOutput: find('terminal-failed-command').work.output,
        declinedFileComplete: find('terminal-declined-file').completed,
        declinedFileStatus: find('terminal-declined-file').work.status
      }
      await writeFile(join(app.output, 'terminal-completion-observed.json'), JSON.stringify(observed, null, 2))
      assert.deepEqual(observed, {
        priorItemsUnchanged: true,
        unfinishedCommandComplete: false,
        unfinishedCommandOutput: '',
        unfinishedFileComplete: false,
        unfinishedFileDiff: '',
        terminalPayloadContainsFragment: false,
        terminalBytesContainFragment: false,
        restoredPayloadContainsFragment: false,
        finalMessage: 'Final terminal message.',
        finalMessageComplete: true,
        confirmedCommand: {
          title: 'sh scripts/read-fixture.sh --write',
          status: 'succeeded',
          output: 'CONFIRMED_TERMINAL_OUTPUT',
          outputDroppedBytes: 0,
          changes: [],
          action: { kind: 'command', target: 'scripts/read-fixture.sh' }
        },
        confirmedFileComplete: true,
        confirmedFileDiff: 'confirmed terminal change\n',
        failedCommandComplete: true,
        failedCommandStatus: 'failed',
        failedCommandOutput: 'CONFIRMED_TERMINAL_FAILURE',
        declinedFileComplete: true,
        declinedFileStatus: 'declined'
      })
      assert.ok(await app.browser.$('[data-work-status="unknown"]').isExisting())
      assert.match(
        (await app.browser.$$('[data-slot="tool-run"]').map((run) => run.getText())).join('\n'),
        /outcome unconfirmed/i
      )
      await app.capture('restored-terminal-completion')
      app.result.assertions.push(
        'Turn terminality does not complete in-progress command/file Items; SQL bytes/payloads omit unfinished fragments and stale entries cannot overwrite prior completed Items; final message and confirmed terminal work persist'
      )
    })
  for (const selected of [false, true])
    await scenario(selected ? 'H3-submitted' : 'H3-pending', 'approval-command', async (app) => {
      await app.setup()
      await app.send()
      await app.approval()
      if (selected) {
        await app.choose('Run once')
        await until(
          async () => await app.browser.$('[data-response-submitted="true"]').isExisting(),
          'submitted unresolved answer before crash'
        )
      }
      const before = await saveStore(app, 'before-crash-store')
      const request = before.history.sessions[0].requests[0]
      assert.equal(request.responseSubmitted, selected)
      await crash(app)
      let records = await app.records()
      await app.open()
      records = await passiveStartup(app, records)
      await app.selectSession()
      await app.terminal('interrupted')
      const recovered = (await saveStore(app, 'recovered-store')).history.sessions[0].requests[0]
      assert.equal(recovered.id, request.id)
      assert.equal(recovered.status, 'expired')
      assert.equal(recovered.uncertain, selected)
      assert.equal(recovered.selectedOption, request.selectedOption)
      assert.equal(recovered.responseSubmitted, selected)
      const receipt = await app.browser.$('[data-slot="request-receipt"]').getText()
      if (selected) assert.match(receipt, /The answer may not have reached the provider\./)
      await noNewProvider(app, records)
      await app.close()
      assert.deepEqual(await app.records(), records, 'expired Requests are not replayed before Quit')
      await app.open()
      records = await passiveStartup(app, records)
      await app.selectSession()
      assert.deepEqual((await saveStore(app, 'second-relaunch-store')).history.sessions[0].requests[0], recovered)
      await noNewProvider(app, records)
      const answers = (await jsonLines(join(app.control, 'peer.jsonl'))).filter((r) => r.stage === 'answer')
      assert.equal(answers.length, selected ? 1 : 0)
      app.result.assertions.push(
        'Actual host loss expires old Request, preserves selection/submission uncertainty, removes answer buttons, and never resends on either relaunch'
      )
    })
  await scenario('H4', 'ordinary', async (app) => {
    await app.setup()
    await app.send()
    await app.partial()
    const identity = await app.identity()
    for (const alias of ['direct', 'symlink', 'hardlink']) {
      const second = new CodexApp(service, binary, run, `H4-second-${alias}`, 'ordinary')
      second.port = 4446
      second.dataDir = app.dataDir
      if (alias !== 'direct') {
        second.dataDir = join(app.output, `alias-${alias}`)
        // Another spelling of the same folder. Windows makes a symlink only with a privilege,
        // so there it is a directory junction, which any user can make.
        if (alias === 'symlink') {
          const kind = process.platform === 'win32' ? 'junction' : undefined
          await symlink(app.dataDir, second.dataDir, kind)
          if (kind) app.result.folderAlias = kind
        } else {
          await mkdir(second.dataDir, { mode: 0o700 })
          await link(database(app), database(second))
        }
      }
      // The run's artifacts are copied afterwards, and copying a junction makes a symlink,
      // which Windows refuses without a privilege. Unlinking removes the junction, not the store.
      const removeJunction = () => (app.result.folderAlias && alias === 'symlink' ? unlink(second.dataDir) : undefined)
      await second
        .run(async (other) => {
          await other.browser.$('[data-slot="storage-error"]').waitForDisplayed()
          const error = await other.browser.$('[data-slot="storage-error"]').getText()
          if (process.platform === 'linux' && alias === 'symlink') {
            // Linux refuses a redirected data directory before opening SQLite.
            assert.match(error, /private data directory/)
          } else {
            assert.match(error, /already open|cannot be locked/)
            assert.ok(error.includes('history.sqlite3'))
          }
          assert.equal(await other.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
          assert.equal((await other.records()).length, 0)
          assert.deepEqual(await app.identity(), identity)
          assert.equal(await app.state(), 'working')
          await other.capture('ownership-error')
        })
        .finally(removeJunction)
    }
    await app.gate('continue')
    await app.terminal('completed')
    const completed = (await saveStore(app, 'first-owner-store')).history.sessions
    await app.close()
    // A host that failed to reacquire ownership also leaves the store unchanged;
    // only the absence of the storage error proves the lock was released.
    await app.open()
    await app.selectSession()
    assert.equal(await app.browser.$('[data-slot="storage-error"]').isExisting(), false)
    assert.deepEqual((await saveStore(app, 'released-after-quit')).history.sessions, completed)
    await crash(app)
    await app.open()
    await app.selectSession()
    assert.equal(await app.browser.$('[data-slot="storage-error"]').isExisting(), false)
    assert.deepEqual((await saveStore(app, 'released-after-kill')).history.sessions, completed)
    app.result.assertions.push(
      'Three real second hosts reject direct/symlink/hardlink store ownership while first Turn remains intact; lock releases after ordinary Quit and SIGKILL'
    )
  })
  for (const kind of ['corrupt', 'newer', 'unusable'])
    await scenario(
      `H5-${kind}`,
      'ordinary',
      async (app) => {
        await app.browser.$('[data-slot="storage-error"]').waitForDisplayed()
        const message = await app.browser.$('[data-slot="storage-error"]').getText()
        assert.match(message, /History unavailable/)
        assert.ok(message.includes('history.sqlite3'))
        if (kind === 'newer') assert.match(message, /schema 9999 is newer than supported/)
        assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
        assert.equal((await app.records()).length, 0)
        await app.capture('visible-storage-error')
        if (kind !== 'unusable')
          assert.equal(
            createHash('sha256')
              .update(await readFile(database(app)))
              .digest('hex'),
            app.result.beforeHash
          )
        else assert.equal(await readFile(app.dataDir, 'utf8'), 'keep unusable directory fixture')
        app.result.assertions.push(
          'Native startup error remains visible/read-only and preserves existing store bytes with zero provider work'
        )
      },
      async (app) => {
        await mkdir(app.output, { recursive: true })
        if (kind === 'unusable') await writeFile(app.dataDir, 'keep unusable directory fixture')
        else {
          await mkdir(app.dataDir)
          if (kind === 'corrupt') await writeFile(database(app), 'deliberately corrupt SQLite fixture\n')
          else {
            const db = new DatabaseSync(database(app))
            // Far above any supported schema, so this stays a newer store as the
            // engine's own version grows. A value at or below it is an old store
            // that fails for another reason.
            db.exec('CREATE TABLE future(value); PRAGMA user_version=9999;')
            db.close()
          }
          app.result.beforeHash = createHash('sha256')
            .update(await readFile(database(app)))
            .digest('hex')
        }
      }
    )
  await scenario('H5-transaction', 'ordinary', async (app) => {
    await app.setup()
    const before = await saveStore(app, 'before-failed-transaction')
    const db = new DatabaseSync(database(app))
    db.exec(
      "CREATE TRIGGER reject_effect BEFORE INSERT ON receipts BEGIN SELECT RAISE(ABORT, 'native real SQLite failure'); END;"
    )
    db.close()
    await app.browser.$('textarea[aria-label="Message"]').setValue('This message must never start a provider Turn')
    const send = app.browser.$('button[aria-label="Send"]')
    await send.waitForEnabled()
    await send.click()
    await app.browser.$('[data-slot="storage-error"]').waitForDisplayed()
    assert.match(await app.browser.$('[data-slot="storage-error"]').getText(), /History write failed/)
    assert.equal(await app.browser.$('[data-session-id]').isExisting(), false)
    assert.equal(await app.browser.$('textarea[aria-label="Message"]').getProperty('readOnly'), true)
    assert.deepEqual(await saveStore(app, 'after-failed-transaction'), before)
    assert.equal(
      (await app.records()).some(
        (r) => r.direction === 'out' && ['thread/start', 'turn/start'].includes(r.message.method)
      ),
      false
    )
    await app.capture('transaction-rejected')
    app.result.assertions.push(
      'Real SQLite trigger aborts command after entity row writes; all rows roll back and no provider thread/Turn effect escapes'
    )
  })
  await scenario('H7-space', 'ordinary', async (app) => {
    await app.setup()
    await app.send()
    await app.partial()
    await app.gate('continue')
    await app.terminal('completed')
    const { session } = await app.identity()
    await app.close()
    // A store from before freed pages were tracked, with 12 MB more saved text.
    const pragma = (db, name) => Object.values(db.prepare(`PRAGMA ${name}`).get())[0]
    const db = new DatabaseSync(database(app))
    db.exec('PRAGMA auto_vacuum=NONE; VACUUM')
    assert.equal(pragma(db, 'auto_vacuum'), 0)
    db.prepare("INSERT INTO paging_texts VALUES ('filler', ?, 'filler', 'output', 'filler', 12000000, '')").run(session)
    const part = db.prepare("INSERT INTO paging_text_parts VALUES ('filler', ?, ?, ?)")
    for (let n = 0; n < 200; n++) part.run(n, n * 60000, 'saved output '.repeat(5000).slice(0, 60000))
    db.close()
    const before = await saveStore(app, 'before-rewrite')
    const records = await app.records()
    await app.open()
    await passiveStartup(app, records)
    await app.selectSession()
    assert.equal(await app.state(), 'completed')
    const opened = new DatabaseSync(database(app), { readOnly: true })
    assert.equal(pragma(opened, 'auto_vacuum'), 2)
    opened.close()
    assert.deepEqual((await saveStore(app, 'after-rewrite')).history.sessions, before.history.sessions)
    const full = (await stat(database(app))).size
    const { title } = before.history.sessions[0]
    await sessionAction(app, session, title, 'Delete…')
    await app.browser.$('[role="dialog"]').$('button=Delete').click()
    await until(
      async () => (await stat(database(app))).size < full - 11_000_000,
      'the history file gives the space back'
    )
    assert.equal(await app.browser.$('[data-slot="storage-error"]').isExisting(), false)
    app.result.space = { before: full, after: (await stat(database(app))).size }
    await app.capture('session-deleted')
    app.result.assertions.push(
      'A store from an earlier version keeps its history through the one-time rewrite, and deleting its Session in the app shrinks the file on disk'
    )
  })
  await scenario('H6', 'live', async (app) => {
    await app.setup()
    await app.send(
      'Read fixture.txt in this disposable workspace. Create history-result.txt containing exactly "BYTEBITE_CODE H6: BYTEBITE_CODE fixture 42" followed by a newline. Use normal workspace tools. No subagents, external services or changes outside this fixture. Briefly report when finished.'
    )
    await app.terminal('completed')
    const contents = await readFile(join(app.workspace, 'history-result.txt'), 'utf8')
    assert.equal(
      process.platform === 'win32' ? contents.replace(/\r\n$/, '\n') : contents,
      'BYTEBITE_CODE H6: BYTEBITE_CODE fixture 42\n'
    )
    const identity = await app.identity()
    const text = await app.text()
    const saved = await saveStore(app, 'completed-live-store')
    const selection = saved.history.sessions[0].turns[0].modelSelection
    assert.equal(selection.model, 'gpt-6-luna')
    assert.equal(selection.effort, 'medium')
    await app.close()
    const records = await app.records()
    assert.equal(records.filter((r) => r.direction === 'out' && r.message.method === 'turn/start').length, 1)
    app.live = false
    app.executable = join(app.output, 'absent-codex')
    await app.open()
    await app.selectSession()
    assert.deepEqual(await app.identity(), identity)
    assert.equal(await app.text(), text)
    assert.equal(await app.state(), 'completed')
    assert.deepEqual((await saveStore(app, 'restored-live-store')).history.sessions, saved.history.sessions)
    await noNewProvider(app, records)
    await app.capture('restored-live-history')
    app.result.actualLiveTurnCount = 1
    app.result.fileEffects = { contents, path: join(app.workspace, 'history-result.txt') }
    app.result.assertions.push(
      'One actual gpt-6-luna/medium file-writing Turn survives Quit/relaunch with same history and zero additional provider calls'
    )
  })
  assert.ok(results.length, `No history case selected: ${only}`)
  if (failures.length) throw new Error(`Failed cases: ${failures.join('; ')}`)
}
