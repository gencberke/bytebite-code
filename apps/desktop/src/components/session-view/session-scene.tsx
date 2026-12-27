import { useRef, type ReactNode } from 'react'
import {
  behindTextShown,
  SceneBackdrop,
  type SceneBehindText,
  type SceneMovement,
  type SceneStrength
} from '@/components/brand/scene-backdrop'
import type { Scene } from '@/components/brand/scene-definition'
import type { SceneId } from '@/components/brand/scenes'

export type SessionSceneView = {
  scene?: SceneId | Scene
  movement?: SceneMovement
  strength?: SceneStrength
  behindText?: SceneBehindText
}

/**
 * A conversation with the scene beside it, for readers who asked for it (D-98). The scene fills the
 * room to either side of the text column and fades out toward it. Nothing is drawn behind the text
 * unless the reader keeps some of the scene there.
 * It outlives a change of Session. The wrapper stays
 * without a scene, so turning it on or off keeps the reader's place.
 */
export function SessionScene({
  view,
  moving,
  inspectorOpen,
  children
}: {
  view: SessionSceneView | undefined
  moving: boolean
  inspectorOpen?: boolean
  children: ReactNode
}) {
  const column = useRef<HTMLDivElement>(null)
  return (
    <div className="relative isolate flex min-h-0 flex-1 flex-col">
      {view ? (
        <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10 overflow-hidden">
          <SceneBackdrop {...view} quiet={column} sides={!behindTextShown(view.behindText)} moving={moving} />
        </div>
      ) : null}
      {/* Only the text makes room for Session details; the scene goes on behind that card. */}
      <div data-inspector-open={inspectorOpen || undefined} className="relative flex min-h-0 flex-1 flex-col">
        <div aria-hidden="true" className="pointer-events-none absolute inset-0 -z-10 overflow-hidden">
          {/* Taller than the view, so the scene fades toward the sides and never at the top or bottom. */}
          <div ref={column} className="absolute inset-x-0 -inset-y-full mx-auto max-w-(--chat-content-max-width)" />
        </div>
        {children}
      </div>
    </div>
  )
}
