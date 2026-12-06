// Design (pending, GEN-270): the ByteBite drawings as characters, in the manner of the ASCII
// hammerhead: the two sheets, ByteBite's faces and the crew.
import type { ReactNode } from 'react'
import { defineFixture } from '@/fixtures/define-fixture'
import { AsciiDrawing } from './ascii-drawing'
import { bytebiteAscii } from './bytebite-ascii'

function Sheet({ children }: { children: ReactNode }) {
  return <div className="grid w-200 grid-cols-3 gap-x-6 gap-y-8 bg-chat-canvas p-8">{children}</div>
}

function Drawing({ label, children }: { label: string; children: ReactNode }) {
  return (
    <figure className="flex flex-col items-center justify-end gap-3">
      {children}
      <figcaption className="text-xs text-chat-foreground-faint">{label}</figcaption>
    </figure>
  )
}

type Face = keyof typeof bytebiteAscii.faces

const faceNames: Record<Face, string> = {
  neutral: 'Neutral',
  happy: 'Happy',
  focused: 'Focused',
  thinking: 'Thinking',
  needsYou: 'Needs you',
  surprised: 'Surprised',
  oops: 'Oops',
  tired: 'Tired',
  asleep: 'Asleep'
}

/** Each face at the size it would have beside an empty surface's title. */
export const faces = defineFixture({
  render: () => (
    <Sheet>
      {(Object.keys(faceNames) as Face[]).map((face) => (
        <Drawing key={face} label={faceNames[face]}>
          <AsciiDrawing text={bytebiteAscii.faces[face]} size="mark" />
        </Drawing>
      ))}
    </Sheet>
  )
})

type CrewMember = keyof typeof bytebiteAscii.crew

const crewNames: Record<CrewMember, string> = {
  bala: 'Bala · whale shark',
  thres: 'Thres · thresher shark',
  reef: 'Reef · reef shark',
  puff: 'Puff · pufferfish',
  manta: 'Manta · manta ray',
  lumo: 'Lumo · anglerfish',
  kali: 'Kali · octopus',
  tide: 'Tide · sea turtle',
  nori: 'Nori · seahorse'
}

export const crew = defineFixture({
  render: () => (
    <Sheet>
      {(Object.keys(crewNames) as CrewMember[]).map((member) => (
        <Drawing key={member} label={crewNames[member]}>
          <AsciiDrawing text={bytebiteAscii.crew[member]} size="mark" />
        </Drawing>
      ))}
    </Sheet>
  )
})
