import assert from 'node:assert/strict'
import { test } from 'node:test'
import { turnOverview } from './scripted-engine-connection.ts'
import { RealWorkspaceFiles } from '../../apps/desktop/src/real-source/workspace-files-source.ts'
import { SettingsStore } from '../../apps/desktop/src/real-source/settings-store.ts'
import { showFileTab } from '../../apps/desktop/src/components/side-panel/side-panels.ts'

const tick = () => new Promise(setImmediate)
const snapshot = (workspace = '/work') => ({ epoch: 'epoch', sessions: [{ id: 's', workspace }] })
const dir = ({ sessionId, path }, fields = {}) => ({
  sessionId,
  path,
  workspaceBinding: 'binding',
  revision: 'r',
  entries: [],
  nextCursor: null,
  totalKnown: 0,
  outcome: 'ready',
  ...fields
})
const result = ({ sessionId, path }, content, fields = {}) => ({
  sessionId,
  path,
  workspaceBinding: 'binding',
  revision: 'r',
  sizeBytes: 4,
  content,
  ...fields
})
const piece = (text, fields = {}) => ({
  kind: 'textComplete',
  text,
  startByte: 0,
  endByte: text.length,
  startLine: 1,
  endLine: 2,
  totalLines: 2,
  eof: true,
  clampedLine: null,
  nextCursor: null,
  ...fields
})
const entry = (path, kind = 'file') => ({ path, name: path, kind, ignored: 'notIgnored' })

function harness(directory, file, persisted = []) {
  const writes = []
  const settings = new SettingsStore(
    async (command) => {
      assert.equal(command.kind, 'saveSetting')
      writes.push(command.setting)
      return {
        accepted: true,
        commandId: command.commandId,
        projectId: null,
        sessionId: null,
        turnId: null,
        error: null
      }
    },
    async () => ({ sequence: 1, settings: persisted }),
    () => 'command'
  )
  const source = new RealWorkspaceFiles(directory, file, settings.sidePanels, settings.markdownMode)
  const unsub = source.start()
  source.snapshot(snapshot())
  const open = (target) => {
    settings.sidePanels.save(showFileTab(settings.sidePanels.read(), 's', target))
    const tab = settings.sidePanels.read().s.tabs.findLast((tab) => tab.kind === 'file' && tab.path === target.path)
    assert.ok(tab?.kind === 'file')
    source.setVisible({ ...tab, sessionId: 's' })
  }
  return {
    source,
    settings,
    writes,
    open,
    close: () => {
      unsub()
      source.close()
    }
  }
}

/** @param {RealWorkspaceFiles} source @param {string} path */
function completeText(source, path) {
  const content = source.file('s', path)?.result?.content
  assert.equal(content?.kind, 'textComplete')
  return content.text
}

test('a positioned complete read assembles the whole file after a revision changes between pieces', async () => {
  const calls = []
  const { source, open, close } = harness(dir, async (request) => {
    calls.push(request)
    if (calls.length === 1) return result(request, piece('old\n', { nextCursor: 'old' }))
    if (calls.length === 2) return result(request, piece('torn'), { revision: 'new' })
    if (calls.length === 3) return result(request, piece('one\n', { nextCursor: 'new' }), { revision: 'new' })
    return result(request, piece('two', { startByte: 4, endByte: 7, startLine: 2 }), { revision: 'new' })
  })
  open({ path: 'file.ts', line: 2, endLine: 8 })
  await tick()
  assert.deepEqual(
    calls.map(({ cursor, line, endLine }) => [cursor, line, endLine]),
    [
      [null, null, null],
      ['old', null, null],
      [null, null, null],
      ['new', null, null]
    ]
  )
  assert.equal(completeText(source, 'file.ts'), 'one\ntwo')
  close()
})

test('large and invalid-position reads use the host position protocol', async () => {
  const calls = []
  const { source, open, close } = harness(dir, async (request) => {
    calls.push(request.line)
    if (request.line === 0) return result(request, { kind: 'invalidPosition' })
    return result(request, { kind: 'textWindow', text: 'text', startLine: request.line ?? 1, endLine: 401 })
  })
  open({ path: 'large.txt', line: 18 })
  await tick()
  assert.deepEqual(calls, [null, 18])
  const window = source.file('s', 'large.txt')?.result?.content
  assert.equal(window?.kind, 'textWindow')
  assert.equal(window.startLine, 18)
  open({ path: 'invalid.txt', line: -5 })
  await tick()
  assert.deepEqual(calls, [null, 18, 0])
  assert.equal(source.file('s', 'invalid.txt').result.content.kind, 'invalidPosition')
  close()
})

test('expired directory cursors restart without mixing pages and a failed refresh retains the listing', async () => {
  const cursors = []
  const { source, close } = harness(async (request) => {
    cursors.push(request.cursor)
    switch (cursors.length) {
      case 1:
        return dir(request, { entries: [entry('old')], nextCursor: 'expired' })
      case 2:
        return dir(request, { outcome: 'staleCursor' })
      case 3:
        return dir(request, { entries: [entry('first')], nextCursor: 'fresh', revision: 'next' })
      case 4:
        return dir(request, { entries: [entry('second')], revision: 'next' })
      default:
        return dir(request, { outcome: 'timedOut' })
    }
  })
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  source.loadMore('s', '')
  await tick()
  source.refreshFiles('s')
  await tick()
  assert.deepEqual(cursors, [null, 'expired', null, 'fresh', null])
  const folder = source.tree('s').folders.get('')
  assert.deepEqual(
    folder.page.entries.map(({ path }) => path),
    ['first', 'second']
  )
  assert.equal(folder.error, 'timedOut')
  close()
})

test('retrying a failed Load more requests the same continuation', async () => {
  const cursors = []
  const { source, close } = harness(async (request) => {
    cursors.push(request.cursor)
    if (!request.cursor) return dir(request, { entries: [entry('first')], nextCursor: 'second' })
    if (cursors.length === 2) return dir(request, { outcome: 'timedOut' })
    return dir(request, { entries: [entry('second')] })
  })
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  source.loadMore('s', '')
  await tick()
  assert.equal(source.tree('s').folders.get('').retryMore, true)
  source.refreshFolder('s', '')
  await tick()
  assert.deepEqual(cursors, [null, 'second', 'second'])
  assert.deepEqual(
    source
      .tree('s')
      .folders.get('')
      .page.entries.map(({ path }) => path),
    ['first', 'second']
  )
  close()
})

test('directory reads cap concurrency and coalesce overlapping refreshes per folder', async () => {
  const requests = []
  const paths = Array.from({ length: 7 }, (_, index) => `folder-${index}`)
  const { source, close } = harness((request) =>
    request.path
      ? new Promise((resolve) => requests.push(() => resolve(dir(request))))
      : Promise.resolve(dir(request, { entries: paths.map((path) => entry(path, 'directory')) }))
  )
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  paths.forEach((path) => source.toggleFolder('s', path))
  assert.equal(requests.length, 4)
  source.refreshFolder('s', paths[0])
  source.refreshFolder('s', paths[0])
  for (let index = 0; index < 8; index++) {
    assert.ok(requests[index], `request ${index + 1} started`)
    requests[index]()
    await tick()
    assert.ok(requests.length - index - 1 <= 4)
  }
  assert.equal(requests.length, 8)
  close()
})

test('queued folder reads yield to the opened file and resume when the tree is visible again', async () => {
  const paths = Array.from({ length: 8 }, (_, i) => `dir-${i}`)
  const pending = []
  const { source, open, close } = harness(
    (request) =>
      request.path
        ? new Promise((resolve) => pending.push({ path: request.path, finish: () => resolve(dir(request)) }))
        : Promise.resolve(dir(request, { entries: paths.map((path) => entry(path, 'directory')) })),
    async (request) => result(request, piece('opened'))
  )
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  for (const path of paths) source.toggleFolder('s', path)
  assert.equal(pending.length, 4)
  open({ path: 'note.txt' })
  pending.shift().finish()
  await tick()
  assert.equal(
    source.file('s', 'note.txt').result?.content.kind,
    'textComplete',
    'the first free read slot serves the file'
  )
  assert.equal(pending.length, 3, 'hidden folders do not start native reads')
  for (const read of pending.splice(0)) read.finish()
  await tick()
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  assert.deepEqual(
    pending.map(({ path }) => path),
    paths.slice(4)
  )
  for (const read of pending) read.finish()
  await tick()
  for (const path of paths) assert.ok(source.tree('s').folders.get(path).page)
  close()
})

test('settlement refreshes the visible file and a workspace change removes file tabs and fences late reads', async () => {
  const requests = []
  const { source, open, settings, close } = harness(
    dir,
    (request) => new Promise((resolve) => requests.push((content) => resolve(result(request, content))))
  )
  settings.sidePanels.save({ s: { open: true, activeTabId: 'files', tabs: [{ id: 'files', kind: 'files' }] } })
  open({ path: 'file.ts' })
  requests[0](piece('before'))
  await tick()
  source.event({
    sequence: 2,
    update: { kind: 'turnChanged', sessionId: 's', turn: turnOverview('s', 't', 1, 'completed') }
  })
  assert.equal(requests.length, 2)
  source.snapshot(snapshot('/new'))
  assert.deepEqual(settings.sidePanels.read().s.tabs, [{ id: 'files', kind: 'files' }])
  requests[1](piece('stale'))
  await tick()
  assert.equal(source.file('s', 'file.ts'), undefined)
  close()
})

test('a different binding during assembly drops the file and its tab', async () => {
  const { source, open, settings, close } = harness(dir, async (request) =>
    request.cursor
      ? result(request, piece('second'), { workspaceBinding: 'different' })
      : result(request, piece('first', { nextCursor: 'second' }))
  )
  open({ path: 'file.txt' })
  await tick()
  assert.equal(source.file('s', 'file.txt'), undefined)
  assert.deepEqual(settings.sidePanels.read().s.tabs, [{ kind: 'new', id: 'new' }])
  close()
})

test('a confirmed binding change resets the tree and ignores old in-flight reads', async () => {
  let binding = 'binding'
  let failReload = true
  let finishOld
  const { source, open, settings, close } = harness(
    async (request) => {
      if (request.path)
        return new Promise((resolve) => {
          finishOld = () => resolve(dir(request))
        })
      const outcome = binding === 'new' && failReload ? 'timedOut' : 'ready'
      return dir(request, { workspaceBinding: binding, outcome, entries: [entry(binding, 'directory')] })
    },
    async (request) => result(request, piece(binding), { workspaceBinding: binding })
  )
  settings.sidePanels.save({
    s: {
      open: true,
      activeTabId: 'files',
      tabs: [
        { id: 'files', kind: 'files' },
        { id: 'changes', kind: 'changes' }
      ]
    }
  })
  open({ path: 'file.txt' })
  await tick()
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  source.toggleFolder('s', 'binding')
  source.selectPath('s', 'binding')
  source.rememberTreeScroll('s', 50)
  binding = 'new'
  source.refreshFolder('s', '')
  await tick()
  assert.deepEqual(
    settings.sidePanels.read().s.tabs.map(({ kind }) => kind),
    ['files', 'changes']
  )
  assert.equal(source.file('s', 'file.txt'), undefined)
  assert.equal(source.tree('s').folders.size, 1)
  assert.equal(source.tree('s').folders.get('').error, 'timedOut')
  assert.equal(source.tree('s').expanded.size, 0)
  assert.equal(source.tree('s').selected, undefined)
  assert.equal(source.tree('s').scrollTop, 0)
  failReload = false
  source.refreshFolder('s', '')
  await tick()
  finishOld()
  await tick()
  assert.equal(source.tree('s').folders.get('').page.entries[0].path, 'new')
  open({ path: 'file.txt' })
  await tick()
  assert.equal(completeText(source, 'file.txt'), 'new')
  close()
})

test('an engine epoch change removes file tabs even at the same workspace path', async () => {
  const { source, open, settings, close } = harness(dir, async (request) => result(request, piece('old')))
  open({ path: 'file.txt' })
  await tick()
  source.snapshot({ ...snapshot(), epoch: 'new' })
  assert.deepEqual(settings.sidePanels.read().s.tabs, [{ kind: 'new', id: 'new' }])
  assert.equal(source.file('s', 'file.txt'), undefined)
  close()
})

test('settlement refreshes a visible file in the same workspace or a nested Session', async () => {
  const requests = []
  const { source, open, settings, close } = harness(dir, async (request) => {
    requests.push(request.sessionId)
    return result(request, piece(String(requests.length)))
  })
  source.snapshot({
    epoch: 'epoch',
    sessions: [
      ...snapshot().sessions,
      { id: 'b', workspace: '/work' },
      { id: 'c', workspace: '/workshop' },
      { id: 'd', workspace: '/work/src' }
    ]
  })
  open({ path: 'file.txt' })
  await tick()
  const panels = settings.sidePanels.read()
  for (const [index, sessionId] of ['c', 'b', 'b', 'd'].entries()) {
    source.event({
      sequence: index + 2,
      update: { kind: 'turnChanged', sessionId, turn: turnOverview(sessionId, 't', 1, 'completed') }
    })
    await tick()
    assert.equal(requests.length, [1, 2, 2, 3][index], 'ignore similar prefixes and repeated settlement')
  }
  assert.deepEqual(requests, ['s', 's', 's'])
  assert.equal(completeText(source, 'file.txt'), '3')
  assert.deepEqual(settings.sidePanels.read(), panels)
  close()
})

test('inactive directory pages share a cache budget while visible pages and tree state survive', async () => {
  const paths = ['first', 'second', 'third']
  const requests = []
  const { source, close } = harness(async (request) => {
    requests.push([request.sessionId, request.path, request.cursor])
    const entries = request.path
      ? Array.from({ length: 7100 }, (_, index) => entry(`${request.path}/${index}`))
      : paths.map((path) => entry(path, 'directory'))
    return dir(request, { entries })
  })
  source.snapshot({
    epoch: 'epoch',
    sessions: [...snapshot().sessions, { id: 'b', workspace: '/other' }, { id: 'c', workspace: '/third' }]
  })
  source.setVisible({ kind: 'files', sessionId: 'b' })
  await tick()
  source.toggleFolder('b', 'first')
  await tick()
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  for (const path of paths) {
    source.toggleFolder('s', path)
    await tick()
  }
  source.selectPath('s', 'first/0')
  assert.ok(source.tree('s').folders.get('first').page)
  assert.ok(source.tree('b').folders.get('first').page)
  source.setVisible({ kind: 'files', sessionId: 'c' })
  await tick()
  assert.ok(!source.tree('b').folders.get('first').page)
  assert.ok(!source.tree('s').folders.get('first').page)
  assert.ok(source.tree('s').folders.get('second').page)
  assert.ok(source.tree('s').folders.get('third').page)
  assert.ok(source.tree('c').folders.get('').page)
  assert.deepEqual([...source.tree('s').expanded], paths)
  assert.equal(source.tree('s').selected, 'first/0')
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  assert.ok(source.tree('s').folders.get('first').page)
  assert.equal(requests.filter(([id, path]) => id === 's' && path === 'first').length, 2)
  assert.equal(requests.filter(([id, path]) => id === 's' && path === 'second').length, 1)
  close()
})

test('a chat image read that saw the image missing before an invalidation is read again', async () => {
  // The provider writes the image while the first read is in flight; the Turn settles before
  // that read answers that it is missing.
  const answers = []
  let requests = 0
  const { source, close } = harness(dir, (request) => {
    requests++
    return new Promise((resolve) => answers.push((content) => resolve(result(request, content))))
  })
  const image = { kind: 'image', mimeType: 'image/png', dataBase64: 'YQ==', width: 1, height: 1 }
  const scope = source.chatImageScope('s')
  source.loadChatImage('s', 'chart.png')
  await tick()
  assert.equal(requests, 1)
  source.invalidateSession('s')
  answers.shift()({ kind: 'missing' })
  await tick()
  assert.equal(source.chatImage('s', 'chart.png'), undefined)
  assert.notEqual(source.chatImageScope('s'), scope, 'the conversation asks for the image again')
  source.loadChatImage('s', 'chart.png')
  await tick()
  assert.equal(requests, 2, 'the late missing answer was not kept as final')
  answers.shift()(image)
  await tick()
  assert.ok(source.chatImage('s', 'chart.png'))
  close()
})

test('inactive bodies are evicted, and a file gone from the workspace releases its bytes without claiming a deletion', async () => {
  const body = 'a'.repeat(1024 * 1024)
  let missing = false
  const { source, open, close } = harness(dir, async (request) =>
    result(request, missing ? { kind: 'missing' } : piece(body))
  )
  for (let index = 0; index < 7; index++) {
    open({ path: `file-${index}` })
    await tick()
  }
  assert.equal(source.file('s', 'file-0').result, undefined)
  assert.equal(completeText(source, 'file-6').length, body.length)
  missing = true
  source.refreshFile('s', 'file-6')
  await tick()
  assert.equal(source.file('s', 'file-6').result.content.kind, 'missing')
  assert.equal(source.file('s', 'file-6').absent, true, 'a file read before is no longer in the workspace')
  assert.equal(
    source.file('s', 'file-6').deleted,
    false,
    'a branch switch can remove it too, so it is not called deleted'
  )
  open({ path: 'no-such-file' })
  await tick()
  assert.equal(Boolean(source.file('s', 'no-such-file').deleted), false)
  assert.equal(Boolean(source.file('s', 'no-such-file').absent), false)
  open({ path: 'removed-in-git', deleted: true })
  await tick()
  assert.equal(source.file('s', 'removed-in-git').deleted, true, 'a Git deletion keeps the deleted state')
  close()
})

test('only one outside tab survives and no outside path is sent to settings', async () => {
  const { open, settings, writes, close } = harness(dir, async (request) =>
    result(request, { kind: 'outsideWorkspace' })
  )
  open({ path: '/other/first' })
  await tick()
  open({ path: '/elsewhere/second' })
  await tick()
  assert.deepEqual(
    settings.sidePanels
      .read()
      .s.tabs.filter((tab) => tab.kind === 'file')
      .map(({ path }) => path),
    ['/elsewhere/second']
  )
  await tick()
  assert.ok(
    writes.every(
      (setting) =>
        !JSON.stringify(setting.value).includes('/other') && !JSON.stringify(setting.value).includes('/elsewhere')
    )
  )
  close()
})

test('explicit Markdown mode persists while a positioned reveal only changes the tab', async () => {
  const { source, open, settings, writes, close } = harness(dir, async (request) => result(request, piece('markdown')))
  await settings.load()
  open({ path: 'one.md' })
  await tick()
  source.setMode('s', 'one.md', 'preview')
  open({ path: 'one.md', line: 2 })
  await tick()
  assert.equal(source.file('s', 'one.md').mode, 'source')
  open({ path: 'two.md' })
  await tick()
  assert.equal(source.file('s', 'two.md').mode, 'preview')
  const saved = writes.filter((setting) => setting.key === 'workspaceFiles.markdownMode')
  assert.deepEqual(
    saved.map(({ value }) => value),
    ['preview']
  )
  const reopened = harness(dir, async (request) => result(request, piece('markdown')), saved)
  await reopened.settings.load()
  reopened.open({ path: 'new.md' })
  await tick()
  assert.equal(reopened.source.file('s', 'new.md').mode, 'preview')
  reopened.close()
  close()
})

test('an unavailable workspace discards every cached body and Retry revalidates the visible file', async () => {
  let available = true
  const { source, open, settings, close } = harness(dir, async (request) =>
    result(request, available ? piece('available') : { kind: 'workspaceUnavailable' })
  )
  open({ path: 'a.txt' })
  await tick()
  open({ path: 'b.txt' })
  await tick()
  available = false
  source.refreshFile('s', 'b.txt')
  await tick()
  assert.equal(source.tree('s').unavailable, true)
  assert.equal(source.file('s', 'a.txt').result, undefined)
  assert.equal(source.file('s', 'b.txt').result, undefined)
  assert.equal(settings.sidePanels.read().s.tabs.length, 2)
  available = true
  source.refreshFile('s', 'b.txt')
  await tick()
  assert.equal(source.tree('s').unavailable, false)
  assert.equal(completeText(source, 'b.txt'), 'available')
  close()
})

test('an unavailable workspace reported by a thumbnail discards the tree and fences a pending preview', async () => {
  let pending
  const { source, open, close } = harness(
    async (request) => dir(request, { entries: [entry('a.txt')] }),
    (request) => {
      if (request.path === 'chart.png') return Promise.resolve(result(request, { kind: 'workspaceUnavailable' }))
      if (request.path === 'pending.txt')
        return new Promise((resolve) => {
          pending = () => resolve(result(request, piece('old')))
        })
      return Promise.resolve(result(request, piece('current')))
    }
  )
  source.setVisible({ kind: 'files', sessionId: 's' })
  await tick()
  open({ path: 'a.txt' })
  await tick()
  assert.equal(completeText(source, 'a.txt'), 'current')
  open({ path: 'pending.txt' })
  source.loadChatImage('s', 'chart.png')
  await tick()
  pending()
  await tick()
  assert.equal(source.tree('s').unavailable, true)
  assert.equal(source.tree('s').folders.size, 0)
  assert.equal(source.file('s', 'a.txt').result, undefined)
  assert.equal(source.file('s', 'pending.txt').result, undefined)
  open({ path: 'a.txt' })
  await tick()
  assert.equal(source.tree('s').unavailable, false)
  assert.equal(completeText(source, 'a.txt'), 'current')
  close()
})

test('an absolute path inside the workspace becomes the same persisted tab as the relative path', async () => {
  const { source, open, settings, close } = harness(dir, async (request) =>
    result(request, piece('available'), { path: 'a.txt' })
  )
  open({ path: 'a.txt' })
  await tick()
  open({ path: '/work/a.txt', line: 2 })
  await tick()
  assert.deepEqual(
    settings.sidePanels
      .read()
      .s.tabs.filter((tab) => tab.kind === 'file')
      .map(({ path }) => path),
    ['a.txt']
  )
  assert.equal(completeText(source, 'a.txt'), 'available')
  assert.equal(source.file('s', '/work/a.txt'), undefined)
  close()
})

test('chat image reads deduplicate and discard bytes across workspace replacement, resync and close', async () => {
  const pending = []
  const { source, close } = harness(dir, (request) => new Promise((resolve) => pending.push({ request, resolve })))
  const finish = ({ request, resolve }, workspaceBinding, dataBase64) =>
    resolve(
      result(
        request,
        {
          kind: 'image',
          mimeType: 'image/png',
          width: 10,
          height: 5,
          dataBase64
        },
        { workspaceBinding, path: 'chart.png' }
      )
    )
  const path = './chart.png'
  const read = () => source.chatImage('s', path)
  const load = () => source.loadChatImage('s', path)
  load()
  load()
  assert.equal(pending.length, 1)
  const initial = pending.shift()
  assert.deepEqual(initial.request, { sessionId: 's', path, line: null, endLine: null, cursor: null })
  source.snapshot(snapshot('/new'))
  finish(initial, 'old', 'b2xk')
  await tick()
  assert.equal(read(), undefined)
  load()
  finish(pending.shift(), 'new', 'bmV3')
  await tick()
  assert.deepEqual(read(), {
    name: 'chart.png',
    src: 'data:image/png;base64,bmV3',
    width: 10,
    height: 5
  })
  source.loadChatImage('s', 'other.png')
  const inflight = pending.shift()
  source.resync()
  assert.equal(read(), undefined)
  assert.equal(source.chatImageScope('s'), undefined)
  load()
  assert.equal(pending.length, 0)
  source.snapshot(snapshot('/new'))
  finish(inflight, 'new', 'b2xk')
  await tick()
  assert.equal(source.chatImage('s', 'other.png'), undefined)
  load()
  finish(pending.shift(), 'new', 'bmV3')
  await tick()
  assert.ok(read())
  source.snapshot({ epoch: 'epoch', sessions: [] })
  assert.equal(read(), undefined)
  source.snapshot(snapshot('/new'))
  load()
  close()
  finish(pending.shift(), 'new', 'bmV3')
  await tick()
  assert.equal(read(), undefined)
})

test('chat images share the four-read limit with the file viewer and release old image bytes', async () => {
  const pending = []
  const { source, open, close } = harness(
    dir,
    (request) => new Promise((resolve) => pending.push({ request, resolve }))
  )
  for (const path of ['one.png', 'two.png', 'three.png', 'four.png']) source.loadChatImage('s', path)
  open({ path: 'file.txt' })
  assert.equal(pending.length, 4)
  const large = 'A'.repeat(9 * 1024 * 1024)
  for (const { request, resolve } of pending.splice(0)) {
    resolve(result(request, { kind: 'image', mimeType: 'image/png', dataBase64: large, width: 10, height: 5 }))
  }
  await tick()
  assert.equal(pending.length, 1)
  assert.equal(pending[0].request.path, 'file.txt')
  assert.equal(source.chatImage('s', 'one.png'), undefined)
  assert.ok(source.chatImage('s', 'four.png'))
  const file = pending.shift()
  file.resolve(result(file.request, piece('file')))
  await tick()
  source.loadChatImage('s', 'one.png')
  assert.equal(pending.length, 1, 'an evicted image can be reread')
  const image = pending.shift()
  image.resolve(
    result(image.request, { kind: 'image', mimeType: 'image/png', dataBase64: 'YQ==', width: 1, height: 1 })
  )
  await tick()
  assert.ok(source.chatImage('s', 'one.png'))
  close()
})

test('an absolute link that resolves inside the workspace still respects the normal file tab limit', async () => {
  const { open, settings, close } = harness(dir, async (request) =>
    result(request, piece('local'), { path: 'local.txt' })
  )
  let panels = settings.sidePanels.read()
  for (let index = 0; index < 32; index++) panels = showFileTab(panels, 's', { path: `file-${index}` })
  settings.sidePanels.save(panels)
  open({ path: '/work/local.txt' })
  await tick()
  const panel = settings.sidePanels.read().s
  assert.equal(panel.tabs.length, 32)
  assert.equal(panel.fileLimitReached, true)
  assert.equal(panel.activeTabId, 'file:file-31')
  close()
})

test('invalidateSession keeps chatImageScope stable when no images need retry and bumps it after failure, eviction or unavailability', async () => {
  let mode = 'image'
  const large = 'A'.repeat(9 * 1024 * 1024)
  const { source, close } = harness(dir, async (request) => {
    if (mode === 'unavailable') return result(request, { kind: 'workspaceUnavailable' })
    if (mode === 'missing') return result(request, { kind: 'missing' })
    return result(request, {
      kind: 'image',
      mimeType: 'image/png',
      dataBase64: mode === 'large' ? large : 'YQ==',
      width: 10,
      height: 5
    })
  })
  let notifications = 0
  const unsub = source.subscribe(() => notifications++)

  const initialScope = source.chatImageScope('s')
  source.invalidateSession('s')
  assert.equal(source.chatImageScope('s'), initialScope, 'no image scope churn when no images exist')
  assert.equal(notifications, 0, 'no publish when nothing visible and no images need retry')

  source.loadChatImage('s', 'ok.png')
  await tick()
  notifications = 0
  source.invalidateSession('s')
  assert.equal(source.chatImageScope('s'), initialScope, 'loaded images keep their scope on invalidation')
  assert.equal(notifications, 0)

  // Budget eviction schedules a scope bump on the next invalidation, once.
  mode = 'large'
  for (const name of ['big-1.png', 'big-2.png']) source.loadChatImage('s', name)
  await tick()
  assert.equal(source.chatImage('s', 'big-1.png'), undefined)
  notifications = 0
  source.invalidateSession('s')
  const afterEviction = source.chatImageScope('s')
  assert.notEqual(afterEviction, initialScope, 'evicted images trigger one scope bump on invalidation')
  assert.equal(notifications, 1)

  notifications = 0
  source.invalidateSession('s')
  assert.equal(source.chatImageScope('s'), afterEviction, 'a follow-up invalidation does not repeat the bump')
  assert.equal(notifications, 0)

  // Workspace unavailability clears cached images and bumps the scope on the next invalidation.
  mode = 'unavailable'
  source.loadChatImage('s', 'check.png')
  await tick()
  notifications = 0
  source.invalidateSession('s')
  const afterUnavailable = source.chatImageScope('s')
  assert.notEqual(afterUnavailable, afterEviction, 'workspaceUnavailable triggers a scope bump on invalidation')
  assert.equal(notifications, 1)

  // Missing images bump the scope on invalidation until readable.
  mode = 'missing'
  source.loadChatImage('s', 'later.png')
  await tick()
  source.invalidateSession('s')
  assert.notEqual(source.chatImageScope('s'), afterUnavailable, 'missing images trigger a scope bump on invalidation')

  unsub()
  close()
})

test('cross-session chat image count and budget evictions mark only the evicted owner for retry', async () => {
  let payload = 'YQ=='
  const countHarness = harness(dir, async (request) =>
    result(request, {
      kind: 'image',
      mimeType: 'image/png',
      dataBase64: payload,
      width: 10,
      height: 5
    })
  )
  countHarness.source.snapshot({
    epoch: 'epoch',
    sessions: [
      { id: 's', workspace: '/work-a' },
      { id: 'other', workspace: '/work-b' }
    ]
  })
  const scopeA0 = countHarness.source.chatImageScope('s')
  const scopeB0 = countHarness.source.chatImageScope('other')

  // Count-limit eviction: fill 64 entries across session s (1) and session other (63), then evict s's oldest.
  countHarness.source.loadChatImage('s', 'oldest.png')
  await tick()
  for (let index = 0; index < 64; index++) {
    countHarness.source.loadChatImage('other', `img-${index}.png`)
    await tick()
  }
  assert.equal(
    countHarness.source.chatImage('s', 'oldest.png'),
    undefined,
    'count limit evicted oldest image in session s'
  )
  countHarness.source.invalidateSession('other')
  assert.equal(countHarness.source.chatImageScope('other'), scopeB0, 'session other had no evicted image')
  countHarness.source.invalidateSession('s')
  assert.notEqual(
    countHarness.source.chatImageScope('s'),
    scopeA0,
    'evicted session s gets a scope bump on invalidation'
  )
  countHarness.close()

  // Cross-session budget eviction: session other loads a large image that evicts session s's cached large image.
  payload = 'A'.repeat(9 * 1024 * 1024)
  const budgetHarness = harness(dir, async (request) =>
    result(request, {
      kind: 'image',
      mimeType: 'image/png',
      dataBase64: payload,
      width: 10,
      height: 5
    })
  )
  budgetHarness.source.snapshot({
    epoch: 'epoch',
    sessions: [
      { id: 's', workspace: '/work-a' },
      { id: 'other', workspace: '/work-b' }
    ]
  })
  const budgetScopeA0 = budgetHarness.source.chatImageScope('s')
  const budgetScopeB0 = budgetHarness.source.chatImageScope('other')
  budgetHarness.source.loadChatImage('s', 'large-a.png')
  await tick()
  budgetHarness.source.loadChatImage('other', 'large-b.png')
  await tick()
  assert.equal(budgetHarness.source.chatImage('s', 'large-a.png'), undefined, 'budget limit evicted session s image')
  budgetHarness.source.invalidateSession('other')
  assert.equal(budgetHarness.source.chatImageScope('other'), budgetScopeB0, 'non-evicted session other keeps its scope')
  budgetHarness.source.invalidateSession('s')
  assert.notEqual(
    budgetHarness.source.chatImageScope('s'),
    budgetScopeA0,
    'budget-evicted session s gets a scope bump on invalidation'
  )
  budgetHarness.close()
})

test('two panes share inactive preview capacity without evicting a visible file or its reading position', async () => {
  const { ScriptedEngine, openRealController, sessionSummary } = await import('./scripted-engine-connection.ts')
  const engine = new ScriptedEngine({ sessions: [sessionSummary('left'), sessionSummary('right')] })
  const reads = []
  engine.handlers.set('read_workspace_file', (args) => {
    const request = /** @type {import('../../apps/desktop/src/generated/contracts').ReadWorkspaceFileRequest} */ (
      args.request
    )
    reads.push([request.sessionId, request.path])
    return result(request, piece(request.sessionId.padEnd(1024 * 1024, 'x')))
  })
  const window = await openRealController(engine)
  try {
    const pane = window.source.createPane()
    const connection = pane.connect({ snapshot() {}, event() {}, resync() {}, error: assert.fail })
    const a = window.source.workspaceFiles
    const b = pane.workspaceFiles
    const open = async (files, sessionId, path) => {
      window.source.sidePanels.save(showFileTab(window.source.sidePanels.read(), sessionId, { path }))
      files.setVisible({ sessionId, kind: 'file', path })
      await tick()
      assert.ok(files.file(sessionId, path)?.result.content.text.startsWith(sessionId))
    }
    const anchor = { line: 2, offset: 0, left: 0 }
    await open(a, 'left', 'old.md')
    a.rememberFilePosition('left', 'old.md', anchor)
    await open(a, 'left', 'visible.md')
    for (let i = 0; i < 6; i++) await open(b, 'right', i + '.md')
    assert.ok(a.file('left', 'visible.md').result)
    assert.ok(b.file('right', '5.md').result)
    assert.equal(a.file('left', 'old.md').result?.content.kind, undefined)
    assert.deepEqual(a.file('left', 'old.md').anchor, anchor)
    assert.equal(reads.length, 8)
    await open(b, 'right', '4.md')
    assert.equal(reads.length, 8, 'reactivating a retained preview should not cause a read')
    connection.close()
    assert.equal(b.file('right', '4.md'), undefined)
    await open(a, 'left', 'old.md')
    assert.equal(reads.length, 9)
    assert.deepEqual(a.file('left', 'old.md').anchor, anchor)
  } finally {
    window.close()
  }
})

test('a fast tab switch lets the visible preview pass obsolete queued reads and reloads them on demand', async () => {
  const started = []
  const releases = []
  const { source, open, close } = harness(dir, (request) => {
    started.push(request.path)
    return new Promise((resolve) => releases.push(() => resolve(result(request, piece(request.path)))))
  })
  for (let i = 0; i < 8; i++) open({ path: i + '.txt' })
  assert.equal(started.length, 4)
  releases.shift()()
  await tick()
  assert.deepEqual(started, ['0.txt', '1.txt', '2.txt', '3.txt', '7.txt'])
  for (const release of releases.splice(0)) release()
  await tick()
  assert.equal(completeText(source, '7.txt'), '7.txt')
  assert.equal(source.file('s', '5.txt').pending, false)
  open({ path: '5.txt' })
  assert.equal(started.at(-1), '5.txt')
  releases.shift()()
  await tick()
  assert.equal(completeText(source, '5.txt'), '5.txt')
  close()
})

for (const binary of [true, false]) {
  test('shared preview budget, eviction and close with ' + (binary ? 'binary images' : 'data URLs'), async (t) => {
    // Node 24 lacks the WebView decoder. Exercise both representations on
    // every runner so the fallback cannot accidentally retain oversized data.
    const decoder = Object.getOwnPropertyDescriptor(Uint8Array, 'fromBase64')
    t.after(() => {
      if (decoder) Object.defineProperty(Uint8Array, 'fromBase64', decoder)
      else Reflect.deleteProperty(Uint8Array, 'fromBase64')
    })
    if (!binary) Reflect.deleteProperty(Uint8Array, 'fromBase64')
    else if (!decoder)
      Object.defineProperty(Uint8Array, 'fromBase64', {
        configurable: true,
        value: (value) => Buffer.from(value, 'base64')
      })
    const { ScriptedEngine, openRealController, sessionSummary } = await import('./scripted-engine-connection.ts')
    const engine = new ScriptedEngine({ sessions: [sessionSummary('left'), sessionSummary('right')] })
    const reads = []
    let finishRead
    engine.handlers.set('read_workspace_file', (args) => {
      const request = /** @type {import('../../apps/desktop/src/generated/contracts').ReadWorkspaceFileRequest} */ (
        args.request
      )
      reads.push(request.path)
      const response = result(
        request,
        request.path.endsWith('.png')
          ? {
              kind: 'image',
              mimeType: 'image/png',
              width: 1200,
              height: 800,
              dataBase64: 'A'.repeat((request.path === 'recent.png' ? 8 : 6) * 1024 * 1024)
            }
          : piece('still cached')
      )
      if (request.path === 'late.png')
        return new Promise((resolve) => {
          finishRead = () => resolve(response)
        })
      return response
    })
    const window = await openRealController(engine)
    try {
      const pane = window.source.createPane()
      const connection = pane.connect({ snapshot() {}, event() {}, resync() {}, error: assert.fail })
      const left = window.source.workspaceFiles
      const right = pane.workspaceFiles
      const open = async (files, sessionId, path) => {
        window.source.sidePanels.save(showFileTab(window.source.sidePanels.read(), sessionId, { path }))
        files.setVisible({ sessionId, kind: 'file', path })
        await tick()
      }
      await open(left, 'left', 'notes.md')
      left.setVisible()
      await open(right, 'right', 'large.png')
      const image = right.file('right', 'large.png').result.content
      assert.equal(image.kind, 'image')
      assert.equal('blob' in image, binary)
      if ('blob' in image) assert.equal(image.blob.size, 4.5 * 1024 * 1024)
      else assert.equal(image.dataBase64.length, 6 * 1024 * 1024)
      right.setVisible()
      // A 4.5 MiB PNG fits alongside the note, even though its base64 string cost 12 MiB.
      await open(right, 'right', 'large.png')
      const expected = ['notes.md', 'large.png']
      if (!binary) expected.push('large.png')
      assert.deepEqual(reads, expected)
      await open(right, 'right', 'recent.png')
      right.setVisible()
      // Two PNGs total 10.5 MiB. The newer 6 MiB body and the small note still fit.
      await open(left, 'left', 'notes.md')
      await open(right, 'right', 'recent.png')
      expected.push('recent.png')
      if (!binary) expected.push('recent.png')
      assert.deepEqual(reads, expected)
      await open(right, 'right', 'large.png')
      assert.deepEqual(reads, [...expected, 'large.png'])
      await open(right, 'right', 'late.png')
      connection.close()
      finishRead()
      await tick()
      assert.equal(right.file('right', 'late.png'), undefined)
      const content = left.file('left', 'notes.md').result.content
      assert.ok(content.kind === 'textComplete' && content.text === 'still cached')
    } finally {
      window.close()
    }
  })
}

test('reopening an image revalidates its bytes and rejects an unmatched response', async () => {
  const requests = []
  const { source, open, close } = harness(dir, async (request) => {
    requests.push(request.knownImageSha256)
    const sourceSha256 = requests.length < 3 ? 'first' : 'second'
    return result(
      request,
      requests.length === 1 || requests.length === 3
        ? { kind: 'image', mimeType: 'image/png', dataBase64: 'YQ==', width: requests.length, height: 1, sourceSha256 }
        : { kind: 'imageUnchanged', sourceSha256: requests.length === 4 ? 'wrong' : sourceSha256 }
    )
  })
  try {
    const path = 'preview.png'
    open({ path })
    await tick()
    const read = () => source.file('s', path)
    const first = read().result.content
    source.setVisible()
    source.invalidateSession('s')
    open({ path })
    await tick()
    assert.equal(read().result.content, first)
    source.invalidateSession('s')
    await tick()
    const changed = read().result.content
    assert.equal(changed.kind, 'image')
    assert.equal(changed.width, 3)
    source.invalidateSession('s')
    await tick()
    assert.equal(read().result, undefined)
    assert.equal(read().failed, true)
    assert.deepEqual(requests, [undefined, 'first', 'first', 'second'])
  } finally {
    close()
  }
})

test('a preview being revalidated keeps its verified body when inactive previews are trimmed', async () => {
  const reads = []
  let finishRevalidation
  const { source, open, close } = harness(dir, (request) => {
    reads.push(request.path)
    if (request.path === 'big.png') {
      if (reads.filter((path) => path === 'big.png').length === 1)
        return result(request, {
          kind: 'image',
          mimeType: 'image/png',
          sourceSha256: 'digest',
          // 6 MiB in either the binary or UTF-16 fallback cache.
          dataBase64: 'A'.repeat(
            ('fromBase64' in Uint8Array && typeof Uint8Array.fromBase64 === 'function' ? 8 : 3) * 1024 * 1024
          ),
          width: 1,
          height: 1
        })
      return new Promise((resolve) => {
        finishRevalidation = () => resolve(result(request, { kind: 'imageUnchanged', sourceSha256: 'digest' }))
      })
    }
    if (request.path === 'notes.md') return result(request, piece('n'.repeat(3 * 1024 * 1024)))
    return result(request, piece('small'))
  })
  try {
    open({ path: 'big.png' })
    await tick()
    assert.equal(source.file('s', 'big.png').result.content.kind, 'image')
    source.invalidateSession('s')
    await tick()
    assert.equal(reads.filter((path) => path === 'big.png').length, 2, 'the image revalidation is in flight')
    open({ path: 'notes.md' })
    await tick()
    open({ path: 'small.md' })
    await tick()
    assert.ok(source.file('s', 'big.png').result, 'the pending revalidation keeps its previous verified body')
    assert.equal(source.file('s', 'notes.md').result, undefined, 'both bodies still share one 10 MiB budget')
    open({ path: 'big.png' })
    await tick()
    finishRevalidation()
    await tick()
    const kept = source.file('s', 'big.png')
    assert.equal(kept.failed, false)
    assert.equal(kept.stale, false)
    assert.equal(kept.result.content.kind, 'image')
    assert.equal(reads.filter((path) => path === 'big.png').length, 2, 'the kept preview needs no second read')
  } finally {
    close()
  }
})
