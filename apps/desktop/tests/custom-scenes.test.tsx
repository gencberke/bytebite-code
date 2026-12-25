import assert from 'node:assert/strict'
import { registerHooks } from 'node:module'
import test from 'node:test'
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
const { chosenScene, ownScenesView } = await import('../src/screens/custom-scenes')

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
  assert.deepEqual(view.scenes, [{ file: 'bay.json', name: 'Lighthouse Bay' }])
  assert.equal(view.problems.length, 2)
  assert.match(view.problems[0]!, /^bad\.json: field must be one of/)
  assert.equal(view.problems[1], 'big.json: is larger than 256 KB')

  const shown = chosenScene({ custom: 'bay.json' }, source.read())
  assert.ok(typeof shown === 'object')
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
  const saved = { ...defaultAppearance, newSessionScene: { custom: 'bay.json' } }
  assert.deepEqual(appearanceFromSettings(appearanceSettingsValue(saved)), saved)
})
