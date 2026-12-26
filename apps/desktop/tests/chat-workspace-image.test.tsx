import assert from 'node:assert/strict'
import test, { type TestContext } from 'node:test'
import { JSDOM } from 'jsdom'
import React, { act, useMemo, useSyncExternalStore } from 'react'
import { ChatImageContext, ChatWorkspaceImage } from '../src/components/session-timeline/chat-workspace-image'
import { ChatMarkdown } from '../src/components/session-timeline/chat-markdown'
import { RealWorkspaceFiles } from '../src/real-source/workspace-files-source'

function chatDom(t: TestContext) {
  const dom = new JSDOM('<!doctype html><div id="chat"></div>')
  const globals = { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true }
  for (const [key, value] of Object.entries(globals)) {
    const previous = Object.getOwnPropertyDescriptor(globalThis, key)
    Object.defineProperty(globalThis, key, { configurable: true, writable: true, value })
    t.after(() => {
      if (previous) Object.defineProperty(globalThis, key, previous)
      else Reflect.deleteProperty(globalThis, key)
    })
  }
  return dom
}

test('a mounted workspace image retries once per invalidation while its file is missing', async (t) => {
  const dom = chatDom(t)
  const { createRoot } = await import('react-dom/client')
  let readable = false
  let reads = 0
  const source = new RealWorkspaceFiles(
    async () => assert.fail('chat images do not list directories'),
    async ({ sessionId, path }) => {
      reads++
      return {
        sessionId,
        path,
        workspaceBinding: 'binding',
        revision: 'r',
        sizeBytes: 1,
        content: readable
          ? {
              kind: 'image',
              mimeType: 'image/png',
              sourceSha256: 'digest',
              dataBase64: 'YQ==',
              width: 1,
              height: 1,
              animated: false
            }
          : { kind: 'missing' }
      }
    },
    { read: () => ({}), save: () => {}, subscribe: () => () => {} },
    { read: () => 'source', save: () => {} }
  )
  source.snapshot({ epoch: 'epoch', sessions: [{ id: 's', workspace: '/work' }] })

  function Chat() {
    const scope = useSyncExternalStore(source.subscribe, () => source.chatImageScope('s'))
    const images = useMemo(
      () =>
        scope && {
          subscribe: source.subscribe,
          read: (path: string) => source.chatImage('s', path),
          load: (path: string) => source.loadChatImage('s', path)
        },
      [scope]
    )
    return (
      <ChatImageContext.Provider value={images}>
        <ChatWorkspaceImage src="./chart.png" alt="Result chart" />
      </ChatImageContext.Provider>
    )
  }

  const container = dom.window.document.getElementById('chat')!
  const root = createRoot(container)
  try {
    await act(async () => root.render(<Chat />))
    assert.equal(container.textContent, 'Result chart')
    await act(async () => source.loadChatImage('s', './chart.png'))
    assert.equal(reads, 1, 'a missing image waits for invalidation before trying again')

    await act(async () => source.invalidateSession('s'))
    assert.equal(container.textContent, 'Result chart')
    assert.equal(reads, 2)

    readable = true
    await act(async () => source.invalidateSession('s'))
    assert.ok(container.querySelector('button[aria-label="Open image: Result chart"] img'))
    assert.equal(reads, 3)

    const loadedScope = source.chatImageScope('s')
    await act(async () => source.invalidateSession('s'))
    assert.equal(source.chatImageScope('s'), loadedScope)
    assert.equal(reads, 3)
  } finally {
    await act(async () => root.unmount())
    source.close()
    dom.window.close()
  }
})

test('a reply image can name its file by a Windows drive path', async (t) => {
  const dom = chatDom(t)
  const { createRoot } = await import('react-dom/client')
  const paths: string[] = []
  const images = {
    subscribe: () => () => {},
    read: () => undefined,
    load: (path: string) => void paths.push(path)
  }
  const text = [
    '![Slash](C:/work/a%20b.png)',
    '![Backslash](C:\\work\\c.png)',
    '![Drive relative](C:d.png)',
    '![Remote](https://example.invalid/e.png)',
    '![File](file:///C:/work/f.png)'
  ].join('\n\n')
  const root = createRoot(dom.window.document.getElementById('chat')!)
  await act(async () =>
    root.render(
      <ChatImageContext.Provider value={images}>
        <ChatMarkdown text={text} workspaceImages />
      </ChatImageContext.Provider>
    )
  )
  await act(async () => root.unmount())
  dom.window.close()
  assert.deepEqual(paths, ['C:/work/a b.png', 'C:\\work\\c.png'])
})
