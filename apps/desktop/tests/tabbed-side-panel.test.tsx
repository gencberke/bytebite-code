import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { JSDOM, ResourceLoader } from 'jsdom'
import { showFileTab, type SidePanelTab } from '../src/components/side-panel/side-panels'
import type { Command, ListWorkspaceDirectoryRequest, ReadWorkspaceFileRequest } from '../src/generated/contracts'

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('the Session panel, conversation file links, and workspace images work through the real desktop source', async () => {
  const network: string[] = []
  class NoNetwork extends ResourceLoader {
    fetch(url: string) {
      if (/^https?:/.test(url)) network.push(url)
      return null
    }
  }
  const { window } = new JSDOM('<div id="root"></div>', {
    url: 'http://localhost',
    pretendToBeVisual: true,
    resources: new NoNetwork()
  })
  const { document } = window
  Object.defineProperty(window.navigator, 'platform', { value: 'MacIntel' })
  const scrolled: string[] = []
  window.HTMLElement.prototype.scrollIntoView = function () {
    const id = this.querySelector<HTMLElement>('[data-panel-tab]')?.dataset.panelTab ?? this.dataset.panelTab
    if (id) scrolled.push(id)
    const tree = this.closest('[role=tree]')
    if (tree && this.parentElement?.style.top) tree.scrollTop = Number.parseInt(this.parentElement.style.top, 10)
  }
  window.HTMLElement.prototype.scrollTo = () => {}
  const resizeObservers = new Map<Element, () => void>()
  class ResizeObserverStub {
    constructor(private callback: () => void) {}
    observe(target: Element) {
      resizeObservers.set(target, this.callback)
    }
    unobserve(target: Element) {
      resizeObservers.delete(target)
    }

    disconnect() {}
  }
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {}
  })) as unknown as typeof window.matchMedia
  const globals = Object.entries({
    window,
    document,
    Document: window.Document,
    SVGElement: window.SVGElement,
    CSSStyleSheet: class {
      replaceSync() {}
    },
    IntersectionObserver: ResizeObserverStub,
    navigator: window.navigator,
    HTMLElement: window.HTMLElement,
    HTMLFormElement: window.HTMLFormElement,
    HTMLInputElement: window.HTMLInputElement,
    Element: window.Element,
    Node: window.Node,
    NodeFilter: window.NodeFilter,
    DOMRect: window.DOMRect,
    CustomEvent: window.CustomEvent,
    MutationObserver: window.MutationObserver,
    customElements: window.customElements,
    getComputedStyle: window.getComputedStyle.bind(window),
    requestAnimationFrame: window.requestAnimationFrame.bind(window),
    cancelAnimationFrame: window.cancelAnimationFrame.bind(window),
    ResizeObserver: ResizeObserverStub,
    IS_REACT_ACT_ENVIRONMENT: true
  })
  const saved = globals.map(([name]) => [name, Object.getOwnPropertyDescriptor(globalThis, name)] as const)
  for (const [name, value] of globals) Object.defineProperty(globalThis, name, { configurable: true, value })

  const React = await import('react')
  const { act } = React
  const { createRoot } = await import('react-dom/client')
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')
  const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href
  const { ScriptedEngine, openRealController, settle, historyItem, textValue } = await import(harnessUrl)
  type FileReadCall = { args: { request: ReadWorkspaceFileRequest } }
  const engine = new ScriptedEngine()
  engine.addSession('a', { summary: { workspace: '/workspace', provider: 'Claude' } })
  engine.addSession('b', { summary: { workspace: '/workspace' } })
  const reply = [
    '[Range](details.md#L3-L4) and `details.md:3:5` and [Missing](missing.txt)',
    '[Outside A](/outside/a.txt) and [Outside B](/outside/b.txt)',
    '[Docs](https://example.invalid/guide) and [Invalid range](details.md#L4-L3)',
    '![Workspace chart](assets/chart%20one.png) ![External image](https://example.invalid/image.png)',
    '![Unsupported](chart.svg) ![Missing image](not-found.png) ![Outside image](/outside/image.png)',
    '![Data image](data:image/png;base64,AAAA) ![File image](file:///outside/image.png)'
  ].join('\n\n')
  const turn = engine.latestTurn('b')!
  engine.changeTurn({
    ...turn,
    finalAssistantMessage: historyItem('b', turn.id, 'reply', 1, { text: textValue('reply:text', reply) })
  })
  const claude = engine.latestTurn('a')!
  engine.changeTurn({
    ...claude,
    modelProvider: textValue('claude:provider', 'Claude'),
    finalAssistantMessage: historyItem('a', claude.id, 'claude-reply', 1, {
      text: textValue('claude-reply:text', '[Claude reference](details.md#L3-4)')
    })
  })
  let fileLinkTarget: string | undefined
  let failSave = true
  engine.handlers.set('read_settings', () => ({
    sequence: engine.snapshot.sequence,
    settings: [
      { key: 'editor', value: 'vscode' },
      ...(fileLinkTarget ? [{ key: 'general.fileLinkTarget', value: fileLinkTarget }] : [])
    ]
  }))
  engine.decide = (command: Command) => {
    if (command.kind !== 'saveSetting' || command.setting.key !== 'general.fileLinkTarget') return
    if (failSave) return 'Read-only settings'
    fileLinkTarget = String(command.setting.value)
    engine.emit({ kind: 'settingChanged', setting: command.setting })
  }
  engine.handlers.set('open_editor', () => ({
    positionForwarded: true,
    notice: null
  }))
  let missing = true
  let folderFailed = false
  const entry = (path: string, kind = 'file') => ({ name: path.split('/').at(-1), path, kind, ignored: 'notIgnored' })
  engine.handlers.set('read_workspace_directory', ({ request }: { request: ListWorkspaceDirectoryRequest }) => {
    const { path, cursor, sessionId } = request
    const ready = path !== 'nested' || folderFailed
    if (!ready) folderFailed = true
    const entries =
      path === 'nested'
        ? [entry('nested/note.md')]
        : cursor
          ? [entry('tail.txt')]
          : [
              entry('nested', 'directory'),
              entry('added.ts'),
              entry('deleted.txt', 'deleted'),
              entry('link', 'symlink'),
              ...Array.from({ length: 100 }, (_, index) => entry(`row-${index}.txt`)),
              entry('summary.md'),
              entry('untracked.ts')
            ]
    return {
      sessionId,
      path,
      workspaceBinding: 'binding',
      revision: 'directory',
      entries: ready ? entries : [],
      outcome: ready ? 'ready' : 'ioError',
      nextCursor: path || cursor ? null : 'page-2',
      totalKnown: entries.length
    }
  })
  engine.handlers.set('read_workspace_file', ({ request }: { request: ReadWorkspaceFileRequest }) => {
    const text = request.path.endsWith('.md')
      ? '# File notes\n\n![external](https://example.invalid/image.png)\n\n- [x] done\n\n<img src="https://example.invalid/raw.png">'
      : 'const value = 1;\n'
    const { sessionId, path } = request
    const special =
      path === 'assets/chart one.png'
        ? { kind: 'image', mimeType: 'image/png', dataBase64: 'iVBORw0KGgo=', width: 20, height: 10 }
        : path.endsWith('.svg')
          ? { kind: 'unsupportedImage', reason: 'unsupportedFormat' }
          : path.startsWith('/outside/')
            ? { kind: 'outsideWorkspace' }
            : path === 'not-found.png' || (path === 'missing.txt' && missing)
              ? { kind: 'missing' }
              : undefined
    const totalLines = text.split('\n').length
    return {
      sessionId,
      path,
      workspaceBinding: 'binding',
      revision: 'file',
      sizeBytes: text.length,
      content:
        special ??
        (path === 'deleted.txt'
          ? { kind: 'missing' }
          : path === 'tail.txt'
            ? {
                kind: 'textWindow',
                text: 'partial',
                startLine: 1,
                endLine: 1,
                partialLine: true,
                eof: false,
                clampedLine: null,
                beyondScanLimit: false,
                limitReason: 'sizeLimit'
              }
            : {
                kind: 'textComplete',
                text,
                startByte: 0,
                endByte: text.length,
                startLine: 1,
                endLine: totalLines,
                totalLines,
                eof: true,
                clampedLine: null,
                nextCursor: null
              })
    }
  })
  engine.handlers.set(
    'read_workspace_changes',
    ({ sessionId, countsOnly }: { sessionId?: string; countsOnly?: boolean }) => ({
      epoch: engine.snapshot.epoch,
      sessionId,
      workspace: '/workspace',
      data: {
        kind: 'ready',
        truncated: false,
        files: [
          {
            path: countsOnly ? 'summary.md' : 'details.md',
            layer: 'unstaged',
            change: 'modified',
            availability: 'ready',
            patch: null,
            message: null,
            additions: 4,
            deletions: 2
          },
          ...[
            { path: 'nested/note.md', layer: 'unstaged', change: 'modified' },
            { path: 'added.ts', layer: 'staged', change: 'added' },
            { path: 'untracked.ts', layer: 'untracked', change: 'added' }
          ].map((file) => ({
            ...file,
            availability: 'ready',
            additions: 0,
            deletions: 0,
            patch: null,
            message: null
          }))
        ]
      }
    })
  )
  const app = await openRealController(engine)
  await app.source.settingsStore!.load()
  const root = createRoot(document.getElementById('root')!)
  const maybe = (selector: string) => document.querySelector<HTMLButtonElement>(selector)
  const find = (selector: string) => {
    const item = maybe(selector)
    assert.ok(item, selector)
    return item
  }
  const button = (label: string) => find(`button[aria-label="${label}"]`)
  const tab = (id: string) => find(`button[data-panel-tab="${id}"]`)
  const order = () =>
    [...document.querySelectorAll<HTMLElement>('button[data-panel-tab]')].map((tab) => tab.dataset.panelTab)
  const active = () => maybe('button[data-panel-tab][aria-current]')?.dataset.panelTab
  const nextFrame = () => new Promise<void>((resolve) => window.requestAnimationFrame(() => resolve()))
  const interact = async (action: () => void) => {
    await act(async () => {
      action()
      await settle()
    })
    await act(nextFrame)
  }
  const click = (element: HTMLElement, detail = 1) =>
    interact(() => element.dispatchEvent(new window.MouseEvent('click', { bubbles: true, detail })))
  const key = (target: EventTarget, key: string, options?: KeyboardEventInit) =>
    interact(() =>
      target.dispatchEvent(new window.KeyboardEvent('keydown', { bubbles: true, cancelable: true, key, ...options }))
    )
  const shortcut = () => key(window, 'D', { metaKey: true, shiftKey: true })
  try {
    await act(async () => {
      await app.controller.select('a')
      root.render(
        <TooltipProvider>
          <SessionScreen controller={app.controller} />
        </TooltipProvider>
      )
      await settle()
    })
    assert.equal(active(), undefined, 'first visit starts closed')
    await click(button('Show side panel'))
    const page = find('[data-slot="panel-open-page"]')
    assert.ok(page.querySelector('input[aria-label="Search files"]'))
    assert.match(page.textContent ?? '', /Subagents/)
    assert.match(page.textContent ?? '', /Changes.*4 files.*4 added, 2 removed.*Files.*workspace/)
    assert.equal(
      engine.calls.find(({ name }: { name: string }) => name === 'read_workspace_changes')?.args.countsOnly,
      true
    )
    await key(window, 'd')
    await key(window, 'f')
    assert.equal(active(), 'new')
    const tile = find('[data-slot="panel-open-page"] button')
    await interact(() => tile.focus())
    await click(tile, 0)
    assert.equal(document.activeElement, tab('changes'))
    assert.deepEqual(order(), ['changes'])
    assert.equal(tab('changes').getAttribute('aria-label'), 'Changes, 4 files')
    assert.match(find('[data-slot="changes-panel"]').textContent ?? '', /details\.md/)
    assert.equal(button('Refresh changes').getAttribute('aria-busy'), null)
    assert.equal(button('Refresh changes').closest('[data-slot="changes-panel"]'), null)
    assert.equal(
      engine.calls.filter(({ name }: { name: string }) => name === 'read_workspace_changes').at(-1)?.args.countsOnly,
      false
    )

    await click(button('Collapse all'))
    await click(button('Do not wrap lines'))
    await click(button('New tab'))
    const nav = find('nav[aria-label="Side panel tabs"]')
    Object.defineProperties(nav, { clientWidth: { value: 50 }, scrollWidth: { value: 200 } })
    await interact(() => resizeObservers.get(nav)?.())
    assert.ok(nav.classList.contains('mask-r-from-90%'))
    assert.equal(button('New tab').parentElement, nav.parentElement, 'the New button stays outside the overflow')
    assert.ok(scrolled.includes('new'))
    await interact(() => tab('new').focus())
    await key(tab('new'), 'Home')
    assert.equal(document.activeElement, tab('changes'))
    assert.equal(active(), 'new', 'moving focus does not replace the open view')
    await key(tab('changes'), 'ArrowRight')
    assert.equal(document.activeElement, tab('new'))

    const transfer = { effectAllowed: '', dropEffect: '', setData() {} }
    const drag = (target: HTMLElement, type: string) => {
      const event = new window.Event(type, { bubbles: true, cancelable: true })
      Object.defineProperty(event, 'dataTransfer', { value: transfer })
      target.dispatchEvent(event)
    }
    await interact(() => {
      drag(tab('changes'), 'dragstart')
      drag(tab('new'), 'dragover')
      drag(tab('new'), 'drop')
    })
    assert.deepEqual(order(), ['new', 'changes'])
    assert.equal(active(), 'new')

    await interact(() => tab('changes').focus())
    await key(tab('changes'), 'ArrowLeft', { altKey: true, shiftKey: true })
    assert.deepEqual(order(), ['changes', 'new'])
    assert.equal(document.activeElement, tab('changes'))
    await key(tab('changes'), 'ArrowRight', { altKey: true, shiftKey: true })
    assert.deepEqual(order(), ['new', 'changes'])
    assert.equal(document.activeElement, tab('changes'))
    assert.equal(active(), 'new')

    const menu = async (id: string, title: string) => {
      await interact(() =>
        tab(id).dispatchEvent(new window.MouseEvent('contextmenu', { bubbles: true, cancelable: true }))
      )
      const entry = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
        (item) => item.textContent === title
      )
      assert.ok(entry, title)
      await interact(() => entry.focus())
      await key(entry, 'Enter')
    }
    await menu('changes', 'Move left')
    assert.deepEqual(order(), ['changes', 'new'])
    assert.equal(document.activeElement, tab('changes'))
    await menu('changes', 'Move right')
    assert.deepEqual(order(), ['new', 'changes'])
    assert.equal(document.activeElement, tab('changes'))

    await shortcut()
    assert.equal(active(), 'changes')
    assert.ok(button('Expand all'), 'switching tools keeps the collapsed files')
    assert.equal(button('Wrap lines').getAttribute('aria-pressed'), 'false')
    await shortcut()
    assert.equal(document.activeElement, button('Show side panel'))
    assert.equal(active(), undefined)
    await shortcut()
    assert.equal(active(), 'changes')

    await click(button('Close Changes'), 0)
    assert.equal(active(), 'new')
    assert.equal(document.activeElement, tab('new'))
    await menu('new', 'Close')
    assert.equal(document.activeElement, button('Show side panel'))
    await click(button('Show side panel'))
    await click(find('[data-slot="panel-open-page"] button'))
    await click(button('New tab'))
    await click(find('[data-slot="panel-open-page"] button'))
    assert.deepEqual(order(), ['changes'], 'choosing the Changes tile focuses the existing tab and consumes New')
    await interact(() => tab('changes').dispatchEvent(new window.MouseEvent('auxclick', { bubbles: true, button: 1 })))
    assert.deepEqual(order(), ['new'])

    await act(async () => {
      await app.controller.select('b')
      await settle()
    })
    assert.equal(active(), undefined)
    await click(button('Show side panel'))
    await click(find('[data-slot="panel-open-page"] button'))
    await act(async () => {
      await app.controller.select('a')
      await settle()
    })
    assert.equal(active(), 'new')
    await act(async () => {
      await app.controller.select('b')
      await settle()
    })
    assert.equal(active(), 'changes')

    await click(button('Open details.md'))
    assert.equal(active(), 'file:details.md')
    assert.ok(find('[data-slot="file-viewer"]').textContent?.includes('details.md'))
    const code = find('diffs-container')
    assert.match(code.shadowRoot?.textContent ?? '', /# File notes/)
    await click(button('Wrap lines'))
    assert.equal(button('Wrap lines').getAttribute('aria-pressed'), 'true')
    await click(button('Preview Markdown'))
    assert.match(find('[data-slot="file-viewer"]').textContent ?? '', /File notes.*external.*done/s)
    assert.equal(maybe('[data-slot="file-viewer"] img'), null)
    assert.ok(maybe('[role="checkbox"][disabled]'))

    await interact(() => {
      const panels = app.source.sidePanels!
      panels.save(showFileTab(panels.read(), 'b', { path: 'details.md', line: 3, endLine: 4 }))
    })
    const highlighted = find('diffs-container').shadowRoot?.querySelectorAll('[data-line][data-selected-line]')
    assert.deepEqual(
      [...(highlighted ?? [])].map((line) => line.getAttribute('data-line')),
      ['3', '4']
    )
    assert.equal(button('Preview Markdown').getAttribute('aria-pressed'), 'false')
    assert.equal(button('Wrap lines').getAttribute('aria-pressed'), 'true')

    await click(button('New tab'))
    await click(find('[data-slot="panel-open-page"] li:nth-child(2) button'))
    assert.equal(active(), 'files')
    const tree = find('[role="tree"]')
    const row = (id: string) => find(`[data-row-id="${id}"]`)
    assert.ok(tree.querySelectorAll('[role="treeitem"]').length < 30)
    assert.match(row('added.ts').textContent ?? '', /Added/)
    assert.match(row('deleted.txt').textContent ?? '', /Deleted/)
    assert.match(row('link').textContent ?? '', /Unavailable symlink/)
    assert.match(row('nested').textContent ?? '', /contains changes/)
    await click(row('link'))
    assert.equal(active(), 'files')
    await interact(() => row('nested').focus())
    await key(row('nested'), 'ArrowRight')
    assert.match(tree.textContent ?? '', /Could not read this folder/)
    assert.ok([...tree.querySelectorAll('[role="treeitem"]')].every((item) => !item.textContent?.includes('Retry')))
    const folderRetry = [...tree.querySelectorAll('button')].find((element) => element.textContent === 'Retry')
    assert.ok(folderRetry)
    assert.equal(folderRetry.closest('[role="treeitem"]'), null)
    await click(folderRetry)
    assert.match(row('nested/note.md').textContent ?? '', /Modified/)
    const changesReads = engine.callsOf('read_workspace_changes').length
    await click(button('Refresh files'))
    assert.equal(
      engine.callsOf('read_workspace_changes').length,
      changesReads + 1,
      'Refresh files also reads Changes for the Git marks'
    )
    await click(button('Collapse all folders'))
    assert.equal(maybe('[data-row-id="nested/note.md"]'), null)
    await click(button('New tab'))
    const fileQuery = document.querySelector<HTMLInputElement>('input[aria-label="Search files"]')!
    const searchFor = (query: string) =>
      interact(() => {
        Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(fileQuery, query)
        fileQuery.dispatchEvent(new window.Event('input', { bubbles: true }))
      })
    await searchFor('NESTED\\note.md')
    assert.match(find('[data-slot="panel-open-page"]').textContent ?? '', /nested\/note.md/)
    await searchFor('deleted.txt')
    await key(fileQuery, 'Enter')
    assert.equal(active(), 'file:deleted.txt')
    assert.match(find('[data-slot="file-viewer"]').textContent ?? '', /Deleted from the workspace/)
    await click(tab('files'))
    await click(row('deleted.txt'))
    assert.match(find('[data-slot="file-viewer"]').textContent ?? '', /Deleted from the workspace/)
    await click(tab('files'))
    await interact(() => row('deleted.txt').focus())
    await key(row('deleted.txt'), 'End')
    const boundary = document.activeElement as HTMLElement
    assert.match(boundary.textContent ?? '', /Load more/)
    await key(boundary, 'ArrowUp')
    assert.match(document.activeElement?.textContent ?? '', /Untracked/)
    await key(document.activeElement!, 'End')
    await key(document.activeElement!, 'Enter')
    assert.equal(document.activeElement, row('tail.txt'))
    await key(row('tail.txt'), 'Enter')
    assert.match(
      find('[data-slot="file-viewer"]').textContent ?? '',
      /Lines 1–1 of a large file.*Only part of a long line/s
    )

    const replyContent = find('[data-slot="assistant-message"]')
    assert.equal(replyContent.querySelector('a')?.getAttribute('href'), 'https://example.invalid/guide')
    assert.ok(
      [...replyContent.querySelectorAll('button, a')].every((control) => control.textContent !== 'Invalid range')
    )
    const history = find('[data-slot="history-scroll"]')
    history.scrollTop = 127
    const range = () => button('Open details.md, lines 3–4 in the side panel')
    await click(range())
    assert.equal(history.scrollTop, 127)
    assert.equal(active(), 'file:details.md')
    const selectedLines = () =>
      [...(find('diffs-container').shadowRoot?.querySelectorAll('[data-selected-line][data-line]') ?? [])].map((line) =>
        line.getAttribute('data-line')
      )
    assert.deepEqual(selectedLines(), ['3', '4'])
    const reveal = () =>
      app.source
        .sidePanels!.read()
        .b!.tabs.findLast((item: SidePanelTab) => item.kind === 'file' && item.path === 'details.md')?.reveal
    const firstReveal = reveal()
    await click(range())
    assert.ok(reveal()! > firstReveal!)
    assert.equal(history.scrollTop, 127)

    const positioned = () => button('Open details.md, line 3, column 5 in the side panel')
    await click(positioned())
    assert.deepEqual(selectedLines(), ['3'])
    await click(button('Open in VS Code'))
    assert.deepEqual(engine.callsOf('open_editor').at(-1)?.args.request, {
      sessionId: 'b',
      path: 'details.md',
      line: 3,
      column: 5
    })
    assert.ok(engine.callsOf('read_workspace_file').every(({ args }: FileReadCall) => !('column' in args.request)))
    const attempts = document.querySelectorAll('[data-slot="editor-attempt"]')
    assert.equal(attempts.length, 1)
    assert.ok(attempts[0]?.closest('[data-slot="side-panel"]'), 'the viewer reports its editor request in the panel')

    await click(button('Open missing.txt in the side panel'))
    const viewer = find('[data-slot="file-viewer"]')
    assert.match(viewer.textContent ?? '', /missing/i)
    assert.equal(viewer.querySelector('button[aria-label="Open in VS Code"]'), null)
    const retry = [...viewer.querySelectorAll('button')].find((element) => element.textContent === 'Retry')
    assert.ok(retry)
    missing = false
    await click(retry)
    assert.ok(button('Open in VS Code'))
    await click(button('Close missing.txt'))

    const thumbnail = button('Open image: Workspace chart')
    assert.equal(thumbnail.querySelector('img')?.getAttribute('src'), 'data:image/png;base64,iVBORw0KGgo=')
    assert.equal(thumbnail.querySelector('img')?.getAttribute('width'), '20')
    const replyBody = thumbnail.closest('[data-slot="chat-markdown"]')!
    assert.equal(replyBody.querySelectorAll('img').length, 1)
    assert.match(
      replyBody.textContent ?? '',
      /External image.*Unsupported.*Missing image.*Outside image.*Data image.*File image/s
    )
    assert.deepEqual(network, [])
    assert.ok(
      engine
        .callsOf('read_workspace_file')
        .every(({ args }: FileReadCall) => !/^(?:https?:|data:|file:)/.test(args.request.path))
    )
    await interact(() => thumbnail.focus())
    await click(thumbnail)
    const dialog = find('[role="dialog"]')
    assert.equal(dialog.querySelector('img')?.getAttribute('alt'), 'Workspace chart')
    assert.match(dialog.textContent ?? '', /assets\/chart one\.png · 20 × 10/)
    await key(dialog, 'Escape')
    assert.equal(maybe('[role="dialog"]'), null)
    assert.equal(document.activeElement, thumbnail)

    const targetChoice = () => find('button[aria-label^="Open file links in, "]')
    const chooseDestination = async (label: string) => {
      await key(targetChoice(), 'Enter')
      const item = [...document.querySelectorAll<HTMLElement>('[role="menuitemradio"]')].find(
        (el) => el.textContent === label
      )
      assert.ok(item, label)
      await click(item)
    }
    await click(button('Settings'))
    assert.equal(targetChoice().textContent, 'Side panel')
    await chooseDestination('Preferred editor')
    assert.equal(targetChoice().textContent, 'Preferred editor')
    assert.equal(find('[data-save-status]').dataset.saveStatus, 'error')
    await click(button('Close settings'))
    const editorCalls = engine.callsOf('open_editor').length
    await click(positioned())
    assert.equal(engine.callsOf('open_editor').length, editorCalls)
    assert.equal(active(), 'file:details.md')
    failSave = false
    await click(button('Settings'))
    const saveRetry = [...find('[data-save-status="error"]').querySelectorAll('button')].find(
      (element) => element.textContent === 'Retry save'
    )
    assert.ok(saveRetry)
    await click(saveRetry)
    assert.equal(fileLinkTarget, 'editor')
    assert.equal(find('[data-save-status]').dataset.saveStatus, 'saved')
    await click(button('Close settings'))
    const before = reveal()
    await click(button('Open details.md, line 3, column 5 in your editor'))
    assert.equal(engine.callsOf('open_editor').length, editorCalls + 1)
    assert.equal(reveal(), before)
    await click(button('Settings'))
    await chooseDestination('Side panel')
    await click(button('Close settings'))

    await interact(() => {
      const panels = app.source.sidePanels!.read()
      const panel = panels.b!
      const extra = Array.from({ length: 29 }, (_, index) => ({
        kind: 'file' as const,
        id: `file:extra-${index}`,
        path: `extra-${index}`
      }))
      app.source.sidePanels!.save({ ...panels, b: { ...panel, activeTabId: 'files', tabs: [...panel.tabs, ...extra] } })
    })
    await click(row('added.ts'))
    assert.equal(active(), 'files')
    assert.match(find('[data-slot="panel-tabs"] [role="status"]').textContent ?? '', /Close a file tab/)
    await click(row('deleted.txt'))
    assert.equal(active(), 'file:deleted.txt', 'existing files can still be opened at the cap')
    await click(button('Open /outside/a.txt in the side panel'))
    assert.equal(active(), 'file:/outside/a.txt')
    assert.match(find('[data-slot="file-viewer"]').textContent ?? '', /outside/i)
    await click(button('Open /outside/b.txt in the side panel'))
    assert.equal(active(), 'file:/outside/b.txt')
    assert.equal(order().filter((id) => id?.startsWith('file:/outside/')).length, 1)
    const savedPanels = engine.dispatched.findLast(
      (command: Command) => command.kind === 'saveSetting' && command.setting.key === 'sidePanels'
    )
    assert.ok(savedPanels)
    assert.doesNotMatch(JSON.stringify(savedPanels.setting.value), /\/outside\//)
    assert.equal(engine.callsOf('open_editor').length, editorCalls + 1)

    await act(async () => {
      await app.controller.select('a')
      await settle()
    })
    await click(range())
    assert.equal(active(), 'file:details.md')
    assert.deepEqual(selectedLines(), ['3', '4'])

    await click(button('New tab'))
    const chooser = find('[data-slot="panel-open-page"]')
    assert.doesNotMatch(chooser.textContent ?? '', /Recent files|details.md|Open/)
    assert.match(chooser.textContent ?? '', /Changes.*Files.*Subagents/)
    const search = document.querySelector<HTMLInputElement>('input[aria-label="Search files"]')!
    await interact(() => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(search, 'ADDED.TS')
      search.dispatchEvent(new window.Event('input', { bubbles: true }))
    })
    assert.match(chooser.textContent ?? '', /Matching files.*added.ts/)
    await key(search, 'Escape')
    assert.equal(search.value, '')
    assert.match(chooser.textContent ?? '', /Changes.*Files.*Subagents/)
    await interact(() => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(search, 'added.ts')
      search.dispatchEvent(new window.Event('input', { bubbles: true }))
    })
    await key(search, 'Enter')
    assert.equal(active(), 'file:added.ts')
    await click(button('New tab'))
    await click(find('[data-slot="panel-open-page"] li:nth-child(3) button'))
    assert.equal(active(), 'subagents')

    // missing.txt was closed in b and is absent from both the tree and Changes.
    const searchMissing = async () => {
      await click(button('New tab'))
      const input = document.querySelector<HTMLInputElement>('input[aria-label="Search files"]')!
      await interact(() => {
        Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')!.set!.call(input, 'missing.txt')
        input.dispatchEvent(new window.Event('input', { bubbles: true }))
      })
      return find('[data-slot="panel-open-page"]').textContent ?? ''
    }
    assert.doesNotMatch(await searchMissing(), /missing\.txt/)
    await act(async () => {
      await app.controller.select('b')
      await settle()
    })
    assert.match(await searchMissing(), /missing\.txt/)
  } finally {
    await act(async () => root.unmount())
    app.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
