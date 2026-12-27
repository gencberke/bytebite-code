import { SessionCard } from '@/components/session-list/session-card'
import { ProjectGroup, SessionSection } from '@/components/session-list/session-list-groups'
import type { ProviderMarkId, SessionDevice, SessionState } from '@/components/session-list/session-list-view'
import { SessionRow } from '@/components/session-list/session-row'
import type { SessionCardPreferences } from '@/lib/session-card-layout'

const thisComputer: SessionDevice = { name: 'This computer', kind: 'laptop', online: true }
const otherComputer: SessionDevice = { name: 'Studio', kind: 'desktop', online: true }

type Example = {
  title: string
  state: SessionState
  unread?: boolean
  timeLabel: string
  project: string
  harness: [name: string, mark: ProviderMarkId]
  preview: string
  elsewhere?: boolean
}
const waiting: Example = {
  title: 'Choose a chart library for the usage page',
  state: 'needs-answer',
  timeLabel: '2m',
  project: 'storefront',
  harness: ['Claude Code', 'claude'],
  preview: 'A small SVG library or a canvas one?'
}
export const finishedExample: Example = {
  title: 'Fix the retry test that fails now and then',
  state: 'done',
  unread: true,
  timeLabel: '4m',
  project: 'payments-api',
  harness: ['Codex', 'codex'],
  preview: 'The test follows the queue now and passed 200 runs.',
  elsewhere: true
}
const read: Example = {
  title: 'Match the documents with the code',
  state: 'idle',
  timeLabel: '3h',
  project: 'storefront',
  harness: ['Codex', 'codex'],
  preview: 'Four pages described settings that no longer exist.'
}

const row = ({ harness: [name, mark], unread = false, project, ...rest }: Example) => ({
  ...rest,
  unread,
  childCount: 0,
  project: { id: project, name: project },
  provider: { name, mark }
})

export function ExampleCard({ example, cards }: { example: Example; cards: SessionCardPreferences }) {
  const { elsewhere } = example
  const device = elsewhere ? otherComputer : cards.computerNames === 'every' ? thisComputer : undefined
  return <SessionCard session={{ ...row(example), device }} layout={cards.layout} harness={cards.harness} />
}

/** The sidebar's list with a few sample Sessions, for the pictures in Settings. */
export function SidebarExamples({ view, cards }: { view: 'projects' | 'activity'; cards: SessionCardPreferences }) {
  return view === 'projects' ? (
    <>
      <ProjectGroup project={{ id: 'storefront', name: 'storefront' }}>
        <SessionRow underProject session={row(waiting)} />
        <SessionRow underProject session={row(read)} />
      </ProjectGroup>
      <ProjectGroup project={{ id: 'payments-api', name: 'payments-api' }}>
        <SessionRow underProject session={row(finishedExample)} />
      </ProjectGroup>
    </>
  ) : (
    <>
      <SessionSection label="Needs you" count={1}>
        <ExampleCard example={waiting} cards={cards} />
      </SessionSection>
      <SessionSection label="Done" count={1}>
        <ExampleCard example={finishedExample} cards={cards} />
      </SessionSection>
      <SessionSection label="Today">
        <ExampleCard example={read} cards={cards} />
      </SessionSection>
    </>
  )
}
