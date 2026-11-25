// Design (pending, GEN-270): the ByteBite drawings as characters, for the owner to judge against
// the pictures in bytebite-art.fixture.tsx. New session with each kind of drawing and the empty
// Projects section, then the sheets: ByteBite's faces, composed by hand; the crew, converted from
// the pictures; and three of the crew drawn by hand.
import type { ReactNode } from 'react'
import { PlusIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { gitProject } from '@/components/new-session/new-session-samples'
import { ProjectsEmpty } from '@/components/session-list/projects-empty'
import { SessionSection } from '@/components/session-list/session-list-groups'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { AsciiDrawing } from './ascii-drawing'
import { bytebiteAscii } from './bytebite-ascii'
import { bytebiteFaces, type ByteBiteExpression } from './bytebite-faces'
import { crewSketches } from './crew-sketches'

/** The same frame as the New session fixture, so the two can be compared. */
function NewSession({ text }: { text: string }) {
  return (
    <div className="flex h-150 w-200 flex-col bg-chat-canvas">
      <NewSessionDemo location={gitProject} art={<AsciiDrawing text={text} size="hero" className="self-center" />} />
    </div>
  )
}

/** The face composed by hand, where the ASCII hammerhead is today. */
export const newSessionFace = defineFixture({ render: () => <NewSession text={bytebiteFaces.happy} /> })

/** The whole shark, converted from the picture. */
export const newSessionSwimming = defineFixture({ render: () => <NewSession text={bytebiteAscii.swimming} /> })

export const emptyProjects = defineFixture({
  render: () => (
    <SidebarFrame>
      <SessionSection
        label="Projects"
        action={
          <IconButton size="xs" label="Add project">
            <PlusIcon />
          </IconButton>
        }
      >
        <ProjectsEmpty onAddProject={() => undefined} art={<AsciiDrawing text={bytebiteFaces.happy} size="mark" />} />
      </SessionSection>
    </SidebarFrame>
  )
})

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

const expressionNames: Record<ByteBiteExpression, string> = {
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

const expressions = Object.keys(expressionNames) as ByteBiteExpression[]

/** Each face at the size it would have beside an empty surface's title. */
export const faces = defineFixture({
  render: () => (
    <Sheet>
      {expressions.map((expression) => (
        <Drawing key={expression} label={expressionNames[expression]}>
          <AsciiDrawing text={bytebiteFaces[expression]} size="mark" />
        </Drawing>
      ))}
    </Sheet>
  )
})

const crewNames: Record<keyof typeof bytebiteAscii.crew, string> = {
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

const crewMembers = Object.keys(crewNames) as (keyof typeof bytebiteAscii.crew)[]

export const crew = defineFixture({
  render: () => (
    <Sheet>
      {crewMembers.map((member) => (
        <Drawing key={member} label={crewNames[member]}>
          <AsciiDrawing text={bytebiteAscii.crew[member]} size="mark" />
        </Drawing>
      ))}
    </Sheet>
  )
})

const sketchNames: Record<keyof typeof crewSketches, string> = {
  puff: 'Puff · pufferfish',
  manta: 'Manta · manta ray',
  kali: 'Kali · octopus'
}

const sketched = Object.keys(sketchNames) as (keyof typeof crewSketches)[]

export const crewByHand = defineFixture({
  render: () => (
    <Sheet>
      {sketched.map((member) => (
        <Drawing key={member} label={sketchNames[member]}>
          <AsciiDrawing text={crewSketches[member]} size="mark" />
        </Drawing>
      ))}
    </Sheet>
  )
})
