// Fixture support: observable selection and child disclosure, with no engine state.
import { useState } from 'react'
import { SidebarFrame } from '@/fixtures/sidebar-frame'
import { SessionCard } from './session-card'
import { SessionRow } from './session-row'
import { sessions } from './session-list-samples'

export function SessionInteractionDemo({ variant }: { variant: 'row' | 'card' }) {
  const [selected, setSelected] = useState(0)
  const [selections, setSelections] = useState(0)
  const [expanded, setExpanded] = useState(false)
  const [toggles, setToggles] = useState(0)
  const Surface = variant === 'row' ? SessionRow : SessionCard
  return (
    <SidebarFrame>
      {[sessions.idempotency, sessions.engineIpc].map((session, index) => (
        <Surface
          key={session.title}
          session={session}
          current={selected === index}
          childrenExpanded={expanded}
          onSelect={() => {
            setSelected(index)
            setSelections((value) => value + 1)
          }}
          onToggleChildren={() => {
            setExpanded((value) => !value)
            setToggles((value) => value + 1)
          }}
        />
      ))}
      <p className="px-2 text-xs text-sidebar-secondary-foreground">
        Selections: <output aria-label="Selection count">{selections}</output>
        {' · '}
        Child toggles: <output aria-label="Child toggle count">{toggles}</output>
      </p>
    </SidebarFrame>
  )
}
