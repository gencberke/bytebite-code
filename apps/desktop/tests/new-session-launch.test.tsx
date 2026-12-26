import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import { setImmediate } from 'node:timers/promises'
import { JSDOM } from 'jsdom'
import { saveProjectModel } from '../src/app/project-preferences'
import type { SessionController } from '../src/app/session-controller'
import type { Command, EngineUpdate, ProviderCheck, SessionSummary, Snapshot } from '../src/generated/contracts'

// The real source over a scripted engine (tests/app); typed here only as far as this test uses it.
type Engine = {
  invoke(name: string, args: Record<string, unknown>): Promise<unknown>
  snapshot: Snapshot
  dispatched: Command[]
  decide: (command: Command) => string | undefined
  emit(update: EngineUpdate): void
}
type Harness = {
  ScriptedEngine: new () => Engine
  providerCheck(instanceId: string, name: string): ProviderCheck
  sessionSummary(id: string, patch: Partial<SessionSummary>): SessionSummary
  openRealController(engine: Engine): Promise<{ controller: SessionController; close(): void }>
}
const harnessUrl = new URL('../../../tests/app/scripted-engine-connection.ts', import.meta.url).href

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})

test('New session names its Project in the headline, keeps provider actions in the card and offers no unknown Git choices', async () => {
  const dom = new JSDOM('<!doctype html><div id="root"></div>', { url: 'http://localhost/', pretendToBeVisual: true })
  const window = dom.window
  window.HTMLElement.prototype.scrollTo = function () {}
  window.HTMLElement.prototype.scrollIntoView = function () {}
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {}
  })) as unknown as typeof window.matchMedia
  const globals = new Map<string, unknown>([
    ['window', window],
    ['document', window.document],
    ['navigator', window.navigator],
    ['HTMLElement', window.HTMLElement],
    ['HTMLButtonElement', window.HTMLButtonElement],
    ['HTMLFormElement', window.HTMLFormElement],
    ['HTMLInputElement', window.HTMLInputElement],
    ['HTMLTextAreaElement', window.HTMLTextAreaElement],
    ['SVGElement', window.SVGElement],
    ['Document', window.Document],
    ['DocumentFragment', window.DocumentFragment],
    ['ShadowRoot', window.ShadowRoot],
    ['NodeFilter', window.NodeFilter],
    ['CustomEvent', window.CustomEvent],
    ['Element', window.Element],
    ['Node', window.Node],
    ['Event', window.Event],
    ['MouseEvent', window.MouseEvent],
    ['PointerEvent', window.MouseEvent],
    ['KeyboardEvent', window.KeyboardEvent],
    ['FocusEvent', window.FocusEvent],
    ['DOMRect', window.DOMRect],
    ['customElements', window.customElements],
    ['MutationObserver', window.MutationObserver],
    ['getComputedStyle', window.getComputedStyle.bind(window)],
    ['requestAnimationFrame', window.requestAnimationFrame.bind(window)],
    ['cancelAnimationFrame', window.cancelAnimationFrame.bind(window)],
    [
      'ResizeObserver',
      class {
        observe() {}
        unobserve() {}
        disconnect() {}
      }
    ],
    ['IS_REACT_ACT_ENVIRONMENT', true]
  ])
  const saved = new Map<string, PropertyDescriptor | undefined>()
  for (const [name, value] of globals) {
    saved.set(name, Object.getOwnPropertyDescriptor(globalThis, name))
    Object.defineProperty(globalThis, name, { configurable: true, writable: true, value })
  }

  const React = await import('react')
  const { createRoot } = await import('react-dom/client')
  const { SessionScreen } = await import('../src/screens/session-screen')
  const { TooltipProvider } = await import('../src/components/ui/tooltip')

  const { ScriptedEngine, openRealController, providerCheck, sessionSummary } = (await import(harnessUrl)) as Harness
  const engine = new ScriptedEngine()
  const project = { id: 'terminal', name: 'Terminal', root: '/workspace/terminal', pinned: false, position: 0 }
  const claude = providerCheck('claude', 'Claude')
  claude.availability!.models[0]!.efforts = ['low', 'high']
  engine.snapshot.projects = [project, { ...project, id: 'other', root: '/personal/terminal', position: 1 }]
  engine.snapshot.providerChecks.push(claude)
  engine.snapshot.draft = { ...engine.snapshot.draft!, workspace: '' }
  engine.decide = (command) => {
    if (command.kind === 'configure') {
      engine.snapshot.draft = { ...engine.snapshot.draft!, workspace: command.workspace, projectId: command.projectId }
      engine.emit({ kind: 'draftChanged', draft: engine.snapshot.draft })
    }
    if (command.kind === 'selectProvider') {
      engine.snapshot.draft = {
        ...engine.snapshot.draft!,
        provider: 'Claude',
        providerInstance: command.providerInstance,
        selection: { provider: 'Claude', model: 'model-a', effort: 'high' }
      }
      engine.emit({ kind: 'draftChanged', draft: engine.snapshot.draft })
    }
  }
  const app = await openRealController(engine)
  const container = window.document.getElementById('root')!
  const root = createRoot(container)
  const flush = async () => {
    for (let round = 0; round < 20; round++) await React.act(() => setImmediate())
    await React.act(() => new Promise<void>((resolve) => window.requestAnimationFrame(() => resolve())))
  }
  try {
    await React.act(async () =>
      root.render(
        <TooltipProvider>
          <SessionScreen controller={app.controller} />
        </TooltipProvider>
      )
    )
    await flush()
    const launch = container.querySelector('[data-slot="new-session"]')!
    const composer = launch.querySelector('[data-slot="composer"]')!
    const message = composer.querySelector<HTMLTextAreaElement>('textarea[aria-label="Message"]')!
    // The headline names the place and opens the Project picker; the card holds no location (GEN-290).
    const heading = launch.querySelector('h1')!
    const projectPicker = heading.querySelector<HTMLButtonElement>('button')!
    assert.equal(composer.querySelector('[aria-label="Project"]'), null)
    // The harness is picked in the model picker's rail, not a chip of its own (GEN-192).
    const modelPicker = () =>
      composer.querySelector<HTMLButtonElement>('[data-slot="card-composer"] [aria-label^="Model and options"]')!
    assert.equal(composer.querySelector('[aria-label="Provider"]'), null)
    assert.equal(heading.textContent, 'What should we work on without a project?')
    // Without WebGL 2 (as in this DOM) the ocean scene gives way to the glow and the Turn sketch.
    assert.ok(launch.querySelector('.new-session-glow'), 'the glow stands in for the scene')
    assert.ok(launch.querySelector('[data-slot="hammerhead-art"]'), 'the Turn sketch comes back')
    assert.match(launch.textContent ?? '', /Welcome back/)
    assert.equal(message.placeholder, 'Describe a task or ask a question')
    assert.equal(window.document.activeElement, message, 'ready launch keeps the input focused')
    assert.equal(projectPicker.textContent, 'without a project')
    assert.equal(modelPicker().getAttribute('aria-label'), 'Model and options, Codex')
    assert.equal(launch.querySelector('[aria-label="Workspace"]'), null)
    assert.doesNotMatch(launch.textContent ?? '', /not a Git repository/)

    await React.act(async () => projectPicker.click())
    await flush()
    const projectOption = [...window.document.querySelectorAll<HTMLElement>('[role="option"]')].find((item) =>
      item.textContent?.includes('/workspace/terminal')
    )
    assert.ok(projectOption)
    assert.ok(window.document.querySelector('[role="option"][title="/personal/terminal"]'))
    await React.act(async () => projectOption.click())
    await flush()
    assert.ok(
      engine.dispatched.some(
        (command) =>
          command.kind === 'configure' && command.projectId === project.id && command.workspace === project.root
      )
    )
    assert.equal(heading.textContent, 'What should we work on in Terminal?')
    assert.equal(projectPicker.title, project.root)
    assert.doesNotMatch(launch.textContent ?? '', /project default/)
    // An unreadable default profile must not hide another profile or redirect its import.
    const invoke = engine.invoke.bind(engine)
    const imports: unknown[] = []
    let releaseRead!: () => void
    const firstRead = new Promise<void>((resolve) => {
      releaseRead = resolve
    })
    let reads = 0
    engine.invoke = async (name, args) => {
      if (name === 'preview_external_sessions') {
        if (++reads === 1) await firstRead
        if (args.instance !== 'claude') throw new Error('Unavailable')
        return {
          entries: [
            { revision: 'reviewed', title: 'Claude review', modifiedMs: 100, messages: 2, omitted: 0, resumable: false }
          ],
          partial: false,
          duplicates: 0,
          skipped: 0
        }
      }
      if (name === 'import_external_session') {
        imports.push(args)
        throw new Error('History changed')
      }
      return invoke(name, args)
    }
    const press = async (label: string) => {
      const scope = window.document.querySelector('[role="dialog"]') ?? launch
      const button = [...scope.querySelectorAll('button')].find((item) => item.textContent?.trim() === label)
      assert.ok(button, label)
      await React.act(async () => button.click())
      await flush()
    }
    await press('Import session')
    await press('Close')
    await press('Import session')
    assert.equal(reads, 1, 'reopening waits for the previous disk read')
    await React.act(async () => releaseRead())
    await flush()
    assert.equal(reads, 3, 'only the new review continues through both profiles')
    const dialog = window.document.querySelector('[role="dialog"]')!
    assert.match(dialog.textContent!, /Couldn’t read/)
    assert.match(dialog.textContent!, /Claude review/)
    await React.act(async () => dialog.querySelector<HTMLElement>('[role="checkbox"]')!.click())
    await press('Preview import')
    assert.match(dialog.textContent!, /This copy is read-only/)
    await press('Import session')
    assert.deepEqual(imports, [{ projectId: project.id, instance: 'claude', revision: 'reviewed' }])
    assert.match(dialog.textContent!, /History changed/)
    await press('Refresh history')
    assert.equal(dialog.querySelector('[role="checkbox"]')?.getAttribute('aria-checked'), 'false')
    await press('Cancel')
    assert.equal(window.document.querySelector('[role="dialog"]'), null)
    engine.invoke = invoke
    await React.act(async () => modelPicker().click())
    await flush()
    const defaultAction = (label: string) =>
      [...window.document.querySelectorAll<HTMLButtonElement>('[data-slot="popover-content"] button')].find(
        (button) => button.textContent?.trim() === label
      )
    const saveDefault = defaultAction('Set as project default')
    assert.ok(saveDefault)
    await React.act(async () => saveDefault.click())
    assert.ok(defaultAction('Clear project default'))
    await React.act(async () => modelPicker().click())
    await flush()
    assert.doesNotMatch(launch.textContent ?? '', /project default/)
    await React.act(async () => modelPicker().click())
    await flush()
    assert.ok(defaultAction('Clear project default'), 'reopening reads the saved choice')
    await React.act(async () => modelPicker().click())
    await flush()
    const noProject = container.querySelector<HTMLButtonElement>('[aria-label="New session without a project"]')!
    await React.act(async () => noProject.click())
    await flush()
    assert.equal(projectPicker.textContent, 'without a project')
    await React.act(async () => app.controller.openDraft())
    await flush()
    assert.equal(projectPicker.title, project.root)
    assert.ok(
      engine.dispatched.some((c) => c.kind === 'configure' && c.projectId === project.id && c.model === 'model-a')
    )

    await React.act(async () => projectPicker.click())
    await flush()
    const managedOption = [...window.document.querySelectorAll<HTMLElement>('[role="option"]')].find((item) =>
      item.textContent?.includes('Without a project')
    )
    assert.ok(managedOption)
    await React.act(async () => managedOption.click())
    await flush()
    assert.ok(
      engine.dispatched.some(
        (command) => command.kind === 'configure' && command.projectId === null && command.workspace === ''
      )
    )
    assert.equal(heading.textContent, 'What should we work on without a project?')

    await React.act(async () => modelPicker().click())
    await flush()
    assert.ok(window.document.querySelector('[placeholder="Search models"]'), 'a fixed-effort model opens the list')
    assert.equal(defaultAction('Set as project default'), undefined)
    assert.equal(defaultAction('Clear project default'), undefined)
    const claudeOption = window.document.querySelector<HTMLElement>(
      '[role="group"][aria-label="Harness"] button[aria-label="Claude"]'
    )
    assert.ok(claudeOption)
    await React.act(async () => claudeOption.click())
    await flush()
    assert.ok(
      engine.dispatched.some((command) => command.kind === 'selectProvider' && command.providerInstance === 'claude')
    )
    assert.equal(modelPicker().getAttribute('aria-label'), 'Model and options, Claude')
    assert.ok(composer.querySelector('[data-slot="card-composer"] [aria-label="Model and options, Claude"]'))

    // Choosing another harness opens its catalog. Reopening the chip goes straight to its effort.
    assert.ok(window.document.querySelector('[placeholder="Search models"]'))
    await React.act(async () => modelPicker().click())
    await React.act(async () => modelPicker().click())
    await flush()
    assert.equal(
      window.document.querySelector('[role="slider"][aria-label="Effort"]')?.getAttribute('aria-valuetext'),
      'High'
    )
    const changeModel = window.document.querySelector<HTMLButtonElement>('button[aria-label^="Change model, "]')!
    await React.act(async () => changeModel.click())
    assert.ok(window.document.querySelector('[placeholder="Search models"]'))

    await React.act(async () => {
      engine.snapshot.draft = { ...engine.snapshot.draft!, error: 'Please sign in to Claude.' }
      engine.emit({ kind: 'draftChanged', draft: engine.snapshot.draft })
    })
    await flush()
    assert.match(launch.textContent ?? '', /Claude is unavailable.*Please sign in to Claude\./s)
    const restart = new ScriptedEngine()
    restart.snapshot.projects = [project]
    restart.snapshot.draft = { ...restart.snapshot.draft!, workspace: '' }
    const other = { ...project, id: 'other', root: '/personal/terminal', position: 1 }
    restart.snapshot.projects.push(other)
    restart.snapshot.providerChecks.push(claude)
    const used = (id: string, projectId: string, lastActivityAtMs: number, model: string, patch = {}) =>
      sessionSummary(id, {
        projectId,
        lastActivityAtMs,
        provider: 'Claude',
        providerInstance: 'claude',
        latestModelSelection: { provider: 'Claude', model, effort: null },
        ...patch
      })
    restart.snapshot.sessions = [
      used('older', project.id, 1, 'model-a', { providerInstance: 'default', provider: 'Codex' }),
      used('newest', project.id, 3, 'model-a'),
      used('elsewhere', other.id, 9, 'retired')
    ]
    const reopened = await openRealController(restart)
    try {
      await flush()
      assert.ok(
        restart.dispatched.some((c) => c.kind === 'configure' && c.projectId === project.id && c.model === 'model-a')
      )
      saveProjectModel(project.id, { instance: 'removed', model: 'gone' })
      const before = restart.dispatched.length
      await reopened.controller.chooseTarget(project.root, project.id)
      assert.ok(
        restart.dispatched
          .slice(before)
          .some((c) => c.kind === 'configure' && c.projectId === project.id && c.model === null)
      )
      assert.equal(reopened.controller.read().workspaceDraft.checked, true)
      assert.match(reopened.controller.actionError ?? '', /Project provider unavailable/)

      // Without a saved default a project starts with what its newest Session used (GitHub #6).
      const chosen = async (target: typeof project) => {
        const from = restart.dispatched.length
        await reopened.controller.chooseTarget(target.root, target.id)
        return restart.dispatched
          .slice(from)
          .flatMap((c) =>
            c.kind === 'selectProvider' ? [c.providerInstance] : c.kind === 'configure' ? [c.model] : []
          )
      }
      saveProjectModel(project.id)
      assert.deepEqual(await chosen(project), ['claude', 'model-a'])
      assert.deepEqual(await chosen(other), [null], 'a model the provider no longer offers changes nothing')
      assert.equal(reopened.controller.actionError, undefined)
      const send = (check: ProviderCheck) => restart.emit({ kind: 'providerCheckChanged', check })
      send({
        ...claude,
        error: 'Please sign in to Claude.',
        availability: null,
        lastSuccessfulCatalog: claude.availability
      })
      await flush()
      assert.deepEqual(await chosen(project), [null], 'a provider that cannot run is not suggested')
      send(claude)
      await flush()
      restart.emit({ kind: 'draftChanged', draft: { ...restart.snapshot.draft!, projectId: project.id } })
      await flush()
      assert.deepEqual(await chosen(project), [null], 'a draft already in the Project keeps its choice')
    } finally {
      reopened.close()
    }
  } finally {
    await React.act(async () => root.unmount())
    app.close()
    for (const [name, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, name, descriptor)
      else Reflect.deleteProperty(globalThis, name)
    }
    window.close()
  }
})
