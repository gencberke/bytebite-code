// Design (pending, GEN-270): the ByteBite drawings as characters, in the manner of the ASCII
// hammerhead, for the owner to judge against the pictures in bytebite-art.fixture.tsx. New session
// and the empty Projects section, then the two sheets: ByteBite's faces and the crew.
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

/** The same frame as the New session fixture, so the two can be compared. */
export const newSession = defineFixture({
  render: () => (
    <div className="flex h-150 w-200 flex-col bg-chat-canvas">
      <NewSessionDemo
        location={gitProject}
        art={<AsciiDrawing text={bytebiteAscii.swimming} size="hero" className="self-center" />}
      />
    </div>
  )
})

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
        <ProjectsEmpty
          onAddProject={() => undefined}
          art={<AsciiDrawing text={bytebiteAscii.faces.happy} size="mark" />}
        />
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
