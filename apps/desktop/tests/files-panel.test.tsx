import assert from 'node:assert/strict'
import { resolveObjectURL } from 'node:buffer'
import test from 'node:test'
import React from 'react'
import { JSDOM } from 'jsdom'
import { createRoot } from 'react-dom/client'

import { preloadFile } from '@pierre/diffs/ssr'
import { renderToStaticMarkup } from 'react-dom/server'
import { TooltipProvider } from '../src/components/ui/tooltip'
import { codeFile, codeTheme } from '../src/components/files-panel/file-code-view'
import { FileTree } from '../src/components/files-panel/file-tree'
import { FileMarkdownPreview } from '../src/components/files-panel/file-markdown-preview'
import { FileViewer } from '../src/components/files-panel/file-viewer'
import type { FileCodePosition } from '../src/components/files-panel/files-view'
import type { DirectoryRead } from '../src/app-source/workspace-files-source'
import { workspaceFileView } from '../src/screens/file-viewer-mapping'
import { workspaceTreeReader, workspaceTreeView } from '../src/screens/workspace-files-mapping'
import { RealWorkspaceFiles } from '../src/real-source/workspace-files-source'
import type { FileRead } from '../src/app-source/workspace-files-source'
import type { WorkspaceFileContent } from '../src/generated/contracts'

const path = '/elsewhere/a.png'
const preview = (content: WorkspaceFileContent, deleted = false): FileRead => ({
  result: { path, sizeBytes: 42 * 1024, sessionId: 's', workspaceBinding: 'b', revision: 'r', content },
  deleted,
  pending: false,
  wrap: false,
  mode: 'source'
})
const markup = (content: WorkspaceFileContent, deleted?: boolean) =>
  renderToStaticMarkup(
    <TooltipProvider>
      <FileViewer
        view={workspaceFileView({ path }, preview(content, deleted), 'cursor')}
        onRetry={() => {}}
        onOpenInEditor={() => {}}
      />
    </TooltipProvider>
  )

test('the file viewer labels boundaries and distinguishes missing from a confirmed deletion', () => {
  const cases: [WorkspaceFileContent, RegExp, boolean][] = [
    [{ kind: 'binary' }, /Binary file, 42 KB/, false],
    [{ kind: 'missing' }, /could not be found/, true],
    [{ kind: 'outsideWorkspace' }, /Outside this session/, false],
    [{ kind: 'unsupportedEncoding' }, /supported UTF-8/, false],
    [{ kind: 'unsupportedImage', reason: 'svg' }, /This SVG uses unsupported features/, false],
    [{ kind: 'unsupportedImage', reason: 'encodedLimit' }, /too large/, false],
    [{ kind: 'unsupportedImage', reason: 'pixelLimit' }, /too many pixels/, false],
    [{ kind: 'unsupportedImage', reason: 'decodeFailed' }, /corrupt or uses an unsupported format/, false],
    [{ kind: 'symlink' }, /Symbolic links/, false],
    [{ kind: 'isDirectory' }, /path is a folder/, false],
    [{ kind: 'restrictedPath' }, /path is restricted/, false],
    [{ kind: 'invalidPosition' }, /position is invalid/, false],
    [{ kind: 'workspaceUnavailable' }, /workspace is unavailable/, true],
    [{ kind: 'timedOut' }, /timed out/, true],
    [{ kind: 'ioError' }, /Could not read this file/, true],
    [{ kind: 'staleCursor' }, /file changed while/, true]
  ]
  for (const [content, message, retry] of cases) {
    const html = markup(content)
    assert.match(html, message)
    assert.equal(html.includes('>Retry</button>'), retry)
    assert.equal(html.includes('aria-label="Open in Cursor"'), content.kind !== 'missing')
  }
  assert.match(markup({ kind: 'missing' }, true), /Deleted from the workspace/)
  const absent = renderToStaticMarkup(
    <TooltipProvider>
      <FileViewer
        view={workspaceFileView({ path }, { ...preview({ kind: 'missing' }), absent: true }, 'cursor')}
        onRetry={() => {}}
        onOpenInEditor={() => {}}
      />
    </TooltipProvider>
  )
  assert.match(absent, /no longer in the workspace/)
  assert.doesNotMatch(absent, /Deleted/)
  assert.ok(absent.includes('>Retry</button>'))
  const outside = markup({ kind: 'outsideWorkspace' })
  assert.match(outside, /title="\/elsewhere\/a.png"/)
  assert.doesNotMatch(outside, /42 KB/)
})

test('the file viewer sets a Windows path apart into its folder part and file name', () => {
  const windowsPath = 'C:\\elsewhere\\shots\\a.png'
  const read = { ...preview({ kind: 'outsideWorkspace' }), result: undefined }
  const dom = new JSDOM(
    renderToStaticMarkup(
      <TooltipProvider>
        <FileViewer view={workspaceFileView({ path: windowsPath }, read, 'cursor')} onRetry={() => {}} />
      </TooltipProvider>
    )
  )
  try {
    const header = dom.window.document.querySelector(`[data-slot="file-viewer"] p[title]`)!
    assert.equal(header.getAttribute('title'), windowsPath)
    assert.deepEqual(
      [...header.children].map((part) => part.textContent),
      ['C:\\elsewhere\\shots', '\\a.png']
    )
  } finally {
    dom.window.close()
  }
})

test('a verified image uses its local data and carries the still-frame notice', () => {
  const html = markup({
    kind: 'image',
    mimeType: 'image/png',
    sourceSha256: 'digest',
    dataBase64: 'aGVsbG8=',
    width: 1280,
    height: 720,
    animated: true
  })
  assert.match(html, /src="data:image\/png;base64,aGVsbG8="/)
  assert.match(html, /PNG · 1280 × 720 · 42 KB · Still frame/)
})

test('complete text clamps the highlight without changing the document', () => {
  const view = workspaceFileView(
    { path: 'code.ts', line: 20, endLine: 30 },
    preview({
      kind: 'textComplete',
      text: 'first\nsecond',
      startByte: 0,
      endByte: 12,
      startLine: 1,
      endLine: 2,
      totalLines: 2,
      eof: true,
      clampedLine: null,
      nextCursor: null
    })
  )
  assert.equal(view.state.kind, 'complete')
  assert.equal(view.state.text, 'first\nsecond')
  assert.deepEqual(view.state.highlight, { from: 2, to: 2 })
  assert.match(view.notices?.join(' ') ?? '', /past the end/)
})

const page = (
  entries: { name: string; kind: 'file' | 'directory' | 'symlink' }[],
  nextCursor: string | null = null
) => ({
  sessionId: 's',
  path: '',
  workspaceBinding: 'b',
  revision: 'r',
  nextCursor,
  totalKnown: entries.length,
  outcome: 'ready' as const,
  entries: entries.map((entry) => ({ ...entry, path: entry.name, ignored: 'ignored' as const }))
})
const treeOf = (root: DirectoryRead) =>
  workspaceTreeView({ scrollTop: 0, expanded: new Set(), folders: new Map([['', root]]) })
const treeMarkup = (state: ReturnType<typeof treeOf>) =>
  renderToStaticMarkup(<FileTree state={state} onRetry={() => {}} onRetryFolder={() => {}} />)

test('the highlighted view numbers lines as the engine counts them, in the token syntax theme', async () => {
  // The engine's totals: LF, CRLF and a lone CR each end a line; a final break starts an empty line.
  const cases: [string, number][] = [
    ['', 1],
    ['one', 1],
    ['one\n', 2],
    ['one\ntwo', 2],
    ['one\ntwo\n', 3],
    ['one\r\ntwo\r\n', 3],
    ['one\rtwo', 2],
    ['\r', 2]
  ]
  for (const [text, total] of cases) {
    const { prerenderedHTML } = await preloadFile({
      file: codeFile('code.ts', text),
      options: { theme: codeTheme, disableFileHeader: true, preferredHighlighter: 'shiki-js' }
    })
    assert.equal(prerenderedHTML.match(/data-line="/g)?.length, total, JSON.stringify(text))
  }
  const { prerenderedHTML } = await preloadFile({
    file: codeFile('code.ts', '// note\nconst value = 1\n'),
    options: { theme: codeTheme, disableFileHeader: true, preferredHighlighter: 'shiki-js' }
  })
  // Every color is a token, so the theme follows light and dark; operators stay plain code.
  assert.match(prerenderedHTML, /<span style="color:var\(--chat-foreground-faint\)">\/\/ note<\/span>/)
  assert.match(prerenderedHTML, /<span style="color:var\(--syntax-keyword\)">const<\/span>/)
  assert.match(prerenderedHTML, /<span style="color:var\(--chat-code-foreground\)"> = <\/span>/)
  assert.match(prerenderedHTML, /<span style="color:var\(--syntax-number\)">1<\/span>/)
})

test('a failed refresh keeps the previous rows under its message and Retry', () => {
  const state = treeOf({ pending: false, error: 'timedOut', page: page([{ name: 'retained', kind: 'file' }]) })
  assert.equal(state.kind, 'ready')
  assert.match(state.rows[0]?.name ?? '', /Showing its previous contents/)
  assert.deepEqual([state.rows[0]?.action?.kind, state.rows[0]?.retry], ['error', true])
  assert.equal(state.rows[1]?.ignored, true)
  assert.deepEqual(
    state.rows.map((row) => [row.position, row.siblings]),
    [
      [1, 2],
      [2, 2]
    ]
  )
  const html = treeMarkup(state)
  // Retry is its own button beside the message, never text inside a row.
  assert.match(html, /role="treeitem"[^>]*data-action="error"[^>]*>(?:(?!<\/div>).)*Showing its previous contents/)
  assert.match(html, /<button[^>]*>Retry<\/button>/)
  assert.doesNotMatch(html, /previous contents\. Retry/)
})

test('refreshing open folders builds the rows again only for the folder that changed', async () => {
  const folders = Array.from({ length: 6 }, (_, index) => `folder${index}`)
  const listing = new Map<string, string[]>(folders.map((folder) => [folder, [`${folder}/a.ts`]]))
  let reads = 0
  const source = new RealWorkspaceFiles(
    async ({ sessionId, path }) => {
      reads++
      const names = path ? listing.get(path)! : folders
      return {
        ...page([]),
        sessionId,
        path,
        // A new token and new objects on every read, as the engine's replies have.
        revision: `r${reads}`,
        entries: names.map((name) => ({
          name,
          path: name,
          kind: path ? ('file' as const) : ('directory' as const),
          ignored: 'notIgnored' as const
        }))
      }
    },
    async () => assert.fail('no file is read'),
    { read: () => ({}), save() {}, subscribe: () => () => {} },
    { read: () => 'source', save() {} }
  )
  const settle = async () => {
    for (let i = 0; i < 10; i++) await new Promise(setImmediate)
  }
  source.snapshot({ epoch: 'e', sessions: [{ id: 's', workspace: '/work' }] })
  source.setVisible({ kind: 'files', sessionId: 's' })
  await settle()
  for (const folder of folders) source.toggleFolder('s', folder)
  await settle()

  const read = workspaceTreeReader()
  const views = new Set([read(source.tree('s'))])
  let announced = 0
  source.subscribe(() => {
    announced++
    const view = read(source.tree('s'))
    assert.deepEqual(view, workspaceTreeView(source.tree('s')), 'the kept rows are the current rows')
    views.add(view)
  })
  const before = reads
  source.invalidateSession('s')
  await settle()
  assert.equal(reads - before, 7, 'the root and every open folder are read again')
  assert.ok(announced >= 7)
  assert.equal(views.size, 1, 'a refresh that finds no change keeps the same rows')

  listing.set('folder3', ['folder3/a.ts', 'folder3/b.ts'])
  source.invalidateSession('s')
  await settle()
  assert.equal(views.size, 2, 'one changed folder builds the rows once')

  source.selectPath('s', 'folder3/b.ts')
  source.toggleFolder('s', 'folder0')
  assert.equal(views.size, 4, 'a selection and a fold each show at once')
  source.close()
})

test('the end of a folder offers Load more, shows more loading, and retries a failed page', () => {
  const entries = [{ name: 'a.ts', kind: 'file' as const }]
  const more = treeOf({ pending: false, page: page(entries, 'next') })
  assert.ok(more.kind === 'ready')
  assert.deepEqual([more.rows[1]?.name, more.rows[1]?.action?.kind], ['Load more', 'more'])
  assert.match(treeMarkup(more), /data-action="more"/)

  const loading = treeOf({ pending: true, page: page(entries, 'next') })
  assert.ok(loading.kind === 'ready')
  assert.equal(loading.rows[1]?.action?.kind, 'loading')
  assert.match(
    treeMarkup(loading),
    /aria-busy="true"[^>]*>(?:(?!<\/div>).)*data-slot="pending-icon"(?:(?!<\/div>).)*Loading files…/
  )

  const failed = treeOf({ pending: false, error: 'ioError', retryMore: true, page: page(entries, 'next') })
  assert.ok(failed.kind === 'ready')
  assert.deepEqual([failed.rows[1]?.name, failed.rows[1]?.retry], ['Could not load more files.', true])
  assert.match(treeMarkup(failed), /<button[^>]*>Retry<\/button>/)
})

test('a folder limit offers no Retry, and an unavailable entry says so on its row', () => {
  const root = treeOf({ pending: false, error: 'folderLimit' })
  assert.deepEqual(root, { kind: 'error', message: 'This folder has too many entries to list.', retry: false })
  assert.doesNotMatch(treeMarkup(root), />Retry</)

  const limited = workspaceTreeView({
    scrollTop: 0,
    expanded: new Set(['big']),
    folders: new Map<string, DirectoryRead>([
      [
        '',
        {
          pending: false,
          page: page([
            { name: 'big', kind: 'directory' },
            { name: 'link', kind: 'symlink' }
          ])
        }
      ],
      ['big', { pending: false, error: 'folderLimit' }]
    ])
  })
  assert.ok(limited.kind === 'ready')
  assert.deepEqual([limited.rows[0]?.children, limited.rows[0]?.retry], ['error', false])
  const html = treeMarkup(limited)
  assert.match(html, /too many entries to list/)
  assert.doesNotMatch(html, />Retry</)
  assert.match(html, /title="Unavailable symlink"[^>]*><span aria-hidden="true">Unavailable<\/span>/)
})

test('a folder error describes a row whose path contains spaces', () => {
  const folder = 'field notes'
  const state = workspaceTreeView({
    scrollTop: 0,
    expanded: new Set([folder]),
    folders: new Map<string, DirectoryRead>([
      ['', { pending: false, page: page([{ name: folder, kind: 'directory' }]) }],
      [folder, { pending: false, error: 'folderLimit' }]
    ])
  })
  const { window } = new JSDOM(treeMarkup(state))
  try {
    const id = window.document.querySelector('[role="treeitem"]')?.getAttribute('aria-describedby')
    assert.ok(id && !/\s/.test(id))
    assert.match(window.document.getElementById(id)?.textContent ?? '', /too many entries to list/)
  } finally {
    window.close()
  }
})

function mountFilesPanel() {
  const { window } = new JSDOM('<!doctype html><div id="root"></div><input aria-label="Composer">')
  const globals = { window, document: window.document, IS_REACT_ACT_ENVIRONMENT: true }
  const previous = Object.keys(globals).map(
    (name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const
  )
  for (const [name, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const container = document.querySelector('#root')!
  const root = createRoot(container)
  const close = async () => {
    await React.act(async () => root.unmount())
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
  return { window, root, container, close }
}

test('a positioned reveal remembers the revealed line so returning to the tab restores it', async () => {
  const { window, root, container, close } = mountFilesPanel()
  const lines = Array.from({ length: 40 }, (_, index) => ({ number: index + 1, text: `line ${index + 1}` }))
  const rows = window.HTMLElement.prototype
  const offsetTop = Object.getOwnPropertyDescriptor(rows, 'offsetTop')
  const clientHeight = Object.getOwnPropertyDescriptor(rows, 'clientHeight')
  Object.defineProperty(rows, 'offsetTop', {
    configurable: true,
    get() {
      const line = (this as unknown as HTMLElement).getAttribute('data-file-line')
      return line ? (Number(line) - 1) * 20 : 0
    }
  })
  Object.defineProperty(rows, 'clientHeight', {
    configurable: true,
    get() {
      return (this as unknown as HTMLElement).classList.contains('overflow-auto') ? 200 : 0
    }
  })
  const calls: [Parameters<FileCodePosition['remember']>[0], number | undefined][] = []
  const remember = (anchor: Parameters<FileCodePosition['remember']>[0], reveal?: number) => {
    calls.push([anchor, reveal])
  }
  const show = (position: Omit<FileCodePosition, 'remember'>, highlight: number) =>
    React.act(async () =>
      root.render(
        <TooltipProvider>
          <FileViewer
            view={{
              path: 'large.txt',
              wrap: false,
              editor: 'Cursor',
              state: {
                kind: 'text',
                lines,
                plain: { from: 1, to: 40 },
                highlight: { from: highlight, to: highlight }
              }
            }}
            position={{ ...position, remember }}
          />
        </TooltipProvider>
      )
    )
  const scroller = () => container.querySelector<HTMLElement>('div.overflow-auto')!
  try {
    await show({ reveal: 1 }, 20)
    assert.deepEqual(calls, [[{ line: 20, offset: -100, left: 0 }, 1]])
    assert.equal(scroller().scrollTop, 280)
    const first = calls[0]![0]!
    await show({ anchor: first, reveal: 2 }, 30)
    assert.deepEqual(calls[1], [{ line: 30, offset: -100, left: 0 }, 2], 'a new link replaces the old anchor')
    assert.equal(scroller().scrollTop, 480)
    const second = calls[1]![0]!
    await show({ anchor: second }, 30)
    assert.equal(scroller().scrollTop, 480, 'handling the reveal keeps the revealed line in place')
    assert.equal(calls.length, 2)
    await React.act(async () => root.render(<></>))
    await show({ anchor: second }, 30)
    assert.equal(scroller().scrollTop, 480, 'a fresh mount restores the revealed line')
    assert.equal(calls.length, 2)
  } finally {
    if (offsetTop) Object.defineProperty(rows, 'offsetTop', offsetTop)
    else Reflect.deleteProperty(rows, 'offsetTop')
    if (clientHeight) Object.defineProperty(rows, 'clientHeight', clientHeight)
    else Reflect.deleteProperty(rows, 'clientHeight')
    await close()
  }
})

test('a preview URL remains usable until its bytes change or the viewer closes', async () => {
  const { root, container, close } = mountFilesPanel()
  const show = async (blob: Blob) => {
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <FileViewer view={{ path, wrap: false, editor: 'Cursor', state: { kind: 'image', blob, detail: 'PNG' } }} />
        </TooltipProvider>
      )
    )
    return container.querySelector('img')!.src
  }
  let last = ''
  try {
    const first = new Blob(['first'], { type: 'image/png' })
    const url = await show(first)
    assert.equal(await resolveObjectURL(url)?.text(), 'first')
    assert.equal(await show(first), url)
    last = await show(new Blob(['second'], { type: 'image/png' }))
    assert.equal(resolveObjectURL(url), undefined)
    assert.equal(await resolveObjectURL(last)?.text(), 'second')
  } finally {
    await close()
  }
  assert.equal(resolveObjectURL(last), undefined)
})

test('refresh keeps composer focus after a tree blur with no related target', async () => {
  const { window, root, container, close } = mountFilesPanel()
  const render = (names: string[]) =>
    React.act(async () =>
      root.render(
        <FileTree state={treeOf({ pending: false, page: page(names.map((name) => ({ name, kind: 'file' }))) })} />
      )
    )

  try {
    await render(['removed.ts', 'surviving.ts'])
    const row = container.querySelector('[title="removed.ts"]')
    assert.ok(row instanceof window.HTMLElement)
    const composer = document.querySelector('input')!
    let related: EventTarget | null | undefined
    row.addEventListener(
      'focusout',
      (event) => {
        related = event.relatedTarget
      },
      { once: true }
    )
    await React.act(async () => row.focus())
    assert.equal(document.activeElement, row)
    await React.act(async () => row.blur())
    assert.equal(related, null)
    composer.focus()
    await render(['surviving.ts'])
    assert.equal(document.activeElement, composer)
    assert.equal(container.querySelector('[tabindex="0"]')?.getAttribute('title'), 'surviving.ts')
  } finally {
    await close()
  }
})

test('beyond the scan limit the message offers the editor beside it', () => {
  const html = markup({
    kind: 'textWindow',
    text: '',
    startLine: 1,
    endLine: 1,
    eof: false,
    partialLine: false,
    clampedLine: null,
    beyondScanLimit: true,
    limitReason: 'lineLimit'
  })
  assert.match(html, /beyond the preview scan limit/)
  assert.match(html, /<button[^>]*>Open in (<!-- -->)?Cursor<\/button>/)
})

test('FileMarkdownPreview keeps mounted elements across unrelated parent re-renders and updates on text changes', async () => {
  const { window } = new JSDOM('<!doctype html><div id="root"></div>')
  const globals = {
    window,
    document: window.document,
    HTMLElement: window.HTMLElement,
    Element: window.Element,
    Node: window.Node,
    getComputedStyle: window.getComputedStyle.bind(window),
    IS_REACT_ACT_ENVIRONMENT: true
  }
  const previous = Object.keys(globals).map(
    (name) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const
  )
  for (const [name, value] of Object.entries(globals)) {
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }
  const container = document.querySelector('#root')!
  const root = createRoot(container)
  const markdown = [
    '# Notes',
    '',
    '- [x] Checked task',
    '',
    '[docs](guide.md) and ![alt](chart.png)',
    '',
    '```ts\nconst x = 1\n```'
  ].join('\n')

  try {
    let setTick!: React.Dispatch<React.SetStateAction<number>>
    let setText!: React.Dispatch<React.SetStateAction<string>>
    function Host() {
      const [tick, updateTick] = React.useState(0)
      const [text, updateText] = React.useState(markdown)
      setTick = updateTick
      setText = updateText
      return (
        <div data-tick={tick}>
          <FileMarkdownPreview text={text} />
        </div>
      )
    }

    await React.act(async () => root.render(<Host />))
    const preBefore = container.querySelector('pre')
    const codeBefore = container.querySelector('code')
    const checkboxBefore = container.querySelector('[role="checkbox"]')
    assert.ok(preBefore && codeBefore && checkboxBefore)

    await React.act(async () => setTick((count) => count + 1))
    assert.equal(container.querySelector('[data-tick]')?.getAttribute('data-tick'), '1')
    assert.ok(container.querySelector('pre') === preBefore, 'code block <pre> is preserved across parent re-renders')
    assert.ok(container.querySelector('code') === codeBefore, '<code> element is preserved across parent re-renders')
    assert.ok(
      container.querySelector('[role="checkbox"]') === checkboxBefore,
      'task checkbox is preserved across parent re-renders'
    )

    await React.act(async () => setText('# Updated\n\nNew paragraph'))
    assert.match(container.textContent ?? '', /Updated/)
    assert.match(container.textContent ?? '', /New paragraph/)
  } finally {
    await React.act(async () => root.unmount())
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
