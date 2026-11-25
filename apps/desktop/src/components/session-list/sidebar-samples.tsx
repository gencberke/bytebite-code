// Fixture support: the owner's reference sidebar compositions, built from the session list
// composites. Ordering logic belongs to the engine and the screen layer.
import { PlusIcon } from '@/components/ui/icons'
import { IconButton } from '@/components/ui/icon-button'
import { SessionCard } from './session-card'
import { ProjectGroup, SessionSection } from './session-list-groups'
import { projects, providers, sessions } from './session-list-samples'
import { SessionRow } from './session-row'
import type { SessionRowView } from './session-list-view'

/** A Session without a Project, listed under Recents. */
const scratchNotes: Omit<SessionRowView, 'project'> = {
  title: 'Scratch notes on the release checklist',
  unread: false,
  state: 'idle',
  timeLabel: '1d',
  childCount: 0,
  model: 'GPT-6.1',
  provider: providers.codex
}

/** Pinned, then project groups with sessions newest first, then Sessions without a Project. */
export function ProjectViewSample({ withCurrent = true }: { withCurrent?: boolean }) {
  return (
    <>
      <SessionSection label="Pinned" count={1}>
        <SessionRow session={sessions.question} />
      </SessionSection>
      <SessionSection
        label="Projects"
        action={
          <IconButton size="xs" label="Add project">
            <PlusIcon />
          </IconButton>
        }
      >
        <ProjectGroup project={projects.sphyrna} onNewSession={() => undefined}>
          <SessionRow underProject session={sessions.designReference} />
          <SessionRow underProject session={sessions.engineIpc} />
          <SessionRow underProject session={sessions.backpressure} />
        </ProjectGroup>
        <ProjectGroup project={projects.ledger} onNewSession={() => undefined}>
          <SessionRow underProject session={sessions.idempotency} current={withCurrent} />
          <SessionRow underProject session={sessions.flakyTest} />
          <SessionRow underProject session={sessions.settlementStates} />
        </ProjectGroup>
        <ProjectGroup project={projects.thesis} onNewSession={() => undefined}>
          <SessionRow underProject session={sessions.outline} />
          <SessionRow underProject session={sessions.relatedWork} />
        </ProjectGroup>
      </SessionSection>
      <SessionSection label="Recents">
        <SessionRow session={scratchNotes} />
      </SessionSection>
    </>
  )
}

/** Needs you, Working, Recent. */
export function ActivityByAttentionSample() {
  return (
    <>
      <SessionSection label="Needs you" count={4}>
        <SessionCard session={sessions.outline} showStateLabel />
        <SessionCard session={sessions.idempotency} showStateLabel current />
        <SessionCard session={sessions.engineIpc} showStateLabel />
        <SessionCard session={sessions.relatedWork} showStateLabel />
      </SessionSection>
      <SessionSection label="Working" count={1}>
        <SessionCard session={sessions.literature} />
      </SessionSection>
      <SessionSection label="Recent">
        <SessionCard session={sessions.designReference} />
      </SessionSection>
    </>
  )
}

/** Working, then date groups. */
export function ActivityByLastActivitySample() {
  return (
    <>
      <SessionSection label="Working" count={1}>
        <SessionCard session={sessions.literature} />
      </SessionSection>
      <SessionSection label="Today">
        <SessionCard session={sessions.designReference} />
        <SessionCard session={sessions.idempotency} current />
        <SessionCard session={sessions.engineIpc} />
      </SessionSection>
      <SessionSection label="Yesterday">
        <SessionCard session={{ ...sessions.flakyTest, timeLabel: '1d' }} />
      </SessionSection>
    </>
  )
}
