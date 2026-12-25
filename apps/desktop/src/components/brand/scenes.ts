import { readScene, type Scene } from './scene-definition'
import koiPond from './scenes/koi-pond.json'
import meadow from './scenes/meadow.json'
import migration from './scenes/migration.json'
import ocean from './scenes/ocean.json'
import orbit from './scenes/orbit.json'

const files = { ocean, orbit, koiPond, meadow, migration }

export type SceneId = keyof typeof files

const read = new Map<SceneId, Scene>()

/** The scene, read from its file the first time it is asked for. */
export function sceneOf(id: SceneId): Scene {
  const scene = read.get(id) ?? readScene(files[id])
  read.set(id, scene)
  return scene
}
