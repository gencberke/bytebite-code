import type { CustomScenesSource, CustomScenesState } from '@/app-source/custom-scenes-source'
import { readSceneFile, type Scene } from '@/components/brand/scene-definition'
import { scenePrompt } from '@/components/brand/scene-prompt'
import type { SceneId } from '@/components/brand/scenes'
import type { OwnScenesView } from '@/components/settings/settings-sections'
import type { CustomSceneFile, NewSessionScene } from '@/generated/contracts'

type Checked = { scene: Scene } | { error: string }

const checked = new WeakMap<CustomSceneFile, Checked>()

/** A file's scene, or what is wrong with it. Each version of a file is checked once. */
function check(file: CustomSceneFile): Checked {
  const known = checked.get(file)
  if (known) return known
  let result: Checked
  try {
    result = file.error === null ? { scene: readSceneFile(file.text) } : { error: file.error }
  } catch (error) {
    result = { error: (error as Error).message }
  }
  checked.set(file, result)
  return result
}

/** What New session draws for the saved choice. The ocean stands in for a file that is missing or wrong. */
export function chosenScene(
  choice: NewSessionScene | undefined,
  state: CustomScenesState | undefined
): SceneId | Scene | undefined {
  if (typeof choice !== 'object') return choice
  const file = state?.files.find((candidate) => candidate.file === choice.custom)
  const result = file && check(file)
  return result && 'scene' in result ? result.scene : undefined
}

export function ownScenesView(source: CustomScenesSource, state: CustomScenesState): OwnScenesView {
  const view: OwnScenesView = {
    scenes: [],
    problems: state.error ? [state.error] : [],
    prompt: scenePrompt(state.folder),
    onOpenFolder: () => source.openFolder()
  }
  for (const file of state.files) {
    const result = check(file)
    if ('scene' in result)
      view.scenes.push({ file: file.file, name: result.scene.name ?? file.file.replace(/\.json$/, '') })
    else view.problems.push(`${file.file}: ${result.error}`)
  }
  return view
}
