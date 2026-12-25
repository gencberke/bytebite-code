import { useRef, type ReactNode } from 'react'
import { SceneBackdrop, type SceneMovement, type SceneStrength } from '@/components/brand/scene-backdrop'
import type { Scene } from '@/components/brand/scene-definition'
import type { SceneId } from '@/components/brand/scenes'

export type SessionSceneView = {
  scene?: SceneId | Scene
  movement?: SceneMovement
  strength?: SceneStrength
}

/**
 * A conversation with the scene behind it, for readers who asked for it (D-98). The scene is drawn
 * faint, and fainter still behind the text column, and it outlives a change of Session. The wrapper stays
 * without a scene, so turning it on or off keeps the reader's place.
 */
export function SessionScene({
  view,
  moving,
  children
}: {
  view: SessionSceneView | undefined
  moving: boolean
  children: ReactNode
}) {
  const column = useRef<HTMLDivElement>(null)
  return (
    <div className="relative isolate flex min-h-0 flex-1 flex-col">
      {view ? (
        <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10 overflow-hidden">
          {/* Taller than the view, so the hush fades to the sides and never at the top or bottom. */}
          <div ref={column} className="absolute inset-x-0 -inset-y-full mx-auto max-w-(--chat-content-max-width)" />
          <SceneBackdrop {...view} faint quiet={column} moving={moving} />
        </div>
      ) : null}
      {children}
    </div>
  )
}
