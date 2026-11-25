// Design (pending, GEN-270): the ByteBite drawings in three places, for the owner to judge before
// anything is adopted. New session takes the drawing where the ASCII hammerhead is today; the
// sidebar gets an empty Projects state; the app icon shows two candidates beside today's icon.
import type { CSSProperties, ReactNode } from 'react'
import { PlusIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { NewSessionDemo } from '@/components/new-session/new-session-demo'
import { gitProject } from '@/components/new-session/new-session-samples'
import { ProjectsEmpty } from '@/components/session-list/projects-empty'
import { SessionSection } from '@/components/session-list/session-list-groups'
import appIconCharacter from '@/fixtures/assets/app-icon-character.jpg'
import appIconMark from '@/fixtures/assets/app-icon-mark.jpg'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import appIconToday from '../../../src-tauri/icons/icon.png'
import { ByteBiteArt } from './bytebite-art'

/** The same frame as the New session fixture, so the two can be compared. */
export const newSessionHero = defineFixture({
  render: () => (
    <div className="flex h-150 w-200 flex-col bg-chat-canvas">
      <NewSessionDemo
        location={gitProject}
        art={<ByteBiteArt name="hero" size="hero" className="w-72 self-center text-chat-foreground-strong" />}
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
        <ProjectsEmpty onAddProject={() => undefined} />
      </SessionSection>
    </SidebarFrame>
  )
})

/** The macOS icon grid: an 824 unit rounded square centered in the 1024 canvas. */
function tile(size: number): CSSProperties {
  return { width: (size * 824) / 1024, height: (size * 824) / 1024, borderRadius: (size * 185) / 1024 }
}

/** A candidate is drawn to the edges of its square; macOS would cut the tile's corners. */
function Candidate({ src, size, label }: { src: string; size: number; label: string }) {
  return (
    <div className="flex shrink-0 items-center justify-center" style={{ width: size, height: size }}>
      <img src={src} alt={label} className="object-cover" style={tile(size)} />
    </div>
  )
}

function IconRow({ label, children }: { label: string; children: (size: number) => ReactNode }) {
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-xs text-chat-foreground-faint">{label}</h3>
      <div className="flex items-end gap-4">{[160, 64, 32].map((size) => children(size))}</div>
    </div>
  )
}

export const appIconCandidates = defineFixture({
  render: () => (
    <div className="flex w-120 flex-col gap-8 bg-chat-canvas p-8 text-chat-foreground">
      <IconRow label="Today">
        {(size) => (
          <img
            key={size}
            src={appIconToday}
            alt="Today's icon"
            className="shrink-0"
            style={{ width: size, height: size }}
          />
        )}
      </IconRow>
      <IconRow label="Candidate · the character">
        {(size) => <Candidate key={size} src={appIconCharacter} size={size} label="Icon with the character" />}
      </IconRow>
      <IconRow label="Candidate · the mark">
        {(size) => <Candidate key={size} src={appIconMark} size={size} label="Icon with the mark" />}
      </IconRow>
    </div>
  )
})
