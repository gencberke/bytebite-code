// Design (pending, GEN-271): the Projects section before the first Project, as the character
// family plan proposes it. Today the app shows no Projects section at all until a Project exists;
// these states compare the proposal without and with ByteBite's Rest above the line.
import { HammerheadArt } from '@/components/brand/hammerhead-art'
import { PlusIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { defineFixture } from '@/fixtures/define-fixture'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import type { ReactNode } from 'react'
import { ProjectsEmpty } from './projects-empty'
import { SessionSection } from './session-list-groups'
import { sidebarLabels } from './session-list-wording'

function EmptyProjects({ art }: { art: ReactNode }) {
  return (
    <SidebarFrame>
      <SessionSection
        label={sidebarLabels.projects}
        action={
          <IconButton size="xs" label={sidebarLabels.addProject}>
            <PlusIcon />
          </IconButton>
        }
      >
        <ProjectsEmpty onAddProject={() => undefined} art={art} />
      </SessionSection>
    </SidebarFrame>
  )
}

/** The line and the action alone (`false` leaves out the drawing slot's GEN-270 picture). */
export const emptyTextOnly = defineFixture({ render: () => <EmptyProjects art={false} /> })

export const emptyWithDrawing = defineFixture({
  render: () => <EmptyProjects art={<HammerheadArt pose="rest" size="mark" />} />
})
