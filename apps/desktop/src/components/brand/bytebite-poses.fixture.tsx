// Design (pending, GEN-271): ByteBite's poses, drawn from the hammerhead's one silhouette
// (scripts/hammerhead-sketches.mjs) beside the approved Turn: each in its fine build at the `hero`
// size and its bolder build at the `mark` size. No faces; the mood is the pose and one small mark.
import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { AsciiDrawing } from './ascii-drawing'
import { HammerheadArt } from './hammerhead-art'
import { bytebitePoses } from './hammerhead-sketches'

type Pose = keyof typeof bytebitePoses

const poseNames: Record<Pose, string> = {
  glide: 'Glide',
  rest: 'Rest',
  circle: 'Circle',
  dive: 'Dive',
  rise: 'Rise'
}

const poses = Object.keys(poseNames) as Pose[]

function Sheet({ columns, children }: { columns: 2 | 3; children: ReactNode }) {
  return (
    <div
      className={
        columns === 2
          ? 'grid w-240 grid-cols-2 gap-x-12 gap-y-12 bg-chat-canvas p-8'
          : 'grid w-200 grid-cols-3 gap-x-6 gap-y-8 bg-chat-canvas p-8'
      }
    >
      {children}
    </div>
  )
}

function Drawing({ label, children }: { label: string; children: ReactNode }) {
  return (
    <figure className="flex flex-col items-center justify-end gap-3">
      {children}
      <figcaption className="text-xs text-chat-foreground-faint">{label}</figcaption>
    </figure>
  )
}

/** The fine builds at the size above the New session greeting, after the approved Turn. */
export const hero = defineFixture({
  render: () => (
    <Sheet columns={2}>
      <Drawing label="Turn (approved)">
        <HammerheadArt size="hero" />
      </Drawing>
      {poses.map((name) => (
        <Drawing key={name} label={poseNames[name]}>
          <AsciiDrawing text={bytebitePoses[name].hero} size="hero" />
        </Drawing>
      ))}
    </Sheet>
  )
})

/** The bolder builds at the size beside an empty surface's title. */
export const mark = defineFixture({
  render: () => (
    <Sheet columns={3}>
      {poses.map((name) => (
        <Drawing key={name} label={poseNames[name]}>
          <AsciiDrawing text={bytebitePoses[name].mark} size="mark" />
        </Drawing>
      ))}
    </Sheet>
  )
})
