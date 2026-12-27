import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
import React, { act } from 'react'
import { createRoot } from 'react-dom/client'
import { JSDOM } from 'jsdom'
import { prepareInitialScene, useCustomScenes } from '../src/app/use-custom-scenes'
import type { SessionSource } from '../src/app-source/session-source'
import { readSceneFile } from '../src/components/brand/scene-definition'
import { scenePrompt } from '../src/components/brand/scene-prompt'
import { drawShapes } from '../src/components/brand/scene-shapes'
import { RealCustomScenes } from '../src/real-source/custom-scenes-source'
import { defaultAppearance } from '../src/app-source/appearance-source'
import type { CustomScenes } from '../src/generated/contracts'

// Vite serves the provider marks' SVG files as URLs; here they are empty ones.
registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith('.svg')) return { format: 'module', source: 'export default ""', shortCircuit: true }
    return nextLoad(url, context)
  }
})
const { appearanceFromSettings, appearanceSettingsValue } = await import('../src/screens/appearance-mapping')
const { chosenScene, ownScenesView, useChosenScene } = await import('../src/screens/custom-scenes')

const prompt = scenePrompt('/data/scenes')
const example = prompt.slice(prompt.indexOf('\n{\n'), prompt.lastIndexOf('\n}\n') + 2)

test('the example the prompt gives an agent is a scene the app accepts and draws', () => {
  assert.match(prompt, /\/data\/scenes/)
  const scene = readSceneFile(example)
  assert.equal(scene.name, 'Lighthouse Bay')
  assert.ok(drawShapes(scene.shapes).deepest.every((depth) => depth > 0))
})

test('a scene file that would cost too much or is not JSON is refused', () => {
  const heavy = JSON.parse(example)
  const point = [0.5, 0.1]
  heavy.shapes.whale = Array(4).fill({ smooth: Array(240).fill(point), mirror: true })
  assert.throws(() => readSceneFile(JSON.stringify(heavy)), /outline points; the most is 6000/)
  assert.throws(() => readSceneFile('{'), /is not valid JSON/)
})

test('the folder offers its good files, explains the others and keeps an unchanged scene', async () => {
  let folder: CustomScenes | string = {
    folder: '/data/scenes',
    files: [
      { file: 'bad.json', text: example.replace('"water"', '"lava"'), error: null },
      { file: 'bay.json', text: example, error: null },
      { file: 'big.json', text: '', error: 'is larger than 256 KB' }
    ]
  }
  const source = new RealCustomScenes(
    async () => {
      if (typeof folder === 'string') throw folder
      return structuredClone(folder)
    },
    async () => undefined
  )
  let published = 0
  source.subscribe(() => published++)
  await source.refresh()
  const view = ownScenesView(source, source.read())
  assert.deepEqual(
    view.scenes.map(({ file, name }) => [file, name]),
    [['bay.json', 'Lighthouse Bay']]
  )
  assert.equal(view.problems.length, 2)
  assert.match(view.problems[0]!, /^bad\.json: field must be one of/)
  assert.equal(view.problems[1], 'big.json: is larger than 256 KB')

  const shown = chosenScene({ custom: 'bay.json' }, source.read())
  assert.ok(typeof shown === 'object')
  assert.equal(view.scenes[0]!.scene, shown, 'Settings previews the scene New session draws')
  await source.refresh()
  assert.equal(published, 1, 'an unchanged folder is not published again')
  assert.equal(chosenScene({ custom: 'bay.json' }, source.read()), shown)

  folder = 'The scenes folder could not be read.'
  await source.refresh()
  assert.equal(chosenScene({ custom: 'bay.json' }, source.read()), shown, 'a failed read keeps the scene')
  assert.ok(ownScenesView(source, source.read()).problems.includes(folder))
  assert.equal(chosenScene({ custom: 'gone.json' }, source.read()), undefined)
})

test('a scene of the user’s own goes through Settings and back unchanged', () => {
  const saved = { ...defaultAppearance, newSessionScene: { custom: 'bay.json' }, sceneBehindText: 'faded' as const }
  assert.deepEqual(appearanceFromSettings(appearanceSettingsValue(saved)), saved)
})

test('a backdrop shares the startup read and the scene chooser picks up changes even when it stays mounted', async (t) => {
  t.mock.timers.enable({ apis: ['Date'], now: Date.now() })
  const dom = new JSDOM('', { pretendToBeVisual: true })
  Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true })
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  const choice = { custom: 'bay.json' }
  const entries: CustomScenes['files'] = [{ file: choice.custom, text: example, error: null }]
  let reads = 0
  const files = () =>
    new RealCustomScenes(
      async () => {
        reads++
        return { folder: '/data/scenes', files: entries }
      },
      async () => {}
    )
  function Viewer({ source, chooser = false }: { source: RealCustomScenes; chooser?: boolean }) {
    const view = ownScenesView(source, useCustomScenes(source, chooser ? 'settings' : 'backdrop')!)
    return <span>{view.scenes.map((scene) => scene.name).join(', ')}</span>
  }
  const show = (source: RealCustomScenes, chooser = false) =>
    act(async () =>
      root.render(
        <React.StrictMode>
          <Viewer source={source} />
          {chooser && <Viewer source={source} chooser />}
        </React.StrictMode>
      )
    )
  try {
    const builtIn = files()
    await prepareInitialScene(builtIn, 'none')
    await prepareInitialScene(builtIn, 'ocean')
    assert.equal(reads, 0)
    await show(builtIn)
    assert.equal(reads, 1, 'opening Settings discovers files even with a built-in scene')
    assert.equal(document.body.textContent, 'Lighthouse Bay')

    const custom = files()
    await prepareInitialScene(custom, choice)
    assert.equal(typeof chosenScene(choice, custom.read()), 'object', 'the file is ready before rendering')
    await show(custom)
    assert.equal(reads, 2, 'the first viewer reuses the startup read')
    await act(async () => {
      window.dispatchEvent(new window.Event('focus'))
    })
    assert.equal(reads, 3, 'focus still discovers changes')

    await act(async () => root.render(null))
    const delayed = files()
    await prepareInitialScene(delayed, choice)
    entries.push({ file: 'new.json', text: example.replace('Lighthouse Bay', 'New Cove'), error: null })
    t.mock.timers.tick(120_000)
    assert.equal(reads, 4, 'a chat without a background does not poll the folder')
    await show(delayed)
    assert.equal(document.body.textContent, 'Lighthouse Bay, New Cove')
    assert.equal(reads, 5, 'the late first viewer refreshes the folder once')
    entries.splice(0, 1)
    await show(delayed, true)
    assert.equal(document.body.textContent, 'New CoveNew Cove')
    assert.equal(reads, 6, 'opening the chooser alongside a backdrop refreshes once, including in StrictMode')
  } finally {
    await act(async () => root.unmount())
    dom.window.close()
  }
})

test('only visible custom choices read the folder, once across panes and once on focus', async () => {
  const dom = new JSDOM('', { pretendToBeVisual: true })
  Object.assign(globalThis, { window: dom.window, document: dom.window.document, IS_REACT_ACT_ENVIRONMENT: true })
  let reads = 0
  const customScenes = new RealCustomScenes(
    async () => {
      reads++
      return { folder: '/data/scenes', files: [{ file: 'bay.json', text: example, error: null }] }
    },
    async () => {}
  )
  const root = createRoot(document.body.appendChild(document.createElement('div')))
  function Pane({ custom }: { custom: boolean }) {
    const state = {
      draft: custom ? { ...defaultAppearance, newSessionScene: { custom: 'bay.json' } } : defaultAppearance
    }
    const { scene } = useChosenScene({
      appearance: { read: () => state, subscribe: () => () => {} },
      customScenes
    } as unknown as SessionSource)
    return <span>{typeof scene === 'object' ? scene.name : scene}</span>
  }
  const show = (custom: boolean) =>
    act(async () =>
      root.render(
        <>
          <Pane custom={custom} />
          <Pane custom={custom} />
        </>
      )
    )
  const focus = () =>
    act(async () => {
      window.dispatchEvent(new window.Event('focus'))
    })
  try {
    await show(false)
    await focus()
    assert.equal(reads, 0, 'built-in choices need no files')
    await show(true)
    assert.equal(reads, 1)
    assert.equal(document.body.textContent, 'Lighthouse BayLighthouse Bay')
    await focus()
    assert.equal(reads, 2)
    await show(false)
    await focus()
    assert.equal(reads, 2, 'the final pane releases the focus listener')
  } finally {
    await act(async () => root.unmount())
    dom.window.close()
  }
})
