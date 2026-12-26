import { readScene } from './scene-definition'
import type { AnyScene } from './scene-picture'
import koiPond from './scenes/koi-pond.json'
import meadow from './scenes/meadow.json'
import migration from './scenes/migration.json'
import ocean from './scenes/ocean.json'
import orbit from './scenes/orbit.json'
import { wormRoad } from './worm-road/worm-road'

const files = { ocean, orbit, koiPond, meadow, migration }

/** The scenes the app paints itself, for what a file cannot describe. */
const painted = { wormRoad }

export type SceneId = keyof typeof files | keyof typeof painted

const read = new Map<SceneId, AnyScene>()

/** The scene, read from its file the first time it is asked for. */
export function sceneOf(id: SceneId): AnyScene {
  if (id in painted) return painted[id as keyof typeof painted]
  const scene = read.get(id) ?? readScene(files[id as keyof typeof files])
  read.set(id, scene)
  return scene
}
